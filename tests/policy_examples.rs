//! The policy-file examples and docs/QUICKSTART.md must keep working
//! (issues #59 and #60).
//!
//! `examples/python/policy_demo.py` and `examples/cpp/policy_demo.cpp` run
//! the policy `examples/policy/pick_arm.toml` through the C ABI. These tests
//! run both, and run every command that QUICKSTART.md shows after the
//! build step, comparing what it prints with the page.
//!
//! `cargo test` does not build the cdylib, so the tests build a fresh one
//! in their own target directory; a stale `target/release` is never used.
//!
//! Needs Python 3.11+ (tomllib) and, except on Windows, a C++ compiler.
//! As in c_header.rs a missing tool fails on Linux and macOS. On Windows
//! only the Python tests run, and they skip when Python is not on PATH,
//! except in CI.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

/// Part of the reason HUN gives when a round misses its 2 ms deadline
/// (D86). A busy machine can cause that; the test then runs again.
const LATE: &str = "reflex overrun";
const TRIES: usize = 5;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn tmp(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("policy-examples-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// The cdylib of this source tree, built once per test run.
fn cdylib() -> &'static Path {
    static LIB: OnceLock<PathBuf> = OnceLock::new();
    LIB.get_or_init(|| {
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("policy-examples-lib");
        let out = Command::new(env!("CARGO"))
            .args(["build", "--release", "--lib", "--target-dir"])
            .arg(&target)
            // A cross-compiling caller must not move the output directory.
            .env_remove("CARGO_BUILD_TARGET")
            .current_dir(root())
            .output()
            .expect("run cargo");
        assert!(out.status.success(), "cargo build failed:\n{}", text(&out.stderr));
        let lib = target.join("release").join(format!(
            "{}hun_interp{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        ));
        assert!(lib.exists(), "no library at {}", lib.display());
        lib
    })
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn python() -> Option<&'static str> {
    let check = "import sys; sys.exit(sys.version_info < (3, 11))";
    for p in ["python3", "python"] {
        if Command::new(p).args(["-c", check]).output().is_ok_and(|o| o.status.success()) {
            return Some(p);
        }
    }
    if cfg!(windows) && std::env::var_os("CI").is_none() {
        eprintln!("skipped: no Python 3.11+ on PATH");
        return None;
    }
    panic!("the policy examples need Python 3.11 or later on PATH");
}

/// Run until no round was late. The last try is returned as it is.
fn on_time(mut run: impl FnMut() -> Output) -> Output {
    for _ in 1..TRIES {
        let out = run();
        if !text(&out.stdout).contains(LATE) {
            return out;
        }
    }
    run()
}

fn python_demo(python: &str, args: &[&str]) -> Output {
    on_time(|| {
        Command::new(python)
            .arg(root().join("examples/python/policy_demo.py"))
            .args(args)
            .env("HUN_LIB", cdylib())
            .output()
            .expect("run python")
    })
}

fn stdout_ok(out: &Output) -> String {
    assert!(out.status.success(), "exit {:?}\n{}\n{}", out.status.code(), text(&out.stdout), text(&out.stderr));
    text(&out.stdout)
}

/// `[target, result, motor, reason...]` of one joint in one round.
fn row(output: &str, round: usize, joint: &str) -> Vec<String> {
    let start = output.find(&format!("Round {round}:")).unwrap_or_else(|| panic!("no round {round} in:\n{output}"));
    let body = &output[start..];
    let body = body.split("\n\n").next().unwrap();
    let line = body
        .lines()
        .find(|l| l.split_whitespace().next() == Some(joint))
        .unwrap_or_else(|| panic!("no {joint} in:\n{body}"));
    line.split_whitespace().skip(1).map(str::to_string).collect()
}

#[test]
fn python_example_passes_safe_targets() {
    let Some(py) = python() else { return };
    let out = stdout_ok(&python_demo(py, &[]));
    assert_eq!(row(&out, 1, "shoulder"), ["0.05", "PASS", "0.05rad"]);
    assert_eq!(row(&out, 1, "elbow"), ["-0.05", "PASS", "-0.05rad"]);
    assert_eq!(row(&out, 1, "gripper"), ["0.06", "PASS", "0.06m"]);
}

#[test]
fn python_example_blocks_unsafe_ai_targets_and_the_joint_stays_put() {
    let Some(py) = python() else { return };
    let out = stdout_ok(&python_demo(py, &[]));
    let shoulder = row(&out, 2, "shoulder");
    assert_eq!(shoulder[..3], ["9.9", "REJECT", "0.05rad"], "{out}");
    assert!(shoulder.join(" ").contains("exceeds ratelimit"), "{shoulder:?}");
    assert_eq!(row(&out, 2, "elbow")[1], "PASS", "one bad joint does not block the others");

    let elbow = row(&out, 3, "elbow");
    assert_eq!(elbow[..2], ["nan", "REJECT"], "{out}");
    assert!(elbow.join(" ").contains("not finite"), "{elbow:?}");
    let gripper = row(&out, 3, "gripper");
    assert_eq!(gripper[..2], ["0.5", "REJECT"], "{out}");
    assert!(gripper.join(" ").contains("out of range"), "{gripper:?}");
    // The motor column repeats round 2's value: nothing was clipped to a limit.
    assert_eq!(elbow[2], row(&out, 2, "elbow")[2]);
    assert_eq!(gripper[2], row(&out, 2, "gripper")[2]);
}

#[test]
fn python_example_holds_the_joint_whose_sensor_is_nan() {
    let Some(py) = python() else { return };
    let out = stdout_ok(&python_demo(py, &[]));
    let gripper = row(&out, 4, "gripper");
    assert_eq!(gripper[1], "HOLD", "{out}");
    assert_eq!(gripper[2], row(&out, 3, "gripper")[2], "the held joint must not move");
    assert!(gripper.join(" ").contains("missing sensor"), "{gripper:?}");
}

#[test]
fn python_example_reports_joints_without_a_target() {
    let Some(py) = python() else { return };
    let out = stdout_ok(&python_demo(py, &[]));
    let elbow = row(&out, 5, "elbow");
    assert_eq!(elbow[..2], ["-", "NONE"], "{out}");
    assert_eq!(elbow[2], row(&out, 4, "elbow")[2]);
}

#[test]
fn the_policy_file_decides_the_outcome() {
    let Some(py) = python() else { return };
    let toml = std::fs::read_to_string(root().join("examples/policy/pick_arm.toml")).unwrap();
    assert!(toml.contains("hi = 0.08"), "the gripper limit moved; update this test and QUICKSTART.md");
    let path = tmp("wide_gripper.toml");
    std::fs::write(&path, toml.replace("hi = 0.08", "hi = 0.6")).unwrap();
    let out = stdout_ok(&python_demo(py, &["--policy", path.to_str().unwrap()]));
    assert_eq!(row(&out, 3, "gripper"), ["0.5", "PASS", "0.5m"]);
}

#[test]
fn python_example_refuses_a_bad_policy_before_any_round() {
    let Some(py) = python() else { return };
    let toml = std::fs::read_to_string(root().join("examples/policy/pick_arm.toml")).unwrap();
    // The first file is refused by the policy reader (lo > hi). The second is
    // refused by HUN's own checker: `rod` is not a unit.
    for (name, from, to) in [("lo_hi", "hi = 0.08", "hi = -1.0"), ("unit", "unit = \"m\"", "unit = \"rod\"")] {
        assert!(toml.contains(from));
        let path = tmp(&format!("bad_{name}.toml"));
        std::fs::write(&path, toml.replace(from, to)).unwrap();
        let out = python_demo(py, &["--policy", path.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(2), "{name}: {}{}", text(&out.stdout), text(&out.stderr));
        assert!(!text(&out.stdout).contains("Round"), "{name}: a refused policy must not run");
        let err = text(&out.stderr);
        assert!(err.starts_with("policy refused: ") && !err.contains("Traceback"), "{name}: {err}");
    }
}

/// A fenced block of QUICKSTART.md: its language and its text.
#[cfg(unix)]
fn fenced_blocks(md: &str) -> Vec<(String, String)> {
    let mut blocks = Vec::new();
    let mut lines = md.lines();
    while let Some(l) = lines.next() {
        if let Some(lang) = l.strip_prefix("```") {
            let body: Vec<&str> = lines.by_ref().take_while(|l| *l != "```").collect();
            blocks.push((lang.to_string(), body.join("\n") + "\n"));
        }
    }
    blocks
}

/// Every `bash` block after the build step runs as written, in a directory
/// that looks like the repo root after `cargo build --release`. When a
/// `text` block follows, it must be exactly what the commands print. This
/// covers the C++ example too: the page builds and runs it.
#[cfg(unix)]
#[test]
fn quickstart_commands_print_what_the_page_shows() {
    python();
    let repo = tmp("repo");
    let _ = std::fs::remove_dir_all(&repo);
    std::fs::create_dir_all(repo.join("target/release")).unwrap();
    // Copies, not symlinks: the Python example finds the repo root from its
    // own resolved path, so a link would lead it to the real target/release,
    // which may be missing or stale.
    for d in ["examples", "include", "measure"] {
        let copied = Command::new("cp").arg("-R").arg(root().join(d)).arg(&repo).status().unwrap();
        assert!(copied.success(), "cannot copy {d}");
    }
    let lib = cdylib();
    std::fs::copy(lib, repo.join("target/release").join(lib.file_name().unwrap())).unwrap();
    // The build step also makes the CLI, which compiles the policy (D97).
    std::fs::copy(env!("CARGO_BIN_EXE_hun-interp"), repo.join("target/release/hun-interp")).unwrap();

    let md = std::fs::read_to_string(root().join("docs/QUICKSTART.md")).unwrap();
    let blocks = fenced_blocks(&md);
    let build = blocks
        .iter()
        .position(|(lang, body)| lang == "bash" && body.contains("cargo build --release"))
        .expect("QUICKSTART.md has a build step");
    let (mut ran, mut compared) = (String::new(), 0);
    for (i, (lang, body)) in blocks.iter().enumerate().skip(build + 1) {
        if lang != "bash" {
            continue;
        }
        let shown = blocks.get(i + 1).filter(|(lang, _)| lang == "text").map(|(_, shown)| shown);
        let run = || {
            let out = Command::new("bash").args(["-e", "-c", body]).current_dir(&repo).env_remove("HUN_LIB").output();
            stdout_ok(&out.unwrap())
        };
        let mut printed = run();
        if let Some(shown) = shown {
            // `grep` can hide a late round from `on_time`, so compare again
            // instead. A page that is wrong fails every time.
            for _ in 1..TRIES {
                if &printed == shown {
                    break;
                }
                printed = run();
            }
            assert_eq!(&printed, shown, "QUICKSTART.md does not show what this prints:\n{body}");
            compared += 1;
        }
        ran.push_str(body);
    }
    for needed in ["examples/python/policy_demo.py", "examples/cpp/policy_demo.cpp"] {
        assert!(ran.contains(needed), "QUICKSTART.md no longer runs {needed}");
    }
    assert!(compared >= 4, "only {compared} outputs were compared");
    let _ = std::fs::remove_dir_all(&repo);
}

#[cfg(unix)]
#[test]
fn cpp_example_prints_the_same_as_the_python_example() {
    let py = python().unwrap();
    let hun = tmp("pick_arm.hun");
    stdout_ok(&python_demo(py, &["--emit-hun", hun.to_str().unwrap()]));
    let lib_dir = cdylib().parent().unwrap();
    let exe = tmp("policy_demo_cpp");
    let cxx = std::env::var("CXX").ok().filter(|c| !c.is_empty()).unwrap_or("c++".into());
    let out = Command::new(&cxx)
        .args(["-std=c++17", "-Wall", "-Wextra", "-Werror"])
        .arg(root().join("examples/cpp/policy_demo.cpp"))
        .arg("-I")
        .arg(root().join("include"))
        .arg("-L")
        .arg(lib_dir)
        .arg("-lhun_interp")
        .arg(format!("-Wl,-rpath,{}", lib_dir.display()))
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap_or_else(|e| panic!("cannot run the C++ compiler {cxx}: {e}"));
    assert!(out.status.success(), "{}", text(&out.stderr));
    let cpp = stdout_ok(&on_time(|| Command::new(&exe).arg(&hun).output().unwrap()));
    assert_eq!(cpp, stdout_ok(&python_demo(py, &[])));

    // A program the engine refuses must end in an error, not a round.
    let bad = tmp("bad.hun");
    std::fs::write(&bad, "hun 0\nrobot r { nonsense }\n").unwrap();
    let out = Command::new(&exe).arg(&bad).output().unwrap();
    assert_eq!(out.status.code(), Some(2), "{}{}", text(&out.stdout), text(&out.stderr));
    assert!(!text(&out.stdout).contains("Round"));
}
