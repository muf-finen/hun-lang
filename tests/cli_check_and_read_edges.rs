//! CLI edges (H-17), additive parts only: no exit code, outcome string or
//! existing JSON field changes meaning.
//!
//! - `--check --json` printed the same object as a run that set nothing
//!   (`"outcome":"ok"`, empty lists), so a consumer could not tell that the
//!   program never ran. The object now ends with `"check_only":true`; the
//!   field is absent from every other output. The compiled binary mirrors it.
//! - A source file that is not valid UTF-8 still exits 66, but the message
//!   now names the first bad byte and its line.
//! - A panic in the interpreter still exits 101, but the CLI now says so in
//!   one plain line instead of a second panic message.
//!
//! New test file; no existing test or expected file is changed.

use std::path::PathBuf;
use std::process::{Command, Stdio};

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_hun-interp")
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(exe()).args(args).output().expect("run hun-interp");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A fresh directory under Cargo's per-target temp dir.
fn tmp_dir(tag: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let base = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(base).expect("create CARGO_TARGET_TMPDIR");
    loop {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = base.join(format!("{tag}-{}-{n}", std::process::id()));
        match std::fs::create_dir(&dir) {
            Ok(()) => return dir,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("cannot create {}: {e}", dir.display()),
        }
    }
}

#[test]
fn check_json_says_the_program_did_not_run() {
    // A program that traps when run: --check must still be ok (it only
    // validates), and now says it was a check.
    let (rc, out, err) = run(&["examples/i32_div_overflow.hun", "--check", "--json"]);
    assert_eq!(rc, 0, "--check --json exit code is unchanged: {out}{err}");
    assert!(out.contains("\"outcome\":\"ok\""), "outcome is unchanged: {out}");
    assert!(out.trim_end().ends_with(",\"check_only\":true}"), "--check --json must end with check_only: {out}");
    // The fields before it are byte-for-byte the old object.
    assert!(out.starts_with("{\"schema\":1,\"outcome\":\"ok\",\"lines\":[],\"motors\":{},\"motors_exact\":{},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null,"),
        "existing fields keep their order and values: {out}");

    // A real run never carries the field, whatever its outcome.
    for args in [
        &["examples/hello.hun", "--json"][..],
        &["examples/i32_div_overflow.hun", "--json"][..],
        &["examples/pick_phases.hun", "--json", "--rounds", "1", "--ai", "shoulder=9.9"][..],
        &["examples/bad_direct_ai.hun", "--json"][..],
        &["examples/bad_direct_ai.hun", "--check", "--json"][..],
    ] {
        let (_rc, out, _err) = run(args);
        assert!(!out.contains("check_only"), "{args:?}: only a passing --check carries check_only: {out}");
    }

    // Text mode is unchanged.
    let (rc, out, _err) = run(&["examples/hello.hun", "--check"]);
    assert_eq!((rc, out.as_str()), (0, "CHECK OK\n"));
}

#[test]
fn compiled_binary_check_json_says_the_program_did_not_run() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let dir = tmp_dir("hun-h17-check");
    let rs = dir.join("hello.rs");
    let bin = dir.join("hello.bin");
    let (rc, out, err) = run(&["examples/hello.hun", "--compile", rs.to_str().unwrap()]);
    assert_eq!(rc, 0, "--compile: {out}{err}");
    let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
    assert!(r.status.success(), "rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    let g = Command::new(&bin).args(["examples/hello.hun", "--check", "--json"]).output().expect("run compiled");
    let gout = String::from_utf8_lossy(&g.stdout).into_owned();
    let (irc, iout, _) = run(&["examples/hello.hun", "--check", "--json"]);
    assert_eq!(g.status.code(), Some(irc));
    assert!(gout.trim_end().ends_with(",\"check_only\":true}"), "compiled --check --json must end with check_only: {gout}");
    assert_eq!(gout, iout, "compiled and interpreter --check --json must match");
    let g = Command::new(&bin).args(["examples/hello.hun", "--json"]).output().expect("run compiled");
    let gout = String::from_utf8_lossy(&g.stdout);
    assert!(!gout.contains("check_only"), "a compiled run never carries check_only: {gout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn non_utf8_source_keeps_exit_66_and_names_the_bad_byte() {
    let dir = tmp_dir("hun-h17-utf8");
    let path = dir.join("bad.hun");
    // "hun 0\n" is 6 bytes, so the first bad byte is at offset 6, line 2.
    std::fs::write(&path, b"hun 0\n\xff robot r {}\n").unwrap();
    let p = path.to_str().unwrap();
    for args in [&[p][..], &[p, "--json"][..], &[p, "--check"][..]] {
        let (rc, out, err) = run(args);
        assert_eq!(rc, 66, "{args:?}: exit code is unchanged: {out}{err}");
        assert_eq!(out, "", "{args:?}: nothing on stdout, as before");
        assert!(err.starts_with(&format!("cannot read {p}: ")), "{args:?}: same prefix as before: {err}");
        assert!(err.contains("not valid UTF-8") && err.contains("byte 6") && err.contains("line 2"),
            "{args:?}: the message must name the first bad byte and its line: {err}");
    }
    // A missing file keeps its old message.
    let missing = dir.join("missing.hun");
    let (rc, _out, err) = run(&[missing.to_str().unwrap()]);
    assert_eq!(rc, 66);
    assert!(err.starts_with(&format!("cannot read {}: ", missing.display())) && !err.contains("UTF-8"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_panic_keeps_exit_101_and_is_reported_in_one_plain_line() {
    // Writing to a stdout whose reader is gone makes `println!` panic in the
    // worker thread. This is the one panic a user can cause on purpose.
    let (reader, writer) = std::io::pipe().expect("pipe");
    drop(reader);
    let out = Command::new(exe())
        .args(["examples/hello.hun"])
        .stdout(writer)
        .stderr(Stdio::piped())
        .output()
        .expect("run hun-interp");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(101), "exit code is unchanged: {err}");
    assert!(err.contains("hun: internal error:"), "one plain line must say what happened: {err}");
    assert!(!err.contains("Any {"), "no second panic message from the main thread: {err}");
}
