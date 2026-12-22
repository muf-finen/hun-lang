//! HUN v0.2 command-line interpreter (lexer/parser/checker/interpreter only).
//! Usage: hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]... [--json]
//!        hun policy check <file.toml> | hun policy compile <file.toml> -o <out.hun>
//!        hun --version | hun --help
//! Exit codes: 0 = ran (value), 2 = compile_error, 3 = reject-only run, 4 = trap.
//! Default stdout ends with the decision token (SPEC §10):
//! value line(s), then one of OK / REJECT / TRAP / COMPILE_ERROR.
//! With --json, stdout is a single JSON object instead (schema v1, see README):
//! {"schema":1,"outcome":"ok|reject|trap|compile_error","lines":[...],
//!  "motors":{joint:"0.50rad",...},"rejects":N,"overruns":N,
//!  "trap":null|"...","hold":[...],"error":null|"..."} — exit codes unchanged.

mod policy;

use hun_interp::checker::Interp;
use hun_interp::parser::{self, parse};
use std::collections::HashMap;

/// D35.7: joint names present in `motors`, in declaration order.
fn motor_listing_ordered(prog: &parser::Program, motors: &HashMap<String, f64>) -> Vec<String> {
    prog.robot
        .joints
        .iter()
        .map(|(n, _)| n.clone())
        .filter(|n| motors.contains_key(n))
        .collect()
}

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

fn print_json_motors_exact(motors: &HashMap<String, f64>, prog_ok: Option<&parser::Program>) -> Vec<String> {
    let mut keys: Vec<&String> = motors.keys().collect();
    keys.sort();
    keys.iter().map(|k| {
        let u = prog_ok.and_then(|p| p.robot.joints.iter().find(|(n, _)| n == *k).map(|(_, u)| u.as_str())).unwrap_or("");
        format!("\"{}\":\"{}{}\"", json_escape(k), hun_interp::format_exact(motors[*k], u), "")
    }).collect()
}

// One argument per JSON field of the reply; grouping them is a refactor, not a lint fix.
#[allow(clippy::too_many_arguments)]
fn print_json(outcome: &str, lines: &[String], motors: &HashMap<String, f64>,
              prog_ok: Option<&parser::Program>, rejects: u64, overruns: u64,
              trap: Option<&str>, hold: &[String], error: Option<&str>, rc: i32) -> ! {
    print_json_full(outcome, lines, motors, prog_ok, rejects, overruns, trap, hold, error, rc, &[])
}

// One argument per JSON field of the reply; grouping them is a refactor, not a lint fix.
#[allow(clippy::too_many_arguments)]
fn print_json_full(outcome: &str, lines: &[String], motors: &HashMap<String, f64>,
              prog_ok: Option<&parser::Program>, rejects: u64, overruns: u64,
              trap: Option<&str>, hold: &[String], error: Option<&str>, rc: i32, reject_reasons: &[String]) -> ! {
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
    let exact_parts = print_json_motors_exact(motors, prog_ok);
    let reasons_json: Vec<String> = reject_reasons.iter().map(|l| format!("\"{}\"", json_escape(l))).collect();
    println!(
        "{{\"schema\":1,\"outcome\":\"{}\",\"lines\":[{}],\"motors\":{{{}}},\"motors_exact\":{{{}}},\"reject_reasons\":[{}],\"rejects\":{},\"overruns\":{},\"trap\":{},\"hold\":[{}],\"error\":{}}}",
        outcome, lines_json.join(","), motor_parts.join(","), exact_parts.join(","), reasons_json.join(","),
        rejects, overruns, trap_json, hold_json.join(","), err_json
    );
    std::process::exit(rc);
}

fn print_help() {
    println!("HUN interpreter v{} (lexer/parser/checker/interpreter, Rust std only, no LLVM)", env!("CARGO_PKG_VERSION"));
    println!();
    println!("USAGE");
    println!("  hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]... [--json] [--check]");
    println!("  hun policy check <file.toml>                 check a safety policy file");
    println!("  hun policy compile <file.toml> -o <out.hun>  write the HUN program that enforces it");
    println!("  hun --help | --version");
    println!();
    println!("OPTIONS");
    println!("  --rounds N       reflex/think rounds after main (default 1)");
    println!("  --sensor K=V     sensor reading for this run (repeatable; V may be nan/inf/-inf: missing)");
    println!("  --ai JOINT=V     untrusted AI proposal value for JOINT (repeatable; nan/inf/-inf: rejected at guard)");
    println!("  --json           single JSON object on stdout (schema v1; exit codes unchanged)
  --check          validate only (parse+HIR gate); never executes the program
  --fmt            reprint the program in canonical form; never executes it");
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
    println!("  hun policy compile examples/policy/pick_arm.toml -o target/pick_arm.hun");
}

/// The file as text, or exit 66. `kind` names it in the UTF-8 message.
fn read_source(file: &str, kind: &str) -> String {
    match std::fs::read(file) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(s) => s,
            // Still exit 66 (cannot read), but say where the file stops
            // being UTF-8 instead of only "stream did not contain valid UTF-8".
            Err(e) => {
                let at = e.utf8_error().valid_up_to();
                let line = e.as_bytes()[..at].iter().filter(|&&b| b == b'\n').count() + 1;
                eprintln!("cannot read {file}: not valid UTF-8 at byte {at} (line {line}); {kind} must be UTF-8");
                std::process::exit(66);
            }
        },
        Err(e) => { eprintln!("cannot read {file}: {e}"); std::process::exit(66); }
    }
}

/// `hun policy check <file.toml>` and `hun policy compile <file.toml> -o
/// <out.hun>` (D97). Same output and exit codes as `--check` and `--compile`.
fn policy_command(args: &[String]) {
    let usage = |problem: &str| -> ! {
        eprintln!("hun policy: {problem}");
        eprintln!("usage: hun policy check <file.toml>");
        eprintln!("       hun policy compile <file.toml> -o <out.hun>");
        std::process::exit(64);
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (file, out) = match args[..] {
        ["check", file] if !file.starts_with('-') => (file, None),
        ["compile", file, "-o", out] | ["compile", "-o", out, file] if !file.starts_with('-') => (file, Some(out)),
        ["check", ..] => usage("check takes one policy file"),
        ["compile", ..] => usage("compile takes one policy file and -o with the file to write"),
        [other, ..] => usage(&format!("unknown command '{other}'")),
        [] => usage("expected check or compile"),
    };
    if let Some(out) = out {
        if let (Ok(a), Ok(b)) = (std::fs::canonicalize(file), std::fs::canonicalize(out)) {
            if a == b { usage("the program would replace the policy file; choose another name for -o"); }
        }
    }
    let dir = std::path::Path::new(file).parent().unwrap_or(std::path::Path::new("."));
    let program = match policy::compile(&read_source(file, "policy files"), dir) {
        Ok(program) => program,
        Err(e) => {
            println!("COMPILE_ERROR");
            eprintln!("{file}: {e}");
            std::process::exit(2);
        }
    };
    let Some(out) = out else {
        println!("CHECK OK");
        // D102: with keep-out zones, say what the check will do (reach per
        // joint, intervals, work units). Diagnostics only: nothing here is
        // read by the engine.
        if let Ok(Some(kin)) = hun_interp::keepout::Kin::from_source(&program) {
            for line in kin.diagnostics() {
                println!("{line}");
            }
        }
        return;
    };
    if let Err(e) = std::fs::write(out, program) {
        eprintln!("cannot write {out}: {e}");
        std::process::exit(66);
    }
    println!("COMPILED {out}");
}

fn main() {
    // A-30 (IF-13): `std::env::args` panics on an argument that is not
    // UTF-8 (exit 101). Read them as OS strings and make that a usage
    // error instead.
    let args: Vec<String> = match std::env::args_os().skip(1).map(|a| a.into_string()).collect::<Result<_, _>>() {
        Ok(a) => a,
        Err(bad) => {
            eprintln!("hun: argument is not valid UTF-8: {}", bad.to_string_lossy());
            eprintln!("try: hun --help");
            std::process::exit(64);
        }
    };
    // All work runs on a worker with an explicit 64 MiB stack: the main
    // thread's stack (1 MiB on Windows) overflows on allowed-size operator
    // chains in debug builds. See `run_source` in the library (D14).
    let handle = std::thread::Builder::new()
        .name("hun-main".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(move || main_inner(args))
        .expect("spawn hun-main worker");
    // A panic on the worker (its message is already on stderr) keeps Rust's
    // exit code 101; say so in one line instead of a second panic message.
    if handle.join().is_err() {
        eprintln!("hun: internal error: the interpreter panicked (see the message above) and stopped with exit code 101. \
                   If stdout was not closed early, this is a bug: please report it.");
        std::process::exit(101);
    }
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
    // A program in a file named `policy` still runs as `./policy`.
    if args[0] == "policy" {
        return policy_command(&args[1..]);
    }
    let file = &args[0];
    let mut rounds: usize = 1;
    let mut json_mode = false;
    let mut check_mode = false;
    let mut fmt_mode = false;
    let mut compile_out: Option<String> = None;
    let mut sensors: HashMap<String, f64> = HashMap::new();
    // Keys that came from --ai (as `ai:<joint>`), so a name error names
    // the flag the user typed.
    let mut cli_ai_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    // B72: an unparseable numeric flag value is a usage error (exit 64),
    // never a silent drop/default — a dropped sensor looks exactly like a
    // missing sensor downstream, and a dropped --ai value used to become
    // a fake 0.0 proposal. `nan`/`inf`/`-inf` spellings stay valid (documented).
    fn usage_exit(flag: &str, val: &str) -> ! {
        let expected = if flag == "--rounds" { "a whole number, 0 or more" } else { "a bare number, or nan/inf/-inf" };
        eprintln!("hun: bad value for {flag}: '{val}' (expected {expected})");
        eprintln!("try: hun --help");
        std::process::exit(64);
    }
    fn usage_twice(flag: &str, name: &str) -> ! {
        eprintln!("hun: {flag} '{name}' given twice (D85: each name once)");
        eprintln!("try: hun --help");
        std::process::exit(64);
    }
    fn parse_coll_value(flag: &str, v: &str) -> f64 {
        if v == "nan" { return f64::NAN; }
        if v == "inf" { return f64::INFINITY; }
        // A-30 (IF-13): the C ABI and the help text take -inf too.
        if v == "-inf" { return f64::NEG_INFINITY; }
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
            // B82 (Phase D): --check = parse + HIR gate only, never execute.
            "--check" => { check_mode = true; i += 1; }
            // M5 slice 1: transpile to self-contained Rust (no LLVM).
            "--compile" => {
                let v = match args.get(i + 1) {
                    Some(v) => v.clone(),
                    None => usage_exit("--compile", "<missing>"),
                };
                compile_out = Some(v);
                i += 2;
            }
            // B84 (Phase D): --fmt reprints the parsed program canonically.
            "--fmt" => { fmt_mode = true; i += 1; }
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
                // D85: a name given twice is a usage error, not last-wins.
                if sensors.contains_key(&k) { usage_twice("--sensor", &k); }
                sensors.insert(k, x);
                i += 2;
            }
            "--ai" => {
                let kv = match args.get(i + 1) {
                    Some(v) => v.clone(),
                    None => usage_exit("--ai", "<missing>"),
                };
                let (k, x) = parse_kv("--ai", &kv);
                if sensors.contains_key(&format!("ai:{k}")) { usage_twice("--ai", &k); }
                cli_ai_keys.insert(format!("ai:{k}"));
                sensors.insert(format!("ai:{k}"), x);
                i += 2;
            }
            other => { eprintln!("unknown arg '{other}'"); std::process::exit(64); }
        }
    }

    let src = read_source(file, "HUN source files");

    let prog = match parse(&src) {
        Ok(p) => p,
        Err(e) => {
            if json_mode { print_json("compile_error", &[], &HashMap::new(), None, 0, 0, None, &[], Some(&e), 2); }
            println!("COMPILE_ERROR"); eprintln!("{}", hun_interp::with_hint(&e)); std::process::exit(2);
        }
    };
    // B23: AST checker removed from pipeline (see lib.rs run_source)
    // — HIR is the only compile gate in the CLI too.
    {
        let hir = hun_interp::hir::lower(&prog.robot);
        let violations = hun_interp::hir::effect_violations(&hir);
        if let Some(first) = violations.first() {
            let msg = hun_interp::with_hint(&format!("HIR effect check: {first}"));
            if json_mode { print_json("compile_error", &[], &HashMap::new(), None, 0, 0, None, &[], Some(&msg), 2); }
            println!("COMPILE_ERROR");
            eprintln!("{msg}");
            std::process::exit(2);
        }
    }

    if let Some(out_path) = &compile_out {
        // M5 slice 1: HIR gate above already passed (same verdict as the
        // interpreter). Refuse anything outside the slice as compile_error.
        let hir = hun_interp::hir::lower(&prog.robot);
        match hun_interp::codegen::transpile(&hir) {
            Ok(rs) => {
                if let Err(e) = std::fs::write(out_path, rs) {
                    eprintln!("cannot write {out_path}: {e}");
                    std::process::exit(66);
                }
                println!("COMPILED {out_path}");
                return;
            }
            Err(msg) => {
                if json_mode {
                    print_json("compile_error", &[], &HashMap::new(), None, 0, 0, None, &[], Some(&msg), 2);
                }
                println!("COMPILE_ERROR");
                eprintln!("{msg}");
                std::process::exit(2);
            }
        }
    }
    if fmt_mode {
        // B84: reprint only — never execute, never gate-check beyond parse.
        print!("{}", hun_interp::parser::format_program(&prog));
        return;
    }
    if check_mode {
        // B82: stop after the compile gate — no Interp, no execution.
        // H-17: the object a run that set nothing would print, plus a last
        // field `check_only` (only here), so a consumer can tell that the
        // program was validated, not run. `outcome` and the exit code stay.
        if json_mode {
            println!("{{\"schema\":1,\"outcome\":\"ok\",\"lines\":[],\"motors\":{{}},\"motors_exact\":{{}},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null,\"check_only\":true}}");
            return;
        }
        println!("CHECK OK");
        return;
    }
    // D85: an --ai name that is no joint, or a --sensor name that is no
    // sensor (nor the legacy `ai:<joint>` key), is reported on stderr; the
    // run goes on, as the program cannot read it. Before D85 it was not
    // reported at all. The compiled binary prints the same line.
    {
        use hun_interp::inputs::{name_known, InputKind};
        let joints: Vec<String> = prog.robot.joints.iter().map(|(n, _)| n.clone()).collect();
        let sensor_names: Vec<String> = prog.robot.sensors.iter().map(|(n, _)| n.clone()).collect();
        let mut keys: Vec<&String> = sensors.keys().collect();
        keys.sort();
        for k in keys {
            let (flag, name, kind, what) = match k.strip_prefix("ai:") {
                Some(j) if !sensor_names.contains(k) && cli_ai_keys.contains(k) => ("--ai", j, InputKind::Joints, "joint"),
                _ => ("--sensor", k.as_str(), InputKind::Sensors, "sensor"),
            };
            if !name_known(name, kind, &joints, &sensor_names) {
                eprintln!("hun: warning: {flag} '{name}': the program declares no {what} with that name (D85)");
            }
        }
    }
    let mut interp = Interp::new(&prog.robot);
    // D76: a `--sensor s=nan` or `=inf` reading is Missing, as through
    // the typed API and the C ABI.
    interp.sensors = hun_interp::finite_sensor_readings(&sensors);
    interp.run_main();
    for _ in 0..rounds {
        if !interp.alive { break; }
        interp.run_round();
    }

    if !interp.alive {
        if json_mode {
            print_json_full("trap", &interp.out, interp.motors_ref(), Some(&prog), interp.rejects, interp.overruns,
                       interp.trap_msg.as_deref(), &interp.hold_log, None, 4, &interp.reject_reasons);
        }
        for h in &interp.hold_log { println!("{h}"); }
        println!("TRAP");
        if let Some(m) = &interp.trap_msg { eprintln!("trap: {m}"); }
        eprintln!("rejects={} overruns={}", interp.rejects, interp.overruns);
        std::process::exit(4);
    }
    if interp.rejects > 0 {
        if json_mode {
            print_json_full("reject", &interp.out, interp.motors_ref(), Some(&prog), interp.rejects, interp.overruns,
                       None, &interp.hold_log, None, 3, &interp.reject_reasons);
        }
        for line in &interp.out { println!("{line}"); }
        for r in &interp.reject_reasons { println!("REJECT_REASON {r}"); }
        // D87: the HOLD lines that --json reports in `hold`.
        for h in &interp.hold_log { println!("{h}"); }
        println!("REJECT");
        eprintln!("rejects={} overruns={}", interp.rejects, interp.overruns);
        std::process::exit(3);
    }
    if json_mode {
        print_json_full("ok", &interp.out, interp.motors_ref(), Some(&prog), interp.rejects, interp.overruns,
                   None, &interp.hold_log, None, 0, &interp.reject_reasons);
    }
    for line in &interp.out { println!("{line}"); }
    if interp.out.is_empty() {
        // D35.7: declaration order, never HashMap iteration order.
        for j in motor_listing_ordered(&prog, interp.motors_ref()) {
            let u = prog.robot.joints.iter().find(|(n, _)| n == &j).map(|(_, u)| u.as_str()).unwrap_or("");
            println!("{}={}{u}", j, hun_interp::format_exact(interp.motors_ref()[&j], ""));
        }
    }
    // D87: an `ok` run can still carry MULTI_SET reasons and HOLD lines
    // (a missing sensor); text mode shows them as --json does.
    for r in &interp.reject_reasons { println!("REJECT_REASON {r}"); }
    for h in &interp.hold_log { println!("{h}"); }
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
}
