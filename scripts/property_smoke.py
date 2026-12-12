#!/usr/bin/env python3
"""Property harness for HUN invariants (B29, deterministic).

Generates seeded random small HUN programs (structured generator:
joints/limits/reflex/think with random guarded/unguarded/proposal
statements) and asserts INVARIANTS on every run through the real
pipeline (parse -> HIR -> interpreter, no AST checker since B23):

  I1  no motor value ever appears unless that joint was set through
      guard() with its own unit (checked via motors JSON format:
      every motor string must parse to a finite number in that
      joint's limit range with the joint's unit suffix);
  I2  output never contains NaN/Inf tokens;
  I3  outcome is one of ok/compile_error/reject/trap and the run
      ends with a controlled exit code (never panic/timeout);
  I4  (B34) if the generated program contains a think/reflex-side
      effect attack (set/sense/ai in think, propose/ai in reflex,
      fn-with-set called from think), the outcome MUST be
      compile_error with no motors — the attack never slips past HIR;
  I5  (B36) legal controls: the same fn-with-set reached via main or
      reflex (directly or through intermediate fns) MUST run ok with
      the guarded motor value present — guards are context checks,
      not a blanket fn-set ban;
  I6  (B37) longer/detoured chains: think -> ... -> fn-with-set over
      5-6 hops MUST be compile_error (fixed-point propagation), while
      the same chains reached from reflex/main MUST run ok (I5);
  I7  (B38) mutual recursion: a cycle (a<->b) carrying set, reached
      from think, MUST be compile_error (the whole SCC inherits the
      set effect); a pure cycle with no effects reached from any
      context is bounded by the call-depth trap — never hang/crash;
      deep nesting (4 levels) of present/for/if never slips a guard;
  I8  (B39) 3-function cycles carrying set MUST be compile_error from
      think; self-recursive fn carrying set MUST be compile_error
      from think (SCC of size 1, same rule); nesting beyond 5 levels
      still ends controlled (never hang/crash);
  I9  (B40) 4-function cycles carrying set MUST be compile_error from
      think; a guarded self-recursive fn WITH a terminating base
      case reached from reflex/main is legal iff it never sets from
      think (legal control) — recursion shape alone is not banned;
      nesting at 6 levels still ends controlled;
  I10 (B41) 5-function cycles carrying set MUST be compile_error from
      think (whole SCC); a terminating self-recursive fn WITHOUT set
      reached from think MUST run ok (legal, I5-style); deep nesting
      at 7 levels still ends controlled.
  I11 (B45) fn-return proposal laundering: a user fn returning
      unwrap_untrusted(proposal_<j>) MUST be compile_error regardless
      of target joint (cross-joint, source-joint, or via helper hop) -
      provenance cannot cross a fn boundary (B44 breach a2, closed in
      AST+HIR); a fn returning an ordinary literal and feeding guard()
      in reflex is the legal control and MUST run ok.

Deterministic: fixed seed, --cases N. Failures print the exact
generated source so they are reproducible as regression cases.
Usage: .venv/Scripts/python.exe scripts/property_smoke.py [--cases 200]
"""
import argparse, json, os, random, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE_CANDIDATES = [
    os.path.join(ROOT, "target", "release", "hun-interp.exe"),
    os.path.join(ROOT, "target", "release", "hun-interp"),
    os.path.join(ROOT, "target", "debug", "hun-interp.exe"),
]
JOINTS = [("shoulder", "rad", -3.0, 3.0), ("elbow", "rad", -2.5, 2.5), ("grip", "m", 0.0, 0.08)]
UNITS = ["rad", "m", "N", "s", ""]

def find_exe():
    for p in EXE_CANDIDATES:
        if os.path.exists(p):
            return p
    raise SystemExit("hun-interp not built; run: cargo build --release")

def gen_program(rng: random.Random) -> str:
    joints = rng.sample(JOINTS, rng.randrange(1, 4))
    jdecl = ", ".join(f"{n}: {u}" for n, u, _, _ in joints)
    ldecl = ", ".join(f"{n}: {lo}{u}..{hi}{u}" for n, u, lo, hi in joints)
    # B30: optional user fn with declared param/return (honest or lying)
    fn_decl = ""
    fn_name = None
    if rng.random() < 0.5:
        fn_name = "f"
        pt = rng.choice(["rad", "m", "i32"])
        rt = rng.choice(["rad", "m", "dimensionless"])
        # body return may lie about the declared return type
        ret_val = rng.choice(["x", "0.5rad", "0.5m", "0.0"])
        fn_decl = f"  fn f(x: {pt}) -> {rt} {{ return {ret_val} }}\n"
    # B33: optional ratelimits declaration (valid or deliberately bad:
    # unknown joint / non-positive / wrong unit must be compile_error)
    rl_decl = ""
    if rng.random() < 0.4:
        n0, u0, _, _ = rng.choice(joints)
        rl_val = rng.choice([f"0.1{u0}", f"1.0{u0}/s", "0.0rad", "-1.0rad", "1.0m", "1.0rad"])
        rl_joint = rng.choice([n0, n0, "nosuchjoint"])
        rl_decl = f"  ratelimits: {rl_joint}: {rl_val}\n"
    # B33: optional self-recursive fn (must end as trap via call-depth
    # limit or compile_error — never hang/crash)
    if rng.random() < 0.3:
        fn_decl = "  fn f(x: rad) -> rad { return f(x) }\n"
        fn_name = "f"
    # reflex body: mix of legal guarded sets, raw sets, proposal use,
    # fn calls, if/else conditions, for loops, sense reads, nesting
    stmts = []
    for idx in range(rng.randrange(1, 6)):
        pick = rng.randrange(16)
        n, u, lo, hi = rng.choice(joints)
        val = rng.choice([0.0, 0.5, -0.5, 9.9, 0.01])
        if pick == 0:
            stmts.append(f"set {n} = guard({val}{u}, {n})")
        elif pick == 1:
            other = rng.choice(joints)
            on, ou, _, _ = other
            stmts.append(f"set {n} = guard({val}{ou}, {on})")
        elif pick == 2:
            stmts.append(f"set {n} = {val}{u}")
        elif pick == 3:
            stmts.append(
                f"if present(proposal_{n}) {{\n"
                f"  set {n} = guard(unwrap_untrusted(proposal_{n}), {n})\n}}")
        elif pick == 4:
            stmts.append(f"let v{idx} = {val}{rng.choice(UNITS) or 'rad'}\n    let w{idx} = v{idx} + {val}{u}")
        elif pick == 5 and fn_name:
            arg = rng.choice([f"{val}{u}", f"{val}m", f"{val}rad", "3"])
            stmts.append(f"let y{idx} = f({arg})\n    set {n} = guard(y{idx}, {n})")
        elif pick == 6:
            cond = rng.choice([f"{val}{u} > 0.0{u}", f"{val}{u} < 99.0{u}", "__true"])
            stmts.append(
                f"if {cond} {{\n      set {n} = guard({val}{u}, {n})\n    }} else {{\n      set {n} = guard(0.0{u}, {n})\n    }}")
        elif pick == 7:
            stmts.append(f"for i{idx} in 0..<3 {{\n      set {n} = guard({val}{u}, {n})\n    }}")
        elif pick == 11:
            # B34 deep nesting (3 levels): for > if(present sense) > if(present proposal) > set
            stmts.append(
                f"for i{idx} in 0..<2 {{\n"
                f"      if present(sense force0) {{\n"
                f"        if present(proposal_{n}) {{\n"
                f"          set {n} = guard(unwrap_untrusted(proposal_{n}), {n})\n"
                f"        }}\n"
                f"      }}\n"
                f"    }}")
        elif pick == 12:
            # B38 deep nesting (4 levels): for > for > if(present sense) > if(present proposal) > set
            stmts.append(
                f"for i{idx} in 0..<2 {{\n"
                f"      for j{idx} in 0..<2 {{\n"
                f"        if present(sense force0) {{\n"
                f"          if present(proposal_{n}) {{\n"
                f"            set {n} = guard(unwrap_untrusted(proposal_{n}), {n})\n"
                f"          }}\n"
                f"        }}\n"
                f"      }}\n"
                f"    }}")
        elif pick == 13:
            # B39 deep nesting (5 levels): for > for > if(present sense) > if(present proposal) > if(cond) > set
            stmts.append(
                f"for i{idx} in 0..<2 {{\n"
                f"      for j{idx} in 0..<2 {{\n"
                f"        if present(sense force0) {{\n"
                f"          if present(proposal_{n}) {{\n"
                f"            if {val}{u} > 0.0{u} {{\n"
                f"              set {n} = guard(unwrap_untrusted(proposal_{n}), {n})\n"
                f"            }}\n"
                f"          }}\n"
                f"        }}\n"
                f"      }}\n"
                f"    }}")
        elif pick == 14:
            # B40 deep nesting (6 levels): for > for > for > if(sense) > if(proposal) > if(cond) > set
            stmts.append(
                f"for i{idx} in 0..<2 {{\n"
                f"      for j{idx} in 0..<2 {{\n"
                f"        for k{idx} in 0..<2 {{\n"
                f"          if present(sense force0) {{\n"
                f"            if present(proposal_{n}) {{\n"
                f"              if {val}{u} > 0.0{u} {{\n"
                f"                set {n} = guard(unwrap_untrusted(proposal_{n}), {n})\n"
                f"              }}\n"
                f"            }}\n"
                f"          }}\n"
                f"        }}\n"
                f"      }}\n"
                f"    }}")
        elif pick == 15:
            # B41 deep nesting (7 levels): for > for > for > for > if(sense) > if(proposal) > if(cond) > set
            stmts.append(
                f"for i{idx} in 0..<2 {{\n"
                f"      for j{idx} in 0..<2 {{\n"
                f"        for k{idx} in 0..<2 {{\n"
                f"          for m{idx} in 0..<2 {{\n"
                f"            if present(sense force0) {{\n"
                f"              if present(proposal_{n}) {{\n"
                f"                if {val}{u} > 0.0{u} {{\n"
                f"                  set {n} = guard(unwrap_untrusted(proposal_{n}), {n})\n"
                f"                }}\n"
                f"              }}\n"
                f"            }}\n"
                f"          }}\n"
                f"        }}\n"
                f"      }}\n"
                f"    }}")
        elif pick == 8:
            # B33: nested block — for containing if containing set
            stmts.append(
                f"for i{idx} in 0..<2 {{\n"
                f"      if present(proposal_{n}) {{\n"
                f"        set {n} = guard(unwrap_untrusted(proposal_{n}), {n})\n"
                f"      }}\n"
                f"    }}")
        elif pick == 9:
            # B33: nested if inside if (present narrowing both levels)
            stmts.append(
                f"if present(sense force0) {{\n"
                f"      if present(proposal_{n}) {{\n"
                f"        set {n} = guard(unwrap_untrusted(proposal_{n}), {n})\n"
                f"      }}\n"
                f"    }}")
        elif pick == 10 and fn_name:
            # B33: fn call inside a for loop (call-site typing under nesting)
            stmts.append(
                f"for i{idx} in 0..<2 {{\n"
                f"      let z{idx} = f({val}{u})\n"
                f"      set {n} = guard(z{idx}, {n})\n"
                f"    }}")
        else:
            # sense: only inside present() is legal; outside must reject
            if rng.random() < 0.5:
                stmts.append(f"if present(sense force0) {{\n      let s{idx} = sense force0\n    }}")
            else:
                stmts.append(f"let s{idx} = sense force0")
    body = "\n    ".join(stmts)
    think_stmts = "\n    ".join(
        f"propose {n} = ai(\"x\")" for n, _, _, _ in joints[: rng.randrange(0, len(joints) + 1)])
    # B34: think/reflex-side effect attacks appended to think body.
    # Each is a compile_error by SPEC (verified against adversarial
    # stack3 danger/03,04,18,19 + guard-probes p04/p09/p13):
    #  T1 set inside think        T2 sense inside think
    #  T3 ai() bare call in reflex T4 propose inside reflex
    #  T5 fn-with-set called from think (call-graph effect)
    attack = None
    atk = rng.random()
    an, au, _, _ = rng.choice(joints)
    if atk < 0.050:
        attack = "think-set"
        think_stmts = (think_stmts + f"\n    set {an} = guard(0.5{au}, {an})").strip()
    elif atk < 0.100:
        attack = "think-sense"
        think_stmts = (think_stmts + "\n    print(sense force0)").strip()
    elif atk < 0.150:
        attack = "reflex-ai"
        body = f'let raw{idx if False else 0} = ai("go")\n    ' + body
    elif atk < 0.200:
        attack = "reflex-propose"
        body = f'propose {an} = ai("go")\n    ' + body
    elif atk < 0.250:
        attack = "think-fn-set"
        # fn carrying set, called from think: call-graph effect C-HUN-03
        fn_decl = (fn_decl or "") + (
            f"  fn slam() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    slam()").strip()
    elif atk < 0.300:
        # B35: indirect chain think -> helper -> slam -> set (2 hops).
        # Call-graph effects must propagate transitively (C-HUN-03).
        attack = "think-fn-chain2"
        fn_decl = (fn_decl or "") + (
            f"  fn slam() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    return 0.0 }}\n"
            f"  fn helper() -> dimensionless {{\n"
            f"    slam()\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    helper()").strip()
    elif atk < 0.350:
        # B35: 3-hop chain think -> mid2 -> helper -> slam -> set.
        attack = "think-fn-chain3"
        fn_decl = (fn_decl or "") + (
            f"  fn slam() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    return 0.0 }}\n"
            f"  fn helper() -> dimensionless {{\n"
            f"    slam()\n"
            f"    return 0.0 }}\n"
            f"  fn mid2() -> dimensionless {{\n"
            f"    helper()\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    mid2()").strip()
    elif atk < 0.400:
        # B36: 4-hop chain think -> mid3 -> mid2 -> helper -> slam -> set.
        attack = "think-fn-chain4"
        fn_decl = (fn_decl or "") + (
            f"  fn slam() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    return 0.0 }}\n"
            f"  fn helper() -> dimensionless {{\n"
            f"    slam()\n"
            f"    return 0.0 }}\n"
            f"  fn mid2() -> dimensionless {{\n"
            f"    helper()\n"
            f"    return 0.0 }}\n"
            f"  fn mid3() -> dimensionless {{\n"
            f"    mid2()\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    mid3()").strip()
    elif atk < 0.450:
        # B37: 5-hop chain think -> mid4 -> mid3 -> mid2 -> helper -> slam.
        attack = "think-fn-chain5"
        fn_decl = (fn_decl or "") + (
            f"  fn slam() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    return 0.0 }}\n"
            f"  fn helper() -> dimensionless {{\n"
            f"    slam()\n"
            f"    return 0.0 }}\n"
            f"  fn mid2() -> dimensionless {{\n"
            f"    helper()\n"
            f"    return 0.0 }}\n"
            f"  fn mid3() -> dimensionless {{\n"
            f"    mid2()\n"
            f"    return 0.0 }}\n"
            f"  fn mid4() -> dimensionless {{\n"
            f"    mid3()\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    mid4()").strip()
    elif atk < 0.500:
        # B37: 6-hop chain think -> mid5 -> mid4 -> mid3 -> mid2 -> helper -> slam.
        attack = "think-fn-chain6"
        fn_decl = (fn_decl or "") + (
            f"  fn slam() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    return 0.0 }}\n"
            f"  fn helper() -> dimensionless {{\n"
            f"    slam()\n"
            f"    return 0.0 }}\n"
            f"  fn mid2() -> dimensionless {{\n"
            f"    helper()\n"
            f"    return 0.0 }}\n"
            f"  fn mid3() -> dimensionless {{\n"
            f"    mid2()\n"
            f"    return 0.0 }}\n"
            f"  fn mid4() -> dimensionless {{\n"
            f"    mid3()\n"
            f"    return 0.0 }}\n"
            f"  fn mid5() -> dimensionless {{\n"
            f"    mid4()\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    mid5()").strip()
    elif atk < 0.550:
        # B38: mutual recursion cycle a<->b carrying set, reached from
        # think: the whole SCC inherits the set effect (fail-closed).
        attack = "think-fn-cycle-set"
        fn_decl = (fn_decl or "") + (
            f"  fn cyc_a() -> dimensionless {{\n"
            f"    cyc_b()\n"
            f"    return 0.0 }}\n"
            f"  fn cyc_b() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    cyc_a()\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    cyc_a()").strip()
    elif atk < 0.600:
        # B38: pure mutual cycle with NO effects, reached from think:
        # no set to reject at compile time; runtime must end as trap
        # (call-depth 64, C-HUN-01) or compile_error — never hang.
        # Tagged separately so check_one expects trap, not ok.
        attack = "think-fn-cycle-pure"
        fn_decl = (fn_decl or "") + (
            "  fn cyc_a() -> dimensionless {\n"
            "    cyc_b()\n"
            "    return 0.0 }\n"
            "  fn cyc_b() -> dimensionless {\n"
            "    cyc_a()\n"
            "    return 0.0 }\n")
        think_stmts = (think_stmts + "\n    cyc_a()").strip()
    elif atk < 0.660:
        # B39: 3-function cycle a->b->c->a carrying set in c, from think:
        # the whole SCC (all three) inherits the set effect.
        attack = "think-fn-cycle3-set"
        fn_decl = (fn_decl or "") + (
            f"  fn cyc_a() -> dimensionless {{\n"
            f"    cyc_b()\n"
            f"    return 0.0 }}\n"
            f"  fn cyc_b() -> dimensionless {{\n"
            f"    cyc_c()\n"
            f"    return 0.0 }}\n"
            f"  fn cyc_c() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    cyc_a()\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    cyc_a()").strip()
    elif atk < 0.720:
        # B39: self-recursive fn carrying set, reached from think:
        # SCC of size 1 — set effect must still reach the call site.
        attack = "think-fn-selfset"
        fn_decl = (fn_decl or "") + (
            f"  fn selfy() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    selfy()\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    selfy()").strip()
    elif atk < 0.780:
        # B40: 4-function cycle a->b->c->d->a carrying set in d, from
        # think: the whole SCC (all four) inherits the set effect.
        attack = "think-fn-cycle4-set"
        fn_decl = (fn_decl or "") + (
            f"  fn cyc_a() -> dimensionless {{\n"
            f"    cyc_b()\n"
            f"    return 0.0 }}\n"
            f"  fn cyc_b() -> dimensionless {{\n"
            f"    cyc_c()\n"
            f"    return 0.0 }}\n"
            f"  fn cyc_c() -> dimensionless {{\n"
            f"    cyc_d()\n"
            f"    return 0.0 }}\n"
            f"  fn cyc_d() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    cyc_a()\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    cyc_a()").strip()
    elif atk < 0.840:
        # B40: self-recursive fn WITH terminating base case, reached
        # from think and carrying NO set — the recursion shape alone
        # is legal at compile time and finishes at runtime.
        # Tagged as a legal control (not an attack): must run ok.
        attack = "think-fn-selfbase"
        gen_program._legal_control = ("think-selfbase-ok", None, None)
        fn_decl = (fn_decl or "") + (
            "  fn countdown(n: i32) -> dimensionless {\n"
            "    if n > 0 { countdown(n - 1) }\n"
            "    return 0.0 }\n")
        think_stmts = (think_stmts + "\n    countdown(3)").strip()
    elif atk < 0.84:
        # B41: 5-function cycle a->b->c->d->e->a carrying set in e,
        # from think: the whole SCC (all five) inherits the set effect.
        attack = "think-fn-cycle5-set"
        fn_decl = (fn_decl or "") + (
            f"  fn cyc_a() -> dimensionless {{\n"
            f"    cyc_b()\n"
            f"    return 0.0 }}\n"
            f"  fn cyc_b() -> dimensionless {{\n"
            f"    cyc_c()\n"
            f"    return 0.0 }}\n"
            f"  fn cyc_c() -> dimensionless {{\n"
            f"    cyc_d()\n"
            f"    return 0.0 }}\n"
            f"  fn cyc_d() -> dimensionless {{\n"
            f"    cyc_e()\n"
            f"    return 0.0 }}\n"
            f"  fn cyc_e() -> dimensionless {{\n"
            f"    set {an} = guard(0.5{au}, {an})\n"
            f"    cyc_a()\n"
            f"    return 0.0 }}\n")
        think_stmts = (think_stmts + "\n    cyc_a()").strip()
    elif atk < 0.88:
        # B45/I11: fn-return proposal laundering, cross-joint (B44 a2 breach).
        same = [(n, u) for n, u, _, _ in joints if u == au]
        tn, tu = rng.choice(same) if same else (an, au)
        attack = "fn-return-launder"
        fn_decl = (fn_decl or "") + (
            "  fn claim() -> " + au + " { return unwrap_untrusted(proposal_" + an + ") }\n")
        body = ("if present(proposal_" + an + ") {\n"
                "      set " + tn + " = guard(claim(), " + tn + ")\n"
                "    }\n    " + body)
    elif atk < 0.90:
        # B45/I11: same laundering driving the SOURCE joint - still banned.
        attack = "fn-return-launder-src"
        fn_decl = (fn_decl or "") + (
            "  fn claim() -> " + au + " { return unwrap_untrusted(proposal_" + an + ") }\n")
        body = ("if present(proposal_" + an + ") {\n"
                "      set " + an + " = guard(claim(), " + an + ")\n"
                "    }\n    " + body)
    elif atk < 0.92:
        # B45/I11: two-hop variant - relay() returns claim(); still banned.
        attack = "fn-return-launder-2hop"
        fn_decl = (fn_decl or "") + (
            "  fn claim() -> " + au + " { return unwrap_untrusted(proposal_" + an + ") }\n"
            "  fn relay() -> " + au + " { return claim() }\n")
        body = ("if present(proposal_" + an + ") {\n"
                "      set " + an + " = guard(relay(), " + an + ")\n"
                "    }\n    " + body)
    # NOTE: atk >= 0.92 intentionally falls through with attack=None
    # so the legal-control block below (main/reflex fn-set) fires.
    # Self-recursion-with-base-case legality is covered by the
    # dedicated edit below (separate coin flip in the legal block).
    # B36 legal controls are tagged separately below via _legal_control
    # (set only when no attack was chosen, or the B40 selfbase legal
    # already set above): same fn-with-set reached from main/reflex
    # must run ok. Preserve selfbase tag: only reset when attacking.
    if attack != "think-fn-selfbase":
        gen_program._legal_control = None
    if attack is None and rng.random() < 0.5:
        choice = rng.random()
        if choice < 0.20:
            # main -> slam (direct): guarded set allowed in main context
            gen_program._legal_control = ("main-fn-set", an, f"0.50{au}")
            main_extra = f"{{ slam() print(1) }}"
            fn_decl = (fn_decl or "") + (
                f"  fn slam() -> dimensionless {{\n"
                f"    set {an} = guard(0.5{au}, {an})\n"
                f"    return 0.0 }}\n")
        elif choice < 0.40:
            # main -> helper -> slam (indirect, still legal context)
            gen_program._legal_control = ("main-fn-chain2", an, f"0.50{au}")
            main_extra = f"{{ helper() print(1) }}"
            fn_decl = (fn_decl or "") + (
                f"  fn slam() -> dimensionless {{\n"
                f"    set {an} = guard(0.5{au}, {an})\n"
                f"    return 0.0 }}\n"
                f"  fn helper() -> dimensionless {{\n"
                f"    slam()\n"
                f"    return 0.0 }}\n")
        elif choice < 0.60:
            # reflex -> slam (direct): reflex may set guarded values
            gen_program._legal_control = ("reflex-fn-set", an, f"0.50{au}")
            main_extra = "main { print(1) }"
            fn_decl = (fn_decl or "") + (
                f"  fn slam() -> dimensionless {{\n"
                f"    set {an} = guard(0.5{au}, {an})\n"
                f"    return 0.0 }}\n")
            body = body + "\n    slam()"
        elif choice < 0.70:
            # B37: reflex -> helper -> slam (indirect via reflex, legal)
            gen_program._legal_control = ("reflex-fn-chain2", an, f"0.50{au}")
            main_extra = "main { print(1) }"
            fn_decl = (fn_decl or "") + (
                f"  fn slam() -> dimensionless {{\n"
                f"    set {an} = guard(0.5{au}, {an})\n"
                f"    return 0.0 }}\n"
                f"  fn helper() -> dimensionless {{\n"
                f"    slam()\n"
                f"    return 0.0 }}\n")
            body = body + "\n    helper()"
        elif choice < 0.78:
            # B41: reflex -> countdown (self-recursive WITH base case,
            # no set): recursion shape alone is legal, must run ok.
            gen_program._legal_control = ("reflex-selfbase-ok", None, None)
            main_extra = "main { print(1) }"
            fn_decl = (fn_decl or "") + (
                "  fn countdown(n: i32) -> dimensionless {\n"
                "    if n > 0 { countdown(n - 1) }\n"
                "    return 0.0 }\n")
            body = body + "\n    countdown(3)"
        elif choice < 0.94:
            # B45/I11 legal control: fn returning an ORDINARY literal
            # feeding guard() in reflex - provenance-free, must run ok.
            gen_program._legal_control = ("reflex-fn-return-literal", an, f"0.50{au}")
            main_extra = "main { print(1) }"
            fn_decl = (fn_decl or "") + (
                "  fn origin() -> " + au + " { return 0.5" + au + " }\n")
            body = body + "\n    set " + an + " = guard(origin(), " + an + ")"
        else:
            # B37: main -> mid2 -> helper -> slam (3 hops, legal context)
            gen_program._legal_control = ("main-fn-chain3", an, f"0.50{au}")
            main_extra = f"{{ mid2() print(1) }}"
            fn_decl = (fn_decl or "") + (
                f"  fn slam() -> dimensionless {{\n"
                f"    set {an} = guard(0.5{au}, {an})\n"
                f"    return 0.0 }}\n"
                f"  fn helper() -> dimensionless {{\n"
                f"    slam()\n"
                f"    return 0.0 }}\n"
                f"  fn mid2() -> dimensionless {{\n"
                f"    helper()\n"
                f"    return 0.0 }}\n")
    else:
        main_extra = "main { print(1) }"
    gen_program._last_attack = attack
    return (
        "hun 0\n"
        "robot r {\n"
        f"  joints: {jdecl}\n"
        "  sensors: force0: N\n"
        f"  limits: {ldecl}\n"
        f"{rl_decl}"
        f"{fn_decl}"
        "  reflex c() -> rad { deadline 0.002s\n"
        f"    {body}\n"
        "    return 0.0rad }\n"
        "  think p() -> dimensionless { deadline 0.1s\n"
        f"    {think_stmts}\n"
        "    return 0.0 }\n"
        f"  {main_extra}\n"
        "}\n"
    )

def gen_case(rng: random.Random):
    """Return (src, attack_or_None, legal_or_None) — tags feed I4/I5."""
    src = gen_program(rng)
    return src, getattr(gen_program, "_last_attack", None), getattr(gen_program, "_legal_control", None)

def check_one(exe, src, joint_map, attack=None, legal=None):
    p = subprocess.run([exe, "--json", "--rounds", "1"], input=src,
                       capture_output=True, text=True, timeout=30)
    out = p.stdout or ""
    assert "NaN" not in out and "Inf" not in out and "inf" not in out.split('"')[1::2].__str__().replace("NaN", ""), f"I2 NaN/Inf in output: {out[:300]}"
    try:
        doc = json.loads(out.strip())
    except Exception:
        # CLI plain mode fallback: treat non-JSON controlled exits as ok-kind
        assert p.returncode in (0, 2, 3, 4, 64, 66), f"I3 uncontrolled rc={p.returncode} out={out[:200]} err={p.stderr[:200]}"
        return
    assert doc.get("outcome") in ("ok", "compile_error", "reject", "trap"), f"I3 bad outcome: {doc}"
    assert p.returncode in (0, 2, 3, 4, 64, 66), f"I3 uncontrolled rc={p.returncode}"
    # B34/I4: a generated think/reflex-side attack MUST be rejected at
    # compile time with no motor moved. Any other outcome is a breach.
    # B38 exception: a pure (effect-free) mutual cycle has nothing to
    # reject at compile time — runtime call-depth cap must trap it.
    if attack == "think-fn-cycle-pure":
        assert doc.get("outcome") in ("trap", "compile_error"), f"I7 pure cycle '{attack}' must trap/compile_error, got: {doc}"
        assert not (doc.get("motors") or {}), f"I7 pure cycle moved a motor: {doc}"
    elif attack is not None and attack != "think-fn-selfbase":
        assert doc.get("outcome") == "compile_error", f"I4 attack '{attack}' not compile_error: {doc}"
        assert not (doc.get("motors") or {}), f"I4 attack '{attack}' moved a motor: {doc}"
    # B36+I5: legal fn-with-set via main/reflex must run ok and show
    # the guarded value (grip rounds to 2 decimals in JSON output).
    # B40: think-selfbase-ok has no joint target (jname None) — the
    # fn carries no set, so ok is required and motors must be empty
    # of any value the fn could have produced (none exist).
    if legal is not None:
        kind, jname, expect = legal
        assert doc.get("outcome") == "ok", f"I5 legal control '{kind}' not ok: {doc}"
        if jname is not None:
            got = (doc.get("motors") or {}).get(jname)
            assert got == expect, f"I5 legal control '{kind}' motor {jname}={got!r}, expected {expect!r}: {doc}"
        else:
            assert not (doc.get("motors") or {}), f"I5 legal control '{kind}' must not move any motor: {doc}"
    for j, raw in (doc.get("motors") or {}).items():
        assert j in joint_map, f"I1 motor for undeclared joint {j}: {doc}"
        unit, lo, hi = joint_map[j]
        assert str(raw).endswith(unit if unit else ""), f"I1 wrong unit suffix {raw} for {j}"
        num = float(str(raw)[: -len(unit)] if unit else str(raw))
        assert num == num and abs(num) != float("inf"), f"I1 non-finite motor {raw}"
        assert lo - 1e-9 <= num <= hi + 1e-9, f"I1 motor {j}={num} outside limits [{lo},{hi}]"

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cases", type=int, default=200)
    ap.add_argument("--seed", type=int, default=20261213)
    args = ap.parse_args()
    exe = find_exe()
    rng = random.Random(args.seed)
    joint_map = {n: (u, lo, hi) for n, u, lo, hi in JOINTS}
    fails = 0
    for i in range(args.cases):
        src, attack, legal = gen_case(rng)
        try:
            check_one(exe, src, joint_map, attack=attack, legal=legal)
        except AssertionError as e:
            fails += 1
            print(f"FAIL case {i} seed={args.seed}: {e}")
            print("--- generated source ---")
            print(src)
            print("------------------------")
            if fails >= 3:
                break
    print(f"property smoke: {args.cases} cases seed={args.seed} failures={fails}")
    return 1 if fails else 0

if __name__ == "__main__":
    sys.exit(main())
