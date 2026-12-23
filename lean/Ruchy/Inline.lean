import Ruchy.Whole
/-!
A call replaced by what the function does, in registers of its own.
-/
namespace Ruchy

/-- The operations before the `ret` that a body ends with, and what that gives. -/
def bodyOf (ops : List Op) : Option (List Op × Reg) :=
  match ops.getLast? with
  | some (.ret r) => some (ops.dropLast, r)
  | _ => none

theorem bodyOf_ops {ops b : List Op} {r : Reg} (h : bodyOf ops = some (b, r)) : ops = b ++ [.ret r] := by
  simp only [bodyOf] at h
  split at h
  · rename_i q hq
    obtain ⟨ys, rfl⟩ := List.getLast?_eq_some_iff.mp hq
    simp only [List.dropLast_concat, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h; rfl
  · cases h

/-- What the register `r` of a function with the parameters `rs` is called
where the call has the arguments `as` and the new registers start at `n`. -/
def called (n : Nat) (rs as : List Reg) (r : Reg) : Reg :=
  match rs, as with
  | p :: rs, a :: as => if r = p then a else called n rs as r
  | _, _ => n + r

theorem called_new {n : Nat} : ∀ {rs as : List Reg} {r : Reg}, ¬ r ∈ rs → called n rs as r = n + r
  | [], _, _, _ => by simp [called]
  | _ :: _, [], _, _ => by simp [called]
  | p :: rs, a :: as, r, h => by
    rw [called, ite_eq_right (fun q => h (by simp [q]))]
    exact called_new fun q => h (by simp [q])

theorem called_old {n : Nat} : ∀ {rs as : List Reg} {r : Reg}, r ∈ rs → as.length = rs.length → called n rs as r ∈ as
  | [], _, _, h, _ => by cases h
  | _ :: _, [], _, _, hl => by simp at hl
  | p :: rs, a :: as, r, h, hl => by
    rw [called]
    split
    · simp
    · rename_i q
      exact List.mem_cons_of_mem _ (called_old (by simpa [q] using h) (by simpa using hl))

theorem bind_called {n : Nat} : ∀ (rs as : List Reg) (e : Env), as.length = rs.length →
    ∃ e0, bindAll rs (as.map e) = some e0 ∧ ∀ r, r ∈ rs → e0 r = e (called n rs as r)
  | [], [], _, _ => ⟨_, rfl, by simp⟩
  | p :: rs, a :: as, e, hl => by
    obtain ⟨e0, h1, h2⟩ := bind_called (n := n) rs as e (by simpa using hl)
    refine ⟨e0.set p (e a), by simp only [List.map_cons, bindAll, h1, Option.map_some], fun r hr => ?_⟩
    rw [called]
    by_cases q : r = p
    · rw [ite_eq_left q, q, Env.set_same]
    · rw [ite_eq_right q, Env.set_ne q, h2 r (by simpa [q] using hr)]
  | [], _ :: _, _, hl => by simp at hl
  | _ :: _, [], _, hl => by simp at hl

/-- The conditions of `g` checked in place, with its registers called as `f`
says. Where one does not hold the call is made, which says so, and nothing
follows it. -/
def checks (f : Reg → Reg) (d : Reg) (g : String) (args : List Reg) : List Cond → List Op
  | [] => []
  | k :: ks => mapAll f k.ops ++ .ite (f k.reg) [] [.call d g args, .loop []] :: checks f d g args ks

/-- Operations that go on to what follows them, read what is in `S` or what
they wrote, write nothing of `S`, and leave something in `r`. -/
def fits (S : Regs) (ops : List Op) (r : Reg) : Bool :=
  allStay false 0 ops && allKeep S ops && (match flowAll S ops with
    | some S' => S' r
    | none => false)

theorem loop_nil (c : Ctx) : ∀ (n : Nat) (e : Env), (loopN (evalOps c []) n e).bad
  | 0, _ => trivial
  | n + 1, e => by
    rw [loopN_succ]
    have : (evalOps c [] e).turn (loopN (evalOps c []) n) = loopN (evalOps c []) n e := by simp [evalOps, Res.turn]
    rw [this]; exact loop_nil c n e

theorem call_ends (c : Ctx) (d : Reg) (g : String) (args : List Reg) (e : Env) :
    (evalOps c [.call d g args, .loop []] e).bad := by
  rw [evalOps_cons]
  simp only [evalOp]
  cases c.call g (args.map e) with
  | ok v =>
    show (evalOps c [.loop []] _).bad
    rw [evalOps_one]; simp only [evalOp]; exact loop_nil c _ _
  | _ => trivial

/-- What a renaming must be for the registers outside `S` to be new ones. -/
structure Moves (n : Nat) (S : Regs) (f : Reg → Reg) : Prop where
  apart : ∀ d r, (!S d) = true → f r = f d → r = d
  new : ∀ d, (!S d) = true → n ≤ f d

theorem called_moves {n : Nat} {rs as : List Reg} (hl : as.length = rs.length) (ha : ∀ a, a ∈ as → a < n) :
    Moves n (fun x => rs.contains x) (called n rs as) where
  apart d r hd h := by
    have hd : ¬ d ∈ rs := by simpa using hd
    rw [called_new hd] at h
    by_cases hr : r ∈ rs
    · exact absurd (ha _ (called_old (n := n) hr hl)) (by rw [h]; exact Nat.not_lt.mpr (Nat.le_add_right n d))
    · rw [called_new hr] at h; exact Nat.add_left_cancel h
  new d hd := by
    have hd : ¬ d ∈ rs := by simpa using hd
    rw [called_new hd]; exact Nat.le_add_right n d

/-- Fitting operations, and what they are called in the place of the call. -/
theorem fits_run {c : Ctx} {n : Nat} {S : Regs} {f : Reg → Reg} (hf : Moves n S f) {ops : List Op} {r : Reg}
    (h : fits S ops r = true) {e e' : Env} (hs : Sim S f e e') :
    (∃ a a', evalOps c ops e = .next a ∧ evalOps c (mapAll f ops) e' = .next a' ∧ a r = a' (f r) ∧
      Sim S f a a' ∧ (∀ x, S x = true → a x = e x) ∧ ∀ x, x < n → a' x = e' x) ∨
    ((evalOps c ops e).bad ∧ (evalOps c (mapAll f ops) e').bad) := by
  simp only [fits, Bool.and_eq_true] at h
  obtain ⟨⟨h1, h2⟩, h3⟩ := h
  obtain ⟨S', hS', hr⟩ : ∃ S', flowAll S ops = some S' ∧ S' r = true := by
    split at h3
    · rename_i S' q; exact ⟨S', q, h3⟩
    · cases h3
  have hw : allKeep (fun r => !(!S r)) ops = true := by simpa using h2
  have st := staysOps c ops 0 h1 e
  have fl := (flowIn (W := fun r => !S r) (Ctx.Eqv.rfl c) hf.apart ops S S' hw hS' e e' hs).no_brk
    (Q' := fun _ _ => False) st
  have kp := keptOps c ops (p := S) h2 e
  have low : allKeep (fun x => decide (x < n)) (mapAll f ops) = true := by
    rw [allKeep_map, allKeep_on (W := fun r => !S r) (q := fun _ => !true) (fun x hx => ?_) ops hw]
    · exact keeps_none ops
    · simpa using hf.new x hx
  have kp' := keptOps c _ low e'
  cases he : evalOps c ops e with
  | next a =>
    rw [he] at fl kp; obtain ⟨a', q, sim⟩ := fl; rw [q] at kp' ⊢
    exact Or.inl ⟨a, a', rfl, rfl, sim r hr, fun x hx => sim x (flowAll_grows ops S S' hS' x hx),
      fun x hx => kp x hx, fun x hx => kp' x (by simpa using hx)⟩
  | brk m a => rw [he] at fl; obtain ⟨_, _, q⟩ := fl; exact q.elim
  | ret v => rw [he] at st; cases st
  | _ => rw [he] at fl; exact Or.inr ⟨trivial, fl⟩

theorem checks_run {c : Ctx} {n : Nat} {S : Regs} {f : Reg → Reg} (hf : Moves n S f) {flt : Fault} {d : Reg}
    {g : String} {args : List Reg} : ∀ (ks : List Cond) (e e' : Env),
      ks.all (fun k => fits S k.ops k.reg) = true → Sim S f e e' →
      (∃ v e1, evalConds c flt ks e = .ok v ∧ evalOps c (checks f d g args ks) e' = .next e1 ∧
        Sim S f e e1 ∧ ∀ x, x < n → e1 x = e' x) ∨
      ((evalConds c flt ks e).bad ∧ (evalOps c (checks f d g args ks) e').bad)
  | [], e, e', _, h => Or.inl ⟨_, e', rfl, by simp [checks, evalOps], h, fun _ _ => rfl⟩
  | k :: ks, e, e', hc, h => by
    simp only [List.all_cons, Bool.and_eq_true] at hc
    rw [checks, evalOps_append]; simp only [evalConds]
    rcases fits_run (c := c) hf hc.1 h with ⟨a, a', q1, q2, ek, sim, kp, kp'⟩ | ⟨q1, q2⟩
    · have go : (Res.next a').andThen (evalOps c (.ite (f k.reg) [] [.call d g args, .loop []] :: checks f d g args ks))
          = (evalOp c (.ite (f k.reg) [] [.call d g args, .loop []]) a').andThen (evalOps c (checks f d g args ks)) :=
        evalOps_cons c _ _ a'
      rw [q1, q2, go]
      simp only
      cases hv : a k.reg with
      | bool t =>
        cases t with
        | true =>
          have hi : evalOp c (.ite (f k.reg) [] [.call d g args, .loop []]) a' = .next a' := by
            simp only [evalOp, ← ek, hv, evalOps]
          rw [hi]
          rcases checks_run hf (flt := flt) (d := d) (g := g) (args := args) ks a a' hc.2 sim with
            ⟨v, a1, q1, q2, q3, q4⟩ | ⟨q1, q2⟩
          · exact Or.inl ⟨v, a1, q1, q2, fun r hr => (kp r hr).symm.trans (q3 r hr), fun x hx => by
              rw [q4 x hx, kp' x hx]⟩
          · exact Or.inr ⟨q1, q2⟩
        | false =>
          have hi : evalOp c (.ite (f k.reg) [] [.call d g args, .loop []]) a' =
              evalOps c [.call d g args, .loop []] a' := by simp only [evalOp, ← ek, hv]
          rw [hi]
          exact Or.inr ⟨trivial, Res.bad_andThen (call_ends c d g args a') _⟩
      | _ =>
        have hi : evalOp c (.ite (f k.reg) [] [.call d g args, .loop []]) a' = .stuck := by
          simp only [evalOp, ← ek, hv]
        rw [hi]; exact Or.inr ⟨trivial, trivial⟩
    · refine Or.inr ⟨?_, Res.bad_andThen q2 _⟩
      cases hq : evalOps c k.ops e <;> rw [hq] at q1 <;> first | exact False.elim q1 | trivial

/-- The first `n` registers. -/
def firsts (n : Nat) : Regs := fun r => decide (r < n)

/-- Whether the body `b` of `h`, which gives `r`, may stand for a call. A
function with `ensures` keeps its calls: they are checked too. -/
def inlinable (n : Nat) (d : Reg) (args : List Reg) (h : Func) (b : List Op) (r : Reg) : Bool :=
  h.ensures.isEmpty && args.length == h.params.length && decide (d < n) && args.all (fun a => decide (a < n))
    && h.requires.all (fun k => fits (fun x => h.params.contains x) k.ops k.reg)
    && fits (fun x => h.params.contains x) b r

/-- A call replaced by the body of the function in `p`, whose registers are
`n` on, but for its parameters: they are the arguments. -/
def inline (p : Prog) (n : Nat) : Op → Option (List Op)
  | .call d g args =>
    match p.find? (·.name = g) with
    | some h =>
      match bodyOf h.body with
      | some (b, r) =>
        let f := called n h.params args
        if inlinable n d args h b r then
          some (checks f d g args h.requires ++ (mapAll f b ++ [.move d (f r)]))
        else none
      | none => none
    | none => none
  | _ => none

theorem Rel.of_bad {R Q : Env → Env → Prop} {a b : Res} (ha : a.bad) (hb : b.bad) : Rel R Q a b := by
  cases a <;> first | exact hb | exact False.elim ha

/-- What `inline` makes of the call gives in `c` what the function gives there. -/
theorem inline_rel {p : Prog} {n : Nat} {d : Reg} {g : String} {args : List Reg} {new : List Op}
    (hi : inline p n (.call d g args) = some new) : ∃ h, p.find? (·.name = g) = some h ∧
      ∀ (c : Ctx) (e e' : Env), Agree (firsts n) e e' →
        Rel (Agree (firsts n)) (fun _ _ => False) ((h.run c (args.map e)).into d e) (evalOps c new e') := by
  simp only [inline] at hi
  split at hi
  · rename_i h hh
    split at hi
    · rename_i b r hb
      split at hi
      · rename_i hc
        simp only [inlinable, Bool.and_eq_true, List.isEmpty_iff, beq_iff_eq, decide_eq_true_eq, List.all_eq_true] at hc
        obtain ⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩, h6⟩ := hc
        simp only [Option.some.injEq] at hi; subst hi
        refine ⟨h, hh, fun c e e' he => ?_⟩
        have hargs : args.map e = args.map e' :=
          List.map_congr_left fun a ha => he a (by simpa [firsts] using h4 a ha)
        have hf := called_moves (n := n) h2 h4
        obtain ⟨e0, b1, s1⟩ := bind_called (n := n) h.params args e' h2
        have sim1 : Sim (fun x => h.params.contains x) (called n h.params args) e0 e' :=
          fun r hr => s1 r (by simpa using hr)
        rw [evalOps_append, hargs]
        simp only [Func.run, b1]
        rcases checks_run (c := c) hf (flt := .requires h.name) (d := d) (g := g) (args := args) h.requires e0 e'
          (List.all_eq_true.mpr h5) sim1 with ⟨v, e2, q1, q2, sim2, k2⟩ | ⟨q1, q2⟩
        · rw [q1, q2]
          show Rel _ _ _ (evalOps c (mapAll (called n h.params args) b ++ [.move d (called n h.params args r)]) e2)
          rw [bodyOf_ops hb, evalOps_append, evalOps_append]
          rcases fits_run (c := c) hf h6 sim2 with ⟨a, a', w1, w2, er, _, _, k3⟩ | ⟨w1, w2⟩
          · have r1 : (Res.next a).andThen (evalOps c [.ret r]) = .ret (a r) := by simp [Res.andThen, evalOps, evalOp]
            have r2 : (Res.next a').andThen (evalOps c [.move d (called n h.params args r)]) =
                .next (a'.set d (a' (called n h.params args r))) := by simp [Res.andThen, evalOps, evalOp]
            rw [w1, w2, r1, r2]
            simp only [h1, evalConds]
            refine ⟨_, rfl, fun x hx => ?_⟩
            by_cases q : x = d
            · subst q; rw [Env.set_same, Env.set_same, er]
            · have hx' : x < n := by simpa [firsts] using hx
              rw [Env.set_ne q, Env.set_ne q, he x hx, k3 x hx', k2 x hx']
          · refine Rel.of_bad ?_ (Res.bad_andThen w2 _)
            cases hq : evalOps c b e0 <;> rw [hq] at w1 <;> first | exact False.elim w1 | trivial
        · refine Rel.of_bad ?_ (Res.bad_andThen q2 _)
          cases hq : evalConds c (.requires h.name) h.requires e0 <;> rw [hq] at q1 <;>
            first | exact False.elim q1 | trivial
      · cases hi
    · cases hi
  · cases hi

/-- A call replaced by the body of its function. -/
theorem inline_eqv {p p' : Prog} {name : String} {path : Path} {k n : Nat}
    (h : p.edit name (firsts n) (one (firsts n) k (inline p n)) path = some p') : p.Eqv p' := by
  have is_call : ∀ op new, inline p n op = some new → ∃ d g args, op = .call d g args := by
    intro op new h
    cases op with
    | call d g args => exact ⟨d, g, args, rfl⟩
    | _ => simp only [inline] at h; cases h
  refine Prog.edit_eqv h (fun prim m => ?_) (fun prim m => ?_)
  · refine one_lifts (Toward.lifts (Ctx.Le.rfl _) _) fun op new hn => ?_
    obtain ⟨d, g, args, rfl⟩ := is_call op new hn
    obtain ⟨h, hh, hr⟩ := inline_rel hn
    intro e e' he
    rw [evalOps_one]; simp only [evalOp]
    cases hq : (p.ctx prim m).call g (args.map e) with
    | ok v =>
      have hq : p.run prim m g (args.map e) = .ok v := hq
      cases m with
      | zero => cases hq
      | succ m =>
        rw [Prog.run_find hh] at hq
        have up := p.ctx_grows prim m
        have := Func.run_leads up h (Toward.all up h.body) _ _ hq
        have hr := hr (p.ctx prim (m + 1)) e e' he
        rw [show h.run (p.ctx prim (m + 1)) (args.map e) = .ok v from this] at hr
        exact (hr.mono (fun _ _ q => q) fun _ _ q => q.elim).leads
    | _ => trivial
  · refine one_lifts (Toward.lifts (p.ctx_grows prim m) _).flip fun op new hn => ?_
    obtain ⟨d, g, args, rfl⟩ := is_call op new hn
    obtain ⟨h, hh, hr⟩ := inline_rel hn
    intro e e' he
    rw [evalOps_one]; simp only [evalOp]
    have hr := hr (p.ctx prim m) e' e fun r hr => (he r hr).symm
    rw [show (p.ctx prim (m + 1)).call g (args.map e') = h.run (p.ctx prim m) (args.map e') from Prog.run_find hh _]
    exact ((hr.mono (fun _ _ q => q) fun _ _ q => q.elim).symm.leads).mono fun _ _ q r hr => (q r hr).symm

end Ruchy
