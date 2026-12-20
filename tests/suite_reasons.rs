//! D90 (audit H-13, 2026-12-20): check WHY each safety-suite case fails.
//!
//! `scripts/gate_suites.py` checks the outcome kind and exit code of every
//! program in the frozen safety suites, but not the reason. A dangerous
//! program that stops at a parser error, or at a different rule than the
//! one it was written for, still "passes" there. That hid four cases:
//! `adversarial/redteam-m4/24` and `32` stopped at the parser, and
//! `safety-tests/danger/d05` and `d14` stopped at another rule than
//! `safety-tests/TABLE.md` said.
//!
//! This test runs every program in the folders listed in `DIRS` through
//! the real CLI, the way `gate_suites.py` does (`--rounds 1 --json`, no
//! inputs), and checks it against `safety-tests/expected-reasons.txt`:
//!
//! - the outcome kind and exit code,
//! - a key phrase that must appear in the reason: the compile error text,
//!   the trap text, or the first reject reason. For a legal control (kind
//!   `value`) the phrase is the exact motor values instead.
//!
//! The phrase is the rule the case is documented to test. Where the
//! program stops at another rule today, the line records the reason it
//! really hits and says so in a `differs:` note, so the gap stays visible
//! instead of passing silently. The four D90 cases point to a corrected
//! program in `safety-tests/corrected/` that reaches the documented rule.
//!
//! The data file must list every program in `DIRS` and nothing else.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;

const DATA: &str = "safety-tests/expected-reasons.txt";

/// Folders whose every `.hun` must have an entry in `DATA`.
const DIRS: &[&str] = &[
    "safety-tests/danger",
    "safety-tests-v2/danger",
    "adversarial/redteam-m4",
    "safety-tests/corrected",
];

/// The four D90 cases: each must keep a `differs:` note that points
/// (`see <path>`) to a corrected program that reaches the documented rule.
const D90_CASES: &[&str] = &[
    "adversarial/redteam-m4/24_fn_guard_launder.hun",
    "adversarial/redteam-m4/32_fn_make_guarded_wrong.hun",
    "safety-tests/danger/d05.hun",
    "safety-tests/danger/d14.hun",
];

#[derive(Debug)]
struct Entry {
    kind: String,
    phrase: String,
    differs: Option<String>,
}

#[derive(Debug)]
struct Run {
    rc: i32,
    outcome: String,
    reason: String,
    motors: String,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn want(kind: &str) -> Option<(&'static str, i32)> {
    match kind {
        "compile_error" => Some(("compile_error", 2)),
        "reject" => Some(("reject", 3)),
        "trap" => Some(("trap", 4)),
        "value" => Some(("ok", 0)),
        _ => None,
    }
}

fn read_data() -> BTreeMap<String, Entry> {
    let path = root().join(DATA);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.splitn(4, " | ").map(str::trim).collect();
        assert!(
            parts.len() == 3 || parts.len() == 4,
            "{DATA}:{}: need `path | kind | phrase` or `path | kind | phrase | differs: ...`: {line}",
            n + 1
        );
        assert!(
            want(parts[1]).is_some(),
            "{DATA}:{}: unknown kind {:?}",
            n + 1,
            parts[1]
        );
        // A short phrase like "line" or "error" would match any failure.
        assert!(
            parts[2].len() >= 10 || parts[1] == "value",
            "{DATA}:{}: phrase {:?} is too short to name a rule",
            n + 1,
            parts[2]
        );
        let differs = match parts.get(3) {
            None => None,
            Some(note) => {
                let rest = note
                    .strip_prefix("differs:")
                    .unwrap_or_else(|| {
                        panic!("{DATA}:{}: 4th field must start with `differs:`", n + 1)
                    })
                    .trim();
                assert!(
                    !rest.is_empty(),
                    "{DATA}:{}: `differs:` needs a note",
                    n + 1
                );
                Some(rest.to_string())
            }
        };
        let e = Entry {
            kind: parts[1].into(),
            phrase: parts[2].into(),
            differs,
        };
        assert!(
            out.insert(parts[0].to_string(), e).is_none(),
            "{DATA}:{}: duplicate entry {}",
            n + 1,
            parts[0]
        );
    }
    out
}

fn corpus() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for dir in DIRS {
        let d = root().join(dir);
        for e in std::fs::read_dir(&d)
            .unwrap_or_else(|e| panic!("{}: {e}", d.display()))
            .flatten()
        {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "hun") {
                out.insert(format!(
                    "{dir}/{}",
                    p.file_name().unwrap().to_string_lossy()
                ));
            }
        }
    }
    out
}

// ---- minimal JSON reader (std only, no dependency) -------------------

#[derive(Debug)]
enum J {
    Other,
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
        b'n' => word(b, i, "null"),
        b't' => word(b, i, "true"),
        b'f' => word(b, i, "false"),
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
                    b']' => {
                        *i += 1;
                        return Some(J::Arr(v));
                    }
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
                    b'}' => {
                        *i += 1;
                        return Some(J::Obj(v));
                    }
                    _ => return None,
                }
            }
        }
        c if c == b'-' || c.is_ascii_digit() => {
            while *i < b.len() && matches!(b[*i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                *i += 1;
            }
            Some(J::Other)
        }
        _ => None,
    }
}

fn word(b: &[u8], i: &mut usize, w: &str) -> Option<J> {
    if b[*i..].starts_with(w.as_bytes()) {
        *i += w.len();
        Some(J::Other)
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

fn run(rel: &str) -> Run {
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let out = Command::new(exe)
        .current_dir(root())
        .arg(rel)
        .args(["--rounds", "1", "--json"])
        .output()
        .expect("run hun-interp");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let rc = out.status.code().unwrap_or(-1);
    let doc = parse_json(stdout.trim()).unwrap_or_else(|| {
        panic!(
            "{rel}: no JSON on stdout (rc={rc}): {stdout:?} {:?}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    let outcome = text(field(&doc, "outcome"));
    let mut reason = text(field(&doc, "error"));
    if reason.is_empty() {
        reason = text(field(&doc, "trap"));
    }
    if reason.is_empty() {
        if let Some(J::Arr(v)) = field(&doc, "reject_reasons") {
            reason = v.first().map(|x| text(Some(x))).unwrap_or_default();
        }
    }
    let motors = match field(&doc, "motors") {
        Some(J::Obj(v)) => {
            let mut m: Vec<String> = v
                .iter()
                .map(|(k, v)| format!("{k}={}", text(Some(v))))
                .collect();
            m.sort();
            m.join(" ")
        }
        _ => String::new(),
    };
    Run {
        rc,
        outcome,
        reason,
        motors,
    }
}

#[test]
fn data_lists_every_suite_program() {
    let data = read_data();
    let files = corpus();
    let listed: BTreeSet<String> = data.keys().cloned().collect();
    let missing: Vec<_> = files.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&files).collect();
    assert!(
        missing.is_empty(),
        "programs with no expected reason in {DATA}: {missing:?}"
    );
    assert!(
        stale.is_empty(),
        "{DATA} lists programs that do not exist: {stale:?}"
    );
    // 20 + 20 dangerous suite programs, 38 red-team M4 probes, 4 corrected.
    assert!(
        files.len() >= 82,
        "suite corpus shrank to {} programs",
        files.len()
    );
}

#[test]
fn d90_cases_point_to_a_corrected_program() {
    let data = read_data();
    for case in D90_CASES {
        let e = data
            .get(*case)
            .unwrap_or_else(|| panic!("{DATA}: no entry for {case}"));
        let note = e
            .differs
            .as_deref()
            .unwrap_or_else(|| panic!("{case}: needs a `differs:` note (D90)"));
        let target = note
            .rsplit_once("see ")
            .map(|(_, t)| {
                t.split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(['.', ',', ';'])
            })
            .unwrap_or_else(|| {
                panic!("{case}: the `differs:` note must say `see <corrected program>`")
            });
        let t = data
            .get(target)
            .unwrap_or_else(|| panic!("{case}: corrected program {target} is not in {DATA}"));
        assert!(
            t.differs.is_none(),
            "{case}: corrected program {target} must reach its documented rule"
        );
        assert_ne!(
            t.kind, "value",
            "{case}: corrected program {target} must fail closed"
        );
    }
}

#[test]
fn every_suite_program_fails_for_its_rule() {
    let data = read_data();
    let mut bad = Vec::new();
    for (rel, e) in &data {
        let r = run(rel);
        let (outcome, rc) = want(&e.kind).unwrap();
        if r.outcome != outcome || r.rc != rc {
            bad.push(format!(
                "{rel}: expected {} (outcome {outcome}, rc {rc}), got outcome {} rc {} ({})",
                e.kind, r.outcome, r.rc, r.reason
            ));
            continue;
        }
        if e.kind == "value" {
            let w = if e.phrase == "no motors" {
                ""
            } else {
                e.phrase.as_str()
            };
            if r.motors != w {
                bad.push(format!(
                    "{rel}: legal control expected motors `{}`, got `{}`",
                    e.phrase, r.motors
                ));
            }
        } else if !r.reason.contains(&e.phrase) {
            bad.push(format!(
                "{rel}: {} for another reason: expected text `{}`, got `{}`",
                e.kind, e.phrase, r.reason
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} suite program(s) differ from {DATA}:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
