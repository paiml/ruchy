import Ruchy.Lists
/-!
Several turns of an outer loop at once: what stands before the inner loop
for each of them, one inner loop for all, and what stands after it.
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

/-- When two loops with one counter may be one. -/
def fusable (c a b : Reg) (x : List Op) (a' b' : Reg) (y : List Op) : Bool :=
  apart x y && allKeep (fun r => r == c || r == b || r == a' || r == b') x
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
  obtain ⟨⟨⟨⟨⟨h1, kx⟩, ky⟩, h4⟩, h5⟩, h6⟩ := h
  simp only [apart, Bool.and_eq_true, List.all_eq_true, Bool.not_eq_true'] at h1
  obtain ⟨⟨⟨d1, d2⟩, s1⟩, s2⟩ := h1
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
    have f := (local_ops c s1).fuse (local_ops c s2) (fun r hr => d1 r (writes_dsts hr))
      (fun r hr => d2 r (writes_dsts hr)) (w := t.2.2) hx hy t.2.1 t.1 e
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

/-- What the outer loop's body is made of: what stands before the inner loop,
its counter and bounds, its body, and what stands after it. -/
structure Nest where
  pre : List Op
  /-- The inner loop counts `Int`s. -/
  z : Bool
  c : Reg
  a : Reg
  b : Reg
  body : List Op
  post : List Op

def Nest.ops (s : Nest) : List Op := s.pre ++ .for_ s.z s.c s.a s.b s.body :: s.post

/-- The nest with its registers renamed, for the turn `i = base + j`. -/
structure Copy where
  /-- What stands before the inner loop, with `i` set first. -/
  pre : List Op
  z : Bool
  a : Reg
  b : Reg
  body : List Op
  post : List Op

def Nest.copy (s : Nest) (f : Reg → Reg) (i base k j : Nat) : Copy where
  pre := .const k (.nat j) :: .bin (f i) .add base k :: mapAll f s.pre
  z := s.z
  a := f s.a
  b := f s.b
  body := mapAll f s.body
  post := mapAll f s.post

def Copy.ops (c : Reg) (s : Copy) : List Op := s.pre ++ .for_ s.z c s.a s.b s.body :: s.post

/-- Two copies as one: `y` is of the later turns. -/
def Copy.join (x y : Copy) : Copy where
  pre := x.pre ++ y.pre
  z := x.z
  a := x.a
  b := x.b
  body := x.body ++ y.body
  post := x.post ++ y.post

/-- When two copies may be one. -/
def Copy.joins (c : Reg) (x y : Copy) : Bool :=
  x.z == y.z && apart [.for_ x.z c x.a x.b x.body] y.pre
    && apart x.post (y.pre ++ [.for_ y.z c y.a y.b y.body])
    && fusable c x.a x.b x.body y.a y.b y.body
    && (match src (x.pre ++ y.pre) x.a, src (x.pre ++ y.pre) y.a with
        | some s, some t => decide (s = t)
        | _, _ => false)
    && (match src (x.pre ++ y.pre) x.b, src (x.pre ++ y.pre) y.b with
        | some s, some t => decide (s = t)
        | _, _ => false)

theorem src_same {c : Ctx} {ops : List Op} {r r' : Reg}
    (h : (match src ops r, src ops r' with | some s, some t => decide (s = t) | _, _ => false) = true)
    {e e1 : Env} (he : evalOps c ops e = .next e1) : e1 r' = e1 r := by
  split at h
  · rename_i s t hs ht
    have h := of_decide_eq_true h
    subst h
    rw [src_val c ops r s hs e e1 he, src_val c ops r' s ht e e1 he]
  · cases h

theorem Copy.join_same {c : Ctx} {i : Reg} {x y : Copy} (h : x.joins i y = true) :
    Same c (x.ops i ++ y.ops i) ((x.join y).ops i) := by
  simp only [Copy.joins, Bool.and_eq_true] at h
  obtain ⟨⟨⟨⟨⟨h0, h1⟩, h2⟩, h3⟩, h4⟩, h5⟩ := h
  have h0 : y.z = x.z := (eq_of_beq h0).symm
  -- what stands after the first loop goes behind the second
  have s1 : Same c (x.ops i ++ y.ops i)
      (x.pre ++ ([.for_ x.z i x.a x.b x.body] ++ y.pre) ++ [.for_ y.z i y.a y.b y.body] ++ (x.post ++ y.post)) := by
    have := (swapOps (c := c) h2)
    have := ((Same.rfl (c := c) (ops := x.pre ++ [.for_ x.z i x.a x.b x.body])).append this).append
      (Same.rfl (c := c) (ops := y.post))
    simpa [Copy.ops, List.append_assoc] using this
  -- the first loop goes behind what stands before the second
  have s2 : Same c
      (x.pre ++ ([.for_ x.z i x.a x.b x.body] ++ y.pre) ++ [.for_ y.z i y.a y.b y.body] ++ (x.post ++ y.post))
      ((x.pre ++ y.pre) ++ [.for_ x.z i x.a x.b x.body, .for_ x.z i y.a y.b y.body] ++ (x.post ++ y.post)) := by
    rw [h0]
    have := ((Same.rfl (c := c) (ops := x.pre)).append (swapOps (c := c) h1)).append
      (Same.rfl (c := c) (ops := [.for_ x.z i y.a y.b y.body] ++ (x.post ++ y.post)))
    simpa [List.append_assoc] using this
  have s3 : Same c
      ((x.pre ++ y.pre) ++ [.for_ x.z i x.a x.b x.body, .for_ x.z i y.a y.b y.body] ++ (x.post ++ y.post))
      ((x.join y).ops i) := by
    have : Same c ((x.pre ++ y.pre) ++ [.for_ x.z i x.a x.b x.body, .for_ x.z i y.a y.b y.body])
        ((x.pre ++ y.pre) ++ [.for_ x.z i x.a x.b (x.body ++ y.body)]) := by
      intro e
      rw [evalOps_append c (x.pre ++ y.pre), evalOps_append c (x.pre ++ y.pre)]
      cases he : evalOps c (x.pre ++ y.pre) e with
      | next e1 => exact fuseOps h3 (src_same h4 he) (src_same h5 he)
      | _ => exact Res.Same.rfl _
    have := this.append (Same.rfl (c := c) (ops := x.post ++ y.post))
    simpa [Copy.ops, Copy.join, List.append_assoc] using this
  exact (s1.trans s2).trans s3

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
structure Renames (T : Regs) (c : Reg) (f : Reg → Reg) : Prop where
  inj : ∀ a b, f a = f b → a = b
  same : ∀ r, T r = true → f r = r
  counter : f c = c

theorem mapAll_append (f : Reg → Reg) (a b : List Op) : mapAll f (a ++ b) = mapAll f a ++ mapAll f b := by
  induction a with
  | nil => rfl
  | cons op a ih => simp [mapAll, ih]

/-- One turn, and its copy. -/
theorem copy_rel {c : Ctx} {T : Regs} {s : Nest} {f : Reg → Reg} (hf : Renames T s.c f)
    {i base k : Reg} (hflow : (flowAll (T.add i) s.ops).isSome = true) (hs : allStay false 0 s.ops = true)
    (hk : T k = false) (hbk : base ≠ k) {x j : Nat} (hx : x + j < natEnd)
    {e e' : Env} (h : Agree T e e') (hb : e' base = .nat x) :
    Rel (Agree T) (fun _ _ => False) (evalOps c s.ops (e.set i (.nat (x + j))))
      (evalOps c ((s.copy f i base k j).ops s.c) e') := by
  obtain ⟨S', hS'⟩ := Option.isSome_iff_exists.mp hflow
  have hrun : evalOps c ((s.copy f i base k j).ops s.c) e' =
      evalOps c (mapAll f s.ops) ((e'.set k (.nat j)).set (f i) (.nat (x + j))) := by
    have : (s.copy f i base k j).ops s.c = .const k (.nat j) :: .bin (f i) .add base k :: mapAll f s.ops := by
      simp [Nest.copy, Copy.ops, Nest.ops, mapAll_append, mapAll, Op.map, hf.counter]
    rw [this, run_const, run_bin (v := .nat (x + j))]
    rw [Env.set_ne hbk, Env.set_same, hb]
    simp only [bin, natBin, natOut, ite_eq_left hx]
  rw [hrun]
  have hsim : Sim (T.add i) f (e.set i (.nat (x + j)))
      ((e'.set k (.nat j)).set (f i) (.nat (x + j))) := by
    refine Sim.set hf.inj (fun r hr => ?_) i _
    have : r ≠ k := fun q => by rw [q, hk] at hr; cases hr
    rw [hf.same r hr, Env.set_ne this, h r hr]
  have := (flowOps (Ctx.Eqv.rfl c) hf.inj s.ops _ S' hS' _ _ hsim).no_brk (Q' := fun _ _ => False)
    (staysOps c s.ops 0 hs _)
  refine this.mono (fun a a' q r hr => ?_) fun _ _ q => q
  have := q r (flowAll_grows s.ops _ S' hS' r (T.sub_add i r hr))
  rwa [hf.same r hr] at this

/-- `u + 1` copies, from the turn `j` on. -/
def Nest.copies (s : Nest) (f : Nat → Reg → Reg) (i base k : Reg) : (j u : Nat) → Copy
  | j, 0 => s.copy (f j) i base k j
  | j, u + 1 => (s.copy (f j) i base k j).join (s.copies f i base k (j + 1) u)

/-- When they may be one: each with those after it, and `base` stays. -/
def Nest.joins (s : Nest) (f : Nat → Reg → Reg) (i base k : Reg) : (j u : Nat) → Bool
  | _, 0 => true
  | j, u + 1 =>
    (s.copy (f j) i base k j).joins s.c (s.copies f i base k (j + 1) u)
      && allKeep (· == base) ((s.copy (f j) i base k j).ops s.c)
      && s.joins f i base k (j + 1) u

theorem andThen_next (r : Res) : r.andThen .next = r := by cases r <;> rfl

theorem copies_rel {c : Ctx} {T : Regs} {s : Nest} {f : Nat → Reg → Reg} (hf : ∀ j, Renames T s.c (f j))
    {i base k : Reg} (hflow : (flowAll (T.add i) s.ops).isSome = true) (hs : allStay false 0 s.ops = true)
    (hk : T k = false) (hbk : base ≠ k) (hi : T i = false) {x : Nat} :
    ∀ (u j : Nat) (e e' : Env), s.joins f i base k j u = true → x + j + (u + 1) ≤ natEnd →
      Agree T e e' → e' base = .nat x →
      Rel (Agree T) (fun _ _ => False) (forN (evalOps c s.ops) i .nat (x + j) (u + 1) e)
        (evalOps c ((s.copies f i base k j u).ops s.c) e') := by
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
    simp only [Nest.joins, Bool.and_eq_true] at hj
    obtain ⟨⟨h1, h2⟩, h3⟩ := hj
    rw [forN_succ, hloc.turn]
    have hjoin := Copy.join_same (c := c) h1 e'
    rw [evalOps_append] at hjoin
    have hone := copy_rel (c := c) (hf j) hflow hs hk hbk (j := j) (by omega) h hb
    have hkept := keptOps c _ h2 e'
    have both : Rel (Agree T) (fun _ _ => False)
        ((evalOps c s.ops (e.set i (.nat (x + j)))).andThen (forN (evalOps c s.ops) i .nat (x + j + 1) (u + 1)))
        ((evalOps c ((s.copy (f j) i base k j).ops s.c) e').andThen
          (evalOps c ((s.copies f i base k (j + 1) u).ops s.c))) := by
      cases ha' : evalOps c ((s.copy (f j) i base k j).ops s.c) e' with
      | next a' =>
        rw [ha'] at hone hkept
        cases ha : evalOps c s.ops (e.set i (.nat (x + j))) with
        | next a =>
          rw [ha] at hone; obtain ⟨_, q, hag⟩ := hone; cases q
          exact ih (j + 1) a a' h3 (by omega) hag ((hkept base (by simp)).trans hb)
        | _ => rw [ha] at hone; first | exact False.elim hone | (obtain ⟨_, q, _⟩ := hone; cases q) | cases hone
      | _ =>
        rw [ha'] at hone
        cases ha : evalOps c s.ops (e.set i (.nat (x + j))) <;> rw [ha] at hone <;>
          first | exact hone | (obtain ⟨_, q, _⟩ := hone; cases q) | cases hone
    exact both.trans hjoin (fun _ _ _ q r => r ▸ q) (fun _ _ _ q _ => q)

end Ruchy
