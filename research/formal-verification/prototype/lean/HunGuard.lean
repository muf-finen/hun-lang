/-!
# A Lean 4 model of HUN's `guard` + `set` for one joint

This is a MODEL of `src/checker.rs` (the `"guard"` builtin, `Stmt::SetMotor`,
`anchor_rates`, `apply_hold_zero`), written at commit effe43d and re-checked
at d34edef. It is not extracted
from the Rust code. What links the two is the conformance check at the end
of this file: `main` replays vectors that the real runtime produced
(`../rust/src/bin/gen_vectors.rs`) and fails on any difference.

Numbers: a finite value is an integer `k` meaning `k / 1024` (exact in
f64). Every non-finite f64 (NaN, +inf, -inf) is `Num.nonfinite`.
Rust compares against `cap + cap*1e-9 + 1e-12`; on this grid that equals
`≤ cap` for any cap below about 976,000 in the joint's unit. Larger caps
are outside the model.

Out of the model: units, the AI-origin and spent-episode checks (an input
flag `originBad`), the second-set-in-one-round rule (D41), sensors and
Missing, traps, deadlines and fuel, several joints at once.
-/

namespace Hun

structure Cfg where
  lo : Int
  hi : Int
  cap : Option Int
  holdZero : Bool

structure St where
  motor : Option Int
  anchor : Option Int
  travel : Int

inductive Num where
  | fin (k : Int)
  | nonfinite

def adist (a b : Int) : Int := if a ≤ b then b - a else a - b

def stepOf (s : St) (x : Int) : Int :=
  match s.motor with
  | some p => adist x p
  | none => 0

def anchorOf (s : St) : Int :=
  match s.anchor with
  | some a => a
  | none => s.motor.getD 0

/-- D38.1 + D38-B3: the cap applies to travel from the round-start anchor
and to path travel within the round; the first command of a joint that
has never been commanded is free (SAFETY_CONTRACT N1). -/
def rateBad (c : Cfg) (s : St) (x : Int) : Bool :=
  match c.cap with
  | none => false
  | some cap =>
    let first := s.motor.isNone && s.anchor.isNone
    !first && (decide (cap < adist x (anchorOf s)) || decide (cap < s.travel + stepOf s x))

/-- `some x`: guard accepts `x`. `none`: reject. -/
def hunGuard (c : Cfg) (s : St) (v : Num) (originBad : Bool := false) : Option Int :=
  match v with
  | .nonfinite => none
  | .fin x =>
    if decide (x < c.lo) || decide (c.hi < x) || rateBad c s x || originBad then none else some x

/-- `set j = guard(v, j)`: write on accept, apply `hold` on reject. -/
def applySet (c : Cfg) (s : St) (v : Num) (originBad : Bool := false) : St :=
  match hunGuard c s v originBad with
  | some x =>
    match c.cap with
    | some _ =>
      { motor := some x
        anchor := some (anchorOf s)
        travel := s.travel + stepOf s x }
    | none => { s with motor := some x }
  | none =>
    if c.holdZero && c.cap.isNone then { s with motor := some 0 } else s

/-- `anchor_rates` at the start of every control round. -/
def roundStart (c : Cfg) (s : St) : St :=
  { s with anchor := (if c.cap.isSome then s.motor else none), travel := 0 }

/-- One `Session` step of the conformance program: round start, then at
most one guarded set from the AI proposal. Returns (state, rejected). -/
def roundStep (c : Cfg) (s : St) (inp : Option Num) : St × Bool :=
  let s0 := roundStart c s
  match inp with
  | none => (s0, false)
  | some v => (applySet c s0 v, (hunGuard c s0 v).isNone)

/-! ## Properties -/

/-- P1. An accepted value is finite and inside the joint's limits. -/
theorem guard_accepts_only_in_limits (c : Cfg) (s : St) (v : Num) (ob : Bool) (x : Int)
    (h : hunGuard c s v ob = some x) : v = .fin x ∧ c.lo ≤ x ∧ x ≤ c.hi := by
  cases v with
  | nonfinite => simp [hunGuard] at h
  | fin y =>
    simp only [hunGuard] at h
    split at h
    · contradiction
    · rename_i hc
      simp only [Option.some.injEq] at h
      subst h
      simp only [Bool.or_eq_true, decide_eq_true_eq, not_or] at hc
      exact ⟨rfl, by omega, by omega⟩

/-- P2. A rejected value never reaches the motor: under `hold: keep`, or for
a ratelimited joint, a reject leaves the commanded value unchanged. -/
theorem reject_leaves_motor (c : Cfg) (s : St) (v : Num) (ob : Bool)
    (hr : hunGuard c s v ob = none) (hk : c.holdZero = false ∨ c.cap.isSome = true) :
    (applySet c s v ob).motor = s.motor := by
  simp only [applySet, hr]
  cases hk with
  | inl h => simp [h]
  | inr h =>
    cases hc : c.cap with
    | none => simp [hc] at h
    | some _ => simp

/-- P2'. Under `hold: zero` a reject of an uncapped joint writes exactly 0. -/
theorem reject_hold_zero_writes_zero (c : Cfg) (s : St) (v : Num) (ob : Bool)
    (hr : hunGuard c s v ob = none) (hz : c.holdZero = true) (hc : c.cap = none) :
    (applySet c s v ob).motor = some 0 := by
  simp [applySet, hr, hz, hc]

/-- The commanded value, if any, lies inside the limits. -/
def InLimits (c : Cfg) (s : St) : Prop := ∀ m, s.motor = some m → c.lo ≤ m ∧ m ≤ c.hi

/-- P3. A guarded set keeps the motor inside the limits, provided `hold: zero`
cannot write an out-of-limits 0: the robot uses `hold: keep`, or the
joint is ratelimited, or 0 lies inside its limits. -/
theorem applySet_inLimits (c : Cfg) (s : St) (v : Num) (ob : Bool) (hs : InLimits c s)
    (hz : c.holdZero = false ∨ c.cap.isSome = true ∨ (c.lo ≤ 0 ∧ 0 ≤ c.hi)) :
    InLimits c (applySet c s v ob) := by
  intro m hm
  cases hg : hunGuard c s v ob with
  | some x =>
    have hx := guard_accepts_only_in_limits c s v ob x hg
    simp only [applySet, hg] at hm
    cases hc : c.cap <;> simp [hc] at hm <;> subst hm <;> exact hx.2
  | none =>
    cases hz with
    | inl h =>
      have := reject_leaves_motor c s v ob hg (Or.inl h)
      rw [this] at hm; exact hs m hm
    | inr h =>
      cases h with
      | inl h =>
        have := reject_leaves_motor c s v ob hg (Or.inr h)
        rw [this] at hm; exact hs m hm
      | inr h0 =>
        simp only [applySet, hg] at hm
        split at hm
        · simp at hm; subst hm; exact h0
        · exact hs m hm

theorem round_inLimits (c : Cfg) (s : St) (inp : Option Num) (hs : InLimits c s)
    (hz : c.holdZero = false ∨ c.cap.isSome = true ∨ (c.lo ≤ 0 ∧ 0 ≤ c.hi)) :
    InLimits c (roundStep c s inp).1 := by
  have h0 : InLimits c (roundStart c s) := by
    intro m hm; exact hs m hm
  cases inp with
  | none => exact h0
  | some v => exact applySet_inLimits c _ v false h0 hz

def runTrace (c : Cfg) : St → List (Option Num) → St
  | s, [] => s
  | s, i :: is => runTrace c (roundStep c s i).1 is

/-- P3 over any number of control rounds with any inputs. -/
theorem trace_inLimits (c : Cfg) (is : List (Option Num)) (s : St) (hs : InLimits c s)
    (hz : c.holdZero = false ∨ c.cap.isSome = true ∨ (c.lo ≤ 0 ∧ 0 ≤ c.hi)) :
    InLimits c (runTrace c s is) := by
  induction is generalizing s with
  | nil => exact hs
  | cons i is ih => exact ih _ (round_inLimits c s i hs hz)

/-- The side condition in P3 is needed: `hold: zero` on an uncapped joint
whose limits exclude 0 commands 0 after a reject (limits 20..80, i.e.
0.0195..0.078 in real units). The real runtime does the same; see the
report. -/
theorem hold_zero_can_leave_limits :
    ∃ c s v, InLimits c s ∧ ¬ InLimits c (applySet c s v) := by
  refine ⟨{ lo := 20, hi := 80, cap := none, holdZero := true },
          { motor := some 50, anchor := none, travel := 0 }, .fin 500, ?_, ?_⟩
  · intro m hm
    dsimp only at hm ⊢
    cases hm
    omega
  · intro h
    have h0 := h 0 (by decide)
    dsimp only at h0
    omega

/-- Within one round of a ratelimited joint, the anchor is set and both the
distance from the anchor and the path travel stay within the cap. -/
def RoundInv (cap : Int) (s : St) : Prop :=
  ∃ a m, s.anchor = some a ∧ s.motor = some m ∧ adist m a ≤ s.travel ∧ s.travel ≤ cap

/-- P4. No ratchet: any sequence of guarded sets in one round, from a joint
that holds a value at round start, ends at most `cap` from the anchor. -/
theorem roundInv_applySet (c : Cfg) (cap : Int) (hc : c.cap = some cap) (s : St) (v : Num)
    (ob : Bool) (hs : RoundInv cap s) : RoundInv cap (applySet c s v ob) := by
  obtain ⟨a, m, ha, hm, hd, ht⟩ := hs
  cases hg : hunGuard c s v ob with
  | none =>
    have hsame : applySet c s v ob = s := by simp [applySet, hg, hc]
    rw [hsame]
    exact ⟨a, m, ha, hm, hd, ht⟩
  | some x =>
    have hx : applySet c s v ob =
        { motor := some x, anchor := some (anchorOf s), travel := s.travel + stepOf s x } := by
      simp [applySet, hg, hc]
    have hnr : rateBad c s x = false := by
      cases v with
      | nonfinite => simp [hunGuard] at hg
      | fin y =>
        simp only [hunGuard] at hg
        split at hg
        · contradiction
        · rename_i hcond
          simp only [Option.some.injEq] at hg
          subst hg
          simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at hcond
          exact hcond.1.2
    simp only [rateBad, hc, ha, hm, anchorOf, stepOf, Option.isNone_some, Bool.false_and,
      Bool.not_false, Bool.true_and, Bool.or_eq_false_iff, decide_eq_false_iff_not,
      Int.not_lt] at hnr
    obtain ⟨h1, h2⟩ := hnr
    rw [hx]
    refine ⟨a, x, by simp [anchorOf, ha], rfl, ?_, ?_⟩
    · simp only [stepOf, hm]
      unfold adist at *
      by_cases e1 : x ≤ a <;> by_cases e2 : x ≤ m <;> by_cases e3 : m ≤ a <;>
        simp only [e1, e2, e3, if_true, if_false] at hd h1 h2 ⊢ <;> omega
    · simp only [stepOf, hm]
      exact h2

theorem foldl_roundInv (c : Cfg) (cap : Int) (hc : c.cap = some cap) :
    ∀ (vs : List Num) (t : St), RoundInv cap t →
      RoundInv cap (vs.foldl (fun st v => applySet c st v) t)
  | [], _, ht => ht
  | v :: vs, t, ht => foldl_roundInv c cap hc vs _ (roundInv_applySet c cap hc t v false ht)

/-- P4 for a whole round: from round start (anchor = current value, travel
0), any list of guarded sets keeps the joint within `cap` of the anchor. -/
theorem round_no_ratchet (c : Cfg) (cap : Int) (hc : c.cap = some cap) (hcap : 0 ≤ cap)
    (s : St) (m0 : Int) (hm : s.motor = some m0) (vs : List Num) :
    RoundInv cap (vs.foldl (fun st v => applySet c st v) (roundStart c s)) := by
  apply foldl_roundInv c cap hc
  refine ⟨m0, m0, ?_, ?_, ?_, ?_⟩ <;> simp [roundStart, hc, hm, adist] <;> omega

end Hun

/-! ## Conformance against the real runtime -/

open Hun

def parseNum (t : String) : Option (Option Num) :=
  match t with
  | "none" => some none
  | "nan" | "inf" | "-inf" => some (some .nonfinite)
  | _ => (t.toInt?).map fun k => some (.fin k)

def parseOptInt (t : String) : Option (Option Int) :=
  if t == "-" then some none else (t.toInt?).map some

def showOpt (o : Option Int) : String := match o with | some k => toString k | none => "-"

def main (args : List String) : IO UInt32 := do
  let path := args.headD "vectors.txt"
  let lines ← IO.FS.lines path
  let mut cfg : Cfg := { lo := 0, hi := 0, cap := none, holdZero := false }
  let mut st : St := { motor := none, anchor := none, travel := 0 }
  let mut cases := 0
  let mut rounds := 0
  let mut bad := 0
  let mut lineNo := 0
  for line in lines do
    lineNo := lineNo + 1
    let ws := (line.splitOn " ").filter (· ≠ "")
    match ws with
    | "CASE" :: lo :: hi :: cap :: hz :: seed :: _ =>
      match lo.toInt?, hi.toInt?, parseOptInt cap, parseOptInt seed with
      | some lo, some hi, some cap, some seed =>
        cfg := { lo, hi, cap, holdZero := hz == "1" }
        st := { motor := seed, anchor := none, travel := 0 }
        cases := cases + 1
      | _, _, _, _ =>
        IO.eprintln s!"line {lineNo}: bad CASE"; return 2
    | "R" :: inp :: verdict :: motor :: _ =>
      match parseNum inp, parseOptInt motor with
      | some i, some m =>
        let (st', rej) := roundStep cfg st i
        let v := if rej then "R" else "A"
        rounds := rounds + 1
        if v != verdict || st'.motor != m then
          bad := bad + 1
          if bad ≤ 20 then
            IO.eprintln s!"line {lineNo}: model says {v} {showOpt st'.motor}, runtime says {verdict} {motor}"
        st := st'
      | _, _ =>
        bad := bad + 1
        IO.eprintln s!"line {lineNo}: cannot read runtime result '{line}'"
    | _ => pure ()
  IO.println s!"conformance: {cases} cases, {rounds} rounds, {bad} mismatches"
  return (if bad == 0 && rounds > 0 then 0 else 1)
