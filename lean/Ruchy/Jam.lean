import Ruchy.Place
/-!
Several turns of a loop at once: their operations one turn after the other,
each turn in registers of its own, and the loops in them that run over the
same numbers and do not wait for each other as one loop.
-/
namespace Ruchy

/-- When a loop runs, and with which turns. -/
def Runs (z : Bool) (i lo hi : Reg) (b : List Op) (e : Env) (t : Nat × Nat × (Nat → Val)) : Prop :=
  turns z (e lo) (e hi) = some t ∧ i ≠ hi ∧ allKeep (fun r => r == i || r == hi) b = true

theorem Runs.eq {c : Ctx} {z : Bool} {i lo hi : Reg} {b : List Op} {e : Env} {t : Nat × Nat × (Nat → Val)}
    (r : Runs z i lo hi b e t) :
    evalOp c (.for_ z i lo hi b) e = forN (evalOps c b) i t.2.2 t.1 t.2.1 e := by
  simp only [evalOp, r.1]; exact ite_eq_left r.2

theorem for_run {c : Ctx} {i lo hi : Reg} {b : List Op} {e : Env} {l h : Nat}
    (hl : e lo = .nat l) (hh : e hi = .nat h) (h1 : l < natEnd) (h2 : h < natEnd) (h3 : i ≠ hi)
    (h4 : allKeep (fun r => r == i || r == hi) b = true) :
    evalOp c (.for_ false i lo hi b) e = forN (evalOps c b) i .nat l (h - l) e :=
  Runs.eq (t := (l, h - l, .nat)) ⟨by rw [hl, hh]; exact ite_eq_left ⟨h1, h2⟩, h3, h4⟩

/-- A loop runs, or it gives no value. -/
theorem for_cases (c : Ctx) (z : Bool) (i lo hi : Reg) (b : List Op) (e : Env) :
    (∃ t, Runs z i lo hi b e t) ∨
      evalOp c (.for_ z i lo hi b) e = .stuck ∧ ¬ ∃ t, Runs z i lo hi b e t := by
  by_cases k : ∃ t, Runs z i lo hi b e t
  · exact Or.inl k
  · refine Or.inr ⟨?_, k⟩
    simp only [evalOp]
    split
    · rename_i l n w ht
      exact ite_eq_right fun q => k ⟨_, ht, q⟩
    · rfl

theorem turns_nat {a b : Val} {t : Nat × Nat × (Nat → Val)} (h : turns false a b = some t) :
    ∃ l u, a = .nat l ∧ b = .nat u ∧ l < natEnd ∧ u < natEnd := by
  simp only [turns] at h
  split at h
  · split at h
    · rename_i k; exact ⟨_, _, rfl, rfl, k.1, k.2⟩
    · cases h
  · exact absurd ‹false = true› (by decide)
  · cases h

theorem run_const {c : Ctx} {d : Reg} {v : Val} {ops : List Op} {e : Env} :
    evalOps c (.const d v :: ops) e = evalOps c ops (e.set d v) := by rw [evalOps_cons]; rfl

theorem run_bin {c : Ctx} {d a b : Reg} {op : BinOp} {ops : List Op} {e : Env} {v : Val}
    (h : bin op (e a) (e b) = .ok v) :
    evalOps c (.bin d op a b :: ops) e = evalOps c ops (e.set d v) := by
  rw [evalOps_cons]; simp only [evalOp, h, Out.into, Res.andThen]

theorem allKeep_append (p : Regs) (a b : List Op) : allKeep p (a ++ b) = (allKeep p a && allKeep p b) := by
  induction a with
  | nil => simp [allKeep]
  | cons op a ih => simp [allKeep, ih, Bool.and_assoc]

theorem allStay_append (x : Bool) (n : Nat) (a b : List Op) :
    allStay x n (a ++ b) = (allStay x n a && allStay x n b) := by
  induction a with
  | nil => simp [allStay]
  | cons op a ih => simp [allStay, ih, Bool.and_assoc]

/-- The registers that one of two lists writes and the other names. -/
def shared (x y : List Op) : List Reg :=
  (dstsAll x).filter (nameAll · y) ++ (dstsAll y).filter (nameAll · x)

/-- When two loops with one counter may be one: what they share are vectors,
and a turn touches these at one place only, where no later turn comes. -/
def fusable (c _a b : Reg) (x : List Op) (a' b' : Reg) (y : List Op) : Bool :=
  let v := (shared x y).contains
  let start : Facts := fun r => some (.reg r)
  let s := (spotAll v start x).getD (.reg c)
  let keep (b : List Op) : Bool := allKeep (fun r => s.uses r && r != c) b
  s.grows c && placedAll v s start x && placedAll v s start y && keep x && keep y && !v c
    && allStay false 0 x && allStay false 0 y && allKeep (fun r => r == c || r == b || r == a' || r == b') x
    && allKeep (fun r => r == c || r == b || r == b') y && c != b && c != a' && c != b'

theorem andThen_congr {r : Res} {k l : Env → Res} (h : ∀ e, r = .next e → k e = l e) :
    r.andThen k = r.andThen l := by
  cases r <;> first | rfl | exact h _ rfl

theorem evalOps_one (c : Ctx) (op : Op) (e : Env) : evalOps c [op] e = evalOp c op e := by
  rw [evalOps_cons]; exact andThen_nil c _

/-- Two loops over the same numbers as one. -/
theorem fuseOps {c : Ctx} {z : Bool} {i a b a' b' : Reg} {x y : List Op}
    (h : fusable i a b x a' b' y = true) {e : Env} (ha : e a' = e a) (hb : e b' = e b) :
    (evalOps c [.for_ z i a b x, .for_ z i a' b' y] e).Same (evalOps c [.for_ z i a b (x ++ y)] e) := by
  simp only [fusable, Bool.and_eq_true, bne_iff_ne] at h
  obtain ⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨gr, px⟩, py⟩, qx⟩, qy⟩, hv⟩, s1⟩, s2⟩, kx⟩, ky⟩, h4⟩, h5⟩, h6⟩ := h
  generalize hs : (spotAll (shared x y).contains (fun r => some (.reg r)) x).getD (.reg i) = s at gr px py qx qy
  have hv : (shared x y).contains i = false := by simpa using hv
  have other : ∀ (x y : List Op) (r : Reg), writes x r = true → r ∉ (dstsAll x).filter (nameAll · y) →
      nameAll r y = false := fun x y r hw hn => by
    cases k : nameAll r y with
    | false => rfl
    | true => exact absurd (List.mem_filter.mpr ⟨writes_dsts hw, k⟩) hn
  rw [evalOps_one, evalOps_cons]
  rcases for_cases c z i a b (x ++ y) e with ⟨t, r⟩ | ⟨hs, hn⟩
  · obtain ⟨ht, hib, hk⟩ := r
    have rx : Runs z i a b x e t := by
      refine ⟨ht, hib, ?_⟩
      rw [allKeep_append, Bool.and_eq_true] at hk; exact hk.1
    rw [rx.eq, Runs.eq (t := t) ⟨ht, hib, hk⟩]
    have second : ∀ e1, forN (evalOps c x) i t.2.2 t.1 t.2.1 e = .next e1 →
        evalOps c [.for_ z i a' b' y] e1 = forN (evalOps c y) i t.2.2 t.1 t.2.1 e1 := by
      intro e1 he
      have keep := forN_kept (p := fun r => r == a' || r == b') (i := i) (w := t.2.2) (by simp [h5, h6])
        (keptOps c x (allKeep_mono kx (by intro r hr; simp at hr ⊢; rcases hr with k | k <;> simp [k])))
        t.2.1 t.1 e
      rw [he] at keep
      have r2 : Runs z i a' b' y e1 t := by
        refine ⟨?_, h6, allKeep_mono ky ?_⟩
        · rw [keep a' (by simp), ha, keep b' (by simp), hb, ht]
        · intro r hr; simp at hr ⊢; rcases hr with k | k <;> simp [k]
      rw [evalOps_one, r2.eq]
    rw [andThen_congr second]
    have hx : writes x i = false := by
      have := allKeep_mono (q := (· == i)) kx (by intro r hr; simp at hr ⊢; simp [hr])
      simp [writes, this]
    have hy : writes y i = false := by
      have := allKeep_mono (q := (· == i)) ky (by intro r hr; simp at hr ⊢; simp [hr])
      simp [writes, this]
    have f := (local_ops c s1).fuse (local_ops c s2) (V := (shared x y).contains)
      (fun r hr hn => other x y r hr fun k => by simp [shared, k] at hn)
      (fun r hr hn => other y x r hr fun k => by simp [shared, k] at hn) (w := t.2.2) hx hy hv
      (H := Fixed s s i e) (fun a v h r hr hn => by rw [Env.set_ne hn]; exact h r hr hn)
      (places_apart gr (g := e) (turns_grow ht))
      (fun _ _ _ h k => shares_ops c hv (Or.inl rfl) px (by simpa using qx) h k)
      (fun _ _ _ h k => shares_ops c hv (Or.inl rfl) py (by simpa using qy) h k) t.2.1 t.1 e fun _ _ _ => rfl
    rw [show evalOps c (x ++ y) = fun e => (evalOps c x e).andThen (evalOps c y) from
      funext fun e => evalOps_append c x y e]
    exact f
  · rw [hs]
    refine Res.Same.of_bad (Res.bad_andThen ?_ _) trivial
    rcases for_cases c z i a b x e with ⟨t, r⟩ | ⟨k, _⟩
    · obtain ⟨ht, hib, hk⟩ := r
      refine absurd ⟨t, ht, hib, ?_⟩ hn
      rw [allKeep_append, hk, Bool.true_and]
      exact allKeep_mono ky (by intro r hr; simp at hr ⊢; rcases hr with k | k <;> simp [k])
    · rw [k]; trivial

/-! ### The copies of a turn -/

/-- A list of operations around the first loop in it: what stands before the
loop, its counter and bounds, its body, and what stands after it. -/
structure Nest where
  pre : List Op
  /-- The loop counts `Int`s. -/
  z : Bool
  c : Reg
  a : Reg
  b : Reg
  body : List Op
  post : List Op

def Nest.ops (s : Nest) : List Op := s.pre ++ .for_ s.z s.c s.a s.b s.body :: s.post

/-- A list with the first loop in it taken apart. -/
def nestOf : List Op → Option Nest
  | [] => none
  | .for_ z c a b body :: post => some ⟨[], z, c, a, b, body, post⟩
  | op :: ops => (nestOf ops).map fun s => { s with pre := op :: s.pre }

theorem nestOf_ops : ∀ (ops : List Op) (s : Nest), nestOf ops = some s → s.ops = ops
  | [], s, h => by cases h
  | op :: ops, s, h => by
    cases op with
    | for_ z c a b body => simp only [nestOf, Option.some.injEq] at h; subst h; rfl
    | _ =>
      simp only [nestOf, Option.map_eq_some_iff] at h
      obtain ⟨t, ht, rfl⟩ := h
      rw [← nestOf_ops ops t ht]; rfl

/-- A list taken apart around the loop at the place `k`. -/
def nestAt : Nat → List Op → Option Nest
  | 0, .for_ z c a b body :: post => some ⟨[], z, c, a, b, body, post⟩
  | k + 1, op :: ops => (nestAt k ops).map fun s => { s with pre := op :: s.pre }
  | _, _ => none

theorem nestAt_ops : ∀ (k : Nat) (ops : List Op) (s : Nest), nestAt k ops = some s → s.ops = ops
  | 0, ops, s, h => by
    cases ops with
    | nil => cases h
    | cons op ops =>
      cases op with
      | for_ z c a b body => simp only [nestAt, Option.some.injEq] at h; subst h; rfl
      | _ => simp only [nestAt] at h; cases h
  | k + 1, [], s, h => by cases h
  | k + 1, op :: ops, s, h => by
    simp only [nestAt, Option.map_eq_some_iff] at h
    obtain ⟨t, ht, rfl⟩ := h
    rw [← nestAt_ops k ops t ht]; rfl

theorem src_same {c : Ctx} {ops : List Op} {r r' : Reg}
    (h : (match src ops r, src ops r' with | some s, some t => decide (s = t) | _, _ => false) = true)
    {e e1 : Env} (he : evalOps c ops e = .next e1) : e1 r' = e1 r := by
  split at h
  · rename_i s t hs ht
    have h := of_decide_eq_true h
    subst h
    rw [src_val c ops r s hs e e1 he, src_val c ops r' s ht e e1 he]
  · cases h

/-- The zero of the counter of a loop. -/
def zero (z : Bool) : Val := if z then .int 0 else .nat 0

theorem turns_zero {z : Bool} {a b : Val} {t : Nat × Nat × (Nat → Val)} (h : turns z a b = some t) (k : Nat) :
    (t.2.2 k).zero = zero z := by
  simp only [turns] at h
  split at h
  · split at h
    · cases h; rfl
    · cases h
  · cases h; rfl
  · cases h

/-- After a loop that nothing leaves its counter is zero. -/
theorem forN_zero {b : Env → Res} {i : Reg} {w : Nat → Val} (hb : ∀ e m a, b e ≠ .brk m a) :
    ∀ (n lo : Nat) (e e1 : Env), forN b i w lo n e = .next e1 → ∃ k, e1 i = (w k).zero
  | 0, lo, e, e1, h => by
    simp only [forN, Res.next.injEq] at h; subst h; exact ⟨lo, Env.set_same _ _ _⟩
  | n + 1, lo, e, e1, h => by
    rw [forN_succ] at h
    cases hr : b (e.set i (w lo)) with
    | next a => rw [hr] at h; exact forN_zero hb n (lo + 1) a e1 h
    | brk m a => exact absurd hr (hb _ m a)
    | _ => rw [hr] at h; cases h

theorem allKeep_or {p q : Regs} {ops : List Op} (h : allKeep p ops = true) (k : allKeep q ops = true) :
    allKeep (fun r => p r || q r) ops = true :=
  allKeep_dsts _ _ fun r hr => by rw [dstsAll_keeps p ops h r hr, dstsAll_keeps q ops k r hr]; rfl

/-- A loop may count in another register, which its body does not name. -/
theorem recount {c : Ctx} {z : Bool} {i d a b : Reg} {y : List Op} (hid : i ≠ d) (hy : nameAll i y = false)
    (hs : allStay false 0 y = true) (hd : allKeep (· == d) y = true) (hib : i ≠ b) (hdb : d ≠ b)
    (hb : allKeep (· == b) y = true) {e : Env} (he : e i = zero z) :
    (evalOps c [.for_ z d a b y] e).Same
      (evalOps c [.for_ z i a b (.move d i :: y), .const d (zero z)] e) := by
  have hL := local_ops c hs
  have hyd : writes y d = false := by simp [writes, hd]
  have hyi : writes y i = false := by
    cases h : writes y i with
    | false => rfl
    | true => rw [writes_named h] at hy; cases hy
  rw [evalOps_one, evalOps_cons]
  rcases for_cases c z d a b y e with ⟨t, r⟩ | ⟨h1, hn⟩
  · obtain ⟨ht, _, hk⟩ := r
    have r2 : Runs z i a b (.move d i :: y) e t := by
      have hyk : allKeep (fun r => r == i || r == b) y = true := allKeep_or (by simpa [writes] using hyi) hb
      refine ⟨ht, hib, ?_⟩
      simp only [allKeep, Op.keeps, hyk, Bool.and_true, Bool.not_eq_true', Bool.or_eq_false_iff, beq_eq_false_iff_ne]
      exact ⟨fun q => hid q.symm, hdb⟩
    rw [Runs.eq (t := t) ⟨ht, hdb, hk⟩, r2.eq]
    let R : Env → Env → Prop := fun x x' => (∀ r, r ≠ i → r ≠ d → x r = x' r) ∧ x d = x' i ∧ x i = zero z
    have hrel : Rel R (fun _ _ => False) (forN (evalOps c y) d t.2.2 t.1 t.2.1 (e.set d (zero z)))
        (forN (evalOps c (.move d i :: y)) i t.2.2 t.1 t.2.1 e) := by
      refine forN_rel (R := R) (Q := fun _ _ => False) (fun _ _ q => q.elim) ?_ ?_ _ _ _ _ ?_
      · intro x x' v ⟨h1, _, h3⟩
        refine ⟨fun r hr hr' => ?_, ?_, ?_⟩
        · rw [Env.set_ne hr', Env.set_ne hr, h1 r hr hr']
        · rw [Env.set_same, Env.set_same]
        · rw [Env.set_ne hid, h3]
      · intro x x' ⟨h1, h2, h3⟩
        have run : evalOps c (.move d i :: y) x' = evalOps c y (x'.set d (x' i)) := by
          rw [evalOps_cons]; rfl
        rw [run]
        have hag : ∀ r, nameAll r y = true → x r = (x'.set d (x' i)) r := by
          intro r hr
          have hri : r ≠ i := fun q => by rw [q, hy] at hr; cases hr
          by_cases hrd : r = d
          · subst hrd; rw [Env.set_same, h2]
          · rw [Env.set_ne hrd, h1 r hri hrd]
        have hdep := hL.dep x (x'.set d (x' i)) hag
        cases hf : evalOps c y x with
        | next p =>
          rw [hf] at hdep; obtain ⟨p', hp', hpp⟩ := hdep
          refine ⟨p', hp', fun r hr hr' => ?_, ?_, ?_⟩
          · cases hw : writes y r with
            | true => exact hpp r (writes_named hw)
            | false => rw [hL.keep _ _ hf r hw, hL.keep _ _ hp' r hw, Env.set_ne hr', h1 r hr hr']
          · rw [hL.keep _ _ hf d hyd, hL.keep _ _ hp' i hyi, Env.set_ne hid, h2]
          · rw [hL.keep _ _ hf i hyi, h3]
        | brk m p => exact absurd hf (hL.nobrk x m p)
        | ret v => exact absurd hf (hL.noret x v)
        | _ => rw [hf] at hdep; exact hdep
      · refine ⟨fun r _ hr' => Env.set_ne hr', ?_, ?_⟩
        · rw [Env.set_same, he]
        · rw [Env.set_ne hid, he]
    rw [forN_start] at hrel
    cases hl : forN (evalOps c y) d t.2.2 t.1 t.2.1 e with
    | next p =>
      rw [hl] at hrel; obtain ⟨p', hp', h1, h2, h3⟩ := hrel
      rw [hp']
      refine ⟨_, rfl, ?_⟩
      obtain ⟨k, hk⟩ := forN_zero hL.nobrk _ _ _ _ hl
      rw [turns_zero ht] at hk
      funext r
      by_cases hrd : r = d
      · subst hrd; rw [hk, Env.set_same]
      · rw [Env.set_ne hrd]
        by_cases hri : r = i
        · subst hri; rw [h3, ← h2, hk]
        · exact h1 r hri hrd
    | brk m p => rw [hl] at hrel; obtain ⟨_, _, q⟩ := hrel; exact q.elim
    | ret v => exact absurd hl ((hL.loop hyd (w := t.2.2) t.1 t.2.1).noret e v)
    | _ => rw [hl] at hrel; exact Res.Same.of_bad trivial (Res.bad_andThen hrel _)
  · rw [h1]
    refine Res.Same.of_bad trivial (Res.bad_andThen ?_ _)
    rcases for_cases c z i a b (.move d i :: y) e with ⟨t, ht, _, hk⟩ | ⟨k, _⟩
    · refine absurd ⟨t, ht, hdb, allKeep_or hd hb⟩ hn
    · rw [k]; trivial

def Nest.loop (s : Nest) : Op := .for_ s.z s.c s.a s.b s.body

/-- The first loops of two pieces next to each other, as far as that goes:
what stands before the second goes before the first, or behind it with what
follows it. Nothing stands before the second then. -/
def Nest.near (x y : Nest) : Nest :=
  let r := settle (x.loop :: x.post) y.pre
  { x with pre := x.pre ++ r.1, post := x.post ++ r.2 }

theorem Nest.near_same {c : Ctx} (x y : Nest) :
    Same c (x.ops ++ y.ops) ((x.near y).pre ++ ((x.near y).loop :: ((x.near y).post ++ y.loop :: y.post))) := by
  have s := settle_same (c := c) y.pre (x.loop :: x.post)
  have := ((Same.rfl (c := c) (ops := x.pre)).append s).append (Same.rfl (c := c) (ops := y.loop :: y.post))
  simpa only [Nest.near, Nest.ops, Nest.loop, List.append_assoc, List.cons_append] using this

/-- When two loops may be one, the second with nothing before it, if they run
over the same numbers: the second may go before what follows the first, and
their turns do not wait for each other. -/
def Nest.joins (x y : Nest) : Bool :=
  x.z == y.z && apart x.post [y.loop]
    && fusable x.c x.a x.b x.body y.a y.b (.move y.c x.c :: y.body)
    && x.c != y.c && y.c != y.b && !nameAll x.c y.body && allKeep (· == y.c) y.body

/-- The two run over the same numbers, by how these were made. -/
def Nest.level (x y : Nest) : Bool :=
  (match src x.pre x.a, src x.pre y.a with
    | some s, some t => decide (s = t)
    | _, _ => false)
    && (match src x.pre x.b, src x.pre y.b with
        | some s, some t => decide (s = t)
        | _, _ => false)

/-- The second loop goes before what follows the first. -/
theorem Nest.swap {c : Ctx} {x y : Nest} (h : x.joins y = true) :
    Same c (x.loop :: (x.post ++ y.loop :: y.post)) ([x.loop, y.loop] ++ (x.post ++ y.post)) := by
  simp only [Nest.joins, Bool.and_eq_true] at h
  have := ((Same.rfl (c := c) (ops := [x.loop])).append (swapOps (c := c) h.1.1.1.1.1.2)).append
    (Same.rfl (c := c) (ops := y.post))
  simpa [List.append_assoc] using this

theorem Nest.join_at {c : Ctx} {x y : Nest} (h : x.joins y = true) {e : Env} (ha : e y.a = e x.a) (hb : e y.b = e x.b) :
    (evalOps c (x.loop :: (x.post ++ y.loop :: y.post)) e).Same
      (evalOps c (.for_ x.z x.c x.a x.b (x.body ++ .move y.c x.c :: y.body)
        :: .const y.c (zero x.z) :: (x.post ++ y.post)) e) := by
  refine ((Nest.swap (c := c) h) e).trans ?_
  simp only [Nest.joins, Bool.and_eq_true, bne_iff_ne, Bool.not_eq_true'] at h
  obtain ⟨⟨⟨⟨⟨⟨h0, _⟩, h3⟩, hc⟩, hd⟩, hn⟩, hk⟩ := h
  have h0 : y.z = x.z := (eq_of_beq h0).symm
  have hf := h3
  simp only [fusable, Bool.and_eq_true, bne_iff_ne] at hf
  obtain ⟨⟨⟨⟨⟨⟨⟨_, sx⟩, sy⟩, _⟩, ky⟩, _⟩, _⟩, hcb⟩ := hf
  have sy : allStay false 0 y.body = true := by simpa [allStay, Op.stays] using sy
  have ky : allKeep (· == y.b) y.body = true := by
    simp only [allKeep, Bool.and_eq_true] at ky
    exact allKeep_mono ky.2 (by intro r hr; simp at hr ⊢; simp [hr])
  have two : (evalOps c [x.loop, y.loop] e).Same
      (evalOps c [.for_ x.z x.c x.a x.b (x.body ++ .move y.c x.c :: y.body), .const y.c (zero x.z)] e) := by
    -- the second loop counts as the first does, and the two are one
    have f := (fuseOps (c := c) (z := x.z) h3 ha hb).andThen
      (k := evalOps c [.const y.c (zero x.z)]) (l := evalOps c [.const y.c (zero x.z)]) fun _ => Res.Same.rfl _
    rw [← evalOps_append, ← evalOps_append] at f
    refine Res.Same.trans ?_ f
    show (evalOps c [.for_ x.z x.c x.a x.b x.body, .for_ y.z y.c y.a y.b y.body] e).Same
      (evalOps c [.for_ x.z x.c x.a x.b x.body, .for_ x.z x.c y.a y.b (.move y.c x.c :: y.body),
        .const y.c (zero x.z)] e)
    rw [h0, evalOps_cons, evalOps_cons c (.for_ x.z x.c x.a x.b x.body)]
    rcases for_cases c x.z x.c x.a x.b x.body e with ⟨t, r⟩ | ⟨q, _⟩
    · rw [r.eq]
      cases hl : forN (evalOps c x.body) x.c t.2.2 t.1 t.2.1 e with
      | next e2 =>
        obtain ⟨k, hz⟩ := forN_zero (local_ops c sx).nobrk _ _ _ _ hl
        exact recount hc hn sy hk hcb hd ky (hz.trans (turns_zero r.1 k))
      | _ => exact Res.Same.rfl _
    · rw [q]; exact Res.Same.rfl _
  have := two.andThen (k := evalOps c (x.post ++ y.post)) (l := evalOps c (x.post ++ y.post)) fun _ => Res.Same.rfl _
  rw [← evalOps_append, ← evalOps_append] at this
  exact this

/-- A loop whose turns do the same is the same. -/
theorem Same.loop {c : Ctx} {z : Bool} {i a b : Reg} {x y : List Op} (h : Same c x y)
    (hx : allKeep (fun r => r == i || r == b) x = true) (hy : allKeep (fun r => r == i || r == b) y = true) :
    Same c [.for_ z i a b x] [.for_ z i a b y] := by
  intro e
  rw [evalOps_one, evalOps_one]
  simp only [evalOp, hx, hy, and_true]
  split
  · split
    · exact forN_rel (R := Eq) (Q := Eq) (fun _ _ q => q) (fun _ _ _ q => by rw [q])
        (fun e _ q => q ▸ h e) _ _ _ _ (Eq.refl _)
    · trivial
  · trivial

/-- The two as one: `j` does the same to the loops in them, and to those that
follow them. -/
def Nest.both (j : List Op → List Op → List Op) (s t : Nest) : List Op :=
  let more := .move t.c s.c :: t.body
  let body := j s.body more
  let body := if allKeep (fun r => r == s.c || r == s.b) body then body else s.body ++ more
  .for_ s.z s.c s.a s.b body :: .const t.c (zero s.z) :: j s.post t.post

theorem Nest.both_at {c : Ctx} {j : List Op → List Op → List Op} (hj : ∀ x y, Same c (x ++ y) (j x y))
    {s t : Nest} (h : s.joins t = true) {e : Env} (ha : e t.a = e s.a) (hb : e t.b = e s.b) :
    (evalOps c (s.loop :: (s.post ++ t.loop :: t.post)) e).Same (evalOps c (s.both j t) e) := by
  refine (Nest.join_at h ha hb).trans ?_
  have hk : allKeep (fun r => r == s.c || r == s.b) (s.body ++ .move t.c s.c :: t.body) = true := by
    simp only [Nest.joins, fusable, Bool.and_eq_true] at h
    obtain ⟨⟨⟨⟨⟨_, h3⟩, _⟩, _⟩, _⟩, _⟩ := h
    obtain ⟨⟨⟨⟨⟨_, kx⟩, ky⟩, _⟩, _⟩, _⟩ := h3
    rw [allKeep_append, Bool.and_eq_true]
    exact ⟨allKeep_mono kx (by intro r hr; simp at hr ⊢; rcases hr with k | k <;> simp [k]),
      allKeep_mono ky (by intro r hr; simp at hr ⊢; rcases hr with k | k <;> simp [k])⟩
  have one : Same c [.for_ s.z s.c s.a s.b (s.body ++ .move t.c s.c :: t.body)] [.for_ s.z s.c s.a s.b
      (if allKeep (fun r => r == s.c || r == s.b) (j s.body (.move t.c s.c :: t.body)) then
        j s.body (.move t.c s.c :: t.body) else s.body ++ .move t.c s.c :: t.body)] := by
    split
    · rename_i k; exact Same.loop (hj _ _) hk k
    · exact Same.rfl
  have := one.append ((Same.rfl (c := c) (ops := [.const t.c (zero s.z)])).append (hj s.post t.post))
  exact this e

/-- The loops of `s` and `t` as one, if they may be and the operations tell
that they run over the same numbers. -/
def glue (j : List Op → List Op → List Op) (s t : Nest) : Option (List Op) :=
  let s := s.near t
  if s.joins t && s.level t then some (s.pre ++ s.both j t) else none

/-- `x` and then `y`, with the loops of the two that may be one as one: the
first with the first, what is in them in the same way, and then the next. -/
def join : Nat → List Op → List Op → List Op
  | 0, x, y => x ++ y
  | n + 1, x, y =>
    match nestOf x, nestOf y with
    | some s, some t => (glue (join n) s t).getD (x ++ y)
    | _, _ => x ++ y

theorem glue_same {c : Ctx} {j : List Op → List Op → List Op} (hj : ∀ x y, Same c (x ++ y) (j x y))
    {s0 t : Nest} {new : List Op} (hn : glue j s0 t = some new) : Same c (s0.ops ++ t.ops) new := by
  refine (Nest.near_same s0 t).trans ?_
  simp only [glue] at hn
  revert hn
  generalize s0.near t = s
  intro hn
  split at hn
  · rename_i h
    simp only [Option.some.injEq] at hn; subst hn
    simp only [Nest.level, Bool.and_eq_true] at h
    obtain ⟨h, h4, h5⟩ := h
    intro e
    rw [evalOps_append, evalOps_append]
    cases he : evalOps c s.pre e with
    | next e1 => exact Nest.both_at hj h (src_same h4 he) (src_same h5 he)
    | _ => exact Res.Same.rfl _
  · cases hn

theorem join_same {c : Ctx} : ∀ (n : Nat) (x y : List Op), Same c (x ++ y) (join n x y)
  | 0, _, _ => Same.rfl
  | n + 1, x, y => by
    simp only [join]
    split
    · rename_i s t hs ht
      cases hg : glue (join n) s t with
      | none => exact Same.rfl
      | some new =>
        have := glue_same (join_same (c := c) n) hg
        rwa [nestOf_ops x s hs, nestOf_ops y t ht] at this
    · exact Same.rfl

/-- The registers of `T` agree. -/
def Agree (T : Regs) (e e' : Env) : Prop := ∀ r, T r = true → e r = e' r

theorem Agree.set_left {T : Regs} {e e' : Env} (h : Agree T e e') {d : Reg} (hd : T d = false) (v : Val) :
    Agree T (e.set d v) e' := fun r hr => by
  have : r ≠ d := fun k => by rw [k, hd] at hr; cases hr
  rw [Env.set_ne this, h r hr]

theorem Agree.set_right {T : Regs} {e e' : Env} (h : Agree T e e') {d : Reg} (hd : T d = false) (v : Val) :
    Agree T e (e'.set d v) := fun r hr => by
  have : r ≠ d := fun k => by rw [k, hd] at hr; cases hr
  rw [Env.set_ne this, h r hr]

/-- What a renaming must be for the registers of `T` to stay as they are. -/
structure Renames (T : Regs) (f : Reg → Reg) : Prop where
  inj : ∀ a b, f a = f b → a = b
  same : ∀ r, T r = true → f r = r

/-- The turn `j` after `base`, in registers of its own. -/
def turnOps (f : Reg → Reg) (i base k j : Nat) (b : List Op) : List Op :=
  .const k (.nat j) :: .bin (f i) .add base k :: mapAll f b

/-- One turn, and its copy. -/
theorem copy_rel {c : Ctx} {T : Regs} {b : List Op} {f : Reg → Reg} (hf : Renames T f)
    {i base k : Reg} (hflow : (flowAll (T.add i) b).isSome = true) (hs : allStay false 0 b = true)
    (hk : T k = false) (hbk : base ≠ k) {x j : Nat} (hx : x + j < natEnd)
    {e e' : Env} (h : Agree T e e') (hb : e' base = .nat x) :
    Rel (Agree T) (fun _ _ => False) (evalOps c b (e.set i (.nat (x + j))))
      (evalOps c (turnOps f i base k j b) e') := by
  obtain ⟨S', hS'⟩ := Option.isSome_iff_exists.mp hflow
  have hrun : evalOps c (turnOps f i base k j b) e' =
      evalOps c (mapAll f b) ((e'.set k (.nat j)).set (f i) (.nat (x + j))) := by
    rw [turnOps, run_const, run_bin (v := .nat (x + j))]
    rw [Env.set_ne hbk, Env.set_same, hb]
    simp only [bin, natBin, natOut, ite_eq_left hx]
  rw [hrun]
  have hsim : Sim (T.add i) f (e.set i (.nat (x + j)))
      ((e'.set k (.nat j)).set (f i) (.nat (x + j))) := by
    refine Sim.set (fun r => hf.inj r i) (fun r hr => ?_) _
    have : r ≠ k := fun q => by rw [q, hk] at hr; cases hr
    rw [hf.same r hr, Env.set_ne this, h r hr]
  have := (flowOps (Ctx.Eqv.rfl c) hf.inj b _ S' hS' _ _ hsim).no_brk (Q' := fun _ _ => False)
    (staysOps c b 0 hs _)
  refine this.mono (fun a a' q r hr => ?_) fun _ _ q => q
  have := q r (flowAll_grows b _ S' hS' r (T.sub_add i r hr))
  rwa [hf.same r hr] at this

/-- `u + 1` turns from the turn `j` on, with their loops as one where they
may be, `d` loops deep. -/
def turnsOps (d : Nat) (f : Nat → Reg → Reg) (i base k : Reg) (b : List Op) : (j u : Nat) → List Op
  | j, 0 => turnOps (f j) i base k j b
  | j, u + 1 => join d (turnOps (f j) i base k j b) (turnsOps d f i base k b (j + 1) u)

/-- No turn writes `base`. -/
def baseStays (f : Nat → Reg → Reg) (i base k : Reg) (b : List Op) : (j u : Nat) → Bool
  | _, 0 => true
  | j, u + 1 => allKeep (· == base) (turnOps (f j) i base k j b) && baseStays f i base k b (j + 1) u

theorem andThen_next (r : Res) : r.andThen .next = r := by cases r <;> rfl

theorem copies_rel {c : Ctx} {T : Regs} {b : List Op} {f : Nat → Reg → Reg} (hf : ∀ j, Renames T (f j))
    {i base k : Reg} (hflow : (flowAll (T.add i) b).isSome = true) (hs : allStay false 0 b = true)
    (hk : T k = false) (hbk : base ≠ k) (hi : T i = false) {d x : Nat} :
    ∀ (u j : Nat) (e e' : Env), baseStays f i base k b j u = true → x + j + (u + 1) ≤ natEnd →
      Agree T e e' → e' base = .nat x →
      Rel (Agree T) (fun _ _ => False) (forN (evalOps c b) i .nat (x + j) (u + 1) e)
        (evalOps c (turnsOps d f i base k b j u) e') := by
  have hloc := local_ops c hs
  intro u
  induction u with
  | zero =>
    intro j e e' _ hx h hb
    rw [forN_succ, hloc.turn, ← andThen_next (evalOps c _ e')]
    exact (copy_rel (hf j) hflow hs hk hbk (by omega) h hb).andThen fun a a' q =>
      ⟨a', rfl, q.set_left hi _⟩
  | succ u ih =>
    intro j e e' hj hx h hb
    simp only [baseStays, Bool.and_eq_true] at hj
    obtain ⟨h2, h3⟩ := hj
    rw [forN_succ, hloc.turn]
    have hjoin := join_same (c := c) d (turnOps (f j) i base k j b) (turnsOps d f i base k b (j + 1) u) e'
    rw [evalOps_append] at hjoin
    have hone := copy_rel (c := c) (hf j) hflow hs hk hbk (j := j) (by omega) h hb
    have hkept := keptOps c _ h2 e'
    have both : Rel (Agree T) (fun _ _ => False)
        ((evalOps c b (e.set i (.nat (x + j)))).andThen (forN (evalOps c b) i .nat (x + j + 1) (u + 1)))
        ((evalOps c (turnOps (f j) i base k j b) e').andThen
          (evalOps c (turnsOps d f i base k b (j + 1) u))) := by
      cases ha' : evalOps c (turnOps (f j) i base k j b) e' with
      | next a' =>
        rw [ha'] at hone hkept
        cases ha : evalOps c b (e.set i (.nat (x + j))) with
        | next a =>
          rw [ha] at hone; obtain ⟨_, q, hag⟩ := hone; cases q
          exact ih (j + 1) a a' h3 (by omega) hag ((hkept base (by simp)).trans hb)
        | _ => rw [ha] at hone; first | exact False.elim hone | (obtain ⟨_, q, _⟩ := hone; cases q) | cases hone
      | _ =>
        rw [ha'] at hone
        cases ha : evalOps c b (e.set i (.nat (x + j))) <;> rw [ha] at hone <;>
          first | exact hone | (obtain ⟨_, q, _⟩ := hone; cases q) | cases hone
    exact both.trans hjoin (fun _ _ _ q r => r ▸ q) (fun _ _ _ q _ => q)

end Ruchy
