import Ruchy.Inline
/-!
Two loops as one where only the run tells whether they run over the same
numbers: the program asks, and does the one or the two.
-/
namespace Ruchy

/-- What `==` says of the bound of a loop that runs and another value. -/
theorem eq_bound {z : Bool} {a b : Val} {t : Nat × Nat × (Nat → Val)} (h : turns z a b = some t) (v : Val) :
    ((∃ q : Bool, bin .eq a v = .ok (.bool q) ∧ (q = true → v = a)) ∨
      (bin .eq a v = .stuck ∧ ∀ w, turns z v w = none)) ∧
    ((∃ q : Bool, bin .eq b v = .ok (.bool q) ∧ (q = true → v = b)) ∨
      (bin .eq b v = .stuck ∧ ∀ w, turns z w v = none)) := by
  cases z <;> cases a <;> simp only [turns] at h <;> try (cases h; done)
  all_goals cases b <;> simp only at h <;> try (cases h; done)
  all_goals
    cases v <;> first
      | exact ⟨Or.inl ⟨_, rfl, fun q => by simpa using (of_decide_eq_true q).symm⟩,
          Or.inl ⟨_, rfl, fun q => by simpa using (of_decide_eq_true q).symm⟩⟩
      | exact ⟨Or.inr ⟨rfl, fun w => by cases w <;> rfl⟩, Or.inr ⟨rfl, fun w => by cases w <;> rfl⟩⟩

/-- The question whether the loops at the start of two lists run over the same
numbers, and then `one` if they do and `two` if not. -/
def asked (n a b a' b' : Nat) (one two : List Op) : List Op :=
  [.bin n .eq a a', .bin (n + 1) .eq b b', .ite n [.ite (n + 1) one two] two]

theorem asked_ok {c : Ctx} {n a b a' b' : Nat} {one two : List Op} {e : Env} {q1 q2 : Bool}
    (h1 : bin .eq (e a) (e a') = .ok (.bool q1)) (hb : b ≠ n) (hb' : b' ≠ n)
    (h2 : bin .eq (e b) (e b') = .ok (.bool q2)) :
    evalOps c (asked n a b a' b' one two) e =
      evalOps c (if q1 && q2 then one else two) ((e.set n (.bool q1)).set (n + 1) (.bool q2)) := by
  have h2 : bin .eq ((e.set n (.bool q1)) b) ((e.set n (.bool q1)) b') = .ok (.bool q2) := by
    rw [Env.set_ne hb, Env.set_ne hb', h2]
  rw [asked, run_bin h1, run_bin h2, evalOps_one]
  have g1 : ((e.set n (.bool q1)).set (n + 1) (.bool q2)) n = .bool q1 := by
    rw [Env.set_ne (Nat.ne_of_lt (Nat.lt_succ_self n)), Env.set_same]
  have g2 : ((e.set n (.bool q1)).set (n + 1) (.bool q2)) (n + 1) = .bool q2 := Env.set_same _ _ _
  cases q1 <;> simp only [evalOp, g1]
  · rfl
  · rw [evalOps_one]; cases q2 <;> simp only [evalOp, g2] <;> rfl

/-- Where neither list gives a value, neither does the question. -/
theorem asked_bad {c : Ctx} {n a b a' b' : Nat} {one two : List Op} {e : Env}
    (h1 : ∀ v w, (evalOps c one ((e.set n v).set (n + 1) w)).bad)
    (h2 : ∀ v w, (evalOps c two ((e.set n v).set (n + 1) w)).bad) :
    (evalOps c (asked n a b a' b' one two) e).bad := by
  rw [asked, evalOps_cons]
  simp only [evalOp]
  cases bin .eq (e a) (e a') with
  | ok v =>
    show (evalOps c (.bin (n + 1) .eq b b' :: _) (e.set n v)).bad
    rw [evalOps_cons]
    simp only [evalOp]
    cases bin .eq ((e.set n v) b) ((e.set n v) b') with
    | ok w =>
      show (evalOps c [.ite n [.ite (n + 1) one two] two] ((e.set n v).set (n + 1) w)).bad
      rw [evalOps_one]
      simp only [evalOp]
      split
      · rw [evalOps_one]; simp only [evalOp]
        split
        · exact h1 v w
        · exact h2 v w
        · trivial
      · exact h2 v w
      · trivial
    | _ => trivial
  | _ => trivial

/-- As `glue`, where only the run tells whether the two run over the same
numbers: the registers `n` and `n + 1` say it. -/
def guard (n : Nat) (j : List Op → List Op → List Op) (s t : Nest) : Option (List Op) :=
  let s := s.near t
  let two := s.loop :: (s.post ++ t.loop :: t.post)
  let one := s.both j t
  if s.joins t && allInside (firsts n) s.pre && allInside (firsts n) two && allInside (firsts n) one then
    some (s.pre ++ asked n s.a s.b t.a t.b one two)
  else none

theorem allInside_append (T : Regs) (a b : List Op) : allInside T (a ++ b) = (allInside T a && allInside T b) := by
  induction a with
  | nil => simp [allInside]
  | cons op a ih => simp [allInside, ih, Bool.and_assoc]

theorem Agree.set_two {n : Nat} {e e' : Env} (h : Agree (firsts n) e e') (v w : Val) :
    Agree (firsts n) e ((e'.set n v).set (n + 1) w) := by
  have f : ∀ k, firsts n (n + k) = false := fun k => by
    simp only [firsts, decide_eq_false_iff_not]; exact Nat.not_lt.mpr (Nat.le_add_right n k)
  exact (h.set_right (f 0) v).set_right (f 1) w

theorem agreed {c : Ctx} {T : Regs} {ops : List Op} (h : allInside T ops = true) {e e' : Env} (he : Agree T e e') :
    Rel (Agree T) (Agree T) (evalOps c ops e) (evalOps c ops e') :=
  sameOps (Ctx.Eqv.rfl c) ops T (fun r => allInside_names T r ops h) he

theorem guard_stands {c : Ctx} {n : Nat} {j : List Op → List Op → List Op} (hj : ∀ x y, Same c (x ++ y) (j x y))
    {s0 t : Nest} {new : List Op} (hn : guard n j s0 t = some new) :
    Stands c (firsts n) (s0.ops ++ t.ops) new := by
  have near := Nest.near_same (c := c) s0 t
  simp only [guard] at hn
  revert hn near
  generalize s0.near t = s
  intro hn near
  split at hn
  case isFalse => cases hn
  rename_i h
  simp only [Option.some.injEq] at hn; subst hn
  simp only [Bool.and_eq_true] at h
  obtain ⟨⟨⟨h, ip⟩, i2⟩, i1⟩ := h
  -- the two lists where the loops begin
  have here : ∀ e e', Agree (firsts n) e e' →
      Rel (Agree (firsts n)) (Agree (firsts n)) (evalOps c (s.loop :: (s.post ++ t.loop :: t.post)) e)
        (evalOps c (asked n s.a s.b t.a t.b (s.both j t) (s.loop :: (s.post ++ t.loop :: t.post))) e') := by
    intro e e' he
    have hin := i2
    simp only [allInside, Nest.loop, Op.inside, Bool.and_eq_true, allInside_append] at hin
    obtain ⟨⟨⟨⟨_, ia⟩, ib⟩, _⟩, _, ⟨⟨⟨_, ia'⟩, ib'⟩, _⟩, _⟩ := hin
    have ne : ∀ r, firsts n r = true → r ≠ n := fun r hr q => by
      subst q; simp [firsts] at hr
    have bad_of : ∀ {ops : List Op}, allInside (firsts n) ops = true → (evalOps c ops e).bad →
        ∀ v w, (evalOps c ops ((e'.set n v).set (n + 1) w)).bad := by
      intro ops hi hb v w
      have r := agreed (c := c) hi (he.set_two v w)
      cases hq : evalOps c ops e <;> rw [hq] at r hb <;> first | exact False.elim hb | exact r
    have hj' := h
    simp only [Nest.joins, fusable, apart, Bool.and_eq_true, bne_iff_ne] at hj'
    obtain ⟨⟨⟨⟨⟨⟨h0, _⟩, ⟨⟨⟨⟨⟨⟨_, sx⟩, _⟩, kx⟩, _⟩, ncb⟩, nca⟩, ncb'⟩, _⟩, _⟩, _⟩, _⟩ := hj'
    have h0 : t.z = s.z := (eq_of_beq h0).symm
    -- a second loop that does not run gives no value
    have stop : (∀ x y, turns s.z x y = none → True) → turns s.z (e t.a) (e t.b) = none →
        (evalOps c (s.loop :: (s.post ++ t.loop :: t.post)) e).bad := by
      intro _ hz
      have sw := (Nest.swap (c := c) h) e
      have kept := keptOps c [s.loop] (p := fun r => r == t.a || r == t.b) (by
        simp only [allKeep, Nest.loop, Op.keeps, Bool.and_eq_true, Bool.not_eq_true', and_true]
        refine ⟨by simp [nca, ncb'], allKeep_mono kx (by intro r hr; simp at hr ⊢; rcases hr with k | k <;> simp [k])⟩) e
      have st := staysOps c [s.loop] (x := false) 0 (by
        simp only [allStay, Op.stays, Nest.loop, Bool.and_true]; exact allStay_succ _ _ sx) e
      have : (evalOps c ([s.loop, t.loop] ++ (s.post ++ t.post)) e).bad := by
        rw [show [s.loop, t.loop] ++ (s.post ++ t.post) = [s.loop] ++ (t.loop :: (s.post ++ t.post)) from rfl,
          evalOps_append]
        cases hq : evalOps c [s.loop] e with
        | next e1 =>
          rw [hq] at kept
          show (evalOps c (t.loop :: (s.post ++ t.post)) e1).bad
          rw [evalOps_cons]
          have : evalOp c t.loop e1 = .stuck := by
            simp only [Nest.loop, evalOp, h0]
            rw [kept t.a (by simp), kept t.b (by simp), hz]
          rw [this]; trivial
        | brk m a => rw [hq] at st; simp [Res.Stays] at st
        | ret v => rw [hq] at st; cases st
        | _ => trivial
      cases hq : evalOps c (s.loop :: (s.post ++ t.loop :: t.post)) e <;> rw [hq] at sw <;>
        first
          | trivial
          | (obtain ⟨_, k, _⟩ := sw; rw [k] at this; exact this)
          | (rw [show evalOps c ([s.loop, t.loop] ++ (s.post ++ t.post)) e = _ from sw] at this; exact this)
    have ea := he s.a ia
    have eb := he s.b ib
    have ea' := he t.a ia'
    have eb' := he t.b ib'
    rcases for_cases c s.z s.c s.a s.b s.body e with ⟨u, r⟩ | ⟨hs, hr⟩
    · obtain ⟨w1, w2⟩ := eq_bound r.1 (e t.a)
      obtain ⟨_, w3⟩ := eq_bound r.1 (e t.b)
      rcases w1 with ⟨q1, h1, k1⟩ | ⟨h1, k1⟩
      · rcases w3 with ⟨q2, h2, k2⟩ | ⟨h2, k2⟩
        · rw [asked_ok (c := c) (q1 := q1) (q2 := q2) (by rw [← ea, ← ea', h1]) (ne _ ib) (ne _ ib')
            (by rw [← eb, ← eb', h2])]
          by_cases q : (q1 && q2) = true
          · rw [ite_eq_left q]
            simp only [Bool.and_eq_true] at q
            have o := Nest.both_at (c := c) hj h (k1 q.1) (k2 q.2)
            exact Rel.trans o (agreed (c := c) i1 (he.set_two _ _)) (fun _ _ _ x y => x ▸ y) (fun _ _ _ x y => x ▸ y)
          · rw [ite_eq_right q]; exact agreed (c := c) i2 (he.set_two _ _)
        · have b := stop (fun _ _ _ => trivial) (k2 _)
          refine Rel.of_bad b ?_
          rw [asked, run_bin (v := .bool q1) (by rw [← ea, ← ea', h1]), evalOps_cons]
          simp only [evalOp]
          rw [Env.set_ne (ne _ ib), Env.set_ne (ne _ ib'), ← eb, ← eb', h2]; trivial
      · have b := stop (fun _ _ _ => trivial) (k1 _)
        refine Rel.of_bad b ?_
        rw [asked, evalOps_cons]
        simp only [evalOp]
        rw [← ea, ← ea', h1]; trivial
    · -- the first loop does not run, in either list
      have hz : turns s.z (e s.a) (e s.b) = none := by
        cases hq : turns s.z (e s.a) (e s.b) with
        | none => rfl
        | some u =>
          exact absurd ⟨u, hq, ncb, allKeep_mono kx (by intro r hr; simp at hr ⊢; rcases hr with k | k <;> simp [k])⟩ hr
      have b2 : (evalOps c (s.loop :: (s.post ++ t.loop :: t.post)) e).bad := by
        rw [evalOps_cons, Nest.loop, hs]; trivial
      have b1 : (evalOps c (s.both j t) e).bad := by
        rw [Nest.both, evalOps_cons]; simp only [evalOp, hz]; trivial
      exact Rel.of_bad b2 (asked_bad (bad_of i1 b1) (bad_of i2 b2))
  intro e e' he
  refine Rel.trans (near e) (R := Eq) (Q := Eq) (S := Agree (firsts n)) (P := Agree (firsts n)) ?_
    (fun _ _ _ x y => x ▸ y) (fun _ _ _ x y => x ▸ y)
  rw [evalOps_append, evalOps_append]
  exact (agreed (c := c) ip he).andThen here

end Ruchy
