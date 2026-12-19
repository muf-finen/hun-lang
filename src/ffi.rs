//! C ABI for HUN (cdylib). One function is enough for hosts in C/Python/etc:
//!
//! ```c
//! // Returns a NUL-terminated JSON string (schema v1, same as `--json`).
//! // Caller owns it; release with hun_free_string().
//! char* hun_run_json(const char* source, int rounds,
//!                    const char* ai_kv,   // "joint=value,joint=value" or NULL
//!                    const char* sensor_kv); // "name=value,..." or NULL
//! void hun_free_string(char* p);
//! int hun_exit_code_for_outcome(const char* outcome); // ok0 compile2 reject3 trap4 else 64
//! ```
//!
//! Panic-safety: inputs are validated (UTF-8, finite parse). Every
//! function here catches internal panics so none unwinds into the host:
//! `hun_run_json` answers a compile_error-shaped JSON, `hun_session_step`
//! a trap-shaped JSON, `hun_session_open` NULL and `hun_session_close`
//! nothing (audit A-12). This needs the default `panic = "unwind"`, which
//! Cargo.toml keeps.
//! Stack overflow is not a panic: it aborts the process, so the parser
//! bounds every recursion (nesting, prefix operators, expression tree
//! depth, call depth) with a compile error or trap instead (audit A-11).

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};

/// How `parse_kv` treats a value that Rust's f64 parser reads as NaN or
/// infinite.
#[derive(Clone, Copy, PartialEq)]
enum NonFinite {
    /// Keep only the exact spellings `nan`, `inf` and `-inf`; drop any
    /// other non-finite value (`NaN`, `1e999`, ...). Seeds use this.
    LiteralOnly,
    /// Keep every spelling (A-27): `NaN`, `-nan`, `Infinity`, `1e999`
    /// and the rest all reach the program as the non-finite value they
    /// spell. AI proposals and sensor readings use this.
    Keep,
}

fn parse_kv_with(s: Option<&str>, nonfinite: NonFinite) -> HashMap<String, f64> {
    // B80 (Phase C hostile-host test): unparseable / malformed entries
    // are DROPPED, never silently 0.0: mirror CLI B72 fail-closed (a
    // silent 0.0 looks exactly like a real AI answer).
    //
    // A-27 (audit 2026-12-19): a value that parses but is not finite is
    // not garbage. For an AI proposal, dropping it turned a bad answer
    // into "no proposal" (outcome ok, no reject); glibc's printf("%f")
    // writes `-nan`, so a C host lost the reject signal. With `Keep`
    // every such spelling reaches guard as NaN or +/-inf and is rejected
    // with a reason, exactly like `nan`. For a sensor it becomes Missing
    // (D76, `sensor_kv_map`), exactly like `nan`.
    let mut out = HashMap::new();
    let Some(s) = s else { return out };
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((k, v)) = part.split_once('=') else { continue };
        let k = k.trim();
        if k.is_empty() {
            continue;
        }
        let val: f64 = match v.trim() {
            "nan" => f64::NAN,
            "inf" => f64::INFINITY,
            "-inf" => f64::NEG_INFINITY,
            other => match other.parse::<f64>() {
                Ok(x) if x.is_finite() || nonfinite == NonFinite::Keep => x,
                _ => continue,
            },
        };
        out.insert(k.to_string(), val);
    }
    out
}

/// Seeds (and the B80 test hook): exact `nan`/`inf`/`-inf` spellings are
/// kept (and then refused by `Session::open`); other non-finite values
/// are dropped, so the seed is missing and the open is refused too.
fn parse_kv(s: Option<&str>) -> HashMap<String, f64> {
    parse_kv_with(s, NonFinite::LiteralOnly)
}

/// An `ai_kv` string: every non-finite spelling is kept so guard rejects
/// it with a reason (A-27).
fn ai_kv_map(s: Option<&str>) -> HashMap<String, f64> {
    parse_kv_with(s, NonFinite::Keep)
}

/// A `sensor_kv` string as the program sees it: a reading in any
/// non-finite spelling (`nan`, `NaN`, `-nan`, `inf`, `Infinity`, `1e999`,
/// ...) is dropped, so the sensor is Missing (D76, A-27). An `ai:<joint>`
/// key (the legacy D17 proposal channel) keeps its value, so guard
/// rejects it.
fn sensor_kv_map(s: Option<&str>) -> HashMap<String, f64> {
    crate::finite_sensor_readings(&parse_kv_with(s, NonFinite::Keep))
}

/// JSON-escape a string's contents (no surrounding quotes).
fn esc(s: &str) -> String {
    let mut out = String::new();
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

/// D71: a session step's per-joint outcomes (D69) as a JSON array, in the
/// ROS 2 bridge's shape: `{"joint":"j1","outcome":"commanded","from_ai":true}`,
/// `"held"` and `"rejected"` with a `"reason"`, or `"unchanged"`. The
/// match is exhaustive inside this crate, so a new `JointOutcome` variant
/// does not compile until it has a name here.
fn joint_outcomes_json(reports: &[crate::safety::JointReport]) -> String {
    use crate::safety::JointOutcome;
    let items: Vec<String> = reports
        .iter()
        .map(|r| {
            let rest = match &r.outcome {
                JointOutcome::Commanded { from_ai } => format!("\"outcome\":\"commanded\",\"from_ai\":{from_ai}"),
                JointOutcome::Held { reason } => format!("\"outcome\":\"held\",\"reason\":\"{}\"", esc(reason)),
                JointOutcome::Rejected { reason } => format!("\"outcome\":\"rejected\",\"reason\":\"{}\"", esc(reason)),
                JointOutcome::Unchanged => "\"outcome\":\"unchanged\"".to_string(),
            };
            format!("{{\"joint\":\"{}\",{rest}}}", esc(&r.joint))
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// The schema-v1 JSON for an outcome (the CLI's `--json` shape; motors
/// already carry unit suffixes). `joint_outcomes` adds the D71
/// `"outcomes"` array, which only a session step has.
fn outcome_to_json(o: &crate::Outcome, joint_outcomes: Option<&[crate::safety::JointReport]>) -> String {
    let lines: Vec<String> = o.lines.iter().map(|l| format!("\"{}\"", esc(l))).collect();
    let hold: Vec<String> = o.hold.iter().map(|l| format!("\"{}\"", esc(l))).collect();
    let mut mkeys: Vec<&String> = o.motors.keys().collect();
    mkeys.sort();
    let motors: Vec<String> = mkeys
        .iter()
        .map(|k| format!("\"{}\":\"{}\"", esc(k), esc(&o.motors[*k])))
        .collect();
    let trap = o
        .trap
        .as_ref()
        .map(|t| format!("\"{}\"", esc(t)))
        .unwrap_or_else(|| "null".into());
    let err = o
        .error
        .as_ref()
        .map(|t| format!("\"{}\"", esc(t)))
        .unwrap_or_else(|| "null".into());
    let mut ekeys: Vec<&String> = o.motors_exact.keys().collect();
    ekeys.sort();
    let motors_exact: Vec<String> = ekeys.iter().map(|k| format!("\"{}\":\"{}\"", esc(k), esc(&o.motors_exact[*k]))).collect();
    let reasons: Vec<String> = o.reject_reasons.iter().map(|l| format!("\"{}\"", esc(l))).collect();
    format!(
        "{{\"schema\":1,\"outcome\":\"{}\",\"lines\":[{}],\"motors\":{{{}}},\"motors_exact\":{{{}}},\"reject_reasons\":[{}],\"rejects\":{},\"overruns\":{},\"trap\":{},\"hold\":[{}],{}\"error\":{}}}",
        o.outcome,
        lines.join(","),
        motors.join(","),
        motors_exact.join(","),
        reasons.join(","),
        o.rejects,
        o.overruns,
        trap,
        hold.join(","),
        joint_outcomes.map(|r| format!("\"outcomes\":{},", joint_outcomes_json(r))).unwrap_or_default(),
        err
    )
}

#[cfg(test)]
pub fn parse_kv_for_test(s: &str) -> HashMap<String, f64> {
    parse_kv(Some(s))
}

#[no_mangle]
pub extern "C" fn hun_run_json(
    source: *const c_char,
    rounds: c_int,
    ai_kv: *const c_char,
    sensor_kv: *const c_char,
) -> *mut c_char {
    let fallback = |msg: &str| -> *mut c_char {
        let json = format!(
            "{{\"schema\":1,\"outcome\":\"compile_error\",\"lines\":[],\"motors\":{{}},\"motors_exact\":{{}},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":\"{}\"}}",
            esc(msg)
        );
        CString::new(json).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
    };
    if source.is_null() {
        return fallback("null source pointer");
    }
    let src = match unsafe { CStr::from_ptr(source) }.to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return fallback("source is not valid UTF-8"),
    };
    let ai_s = if ai_kv.is_null() {
        None
    } else {
        unsafe { CStr::from_ptr(ai_kv) }.to_str().ok().map(|s| s.to_string())
    };
    let sen_s = if sensor_kv.is_null() {
        None
    } else {
        unsafe { CStr::from_ptr(sensor_kv) }.to_str().ok().map(|s| s.to_string())
    };
    let rounds = if rounds < 0 { 0 } else { rounds as usize };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::run_source(&src, rounds, &ai_kv_map(ai_s.as_deref()), &sensor_kv_map(sen_s.as_deref()))
    }));
    let json = match result {
        Ok(outcome) => outcome_to_json(&outcome, None),
        Err(_) => {
            return fallback("internal panic caught at C ABI boundary");
        }
    };
    CString::new(json).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn hun_free_string(p: *mut c_char) {
    if p.is_null() {
        return;
    }
    unsafe {
        let _ = CString::from_raw(p);
    }
}


// ---- D40 Session C ABI (stateful; hun_run_json above stays stateless) ----
// Lifecycle: hun_session_open(source, seeds_kv, sensor_kv?) -> *mut c_void
//            hun_session_step(handle, ai_kv, sensor_kv) -> JSON (free with hun_free_string)
//            hun_session_close(handle)
// Seeds: "joint=value,..." for every ratelimited joint (required, D40.3).
// NULL handle / closed session: step returns trap-shaped JSON, never moves motors.

fn to_cstring(json: String) -> *mut c_char {
    CString::new(json).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

fn trap_json(msg: &str) -> String {
    // Same keys as a live session step reply (schema v1 + D71), so a host
    // reads every reply the same way. No joints are known here.
    format!("{{\"schema\":1,\"outcome\":\"trap\",\"lines\":[],\"motors\":{{}},\"motors_exact\":{{}},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"trap\":\"{}\",\"hold\":[],\"outcomes\":[],\"error\":null}}", esc(msg))
}

// D40 red-team fix: handles are (slot << 32) | generation validated
// against a process-wide registry. A stale, double-closed or forged
// handle fails validation -> trap JSON / no-op close, never a deref.
// Calls on the same handle may come from any thread; they are
// serialized internally; close during an in-flight step is safe (the
// step completes, later steps trap).
struct SessionRegistry {
    slots: Vec<Option<(u32, std::sync::Arc<std::sync::Mutex<crate::Session>>)>>,
}
static REGISTRY: std::sync::Mutex<Option<SessionRegistry>> = std::sync::Mutex::new(None);
static NEXT_GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

fn registry_with<R>(f: impl FnOnce(&mut SessionRegistry) -> R) -> R {
    let mut guard = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let reg = guard.get_or_insert_with(|| SessionRegistry { slots: Vec::new() });
    f(reg)
}

// D64: the packed (slot << 32 | generation) value is XORed with a
// per-process random key before it is handed out. Without the key the
// first session's handle was 0x1 and later ones were small integers, so
// a host passing a stray small value (an uninitialised variable, a
// boolean 1) could step or close a live session. The key only makes
// handles hard to hit by accident; validation against the registry is
// still what makes a stale or forged handle safe.
fn handle_key() -> u64 {
    static KEY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *KEY.get_or_init(|| {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(std::process::id() as u64);
        // Keep the top bit set: a masked handle is never 0 (NULL) and
        // never a small integer, whatever slot/generation it packs.
        h.finish() | (1u64 << 63)
    })
}

fn handle_pack(slot: usize, gen: u32) -> *mut std::ffi::c_void {
    // Slots stay far below 2^31, so bit 63 of the packed value is 0 and
    // the masked value always has bit 63 set (never NULL).
    ((((slot as u64) << 32) | gen as u64) ^ handle_key()) as usize as *mut std::ffi::c_void
}

fn handle_unpack(handle: *mut std::ffi::c_void) -> (usize, u32) {
    let v = (handle as usize as u64) ^ handle_key();
    ((v >> 32) as usize, (v & 0xffff_ffff) as u32)
}

fn handle_validate(handle: *mut std::ffi::c_void) -> Option<std::sync::Arc<std::sync::Mutex<crate::Session>>> {
    if handle.is_null() { return None; }
    let (slot, gen) = handle_unpack(handle);
    registry_with(|reg| {
        reg.slots.get(slot)
            .and_then(|s| s.as_ref())
            .filter(|(g, _)| *g == gen)
            .map(|(_, a)| a.clone())
    })
}

#[no_mangle]
pub extern "C" fn hun_session_open(
    source: *const c_char,
    seeds_kv: *const c_char,
    sensor_kv: *const c_char,
) -> *mut std::ffi::c_void {
    if source.is_null() { return std::ptr::null_mut(); }
    let src = match unsafe { CStr::from_ptr(source) }.to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return std::ptr::null_mut(),
    };
    let seeds_s = if seeds_kv.is_null() { None } else { unsafe { CStr::from_ptr(seeds_kv) }.to_str().ok().map(|s| s.to_string()) };
    let sen_s = if sensor_kv.is_null() { None } else { unsafe { CStr::from_ptr(sensor_kv) }.to_str().ok().map(|s| s.to_string()) };
    let seeds = parse_kv(seeds_s.as_deref());
    let sensors = sensor_kv_map(sen_s.as_deref());
    // A12: opening starts worker threads; when one cannot start (address
    // space or thread limit) the library panics, and a panic must not
    // cross this boundary. The host gets NULL, as for a compile error.
    let opened = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        match crate::Session::open(&src, &seeds, &sensors) {
            (Some(s), None) => {
                let gen = NEXT_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let arc = std::sync::Arc::new(std::sync::Mutex::new(s));
                let slot = registry_with(|reg| {
                    if let Some(i) = reg.slots.iter().position(|x| x.is_none()) {
                        reg.slots[i] = Some((gen, arc.clone()));
                        i
                    } else {
                        reg.slots.push(Some((gen, arc.clone())));
                        reg.slots.len() - 1
                    }
                });
                handle_pack(slot, gen)
            }
            _ => std::ptr::null_mut(),
        }
    }));
    opened.unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn hun_session_step(
    handle: *mut std::ffi::c_void,
    ai_kv: *const c_char,
    sensor_kv: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_cstring(trap_json("null session handle"));
    }
    let ai_s = if ai_kv.is_null() { None } else { unsafe { CStr::from_ptr(ai_kv) }.to_str().ok().map(|s| s.to_string()) };
    let sen_s = if sensor_kv.is_null() { None } else { unsafe { CStr::from_ptr(sensor_kv) }.to_str().ok().map(|s| s.to_string()) };
    let ai = ai_kv_map(ai_s.as_deref());
    let sensors = sensor_kv_map(sen_s.as_deref());
    let sess_arc = match handle_validate(handle) {
        Some(a) => a,
        None => return to_cstring(trap_json("unknown or closed session handle")),
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let mut sess = sess_arc.lock().unwrap_or_else(|e| e.into_inner());
        let (out, events) = sess.step_with_events(&ai, &sensors);
        // D71: the same per-joint report as `SafetyController::step`.
        let verdict = crate::safety::verdict_of(&out.outcome);
        let reports = crate::safety::joint_reports(out.joint_order.iter().map(String::as_str), &events, verdict, out.trap.as_deref());
        let json = outcome_to_json(&out, Some(&reports));
        // D75: the release is when the reply goes back to the host.
        sess.mark_delivered();
        json
    }));
    match result {
        Ok(json) => to_cstring(json),
        Err(_) => to_cstring(trap_json("internal panic caught at session boundary")),
    }
}

#[no_mangle]
pub extern "C" fn hun_session_close(handle: *mut std::ffi::c_void) {
    if handle.is_null() { return; }
    // A12: close must never panic into the host. Taking the slot and
    // dropping the session (which joins the worker) both run inside
    // catch_unwind; a panic there leaves at worst a leaked worker.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (slot, gen) = handle_unpack(handle);
        let taken: Option<std::sync::Arc<std::sync::Mutex<crate::Session>>> = registry_with(|reg| {
            let matches = reg.slots.get(slot).and_then(|s| s.as_ref()).is_some_and(|(g, _)| *g == gen);
            if matches { reg.slots[slot].take().map(|(_, a)| a) } else { None }
        });
        // Drop outside the lock. Session's Drop closes the worker when the
        // last Arc drops, so an in-flight step finishes first.
        // Unknown/stale/double-close: no-op.
        drop(taken);
    }));
}

#[no_mangle]
pub extern "C" fn hun_exit_code_for_outcome(outcome: *const c_char) -> c_int {
    if outcome.is_null() {
        return 64;
    }
    match unsafe { CStr::from_ptr(outcome) }.to_str() {
        Ok("ok") => 0,
        Ok("compile_error") => 2,
        Ok("reject") => 3,
        Ok("trap") => 4,
        _ => 64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    // D40 red-team: stale/double-closed/garbage handles must never
    // crash the host or move motors. step on a dead handle returns
    // trap JSON; close is idempotent.
    #[test]
    fn session_handle_misuse_never_crashes() {
        let src = CString::new("hun 0\nrobot r {\n  joints: a: rad\n  sensors: cmd0: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  reflex c() -> rad { deadline 0.002s\n    if present(sense cmd0) { set a = guard(sense cmd0, a) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n").unwrap();
        let seeds = CString::new("a=0.0").unwrap();
        let h = hun_session_open(src.as_ptr(), seeds.as_ptr(), std::ptr::null());
        assert!(!h.is_null(), "seeded open must succeed");
        let p1 = hun_session_step(h, std::ptr::null(), CString::new("cmd0=0.0").unwrap().as_ptr());
        assert!(!p1.is_null());
        hun_free_string(p1);
        hun_session_close(h);
        // double close: must be a no-op, not a crash/panic
        hun_session_close(h);
        // step on stale handle: trap JSON, no crash
        let p2 = hun_session_step(h, std::ptr::null(), std::ptr::null());
        assert!(!p2.is_null());
        let text = unsafe { CStr::from_ptr(p2) }.to_str().unwrap().to_string();
        assert!(text.contains("\"trap\""), "stale step must be trap-shaped: {text}");
        hun_free_string(p2);
        // garbage handle: step returns trap JSON instead of faulting
        let bad = 0x1usize as *mut std::ffi::c_void;
        let p3 = hun_session_step(bad, std::ptr::null(), std::ptr::null());
        assert!(!p3.is_null());
        let text3 = unsafe { CStr::from_ptr(p3) }.to_str().unwrap().to_string();
        assert!(text3.contains("\"trap\""), "{text3}");
        hun_free_string(p3);
        // close on garbage handle: no-op (validation fails, nothing freed)
        hun_session_close(bad);
    }

    // ---- D42 (v0.6.2) item 2: C ABI open must refuse a finite seed
    // outside the joint's limits (NULL handle), exactly like Rust.
    #[test]
    fn session_open_refuses_out_of_limits_seed_c_abi() {
        let src = CString::new("hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n").unwrap();
        let bad = CString::new("a=100").unwrap();
        let h_bad = hun_session_open(src.as_ptr(), bad.as_ptr(), std::ptr::null());
        assert!(h_bad.is_null(), "C ABI open must refuse seed 100 outside +/-3rad limits");
        let ok = CString::new("a=0.0").unwrap();
        let h_ok = hun_session_open(src.as_ptr(), ok.as_ptr(), std::ptr::null());
        assert!(!h_ok.is_null(), "C ABI open must accept an in-limits seed");
        hun_session_close(h_ok);
        let edge = CString::new("a=3.5").unwrap();
        let h_edge = hun_session_open(src.as_ptr(), edge.as_ptr(), std::ptr::null());
        assert!(h_edge.is_null(), "C ABI open must refuse seed 3.5 outside +/-3rad limits");
    }

    #[test]
    fn session_open_refuses_nonfinite_seed_c_abi() {
        let src = CString::new("hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n").unwrap();
        for s in ["a=nan", "a=inf", "a=-inf"] {
            let seeds = CString::new(s).unwrap();
            let h = hun_session_open(src.as_ptr(), seeds.as_ptr(), std::ptr::null());
            assert!(h.is_null(), "C ABI open must refuse non-finite seed {s}");
        }
    }

    // RED: concurrent hun_session_step + hun_session_close on the same
    // handle must never use-after-free. Every returned JSON is either a
    // normal outcome or contains "unknown or closed session handle".
    #[test]
    fn session_step_and_close_race_never_uses_freed_session() {
        let src = CString::new("hun 0\nrobot r {\n  joints: a: rad\n  sensors: cmd0: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  reflex c() -> rad { deadline 0.002s\n    if present(sense cmd0) { set a = guard(sense cmd0, a) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n").unwrap();
        let seeds = CString::new("a=0.0").unwrap();
        let ai = CString::new("").unwrap();
        let sensors = CString::new("cmd0=0.0").unwrap();
        for _iter in 0..200 {
            let h = hun_session_open(src.as_ptr(), seeds.as_ptr(), std::ptr::null());
            assert!(!h.is_null(), "seeded open must succeed");
            let h_usize = h as usize;
            let mut handles = Vec::new();
            for _t in 0..4 {
                let ai_c = ai.clone();
                let sen_c = sensors.clone();
                handles.push(std::thread::spawn(move || {
                    let h = h_usize as *mut std::ffi::c_void;
                    for _ in 0..20 {
                        let p = hun_session_step(h, ai_c.as_ptr(), sen_c.as_ptr());
                        if !p.is_null() {
                            let text = unsafe { CStr::from_ptr(p) }.to_str().unwrap_or("").to_string();
                            assert!(
                                text.contains("\"outcome\"") || text.contains("unknown or closed session handle"),
                                "unexpected JSON: {text}"
                            );
                            hun_free_string(p);
                        }
                    }
                }));
            }
            std::thread::sleep(std::time::Duration::from_micros(50));
            hun_session_close(h);
            for t in handles {
                t.join().unwrap();
            }
        }
    }
}
