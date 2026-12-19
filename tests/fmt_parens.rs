// `--fmt` must keep the meaning of every expression it reprints.
//
// Before this fix `format_program` printed every binary operator as
// `l op r` with no parentheses, so `(1 + 2) * 3` came back as
// `1 + 2 * 3` (9 became 7), `a - (b - c)` became `a - b - c` and
// `-(a + b)` became `-a + b`. A user who ran `--fmt` over a guard
// expression silently changed which value reached the motor.
//
// These tests check three things: fixed cases, a random property test
// (format then re-parse gives the same tree), and an end-to-end CLI run
// where the formatted program commands the same motor value.

use hun_interp::parser::{format_program, parse, Expr, Program, Stmt};
use std::path::PathBuf;
use std::process::Command;

/// Tree shape without line numbers, so a re-parsed program compares
/// equal to the original even though its expressions sit on new lines.
fn shape(e: &Expr) -> String {
    match e {
        Expr::Num(v, u, i, _) => format!("(num {:?} {u:?} {i})", v.to_bits()),
        Expr::StrLit(s, _) => format!("(str {s:?})"),
        Expr::Var(n, _) => format!("(var {n})"),
        Expr::Bin(op, l, r, _) => format!("({op} {} {})", shape(l), shape(r)),
        Expr::Call(n, a, _) => {
            let parts: Vec<String> = a.iter().map(shape).collect();
            format!("(call {n} {})", parts.join(" "))
        }
        Expr::Index(n, i, _) => format!("(index {n} {})", shape(i)),
        Expr::Not(x, _) => format!("(not {})", shape(x)),
    }
}

fn main_exprs(p: &Program) -> Vec<String> {
    p.robot
        .main_body
        .iter()
        .map(|s| match s {
            Stmt::Let(n, e, _) => format!("let {n} {}", shape(e)),
            other => panic!("test programs only use let in main, got {other:?}"),
        })
        .collect()
}

fn program(lets: &[String]) -> String {
    let mut src = String::from(
        "hun 0\nrobot r {\n  joints: s: rad\n  limits: s: -1.0rad..1.0rad\n  hold: keep\n  main {\n",
    );
    for l in lets {
        src.push_str("    ");
        src.push_str(l);
        src.push('\n');
    }
    src.push_str("  }\n}\n");
    src
}

/// Parse, format, re-parse; the two trees must be the same, and a second
/// format must print the same text (idempotent).
fn assert_round_trip(src: &str) {
    let first = parse(src).unwrap_or_else(|e| panic!("source must parse: {e}\n{src}"));
    let printed = format_program(&first);
    let second = parse(&printed).unwrap_or_else(|e| panic!("--fmt output must parse: {e}\n{printed}"));
    assert_eq!(
        main_exprs(&first),
        main_exprs(&second),
        "--fmt changed the expression tree\nsource:\n{src}\nprinted:\n{printed}"
    );
    assert_eq!(format_program(&second), printed, "--fmt must be idempotent\n{printed}");
}

#[test]
fn fmt_keeps_parentheses_that_change_meaning() {
    let cases = [
        "let a = (1 + 2) * 3",
        "let a = 2 * (3 + 4)",
        "let a = (1 - 2) - 3",
        "let a = 1 - (2 - 3)",
        "let a = 8 / (4 / 2)",
        "let a = 8 / (4 * 2)",
        "let a = (8 / 4) * 2",
        "let a = -(1 + 2)",
        "let a = -(2 * 3)",
        "let a = -(-(1 - 2))",
        "let a = 3 * -(1 + 2)",
        "let a = (1 < 2) == (3 < 4)",
        "let a = 1 < 2 == true",
        "let a = (true || false) && false",
        "let a = true || (false && false)",
        "let a = true && (false || true)",
        "let a = ((1 + 2) * (3 - 4)) / (5 + -6)",
        "let a = 0.5rad * (1.0 - 0.25)",
        "let a = !(true && false)",
        "let a = !(1 < 2) || true",
        "let a = -(!true)",
        "let a = !(-1 < 2)",
        "let a = !!false",
    ];
    for c in cases {
        assert_round_trip(&program(&[c.to_string()]));
    }
}

#[test]
fn fmt_drops_only_parentheses_that_change_nothing() {
    let src = program(&[
        "let a = (1 * 2) + 3".to_string(),
        "let b = ((1)) + (2)".to_string(),
        "let c = (1 + 2) + 3".to_string(),
    ]);
    let printed = format_program(&parse(&src).unwrap());
    assert!(printed.contains("let a = 1 * 2 + 3"), "{printed}");
    assert!(printed.contains("let b = 1 + 2"), "{printed}");
    assert!(printed.contains("let c = 1 + 2 + 3"), "{printed}");
    assert_round_trip(&src);
}

/// Small deterministic generator (no dependencies): xorshift64*.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A random expression written with full parentheses, so its parsed tree
/// is exactly the tree we meant, whatever the precedence rules are.
fn gen(r: &mut Rng, depth: u32) -> String {
    if depth == 0 || r.below(4) == 0 {
        return match r.below(4) {
            0 => format!("{}", r.below(10)),
            1 => format!("{}.5", r.below(10)),
            2 => ["x", "y", "z"][r.below(3) as usize].to_string(),
            _ => ["true", "false"][r.below(2) as usize].to_string(),
        };
    }
    match r.below(14) {
        0 => format!("-({})", gen(r, depth - 1)),
        1 => format!("-{}", gen(r, 0)),
        12 => format!("!({})", gen(r, depth - 1)),
        13 => format!("!{}", gen(r, 0)),
        k => {
            let ops = ["+", "-", "*", "/", "<", "<=", "==", "!=", "&&", "||"];
            let op = ops[(k as usize - 2) % ops.len()];
            format!("({} {op} {})", gen(r, depth - 1), gen(r, depth - 1))
        }
    }
}

#[test]
fn fmt_preserves_the_parsed_tree_for_random_expressions() {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..400 {
        let lets: Vec<String> = (0..5).map(|i| format!("let v{i} = {}", gen(&mut r, 5))).collect();
        assert_round_trip(&program(&lets));
    }
}

fn hun_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_hun-interp"))
}

fn run(args: &[&str]) -> (i32, String) {
    let o = Command::new(hun_bin()).args(args).output().expect("run hun-interp");
    let mut s = String::from_utf8_lossy(&o.stdout).to_string();
    s.push_str(&String::from_utf8_lossy(&o.stderr));
    (o.status.code().unwrap_or(-1), s)
}

#[test]
fn fmt_output_commands_the_same_motor_value() {
    let dir = TestTmp::new("hun_fmt_parens");
    std::fs::create_dir_all(&dir).unwrap();
    // (0.1 + 0.2) * 2 = 0.6rad; without parentheses 0.1 + 0.4 = 0.5rad.
    let src = "hun 0\nrobot r {\n  joints: s: rad\n  limits: s: -1.0rad..1.0rad\n  hold: keep\n  reflex control() -> rad {\n    deadline 0.002s\n    return 0.0rad\n  }\n  think plan() -> dimensionless {\n    deadline 0.1s\n    return 0.0\n  }\n  main {\n    set s = guard((0.1rad + 0.2rad) * 2.0, s)\n  }\n}\n";
    let orig = dir.join("orig.hun");
    std::fs::write(&orig, src).unwrap();
    let (code, printed) = run(&[orig.to_str().unwrap(), "--fmt"]);
    assert_eq!(code, 0, "--fmt failed: {printed}");
    let formatted = dir.join("fmt.hun");
    std::fs::write(&formatted, &printed).unwrap();
    let (c1, a) = run(&[orig.to_str().unwrap(), "--json"]);
    let (c2, b) = run(&[formatted.to_str().unwrap(), "--json"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((c1, c2), (0, 0), "both runs must succeed:\n{a}\n{b}");
    assert!(a.contains("0.60rad"), "original must command 0.60rad: {a}");
    assert_eq!(a, b, "formatted program must behave the same\nformatted:\n{printed}");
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
