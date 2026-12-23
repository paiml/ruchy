import Ruchy.Grow
/-!
A rewrite of one function of a program, and what it means for the program.
-/
namespace Ruchy

theorem Toward.grow {a b c : Ctx} {T : Regs} {x y : List Op} (h : Toward a b T x y) (k : b.Le c) :
    Toward a c T x y := fun e e' he =>
  (h e e' he).trans (leadsOps k y e') fun _ _ _ q r => r ▸ q

theorem Toward.after {a b c : Ctx} {T : Regs} {x y : List Op} (k : a.Le b) (h : Toward b c T x y) :
    Toward a c T x y := fun e e' he =>
  (leadsOps k x e).trans (h e e' he) fun _ _ _ q r => q ▸ r

theorem Toward.all {c c' : Ctx} (h : c.Le c') (ops : List Op) : Toward c c' (fun _ => true) ops ops :=
  fun e e' he => by
    have : e = e' := funext fun r => he r rfl
    subst this
    exact (leadsOps h ops e).mono fun _ _ q r _ => q ▸ rfl

theorem Stands.toward {c : Ctx} {T : Regs} {x y : List Op} (h : Stands c T x y) : Toward c c T x y :=
  fun e e' he => (h e e' he).leads

theorem Rel.symm {R : Env → Env → Prop} {r r' : Res} (h : Rel R R r r') : Rel (fun a b => R b a) (fun a b => R b a) r' r := by
  cases r with
  | next e => obtain ⟨e', rfl, h⟩ := h; exact ⟨e, rfl, h⟩
  | brk n e => obtain ⟨e', rfl, h⟩ := h; exact ⟨e, rfl, h⟩
  | ret v => cases h; rfl
  | _ => cases r' <;> first | trivial | exact False.elim h

theorem Stands.back {c : Ctx} {T : Regs} {x y : List Op} (h : Stands c T x y) : Toward c c T y x :=
  fun e e' he => (h e' e fun r hr => (he r hr).symm).symm.leads.mono fun _ _ q r hr => (q r hr).symm

/-- Conditions that hold in `c` hold in `c'`. -/
theorem evalConds_leads {c c' : Ctx} (hc : c.Le c') (f : Fault) : ∀ (ks : List Cond) (e : Env) (v : Val),
    evalConds c f ks e = .ok v → evalConds c' f ks e = .ok v
  | [], _, _, h => h
  | k :: ks, e, v, h => by
    have l := leadsOps hc k.ops e
    simp only [evalConds] at h ⊢
    cases hr : evalOps c k.ops e with
    | next a =>
      rw [hr] at h l; obtain ⟨a', q, k⟩ := l; subst k; rw [q]
      simp only at h ⊢
      split at h
      · exact evalConds_leads hc f ks a v h
      · cases h
      · cases h
    | _ => rw [hr] at h; cases h

theorem Func.run_leads {c c' : Ctx} {T : Regs} (hc : c.Le c') (f : Func) {b : List Op}
    (h : Toward c c' T f.body b) (args : List Val) (v : Val) (hv : f.run c args = .ok v) :
    ({ f with body := b } : Func).run c' args = .ok v := by
  simp only [Func.run] at hv ⊢
  split at hv
  · cases hv
  · rename_i e _
    split at hv
    · rename_i w hw
      rw [evalConds_leads hc _ _ _ _ hw]; simp only
      cases hr : evalOps c f.body e with
      | ret u =>
        have := h e e fun _ _ => rfl
        rw [hr] at this hv; rw [show evalOps c' b e = .ret u from this]
        simp only at hv ⊢
        split at hv
        · rename_i x hx; rw [evalConds_leads hc _ _ _ _ hx]; exact hv
        · rename_i r; exact absurd hv (r v)
      | _ => rw [hr] at hv; cases hv
    · rename_i r; exact absurd hv (r v)

/-- What the functions of `p` need, with `n` calls in each other and `n`
turns of each `loop`. -/
def Prog.ctx (p : Prog) (prim : String → List Val → Out) (n : Nat) : Ctx := ⟨p.run prim n, prim, n⟩

theorem Prog.run_find {p : Prog} {prim : String → List Val → Out} {n : Nat} {g : String} {h : Func}
    (hf : p.find? (·.name = g) = some h) (args : List Val) :
    p.run prim (n + 1) g args = h.run (p.ctx prim n) args := by
  simp only [Prog.run, hf]; rfl

theorem Prog.run_none {p : Prog} {prim : String → List Val → Out} {n : Nat} {g : String}
    (hf : p.find? (·.name = g) = none) (args : List Val) : p.run prim (n + 1) g args = .stuck := by
  simp only [Prog.run, hf]

theorem Prog.ctx_grows (p : Prog) (prim : String → List Val → Out) : ∀ n, (p.ctx prim n).Le (p.ctx prim (n + 1))
  | 0 => ⟨fun _ _ _ h => (by cases h), rfl, Nat.le_succ _⟩
  | n + 1 => ⟨fun f args v h => by
      show p.run prim (n + 1 + 1) f args = .ok v
      have h : p.run prim (n + 1) f args = .ok v := h
      cases hg : p.find? (·.name = f) with
      | none => rw [Prog.run_none hg] at h; cases h
      | some g =>
        rw [Prog.run_find hg] at h ⊢
        exact Func.run_leads (p.ctx_grows prim n) g (Toward.all (p.ctx_grows prim n) g.body) args v h,
    rfl, Nat.le_succ _⟩

/-- The call `f args` in `p` gives `v`. -/
def Prog.Gives (p : Prog) (prim : String → List Val → Out) (f : String) (args : List Val) (v : Val) : Prop :=
  ∃ n, p.run prim n f args = .ok v

/-- Every call gives a value in `p` when it does in `q`, and the same one. -/
def Prog.Eqv (p q : Prog) : Prop :=
  ∀ prim f args v, p.Gives prim f args v ↔ q.Gives prim f args v

theorem Prog.Eqv.trans {p q r : Prog} (h : p.Eqv q) (k : q.Eqv r) : p.Eqv r :=
  fun prim f args v => (h prim f args v).trans (k prim f args v)

/-- `p` with the list of operations at `path` in the function `name` changed. -/
def Prog.edit (p : Prog) (name : String) (T : Regs) (step : List Op → Option (List Op)) (path : Path) :
    Option Prog :=
  match p.find? (·.name = name) with
  | some f => (editAt T step path f.body).map fun b =>
      p.map fun h => if h.name = name then { f with body := b } else h
  | none => none

theorem Prog.edit_eqv {p p' : Prog} {name : String} {T : Regs} {step : List Op → Option (List Op)} {path : Path}
    (h : p.edit name T step path = some p')
    (h1 : ∀ prim n ops new, step ops = some new → Toward (p.ctx prim n) (p.ctx prim n) T ops new)
    (h2 : ∀ prim n ops new, step ops = some new → Toward (p.ctx prim n) (p.ctx prim (n + 1)) T new ops) :
    p.Eqv p' := by
  simp only [Prog.edit] at h
  split at h
  · rename_i f hf
    simp only [Option.map_eq_some_iff] at h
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
    have hsome : ∀ g k, p.find? (·.name = g) = some k →
        (p.map fun h => if h.name = name then { f with body := b } else h).find? (·.name = g) =
          some (if k.name = name then { f with body := b } else k) := by
      intro g k hg; rw [hfind, hg]; rfl
    -- the function that `name` calls is `f`
    have is_f : ∀ g k, p.find? (·.name = g) = some k → k.name = name → k = f := by
      intro g k hg q
      have kname : k.name = g := by simpa using List.find?_some hg
      rw [← kname, q] at hg; rw [hg] at hf; exact Option.some.inj hf
    intro prim
    have fwd : ∀ n, (p.ctx prim n).Le
        (Prog.ctx (p.map fun h => if h.name = name then { f with body := b } else h) prim n) := by
      intro n
      induction n with
      | zero => exact ⟨fun _ _ _ h => (by cases h), rfl, Nat.le_refl _⟩
      | succ n ih =>
        refine ⟨fun g args v h => ?_, rfl, Nat.le_refl _⟩
        have h : p.run prim (n + 1) g args = .ok v := h
        show Prog.run _ prim (n + 1) g args = .ok v
        cases hg : p.find? (·.name = g) with
        | none => rw [Prog.run_none hg] at h; cases h
        | some k =>
          rw [Prog.run_find hg] at h
          rw [Prog.run_find (hsome g k hg)]
          by_cases q : k.name = name
          · have := is_f g k hg q; subst this
            rw [ite_eq_left q]
            have t := editAt_lifts (Toward.lifts (Ctx.Le.rfl (p.ctx prim n)) T) (h1 prim n) path _ _ hb
            exact Func.run_leads ih k (t.grow ih) args v h
          · rw [ite_eq_right q]
            exact Func.run_leads ih k (Toward.all ih k.body) args v h
    have bwd : ∀ n, (Prog.ctx (p.map fun h => if h.name = name then { f with body := b } else h) prim n).Le
        (p.ctx prim (2 * n)) := by
      intro n
      induction n with
      | zero => exact ⟨fun _ _ _ h => (by cases h), rfl, Nat.le_refl _⟩
      | succ n ih =>
        have up := ih.trans (p.ctx_grows prim (2 * n))
        refine ⟨fun g args v h => ?_, rfl, by show n + 1 ≤ 2 * (n + 1); omega⟩
        have h : Prog.run _ prim (n + 1) g args = .ok v := h
        show p.run prim (2 * n + 1 + 1) g args = .ok v
        cases hg : p.find? (·.name = g) with
        | none => rw [Prog.run_none ((hfind g).trans (by rw [hg]; rfl))] at h; cases h
        | some k =>
          rw [Prog.run_find hg]
          rw [Prog.run_find (hsome g k hg)] at h
          by_cases q : k.name = name
          · have := is_f g k hg q; subst this
            rw [ite_eq_left q] at h
            have t := editAt_lifts (Toward.lifts (p.ctx_grows prim (2 * n)) T).flip (h2 prim (2 * n)) path _ _ hb
            exact Func.run_leads (b := k.body) up { k with body := b } (Toward.after ih t) args v h
          · rw [ite_eq_right q] at h
            exact Func.run_leads up k (Toward.all up k.body) args v h
    intro g args v
    exact ⟨fun ⟨n, h⟩ => ⟨n, (fwd n).call g args v h⟩, fun ⟨n, h⟩ => ⟨2 * n, (bwd n).call g args v h⟩⟩
  · cases h

/-- A step that gives the same in every context, up to registers nothing needs. -/
theorem Prog.edit_stands {p p' : Prog} {name : String} {T : Regs} {step : List Op → Option (List Op)} {path : Path}
    (h : p.edit name T step path = some p')
    (hs : ∀ c ops new, step ops = some new → Toward c c T ops new ∧ Toward c c T new ops) : p.Eqv p' :=
  Prog.edit_eqv h (fun _ _ ops new hn => (hs _ ops new hn).1)
    fun prim n ops new hn => (hs _ ops new hn).2.grow (p.ctx_grows prim n)

theorem one_toward {T : Regs} {k : Nat} {f : Op → Option (List Op)} (hf : ∀ c op new, f op = some new → Stands c T [op] new)
    (c : Ctx) (ops new : List Op) (h : one T k f ops = some new) : Toward c c T ops new ∧ Toward c c T new ops :=
  ⟨one_lifts (Toward.lifts (Ctx.Le.rfl c) T) (fun op new hn => (hf c op new hn).toward) ops new h,
    one_lifts (Toward.lifts (Ctx.Le.rfl c) T).flip (fun op new hn => (hf c op new hn).back) ops new h⟩

end Ruchy
