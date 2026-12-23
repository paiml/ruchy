import Ruchy.Lists
/-!
Two loops over the same numbers may be one also where they share vectors, if
every turn touches these only at one place, and no other turn at the same.
-/
namespace Ruchy

/-- A vector with other elements at the places of `P`. -/
def Val.paint (P : Nat → Bool) (h : Nat → Val) : Val → Val
  | .agg xs => .agg (xs.mapIdx fun m x => if P m then h m else x)
  | v => v

/-- The registers with other elements at the places of `P` in those of `V`. -/
def Env.paint (V : Regs) (P : Nat → Bool) (h : Reg → Nat → Val) (e : Env) : Env :=
  fun r => if V r then (e r).paint P (h r) else e r

def Out.on (g : Val → Val) : Out → Out
  | .ok v => .ok (g v)
  | o => o

def Res.on (g : Env → Env) : Res → Res
  | .next e => .next (g e)
  | .brk n e => .brk n (g e)
  | r => r

/-- The place that a counter with this value names. -/
def Val.place (q : Val) : Option Nat :=
  match placeOf q with
  | some i => if 0 ≤ i then some i.toNat else none
  | none => none

/-- `q` names no place of `P`. -/
def Misses (q : Val) (P : Nat → Bool) : Prop := ∀ m, q.place = some m → P m = false

/-- If `q` names a place, `P` has it. -/
def Hits (q : Val) (P : Nat → Bool) : Prop := ∀ m, q.place = some m → P m = true

theorem Misses.at {q : Val} {P : Nat → Bool} (h : Misses q P) {i : Int} (hq : placeOf q = some i) (h0 : 0 ≤ i) :
    P i.toNat = false := h _ (by simp [Val.place, hq, h0])

theorem Hits.at {q : Val} {P : Nat → Bool} (h : Hits q P) {i : Int} (hq : placeOf q = some i) (h0 : 0 ≤ i) :
    P i.toNat = true := h _ (by simp [Val.place, hq, h0])

theorem lenOf_paint (P : Nat → Bool) (h : Nat → Val) (a : Val) : lenOf (a.paint P h) = lenOf a := by
  cases a <;> simp [Val.paint, lenOf]

theorem indexOf_paint {P : Nat → Bool} (h : Nat → Val) (a : Val) {q : Val} (hq : Misses q P) :
    indexOf (a.paint P h) q = indexOf a q := by
  cases a with
  | agg xs =>
    simp only [Val.paint, indexOf]
    cases hp : placeOf q with
    | none => rfl
    | some i =>
      by_cases h0 : 0 ≤ i
      · simp only [h0, ite_true, Array.getElem?_mapIdx, Array.size_mapIdx, hq.at hp h0]
        cases xs[i.toNat]? <;> rfl
      · simp [h0]
  | _ => rfl

theorem setIndexOf_paint {P : Nat → Bool} (h : Nat → Val) (a v : Val) {q : Val} (hq : Misses q P) :
    setIndexOf (a.paint P h) q v = (setIndexOf a q v).on (Val.paint P h) := by
  cases a with
  | agg xs =>
    simp only [Val.paint, setIndexOf]
    cases hp : placeOf q with
    | none => rfl
    | some i =>
      by_cases h0 : 0 ≤ i ∧ i.toNat < xs.size
      · simp only [h0, Array.size_mapIdx, and_self, ite_true, Out.on, Val.paint, Out.ok.injEq, Val.agg.injEq]
        simp [hq.at hp h0.1]
      · simp [h0, Out.on]
  | _ => rfl

theorem Env.paint_out {V : Regs} {P : Nat → Bool} {h : Reg → Nat → Val} {e : Env} {r : Reg} (hr : V r = false) :
    (e.paint V P h) r = e r := by simp [Env.paint, hr]

theorem Env.paint_in {V : Regs} {P : Nat → Bool} {h : Reg → Nat → Val} {e : Env} {r : Reg} (hr : V r = true) :
    (e.paint V P h) r = (e r).paint P (h r) := by simp [Env.paint, hr]

theorem Env.set_paint {V : Regs} {P : Nat → Bool} {h : Reg → Nat → Val} {e : Env} {d : Reg} (hd : V d = false)
    (v : Val) : (e.paint V P h).set d v = (e.set d v).paint V P h := by
  funext r
  by_cases hr : r = d
  · subst hr; simp [Env.set, Env.paint, hd]
  · simp [Env.set, Env.paint, hr]

theorem Env.set_paint_in {V : Regs} {P : Nat → Bool} {h : Reg → Nat → Val} {e : Env} {d : Reg} (hd : V d = true)
    (v : Val) : (e.paint V P h).set d (v.paint P (h d)) = (e.set d v).paint V P h := by
  funext r
  by_cases hr : r = d
  · subst hr; simp [Env.set, Env.paint, hd]
  · simp [Env.set, Env.paint, hr]

theorem into_paint {V : Regs} {P : Nat → Bool} {h : Reg → Nat → Val} {e : Env} {d : Reg} (hd : V d = false)
    (o : Out) : o.into d (e.paint V P h) = (o.into d e).on (Env.paint V P h) := by
  cases o <;> simp [Out.into, Res.on, Env.set_paint hd]

theorem args_paint {V : Regs} {P : Nat → Bool} {h : Reg → Nat → Val} {e : Env} {args : List Reg}
    (ha : args.all (!V ·) = true) : args.map (e.paint V P h) = args.map e := by
  simp only [List.all_eq_true, Bool.not_eq_true'] at ha
  exact List.map_congr_left fun r hr => Env.paint_out (ha r hr)

theorem Res.on_leave (g : Env → Env) (r : Res) : (r.on g).leave = r.leave.on g := by
  cases r with
  | brk n e => cases n <;> rfl
  | _ => rfl

theorem Res.on_andThen {g : Env → Env} {r : Res} {k k' : Env → Res}
    (h : ∀ e, r = .next e → k (g e) = (k' e).on g) : (r.on g).andThen k = (r.andThen k').on g := by
  cases r <;> first | exact h _ rfl | rfl

/-- What a register holds, made from what registers held at the start of the
turn. -/
abbrev Facts := Reg → Option Src

/-- `s`, which is made from what `F` tells of, from what that is made of. -/
def Src.subst (F : Facts) : Src → Option Src
  | .nat n => some (.nat n)
  | .int n => some (.int n)
  | .reg r => F r
  | .len a => (a.subst F).map .len
  | .get a i => (a.subst F).map (.get · i)
  | .bin o a b => match a.subst F, b.subst F with
    | some x, some y => some (.bin o x y)
    | _, _ => none

/-- What is known after `op`. -/
def Facts.after (F : Facts) (op : Op) : Facts := fun r => (op.src r).bind (·.subst F)

/-- What is known of the registers of `p` alone. -/
def Facts.only (F : Facts) (p : Regs) : Facts := fun r => if p r then F r else none

/-- `i` names the place `s`. -/
def Facts.at (F : Facts) (s : Src) (i : Reg) : Bool := decide (F i = some s)

mutual

/-- An operation that touches the vectors of `V` only at the place `s`. -/
def Op.placed (V : Regs) (s : Src) (F : Facts) : Op → Bool
  | .index d a i => !V d && !V i && (!V a || F.at s i)
  | .setIndex d a i v => !V i && !V v && (if V d then d == a && F.at s i else !V a)
  | .len d _ | .const d _ => !V d
  | .move d a | .un d _ a | .get d a _ | .isVariant d a _ | .payload d a _ _ => !V d && !V a
  | .bin d _ a b | .setField d a _ b => !V d && !V a && !V b
  | .call d _ args | .prim d _ args | .agg d args | .variant d _ args => !V d && args.all (!V ·)
  | .ite c t f => !V c && placedAll V s F t && placedAll V s F f
  | .block b => placedAll V s F b
  | .loop b => placedAll V s (F.only fun r => allKeep (· == r) b) b
  | .for_ _ i lo hi b =>
    !V i && !V lo && !V hi && placedAll V s (F.only fun r => r != i && allKeep (· == r) b) b
  | .brk _ => true
  | .ret a => !V a

/-- The same for a list. -/
def placedAll (V : Regs) (s : Src) (F : Facts) : List Op → Bool
  | [] => true
  | op :: ops => op.placed V s F && placedAll V s (F.after op) ops

end

/-- What `F` tells is so in `e`, if the turn started with `e0`. -/
def Knows (F : Facts) (e0 e : Env) : Prop := ∀ r s, F r = some s → e r = s.val e0

theorem Src.subst_val {F : Facts} {e0 e : Env} (h : Knows F e0 e) : ∀ (s t : Src), s.subst F = some t →
    s.val e = t.val e0
  | .nat _, t, k | .int _, t, k => by simp only [Src.subst, Option.some.injEq] at k; subst k; rfl
  | .reg r, t, k => h r t k
  | .len a, t, k => by
    simp only [Src.subst, Option.map_eq_some_iff] at k
    obtain ⟨x, hx, rfl⟩ := k
    simp only [Src.val, a.subst_val h x hx]
  | .get a i, t, k => by
    simp only [Src.subst, Option.map_eq_some_iff] at k
    obtain ⟨x, hx, rfl⟩ := k
    simp only [Src.val, a.subst_val h x hx]
  | .bin o a b, t, k => by
    simp only [Src.subst] at k
    split at k
    · rename_i x y hx hy
      simp only [Option.some.injEq] at k; subst k
      simp only [Src.val, a.subst_val h x hx, b.subst_val h y hy]
    · cases k

theorem Knows.after {F : Facts} {e0 e e1 : Env} {c : Ctx} {op : Op} (h : Knows F e0 e)
    (he : evalOp c op e = .next e1) : Knows (F.after op) e0 e1 := fun r t k => by
  simp only [Facts.after, Option.bind_eq_some_iff] at k
  obtain ⟨s, hs, k⟩ := k
  rw [Op.src_val hs he, Src.subst_val h s t k]

theorem Knows.only {F : Facts} {e0 e : Env} (h : Knows F e0 e) (p : Regs) : Knows (F.only p) e0 e := fun r s k => by
  simp only [Facts.only] at k; split at k
  · exact h r s k
  · cases k

theorem Knows.kept {F : Facts} {e0 e e1 : Env} {p : Regs} (h : Knows (F.only p) e0 e)
    (hk : ∀ r, p r = true → e1 r = e r) : Knows (F.only p) e0 e1 := fun r s k => by
  have := h r s k
  simp only [Facts.only] at k; split at k
  · rename_i hp; rw [hk r hp, this]
  · cases k

theorem Knows.start (e0 : Env) : Knows (fun r => some (.reg r)) e0 e0 := fun r s k => by
  simp only [Option.some.injEq] at k; subst k; rfl

theorem Facts.at_place {F : Facts} {s : Src} {i : Reg} {e0 e : Env} (h : Knows F e0 e) (k : F.at s i = true) :
    e i = s.val e0 := h i s (by simpa [Facts.at] using k)

theorem kept_next {c : Ctx} {op : Op} {e e1 : Env} (he : evalOp c op e = .next e1) (r : Reg)
    (hr : op.keeps (· == r) = true) : e1 r = e r := by
  have := keptOp c op hr e; rw [he] at this; exact this r (by simp)

theorem kepts_next {c : Ctx} {ops : List Op} {e e1 : Env} (he : evalOps c ops e = .next e1) (r : Reg)
    (hr : allKeep (· == r) ops = true) : e1 r = e r := by
  have := keptOps c ops hr e; rw [he] at this; exact this r (by simp)

theorem forN_paint {V : Regs} {P : Nat → Bool} {h : Reg → Nat → Val} {b : Env → Res} {i : Reg} {w : Nat → Val}
    {H : Env → Prop} (hi : V i = false) (hs : ∀ e v, H e → H (e.set i v)) (hn : ∀ e e1, H e → b e = .next e1 → H e1)
    (hb : ∀ e, H e → b (e.paint V P h) = (b e).on (Env.paint V P h)) :
    ∀ (n lo : Nat) (e : Env), H e →
      forN b i w lo n (e.paint V P h) = (forN b i w lo n e).on (Env.paint V P h) := by
  intro n
  induction n with
  | zero => intro lo e _; simp only [forN, Res.on, Env.set_paint hi]
  | succ n ih =>
    intro lo e he
    simp only [forN]
    rw [Env.set_paint hi, hb _ (hs e _ he)]
    cases hr : b (e.set i (w lo)) with
    | next e1 => exact ih _ _ (hn _ _ (hs e _ he) hr)
    | brk k a => exact Res.on_leave _ (.brk k a)
    | _ => rfl

theorem loopN_paint {V : Regs} {P : Nat → Bool} {h : Reg → Nat → Val} {b : Env → Res}
    {H : Env → Prop} (hn : ∀ e e1, H e → b e = .next e1 → H e1)
    (hb : ∀ e, H e → b (e.paint V P h) = (b e).on (Env.paint V P h)) :
    ∀ (n : Nat) (e : Env), H e → loopN b n (e.paint V P h) = (loopN b n e).on (Env.paint V P h) := by
  intro n
  induction n with
  | zero => intro e _; rfl
  | succ n ih =>
    intro e he
    simp only [loopN]
    rw [hb _ he]
    cases hr : b e with
    | next e1 => exact ih _ (hn _ _ he hr)
    | brk k a => exact Res.on_leave _ (.brk k a)
    | _ => rfl

theorem andThen_cons_paint {c : Ctx} {g : Env → Env} {op : Op} {ops : List Op} {e : Env}
    (h1 : evalOp c op (g e) = (evalOp c op e).on g)
    (h2 : ∀ e1, evalOp c op e = .next e1 → evalOps c ops (g e1) = (evalOps c ops e1).on g) :
    evalOps c (op :: ops) (g e) = (evalOps c (op :: ops) e).on g := by
  rw [evalOps_cons, evalOps_cons, h1]; exact Res.on_andThen h2

mutual

/-- Other elements at other places make no difference to what an operation
does, and stay as they are. -/
theorem paintOp (c : Ctx) {V : Regs} {P : Nat → Bool} {h : Reg → Nat → Val} {s : Src} {e0 : Env}
    (hq : Misses (s.val e0) P) : ∀ (op : Op) (F : Facts), op.placed V s F = true → ∀ e, Knows F e0 e →
      evalOp c op (e.paint V P h) = (evalOp c op e).on (Env.paint V P h)
  | .const d _, F, hp, e, _ => by
    simp only [Op.placed, Bool.not_eq_true'] at hp
    simp only [evalOp, Res.on, Env.set_paint hp]
  | .len d a, F, hp, e, _ => by
    simp only [Op.placed, Bool.not_eq_true'] at hp
    simp only [evalOp]; rw [← into_paint hp]
    by_cases ha : V a = true
    · rw [Env.paint_in ha, lenOf_paint]
    · rw [Env.paint_out (by simpa using ha)]
  | .move d a, F, hp, e, _ => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    simp only [evalOp, Res.on, Env.paint_out hp.2, Env.set_paint hp.1]
  | .un d _ a, F, hp, e, _ | .get d a _, F, hp, e, _ | .isVariant d a _, F, hp, e, _
  | .payload d a _ _, F, hp, e, _ => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    simp only [evalOp, Env.paint_out hp.2]; exact into_paint hp.1 _
  | .bin d _ a b, F, hp, e, _ | .setField d a _ b, F, hp, e, _ => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    simp only [evalOp, Env.paint_out hp.1.2, Env.paint_out hp.2]; exact into_paint hp.1.1 _
  | .call d _ args, F, hp, e, _ | .prim d _ args, F, hp, e, _ => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    simp only [evalOp, args_paint hp.2]; exact into_paint hp.1 _
  | .agg d args, F, hp, e, _ | .variant d _ args, F, hp, e, _ => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    simp only [evalOp, args_paint hp.2, Res.on, Env.set_paint hp.1]
  | .index d a i, F, hp, e, he => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true', Bool.or_eq_true] at hp
    obtain ⟨⟨hd, hi⟩, ha⟩ := hp
    simp only [evalOp, Env.paint_out hi]; rw [← into_paint hd]
    by_cases hv : V a = true
    · have hi' : F.at s i = true := by simpa [hv] using ha
      rw [Env.paint_in hv, Facts.at_place he hi', indexOf_paint _ _ hq]
    · rw [Env.paint_out (by simpa using hv)]
  | .setIndex d a i v, F, hp, e, he => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    obtain ⟨⟨hi, hv⟩, ha⟩ := hp
    simp only [evalOp, Env.paint_out hi, Env.paint_out hv]
    by_cases hd : V d = true
    · simp only [hd, ite_true, Bool.and_eq_true, beq_iff_eq] at ha
      obtain ⟨rfl, hi'⟩ := ha
      rw [Env.paint_in hd, Facts.at_place he hi', setIndexOf_paint _ _ _ hq]
      cases setIndexOf (e d) (s.val e0) (e v) <;> simp [Out.on, Out.into, Res.on, Env.set_paint_in hd]
    · simp only [hd, Bool.false_eq_true, ite_false, Bool.not_eq_true'] at ha
      rw [Env.paint_out ha]; exact into_paint (by simpa using hd) _
  | .ite r t f, F, hp, e, he => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    simp only [evalOp, Env.paint_out hp.1.1]
    split
    · exact paintOps c hq t F hp.1.2 e he
    · exact paintOps c hq f F hp.2 e he
    · rfl
  | .block b, F, hp, e, he => by
    simp only [Op.placed] at hp
    simp only [evalOp, paintOps c hq b F hp e he, Res.on_leave]
  | .loop b, F, hp, e, he => by
    simp only [Op.placed] at hp
    simp only [evalOp]
    exact loopN_paint (H := Knows (F.only fun r => allKeep (· == r) b) e0)
      (fun _ _ ha h1 => ha.kept fun r hr => kepts_next h1 r hr)
      (fun a ha => paintOps c hq b _ hp a ha) _ e (he.only _)
  | .for_ z i lo hi b, F, hp, e, he => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    obtain ⟨⟨⟨h1, h2⟩, h3⟩, h4⟩ := hp
    simp only [evalOp, Env.paint_out h2, Env.paint_out h3]
    split
    · split
      · exact forN_paint (H := Knows (F.only fun r => r != i && allKeep (· == r) b) e0) h1
          (fun a v ha => ha.kept fun r hr => by
            simp only [Bool.and_eq_true, bne_iff_ne] at hr; exact Env.set_ne hr.1)
          (fun _ _ ha k => ha.kept fun r hr => by
            simp only [Bool.and_eq_true] at hr; exact kepts_next k r hr.2)
          (fun a ha => paintOps c hq b _ h4 a ha) _ _ e (he.only _)
      · rfl
    · rfl
  | .brk _, _, _, _, _ => rfl
  | .ret a, F, hp, e, _ => by
    simp only [Op.placed, Bool.not_eq_true'] at hp
    simp only [evalOp, Env.paint_out hp, Res.on]

theorem paintOps (c : Ctx) {V : Regs} {P : Nat → Bool} {h : Reg → Nat → Val} {s : Src} {e0 : Env}
    (hq : Misses (s.val e0) P) : ∀ (ops : List Op) (F : Facts), placedAll V s F ops = true → ∀ e, Knows F e0 e →
      evalOps c ops (e.paint V P h) = (evalOps c ops e).on (Env.paint V P h)
  | [], _, _, _, _ => rfl
  | op :: ops, F, hp, e, he => by
    simp only [placedAll, Bool.and_eq_true] at hp
    exact andThen_cons_paint (paintOp c hq _ F hp.1 e he) fun e1 h1 => paintOps c hq ops _ hp.2 e1 (he.after h1)

end

/-! ### What is written is written at the place -/

theorem Val.paint_paint (P : Nat → Bool) (h h' : Nat → Val) (v : Val) :
    (v.paint P h).paint P h' = v.paint P h' := by
  cases v with
  | agg xs =>
    simp only [Val.paint, Val.agg.injEq]
    apply Array.ext (by simp)
    intro m h1 h2
    simp only [Array.getElem_mapIdx]; split <;> rfl
  | _ => rfl

theorem Val.paint_comm {P Q : Nat → Bool} (hd : ∀ m, P m = true → Q m = false) (h h' : Nat → Val) (v : Val) :
    (v.paint P h).paint Q h' = (v.paint Q h').paint P h := by
  cases v with
  | agg xs =>
    simp only [Val.paint, Val.agg.injEq]
    apply Array.ext (by simp)
    intro m h1 h2
    simp only [Array.getElem_mapIdx]
    cases hp : P m with
    | true => simp [hd m hp]
    | false => simp
  | _ => rfl

/-- A vector has the elements it has. -/
theorem Val.paint_self (P : Nat → Bool) (v : Val) : ∃ h, v = v.paint P h := by
  cases v with
  | agg xs =>
    refine ⟨fun m => xs[m]?.getD (.nat 0), ?_⟩
    simp only [Val.paint, Val.agg.injEq]
    apply Array.ext (by simp)
    intro m h1 h2
    simp [h1]
  | _ => exact ⟨fun _ => .nat 0, rfl⟩

/-- The vectors of `V` changed at places of `P` only. -/
def Moved (V : Regs) (P : Nat → Bool) (e e1 : Env) : Prop :=
  ∀ r, V r = true → ∃ h, e1 r = (e r).paint P h

theorem Moved.refl (V : Regs) (P : Nat → Bool) (e : Env) : Moved V P e e := fun r _ => (e r).paint_self P

theorem Moved.trans {V : Regs} {P : Nat → Bool} {e e1 e2 : Env} (h : Moved V P e e1) (k : Moved V P e1 e2) :
    Moved V P e e2 := fun r hr => by
  obtain ⟨g, hg⟩ := h r hr
  obtain ⟨g', hg'⟩ := k r hr
  exact ⟨g', by rw [hg', hg, Val.paint_paint]⟩

theorem Moved.set {V : Regs} {P : Nat → Bool} {e : Env} {d : Reg} (hd : V d = false) (v : Val) :
    Moved V P e (e.set d v) := fun r hr => by
  have : r ≠ d := fun k => by rw [k, hd] at hr; cases hr
  rw [Env.set_ne this]; exact (e r).paint_self P

def Res.Moved (V : Regs) (P : Nat → Bool) (e : Env) : Res → Prop
  | .next e1 | .brk _ e1 => Ruchy.Moved V P e e1
  | _ => True

theorem Res.Moved.trans {V : Regs} {P : Nat → Bool} {e e1 : Env} {r : Res} (h : Ruchy.Moved V P e e1)
    (k : r.Moved V P e1) : r.Moved V P e := by
  cases r <;> first | exact Ruchy.Moved.trans h k | trivial

theorem Res.Moved.leave {V : Regs} {P : Nat → Bool} {e : Env} {r : Res} (h : r.Moved V P e) : r.leave.Moved V P e := by
  cases r with
  | brk k a => cases k <;> exact h
  | _ => exact h

theorem Out.into_moved {V : Regs} {P : Nat → Bool} {e : Env} {d : Reg} (hd : V d = false) (o : Out) :
    (o.into d e).Moved V P e := by
  cases o <;> first | exact Ruchy.Moved.set hd _ | trivial

theorem setIndexOf_moved {P : Nat → Bool} {a q v x : Val} (hq : Hits q P) (h : setIndexOf a q v = .ok x) :
    ∃ g, x = a.paint P g := by
  cases a with
  | agg xs =>
    simp only [setIndexOf] at h
    cases hp : placeOf q with
    | none => simp [hp] at h
    | some i =>
      simp only [hp] at h
      split at h
      · rename_i h0
        cases h
        refine ⟨fun m => if m = i.toNat then v else xs[m]?.getD (.nat 0), ?_⟩
        simp only [Val.paint, Val.agg.injEq]
        apply Array.ext (by simp)
        intro m h1 h2
        have h1' : m < xs.size := by simpa using h1
        by_cases hm : i.toNat = m
        · subst hm; simp [hq.at hp h0.1]
        · simp [hm, Ne.symm hm, h1']
      · cases h
  | _ => simp [setIndexOf] at h

theorem forN_moved {V : Regs} {P : Nat → Bool} {b : Env → Res} {i : Reg} {w : Nat → Val} {H : Env → Prop}
    (hi : V i = false) (hs : ∀ e v, H e → H (e.set i v)) (hn : ∀ e e1, H e → b e = .next e1 → H e1)
    (hb : ∀ e, H e → (b e).Moved V P e) : ∀ (n lo : Nat) (e : Env), H e → (forN b i w lo n e).Moved V P e := by
  intro n
  induction n with
  | zero => intro lo e _; exact Moved.set hi _
  | succ n ih =>
    intro lo e he
    have := (hb _ (hs e (w lo) he)).trans (Moved.set hi _)
    simp only [forN]
    cases hr : b (e.set i (w lo)) with
    | next e1 => rw [hr] at this; exact (ih _ _ (hn _ _ (hs e _ he) hr)).trans this
    | _ => rw [hr] at this; exact this.leave

theorem loopN_moved {V : Regs} {P : Nat → Bool} {b : Env → Res} {H : Env → Prop}
    (hn : ∀ e e1, H e → b e = .next e1 → H e1) (hb : ∀ e, H e → (b e).Moved V P e) :
    ∀ (n : Nat) (e : Env), H e → (loopN b n e).Moved V P e := by
  intro n
  induction n with
  | zero => intro e _; trivial
  | succ n ih =>
    intro e he
    have := hb e he
    simp only [loopN]
    cases hr : b e with
    | next e1 => rw [hr] at this; exact (ih _ (hn _ _ he hr)).trans this
    | _ => rw [hr] at this; exact this.leave

mutual

theorem movedOp (c : Ctx) {V : Regs} {P : Nat → Bool} {s : Src} {e0 : Env} (hq : Hits (s.val e0) P) :
    ∀ (op : Op) (F : Facts), op.placed V s F = true → ∀ e, Knows F e0 e → (evalOp c op e).Moved V P e
  | .const d _, F, hp, e, _ | .len d _, F, hp, e, _ => by
    simp only [Op.placed, Bool.not_eq_true'] at hp
    first | exact Moved.set hp _ | exact Out.into_moved hp _
  | .move d _, F, hp, e, _ | .un d _ _, F, hp, e, _ | .get d _ _, F, hp, e, _ | .isVariant d _ _, F, hp, e, _
  | .payload d _ _ _, F, hp, e, _ | .call d _ _, F, hp, e, _ | .prim d _ _, F, hp, e, _
  | .agg d _, F, hp, e, _ | .variant d _ _, F, hp, e, _ => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    first | exact Moved.set hp.1 _ | exact Out.into_moved hp.1 _
  | .bin d _ _ _, F, hp, e, _ | .setField d _ _ _, F, hp, e, _ | .index d _ _, F, hp, e, _ => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    exact Out.into_moved hp.1.1 _
  | .setIndex d a i v, F, hp, e, he => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    obtain ⟨_, ha⟩ := hp
    by_cases hd : V d = true
    · simp only [hd, ite_true, Bool.and_eq_true, beq_iff_eq] at ha
      obtain ⟨rfl, hi⟩ := ha
      simp only [evalOp, Facts.at_place he hi]
      cases hx : setIndexOf (e d) (s.val e0) (e v) with
      | ok x =>
        obtain ⟨g, hg⟩ := setIndexOf_moved hq hx
        intro r hr
        by_cases k : r = d
        · subst k; exact ⟨g, by rw [Env.set_same, hg]⟩
        · rw [Env.set_ne k]; exact (e r).paint_self P
      | _ => trivial
    · exact Out.into_moved (by simpa using hd) _
  | .ite r t f, F, hp, e, he => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    simp only [evalOp]
    split
    · exact movedOps c hq t F hp.1.2 e he
    · exact movedOps c hq f F hp.2 e he
    · trivial
  | .block b, F, hp, e, he => (movedOps c hq b F (by simpa only [Op.placed] using hp) e he).leave
  | .loop b, F, hp, e, he => by
    simp only [Op.placed] at hp
    exact loopN_moved (H := Knows (F.only fun r => allKeep (· == r) b) e0)
      (fun _ _ ha h1 => ha.kept fun r hr => kepts_next h1 r hr)
      (fun a ha => movedOps c hq b _ hp a ha) _ e (he.only _)
  | .for_ z i lo hi b, F, hp, e, he => by
    simp only [Op.placed, Bool.and_eq_true, Bool.not_eq_true'] at hp
    obtain ⟨⟨⟨h1, _⟩, _⟩, h4⟩ := hp
    simp only [evalOp]
    split
    · split
      · exact forN_moved (H := Knows (F.only fun r => r != i && allKeep (· == r) b) e0) h1
          (fun a v ha => ha.kept fun r hr => by
            simp only [Bool.and_eq_true, bne_iff_ne] at hr; exact Env.set_ne hr.1)
          (fun _ _ ha k => ha.kept fun r hr => by
            simp only [Bool.and_eq_true] at hr; exact kepts_next k r hr.2)
          (fun a ha => movedOps c hq b _ h4 a ha) _ _ e (he.only _)
      · trivial
    · trivial
  | .brk _, _, _, e, _ => Moved.refl V P e
  | .ret _, _, _, _, _ => trivial

theorem movedOps (c : Ctx) {V : Regs} {P : Nat → Bool} {s : Src} {e0 : Env} (hq : Hits (s.val e0) P) :
    ∀ (ops : List Op) (F : Facts), placedAll V s F ops = true → ∀ e, Knows F e0 e → (evalOps c ops e).Moved V P e
  | [], _, _, e, _ => Moved.refl V P e
  | op :: ops, F, hp, e, he => by
    simp only [placedAll, Bool.and_eq_true] at hp
    rw [evalOps_cons]
    have := movedOp c hq op F hp.1 e he
    cases hr : evalOp c op e with
    | next e1 => rw [hr] at this; exact (movedOps c hq ops _ hp.2 e1 (he.after hr)).trans this
    | _ => rw [hr] at this; exact this

end

/-! ### Loops that share vectors -/

/-- While `H` holds, `F` finds what it needs of the vectors of `V` at the
places of `P`, changes them there only, and other elements at those of `Q` do
not matter. -/
structure Shares (H : Env → Prop) (V : Regs) (P Q : Nat → Bool) (F : Env → Res) : Prop where
  paint : ∀ h e, H e → F (e.paint V Q h) = (F e).on (Env.paint V Q h)
  moved : ∀ e e1, H e → F e = .next e1 → Moved V P e e1
  stays : ∀ e e1, H e → F e = .next e1 → H e1

/-- What `G` does after `F` is what it does before `F`, where the vectors
have the elements that `F` gave them. -/
theorem Shares.after {H : Env → Prop} {T W T' W' V : Regs} {P Q : Nat → Bool} {F G : Env → Res} (hF : Local T W F)
    (hG : Local T' W' G) (sF : Shares H V P Q F) (sG : Shares H V Q P G)
    (h1 : ∀ r, W r = true → V r = false → T' r = false) {e e1 : Env} (h0 : H e) (he : F e = .next e1) :
    ∃ h, (∀ r, V r = true → e1 r = (e r).paint P (h r)) ∧
      Rel (fun a a' => ∀ r, T' r = true → a r = a' r) (fun _ _ => False) (G e1) ((G e).on (Env.paint V P h)) := by
  have m := sF.moved e e1 h0 he
  let h : Reg → Nat → Val := fun r => if k : V r = true then (m r k).choose else fun _ => .nat 0
  have hh : ∀ r, V r = true → e1 r = (e r).paint P (h r) := fun r hr => by
    simp only [h, hr, dite_true]; exact (m r hr).choose_spec
  refine ⟨h, hh, ?_⟩
  rw [← sG.paint h e h0]
  refine hG.dep _ _ fun r hr => ?_
  by_cases hv : V r = true
  · rw [Env.paint_in hv]; exact hh r hv
  · have hv : V r = false := by simpa using hv
    rw [Env.paint_out hv]
    refine hF.keep e e1 he r ?_
    cases hw : W r with
    | false => rfl
    | true => rw [h1 r hw hv] at hr; cases hr

theorem Res.on_bad {g : Env → Env} {r : Res} : (r.on g).bad ↔ r.bad := by cases r <;> exact Iff.rfl

theorem Rel.bad_iff {R : Env → Env → Prop} {a b : Res} (h : Rel R (fun _ _ => False) a b) : a.bad ↔ b.bad := by
  cases a with
  | next e => obtain ⟨_, k, _⟩ := h; rw [k]; exact Iff.rfl
  | brk n e => obtain ⟨_, _, k⟩ := h; exact k.elim
  | ret v => simp only [Rel] at h; rw [h]
  | _ => exact ⟨fun _ => h, fun _ => trivial⟩

theorem Local.swapAt {H : Env → Prop} {T W T' W' V : Regs} {P Q : Nat → Bool} {F G : Env → Res} (hF : Local T W F)
    (hG : Local T' W' G) (sF : Shares H V P Q F) (sG : Shares H V Q P G) (hd : ∀ m, P m = true → Q m = false)
    (h1 : ∀ r, W r = true → V r = false → T' r = false) (h2 : ∀ r, W' r = true → V r = false → T r = false)
    (e : Env) (h0 : H e) : ((F e).andThen G).Same ((G e).andThen F) := by
  rcases hF.gives e with ⟨e1, hf⟩ | hf
  · obtain ⟨h, m1, dG⟩ := Shares.after hF hG sF sG h1 h0 hf
    rcases hG.gives e with ⟨e2, hg⟩ | hg
    · obtain ⟨h', m2, dF⟩ := Shares.after hG hF sG sF h2 h0 hg
      rw [hf, hg]
      show (G e1).Same (F e2)
      rw [hg] at dG; rw [hf] at dF
      rcases hG.gives e1 with ⟨e3, hg1⟩ | hg1
      · rcases hF.gives e2 with ⟨e4, hf2⟩ | hf2
        · rw [hg1] at dG ⊢; rw [hf2] at dF ⊢
          obtain ⟨_, k, dG⟩ := dG; cases k
          obtain ⟨_, k, dF⟩ := dF; cases k
          refine ⟨e4, rfl, ?_⟩
          funext r
          cases hv : V r with
          | true =>
            -- both have what `F` gave at the places of `P` and what `G` gave at those of `Q`
            obtain ⟨g3, k3⟩ := sG.moved e1 e3 (sF.stays e e1 h0 hf) hg1 r hv
            obtain ⟨g4, k4⟩ := sF.moved e2 e4 (sG.stays e e2 h0 hg) hf2 r hv
            by_cases ht : T' r = true
            · by_cases ht' : T r = true
              · rw [dG r ht, dF r ht', Env.paint_in hv, Env.paint_in hv, m1 r hv, m2 r hv, Val.paint_comm hd]
              · have : W r = false := by
                  cases hw : W r with
                  | false => rfl
                  | true => exact absurd (hF.sub r hw) ht'
                have a1 := hF.keep e e1 hf r this
                rw [dG r ht, Env.paint_in hv, hF.keep e2 e4 hf2 r this, m2 r hv, ← Val.paint_comm hd, ← m1 r hv, a1]
            · have : W' r = false := by
                cases hw : W' r with
                | false => rfl
                | true => exact absurd (hG.sub r hw) ht
              have a2 := hG.keep e e2 hg r this
              rw [hG.keep e1 e3 hg1 r this]
              by_cases ht' : T r = true
              · rw [dF r ht', Env.paint_in hv, m1 r hv, Val.paint_comm hd, ← m2 r hv, a2]
              · have : W r = false := by
                  cases hw : W r with
                  | false => rfl
                  | true => exact absurd (hF.sub r hw) ht'
                rw [hF.keep e2 e4 hf2 r this, hF.keep e e1 hf r this, a2]
          | false =>
            cases hw : W r with
            | true =>
              have ht := hF.sub r hw
              have : W' r = false := by
                cases k : W' r with
                | false => rfl
                | true => rw [h2 r k hv] at ht; cases ht
              rw [hG.keep e1 e3 hg1 r this, dF r ht, Env.paint_out hv]
            | false =>
              rw [hF.keep e2 e4 hf2 r hw]
              cases hw' : W' r with
              | true => rw [dG r (hG.sub r hw'), Env.paint_out hv]
              | false => rw [hG.keep e1 e3 hg1 r hw', hF.keep e e1 hf r hw, hG.keep e e2 hg r hw']
        · exact absurd (dF.bad_iff.mp hf2) id
      · exact absurd (dG.bad_iff.mp hg1) id
    · rw [hf]
      exact Res.Same.of_bad (dG.bad_iff.mpr (Res.on_bad.mpr hg)) (Res.bad_andThen hg F)
  · refine Res.Same.of_bad (Res.bad_andThen hf G) ?_
    rcases hG.gives e with ⟨e2, hg⟩ | hg
    · obtain ⟨_, _, dF⟩ := Shares.after hG hF sG sF h2 h0 hg
      rw [hg]; exact dF.bad_iff.mpr (Res.on_bad.mpr hf)
    · exact Res.bad_andThen hg F

/-- The turns of a loop, if each one finds its places in `P`. -/
theorem Shares.loop {H : Env → Prop} {T W V : Regs} {P Q : Nat → Bool} {F : Env → Res} (h : Local T W F) {j : Reg}
    (hj : V j = false) (hH : ∀ e v, H e → H (e.set j v)) {w : Nat → Val} : ∀ (n lo : Nat),
      (∀ k, lo ≤ k → k < lo + n → Shares H V P Q fun x => F (x.set j (w k))) → Shares H V P Q (forN F j w lo n) := by
  intro n
  induction n with
  | zero =>
    intro lo _
    refine ⟨fun g e _ => by simp only [forN, Res.on, Env.set_paint hj], fun e e1 _ he => ?_, fun e e1 h0 he => ?_⟩
    · simp only [forN, Res.next.injEq] at he; subst he; exact Moved.set hj _
    · simp only [forN, Res.next.injEq] at he; subst he; exact hH _ _ h0
  | succ n ih =>
    intro lo hs
    have rest := ih (lo + 1) fun k h1 h2 => hs k (by omega) (by omega)
    have first := hs lo (Nat.le_refl _) (by omega)
    refine ⟨fun g e h0 => ?_, fun e e1 h0 he => ?_, fun e e1 h0 he => ?_⟩
    · rw [forN_succ, forN_succ, h.turn, h.turn, first.paint g e h0]
      exact Res.on_andThen fun a ha => rest.paint g a (first.stays e a h0 ha)
    all_goals
      rw [forN_succ, h.turn] at he
      cases ha : F (e.set j (w lo)) with
      | next a =>
        rw [ha] at he
        first
          | exact (first.moved e a h0 ha).trans (rest.moved a e1 (first.stays e a h0 ha) he)
          | exact rest.stays a e1 (first.stays e a h0 ha) he
      | _ => rw [ha] at he; cases he

theorem Local.gone {T W : Regs} {F : Env → Res} (h : Local T W F) {e : Env} {k l : Env → Res}
    (hk : ∀ a, F e = .next a → (k a).Same (l a)) : ((F e).andThen k).Same ((F e).andThen l) := by
  rcases h.gives e with ⟨a, ha⟩ | ha
  · rw [ha]; exact hk a ha
  · exact Res.Same.of_bad (Res.bad_andThen ha k) (Res.bad_andThen ha l)

/-- Two loops over the same numbers, one after the other, as one. What they
share are the vectors of `V`. In turn `k` the first finds its place in them at
`p k` and the second at `q k`, and no later turn of the first comes to `q k`. -/
theorem Local.fuse {H : Env → Prop} {T W T' W' V : Regs} {A B : Env → Res} (hA : Local T W A) (hB : Local T' W' B)
    {j : Reg} (h1 : ∀ r, W r = true → V r = false → T' r = false) (h2 : ∀ r, W' r = true → V r = false → T r = false)
    {w : Nat → Val} (hj : W j = false) (hj' : W' j = false) (hv : V j = false) (hH : ∀ e v, H e → H (e.set j v))
    {p q : Nat → Val} (hw : ∀ k k', k < k' → ∀ m, (p k').place = some m → (q k).place ≠ some m)
    (sA : ∀ k P Q, Hits (p k) P → Misses (p k) Q → Shares H V P Q fun x => A (x.set j (w k)))
    (sB : ∀ k P Q, Hits (q k) P → Misses (q k) Q → Shares H V P Q fun x => B (x.set j (w k))) :
    ∀ (n lo : Nat) (e : Env), H e →
      ((forN A j w lo n e).andThen (forN B j w lo n)).Same (forN (fun e => (A e).andThen B) j w lo n e) := by
  intro n
  induction n with
  | zero => intro lo e _; exact ⟨_, rfl, Env.set_set _ _ _ _⟩
  | succ n ih =>
    intro lo e h0
    rw [forN_succ A, hA.turn, forN_succ (fun e => (A e).andThen B), andThen_assoc]
    rcases hA.gives (e.set j (w lo)) with ⟨e1, ha⟩ | ha
    · rw [ha]
      have a0 : H e1 := (sA lo (fun _ => true) (fun _ => false) (fun _ _ => rfl) (fun _ _ => rfl)).stays e e1 h0 ha
      have hj1 : e1 j = w lo := (hA.keep _ e1 ha j hj).trans (Env.set_same _ _ _)
      show ((forN A j w (lo + 1) n e1).andThen (forN B j w lo (n + 1))).Same
        ((B e1).turn (forN (fun e => (A e).andThen B) j w (lo + 1) n))
      rw [hB.turn]
      -- a turn of `B` that leaves `j` alone
      let G : Env → Res := fun x => (B (x.set j (w lo))).andThen fun y => .next (y.set j (x j))
      have hG : Local (fun r => T' r && r != j) W' G := by
        refine ⟨fun r hr => ?_, fun a a1 h r hr => ?_, fun a a' h => ?_, fun a v h => ?_⟩
        · have : r ≠ j := fun k => by rw [k, hj'] at hr; cases hr
          simp [hB.sub r hr, this]
        · rcases hB.gives (a.set j (w lo)) with ⟨y, hy⟩ | hy
          · simp only [G, hy, Res.andThen, Res.next.injEq] at h; subst h
            by_cases k : r = j
            · subst k; rw [Env.set_same]
            · rw [Env.set_ne k, hB.keep _ y hy r hr, Env.set_ne k]
          · have := Res.bad_andThen hy fun y => .next (y.set j (a j))
            rw [show ((B (a.set j (w lo))).andThen fun y => .next (y.set j (a j))) = .next a1 from h] at this
            exact False.elim this
        · refine (hB.dep (a.set j (w lo)) (a'.set j (w lo)) fun r hr => ?_).andThen fun y y' k => ?_
          · by_cases k : r = j
            · subst k; rw [Env.set_same, Env.set_same]
            · rw [Env.set_ne k, Env.set_ne k]; exact h r (by simp [hr, k])
          · refine ⟨_, rfl, fun r hr => ?_⟩
            simp only [Bool.and_eq_true, bne_iff_ne] at hr
            rw [Env.set_ne hr.2, Env.set_ne hr.2, k r hr.1]
        · rcases hB.gives (a.set j (w lo)) with ⟨y, hy⟩ | hy
          · simp only [G, hy, Res.andThen] at h; cases h
          · exact Res.bad_ne_ret (Res.bad_andThen hy _) v h
      have e2 : ∀ x, forN B j w lo (n + 1) x = (G x).andThen (forN B j w (lo + 1) n) := by
        intro x
        rw [forN_succ, hB.turn, andThen_assoc]
        congr 1; funext y
        exact (forN_start _ _ _ _ _ _).symm
      have e3 : G e1 = B e1 := by
        have : e1.set j (w lo) = e1 := by rw [← hj1]; exact Env.set_self _ _
        simp only [G, this]
        rcases hB.gives e1 with ⟨y, hy⟩ | hy
        · rw [hy]; show Res.next _ = _
          rw [← hB.keep e1 y hy j hj', Env.set_self]
        · cases hr : B e1 <;> rw [hr] at hy <;> first | rfl | exact False.elim hy
      let P : Nat → Bool := fun m => decide ((q lo).place = some m)
      have sG : Shares H V P (fun m => !P m) G := by
        have := sB lo P (fun m => !P m) (fun m k => by simp [P, k]) (fun m k => by simp [P, k])
        have back : ∀ x y, H x → G x = .next y → ∃ a, B (x.set j (w lo)) = .next a ∧ y = a.set j (x j) := by
          intro x y _ hy
          rcases hB.gives (x.set j (w lo)) with ⟨a, ha⟩ | ha
          · simp only [G, ha, Res.andThen, Res.next.injEq] at hy; exact ⟨a, ha, hy.symm⟩
          · have := Res.bad_andThen ha fun y => .next (y.set j (x j))
            rw [show ((B (x.set j (w lo))).andThen fun y => .next (y.set j (x j))) = .next y from hy] at this
            exact False.elim this
        refine ⟨fun h x hx => ?_, fun x y hx hy => ?_, fun x y hx hy => ?_⟩
        · show ((B ((x.paint V _ h).set j (w lo))).andThen fun y => .next (y.set j ((x.paint V _ h) j))) = _
          rw [Env.paint_out hv, this.paint h x hx]
          exact Res.on_andThen fun a _ => by simp only [Res.on, Env.set_paint hv]
        · obtain ⟨a, ha, rfl⟩ := back x y hx hy
          exact (this.moved x a hx ha).trans (Moved.set hv _)
        · obtain ⟨a, ha, rfl⟩ := back x y hx hy
          exact hH _ _ (this.stays x a hx ha)
      have sF : Shares H V (fun m => !P m) P (forN A j w (lo + 1) n) :=
        Shares.loop hA hv hH n (lo + 1) fun k hk _ => sA k _ _
          (fun m h => by simp [P, hw lo k (by omega) m h]) (fun m h => by simp [P, hw lo k (by omega) m h])
      have sw := (hA.loop hj (w := w) (lo + 1) n).swapAt hG sF sG (fun m h => by simpa using h)
        (fun r hr k => by
          simp only [Regs.add, Bool.or_eq_true, beq_iff_eq] at hr
          rcases hr with q | q
          · simp [q]
          · simp [h1 r q k])
        (fun r hr k => by
          have : r ≠ j := fun q => by rw [q, hj'] at hr; cases hr
          simp [Regs.add, h2 r hr k, this]) e1 a0
      have s1 : ((forN A j w (lo + 1) n e1).andThen (forN B j w lo (n + 1))).Same
          (((B e1).andThen (forN A j w (lo + 1) n)).andThen (forN B j w (lo + 1) n)) := by
        rw [show forN B j w lo (n + 1) = fun x => (G x).andThen (forN B j w (lo + 1) n) from funext e2,
          ← andThen_assoc, ← e3]
        exact sw.andThen fun _ => Res.Same.rfl _
      refine s1.trans ?_
      rw [andThen_assoc]
      refine hB.gone fun a k => ih (lo + 1) a ?_
      refine (sB lo (fun _ => true) (fun _ => false) (fun _ _ => rfl) (fun _ _ => rfl)).stays e1 a a0 ?_
      rw [← hj1, Env.set_self]; exact k
    · exact Res.Same.of_bad (Res.bad_andThen ha _) (by
        cases hr : A (e.set j (w lo)) <;> rw [hr] at ha <;> first | trivial | exact False.elim ha)


/-- `r` is one of those `s` is made of. -/
def Src.uses (r : Reg) : Src → Bool
  | .nat _ | .int _ => false
  | .reg x => x == r
  | .len a | .get a _ => a.uses r
  | .bin _ a b => a.uses r || b.uses r

theorem Src.val_same {e e' : Env} : ∀ (s : Src), (∀ r, s.uses r = true → e r = e' r) → s.val e = s.val e'
  | .nat _, _ | .int _, _ => rfl
  | .reg r, h => h r (by simp [Src.uses])
  | .len a, h | .get a _, h => by simp only [Src.val, a.val_same h]
  | .bin _ a b, h => by
    simp only [Src.val]
    rw [a.val_same fun r hr => h r (by simp [Src.uses, hr]), b.val_same fun r hr => h r (by simp [Src.uses, hr])]

/-- The number `s` is more in a later turn of a loop over `c`. -/
def Src.grows (c : Reg) : Src → Bool
  | .reg r => r == c
  | .bin .add a b => a.grows c && !b.uses c || !a.uses c && b.grows c
  | .bin .sub a b => a.grows c && !b.uses c
  | _ => false

theorem place_nat {n : Nat} {p : Int} (h : placeOf (natOut n).val = some p) : p = n := by
  unfold natOut at h
  by_cases k : n < natEnd <;> simp [k, Out.val, placeOf] at h
  exact h.symm

theorem place_int {n p : Int} (h : placeOf (intOut n).val = some p) : p = n := by
  unfold intOut at h
  by_cases k : -9223372036854775808 ≤ n ∧ n ≤ 9223372036854775807
  · rw [ite_eq_left k] at h; simpa [Out.val, placeOf] using h.symm
  · rw [ite_eq_right k] at h; simp [Out.val, placeOf] at h

theorem place_add {x y : Val} {p : Int} (h : placeOf (bin .add x y).val = some p) :
    ∃ a b, placeOf x = some a ∧ placeOf y = some b ∧ p = a + b := by
  cases x <;> cases y <;>
    first
    | exact ⟨_, _, rfl, rfl, (place_nat h).trans (Int.natCast_add _ _)⟩
    | exact ⟨_, _, rfl, rfl, place_int h⟩
    | simp [bin, f64Bin, f32Bin, f64Val, f32Val, Out.val, placeOf] at h

theorem place_sub {x y : Val} {p : Int} (h : placeOf (bin .sub x y).val = some p) :
    ∃ a b, placeOf x = some a ∧ placeOf y = some b ∧ p = a - b := by
  cases x <;> cases y <;>
    first
    | exact ⟨_, _, rfl, rfl, place_int h⟩
    | simp [bin, f64Bin, f32Bin, f64Val, f32Val, Out.val, placeOf] at h
    | skip
  rename_i a b
  change placeOf (natBin a b .sub).val = some p at h
  simp only [natBin] at h
  by_cases k : b ≤ a
  · rw [ite_eq_left k] at h; simp only [Out.val, placeOf, Option.some.injEq] at h
    exact ⟨_, _, rfl, rfl, by omega⟩
  · rw [ite_eq_right k] at h; cases h

theorem Src.grows_less {c : Reg} {e e' : Env} (same : ∀ r, r ≠ c → e r = e' r)
    (less : ∃ a a', placeOf (e c) = some a ∧ placeOf (e' c) = some a' ∧ a < a') :
    ∀ (s : Src), s.grows c = true → ∀ p p', placeOf (s.val e) = some p → placeOf (s.val e') = some p' → p < p'
  | .reg r, h, p, p', k, k' => by
    simp only [Src.grows, beq_iff_eq] at h; subst h
    obtain ⟨a, a', h, h', l⟩ := less
    simp only [Src.val] at k k'
    rw [h] at k; rw [h'] at k'; cases k; cases k'; exact l
  | .bin .add a b, h, p, p', k, k' => by
    have fix : ∀ s : Src, s.uses c = false → s.val e = s.val e' := fun s hs => s.val_same fun r hr => same r
      fun q => by rw [q, hs] at hr; cases hr
    simp only [Src.val] at k k'
    obtain ⟨x, y, hx, hy, rfl⟩ := place_add k
    obtain ⟨x', y', hx', hy', rfl⟩ := place_add k'
    simp only [Src.grows, Bool.or_eq_true, Bool.and_eq_true, Bool.not_eq_true'] at h
    rcases h with ⟨h, u⟩ | ⟨u, h⟩
    · have := a.grows_less same less h x x' hx hx'
      rw [fix b u, hy'] at hy; cases hy; omega
    · have := b.grows_less same less h y y' hy hy'
      rw [fix a u, hx'] at hx; cases hx; omega
  | .bin .sub a b, h, p, p', k, k' => by
    simp only [Src.val] at k k'
    obtain ⟨x, y, hx, hy, rfl⟩ := place_sub k
    obtain ⟨x', y', hx', hy', rfl⟩ := place_sub k'
    simp only [Src.grows, Bool.and_eq_true, Bool.not_eq_true'] at h
    have := a.grows_less same less h.1 x x' hx hx'
    have fix : b.val e = b.val e' := b.val_same fun r hr => same r fun q => by rw [q, h.2] at hr; cases hr
    rw [fix, hy'] at hy
    cases hy; omega

/-- Where the registers of `s` but `j` are as in `g`. -/
def Fixed (s t : Src) (j : Reg) (g e : Env) : Prop :=
  ∀ r, (s.uses r || t.uses r) = true → r ≠ j → e r = g r

/-- Operations that touch the vectors of `V` at the place `s` only. -/
theorem shares_ops (c : Ctx) {V : Regs} {s t u : Src} {j : Reg} {g : Env} {b : List Op} (hv : V j = false)
    (hu : u = s ∨ u = t) (hp : placedAll V u (fun r => some (.reg r)) b = true)
    (hk : allKeep (fun r => (s.uses r || t.uses r) && r != j) b = true) {v : Val} {P Q : Nat → Bool}
    (h : Hits (u.val (g.set j v)) P) (k : Misses (u.val (g.set j v)) Q) :
    Shares (Fixed s t j g) V P Q fun x => evalOps c b (x.set j v) := by
  have hq : ∀ x : Env, Fixed s t j g x → u.val (g.set j v) = u.val (x.set j v) := fun x hx => u.val_same fun r hr => by
    by_cases q : r = j
    · subst q; rw [Env.set_same, Env.set_same]
    · rw [Env.set_ne q, Env.set_ne q]
      exact (hx r (by rcases hu with rfl | rfl <;> simp [hr]) q).symm
  refine ⟨fun h' e h0 => ?_, fun e e1 h0 he => ?_, fun e e1 h0 he => ?_⟩
  · rw [Env.set_paint hv]; exact paintOps c (hq e h0 ▸ k) b _ hp _ (Knows.start _)
  · have := movedOps c (hq e h0 ▸ h) b _ hp _ (Knows.start _)
    rw [he] at this; exact (Moved.set hv v).trans this
  · intro r hr hn
    have := keptOps c b hk (e.set j v)
    rw [he] at this
    rw [this r (by simp [hr, hn]), Env.set_ne hn]; exact h0 r hr hn

/-- A later turn has a greater number. -/
theorem turns_grow {z : Bool} {a b : Val} {t : Nat × Nat × (Nat → Val)} (h : turns z a b = some t) :
    ∀ k k', k < k' → ∃ x y, placeOf (t.2.2 k) = some x ∧ placeOf (t.2.2 k') = some y ∧ x < y := by
  intro k k' hk
  simp only [turns] at h
  split at h
  · split at h <;> cases h
    exact ⟨_, _, rfl, rfl, by omega⟩
  · cases h
    exact ⟨_, _, rfl, rfl, by omega⟩
  · cases h

theorem Val.place_some {v : Val} {m : Nat} (h : v.place = some m) : placeOf v = some (m : Int) := by
  simp only [Val.place] at h
  split at h
  · split at h
    · rename_i i hi h0
      simp only [Option.some.injEq] at h; subst h; rw [hi, Int.toNat_of_nonneg h0]
    · cases h
  · cases h

/-- No later turn comes to the place of an earlier one. -/
theorem places_apart {s : Src} {j : Reg} (hs : s.grows j = true) {g : Env} {w : Nat → Val}
    (hw : ∀ k k', k < k' → ∃ x y, placeOf (w k) = some x ∧ placeOf (w k') = some y ∧ x < y) :
    ∀ k k', k < k' → ∀ m, (s.val (g.set j (w k'))).place = some m → (s.val (g.set j (w k))).place ≠ some m := by
  intro k k' hk m h h'
  have := s.grows_less (c := j) (e := g.set j (w k)) (e' := g.set j (w k')) (fun r hr => by
    rw [Env.set_ne hr, Env.set_ne hr]) (by rw [Env.set_same, Env.set_same]; exact hw k k' hk) hs _ _
    (Val.place_some h') (Val.place_some h)
  omega

mutual

/-- The place at which `op` first touches a vector of `V`. That it touches
them nowhere else is for `placed` to say. -/
def Op.spot (V : Regs) (F : Facts) : Op → Option Src
  | .index _ a i => if V a then F i else none
  | .setIndex d _ i _ => if V d then F i else none
  | .ite _ t f => match spotAll V F t with
    | some s => some s
    | none => spotAll V F f
  | .block b | .loop b | .for_ _ _ _ _ b => spotAll V F b
  | _ => none

def spotAll (V : Regs) (F : Facts) : List Op → Option Src
  | [] => none
  | op :: ops => match op.spot V F with
    | some s => some s
    | none => spotAll V (F.after op) ops

end

end Ruchy
