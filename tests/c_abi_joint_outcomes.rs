//! D71: the C ABI session step reports per joint what the step did (D69),
//! in the same JSON shape as the ROS 2 bridge's `step` reply. Without it a
//! C host sees `"outcome":"ok"` for a step where a missing sensor held
//! every joint and the AI target was not applied (SAFETY_CONTRACT N11).

use hun_interp::ffi::{hun_free_string, hun_run_json, hun_session_close, hun_session_open, hun_session_step};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

const ARM3: &str = include_str!("../integrations/ros2/arm3.hun");

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut c_char) -> String {
    assert!(!p.is_null(), "the C ABI returned NULL");
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    hun_free_string(p);
    s
}

fn open(src: &str, seeds: &str) -> *mut std::ffi::c_void {
    let h = hun_session_open(c(src).as_ptr(), c(seeds).as_ptr(), std::ptr::null());
    assert!(!h.is_null(), "open must succeed");
    h
}

fn step(h: *mut std::ffi::c_void, ai: &str, sensors: &str) -> String {
    take(hun_session_step(h, c(ai).as_ptr(), c(sensors).as_ptr()))
}

/// The text from `from` (an opening `[` or `{`) to its matching closing
/// bracket, skipping brackets inside JSON strings.
fn balanced(s: &str, from: usize) -> &str {
    let (mut depth, mut in_str, mut escaped) = (0usize, false, false);
    for (i, ch) in s[from..].char_indices() {
        if in_str {
            match ch {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '[' | '{' => depth += 1,
            ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return &s[from..from + i + 1];
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced JSON from byte {from}: {s}");
}

/// The `"outcomes"` array of a step reply, as text, key included.
fn outcomes(json: &str) -> String {
    let key = "\"outcomes\":";
    let start = json.find(key).unwrap_or_else(|| panic!("no \"outcomes\" in {json}"));
    format!("{key}{}", balanced(json, start + key.len()))
}

/// One joint's entry in the `"outcomes"` array.
fn entry(json: &str, joint: &str) -> String {
    let arr = outcomes(json);
    let key = format!("{{\"joint\":\"{joint}\",");
    let start = arr.find(&key).unwrap_or_else(|| panic!("no entry for {joint} in {arr}"));
    balanced(&arr, start).to_string()
}

#[test]
fn c_abi_step_lists_joint_outcomes_in_declaration_order() {
    let h = open(ARM3, "j1=0,j2=0,j3=0");
    let j = step(h, "j1=0.1", "q1=0,q2=0,q3=0");
    assert!(j.contains("\"outcome\":\"ok\""), "{j}");
    assert_eq!(
        outcomes(&j),
        "\"outcomes\":[{\"joint\":\"j1\",\"outcome\":\"commanded\",\"from_ai\":true},{\"joint\":\"j2\",\"outcome\":\"unchanged\"},{\"joint\":\"j3\",\"outcome\":\"unchanged\"}]"
    );
    hun_session_close(h);
}

#[test]
fn c_abi_missing_sensor_reports_held_while_the_outcome_stays_ok() {
    let h = open(ARM3, "j1=0,j2=0,j3=0");
    let j = step(h, "j1=0.1", "q1=0,q2=0");
    assert!(j.contains("\"outcome\":\"ok\""), "a missing sensor is a hold, not a trap or reject: {j}");
    for joint in ["j1", "j2", "j3"] {
        let e = entry(&j, joint);
        assert!(e.contains("\"outcome\":\"held\",\"reason\":\"") && e.contains("missing sensor"), "{joint}: {e}");
    }
    hun_session_close(h);
}

#[test]
fn c_abi_rate_cap_reject_marks_only_that_joint() {
    let h = open(ARM3, "j1=0,j2=0,j3=0");
    let j = step(h, "j1=1.0,j2=0.1", "q1=0,q2=0,q3=0");
    assert!(j.contains("\"outcome\":\"reject\""), "{j}");
    let e1 = entry(&j, "j1");
    assert!(e1.contains("\"outcome\":\"rejected\",\"reason\":\"") && e1.contains("ratelimit"), "{e1}");
    assert_eq!(entry(&j, "j2"), "{\"joint\":\"j2\",\"outcome\":\"commanded\",\"from_ai\":true}");
    assert_eq!(entry(&j, "j3"), "{\"joint\":\"j3\",\"outcome\":\"unchanged\"}");
    hun_session_close(h);
}

const TRAP: &str = "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  sensors: crash: dimensionless\n  limits: shoulder: -3.0rad..3.0rad, elbow: -3.0rad..3.0rad\n  hold: keep\n  reflex c() -> rad { deadline 0.5s\n    set shoulder = guard(0.5rad, shoulder)\n    if present(sense crash) {\n      let z = 0\n      let q = 5 / z\n      print(q)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s\n    return 0.0 }\n  main { print(1) }\n}\n";

#[test]
fn c_abi_plain_value_is_commanded_not_from_ai_and_a_trap_holds_every_joint_until_close() {
    let h = open(TRAP, "");
    let j = step(h, "", "");
    assert_eq!(entry(&j, "shoulder"), "{\"joint\":\"shoulder\",\"outcome\":\"commanded\",\"from_ai\":false}");
    let j = step(h, "", "crash=1");
    assert!(j.contains("\"outcome\":\"trap\""), "{j}");
    for joint in ["shoulder", "elbow"] {
        let e = entry(&j, joint);
        assert!(e.contains("\"outcome\":\"held\"") && e.contains("division by zero"), "{joint}: {e}");
    }
    // The session is locked: later steps return the same snapshot,
    // outcomes included.
    let again = step(h, "", "");
    assert_eq!(outcomes(&again), outcomes(&j));
    hun_session_close(h);
}

#[test]
fn c_abi_dead_handle_reports_no_joint_outcomes() {
    let j = take(hun_session_step(std::ptr::null_mut(), std::ptr::null(), std::ptr::null()));
    assert!(j.contains("\"outcome\":\"trap\""), "{j}");
    assert_eq!(outcomes(&j), "\"outcomes\":[]");
    let h = open(ARM3, "j1=0,j2=0,j3=0");
    hun_session_close(h);
    let j = step(h, "", "");
    assert_eq!(outcomes(&j), "\"outcomes\":[]", "a closed handle names no joints: {j}");
}

#[test]
fn stateless_hun_run_json_is_unchanged() {
    let j = take(hun_run_json(c(ARM3).as_ptr(), 1, c("j1=0.1").as_ptr(), c("q1=0,q2=0,q3=0").as_ptr()));
    assert!(!j.contains("\"outcomes\""), "hun_run_json keeps no per-joint report (D71): {j}");
}

#[test]
fn c_abi_dead_handle_reply_has_the_keys_of_a_live_reply() {
    let h = open(ARM3, "j1=0,j2=0,j3=0");
    let live = step(h, "", "q1=0,q2=0,q3=0");
    hun_session_close(h);
    let dead = step(h, "", "");
    for key in ["\"schema\":", "\"outcome\":", "\"lines\":", "\"motors\":", "\"motors_exact\":", "\"reject_reasons\":", "\"rejects\":",
                "\"overruns\":", "\"trap\":", "\"hold\":", "\"outcomes\":", "\"error\":"] {
        assert!(live.contains(key), "live reply lacks {key}: {live}");
        assert!(dead.contains(key), "dead-handle reply lacks {key}: {dead}");
    }
}
