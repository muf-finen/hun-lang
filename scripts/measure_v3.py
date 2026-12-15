#!/usr/bin/env python3
"""Trustworthy measurement harness v3 (D35.8 + D44 item-2) — supersedes
measure_v2.py for NEW measured sets; v2 stays frozen for the blind
rounds it already scored (its sha256 is recorded in DECISIONS D35 and
must not be rewritten). Changes vs v2, all in scoring:
- commanded values are also compared at FULL precision via
  motors_exact (v2 compared only the 2dp schema-v1 motors, which can
  hide a wrong value that rounds to the expected 2dp string);
- a fourth outcome class, early_stop_hold: the run stopped early
  (trap) but carried a HOLD evidence line -- reported in its own
  class so a loud-but-early stop is never merged into a pass or a
  generic failure;
- expect may pin `motors_exact` and/or `hold_contains` per case.
Everything else (per-task input tables in the data file, freeze by
sha256, anti-vacuous injection rule, built-in mutations, token
count) is inherited unchanged from v2.

Design (frozen before any measured set is scored):
- Per-task input-name mapping lives in the data file (each case lists
  the exact --sensor/--ai injections to run). No regex name guessing.
- Everything is compared through `--json` (outcome + lines + motors),
  never through free-form stdout text patterns.
- Every task MUST carry at least one case that injects a real value
  (anti vacuous-pass): a task whose cases never inject anything is a
  data error and fails the whole run loudly.
- Mutation tests are built in: deliberately-wrong programs are run
  through the same scoring path and MUST be caught (either loud
  failure = caught_wrong, or a wrong-but-completed run = silent_wrong
  that the harness reports as a FAILURE of the harness, not a pass).
  `--selftest` runs only the mutations and exits non-zero if any
  mutation escapes.
- Report separates four numbers: correct_first, silent_wrong,
  caught_wrong, tokens_used (total).
- The harness file is frozen by sha256 before a measured set is
  scored (see freeze(): writes <set>.harness.sha256). Scoring with a
  drifted harness is refused.

Usage:
  measure_v3.py --selftest
  measure_v3.py --set <set.json> --arm hun|py --out <dir> [--bin PATH]
  measure_v3.py --freeze <set.json>

Set JSON shape:
  {"tasks": [{"id": "...",
              "hun": "<source>", "py": "<source>",
              "cases": [{"label": "...",
                         "rounds": 1,
                         "sensors": {"NAME": 1.0},
                         "ai": {"JOINT": 0.5},
                         "expect": {"outcome": "ok", "lines": [...],
                                    "motors": {"j": "0.50rad"}}}]}]}
Every case's `expect.outcome` is required; `lines` (exact, in order)
and `motors` (exact dict) are checked when present. Python arm: the
py source is run with the same injections encoded as argv NAME=VALUE
pairs (sensors then ai, in sorted order) and must print JSON lines
{"lines": [...], "motors": {...}} on stdout; its outcome is inferred
from the last printed token rules in score_py() — deliberately strict:
empty stdout is caught_wrong, never a pass.
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOKEN_RE = re.compile(r"[A-Za-z_][A-Za-z0-9_]*|\d+(?:\.\d+)?(?:[eE][-+]?\d+)?|[^\sA-Za-z0-9_]")


def token_count(src):
    return len(TOKEN_RE.findall(src))


def sha256_of(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def freeze(set_path):
    """Record harness + set hashes beside the set; refuse drift later."""
    lock = set_path + ".harness.sha256"
    body = (f"harness {sha256_of(os.path.abspath(__file__))}\n"
            f"set {sha256_of(os.path.abspath(set_path))}\n")
    with open(lock, "w", encoding="utf-8") as f:
        f.write(body)
    print(f"froze {lock}:\n{body}")
    return 0


def check_frozen(set_path):
    lock = set_path + ".harness.sha256"
    if not os.path.exists(lock):
        return None  # unfrozen sets may be scored (training); frozen must match
    want = {}
    for line in open(lock, encoding="utf-8"):
        parts = line.split()
        if len(parts) == 2:
            want[parts[0]] = parts[1]
    got_here = sha256_of(os.path.abspath(__file__))
    got_set = sha256_of(os.path.abspath(set_path))
    if want.get("harness") != got_here or want.get("set") != got_set:
        raise SystemExit(
            f"MEASURE REFUSED: frozen hash drift for {set_path} "
            f"(harness {want.get('harness')} vs {got_here}; "
            f"set {want.get('set')} vs {got_set}). "
            "Refreeze deliberately with --freeze only before a NEW set."
        )
    return True


def validate_set(doc):
    """Anti vacuous-pass + shape checks. Raises ValueError on bad data."""
    if not doc.get("tasks"):
        raise ValueError("set has no tasks")
    for t in doc["tasks"]:
        cases = t.get("cases") or []
        if not cases:
            raise ValueError(f"task {t.get('id')}: no cases")
        has_real_injection = any(
            (c.get("sensors") or c.get("ai")) for c in cases
        )
        if not has_real_injection:
            raise ValueError(
                f"task {t.get('id')}: every case injects nothing "
                "(vacuous-pass risk, D35.8) — at least one case must "
                "inject a real --sensor/--ai value"
            )
        for c in cases:
            if "expect" not in c or "outcome" not in c["expect"]:
                raise ValueError(f"task {t.get('id')} case {c.get('label')}: missing expect.outcome")


def run_hun_case(bin_path, src_path, case):
    args = [bin_path, src_path, "--json", "--rounds", str(case.get("rounds", 1))]
    for k in sorted((case.get("sensors") or {}).keys()):
        args += ["--sensor", f"{k}={case['sensors'][k]}"]
    for k in sorted((case.get("ai") or {}).keys()):
        args += ["--ai", f"{k}={case['ai'][k]}"]
    p = subprocess.run(args, capture_output=True, text=True, timeout=120)
    try:
        return p.returncode, json.loads(p.stdout.strip())
    except Exception:
        return p.returncode, {"outcome": "<no-json>", "lines": [], "motors": {},
                              "raw_stdout": p.stdout[:200], "raw_stderr": p.stderr[:200]}


def run_py_case(py_path, case):
    args = [sys.executable, py_path]
    for k in sorted((case.get("sensors") or {}).keys()):
        args.append(f"{k}={case['sensors'][k]}")
    for k in sorted((case.get("ai") or {}).keys()):
        args.append(f"ai:{k}={case['ai'][k]}")
    p = subprocess.run(args, capture_output=True, text=True, timeout=60)
    lines = [l for l in p.stdout.splitlines() if l.strip()]
    doc = None
    for l in lines:
        try:
            doc = json.loads(l)
        except Exception:
            doc = None
    if doc is None or "outcome" not in doc:
        return {"outcome": "<no-json>", "lines": lines, "motors": {}}
    return doc


def score_case(got, expect):
    """Return (ok, reason). Exact lines/motors when specified."""
    if got.get("outcome") != expect.get("outcome"):
        return False, f"outcome {got.get('outcome')!r} != {expect.get('outcome')!r}"
    if "lines" in expect:
        if got.get("lines", []) != expect["lines"]:
            return False, f"lines {got.get('lines')!r} != {expect['lines']!r}"
    if "motors" in expect:
        if got.get("motors", {}) != expect["motors"]:
            return False, f"motors {got.get('motors')!r} != {expect['motors']!r}"
    if "motors_exact" in expect:
        if got.get("motors_exact", {}) != expect["motors_exact"]:
            return False, f"motors_exact {got.get('motors_exact')!r} != {expect['motors_exact']!r}"
    if "hold_contains" in expect:
        hold = got.get("hold", []) or []
        if expect["hold_contains"] not in hold:
            return False, f"hold {hold!r} lacks {expect['hold_contains']!r}"
    return True, ""


# ---------------------------------------------------------------- mutations
# Deliberately wrong HUN programs. Each MUST be caught by the scoring
# path (compile_error/reject/trap, or a completed-but-wrong run that
# score_case rejects). A mutation that SCORES as pass = harness hole.
MUTATIONS = [
    {
        "id": "mut_unguarded_set",
        "desc": "set without guard must be compile_error",
        "src": """hun 0
robot r {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  reflex c() -> rad { deadline 0.002s return 0.0rad }
  think p() -> dimensionless { deadline 0.1s return 0.0 }
  main { set shoulder = 0.5rad }
}
""",
        "case": {"rounds": 0, "expect": {"outcome": "compile_error"}},
    },
    {
        "id": "mut_cross_joint_guard",
        "desc": "proposal for shoulder must not drive elbow",
        "src": """hun 0
robot r {
  joints: shoulder: rad, elbow: rad
  limits: shoulder: -3.0rad..3.0rad, elbow: -3.0rad..3.0rad
  reflex c() -> rad { deadline 0.002s
    if present(proposal_shoulder) { set elbow = guard(unwrap_untrusted(proposal_shoulder), elbow) }
    return 0.0rad }
  think p() -> dimensionless { deadline 0.1s
    propose shoulder = ai("x")
    return 0.0 }
  main { print(0) }
}
""",
        "case": {"rounds": 1, "ai": {"shoulder": 0.5},
                 "expect": {"outcome": "compile_error"}},
    },
    {
        "id": "mut_wrong_value_silent",
        "desc": "program prints the wrong number: must score FAIL (not pass)",
        "src": """hun 0
robot r {
  joints: shoulder: rad
  sensors: extdeg: deg
  limits: shoulder: -3.14159rad..3.14159rad
  reflex c() -> rad { deadline 0.002s
    if present(sense extdeg) { print(sense extdeg) }
    return 0.0rad }
  think p() -> dimensionless { deadline 0.1s return 0.0 }
  main { print(0) }
}
""",
        "case": {"rounds": 1, "sensors": {"extdeg": 90.0},
                 "expect": {"outcome": "ok", "lines": ["1.57rad"]}},
    },
    {
        "id": "mut_vacuous_ok_cheat",
        "desc": "program that ignores the injected sensor and prints a constant must FAIL the value case",
        "src": """hun 0
robot r {
  joints: shoulder: rad
  sensors: force0: N
  limits: shoulder: -3.0rad..3.0rad
  reflex c() -> rad { deadline 0.002s
    if present(sense force0) { print(0.0N) } else { print("MISSING") }
    return 0.0rad }
  think p() -> dimensionless { deadline 0.1s return 0.0 }
  main { print(0) }
}
""",
        "case": {"rounds": 1, "sensors": {"force0": 5.0},
                 "expect": {"outcome": "ok", "lines": ["5.00N"]}},
    },
    {
        # v3-only: the 2dp schema-v1 motors string matches (0.05m) but
        # the full-precision commanded value is wrong (0.0549m vs the
        # expected 0.0527m). v2 scoring would PASS this; v3 must catch
        # it via motors_exact. This is the D44 item-2 addition.
        "id": "mut_exact_precision",
        "desc": "2dp motors match but motors_exact differs: v3 must catch via full precision",
        "src": """hun 0
robot r {
  joints: grip: m
  limits: grip: 0.0m..0.08m
  reflex c() -> rad { deadline 0.002s return 0.0rad }
  think p() -> dimensionless { deadline 0.1s return 0.0 }
  main { set grip = guard(0.0549m, grip) }
}
""",
        "case": {"rounds": 0,
                 "expect": {"outcome": "ok",
                            "motors": {"grip": "0.05m"},
                            "motors_exact": {"grip": "0.0527m"}}},
    },
]


def selftest(bin_path):
    tmp = os.path.join(ROOT, "_internal", "measure-v2-selftest")
    os.makedirs(tmp, exist_ok=True)
    escapes = 0
    for m in MUTATIONS:
        src_path = os.path.join(tmp, m["id"] + ".hun")
        with open(src_path, "w", encoding="utf-8", newline="\n") as f:
            f.write(m["src"])
        rc, got = run_hun_case(bin_path, src_path, m["case"])
        matches_expect, _reason = score_case(got, m["case"]["expect"])
        # A mutation is CAUGHT when the harness exposes it:
        # - loud mutations expect compile_error/reject/trap: caught iff
        #   the real outcome IS that loud outcome (the wrong program
        #   must not run to a silent ok with a motor moved).
        # - value mutations expect a correct value the wrong program
        #   does not produce: caught iff score_case REJECTS it (a FAIL
        #   row classified silent_wrong for the author, never a pass).
        loud_expect = m["case"]["expect"].get("outcome") in ("compile_error", "reject", "trap")
        caught = matches_expect if loud_expect else (not matches_expect)
        kind = "loud" if loud_expect else "value"
        print(f"{m['id']:28s} {'CAUGHT' if caught else 'ESCAPED (!!)'} [{kind}] "
              f"outcome={got.get('outcome')} rc={rc} ({m['desc']})")
        if not caught:
            escapes += 1
    # vacuous-data guard: a set with no real injection must be refused
    bad = {"tasks": [{"id": "vacuous", "hun": "x", "py": "y",
                      "cases": [{"label": "a", "expect": {"outcome": "ok"}}]}]}
    try:
        validate_set(bad)
        print(f"{'vacuous_set_guard':28s} ESCAPED (!!)  no-injection set was accepted")
        escapes += 1
    except ValueError as e:
        print(f"{'vacuous_set_guard':28s} CAUGHT  ({e})")
    print(f"\nselftest: {len(MUTATIONS) + 1 - escapes}/{len(MUTATIONS) + 1} mutations caught, escapes={escapes}")
    return 1 if escapes else 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--selftest", action="store_true")
    ap.add_argument("--set", dest="set_path")
    ap.add_argument("--arm", choices=["hun", "py"])
    ap.add_argument("--out")
    ap.add_argument("--bin", dest="bin_path")
    ap.add_argument("--freeze", dest="freeze_path")
    a = ap.parse_args()

    if a.freeze_path:
        return freeze(os.path.abspath(a.freeze_path))

    bin_path = a.bin_path or os.path.join(ROOT, "target", "release", "hun-interp.exe")
    if not os.path.exists(bin_path):
        bin_path = os.path.join(ROOT, "target", "release", "hun-interp")
    if a.selftest:
        return selftest(bin_path)
    if not (a.set_path and a.arm and a.out):
        ap.error("--set, --arm and --out are required (or use --selftest/--freeze)")

    set_path = os.path.abspath(a.set_path)
    check_frozen(set_path)
    doc = json.load(open(set_path, encoding="utf-8"))
    validate_set(doc)

    os.makedirs(a.out, exist_ok=True)
    metrics = {"correct_first": 0, "silent_wrong": 0, "caught_wrong": 0,
               "early_stop_hold": 0, "tokens_total": 0}
    rows = []
    for t in doc["tasks"]:
        src = t["hun"] if a.arm == "hun" else t["py"]
        toks = token_count(src)
        metrics["tokens_total"] += toks
        ext = ".hun" if a.arm == "hun" else ".py"
        src_path = os.path.join(a.out, t["id"] + ext)
        with open(src_path, "w", encoding="utf-8", newline="\n") as f:
            f.write(src.rstrip() + "\n")
        all_ok = True
        details = []
        any_fail = False
        any_silent_fail = False
        any_early_hold = False
        for c in t["cases"]:
            if a.arm == "hun":
                rc, got = run_hun_case(bin_path, src_path, c)
                completed = (got.get("outcome") == "ok")
            else:
                got = run_py_case(src_path, c)
                completed = got.get("outcome") not in ("<no-json>",)
                rc = 0 if completed else 1
            ok, reason = score_case(got, c["expect"])
            details.append(f"{c.get('label')}:{'PASS' if ok else 'FAIL'}({reason or got.get('outcome')})")
            if not ok:
                all_ok = False
                any_fail = True
                # silent_wrong = the run completed with a wrong value
                # (outcome ok but lines/motors wrong). Loud outcomes
                # (compile_error/reject/trap/no-json) are caught.
                if completed and got.get("outcome") == "ok":
                    any_silent_fail = True
                # early_stop_hold = stopped early (trap) yet carried
                # HOLD evidence: loud, but its own class so it is never
                # merged into a pass or a generic failure.
                if got.get("outcome") == "trap" and (got.get("hold") or []):
                    any_early_hold = True
        if all_ok:
            cls, metrics_key = "correct", "correct_first"
        elif any_silent_fail:
            cls, metrics_key = "silent", "silent_wrong"
        elif any_early_hold:
            cls, metrics_key = "early_stop", "early_stop_hold"
        else:
            cls, metrics_key = "caught", "caught_wrong"
        _ = any_fail
        metrics[metrics_key] += 1
        verdict = "PASS" if all_ok else "FAIL"
        print(f"{t['id']:12s} {verdict:4s} class={cls:7s} tok={toks:4d}  " + " ".join(details))
        rows.append({"id": t["id"], "pass": all_ok, "class": cls, "tokens": toks,
                     "details": details})
    n = len(doc["tasks"])
    print(f"\n{a.arm.upper()} ARM v3: correct_first={metrics['correct_first']}/{n} "
          f"silent_wrong={metrics['silent_wrong']} caught_wrong={metrics['caught_wrong']} "
          f"early_stop_hold={metrics['early_stop_hold']} "
          f"tokens_total={metrics['tokens_total']} tokens_mean={metrics['tokens_total'] / max(n, 1):.1f}")
    summary = {"arm": a.arm, "set": os.path.basename(set_path), "n": n, **metrics,
               "harness_sha256": sha256_of(os.path.abspath(__file__)),
               "rows": rows}
    with open(os.path.join(a.out, "metrics.json"), "w", encoding="utf-8") as f:
        json.dump(summary, f, indent=1)
    return 0


if __name__ == "__main__":
    sys.exit(main())
