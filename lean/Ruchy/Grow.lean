import Ruchy.Edit
/-!
With more turns of loops and more calls in each other a program gives what
it gave before, if that was a value. So two programs give the same when each
gives, with some number of them, what the other gives.
-/
namespace Ruchy

/-- `r'` is what `r` is, up to `R`, unless `r` is no value. -/
def Leads (R : Env → Env → Prop) : Res → Res → Prop
  | .next e, r => ∃ e', r = .next e' ∧ R e e'
  | .brk n e, r => ∃ e', r = .brk n e' ∧ R e e'
  | .ret v, r => r = .ret v
  | _, _ => True

theorem Rel.leads {R : Env → Env → Prop} {r r' : Res} (h : Rel R R r r') : Leads R r r' := by
  cases r <;> first | exact h | trivial

theorem Leads.mono {R S : Env → Env → Prop} {r r' : Res} (h : Leads R r r') (hR : ∀ e e', R e e' → S e e') :
    Leads S r r' := by
  cases r with
  | next e => obtain ⟨e', h, k⟩ := h; exact ⟨e', h, hR _ _ k⟩
  | brk n e => obtain ⟨e', h, k⟩ := h; exact ⟨e', h, hR _ _ k⟩
  | _ => exact h

theorem Leads.trans {R S U : Env → Env → Prop} {a b c : Res} (h : Leads R a b) (k : Leads S b c)
    (hR : ∀ x y z, R x y → S y z → U x z) : Leads U a c := by
  cases a with
  | next e => obtain ⟨e', rfl, h⟩ := h; obtain ⟨e'', rfl, k⟩ := k; exact ⟨e'', rfl, hR _ _ _ h k⟩
  | brk n e => obtain ⟨e', rfl, h⟩ := h; obtain ⟨e'', rfl, k⟩ := k; exact ⟨e'', rfl, hR _ _ _ h k⟩
  | ret v => cases h; exact k
  | _ => trivial

theorem Leads.andThen {R S : Env → Env → Prop} {r r' : Res} {k k' : Env → Res} (h : Leads R r r')
    (hR : ∀ e e', R e e' → S e e') (hk : ∀ e e', R e e' → Leads S (k e) (k' e')) :
    Leads S (r.andThen k) (r'.andThen k') := by
  cases r with
  | next e => obtain ⟨e', rfl, h⟩ := h; exact hk _ _ h
  | brk n e => obtain ⟨e', rfl, h⟩ := h; exact ⟨e', rfl, hR _ _ h⟩
  | ret v => cases h; rfl
  | _ => trivial

theorem Leads.leave {R : Env → Env → Prop} {r r' : Res} (h : Leads R r r') : Leads R r.leave r'.leave := by
  cases r with
  | next e => obtain ⟨e', rfl, h⟩ := h; exact ⟨e', rfl, h⟩
  | brk n e => obtain ⟨e', rfl, h⟩ := h; cases n <;> exact ⟨e', rfl, h⟩
  | ret v => cases h; rfl
  | _ => trivial

theorem Leads.turn {R : Env → Env → Prop} {r r' : Res} {k k' : Env → Res} (h : Leads R r r')
    (hk : ∀ e e', R e e' → Leads R (k e) (k' e')) : Leads R (r.turn k) (r'.turn k') := by
  cases r with
  | next e => obtain ⟨e', rfl, h⟩ := h; exact hk _ _ h
  | brk n e => obtain ⟨e', rfl, h⟩ := h; cases n <;> exact ⟨e', rfl, h⟩
  | ret v => cases h; rfl
  | _ => trivial

theorem forN_leads {R : Env → Env → Prop} {b b' : Env → Res} {i : Reg} {w : Nat → Val}
    (hset : ∀ e e' v, R e e' → R (e.set i v) (e'.set i v)) (hb : ∀ e e', R e e' → Leads R (b e) (b' e')) :
    ∀ (n lo : Nat) (e e' : Env), R e e' → Leads R (forN b i w lo n e) (forN b' i w lo n e') := by
  intro n
  induction n with
  | zero => intro lo e e' h; exact ⟨_, rfl, hset _ _ _ h⟩
  | succ n ih =>
    intro lo e e' h
    rw [forN_succ, forN_succ]
    exact (hb _ _ (hset _ _ _ h)).turn fun _ _ h => ih _ _ _ h

theorem loopN_leads {R : Env → Env → Prop} {b b' : Env → Res} (hb : ∀ e e', R e e' → Leads R (b e) (b' e')) :
    ∀ (n m : Nat) (e e' : Env), n ≤ m → R e e' → Leads R (loopN b n e) (loopN b' m e') := by
  intro n
  induction n with
  | zero => intro m e e' _ _; trivial
  | succ n ih =>
    intro m e e' hm h
    obtain ⟨m, rfl⟩ : ∃ k, m = k + 1 := ⟨m - 1, by omega⟩
    rw [loopN_succ, loopN_succ]
    exact (hb _ _ h).turn fun _ _ h => ih m _ _ (Nat.le_of_succ_le_succ hm) h

/-- What `c` calls gives a value, `c'` gives it too, and has as many turns. -/
structure Ctx.Le (c c' : Ctx) : Prop where
  call : ∀ f args v, c.call f args = .ok v → c'.call f args = .ok v
  prim : c.prim = c'.prim
  turns : c.turns ≤ c'.turns

theorem Ctx.Le.rfl (c : Ctx) : c.Le c := ⟨fun _ _ _ h => h, Eq.refl _, Nat.le_refl _⟩

theorem Ctx.Le.trans {a b c : Ctx} (h : a.Le b) (k : b.Le c) : a.Le c :=
  ⟨fun f args v q => k.call f args v (h.call f args v q), h.prim.trans k.prim, Nat.le_trans h.turns k.turns⟩

theorem leads_refl (r : Res) : Leads Eq r r := (Res.Same.rfl r).leads

mutual

theorem leadsOp {c c' : Ctx} (hc : c.Le c') : ∀ (op : Op) (e : Env), Leads Eq (evalOp c op e) (evalOp c' op e)
  | .call d f args, e => by
    simp only [evalOp]
    cases h : c.call f (args.map e) with
    | ok v => rw [hc.call _ _ _ h]; exact leads_refl _
    | _ => trivial
  | .prim d f args, e => by simp only [evalOp, hc.prim]; exact leads_refl _
  | .ite r t f, e => by
    simp only [evalOp]
    split
    · exact leadsOps hc t e
    · exact leadsOps hc f e
    · trivial
  | .block b, e => by simp only [evalOp]; exact (leadsOps hc b e).leave
  | .loop b, e => by
    simp only [evalOp]
    exact loopN_leads (fun a a' q => by subst q; exact leadsOps hc b a) _ _ e e hc.turns rfl
  | .for_ z i lo hi b, e => by
    simp only [evalOp]
    split
    · split
      · exact forN_leads (fun a a' v q => by rw [q]) (fun a a' q => by subst q; exact leadsOps hc b a) _ _ e e rfl
      · trivial
    · trivial
  | .const .., e | .move .., e | .bin .., e | .un .., e | .agg .., e | .variant .., e | .get .., e
  | .isVariant .., e | .payload .., e | .len .., e | .index .., e | .setIndex .., e | .setField .., e
  | .brk .., e | .ret .., e => by simp only [evalOp]; exact leads_refl _

theorem leadsOps {c c' : Ctx} (hc : c.Le c') : ∀ (ops : List Op) (e : Env),
    Leads Eq (evalOps c ops e) (evalOps c' ops e)
  | [], e => ⟨e, rfl, rfl⟩
  | op :: ops, e => by
    rw [evalOps_cons, evalOps_cons]
    exact (leadsOp hc op e).andThen (fun _ _ q => q) fun a a' q => by subst q; exact leadsOps hc ops a

end

/-- What `x` gives in `c`, `y` gives in `c'`, as far as `T` goes. -/
def Toward (c c' : Ctx) (T : Regs) (x y : List Op) : Prop :=
  ∀ e e', Agree T e e' → Leads (Agree T) (evalOps c x e) (evalOps c' y e')

theorem Toward.lifts {c c' : Ctx} (hc : c.Le c') (T : Regs) : Lifts T (Toward c c' T) where
  same ops h e e' he := by
    have h1 := (sameOps (Ctx.Eqv.rfl c) ops T (fun r hr => allInside_names T r ops h hr) he).leads
    exact h1.trans (leadsOps hc ops e') fun _ _ _ q k => k ▸ q
  append x x' y y' h k e e' he := by
    rw [evalOps_append, evalOps_append]
    exact (h e e' he).andThen (fun _ _ q => q) k
  ite r t t' f f' tr h k e e' he := by
    rw [evalOps_one, evalOps_one]
    simp only [evalOp, ← he r tr]
    split
    · exact h e e' he
    · exact k e e' he
    · trivial
  block b b' h e e' he := by
    rw [evalOps_one, evalOps_one]; exact (h e e' he).leave
  loop b b' h e e' he := by
    rw [evalOps_one, evalOps_one]; exact loopN_leads h _ _ e e' hc.turns he
  for_ z i lo hi b b' tl th k k' h e e' he := by
    rw [evalOps_one, evalOps_one]
    simp only [evalOp, ← he lo tl, ← he hi th, k, k', and_true]
    split
    · split
      · exact forN_leads (fun a a' v q r hr => by
          by_cases x : r = i
          · subst x; rw [Env.set_same, Env.set_same]
          · rw [Env.set_ne x, Env.set_ne x, q r hr]) h _ _ e e' he
      · trivial
    · trivial

end Ruchy
