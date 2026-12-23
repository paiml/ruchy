import Ruchy.Ir
/-!
When two runs count as the same: both go on, leave or return alike, or
neither gives a value. Which fault it was, and whether it was one, is not
compared, so operations may change places.
-/
namespace Ruchy

/-- No value: a fault, no meaning, or not ended in the turns it had. -/
def Res.bad : Res → Prop
  | .fault _ | .stuck | .timeout => True
  | _ => False

def Out.bad : Out → Prop
  | .ok _ => False
  | _ => True

/-- `R` holds of the registers if both go on, `Q` if both `break`. -/
def Rel (R Q : Env → Env → Prop) : Res → Res → Prop
  | .next e, r => ∃ e', r = .next e' ∧ R e e'
  | .brk n e, r => ∃ e', r = .brk n e' ∧ Q e e'
  | .ret v, r => r = .ret v
  | .fault _, r | .stuck, r | .timeout, r => r.bad

def Out.Eqv : Out → Out → Prop
  | .ok v, o => o = .ok v
  | .fault _, o | .stuck, o | .timeout, o => o.bad

/-- The functions that `c` and `c'` call are the same. -/
structure Ctx.Eqv (c c' : Ctx) : Prop where
  call : ∀ f args, (c.call f args).Eqv (c'.call f args)
  prim : c.prim = c'.prim
  turns : c.turns = c'.turns

theorem Out.Eqv.rfl (o : Out) : o.Eqv o := by cases o <;> simp [Out.Eqv, Out.bad]

theorem Ctx.Eqv.rfl (c : Ctx) : c.Eqv c := ⟨fun _ _ => Out.Eqv.rfl _, Eq.refl _, Eq.refl _⟩

theorem Rel.mono {R R' Q Q' : Env → Env → Prop} {r r' : Res} (h : Rel R Q r r')
    (hR : ∀ e e', R e e' → R' e e') (hQ : ∀ e e', Q e e' → Q' e e') : Rel R' Q' r r' := by
  cases r with
  | next e => obtain ⟨e', h, k⟩ := h; exact ⟨e', h, hR _ _ k⟩
  | brk n e => obtain ⟨e', h, k⟩ := h; exact ⟨e', h, hQ _ _ k⟩
  | _ => exact h

theorem Rel.trans {R S U Q P V : Env → Env → Prop} {a b c : Res} (h : Rel R Q a b)
    (k : Rel S P b c) (hR : ∀ x y z, R x y → S y z → U x z) (hQ : ∀ x y z, Q x y → P y z → V x z) :
    Rel U V a c := by
  have hbad : b.bad → c.bad := by cases b <;> simp_all [Rel, Res.bad]
  cases a with
  | next e =>
    obtain ⟨e', rfl, h⟩ := h; obtain ⟨e'', rfl, k⟩ := k; exact ⟨e'', rfl, hR _ _ _ h k⟩
  | brk n e =>
    obtain ⟨e', rfl, h⟩ := h; obtain ⟨e'', rfl, k⟩ := k; exact ⟨e'', rfl, hQ _ _ _ h k⟩
  | ret v => cases h; exact k
  | _ => exact hbad h

def Res.andThen (r : Res) (k : Env → Res) : Res :=
  match r with
  | .next e => k e
  | r => r

theorem Res.bad_andThen {r : Res} (h : r.bad) (k : Env → Res) : (r.andThen k).bad := by
  cases r <;> simp_all [Res.bad, Res.andThen]

theorem Res.bad_leave {r : Res} (h : r.bad) : r.leave.bad := by
  cases r <;> simp_all [Res.bad, Res.leave]

theorem Rel.andThen {R Q S : Env → Env → Prop} {r r' : Res} {k k' : Env → Res}
    (h : Rel R Q r r') (hk : ∀ e e', R e e' → Rel S Q (k e) (k' e')) :
    Rel S Q (r.andThen k) (r'.andThen k') := by
  cases r with
  | next e => obtain ⟨e', rfl, h⟩ := h; exact hk _ _ h
  | brk n e => obtain ⟨e', rfl, h⟩ := h; exact ⟨e', rfl, h⟩
  | ret v => cases h; rfl
  | _ => exact Res.bad_andThen h _

theorem andThen_assoc (r : Res) (k l : Env → Res) :
    (r.andThen k).andThen l = r.andThen fun e => (k e).andThen l := by cases r <;> rfl

theorem evalOps_cons (c : Ctx) (op : Op) (ops : List Op) (e : Env) :
    evalOps c (op :: ops) e = (evalOp c op e).andThen (evalOps c ops) := by
  simp only [evalOps, Res.andThen]
  cases evalOp c op e <;> rfl

theorem evalOps_append (c : Ctx) (a b : List Op) (e : Env) :
    evalOps c (a ++ b) e = (evalOps c a e).andThen (evalOps c b) := by
  induction a generalizing e with
  | nil => simp [evalOps, Res.andThen]
  | cons op ops ih =>
    simp only [List.cons_append, evalOps_cons, andThen_assoc]
    congr 1; funext e; exact ih e

theorem andThen_nil (c : Ctx) (r : Res) : r.andThen (evalOps c []) = r := by
  cases r <;> simp [Res.andThen, evalOps]

/-- The same registers, or no value in both. -/
abbrev Res.Same : Res → Res → Prop := Rel Eq Eq

theorem Res.Same.rfl (r : Res) : r.Same r := by cases r <;> simp [Rel, Res.bad]

theorem Res.Same.symm {r r' : Res} (h : r.Same r') : r'.Same r := by
  cases r <;> cases r' <;> simp_all [Rel, Res.bad]

theorem Res.Same.trans {a b c : Res} (h : a.Same b) (k : b.Same c) : a.Same c :=
  Rel.trans h k (fun _ _ _ => Eq.trans) (fun _ _ _ => Eq.trans)

theorem Env.set_same (e : Env) (d : Reg) (v : Val) : (e.set d v) d = v := by simp [Env.set]

theorem Env.set_ne {e : Env} {d r : Reg} {v : Val} (h : r ≠ d) : (e.set d v) r = e r := by
  simp [Env.set, h]

theorem Env.set_set (e : Env) (d : Reg) (v w : Val) : (e.set d v).set d w = e.set d w := by
  funext r; simp only [Env.set]; split <;> rfl

theorem Env.set_comm (e : Env) {d d' : Reg} (h : d ≠ d') (v w : Val) :
    (e.set d v).set d' w = (e.set d' w).set d v := by
  funext r; simp only [Env.set]
  by_cases h1 : r = d <;> by_cases h2 : r = d' <;> simp_all

theorem Rel.leave {R : Env → Env → Prop} {r r' : Res} (h : Rel R R r r') :
    Rel R R r.leave r'.leave := by
  cases r with
  | next e => obtain ⟨e', rfl, h⟩ := h; exact ⟨e', rfl, h⟩
  | brk n e => obtain ⟨e', rfl, h⟩ := h; cases n <;> exact ⟨e', rfl, h⟩
  | ret v => cases h; rfl
  | _ => exact Res.bad_leave h

/-- What a loop does after a turn. -/
def Res.turn (r : Res) (k : Env → Res) : Res :=
  match r with
  | .next e => k e
  | r => r.leave

theorem forN_succ (b : Env → Res) (i : Reg) {w : Nat → Val} (lo n : Nat) (e : Env) :
    forN b i w lo (n + 1) e = (b (e.set i (w lo))).turn (forN b i w (lo + 1) n) := rfl

theorem forN_start (b : Env → Res) (i : Reg) {w : Nat → Val} (v : Val) (n lo : Nat) (e : Env) :
    forN b i w lo n (e.set i v) = forN b i w lo n e := by
  cases n <;> simp [forN, Env.set_set]

theorem loopN_succ (b : Env → Res) (n : Nat) (e : Env) :
    loopN b (n + 1) e = (b e).turn (loopN b n) := rfl

theorem Rel.turn {R Q : Env → Env → Prop} {r r' : Res} {k k' : Env → Res}
    (h : Rel R Q r r') (hQ : ∀ e e', Q e e' → R e e') (hk : ∀ e e', R e e' → Rel R Q (k e) (k' e')) :
    Rel R Q (r.turn k) (r'.turn k') := by
  cases r with
  | next e => obtain ⟨e', rfl, h⟩ := h; exact hk _ _ h
  | brk n e => obtain ⟨e', rfl, h⟩ := h; cases n <;> first | exact ⟨e', rfl, hQ _ _ h⟩ | exact ⟨e', rfl, h⟩
  | ret v => cases h; rfl
  | _ => cases r' <;> first | trivial | exact False.elim h

theorem forN_rel {R Q : Env → Env → Prop} {b b' : Env → Res} {i i' : Reg} {w : Nat → Val}
    (hQ : ∀ e e', Q e e' → R e e')
    (hset : ∀ e e' v, R e e' → R (e.set i v) (e'.set i' v))
    (hb : ∀ e e', R e e' → Rel R Q (b e) (b' e')) :
    ∀ (n lo : Nat) (e e' : Env), R e e' → Rel R Q (forN b i w lo n e) (forN b' i' w lo n e') := by
  intro n
  induction n with
  | zero => intro lo e e' h; exact ⟨_, rfl, hset _ _ _ h⟩
  | succ n ih =>
    intro lo e e' h
    rw [forN_succ, forN_succ]
    exact (hb _ _ (hset _ _ _ h)).turn hQ fun _ _ h => ih _ _ _ h

theorem loopN_rel {R Q : Env → Env → Prop} {b b' : Env → Res} (hQ : ∀ e e', Q e e' → R e e')
    (hb : ∀ e e', R e e' → Rel R Q (b e) (b' e')) :
    ∀ (n : Nat) (e e' : Env), R e e' → Rel R Q (loopN b n e) (loopN b' n e') := by
  intro n
  induction n with
  | zero => intro e e' _; simp [loopN, Rel, Res.bad]
  | succ n ih =>
    intro e e' h
    rw [loopN_succ, loopN_succ]
    exact (hb _ _ h).turn hQ fun _ _ h => ih _ _ h

end Ruchy
