//! D102: keep-out zones in policy files. `hun-interp policy compile` reads
//! the robot description (URDF) the policy names, checks its sha256, and
//! writes the arm's joint chain and the zones into the program, where the
//! engine checks every move.

use hun_interp::safety::{SafetyCore, StepInput, Verdict};
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn tmp_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("policy-keepout-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hun(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hun-interp")).args(args).output().expect("run hun-interp");
    let text = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n");
    (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
}

const POLICY: &str = include_str!("../examples/keepout/arm6.toml");
const URDF: &str = include_str!("../examples/keepout/arm6.urdf");

/// A copy of the example in its own folder, with `edit` applied to the
/// policy and `urdf_edit` to the robot description.
fn example(name: &str, edit: impl Fn(&str) -> String, urdf_edit: impl Fn(&str) -> String) -> PathBuf {
    let dir = tmp_dir(name);
    std::fs::write(dir.join("arm6.urdf"), urdf_edit(URDF)).unwrap();
    let policy = dir.join("arm6.toml");
    // A Windows checkout can give the example CRLF line ends; the edits
    // in these tests match LF text, so they work on the LF form.
    std::fs::write(&policy, edit(&POLICY.replace("\r\n", "\n"))).unwrap();
    policy
}

fn compile_ok(policy: &Path) -> String {
    let out = tmp_dir(&format!("out-{}", policy.parent().unwrap().file_name().unwrap().to_string_lossy())).join("compiled.hun");
    let (rc, stdout, stderr) = hun(&["policy", "compile", policy.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert_eq!(rc, 0, "{stdout}{stderr}");
    std::fs::read_to_string(out).unwrap()
}

fn refused(policy: &Path) -> String {
    let (rc, stdout, stderr) = hun(&["policy", "check", policy.to_str().unwrap()]);
    assert_eq!((rc, stdout.as_str()), (2, "COMPILE_ERROR\n"), "{stderr}");
    stderr
}

#[test]
fn the_example_compiles_and_its_zones_stop_the_arm() {
    let program = compile_ok(&root().join("examples/keepout/arm6.toml"));
    for line in ["  chain: j1 revolute 0.0m 0.0m 0.3m", "  body: radius 0.05m, calibration 0.0m, track 0.005m, step 0.01m, urdf \"sha256:", "  keepout: table 0.3m..1.2m", "  keepin: -1.5m..1.5m"] {
        assert!(program.contains(line), "{line:?} missing from:\n{program}");
    }
    let core = SafetyCore::load(&program).expect("the program passes HUN's gate");
    let mut ctl = core.open(&[("j1", -1.0), ("j2", 0.0), ("j3", 0.0), ("j4", 0.0), ("j5", 0.0), ("j6", 0.0)]).unwrap();
    let mut verdicts = Vec::new();
    for i in 1..=14 {
        let q = 0.1 * i as f64;
        let r = ctl.step(&StepInput::new().propose("j2", q).propose("j3", q));
        verdicts.push(r.verdict);
        if r.verdict != Verdict::Accepted {
            assert!(r.reject_reasons.iter().any(|m| m.contains("'table'")), "{:?}", r.reject_reasons);
            break;
        }
    }
    assert_eq!(verdicts.last(), Some(&Verdict::Rejected), "{verdicts:?}");
}

#[test]
fn a_policy_without_zones_compiles_as_before() {
    // The zone tables are the only change; without them the program has
    // no zone lines (byte equality with the prototype is in policy_cli.rs).
    let p = example("nozones", |s| s.split("[workspace]").next().unwrap().to_string(), |u| u.to_string());
    let program = compile_ok(&p);
    assert!(!program.contains("chain:") && !program.contains("keepout:"), "{program}");
}

#[test]
fn mistakes_are_refused_with_their_line() {
    let same = |u: &str| u.to_string();
    let cases: Vec<(&str, PathBuf, &str)> = vec![
        ("hash", example("hash", |s| s.replace("12a0aa80", "22a0aa80"), same), "changed since"),
        ("edited urdf", example("edited", |s| s.to_string(), |u| u.replace("0 0 0.40", "0 0 0.45")), "changed since"),
        ("no hash", example("nohash", |s| s.lines().filter(|l| !l.starts_with("urdf_sha256")).collect::<Vec<_>>().join("\n"), same), "this file's is \"12a0aa80"),
        ("no file", example("nofile", |s| s.replace("urdf = \"arm6.urdf\"", "urdf = \"missing.urdf\""), same), "cannot read"),
        ("joint missing", example("missing", |s| s.replace("[joints.j6]", "[joints.k6]"), same), "no joint 'j6'"),
        ("unit", example("unit", |s| s.replacen("unit = \"rad\"", "unit = \"m\"", 1), same), "needs rad or deg"),
        ("wider than urdf", example("wide", |s| s.replacen("lo = -3.0", "lo = -3.5", 1), same), "has lo = -3.5 rad, below arm6.urdf's lower limit -3 rad"),
        ("hold zero", example("zero", |s| s.replace("hold = \"keep\"", "hold = \"zero\""), same), "hold = \"zero\""),
        ("no workspace", example("nows", |s| s.replace("[workspace]", "[workspace_]"), same), "unknown key"),
        ("zones without workspace", example("onlyzones", |s| {
            let (head, rest) = s.split_once("[workspace]").unwrap();
            format!("{head}{}", &rest[rest.find("[keep_out.table]").unwrap()..])
        }, same), "need [workspace]"),
        ("workspace without zones", example("nozone", |s| s.split("[keep_out.table]").next().unwrap().to_string(), same), "at least one zone"),
        ("box", example("box", |s| s.replace("max = [1.2, 1.0, 0.1]", "max = [0.2, 1.0, 0.1]"), same), "below max"),
        ("box size", example("boxsize", |s| s.replace("max = [1.2, 1.0, 0.1]", "max = [1.2, 1.0]"), same), "three finite numbers"),
        ("unknown key", example("key", |s| s.replace("radius = 0.05", "radius = 0.05\nradiuss = 0.05"), same), "unknown key \"radiuss\""),
        ("branching urdf", example("branch", |s| s.to_string(), |u| u.replace("</robot>", "<link name=\"x\"/><joint name=\"jx\" type=\"revolute\"><parent link=\"l3\"/><child link=\"x\"/><axis xyz=\"0 0 1\"/><limit lower=\"-1\" upper=\"1\"/></joint></robot>")), "changed since"),
        ("xacro", example("xacro", |s| s.to_string(), |u| u.replace("<link name=\"base\"/>", "<xacro:property name=\"a\" value=\"1\"/><link name=\"base\"/>")), "changed since"),
    ];
    for (what, policy, want) in cases {
        let e = refused(&policy);
        assert!(e.contains(want), "{what}: want {want:?} in {e}");
        assert!(e.contains(": line ") || what == "no file", "{what}: no line number in {e}");
    }
}

/// The URDF reader's refusals reach the user, once the hash matches.
#[test]
fn urdf_problems_are_reported_when_the_hash_matches() {
    let fix_hash = |urdf: &str| -> Box<dyn Fn(&str) -> String> {
        let hash = hash_of(urdf.as_bytes());
        Box::new(move |s: &str| s.replace("12a0aa80671446016301f65a4b77edf9ef5bff07b4ec41f75e6acae33a9063ea", &hash))
    };
    let branched = URDF.replace("</robot>", "<link name=\"x\"/><joint name=\"jx\" type=\"revolute\"><parent link=\"l3\"/><child link=\"x\"/><axis xyz=\"0 0 1\"/><limit lower=\"-1\" upper=\"1\"/></joint></robot>");
    let p = example("branch2", fix_hash(&branched), |_| branched.clone());
    assert!(refused(&p).contains("tip"));
    let p = example("branch3", |s| fix_hash(&branched)(s).replace("unit = \"m\" ", "tip = \"tool\"\nunit = \"m\" "), |_| branched.clone());
    assert!(refused(&p).contains("joint jx moves"));
    let xacro = URDF.replace("<link name=\"base\"/>", "<xacro:property name=\"a\" value=\"1\"/><link name=\"base\"/>");
    let p = example("xacro2", fix_hash(&xacro), |_| xacro.clone());
    assert!(refused(&p).contains("xacro"));
}

/// The hash the compiler computes, read from its own message.
fn hash_of(urdf: &[u8]) -> String {
    let dir = tmp_dir(&format!("hash-{}", urdf.len()));
    std::fs::write(dir.join("arm6.urdf"), urdf).unwrap();
    let policy = dir.join("arm6.toml");
    std::fs::write(&policy, POLICY.lines().filter(|l| !l.starts_with("urdf_sha256")).collect::<Vec<_>>().join("\n")).unwrap();
    let e = refused(&policy);
    let at = e.find("this file's is \"").unwrap() + "this file's is \"".len();
    e[at..at + 64].to_string()
}

#[test]
fn calibration_is_required_and_written_into_the_program() {
    let p = example("nocal", |s| s.lines().filter(|l| !l.starts_with("calibration")).collect::<Vec<_>>().join("\n"), |u| u.to_string());
    assert!(refused(&p).contains("needs calibration"));
    let p = example("cal", |s| s.replace("calibration = 0.0", "calibration = 0.004"), |u| u.to_string());
    assert!(compile_ok(&p).contains("calibration 0.004m"));
    let p = example("calmm", |s| s.replace("unit = \"m\" ", "unit = \"mm\" ").replace("radius = 0.05", "radius = 50.0").replace("calibration = 0.0", "calibration = 3.0").replace("track = 0.005", "track = 5.0").replace("step = 0.01", "step = 10.0")
        .replace("[0.3, -1.0, -0.5]", "[300.0, -1000.0, -500.0]").replace("[1.2, 1.0, 0.1]", "[1200.0, 1000.0, 100.0]")
        .replace("[-1.0, 0.45, -0.5]", "[-1000.0, 450.0, -500.0]").replace("[1.5, 2.0, 2.5]", "[1500.0, 2000.0, 2500.0]")
        .replace("[0.8, -0.06, 0.1]", "[800.0, -60.0, 100.0]").replace("[0.95, 0.06, 0.6]", "[950.0, 60.0, 600.0]")
        .replace("[-1.5, -1.5, -0.1]", "[-1500.0, -1500.0, -100.0]").replace("[1.5, 1.5, 2.0]", "[1500.0, 1500.0, 2000.0]"), |u| u.to_string());
    let prog = compile_ok(&p);
    assert!(prog.contains("body: radius 0.05m, calibration 0.003m, track 0.005m, step 0.01m"), "{prog}");
    assert!(prog.contains("keepout: table 0.3m..1.2m -1.0m..1.0m -0.5m..0.1m"), "{prog}");
}

/// URDF ignores lower and upper on a continuous joint, so a
/// `<limit effort velocity>` there does not limit the policy (the policy's
/// own limits are the only ones).
#[test]
fn a_continuous_joint_takes_its_limits_from_the_policy() {
    let urdf = URDF
        .replace("<joint name=\"j6\" type=\"revolute\">", "<joint name=\"j6\" type=\"continuous\">")
        .replace("<axis xyz=\"0 0 1\"/><limit lower=\"-3.0\" upper=\"3.0\"/></joint>\n  <joint name=\"tool_mount\"", "<axis xyz=\"0 0 1\"/><limit effort=\"10\" velocity=\"2\"/></joint>\n  <joint name=\"tool_mount\"");
    assert!(urdf.contains("type=\"continuous\"") && urdf.contains("effort=\"10\""), "the edits must apply");
    let hash = hash_of(urdf.as_bytes());
    let p = example("continuous", |s| s.replace("12a0aa80671446016301f65a4b77edf9ef5bff07b4ec41f75e6acae33a9063ea", &hash), |_| urdf.clone());
    let prog = compile_ok(&p);
    assert!(prog.contains("j6: -3.0rad..3.0rad"), "{prog}");
}

/// A policy limit must lie inside the URDF's limit, compared exactly after
/// the policy value is put in the URDF's unit. No tolerance: 90 degrees is
/// 1.5707963267948966 rad, above a URDF limit written as 1.5707963, so it
/// is refused, and the error gives the highest value that fits. The same
/// limit written to full precision is accepted.
#[test]
fn a_policy_limit_beyond_the_urdf_limit_is_refused_without_tolerance() {
    let with_j2_limit = |lim: &str| {
        let urdf = URDF.replace(
            "<limit lower=\"-2.0\" upper=\"2.0\"/></joint>\n  <joint name=\"j3\"",
            &format!("<limit lower=\"-{lim}\" upper=\"{lim}\"/></joint>\n  <joint name=\"j3\""),
        );
        assert!(urdf.contains(lim), "the URDF edit must apply");
        urdf
    };
    let policy_deg = |hash: String, lo: &str, hi: &str| {
        let (lo, hi) = (lo.to_string(), hi.to_string());
        move |s: &str| {
            let out = s
                .replace("12a0aa80671446016301f65a4b77edf9ef5bff07b4ec41f75e6acae33a9063ea", &hash)
                .replace("[joints.j2]\nunit = \"rad\"\nlo = -2.0\nhi = 2.0", &format!("[joints.j2]\nunit = \"deg\"\nlo = {lo}\nhi = {hi}"))
                .replace("ratelimit = 0.2\n\n[joints.j3]", "ratelimit = 10.0\n\n[joints.j3]");
            assert!(out.contains("unit = \"deg\""), "the policy edit must apply");
            out
        }
    };
    // Rounded URDF limit, policy at 90 degrees: 2.7e-8 rad beyond, refused.
    let rounded = with_j2_limit("1.5707963");
    let h = hash_of(rounded.as_bytes());
    let u = rounded.clone();
    let p = example("rounded", policy_deg(h.clone(), "-89.0", "90.0"), move |_| u.clone());
    let e = refused(&p);
    assert!(e.contains("has hi = 90 deg = 1.5707963267948966 rad, above arm6.urdf's upper limit 1.5707963 rad") && e.contains("no tolerance") && e.contains("the highest hi in deg that fits is 89.99999"), "{e}");
    // The value the error suggests is accepted; one step above it is not.
    let fit = e.rsplit("fits is ").next().unwrap().trim().parse::<f64>().unwrap();
    let u = rounded.clone();
    compile_ok(&example("rounded-fit", policy_deg(h.clone(), &format!("{}", -fit), &format!("{fit}")), move |_| u.clone()));
    let u = rounded.clone();
    let over = format!("{}", fit.next_up());
    refused(&example("rounded-over", policy_deg(h, &format!("{}", -fit), &over), move |_| u.clone()));
    // The lower limit is checked the same way.
    let u = rounded.clone();
    let e = refused(&example("rounded-lo", policy_deg(hash_of(rounded.as_bytes()), "-90.0", &format!("{fit}")), move |_| u.clone()));
    assert!(e.contains("below arm6.urdf's lower limit -1.5707963 rad") && e.contains("the lowest lo in deg that fits is -89.99999"), "{e}");
    // Full precision: 90 degrees is exactly the URDF's limit, accepted.
    let full = with_j2_limit("1.5707963267948966");
    let u = full.clone();
    compile_ok(&example("full", policy_deg(hash_of(full.as_bytes()), "-90.0", "90.0"), move |_| u.clone()));
}

/// `policy check` reports, for a policy with zones, each joint's unit,
/// limits, reach and travel per round, and the longest allowed move in
/// intervals, poses and work units. A policy without zones prints only
/// CHECK OK, as before. The report only reads: the compiled program is
/// the same with or without it.
#[test]
fn policy_check_reports_reach_intervals_and_work_units() {
    let p = example("diag", |s| {
        let out = s.replace("[joints.j2]\nunit = \"rad\"\nlo = -2.0\nhi = 2.0\nratelimit = 0.2", "[joints.j2]\nunit = \"deg\"\nlo = -90.0\nhi = 90.0");
        assert!(out.contains("lo = -90.0"), "the policy edit must apply");
        out
    }, |u| u.to_string());
    let (rc, stdout, stderr) = hun(&["policy", "check", p.to_str().unwrap()]);
    assert_eq!(rc, 0, "{stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[0], "CHECK OK");
    assert!(lines[1].starts_with("keep-out (D102): 7 links, 3 keep-out box(es) and 1 keep-in box") && lines[1].ends_with("one checked pose costs 35 work units"), "{stdout}");
    assert!(lines[2].contains("joint j1: revolute, limits -3..3 rad; reach 1.03 m per rad") && lines[2].contains("at most 1 rad per round (rate cap), so up to 1.03 m"), "{stdout}");
    // j2 in degrees, without a rate cap: the whole range counts.
    assert!(lines[3].contains("joint j2: revolute, limits -90..90 deg = -1.570796..1.570796 rad; reach 0.98 m per rad") && lines[3].contains("at most 3.141593 rad per round (no rate cap, so its whole range)"), "{stdout}");
    let last = lines.last().unwrap();
    assert!(last.starts_with("  longest move the rate caps allow: travel bound ") && last.ends_with("of 40000 work units"), "{stdout}");
    // The numbers agree with the check's own count.
    let program = compile_ok(&p);
    let kin = hun_interp::keepout::Kin::from_source(&program).unwrap().unwrap();
    let work = kin.max_work().unwrap();
    assert!(last.contains(&format!(", {work} of 40000 work units")), "{work}: {last}");
    // Without zones: CHECK OK alone, byte for byte.
    let none = example("diag-none", |s| s.split("[workspace]").next().unwrap().to_string(), |u| u.to_string());
    let (rc, stdout, _) = hun(&["policy", "check", none.to_str().unwrap()]);
    assert_eq!((rc, stdout.as_str()), (0, "CHECK OK\n"));
}
