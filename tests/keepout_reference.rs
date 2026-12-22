//! D102: HUN's keep-out check against the independent reference evaluator
//! (`measure/keepout/`, owner decision 4, 2026-12-22).
//!
//! The reference (Python, its own URDF reader, kinematics, distance and
//! sweep) found, for every move of three made-up test arms, the smallest
//! clearance between the body and a zone along the whole move. Those
//! numbers are committed in `measure/keepout/expected/`; this test needs no
//! Python. For each arm it compiles the scenario's policy file with
//! `hun-interp policy compile` (so the URDF reading and unit conversion are
//! checked too), then asks HUN's check about every move:
//!
//! - a move HUN accepts must keep at least `track` from every zone in the
//!   reference (soundness; no tolerance, because a reference sample is a
//!   real pose on the move);
//! - a move HUN refuses for a zone must come within step/2 + track of one
//!   in the reference, give or take the reference's 0.5 mm resolution
//!   (HUN is not more cautious than it says).

use hun_interp::keepout::Kin;
use std::path::Path;
use std::process::Command;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn program(arm: &str) -> String {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("keepout-ref-{}-{arm}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("program.hun");
    let policy = root().join(format!("measure/keepout/scenarios/{arm}/policy.toml"));
    let o = Command::new(env!("CARGO_BIN_EXE_hun-interp"))
        .args(["policy", "compile", policy.to_str().unwrap(), "-o", out.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    std::fs::read_to_string(out).unwrap()
}

fn moves(path: &Path) -> Vec<(Vec<f64>, Vec<f64>, String)> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (body, tag) = l.split_once('#').unwrap();
            let (a, b) = body.split_once('|').unwrap();
            let p = |s: &str| s.split_whitespace().map(|x| x.parse::<f64>().unwrap()).collect::<Vec<_>>();
            (p(a), p(b), tag.trim().to_string())
        })
        .collect()
}

fn expected(path: &Path) -> Vec<(String, f64)> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|l| {
            let (tag, c) = l.split_once('\t').unwrap();
            (tag.to_string(), c.parse::<f64>().unwrap())
        })
        .collect()
}

#[test]
fn hun_agrees_with_the_reference_evaluator() {
    let mut summary = Vec::new();
    for arm in ["arm6", "tilted", "urlike"] {
        let mut kin = Kin::from_source(&program(arm)).unwrap().expect("zones");
        let (track, margin) = (kin.track(), kin.move_margin());
        for kind in ["", "-edge"] {
            let dir = root().join(format!("measure/keepout/scenarios/{arm}"));
            let mv = moves(&dir.join(if kind.is_empty() { "moves.txt" } else { "edge-moves.txt" }));
            let want = expected(&root().join(format!("measure/keepout/expected/{arm}{kind}.tsv")));
            assert_eq!(mv.len(), want.len(), "{arm}{kind}: moves and expected results differ in length");
            let (mut accepted, mut zone_refused, mut budget_refused) = (0, 0, 0);
            for (i, ((a, b, tag), (wtag, clearance))) in mv.iter().zip(&want).enumerate() {
                assert_eq!(tag, wtag, "{arm}{kind} move {i}");
                match kin.move_violation(a, b) {
                    None => {
                        accepted += 1;
                        assert!(*clearance >= track, "{arm}{kind} move {i} ({tag}): HUN accepts it, the reference finds {clearance} m < track {track} m");
                    }
                    Some(why) if why.contains("too long to check") => budget_refused += 1,
                    Some(why) => {
                        zone_refused += 1;
                        assert!(*clearance < margin + 5e-4, "{arm}{kind} move {i} ({tag}): HUN refuses it ({why}), the reference finds {clearance} m >= margin {margin} m");
                    }
                }
            }
            if kind == "-edge" {
                assert!(accepted >= mv.len() * 9 / 10, "{arm}: the edge moves were made as accepted moves; {accepted} of {} still are", mv.len());
            }
            summary.push(format!("{arm}{kind}: {} moves, accepted {accepted}, refused for a zone {zone_refused}, over the sample budget {budget_refused}", mv.len()));
        }
    }
    eprintln!("{}", summary.join("\n"));
}
