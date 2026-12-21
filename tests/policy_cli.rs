//! `hun-interp policy check` and `hun-interp policy compile` (D97).
//!
//! The Rust compiler must write the same bytes as the Python prototype,
//! `to_hun` in `measure/policy/policy.py`, for every policy file in the
//! repo, for the 22 D2 hazard tasks written as policy files, and for
//! generated policies whose numbers are hard to print. The last test runs
//! `measure/policy/parity_policy.py`: the prototype's programs on HUN's
//! engine against guardlib, 22 policies and 4,400 cases. Byte equality
//! carries that result over to the programs the CLI writes.
//!
//! The comparisons need Python 3.11+ (tomllib). As in policy_examples.rs, a
//! missing Python fails, except on Windows outside CI, where they skip.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// An empty directory for one test.
fn tmp_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("policy-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn hun(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hun-interp")).args(args).output().expect("run hun-interp");
    (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn compile(policy: &Path, out: &Path) -> (i32, String, String) {
    hun(&["policy", "compile", s(policy), "-o", s(out)])
}

/// What `policy compile` writes for a policy that it must accept.
fn compiled(policy: &Path, dir: &Path) -> String {
    let out = dir.join("compiled.hun");
    let _ = std::fs::remove_file(&out);
    let (rc, stdout, stderr) = compile(policy, &out);
    assert_eq!(rc, 0, "{}: {stdout}{stderr}", policy.display());
    String::from_utf8(std::fs::read(&out).unwrap()).unwrap()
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
    panic!("the parity tests need Python 3.11 or later on PATH");
}

/// Run a script that can `import policy`, the prototype.
fn prototype(python: &str, script: &str, args: &[&str]) -> Output {
    let out = Command::new(python)
        .arg("-c")
        .arg(script)
        .args(args)
        .env("PYTHONPATH", root().join("measure/policy"))
        .env("PYTHONUTF8", "1")
        .current_dir(root())
        .output()
        .expect("run python");
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    out
}

/// `to_hun(load_toml(file))`, byte for byte.
fn prototype_hun(python: &str, policy: &Path) -> String {
    let script = "import sys, policy; sys.stdout.buffer.write(policy.to_hun(policy.load_toml(sys.argv[1])).encode())";
    String::from_utf8(prototype(python, script, &[s(policy)]).stdout).unwrap()
}

fn toml_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            toml_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "toml") {
            found.push(path);
        }
    }
}

fn repo_policies() -> Vec<PathBuf> {
    let mut found = Vec::new();
    toml_files(&root().join("measure/policy"), &mut found);
    toml_files(&root().join("examples/policy"), &mut found);
    found.sort();
    for needed in ["drill_press.toml", "pick_arm.toml"] {
        assert!(found.iter().any(|p| p.ends_with(needed)), "{needed} is gone: {found:?}");
    }
    found
}

/// Python code that writes a normalized policy as a TOML file.
const WRITE_TOML: &str = r#"
import glob, json, os, random, struct, sys
import policy
def toml(p):
    out = ["[robot]", f'name = "{p["name"]}"', f'hold = "{p["hold"]}"', "[sensors]"]
    out += [f'{s} = "{u}"' for s, u in p["sensors"].items()]
    for j, x in p["joints"].items():
        out += [f"[joints.{j}]", f'unit = "{x["unit"]}"', f"lo = {x['lo']!r}", f"hi = {x['hi']!r}"]
        if x["ratelimit"] is not None:
            out.append(f"ratelimit = {x['ratelimit']!r}")
        out.append("requires = " + json.dumps(x["requires"]))
    return "\n".join(out) + "\n"
def save(folder, name, p):
    with open(os.path.join(folder, name + ".toml"), "w", encoding="utf-8", newline="\n") as f:
        f.write(toml(p))
"#;

#[test]
fn compile_writes_the_same_bytes_as_the_prototype_for_every_repo_policy() {
    let Some(py) = python() else { return };
    let dir = tmp_dir("repo");
    for policy in repo_policies() {
        assert_eq!(compiled(&policy, &dir), prototype_hun(py, &policy), "{}", policy.display());
    }
}

#[test]
fn compile_writes_the_same_bytes_as_the_prototype_for_the_22_hazard_tasks() {
    let Some(py) = python() else { return };
    let dir = tmp_dir("tasks");
    let script = format!(
        "{WRITE_TOML}
for path in glob.glob('measure/hazard/d2/tasks/*.json'):
    with open(path, encoding='utf-8') as f:
        p = policy.from_d2_task(json.load(f))
    save(sys.argv[1], p['name'], p)
    with open(os.path.join(sys.argv[1], p['name'] + '.want'), 'w', encoding='utf-8', newline='\\n') as f:
        f.write(policy.to_hun(p))
"
    );
    prototype(py, &script, &[s(&dir)]);
    let mut policies = Vec::new();
    toml_files(&dir, &mut policies);
    assert_eq!(policies.len(), 22, "the D2 task set changed");
    for policy in policies {
        // From the task, not from the TOML file, so the file is checked too.
        let want = std::fs::read_to_string(policy.with_extension("want")).unwrap();
        assert_eq!(compiled(&policy, &dir), want, "{}", policy.display());
    }
}

/// Numbers are where two languages print differently (`1e-05`, `1e+16`).
/// 40 policies of 25 joints, with limits from random bit patterns.
#[test]
fn compile_prints_numbers_as_the_prototype_does() {
    let Some(py) = python() else { return };
    let dir = tmp_dir("numbers");
    let script = format!(
        "{WRITE_TOML}
rng = random.Random(97)
edge = [0.0, -0.0, 1e-4, 9.999e-5, 1e-5, 1e15, 1e16, 9999999999999998.0, 1e17, 1e22, 1e23, 5e-324, 2.2250738585072014e-308,
        1.7976931348623157e308, 0.1, 1/3, 123456789012345680.0, 2.0**53, 2.0**63, 4.35, 0.3, 1e100, 100.0]
def number():
    if rng.random() < 0.3:
        return rng.choice(edge) * rng.choice([1, -1])
    if rng.random() < 0.4:
        return round(rng.uniform(-1000, 1000), rng.randint(0, 6))
    while True:
        x = struct.unpack('<d', rng.randbytes(8))[0]
        if x == x and abs(x) != float('inf'):
            return x
for n in range(40):
    joints = {{}}
    while len(joints) < 25:
        lo, hi = sorted([number(), number()])
        rate = abs(number())
        if lo < hi:
            joints[f'j{{len(joints)}}'] = {{'unit': 'rad', 'lo': lo, 'hi': hi, 'ratelimit': rate or None}}
    save(sys.argv[1], f'n{{n}}', policy.normalize({{'name': f'n{{n}}', 'joints': joints}}))
"
    );
    prototype(py, &script, &[s(&dir)]);
    let mut policies = Vec::new();
    toml_files(&dir, &mut policies);
    assert_eq!(policies.len(), 40);
    let mut exponents = 0;
    for policy in policies {
        let got = compiled(&policy, &dir);
        exponents += got.matches("e+").count() + got.matches("e-").count();
        assert_eq!(got, prototype_hun(py, &policy), "{}", policy.display());
    }
    assert!(exponents > 100, "only {exponents} numbers had an exponent");
}

const GOOD: &str = r#"[robot]
name = "arm"
hold = "keep"

[sensors]
force = "N"

[joints.grip]
unit = "m"
lo = 0.0
hi = 0.08
requires = ["force"]
"#;

const GOOD_HUN: &str = r#"hun 0
robot arm {
  joints: grip: m
  sensors: force: N
  limits: grip: 0.0m..0.08m
  hold: keep
  reflex enforce() -> dimensionless {
    deadline 0.002s
    if present(sense force) { if present(proposal_grip) { set grip = guard(unwrap_untrusted(proposal_grip), grip) } }
    return 0.0
  }
  think accept() -> dimensionless {
    deadline 0.1s
    propose grip = ai("grip")
    return 0.0
  }
  main { print(0) }
}
"#;

/// The same policy in the other ways TOML allows it to be written.
#[test]
fn every_toml_spelling_of_a_policy_compiles_to_the_same_program() {
    let dir = tmp_dir("spelling");
    let spellings = [
        ("plain", GOOD.to_string()),
        ("crlf", GOOD.replace('\n', "\r\n")),
        // PowerShell 5.1 writes a BOM; the HUN lexer skips one too (D35).
        ("bom", format!("\u{feff}{GOOD}")),
        ("defaults", GOOD.replace("hold = \"keep\"\n", "")),
        ("comments", GOOD.replace("hi = 0.08", "hi = 0.08   # metres, \"quoted\" = [x]")),
        ("literal strings", GOOD.replace('"', "'")),
        ("escapes", GOOD.replace("\"force\"", "\"f\\u006Frce\"")),
        ("numbers", GOOD.replace("lo = 0.0", "lo = 0").replace("0.08", "+8_0.0E-3")),
        // An integer has no negative zero; the float -0.0 does.
        ("integer -0", GOOD.replace("lo = 0.0", "lo = -0")),
        ("array lines", GOOD.replace("[\"force\"]", "[ # one per line\n  \"force\",\n]")),
        ("inline", "robot = { name = \"arm\" }\nsensors.force = \"N\"\n\
                    joints.grip = { unit = \"m\", lo = 0.0, hi = 0.08, requires = [\"force\"] }".into()),
        ("dotted", "robot.name = \"arm\"\n[sensors]\n\"force\" = \"N\"\n[joints]\n\
                    grip.unit = \"m\"\ngrip.lo = 0.0\n grip . 'hi' = 0.08\ngrip.requires = [\"force\"]\n".into()),
    ];
    for (name, toml) in spellings {
        let policy = dir.join("policy.toml");
        std::fs::write(&policy, toml).unwrap();
        assert_eq!(compiled(&policy, &dir), GOOD_HUN, "{name}");
    }
}

#[test]
fn check_and_compile_report_success() {
    let dir = tmp_dir("ok");
    let out = dir.join("pick_arm.hun");
    for policy in repo_policies() {
        assert_eq!(hun(&["policy", "check", s(&policy)]), (0, "CHECK OK\n".into(), String::new()));
        let _ = std::fs::remove_file(&out);
        assert_eq!(compile(&policy, &out), (0, format!("COMPILED {}\n", out.display()), String::new()));
        // The engine's own gate accepts what was written.
        assert_eq!(hun(&[s(&out), "--check"]).0, 0);
    }
}

/// Every unit a joint can have, and `dimensionless` for a sensor.
#[test]
fn every_unit_of_the_language_is_accepted() {
    let dir = tmp_dir("units");
    let policy = dir.join("p.toml");
    for unit in ["rad", "rad/s", "rad/s2", "deg", "m", "mm", "m/s", "m/s2", "s", "N", "N/s", "kg", "kg/s", "J"] {
        std::fs::write(&policy, GOOD.replace("\"m\"", &format!("\"{unit}\"")).replace("\"N\"", &format!("\"{unit}\""))).unwrap();
        let program = compiled(&policy, &dir);
        assert!(program.contains(&format!("grip: 0.0{unit}..0.08{unit}")), "{program}");
    }
    std::fs::write(&policy, GOOD.replace("\"N\"", "\"dimensionless\"")).unwrap();
    assert!(compiled(&policy, &dir).contains("force: dimensionless"));
}

/// Some names are words to HUN. The CLI must say so on the policy's line,
/// and must not refuse a name that HUN accepts.
#[test]
fn names_that_the_engine_cannot_read_are_refused_on_their_line() {
    let dir = tmp_dir("names");
    let policy = dir.join("p.toml");
    let (robot, sensor, joint) = (("arm", 2), ("force", 6), ("grip", 8));
    let literals = ["inf", "infrad", "infdeg", "infm", "infmm", "infs", "infkg"];
    let mut cases: Vec<(&str, (&str, usize), bool)> = Vec::new();
    for name in literals {
        cases.extend([(name, robot, false), (name, sensor, false), (name, joint, false)]);
    }
    for name in ["true", "false", "sense"] {
        cases.extend([(name, robot, true), (name, sensor, true), (name, joint, false)]);
    }
    for name in ["set", "guard", "present", "hold", "reflex", "infinity", "nan", "proposal_grip", "rad"] {
        cases.extend([(name, robot, true), (name, sensor, true), (name, joint, true)]);
    }
    for (name, (old, line), good) in cases {
        std::fs::write(&policy, GOOD.replace(old, name)).unwrap();
        let (rc, _, stderr) = hun(&["policy", "check", s(&policy)]);
        if good {
            assert_eq!(rc, 0, "{name} for {old}: {stderr}");
        } else {
            assert!(rc == 2 && stderr.contains(&format!(": line {line}: ")) && stderr.contains(name), "{name} for {old}: {rc} {stderr}");
        }
    }
    // `proposal_grip` is the engine's name for grip's command.
    std::fs::write(&policy, format!("{GOOD}\n[joints.proposal_grip]\nunit = \"m\"\nlo = 0.0\nhi = 1.0\n")).unwrap();
    let (rc, _, stderr) = hun(&["policy", "check", s(&policy)]);
    assert!(rc == 2 && stderr.contains(": line 14: ") && stderr.contains("proposal_grip"), "{rc} {stderr}");
}

/// (what is wrong, text to replace in GOOD, its replacement, line of the
/// error, part of the message, whether the prototype refuses it too)
type Refusal = (&'static str, &'static str, &'static str, usize, &'static str, bool);

const REFUSALS: &[Refusal] = &[
    // Not TOML.
    ("no value", "hi = 0.08", "hi =", 11, "value", true),
    ("no equals sign", "hi = 0.08", "hi 0.08", 11, "'='", true),
    ("open string", "\"arm\"", "\"arm", 2, "string", true),
    ("open table header", "[sensors]", "[sensors", 5, "']'", true),
    ("two pairs on a line", "lo = 0.0\n", "lo = 0.0 ", 10, "end of the line", true),
    ("open array", "[\"force\"]", "[\"force\"", 12, "array", true),
    ("duplicate key", "hi = 0.08", "lo = 0.08", 11, "'lo'", true),
    ("duplicate table", "[joints.grip]", "[robot]", 8, "'robot'", true),
    ("leading zero", "hi = 0.08", "hi = 00.08", 11, "00.08", true),
    ("bare word", "hi = 0.08", "hi = high", 11, "high", true),
    ("comma decimal", "hi = 0.08", "hi = 0,08", 11, "end of the line", true),
    ("bad escape", "\"arm\"", "\"\\arm\"", 2, "escape", true),
    // TOML that no policy needs.
    ("date", "hi = 0.08", "hi = 2026-12-21", 11, "2026-12-21", true),
    ("array of tables", "[joints.grip]", "[[joints.grip]]", 8, "[[", true),
    ("multi-line string", "\"arm\"", "\"\"\"arm\"\"\"", 2, "multi-line", false),
    // Not a policy.
    ("bad robot name", "\"arm\"", "\"Bad-Name\"", 2, "Bad-Name", true),
    ("robot name is a number", "\"arm\"", "7", 2, "name", true),
    ("bad hold", "\"keep\"", "\"clip\"", 3, "keep", true),
    ("bad sensor name", "force = \"N\"", "Force = \"N\"", 6, "Force", true),
    ("sensor without a unit", "force = \"N\"", "force = \"\"", 6, "unit", true),
    ("sensor is a number", "force = \"N\"", "force = 1", 6, "unit", true),
    ("bad joint name", "[joints.grip]", "[joints.Grip]", 8, "Grip", true),
    ("joint is also a sensor", "[joints.grip]", "[joints.force]", 8, "both a joint and a sensor", true),
    ("no joint unit", "unit = \"m\"\n", "", 8, "'grip' needs a unit", true),
    ("no lo", "lo = 0.0\n", "", 8, "lo", true),
    ("no hi", "hi = 0.08\n", "", 8, "hi", true),
    ("limit is text", "hi = 0.08", "hi = \"0.08\"", 11, "finite number", true),
    ("limit is a bool", "hi = 0.08", "hi = true", 11, "finite number", true),
    ("limit is nan", "hi = 0.08", "hi = nan", 11, "finite number", true),
    ("limit is infinite", "hi = 0.08", "hi = inf", 11, "finite number", true),
    ("limit overflows", "hi = 0.08", "hi = 1e999", 11, "finite number", true),
    ("lo above hi", "hi = 0.08", "hi = -1.0", 8, "lo", true),
    ("zero ratelimit", "hi = 0.08", "hi = 0.08\nratelimit = 0", 12, "ratelimit", true),
    ("unknown sensor", "[\"force\"]", "[\"farce\"]", 12, "farce", true),
    ("sensor listed twice", "[\"force\"]", "[\"force\", \"force\"]", 12, "twice", true),
    ("requires holds a number", "[\"force\"]", "[1]", 12, "requires", true),
    ("requires is text", "[\"force\"]", "\"force\"", 12, "requires", true),
    // The engine refuses these, or the prototype drops them silently. The
    // CLI names the line in the policy file.
    ("equal limits", "hi = 0.08", "hi = 0.0", 8, "lo", false),
    ("limit underflows", "lo = 0.0", "lo = 1e-999", 10, "too small", false),
    ("unknown sensor unit", "\"N\"", "\"lbf\"", 6, "lbf", false),
    ("unknown joint unit", "unit = \"m\"", "unit = \"rod\"", 9, "rod", false),
    ("dimensionless joint", "unit = \"m\"", "unit = \"dimensionless\"", 9, "dimensionless", false),
    ("source in a unit", "\"N\"", "\"N\\n  hold: zero\"", 6, "unit", false),
    ("reserved name", "[joints.grip]", "[joints.sense]", 8, "sense", false),
    ("reserved literal", "\"arm\"", "\"inf\"", 2, "inf", false),
    ("hold zero outside the limits", "lo = 0.0", "lo = 0.02", 8, "D72", false),
    ("misspelt ratelimit", "hi = 0.08", "hi = 0.08\nratelimt = 0.1", 12, "ratelimt", false),
    ("hold outside [robot]", "[robot]", "hold = \"zero\"\n[robot]", 1, "hold", false),
    ("unknown robot key", "hold = \"keep\"", "holds = \"zero\"", 3, "holds", false),
];

fn refused_policy(r: &Refusal) -> String {
    let (what, from, to, ..) = r;
    assert!(GOOD.contains(from), "{what}");
    let toml = GOOD.replacen(from, to, 1);
    // Only `hold: zero` makes a limit range without 0 a mistake.
    if *what == "hold zero outside the limits" { toml.replace("\"keep\"", "\"zero\"") } else { toml }
}

#[test]
fn a_bad_policy_is_refused_with_its_line_and_writes_nothing() {
    let dir = tmp_dir("bad");
    let policy = dir.join("bad.toml");
    let out = dir.join("bad.hun");
    for r in REFUSALS {
        let (what, _, _, line, part, _) = r;
        std::fs::write(&policy, refused_policy(r)).unwrap();
        let checked = hun(&["policy", "check", s(&policy)]);
        let (rc, stdout, stderr) = &checked;
        assert_eq!((*rc, stdout.as_str()), (2, "COMPILE_ERROR\n"), "{what}: {stderr}");
        let place = format!("{}: line {line}: ", policy.display());
        let message = stderr.strip_prefix(&place).unwrap_or_else(|| panic!("{what}: expected {place:?} in {stderr:?}"));
        assert!(message.contains(part), "{what}: expected {part:?} in {message:?}");
        assert_eq!(message.lines().count(), 1, "{what}: one line per error: {message:?}");
        assert_eq!(compile(&policy, &out), checked, "{what}: check and compile must agree");
        assert!(!out.exists(), "{what}: a refused policy must not leave a program");
    }
    // Two mistakes that are not on a line of their own.
    for (toml, part) in [("", "at least one joint"), ("[robot]\nname = \"arm\"\n", "at least one joint")] {
        std::fs::write(&policy, toml).unwrap();
        let (rc, _, stderr) = hun(&["policy", "check", s(&policy)]);
        assert!(rc == 2 && stderr.contains(part), "{rc} {stderr}");
    }
}

/// The flag in REFUSALS is true: where it says the prototype refuses the
/// file too, it does, and the other rows are the CLI's extra checks.
#[test]
fn the_prototype_refuses_what_the_table_says_it_refuses() {
    let Some(py) = python() else { return };
    let dir = tmp_dir("both");
    for (i, r) in REFUSALS.iter().enumerate() {
        std::fs::write(dir.join(format!("{i:03}.toml")), refused_policy(r)).unwrap();
    }
    let script = "
import glob, os, sys, policy
for f in sorted(glob.glob(os.path.join(sys.argv[1], '*.toml'))):
    try:
        policy.load_toml(f)
        print('accepts')
    except Exception:
        print('refuses')
";
    let got = text(&prototype(py, script, &[s(&dir)]).stdout);
    let got: Vec<&str> = got.lines().collect();
    assert_eq!(got.len(), REFUSALS.len());
    for (r, got) in REFUSALS.iter().zip(got) {
        assert_eq!(got, if r.5 { "refuses" } else { "accepts" }, "{}", r.0);
    }
}

#[test]
fn a_failed_compile_keeps_the_old_program() {
    let dir = tmp_dir("keep");
    let (policy, out) = (dir.join("p.toml"), dir.join("p.hun"));
    std::fs::write(&policy, GOOD).unwrap();
    assert_eq!(compile(&policy, &out).0, 0);
    std::fs::write(&policy, GOOD.replace("hi = 0.08", "hi = -1.0")).unwrap();
    assert_eq!(compile(&policy, &out).0, 2);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), GOOD_HUN);
}

#[test]
fn wrong_arguments_and_unreadable_files_have_their_own_exit_codes() {
    let dir = tmp_dir("args");
    let policy = dir.join("p.toml");
    std::fs::write(&policy, GOOD).unwrap();
    let p = s(&policy);
    let out = dir.join("p.hun");
    let o = s(&out);
    let wrong: &[&[&str]] = &[
        &["policy"],
        &["policy", "chek", p],
        &["policy", "check"],
        &["policy", "check", p, "extra"],
        &["policy", "check", p, "-o", o],
        &["policy", "compile", p],
        &["policy", "compile", p, "-o"],
        &["policy", "compile", "-o", o],
        &["policy", "compile", p, "-o", o, "-o", o],
        &["policy", "compile", p, p, "-o", o],
        &["policy", "check", "--json"],
        // It would replace the policy with the program.
        &["policy", "compile", p, "-o", p],
    ];
    for args in wrong {
        let (rc, stdout, stderr) = hun(args);
        assert_eq!((rc, stdout.as_str()), (64, ""), "{args:?}: {stderr}");
        assert!(!stderr.is_empty(), "{args:?}");
        assert!(!out.exists(), "{args:?}");
    }
    assert_eq!(std::fs::read_to_string(&policy).unwrap(), GOOD);
    // -o may come first.
    assert_eq!(hun(&["policy", "compile", "-o", o, p]).0, 0);

    let missing = dir.join("missing.toml");
    assert_eq!(hun(&["policy", "check", s(&missing)]).0, 66);
    std::fs::write(&policy, b"[robot]\nname = \"\xff\"\n").unwrap();
    let (rc, _, stderr) = hun(&["policy", "check", p]);
    assert!(rc == 66 && stderr.contains("line 2"), "{rc} {stderr}");
    std::fs::write(&policy, GOOD).unwrap();
    assert_eq!(compile(&policy, &dir.join("no/such/dir/p.hun")).0, 66);

    assert!(hun(&["--help"]).1.contains("policy compile"));
}

/// The cdylib of this source tree. `cargo test` does not build it; this is
/// the directory policy_examples.rs uses, so it is built once for both.
fn cdylib() -> &'static Path {
    static LIB: OnceLock<PathBuf> = OnceLock::new();
    LIB.get_or_init(|| {
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("policy-examples-lib");
        let out = Command::new(env!("CARGO"))
            .args(["build", "--release", "--lib", "--target-dir"])
            .arg(&target)
            .env_remove("CARGO_BUILD_TARGET")
            .current_dir(root())
            .output()
            .expect("run cargo");
        assert!(out.status.success(), "cargo build failed:\n{}", text(&out.stderr));
        target.join("release").join(format!(
            "{}hun_interp{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        ))
    })
}

/// The Python example runs a compiled policy without the prototype: here
/// `measure/` does not exist next to it.
#[test]
fn the_python_example_runs_a_compiled_policy_without_the_prototype() {
    let Some(py) = python() else { return };
    let dir = tmp_dir("example");
    let demo = dir.join("repo/examples/python/policy_demo.py");
    std::fs::create_dir_all(demo.parent().unwrap()).unwrap();
    std::fs::copy(root().join("examples/python/policy_demo.py"), &demo).unwrap();
    let program = dir.join("pick_arm.hun");
    let policy = root().join("examples/policy/pick_arm.toml");
    assert_eq!(compile(&policy, &program).0, 0);

    let run = |demo: &Path, policy: &Path| {
        let out = Command::new(py).arg(demo).arg("--policy").arg(policy).env("HUN_LIB", cdylib()).output().unwrap();
        assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
        text(&out.stdout)
    };
    let mut same = false;
    // A busy machine can make a round late (D86), so try again.
    for _ in 0..5 {
        let from_program = run(&demo, &program);
        assert!(from_program.contains("Round 5:"), "{from_program}");
        same = from_program == run(&root().join("examples/python/policy_demo.py"), &policy);
        if same {
            break;
        }
    }
    assert!(same, "the compiled policy and the TOML policy gave different rounds");
}

/// HUN's engine and guardlib agree on the 22 policies, 200 cases each.
#[test]
fn engine_and_guardlib_agree_on_4400_cases() {
    let Some(py) = python() else { return };
    let mut last = String::new();
    // The cases are seeded, so a real difference shows up in every try. A
    // late round (D86) on a busy machine does not.
    for _ in 0..5 {
        let out = Command::new(py)
            .arg(root().join("measure/policy/parity_policy.py"))
            .args(["--cases", "200", "--seed", "1", "--lib"])
            .arg(cdylib())
            .output()
            .expect("run python");
        last = format!("{}{}", text(&out.stdout), text(&out.stderr));
        if out.status.success() {
            assert!(last.contains("policies: 22, cases: 4400, differ: 0"), "{last}");
            return;
        }
    }
    panic!("{last}");
}
