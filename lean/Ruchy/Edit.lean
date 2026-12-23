import Ruchy.Rounds
/-!
A rewrite at a place inside a function, and what it means for the program.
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

theorem Stands.same {c : Ctx} {T : Regs} {ops : List Op} (h : allInside T ops = true) :
    Stands c T ops ops := fun _ _ he =>
  sameOps (Ctx.Eqv.rfl c) ops T (fun r hr => allInside_names T r ops h hr) he

theorem Stands.append {c : Ctx} {T : Regs} {x x' y y' : List Op} (h : Stands c T x x')
    (k : Stands c T y y') : Stands c T (x ++ y) (x' ++ y') := fun e e' he => by
  rw [evalOps_append, evalOps_append]
  exact (h e e' he).andThen k

/-- A list with the operation at `k` replaced. -/
def splice (T : Regs) (ops : List Op) (k : Nat) (new : List Op) : Option (List Op) :=
  if allInside T (ops.take k) && allInside T (ops.drop (k + 1)) then
    some (ops.take k ++ new ++ ops.drop (k + 1))
  else none

theorem splice_stands {c : Ctx} {T : Regs} {ops new ops' : List Op} {k : Nat} {op : Op}
    (h : splice T ops k new = some ops') (hk : ops[k]? = some op) (hn : Stands c T [op] new) :
    Stands c T ops ops' := by
  simp only [splice] at h
  split at h
  · rename_i hin
    simp only [Bool.and_eq_true] at hin
    simp only [Option.some.injEq] at h; subst h
    have : ops = ops.take k ++ [op] ++ ops.drop (k + 1) := by
      obtain ⟨hlt, hop⟩ := List.getElem?_eq_some_iff.mp hk
      rw [List.append_assoc, ← hop, List.singleton_append, List.getElem_cons_drop, List.take_append_drop]
    conv => arg 3; rw [this]
    exact ((Stands.same hin.1).append hn).append (Stands.same hin.2)
  · cases h

/-- The way to an operation: its place in a list, and the list to go on in,
which matters for an `if` only. -/
abbrev Path := List (Nat × Bool)

/-- The operation at the end of the path replaced by what `f` makes of it. -/
def editAt (T : Regs) (f : Op → Option (List Op)) : Path → List Op → Option (List Op)
  | [], _ => none
  | (k, w) :: rest, ops =>
    match ops[k]? with
    | none => none
    | some op =>
      let new :=
        match rest with
        | [] => f op
        | _ =>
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
              if T i && T lo && T hi && allKeep (fun r => r == i || r == hi) b
                  && allKeep (fun r => r == i || r == hi) b' then some [.for_ z i lo hi b']
              else none
            | none => none
          | _ => none
      match new with
      | some new => splice T ops k new
      | none => none

theorem Stands.for_ {c : Ctx} {T : Regs} {z : Bool} {i lo hi : Reg} {b b' : List Op} (h : Stands c T b b')
    (tl : T lo = true) (th : T hi = true)
    (k : allKeep (fun r => r == i || r == hi) b = true) (k' : allKeep (fun r => r == i || r == hi) b' = true) :
    Stands c T [.for_ z i lo hi b] [.for_ z i lo hi b'] := by
  intro e e' he
  rw [evalOps_one, evalOps_one]
  have step : ∀ w n lo (e e' : Env), Agree T e e' →
      Rel (Agree T) (Agree T) (forN (evalOps c b) i w lo n e) (forN (evalOps c b') i w lo n e') := fun w =>
    forN_rel (fun _ _ q => q) (fun a a' v q r hr => by
      by_cases x : r = i
      · subst x; rw [Env.set_same, Env.set_same]
      · rw [Env.set_ne x, Env.set_ne x, q r hr]) fun a a' q => h a a' q
  simp only [evalOp, ← he lo tl, ← he hi th, k, k', and_true]
  split
  · split
    · exact step _ _ _ e e' he
    · trivial
  · trivial

theorem editAt_stands {c : Ctx} {T : Regs} {f : Op → Option (List Op)}
    (hf : ∀ op new, f op = some new → Stands c T [op] new) :
    ∀ (path : Path) (ops ops' : List Op), editAt T f path ops = some ops' → Stands c T ops ops' := by
  intro path
  induction path with
  | nil => intro ops ops' h; cases h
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
        refine splice_stands h hk ?_
        cases rest with
        | nil => exact hf op new hnew
        | cons p' rest' =>
          simp only at hnew
          split at hnew
          · rename_i q t e
            split at hnew <;> split at hnew <;> try cases hnew
            · rename_i hc
              simp only [Bool.and_eq_true] at hc
              simp only [Option.map_eq_some_iff] at hnew
              obtain ⟨t', ht, rfl⟩ := hnew
              intro a a' ha
              rw [evalOps_one, evalOps_one]
              simp only [evalOp, ← ha q hc.1]
              split
              · exact ih t t' ht a a' ha
              · exact Stands.same hc.2 a a' ha
              · trivial
            · rename_i hc
              simp only [Bool.and_eq_true] at hc
              simp only [Option.map_eq_some_iff] at hnew
              obtain ⟨e', he, rfl⟩ := hnew
              intro a a' ha
              rw [evalOps_one, evalOps_one]
              simp only [evalOp, ← ha q hc.1]
              split
              · exact Stands.same hc.2 a a' ha
              · exact ih e e' he a a' ha
              · trivial
          · rename_i b
            simp only [Option.map_eq_some_iff] at hnew
            obtain ⟨b', hb, rfl⟩ := hnew
            intro a a' ha
            rw [evalOps_one, evalOps_one]
            exact (ih b b' hb a a' ha).leave
          · rename_i b
            simp only [Option.map_eq_some_iff] at hnew
            obtain ⟨b', hb, rfl⟩ := hnew
            intro a a' ha
            rw [evalOps_one, evalOps_one]
            exact loopN_rel (fun _ _ q => q) (fun x x' q => ih b b' hb x x' q) _ a a' ha
          · rename_i z i lo hi b
            split at hnew
            · rename_i b' hb
              split at hnew
              · rename_i hc
                simp only [Bool.and_eq_true] at hc
                simp only [Option.some.injEq] at hnew; subst hnew
                exact (Stands.for_ (ih b b' hb) hc.1.1.1.2 hc.1.1.2 hc.1.2 hc.2)
              · cases hnew
            · cases hnew
          · cases hnew
      · cases h

/-! ### Functions and programs -/

/-- Another body for `f`. -/
def Func.edit (T : Regs) (step : Op → Option (List Op)) (path : Path) (f : Func) : Option Func :=
  (editAt T step path f.body).map fun b => { f with body := b }

theorem Out.Eqv.trans {a b c : Out} (h : a.Eqv b) (k : b.Eqv c) : a.Eqv c := by
  have hb : b.bad → c.bad := by cases b <;> simp_all [Out.Eqv, Out.bad]
  cases a with
  | ok v => cases h; exact k
  | _ => exact hb h

theorem Func.run_body {c : Ctx} {T : Regs} (f : Func) {b : List Op} (h : Stands c T f.body b)
    (args : List Val) : (f.run c args).Eqv (({ f with body := b } : Func).run c args) := by
  simp only [Func.run]
  split
  · trivial
  · rename_i e _
    split
    · have := h e e fun _ _ => rfl
      cases hr : evalOps c f.body e with
      | next a => rw [hr] at this; obtain ⟨a', q, _⟩ := this; rw [q]; trivial
      | brk n a => rw [hr] at this; obtain ⟨a', q, _⟩ := this; rw [q]; trivial
      | ret v => rw [hr] at this; rw [show evalOps c b e = .ret v from this]; exact Out.Eqv.rfl _
      | _ => rw [hr] at this; cases hq : evalOps c b e <;> rw [hq] at this <;> first | trivial | exact False.elim this
    · rename_i r _
      exact Out.Eqv.rfl _

theorem evalOps_ctx {c c' : Ctx} (hc : c.Eqv c') (ops : List Op) (e : Env) :
    (evalOps c ops e).Same (evalOps c' ops e) :=
  (sameOps hc ops (fun _ => true) (fun _ _ => rfl) (fun _ _ => rfl)).mono
    (fun _ _ h => funext fun r => h r rfl) fun _ _ h => funext fun r => h r rfl

theorem evalConds_ctx {c c' : Ctx} (hc : c.Eqv c') (f : Fault) : ∀ (ks : List Cond) (e : Env),
    (evalConds c f ks e).Eqv (evalConds c' f ks e)
  | [], _ => rfl
  | k :: ks, e => by
    have h := evalOps_ctx hc k.ops e
    simp only [evalConds]
    cases hr : evalOps c k.ops e with
    | next a =>
      rw [hr] at h; obtain ⟨a', q, h⟩ := h; subst h; rw [q]
      simp only
      split
      · exact evalConds_ctx hc f ks a
      · trivial
      · trivial
    | brk n a => rw [hr] at h; obtain ⟨a', q, _⟩ := h; rw [q]; trivial
    | ret v => rw [hr] at h; rw [show evalOps c' k.ops e = .ret v from h]; trivial
    | _ => rw [hr] at h; cases hq : evalOps c' k.ops e <;> rw [hq] at h <;> first | trivial | exact False.elim h

theorem Func.run_ctx {c c' : Ctx} (hc : c.Eqv c') (f : Func) (args : List Val) :
    (f.run c args).Eqv (f.run c' args) := by
  simp only [Func.run]
  split
  · trivial
  · rename_i e _
    have h1 := evalConds_ctx hc (.requires f.name) f.requires e
    cases h2 : evalConds c (.requires f.name) f.requires e with
    | ok v =>
      rw [h2] at h1; rw [show evalConds c' (.requires f.name) f.requires e = .ok v from h1]
      simp only
      have h := evalOps_ctx hc f.body e
      cases hr : evalOps c f.body e with
      | next a => rw [hr] at h; obtain ⟨a', q, _⟩ := h; rw [q]; trivial
      | brk n a => rw [hr] at h; obtain ⟨a', q, _⟩ := h; rw [q]; trivial
      | ret v =>
        rw [hr] at h; rw [show evalOps c' f.body e = .ret v from h]
        simp only
        have h3 := evalConds_ctx hc (.ensures f.name) f.ensures (e.set f.result v)
        cases h4 : evalConds c (.ensures f.name) f.ensures (e.set f.result v) with
        | ok w => rw [h4] at h3; rw [show evalConds c' _ f.ensures _ = .ok w from h3]; rfl
        | _ =>
          rw [h4] at h3
          cases hq : evalConds c' (.ensures f.name) f.ensures (e.set f.result v) <;> rw [hq] at h3 <;>
            first | trivial | exact False.elim h3
      | _ => rw [hr] at h; cases hq : evalOps c' f.body e <;> rw [hq] at h <;> first | trivial | exact False.elim h
    | _ =>
      rw [h2] at h1
      cases hq : evalConds c' (.requires f.name) f.requires e <;> rw [hq] at h1 <;>
        first | trivial | exact False.elim h1

/-- `p` with the function `name` changed. -/
def Prog.edit (p : Prog) (name : String) (T : Regs) (step : Op → Option (List Op)) (path : Path) :
    Option Prog :=
  match p.find? (·.name = name) with
  | some f => (f.edit T step path).map fun g => p.map fun h => if h.name = name then g else h
  | none => none

/-- Two programs of which each function gives the same. -/
def Prog.Eqv (p p' : Prog) : Prop :=
  ∀ prim fuel f args, (p.run prim fuel f args).Eqv (p'.run prim fuel f args)

theorem Prog.Eqv.trans {p q r : Prog} (h : p.Eqv q) (k : q.Eqv r) : p.Eqv r :=
  fun prim fuel f args => (h prim fuel f args).trans (k prim fuel f args)

theorem Prog.edit_eqv {p p' : Prog} {name : String} {T : Regs} {step : Op → Option (List Op)} {path : Path}
    (h : p.edit name T step path = some p')
    (hs : ∀ c op new, step op = some new → Stands c T [op] new) : p.Eqv p' := by
  simp only [Prog.edit] at h
  split at h
  · rename_i f hf
    simp only [Func.edit, Option.map_map, Option.map_eq_some_iff, Function.comp] at h
    obtain ⟨b, hb, rfl⟩ := h
    have fname : f.name = name := by simpa using List.find?_some hf
    have hfind : ∀ n, (p.map fun h => if h.name = name then { f with body := b } else h).find? (·.name = n) =
        (p.find? (·.name = n)).map fun h => if h.name = name then { f with body := b } else h := by
      intro n
      rw [List.find?_map]
      congr 1
      congr 1
      funext h
      by_cases q : h.name = name
      · simp [q, fname]
      · simp [q]
    intro prim fuel
    induction fuel with
    | zero => intro g args; trivial
    | succ fuel ih =>
      intro g args
      simp only [Prog.run, hfind]
      cases hg : p.find? (·.name = g) with
      | none => trivial
      | some k =>
        have kname : k.name = g := by simpa using List.find?_some hg
        have hc : Ctx.Eqv ⟨p.run prim fuel, prim, fuel⟩
            ⟨Prog.run (p.map fun h => if h.name = name then { f with body := b } else h) prim fuel, prim, fuel⟩ :=
          ⟨ih, rfl, rfl⟩
        simp only [Option.map_some]
        by_cases q : k.name = name
        · have : k = f := by
            rw [← kname, q] at hg; rw [hg] at hf; exact Option.some.inj hf
          subst this
          rw [ite_eq_left q]
          exact (Func.run_ctx hc k args).trans (k.run_body (editAt_stands (hs _) path _ _ hb) args)
        · rw [ite_eq_right q]
          exact Func.run_ctx hc k args
  · cases h

end Ruchy
