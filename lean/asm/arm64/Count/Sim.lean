import Count.Machine

/-!
For each instruction form: the model does the same step as the small machine.
-/

namespace Count

open BitVec

/-- The state `s` of the model shows the registers, flags and memory of the small
machine; the program lies at `base`. -/
structure Sim (P : Program) (base : BitVec 64) (m : Memory) (s : ArmState) (v : V) : Prop where
  prog : s.program = P
  mem : s.mem = m
  err : r .ERR s = .None
  pc : r .PC s = base + BitVec.ofNat 64 (4 * v.pc)
  g : ∀ i, r (.GPR i) s = v.g i
  q : ∀ i, r (.SFP i) s = v.q i
  c : r (.FLAG .C) s = v.c
  z : r (.FLAG .Z) s = v.z

section
variable {P : Program} {base : BitVec 64} {m : Memory} {s : ArmState} {v : V}

theorem w_mem (f : StateField) (x : state_value f) (s : ArmState) : (w f x s).mem = s.mem :=
  mem_w_of_mem_eq rfl f x

theorem Sim.setG (h : Sim P base m s v) (d : Reg) (x : BitVec 64) :
    Sim P base m (w (.GPR d) x s) { v with g := upd v.g d x } where
  prog := by rw [w_program]; exact h.prog
  mem := by rw [w_mem]; exact h.mem
  err := by rw [r_of_w_different (by simp)]; exact h.err
  pc := by rw [r_of_w_different (by simp)]; exact h.pc
  g i := by
    simp only [upd]
    by_cases hi : i = d
    · subst hi; rw [r_of_w_same, ite_t rfl]
    · rw [r_of_w_different (by simpa using hi), ite_f hi]; exact h.g i
  q i := by rw [r_of_w_different (by simp)]; exact h.q i
  c := by rw [r_of_w_different (by simp)]; exact h.c
  z := by rw [r_of_w_different (by simp)]; exact h.z

theorem Sim.setQ (h : Sim P base m s v) (d : Reg) (x : BitVec 128) :
    Sim P base m (w (.SFP d) x s) { v with q := upd v.q d x } where
  prog := by rw [w_program]; exact h.prog
  mem := by rw [w_mem]; exact h.mem
  err := by rw [r_of_w_different (by simp)]; exact h.err
  pc := by rw [r_of_w_different (by simp)]; exact h.pc
  g i := by rw [r_of_w_different (by simp)]; exact h.g i
  q i := by
    simp only [upd]
    by_cases hi : i = d
    · subst hi; rw [r_of_w_same, ite_t rfl]
    · rw [r_of_w_different (by simpa using hi), ite_f hi]; exact h.q i
  c := by rw [r_of_w_different (by simp)]; exact h.c
  z := by rw [r_of_w_different (by simp)]; exact h.z

theorem Sim.setPC (h : Sim P base m s v) (x : BitVec 64) (k : Nat)
    (hx : x = base + BitVec.ofNat 64 (4 * k)) :
    Sim P base m (w .PC x s) { v with pc := k } where
  prog := by rw [w_program]; exact h.prog
  mem := by rw [w_mem]; exact h.mem
  err := by rw [r_of_w_different (by simp)]; exact h.err
  pc := by rw [r_of_w_same]; exact hx
  g i := by rw [r_of_w_different (by simp)]; exact h.g i
  q i := by rw [r_of_w_different (by simp)]; exact h.q i
  c := by rw [r_of_w_different (by simp)]; exact h.c
  z := by rw [r_of_w_different (by simp)]; exact h.z

/-- Going on to the next instruction. -/
theorem Sim.next (h : Sim P base m s v) :
    Sim P base m (w .PC (r .PC s + 4#64) s) { v with pc := v.pc + 1 } :=
  h.setPC _ _ (by
    rw [h.pc, BitVec.add_assoc, Nat.mul_add, BitVec.ofNat_add])

theorem Sim.setFlags (h : Sim P base m s v) (p : PState) :
    Sim P base m (write_pstate p s) { v with c := p.c, z := p.z } where
  prog := by simp only [write_pstate, w_program]; exact h.prog
  mem := by simp only [write_pstate, w_mem]; exact h.mem
  err := by
    simp only [write_pstate]
    repeat rw [r_of_w_different (by simp)]
    exact h.err
  pc := by
    simp only [write_pstate]
    repeat rw [r_of_w_different (by simp)]
    exact h.pc
  g i := by
    simp only [write_pstate]
    repeat rw [r_of_w_different (by simp)]
    exact h.g i
  q i := by
    simp only [write_pstate]
    repeat rw [r_of_w_different (by simp)]
    exact h.q i
  c := by
    simp only [write_pstate]
    rw [r_of_w_different (by simp), r_of_w_same]
  z := by
    simp only [write_pstate]
    rw [r_of_w_different (by simp), r_of_w_different (by simp), r_of_w_same]

end

/-! ### Sums with carry -/

theorem awc_add (x y : BitVec 64) : (AddWithCarry x y 0#1).1 = x + y := by
  apply BitVec.eq_of_toNat_eq
  have := x.isLt; have := y.isLt
  simp [AddWithCarry, toNat_add, toNat_setWidth] <;> omega

theorem awc_sub (x y : BitVec 64) : (AddWithCarry x (~~~y) 1#1).1 = x - y := by
  apply BitVec.eq_of_toNat_eq
  have := x.isLt; have := y.isLt
  simp [AddWithCarry, toNat_add, toNat_sub, toNat_setWidth, toNat_not]
  omega

theorem awc_sub_c (x y : BitVec 64) :
    (AddWithCarry x (~~~y) 1#1).2.c = if x.toNat < y.toNat then 0#1 else 1#1 := by
  have := x.isLt; have := y.isLt
  simp only [AddWithCarry, make_pstate, ← BitVec.toNat_inj, toNat_add, toNat_setWidth, toNat_not,
    BitVec.zeroExtend_eq_setWidth, toNat_ofNat]
  by_cases h : x.toNat < y.toNat
  · rw [ite_t (by omega), ite_t h]
  · rw [ite_f (by omega), ite_f h]

theorem awc_sub_z (x y : BitVec 64) :
    (AddWithCarry x (~~~y) 1#1).2.z = if x = y then 1#1 else 0#1 := by
  have h1 := awc_sub x y
  have h2 : (AddWithCarry x (~~~y) 1#1).2.z =
    if (AddWithCarry x (~~~y) 1#1).1 = 0#64 then 1#1 else 0#1 := rfl
  rw [h2, h1]
  by_cases h : x = y
  · subst h; simp
  · rw [ite_f h, ite_f]
    intro h3
    apply h
    apply BitVec.eq_of_toNat_eq
    have := x.isLt; have := y.isLt
    have h4 := congrArg BitVec.toNat h3
    simp only [toNat_sub, toNat_ofNat] at h4
    omega

end Count
