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
/// Speed joints (D103): a new session does not know that one is moving, and
/// with no value a silent step commands nothing for it. Before opening, stop
/// the drive, or seed every speed joint with its actual speed (SPEC
/// section 5).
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
        session_step_json(&mut sess, &ai, &sensors)
    }));
    match result {
        Ok(json) => to_cstring(json),
        Err(_) => to_cstring(trap_json("internal panic caught at session boundary")),
    }
}

/// One session step's JSON reply, from the kv maps as read.
fn session_step_json(sess: &mut crate::Session, ai: &HashMap<String, f64>, sensors: &HashMap<String, f64>) -> String {
    // D85: a name the program does not declare is reported.
    let (joints, sensor_names) = sess.input_names();
    let unknown = unknown_inputs(ai, sensors, joints, sensor_names);
    let (out, events) = sess.step_with_events(ai, &sensor_view(sensors));
    // D71: the same per-joint report as `SafetyController::step`.
    let verdict = crate::safety::verdict_of(&out.outcome);
    let reports = crate::safety::joint_reports(out.joint_order.iter().map(String::as_str), &events, verdict, out.trap.as_deref());
    let json = outcome_to_json(&out, Some(&reports), &unknown);
    // D75: the release is when the reply goes back to the host.
    sess.mark_delivered();
    json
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

/// D100: the C ABI session reply is the same JSON, byte for byte, whether
/// the session runs on the policy fast path or on the engine. Inputs go
/// through the same kv reading as `hun_session_step`, so this covers what
/// the C ABI adds: non-finite readings dropped (D76), the legacy
/// `ai:<joint>` proposal channel in the sensor string (D17), and names the
/// program does not declare (D85). The raw Rust `Session::step` is compared
/// too, fed the unfiltered map: since D101 both paths drop a NaN or
/// infinite reading themselves.
#[cfg(test)]
mod fast_path_parity {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn f(&mut self) -> f64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
        }
        fn pick<T: Copy>(&mut self, v: &[T]) -> T {
            v[((self.f() * v.len() as f64) as usize).min(v.len() - 1)]
        }
    }

    fn fixtures() -> Vec<(String, String, HashMap<String, f64>)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fastpolicy_fixtures/d2");
        let mut ids: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok()?.strip_suffix(".hun").map(str::to_string))
            .collect();
        ids.sort();
        ids.into_iter()
            .map(|id| {
                let src = std::fs::read_to_string(dir.join(format!("{id}.hun"))).unwrap();
                let seeds = std::fs::read_to_string(dir.join(format!("{id}.seeds")))
                    .unwrap()
                    .lines()
                    .map(|l| {
                        let (j, v) = l.split_once('=').unwrap();
                        (j.to_string(), v.parse::<f64>().unwrap())
                    })
                    .collect();
                (id, src, seeds)
            })
            .collect()
    }

    fn value(rng: &mut Rng, lo: f64, hi: f64, pos: Option<f64>) -> f64 {
        let span = hi - lo;
        let p = pos.unwrap_or((lo + hi) / 2.0);
        rng.pick(&[lo, hi, (lo + hi) / 2.0, hi + span, lo.next_down(), hi.next_up(), f64::NAN, f64::INFINITY, -0.0, p, p + span * 0.01, p - span * 0.2, 5e-324])
    }

    /// A comparison step's inputs: AI proposals and the sensor map.
    type Inputs = (HashMap<String, f64>, HashMap<String, f64>);

    /// How many times one fixture's trajectory may be run before a late
    /// round on one side counts as a failure.
    const MAX_ATTEMPTS: u32 = 5;

    /// The sides that missed a deadline in one C ABI reply, as the reply
    /// lists them (`"deadline_miss":[...]`).
    fn deadline_miss_in_json(json: &str) -> &str {
        let key = "\"deadline_miss\":[";
        let at = json.find(key).expect("every step reply has deadline_miss") + key.len();
        let len = json[at..].find(']').expect("deadline_miss is a closed list");
        &json[at..at + len]
    }

    /// True when exactly one side missed a deadline in a step: one side's
    /// `deadline_miss` list is empty and the other's is not. Two empty
    /// lists, or two non-empty lists (equal or not), are compared as they
    /// are.
    fn one_side_only_missed(fast_missed_none: bool, engine_missed_none: bool) -> bool {
        fast_missed_none != engine_missed_none
    }

    /// What the comparison of one fixture found.
    #[derive(Debug, PartialEq)]
    struct ParityRun {
        steps: u64,
        /// `(attempt, round)` of each attempt that was stopped because one
        /// side's round was late and the other's was not.
        retried: Vec<(u32, usize)>,
    }

    /// Runs one fixture's trajectory on the fast path and on the engine
    /// reference, through the C ABI reply and the raw `Session`, and
    /// compares every step byte for byte.
    ///
    /// A round's deadline is measured on the wall clock, so on a loaded
    /// machine one side's reflex can be late when the other's is not: the
    /// late side holds the round (D86) and the replies differ for a reason
    /// that has nothing to do with the fast path. Only in that case, when
    /// exactly one side's `deadline_miss` list is non-empty in the very
    /// step whose replies differ, the trajectory is run again from the start on fresh
    /// sessions with the same inputs, at most `MAX_ATTEMPTS` times in all.
    /// Every other difference fails at once, and so does a one-sided late
    /// round in every attempt. Each retry is written to stderr outside the
    /// test harness's capture, so it shows in CI logs even when the test
    /// passes.
    ///
    /// `test` names the calling test in those lines.
    /// `before_step(attempt, round, fast, reference, fast_raw, ref_raw)`
    /// runs before each step; the comparison test passes a no-op, and the
    /// tests of this function use it to force a late round or a real
    /// difference.
    fn compare_fixture(
        test: &str,
        id: &str,
        src: &str,
        seeds: &HashMap<String, f64>,
        rng: &mut Rng,
        mut before_step: impl FnMut(u32, usize, &mut crate::Session, &mut crate::Session, &mut crate::Session, &mut crate::Session),
    ) -> ParityRun {
        use std::io::Write;
        let core = crate::safety::SafetyCore::load(src).unwrap();
        let joints: Vec<(String, f64, f64)> = core.joints().iter().map(|j| (j.name.clone(), j.limits.0, j.limits.1)).collect();
        let sensors: Vec<String> = core.sensors().iter().map(|s| s.name.clone()).collect();
        // Inputs are drawn once, the first time a round is reached, and
        // replayed unchanged by every later attempt.
        let mut inputs: Vec<Inputs> = Vec::new();
        let mut retried = Vec::new();
        'attempt: for attempt in 1..=MAX_ATTEMPTS {
            let (Some(mut fast), None) = crate::Session::open(src, seeds, &HashMap::new()) else { panic!("{id}: fast open") };
            let (Some(mut reference), None) = crate::Session::open_reference(src, seeds, &HashMap::new()) else { panic!("{id}: open") };
            let (Some(mut fast_raw), None) = crate::Session::open(src, seeds, &HashMap::new()) else { panic!("{id}: fast open") };
            let (Some(mut ref_raw), None) = crate::Session::open_reference(src, seeds, &HashMap::new()) else { panic!("{id}: open") };
            assert!(fast.uses_fast_path() && !reference.uses_fast_path(), "{id}");
            let mut steps = 0;
            for round in 0..600 {
                if round == inputs.len() {
                    let pos = reference.motors();
                    let mut ai = HashMap::new();
                    let mut sens = HashMap::new();
                    for (j, lo, hi) in &joints {
                        let r = rng.f();
                        if r < 0.6 {
                            ai.insert(j.clone(), value(rng, *lo, *hi, pos.get(j).copied()));
                        } else if r < 0.75 {
                            // D17: the legacy proposal channel in the sensor string
                            sens.insert(format!("ai:{j}"), value(rng, *lo, *hi, pos.get(j).copied()));
                        }
                    }
                    for s in &sensors {
                        let r = rng.f();
                        if r < 0.75 {
                            sens.insert(s.clone(), rng.pick(&[0.0, 1.0, -1.0, 5.0, f64::NAN, f64::INFINITY]));
                        }
                    }
                    if rng.f() < 0.05 {
                        ai.insert("no_such_joint".into(), 1.0);
                        sens.insert("no_such_sensor".into(), 1.0);
                    }
                    inputs.push((ai, sens));
                }
                let (ai, sens) = &inputs[round];
                before_step(attempt, round, &mut fast, &mut reference, &mut fast_raw, &mut ref_raw);
                let want = session_step_json(&mut reference, ai, sens);
                let got = session_step_json(&mut fast, ai, sens);
                if got != want {
                    let (fast_miss, ref_miss) = (deadline_miss_in_json(&got), deadline_miss_in_json(&want));
                    if one_side_only_missed(fast_miss.is_empty(), ref_miss.is_empty()) && attempt < MAX_ATTEMPTS {
                        retried.push((attempt, round));
                        let _ = writeln!(
                            std::io::stderr(),
                            "{test}: {id} attempt {attempt} round {round}: C ABI replies differ with a late round on one side only (deadline_miss fast [{fast_miss}], engine [{ref_miss}]); running {id} again with the same inputs\n  fast:   {got}\n  engine: {want}"
                        );
                        continue 'attempt;
                    }
                    assert_eq!(got, want, "{id} attempt {attempt} round {round}: C ABI JSON differs\nai {ai:?}\nsensors {sens:?}");
                }
                // The raw Rust API gets the map unfiltered; since D101 it applies
                // the same rule inside (a NaN or infinite reading is Missing).
                let want_raw = ref_raw.step_with_events(ai, sens);
                let got_raw = fast_raw.step_with_events(ai, sens);
                if got_raw != want_raw {
                    if one_side_only_missed(got_raw.0.deadline_miss.is_empty(), want_raw.0.deadline_miss.is_empty()) && attempt < MAX_ATTEMPTS {
                        retried.push((attempt, round));
                        let _ = writeln!(
                            std::io::stderr(),
                            "{test}: {id} attempt {attempt} round {round}: Session::step differs with a late round on one side only (deadline_miss fast {:?}, engine {:?}); running {id} again with the same inputs",
                            got_raw.0.deadline_miss,
                            want_raw.0.deadline_miss
                        );
                        continue 'attempt;
                    }
                    assert_eq!(got_raw, want_raw, "{id} attempt {attempt} round {round}: Session::step differs\nai {ai:?}\nsensors {sens:?}");
                }
                assert_eq!(fast_raw.motors(), ref_raw.motors(), "{id} attempt {attempt} round {round}: Session::motors differs");
                steps += 1;
            }
            return ParityRun { steps, retried };
        }
        unreachable!("the last attempt either returns or fails an assertion")
    }

    #[test]
    fn c_abi_json_and_raw_session_match_the_engine() {
        use std::io::Write;
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let (mut compared, mut retried) = (0u64, 0usize);
        for (id, src, seeds) in fixtures() {
            let run = compare_fixture("c_abi_json_and_raw_session_match_the_engine", &id, &src, &seeds, &mut rng, |_, _, _, _, _, _| {});
            compared += run.steps;
            retried += run.retried.len();
        }
        let _ = writeln!(std::io::stderr(), "c_abi_json_and_raw_session_match_the_engine: {compared} steps, 0 differ, {retried} attempt(s) run again after a late round on one side");
    }

    /// Which pair a forcing test acts on: the C ABI replies or the raw
    /// `Session` reports.
    #[derive(Clone, Copy, Debug)]
    enum Pair {
        CAbi,
        Raw,
    }

    /// The four sessions of one attempt, in `compare_fixture`'s order.
    type Sessions<'a> = (&'a mut crate::Session, &'a mut crate::Session, &'a mut crate::Session, &'a mut crate::Session);

    /// The fast and the engine session of `pair`.
    fn sides<'a>(pair: Pair, s: Sessions<'a>) -> (&'a mut crate::Session, &'a mut crate::Session) {
        match pair {
            Pair::CAbi => (s.0, s.1),
            Pair::Raw => (s.2, s.3),
        }
    }

    /// The message that a comparison of `pair` fails with.
    fn differs(pair: Pair) -> &'static str {
        match pair {
            Pair::CAbi => "C ABI JSON differs",
            Pair::Raw => "Session::step differs",
        }
    }

    /// Runs the first fixture with `force` before each step and returns
    /// the result, or the failure message, and how often round 7 was reached.
    fn forced_run(test: &str, mut force: impl FnMut(u32, usize, Sessions)) -> (Result<ParityRun, String>, u32) {
        let (id, src, seeds) = fixtures().into_iter().next().unwrap();
        let mut visits_to_round_7 = 0;
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            compare_fixture(&format!("{test} (forced)"), &id, &src, &seeds, &mut Rng(0x9e37_79b9_7f4a_7c15), |attempt, round, a, b, c, d| {
                if round == 7 {
                    visits_to_round_7 += 1;
                }
                force(attempt, round, (a, b, c, d));
            })
        }))
        .map_err(|e| e.downcast_ref::<String>().cloned().unwrap_or_default());
        (run, visits_to_round_7)
    }

    /// Case 1: a deadline miss on one side only is run again on fresh sessions
    /// with the same inputs, on either side and through either pair, and
    /// the run then matches.
    #[test]
    fn a_late_round_on_one_side_only_is_run_again_with_the_same_inputs() {
        for pair in [Pair::CAbi, Pair::Raw] {
            for fast_side in [true, false] {
                let mut seen: Vec<(u32, HashMap<String, f64>)> = Vec::new();
                let (run, _) = forced_run("a_late_round_on_one_side_only_is_run_again_with_the_same_inputs", |attempt, round, s| {
                    let (fast, engine) = sides(pair, s);
                    if round == 7 {
                        seen.push((attempt, engine.motors()));
                        if attempt == 1 {
                            if fast_side { fast } else { engine }.force_late_for_test(false, true);
                        }
                    }
                });
                let run = run.unwrap_or_else(|why| panic!("{pair:?} fast side {fast_side}: {why}"));
                assert_eq!(run.steps, 600, "{pair:?} fast side {fast_side}");
                assert_eq!(run.retried.first(), Some(&(1, 7)), "{pair:?} fast side {fast_side}: the forced late round is run again");
                // A real late round elsewhere may add an attempt; round 7 of
                // the second attempt still starts from the same state.
                assert_eq!((seen[0].0, seen[1].0), (1, 2), "{pair:?} fast side {fast_side}");
                assert_eq!(seen[0].1, seen[1].1, "{pair:?} fast side {fast_side}: the second attempt reaches round 7 in the same state");
            }
        }
    }

    /// Case 2: both sides late with the same list is no difference, so nothing
    /// is run again.
    #[test]
    fn both_sides_late_with_the_same_list_are_not_run_again() {
        for pair in [Pair::CAbi, Pair::Raw] {
            let (run, _) = forced_run("both_sides_late_with_the_same_list_are_not_run_again", |attempt, round, s| {
                let (fast, engine) = sides(pair, s);
                if attempt == 1 && round == 7 {
                    fast.force_late_for_test(false, true);
                    engine.force_late_for_test(false, true);
                }
            });
            let run = run.unwrap_or_else(|why| panic!("{pair:?}: {why}"));
            assert_eq!(run.steps, 600, "{pair:?}");
            assert!(!run.retried.contains(&(1, 7)), "{pair:?}: a late round on both sides is not run again: {:?}", run.retried);
        }
    }

    /// Case 3: both sides late with different lists (think and reflex on the
    /// fast side, reflex alone on the engine) is not a one-sided late
    /// round: it fails where it is found and is never run again.
    #[test]
    fn both_sides_late_with_different_lists_fail_at_once() {
        for pair in [Pair::CAbi, Pair::Raw] {
            let (run, visits) = forced_run("both_sides_late_with_different_lists_fail_at_once", |attempt, round, s| {
                let (fast, engine) = sides(pair, s);
                if attempt == 1 && round == 7 {
                    fast.force_late_for_test(true, true);
                    engine.force_late_for_test(false, true);
                }
            });
            let why = run.expect_err("different deadline lists must fail the comparison");
            assert!(why.contains(&format!("attempt 1 round 7: {}", differs(pair))), "{pair:?}: {why}");
            // Both lists are non-empty and differ, as the test means.
            let (fast_list, engine_list) = match pair {
                Pair::CAbi => (r#"\"deadline_miss\":[\"think\",\"reflex\"]"#, r#"\"deadline_miss\":[\"reflex\"]"#),
                Pair::Raw => (r#"deadline_miss: ["think", "reflex"]"#, r#"deadline_miss: ["reflex"]"#),
            };
            assert!(why.contains(fast_list) && why.contains(engine_list), "{pair:?}: {why}");
            assert_eq!(visits, 1, "{pair:?}: the trajectory must not be run again");
        }
    }

    /// Case 4: a difference that is not a deadline miss fails where it is found
    /// and is never run again: here the fast side gets one extra step
    /// before round 7, so its motors differ with no deadline miss on either
    /// side.
    #[test]
    fn a_difference_that_is_not_a_late_round_fails_at_once() {
        for pair in [Pair::CAbi, Pair::Raw] {
            let (run, visits) = forced_run("a_difference_that_is_not_a_late_round_fails_at_once", |_, round, s| {
                let (fast, _) = sides(pair, s);
                if round == 7 {
                    let mut ai = HashMap::new();
                    for j in fast.motors().keys() {
                        ai.insert(j.clone(), 0.0);
                    }
                    let mut sens = HashMap::new();
                    sens.insert("finger_force".to_string(), 1.0);
                    session_step_json(fast, &ai, &sens);
                }
            });
            let why = run.expect_err("a real difference must fail the comparison");
            assert!(why.contains(&format!("round 7: {}", differs(pair))), "{pair:?}: {why}");
            assert_eq!(visits, 1, "{pair:?}: the trajectory must not be run again after a real difference");
        }
    }

    /// Case 5: a deadline miss on one side in every attempt fails on the last
    /// attempt, through either pair.
    #[test]
    fn a_late_round_on_one_side_in_every_attempt_fails_on_attempt_5() {
        for pair in [Pair::CAbi, Pair::Raw] {
            let (run, visits) = forced_run("a_late_round_on_one_side_in_every_attempt_fails_on_attempt_5", |_, round, s| {
                let (_, engine) = sides(pair, s);
                if round == 7 {
                    engine.force_late_for_test(false, true);
                }
            });
            let why = run.expect_err("a late round in every attempt must fail the comparison");
            assert!(why.contains(&format!("attempt {MAX_ATTEMPTS} round 7: {}", differs(pair))), "{pair:?}: {why}");
            assert_eq!(visits, MAX_ATTEMPTS, "{pair:?}");
        }
    }

    /// A panic inside a fast step fails closed like the engine's (D70): a
    /// trap, no motor, the same locked trap on every later step.
    #[test]
    fn fast_step_panic_fails_closed_like_the_engine() {
        let (_, src, seeds) = fixtures().into_iter().next().unwrap();
        crate::run_inline_session(&src, &seeds, true, |mut s| {
            let crate::InlineSession::Fast(f) = &mut s else { panic!("not on the fast path") };
            let mut sensors = HashMap::new();
            sensors.insert("finger_force".to_string(), 1.0);
            assert_eq!(f.step(&HashMap::new(), &sensors, false).0.outcome, "ok");
            assert!(!f.motors().is_empty());
            f.panic_next_step = true;
            let (out, events) = f.step(&HashMap::new(), &sensors, false);
            assert_eq!(out.outcome, "trap");
            assert_eq!(out.trap.as_deref(), Some("internal panic in a session step"));
            assert!(events.values().all(|e| matches!(e, crate::checker::JointEvent::Held(r) if r == "internal panic in a session step")));
            assert!(f.motors().is_empty(), "no motor may be commanded after a panic");
            let (again, _) = f.step(&HashMap::new(), &sensors, false);
            assert_eq!(again, out);
        })
        .expect("opens");
    }

    /// The worker-thread layer. A program the fast path does not take
    /// opens on the engine's worker thread, through `Session` and through
    /// the typed API, and answers exactly as the reference engine does
    /// through every method, then closes (and stops its thread when only
    /// dropped). A panic inside a fast `Session` step fails closed through
    /// the C ABI reply and `step_with_motors` as it does inline (D70).
    #[test]
    fn worker_fallback_and_error_paths() {
        let (id, src, seeds) = fixtures().into_iter().next().unwrap();
        let core = crate::safety::SafetyCore::load(&src).unwrap();
        let joints: Vec<(String, f64, f64)> = core.joints().iter().map(|j| (j.name.clone(), j.limits.0, j.limits.1)).collect();
        let sensors: Vec<String> = core.sensors().iter().map(|s| s.name.clone()).collect();
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        let inputs = |rng: &mut Rng, pos: &HashMap<String, f64>| {
            let mut ai = HashMap::new();
            let mut sens = HashMap::new();
            for (j, lo, hi) in &joints {
                if rng.f() < 0.7 {
                    ai.insert(j.clone(), value(rng, *lo, *hi, pos.get(j).copied()));
                }
            }
            for s in &sensors {
                if rng.f() < 0.8 {
                    sens.insert(s.clone(), rng.pick(&[0.0, 1.0, f64::NAN]));
                }
            }
            (ai, sens)
        };

        // 1. Fallback: one comment line and the fast path does not take it.
        let fallback = src.replacen("main {", "// not the text policy compile writes\nmain {", 1);
        assert_ne!(fallback, src, "{id}");
        assert!(crate::fastpolicy::FastPolicy::recognize(&fallback).is_none());
        let (Some(mut fb), None) = crate::Session::open(&fallback, &seeds, &HashMap::new()) else { panic!("{id}: fallback open") };
        let (Some(mut rf), None) = crate::Session::open_reference(&fallback, &seeds, &HashMap::new()) else { panic!("{id}: reference open") };
        assert!(!fb.uses_fast_path(), "{id}: a program the fast path does not take must run on the engine");
        assert!(matches!(fb.backend, crate::SessionBackend::Worker { .. }), "{id}: the fallback runs on the worker thread");
        for round in 0..300 {
            let (ai, sens) = inputs(&mut rng, &rf.motors());
            assert_eq!(session_step_json(&mut fb, &ai, &sens), session_step_json(&mut rf, &ai, &sens), "{id} round {round}: fallback C ABI reply");
            assert_eq!(fb.step_with_motors(&ai, &sens), rf.step_with_motors(&ai, &sens), "{id} round {round}: fallback step_with_motors");
            assert_eq!(fb.motors(), rf.motors(), "{id} round {round}: fallback motors");
        }
        fb.close();
        rf.close();
        let (Some(dropped), None) = crate::Session::open(&fallback, &seeds, &HashMap::new()) else { panic!("{id}: open") };
        drop(dropped); // Drop stops and joins the worker thread

        // The typed API falls back the same way.
        let fb_core = crate::safety::SafetyCore::load(&fallback).unwrap();
        assert!(!fb_core.uses_fast_path() && core.uses_fast_path(), "{id}");
        let seed_pairs: Vec<(&str, f64)> = seeds.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        let mut typed = fb_core.open(&seed_pairs).unwrap();
        let mut reference = fb_core.reference_engine().open(&seed_pairs).unwrap();
        assert!(!typed.uses_fast_path());
        for round in 0..100 {
            let (ai, sens) = inputs(&mut rng, &HashMap::new());
            let mut input = crate::safety::StepInput::new();
            for (j, v) in &ai {
                input = input.propose(j, *v);
            }
            for (s, v) in &sens {
                input = input.sense(s, *v);
            }
            assert_eq!(typed.step(&input), reference.step(&input), "{id} round {round}: typed fallback");
        }
        typed.close();
        reference.close();

        // 2. A panic in a fast Session step (no thread) fails closed.
        let (Some(mut fs), None) = crate::Session::open(&src, &seeds, &HashMap::new()) else { panic!("{id}: open") };
        assert!(fs.uses_fast_path());
        let (ai, sens) = inputs(&mut rng, &HashMap::new());
        let _ = session_step_json(&mut fs, &ai, &sens);
        match &mut fs.backend {
            crate::SessionBackend::Fast(f) => f.panic_next_step = true,
            crate::SessionBackend::Worker { .. } => panic!("{id}: not on the fast path"),
        }
        let reply = session_step_json(&mut fs, &ai, &sens);
        assert!(reply.contains("\"outcome\":\"trap\"") && reply.contains("internal panic in a session step"), "{id}: {reply}");
        assert!(fs.motors().is_empty(), "{id}: no motor may be commanded after a panic");
        assert_eq!(session_step_json(&mut fs, &ai, &sens), reply, "{id}: the trap stays locked");
        let (out, motors, _) = fs.step_with_motors(&ai, &sens);
        assert_eq!(out.trap.as_deref(), Some("internal panic in a session step"));
        assert!(motors.is_empty());
    }
}
