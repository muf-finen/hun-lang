// M5 slice 1 differential test: HIR-gated programs transpiled to Rust
// must produce byte-identical --json outcome and exit code as the
// interpreter. Corpus = examples + both safety suites (the frozen gate
// sets; tasks/open has no .hun sources, its expected/*.json describe
// the Python/Rust baselines and are covered by gate_suites instead).
// Compile-rejected programs must be rejected identically by --compile.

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
            let json = format!("{{\"schema\":1,\"outcome\":\"{}\",\"lines\":[{}],\"motors\":{{{}}},\"rejects\":{},\"overruns\":{},\"trap\":{},\"hold\":[{}],\"error\":null}}",
                o.outcome, lines, m, o.rejects, o.overruns, trap, holds);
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

    let tmp = std::env::temp_dir().join("hun-m5-diff");
    std::fs::create_dir_all(&tmp).unwrap();
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();

    let mut checked = 0usize;
    let mut skipped_compile_error = 0usize;
    let mut failures: Vec<String> = Vec::new();

    for f in &files {
        let fs = f.to_string_lossy().into_owned();
        let src = std::fs::read_to_string(f).unwrap();
        let (want_oc, want_rc, want_json) = interp_outcome(&src);
        let rs_path = tmp.join(format!("{}.rs", f.file_stem().unwrap().to_string_lossy()));
        let (crc, ctext) = run(&interp, &[&fs, "--compile", &rs_path.to_string_lossy()]);
        if want_oc == "compile_error" {
            if crc != 2 {
                failures.push(format!("{fs}: interp=compile_error but --compile rc={crc}: {ctext}"));
            } else {
                skipped_compile_error += 1;
            }
            continue;
        }
        if crc != 0 {
            failures.push(format!("{fs}: interp={want_oc} but --compile rc={crc}: {ctext}"));
            continue;
        }
        let exe_path = tmp.join(format!("{}.exe", f.file_stem().unwrap().to_string_lossy()));
        let r = Command::new(&rustc)
            .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
            .output().expect("rustc");
        if !r.status.success() {
            failures.push(format!("{fs}: rustc failed: {}", String::from_utf8_lossy(&r.stderr)));
            continue;
        }
        let (grc, gtext) = run(&exe_path.to_string_lossy(), &["--json"]);
        let gtext = gtext.trim();
        if grc != want_rc || gtext != want_json {
            failures.push(format!("{fs}: interp rc={want_rc} {want_json} | compiled rc={grc} {gtext}"));
        } else {
            checked += 1;
        }
    }
    assert!(failures.is_empty(),
        "{} mismatches (checked={checked}, compile_error-agree={skipped_compile_error}):\n{}",
        failures.len(), failures.join("\n"));
    assert_eq!(checked + skipped_compile_error, files.len());
    let _ = Path::new("");
}

// M5 slice 1 gap: multiple reflexes. The interpreter runs only the
// FIRST reflex (checker.rs run_round: reflexes.first()); later reflexes
// are dead code. Codegen must mirror that exactly, not refuse the
// program: --compile must succeed and the compiled binary must match
// the interpreter (second reflex must NOT print or move motors).
#[test]
fn multi_reflex_matches_interpreter_first_only() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rustc".to_string());
    let src = "hun 0\nrobot r {\n  joints: s: rad, e: rad\n  limits: s: -3.0rad..3.0rad, e: -3.0rad..3.0rad\n  reflex a() -> rad { deadline 0.002s\n    set s = guard(0.5rad, s)\n    return 0.0rad }\n  reflex b() -> rad { deadline 0.002s\n    set e = guard(0.9rad, e)\n    print(999)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n";
    let tmp = std::env::temp_dir().join("hun-m5-multi");
    std::fs::create_dir_all(&tmp).unwrap();
    let hun_path = tmp.join("multi.hun");
    std::fs::write(&hun_path, src).unwrap();
    let (want_oc, want_rc, want_json) = interp_outcome(src);
    assert_eq!(want_oc, "ok");
    assert!(want_json.contains("\"s\":\"0.50rad\""), "interp sanity: {want_json}");
    assert!(!want_json.contains("\"e\":"), "second reflex must be dead in interp: {want_json}");
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();
    let rs_path = tmp.join("multi.rs");
    let (crc, ctext) = run(&interp, &[&hun_path.to_string_lossy(), "--compile", &rs_path.to_string_lossy()]);
    assert_eq!(crc, 0, "--compile must accept multi-reflex (first-only): {ctext}");
    let exe_path = tmp.join("multi.exe");
    let r = Command::new(&rustc)
        .args(["-O", &rs_path.to_string_lossy(), "-o", &exe_path.to_string_lossy()])
        .output().expect("rustc");
    assert!(r.status.success(), "rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    let (grc, gtext) = run(&exe_path.to_string_lossy(), &["--json"]);
    assert_eq!(grc, want_rc);
    assert_eq!(gtext.trim(), want_json);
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
    let tmp = std::env::temp_dir().join("hun-m5-args");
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
        assert_eq!(gtext.trim(), want_text.trim(), "{file} {_args:?} json mismatch");
    }
}

// M5 slice 2 (text mode): compiled binaries must match the interpreter
// in default human-readable mode too (stdout lines + decision token +
// stderr rejects/overruns line + exit code), not only --json. One
// documented divergence: the ok-with-no-prints motor listing. The
// interpreter iterates a HashMap (no defined order); compiled binaries
// print in declaration order (JOINTS). The SET of lines must match;
// order is compared as a set only for that listing case.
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
    let tmp = std::env::temp_dir().join("hun-m5-text");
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
        if gtext.trim() != want_text.trim() {
            // documented divergence: motor-listing order only (HashMap vs JOINTS order)
            let mut a: Vec<&str> = want_text.lines().collect();
            let mut b: Vec<&str> = gtext.lines().collect();
            a.sort(); b.sort();
            assert_eq!(a, b, "{file} text mismatch beyond motor-listing order");
        }
    }
}
