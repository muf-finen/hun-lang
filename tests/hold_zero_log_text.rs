//! KNOWN_ISSUES (fixed for #58): with `hold: zero`, a missing sensor
//! logged `HOLD(zero) (missing sensor)` even when rate-limited joints
//! kept their value (D39). The audit log copies these lines, so they
//! have to say what happened. The text for a robot with no rate-limited
//! joint is unchanged.

use hun_interp::run_source;
use std::collections::HashMap;

const MIXED_FILE: &str = include_str!("../examples/hold_zero_ratelimited.hun");

/// The example with `\n` line ends, so the edits below also apply to a
/// Windows checkout with `\r\n`.
fn mixed() -> String {
    MIXED_FILE.replace("\r\n", "\n")
}

fn holds(src: &str) -> (Vec<String>, HashMap<String, String>) {
    let o = run_source(src, 1, &HashMap::new(), &HashMap::new());
    assert_eq!(o.outcome, "ok", "{o:?}");
    (o.hold, o.motors)
}

#[test]
fn hold_zero_missing_sensor_line_names_the_kept_rate_limited_joint() {
    let (h, m) = holds(&mixed());
    assert_eq!(m.get("shoulder").map(String::as_str), Some("0.40rad"), "{m:?}");
    assert_eq!(m.get("wrist").map(String::as_str), Some("0.00rad"), "{m:?}");
    assert_eq!(h, vec!["HOLD(zero) (missing sensor) zeroed wrist; kept shoulder (ratelimits, D39)".to_string()]);
}

#[test]
fn hold_zero_missing_sensor_line_says_when_no_joint_was_zeroed() {
    let src = mixed()
        .replace("  ratelimits: shoulder: 0.5rad\n", "  ratelimits: shoulder: 0.5rad, wrist: 0.5rad\n");
    let (h, m) = holds(&src);
    assert_eq!(m.get("wrist").map(String::as_str), Some("0.20rad"), "{m:?}");
    assert_eq!(h, vec!["HOLD(zero) (missing sensor) zeroed none; kept shoulder, wrist (ratelimits, D39)".to_string()]);
}

#[test]
fn hold_zero_missing_sensor_line_is_unchanged_without_rate_limits() {
    let src = mixed().replace("  ratelimits: shoulder: 0.5rad\n", "");
    let (h, m) = holds(&src);
    assert_eq!(m.get("shoulder").map(String::as_str), Some("0.00rad"), "{m:?}");
    assert_eq!(h, vec!["HOLD(zero) (missing sensor)".to_string()]);
}
