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
        // A line that is not UTF-8 is malformed like any other: it gets an
        // `error` reply and runs no round. Stopping here would look to the
        // host like a clean end of input.
        let reply = match std::str::from_utf8(&buf) {
            // Strip one line ending, "\n" or "\r\n", as `lines()` did.
            Ok(line) => {
                let line = line.strip_suffix('\n').unwrap_or(line);
                bridge.handle(line.strip_suffix('\r').unwrap_or(line))
            }
            Err(_) => Next::Continue(hun_ros2_bridge::error("request line is not valid UTF-8")),
        };
        match reply {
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
