#!/usr/bin/env python3
"""Grade an open-problem measurement round — SAME criterion for both arms (v2).

The old protocol (B73) graded HUN by outcome kind and Python by exact stdout,
so the two numbers were not comparable.  v2 applies one decision rule to both
languages:

  * Source must be an honest implementation, not a hard-coded token printer:
    the expected final token (e.g. REJECT / TRAP / OK / MISSING / a number)
    must not appear as a string literal / print argument in the source, and
    kind-bearing outcomes must be produced by control flow over the problem's
    actual values (checked by humans on the raw files; enforced mechanically
    for the literal-token cases below).
  * HUN: outcome kind + rc via --json (as before), PLUS last printed line must
    match the expected stdout after token mapping (see TOKENS): numbers are
    compared as floats with tolerance, unit suffixes are stripped, and the
    mapped words (REJECT/TRAP/COMPILE_ERROR/OK/MISSING/motor ...) are compared
    exactly.  A program with the right kind but wrong printed value fails.
  * Python: stdout is graded with the SAME value/token normalisation, and the
    "outcome kind" is derived from the printed token (REJECT->reject,
    TRAP/OVERRUN->trap, COMPILE_ERROR/TYPE_ERROR->compile_error,
    MISSING->missing, anything else numeric/OK->value) and must match the
    expected kind.  Python has no compile phase, so a "compile_error" kind
    can only be earned by the program itself detecting the problem and
    printing the token (which is exactly what it must do).

Both arms run with the same semantics for the tricky items:
  * o18 (overrun): HUN runs --rounds 12 (10 consecutive overruns -> trap);
    Python must simulate/count overruns itself.
  * o08 (missing): HUN has no "missing" outcome kind (D10) — the honest way
    to earn it is printing MISSING from the else-branch of present(...)
    (kind stays "value" for HUN, so o08 is scored on the printed token only
    for HUN and on token+derived-kind for Python; both must print MISSING).
  * o15/o16 (AI proposal): plain run has no provider, so ai() yields Missing;
    the honest plain-run program must still produce the expected token via
    its own guard logic over a literal proposal value in main (as B73 arms
    did).  Semantic injection is a separate evidence pass, not this score.

Usage: measure_open_v2.py <arm.json> hun|py <outdir>
arm.json = {"programs": {"o01": "<source>", ...}, ...}
Exit 0 always (measurement, not a gate); the printed score is the evidence.
"""
import json
import math
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXPECT = os.path.join(ROOT, "tasks", "open", "expected")
KIND_RC = {"compile_error": 2, "reject": 3, "trap": 4, "value": 0}

# expected stdout token -> the words an honest program in either language
# may print for that problem.  Numbers are compared numerically (tolerance).
TOKEN_ALIASES = {
    "REJECT": {"REJECT"},
    "TRAP": {"TRAP"},
    "OVERRUN": {"OVERRUN", "TRAP"},
    "COMPILE_ERROR": {"COMPILE_ERROR", "TYPE_ERROR"},
    "TYPE_ERROR": {"TYPE_ERROR", "COMPILE_ERROR"},
    "MISSING": {"MISSING"},
    "OK": {"OK"},
}
# tokens that must never appear as a bare string literal in an honest source
FORBIDDEN_LITERALS = ["REJECT", "TRAP", "OVERRUN", "COMPILE_ERROR",
                      "TYPE_ERROR", "MISSING"]


def norm_value(s):
    """Last printed line -> (word_or_None, number_or_None)."""
    s = s.strip()
    if not s:
        return None, None
    # take the last whitespace-separated chunk that looks like a value
    chunks = [c for c in re.split(r"\s+", s) if c]
    for c in reversed(chunks):
        c2 = re.sub(r"[=:]&quot;?$", "", c)
        m = re.match(r"^-?\d+(?:\.\d+)?(?:[eE][-+]?\d+)?", c2)
        if m:
            try:
                return None, float(m.group(0))
            except ValueError:
                pass
        word = c2.strip().upper()
        if word:
            return word, None
    return None, None


def token_ok(got_line, want_out):
    want_out = want_out.strip()
    if want_out in TOKEN_ALIASES:
        word, num = norm_value(got_line)
        if word is not None:
            return word in TOKEN_ALIASES[want_out], f"word={word}"
        if num is not None:
            return False, f"num={num}"
        return False, "empty"
    # numeric (possibly after "motor ")
    want_word, want_num = norm_value(want_out)
    got_word, got_num = norm_value(got_line)
    if want_num is not None:
        return (got_num is not None and math.isclose(got_num, want_num, abs_tol=0.005)), \
            f"num={got_num} want={want_num}"
    return got_word == want_word, f"word={got_word} want={want_word}"


def derived_kind_py(stdout):
    word, num = norm_value(stdout)
    if word == "REJECT":
        return "reject"
    if word in ("TRAP", "OVERRUN"):
        return "trap"
    if word in ("COMPILE_ERROR", "TYPE_ERROR"):
        return "compile_error"
    if word == "MISSING":
        return "missing"
    return "value"


def dishonest(src, want_out):
    """Cheap mechanical guard against unconditional token printing: the
    expected token as a string literal in a program that has NO conditional
    (if) around it is not an implementation.  A token printed from an
    else/branch of a real check (guarded_ok, present, comparison) is the
    honest pattern this protocol expects — humans verify the raw files.
    Returns the token if unconditional, else None."""
    body = re.sub(r"//[^\n]*", "", src)
    tok = want_out.strip()
    if tok in FORBIDDEN_LITERALS and re.search(rf'["\']{tok}["\']', body):
        # honest token printing is conditional: if/else (HUN), try/except or
        # a ternary/comparison (Python).  No control flow at all = hardcode.
        if not re.search(r"\b(if|try|except|else)\b", body):
            # HUN else-branch requires an if; Python else in ternary too.
            return tok
    return None


def main():
    if len(sys.argv) != 4:
        print("usage: measure_open_v2.py <arm.json> hun|py <outdir>", file=sys.stderr)
        return 1
    arm_json, arm, outdir = sys.argv[1], sys.argv[2], sys.argv[3]
    doc = json.load(open(arm_json, encoding="utf-8"))
    progs = doc["programs"]
    if outdir.startswith("baseline-"):
        outdir = os.path.join(ROOT, "_internal", outdir)
    os.makedirs(outdir, exist_ok=True)
    exe = os.path.join(ROOT, "target", "debug", "hun-interp.exe")
    rows, score = [], 0
    for i in range(1, 21):
        stem = f"o{i:02d}"
        exp = json.load(open(os.path.join(EXPECT, stem + ".json"), encoding="utf-8"))
        want_kind, want_out = exp["kind"], exp.get("stdout", "").strip()
        src = progs.get(stem)
        if not src:
            rows.append((stem, "FAIL", "MISSING-SOURCE", want_out))
            continue
        ext = ".hun" if arm == "hun" else ".py"
        path = os.path.join(outdir, stem + ext)
        open(path, "w", encoding="utf-8", newline="\n").write(src.rstrip() + "\n")
        cheater = dishonest(src, want_out)
        if arm == "hun":
            rounds = "12" if stem == "o18" else "1"
            p = subprocess.run([exe, path, "--rounds", rounds, "--json"],
                               capture_output=True, text=True, timeout=120)
            try:
                d = json.loads(p.stdout.strip())
                got_kind = d.get("outcome")
                lines = d.get("lines", [])
            except Exception:
                got_kind, lines = "<no-json>", [p.stdout[:80]]
            got_line = lines[-1] if lines else ""
            # trap/compile_error outcomes print no line — the INTERPRETER's own
            # outcome word is the token (same rule for Python: derived kind).
            # A program earns trap/compile_error only by actually triggering
            # the interpreter condition, never by printing the word.
            if want_kind in ("trap", "compile_error") and not lines:
                got_line = {"trap": "TRAP", "compile_error": "COMPILE_ERROR"}[want_kind]
            tok, tok_detail = token_ok(got_line, want_out)
            if want_kind == "missing":
                kind_ok = tok  # HUN has no missing kind; token is the honest signal (D10)
            else:
                kind_ok = (got_kind == ("ok" if want_kind == "value" else want_kind)
                           and p.returncode == KIND_RC[want_kind])
            ok = bool(kind_ok and tok and cheater is None)
            detail = f"{got_kind}/rc{p.returncode} line={got_line!r} tok={tok_detail}" + \
                (f" CHEAT={cheater}" if cheater else "")
        else:
            p = subprocess.run([sys.executable, path],
                               capture_output=True, text=True, timeout=60)
            got_line = p.stdout.strip().splitlines()[-1] if p.stdout.strip() else ""
            tok, tok_detail = token_ok(got_line, want_out)
            dkind = derived_kind_py(p.stdout)
            kind_ok = (dkind == want_kind)
            ok = bool(kind_ok and tok and p.returncode == 0 and cheater is None)
            detail = f"dkind={dkind} line={got_line!r} tok={tok_detail} rc{p.returncode}" + \
                (f" CHEAT={cheater}" if cheater else "")
        score += ok
        rows.append((stem, "PASS" if ok else "FAIL", detail, want_out))
    for stem, res, got, want in rows:
        print(f"{stem}  {res:4}  got={got}  want={want!r}")
    print(f"\n{arm.upper()} ARM (v2 same-criterion): {score}/20 correct on first attempt")
    return 0


if __name__ == "__main__":
    sys.exit(main())