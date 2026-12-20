//! C ABI key/value input and reply shape (audit 2026-12-19, A-27 and A-29).
//!
//! A-27 (IF-09): the C ABI kv parser dropped an AI proposal spelled
//! `NaN`, `-nan`, `Infinity` or `1e999` without a word: the step came back
//! `ok`, no reject, the joint `unchanged`. Only `nan`, `inf` and `-inf`
//! were rejected at guard. glibc's `printf("%f")` writes `-nan`, so a C
//! host lost the reject signal. Every spelling Rust's f64 parser reads as
//! non-finite must now be a rejected proposal with a reason, exactly as
//! `nan` is. For sensors (D76) every such spelling is Missing, as `nan`
//! is.
//!
//! A-29 (IF-11): the `hun_run_json` fallback reply (NULL source, invalid
//! UTF-8, caught panic) lacked `motors_exact` and `reject_reasons`.
//!
//! New test file (owner approval for append-only new tests).

use hun_interp::ffi::{hun_free_string, hun_run_json, hun_session_close, hun_session_open, hun_session_step};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

const ARM3: &str = include_str!("../integrations/ros2/arm3.hun");

/// Every non-finite spelling a C, Python or Rust host is likely to write.
const NONFINITE: [&str; 12] =
    ["nan", "NaN", "-nan", "+nan", "inf", "-inf", "Infinity", "-Infinity", "INF", "infinity", "1e999", "-1e999"];

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut c_char) -> String {
    assert!(!p.is_null(), "the C ABI returned NULL");
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    hun_free_string(p);
    s
}

/// The value of `"key":` in a flat JSON reply: an object, an array, a
/// string or a bare word.
fn field<'a>(json: &'a str, key: &str) -> &'a str {
    let k = format!("\"{key}\":");
    let start = json.find(&k).unwrap_or_else(|| panic!("no {key} in {json}")) + k.len();
    let rest = &json[start..];
    let end = match rest.as_bytes()[0] {
        b'{' => rest.find('}').unwrap() + 1,
        b'[' => rest.find(']').unwrap() + 1,
        b'"' => rest[1..].find('"').unwrap() + 2,
        _ => rest.find([',', '}']).unwrap(),
    };
    &rest[..end]
}

/// The top-level keys of a JSON object, in order.
fn top_keys(json: &str) -> Vec<String> {
    let b = json.as_bytes();
    let (mut depth, mut i, mut keys) = (0i32, 0usize, Vec::new());
    let mut expect_key = false;
    while i < b.len() {
        match b[i] {
            b'{' | b'[' => {
                depth += 1;
                expect_key = depth == 1 && b[i] == b'{';
            }
            b'}' | b']' => depth -= 1,
            b',' if depth == 1 => expect_key = true,
            b'"' => {
                let mut j = i + 1;
                while b[j] != b'"' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                if depth == 1 && expect_key {
                    keys.push(json[i + 1..j].to_string());
                    expect_key = false;
                }
                i = j;
            }
            _ => {}
        }
        i += 1;
    }
    keys
}

fn joint_outcome(reply: &str, joint: &str) -> String {
    let outs = field(reply, "outcomes");
    let k = format!("{{\"joint\":\"{joint}\",\"outcome\":\"");
    let at = outs.find(&k).unwrap_or_else(|| panic!("no outcome for {joint} in {reply}")) + k.len();
    outs[at..at + outs[at..].find('"').unwrap()].to_string()
}

/// One session step from fresh seeds, with all three sensors present.
fn step_ai(ai: &str) -> String {
    let h = hun_session_open(c(ARM3).as_ptr(), c("j1=0,j2=0,j3=0").as_ptr(), std::ptr::null());
    assert!(!h.is_null());
    let r = take(hun_session_step(h, c(ai).as_ptr(), c("q1=0,q2=0,q3=0").as_ptr()));
    hun_session_close(h);
    r
}

#[test]
fn every_nonfinite_ai_spelling_is_rejected_like_nan_in_a_session_step() {
    let base = step_ai("j1=nan");
    assert_eq!(field(&base, "outcome"), "\"reject\"", "baseline: {base}");
    assert_eq!(joint_outcome(&base, "j1"), "rejected", "baseline: {base}");
    for bad in NONFINITE {
        let r = step_ai(&format!("j1={bad}"));
        assert_eq!(field(&r, "outcome"), field(&base, "outcome"), "j1={bad}: {r}");
        assert_eq!(joint_outcome(&r, "j1"), "rejected", "j1={bad}: the proposal must be rejected, not dropped: {r}");
        assert_ne!(field(&r, "reject_reasons"), "[]", "j1={bad}: a reject carries its reason: {r}");
        assert_eq!(field(&r, "motors_exact"), field(&base, "motors_exact"), "j1={bad}: {r}");
    }
}

#[test]
fn every_nonfinite_ai_spelling_is_rejected_like_nan_in_run_json() {
    for bad in NONFINITE {
        let r = take(hun_run_json(c(ARM3).as_ptr(), 1, c(&format!("j1={bad}")).as_ptr(), c("q1=0,q2=0,q3=0").as_ptr()));
        assert_eq!(field(&r, "outcome"), "\"reject\"", "j1={bad}: {r}");
        assert_ne!(field(&r, "reject_reasons"), "[]", "j1={bad}: {r}");
        assert!(!field(&r, "motors").contains("\"j1\""), "j1={bad}: j1 must not be commanded: {r}");
    }
}

#[test]
fn every_nonfinite_sensor_spelling_is_missing_like_nan() {
    let h0 = hun_session_open(c(ARM3).as_ptr(), c("j1=0,j2=0,j3=0").as_ptr(), std::ptr::null());
    let base = take(hun_session_step(h0, c("j1=0.1").as_ptr(), c("q1=0,q2=nan,q3=0").as_ptr()));
    hun_session_close(h0);
    assert_eq!(joint_outcome(&base, "j1"), "held", "baseline: {base}");
    for bad in NONFINITE {
        let h = hun_session_open(c(ARM3).as_ptr(), c("j1=0,j2=0,j3=0").as_ptr(), std::ptr::null());
        let r = take(hun_session_step(h, c("j1=0.1").as_ptr(), c(&format!("q1=0,q2={bad},q3=0")).as_ptr()));
        hun_session_close(h);
        // `overruns` follows the wall clock; every other field must match.
        for key in ["outcome", "motors_exact", "reject_reasons", "hold", "outcomes", "trap"] {
            assert_eq!(field(&r, key), field(&base, key), "q2={bad} vs q2=nan, {key}: {r} vs {base}");
        }
    }
}

#[test]
fn finite_values_are_unchanged() {
    let r = step_ai("j1=0.1");
    assert_eq!(field(&r, "outcome"), "\"ok\"", "{r}");
    assert_eq!(joint_outcome(&r, "j1"), "commanded", "{r}");
    assert!(field(&r, "motors_exact").contains("\"j1\":\"0.1rad\""), "{r}");
    // Underflow reads as 0, which is finite: a real (tiny) proposal.
    let r = step_ai("j1=1e-400");
    assert_eq!(joint_outcome(&r, "j1"), "commanded", "{r}");
    // Text that is not a number at all: since D85 (owner-approved edit,
    // 2026-12-20) an input_error that names the entry; before, it was
    // dropped as no proposal (B80). No round runs, so nothing is commanded.
    for junk in ["abc", "0x10", "nan()", ""] {
        let r = step_ai(&format!("j1={junk}"));
        assert_eq!(field(&r, "outcome"), "\"input_error\"", "j1={junk}: {r}");
        assert_eq!(field(&r, "motors_exact"), "{}", "j1={junk}: {r}");
        assert_ne!(field(&r, "error"), "null", "j1={junk}: {r}");
    }
}

#[test]
fn run_json_fallback_reply_has_the_same_keys_as_a_normal_reply() {
    let normal = take(hun_run_json(c(ARM3).as_ptr(), 1, std::ptr::null(), std::ptr::null()));
    let bad_utf8: [u8; 3] = [0xc3, 0x28, 0];
    for (what, fb) in [
        ("NULL source", take(hun_run_json(std::ptr::null(), 1, std::ptr::null(), std::ptr::null()))),
        ("invalid UTF-8", take(hun_run_json(bad_utf8.as_ptr() as *const c_char, 1, std::ptr::null(), std::ptr::null()))),
    ] {
        assert_eq!(top_keys(&fb), top_keys(&normal), "{what}: fallback {fb} vs normal {normal}");
        assert_eq!(field(&fb, "outcome"), "\"compile_error\"", "{what}: {fb}");
        assert_eq!(field(&fb, "motors_exact"), "{}", "{what}: {fb}");
        assert_eq!(field(&fb, "reject_reasons"), "[]", "{what}: {fb}");
    }
}
