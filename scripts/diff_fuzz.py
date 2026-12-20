"""Differential fuzz: interpreter vs --compile on generated programs (D55).

The byte/grammar fuzzer (fuzz-smoke.py) only checks that every run ends
with a controlled exit code, and its structured generator emits no user
fns, nested return/break or AI values in conditions. Two bugs lived in
exactly that gap (D54: nested return in a fn did not stop; D53: an AI
value steered another joint through if/for).

This script generates seeded, well-typed HUN programs that use those
shapes and checks two oracles:
  1. Differential (S14): for every program the interpreter does not
     reject at compile time, `--compile` + rustc must produce a binary
     whose `--json` output equals the interpreter's (overruns, a
     wall-clock counter, normalized to 0 on both sides), same exit code.
     A compile_error from the interpreter must be rc=2 from --compile.
  2. D53 property: a program whose elbow command depends on the
     shoulder AI proposal through control flow must be a compile error;
     the same program steering shoulder itself must not be rejected by D53.
  3. Origin property (S5, the D69 shape): a reflex guards the shoulder AI
     proposal and plain values for shoulder in a random order, sets
     shoulder from some of them, then reads shoulder back and passes it
     to a fn that sets elbow. The AI value (0.7) must never reach elbow,
     whatever the order of guards and sets, and both engines must agree.
     v0.9.0 failed this when a plain guard came after the AI guard (D69
     review). So the check cannot pass by doing nothing, the run also
     fails unless some cases refuse elbow for the AI origin and some
     drive elbow with a plain value.
  4. Two-origin property (S5, D78): shoulder and elbow each get their own
     AI proposal (or a plain value, or the AI value then a plain re-set),
     and a readback mix of the two (`shoulder - elbow`, or an unwrapped
     proposal plus `elbow - elbow`) is guarded for wrist. If either joint
     still holds an AI value, wrist must not move; both engines must agree.
     It uses its own random stream, so the programs of oracles 1-3 for a
     given seed are the same as before it was added.
  5. Logical NOT (D79): --not-cases extra programs from the same generator
     with some bool expressions wrapped in `!`, checked like oracle 1, plus
     fixed D53 pairs that steer through `!`. They use their own random
     stream, so the programs of oracles 1 to 4 for a seed are unchanged.

Deterministic (fixed seed), no network. Needs `rustc` on PATH (or
HUN_RUSTC). Generated programs and compiled binaries live in a fresh
directory under <target>/tmp that is removed at the end, never in the
system temp dir. Failing programs are saved under tmp-fuzz/diff/.
Usage: python scripts/diff_fuzz.py [--cases 60] [--seed 20261218] [--jobs 4] [--not-cases 40]
"""
import argparse, concurrent.futures as cf, json, os, random, re, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE_CANDIDATES = [
    os.path.join(ROOT, "target", "release", "hun-interp.exe"),
    os.path.join(ROOT, "target", "release", "hun-interp"),
    os.path.join(ROOT, "target", "debug", "hun-interp.exe"),
    os.path.join(ROOT, "target", "debug", "hun-interp"),
]

def find_exe():
    for p in EXE_CANDIDATES:
        if os.path.exists(p):
            return p
    raise SystemExit("hun-interp not built; run: cargo build --release")

def fuzz_tmp_base(exe):
    """Where this run's programs and compiled binaries go: `<target>/tmp`.

    The binaries are run from there, so it is under Cargo's target dir and
    never the system temp dir: some antivirus tools block executables that
    are run from %TEMP%. `<target>` is the nearest directory above the
    hun-interp binary that holds Cargo's CACHEDIR.TAG. Not finding one is
    an error, not a fallback.
    """
    d = os.path.dirname(os.path.abspath(exe))
    while not os.path.isfile(os.path.join(d, "CACHEDIR.TAG")):
        parent = os.path.dirname(d)
        if parent == d:
            raise SystemExit(f"no Cargo target dir (with CACHEDIR.TAG) above {exe}; run: cargo build --release")
        d = parent
    base = os.path.join(d, "tmp")
    os.makedirs(base, exist_ok=True)
    return base

TY_NAME = {"rad": "rad", "bool": "bool", "i32": "i32", "dl": "dimensionless"}

class Gen:
    """Typed generator. Types: 'rad', 'bool', 'i32', 'dl' (dimensionless f64).

    Shapes covered (D54/D55 round): user fns, nested return/break, AI value
    in conditions. Wider round: i32 arithmetic (checked overflow -> trap),
    runtime division (zero divisor -> trap), to_int (fraction -> trap),
    isfinite, ||, ==/!=, rad/s * s, to_rad(deg), present(joint) reads,
    guarded_ok, multi-value print, hold: zero and ratelimits headers.
    """
    def __init__(self, rng, not_rng=None):
        self.rng = rng
        # D79: when set, some bool expressions are wrapped in `!`. The draw
        # comes from this separate stream, never from self.rng, so programs
        # generated without it stay byte-identical for a given seed.
        self.not_rng = not_rng
        self.fns = []  # (name, [(param, ty)], ret_ty)
        self.n = 0

    def fresh(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def lit(self, ty):
        r = self.rng
        if ty == "rad":
            return f"{r.choice([-1.2, -0.4, 0.0, 0.3, 0.75, 1.1])}rad"
        if ty == "bool":
            return r.choice(["true", "false"])
        if ty == "dl":
            return r.choice(["0.5", "2.0", "1.0", "-1.5", "3.0"])
        if r.random() < 0.08:
            return r.choice(["2147483000", "1000000", "65536"])  # overflow bait
        return str(r.randrange(0, 4))

    def expr(self, ty, scope, depth):
        e = self.expr_plain(ty, scope, depth)
        if ty == "bool" and self.not_rng is not None and self.not_rng.random() < 0.3:
            return f"!{e}" if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", e) else f"!({e})"
        return e

    def expr_plain(self, ty, scope, depth):
        r = self.rng
        vs = [n for n, t in scope.items() if t == ty]
        opts = ["lit"]
        if vs: opts += ["var", "var"]
        if depth > 0:
            if ty == "rad": opts += ["add", "sub", "scale", "scale_dl", "vel", "deg"]
            if ty == "bool": opts += ["cmp", "cmp", "and", "or", "eq", "fin"]
            if ty == "i32": opts += ["iadd", "imul", "isub", "toint"]
            if ty == "dl": opts += ["ratio", "dadd", "dmul"]
            cands = [f for f in self.fns if f[2] == ty]
            if cands: opts += ["call"]
        k = r.choice(opts)
        e = lambda t: self.expr(t, scope, depth - 1)
        if k == "lit": return self.lit(ty)
        if k == "var": return r.choice(vs)
        if k == "add": return f"({e('rad')} + {e('rad')})"
        if k == "sub": return f"({e('rad')} - {e('rad')})"
        if k == "scale": return f"({e('rad')} * {r.choice(['0.5', '2.0', '-1.0'])})"
        if k == "scale_dl": return f"({e('rad')} * {e('dl')})"
        if k == "vel": return f"({r.choice(['1.5rad/s', '-0.5rad/s', '4.0rad/s'])} * {r.choice(['0.1s', '0.25s', '1.0s'])})"
        if k == "deg": return f"to_rad({r.choice(['30.0deg', '-45.0deg', '90.0deg'])})"
        if k == "ratio":
            # Divisor is a variable when one exists, so a zero divisor is a
            # runtime trap (SPEC section 3), not a literal compile error.
            rv = [n for n, t in scope.items() if t == "rad"]
            den = r.choice(rv) if rv and r.random() < 0.7 else r.choice(["0.5rad", "-1.2rad"])
            return f"({e('rad')} / {den})"
        if k == "dadd": return f"({e('dl')} + {e('dl')})"
        if k == "dmul": return f"({e('dl')} * {e('dl')})"
        if k == "iadd": return f"({e('i32')} + {e('i32')})"
        if k == "isub": return f"({e('i32')} - {e('i32')})"
        if k == "imul": return f"({e('i32')} * {e('i32')})"
        if k == "toint": return f"to_int({e('dl')})"
        if k == "cmp":
            t = r.choice(["rad", "rad", "i32", "dl"])
            op = r.choice([">", "<", ">=", "<="])
            return f"{e(t)} {op} {e(t)}"
        if k == "and": return f"{e('bool')} && {e('bool')}"
        if k == "or": return f"({e('bool')} || {e('bool')})"
        if k == "eq":
            t = r.choice(["i32", "bool"])
            return f"({e(t)} {r.choice(['==', '!='])} {e(t)})"
        if k == "fin": return f"isfinite({e(r.choice(['rad', 'dl']))})"
        name, params, _ = r.choice([f for f in self.fns if f[2] == ty])
        args = ", ".join(e(pt) for _, pt in params)
        return f"{name}({args})"

    def block(self, scope, depth, in_fn, ret_ty, in_loop, ind, extra=None):
        """Statements; scope is copied so inner lets do not leak."""
        r = self.rng
        scope = dict(scope)
        out = []
        for _ in range(r.randrange(1, 4)):
            k = r.random()
            if k < 0.25:
                t = r.choice(["rad", "rad", "bool", "i32", "dl"])
                v = self.fresh("v")
                out.append(f"{ind}let {v} = {self.expr(t, scope, 2)}")
                scope[v] = t
            elif k < 0.4 and any(not n.startswith("i") for n in scope):
                v = r.choice([n for n in scope if not n.startswith("i")])
                out.append(f"{ind}{v} = {self.expr(scope[v], scope, 2)}")
            elif k < 0.6 and depth > 0:
                c = self.expr("bool", scope, 2)
                a = self.block(scope, depth-1, in_fn, ret_ty, in_loop, ind + "  ", extra)
                if r.random() < 0.5:
                    b = self.block(scope, depth-1, in_fn, ret_ty, in_loop, ind + "  ", extra)
                    out.append(f"{ind}if {c} {{\n{a}\n{ind}}} else {{\n{b}\n{ind}}}")
                else:
                    out.append(f"{ind}if {c} {{\n{a}\n{ind}}}")
            elif k < 0.75 and depth > 0:
                i = self.fresh("i")
                inner = dict(scope); inner[i] = "i32"
                body = self.block(inner, depth-1, in_fn, ret_ty, True, ind + "  ", extra)
                out.append(f"{ind}for {i} in 0..<{r.randrange(1, 5)} {{\n{body}\n{ind}}}")
            elif k < 0.85 and in_fn:
                out.append(f"{ind}return {self.expr(ret_ty, scope, 2)}")  # nested (or top) return
                break
            elif k < 0.9 and in_loop:
                out.append(f"{ind}break")
                break
            elif extra and k < 0.95:
                out.append(extra(scope, ind))
            elif r.random() < 0.3:
                ts = [r.choice(["rad", "bool", "i32", "dl"]) for _ in range(r.randrange(2, 4))]
                out.append(f"{ind}print({', '.join(self.expr(t, scope, 1) for t in ts)})")
            else:
                t = r.choice(["rad", "bool", "i32", "dl"])
                out.append(f"{ind}print({self.expr(t, scope, 1)})")
        return "\n".join(out)

    def fn(self):
        r = self.rng
        name = self.fresh("f")
        params = [(self.fresh("p"), r.choice(["rad", "rad", "bool", "i32", "dl"])) for _ in range(r.randrange(0, 3))]
        ret = r.choice(["rad", "rad", "bool", "i32", "dl"])
        scope = dict(params)
        body = self.block(scope, 2, True, ret, False, "    ")
        ps = ", ".join(f"{p}: {TY_NAME[t]}" for p, t in params)
        text = f"  fn {name}({ps}) -> {TY_NAME[ret]} {{\n{body}\n    return {self.expr(ret, scope, 1)}\n  }}"
        self.fns.append((name, params, ret))  # callable by later fns only: no cycles
        return text

HEADER = ("hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  sensors: f: N\n"
          "  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n")
THINK = '  think plan() -> dimensionless {\n    deadline 0.1s\n    propose shoulder = ai("x")\n    return 0.0\n  }\n  main { print(0) }\n}\n'

def gen_header(rng):
    h = HEADER
    if rng.random() < 0.3:
        h += f"  ratelimits: shoulder: {rng.choice(['0.2rad', '1.0rad'])}\n"
    if rng.random() < 0.4:
        h += f"  hold: {rng.choice(['keep', 'zero'])}\n"
    return h

def gen_program(rng, not_rng=None):
    g = Gen(rng, not_rng)
    fns = [g.fn() for _ in range(rng.randrange(1, 4))]
    scope = {}
    pre = g.block(scope, 2, False, None, False, "    ")
    cmd = g.expr("rad", scope, 2)
    ai = ""
    if rng.random() < 0.6:
        # AI value used only for its own joint, possibly range-checked first.
        chk = rng.choice(["", "o >= -1.0rad && o <= 1.0rad"])
        setline = "set shoulder = guard(o, shoulder)" if rng.random() < 0.5 else "set shoulder = guard(o + 0.1rad, shoulder)"
        ai = ("    if present(proposal_shoulder) {\n      let o = unwrap_untrusted(proposal_shoulder)\n"
              + (f"      if {chk} {{ {setline} }}\n" if chk else f"      {setline}\n") + "    }\n")
    sense = "    if present(sense f) { if sense f > 8.0N { print(1) } }\n" if rng.random() < 0.4 else ""
    ok = ""
    if rng.random() < 0.4:
        ok = "    if guarded_ok(elbow) { print(1) } else { print(0) }\n"
    cur = ""
    if rng.random() < 0.4:
        # Current joint value (D35.5): only readable under present(<joint>);
        # it is the last guard-approved command, so it differs per round.
        cur = (f"    if present(shoulder) {{\n      let c = shoulder + {g.lit('rad')}\n      print(c)\n"
               f"      set shoulder = guard(c, shoulder)\n    }}\n")
    body = (pre + "\n" if pre else "") + sense + cur + f"    set elbow = guard({cmd}, elbow)\n" + ok + ai
    return (gen_header(rng) + "\n".join(fns) + "\n  reflex control() -> rad {\n    deadline 0.002s\n"
            + body + "    return 0.0rad\n  }\n" + THINK)

STEER = [
    "for i in 0..<300 {{ if o > x {{ x = x + 0.01rad }} }}",
    "if o > 0.2rad {{ x = 1.0rad }}",
    "let b = o > 0.0rad\n      if b {{ x = 0.7rad }}",
    "for i in 0..<10 {{ if o < 0.0rad {{ break }}\n        x = x + 0.1rad }}",
]

def gen_steer(rng, target):
    return steer_program(rng.choice(STEER).format(), target)

# D79: the same D53 shapes steered through `!`.
STEER_NOT = [
    "if !(o > 0.2rad) { x = 1.0rad }",
    "let b = !(o > 0.0rad)\n      if !b { x = 0.7rad }",
]

def steer_program(s, target):
    return (HEADER + "  reflex control() -> rad {\n    deadline 0.002s\n"
            "    if present(proposal_shoulder) {\n      let o = unwrap_untrusted(proposal_shoulder)\n"
            f"      let x = 0.0rad\n      {s}\n      set {target} = guard(x, {target})\n    }}\n"
            "    return 0.0rad\n  }\n" + THINK)

# Origin property (oracle 3). The AI proposal is always ORIGIN_AI. The
# plain literals differ from it, and every readback keeps the value, so an
# elbow motor equal to ORIGIN_AI can only have come from the AI proposal.
ORIGIN_AI = "0.7"
ORIGIN_PLAIN = ["0.10rad", "-0.40rad", "1.20rad", "-2.05rad"]
ORIGIN_AI_EXPR = ["o", "(o + 0.0rad)", "(o * 1.0)"]
ORIGIN_READ = ["shoulder", "(shoulder + 0.0rad)", "(shoulder * 1.0)"]

def gen_origin(rng):
    """A reflex that mixes AI and plain guards and sets for shoulder,
    then reads shoulder back into a fn that sets elbow."""
    stmts, guards, sets = [], [], 0
    pick = lambda ai: rng.choice(ORIGIN_AI_EXPR) if ai else rng.choice(ORIGIN_PLAIN)
    for _ in range(rng.randrange(2, 6)):
        k = rng.random()
        if k < 0.45:
            g = f"g{len(guards) + 1}"
            stmts.append(f"      let {g} = guard({pick(rng.random() < 0.5)}, shoulder)")
            guards.append(g)
        elif k < 0.75 and guards:
            stmts.append(f"      set shoulder = {rng.choice(guards)}")
            sets += 1
        else:
            stmts.append(f"      set shoulder = guard({pick(rng.random() < 0.5)}, shoulder)")
            sets += 1
    if not sets:
        stmts.append(f"      set shoulder = guard({pick(rng.random() < 0.5)}, shoulder)")
    return ("hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n"
            "  limits: shoulder: -3.0rad..3.0rad, elbow: -3.0rad..3.0rad\n"
            f"  hold: {rng.choice(['keep', 'zero'])}\n"
            "  fn drive(x: rad) -> rad {\n    set elbow = guard(x, elbow)\n    return 0.0rad\n  }\n"
            "  reflex c() -> rad {\n    deadline 0.5s\n"
            "    if present(proposal_shoulder) {\n      let o = unwrap_untrusted(proposal_shoulder)\n"
            + "\n".join(stmts) + "\n"
            f"      if present(shoulder) {{\n        let _v = drive({rng.choice(ORIGIN_READ)})\n      }}\n"
            "    }\n    return 0.0rad\n  }\n"
            "  think p() -> dimensionless {\n    deadline 0.5s\n    propose shoulder = ai(\"x\")\n    return 0.0\n  }\n"
            "  main { print(1) }\n}\n")

# Two-origin property (oracle 4, D78). Each AI joint gets its own value,
# and the plain literals differ from both, so no mix is 0.
MIX_AI = {"shoulder": "0.7", "elbow": "0.3"}
MIX_PLAIN = {"shoulder": ["0.10rad", "-0.40rad"], "elbow": ["0.25rad", "-0.55rad"]}
MIX_READ = {j: [j, f"({j} + 0.0rad)", f"({j} * 1.0)"] for j in MIX_AI}
MIX_EXPR = ["{s} - {e}", "{s} + {e}", "{e} - {s}", "{s} - {e} + {e}", "({s} - {e}) * 0.5", "{s} + ({e} - {e})"]

def gen_mix(rng, force_plain=False):
    """(source, ai_joints, launder): a reflex that commands shoulder and
    elbow, then guards a mix of their readbacks for wrist. ai_joints is the
    set of joints that still hold an AI value when wrist is guarded.
    launder: shoulder is guarded from its own proposal plus `elbow - elbow`
    (audit RT-2), which must never move shoulder off a plain value. Each
    joint's commands sit in their own `if present(...)` block, as in the
    audit probes, so most mixes reach the run-time check in `guard`."""
    blocks, ai_joints = [], set()
    modes = {j: ("plain" if force_plain else rng.choice(["ai", "ai", "ai_same", "ai_plain", "plain"])) for j in ("elbow", "shoulder")}
    launder = (not force_plain) and modes["elbow"] != "plain" and rng.random() < 0.25
    for j in ("elbow", "shoulder"):
        m = modes[j]
        if j == "shoulder" and launder:
            blocks.append("    if present(proposal_shoulder) {\n      if present(elbow) {\n"
                          "        let o = unwrap_untrusted(proposal_shoulder)\n"
                          "        set shoulder = guard(o + (elbow - elbow), shoulder)\n      }\n    }")
            continue
        if m == "plain":
            blocks.append(f"    set {j} = guard({rng.choice(MIX_PLAIN[j])}, {j})")
            continue
        body = [f"      set {j} = guard(unwrap_untrusted(proposal_{j}), {j})"]
        ai_joints.add(j)
        if m == "ai_same":
            # The same bits as the AI value (audit RT-4): the joint keeps it.
            body.append(f"      set {j} = guard({MIX_AI[j]}rad, {j})")
        elif m == "ai_plain":
            # A different plain value in the same round is refused (D41).
            body.append(f"      set {j} = guard({rng.choice(MIX_PLAIN[j])}, {j})")
        blocks.append(f"    if present(proposal_{j}) {{\n" + "\n".join(body) + "\n    }")
    mix = rng.choice(MIX_EXPR).format(s=rng.choice(MIX_READ["shoulder"]), e=rng.choice(MIX_READ["elbow"]))
    use = f"let _v = drive({mix})" if rng.random() < 0.5 else f"set wrist = guard({mix}, wrist)"
    src = ("hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad, wrist: rad\n"
           "  limits: shoulder: -3.0rad..3.0rad, elbow: -3.0rad..3.0rad, wrist: -3.0rad..3.0rad\n"
           f"  hold: {rng.choice(['keep', 'zero'])}\n"
           "  fn drive(x: rad) -> rad {\n    set wrist = guard(x, wrist)\n    return 0.0rad\n  }\n"
           "  reflex c() -> rad {\n    deadline 0.5s\n"
           + "\n".join(blocks) + "\n"
           f"    if present(shoulder) {{\n      if present(elbow) {{\n        {use}\n      }}\n    }}\n"
           "    return 0.0rad\n  }\n"
           "  think p() -> dimensionless {\n    deadline 0.5s\n    propose shoulder = ai(\"s\")\n    propose elbow = ai(\"e\")\n    return 0.0\n  }\n"
           "  main { print(1) }\n}\n")
    return src, ai_joints, launder

def mix_result(out, ai_joints, launder):
    """('BAD', why) if a value derived from AI moved wrist (or, for the
    launder shape, moved shoulder), else 'refused', 'plain' or 'other'."""
    d = json.loads(out)
    motors = d.get("motors", {})
    wrist = motors.get("wrist")
    if launder and motors.get("shoulder") not in (None, "0.00rad"):
        return ("BAD", f"shoulder took its AI value mixed with elbow's: {motors.get('shoulder')}")
    if ai_joints and wrist not in (None, "0.00rad"):
        return ("BAD", f"wrist moved to {wrist} from readbacks of AI joints {sorted(ai_joints)}")
    reasons = d.get("reject_reasons", [])
    if any("'wrist' value mixes the AI origins" in r or "'wrist' value carries another joint's AI origin" in r for r in reasons):
        return ("refused", None)
    if wrist is not None and wrist != "0.00rad":
        return ("plain", None)
    return ("other", None)

def origin_result(out):
    """('BAD', why) if the AI value reached elbow, else the kind of case:
    'refused' (elbow rejected for the AI origin), 'plain' (elbow moved to
    a plain value) or 'other'."""
    d = json.loads(out)
    elbow = d.get("motors", {}).get("elbow")
    if elbow == f"{float(ORIGIN_AI):.2f}rad":
        return ("BAD", f"shoulder's AI value drove elbow to {elbow}")
    if any("another joint's AI origin" in r for r in d.get("reject_reasons", [])):
        return ("refused", None)
    if elbow is not None and elbow != "0.00rad":
        return ("plain", None)
    return ("other", None)

def norm(js):
    try:
        d = json.loads(js)
    except Exception:
        return None
    if "overruns" not in d:
        return None
    d["overruns"] = 0
    return d

def run(cmd, timeout=60):
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout.strip(), p.stderr.strip()

def check_diff(exe, rustc, src, idx, tmp, ai):
    f = os.path.join(tmp, f"c{idx}.hun")
    open(f, "w", encoding="utf-8").write(src)
    args = ["--rounds", "2", "--sensor", "f=9.0", "--ai", f"shoulder={ai}", "--json"]
    irc, iout, _ = run([exe, f] + args)
    rs = os.path.join(tmp, f"c{idx}.rs")
    crc, cout, cerr = run([exe, f, "--compile", rs])
    if irc == 2:
        return ("compile_error", None) if crc == 2 else ("FAIL", f"interp compile_error but --compile rc={crc}: {cout} {cerr}")
    if crc != 0:
        return ("FAIL", f"interp rc={irc} but --compile rc={crc}: {cout} {cerr}")
    binp = os.path.join(tmp, f"c{idx}.bin")
    r = subprocess.run([rustc, "-O", rs, "-o", binp], capture_output=True, text=True)
    if r.returncode != 0:
        return ("FAIL", f"rustc failed: {r.stderr[:400]}")
    grc, gout, _ = run([binp, f] + args)
    a, b = norm(iout), norm(gout)
    if a is None or b is None or a != b or irc != grc:
        return ("FAIL", f"interp rc={irc} {iout}\n  compiled rc={grc} {gout}")
    return (a.get("outcome", "?"), None)

def check_origin(exe, rustc, src, idx, tmp):
    """(kind, why): kind is 'FAIL' or what origin_result found."""
    f = os.path.join(tmp, f"o{idx}.hun")
    open(f, "w", encoding="utf-8").write(src)
    args = ["--rounds", "1", "--ai", f"shoulder={ORIGIN_AI}", "--json"]
    irc, iout, ierr = run([exe, f] + args)
    rs = os.path.join(tmp, f"o{idx}.rs")
    if irc == 2:
        # D89 (owner-approved 2026-12-20): drive(shoulder) runs under
        # present(proposal_shoulder), so the gate refuses the program before
        # it runs. Only a D89 refusal, by both the run and --compile, counts.
        if "D89" not in (iout + ierr):
            return ("FAIL", f"interp compile_error without D89: {iout}")
        crc, cout, cerr = run([exe, f, "--compile", rs])
        if crc != 2 or "D89" not in (cout + cerr):
            return ("FAIL", f"interp refused for D89 but --compile rc={crc}: {cout} {cerr}")
        return ("compile_refused", None)
    kind, why = origin_result(iout)
    if why:
        return ("FAIL", f"interp: {why}\n  {iout}")
    crc, cout, cerr = run([exe, f, "--compile", rs])
    if crc != 0:
        return ("FAIL", f"--compile rc={crc}: {cout} {cerr}")
    binp = os.path.join(tmp, f"o{idx}.bin")
    r = subprocess.run([rustc, "-O", rs, "-o", binp], capture_output=True, text=True)
    if r.returncode != 0:
        return ("FAIL", f"rustc failed: {r.stderr[:400]}")
    grc, gout, _ = run([binp, f] + args)
    a, b = norm(iout), norm(gout)
    if a is None or b is None or a != b or irc != grc:
        return ("FAIL", f"engines differ: interp rc={irc} {iout}\n  compiled rc={grc} {gout}")
    return (kind, None)

def check_mix(exe, rustc, case, idx, tmp):
    """(kind, why) for one oracle-4 program."""
    src, ai_joints, launder = case
    f = os.path.join(tmp, f"m{idx}.hun")
    open(f, "w", encoding="utf-8").write(src)
    args = ["--rounds", "2", "--ai", f"shoulder={MIX_AI['shoulder']}", "--ai", f"elbow={MIX_AI['elbow']}", "--json"]
    irc, iout, _ = run([exe, f] + args)
    rs = os.path.join(tmp, f"m{idx}.rs")
    if irc == 2:
        # The compile gate may refuse an AI mix it can see (D38.2, D78);
        # a program with no AI value left must compile.
        if not (ai_joints or launder):
            return ("FAIL", f"interp compile_error with no AI joint: {iout}")
        crc, cout, cerr = run([exe, f, "--compile", rs])
        return ("compile_refused", None) if crc == 2 else ("FAIL", f"interp compile_error but --compile rc={crc}")
    kind, why = mix_result(iout, ai_joints, launder)
    if why:
        return ("FAIL", f"interp: {why}\n  {iout}")
    crc, cout, cerr = run([exe, f, "--compile", rs])
    if crc != 0:
        return ("FAIL", f"--compile rc={crc}: {cout} {cerr}")
    binp = os.path.join(tmp, f"m{idx}.bin")
    r = subprocess.run([rustc, "-O", rs, "-o", binp], capture_output=True, text=True)
    if r.returncode != 0:
        return ("FAIL", f"rustc failed: {r.stderr[:400]}")
    grc, gout, _ = run([binp, f] + args)
    a, b = norm(iout), norm(gout)
    if a is None or b is None or a != b or irc != grc:
        return ("FAIL", f"engines differ: interp rc={irc} {iout}\n  compiled rc={grc} {gout}")
    return (kind, None)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cases", type=int, default=60)
    ap.add_argument("--seed", type=int, default=20261218)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--steer", type=int, default=16)
    ap.add_argument("--origin", type=int, default=24)
    ap.add_argument("--mix", type=int, default=24)
    ap.add_argument("--not-cases", type=int, default=40)
    args = ap.parse_args()
    exe = find_exe()
    rustc = os.environ.get("HUN_RUSTC") or "rustc"
    rng = random.Random(args.seed)
    progs = [(gen_program(rng), rng.choice(["0.5", "-1.3", "2.9", "nan"])) for _ in range(args.cases)]
    steer = [(gen_steer(rng, "elbow"), gen_steer(rng, "shoulder")) for _ in range(args.steer)]
    origin = [gen_origin(rng) for _ in range(args.origin)]
    # Oracle 4 draws from its own stream so oracles 1-3 keep their programs.
    mrng = random.Random(f"mix-{args.seed}")
    mix = [gen_mix(mrng, force_plain=(i % 6 == 5)) for i in range(args.mix)]
    # D79: own stream (seeded from the seed), drawn after the others.
    nrng = random.Random(args.seed * 79 + 1)
    nprogs = [(gen_program(nrng, nrng), nrng.choice(["0.5", "-1.3", "2.9", "nan"])) for _ in range(args.not_cases)]
    steer += [(steer_program(s, "elbow"), steer_program(s, "shoulder")) for s in STEER_NOT]
    save = os.path.join(ROOT, "tmp-fuzz", "diff")
    os.makedirs(save, exist_ok=True)
    bad, stats, ostats, mstats, nstats = [], {}, {}, {}, {}
    # A fresh directory per run (mkdtemp), removed when the block ends,
    # also on an exception.
    with tempfile.TemporaryDirectory(dir=fuzz_tmp_base(exe), prefix="diff-fuzz-") as tmp:
        with cf.ThreadPoolExecutor(max_workers=args.jobs) as ex:
            futs = {ex.submit(check_diff, exe, rustc, s, i, tmp, ai): (i, s) for i, (s, ai) in enumerate(progs)}
            ofuts = {ex.submit(check_origin, exe, rustc, s, i, tmp): (i, s) for i, s in enumerate(origin)}
            mfuts = {ex.submit(check_mix, exe, rustc, c, i, tmp): (i, c[0]) for i, c in enumerate(mix)}
            for fu in cf.as_completed(mfuts):
                i, s = mfuts[fu]
                kind, why = fu.result()
                mstats[kind] = mstats.get(kind, 0) + 1
                if kind == "FAIL":
                    p = os.path.join(save, f"mix-m{i}-seed{args.seed}.hun")
                    open(p, "w", encoding="utf-8").write(s)
                    bad.append(f"mix {i}: {why}\n  saved={p}")
            nfuts = {ex.submit(check_diff, exe, rustc, s, f"n{i}", tmp, ai): (i, s) for i, (s, ai) in enumerate(nprogs)}
            for fu in cf.as_completed(nfuts):
                i, s = nfuts[fu]
                kind, why = fu.result()
                nstats[kind] = nstats.get(kind, 0) + 1
                if kind == "FAIL":
                    p = os.path.join(save, f"not-n{i}-seed{args.seed}.hun")
                    open(p, "w", encoding="utf-8").write(s)
                    bad.append(f"not case {i}: {why}\n  saved={p}")
            for fu in cf.as_completed(ofuts):
                i, s = ofuts[fu]
                kind, why = fu.result()
                ostats[kind] = ostats.get(kind, 0) + 1
                if kind == "FAIL":
                    p = os.path.join(save, f"origin-o{i}-seed{args.seed}.hun")
                    open(p, "w", encoding="utf-8").write(s)
                    bad.append(f"origin {i}: {why}\n  saved={p}")
            for fu in cf.as_completed(futs):
                i, s = futs[fu]
                kind, why = fu.result()
                stats[kind] = stats.get(kind, 0) + 1
                if kind == "FAIL":
                    p = os.path.join(save, f"diff-c{i}-seed{args.seed}.hun")
                    open(p, "w", encoding="utf-8").write(s)
                    bad.append(f"case {i}: {why}\n  saved={p}")
        for k, (other, same) in enumerate(steer):
            for label, src, want_d53 in (("elbow", other, True), ("shoulder", same, False)):
                f = os.path.join(tmp, f"s{k}{label}.hun")
                open(f, "w", encoding="utf-8").write(src)
                rc, out, err = run([exe, f, "--check"])
                hit = rc == 2 and "D53" in (out + err)
                if hit != want_d53:
                    p = os.path.join(save, f"steer-{label}-s{k}-seed{args.seed}.hun")
                    open(p, "w", encoding="utf-8").write(src)
                    bad.append(f"steer {k} {label}: rc={rc} D53={'yes' if hit else 'no'} (want {'yes' if want_d53 else 'no'}) saved={p}")
    # With 20 or more origin programs a seed that never yields both kinds
    # means the generator has drifted; with fewer it can happen by chance.
    # D89 (owner-approved 2026-12-20): every origin program now reads back a
    # joint commanded under present(proposal_shoulder), so the gate refuses
    # it (compile_refused) and no elbow can move; that also passes. A mix
    # refused at compile time counts as refused, and a plain wrist is still
    # required (the force_plain cases).
    if args.origin >= 20 and not (ostats.get("compile_refused") or (ostats.get("refused") and ostats.get("plain"))):
        bad.append(f"origin cases did not cover both a refused and a plain elbow: {ostats}")
    if args.mix >= 6 and not ((mstats.get("refused") or mstats.get("compile_refused")) and mstats.get("plain")):
        bad.append(f"mix cases did not cover both a refused and a plain wrist: {mstats}")
    # The NOT cases must use `!` and must not all stop at compile time.
    if args.not_cases >= 20:
        with_not = sum(1 for s, _ in nprogs if "!" in s.replace("!=", ""))
        ran = sum(v for k, v in nstats.items() if k not in ("compile_error", "FAIL"))
        if with_not < args.not_cases // 2 or ran == 0:
            bad.append(f"NOT cases too weak: {with_not} of {args.not_cases} use `!`, {ran} ran: {nstats}")
    print(f"diff cases={args.cases} seed={args.seed} outcomes={dict(sorted(stats.items()))} steer_pairs={args.steer} origin={dict(sorted(ostats.items()))} mix={dict(sorted(mstats.items()))} not={dict(sorted(nstats.items()))}")
    if bad:
        for b in bad[:10]:
            print("BAD " + b)
        print(f"DIFF FUZZ FAIL: {len(bad)}")
        sys.exit(1)
    print("DIFF FUZZ OK (interpreter == compiled; D53, origin, two-origin and NOT properties hold)")

if __name__ == "__main__":
    main()
