//! D75: `min_period:` is measured from the release of the previous step's
//! commands (the end of the last step that ran) to the start of the next
//! step. Unit tests in `src/lib.rs` (`release_clock`) script HUN's clock;
//! these tests use the real clock through the public API and the C ABI.
//! Every timing assertion here is one that a slow machine cannot break:
//! steps sent at once must be refused while `min_period` is far longer
//! than a step, and a sleep of at least `min_period` must let a step run.

use hun_interp::safety::{SafetyCore, StepInput, Verdict};
use std::ffi::{CStr, CString};
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

fn src(min_period: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  limits: a: -1.0rad..1.0rad\n  min_period: {min_period}\n  hold: keep\n  reflex c() -> rad {{\n    deadline 0.5s\n    if present(proposal_a) {{\n      set a = guard(unwrap_untrusted(proposal_a), a)\n    }}\n    return 0.0rad\n  }}\n  think p() -> dimensionless {{\n    deadline 0.5s\n    propose a = ai(\"a\")\n    return 0.0\n  }}\n  main {{ print(\"ok\") }}\n}}\n"
    )
}

fn too_early(r: &hun_interp::safety::StepReport) -> bool {
    r.verdict == Verdict::Rejected && r.reject_reasons.iter().any(|x| x.contains("step too early"))
}

// Rapid submissions, worker and inline: the same verdicts in both modes.
#[test]
fn rapid_steps_are_refused_until_min_period_after_the_release_in_both_modes() {
    let core = SafetyCore::load(&src("0.2s")).expect("loads");
    let run = |step: &mut dyn FnMut(&StepInput) -> hun_interp::safety::StepReport| {
        let mut v = Vec::new();
        v.push(step(&StepInput::new().propose("a", 0.1)));
        for _ in 0..5 {
            v.push(step(&StepInput::new().propose("a", 0.2)));
        }
        std::thread::sleep(Duration::from_millis(210));
        v.push(step(&StepInput::new().propose("a", 0.2)));
        v.iter().map(|r| (r.verdict, too_early(r))).collect::<Vec<_>>()
    };
    let mut worker = core.open(&[]).expect("open");
    let w = run(&mut |i| worker.step(i));
    let n = core.run_inline(&[], |ctl| run(&mut |i| ctl.step(i))).expect("inline");
    assert_eq!(w, n, "worker and inline must agree");
    assert_eq!(w[0], (Verdict::Accepted, false));
    for (i, r) in w[1..6].iter().enumerate() {
        assert_eq!(*r, (Verdict::Rejected, true), "rapid step {i}");
    }
    assert_eq!(w[6], (Verdict::Accepted, false), "a step 210 ms after the release runs");
}

// Concurrent submissions on one controller: whatever the interleaving, only
// one of the steps that arrive together can run.
#[test]
fn concurrent_steps_on_one_controller_let_exactly_one_through() {
    let core = SafetyCore::load(&src("0.5s")).expect("loads");
    let ctl = Arc::new(Mutex::new(core.open(&[]).expect("open")));
    for round in 0..2 {
        let gate = Arc::new(Barrier::new(8));
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let (ctl, gate) = (ctl.clone(), gate.clone());
                std::thread::spawn(move || {
                    gate.wait();
                    let r = ctl.lock().unwrap().step(&StepInput::new().propose("a", 0.01 * (i + 1) as f64));
                    r.verdict
                })
            })
            .collect();
        let verdicts: Vec<Verdict> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        let accepted = verdicts.iter().filter(|v| **v == Verdict::Accepted).count();
        assert_eq!(accepted, 1, "round {round}: {verdicts:?}");
        std::thread::sleep(Duration::from_millis(520));
    }
}

// The same through the C ABI, where calls on one handle may come from any
// thread at once.
#[test]
fn concurrent_c_abi_steps_on_one_handle_let_exactly_one_through() {
    use hun_interp::ffi::{hun_free_string, hun_session_close, hun_session_open, hun_session_step};
    let s = CString::new(src("0.5s")).unwrap();
    let h = hun_session_open(s.as_ptr(), std::ptr::null(), std::ptr::null());
    assert!(!h.is_null(), "opens");
    let addr = h as usize;
    let gate = Arc::new(Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|i| {
            let gate = gate.clone();
            std::thread::spawn(move || {
                let ai = CString::new(format!("a={}", 0.01 * (i + 1) as f64)).unwrap();
                gate.wait();
                let p = hun_session_step(addr as *mut std::ffi::c_void, ai.as_ptr(), std::ptr::null());
                let json = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
                hun_free_string(p);
                json
            })
        })
        .collect();
    let replies: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let ok = replies.iter().filter(|j| j.contains("\"outcome\":\"ok\"")).count();
    let early = replies.iter().filter(|j| j.contains("step too early")).count();
    hun_session_close(h);
    assert_eq!((ok, early), (1, 7), "{replies:?}");
}

// `InlineController::reopen` drives the same motors, so it keeps the last
// release: the first step after it is checked like any other.
#[test]
fn the_first_step_after_reopen_waits_for_min_period() {
    let core = SafetyCore::load(&src("0.2s")).expect("loads");
    let v = core
        .run_inline(&[], |ctl| {
            let first = ctl.step(&StepInput::new().propose("a", 0.1));
            ctl.reopen(&[]).expect("reopens");
            let right_after = ctl.step(&StepInput::new().propose("a", 0.2));
            std::thread::sleep(Duration::from_millis(210));
            let later = ctl.step(&StepInput::new().propose("a", 0.2));
            (first.verdict, too_early(&right_after), later.verdict)
        })
        .expect("inline");
    assert_eq!(v, (Verdict::Accepted, true, Verdict::Accepted));
}
