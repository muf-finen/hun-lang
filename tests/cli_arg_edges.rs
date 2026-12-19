//! CLI argument edge cases (audit 2026-12-19, A-30 / IF-13).
//!
//! - A non-UTF-8 argument made the CLI panic (exit 101). It is now a usage
//!   error, exit 64, with no panic.
//! - The help text says `--sensor` values may be nan/inf, and the C ABI
//!   accepts `-inf`, but the CLI exited 64 on `-inf`. `-inf` is now read
//!   like `inf`: a Missing sensor (D76) or a proposal that guard rejects.
//! - The compiled binary (`--compile`) mirrors both, so the two stay
//!   comparable (m5_diff).
//!
//! New test file (owner approval for append-only new tests).

use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_hun-interp")
}

fn run(args: &[&std::ffi::OsStr]) -> (i32, String, String) {
    let out = Command::new(exe()).args(args).output().expect("run hun-interp");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn run_s(args: &[&str]) -> (i32, String, String) {
    let os: Vec<&std::ffi::OsStr> = args.iter().map(std::ffi::OsStr::new).collect();
    run(&os)
}

/// The decision token and motors of a run, without the wall-clock fields.
fn verdict(out: &str) -> (String, String) {
    let field = |k: &str| {
        let key = format!("\"{k}\":");
        let at = out.find(&key).unwrap_or_else(|| panic!("no {k} in {out}")) + key.len();
        let rest = &out[at..];
        let end = rest.find(|c| c == '}' || c == ']').unwrap() + 1;
        rest[..end].to_string()
    };
    (field("outcome"), field("motors"))
}

#[cfg(unix)]
#[test]
fn a_non_utf8_argument_is_a_usage_error_not_a_panic() {
    use std::os::unix::ffi::OsStrExt;
    let bad = std::ffi::OsStr::from_bytes(b"x\xff.hun");
    let file = std::ffi::OsStr::new("examples/hello.hun");
    let flag = std::ffi::OsStr::new("--sensor");
    let kv = std::ffi::OsStr::from_bytes(b"force0=\xff");
    for args in [vec![bad], vec![file, flag, kv], vec![file, bad]] {
        let (rc, out, err) = run(&args);
        assert_eq!(rc, 64, "{args:?}: expected a usage error: {out}{err}");
        assert!(!err.contains("panicked"), "{args:?}: the CLI panicked: {err}");
    }
}

#[test]
fn minus_inf_is_accepted_like_inf() {
    // Sensor: Missing, so the run holds (D76).
    let (rc_inf, out_inf, _) = run_s(&["examples/pick.hun", "--rounds", "1", "--sensor", "force0=inf", "--json"]);
    let (rc_neg, out_neg, err_neg) = run_s(&["examples/pick.hun", "--rounds", "1", "--sensor", "force0=-inf", "--json"]);
    assert_ne!(rc_neg, 64, "--sensor force0=-inf must be accepted: {out_neg}{err_neg}");
    assert_eq!(rc_neg, rc_inf, "{out_neg} vs {out_inf}");
    assert_eq!(verdict(&out_neg), verdict(&out_inf));
    // Proposal: rejected at guard, motor keeps the value main set.
    let (rc_inf, out_inf, _) = run_s(&["examples/pick.hun", "--rounds", "1", "--ai", "shoulder=inf", "--json"]);
    let (rc_neg, out_neg, err_neg) = run_s(&["examples/pick.hun", "--rounds", "1", "--ai", "shoulder=-inf", "--json"]);
    assert_eq!(rc_inf, 3, "sanity: --ai shoulder=inf is a guard reject: {out_inf}");
    assert_eq!(rc_neg, 3, "--ai shoulder=-inf must be a guard reject: {out_neg}{err_neg}");
    assert_eq!(verdict(&out_neg), verdict(&out_inf));
}

#[test]
fn the_compiled_binary_mirrors_the_cli_on_minus_inf_and_non_utf8() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let dir = TestTmp::new("hun-cli-edges");
    std::fs::create_dir_all(&dir).unwrap();
    let rs = dir.join("pick.rs");
    let bin = dir.join("pick.bin");
    let (rc, out, err) = run_s(&["examples/pick.hun", "--compile", rs.to_str().unwrap()]);
    assert_eq!(rc, 0, "--compile: {out}{err}");
    let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
    assert!(r.status.success(), "rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    for args in [
        ["examples/pick.hun", "--rounds", "1", "--sensor", "force0=-inf", "--json"],
        ["examples/pick.hun", "--rounds", "1", "--ai", "shoulder=-inf", "--json"],
    ] {
        let (irc, iout, _) = run_s(&args);
        let g = Command::new(&bin).args(args).output().unwrap();
        let gout = String::from_utf8_lossy(&g.stdout).into_owned();
        assert_eq!(g.status.code(), Some(irc), "{args:?}: interp {iout} compiled {gout}");
        assert_eq!(verdict(&gout), verdict(&iout), "{args:?}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let g = Command::new(&bin).arg("pick.hun").arg(std::ffi::OsStr::from_bytes(b"--sensor")).arg(std::ffi::OsStr::from_bytes(b"force0=\xff")).output().unwrap();
        assert_eq!(g.status.code(), Some(64), "compiled binary: {}", String::from_utf8_lossy(&g.stderr));
        assert!(!String::from_utf8_lossy(&g.stderr).contains("panicked"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rounds_usage_error_does_not_mention_nan() {
    let (rc, out, err) = run_s(&["examples/hello.hun", "--rounds", "-1"]);
    assert_eq!(rc, 64, "{out}{err}");
    assert!(err.contains("--rounds"), "{err}");
    assert!(!err.contains("nan/inf"), "--rounds takes a whole number, not nan/inf: {err}");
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
