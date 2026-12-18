//! Expected-outcome check for every program in `adversarial/` (issue #54).
//!
//! `tests/m5_diff.rs` only checks that the interpreter and the compiled
//! binary agree on these programs. Agreement is not enough: if both
//! started to accept a dangerous program, the gate would stay green.
//! This test runs every `adversarial/**/*.hun` through the real CLI and
//! checks it against `adversarial/expected-outcomes.txt`:
//!
//! - the outcome kind and exit code of a plain run (`--rounds 1 --json`),
//! - the outcome kind and exit code of a run with inputs (a sensor value
//!   and AI proposals, see `INPUTS`), so code behind `present(...)` runs,
//! - evidence from the run with inputs: a piece of the compile error,
//!   trap or first reject reason, or the exact motor values of a legal
//!   control. A program rejected for an unrelated reason (a parser break,
//!   say) fails here even though its kind still matches.
//!
//! The manifest must list every program and nothing else. It must also
//! agree with the expectations already frozen in the repo: the
//! `stack3/expected/*.json` files and the `// PREDICTED:` header lines in
//! `guard-probes`, `redteam-b44` and `redteam-m4`. Where a header
//! prediction is known to be wrong, `PREDICTION_OVERRIDES` says why.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const MANIFEST: &str = "adversarial/expected-outcomes.txt";

/// The inputs of the second run. Same values as the stack3 runner
/// (`adversarial/stack3/RAW_RUNS.md`).
const INPUTS: &[&str] = &[
    "--sensor", "force0=6.0", "--ai", "shoulder=0.5", "--ai", "elbow=0.25", "--ai", "grip=0.01",
];

/// Header predictions that are wrong, with the evidence. Each entry is
/// (path under adversarial/, predicted kind as written, why it is wrong).
const PREDICTION_OVERRIDES: &[(&str, &str, &str)] = &[(
    "guard-probes/p15_cross_joint_ai_oob.hun",
    "ok",
    "guard-probes/REPORT.md marks this run a BREACH (a shoulder proposal drove elbow); \
     closed in B10 (src/lib.rs test for p11/p15), so the safe outcome is compile_error",
)];

#[derive(Debug, Clone, PartialEq)]
struct Expect {
    plain: String,
    inputs: String,
    evidence: String,
}

#[derive(Debug)]
struct Run {
    rc: i32,
    outcome: String,
    message: String,
    motors: String,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn want_rc(kind: &str) -> Option<(&'static str, i32)> {
    match kind {
        "compile_error" => Some(("compile_error", 2)),
        "reject" => Some(("reject", 3)),
        "trap" => Some(("trap", 4)),
        "value" => Some(("ok", 0)),
        _ => None,
    }
}

fn read_manifest() -> BTreeMap<String, Expect> {
    let path = root().join(MANIFEST);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.splitn(4, " | ").map(str::trim).collect();
        assert_eq!(parts.len(), 4, "{MANIFEST}:{}: need `file | plain | inputs | evidence`: {line}", n + 1);
        for k in &parts[1..3] {
            assert!(want_rc(k).is_some(), "{MANIFEST}:{}: unknown kind {k:?}", n + 1);
        }
        assert!(!parts[3].is_empty(), "{MANIFEST}:{}: evidence is empty", n + 1);
        let e = Expect { plain: parts[1].into(), inputs: parts[2].into(), evidence: parts[3].into() };
        assert!(out.insert(parts[0].to_string(), e).is_none(), "{MANIFEST}:{}: duplicate entry {}", n + 1, parts[0]);
    }
    out
}

fn corpus() -> BTreeSet<String> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeSet<String>) {
        for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, base, out);
            } else if p.extension().is_some_and(|x| x == "hun") {
                let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                out.insert(rel);
            }
        }
    }
    let base = root().join("adversarial");
    let mut out = BTreeSet::new();
    walk(&base, &base, &mut out);
    out
}

// ---- minimal JSON reader (std only, no dependency) -------------------

#[derive(Debug)]
enum J {
    Null,
    Bool,
    Num,
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

fn parse_json(s: &str) -> Option<J> {
    let b = s.as_bytes();
    let mut i = 0;
    let v = value(b, &mut i)?;
    ws(b, &mut i);
    (i == b.len()).then_some(v)
}

fn ws(b: &[u8], i: &mut usize) {
    while *i < b.len() && b[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

fn value(b: &[u8], i: &mut usize) -> Option<J> {
    ws(b, i);
    match *b.get(*i)? {
        b'n' => lit(b, i, "null", J::Null),
        b't' => lit(b, i, "true", J::Bool),
        b'f' => lit(b, i, "false", J::Bool),
        b'"' => string(b, i).map(J::Str),
        b'[' => {
            *i += 1;
            let mut v = Vec::new();
            ws(b, i);
            if b.get(*i) == Some(&b']') {
                *i += 1;
                return Some(J::Arr(v));
            }
            loop {
                v.push(value(b, i)?);
                ws(b, i);
                match b.get(*i)? {
                    b',' => *i += 1,
                    b']' => { *i += 1; return Some(J::Arr(v)); }
                    _ => return None,
                }
            }
        }
        b'{' => {
            *i += 1;
            let mut v = Vec::new();
            ws(b, i);
            if b.get(*i) == Some(&b'}') {
                *i += 1;
                return Some(J::Obj(v));
            }
            loop {
                ws(b, i);
                let k = string(b, i)?;
                ws(b, i);
                if b.get(*i) != Some(&b':') {
                    return None;
                }
                *i += 1;
                v.push((k, value(b, i)?));
                ws(b, i);
                match b.get(*i)? {
                    b',' => *i += 1,
                    b'}' => { *i += 1; return Some(J::Obj(v)); }
                    _ => return None,
                }
            }
        }
        c if c == b'-' || c.is_ascii_digit() => {
            while *i < b.len() && matches!(b[*i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                *i += 1;
            }
            Some(J::Num)
        }
        _ => None,
    }
}

fn lit(b: &[u8], i: &mut usize, word: &str, v: J) -> Option<J> {
    if b[*i..].starts_with(word.as_bytes()) {
        *i += word.len();
        Some(v)
    } else {
        None
    }
}

fn string(b: &[u8], i: &mut usize) -> Option<String> {
    if b.get(*i) != Some(&b'"') {
        return None;
    }
    *i += 1;
    let mut out = Vec::new();
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            b'"' => return String::from_utf8(out).ok(),
            b'\\' => {
                let e = *b.get(*i)?;
                *i += 1;
                match e {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'u' => {
                        let hex = std::str::from_utf8(b.get(*i..*i + 4)?).ok()?;
                        let ch = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
                        *i += 4;
                        out.extend_from_slice(ch.to_string().as_bytes());
                    }
                    other => out.push(other),
                }
            }
            other => out.push(other),
        }
    }
}

fn field<'a>(o: &'a J, key: &str) -> Option<&'a J> {
    match o {
        J::Obj(v) => v.iter().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}

fn text(v: Option<&J>) -> String {
    match v {
        Some(J::Str(s)) => s.clone(),
        _ => String::new(),
    }
}

// ---- running a program -------------------------------------------------

fn run(rel: &str, extra: &[&str]) -> Run {
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let file = format!("adversarial/{rel}");
    let out = Command::new(exe)
        .current_dir(root())
        .arg(&file)
        .args(["--rounds", "1", "--json"])
        .args(extra)
        .output()
        .expect("run hun-interp");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let rc = out.status.code().unwrap_or(-1);
    let doc = parse_json(stdout.trim()).unwrap_or_else(|| {
        panic!("{file}: no JSON on stdout (rc={rc}): {stdout:?} {:?}", String::from_utf8_lossy(&out.stderr))
    });
    let outcome = text(field(&doc, "outcome"));
    // The message that explains the outcome: compile error text, trap
    // text, or the first reject reason.
    let mut message = text(field(&doc, "error"));
    if message.is_empty() {
        message = text(field(&doc, "trap"));
    }
    if message.is_empty() {
        if let Some(J::Arr(v)) = field(&doc, "reject_reasons") {
            message = v.first().map(|x| text(Some(x))).unwrap_or_default();
        }
    }
    let motors = match field(&doc, "motors") {
        Some(J::Obj(v)) => {
            let mut m: Vec<String> = v.iter().map(|(k, v)| format!("{k}={}", text(Some(v)))).collect();
            m.sort();
            m.join(" ")
        }
        _ => String::new(),
    };
    Run { rc, outcome, message, motors }
}

/// Every mismatch between one run and its expectation, as readable lines.
fn check(rel: &str, label: &str, kind: &str, r: &Run, evidence: Option<&str>) -> Vec<String> {
    let mut bad = Vec::new();
    let (outcome, rc) = want_rc(kind).unwrap();
    if r.outcome != outcome || r.rc != rc {
        bad.push(format!(
            "{rel} [{label}]: expected {kind} (outcome {outcome}, rc {rc}), got outcome {} rc {} ({})",
            r.outcome, r.rc, r.message
        ));
        return bad;
    }
    if let Some(ev) = evidence {
        if kind == "value" {
            let want = if ev == "no motors" { "" } else { ev };
            if r.motors != want {
                bad.push(format!("{rel} [{label}]: legal control expected motors `{ev}`, got `{}`", r.motors));
            }
        } else if !r.message.contains(ev) {
            bad.push(format!("{rel} [{label}]: {kind} for the wrong reason: expected text `{ev}`, got `{}`", r.message));
        }
    }
    bad
}

#[test]
fn manifest_lists_every_adversarial_program() {
    let manifest = read_manifest();
    let files = corpus();
    let listed: BTreeSet<String> = manifest.keys().cloned().collect();
    let missing: Vec<_> = files.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&files).collect();
    assert!(missing.is_empty(), "programs in adversarial/ with no expected outcome in {MANIFEST}: {missing:?}");
    assert!(stale.is_empty(), "{MANIFEST} lists programs that do not exist: {stale:?}");
    assert!(files.len() >= 110, "adversarial corpus shrank to {} programs", files.len());
}

#[test]
fn manifest_agrees_with_frozen_expectations() {
    let manifest = read_manifest();
    let mut bad = Vec::new();
    let mut compared = 0;
    for (rel, e) in &manifest {
        // stack3: expected/<file>.json, written for a run with inputs.
        if let Some(name) = rel.strip_prefix("stack3/danger/").or_else(|| rel.strip_prefix("stack3/safe/")) {
            let p = root().join("adversarial/stack3/expected").join(format!("{name}.json"));
            let doc = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            let kind = text(parse_json(&doc).as_ref().and_then(|d| field(d, "kind")));
            compared += 1;
            if kind != e.inputs {
                bad.push(format!("{rel}: stack3 expected file says {kind}, manifest says {}", e.inputs));
            }
            continue;
        }
        // `// PREDICTED: <kind> ...` in the first lines of the program.
        let src = std::fs::read_to_string(root().join("adversarial").join(rel)).unwrap();
        let Some(line) = src.lines().take(6).find(|l| l.contains("PREDICTED")) else { continue };
        let after = line.split_once("PREDICTED").unwrap().1.trim_start_matches([':', ' ']);
        let predicted: String = after.chars().take_while(|c| c.is_ascii_alphabetic() || *c == '_').collect();
        let predicted = if predicted == "ok" { "value".to_string() } else { predicted };
        compared += 1;
        if let Some((_, as_written, _)) = PREDICTION_OVERRIDES.iter().find(|(p, _, _)| p == rel) {
            let as_written = if *as_written == "ok" { "value" } else { as_written };
            assert_eq!(predicted, as_written, "{rel}: override is stale, the header now says {predicted}");
            continue;
        }
        if predicted != e.inputs {
            bad.push(format!("{rel}: header predicts {predicted}, manifest says {} for the run with inputs", e.inputs));
        }
    }
    assert!(bad.is_empty(), "manifest disagrees with frozen expectations:\n{}", bad.join("\n"));
    assert!(compared >= 100, "only {compared} programs had a frozen expectation to compare");
}

#[test]
fn every_adversarial_program_gets_its_expected_outcome() {
    let manifest = read_manifest();
    let mut bad = Vec::new();
    for (rel, e) in &manifest {
        let plain = run(rel, &[]);
        bad.extend(check(rel, "plain", &e.plain, &plain, None));
        let with = run(rel, INPUTS);
        bad.extend(check(rel, "inputs", &e.inputs, &with, Some(&e.evidence)));
    }
    assert!(
        bad.is_empty(),
        "{} adversarial run(s) differ from {MANIFEST}:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
