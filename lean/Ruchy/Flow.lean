import Ruchy.Regs
/-!
A run gives the same with its registers renamed, and needs of the registers
only those that `flowAll` finds read before they are written.
-/
namespace Ruchy

theorem Rel.into_next {R Q : Env → Env → Prop} {e e' : Env} (h : R e e') :
    Rel R Q (.next e) (.next e') := ⟨e', Eq.refl _, h⟩

mutual

theorem Op.flow_grows : ∀ (op : Op) (S S' : Regs), op.flow S = some S' → ∀ r, S r = true → S' r = true
  | .const d _, S, S', h, r, hr => by
    simp only [Op.flow, Option.some.injEq] at h; subst h; exact S.sub_add d r hr
  | .move d _, S, S', h, r, hr | .un d _ _, S, S', h, r, hr | .get d _ _, S, S', h, r, hr
  | .isVariant d _ _, S, S', h, r, hr | .payload d _ _ _, S, S', h, r, hr | .len d _, S, S', h, r, hr
  | .bin d _ _ _, S, S', h, r, hr | .index d _ _, S, S', h, r, hr | .setField d _ _ _, S, S', h, r, hr
  | .setIndex d _ _ _, S, S', h, r, hr | .call d _ _, S, S', h, r, hr | .prim d _ _, S, S', h, r, hr
  | .agg d _, S, S', h, r, hr | .variant d _ _, S, S', h, r, hr => by
    simp only [Op.flow] at h
    split at h
    · simp only [Option.some.injEq] at h; subst h; exact S.sub_add d r hr
    · cases h
  | .ite c t f, S, S', h, r, hr => by
    simp only [Op.flow] at h
    split at h
    · split at h
      · rename_i a b ha hb
        simp only [Option.some.injEq] at h; subst h
        simp [flowAll_grows t S a ha r hr, flowAll_grows f S b hb r hr]
      · cases h
    · cases h
  | .block b, S, S', h, r, hr | .loop b, S, S', h, r, hr => by
    simp only [Op.flow, Option.map_eq_some_iff] at h
    obtain ⟨_, _, rfl⟩ := h; exact hr
  | .for_ _ i _ _ b, S, S', h, r, hr => by
    simp only [Op.flow] at h
    split at h
    · simp only [Option.map_eq_some_iff] at h
      obtain ⟨_, _, rfl⟩ := h; exact S.sub_add i r hr
    · cases h
  | .brk _, S, S', h, r, _ => by simp only [Op.flow, Option.some.injEq] at h; subst h; rfl
  | .ret _, S, S', h, r, _ => by
    simp only [Op.flow] at h
    split at h
    · simp only [Option.some.injEq] at h; subst h; rfl
    · cases h

theorem flowAll_grows : ∀ (ops : List Op) (S S' : Regs), flowAll S ops = some S' → ∀ r, S r = true → S' r = true
  | [], S, S', h, r, hr => by simp only [flowAll, Option.some.injEq] at h; subst h; exact hr
  | op :: ops, S, S', h, r, hr => by
    simp only [flowAll] at h
    split at h
    · rename_i S1 h1; exact flowAll_grows ops S1 S' h r (op.flow_grows S S1 h1 r hr)
    · cases h

end

theorem keeps_inj {f : Reg → Reg} (hf : ∀ a b, f a = f b → a = b) (i hi : Reg) (b : List Op) :
    allKeep (fun r => r == f i || r == f hi) (mapAll f b) = allKeep (fun r => r == i || r == hi) b := by
  rw [allKeep_map]
  congr 1; funext r
  have h : ∀ a, (f r == f a) = (r == a) := by
    intro a
    by_cases h : r = a
    · simp [h]
    · have : f r ≠ f a := fun k => h (hf _ _ k)
      rw [beq_eq_false_iff_ne.mpr this, beq_eq_false_iff_ne.mpr h]
  rw [h, h]

mutual

theorem flowOp {c c' : Ctx} (hc : c.Eqv c') {f : Reg → Reg} (hf : ∀ a b, f a = f b → a = b) :
    ∀ (op : Op) (S S' : Regs), op.flow S = some S' → ∀ e e', Sim S f e e' →
      Rel (Sim S' f) (Sim S f) (evalOp c op e) (evalOp c' (op.map f) e')
  | .const d v, S, S', hs, e, e', h => by
    simp only [Op.flow, Option.some.injEq] at hs; subst hs
    exact Rel.into_next (h.set hf d v)
  | .move d a, S, S', hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [evalOp, Op.map, h a ha]; exact Rel.into_next (h.set hf d _)
    · cases hs
  | .un d op a, S, S', hs, e, e', h | .get d a i, S, S', hs, e, e', h
  | .isVariant d a t, S, S', hs, e, e', h | .payload d a t i, S, S', hs, e, e', h
  | .len d a, S, S', hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [evalOp, Op.map, h a ha]; exact (Out.Eqv.rfl _).into hf h d
    · cases hs
  | .bin d op a b, S, S', hs, e, e', h | .index d a b, S, S', hs, e, e', h
  | .setField d a i b, S, S', hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [Bool.and_eq_true] at ha
      simp only [evalOp, Op.map, h a ha.1, h b ha.2]; exact (Out.Eqv.rfl _).into hf h d
    · cases hs
  | .setIndex d a i v, S, S', hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [Bool.and_eq_true] at ha
      simp only [evalOp, Op.map, h a ha.1.1, h i ha.1.2, h v ha.2]; exact (Out.Eqv.rfl _).into hf h d
    · cases hs
  | .call d g args, S, S', hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [evalOp, Op.map, h.args ha]; exact (hc.call _ _).into hf h d
    · cases hs
  | .prim d g args, S, S', hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [evalOp, Op.map, h.args ha, hc.prim]; exact (Out.Eqv.rfl _).into hf h d
    · cases hs
  | .agg d args, S, S', hs, e, e', h | .variant d t args, S, S', hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [evalOp, Op.map, h.args ha]; exact Rel.into_next (h.set hf d _)
    · cases hs
  | .ite r t u, S, S', hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i hr
      split at hs
      · rename_i a b ha hb
        simp only [Option.some.injEq] at hs; subst hs
        simp only [evalOp, Op.map, ← h r hr]
        split
        · exact (flowOps hc hf t S a ha e e' h).mono
            (fun _ _ k => k.weaken fun r hr => by simp at hr; exact hr.1) fun _ _ k => k
        · exact (flowOps hc hf u S b hb e e' h).mono
            (fun _ _ k => k.weaken fun r hr => by simp at hr; exact hr.2) fun _ _ k => k
        · trivial
      · cases hs
    · cases hs
  | .block b, S, S', hs, e, e', h => by
    simp only [Op.flow, Option.map_eq_some_iff] at hs
    obtain ⟨S1, h1, rfl⟩ := hs
    exact ((flowOps hc hf b S S1 h1 e e' h).mono
      (fun _ _ k => k.weaken (flowAll_grows b S S1 h1)) fun _ _ k => k).leave
  | .loop b, S, S', hs, e, e', h => by
    simp only [Op.flow, Option.map_eq_some_iff] at hs
    obtain ⟨S1, h1, rfl⟩ := hs
    simp only [evalOp, Op.map, hc.turns]
    exact loopN_rel (fun _ _ k => k) (fun e e' h => (flowOps hc hf b S S1 h1 e e' h).mono
      (fun _ _ k => k.weaken (flowAll_grows b S S1 h1)) fun _ _ k => k) _ e e' h
  | .for_ z i lo hi b, S, S', hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i hr
      simp only [Bool.and_eq_true] at hr
      simp only [Option.map_eq_some_iff] at hs
      obtain ⟨S1, h1, rfl⟩ := hs
      simp only [evalOp, Op.map, ← h lo hr.1, ← h hi hr.2]
      split
      · rename_i l n w ht
        have hcond : (f i ≠ f hi ∧ allKeep (fun r => r == f i || r == f hi) (mapAll f b) = true) ↔
            (i ≠ hi ∧ allKeep (fun r => r == i || r == hi) b = true) := by
          rw [keeps_inj hf, show (f i ≠ f hi ↔ i ≠ hi) from
            ⟨fun k j => k (by rw [j]), fun k j => k (hf _ _ j)⟩]
        by_cases hk : (i ≠ hi ∧ allKeep (fun r => r == i || r == hi) b = true)
        · rw [ite_eq_left hk, ite_eq_left (hcond.mpr hk)]
          have hloop : ∀ n lo (e e' : Env), Sim S f e e' →
              Rel (Sim (S.add i) f) (Sim S f) (forN (evalOps c b) i w lo n e)
                (forN (evalOps c' (mapAll f b)) (f i) w lo n e') := by
            intro n lo e e' h
            rw [← forN_start _ i (.nat 0), ← forN_start _ (f i) (.nat 0)]
            refine (forN_rel (R := Sim (S.add i) f) (Q := Sim (S.add i) f) (fun _ _ k => k)
              (fun _ _ v k => (k.set hf i v).weaken ((S.add i).sub_add i))
              (fun a a' k => (flowOps hc hf b (S.add i) S1 h1 a a' k).mono
                (fun _ _ k => k.weaken (flowAll_grows b _ S1 h1)) fun _ _ k => k)
              n lo _ _ (h.set hf i _)).mono (fun _ _ k => k) fun _ _ k => k.weaken (S.sub_add i)
          exact hloop _ _ e e' h
        · rw [ite_eq_right hk, ite_eq_right (fun k => hk (hcond.mp k))]; trivial
      · trivial
    · cases hs
  | .brk n, S, S', hs, e, e', h => ⟨e', Eq.refl _, h⟩
  | .ret a, S, S', hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [evalOp, Op.map, Rel, h a ha]
    · cases hs

theorem flowOps {c c' : Ctx} (hc : c.Eqv c') {f : Reg → Reg} (hf : ∀ a b, f a = f b → a = b) :
    ∀ (ops : List Op) (S S' : Regs), flowAll S ops = some S' → ∀ e e', Sim S f e e' →
      Rel (Sim S' f) (Sim S f) (evalOps c ops e) (evalOps c' (mapAll f ops) e')
  | [], S, S', hs, e, e', h => by
    simp only [flowAll, Option.some.injEq] at hs; subst hs
    exact Rel.into_next h
  | op :: ops, S, S', hs, e, e', h => by
    simp only [flowAll] at hs
    split at hs
    · rename_i S1 h1
      rw [mapAll, evalOps_cons, evalOps_cons]
      refine (flowOp hc hf op S S1 h1 e e' h).andThen fun a a' k => ?_
      exact (flowOps hc hf ops S1 S' hs a a' k).mono (fun _ _ k => k)
        fun _ _ k => k.weaken (op.flow_grows S S1 h1)
    · cases hs

end

end Ruchy
