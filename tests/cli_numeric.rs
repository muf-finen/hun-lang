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
