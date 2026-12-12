//! HUN v0.1 command-line interpreter (lexer/parser/checker/interpreter only).
//! Usage: hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]...
//! Exit codes: 0 = ran (value), 2 = compile_error, 3 = reject-only run, 4 = trap.
//! Final line is always the decision token (SPEC §10): value line(s), then one of
//! OK / REJECT / TRAP / COMPILE_ERROR. (Tests compare stdout lines exactly.)

mod checker;
mod lexer;
mod parser;

use checker::{check_program, Interp};
use parser::parse;
use std::collections::HashMap;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]...");
        std::process::exit(64);
    }
    let file = &args[0];
    let mut rounds: usize = 1;
    let mut sensors: HashMap<String, f64> = HashMap::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--rounds" => {
                rounds = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(1);
                i += 2;
            }
            "--sensor" => {
                if let Some(kv) = args.get(i + 1) {
                    if let Some((k, v)) = kv.split_once('=') {
                        if let Ok(x) = v.parse::<f64>() { sensors.insert(k.into(), x); }
                        else if v == "nan" { sensors.insert(k.into(), f64::NAN); }
                        else if v == "inf" { sensors.insert(k.into(), f64::INFINITY); }
                    }
                }
                i += 2;
            }
            "--ai" => {
                if let Some(kv) = args.get(i + 1) {
                    if let Some((k, v)) = kv.split_once('=') {
                        let x: f64 = if v == "nan" { f64::NAN } else if v == "inf" { f64::INFINITY } else { v.parse().unwrap_or(0.0) };
                        sensors.insert(format!("ai:{k}"), x);
                    }
                }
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
        Err(e) => { println!("COMPILE_ERROR"); eprintln!("{e}"); std::process::exit(2); }
    };
    if let Err(e) = check_program(&prog) {
        println!("COMPILE_ERROR");
        eprintln!("{}", e.0);
        std::process::exit(2);
    }

    let mut interp = Interp::new(&prog.robot);
    interp.sensors = sensors;
    interp.run_main();
    for _ in 0..rounds {
        if !interp.alive { break; }
        interp.run_round();
    }

    for line in &interp.out { println!("{line}"); }

    if !interp.alive {
        for h in &interp.hold_log { println!("{h}"); }
        println!("TRAP");
        if let Some(m) = &interp.trap_msg { eprintln!("trap: {m}"); }
        eprintln!("rejects={} overruns={}", interp.rejects, interp.overruns);
        std::process::exit(4);
    }
    if interp.rejects > 0 {
        println!("REJECT");
        eprintln!("rejects={} overruns={}", interp.rejects, interp.overruns);
        std::process::exit(3);
    }
    if interp.out.is_empty() {
        // Ran cleanly but printed nothing: motors state is the observable.
        for (j, v) in interp.motors.iter() {
            let u = prog.robot.joints.iter().find(|(n, _)| n == j).map(|(_, u)| u.as_str()).unwrap_or("");
            println!("{}={v:.2}{u}", j);
        }
    }
    println!("OK");
    eprintln!("rejects={} overruns={}", interp.rejects, interp.overruns);
}
