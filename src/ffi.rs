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
//! Panic-safety: inputs are validated (UTF-8, finite parse); any internal
//! panic is caught and reported as a compile_error-shaped JSON so a host
//! process can never be taken down by a HUN program.

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};

fn parse_kv(s: Option<&str>) -> HashMap<String, f64> {
    // B80 (Phase C hostile-host test): unparseable / overflow / malformed
    // entries are DROPPED, never silently 0.0 — mirror CLI B72 fail-closed
    // (a silent 0.0 looks exactly like a real AI answer). Literal
    // nan/inf/-inf spellings remain valid (documented FFI forms).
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
                Ok(x) if x.is_finite() => x,
                _ => continue,
            },
        };
        out.insert(k.to_string(), val);
    }
    out
}

fn outcome_to_json(o: &crate::Outcome) -> String {
    // Reuse the CLI's schema-v1 shape; motors already carry unit suffixes.
    let esc = |s: &str| {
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
    };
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
    format!(
        "{{\"schema\":1,\"outcome\":\"{}\",\"lines\":[{}],\"motors\":{{{}}},\"rejects\":{},\"overruns\":{},\"trap\":{},\"hold\":[{}],\"error\":{}}}",
        o.outcome,
        lines.join(","),
        motors.join(","),
        o.rejects,
        o.overruns,
        trap,
        hold.join(","),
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
            "{{\"schema\":1,\"outcome\":\"compile_error\",\"lines\":[],\"motors\":{{}},\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":\"{}\"}}",
            msg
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
        crate::run_source(&src, rounds, &parse_kv(ai_s.as_deref()), &parse_kv(sen_s.as_deref()))
    }));
    let json = match result {
        Ok(outcome) => outcome_to_json(&outcome),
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
