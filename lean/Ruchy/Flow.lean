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

mutual

theorem Op.keeps_on {p q W : Regs} (h : ∀ r, W r = true → p r = q r) :
    ∀ (op : Op), op.keeps (fun r => !W r) = true → op.keeps p = op.keeps q
  | .const d _, k | .move d _, k | .bin d _ _ _, k | .un d _ _, k | .call d _ _, k | .prim d _ _, k
  | .agg d _, k | .variant d _ _, k | .get d _ _, k | .isVariant d _ _, k | .payload d _ _ _, k
  | .len d _, k | .index d _ _, k | .setIndex d _ _ _, k | .setField d _ _ _, k => by
    simp only [Op.keeps, Bool.not_not] at k ⊢; rw [h d k]
  | .ite _ t f, k => by
    simp only [Op.keeps, Bool.and_eq_true] at k ⊢; rw [allKeep_on h t k.1, allKeep_on h f k.2]
  | .block b, k | .loop b, k => by simp only [Op.keeps] at k ⊢; exact allKeep_on h b k
  | .for_ _ i _ _ b, k => by
    simp only [Op.keeps, Bool.and_eq_true, Bool.not_not] at k ⊢; rw [h i k.1, allKeep_on h b k.2]
  | .brk _, _ | .ret _, _ => rfl

/-- What an operation keeps depends on the registers it writes only. -/
theorem allKeep_on {p q W : Regs} (h : ∀ r, W r = true → p r = q r) :
    ∀ (ops : List Op), allKeep (fun r => !W r) ops = true → allKeep p ops = allKeep q ops
  | [], _ => rfl
  | op :: ops, k => by
    simp only [allKeep, Bool.and_eq_true] at k ⊢; rw [op.keeps_on h k.1, allKeep_on h ops k.2]

end

mutual

theorem Op.keeps_none : ∀ (op : Op), op.keeps (fun _ => !true) = true
  | .const .. | .move .. | .bin .. | .un .. | .call .. | .prim .. | .agg .. | .variant .. | .get ..
  | .isVariant .. | .payload .. | .len .. | .index .. | .setIndex .. | .setField .. | .brk .. | .ret .. => rfl
  | .ite _ t f => by simp only [Op.keeps, Bool.and_eq_true]; exact ⟨keeps_none t, keeps_none f⟩
  | .block b | .loop b => by simp only [Op.keeps]; exact keeps_none b
  | .for_ _ _ _ _ b => by simp only [Op.keeps, Bool.and_eq_true]; exact ⟨rfl, keeps_none b⟩

theorem keeps_none : ∀ (ops : List Op), allKeep (fun _ => !true) ops = true
  | [] => rfl
  | op :: ops => by simp only [allKeep, Bool.and_eq_true]; exact ⟨op.keeps_none, keeps_none ops⟩

end

/-- A renaming that calls no register as it calls one of `W`, where `b`
writes those of `W` only. -/
theorem keeps_in {f : Reg → Reg} {W : Regs} (hf : ∀ d r, W d = true → f r = f d → r = d) {i hi : Reg}
    {b : List Op} (hw : allKeep (fun r => !W r) b = true) :
    allKeep (fun r => r == f i || r == f hi) (mapAll f b) = allKeep (fun r => r == i || r == hi) b := by
  rw [allKeep_map]
  refine allKeep_on (W := W) (fun r hr => ?_) b hw
  have h : ∀ a, (f r == f a) = (r == a) := by
    intro a
    by_cases h : r = a
    · simp [h]
    · have : f r ≠ f a := fun k => h (hf r a hr k.symm).symm
      rw [beq_eq_false_iff_ne.mpr this, beq_eq_false_iff_ne.mpr h]
  rw [h, h]

mutual

theorem flowOp {c c' : Ctx} (hc : c.Eqv c') {f : Reg → Reg} {W : Regs} (hf : ∀ d r, W d = true → f r = f d → r = d) :
    ∀ (op : Op) (S S' : Regs), op.keeps (fun r => !W r) = true → op.flow S = some S' → ∀ e e', Sim S f e e' →
      Rel (Sim S' f) (Sim S f) (evalOp c op e) (evalOp c' (op.map f) e')
  | .const d v, S, S', hw, hs, e, e', h => by
    simp only [Op.flow, Option.some.injEq] at hs; subst hs
    exact Rel.into_next (h.set (fun r => hf d r (by simpa [Op.keeps] using hw)) v)
  | .move d a, S, S', hw, hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [evalOp, Op.map, h a ha]; exact Rel.into_next (h.set (fun r => hf d r (by simpa [Op.keeps] using hw)) _)
    · cases hs
  | .un d op a, S, S', hw, hs, e, e', h | .get d a i, S, S', hw, hs, e, e', h
  | .isVariant d a t, S, S', hw, hs, e, e', h | .payload d a t i, S, S', hw, hs, e, e', h
  | .len d a, S, S', hw, hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [evalOp, Op.map, h a ha]; exact (Out.Eqv.rfl _).into (fun r => hf d r (by simpa [Op.keeps] using hw)) h
    · cases hs
  | .bin d op a b, S, S', hw, hs, e, e', h | .index d a b, S, S', hw, hs, e, e', h
  | .setField d a i b, S, S', hw, hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [Bool.and_eq_true] at ha
      simp only [evalOp, Op.map, h a ha.1, h b ha.2]; exact (Out.Eqv.rfl _).into (fun r => hf d r (by simpa [Op.keeps] using hw)) h
    · cases hs
  | .setIndex d a i v, S, S', hw, hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [Bool.and_eq_true] at ha
      simp only [evalOp, Op.map, h a ha.1.1, h i ha.1.2, h v ha.2]; exact (Out.Eqv.rfl _).into (fun r => hf d r (by simpa [Op.keeps] using hw)) h
    · cases hs
  | .call d g args, S, S', hw, hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [evalOp, Op.map, h.args ha]; exact (hc.call _ _).into (fun r => hf d r (by simpa [Op.keeps] using hw)) h
    · cases hs
  | .prim d g args, S, S', hw, hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [evalOp, Op.map, h.args ha, hc.prim]; exact (Out.Eqv.rfl _).into (fun r => hf d r (by simpa [Op.keeps] using hw)) h
    · cases hs
  | .agg d args, S, S', hw, hs, e, e', h | .variant d t args, S, S', hw, hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [Option.some.injEq] at hs; subst hs
      simp only [evalOp, Op.map, h.args ha]; exact Rel.into_next (h.set (fun r => hf d r (by simpa [Op.keeps] using hw)) _)
    · cases hs
  | .ite r t u, S, S', hw, hs, e, e', h => by
    simp only [Op.keeps, Bool.and_eq_true] at hw
    simp only [Op.flow] at hs
    split at hs
    · rename_i hr
      split at hs
      · rename_i a b ha hb
        simp only [Option.some.injEq] at hs; subst hs
        simp only [evalOp, Op.map, ← h r hr]
        split
        · exact (flowIn hc hf t S a hw.1 ha e e' h).mono
            (fun _ _ k => k.weaken fun r hr => by simp at hr; exact hr.1) fun _ _ k => k
        · exact (flowIn hc hf u S b hw.2 hb e e' h).mono
            (fun _ _ k => k.weaken fun r hr => by simp at hr; exact hr.2) fun _ _ k => k
        · trivial
      · cases hs
    · cases hs
  | .block b, S, S', hw, hs, e, e', h => by
    simp only [Op.flow, Option.map_eq_some_iff] at hs
    obtain ⟨S1, h1, rfl⟩ := hs
    exact ((flowIn hc hf b S S1 (by simpa [Op.keeps] using hw) h1 e e' h).mono
      (fun _ _ k => k.weaken (flowAll_grows b S S1 h1)) fun _ _ k => k).leave
  | .loop b, S, S', hw, hs, e, e', h => by
    simp only [Op.flow, Option.map_eq_some_iff] at hs
    obtain ⟨S1, h1, rfl⟩ := hs
    simp only [evalOp, Op.map, hc.turns]
    exact loopN_rel (fun _ _ k => k) (fun e e' h => (flowIn hc hf b S S1 (by simpa [Op.keeps] using hw) h1 e e' h).mono
      (fun _ _ k => k.weaken (flowAll_grows b S S1 h1)) fun _ _ k => k) _ e e' h
  | .for_ z i lo hi b, S, S', hw, hs, e, e', h => by
    have hw : W i = true ∧ allKeep (fun r => !W r) b = true := by simpa [Op.keeps] using hw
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
          rw [keeps_in hf hw.2, show (f i ≠ f hi ↔ i ≠ hi) from
            ⟨fun k j => k (by rw [j]), fun k j => k (hf i hi hw.1 j.symm).symm⟩]
        by_cases hk : (i ≠ hi ∧ allKeep (fun r => r == i || r == hi) b = true)
        · rw [ite_eq_left hk, ite_eq_left (hcond.mpr hk)]
          have hloop : ∀ n lo (e e' : Env), Sim S f e e' →
              Rel (Sim (S.add i) f) (Sim S f) (forN (evalOps c b) i w lo n e)
                (forN (evalOps c' (mapAll f b)) (f i) w lo n e') := by
            intro n lo e e' h
            rw [← forN_start _ i (.nat 0), ← forN_start _ (f i) (.nat 0)]
            refine (forN_rel (R := Sim (S.add i) f) (Q := Sim (S.add i) f) (fun _ _ k => k)
              (fun _ _ v k => (k.set (fun r => hf i r hw.1) v).weaken ((S.add i).sub_add i))
              (fun a a' k => (flowIn hc hf b (S.add i) S1 hw.2 h1 a a' k).mono
                (fun _ _ k => k.weaken (flowAll_grows b _ S1 h1)) fun _ _ k => k)
              n lo _ _ (h.set (fun r => hf i r hw.1) _)).mono (fun _ _ k => k) fun _ _ k => k.weaken (S.sub_add i)
          exact hloop _ _ e e' h
        · rw [ite_eq_right hk, ite_eq_right (fun k => hk (hcond.mp k))]; trivial
      · trivial
    · cases hs
  | .brk n, S, S', hw, hs, e, e', h => ⟨e', Eq.refl _, h⟩
  | .ret a, S, S', hw, hs, e, e', h => by
    simp only [Op.flow] at hs
    split at hs
    · rename_i ha; simp only [evalOp, Op.map, Rel, h a ha]
    · cases hs

theorem flowIn {c c' : Ctx} (hc : c.Eqv c') {f : Reg → Reg} {W : Regs} (hf : ∀ d r, W d = true → f r = f d → r = d) :
    ∀ (ops : List Op) (S S' : Regs), allKeep (fun r => !W r) ops = true → flowAll S ops = some S' → ∀ e e', Sim S f e e' →
      Rel (Sim S' f) (Sim S f) (evalOps c ops e) (evalOps c' (mapAll f ops) e')
  | [], S, S', hw, hs, e, e', h => by
    simp only [flowAll, Option.some.injEq] at hs; subst hs
    exact Rel.into_next h
  | op :: ops, S, S', hw, hs, e, e', h => by
    simp only [allKeep, Bool.and_eq_true] at hw
    simp only [flowAll] at hs
    split at hs
    · rename_i S1 h1
      rw [mapAll, evalOps_cons, evalOps_cons]
      refine (flowOp hc hf op S S1 hw.1 h1 e e' h).andThen fun a a' k => ?_
      exact (flowIn hc hf ops S1 S' hw.2 hs a a' k).mono (fun _ _ k => k)
        fun _ _ k => k.weaken (op.flow_grows S S1 h1)
    · cases hs

end

/-- The same where `f` calls no two registers the same. -/
theorem flowOps {c c' : Ctx} (hc : c.Eqv c') {f : Reg → Reg} (hf : ∀ a b, f a = f b → a = b)
    (ops : List Op) (S S' : Regs) (hs : flowAll S ops = some S') (e e' : Env) (h : Sim S f e e') :
    Rel (Sim S' f) (Sim S f) (evalOps c ops e) (evalOps c' (mapAll f ops) e') :=
  flowIn (W := fun _ => true) hc (fun d r _ k => hf r d k) ops S S' (keeps_none ops) hs e e' h

end Ruchy
