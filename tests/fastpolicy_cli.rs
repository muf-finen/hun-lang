//! D100: a program written by `hun-interp policy compile` takes the policy
//! fast path. Every other parity test is in `src/fastpolicy_parity.rs` (it
//! needs a test-only hook that exists only in the crate's own test build).

use hun_interp::fastpolicy::FastPolicy;
use std::path::Path;

#[test]
fn recognizes_what_policy_compile_writes() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("fastpolicy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for toml in ["examples/policy/pick_arm.toml", "measure/policy/examples/drill_press.toml"] {
        let out = dir.join("p.hun");
        let st = std::process::Command::new(env!("CARGO_BIN_EXE_hun-interp"))
            .args(["policy", "compile", &format!("{}/{toml}", env!("CARGO_MANIFEST_DIR")), "-o", out.to_str().unwrap()])
            .status()
            .unwrap();
        assert!(st.success(), "{toml}");
        let src = std::fs::read_to_string(&out).unwrap();
        assert!(FastPolicy::recognize(&src).is_some(), "{toml} not recognized:\n{src}");
    }
}
