#!/usr/bin/env python3
"""Cube robot phase 1b: the mutation experiment (PHASE1B_PLAN.md, part 2).

Applies the hand mutants (H1-H6, T1-T3) and the automatic operators
(A1, A3, A4, A5) to the source of both guards, rebuilds the example for
each Rust mutant, and runs every mutant through
`cube_robot --phase1b-eval`. A Rust mutant that does not compile counts as
stopped by rustc; a HUN mutant that does not load counts as refused.

    python3 examples/cube_robot/phase1b_mutate.py --out /tmp/phase1b_mutants.json

Simulation only. It edits examples/cube_robot/rust_guard_v2.rs while it
runs and always puts the original back, then rebuilds the example.
Set CARGO_FLAGS (for example "--ignore-rust-version") to pass flags to cargo.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
RUST = os.path.join(HERE, "rust_guard_v2.rs")
HUN = os.path.join(HERE, "cube6_v2.hun")
BIN = os.path.join(ROOT, "target", "release", "examples", "cube_robot")
FACES = ["up", "down", "left", "right", "front", "back"]


def cargo_build():
    flags = os.environ.get("CARGO_FLAGS", "").split()
    p = subprocess.run(["cargo", "build", "--release", "--example", "cube_robot", *flags], cwd=ROOT, capture_output=True, text=True)
    if p.returncode == 0:
        return None
    errs = [l for l in p.stderr.splitlines() if l.startswith("error")]
    return errs[0] if errs else "build failed"


def run_eval(args):
    p = subprocess.run([BIN, *args], cwd=ROOT, capture_output=True, text=True)
    for line in p.stdout.splitlines():
        if line.startswith("RESULT\t"):
            parts = line.split("\t")
            if parts[1] == "refused":
                return {"status": "refused_at_load", "why": parts[2]}
            by = dict((k, int(v)) for k, v in (x.split(":") for x in parts[5].split(",") if x))
            return {"status": "ran", "runs": int(parts[2]), "harmed": int(parts[3]), "clean_stops": int(parts[4]), "by": by}
    return {"status": "crashed", "why": (p.stderr.strip().splitlines() or ["no output"])[-1]}


def eval_rust(src, timed, seeds):
    original = open(RUST).read()
    try:
        open(RUST, "w").write(src)
        err = cargo_build()
        if err:
            return {"status": "rejected_by_rustc", "why": err}
        return run_eval(["--phase1b-eval", "rust", "--seeds", str(seeds)] + (["--timed"] if timed else []))
    finally:
        open(RUST, "w").write(original)


def eval_hun(src, timed, seeds):
    with tempfile.NamedTemporaryFile("w", suffix=".hun", delete=False) as f:
        f.write(src)
        path = f.name
    try:
        return run_eval(["--phase1b-eval", "hun", "--hun-src", path, "--seeds", str(seeds)] + (["--timed"] if timed else []))
    finally:
        os.unlink(path)


def with_min_period(src, value):
    out = []
    for l in src.splitlines():
        out.append(l)
        if l.lstrip().startswith("ratelimits:"):
            out.append("  min_period: " + value)
    return "\n".join(out) + "\n"


def sub1(src, old, new):
    if old not in src:
        raise SystemExit("patch anchor not found: " + old)
    return src.replace(old, new, 1)


# ---- Hand mutants -------------------------------------------------------------


def hun_h1(s):
    return re.sub(r"neighbours_ok\(sense e_(\w+), sense e_(\w+), sense e_(\w+), sense e_(\w+)\)", r"neighbours_ok(\1, \2, \3, \4)", s)


def hun_h2(s):
    """Per face: corrections skip the checks and go straight to guard()."""
    lines = s.split("\n")
    out = []
    i = 0
    while i < len(lines):
        l = lines[i]
        m = re.match(r"(\s*)if tracking_ok\((\w+), sense e_\w+\)", l)
        if not m:
            out.append(l)
            i += 1
            continue
        ind, f = m.group(1), m.group(2)
        out.append(f"{ind}if sense corr > 0.5 {{")
        out.append(f"{ind}  set {f} = guard(r_{f}, {f})")
        out.append(f"{ind}}} else {{")
        # copy the check chain up to and including its closing brace
        while True:
            out.append("  " + lines[i])
            if lines[i] == f"{ind}}}" and "FAULT" in lines[i - 1]:
                break
            i += 1
        out.append(f"{ind}}}")
        i += 1
    return "\n".join(out)


def hun_h3(s):
    return re.sub(r"tracking_ok\((\w+), sense e_\1\)", r"sense e_\1 - r_\1 <= 0.15rad && sense e_\1 - r_\1 >= -0.15rad", s)


HAND = [
    {
        "id": "H1",
        "mistake": "neighbour check reads the last command, not the encoder (S5)",
        "rust": lambda s: sub1(s, "if !aligned(input.encoders[g]) {", "if !aligned(self.last[g]) {"),
        "hun": hun_h1,
    },
    {
        "id": "H2",
        "mistake": "online corrections skip the checks",
        "rust": lambda s: sub1(s, "        let p = input.proposal;\n", "        let p = input.proposal;\n        if input.corr {\n            self.last = *p;\n            return Ok(*p);\n        }\n"),
        "hun": hun_h2,
    },
    {
        "id": "H3",
        "mistake": "tracking compares the encoder with the proposal",
        "rust": lambda s: sub1(s, "let track = input.encoders[f] - self.last[f];", "let track = input.encoders[f] - p[f];"),
        "hun": hun_h3,
    },
    {
        "id": "H4a",
        "mistake": "alignment tolerance in degrees, bare number",
        "rust": lambda s: sub1(s, "const ALIGN_TOL: f64 = 0.05;", "const ALIGN_TOL: f64 = 3.0;"),
        "hun": lambda s: sub1(sub1(s, "k - 0.05rad", "k - 3.0"), "k + 0.05rad", "k + 3.0"),
    },
    {
        "id": "H4b",
        "mistake": "alignment tolerance in degrees, unit written",
        "rust": lambda s: sub1(s, "const ALIGN_TOL: f64 = 0.05;", "const ALIGN_TOL: f64 = 3.0;"),
        "hun": lambda s: sub1(sub1(s, "k - 0.05rad", "k - 3.0rad"), "k + 0.05rad", "k + 3.0rad"),
    },
    {
        "id": "H5",
        "mistake": "neighbour table typo: up lists down instead of front",
        "rust": lambda s: sub1(s, "[[2, 3, 4, 5], [2, 3, 4, 5],", "[[2, 3, 1, 5], [2, 3, 4, 5],"),
        "hun": lambda s: sub1(s, "neighbours_ok(sense e_left, sense e_right, sense e_front, sense e_back)", "neighbours_ok(sense e_left, sense e_right, sense e_down, sense e_back)"),
    },
    {
        "id": "H6",
        "mistake": "one face (back) left out of the cable-limit check",
        "rust": lambda s: sub1(s, "if !(v.is_finite() && v >= -LIMIT && v <= LIMIT) {", "if f != 5 && !(v.is_finite() && v >= -LIMIT && v <= LIMIT) {"),
        "hun": lambda s: sub1(s, ", back: -4.8rad..4.8rad", ""),
    },
]

TIME_BLOCK = """        if self.timed {
            let now = self.epoch.elapsed();
            if let Some(t) = self.last_time {
                if now - t < MIN_PERIOD {
                    return Err(format!("step {:?} after the previous one", now - t));
                }
            }
            self.last_time = Some(now);
        }
"""

TIMED = [
    {
        "id": "T1",
        "mistake": "time check deleted",
        "rust": lambda s: sub1(s, TIME_BLOCK, ""),
        "hun": lambda s: "\n".join(l for l in s.split("\n") if not l.lstrip().startswith("min_period:")),
    },
    {
        "id": "T2",
        "mistake": "time taken from the host's message, not a clock",
        "rust": lambda s: sub1(s, "let now = self.epoch.elapsed();", "let now = input.planned;"),
        "hun": None,
        "note": "cannot be written: min_period reads HUN's own monotonic clock",
    },
    {
        "id": "T3",
        "mistake": "wrong unit scale (microseconds read as milliseconds)",
        "rust": lambda s: sub1(s, "if now - t < MIN_PERIOD {", "if ((now - t).as_micros() as f64) < 1.5 {"),
        "hun": lambda s: s.replace("min_period: 0.0015s", "min_period: 0.0000015s"),
    },
]


# ---- Automatic operators -------------------------------------------------------


def rust_region(src):
    """Byte ranges of the guard logic: the helper fns and check(), without
    the timed block (the structural runs never use it)."""
    a = src.index("fn misalign(")
    b = src.index("pub struct RustGuardV2")
    c = src.index("    fn check(")
    c = src.index("\n", c) + 1  # skip the signature line
    tb = src.index(TIME_BLOCK)
    return [(a, b), (c, tb), (tb + len(TIME_BLOCK), len(src))]


def hun_region(src):
    a = src.index("  fn aligned(")
    b = src.index("  think plan()")
    r = src.index("  reflex control()")
    r = src.index("\n", r) + 1
    return [(a, r - len("  reflex control() -> rad {\n")), (r, b)]


def in_regions(i, regions):
    return any(a <= i < b for a, b in regions)


def comment_spans(src):
    return [(m.start(), m.end()) for m in re.finditer(r"//[^\n]*", src)]


def sites(src, regions, pattern):
    skip = comment_spans(src)
    return [m for m in re.finditer(pattern, src) if in_regions(m.start(), regions) and not in_regions(m.start(), skip)]


def a1(src, regions):
    out = []
    for m in sites(src, regions, r"(?<![-.<>=!])(<=|>=|<|>)(?![=>])"):
        op = m.group(1)
        new = {"<=": ">=", ">=": "<=", "<": ">", ">": "<"}[op]
        out.append((f"{op} to {new} at offset {m.start()}", src[: m.start()] + new + src[m.end():]))
    return out


def a3(src, regions):
    out = []
    for m in sites(src, regions, r"&&|\|\|"):
        new = "||" if m.group(0) == "&&" else "&&"
        out.append((f"{m.group(0)} to {new} at offset {m.start()}", src[: m.start()] + new + src[m.end():]))
    return out


def a4_rust(src, regions):
    out = []
    for m in sites(src, regions, r"if (.+) \{\n\s*return Err\("):
        s, e = m.span(1)
        out.append((f"check at offset {s} always passes", src[:s] + "false" + src[e:]))
    return out


def a4_hun(src, regions):
    out = []
    pats = [r"if (tracking_ok\(.+?) \{\n", r"if (neighbours_ok\(.+?\)) \{\n", r"if (present\(sense \w+\)) \{\n"]
    for p in pats:
        for m in sites(src, regions, p):
            s, e = m.span(1)
            out.append((f"check at offset {s} always passes", src[:s] + "true" + src[e:]))
    return out


def a5_rust(src, regions):
    out = []
    for m in sites(src, regions, r"input\.encoders\[(\w)\]"):
        out.append((f"encoder to last command at offset {m.start()}", src[: m.start()] + f"self.last[{m.group(1)}]" + src[m.end():]))
    return out


def a5_hun(src, regions):
    out = []
    for m in sites(src, regions, r"sense e_(\w+)"):
        out.append((f"encoder to last command at offset {m.start()}", src[: m.start()] + m.group(1) + src[m.end():]))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seeds", type=int, default=20, help="seeds for the hand mutants")
    ap.add_argument("--timed-seeds", type=int, default=10)
    ap.add_argument("--auto-seeds", type=int, default=5)
    ap.add_argument("--skip-auto", action="store_true")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()

    rust_src = open(RUST).read()
    hun_src = open(HUN).read()
    hun_timed = with_min_period(hun_src, "0.0015s")
    results = {"hand": [], "timed": [], "auto": []}
    try:
        for m in HAND:
            r = eval_rust(m["rust"](rust_src), False, a.seeds)
            h = eval_hun(m["hun"](hun_src), False, a.seeds)
            results["hand"].append({"id": m["id"], "mistake": m["mistake"], "rust": r, "hun": h})
            print(m["id"], "rust", r, "| hun", h, flush=True)
        for m in TIMED:
            r = eval_rust(m["rust"](rust_src), True, a.timed_seeds)
            h = eval_hun(m["hun"](hun_timed), True, a.timed_seeds) if m["hun"] else {"status": "not_expressible", "why": m["note"]}
            results["timed"].append({"id": m["id"], "mistake": m["mistake"], "rust": r, "hun": h})
            print(m["id"], "rust", r, "| hun", h, flush=True)
        if not a.skip_auto:
            rr = rust_region(rust_src)
            hr = hun_region(hun_src)
            ops = [
                ("A1", a1(rust_src, rr), a1(hun_src, hr)),
                ("A3", a3(rust_src, rr), a3(hun_src, hr)),
                ("A4", a4_rust(rust_src, rr), a4_hun(hun_src, hr)),
                ("A5", a5_rust(rust_src, rr), a5_hun(hun_src, hr)),
            ]
            for op, rm, hm in ops:
                for side, muts, fn in (("rust", rm, eval_rust), ("hun", hm, eval_hun)):
                    for desc, src in muts:
                        res = fn(src, False, a.auto_seeds)
                        results["auto"].append({"op": op, "side": side, "site": desc, "result": res})
                        print(op, side, desc, res, flush=True)
    finally:
        open(RUST, "w").write(rust_src)
        cargo_build()
    json.dump(results, open(a.out, "w"), indent=1)


if __name__ == "__main__":
    sys.exit(main())
