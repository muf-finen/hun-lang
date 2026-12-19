//! H-07 (audit 2026-12): `i32::MIN / -1` must trap `i32 overflow`.
//!
//! SPEC section 3: i32 overflow is trap + HOLD. The `+ - *` arms of the
//! interpreter already checked the range; the `/` arm did not, so
//! `-2147483648 / -1` gave 2147483648 and the run ended `ok`, while the
//! `--compile` binary trapped. The interpreter was the one that was wrong.

use std::process::Command;

const PROGRAM: &str = "examples/i32_div_overflow.hun";

fn sh(exe: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run binary");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap_or(-1), text)
}

/// Zero the wall-clock `overruns` counter, the one field that differs
/// between two processes (same rule as tests/m5_diff.rs).
fn zero_overruns(json: &str) -> String {
    let key = "\"overruns\":";
    let start = json.find(key).unwrap_or_else(|| panic!("no overruns in {json}")) + key.len();
    let rest = &json[start..];
    let n = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    assert!(n > 0, "overruns is not a number in {json}");
    format!("{}0{}", &json[..start], &rest[n..])
}

#[test]
fn interpreter_traps_on_i32_min_div_minus_one() {
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let (rc, out) = sh(exe, &[PROGRAM, "--rounds", "1", "--json"]);
    assert_eq!(rc, 4, "i32::MIN / -1 must trap (rc 4): {out}");
    assert!(out.contains("\"outcome\":\"trap\""), "outcome must be trap: {out}");
    assert!(out.contains("i32 overflow"), "trap text must be `i32 overflow`: {out}");
    assert!(!out.contains("2147483648"), "the out-of-range value must never be produced: {out}");
}

#[test]
fn interpreter_and_compiled_binary_agree_on_i32_min_div_minus_one() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let dir = TestTmp::new("hun-h07");
    std::fs::create_dir_all(&dir).unwrap();
    let rs = dir.join("h07.rs");
    let bin = dir.join("h07.bin");
    let (crc, ctext) = sh(exe, &[PROGRAM, "--compile", rs.to_str().unwrap()]);
    assert_eq!(crc, 0, "--compile: {ctext}");
    let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
    assert!(r.status.success(), "rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    let args = [PROGRAM, "--rounds", "1", "--json"];
    let (irc, iout) = sh(exe, &args);
    let (grc, gout) = sh(bin.to_str().unwrap(), &args);
    assert_eq!(irc, 4, "interpreter must trap: {iout}");
    assert_eq!(grc, irc, "exit codes differ: interp {iout} compiled {gout}");
    assert_eq!(zero_overruns(&gout), zero_overruns(&iout), "--json differs (overruns normalized)");
}


// ---- temporary files --------------------------------------------------
// Temporary files for these tests live in a fresh directory under
// CARGO_TARGET_TMPDIR (`<target>/tmp`), never in the system temp dir: some
// antivirus tools block executables that are run from %TEMP%. Each
// directory is unique per process and per call, so parallel test runs do
// not collide, and it is removed on drop, also when a test panics and
// unwinds. There is no fallback to the system temp dir.
struct TestTmp {
    root: std::path::PathBuf,
    path: std::path::PathBuf,
}

#[allow(dead_code)]
impl TestTmp {
    fn new(tag: &str) -> TestTmp {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let base = std::path::Path::new(env!(
            "CARGO_TARGET_TMPDIR",
            "CARGO_TARGET_TMPDIR is not set: run these tests with `cargo test` (Cargo 1.54 or later)"
        ));
        std::fs::create_dir_all(base).unwrap_or_else(|e| panic!("cannot create {}: {e}", base.display()));
        loop {
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let root = base.join(format!("{tag}-{}-{n}", std::process::id()));
            match std::fs::create_dir(&root) {
                Ok(()) => return TestTmp { path: root.clone(), root },
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create {}: {e}", root.display()),
            }
        }
    }

    /// The same directory, standing for the file `name` inside it.
    fn file(mut self, name: &str) -> TestTmp {
        self.path = self.root.join(name);
        self
    }
}

impl std::ops::Deref for TestTmp {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::path::Path> for TestTmp {
    fn as_ref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::ffi::OsStr> for TestTmp {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.path.as_os_str()
    }
}

impl Drop for TestTmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
