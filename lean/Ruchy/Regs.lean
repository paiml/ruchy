import Ruchy.Rel
/-!
Which registers operations name, read and write, and the theorems that say
what this means for a run.
-/
namespace Ruchy

mutual

/-- The operation with each register `r` called `f r`. -/
def Op.map (f : Reg → Reg) : Op → Op
  | .const d v => .const (f d) v
  | .move d a => .move (f d) (f a)
  | .bin d op a b => .bin (f d) op (f a) (f b)
  | .un d op a => .un (f d) op (f a)
  | .call d g args => .call (f d) g (args.map f)
  | .prim d g args => .prim (f d) g (args.map f)
  | .agg d args => .agg (f d) (args.map f)
  | .variant d t args => .variant (f d) t (args.map f)
  | .get d a i => .get (f d) (f a) i
  | .isVariant d a t => .isVariant (f d) (f a) t
  | .payload d a t i => .payload (f d) (f a) t i
  | .len d a => .len (f d) (f a)
  | .index d a i => .index (f d) (f a) (f i)
  | .setIndex d a i v => .setIndex (f d) (f a) (f i) (f v)
  | .setField d a i v => .setField (f d) (f a) i (f v)
  | .ite c t e => .ite (f c) (mapAll f t) (mapAll f e)
  | .block b => .block (mapAll f b)
  | .loop b => .loop (mapAll f b)
  | .for_ z i lo hi b => .for_ z (f i) (f lo) (f hi) (mapAll f b)
  | .brk n => .brk n
  | .ret a => .ret (f a)

def mapAll (f : Reg → Reg) : List Op → List Op
  | [] => []
  | op :: ops => op.map f :: mapAll f ops

end

mutual

theorem Op.map_id : ∀ (op : Op), op.map id = op
  | .const .. | .move .. | .bin .. | .un .. | .call .. | .prim .. | .agg .. | .variant ..
  | .get .. | .isVariant .. | .payload .. | .len .. | .index .. | .setIndex .. | .setField ..
  | .brk .. | .ret .. => by simp [Op.map]
  | .ite _ t f => by simp [Op.map, mapAll_id t, mapAll_id f]
  | .block b | .loop b | .for_ _ _ _ _ b => by simp [Op.map, mapAll_id b]

theorem mapAll_id : ∀ (ops : List Op), mapAll id ops = ops
  | [] => rfl
  | op :: ops => by simp [mapAll, op.map_id, mapAll_id ops]

end

mutual

theorem Op.keeps_map (p : Reg → Bool) (f : Reg → Reg) :
    ∀ (op : Op), (op.map f).keeps p = op.keeps (fun r => p (f r))
  | .const .. | .move .. | .bin .. | .un .. | .call .. | .prim .. | .agg .. | .variant ..
  | .get .. | .isVariant .. | .payload .. | .len .. | .index .. | .setIndex .. | .setField ..
  | .brk .. | .ret .. => rfl
  | .ite _ t e => by simp [Op.map, Op.keeps, allKeep_map p f t, allKeep_map p f e]
  | .block b | .loop b | .for_ _ _ _ _ b => by simp [Op.map, Op.keeps, allKeep_map p f b]

theorem allKeep_map (p : Reg → Bool) (f : Reg → Reg) :
    ∀ (ops : List Op), allKeep p (mapAll f ops) = allKeep (fun r => p (f r)) ops
  | [] => rfl
  | op :: ops => by simp [mapAll, allKeep, op.keeps_map p f, allKeep_map p f ops]

end

/-- A set of registers. -/
abbrev Regs := Reg → Bool

def Regs.add (d : Reg) (S : Regs) : Regs := fun r => r == d || S r

mutual

/-- The registers that hold something known after the operation if those of
`S` do before, or `none` if it reads another. -/
def Op.flow (S : Regs) : Op → Option Regs
  | .const d _ => some (S.add d)
  | .move d a | .un d _ a | .get d a _ | .isVariant d a _ | .payload d a _ _ | .len d a =>
    if S a then some (S.add d) else none
  | .bin d _ a b | .index d a b | .setField d a _ b => if S a && S b then some (S.add d) else none
  | .setIndex d a i v => if S a && S i && S v then some (S.add d) else none
  | .call d _ args | .prim d _ args | .agg d args | .variant d _ args =>
    if args.all S then some (S.add d) else none
  | .ite c t f =>
    if S c then
      match flowAll S t, flowAll S f with
      | some a, some b => some fun r => a r && b r
      | _, _ => none
    else none
  | .block b | .loop b => (flowAll S b).map fun _ => S
  | .for_ _ i lo hi b => if S lo && S hi then (flowAll (S.add i) b).map fun _ => S.add i else none
  | .brk _ => some fun _ => true
  | .ret a => if S a then some fun _ => true else none

def flowAll (S : Regs) : List Op → Option Regs
  | [] => some S
  | op :: ops =>
    match op.flow S with
    | some S' => flowAll S' ops
    | none => none

end

/-- The registers of `S` hold in `e` what those they are renamed to hold in `e'`. -/
def Sim (S : Regs) (f : Reg → Reg) (e e' : Env) : Prop := ∀ r, S r = true → e r = e' (f r)

theorem Sim.set {S : Regs} {f : Reg → Reg} {e e' : Env} (hf : ∀ a b, f a = f b → a = b)
    (h : Sim S f e e') (d : Reg) (v : Val) : Sim (S.add d) f (e.set d v) (e'.set (f d) v) := by
  intro r hr
  by_cases hrd : r = d
  · subst hrd; rw [Env.set_same, Env.set_same]
  · have : S r = true := by simpa [Regs.add, hrd] using hr
    rw [Env.set_ne hrd, Env.set_ne (fun h => hrd (hf _ _ h)), h r this]

theorem Sim.weaken {S S' : Regs} {f : Reg → Reg} {e e' : Env} (h : Sim S f e e')
    (hs : ∀ r, S' r = true → S r = true) : Sim S' f e e' := fun r hr => h r (hs r hr)

theorem Sim.args {S : Regs} {f : Reg → Reg} {e e' : Env} (h : Sim S f e e') {args : List Reg}
    (ha : args.all S = true) : args.map e = (args.map f).map e' := by
  rw [List.map_map]
  apply List.map_congr_left
  intro r hr
  exact h r (List.all_eq_true.mp ha r hr)

theorem Out.Eqv.into {S : Regs} {f : Reg → Reg} {e e' : Env} {o o' : Out} (ho : o.Eqv o')
    (hf : ∀ a b, f a = f b → a = b) (h : Sim S f e e') (d : Reg) :
    Rel (Sim (S.add d) f) (Sim S f) (o.into d e) (o'.into (f d) e') := by
  cases o with
  | ok v => cases ho; exact ⟨_, Eq.refl _, h.set hf d v⟩
  | _ => cases o' <;> first | trivial | exact False.elim ho

theorem Regs.sub_add (S : Regs) (d r : Reg) (h : S r = true) : (S.add d) r = true := by
  simp [Regs.add, h]

end Ruchy
