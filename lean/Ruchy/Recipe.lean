import Ruchy.Guard
import Ruchy.Same
/-!
The rewrites a recipe may name, each with its proof, and the theorem of a
recipe: what it makes of a program gives what the program gives.
-/
namespace Ruchy

/-- The registers in `dead` called `at_` and what follows, and those the
other way round. All others stay. -/
def fresh (at_ : Nat) (dead : List Reg) (r : Reg) : Reg :=
  if dead.contains r then at_ + dead.idxOf r
  else if at_ ≤ r then
    match dead[r - at_]? with
    | some d => d
    | none => r
  else r

theorem fresh_dead {at_ : Nat} {dead : List Reg} {r : Reg} (h : r ∈ dead) :
    fresh at_ dead r = at_ + dead.idxOf r := by
  rw [fresh, ite_eq_left (by simpa using h)]

theorem fresh_same {at_ : Nat} {dead : List Reg} {r : Reg} (h : ¬ r ∈ dead) (k : r < at_) :
    fresh at_ dead r = r := by
  rw [fresh, ite_eq_right (by simpa using h), ite_eq_right (Nat.not_le.mpr k)]

theorem fresh_inj {n at_ : Nat} {dead : List Reg} (h : n ≤ at_)
    (hd : ∀ r, r ∈ dead → r < n) (hn : dead.Nodup) (a b : Reg)
    (hab : fresh at_ dead a = fresh at_ dead b) : a = b := by
  have key : ∀ r, fresh at_ dead (fresh at_ dead r) = r := by
    intro r
    by_cases h1 : r ∈ dead
    · rw [fresh_dead h1]
      have h2 : ¬ at_ + dead.idxOf r ∈ dead := fun q =>
        absurd (hd _ q) (Nat.not_lt.mpr (Nat.le_trans h (Nat.le_add_right _ _)))
      rw [fresh, ite_eq_right (by simpa using h2), ite_eq_left (Nat.le_add_right _ _), Nat.add_sub_cancel_left]
      have h3 : dead.idxOf r < dead.length := List.idxOf_lt_length_iff.mpr h1
      rw [List.getElem?_eq_getElem h3, List.getElem_idxOf h3]
    · by_cases h4 : at_ ≤ r
      · have h3 : fresh at_ dead r = match dead[r - at_]? with
            | some d => d
            | none => r := by rw [fresh, ite_eq_right (by simpa using h1), ite_eq_left h4]
        cases h5 : dead[r - at_]? with
        | none => rw [h5] at h3; rw [h3, h3]
        | some d =>
          rw [h5] at h3
          obtain ⟨hlt, hd'⟩ := List.getElem?_eq_some_iff.mp h5
          have hm : d ∈ dead := hd' ▸ List.getElem_mem hlt
          rw [h3, fresh_dead hm, ← hd', hn.idxOf_getElem _ hlt]
          exact Nat.add_sub_cancel' h4
      · have h3 : fresh at_ dead r = r := fresh_same h1 (Nat.not_le.mp h4)
        rw [h3, h3]
  rw [← key a, ← key b, hab]

/-- The registers needed after a loop: those below `n` that are not `dead`. -/
def needed (n : Nat) (dead : List Reg) : Regs := fun r => decide (r < n) && !dead.contains r

/-- How many loops in loops are looked at. -/
def deep : Nat := 32

/-- `u` turns of a loop at once: their operations one turn after the other,
and the loops in them that may be one as one. Nothing may need the registers
in `dead` after the loop, and the new ones start at `n`. -/
def jam (n u : Nat) (dead : List Reg) : Op → Option (List Op)
  | .for_ false i lo hi b =>
    match u with
    | v + 1 =>
      let T := needed n dead
      let f := fun j => fresh (n + 9 + j * dead.length) dead
      let body := turnsOps deep f i (n + 7) (n + 8) b 0 v
      if roundable T n (v + 1) i lo hi b && allStay false 0 b && baseStays f i (n + 7) (n + 8) b 0 v
          && allKeep (fun r => decide (n ≤ r) && decide (r < n + 6)) body
          && dead.all (fun r => decide (r < n)) && decide dead.Nodup then
        some (rounds n (v + 1) i lo hi b body)
      else none
    | _ => none
  | _ => none

theorem jam_stands {n u : Nat} {dead : List Reg} (c : Ctx) (op : Op) (new : List Op)
    (h : jam n u dead op = some new) : Stands c (needed n dead) [op] new := by
  cases op with
  | for_ z i lo hi b =>
    cases z <;> simp only [jam] at h <;> try (cases h; done)
    split at h
    · rename_i v
      split at h
      · rename_i hc
        simp only [Bool.and_eq_true] at hc
        obtain ⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h6⟩, h7⟩ := hc
        simp only [Option.some.injEq] at h; subst h
        intro e e' he
        have hr := h1
        simp only [roundable, Bool.and_eq_true] at hr
        have hT : ∀ r, needed n dead r = true → r < n := by
          intro r hr; simp only [needed, Bool.and_eq_true, decide_eq_true_eq] at hr; exact hr.1
        have t5 : ∀ j, needed n dead (n + j) = false := by
          intro j
          have : ¬ n + j < n := Nat.not_lt.mpr (Nat.le_add_right n j)
          simp [needed, this]
        have hd : ∀ r, r ∈ dead → r < n := by simpa using h6
        have ren : ∀ j, Renames (needed n dead) (fresh (n + 9 + j * dead.length) dead) := by
          intro j
          refine ⟨fresh_inj (n := n) (by omega) hd (of_decide_eq_true h7), fun r hr => ?_⟩
          have h1 := hT r hr
          simp only [needed, Bool.and_eq_true, Bool.not_eq_true'] at hr
          exact fresh_same (by simpa using hr.2)
            (Nat.lt_of_lt_of_le h1 (Nat.le_add_right_of_le (Nat.le_add_right n 9)))
        have ti : needed n dead i = false := by simpa using hr.1.1.1.1.1.1.1.2
        rw [evalOps_one]
        refine rounds_rel ⟨fun x a a' ha hx hroom => ?_, h4⟩ h1 hT he
        exact copies_rel (c := c) ren (i := i) (base := n + 7) (k := n + 8) hr.1.1.2 h2 (t5 8)
          (Nat.ne_of_lt (Nat.lt_succ_self _)) ti (x := x) v 0 a a' h3 (by omega) ha hx
      · cases h
    · cases h
  | _ => simp only [jam] at h; cases h

/-- The loops at `k` and `m` of the list as one, the loops in them in the
same way, and then those that follow them. What stands between the two goes
before them, or behind them with what it needs. Where only the run tells
whether the two run over the same numbers, `n` and `n + 1` ask. -/
def fuse (n k m : Nat) (ops : List Op) : Option (List Op) :=
  match nestAt k ops with
  | some s =>
    match nestAt (m - (k + 1)) s.post with
    | some t =>
      match glue (join deep) { s with post := [] } t with
      | some new => if allInside (firsts n) ops then some new else none
      | none =>
        match guard n (join deep) { s with post := [] } { t with post := [] } with
        | some new => if allInside (firsts n) t.post then some (new ++ t.post) else none
        | none => none
    | none => none
  | none => none

theorem fuse_stands {c : Ctx} {n k m : Nat} {ops new : List Op} (h : fuse n k m ops = some new) :
    Stands c (firsts n) ops new := by
  simp only [fuse] at h
  split at h
  · rename_i s hs
    split at h
    · rename_i t ht
      have cut : { s with post := [] }.ops ++ t.ops = ops := by
        rw [nestAt_ops _ _ _ ht, ← nestAt_ops _ _ _ hs]; simp [Nest.ops, List.append_assoc]
      split at h
      · rename_i new' hg
        split at h
        · rename_i hi
          cases h
          have := glue_same (join_same (c := c) deep) hg
          rw [cut] at this
          exact fun e e' he => (agreed hi he).trans (this e') (fun _ _ _ x y => y ▸ x) (fun _ _ _ x y => y ▸ x)
        · cases h
      · split at h
        · rename_i new' hg
          split at h
          · rename_i hi
            cases h
            have g := guard_stands (join_same (c := c) deep) hg
            have cut' : { s with post := [] }.ops ++ { t with post := [] }.ops ++ t.post = ops := by
              rw [← cut]; simp [Nest.ops, List.append_assoc]
            intro e e' he
            rw [← cut', evalOps_append c (_ ++ _) t.post, evalOps_append c new' t.post]
            exact (g e e' he).andThen fun _ _ k => agreed hi k
          · cases h
        · cases h
    · cases h
  · cases h

/-- One step of a recipe. A path leads to a list of operations in `func`,
and `k` is the place of the one that is meant. -/
inductive Step where
  /-- `turns` turns of a loop at once. -/
  | jam (func : String) (path : Path) (k turns n : Nat) (dead : List Reg)
  /-- Two loops as one. -/
  | fuse (func : String) (path : Path) (k m n : Nat)
  /-- The body of a function in place of a call. -/
  | inline (func : String) (path : Path) (k n : Nat)

def Step.apply (p : Prog) : Step → Option Prog
  | .jam f path k u n dead => p.edit f (needed n dead) (one (needed n dead) k (Ruchy.jam n u dead)) path
  | .fuse f path k m n => p.edit f (firsts n) (Ruchy.fuse n k m) path
  | .inline f path k n => p.edit f (firsts n) (one (firsts n) k (Ruchy.inline p n)) path

abbrev Recipe := List Step

def Recipe.apply : Recipe → Prog → Option Prog
  | [], p => some p
  | s :: r, p => match s.apply p with
    | some q => Recipe.apply r q
    | none => none

theorem Step.apply_eqv {p q : Prog} : ∀ {s : Step}, s.apply p = some q → p.Eqv q
  | .jam _ _ _ _ _ _, h => Prog.edit_stands h (one_toward jam_stands)
  | .fuse _ _ _ _ _, h => Prog.edit_stands h fun _ _ _ hn => ⟨(fuse_stands hn).toward, (fuse_stands hn).back⟩
  | .inline _ _ _ _, h => inline_eqv h

theorem Prog.Eqv.rfl (p : Prog) : p.Eqv p := fun _ _ _ _ => Iff.rfl

theorem Recipe.apply_eqv : ∀ {r : Recipe} {p q : Prog}, r.apply p = some q → p.Eqv q
  | [], p, q, h => by cases h; exact Prog.Eqv.rfl p
  | s :: r, p, q, h => by
    simp only [Recipe.apply] at h
    split at h
    · rename_i t ht
      exact (Step.apply_eqv ht).trans (Recipe.apply_eqv h)
    · cases h

/-- What the kernel computes to see that `r` makes `q` of `p`. -/
def Recipe.makes (r : Recipe) (p q : Prog) : Bool :=
  match r.apply p with
  | some t => t.same q
  | none => false

/-- The theorem of a recipe: a call gives a value in `q` when it gives one in
`p`, and the same one. -/
theorem Recipe.makes_eqv {r : Recipe} {p q : Prog} (h : r.makes p q = true) : p.Eqv q := by
  simp only [Recipe.makes] at h
  split at h
  · rename_i t ht
    exact Prog.same_eq h ▸ Recipe.apply_eqv ht
  · cases h

end Ruchy

