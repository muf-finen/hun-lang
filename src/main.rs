//! HUN v0.2 command-line interpreter (lexer/parser/checker/interpreter only).
//! Usage: hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]... [--json]
//!        hun --version | hun --help
//! Exit codes: 0 = ran (value), 2 = compile_error, 3 = reject-only run, 4 = trap.
//! Default stdout ends with the decision token (SPEC §10):
//! value line(s), then one of OK / REJECT / TRAP / COMPILE_ERROR.
//! With --json, stdout is a single JSON object instead (schema v1, see README):
//! {"schema":1,"outcome":"ok|reject|trap|compile_error","lines":[...],
//!  "motors":{joint:"0.50rad",...},"rejects":N,"overruns":N,
//!  "trap":null|"...","hold":[...],"error":null|"..."} — exit codes unchanged.

use hun_interp::checker::{check_program, Interp};
use hun_interp::parser::{self, parse};
use std::collections::HashMap;

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn print_json(outcome: &str, lines: &[String], motors: &HashMap<String, f64>,
              prog_ok: Option<&parser::Program>, rejects: u64, overruns: u64,
              trap: Option<&str>, hold: &[String], error: Option<&str>, rc: i32) -> ! {
    let mut keys: Vec<&String> = motors.keys().collect();
    keys.sort();
    let motor_parts: Vec<String> = keys.iter().map(|k| {
        let u = prog_ok.and_then(|p| p.robot.joints.iter().find(|(n, _)| n == *k).map(|(_, u)| u.as_str())).unwrap_or("");
        format!("\"{}\":\"{:.2}{}\"", json_escape(k), motors[*k], json_escape(u))
    }).collect();
    let lines_json: Vec<String> = lines.iter().map(|l| format!("\"{}\"", json_escape(l))).collect();
    let hold_json: Vec<String> = hold.iter().map(|l| format!("\"{}\"", json_escape(l))).collect();
    let trap_json = trap.map(|t| format!("\"{}\"", json_escape(t))).unwrap_or_else(|| "null".into());
    let err_json = error.map(|t| format!("\"{}\"", json_escape(t))).unwrap_or_else(|| "null".into());
    println!(
        "{{\"schema\":1,\"outcome\":\"{}\",\"lines\":[{}],\"motors\":{{{}}},\"rejects\":{},\"overruns\":{},\"trap\":{},\"hold\":[{}],\"error\":{}}}",
        outcome, lines_json.join(","), motor_parts.join(","),
        rejects, overruns, trap_json, hold_json.join(","), err_json
    );
    std::process::exit(rc);
}

fn print_help() {
    println!("HUN interpreter v{} (lexer/parser/checker/interpreter, Rust std only, no LLVM)", env!("CARGO_PKG_VERSION"));
    println!();
    println!("USAGE");
    println!("  hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]... [--json]");
    println!("  hun --help | --version");
    println!();
    println!("OPTIONS");
    println!("  --rounds N       reflex/think rounds after main (default 1)");
    println!("  --sensor K=V     sensor reading for this run (repeatable; V may be nan/inf)");
    println!("  --ai JOINT=V     untrusted AI proposal value for JOINT (repeatable)");
    println!("  --json           single JSON object on stdout (schema v1; exit codes unchanged)");
    println!("  --help, -h       show this help");
    println!("  --version, -V    show version");
    println!();
    println!("EXIT CODES");
    println!("  0 ok   2 compile_error   3 reject   4 trap   64 usage   66 cannot read file");
    println!();
    println!("EXAMPLES");
    println!("  hun examples/hello.hun");
    println!("  hun examples/pick.hun --rounds 1 --ai shoulder=0.5");
    println!("  hun examples/pick_phases.hun --rounds 1 --ai shoulder=9.9   # REJECT (rc=3)");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // All work runs on a worker with an explicit 64 MiB stack: the main
    // thread's stack (1 MiB on Windows) overflows on allowed-size operator
    // chains in debug builds. See `run_source` in the library (D14).
    let handle = std::thread::Builder::new()
        .name("hun-main".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(move || main_inner(args))
        .expect("spawn hun-main worker");
    handle.join().expect("hun-main worker panicked");
}

fn main_inner(args: Vec<String>) {
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        print_help();
        return;
    }
    if args.len() == 1 && (args[0] == "--version" || args[0] == "-V") {
        println!("hun-interp {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.is_empty() {
        eprintln!("usage: hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]... [--json]");
        eprintln!("try: hun --help");
        std::process::exit(64);
    }
    let file = &args[0];
    let mut rounds: usize = 1;
    let mut json_mode = false;
    let mut sensors: HashMap<String, f64> = HashMap::new();
    // B72: an unparseable numeric flag value is a usage error (exit 64),
    // never a silent drop/default — a dropped sensor looks exactly like a
    // missing sensor downstream, and a dropped --ai value used to become
    // a fake 0.0 proposal. `nan`/`inf` spellings stay valid (documented).
    fn usage_exit(flag: &str, val: &str) -> ! {
        eprintln!("hun: bad value for {flag}: '{val}' (expected a bare number, or nan/inf)");
        eprintln!("try: hun --help");
        std::process::exit(64);
    }
    fn parse_coll_value(flag: &str, v: &str) -> f64 {
        if v == "nan" { return f64::NAN; }
        if v == "inf" { return f64::INFINITY; }
        match v.parse::<f64>() {
            // B72 review nit: std saturates overflow (1e999 -> inf) instead of
            // erroring; an absurd magnitude must fail closed like any other
            // bad value, not silently become infinity.
            Ok(x) if x.is_finite() => x,
            _ => usage_exit(flag, v),
        }
    }
    fn parse_kv(flag: &str, kv: &str) -> (String, f64) {
        match kv.split_once('=') {
            // B72 review nit: empty/blank keys insert unreachable entries
            // silently — reject them like any other bad value.
            Some((k, v)) if !k.trim().is_empty() => (k.to_string(), parse_coll_value(flag, v)),
            _ => usage_exit(flag, kv),
        }
    }
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => { json_mode = true; i += 1; }
            "--rounds" => {
                let v = match args.get(i + 1) {
                    Some(v) => v.clone(),
                    None => usage_exit("--rounds", "<missing>"),
                };
                rounds = match v.parse::<usize>() {
                    Ok(n) => n,
                    Err(_) => usage_exit("--rounds", &v),
                };
                i += 2;
            }
            "--sensor" => {
                let kv = match args.get(i + 1) {
                    Some(v) => v.clone(),
                    None => usage_exit("--sensor", "<missing>"),
                };
                let (k, x) = parse_kv("--sensor", &kv);
                sensors.insert(k, x);
                i += 2;
            }
            "--ai" => {
                let kv = match args.get(i + 1) {
                    Some(v) => v.clone(),
                    None => usage_exit("--ai", "<missing>"),
                };
                let (k, x) = parse_kv("--ai", &kv);
                sensors.insert(format!("ai:{k}"), x);
                i += 2;
            }
            other => { eprintln!("unknown arg '{other}'"); std::process::exit(64); }
        }
    }

    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => { eprintln!("cannot read {file}: {e}"); std::process::exit(66); }
    };

    let prog = match parse(&src) {
        Ok(p) => p,
        Err(e) => {
            if json_mode { print_json("compile_error", &[], &HashMap::new(), None, 0, 0, None, &[], Some(&e), 2); }
            println!("COMPILE_ERROR"); eprintln!("{e}"); std::process::exit(2);
        }
    };
    // B23: AST checker removed from pipeline (see lib.rs run_source)
    // — HIR is the only compile gate in the CLI too.
    {
        let hir = hun_interp::hir::lower(&prog.robot);
        let violations = hun_interp::hir::effect_violations(&hir);
        if let Some(first) = violations.first() {
            let msg = format!("HIR effect check: {first}");
            if json_mode { print_json("compile_error", &[], &HashMap::new(), None, 0, 0, None, &[], Some(&msg), 2); }
            println!("COMPILE_ERROR");
            eprintln!("{msg}");
            std::process::exit(2);
        }
    }

    let mut interp = Interp::new(&prog.robot);
    interp.sensors = sensors;
    interp.run_main();
    for _ in 0..rounds {
        if !interp.alive { break; }
        interp.run_round();
    }

    if !interp.alive {
        if json_mode {
            print_json("trap", &interp.out, interp.motors_ref(), Some(&prog), interp.rejects, interp.overruns,
                       interp.trap_msg.as_deref(), &interp.hold_log, None, 4);
        }
        for h in &interp.hold_log { println!("{h}"); }
        println!("TRAP");
        if let Some(m) = &interp.trap_msg { eprintln!("trap: {m}"); }
        eprintln!("rejects={} overruns={}", interp.rejects, interp.overruns);
        std::process::exit(4);
    }
    if interp.rejects > 0 {
        if json_mode {
            print_json("reject", &interp.out, interp.motors_ref(), Some(&prog), interp.rejects, interp.overruns,
                       None, &interp.hold_log, None, 3);
        }
        for line in &interp.out { println!("{line}"); }
        println!("REJECT");
        eprintln!("rejects={} overruns={}", interp.rejects, interp.overruns);
        std::process::exit(3);
    }
    if json_mode {
        print_json("ok", &interp.out, interp.motors_ref(), Some(&prog), interp.rejects, interp.overruns,
                   None, &interp.hold_log, None, 0);
    }
    for line in &interp.out { println!("{line}"); }
    if interp.out.is_empty() {
        // Ran cleanly but printed nothing: motors state is the observable.
        for (j, v) in interp.motors_ref().iter() {
            let u = prog.robot.joints.iter().find(|(n, _)| n == j).map(|(_, u)| u.as_str()).unwrap_or("");
            println!("{}={v:.2}{u}", j);
        }
    }
    println!("OK");
    eprintln!("rejects={} overruns={}", interp.rejects, interp.overruns);
}

#[cfg(test)]
mod tests {
    // B59: --version/--help must track Cargo.toml. The binary prints
    // env!("CARGO_PKG_VERSION"); this test independently re-reads
    // Cargo.toml's [package] version and asserts the macro agrees, so a
    // future hardcoded literal drifting from Cargo.toml fails here.
    #[test]
    fn version_matches_cargo_toml() {
        let toml = std::fs::read_to_string("Cargo.toml").expect("Cargo.toml");
        let mut in_pkg = false;
        let mut found: Option<String> = None;
        for line in toml.lines() {
            let l = line.trim();
            if l.starts_with('[') { in_pkg = l == "[package]"; continue; }
            if in_pkg {
                if let Some(rest) = l.strip_prefix("version") {
                    let rest = rest.trim_start_matches([' ', '=']);
                    let v = rest.trim().trim_matches('"');
                    if !v.is_empty() { found = Some(v.to_string()); break; }
                }
            }
        }
        let v = found.expect("version in [package]");
        assert_eq!(env!("CARGO_PKG_VERSION"), v,
            "binary version must come from Cargo.toml ({v}), not a hardcoded literal");
    }

    // B72 (measured gap from B71 o14): an unparseable --sensor/--ai/--rounds
    // value must fail closed with exit 64 and a message naming the flag —
    // never silently drop the value (which looks exactly like "the sensor
    // is missing" downstream). Valid forms (bare f64, signed, exponent,
    // nan/inf spellings already documented) must keep working.
    fn run_cli(args: &[&str]) -> (i32, String) {
        // Prefer the cargo-provided path; fall back to the debug build that
        // `cargo test` just produced (same convention other tests here use).
        let exe = std::env::var("CARGO_BIN_EXE_hun-interp").unwrap_or_else(|_| {
            let p = std::path::Path::new("target/debug/hun-interp.exe");
            if p.exists() { p.to_string_lossy().into_owned() }
            else { "target/debug/hun-interp".to_string() }
        });
        let out = std::process::Command::new(exe)
            .args(args)
            .output()
            .expect("run hun-interp");
        let code = out.status.code().unwrap_or(-1);
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        (code, text)
    }

    #[test]
    fn cli_bad_numeric_values_fail_closed() {
        let prog = "examples/hello.hun";
        // unit-suffixed value is the B71 case: must NOT be silently dropped
        let (code, text) = run_cli(&[prog, "--sensor", "force0=3.0N"]);
        assert_eq!(code, 64, "--sensor with unit suffix must exit 64, got {code}: {text}");
        assert!(text.contains("--sensor"), "error must name the flag: {text}");
        // garbage ai value must not become a silent 0.0 proposal (B58 mirror)
        let (code, text) = run_cli(&[prog, "--ai", "shoulder=abc"]);
        assert_eq!(code, 64, "--ai garbage must exit 64, got {code}: {text}");
        assert!(text.contains("--ai"), "error must name the flag: {text}");
        // garbage rounds must not silently become 1
        let (code, text) = run_cli(&[prog, "--rounds", "xyz"]);
        assert_eq!(code, 64, "--rounds garbage must exit 64, got {code}: {text}");
        assert!(text.contains("--rounds"), "error must name the flag: {text}");
        // missing value after flag is a usage error, not a silent default
        let (code, text) = run_cli(&[prog, "--sensor"]);
        assert_eq!(code, 64, "dangling --sensor must exit 64, got {code}: {text}");
        assert!(text.contains("--sensor"), "error must name the flag: {text}");
        // B72 review nits: empty key, dangling --ai/--rounds, overflow saturation
        for (flag_args, flag) in [
            (vec![prog, "--sensor", "=5"], "--sensor"),
            (vec![prog, "--ai", "=5"], "--ai"),
            (vec![prog, "--ai"], "--ai"),
            (vec![prog, "--rounds"], "--rounds"),
            (vec![prog, "--sensor", "force0=1e999"], "--sensor"),
            (vec![prog, "--ai", "shoulder=1e999"], "--ai"),
            (vec![prog, "--sensor", "k5"], "--sensor"),
        ] {
            let (code, text) = run_cli(&flag_args);
            assert_eq!(code, 64, "{flag_args:?} must exit 64, got {code}: {text}");
            assert!(text.contains(flag), "error must name {flag}: {text}");
        }
        // valid forms still work end-to-end
        for args in [
            vec![prog, "--sensor", "force0=3.0"],
            vec![prog, "--sensor", "force0=-2.5e1"],
            vec![prog, "--sensor", "force0=nan"],
            vec![prog, "--ai", "shoulder=0.5"],
            vec![prog, "--rounds", "2"],
        ] {
            let (code, text) = run_cli(&args);
            assert_eq!(code, 0, "valid form {args:?} must run ok, got {code}: {text}");
        }
    }
}
