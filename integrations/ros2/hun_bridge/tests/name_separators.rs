//! Bridge-side half of audit A-09 (AI names in the line protocol).
//!
//! The fix is in the Python client: it never writes a name holding a
//! separator. These tests pin what the bridge already does when a host
//! sends one anyway. A `\n` ends a request, so the bridge cannot tell an
//! injected request from a real one; that is why the client must refuse
//! it. Inside one line, a name with `\r` or a space inside it, or an
//! extra `=` or `;`, is a malformed request: one `error` reply and no control round. A proposal
//! for a name that is not a joint is reported in `unknown_inputs` and
//! moves nothing.

use std::io::Write;
use std::process::{Command, Stdio};

const OPEN: &[u8] = b"open j1=0,j2=0,j3=0\n";
const GOOD: &[u8] = b"step j1=0.1;q1=0,q2=0,q3=0\n";

fn run_bridge(input: &[u8]) -> Vec<String> {
    let program = format!("{}/../arm3.hun", env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_hun-ros2-bridge"))
        .arg(program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start bridge");
    child.stdin.take().unwrap().write_all(input).expect("write requests");
    let out = child.wait_with_output().expect("bridge output");
    let text = String::from_utf8(out.stdout).expect("bridge output must be UTF-8");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    assert!(lines.first().is_some_and(|l| l.contains("\"type\":\"ready\"")), "no ready line: {lines:?}");
    lines.remove(0);
    lines
}

fn kind(line: &str) -> &str {
    let start = line.find("\"type\":\"").expect("reply has a type") + 8;
    let end = line[start..].find('"').unwrap();
    &line[start..start + end]
}

#[test]
fn a_name_holding_a_separator_is_one_malformed_request() {
    // `j1\r=0.1` is not here: whitespace around a name is trimmed (see
    // bridge_faults.rs), so it is the valid `j1=0.1`.
    let bad_steps: [&[u8]; 5] = [
        b"step j1\rstep=0.1;q1=0,q2=0,q3=0\n",
        b"step j 1=0.1;q1=0,q2=0,q3=0\n",
        b"step j1=0.15=0.1;q1=0,q2=0,q3=0\n",
        b"step j1;q2=0.1;q1=0,q2=0,q3=0\n",
        b"step j1=0.1;q1=0,q2=0,q3=0;a\rb\n",
    ];
    for bad in bad_steps {
        let mut input = OPEN.to_vec();
        input.extend_from_slice(bad);
        input.extend_from_slice(GOOD);
        let out = run_bridge(&input);
        let kinds: Vec<&str> = out.iter().map(|l| kind(l)).collect();
        // One reply per line: the bad line did not turn into two requests,
        // and the good step after it gets its own reply.
        assert_eq!(kinds, ["opened", "error", "step"], "{:?}: {out:#?}", String::from_utf8_lossy(bad));
    }
}

#[test]
fn a_proposal_for_a_name_that_is_not_a_joint_moves_nothing() {
    let mut input = OPEN.to_vec();
    input.extend_from_slice(b"step q1=0.1,j9=0.1;q1=0,q2=0,q3=0\n");
    let out = run_bridge(&input);
    assert_eq!(kind(&out[1]), "step", "{out:#?}");
    assert!(out[1].contains("\"proposal:q1\"") && out[1].contains("\"proposal:j9\""), "{}", out[1]);
    assert!(out[1].contains("\"commands\":[{\"joint\":\"j1\",\"value\":0.0,"), "{}", out[1]);
    assert!(!out[1].contains("\"from_ai\":true"), "{}", out[1]);
}
