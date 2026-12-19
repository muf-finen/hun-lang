// B72 CLI fail-closed tests (moved from src/main.rs unit tests in B75:
// cargo only sets CARGO_BIN_EXE_* for integration tests, and CI runs
// cargo test --release on a fresh checkout with no debug binary).

// B72 (measured gap from B71 o14): an unparseable --sensor/--ai/--rounds
// value must fail closed with exit 64 and a message naming the flag —
// never silently drop the value (which looks exactly like "the sensor
// is missing" downstream). Valid forms (bare f64, signed, exponent,
// nan/inf spellings already documented) must keep working.
fn run_cli(args: &[&str]) -> (i32, String) {
    // Integration tests get CARGO_BIN_EXE_<name> from cargo at compile
    // time pointing at the binary built for this profile. (B72 originally
    // lived in the bin's unit tests where that var is never set and no
    // target/debug binary exists on a fresh CI checkout — local runs
    // passed only because a stale debug binary was lying around.)
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let out = std::process::Command::new(exe)
        .args(args)
        .output()
        .expect("run hun-interp");
    let code = out.status.code().unwrap_or(-1);
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (code, text)
}

#[test]
fn cli_bad_numeric_values_fail_closed() {
    let prog = "examples/hello.hun";
    // unit-suffixed value is the B71 case: must NOT be silently dropped
    let (code, text) = run_cli(&[prog, "--sensor", "force0=3.0N"]);
    assert_eq!(code, 64, "--sensor with unit suffix must exit 64, got {code}: {text}");
    assert!(text.contains("--sensor"), "error must name the flag: {text}");
    // garbage ai value must not become a silent 0.0 proposal (B58 mirror)
    let (code, text) = run_cli(&[prog, "--ai", "shoulder=abc"]);
    assert_eq!(code, 64, "--ai garbage must exit 64, got {code}: {text}");
    assert!(text.contains("--ai"), "error must name the flag: {text}");
    // garbage rounds must not silently become 1
    let (code, text) = run_cli(&[prog, "--rounds", "xyz"]);
    assert_eq!(code, 64, "--rounds garbage must exit 64, got {code}: {text}");
    assert!(text.contains("--rounds"), "error must name the flag: {text}");
    // missing value after flag is a usage error, not a silent default
    let (code, text) = run_cli(&[prog, "--sensor"]);
    assert_eq!(code, 64, "dangling --sensor must exit 64, got {code}: {text}");
    assert!(text.contains("--sensor"), "error must name the flag: {text}");
    // B72 review nits: empty key, dangling --ai/--rounds, overflow saturation
    for (flag_args, flag) in [
        (vec![prog, "--sensor", "=5"], "--sensor"),
        (vec![prog, "--ai", "=5"], "--ai"),
        (vec![prog, "--ai"], "--ai"),
        (vec![prog, "--rounds"], "--rounds"),
        (vec![prog, "--sensor", "force0=1e999"], "--sensor"),
        (vec![prog, "--ai", "shoulder=1e999"], "--ai"),
        (vec![prog, "--sensor", "k5"], "--sensor"),
    ] {
        let (code, text) = run_cli(&flag_args);
        assert_eq!(code, 64, "{flag_args:?} must exit 64, got {code}: {text}");
        assert!(text.contains(flag), "error must name {flag}: {text}");
    }
    // valid forms still work end-to-end
    for args in [
        vec![prog, "--sensor", "force0=3.0"],
        vec![prog, "--sensor", "force0=-2.5e1"],
        vec![prog, "--sensor", "force0=nan"],
        vec![prog, "--ai", "shoulder=0.5"],
        vec![prog, "--rounds", "2"],
    ] {
        let (code, text) = run_cli(&args);
        assert_eq!(code, 0, "valid form {args:?} must run ok, got {code}: {text}");
    }
}

// B82 (Phase D): --check validates parse+HIR gate only — it must never
// execute the program (no prints, no motors, no reject/trap from runtime).
#[test]
fn cli_check_mode_validates_without_running() {
    // legal program: check passes with exit 0 and prints CHECK OK,
    // and the program's own print output must NOT appear.
    let (code, text) = run_cli(&["examples/hello.hun", "--check"]);
    assert_eq!(code, 0, "--check on legal program must exit 0, got {code}: {text}");
    assert!(text.contains("CHECK OK"), "--check must report CHECK OK: {text}");
    // illegal program (unguarded set in examples/bad_direct_ai.hun): the
    // HIR gate rejects it at check time too, exit 2 like a normal run.
    let (code, text) = run_cli(&["examples/bad_direct_ai.hun", "--check"]);
    assert_eq!(code, 2, "--check on illegal program must exit 2, got {code}: {text}");
    assert!(text.contains("COMPILE_ERROR"), "--check failure must name COMPILE_ERROR: {text}");
    // --check with --json: machine-readable ok outcome, no program output.
    let (code, text) = run_cli(&["examples/hello.hun", "--check", "--json"]);
    assert_eq!(code, 0, "--check --json must exit 0, got {code}: {text}");
    assert!(text.contains("\"outcome\":\"ok\""), "--check --json must report ok: {text}");
    assert!(text.contains("\"lines\":[]"), "--check must not execute (no lines): {text}");
}

// B83 (Phase D): compile_error messages must carry the line AND a fix
// hint (exact wording appended, outcome/exit codes unchanged).
#[test]
fn cli_errors_carry_fix_hints() {
    let tmp = TestTmp::new("hun-b83");
    // unit mismatch at guard: hint must name the joint unit to use.
    std::fs::write(
        tmp.join("hun-b83-badunit.hun"),
        "hun 0\nrobot r {\n  joints: s: rad\n  limits: s: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s set s = guard(1.0m, s) return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n",
    )
    .unwrap();
    let f = tmp.join("hun-b83-badunit.hun").to_string_lossy().into_owned();
    let (code, text) = run_cli(&[&f]);
    assert_eq!(code, 2, "unit mismatch must exit 2, got {code}: {text}");
    assert!(text.contains("unit mismatch"), "error must keep its kind: {text}");
    assert!(text.contains("hint:"), "error must carry a fix hint: {text}");
    assert!(text.contains("rad"), "hint must name the joint unit: {text}");
    // missing deadline: hint must show the deadline form.
    std::fs::write(
        tmp.join("hun-b83-nodead.hun"),
        "hun 0\nrobot r {\n  joints: s: rad\n  limits: s: -3.0rad..3.0rad\n  reflex c() -> rad { return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n",
    )
    .unwrap();
    let f2 = tmp.join("hun-b83-nodead.hun").to_string_lossy().into_owned();
    let (code, text) = run_cli(&[&f2]);
    assert_eq!(code, 2);
    assert!(text.contains("hint:") && text.contains("deadline"), "deadline hint missing: {text}");
    // unguarded set via the shipped example: hint must name guard().
    let (code, text) = run_cli(&["examples/bad_direct_ai.hun"]);
    assert_eq!(code, 2);
    assert!(text.contains("hint:") && text.contains("guard("), "guard hint missing: {text}");
}

// B84 (Phase D): --fmt reprints the parsed program canonically without
// executing it; the reprint must parse+check identically and the messy
// spacing of the input must be normalized away.
#[test]
fn cli_fmt_mode_reprints_canonically() {
    let dir = TestTmp::new("hun-b84");
    let messy = dir.join("hun-b84-messy.hun");
    std::fs::write(&messy, "hun 0\nrobot   r{joints:s:rad\nlimits:s:-3.0rad..3.0rad\nreflex c()->rad{deadline 0.002s\nset s=guard( 0.5rad,s )\nreturn 0.0rad}\nthink p()->dimensionless{deadline 0.1s return 0.0}\nmain{print(1)}}\n").unwrap();
    let messy_s = messy.to_string_lossy().into_owned();
    let (code, text) = run_cli(&[&messy_s, "--fmt"]);
    assert_eq!(code, 0, "--fmt must exit 0, got {code}: {text}");
    assert!(text.contains("hun 0"), "--fmt must emit a program: {text}");
    assert!(!text.contains("robot   r{"), "--fmt must normalize spacing: {text}");
    assert!(text.contains("joints: s: rad"), "--fmt must canonicalize joints line: {text}");
    assert!(text.contains("deadline 0.002s"), "--fmt must keep deadline: {text}");
    // round-trip: formatting the formatted output is a fixed point, and
    // the formatted form still runs (guard reaches the motor).
    let canon = dir.join("hun-b84-canon.hun");
    std::fs::write(&canon, &text).unwrap();
    let canon_s = canon.to_string_lossy().into_owned();
    let (code2, text2) = run_cli(&[&canon_s, "--fmt"]);
    assert_eq!(code2, 0);
    assert_eq!(text2, text, "--fmt must be idempotent");
    let (code3, text3) = run_cli(&[&canon_s]);
    assert_eq!(code3, 0, "formatted program must still run: {text3}");
    assert!(text3.contains("OK"), "formatted program must run ok: {text3}");
    // unparseable input: --fmt fails like a compile error, never guesses.
    let bad = dir.join("hun-b84-bad.hun");
    std::fs::write(&bad, "hun 0\nrobot {\n").unwrap();
    let (code4, _text4) = run_cli(&[&bad.to_string_lossy(), "--fmt"]);
    assert_eq!(code4, 2, "--fmt on unparseable input must exit 2");
}

// B86 (Phase D): PARSE errors carry line AND column (line:col from the
// token stream). HIR-gate errors still carry line only: HExpr/HStmt store
// line numbers but no column (AST Expr/Stmt tuples carry line only), and
// threading columns through every AST node is a larger change than this
// slice — recorded honestly instead of faking a column. Outcome/exit
// codes unchanged on both paths.
#[test]
fn cli_errors_carry_line_and_column() {
    let dir = TestTmp::new("hun-b85");
    // parse-level error on line 2 (robot with no name): line:col required.
    let bad = dir.join("hun-b86-parse.hun");
    std::fs::write(&bad, "hun 0
robot   {
").unwrap();
    let (code, text) = run_cli(&[&bad.to_string_lossy()]);
    assert_eq!(code, 2, "parse error must exit 2, got {code}: {text}");
    assert!(text.contains("line 2:"), "parse error must keep line: {text}");
    let has_col = text.split_whitespace().any(|w| {
        w.starts_with("2:") && w[2..].trim_end_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().map(|c| (1..=200).contains(&c)).unwrap_or(false)
    });
    assert!(has_col, "parse error must carry a real column after 2::: {text}");
    // HIR-gate error (unit mismatch): line present, outcome/rc unchanged;
    // column is NOT claimed on this path (see header comment).
    let f = dir.join("hun-b86-hir.hun");
    std::fs::write(&f, "hun 0
robot r {
  joints: s: rad
  limits: s: -3.0rad..3.0rad
    reflex c() -> rad { deadline 0.002s set s = guard(1.0m, s) return 0.0rad }
  think p() -> dimensionless { deadline 0.1s return 0.0 }
  main { print(1) }
}
").unwrap();
    let (code2, text2) = run_cli(&[&f.to_string_lossy()]);
    assert_eq!(code2, 2, "unit mismatch must exit 2, got {code2}: {text2}");
    assert!(text2.contains("line 5: unit mismatch"), "HIR error keeps line form: {text2}");
}

// B87 (Phase D, DECISIONS D20): kg is a new base unit (additive only).
// kg arithmetic, F=ma forms (N/kg = m/s2, kg*m/s2 = N), and kg joints
// must work; existing programs are untouched.
#[test]
fn cli_kg_unit_is_additive() {
    let dir = TestTmp::new("hun-b86");
    let f = dir.join("hun-b87-kg.hun");
    std::fs::write(&f, "hun 0\nrobot r {\n  joints: payload: kg\n  limits: payload: 0.0kg..5.0kg\n  reflex c() -> kg { deadline 0.002s\n    set payload = guard(1.0kg + 0.5kg, payload)\n    return 0.0kg }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1.0kg + 0.5kg) print(9.8m/s2) }\n}\n").unwrap();
    // NOTE: main prints a literal m/s2 value (kg is the feature here); the
    // derived-unit path N/kg is asserted in the F=ma program below.
    let (code, text) = run_cli(&[&f.to_string_lossy()]);
    assert_eq!(code, 0, "kg program must run ok, got {code}: {text}");
    assert!(text.contains("1.50kg"), "kg addition must print 1.50kg: {text}");
    // F=ma: N ÷ kg = m/s2, and kg × m/s2 = N
    let f2 = dir.join("hun-b87-fma.hun");
    std::fs::write(&f2, "hun 0\nrobot r {\n  joints: s: rad\n  limits: s: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { let acc = 9.8N / 1.0kg print(acc) let f = 2.0kg * acc print(f) }\n}\n").unwrap();
    let (code2, text2) = run_cli(&[&f2.to_string_lossy()]);
    assert_eq!(code2, 0, "F=ma program must run ok, got {code2}: {text2}");
    assert!(text2.contains("m/s2"), "N/kg must print in m/s2: {text2}");
    assert!(text2.contains("19.60N"), "kg*(m/s2) must print in N: {text2}");
}

// B88: kg/m-s2 declarations and --fmt round-trip. B87 shipped kg/m-s2
// literals and dimension rules but `m/s2` as a declared joint unit failed
// to parse (ident token `s2` vs sym-only handling in parse_unit).
#[test]
fn cli_kg_declarations_and_fmt_roundtrip() {
    let dir = TestTmp::new("hun-b87");
    let f = dir.join("hun-b88-kgacc.hun");
    std::fs::write(&f, "hun 0\nrobot r {\n  joints: acc: m/s2, payload: kg\n  limits: acc: -10.0m/s2..10.0m/s2, payload: 0.0kg..5.0kg\n  ratelimits: payload: 1.0kg\n  reflex c() -> m/s2 { deadline 0.002s\n    set acc = guard(9.8N / 1.0kg, acc)\n    return 0.0m/s2 }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(2.0kg * 9.8m/s2) }\n}\n").unwrap();
    let (code, text) = run_cli(&[&f.to_string_lossy()]);
    assert_eq!(code, 0, "m/s2 joint declaration must run, got {code}: {text}");
    assert!(text.contains("19.60N"), "F=ma print must be N: {text}");
    let (code2, fmt) = run_cli(&[&f.to_string_lossy(), "--fmt"]);
    assert_eq!(code2, 0, "--fmt on kg program must exit 0, got {code2}: {fmt}");
    assert!(fmt.contains("acc: m/s2"), "fmt must keep m/s2 declaration: {fmt}");
    assert!(fmt.contains("payload: kg"), "fmt must keep kg declaration: {fmt}");
    let f2 = dir.join("hun-b88-kgacc-fmt.hun");
    std::fs::write(&f2, &fmt).unwrap();
    let (code3, _t3) = run_cli(&[&f2.to_string_lossy()]);
    assert_eq!(code3, 0, "formatted kg program must still run");
    let (code4, fmt2) = run_cli(&[&f2.to_string_lossy(), "--fmt"]);
    assert_eq!(code4, 0);
    assert_eq!(fmt2, fmt, "--fmt must be idempotent on kg programs");
}

// M4 Phase B step 4: --check (parse+HIR gate, no execution) must agree
// with a real run on whether the program is a compile_error, over the
// whole shipped corpus (examples + both safety suites). Contract:
//   --check rc=2  <=>  real run rc=2 (compile_error)
//   --check rc=0  <=>  real run rc in {0,3,4} (ok/reject/trap are runtime
//                      outcomes the checker cannot and must not foresee)
// Any disagreement in either direction is a checker-vs-runtime hole:
// a program --check accepts but the gate rejects at run time, or worse,
// a program --check rejects that would have run.
#[test]
fn check_agrees_with_real_run_on_corpus() {
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for pat in ["examples/*.hun", "safety-tests/danger/*.hun", "safety-tests/safe/*.hun",
                "safety-tests-v2/danger/*.hun", "safety-tests-v2/safe/*.hun"] {
        let dir = pat.trim_end_matches("/*.hun");
        for e in std::fs::read_dir(dir).expect("corpus dir").flatten() {
            let p = e.path();
            if p.extension().map(|x| x == "hun").unwrap_or(false) { files.push(p); }
        }
    }
    files.sort();
    assert!(files.len() >= 60, "corpus unexpectedly small: {}", files.len());
    let mut checked = 0;
    for f in &files {
        let fs = f.to_string_lossy();
        let (cc, ct) = run_cli(&[&fs, "--check", "--json"]);
        let (rc, _rt) = run_cli(&[&fs, "--rounds", "1", "--json"]);
        assert!(cc == 0 || cc == 2, "--check must be controlled (0/2) on {fs}: rc={cc} {ct}");
        if cc == 2 {
            assert_eq!(rc, 2, "--check REJECTS but real run differs on {fs}: check=2 run={rc}");
            assert!(ct.contains("\"outcome\":\"compile_error\""), "--check json must name compile_error on {fs}: {ct}");
        } else {
            assert!(rc == 0 || rc == 3 || rc == 4,
                "--check accepts but real run is not ok/reject/trap on {fs}: run={rc}");
            assert!(!ct.contains("\"outcome\":\"compile_error\""),
                "--check json must not claim compile_error on {fs}: {ct}");
        }
        checked += 1;
    }
    assert_eq!(checked, files.len());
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
