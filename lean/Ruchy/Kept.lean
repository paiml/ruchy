import Ruchy.Swap
/-!
What a run leaves as it was, and that it cannot leave its place early.
-/
namespace Ruchy

mutual

/-- No `break` leaves more than `n` blocks and loops, and if not `x` nothing
returns. -/
def Op.stays (x : Bool) (n : Nat) : Op → Bool
  | .ite _ t f => allStay x n t && allStay x n f
  | .block b | .loop b | .for_ _ _ _ _ b => allStay x (n + 1) b
  | .brk k => k < n
  | .ret _ => x
  | _ => true

def allStay (x : Bool) (n : Nat) : List Op → Bool
  | [] => true
  | op :: ops => op.stays x n && allStay x n ops

end

mutual

theorem Op.stays_succ {x : Bool} : ∀ (op : Op) (n : Nat), op.stays x n = true → op.stays x (n + 1) = true
  | .ite _ t f, n, h => by
    simp only [Op.stays, Bool.and_eq_true] at h ⊢; exact ⟨allStay_succ t n h.1, allStay_succ f n h.2⟩
  | .block b, n, h | .loop b, n, h | .for_ _ _ _ _ b, n, h => by
    simp only [Op.stays] at h ⊢; exact allStay_succ b (n + 1) h
  | .brk m, n, h => by
    simp only [Op.stays, decide_eq_true_eq] at h ⊢; exact Nat.lt_succ_of_lt h
  | .ret _, _, h => h
  | .const .., _, _ | .move .., _, _ | .bin .., _, _ | .un .., _, _ | .call .., _, _ | .prim .., _, _
  | .agg .., _, _ | .variant .., _, _ | .get .., _, _ | .isVariant .., _, _ | .payload .., _, _
  | .len .., _, _ | .index .., _, _ | .setIndex .., _, _ | .setField .., _, _ => rfl

/-- What stays inside `n` things that a `break` can leave stays inside more. -/
theorem allStay_succ {x : Bool} : ∀ (ops : List Op) (n : Nat), allStay x n ops = true → allStay x (n + 1) ops = true
  | [], _, _ => rfl
  | op :: ops, n, h => by
    simp only [allStay, Bool.and_eq_true] at h ⊢; exact ⟨op.stays_succ n h.1, allStay_succ ops n h.2⟩

end

/-- If the run goes on, the registers of `p` are as in `e`. -/
def Res.Kept (p : Reg → Bool) (e : Env) : Res → Prop
  | .next e' | .brk _ e' => ∀ r, p r = true → e' r = e r
  | _ => True

/-- A `break` leaves at most `n` blocks and loops; a `ret` only if `x`. -/
def Res.Stays (x : Bool) (n : Nat) : Res → Prop
  | .brk k _ => k < n
  | .ret _ => x = true
  | _ => True

theorem Env.set_kept {p : Reg → Bool} {e : Env} {d : Reg} {v : Val} (hd : p d = false) :
    ∀ r, p r = true → (e.set d v) r = e r := by
  intro r hr
  have : r ≠ d := by intro h; simp [h, hd] at hr
  simp [Env.set, this]

theorem Out.into_kept {p : Reg → Bool} {e : Env} {d : Reg} (o : Out) (hd : p d = false) :
    (o.into d e).Kept p e := by
  cases o <;> simp only [Out.into, Res.Kept]
  exact Env.set_kept hd

theorem Res.Kept.trans {p : Reg → Bool} {e e' : Env} {r : Res}
    (h : ∀ r, p r = true → e' r = e r) (hr : r.Kept p e') : r.Kept p e := by
  cases r <;> simp_all [Res.Kept]

theorem Res.Kept.leave {p : Reg → Bool} {e : Env} {r : Res} (h : r.Kept p e) : r.leave.Kept p e := by
  cases r with
  | brk k e' => cases k <;> simp_all [Res.Kept, Res.leave]
  | _ => simp_all [Res.Kept, Res.leave]

theorem forN_kept {p : Reg → Bool} {b : Env → Res} {i : Reg} {w : Nat → Val} (hi : p i = false)
    (hb : ∀ e, (b e).Kept p e) : ∀ (n lo : Nat) (e : Env), (forN b i w lo n e).Kept p e := by
  intro n
  induction n with
  | zero => intro lo e; exact Env.set_kept hi
  | succ n ih =>
    intro lo e
    have := (hb (e.set i (w lo))).trans (Env.set_kept hi)
    simp only [forN]
    revert this
    cases b (e.set i (w lo)) <;> intro this
    · exact (ih _ _).trans this
    all_goals exact Res.Kept.leave this

theorem loopN_kept {p : Reg → Bool} {b : Env → Res} (hb : ∀ e, (b e).Kept p e) :
    ∀ (n : Nat) (e : Env), (loopN b n e).Kept p e := by
  intro n
  induction n with
  | zero => intro e; simp [loopN, Res.Kept]
  | succ n ih =>
    intro e
    have := hb e
    simp only [loopN]
    revert this
    cases b e <;> intro this
    · exact (ih _).trans this
    all_goals exact Res.Kept.leave this

mutual

theorem keptOp (c : Ctx) {p : Reg → Bool} : ∀ (op : Op), op.keeps p = true → ∀ e, (evalOp c op e).Kept p e
  | .const _ _, h, e | .move _ _, h, e | .agg _ _, h, e | .variant _ _ _, h, e => by
    simp only [Op.keeps, Bool.not_eq_true'] at h; exact Env.set_kept h
  | .bin _ _ _ _, h, e | .un _ _ _, h, e | .call _ _ _, h, e | .prim _ _ _, h, e
  | .get _ _ _, h, e | .isVariant _ _ _, h, e | .payload _ _ _ _, h, e | .len _ _, h, e
  | .index _ _ _, h, e | .setIndex _ _ _ _, h, e | .setField _ _ _ _, h, e => by
    simp only [Op.keeps, Bool.not_eq_true'] at h; exact Out.into_kept _ h
  | .ite _ t f, h, e => by
    simp only [Op.keeps, Bool.and_eq_true] at h
    simp only [evalOp]
    split
    · exact keptOps c t h.1 e
    · exact keptOps c f h.2 e
    · simp [Res.Kept]
  | .block b, h, e => (keptOps c b h e).leave
  | .loop b, h, e => loopN_kept (keptOps c b h) _ e
  | .for_ _ i lo hi b, h, e => by
    simp only [Op.keeps, Bool.and_eq_true, Bool.not_eq_true'] at h
    simp only [evalOp]
    split
    · split
      · exact forN_kept h.1 (keptOps c b h.2) _ _ e
      · simp [Res.Kept]
    · simp [Res.Kept]
  | .brk _, _, e => fun _ _ => rfl
  | .ret _, _, e => by simp [evalOp, Res.Kept]

theorem keptOps (c : Ctx) {p : Reg → Bool} : ∀ (ops : List Op), allKeep p ops = true → ∀ e, (evalOps c ops e).Kept p e
  | [], _, e => by simp [evalOps, Res.Kept]
  | op :: ops, h, e => by
    simp only [allKeep, Bool.and_eq_true] at h
    have := keptOp c op h.1 e
    rw [evalOps_cons]
    revert this
    cases evalOp c op e <;> intro this
    · exact (keptOps c ops h.2 _).trans this
    all_goals exact this

end

theorem Out.into_stays {x : Bool} {n : Nat} {e : Env} {d : Reg} (o : Out) : (o.into d e).Stays x n := by
  cases o <;> simp [Out.into, Res.Stays]

theorem Res.Stays.leave {x : Bool} {n : Nat} {r : Res} (h : r.Stays x (n + 1)) : r.leave.Stays x n := by
  cases r with
  | brk k e' => cases k <;> simp_all [Res.Stays, Res.leave]
  | _ => simp_all [Res.Stays, Res.leave]

theorem forN_stays {x : Bool} {m : Nat} {b : Env → Res} {i : Reg} {w : Nat → Val} (hb : ∀ e, (b e).Stays x (m + 1)) :
    ∀ (n lo : Nat) (e : Env), (forN b i w lo n e).Stays x m := by
  intro n
  induction n with
  | zero => intro lo e; simp [forN, Res.Stays]
  | succ n ih =>
    intro lo e
    have := hb (e.set i (w lo))
    simp only [forN]
    revert this
    cases b (e.set i (w lo)) <;> intro this
    · exact ih _ _
    all_goals exact Res.Stays.leave this

theorem loopN_stays {x : Bool} {m : Nat} {b : Env → Res} (hb : ∀ e, (b e).Stays x (m + 1)) :
    ∀ (n : Nat) (e : Env), (loopN b n e).Stays x m := by
  intro n
  induction n with
  | zero => intro e; simp [loopN, Res.Stays]
  | succ n ih =>
    intro e
    have := hb e
    simp only [loopN]
    revert this
    cases b e <;> intro this
    · exact ih _
    all_goals exact Res.Stays.leave this

mutual

theorem staysOp (c : Ctx) {x : Bool} : ∀ (op : Op) (n : Nat), op.stays x n = true → ∀ e, (evalOp c op e).Stays x n
  | .const _ _, n, _, e | .move _ _, n, _, e | .agg _ _, n, _, e | .variant _ _ _, n, _, e => by simp [evalOp, Res.Stays]
  | .ret _, n, h, e => by simpa [Op.stays, evalOp, Res.Stays] using h
  | .bin _ _ _ _, n, _, e | .un _ _ _, n, _, e | .call _ _ _, n, _, e | .prim _ _ _, n, _, e
  | .get _ _ _, n, _, e | .isVariant _ _ _, n, _, e | .payload _ _ _ _, n, _, e | .len _ _, n, _, e
  | .index _ _ _, n, _, e | .setIndex _ _ _ _, n, _, e | .setField _ _ _ _, n, _, e => Out.into_stays _
  | .ite _ t f, n, h, e => by
    simp only [Op.stays, Bool.and_eq_true] at h
    simp only [evalOp]
    split
    · exact staysOps c t n h.1 e
    · exact staysOps c f n h.2 e
    · simp [Res.Stays]
  | .block b, n, h, e => (staysOps c b (n + 1) h e).leave
  | .loop b, n, h, e => loopN_stays (staysOps c b (n + 1) h) _ e
  | .for_ _ i lo hi b, n, h, e => by
    simp only [evalOp]
    split
    · split
      · exact forN_stays (staysOps c b (n + 1) h) _ _ e
      · simp [Res.Stays]
    · simp [Res.Stays]
  | .brk k, n, h, e => by simpa [Op.stays, evalOp, Res.Stays] using h

theorem staysOps (c : Ctx) {x : Bool} : ∀ (ops : List Op) (n : Nat), allStay x n ops = true → ∀ e, (evalOps c ops e).Stays x n
  | [], n, _, e => by simp [evalOps, Res.Stays]
  | op :: ops, n, h, e => by
    simp only [allStay, Bool.and_eq_true] at h
    have := staysOp c op n h.1 e
    rw [evalOps_cons]
    revert this
    cases evalOp c op e <;> intro this
    · exact staysOps c ops n h.2 _
    all_goals exact this

end

end Ruchy
