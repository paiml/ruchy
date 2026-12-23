import Ruchy.Jam
/-!
`for i in lo..hi { b }` in rounds of `u` turns, and the turns that are left.
What stands for a round is a parameter: `Works` says what it must do.
-/
namespace Ruchy

/-- A round: `t * u` and the first `i`, then `body` for the `u` turns. The
registers from `n` on are `u`, 0, the test, the width, the number of rounds,
`t`, `t * u`, the first `i`, and one that `body` may use. -/
def round (n : Nat) (lo : Reg) (body : List Op) : List Op :=
  .bin (n + 6) .mul (n + 5) n :: .bin (n + 7) .add lo (n + 6) :: body

/-- The rounds, and the turns that are left. -/
def inRounds (n : Nat) (i lo hi : Reg) (b body : List Op) : List Op :=
  .bin (n + 3) .sub hi lo :: .bin (n + 4) .div (n + 3) n ::
    .for_ false (n + 5) (n + 1) (n + 4) (round n lo body) ::
    [.bin (n + 6) .mul (n + 4) n, .bin (n + 7) .add lo (n + 6), .for_ false i (n + 7) hi b]

/-- `for i in lo..hi { b }` with `body` for `u` turns. The sums with 0 give
no value where the loop gives none: if `lo` or `hi` is no number. -/
def rounds (n u : Nat) (i lo hi : Reg) (b body : List Op) : List Op :=
  .const n (.nat u) :: .const (n + 1) (.nat 0) :: .bin (n + 2) .le lo hi ::
    .bin (n + 3) .add hi (n + 1) ::
    [.ite (n + 2) (inRounds n i lo hi b body) [.bin (n + 3) .add lo (n + 1)]]

/-- What `body` must do: the `u` turns from `x` on, if `n + 7` holds `x`. -/
structure Works (c : Ctx) (T : Regs) (n u : Nat) (i : Reg) (b body : List Op) : Prop where
  run : ∀ x e e', Agree T e e' → e' (n + 7) = .nat x → x + u ≤ natEnd →
    Rel (Agree T) (fun _ _ => False) (forN (evalOps c b) i .nat x u e) (evalOps c body e')
  keeps : allKeep (fun r => decide (n ≤ r) && decide (r < n + 6)) body = true

/-- What the loop itself must be like. -/
def roundable (T : Regs) (n u : Nat) (i lo hi : Reg) (b : List Op) : Bool :=
  0 < u && u < natEnd && T lo && T hi && !T i && hi != i && lo != i && decide (lo < n) && decide (hi < n)
    && (flowAll (T.add i) b).isSome && allStay true 0 b
    && allKeep (fun r => r == i || r == lo || r == hi) b

theorem forN_split {b : Env → Res} {i : Reg} {w : Nat → Val} {x : Bool} (hb : ∀ e, (b e).Stays x 0) :
    ∀ (a r lo : Nat) (e : Env),
      forN b i w lo (a + r) e = (forN b i w lo a e).andThen (forN b i w (lo + a) r) := by
  intro a
  induction a with
  | zero => intro r lo e; simp [forN, Res.andThen, forN_start]
  | succ a ih =>
    intro r lo e
    have hr : a + 1 + r = (a + r) + 1 := by omega
    have hl : lo + (a + 1) = lo + 1 + a := by omega
    have := hb (e.set i (w lo))
    rw [hr, hl, forN_succ, forN_succ]
    revert this
    cases b (e.set i (w lo)) <;> intro this
    · exact ih _ _ _
    · exact absurd this (Nat.not_lt_zero _)
    all_goals rfl

/-- What holds of the original's registers may be added. -/
theorem Rel.kept {R Q : Env → Env → Prop} {r r' : Res} {p : Reg → Bool} {e : Env}
    (h : Rel R Q r r') (hk : r.Kept p e) :
    Rel (fun a a' => R a a' ∧ ∀ x, p x = true → a x = e x) Q r r' := by
  cases r with
  | next a => obtain ⟨a', q, h⟩ := h; exact ⟨a', q, h, hk⟩
  | _ => exact h

/-- And of the other's. -/
theorem Rel.kept' {R Q : Env → Env → Prop} {r r' : Res} {p : Reg → Bool} {e : Env}
    (h : Rel R Q r r') (hk : r'.Kept p e) :
    Rel (fun a a' => R a a' ∧ ∀ x, p x = true → a' x = e x) Q r r' := by
  cases r with
  | next a => obtain ⟨a', q, h⟩ := h; rw [q] at hk; exact ⟨a', q, h, hk⟩
  | _ => exact h

/-- What does not `break` goes on after a turn as after anything else. -/
theorem Rel.turn_right {R : Env → Env → Prop} {r r' : Res} (h : Rel R (fun _ _ => False) r r')
    (k : Env → Res) : r'.turn k = r'.andThen k := by
  cases r with
  | next a => obtain ⟨a', q, _⟩ := h; rw [q]; rfl
  | brk n a => obtain ⟨_, _, q⟩ := h; exact q.elim
  | ret v => cases h; rfl
  | _ => cases r' <;> first | rfl | exact False.elim h

theorem below {r n j k : Nat} (h : r < n + j) (hk : j ≤ k) : r ≠ n + k := by omega

/-- What holds before each round. -/
structure Inv (T : Regs) (n u l h : Nat) (lo hi : Reg) (e e' : Env) : Prop where
  ag : Agree T e e'
  lo : e lo = .nat l
  hi : e hi = .nat h
  u : e' n = .nat u

theorem inner_rounds {c : Ctx} {T : Regs} {n u l h : Nat} {i lo hi : Reg} {b body : List Op}
    (w : Works c T n u i b body) (hr : roundable T n u i lo hi b = true)
    (hT : ∀ r, T r = true → r < n) (hh : h < natEnd) :
    ∀ (m t : Nat) (e e' : Env), Inv T n u l h lo hi e e' → l + (t + m) * u ≤ h →
      Rel (fun a a' => Inv T n u l h lo hi a a' ∧ ∀ r, n ≤ r → r < n + 5 → a' r = e' r)
        (fun _ _ => False)
        (forN (evalOps c b) i .nat (l + t * u) (m * u) e)
        (forN (evalOps c (round n lo body)) (n + 5) .nat t m e') := by
  simp only [roundable, Bool.and_eq_true, decide_eq_true_eq, bne_iff_ne, Bool.not_eq_true'] at hr
  obtain ⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨hu, _⟩, tlo⟩, thi⟩, ti⟩, hii⟩, hli⟩, hlo⟩, hhi⟩, hflow⟩, hs⟩, hb⟩ := hr
  have t5 : ∀ j, T (n + j) = false := fun j => by
    cases q : T (n + j) with
    | false => rfl
    | true => exact absurd (hT _ q) (Nat.not_lt.mpr (Nat.le_add_right n j))
  intro m
  induction m with
  | zero =>
    intro t e e' hinv _
    simp only [Nat.zero_mul, forN]
    refine ⟨_, rfl, ⟨(hinv.ag.set_left ti _).set_right (t5 5) _, ?_, ?_, ?_⟩, fun r hr hr5 => ?_⟩
    · rw [Env.set_ne hli, hinv.lo]
    · rw [Env.set_ne hii, hinv.hi]
    · rw [Env.set_ne (by omega : n ≠ n + 5), hinv.u]
    · rw [Env.set_ne (below hr5 (Nat.le_refl 5))]
  | succ m ih =>
    intro t e e' hinv hle
    have hstay : ∀ e, (evalOps c b e).Stays true 0 := staysOps c b 0 hs
    have e1 : (m + 1) * u = u + m * u := by rw [Nat.succ_mul, Nat.add_comm]
    have e2 : l + t * u + u = l + (t + 1) * u := by rw [Nat.succ_mul, Nat.add_assoc]
    have e3 : (t + (m + 1)) * u = t * u + u + m * u := by
      rw [show t + (m + 1) = t + 1 + m by omega, Nat.add_mul, Nat.succ_mul]
    have hle' : l + (t * u + u + m * u) ≤ h := by rw [← e3]; exact hle
    have hroom : l + t * u + u ≤ natEnd := by omega
    have htu : t * u < natEnd := by omega
    have hlt : l + t * u < natEnd := by omega
    rw [e1, forN_split hstay, e2, forN_succ]
    let x' := ((e'.set (n + 5) (.nat t)).set (n + 6) (.nat (t * u))).set (n + 7) (.nat (l + t * u))
    have hl' : e' lo = .nat l := by rw [← hinv.ag lo tlo, hinv.lo]
    have hround : evalOps c (round n lo body) (e'.set (n + 5) (.nat t)) = evalOps c body x' := by
      rw [round, run_bin (v := .nat (t * u)), run_bin (v := .nat (l + t * u))]
      · rw [Env.set_same, Env.set_ne (below hlo (Nat.zero_le 6)), Env.set_ne (below hlo (Nat.zero_le 5)), hl']
        simp only [bin, natBin, natOut, ite_eq_left hlt]
      · rw [Env.set_same, Env.set_ne (by omega : n ≠ n + 5), hinv.u]
        simp only [bin, natBin, natOut, ite_eq_left htu]
    have hag1 : Agree T e x' := ((hinv.ag.set_right (t5 5) _).set_right (t5 6) _).set_right (t5 7) _
    have h1 := w.run (l + t * u) e x' hag1 (Env.set_same _ _ _) hroom
    have hkept : ∀ e, (evalOps c b e).Kept (fun r => r == lo || r == hi) e :=
      keptOps c b (allKeep_mono hb (by intro r hr; simp at hr ⊢; rcases hr with k | k <;> simp [k]))
    have h2 := (h1.kept (forN_kept (by simp [hli.symm, hii.symm]) hkept u (l + t * u) e)).kept'
      (keptOps c body w.keeps x')
    rw [hround, h1.turn_right]
    refine h2.andThen ?_
    intro a a' ⟨⟨hag, hold⟩, hnew⟩
    have hsame : ∀ r, n ≤ r → r < n + 5 → a' r = e' r := by
      intro r hr hr5
      rw [hnew r (by simp only [Bool.and_eq_true, decide_eq_true_eq]; exact ⟨hr, Nat.lt_succ_of_lt hr5⟩)]
      show (((e'.set (n + 5) (.nat t)).set (n + 6) (.nat (t * u))).set (n + 7) (.nat (l + t * u))) r = e' r
      rw [Env.set_ne (below hr5 (by decide)), Env.set_ne (below hr5 (by decide)),
        Env.set_ne (below hr5 (by decide))]
    have hinv' : Inv T n u l h lo hi a a' :=
      ⟨hag, (hold lo (by simp)).trans hinv.lo, (hold hi (by simp)).trans hinv.hi,
        (hsame n (Nat.le_refl _) (by omega)).trans hinv.u⟩
    have := ih (t + 1) a a' hinv' (by rw [show t + 1 + m = t + (m + 1) by omega]; exact hle)
    exact this.mono (fun _ _ ⟨p, q⟩ => ⟨p, fun r hr hr5 => (q r hr hr5).trans (hsame r hr hr5)⟩)
      (fun _ _ h => h)

/-- Two runs of one loop from registers that agree. -/
theorem loop_agree {c : Ctx} {T : Regs} {i : Reg} {b : List Op}
    (hflow : (flowAll (T.add i) b).isSome = true) (n lo : Nat)
    {e e' : Env} (h : Agree T e e') :
    Rel (Agree T) (Agree T) (forN (evalOps c b) i .nat lo n e) (forN (evalOps c b) i .nat lo n e') := by
  obtain ⟨S', hS'⟩ := Option.isSome_iff_exists.mp hflow
  rw [← forN_start _ i (.nat 0), ← forN_start _ i (.nat 0) (e := e')]
  have start : Agree (T.add i) (e.set i (.nat 0)) (e'.set i (.nat 0)) := by
    intro r hr
    by_cases k : r = i
    · subst k; rw [Env.set_same, Env.set_same]
    · simp only [Regs.add, Bool.or_eq_true, beq_iff_eq, k, false_or] at hr
      rw [Env.set_ne k, Env.set_ne k, h r hr]
  refine (forN_rel (R := Agree (T.add i)) (Q := Agree (T.add i)) (fun _ _ k => k)
    (fun a a' v k r hr => ?_) (fun a a' k => ?_) n lo _ _ start).mono ?_ ?_
  · by_cases q : r = i
    · subst q; rw [Env.set_same, Env.set_same]
    · rw [Env.set_ne q, Env.set_ne q, k r hr]
  · have := flowOps (Ctx.Eqv.rfl c) (f := id) (fun _ _ h => h) b _ S' hS' a a' k
    rw [mapAll_id] at this
    exact this.mono (fun _ _ q r hr => q r (flowAll_grows b _ S' hS' r hr)) fun _ _ q => q
  · exact fun _ _ q r hr => q r (T.sub_add i r hr)
  · exact fun _ _ q r hr => q r (T.sub_add i r hr)

theorem bin_nat {op : BinOp} {a : Val} {y : Nat} {v : Val} (h : bin op a (.nat y) = .ok v) :
    ∃ x, a = .nat x := by
  cases a <;> first | exact ⟨_, rfl⟩ | (simp only [bin] at h; cases h)

theorem run_bin_bad {c : Ctx} {d a b : Reg} {op : BinOp} {ops : List Op} {e : Env}
    (h : ∀ v, bin op (e a) (e b) ≠ .ok v) : (evalOps c (.bin d op a b :: ops) e).bad := by
  rw [evalOps_cons]; simp only [evalOp]
  cases q : bin op (e a) (e b) with
  | ok v => exact absurd q (h v)
  | _ => trivial

theorem natOut_ok {n : Nat} (h : n < natEnd) : natOut n = .ok (.nat n) := ite_eq_left h

theorem natOut_lt {n : Nat} {v : Val} (h : natOut n = .ok v) : n < natEnd := by
  by_cases k : n < natEnd
  · exact k
  · rw [natOut, ite_eq_right k] at h; cases h

/-- The turns that are left when the rounds are done. -/
theorem rest_rel {c : Ctx} {T : Regs} {n u l h m : Nat} {i lo hi : Reg} {b : List Op}
    (hlo : lo < n) (hhi : hi < n) (tlo : T lo = true) (thi : T hi = true) (hih : i ≠ hi)
    (t5 : ∀ j, T (n + j) = false) (hflow : (flowAll (T.add i) b).isSome = true)
    (hb : allKeep (fun r => r == i || r == hi) b = true) (hh : h < natEnd) (hle : l + m * u ≤ h)
    {a a' : Env} (hinv : Inv T n u l h lo hi a a') (hm : a' (n + 4) = .nat m) :
    Rel (Agree T) (Agree T) (forN (evalOps c b) i .nat (l + m * u) (h - (l + m * u)) a)
      (evalOps c [.bin (n + 6) .mul (n + 4) n, .bin (n + 7) .add lo (n + 6), .for_ false i (n + 7) hi b] a') := by
  have h1 : m * u < natEnd := by omega
  have h2 : l + m * u < natEnd := by omega
  have hl' : a' lo = .nat l := (hinv.ag lo tlo).symm.trans hinv.lo
  have hh' : a' hi = .nat h := (hinv.ag hi thi).symm.trans hinv.hi
  rw [run_bin (v := .nat (m * u)), run_bin (v := .nat (l + m * u)), evalOps_one,
    for_run (l := l + m * u) (h := h) (Env.set_same _ _ _) _ h2 hh hih hb]
  · exact loop_agree hflow _ _ ((hinv.ag.set_right (t5 6) _).set_right (t5 7) _)
  · rw [Env.set_ne (below hhi (Nat.zero_le 7)), Env.set_ne (below hhi (Nat.zero_le 6)), hh']
  · rw [Env.set_same, Env.set_ne (below hlo (Nat.zero_le 6)), hl']
    exact natOut_ok h2
  · rw [hm, hinv.u]; exact natOut_ok h1

/-- The loop in rounds gives what the loop gives. -/
theorem rounds_rel {c : Ctx} {T : Regs} {n u : Nat} {i lo hi : Reg} {b body : List Op}
    (w : Works c T n u i b body) (hr : roundable T n u i lo hi b = true)
    (hT : ∀ r, T r = true → r < n) {e e' : Env} (h : Agree T e e') :
    Rel (Agree T) (Agree T) (evalOp c (.for_ false i lo hi b) e) (evalOps c (rounds n u i lo hi b body) e') := by
  have hr' := hr
  simp only [roundable, Bool.and_eq_true, decide_eq_true_eq, bne_iff_ne, Bool.not_eq_true'] at hr'
  obtain ⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨⟨hu, hue⟩, tlo⟩, thi⟩, ti⟩, hii⟩, hli⟩, hlo⟩, hhi⟩, hflow⟩, hs⟩, hb⟩ := hr'
  have t5 : ∀ j, T (n + j) = false := fun j => by
    cases q : T (n + j) with
    | false => rfl
    | true => exact absurd (hT _ q) (Nat.not_lt.mpr (Nat.le_add_right n j))
  have hbi : allKeep (fun r => r == i || r == hi) b = true :=
    allKeep_mono hb (by intro r hr; simp at hr ⊢; rcases hr with k | k <;> simp [k])
  let e0 := (e'.set n (.nat u)).set (n + 1) (.nat 0)
  have h0 : Agree T e e0 := (h.set_right (t5 0) _).set_right (t5 1) _
  have z0 : e0 (n + 1) = .nat 0 := Env.set_same _ _ _
  have u0 : e0 n = .nat u := by
    show ((e'.set n (.nat u)).set (n + 1) (.nat 0)) n = _
    rw [Env.set_ne (by omega : n ≠ n + 1), Env.set_same]
  rw [rounds, run_const, run_const]
  show Rel (Agree T) (Agree T) _ (evalOps c (.bin (n + 2) .le lo hi :: _) e0)
  by_cases k : ∃ l h, e lo = .nat l ∧ e hi = .nat h ∧ h < natEnd
  case neg =>
    -- the original gives no value, so this must give none
    have hstuck : evalOp c (.for_ false i lo hi b) e = .stuck := by
      rcases for_cases c false i lo hi b e with ⟨t, r⟩ | ⟨q, _⟩
      · obtain ⟨l, h, q1, q2, _, q3⟩ := turns_nat r.1
        exact absurd ⟨l, h, q1, q2, q3⟩ k
      · exact q
    rw [hstuck]
    show Res.bad _
    cases hle : bin .le (e0 lo) (e0 hi) with
    | ok v =>
      rw [run_bin hle]
      refine run_bin_bad fun w hw => k ?_
      rw [Env.set_ne (below hhi (Nat.zero_le 2)), Env.set_ne (by omega : n + 1 ≠ n + 2), z0] at hw
      obtain ⟨h1, q1⟩ := bin_nat hw
      rw [q1] at hw hle
      obtain ⟨l1, q2⟩ := bin_nat hle
      exact ⟨l1, h1, (h0 lo tlo).trans q2, (h0 hi thi).trans q1, natOut_lt (n := h1 + 0) hw⟩
    | _ => exact run_bin_bad fun w hw => by rw [hle] at hw; cases hw
  case pos =>
    obtain ⟨l, hh, hl, hhv, hhn⟩ := k
    have hl0 : e0 lo = .nat l := (h0 lo tlo).symm.trans hl
    have hh0 : e0 hi = .nat hh := (h0 hi thi).symm.trans hhv
    let e1 := (e0.set (n + 2) (.bool (l ≤ hh))).set (n + 3) (.nat hh)
    have h1 : Agree T e e1 := (h0.set_right (t5 2) _).set_right (t5 3) _
    have z1 : e1 (n + 1) = .nat 0 := by
      show ((e0.set (n + 2) (.bool (l ≤ hh))).set (n + 3) (.nat hh)) (n + 1) = _
      rw [Env.set_ne (by omega : n + 1 ≠ n + 3), Env.set_ne (by omega : n + 1 ≠ n + 2), z0]
    have u1 : e1 n = .nat u := by
      show ((e0.set (n + 2) (.bool (l ≤ hh))).set (n + 3) (.nat hh)) n = _
      rw [Env.set_ne (by omega : n ≠ n + 3), Env.set_ne (by omega : n ≠ n + 2), u0]
    have c1 : e1 (n + 2) = .bool (l ≤ hh) := by
      show ((e0.set (n + 2) (.bool (l ≤ hh))).set (n + 3) (.nat hh)) (n + 2) = _
      rw [Env.set_ne (by omega : n + 2 ≠ n + 3), Env.set_same]
    have hl1 : e1 lo = .nat l := (h1 lo tlo).symm.trans hl
    have hh1 : e1 hi = .nat hh := (h1 hi thi).symm.trans hhv
    rw [run_bin (v := .bool (l ≤ hh)) (by rw [hl0, hh0]; rfl), run_bin (v := .nat hh) (by
      rw [Env.set_ne (below hhi (Nat.zero_le 2)), Env.set_ne (by omega : n + 1 ≠ n + 2), z0, hh0]
      exact natOut_ok (n := hh + 0) hhn), evalOps_one]
    show Rel (Agree T) (Agree T) _ (evalOp c (.ite (n + 2) _ _) e1)
    simp only [evalOp, c1]
    by_cases hle : l ≤ hh
    · have t : decide (l ≤ hh) = true := by simpa using hle
      have hln : l < natEnd := Nat.lt_of_le_of_lt hle hhn
      have left := for_run (c := c) (e := e) hl hhv hln hhn hii.symm hbi
      simp only [evalOp] at left
      rw [t, left]
      show Rel (Agree T) (Agree T) _ (evalOps c (inRounds n i lo hi b body) e1)
      have hu0 : u ≠ 0 := by omega
      have hmw : (hh - l) / u * u ≤ hh - l := Nat.div_mul_le_self _ _
      have hmn : (hh - l) / u < natEnd := by
        have := Nat.div_le_self (hh - l) u
        omega
      let e2 := (e1.set (n + 3) (.nat (hh - l))).set (n + 4) (.nat ((hh - l) / u))
      have h2 : Agree T e e2 := (h1.set_right (t5 3) _).set_right (t5 4) _
      have z2 : e2 (n + 1) = .nat 0 := by
        show ((e1.set (n + 3) (.nat (hh - l))).set (n + 4) (.nat ((hh - l) / u))) (n + 1) = _
        rw [Env.set_ne (by omega : n + 1 ≠ n + 4), Env.set_ne (by omega : n + 1 ≠ n + 3), z1]
      have u2 : e2 n = .nat u := by
        show ((e1.set (n + 3) (.nat (hh - l))).set (n + 4) (.nat ((hh - l) / u))) n = _
        rw [Env.set_ne (by omega : n ≠ n + 4), Env.set_ne (by omega : n ≠ n + 3), u1]
      have hround : allKeep (fun r => r == n + 5 || r == n + 4) (round n lo body) = true := by
        have : allKeep (fun r => r == n + 5 || r == n + 4) body = true :=
          allKeep_mono w.keeps (by intro r hr; simp at hr; rcases hr with k | k <;> subst k <;> simp)
        simp [round, allKeep, Op.keeps, this]
      have hrun : evalOps c (inRounds n i lo hi b body) e1 =
          (forN (evalOps c (round n lo body)) (n + 5) .nat 0 ((hh - l) / u) e2).andThen
            (evalOps c [.bin (n + 6) .mul (n + 4) n, .bin (n + 7) .add lo (n + 6), .for_ false i (n + 7) hi b]) := by
        rw [inRounds, run_bin (v := .nat (hh - l)) (by
            rw [hl1, hh1]; simp only [bin, natBin, ite_eq_left hle]),
          run_bin (v := .nat ((hh - l) / u)) (by
            rw [Env.set_same, Env.set_ne (by omega : n ≠ n + 3), u1]
            simp only [bin, natBin, ite_eq_right hu0]), evalOps_cons]
        have := for_run (c := c) (e := e2) z2 (Env.set_same _ _ _) (by decide : 0 < natEnd) hmn
          (by omega : n + 5 ≠ n + 4) hround
        rw [Nat.sub_zero] at this
        show (evalOp c (.for_ false (n + 5) (n + 1) (n + 4) (round n lo body)) e2).andThen _ = _
        rw [this]
      have hinv : Inv T n u l hh lo hi e e2 := ⟨h2, hl, hhv, u2⟩
      have hsplit : hh - l = (hh - l) / u * u + (hh - (l + (hh - l) / u * u)) := by omega
      have hrounds := inner_rounds w hr hT hhn ((hh - l) / u) 0 e e2 hinv (by rw [Nat.zero_add]; omega)
      rw [Nat.zero_mul, Nat.add_zero] at hrounds
      have hparts : forN (evalOps c b) i .nat l (hh - l) e =
          (forN (evalOps c b) i .nat l ((hh - l) / u * u) e).andThen
            (forN (evalOps c b) i .nat (l + (hh - l) / u * u) (hh - (l + (hh - l) / u * u))) := by
        rw [← forN_split (x := true) (staysOps c b 0 hs), ← hsplit]
      rw [hrun, hparts]
      refine (hrounds.mono (fun _ _ h => h) (fun _ _ h => h.elim)).andThen fun a a' ⟨hi1, hnew⟩ => ?_
      exact rest_rel hlo hhi tlo thi hii.symm t5 hflow hbi hhn (by omega) hi1
        ((hnew (n + 4) (by omega) (by omega)).trans (Env.set_same _ _ _))
    · have t : decide (l ≤ hh) = false := by simpa using hle
      rw [t]
      by_cases hln : l < natEnd
      · have run : evalOps c [.bin (n + 3) .add lo (n + 1)] e1 = .next (e1.set (n + 3) (.nat l)) := by
          rw [run_bin (v := .nat l) (by rw [hl1, z1]; exact natOut_ok (n := l + 0) hln)]; rfl
        have left := for_run (c := c) (e := e) hl hhv hln hhn hii.symm hbi
        simp only [evalOp] at left
        rw [left, show hh - l = 0 by omega]
        show Rel (Agree T) (Agree T) _ (evalOps c [.bin (n + 3) .add lo (n + 1)] e1)
        rw [run]
        exact ⟨_, rfl, (h1.set_left ti _).set_right (t5 3) _⟩
      · have hstuck : evalOp c (.for_ false i lo hi b) e = .stuck := by
          rcases for_cases c false i lo hi b e with ⟨t, r⟩ | ⟨q, _⟩
          · obtain ⟨l', h', q1, _, q2, _⟩ := turns_nat r.1
            rw [hl] at q1; cases q1; exact absurd q2 hln
          · exact q
        simp only [evalOp] at hstuck
        rw [hstuck]
        show Res.bad (evalOps c [.bin (n + 3) .add lo (n + 1)] e1)
        refine run_bin_bad fun v hv => hln ?_
        rw [hl1, z1] at hv
        exact natOut_lt (n := l + 0) hv

end Ruchy

