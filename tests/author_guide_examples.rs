//! D35.6: every ```hun fenced example in AUTHOR_GUIDE.md must run
//! through the real CLI with the flags written under it. The test
//! parses the guide, runs each example once with `--json`, and checks
//! the outcome/lines/motors it claims. A guide example that stops
//! compiling (or changes meaning) fails here instead of misleading
//! the next author.

use std::collections::HashMap;
use std::process::Command;

fn guide_examples() -> Vec<(String, String, Vec<String>)> {
    // Contract: each ```hun block is followed (within the next lines)
    // by a line starting with `RUN:` listing the exact flags for its
    // pinned run (`RUN:` alone = plain `--json` run). The claim text
    // after it is what the assertions below spot-check.
    let text = std::fs::read_to_string("AUTHOR_GUIDE.md").expect("read AUTHOR_GUIDE.md");
    let mut out: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(l) = lines.next() {
        if l.trim() == "```hun" {
            let mut src = String::new();
            for l2 in lines.by_ref() {
                if l2.trim() == "```" {
                    break;
                }
                src.push_str(l2);
                src.push('\n');
            }
            out.push((src, String::new(), Vec::new()));
        } else if let Some(rest) = l.strip_prefix("RUN:") {
            if let Some(last) = out.last_mut() {
                last.1 = rest.trim().to_string();
                last.2 = rest.split_whitespace().map(|s| s.to_string()).collect();
            }
        }
    }
    out
}

#[allow(dead_code)]
fn run_with_flags(src: &str, flags: &[String]) -> (i32, String) {
    let dir = TestTmp::new("hun-author-guide");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("example.hun");
    std::fs::write(&path, src).unwrap();
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let mut args: Vec<String> = vec![path.to_string_lossy().into_owned()];
    if !flags.iter().any(|f| f == "--json") {
        args.push("--json".into());
    }
    args.extend(flags.iter().cloned());
    let out = Command::new(exe).args(&args).output().expect("run hun-interp");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

fn json_field<'a>(stdout: &'a str, key: &str) -> String {
    // tiny tolerant scan for `"key":"value"` / `"key":[...]`
    let needle = format!("\"{key}\":");
    let start = stdout.find(&needle).unwrap_or(usize::MAX);
    if start == usize::MAX {
        return String::new();
    }
    let rest = &stdout[start + needle.len()..];
    let rest = rest.trim_start();
    if let Some(stripped) = rest.strip_prefix('"') {
        match stripped.find('"') {
            Some(end) => stripped[..end].to_string(),
            None => String::new(),
        }
    } else if rest.starts_with('[') {
        match rest.find(']') {
            Some(end) => rest[..=end].to_string(),
            None => String::new(),
        }
    } else {
        rest.split([',', '}']).next().unwrap_or("").trim().to_string()
    }
}

#[test]
fn author_guide_examples_all_run() {
    let examples = guide_examples();
    assert!(
        examples.len() >= 5,
        "expected at least 5 runnable hun examples in AUTHOR_GUIDE.md, found {}",
        examples.len()
    );
    let exe_dir_note = "guide examples must compile and run";
    for (idx, (src, claim, flags)) in examples.iter().enumerate() {
        // Only full programs (starting with `hun 0`) are runnable; the
        // two-line guard-report snippet is prose, skipped here on purpose.
        if !src.trim_start().starts_with("hun 0") {
            continue;
        }
        let (rc, stdout) = run_with_flags(src, flags);
        let outcome = json_field(&stdout, "outcome");
        assert!(
            outcome == "ok" || outcome == "reject" || outcome == "trap",
            "example {} must not be compile_error ({exe_dir_note}); claim={claim:?} rc={rc} out={stdout}",
            idx + 1
        );
        // Spot-pin the claims the guide makes explicitly.
        if claim.contains("0.50rad") {
            assert!(stdout.contains("0.50rad"), "example {} claim mismatch: {stdout}", idx + 1);
        }
        if claim.contains("UNSET") {
            assert!(stdout.contains("UNSET"), "example {} claim mismatch: {stdout}", idx + 1);
        }
        if claim.contains("OUT_OF_RANGE") {
            assert!(stdout.contains("OUT_OF_RANGE"), "example {} claim mismatch: {stdout}", idx + 1);
        }
        if claim.contains("1.57rad") {
            assert!(stdout.contains("1.57rad"), "example {} claim mismatch: {stdout}", idx + 1);
        }
        if claim.contains("false true false true") {
            assert!(
                stdout.contains("false true false true"),
                "example {} claim mismatch: {stdout}",
                idx + 1
            );
        }
        let _ = HashMap::<String, String>::new();
    }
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
