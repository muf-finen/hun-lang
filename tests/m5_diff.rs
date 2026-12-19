// M5 slice 1 differential test: HIR-gated programs transpiled to Rust
// must produce byte-identical --json outcome and exit code as the
// interpreter. Corpus = examples + both safety suites (the frozen gate
// sets; tasks/open has no .hun sources, its expected/*.json describe
// the Python/Rust baselines and are covered by gate_suites instead).
// Compile-rejected programs must be rejected identically by --compile.
//
// Exception: the JSON "overruns" counter is wall-clock dependent
// (deadline vs Instant on two processes), so it is normalized to 0 on
// BOTH sides before comparison (see normalize_overruns). Everything
// else — outcome, lines, motors, motors_exact, reject_reasons,
// rejects, trap, hold — stays byte-for-byte strict. A missing or
// malformed overruns field fails (schema break, not a flake).
// The serial deadline differential (serial_deadline_*) additionally
// pins overruns EXACTLY where decidable, without normalization.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(exe: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run binary");
    let code = out.status.code().unwrap_or(-1);
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (code, text)
}

// Normalize the numeric "overruns" field to 0: the counter is measured
// with Instant::now() against a deadline on both sides, so it differs
// under load (the one observed flake: interp overruns=0 vs compiled
// overruns=1 under 16 parallel workers on a 2ms reflex deadline).
// Fails (None) if the field is missing or malformed on either side —
// a missing overruns field is a real schema break, not a flake.
fn normalize_overruns(json: &str) -> Option<String> {
    let key = "\"overruns\":";
    let start = json.find(key)? + key.len();
    let rest = &json[start..];
    let digits: usize = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 { return None; }
    let mut out = String::with_capacity(json.len());
    out.push_str(&json[..start]);
    out.push('0');
    out.push_str(&rest[digits..]);
    Some(out)
}

// Raw overruns value for mismatch reports (before normalization).
fn raw_overruns(json: &str) -> Option<&str> {
    let key = "\"overruns\":";
    let start = json.find(key)? + key.len();
    let rest = &json[start..];
    let digits: usize = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 { None } else { Some(&rest[..digits]) }
}

// Text-mode twin of normalize_overruns: the stderr summary line has the
// exact form "rejects=N overruns=M". Normalize ONLY the number after
// "overruns=" on that line; rejects and every other line stay strict.
// Returns None if no such summary line (with a numeric M) is present.
fn normalize_summary_overruns(text: &str) -> Option<String> {
    let mut out_lines: Vec<String> = Vec::new();
    let mut found = false;
    for line in text.lines() {
        if let Some(pos) = line.find("rejects=") {
            // rest must be "<digits> overruns=<digits>" and nothing else
            let rest = &line[pos..];
            let after_eq = &rest["rejects=".len()..];
            let ndig: usize = after_eq.chars().take_while(|c| c.is_ascii_digit()).count();
            let tail = &after_eq[ndig..];
            if let Some(mpart) = tail.strip_prefix(" overruns=") {
                let mdig: usize = mpart.chars().take_while(|c| c.is_ascii_digit()).count();
                if mdig > 0 && mpart[mdig..].trim().is_empty() {
                    let pre = &line[..pos + "rejects=".len() + ndig + " overruns=".len()];
                    out_lines.push(format!("{pre}0"));
                    found = true;
                    continue;
                }
            }
        }
        out_lines.push(line.to_string());
    }
    if found { Some(out_lines.join("\n")) } else { None }
}

// Compare two --json outputs with ONLY the wall-clock overruns
// counter normalized away; everything else byte-strict. Returns
// (equal, raw interp overruns, raw compiled overruns) for reporting.
fn json_eq_except_overruns(interp: &str, compiled: &str) -> (bool, Option<String>, Option<String>) {
    let (wi, gc) = (normalize_overruns(interp), normalize_overruns(compiled));
    let eq = matches!((&wi, &gc), (Some(w), Some(g)) if w == g);
    (eq, raw_overruns(interp).map(str::to_string), raw_overruns(compiled).map(str::to_string))
}

fn interp_outcome(src: &str) -> (String, i32, String) {
    // Use the library directly (same HIR gate as CLI), no subprocess.
    hun_interp::parser::parse(src).map(|prog| {
        let hir = hun_interp::hir::lower(&prog.robot);
        let v = hun_interp::hir::effect_violations(&hir);
        if let Some(f) = v.first() {
            ("compile_error".to_string(), 2, format!("HIR effect check: {f}"))
        } else {
            let o = hun_interp::run_source(src, 1, &HashMap::new(), &HashMap::new());
            let rc = o.exit_code();
            let mut motors: Vec<(String, String)> = o.motors.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            motors.sort();
            let m = motors.iter().map(|(k, v)| format!("\"{k}\":\"{v}\"")).collect::<Vec<_>>().join(",");
            let lines = o.lines.iter().map(|l| format!("\"{}\"", l.replace('\\', "\\\\").replace('"', "\\\""))).collect::<Vec<_>>().join(",");
            let holds = o.hold.iter().map(|l| format!("\"{}\"", l.replace('\\', "\\\\").replace('"', "\\\""))).collect::<Vec<_>>().join(",");
            let trap = o.trap.as_ref().map(|t| format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\""))).unwrap_or_else(|| "null".into());
            let mut motors_exact: Vec<(String, String)> = o.motors_exact.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            motors_exact.sort();
            let me = motors_exact.iter().map(|(k, v)| format!("\"{k}\":\"{v}\"")).collect::<Vec<_>>().join(",");
            let reasons = o.reject_reasons.iter().map(|l| format!("\"{}\"", l.replace('\\', "\\\\").replace('"', "\\\""))).collect::<Vec<_>>().join(",");
            let json = format!("{{\"schema\":1,\"outcome\":\"{}\",\"lines\":[{}],\"motors\":{{{}}},\"motors_exact\":{{{}}},\"reject_reasons\":[{}],\"rejects\":{},\"overruns\":{},\"trap\":{},\"hold\":[{}],\"error\":null}}",
                o.outcome, lines, m, me, reasons, o.rejects, o.overruns, trap, holds);
            (o.outcome.clone(), rc, json)
        }
    }).unwrap_or_else(|e| ("compile_error".to_string(), 2, e))
}

#[test]
fn compiled_matches_interpreter_on_corpus() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rustc".to_string());
    let mut files: Vec<PathBuf> = Vec::new();
    for dir in ["examples", "safety-tests/danger", "safety-tests/safe",
                "safety-tests-v2/danger", "safety-tests-v2/safe",
                "adversarial/guard-probes", "adversarial/hun-poc", "adversarial/poc-userfn",
                "adversarial/redteam-b44", "adversarial/redteam-m4",
                "adversarial/stack3/danger", "adversarial/stack3/safe"] {
        for e in std::fs::read_dir(dir).expect(dir).flatten() {
            let p = e.path();
            if p.extension().map(|x| x == "hun").unwrap_or(false) && p.file_name().map(|n| !n.to_string_lossy().starts_with("_")).unwrap_or(true) {
                files.push(p);
            }
        }
    }
    files.sort();
    assert!(files.len() >= 60, "corpus too small: {}", files.len());

    let tmp = TestTmp::new("hun-m5-diff");
    std::fs::create_dir_all(&tmp).unwrap();
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();

    // Bounded parallelism (std threads, no new dependency). Measured on
    // this host: the sequential loop spent ~290s in the debug-profile
    // gate (rustc process startup per corpus file dominates), blowing
    // the 300s quality-gate budget while still printing GATE PASS.
    // Every file still gets exactly one compiled-vs-interp comparison.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let checked = std::sync::atomic::AtomicUsize::new(0);
    let skipped_compile_error = std::sync::atomic::AtomicUsize::new(0);
    let failures: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let workers = 16usize.min(files.len().max(1));
    std::thread::scope(|scope| {
    for _ in 0..workers {
    let next = &next;
    let checked = &checked;
    let skipped_compile_error = &skipped_compile_error;
    let failures = &failures;
    let files = &files;
    let tmp = &tmp;
    let interp = &interp;
    let rustc = &rustc;
    scope.spawn(move || {
    loop {
        let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if idx >= files.len() { break; }
        let f = &files[idx];
    {
        let fs = f.to_string_lossy().into_owned();
        let src = std::fs::read_to_string(f).unwrap();
        let (want_oc, want_rc, want_json) = interp_outcome(&src);
        // Per-index paths: stems collide across suites (t01 in both).
        let rs_path = tmp.join(format!("{idx}.rs"));
        let (crc, ctext) = run(&interp, &[&fs, "--compile", &rs_path.to_string_lossy()]);
        if want_oc == "compile_error" {
            if crc != 2 {
                failures.lock().unwrap().push(format!("{fs}: interp=compile_error but --compile rc={crc}: {ctext}"));
            } else {
                skipped_compile_error.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            continue;
        }
        if crc != 0 {
            failures.lock().unwrap().push(format!("{fs}: interp={want_oc} but --compile rc={crc}: {ctext}"));
            continue;
        }
        let exe_path = tmp.join(format!("{idx}.exe"));
        let r = Command::new(&rustc)
            .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
            .output().expect("rustc");
        if !r.status.success() {
            failures.lock().unwrap().push(format!("{fs}: rustc failed: {}", String::from_utf8_lossy(&r.stderr)));
            continue;
        }
        let (grc, gtext) = run(&exe_path.to_string_lossy(), &["--json"]);
        let gtext = gtext.trim();
        // Wall-clock counter: normalize both sides before comparing.
        // Missing/malformed "overruns" on either side fails here.
        let (eq, wi, gc) = json_eq_except_overruns(&want_json, gtext);
        if grc != want_rc || !eq {
            failures.lock().unwrap().push(format!(
                "{fs}: interp rc={want_rc} {want_json} (overruns={}) | compiled rc={grc} {gtext} (overruns={}){}",
                wi.as_deref().unwrap_or("<missing>"),
                gc.as_deref().unwrap_or("<missing>"),
                if eq { "" } else { " missing/malformed overruns field" }));
        } else {
            checked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    }
    });
    }
    });
    let checked = checked.load(std::sync::atomic::Ordering::Relaxed);
    let skipped_compile_error = skipped_compile_error.load(std::sync::atomic::Ordering::Relaxed);
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    assert!(failures.is_empty(),
        "{} mismatches (checked={checked}, compile_error-agree={skipped_compile_error}):\n{}",
        failures.len(), failures.join("\n"));
    assert_eq!(checked + skipped_compile_error, files.len());
    let _ = Path::new("");

    // Normalizer self-check (same test, no new test function): outputs
    // differing ONLY in the wall-clock overruns counter must compare
    // equal after normalization; outputs differing in motors,
    // motors_exact, reject_reasons, rejects, trap or lines must still
    // compare unequal. A missing field must not normalize.
    let base = "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"A\"],\"motors\":{\"shoulder\":\"0.50rad\"},\"motors_exact\":{\"shoulder\":\"0.5rad\"},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null}";
    let flaked = "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"A\"],\"motors\":{\"shoulder\":\"0.50rad\"},\"motors_exact\":{\"shoulder\":\"0.5rad\"},\"reject_reasons\":[],\"rejects\":0,\"overruns\":1,\"trap\":null,\"hold\":[],\"error\":null}";
    assert!(json_eq_except_overruns(base, flaked).0,
        "overruns-only difference must normalize away");
    for (label, other) in [
        ("motors", "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"A\"],\"motors\":{\"shoulder\":\"0.51rad\"},\"motors_exact\":{\"shoulder\":\"0.5rad\"},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null}"),
        ("motors_exact", "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"A\"],\"motors\":{\"shoulder\":\"0.50rad\"},\"motors_exact\":{\"shoulder\":\"0.51rad\"},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null}"),
        ("reject_reasons", "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"A\"],\"motors\":{\"shoulder\":\"0.50rad\"},\"motors_exact\":{\"shoulder\":\"0.5rad\"},\"reject_reasons\":[\"line 1: x\"],\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null}"),
        ("rejects", "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"A\"],\"motors\":{\"shoulder\":\"0.50rad\"},\"motors_exact\":{\"shoulder\":\"0.5rad\"},\"reject_reasons\":[],\"rejects\":1,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null}"),
        ("trap", "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"A\"],\"motors\":{\"shoulder\":\"0.50rad\"},\"motors_exact\":{\"shoulder\":\"0.5rad\"},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"trap\":\"line 1: boom\",\"hold\":[],\"error\":null}"),
        ("lines", "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"B\"],\"motors\":{\"shoulder\":\"0.50rad\"},\"motors_exact\":{\"shoulder\":\"0.5rad\"},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null}"),
    ] {
        assert!(!json_eq_except_overruns(base, other).0, "{label} difference must survive normalization");
        assert_ne!(normalize_overruns(base), normalize_overruns(other), "{label} difference must survive normalization");
    }
    assert!(!json_eq_except_overruns(base, "{\"schema\":1}").0, "missing overruns field must fail");
    assert_eq!(normalize_overruns("{\"schema\":1}"), None,
        "missing overruns field must fail normalization");
}

// M5 slice 1 gap: multiple reflexes. Before D81 the interpreter ran only
// the FIRST reflex and codegen mirrored that. Since D81 a robot with more
// than one reflex is a compile error, so both engines must refuse this
// program: the interpreter with compile_error (rc 2) and --compile with
// rc 2 and no generated source.
#[test]
fn multi_reflex_is_a_compile_error_in_both_engines() {
    let src = "hun 0\nrobot r {\n  joints: s: rad, e: rad\n  limits: s: -3.0rad..3.0rad, e: -3.0rad..3.0rad\n  reflex a() -> rad { deadline 0.002s\n    set s = guard(0.5rad, s)\n    return 0.0rad }\n  reflex b() -> rad { deadline 0.002s\n    set e = guard(0.9rad, e)\n    print(999)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n";
    let tmp = TestTmp::new("hun-m5-multi");
    std::fs::create_dir_all(&tmp).unwrap();
    let hun_path = tmp.join("multi.hun");
    std::fs::write(&hun_path, src).unwrap();
    let (want_oc, want_rc, want_text) = interp_outcome(src);
    assert_eq!(want_oc, "compile_error", "interp must refuse two reflexes (D81): {want_text}");
    assert_eq!(want_rc, 2);
    assert!(want_text.contains("only one reflex is supported"), "{want_text}");
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();
    let rs_path = tmp.join("multi.rs");
    let _ = std::fs::remove_file(&rs_path);
    let (crc, ctext) = run(&interp, &[&hun_path.to_string_lossy(), "--compile", &rs_path.to_string_lossy()]);
    assert_eq!(crc, 2, "--compile must refuse multi-reflex (D81): {ctext}");
    assert!(ctext.contains("only one reflex is supported"), "{ctext}");
    assert!(!rs_path.exists(), "--compile must not write source for a refused program");
}

// M5 slice 2 gap (found by manual probe 2026-12-14): compiled binaries
// ignored --rounds/--ai/--sensor values (first arg taken as file path,
// value args then rejected as unknown). The interpreter accepts flags
// in any position after the file. Differential must cover the exact
// CI invocations: pick_phases in-range (rounds=2), out-of-range
// (rounds=1, REJECT rc3), and pick with sensor present.
#[test]
fn compiled_matches_interpreter_with_cli_args() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rustc".to_string());
    let cases: &[(&str, &[&str])] = &[
        ("examples/pick_phases.hun", &["--rounds", "2", "--ai", "shoulder=0.61", "--ai", "elbow=2.35", "--ai", "grip=0.02", "--json"]),
        ("examples/pick_phases.hun", &["--rounds", "1", "--ai", "shoulder=9.9", "--json"]),
        ("examples/pick.hun", &["--rounds", "1", "--ai", "shoulder=0.5", "--sensor", "force0=9.0", "--json"]),
        ("examples/pick.hun", &["--rounds", "1", "--ai", "shoulder=0.5", "--json"]),
    ];
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();
    let tmp = TestTmp::new("hun-m5-args");
    std::fs::create_dir_all(&tmp).unwrap();
    for (idx, (file, _args)) in cases.iter().enumerate() {
        let mut full: Vec<String> = vec![file.to_string()];
        full.extend(_args.iter().map(|s| s.to_string()));
        let refs: Vec<&str> = full.iter().map(|s| s.as_str()).collect();
        let (want_rc, want_text) = run(&interp, &refs);
        let stem = format!("args{idx}");
        let rs_path = tmp.join(format!("{stem}.rs"));
        let (crc, ctext) = run(&interp, &[file, "--compile", &rs_path.to_string_lossy()]);
        assert_eq!(crc, 0, "{file} --compile: {ctext}");
        let exe_path = tmp.join(format!("{stem}.exe"));
        let r = Command::new(&rustc)
            .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
            .output().expect("rustc");
        assert!(r.status.success(), "rustc {file}: {}", String::from_utf8_lossy(&r.stderr));
        // compiled binary is invoked the same way CI invokes the interpreter
        let mut cargs: Vec<String> = vec![file.to_string()];
        cargs.extend(_args.iter().map(|s| s.to_string()));
        let crefs: Vec<&str> = cargs.iter().map(|s| s.as_str()).collect();
        let (grc, gtext) = run(&exe_path.to_string_lossy(), &crefs);
        assert_eq!(grc, want_rc, "{file} {_args:?}: rc compiled={grc} interp={want_rc}\ncompiled: {gtext}\ninterp: {want_text}");
        // Both sides are --json here: normalize the wall-clock
        // "overruns" counter on both; missing field fails.
        let want_norm = normalize_overruns(want_text.trim())
            .unwrap_or_else(|| panic!("{file} {_args:?}: interp output lacks numeric overruns field:\n{want_text}"));
        let got_norm = normalize_overruns(gtext.trim())
            .unwrap_or_else(|| panic!("{file} {_args:?}: compiled output lacks numeric overruns field:\n{gtext}"));
        assert_eq!(got_norm, want_norm, "{file} {_args:?} json mismatch (overruns normalized; interp overruns={} compiled overruns={})",
            raw_overruns(want_text.trim()).unwrap_or("<missing>"),
            raw_overruns(gtext.trim()).unwrap_or("<missing>"));
    }

    // Normalizer self-check (same test): overruns-only difference
    // compares equal; rejects or printed-line differences do not.
    // (Text-mode half lives in compiled_matches_interpreter_in_text_mode.)
    let j0 = "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"A\"],\"motors\":{},\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null}";
    let j_over = "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"A\"],\"motors\":{},\"rejects\":0,\"overruns\":3,\"trap\":null,\"hold\":[],\"error\":null}";
    assert_eq!(normalize_overruns(j0), normalize_overruns(j_over),
        "json overruns-only difference must normalize away");
    let j_rej = "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"A\"],\"motors\":{},\"rejects\":1,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null}";
    assert_ne!(normalize_overruns(j0), normalize_overruns(j_rej),
        "json rejects difference must survive normalization");
    let j_line = "{\"schema\":1,\"outcome\":\"ok\",\"lines\":[\"B\"],\"motors\":{},\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null}";
    assert_ne!(normalize_overruns(j0), normalize_overruns(j_line),
        "json printed-line difference must survive normalization");
    assert_eq!(normalize_overruns("{\"schema\":1,\"outcome\":\"ok\"}"), None,
        "missing json overruns field must fail normalization");
}

// M5 slice 2 (text mode): compiled binaries must match the interpreter
// in default human-readable mode too (stdout lines + decision token +
// stderr rejects/overruns line + exit code), not only --json. Since
// D35.7 the interpreter lists motors in JOINT DECLARATION order too, so
// text mode must now match byte-for-byte, order included.
#[test]
fn compiled_matches_interpreter_in_text_mode() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rustc".to_string());
    let cases: &[(&str, &[&str])] = &[
        ("examples/pick_phases.hun", &["--rounds", "2", "--ai", "shoulder=0.61", "--ai", "elbow=2.35", "--ai", "grip=0.02"]),
        ("examples/pick_phases.hun", &["--rounds", "1", "--ai", "shoulder=9.9"]),
        ("examples/pick.hun", &["--rounds", "1", "--ai", "shoulder=0.5"]),
        ("examples/hello.hun", &[]),
        ("adversarial/redteam-m4/20_div_runtime_zero.hun", &[]),
        ("examples/mujoco_pick.hun", &[]),
    ];
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();
    let tmp = TestTmp::new("hun-m5-text");
    std::fs::create_dir_all(&tmp).unwrap();
    for (idx, (file, _args)) in cases.iter().enumerate() {
        let mut full: Vec<String> = vec![file.to_string()];
        full.extend(_args.iter().map(|s| s.to_string()));
        let refs: Vec<&str> = full.iter().map(|s| s.as_str()).collect();
        let (want_rc, want_text) = run(&interp, &refs);
        let stem = format!("text{idx}");
        let rs_path = tmp.join(format!("{stem}.rs"));
        let (crc, ctext) = run(&interp, &[file, "--compile", &rs_path.to_string_lossy()]);
        assert_eq!(crc, 0, "{file} --compile: {ctext}");
        let exe_path = tmp.join(format!("{stem}.exe"));
        let r = Command::new(&rustc)
            .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
            .output().expect("rustc");
        assert!(r.status.success(), "rustc {file}: {}", String::from_utf8_lossy(&r.stderr));
        let (grc, gtext) = run(&exe_path.to_string_lossy(), &refs);
        assert_eq!(grc, want_rc, "{file} text rc compiled={grc} interp={want_rc}\ncompiled: {gtext}\ninterp: {want_text}");
        // D35.7 motor order stays strict. Only the wall-clock number
        // after "overruns=" on the rejects=/overruns= summary line is
        // normalized, on both sides; a side lacking that summary line
        // fails. rejects and all other lines stay byte-strict.
        let want_norm = normalize_summary_overruns(want_text.trim())
            .unwrap_or_else(|| panic!("{file}: interp output lacks 'rejects=N overruns=M' summary line:\n{want_text}"));
        let got_norm = normalize_summary_overruns(gtext.trim())
            .unwrap_or_else(|| panic!("{file}: compiled output lacks 'rejects=N overruns=M' summary line:\n{gtext}"));
        assert_eq!(got_norm, want_norm, "{file} text mismatch (incl. motor-listing order; overruns normalized)\ninterp: {want_text}\ncompiled: {gtext}");
    }

    // Normalizer self-check (same test): overruns-only difference on
    // the summary line compares equal; rejects or printed-line
    // differences do not; a missing summary line must not normalize.
    let t0 = "A\nrejects=0 overruns=0";
    let t_over = "A\nrejects=0 overruns=2";
    assert_eq!(normalize_summary_overruns(t0), normalize_summary_overruns(t_over),
        "summary overruns-only difference must normalize away");
    let t_rej = "A\nrejects=1 overruns=0";
    assert_ne!(normalize_summary_overruns(t0), normalize_summary_overruns(t_rej),
        "summary rejects difference must survive normalization");
    let t_line = "B\nrejects=0 overruns=0";
    assert_ne!(normalize_summary_overruns(t0), normalize_summary_overruns(t_line),
        "printed-line difference must survive normalization");
    assert_eq!(normalize_summary_overruns("A\nOK"), None,
        "missing summary line must fail normalization");
    assert_eq!(normalize_summary_overruns("A\nrejects=0"), None,
        "partial summary line must fail normalization");
}

// M5 slice 2 (CLI surfaces): compiled binaries must match the
// interpreter's command-line contract, not just program semantics:
//   --help/-h prints usage (exit 0), --version/-V prints the package
//   version, --check validates without executing (CHECK OK /
//   COMPILE_ERROR), --fmt reprints canonically without executing,
//   unreadable file exits 66, bad flag values exit 64, no args exit 64.
// Compile-time rejection (HIR gate) inside --check must agree too:
// a bad program is compile_error in both, with executed lines empty.
#[test]
fn compiled_matches_interpreter_cli_surfaces() {
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();
    let tmp = TestTmp::new("hun-m5-cli");
    std::fs::create_dir_all(&tmp).unwrap();
    let rs_path = tmp.join("hello.rs");
    let (crc, _) = run(&interp, &["examples/hello.hun", "--compile", &rs_path.to_string_lossy()]);
    assert_eq!(crc, 0);
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rustc".to_string());
    let exe_path = tmp.join("hello.exe");
    let r = Command::new(&rustc)
        .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
        .output().expect("rustc");
    assert!(r.status.success(), "rustc: {}", String::from_utf8_lossy(&r.stderr));
    let exe = exe_path.to_string_lossy().into_owned();

    let check = |label: &str, args: &[&str]| -> (i32, String) {
        let (irc, itext) = run(&interp, args);
        let (grc, gtext) = run(&exe, args);
        assert_eq!(grc, irc, "{label}: rc compiled={grc} interp={irc}\ncompiled: {gtext}\ninterp: {itext}");
        (grc, gtext)
    };

    // --version must track Cargo.toml (compiled binaries embed it at transpile time)
    let toml = std::fs::read_to_string("Cargo.toml").expect("Cargo.toml");
    let ver = toml.lines().find(|l| l.trim_start().starts_with("version")).expect("version")
        .split('"').nth(1).unwrap().to_string();
    let (_rc, vtext) = check("version", &["--version"]);
    assert!(vtext.contains(&format!("hun-interp {ver}")), "--version must print hun-interp {ver}, got: {vtext}");
    // --help exits 0 (full text is program-specific for compiled; check rc + first line shape)
    let (hrc, htext) = check("help", &["--help"]);
    assert_eq!(hrc, 0);
    assert!(htext.lines().next().map(|l| l.contains("HUN") || l.contains("hun")).unwrap_or(false),
        "--help first line must mention HUN: {htext}");
    // --check: validates, never executes
    let (crc2, ctext) = check("check", &["examples/hello.hun", "--check"]);
    assert_eq!(crc2, 0);
    assert!(ctext.contains("CHECK OK"), "--check must print CHECK OK: {ctext}");
    assert!(!ctext.contains("6.00J"), "--check must not execute (no program output): {ctext}");
    // --check --json: machine ok, no lines
    let (_jrc, jtext) = check("check-json", &["examples/hello.hun", "--check", "--json"]);
    assert!(jtext.contains("\"outcome\":\"ok\"") && jtext.contains("\"lines\":[]"),
        "--check --json must be ok with no lines: {jtext}");
    // Documented contract: a compiled binary is specialised to the one
    // program it was transpiled from (which passed the HIR gate at
    // --compile time, else --compile itself fails with rc2). --check on
    // it therefore validates that embedded program (always ok) and does
    // not re-gate an arbitrary other file passed as argv[0]. Gating of
    // arbitrary files remains the interpreter's job; --compile refusing
    // bad programs is covered by the corpus compile_error-agree cases.
    let (brc, btext) = run(&exe, &["examples/hello.hun", "--check", "--json"]);
    assert_eq!(brc, 0);
    assert!(btext.contains("\"outcome\":\"ok\""), "specialised --check must be ok: {btext}");
    // --fmt: canonical reprint, no execution output; round-trips identical text
    let (frc, ftext) = check("fmt", &["examples/hello.hun", "--fmt"]);
    assert_eq!(frc, 0);
    assert!(ftext.contains("hun 0") && ftext.contains("robot arm1"), "--fmt must reprint program: {ftext}");
    assert!(!ftext.contains("\nOK\n"), "--fmt must not execute: {ftext}");
    // unreadable file -> 66 (compiled binaries ignore the path content but
    // must still fail closed on a missing file, like the interpreter)
    let (mrc, _mtext) = check("missing-file", &["/nonexistent-hun-file-xyz.hun"]);
    assert_eq!(mrc, 66, "missing file must exit 66");
    // bad flag values -> 64, no args -> 64, unknown flag -> 64
    let (arc1, _) = check("bad-sensor", &["examples/hello.hun", "--sensor", "force0=abc"]);
    assert_eq!(arc1, 64);
    let (arc2, _) = check("bad-rounds", &["examples/hello.hun", "--rounds", "xyz"]);
    assert_eq!(arc2, 64);
    let (arc3, _) = check("no-args", &[]);
    assert_eq!(arc3, 64);
    let (arc4, _) = check("unknown-flag", &["examples/hello.hun", "--bogus"]);
    assert_eq!(arc4, 64);
}

// D35 follow-up regression (found after v0.5.0 by a manual codegen probe
// the frozen corpus did not cover): nested ctx calls in new builtins —
// `ctx.convert(..., ctx.sense_val(...))` — hit E0499 (double mutable
// borrow of ctx) in the GENERATED code. The fix evaluates every such
// builtin argument into a temp first. This pins compiled==interpreter
// byte-for-byte, including --ai injection and the converted-sensor path.
#[test]
fn compiled_matches_interpreter_d35_builtins_nested_ctx_calls() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rustc".to_string());
    let src = "hun 0\nrobot r {\n  joints: shoulder: rad, grip: m\n  sensors: extdeg: deg, extmm: mm\n  limits: shoulder: -3.14159rad..3.14159rad, grip: 0.0m..0.08m\n  reflex c() -> rad { deadline 0.002s\n    if present(sense extdeg) { set shoulder = guard(to_rad(sense extdeg), shoulder) }\n    if present(sense extmm) { set grip = guard(to_m(sense extmm), grip) }\n    if present(proposal_shoulder) {\n      let raw = unwrap_untrusted(proposal_shoulder)\n      if raw >= -1.0rad && raw <= 1.0rad { print(\"IN\") } else { print(\"OUT\") }\n    }\n    if present(shoulder) { print(shoulder) } else { print(\"UNSET\") }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main {\n    print(isfinite(1.0rad), isfinite(NaNrad), isfinite(infrad), isfinite(1))\n    print(to_deg(3.14159rad), to_mm(0.05m))\n    let n = NaNrad\n    print(n > 1.0rad, n != 1.0rad, n == n)\n  }\n}\n";
    let tmp = TestTmp::new("hun-m5-d35builtins");
    std::fs::create_dir_all(&tmp).unwrap();
    let hun_path = tmp.join("d35builtins.hun");
    std::fs::write(&hun_path, src).unwrap();
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();
    let (want_rc, want_text) = run(&interp, &[hun_path.to_string_lossy().as_ref(), "--json", "--ai", "shoulder=0.5"]);
    assert_eq!(want_rc, 0, "interp sanity: {want_text}");
    let rs_path = tmp.join("d35builtins.rs");
    let (crc, ctext) = run(&interp, &[hun_path.to_string_lossy().as_ref(), "--compile", rs_path.to_string_lossy().as_ref()]);
    assert_eq!(crc, 0, "--compile must succeed: {ctext}");
    let exe_path = tmp.join("d35builtins.exe");
    let r = Command::new(&rustc)
        .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
        .output().expect("rustc");
    assert!(r.status.success(),
        "generated code must compile (E0499 nested-ctx regression): {}",
        String::from_utf8_lossy(&r.stderr));
    let (grc, gtext) = run(&exe_path.to_string_lossy(),
        &[hun_path.to_string_lossy().as_ref(), "--json", "--ai", "shoulder=0.5"]);
    assert_eq!(grc, want_rc, "rc compiled={grc} interp={want_rc}");
    let (eq, wi, gc) = json_eq_except_overruns(want_text.trim(), gtext.trim());
    assert!(eq, "json mismatch (wall-clock overruns normalized; interp={} compiled={})\ninterp: {want_text}\ncompiled: {gtext}",
        wi.as_deref().unwrap_or("<missing>"), gc.as_deref().unwrap_or("<missing>"));
}
// D43.4 serial deadline differential (owner item-1d, added before any
// merge of 95f936f): the parallel corpus normalizes the wall-clock
// overruns counter because 16 workers race a 2ms deadline. Here cases
// run ONE AT A TIME and overruns is compared EXACTLY -- no
// normalization. Measured margins differ by host: on the Windows dev
// host at deadline 1ms, 200000 iterations overrun only in the
// interpreter; on a slower Linux CI runner the same case measured
// interp=10 (trap) vs compiled=2 (ok) -- compiled still faster, but
// not by enough to stay at 0. So the 200000 multi-round case is a
// documented divergence with a machine-independent shape (interp
// must trap on the streak; compiled must not exceed interp's count),
// never an exact-value assert. The decidable exact agreements are
// the light cases (never overrun either side) plus single-round
// heavy-ok at 3000000 (both overrun exactly once, inside fuel
// budget) -- both verified on Windows and on Linux CI. Fuel is a
// machine-independent divergence (deterministic budget, interp
// only); deadline overruns are wall-clock on both engines.
#[test]
fn serial_deadline_differential_overruns_match_exactly() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rustc".to_string());
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();
    let tmp = TestTmp::new("hun-m5-serial-deadline");
    std::fs::create_dir_all(&tmp).unwrap();

    // Decidable cases: exact equality, no normalization. Light bodies
    // never overrun either side; heavy-ok is a SINGLE round at
    // 3000000 (both overrun exactly once, inside fuel budget).
    // t02-light is the corpus file that flaked under parallelism.
    let cases: &[(&str, &str, &[&str])] = &[
        ("light",
         "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.001s\n    let x = 0.001rad\n    print(overruns())\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n",
         &["--rounds", "3"]),
        ("heavy-ok",
         "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.001s\n    for i in 0..<3000000 { let x = 0.001rad }\n    print(overruns())\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n",
         &["--rounds", "1"]),
        // The corpus file that flaked under parallelism (t02 shape):
        // light, deadline 2ms, main prints, reflex nearly empty.
        ("t02-light",
         "hun 0\nrobot arm1 {\n  joints: shoulder: rad, elbow: rad, grip: m\n  sensors: force0: N\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m\n  hold: keep\n  reflex control() -> rad {\n    deadline 0.002s\n    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n    }\n    return 0.0rad\n  }\n  think plan() -> dimensionless {\n    deadline 0.1s\n    propose shoulder = ai(\"pick\")\n    return 0.0\n  }\n  main {\n    print(0.75)\n  }\n}\n",
         &["--rounds", "1"]),
    ];

    for (label, src, extra) in cases {
        let stem = format!("serial-{label}");
        let hun_path = tmp.join(format!("{stem}.hun"));
        std::fs::write(&hun_path, src).unwrap();
        let mut args: Vec<String> = vec![hun_path.to_string_lossy().into_owned(), "--json".to_string()];
        args.extend(extra.iter().map(|s| s.to_string()));
        let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();

        // Sequential by construction: one case at a time, no threads.
        let (want_rc, want_text) = run(&interp, &refs);
        let rs_path = tmp.join(format!("{stem}.rs"));
        let (crc, ctext) = run(&interp, &[hun_path.to_string_lossy().as_ref(), "--compile", rs_path.to_string_lossy().as_ref()]);
        assert_eq!(crc, 0, "{label}: --compile must succeed: {ctext}");
        let exe_path = tmp.join(format!("{stem}.exe"));
        let r = Command::new(&rustc)
            .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
            .output().expect("rustc");
        assert!(r.status.success(), "{label}: rustc failed: {}", String::from_utf8_lossy(&r.stderr));
        let (grc, gtext) = run(&exe_path.to_string_lossy(), &refs);

        assert_eq!(grc, want_rc, "{label}: rc compiled={grc} interp={want_rc}\ncompiled: {gtext}\ninterp: {want_text}");
        assert_eq!(raw_overruns(want_text.trim()), raw_overruns(gtext.trim()),
            "{label}: overruns must match EXACTLY serially (interp={} compiled={})\ninterp: {want_text}\ncompiled: {gtext}",
            raw_overruns(want_text.trim()).unwrap_or("<missing>"),
            raw_overruns(gtext.trim()).unwrap_or("<missing>"));
        assert_eq!(gtext.trim(), want_text.trim(),
            "{label}: full --json must match byte-for-byte serially\ninterp: {want_text}\ncompiled: {gtext}");
    }

    // Speed-dependent case (rounds=12, deadline 1ms, 200000 iters):
    // the interpreter must trap on the 10-streak on every host. The
    // compiled binary's overrun count is host-dependent (measured: 0 on
    // the Windows dev host, 2 on a Linux CI runner, 12 on the arm64 CI
    // runner under Rust 1.100.1), so no exact value is asserted.
    //
    // D94 (owner-approved change to this frozen block, 2026-12-20): the
    // old last assert required the compiled count to be STRICTLY below
    // the interpreter's. That premise ("compiled is always faster")
    // hid a real bug: the generated code counted overruns but never kept
    // the 10-streak, so on the arm64 runner it overran 12 rounds in a
    // row and still ended `ok`. The invariant is now the safety rule
    // itself, applied to the compiled binary:
    //   - rc is 0 (ok) or 4 (trap), nothing else;
    //   - it never overruns more than the interpreter;
    //   - if its own per-round overruns contain 10 in a row, it trapped
    //     (rc 4) with the interpreter's trap reason, at exactly the 10th
    //     (overruns 10, as the interpreter);
    //   - if it did not trap, it never had 10 in a row.
    // Per-round overruns are read from the counter the reflex prints
    // each round (before that round is timed) plus the final count.
    let div_src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.001s\n    for i in 0..<200000 { let x = 0.001rad }\n    print(overruns())\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
    let div_path = tmp.join("serial-divergence.hun");
    std::fs::write(&div_path, div_src).unwrap();
    let dp = div_path.to_string_lossy().into_owned();
    let (irc, itext) = run(&interp, &[&dp, "--json", "--rounds", "12"]);
    let rs_path = tmp.join("serial-divergence.rs");
    let (crc, ctext) = run(&interp, &[&dp, "--compile", rs_path.to_string_lossy().as_ref()]);
    assert_eq!(crc, 0, "divergence case: --compile must succeed: {ctext}");
    let exe_path = tmp.join("serial-divergence.exe");
    let r = Command::new(&rustc)
        .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
        .output().expect("rustc");
    assert!(r.status.success(), "divergence case: rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    let (grc, gtext) = run(&exe_path.to_string_lossy(), &[&dp, "--json", "--rounds", "12"]);
    let i_ov: i64 = raw_overruns(itext.trim()).unwrap_or("<missing>").parse().unwrap_or(-1);
    let g_ov: i64 = raw_overruns(gtext.trim()).unwrap_or("<missing>").parse().unwrap_or(-1);
    assert_eq!(irc, 4, "interp must trap on the 10-streak at 200000 (rc={irc}): {itext}");
    assert!(grc == 0 || grc == 4,
        "compiled must be ok or streak-trap, never silent/other (rc={grc}): {gtext}");
    assert!(i_ov >= 10,
        "interp must reach the 10-streak (overruns={i_ov}): {itext}");
    assert!(g_ov >= 0 && g_ov <= i_ov,
        "compiled must not overrun more than interp (interp={i_ov}, compiled={g_ov}); a change here means the compiled binary became slower than the interpreter -- re-measure and re-document");
    // Rebuild the compiled run's per-round overrun flags. lines[0] is
    // main's print(0); lines[1..] are the counter before each round.
    let lines_field = gtext.split("\"lines\":[").nth(1).and_then(|r| r.split(']').next())
        .unwrap_or_else(|| panic!("compiled --json has no lines: {gtext}"));
    let mut counts: Vec<i64> = lines_field.split(',').skip(1)
        .map(|v| v.trim_matches('"').parse().unwrap_or_else(|_| panic!("bad counter line {v}: {gtext}")))
        .collect();
    counts.push(g_ov);
    let mut streak = 0; let mut max_streak = 0;
    for w in counts.windows(2) {
        let d = w[1] - w[0];
        assert!(d == 0 || d == 1, "counter must step by 0 or 1 per round: {gtext}");
        if d == 1 { streak += 1; max_streak = max_streak.max(streak); } else { streak = 0; }
    }
    let field = |t: &str, k: &str| t.split(&format!("\"{k}\":")).nth(1)
        .and_then(|r| r.split(",\"").next()).map(str::to_string);
    if grc == 4 {
        assert_eq!(field(&gtext, "trap"), field(&itext, "trap"),
            "compiled trap reason must equal the interpreter's\ninterp: {itext}\ncompiled: {gtext}");
        assert!(g_ov == 10 && streak == 10,
            "compiled may trap only on the 10-streak, at exactly the 10th (overruns={g_ov}, final streak={streak}): {gtext}");
    } else {
        assert!(max_streak < 10,
            "compiled reached {max_streak} consecutive overruns but did not trap (S13/S14): {gtext}");
    }
}


// D54: `return` nested in if/for inside a user fn. Before the fix the
// interpreter fell through a nested return (pick(true) -> 0.00rad and a
// motor set after the return still ran) while the transpiled binary
// returned correctly (1.00rad) -- a silent S14 divergence the corpus did
// not cover. Pins compiled == interpreter byte-for-byte on that shape.
#[test]
fn compiled_matches_interpreter_nested_fn_return() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rustc".to_string());
    let src = "hun 0\nrobot r {\n  joints: elbow: rad\n  limits: elbow: -2.5rad..2.5rad\n  fn pick(b: bool) -> rad {\n    if b { return 1.0rad }\n    return 0.0rad\n  }\n  fn first_over(t: rad) -> i32 {\n    for i in 0..<10 {\n      if 0.5rad * 1.0 > t { return i }\n    }\n    return 99\n  }\n  fn safe_move(d: rad) -> rad {\n    if d > 1.0rad { return 0.0rad }\n    set elbow = guard(2.0rad, elbow)\n    return 1.0rad\n  }\n  reflex control() -> rad { deadline 0.002s\n    print(safe_move(1.5rad))\n    return 0.0rad }\n  think plan() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    print(pick(true), pick(false), first_over(0.1rad), first_over(9.0rad))\n  }\n}\n";
    let tmp = TestTmp::new("hun-m5-d54ret");
    std::fs::create_dir_all(&tmp).unwrap();
    let hun_path = tmp.join("d54ret.hun");
    std::fs::write(&hun_path, src).unwrap();
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();
    let (want_rc, want_text) = run(&interp, &[hun_path.to_string_lossy().as_ref(), "--json", "--rounds", "2"]);
    assert_eq!(want_rc, 0, "interp sanity: {want_text}");
    assert!(want_text.contains("\"1.00rad 0.00rad 0 99\""), "interp nested return value: {want_text}");
    assert!(!want_text.contains("\"elbow\""), "no motor set after a taken nested return: {want_text}");
    let rs_path = tmp.join("d54ret.rs");
    let (crc, ctext) = run(&interp, &[hun_path.to_string_lossy().as_ref(), "--compile", rs_path.to_string_lossy().as_ref()]);
    assert_eq!(crc, 0, "--compile must succeed: {ctext}");
    let exe_path = tmp.join("d54ret.exe");
    let r = Command::new(&rustc)
        .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
        .output().expect("rustc");
    assert!(r.status.success(), "generated code must compile: {}", String::from_utf8_lossy(&r.stderr));
    let (grc, gtext) = run(&exe_path.to_string_lossy(), &[hun_path.to_string_lossy().as_ref(), "--json", "--rounds", "2"]);
    assert_eq!(grc, want_rc, "rc compiled={grc} interp={want_rc}");
    let (eq, wi, gc) = json_eq_except_overruns(want_text.trim(), gtext.trim());
    assert!(eq, "json mismatch (overruns normalized; interp={} compiled={})\ninterp: {want_text}\ncompiled: {gtext}",
        wi.as_deref().unwrap_or("<missing>"), gc.as_deref().unwrap_or("<missing>"));
}

// D55: assigning to a fn parameter is accepted by the interpreter (a
// parameter is an ordinary variable, SPEC section 7) but the generated
// Rust bound parameters immutably, so `--compile` succeeded and rustc
// then failed (E0594). Found by scripts/diff_fuzz.py.
#[test]
fn compiled_matches_interpreter_fn_param_assign() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rustc".to_string());
    let src = "hun 0\nrobot r {\n  joints: elbow: rad\n  limits: elbow: -2.5rad..2.5rad\n  fn clamp1(x: rad) -> rad {\n    if x > 1.0rad { x = 1.0rad }\n    return x\n  }\n  fn bump(x: rad, n: i32) -> rad {\n    for i in 0..<3 { if i < n { x = x + 0.25rad } }\n    return x\n  }\n  reflex control() -> rad { deadline 0.002s\n    set elbow = guard(clamp1(2.0rad), elbow)\n    return 0.0rad }\n  think plan() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    print(clamp1(0.5rad), clamp1(3.0rad), bump(0.0rad, 2))\n  }\n}\n";
    let tmp = TestTmp::new("hun-m5-d55param");
    std::fs::create_dir_all(&tmp).unwrap();
    let hun_path = tmp.join("d55param.hun");
    std::fs::write(&hun_path, src).unwrap();
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();
    let (want_rc, want_text) = run(&interp, &[hun_path.to_string_lossy().as_ref(), "--json", "--rounds", "2"]);
    assert_eq!(want_rc, 0, "interp sanity: {want_text}");
    assert!(want_text.contains("\"0.50rad 1.00rad 0.50rad\""), "interp param assignment: {want_text}");
    let rs_path = tmp.join("d55param.rs");
    let (crc, ctext) = run(&interp, &[hun_path.to_string_lossy().as_ref(), "--compile", rs_path.to_string_lossy().as_ref()]);
    assert_eq!(crc, 0, "--compile must succeed: {ctext}");
    let exe_path = tmp.join("d55param.exe");
    let r = Command::new(&rustc)
        .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
        .output().expect("rustc");
    assert!(r.status.success(), "generated code must compile: {}", String::from_utf8_lossy(&r.stderr));
    let (grc, gtext) = run(&exe_path.to_string_lossy(), &[hun_path.to_string_lossy().as_ref(), "--json", "--rounds", "2"]);
    assert_eq!(grc, want_rc, "rc compiled={grc} interp={want_rc}");
    let (eq, wi, gc) = json_eq_except_overruns(want_text.trim(), gtext.trim());
    assert!(eq, "json mismatch (overruns normalized; interp={} compiled={})\ninterp: {want_text}\ncompiled: {gtext}",
        wi.as_deref().unwrap_or("<missing>"), gc.as_deref().unwrap_or("<missing>"));
}


// ---- temporary files --------------------------------------------------
// Temporary files for these tests live in a fresh directory under
// CARGO_TARGET_TMPDIR (`<target>/tmp`), never in the system temp dir: some
// antivirus tools block executables that are run from %TEMP%. Each
// directory is unique per process and per call, so parallel test runs do
// not collide, and it is removed on drop, also when a test panics and
// unwinds. There is no fallback to the system temp dir.
struct TestTmp {
    root: std::path::PathBuf,
    path: std::path::PathBuf,
}

#[allow(dead_code)]
impl TestTmp {
    fn new(tag: &str) -> TestTmp {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let base = std::path::Path::new(env!(
            "CARGO_TARGET_TMPDIR",
            "CARGO_TARGET_TMPDIR is not set: run these tests with `cargo test` (Cargo 1.54 or later)"
        ));
        std::fs::create_dir_all(base).unwrap_or_else(|e| panic!("cannot create {}: {e}", base.display()));
        loop {
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let root = base.join(format!("{tag}-{}-{n}", std::process::id()));
            match std::fs::create_dir(&root) {
                Ok(()) => return TestTmp { path: root.clone(), root },
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create {}: {e}", root.display()),
            }
        }
    }

    /// The same directory, standing for the file `name` inside it.
    fn file(mut self, name: &str) -> TestTmp {
        self.path = self.root.join(name);
        self
    }
}

impl std::ops::Deref for TestTmp {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::path::Path> for TestTmp {
    fn as_ref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::ffi::OsStr> for TestTmp {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.path.as_os_str()
    }
}

impl Drop for TestTmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
