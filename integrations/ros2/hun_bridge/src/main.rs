//! hun-ros2-bridge: HUN's safety layer as a line protocol on stdin/stdout.
//!
//!     hun-ros2-bridge [--audit-log <log.jsonl>] <program.hun>
//!     hun-ros2-bridge --replay <program.hun> <log.jsonl>
//!
//! See src/lib.rs for the protocol, src/audit.rs for the audit log and
//! src/replay.rs for the replay (D74). Exit codes: 0 after `close` or end
//! of input, 1 when reading stdin fails, 2 when the program does not pass
//! HUN's compile gate, 3 when the audit log cannot be opened or written,
//! 64 on a usage error. `--replay` exits 0, 1 or 2 as src/replay.rs says.

use hun_interp::safety::SafetyCore;
use hun_ros2_bridge::audit::AuditLog;
use hun_ros2_bridge::{Bridge, Next};
use std::io::{BufRead, Write};

const USAGE: &str = "usage: hun-ros2-bridge [--audit-log <log.jsonl>] <program.hun>\n       hun-ros2-bridge --replay <program.hun> <log.jsonl>";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(64);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (program, audit_path) = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["--replay", program, log] => replay(program, log),
        ["--audit-log", log, program] if !program.starts_with("--") => (program.to_string(), Some(log.to_string())),
        [program] if !program.starts_with("--") => (program.to_string(), None),
        _ => usage(),
    };
    let core = match SafetyCore::from_file(&program) {
        Ok(c) => c,
        Err(e) => {
            println!("{}", hun_ros2_bridge::error(&e.message));
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let mut bridge = match audit_path {
        None => Bridge::new(core),
        // No `ready` line without a working log: the host must not get
        // as far as sending a step.
        Some(path) => match AuditLog::append_to(&path).and_then(|log| Bridge::with_audit(core, &program, log)) {
            Ok(b) => b,
            Err(e) => {
                let msg = format!("cannot write the audit log '{path}': {e}");
                println!("{}", hun_ros2_bridge::error(&msg));
                eprintln!("hun-bridge: {msg}");
                std::process::exit(3);
            }
        },
    };
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let _ = writeln!(out, "{}", bridge.ready_line());
    let _ = out.flush();
    let mut input = std::io::stdin().lock();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match input.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            // A read error is not the end of input: say so and exit
            // non-zero, so the host can tell it from a clean close.
            Err(e) => {
                eprintln!("hun-bridge: reading stdin failed: {e}");
                std::process::exit(1);
            }
        }
        match bridge.handle_bytes(&buf) {
            Next::Continue(reply) => {
                if writeln!(out, "{reply}").and_then(|_| out.flush()).is_err() {
                    break;
                }
            }
            Next::Exit(reply) => {
                let _ = writeln!(out, "{reply}");
                let _ = out.flush();
                return;
            }
            Next::Abort(reply) => {
                let _ = writeln!(out, "{reply}");
                let _ = out.flush();
                eprintln!("hun-bridge: audit log write failed; stopped");
                std::process::exit(3);
            }
        }
    }
}

fn replay(program: &str, log: &str) -> ! {
    let read = |p: &str| {
        std::fs::read_to_string(p).unwrap_or_else(|e| {
            eprintln!("hun-bridge: cannot read '{p}': {e}");
            std::process::exit(2);
        })
    };
    let (src, text) = (read(program), read(log));
    let report = hun_ros2_bridge::replay::replay(&src, &text, true);
    print!("{}", report.text);
    std::process::exit(report.exit_code());
}
