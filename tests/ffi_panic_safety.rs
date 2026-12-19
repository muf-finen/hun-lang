// Audit A-12 (IF-04): no C ABI function may let a panic reach the host.
// A Rust panic that reaches an `extern "C"` boundary aborts the whole
// process. `hun_run_json` and `hun_session_step` already caught panics;
// `hun_session_open` and `hun_session_close` did not.
//
// The panic is real, not test-only: opening a session starts worker
// threads with a 64 MiB stack, and when the address space is nearly used
// up the thread cannot start and the library panics. The test runs this
// binary again as a child process under an address-space limit
// (RLIMIT_AS, Linux only) a little above what the child already uses, so
// the parent survives whatever the child does.

const CHILD_ENV: &str = "HUN_FFI_PANIC_CHILD";

const PROGRAM: &str = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex control() -> rad {\n    deadline 0.002s\n    return 0.0rad\n  }\n  think plan() -> dimensionless {\n    deadline 0.1s\n    return 0.0\n  }\n  main {\n    print(1)\n  }\n}\n";

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod linux {
    use std::ffi::{CStr, CString};

    #[repr(C)]
    struct RLimit {
        cur: u64,
        max: u64,
    }
    extern "C" {
        fn setrlimit(resource: i32, rlim: *const RLimit) -> i32;
    }
    const RLIMIT_AS: i32 = 9;

    fn vm_size_bytes() -> u64 {
        let status = std::fs::read_to_string("/proc/self/status").expect("read /proc/self/status");
        let line = status.lines().find(|l| l.starts_with("VmSize:")).expect("VmSize line");
        let kb: u64 = line.split_whitespace().nth(1).expect("VmSize value").parse().expect("VmSize number");
        kb * 1024
    }

    /// The child: open one session while the limit still allows it, then
    /// lower the limit so no new 64 MiB stack fits, and call every C ABI
    /// function that starts or stops a worker.
    pub fn child() {
        let src = CString::new(super::PROGRAM).unwrap();
        let null = std::ptr::null();
        let early = hun_interp::ffi::hun_session_open(src.as_ptr(), null, null);
        assert!(!early.is_null(), "open must work before the limit");

        let limit = vm_size_bytes() + 40 * 1024 * 1024; // less than one 64 MiB stack
        let r = RLimit { cur: limit, max: limit };
        assert_eq!(unsafe { setrlimit(RLIMIT_AS, &r) }, 0, "setrlimit(RLIMIT_AS)");
        println!("CHILD limit set");

        let h = hun_interp::ffi::hun_session_open(src.as_ptr(), null, null);
        println!("CHILD open under limit: {}", if h.is_null() { "NULL" } else { "HANDLE" });
        hun_interp::ffi::hun_session_close(h);

        let p = hun_interp::ffi::hun_run_json(src.as_ptr(), 1, null, null);
        let json = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        hun_interp::ffi::hun_free_string(p);
        println!("CHILD run_json under limit: {json}");

        hun_interp::ffi::hun_session_close(early);
        println!("CHILD close under limit: done");
        println!("CHILD host process still alive");
    }
}

#[test]
fn c_abi_open_and_close_never_abort_the_host() {
    if std::env::var_os(CHILD_ENV).is_some() {
        #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
        linux::child();
        return;
    }
    if !cfg!(all(target_os = "linux", target_pointer_width = "64")) {
        eprintln!("skipped: needs Linux RLIMIT_AS (64-bit)");
        return;
    }
    let out = std::process::Command::new(std::env::current_exe().expect("test binary path"))
        .args(["--exact", "c_abi_open_and_close_never_abort_the_host", "--nocapture", "--test-threads=1"])
        .env(CHILD_ENV, "1")
        .output()
        .expect("run child");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let all = format!("status {:?}\n--- stdout\n{stdout}\n--- stderr\n{stderr}", out.status);
    assert!(stdout.contains("CHILD limit set"), "child did not reach the limit step:\n{all}");
    assert!(out.status.success(), "the host process died:\n{all}");
    assert!(stdout.contains("CHILD open under limit: NULL"), "open must return NULL when its worker cannot start:\n{all}");
    assert!(stdout.contains("internal panic caught"), "run_json must answer its fallback JSON:\n{all}");
    assert!(stdout.contains("CHILD host process still alive"), "{all}");
}
