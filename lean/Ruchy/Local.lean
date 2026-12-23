import Ruchy.Kept
/-!
Two parts of a program of which neither writes what the other names may
change places, and two loops over the same numbers may be one.
-/
namespace Ruchy

/-- `F` needs only the registers of `T`, writes only those of `W`, and
always goes on to what follows, unless it gives no value. -/
structure Local (T W : Regs) (F : Env → Res) : Prop where
  sub : ∀ r, W r = true → T r = true
  keep : ∀ e e1, F e = .next e1 → ∀ r, W r = false → e1 r = e r
  dep : ∀ e e', (∀ r, T r = true → e r = e' r) →
    Rel (fun a a' => ∀ r, T r = true → a r = a' r) (fun _ _ => False) (F e) (F e')
  noret : ∀ e v, F e ≠ .ret v

theorem Local.nobrk {T W : Regs} {F : Env → Res} (h : Local T W F) (e : Env) (n : Nat) (a : Env) :
    F e ≠ .brk n a := by
  intro k
  have := h.dep e e fun _ _ => rfl
  rw [k] at this
  obtain ⟨_, _, h⟩ := this; exact h

/-- What it gives: the registers go on, or no value. -/
theorem Local.gives {T W : Regs} {F : Env → Res} (h : Local T W F) (e : Env) :
    (∃ e1, F e = .next e1) ∨ (F e).bad := by
  cases hr : F e with
  | next e1 => exact Or.inl ⟨e1, rfl⟩
  | brk n a => exact absurd hr (h.nobrk e n a)
  | ret v => exact absurd hr (h.noret e v)
  | _ => exact Or.inr trivial

theorem Res.Same.of_bad {a b : Res} (ha : a.bad) (hb : b.bad) : a.Same b := by
  cases a <;> first | exact hb | exact False.elim ha

theorem Local.swap {T W T' W' : Regs} {F G : Env → Res} (hF : Local T W F) (hG : Local T' W' G)
    (h1 : ∀ r, W r = true → T' r = false) (h2 : ∀ r, W' r = true → T r = false) (e : Env) :
    ((F e).andThen G).Same ((G e).andThen F) := by
  have nW : ∀ r, T' r = true → W r = false := fun r hr => by
    cases h : W r with
    | false => rfl
    | true => rw [h1 r h] at hr; cases hr
  have nW' : ∀ r, T r = true → W' r = false := fun r hr => by
    cases h : W' r with
    | false => rfl
    | true => rw [h2 r h] at hr; cases hr
  rcases hF.gives e with ⟨e1, hf⟩ | hf
  · have a1 : ∀ r, T' r = true → e1 r = e r := fun r hr => hF.keep e e1 hf r (nW r hr)
    have dG := hG.dep e1 e a1
    rcases hG.gives e with ⟨e2, hg⟩ | hg
    · have a2 : ∀ r, T r = true → e2 r = e r := fun r hr => hG.keep e e2 hg r (nW' r hr)
      have dF := hF.dep e2 e a2
      rcases hG.gives e1 with ⟨e3, hg1⟩ | hg1
      · rcases hF.gives e2 with ⟨e4, hf2⟩ | hf2
        · rw [hf, hg]
          show (G e1).Same (F e2)
          rw [hg1, hf2]
          rw [hg1, hg] at dG; rw [hf2, hf] at dF
          obtain ⟨_, k, dG⟩ := dG; cases k
          obtain ⟨_, k, dF⟩ := dF; cases k
          refine ⟨e4, rfl, ?_⟩
          funext r
          cases hw : W r with
          | true =>
            rw [hG.keep e1 e3 hg1 r (nW' r (hF.sub r hw)), dF r (hF.sub r hw)]
          | false =>
            rw [hF.keep e2 e4 hf2 r hw]
            cases hw' : W' r with
            | true => exact dG r (hG.sub r hw')
            | false => rw [hG.keep e1 e3 hg1 r hw', hF.keep e e1 hf r hw, hG.keep e e2 hg r hw']
        · rw [hf] at dF
          cases hr : F e2 <;> rw [hr] at dF hf2 <;> first | exact False.elim hf2 | exact False.elim dF
      · rw [hg] at dG
        cases hr : G e1 <;> rw [hr] at dG hg1 <;> first | exact False.elim hg1 | exact False.elim dG
    · have b1 : (G e1).bad := by
        rcases hG.gives e1 with ⟨e3, hg1⟩ | hg1
        · rw [hg1] at dG; obtain ⟨_, k, _⟩ := dG; rw [k] at hg; exact False.elim hg
        · exact hg1
      rw [hf]
      exact Res.Same.of_bad b1 (Res.bad_andThen hg F)
  · refine Res.Same.of_bad (Res.bad_andThen hf G) ?_
    rcases hG.gives e with ⟨e2, hg⟩ | hg
    · have a2 : ∀ r, T r = true → e2 r = e r := fun r hr => hG.keep e e2 hg r (nW' r hr)
      have dF := hF.dep e2 e a2
      rw [hg]
      show (F e2).bad
      rcases hF.gives e2 with ⟨e4, hf2⟩ | hf2
      · rw [hf2] at dF; obtain ⟨_, k, _⟩ := dF; rw [k] at hf; exact False.elim hf
      · exact hf2
    · exact Res.bad_andThen hg F

/-- `r` is written by one of `ops`. -/
def writes (ops : List Op) : Regs := fun r => !allKeep (· == r) ops

mutual

theorem Op.keeps_names (r : Reg) : ∀ (op : Op), op.names r = false → op.keeps (· == r) = true
  | .const d _, h | .move d _, h | .bin d _ _ _, h | .un d _ _, h | .call d _ _, h | .prim d _ _, h
  | .agg d _, h | .variant d _ _, h | .get d _ _, h | .isVariant d _ _, h | .payload d _ _ _, h
  | .len d _, h | .index d _ _, h | .setIndex d _ _ _, h | .setField d _ _ _, h => by
    simp only [Op.names, Bool.or_eq_false_iff, beq_eq_false_iff_ne] at h
    simp only [Op.keeps, Bool.not_eq_true', beq_eq_false_iff_ne]
    intro k; subst k; simp_all
  | .ite _ t f, h => by
    simp only [Op.names, Bool.or_eq_false_iff] at h
    simp [Op.keeps, allKeep_names r t h.1.2, allKeep_names r f h.2]
  | .block b, h | .loop b, h => by simpa [Op.keeps] using allKeep_names r b h
  | .for_ _ i _ _ b, h => by
    simp only [Op.names, Bool.or_eq_false_iff, beq_eq_false_iff_ne] at h
    have : (i == r) = false := by simp; exact fun k => h.1.1.1 k.symm
    simp [Op.keeps, this, allKeep_names r b h.2]
  | .brk _, _ | .ret _, _ => rfl

theorem allKeep_names (r : Reg) : ∀ (ops : List Op), nameAll r ops = false → allKeep (· == r) ops = true
  | [], _ => rfl
  | op :: ops, h => by
    simp only [nameAll, Bool.or_eq_false_iff] at h
    simp [allKeep, op.keeps_names r h.1, allKeep_names r ops h.2]

end

theorem writes_named {ops : List Op} {r : Reg} (h : writes ops r = true) : nameAll r ops = true := by
  cases k : nameAll r ops with
  | true => rfl
  | false => simp [writes, allKeep_names r ops k] at h

theorem Rel.no_brk {R Q Q' : Env → Env → Prop} {r r' : Res} {x : Bool} (h : Rel R Q r r')
    (hs : r.Stays x 0) : Rel R Q' r r' := by
  cases r with
  | brk n e => exact absurd hs (Nat.not_lt_zero _)
  | _ => exact h

/-- Operations without a `ret` or a `break` out of them. -/
theorem local_ops (c : Ctx) {ops : List Op} (hs : allStay false 0 ops = true) :
    Local (nameAll · ops) (writes ops) (evalOps c ops) where
  sub _ := writes_named
  keep e e1 h r hr := by
    have := keptOps c ops (p := (· == r)) (by simpa [writes] using hr) e
    rw [h] at this; exact this r (by simp)
  dep e e' h := by
    exact (sameOps (Ctx.Eqv.rfl c) ops _ (fun _ h => h) h).no_brk (staysOps c ops 0 hs e)
  noret e v h := by
    have := staysOps c ops 0 hs e
    rw [h] at this; cases this

theorem Local.turn {T W : Regs} {F : Env → Res} (h : Local T W F) (e : Env) (k : Env → Res) :
    (F e).turn k = (F e).andThen k := by
  rcases h.gives e with ⟨e1, hf⟩ | hf
  · rw [hf]; rfl
  · cases hr : F e <;> rw [hr] at hf <;> first | rfl | exact False.elim hf

theorem Res.bad_ne_ret {r : Res} (h : r.bad) (v : Val) : r ≠ .ret v := by
  intro k; rw [k] at h; exact h

theorem Local.loop {T W : Regs} {F : Env → Res} (h : Local T W F) {j : Reg} (hj : W j = false)
    {w : Nat → Val} (lo n : Nat) : Local (T.add j) (W.add j) (forN F j w lo n) where
  sub r hr := by
    by_cases k : r = j
    · simp [Regs.add, k]
    · simp only [Regs.add, Bool.or_eq_true, beq_iff_eq, k, false_or] at hr ⊢; exact h.sub r hr
  keep e e1 he r hr := by
    simp only [Regs.add, Bool.or_eq_false_iff, beq_eq_false_iff_ne] at hr
    have : (forN F j w lo n e).Kept (· == r) e := by
      refine forN_kept (by simp; exact fun k => hr.1 k.symm) (fun e => ?_) n lo e
      cases hf : F e with
      | next a => intro x hx; simp at hx; subst hx; exact h.keep e a hf _ hr.2
      | brk m a => exact absurd hf (h.nobrk e m a)
      | _ => trivial
    rw [he] at this; exact this r (by simp)
  dep e e' he := by
    refine forN_rel (fun _ _ k => k.elim) (fun a a' v k r hr => ?_) (fun a a' k => ?_) n lo e e' he
    · by_cases hrj : r = j
      · subst hrj; rw [Env.set_same, Env.set_same]
      · rw [Env.set_ne hrj, Env.set_ne hrj, k r hr]
    · have d := h.dep a a' fun r hr => k r (T.sub_add j r hr)
      cases hf : F a with
      | next b =>
        rw [hf] at d; obtain ⟨b', hb, d⟩ := d
        refine ⟨b', hb, fun r hr => ?_⟩
        by_cases hrj : r = j
        · subst hrj
          rw [h.keep a b hf r hj, h.keep a' b' hb r hj]; exact k r hr
        · simp only [Regs.add, Bool.or_eq_true, beq_iff_eq, hrj, false_or] at hr; exact d r hr
      | brk m b => exact absurd hf (h.nobrk a m b)
      | ret v => exact absurd hf (h.noret a v)
      | _ => rw [hf] at d; exact d
  noret := by
    intro e
    induction n generalizing lo e with
    | zero => intro v k; cases k
    | succ n ih =>
      intro v
      rw [forN_succ, h.turn]
      rcases h.gives (e.set j (w lo)) with ⟨e1, hf⟩ | hf
      · rw [hf]; exact ih (lo + 1) e1 v
      · exact Res.bad_ne_ret (Res.bad_andThen hf _) v

theorem Env.set_self (e : Env) (d : Reg) : e.set d (e d) = e := by
  funext r; by_cases h : r = d
  · subst h; rw [Env.set_same]
  · rw [Env.set_ne h]

theorem Res.Same.andThen {a b : Res} {k l : Env → Res} (h : a.Same b)
    (hk : ∀ e, (k e).Same (l e)) : (a.andThen k).Same (b.andThen l) :=
  Rel.andThen h fun e e' he => by subst he; exact hk e

end Ruchy
