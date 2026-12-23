import Ruchy.Edit
import Ruchy.Same
/-!
The rewrites a recipe may name, each with its proof, and the theorem of a
recipe: what it makes of a program gives what the program gives.
-/
namespace Ruchy

/-- The registers in `dead` other than `c` called `at_` and what follows, and
those the other way round. All others stay. -/
def fresh (at_ : Nat) (dead : List Reg) (c r : Reg) : Reg :=
  if dead.contains r && r != c then at_ + dead.idxOf r
  else if at_ ≤ r then
    match dead[r - at_]? with
    | some d => if d = c then r else d
    | none => r
  else r

theorem fresh_dead {at_ : Nat} {dead : List Reg} {c r : Reg} (h : r ∈ dead) (k : r ≠ c) :
    fresh at_ dead c r = at_ + dead.idxOf r := by
  have : (dead.contains r && r != c) = true := by simp [h, k]
  rw [fresh, ite_eq_left this]

theorem fresh_same {at_ : Nat} {dead : List Reg} {c r : Reg} (h : ¬(r ∈ dead ∧ r ≠ c)) (k : r < at_) :
    fresh at_ dead c r = r := by
  have : ¬(dead.contains r && r != c) = true := by simpa using h
  rw [fresh, ite_eq_right this, ite_eq_right (Nat.not_le.mpr k)]

theorem fresh_inj {n at_ : Nat} {dead : List Reg} {c : Reg} (h : n ≤ at_)
    (hd : ∀ r, r ∈ dead → r < n) (hn : dead.Nodup) (a b : Reg)
    (hab : fresh at_ dead c a = fresh at_ dead c b) : a = b := by
  have key : ∀ r, fresh at_ dead c (fresh at_ dead c r) = r := by
    intro r
    by_cases h1 : r ∈ dead ∧ r ≠ c
    · rw [fresh_dead h1.1 h1.2]
      have h2 : ¬((dead.contains (at_ + dead.idxOf r) && at_ + dead.idxOf r != c) = true) := by
        intro q
        simp only [Bool.and_eq_true, List.contains_iff_mem] at q
        exact absurd (hd _ q.1) (Nat.not_lt.mpr (Nat.le_trans h (Nat.le_add_right _ _)))
      rw [fresh, ite_eq_right h2, ite_eq_left (Nat.le_add_right _ _), Nat.add_sub_cancel_left]
      have h3 : dead.idxOf r < dead.length := List.idxOf_lt_length_iff.mpr h1.1
      rw [List.getElem?_eq_getElem h3, List.getElem_idxOf h3]
      exact ite_eq_right h1.2
    · have h2 : ¬((dead.contains r && r != c) = true) := by simpa using h1
      have h3 : fresh at_ dead c r = if at_ ≤ r then
          match dead[r - at_]? with
          | some d => if d = c then r else d
          | none => r
        else r := by rw [fresh, ite_eq_right h2]
      by_cases h4 : at_ ≤ r
      · rw [ite_eq_left h4] at h3
        cases h5 : dead[r - at_]? with
        | none => rw [h5] at h3; rw [h3, h3]
        | some d =>
          rw [h5] at h3
          by_cases h6 : d = c
          · simp only [h6, ite_true] at h3; rw [h3, h3]
          · simp only [h6, ite_false] at h3
            obtain ⟨hlt, hd'⟩ := List.getElem?_eq_some_iff.mp h5
            have hm : d ∈ dead := hd' ▸ List.getElem_mem hlt
            rw [h3, fresh_dead hm h6, ← hd', hn.idxOf_getElem _ hlt]
            exact Nat.add_sub_cancel' h4
      · rw [ite_eq_right h4] at h3; rw [h3, h3]
  rw [← key a, ← key b, hab]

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

/-- The registers needed after a loop: those below `n` that are not `dead`. -/
def needed (n : Nat) (dead : List Reg) : Regs := fun r => decide (r < n) && !dead.contains r

/-- `u` turns of a loop around a loop at once: `for i { pre; for c { b }; post }`
with `pre`, `b` and `post` for `u` turns each. Nothing may need the registers
in `dead` after the loop, and the new ones start at `n`. -/
def jam (n u : Nat) (dead : List Reg) : Op → Option (List Op)
  | .for_ false i lo hi b =>
    match nestOf b, u with
    | some s, v + 1 =>
      let T := needed n dead
      let f := fun j => fresh (n + 9 + j * dead.length) dead s.c
      let body := (s.copies f i (n + 7) (n + 8) 0 v).ops s.c
      if roundable T n (v + 1) i lo hi b && allStay false 0 b && s.joins f i (n + 7) (n + 8) 0 v
          && allKeep (fun r => decide (n ≤ r) && decide (r < n + 6)) body && decide (s.c < n)
          && dead.all (fun r => decide (r < n)) && decide dead.Nodup then
        some (rounds n (v + 1) i lo hi b body)
      else none
    | _, _ => none
  | _ => none

theorem jam_stands {n u : Nat} {dead : List Reg} (c : Ctx) (op : Op) (new : List Op)
    (h : jam n u dead op = some new) : Stands c (needed n dead) [op] new := by
  cases op with
  | for_ z i lo hi b =>
    cases z <;> simp only [jam] at h <;> try (cases h; done)
    split at h
    · rename_i s v hs
      split at h
      · rename_i hc
        simp only [Bool.and_eq_true] at hc
        obtain ⟨⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩, h6⟩, h7⟩ := hc
        simp only [Option.some.injEq] at h; subst h
        intro e e' he
        have hsops := nestOf_ops b s hs
        have hr := h1
        simp only [roundable, Bool.and_eq_true] at hr
        have hT : ∀ r, needed n dead r = true → r < n := by
          intro r hr; simp only [needed, Bool.and_eq_true, decide_eq_true_eq] at hr; exact hr.1
        have t5 : ∀ j, needed n dead (n + j) = false := by
          intro j
          have : ¬ n + j < n := Nat.not_lt.mpr (Nat.le_add_right n j)
          simp [needed, this]
        have hd : ∀ r, r ∈ dead → r < n := by simpa using h6
        have ren : ∀ j, Renames (needed n dead) s.c (fresh (n + 9 + j * dead.length) dead s.c) := by
          intro j
          refine ⟨fresh_inj (n := n) (by omega) hd (of_decide_eq_true h7), fun r hr => ?_, ?_⟩
          · have h1 := hT r hr
            simp only [needed, Bool.and_eq_true, Bool.not_eq_true'] at hr
            exact fresh_same (fun q => absurd q.1 (by simpa using hr.2)) (Nat.lt_of_lt_of_le h1 (Nat.le_add_right_of_le (Nat.le_add_right n 9)))
          · have := of_decide_eq_true h5
            exact fresh_same (by simp) (Nat.lt_of_lt_of_le this (Nat.le_add_right_of_le (Nat.le_add_right n 9)))
        have ti : needed n dead i = false := by simpa using hr.1.1.1.1.1.1.1.2
        rw [evalOps_one]
        refine rounds_rel ⟨fun x a a' ha hx hroom => ?_, h4⟩ h1 hT he
        have := copies_rel (c := c) ren (i := i) (base := n + 7) (k := n + 8)
          (by rw [hsops]; exact hr.1.1.2) (by rw [hsops]; exact h2) (t5 8)
          (Nat.ne_of_lt (Nat.lt_succ_self _)) ti (x := x) v 0 a a' h3 (by omega) ha hx
        rw [hsops] at this
        exact this
      · cases h
    · cases h
  | _ => simp only [jam] at h; cases h

/-- One step of a recipe. -/
inductive Step where
  /-- `turns` turns at once of the loop that `path` leads to in `func`. -/
  | jam (func : String) (path : Path) (turns n : Nat) (dead : List Reg)

def Step.apply (p : Prog) : Step → Option Prog
  | .jam f path u n dead => p.edit f (needed n dead) (Ruchy.jam n u dead) path

abbrev Recipe := List Step

def Recipe.apply : Recipe → Prog → Option Prog
  | [], p => some p
  | s :: r, p => match s.apply p with
    | some q => Recipe.apply r q
    | none => none

theorem Step.apply_eqv {p q : Prog} : ∀ {s : Step}, s.apply p = some q → p.Eqv q
  | .jam _ _ _ _ _, h => Prog.edit_eqv h fun c op new hn => jam_stands c op new hn

theorem Prog.Eqv.rfl (p : Prog) : p.Eqv p := fun _ _ _ _ => Out.Eqv.rfl _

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

/-- The theorem of a recipe: `q` gives what `p` gives. -/
theorem Recipe.makes_eqv {r : Recipe} {p q : Prog} (h : r.makes p q = true) : p.Eqv q := by
  simp only [Recipe.makes] at h
  split at h
  · rename_i t ht
    exact Prog.same_eq h ▸ Recipe.apply_eqv ht
  · cases h

end Ruchy

