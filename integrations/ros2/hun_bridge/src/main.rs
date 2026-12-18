//! hun-ros2-bridge: HUN's safety layer as a line protocol on stdin/stdout.
//!
//!     hun-ros2-bridge <program.hun>
//!
//! See src/lib.rs for the protocol. Exit codes: 0 after `close` or end
//! of input, 2 when the program does not pass HUN's compile gate, 64 on
//! a usage error.

use hun_interp::safety::SafetyCore;
use hun_ros2_bridge::{Bridge, Next};
use std::io::{BufRead, Write};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        eprintln!("usage: hun-ros2-bridge <program.hun>");
        std::process::exit(64);
    }
    let core = match SafetyCore::from_file(&args[1]) {
        Ok(c) => c,
        Err(e) => {
            println!("{}", hun_ros2_bridge::error(&e.message));
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let mut bridge = Bridge::new(core);
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let _ = writeln!(out, "{}", bridge.ready_line());
    let _ = out.flush();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        match bridge.handle(&line) {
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
        }
    }
}
