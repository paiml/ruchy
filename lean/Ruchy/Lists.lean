import Ruchy.Local
/-!
The same for lists of operations, with conditions that can be evaluated.
-/
namespace Ruchy

mutual

/-- The registers an operation writes. -/
def Op.dsts : Op → List Reg
  | .const d _ | .move d _ | .bin d _ _ _ | .un d _ _ | .call d _ _ | .prim d _ _
  | .agg d _ | .variant d _ _ | .get d _ _ | .isVariant d _ _ | .payload d _ _ _
  | .len d _ | .index d _ _ | .setIndex d _ _ _ | .setField d _ _ _ => [d]
  | .ite _ t f => dstsAll t ++ dstsAll f
  | .block b | .loop b => dstsAll b
  | .for_ _ i _ _ b => i :: dstsAll b
  | .brk _ | .ret _ => []

def dstsAll : List Op → List Reg
  | [] => []
  | op :: ops => op.dsts ++ dstsAll ops

end

mutual

theorem Op.keeps_dsts (p : Regs) : ∀ (op : Op), (∀ r ∈ op.dsts, p r = false) → op.keeps p = true
  | .const d _, h | .move d _, h | .bin d _ _ _, h | .un d _ _, h | .call d _ _, h | .prim d _ _, h
  | .agg d _, h | .variant d _ _, h | .get d _ _, h | .isVariant d _ _, h | .payload d _ _ _, h
  | .len d _, h | .index d _ _, h | .setIndex d _ _ _, h | .setField d _ _ _, h => by
    simp [Op.keeps, h d (by simp [Op.dsts])]
  | .ite _ t f, h => by
    simp [Op.keeps, allKeep_dsts p t fun r hr => h r (by simp [Op.dsts, hr]),
      allKeep_dsts p f fun r hr => h r (by simp [Op.dsts, hr])]
  | .block b, h | .loop b, h => by
    simp [Op.keeps, allKeep_dsts p b fun r hr => h r (by simp [Op.dsts, hr])]
  | .for_ _ i _ _ b, h => by
    simp [Op.keeps, h i (by simp [Op.dsts]), allKeep_dsts p b fun r hr => h r (by simp [Op.dsts, hr])]
  | .brk _, _ | .ret _, _ => rfl

theorem allKeep_dsts (p : Regs) : ∀ (ops : List Op), (∀ r ∈ dstsAll ops, p r = false) → allKeep p ops = true
  | [], _ => rfl
  | op :: ops, h => by
    simp [allKeep, op.keeps_dsts p fun r hr => h r (by simp [dstsAll, hr]),
      allKeep_dsts p ops fun r hr => h r (by simp [dstsAll, hr])]

end

mutual

theorem Op.dsts_keeps (p : Regs) : ∀ (op : Op), op.keeps p = true → ∀ r ∈ op.dsts, p r = false
  | .const d _, h, r, hr | .move d _, h, r, hr | .bin d _ _ _, h, r, hr | .un d _ _, h, r, hr
  | .call d _ _, h, r, hr | .prim d _ _, h, r, hr | .agg d _, h, r, hr | .variant d _ _, h, r, hr
  | .get d _ _, h, r, hr | .isVariant d _ _, h, r, hr | .payload d _ _ _, h, r, hr
  | .len d _, h, r, hr | .index d _ _, h, r, hr | .setIndex d _ _ _, h, r, hr
  | .setField d _ _ _, h, r, hr => by
    simp only [Op.dsts, List.mem_singleton] at hr; subst hr
    simpa [Op.keeps] using h
  | .ite _ t f, h, r, hr => by
    simp only [Op.keeps, Bool.and_eq_true] at h
    simp only [Op.dsts, List.mem_append] at hr
    exact hr.elim (dstsAll_keeps p t h.1 r) (dstsAll_keeps p f h.2 r)
  | .block b, h, r, hr | .loop b, h, r, hr => dstsAll_keeps p b h r hr
  | .for_ _ i _ _ b, h, r, hr => by
    simp only [Op.keeps, Bool.and_eq_true, Bool.not_eq_true'] at h
    simp only [Op.dsts, List.mem_cons] at hr
    exact hr.elim (fun k => k ▸ h.1) (dstsAll_keeps p b h.2 r)
  | .brk _, _, _, hr | .ret _, _, _, hr => by cases hr

theorem dstsAll_keeps (p : Regs) : ∀ (ops : List Op), allKeep p ops = true → ∀ r ∈ dstsAll ops, p r = false
  | [], _, _, hr => by cases hr
  | op :: ops, h, r, hr => by
    simp only [allKeep, Bool.and_eq_true] at h
    simp only [dstsAll, List.mem_append] at hr
    exact hr.elim (op.dsts_keeps p h.1 r) (dstsAll_keeps p ops h.2 r)

end

/-- What keeps a set keeps a smaller one. -/
theorem allKeep_mono {p q : Regs} {ops : List Op} (h : allKeep p ops = true)
    (hq : ∀ r, q r = true → p r = true) : allKeep q ops = true :=
  allKeep_dsts q ops fun r hr => by
    cases k : q r with
    | false => rfl
    | true => have := dstsAll_keeps p ops h r hr; rw [hq r k] at this; cases this

theorem writes_dsts {ops : List Op} {r : Reg} (h : writes ops r = true) : r ∈ dstsAll ops := by
  by_cases k : r ∈ dstsAll ops
  · exact k
  · have := allKeep_dsts (· == r) ops fun x hx => by
      simp only [beq_eq_false_iff_ne]; exact fun j => k (j ▸ hx)
    simp [writes, this] at h

/-- Neither writes what the other names, and both go on to what follows. -/
def apart (a b : List Op) : Bool :=
  (dstsAll a).all (fun r => !nameAll r b) && (dstsAll b).all (fun r => !nameAll r a)
    && allStay false 0 a && allStay false 0 b

/-- `ops'` may stand for `ops` anywhere. -/
def Same (c : Ctx) (ops ops' : List Op) : Prop := ∀ e, (evalOps c ops e).Same (evalOps c ops' e)

theorem Same.rfl {c : Ctx} {ops : List Op} : Same c ops ops := fun _ => Res.Same.rfl _

theorem Same.trans {c : Ctx} {x y z : List Op} (h : Same c x y) (k : Same c y z) : Same c x z :=
  fun e => (h e).trans (k e)

theorem Same.append {c : Ctx} {x x' y y' : List Op} (h : Same c x x') (k : Same c y y') :
    Same c (x ++ y) (x' ++ y') := fun e => by
  rw [evalOps_append, evalOps_append]; exact (h e).andThen k

theorem swapOps {c : Ctx} {a b : List Op} (h : apart a b = true) : Same c (a ++ b) (b ++ a) := by
  simp only [apart, Bool.and_eq_true, List.all_eq_true, Bool.not_eq_true'] at h
  obtain ⟨⟨⟨h1, h2⟩, h3⟩, h4⟩ := h
  intro e
  rw [evalOps_append, evalOps_append]
  exact (local_ops c h3).swap (local_ops c h4) (fun r hr => h1 r (writes_dsts hr))
    (fun r hr => h2 r (writes_dsts hr)) e

/-- The operations `ys` that follow `held`, in two parts: those that may go
before `held`, and those that stay behind it, each with what it needs. -/
def settle : List Op → List Op → List Op × List Op
  | _, [] => ([], [])
  | held, y :: ys =>
    if apart held [y] then (y :: (settle held ys).1, (settle held ys).2)
    else ((settle (held ++ [y]) ys).1, y :: (settle (held ++ [y]) ys).2)

theorem settle_same {c : Ctx} : ∀ (ys held : List Op),
    Same c (held ++ ys) ((settle held ys).1 ++ (held ++ (settle held ys).2))
  | [], held => by simpa [settle] using Same.rfl
  | y :: ys, held => by
    simp only [settle]
    split
    · rename_i h
      have s := (swapOps (c := c) h).append (Same.rfl (c := c) (ops := ys))
      have t := (Same.rfl (c := c) (ops := [y])).append (settle_same (c := c) ys held)
      simp only [List.append_assoc, List.cons_append] at s t ⊢
      exact s.trans t
    · have := settle_same (c := c) ys (held ++ [y])
      simpa only [List.append_assoc, List.singleton_append] using this

/-- How a value was made from what registers held before. -/
inductive Src where
  | nat (n : Nat)
  | int (n : Int)
  | reg (r : Reg)
  | len (a : Src)
  | get (a : Src) (i : Nat)
  | bin (op : BinOp) (a b : Src)
  deriving DecidableEq

def Out.val : Out → Val
  | .ok v => v
  | _ => .undef

def Src.val (e : Env) : Src → Val
  | .nat n => .nat n
  | .int n => .int n
  | .reg r => e r
  | .len a => (lenOf (a.val e)).val
  | .get a i => (getOf i (a.val e)).val
  | .bin op a b => (Ruchy.bin op (a.val e) (b.val e)).val

/-- What `op` leaves in `r`, where that is a value this can say. -/
def Op.src (op : Op) (r : Reg) : Option Src :=
  if op.keeps (· == r) then some (.reg r)
  else
    match op with
    | .const _ (.nat n) => some (.nat n)
    | .const _ (.int n) => some (.int n)
    | .move _ a => some (.reg a)
    | .len _ a => some (.len (.reg a))
    | .get _ a i => some (.get (.reg a) i)
    | .bin _ o a b => some (.bin o (.reg a) (.reg b))
    | _ => none

theorem Out.into_next {o : Out} {d : Reg} {e e1 : Env} (h : o.into d e = .next e1) : e1 = e.set d o.val := by
  cases o <;> simp only [Out.into] at h <;> cases h
  rfl

theorem Op.src_val {c : Ctx} {op : Op} {r : Reg} {s : Src} (h : op.src r = some s) {e e1 : Env}
    (he : evalOp c op e = .next e1) : e1 r = s.val e := by
  simp only [Op.src] at h
  split at h
  · rename_i hk
    simp only [Option.some.injEq] at h; subst h
    have := keptOp c op hk e
    rw [he] at this
    exact this r (by simp)
  · rename_i hk
    split at h <;> try cases h
    all_goals
      simp only [Op.keeps, Bool.not_eq_true', beq_eq_false_iff_ne, Decidable.not_not] at hk
      subst hk
    · simp only [evalOp, Res.next.injEq] at he; subst he; rw [Env.set_same]; rfl
    · simp only [evalOp, Res.next.injEq] at he; subst he; rw [Env.set_same]; rfl
    · simp only [evalOp, Res.next.injEq] at he; subst he; rw [Env.set_same]; rfl
    · simp only [evalOp] at he; rw [Out.into_next he, Env.set_same]; rfl
    · simp only [evalOp] at he; rw [Out.into_next he, Env.set_same]; rfl
    · simp only [evalOp] at he; rw [Out.into_next he, Env.set_same]; rfl

/-- The same value from what registers held before `op`. -/
def Src.over (op : Op) : Src → Option Src
  | .nat n => some (.nat n)
  | .int n => some (.int n)
  | .reg r => op.src r
  | .len a => match a.over op with
    | some a => some (.len a)
    | none => none
  | .get a i => match a.over op with
    | some a => some (.get a i)
    | none => none
  | .bin o a b => match a.over op, b.over op with
    | some a, some b => some (.bin o a b)
    | _, _ => none

theorem Src.over_val {c : Ctx} {op : Op} {e e1 : Env} (he : evalOp c op e = .next e1) :
    ∀ {s t : Src}, s.over op = some t → s.val e1 = t.val e
  | .nat n, t, h => by simp only [Src.over, Option.some.injEq] at h; subst h; rfl
  | .int n, t, h => by simp only [Src.over, Option.some.injEq] at h; subst h; rfl
  | .reg r, t, h => Op.src_val h he
  | .len a, t, h => by
    simp only [Src.over] at h
    split at h <;> cases h
    rename_i ha
    simp only [Src.val, Src.over_val he ha]
  | .get a i, t, h => by
    simp only [Src.over] at h
    split at h <;> cases h
    rename_i ha
    simp only [Src.val, Src.over_val he ha]
  | .bin o a b, t, h => by
    simp only [Src.over] at h
    split at h <;> cases h
    rename_i ha hb
    simp only [Src.val, Src.over_val he ha, Src.over_val he hb]

/-- How what `r` holds after `ops` was made from what registers held before. -/
def src : List Op → Reg → Option Src
  | [], r => some (.reg r)
  | op :: ops, r => match src ops r with
    | some s => s.over op
    | none => none

theorem src_val (c : Ctx) : ∀ (ops : List Op) (r : Reg) (s : Src), src ops r = some s →
    ∀ e e1, evalOps c ops e = .next e1 → e1 r = s.val e
  | [], r, s, h, e, e1, he => by
    simp only [src, Option.some.injEq] at h; subst h
    simp only [evalOps, Res.next.injEq] at he; subst he; rfl
  | op :: ops, r, s, h, e, e1, he => by
    rw [evalOps_cons] at he
    simp only [src] at h
    split at h
    · rename_i t ht
      cases h1 : evalOp c op e with
      | next a =>
        rw [h1] at he
        rw [src_val c ops r t ht a e1 he]
        exact Src.over_val h1 h
      | _ => rw [h1] at he; cases he
    · cases h

end Ruchy
