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
//! `hun_run_json` answers a trap-shaped JSON when the panic came after
//! the program passed the compile gate (during the run) and a
//! compile_error-shaped JSON when it came before, `hun_session_step` a
//! trap-shaped JSON (and every later step on that session too),
//! `hun_session_open` NULL and `hun_session_close` nothing (audit A-12).
//! This needs the default `panic = "unwind"`, which Cargo.toml keeps.
//! Stack overflow is not a panic: it aborts the process, so the parser
//! bounds every recursion (nesting, prefix operators, expression tree
//! depth, call depth) with a compile error or trap instead (audit A-11).

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};

/// D85: read one kv string strictly (`crate::inputs::parse_kv_strict`).
/// Before D85 an entry that did not parse, or a whole string with one
/// invalid UTF-8 byte, was dropped without a word (B80), and the last of
/// two entries with one key won. Every one of those is now an error that
/// the caller turns into an `input_error` reply, so no round runs.
///
/// Values: every spelling Rust's f64 parser reads is kept. As an AI
/// proposal a non-finite value reaches guard and is rejected with a
/// reason (A-27); as a sensor reading it is Missing (D76, below).
fn kv_read(p: *const c_char, what: &str) -> Result<(String, HashMap<String, f64>), String> {
    let c = if p.is_null() { None } else { Some(unsafe { CStr::from_ptr(p) }) };
    let text = crate::inputs::kv_text(c, what)?.unwrap_or_default();
    let list = crate::inputs::parse_kv_strict(&text).map_err(|e| format!("{what}: {e}"))?;
    Ok((text, list.into_iter().collect()))
}

/// AI proposals and sensor readings read from the two kv strings.
type KvMaps = (HashMap<String, f64>, HashMap<String, f64>);

fn kv_list(p: *const c_char, what: &str) -> Result<HashMap<String, f64>, String> {
    kv_read(p, what).map(|(_, m)| m)
}

/// Seeds: strict syntax (D85), then the literal-only non-finite rule.
fn seeds_list(p: *const c_char) -> Result<HashMap<String, f64>, String> {
    let (text, map) = kv_read(p, "seeds_kv")?;
    Ok(seeds_only_literal_nonfinite(&text, map))
}

/// D85: at open, refuse a seed name that is no joint and a sensor name
/// that is no sensor (the legacy `ai:<joint>` key is allowed): an open
/// has no reply to carry a report, and the typed API refuses an unknown
/// seed too.
fn check_input_names(
    ai: &HashMap<String, f64>,
    sensors: &HashMap<String, f64>,
    joints: &[String],
    sensor_names: &[String],
) -> Result<(), String> {
    use crate::inputs::{check_names, InputKind};
    check_names(ai.keys().map(String::as_str), InputKind::Joints, joints, sensor_names).map_err(|e| format!("ai_kv: {e}"))?;
    check_names(sensors.keys().map(String::as_str), InputKind::Sensors, joints, sensor_names).map_err(|e| format!("sensor_kv: {e}"))
}

/// Seeds (and the B80 test hook): exact `nan`/`inf`/`-inf` spellings are
/// kept (and then refused by `Session::open`); other non-finite values
/// are dropped, so the seed is missing and the open is refused too.
fn seeds_only_literal_nonfinite(text: &str, map: HashMap<String, f64>) -> HashMap<String, f64> {
    let literal: Vec<&str> = text
        .split(',')
        .filter_map(|part| part.split_once('='))
        .filter(|(_, v)| matches!(v.trim(), "nan" | "inf" | "-inf"))
        .map(|(k, _)| k.trim())
        .collect();
    map.into_iter().filter(|(k, v)| v.is_finite() || literal.contains(&k.as_str())).collect()
}

/// A `sensor_kv` map as the program sees it: a reading in any non-finite
/// spelling (`nan`, `NaN`, `-nan`, `inf`, `Infinity`, `1e999`, ...) is
/// dropped, so the sensor is Missing (D76, A-27). An `ai:<joint>` key
/// (the legacy D17 proposal channel) keeps its value, so guard rejects
/// it.
fn sensor_view(map: &HashMap<String, f64>) -> HashMap<String, f64> {
    crate::finite_sensor_readings(map)
}

/// D85: the names a step or run was given that the program does not
/// declare, as `StepReport::unknown_inputs` lists them. They are
/// reported in `unknown_inputs`, not refused.
fn unknown_inputs(
    ai: &HashMap<String, f64>,
    sensors: &HashMap<String, f64>,
    joints: &[String],
    sensor_names: &[String],
) -> Vec<String> {
    use crate::inputs::{unknown_names, InputKind};
    let mut out = unknown_names(ai.keys().map(String::as_str), InputKind::Joints, joints, sensor_names);
    out.extend(unknown_names(sensors.keys().map(String::as_str), InputKind::Sensors, joints, sensor_names));
    out.sort();
    out
}

fn str_list(xs: &[String]) -> String {
    let parts: Vec<String> = xs.iter().map(|x| format!("\"{}\"", esc(x))).collect();
    format!("[{}]", parts.join(","))
}

/// D85: an input that cannot be read. Same keys as a normal reply (and
/// `outcomes` for a session step), no motor reported as commanded;
/// `hun_exit_code_for_outcome` maps `input_error` to 64, the CLI's usage
/// code.
fn input_error_json(msg: &str, session: bool) -> String {
    format!(
        "{{\"schema\":1,\"outcome\":\"input_error\",\"lines\":[],\"motors\":{{}},\"motors_exact\":{{}},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"think_overruns\":0,\"reflex_overruns\":0,\"deadline_miss\":[],\"trap\":null,\"hold\":[],{}\"unknown_inputs\":[],\"error\":\"{}\"}}",
        if session { "\"outcomes\":[]," } else { "" },
        esc(msg)
    )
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
fn outcome_to_json(o: &crate::Outcome, joint_outcomes: Option<&[crate::safety::JointReport]>, unknown: &[String]) -> String {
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
        "{{\"schema\":1,\"outcome\":\"{}\",\"lines\":[{}],\"motors\":{{{}}},\"motors_exact\":{{{}}},\"reject_reasons\":[{}],\"rejects\":{},\"overruns\":{},\"think_overruns\":{},\"reflex_overruns\":{},\"deadline_miss\":{},\"trap\":{},\"hold\":[{}],{}\"unknown_inputs\":{},\"error\":{}}}",
        o.outcome,
        lines.join(","),
        motors.join(","),
        motors_exact.join(","),
        reasons.join(","),
        o.rejects,
        o.overruns,
        o.think_overruns,
        o.reflex_overruns,
        str_list(&o.deadline_miss),
        trap,
        hold.join(","),
        joint_outcomes.map(|r| format!("\"outcomes\":{},", joint_outcomes_json(r))).unwrap_or_default(),
        str_list(unknown),
        err
    )
}

#[cfg(test)]
pub fn parse_kv_for_test(s: &str) -> HashMap<String, f64> {
    // The B80 hook: what the seed parser keeps. A list it refuses (D85)
    // keeps nothing, as a dropped entry did before.
    let c = CString::new(s).unwrap();
    seeds_list(c.as_ptr()).unwrap_or_default()
}

/// Test hook: make the next `hun_run_json` on this thread panic at one
/// point, so the tests can check how a caught panic is reported.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PanicAt {
    /// While the compile gate reads the program's names.
    Gate,
    /// After the gate passed, where the run starts.
    Run,
}

#[cfg(test)]
thread_local! {
    static RUN_JSON_PANIC_AT: std::cell::Cell<Option<PanicAt>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn inject_panic(at: PanicAt) {
    if RUN_JSON_PANIC_AT.with(|c| c.get()) == Some(at) {
        RUN_JSON_PANIC_AT.with(|c| c.set(None));
        panic!("injected test panic ({at:?})");
    }
}

/// Runs `source` for `rounds` rounds and returns schema-v1 JSON that the
/// caller frees with [`hun_free_string`].
///
/// # Safety
///
/// `source`, `ai_kv` and `sensor_kv` must each be NULL or point to a
/// NUL-terminated string that stays valid and unchanged for the whole
/// call (the C header's contract). A NULL `source` gives a
/// compile_error reply; a NULL `ai_kv` or `sensor_kv` means no entries.
/// Text that is not UTF-8 is reported in the reply, not read.
///
/// The function is not marked `unsafe` because the frozen tests call it
/// from safe Rust (D92); the contract above is what a caller must keep.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
#[no_mangle]
pub extern "C" fn hun_run_json(
    source: *const c_char,
    rounds: c_int,
    ai_kv: *const c_char,
    sensor_kv: *const c_char,
) -> *mut c_char {
    let fallback = |msg: &str| -> *mut c_char {
        let json = format!(
            "{{\"schema\":1,\"outcome\":\"compile_error\",\"lines\":[],\"motors\":{{}},\"motors_exact\":{{}},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"think_overruns\":0,\"reflex_overruns\":0,\"deadline_miss\":[],\"trap\":null,\"hold\":[],\"unknown_inputs\":[],\"error\":\"{}\"}}",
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
    // D85: an input that cannot be read is an error, not silence.
    let inputs = (|| -> Result<KvMaps, String> {
        if rounds < 0 {
            return Err(format!("rounds must be 0 or more, got {rounds}"));
        }
        Ok((kv_list(ai_kv, "ai_kv")?, kv_list(sensor_kv, "sensor_kv")?))
    })();
    let (ai, sensors) = match inputs {
        Ok(x) => x,
        Err(e) => return to_cstring(input_error_json(&e, false)),
    };
    let rounds = rounds as usize;
    // Set once the program has passed the compile gate. A panic after
    // that happened while the program ran, so it is reported as a trap,
    // not as a compile error.
    let gate_passed = std::cell::Cell::new(false);
    let unknown_seen = std::cell::RefCell::new(Vec::new());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // D85: names are read from a program that passes the gate (a
        // program that does not is reported as the compile error it is);
        // a name it does not declare is reported, not refused.
        #[cfg(test)]
        inject_panic(PanicAt::Gate);
        let unknown = match crate::declared_input_names(&src) {
            Ok((joints, sensor_names)) => {
                gate_passed.set(true);
                unknown_inputs(&ai, &sensors, &joints, &sensor_names)
            }
            Err(_) => Vec::new(),
        };
        unknown_seen.borrow_mut().clone_from(&unknown);
        #[cfg(test)]
        inject_panic(PanicAt::Run);
        (crate::run_source(&src, rounds, &ai, &sensor_view(&sensors)), unknown)
    }));
    let json = match result {
        Ok((outcome, unknown)) => outcome_to_json(&outcome, None, &unknown),
        Err(_) if gate_passed.get() => {
            return to_cstring(run_trap_json("internal panic caught at C ABI boundary during the run", &unknown_seen.borrow()));
        }
        Err(_) => {
            return fallback("internal panic caught at C ABI boundary");
        }
    };
    CString::new(json).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Frees a string returned by [`hun_run_json`] or [`hun_session_step`].
///
/// # Safety
///
/// `p` must be NULL (nothing happens) or a pointer that this library
/// returned from `hun_run_json` or `hun_session_step` and that has not
/// been freed yet. Each such pointer is freed exactly once and not used
/// afterwards.
///
/// The function is not marked `unsafe` because the frozen tests call it
/// from safe Rust (D92); the contract above is what a caller must keep.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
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
    format!("{{\"schema\":1,\"outcome\":\"trap\",\"lines\":[],\"motors\":{{}},\"motors_exact\":{{}},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"think_overruns\":0,\"reflex_overruns\":0,\"deadline_miss\":[],\"trap\":\"{}\",\"hold\":[],\"outcomes\":[],\"unknown_inputs\":[],\"error\":null}}", esc(msg))
}

/// A `hun_run_json` reply for a run that stopped on a caught panic: the
/// same keys as a normal `hun_run_json` reply (no `outcomes`), outcome
/// `trap`, no motor reported.
fn run_trap_json(msg: &str, unknown: &[String]) -> String {
    format!("{{\"schema\":1,\"outcome\":\"trap\",\"lines\":[],\"motors\":{{}},\"motors_exact\":{{}},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"think_overruns\":0,\"reflex_overruns\":0,\"deadline_miss\":[],\"trap\":\"{}\",\"hold\":[],\"unknown_inputs\":{},\"error\":null}}", esc(msg), str_list(unknown))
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

/// Opens a session and returns an opaque handle, or NULL.
///
/// # Safety
///
/// `source`, `seeds_kv` and `sensor_kv` must each be NULL or point to a
/// NUL-terminated string that stays valid and unchanged for the whole
/// call. A NULL `source` gives NULL; a NULL `seeds_kv` or `sensor_kv`
/// means no entries. Text that is not UTF-8 gives NULL.
///
/// The function is not marked `unsafe` because the frozen tests call it
/// from safe Rust (D92); the contract above is what a caller must keep.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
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
    // D85: a seed or sensor string that cannot be read refuses the open
    // (NULL), as a missing seed already did.
    let (seeds, sensors) = match (seeds_list(seeds_kv), kv_list(sensor_kv, "sensor_kv")) {
        (Ok(a), Ok(b)) => (a, b),
        _ => return std::ptr::null_mut(),
    };
    // A12: opening starts worker threads; when one cannot start (address
    // space or thread limit) the library panics, and a panic must not
    // cross this boundary. The host gets NULL, as for a compile error.
    let opened = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        match crate::Session::open(&src, &seeds, &sensor_view(&sensors)) {
            (Some(s), None) if {
                let (joints, sensor_names) = s.input_names();
                check_input_names(&seeds, &sensors, joints, sensor_names).is_ok()
            } => {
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

/// Steps one control round and returns schema-v1 JSON that the caller
/// frees with [`hun_free_string`].
///
/// # Safety
///
/// `ai_kv` and `sensor_kv` must each be NULL or point to a
/// NUL-terminated string that stays valid and unchanged for the whole
/// call; NULL means no entries. `handle` may be any value: it is checked
/// against the session registry and never dereferenced, so a NULL,
/// stale or made-up handle gives a trap reply.
///
/// The function is not marked `unsafe` because the frozen tests call it
/// from safe Rust (D92); the contract above is what a caller must keep.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
#[no_mangle]
pub extern "C" fn hun_session_step(
    handle: *mut std::ffi::c_void,
    ai_kv: *const c_char,
    sensor_kv: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_cstring(trap_json("null session handle"));
    }
    let (ai, sensors) = match (kv_list(ai_kv, "ai_kv"), kv_list(sensor_kv, "sensor_kv")) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return to_cstring(input_error_json(&e, true)),
    };
    let sess_arc = match handle_validate(handle) {
        Some(a) => a,
        None => return to_cstring(trap_json("unknown or closed session handle")),
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        // A poisoned lock means an earlier call panicked while it held
        // this session, so its state is not trusted: every later step is
        // a trap and the program never runs on that state again.
        let mut sess = match sess_arc.lock() {
            Ok(s) => s,
            Err(_) => return trap_json("session stopped after an internal panic"),
        };
        // D85: a name the program does not declare is reported.
        let (joints, sensor_names) = sess.input_names();
        let unknown = unknown_inputs(&ai, &sensors, joints, sensor_names);
        let (out, events) = sess.step_with_events(&ai, &sensor_view(&sensors));
        // D71: the same per-joint report as `SafetyController::step`.
        let verdict = crate::safety::verdict_of(&out.outcome);
        let reports = crate::safety::joint_reports(out.joint_order.iter().map(String::as_str), &events, verdict, out.trap.as_deref());
        let json = outcome_to_json(&out, Some(&reports), &unknown);
        // D75: the release is when the reply goes back to the host.
        sess.mark_delivered();
        json
    }));
    match result {
        Ok(json) => to_cstring(json),
        Err(_) => to_cstring(trap_json("internal panic caught at session boundary")),
    }
}

/// Closes a session.
///
/// # Safety
///
/// `handle` may be any value: it is checked against the session
/// registry and never dereferenced. NULL, a stale handle and a second
/// close do nothing.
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

/// Maps an outcome string to the CLI exit code.
///
/// # Safety
///
/// `outcome` must be NULL or point to a NUL-terminated string that
/// stays valid and unchanged for the whole call. NULL and any text that
/// is not a known outcome give 64.
///
/// The function is not marked `unsafe` because the frozen tests call it
/// from safe Rust (D92); the contract above is what a caller must keep.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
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
        // D85: an input that could not be read, like a CLI usage error.
        Ok("input_error") => 64,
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
        let sensors = CString::new("cmd0=0.0").unwrap();
        let p1 = hun_session_step(h, std::ptr::null(), sensors.as_ptr());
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

// H-11: how a panic caught at the C ABI boundary is reported, and what a
// session does after a panic left its lock poisoned.
#[cfg(test)]
mod panic_outcome_tests {
    use super::*;
    use std::ffi::CString;

    const PROGRAM: &str = "hun 0\nrobot r {\n  joints: a: rad\n  sensors: cmd0: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  reflex c() -> rad { deadline 0.002s\n    if present(sense cmd0) { set a = guard(sense cmd0, a) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";

    fn take_json(p: *mut c_char) -> String {
        assert!(!p.is_null(), "the C ABI returned NULL");
        let text = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
        hun_free_string(p);
        text
    }

    fn run_json_with_panic(at: PanicAt) -> String {
        let src = CString::new(PROGRAM).unwrap();
        let sensors = CString::new("cmd0=0.05").unwrap();
        RUN_JSON_PANIC_AT.with(|c| c.set(Some(at)));
        let json = take_json(hun_run_json(src.as_ptr(), 1, std::ptr::null(), sensors.as_ptr()));
        RUN_JSON_PANIC_AT.with(|c| c.set(None));
        json
    }

    // A program that passed the compile gate and then panicked while it
    // ran did not fail to compile: the host must read a trap (exit 4),
    // with no motor reported.
    #[test]
    fn run_json_panic_during_the_run_is_a_trap() {
        let json = run_json_with_panic(PanicAt::Run);
        assert!(json.contains("\"outcome\":\"trap\""), "a panic during the run must be a trap: {json}");
        assert!(json.contains("internal panic caught"), "{json}");
        assert!(json.contains("\"motors\":{}"), "no motor may be reported: {json}");
        assert!(json.contains("\"motors_exact\":{}"), "no motor may be reported: {json}");
        assert!(!json.contains("\"outcomes\""), "hun_run_json replies have no outcomes key: {json}");
    }

    // A panic before the gate has passed is still reported as the
    // compile_error-shaped reply it always was.
    #[test]
    fn run_json_panic_in_the_gate_stays_compile_error() {
        let json = run_json_with_panic(PanicAt::Gate);
        assert!(json.contains("\"outcome\":\"compile_error\""), "{json}");
        assert!(json.contains("internal panic caught"), "{json}");
        assert!(json.contains("\"motors\":{}"), "{json}");
    }

    // Without an injected panic the same call runs normally, so the
    // hook itself changes nothing.
    #[test]
    fn run_json_without_a_panic_is_ok() {
        let src = CString::new(PROGRAM).unwrap();
        let sensors = CString::new("cmd0=0.05").unwrap();
        let json = take_json(hun_run_json(src.as_ptr(), 1, std::ptr::null(), sensors.as_ptr()));
        assert!(json.contains("\"outcome\":\"ok\""), "{json}");
    }

    // A panic while a step holds the session's lock leaves the lock
    // poisoned and the session's state unknown. Later steps must not run
    // the program on that state: each one is a trap with no motor.
    #[test]
    fn step_on_a_poisoned_session_is_a_trap_and_runs_nothing() {
        let src = CString::new(PROGRAM).unwrap();
        let seeds = CString::new("a=0.0").unwrap();
        let sensors = CString::new("cmd0=0.05").unwrap();
        let h = hun_session_open(src.as_ptr(), seeds.as_ptr(), std::ptr::null());
        assert!(!h.is_null(), "seeded open must succeed");
        let first = take_json(hun_session_step(h, std::ptr::null(), sensors.as_ptr()));
        assert!(first.contains("\"outcome\":\"ok\""), "{first}");

        // Poison the session's lock the way a panic inside a step would.
        let arc = handle_validate(h).expect("live handle");
        let poisoner = std::thread::spawn(move || {
            let _guard = arc.lock().unwrap();
            panic!("injected test panic while holding the session lock");
        });
        assert!(poisoner.join().is_err());

        for _ in 0..3 {
            let json = take_json(hun_session_step(h, std::ptr::null(), sensors.as_ptr()));
            assert!(json.contains("\"outcome\":\"trap\""), "a poisoned session must trap: {json}");
            assert!(json.contains("\"motors\":{}"), "no motor may be reported: {json}");
            assert!(json.contains("\"motors_exact\":{}"), "no motor may be reported: {json}");
        }
        hun_session_close(h);
    }
}
