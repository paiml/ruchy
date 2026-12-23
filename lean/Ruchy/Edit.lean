import Ruchy.Rounds
/-!
A rewrite at a place inside a function, and what it means for the function.
-/
namespace Ruchy

mutual

/-- The operation names registers of `T` only. -/
def Op.inside (T : Regs) : Op → Bool
  | .const d _ => T d
  | .move d a | .un d _ a | .get d a _ | .isVariant d a _ | .payload d a _ _ | .len d a => T d && T a
  | .bin d _ a b | .index d a b | .setField d a _ b => T d && T a && T b
  | .setIndex d a i v => T d && T a && T i && T v
  | .call d _ args | .prim d _ args | .agg d args | .variant d _ args => T d && args.all T
  | .ite c t f => T c && allInside T t && allInside T f
  | .block b | .loop b => allInside T b
  | .for_ _ i lo hi b => T i && T lo && T hi && allInside T b
  | .brk _ => true
  | .ret a => T a

def allInside (T : Regs) : List Op → Bool
  | [] => true
  | op :: ops => op.inside T && allInside T ops

end

mutual

theorem Op.inside_names (T : Regs) (r : Reg) : ∀ (op : Op), op.inside T = true → op.names r = true → T r = true
  | .const d _, h, k | .move d a, h, k | .un d _ a, h, k | .get d a _, h, k | .isVariant d a _, h, k
  | .payload d a _ _, h, k | .len d a, h, k | .bin d _ a b, h, k | .index d a b, h, k
  | .setField d a _ b, h, k | .setIndex d a i v, h, k | .ret a, h, k => by
    simp only [Op.inside, Bool.and_eq_true] at h
    simp only [Op.names, Bool.or_eq_true, beq_iff_eq] at k
    first
      | (subst k; exact h)
      | (rcases k with k | k <;> subst k <;> first | exact h.1 | exact h.2)
      | (rcases k with (k | k) | k <;> subst k <;> first | exact h.1.1 | exact h.1.2 | exact h.2)
      | (rcases k with ((k | k) | k) | k <;> subst k <;>
          first | exact h.1.1.1 | exact h.1.1.2 | exact h.1.2 | exact h.2)
  | .call d _ args, h, k | .prim d _ args, h, k | .agg d args, h, k | .variant d _ args, h, k => by
    simp only [Op.inside, Bool.and_eq_true, List.all_eq_true] at h
    simp only [Op.names, Bool.or_eq_true, beq_iff_eq, List.any_eq_true] at k
    rcases k with k | ⟨x, hx, k⟩
    · subst k; exact h.1
    · subst k; exact h.2 _ hx
  | .ite c t f, h, k => by
    simp only [Op.inside, Bool.and_eq_true] at h
    simp only [Op.names, Bool.or_eq_true, beq_iff_eq] at k
    rcases k with (k | k) | k
    · subst k; exact h.1.1
    · exact allInside_names T r t h.1.2 k
    · exact allInside_names T r f h.2 k
  | .block b, h, k | .loop b, h, k => allInside_names T r b h k
  | .for_ _ i lo hi b, h, k => by
    simp only [Op.inside, Bool.and_eq_true] at h
    simp only [Op.names, Bool.or_eq_true, beq_iff_eq] at k
    rcases k with ((k | k) | k) | k
    · subst k; exact h.1.1.1
    · subst k; exact h.1.1.2
    · subst k; exact h.1.2
    · exact allInside_names T r b h.2 k
  | .brk _, _, k => by cases k

theorem allInside_names (T : Regs) (r : Reg) : ∀ (ops : List Op), allInside T ops = true →
    nameAll r ops = true → T r = true
  | [], _, k => by cases k
  | op :: ops, h, k => by
    simp only [allInside, Bool.and_eq_true] at h
    simp only [nameAll, Bool.or_eq_true] at k
    exact k.elim (op.inside_names T r h.1) (allInside_names T r ops h.2)

end

/-- `new` may stand for `old` where the registers outside `T` are not needed. -/
def Stands (c : Ctx) (T : Regs) (old new : List Op) : Prop :=
  ∀ e e', Agree T e e' → Rel (Agree T) (Agree T) (evalOps c old e) (evalOps c new e')

/-- What can hold of two lists of operations, and then holds of all that is
made of them in the same way. -/
structure Lifts (T : Regs) (S : List Op → List Op → Prop) : Prop where
  same : ∀ ops, allInside T ops = true → S ops ops
  append : ∀ x x' y y', S x x' → S y y' → S (x ++ y) (x' ++ y')
  ite : ∀ c t t' f f', T c = true → S t t' → S f f' → S [.ite c t f] [.ite c t' f']
  block : ∀ b b', S b b' → S [.block b] [.block b']
  loop : ∀ b b', S b b' → S [.loop b] [.loop b']
  for_ : ∀ z i lo hi b b', T lo = true → T hi = true → allKeep (fun r => r == i || r == hi) b = true →
    allKeep (fun r => r == i || r == hi) b' = true → S b b' → S [.for_ z i lo hi b] [.for_ z i lo hi b']

theorem Lifts.flip {T : Regs} {S : List Op → List Op → Prop} (L : Lifts T S) : Lifts T fun x y => S y x where
  same := L.same
  append _ _ _ _ h k := L.append _ _ _ _ h k
  ite _ _ _ _ _ hc h k := L.ite _ _ _ _ _ hc h k
  block _ _ h := L.block _ _ h
  loop _ _ h := L.loop _ _ h
  for_ _ _ _ _ _ _ tl th k k' h := L.for_ _ _ _ _ _ _ tl th k' k h

/-- A list with the operation at `k` replaced. -/
def splice (T : Regs) (ops : List Op) (k : Nat) (new : List Op) : Option (List Op) :=
  if allInside T (ops.take k) && allInside T (ops.drop (k + 1)) then
    some (ops.take k ++ new ++ ops.drop (k + 1))
  else none

theorem splice_lifts {T : Regs} {S : List Op → List Op → Prop} (L : Lifts T S) {ops new ops' : List Op}
    {k : Nat} {op : Op} (h : splice T ops k new = some ops') (hk : ops[k]? = some op) (hn : S [op] new) :
    S ops ops' := by
  simp only [splice] at h
  split at h
  · rename_i hin
    simp only [Bool.and_eq_true] at hin
    simp only [Option.some.injEq] at h; subst h
    have : ops = ops.take k ++ [op] ++ ops.drop (k + 1) := by
      obtain ⟨hlt, hop⟩ := List.getElem?_eq_some_iff.mp hk
      rw [List.append_assoc, ← hop, List.singleton_append, List.getElem_cons_drop, List.take_append_drop]
    conv => arg 1; rw [this]
    exact L.append _ _ _ _ (L.append _ _ _ _ (L.same _ hin.1) hn) (L.same _ hin.2)
  · cases h

/-- The operation at `k` replaced by what `f` makes of it. -/
def one (T : Regs) (k : Nat) (f : Op → Option (List Op)) (ops : List Op) : Option (List Op) :=
  match ops[k]? with
  | some op =>
    match f op with
    | some new => splice T ops k new
    | none => none
  | none => none

theorem one_lifts {T : Regs} {S : List Op → List Op → Prop} (L : Lifts T S) {k : Nat} {f : Op → Option (List Op)}
    (hf : ∀ op new, f op = some new → S [op] new) (ops new : List Op) (h : one T k f ops = some new) :
    S ops new := by
  simp only [one] at h
  split at h
  · rename_i op hop
    split at h
    · rename_i new' hn
      exact splice_lifts L h hop (hf op new' hn)
    · cases h
  · cases h

/-- The way to a list of operations: the place of an operation that has one,
and which of its two, which matters for an `if` only. -/
abbrev Path := List (Nat × Bool)

/-- The list at the end of the path replaced by what `f` makes of it. -/
def editAt (T : Regs) (f : List Op → Option (List Op)) : Path → List Op → Option (List Op)
  | [], ops => f ops
  | (k, w) :: rest, ops =>
    match ops[k]? with
    | none => none
    | some op =>
      let new :=
        match op with
        | .ite c t e =>
          if w then
            if T c && allInside T e then (editAt T f rest t).map fun t => [.ite c t e] else none
          else
            if T c && allInside T t then (editAt T f rest e).map fun e => [.ite c t e] else none
        | .block b => (editAt T f rest b).map fun b => [.block b]
        | .loop b => (editAt T f rest b).map fun b => [.loop b]
        | .for_ z i lo hi b =>
          match editAt T f rest b with
          | some b' =>
            if T lo && T hi && allKeep (fun r => r == i || r == hi) b
                && allKeep (fun r => r == i || r == hi) b' then some [.for_ z i lo hi b']
            else none
          | none => none
        | _ => none
      match new with
      | some new => splice T ops k new
      | none => none

theorem editAt_lifts {T : Regs} {S : List Op → List Op → Prop} (L : Lifts T S) {f : List Op → Option (List Op)}
    (hf : ∀ ops new, f ops = some new → S ops new) :
    ∀ (path : Path) (ops ops' : List Op), editAt T f path ops = some ops' → S ops ops' := by
  intro path
  induction path with
  | nil => intro ops ops' h; exact hf ops ops' h
  | cons p rest ih =>
    obtain ⟨k, w⟩ := p
    intro ops ops' h
    simp only [editAt] at h
    cases hk : ops[k]? with
    | none => rw [hk] at h; cases h
    | some op =>
      rw [hk] at h
      simp only at h
      split at h
      · rename_i new hnew
        refine splice_lifts L h hk ?_
        split at hnew
        · rename_i q t e
          split at hnew <;> split at hnew <;> try cases hnew
          · rename_i hc
            simp only [Bool.and_eq_true] at hc
            simp only [Option.map_eq_some_iff] at hnew
            obtain ⟨t', ht, rfl⟩ := hnew
            exact L.ite _ _ _ _ _ hc.1 (ih t t' ht) (L.same _ hc.2)
          · rename_i hc
            simp only [Bool.and_eq_true] at hc
            simp only [Option.map_eq_some_iff] at hnew
            obtain ⟨e', he, rfl⟩ := hnew
            exact L.ite _ _ _ _ _ hc.1 (L.same _ hc.2) (ih e e' he)
        · rename_i b
          simp only [Option.map_eq_some_iff] at hnew
          obtain ⟨b', hb, rfl⟩ := hnew
          exact L.block _ _ (ih b b' hb)
        · rename_i b
          simp only [Option.map_eq_some_iff] at hnew
          obtain ⟨b', hb, rfl⟩ := hnew
          exact L.loop _ _ (ih b b' hb)
        · rename_i z i lo hi b
          split at hnew
          · rename_i b' hb
            split at hnew
            · rename_i hc
              simp only [Bool.and_eq_true] at hc
              simp only [Option.some.injEq] at hnew; subst hnew
              exact L.for_ _ _ _ _ _ _ hc.1.1.1 hc.1.1.2 hc.1.2 hc.2 (ih b b' hb)
            · cases hnew
          · cases hnew
        · cases hnew
      · cases h

end Ruchy
