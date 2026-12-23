import Count.SimGeneral

/-!
The forms that set or read flags at 32 bits, and the loads.
-/

namespace Count

open BitVec

section
variable {P : Program} {base : BitVec 64} {m : Memory} {s : ArmState} {v : V} {pc : Nat}

/-- Going on to the next instruction, where the model reads the old pc from the
state before the other updates. -/
theorem Sim.next_of {s' : ArmState} {v' : V} (h' : Sim P base m s' v') (h : Sim P base m s v)
    (hpc : v'.pc = v.pc) :
    Sim P base m (w .PC (r .PC s + 4#64) s') { v' with pc := v'.pc + 1 } :=
  h'.setPC _ _ (by rw [h.pc, hpc, BitVec.add_assoc, Nat.mul_add, BitVec.ofNat_add])

theorem lsb3 : BitVec.lsb 3#4 0 = 1#1 := by decide
theorem lsb1 : BitVec.lsb 1#4 0 = 1#1 := by decide

theorem awc_sub32_c (x y : BitVec 32) :
    (AddWithCarry x (~~~y) 1#1).2.c = if x.toNat < y.toNat then 0#1 else 1#1 := by
  have := x.isLt; have := y.isLt
  simp only [AddWithCarry, make_pstate, ← BitVec.toNat_inj, toNat_add, toNat_setWidth, toNat_not,
    BitVec.zeroExtend_eq_setWidth, toNat_ofNat]
  by_cases h : x.toNat < y.toNat
  · rw [ite_t (by omega), ite_t h]
  · rw [ite_f (by omega), ite_f h]

theorem awc_sub32_z (x y : BitVec 32) :
    (AddWithCarry x (~~~y) 1#1).2.z = if x = y then 1#1 else 0#1 := by
  have := x.isLt; have := y.isLt
  simp only [AddWithCarry, make_pstate, ← BitVec.toNat_inj, toNat_add, toNat_setWidth, toNat_not,
    BitVec.zeroExtend_eq_setWidth, toNat_ofNat, BitVec.zero_eq]
  by_cases h : x.toNat = y.toNat
  · rw [ite_t (by omega), ite_t h]
  · rw [ite_f (by omega), ite_f h]

theorem sim_cmpw (h : Sim P base m s v) {n k : Reg} (hn : n ≠ 31#5) (hk : k ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.cmpw n k)) s) (exec m (.cmpw n k) v) := by
  have e : exec_inst (arm pc (.cmpw n k)) s =
      write_pstate (AddWithCarry (setWidth 32 (r (.GPR n) s : BitVec 64))
        (~~~ (setWidth 32 (r (.GPR k) s : BitVec 64))) 1#1).2
        (w .PC (r .PC s + 4#64) s) := by
    simp [exec_inst, arm, DPR.exec_add_sub_shifted_reg, read_gpr, read_gpr_zr,
      write_gpr_zr, write_pc, read_pc, hn, hk, decode_shift, shift_reg]
  rw [e, h.g, h.g]
  have := h.next.setFlags
    (AddWithCarry (setWidth 32 (v.g n)) (~~~ (setWidth 32 (v.g k))) 1#1).2
  rw [awc_sub32_c, awc_sub32_z] at this
  exact this

theorem sim_cselLo (h : Sim P base m s v) {d n k : Reg} (hd : d ≠ 31#5) (hn : n ≠ 31#5)
    (hk : k ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.cselLo d n k)) s) (exec m (.cselLo d n k) v) := by
  have e : exec_inst (arm pc (.cselLo d n k)) s =
      w (.GPR d) (if (r (.FLAG .C) s : BitVec 1) = 0#1 then (r (.GPR n) s : BitVec 64)
        else r (.GPR k) s) (w .PC (r .PC s + 4#64) s) := by
    have hc : (r (.FLAG .C) s : BitVec 1) = 0#1 ∨ (r (.FLAG .C) s : BitVec 1) = 1#1 := by
      generalize (r (.FLAG .C) s : BitVec 1) = x
      revert x; decide
    rcases hc with hc | hc <;>
    simp [exec_inst, arm, DPR.exec_conditional_select, ConditionHolds, read_flag, read_gpr,
      read_gpr_zr, write_gpr, write_gpr_zr, write_pc, read_pc, hd, hn, hk, hc, lsb3]
  rw [e, h.g, h.g, h.c]
  exact h.next.setG d _

theorem sim_csincNe (h : Sim P base m s v) {d n k : Reg} (hd : d ≠ 31#5) (hn : n ≠ 31#5)
    (hk : k ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.csincNe d n k)) s) (exec m (.csincNe d n k) v) := by
  have e : exec_inst (arm pc (.csincNe d n k)) s =
      w (.GPR d) (if (r (.FLAG .Z) s : BitVec 1) = 0#1 then (r (.GPR n) s : BitVec 64)
        else r (.GPR k) s + 1#64) (w .PC (r .PC s + 4#64) s) := by
    have hc : (r (.FLAG .Z) s : BitVec 1) = 0#1 ∨ (r (.FLAG .Z) s : BitVec 1) = 1#1 := by
      generalize (r (.FLAG .Z) s : BitVec 1) = x
      revert x; decide
    rcases hc with hc | hc <;>
    simp [exec_inst, arm, DPR.exec_conditional_select, ConditionHolds, read_flag, read_gpr,
      read_gpr_zr, write_gpr, write_gpr_zr, write_pc, read_pc, hd, hn, hk, hc, lsb1] <;> rfl
  rw [e, h.g, h.g, h.z]
  exact h.next.setG d _

theorem sim_ldp (h : Sim P base m s v) {t t2 n : Reg} {imm : BitVec 7} (hn : n ≠ 31#5)
    (ht : t ≠ t2) :
    Sim P base m (exec_inst (arm pc (.ldp t t2 n imm)) s) (exec m (.ldp t t2 n imm) v) := by
  let x := read_mem_bytes 32 ((r (.GPR n) s : BitVec 64) + (signExtend 64 imm <<< 4)) s
  let s' := w (.SFP t2) (extractLsb' 128 128 x) (w (.SFP t) (extractLsb' 0 128 x) s)
  have e : exec_inst (arm pc (.ldp t t2 n imm)) s = w .PC (r .PC s + 4#64) s' := by
    simp [exec_inst, arm, LDST.exec_reg_pair_signed_offset, LDST.exec_reg_pair_common,
      LDST.reg_pair_constrain_unpredictable, LDST.reg_pair_operation, read_gpr, ldst_write,
      write_sfp, write_pc, read_pc, hn, ht, s', x]
  rw [e]
  have := ((h.setQ t (extractLsb' 0 128 x)).setQ t2 (extractLsb' 128 128 x)).next_of h rfl
  simp only [x, read_mem_bytes_eq, h.g, h.mem, s'] at this ⊢
  exact this

theorem sim_ldrQ (h : Sim P base m s v) {t n : Reg} {imm : BitVec 9} (hn : n ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.ldrQ t n imm)) s) (exec m (.ldrQ t n imm) v) := by
  let a : BitVec 64 := r (.GPR n) s
  let s' := w (.GPR n) (a + signExtend 64 imm) (w (.SFP t) (read_mem_bytes 16 a s) s)
  have e : exec_inst (arm pc (.ldrQ t n imm)) s = w .PC (r .PC s + 4#64) s' := by
    simp [exec_inst, arm, LDST.exec_reg_imm_post_indexed, LDST.exec_reg_imm_common,
      LDST.supported_reg_imm, LDST.reg_imm_constrain_unpredictable, LDST.reg_imm_operation,
      read_gpr, write_gpr, write_sfp, write_pc, read_pc, hn, s', a]
    rfl
  rw [e]
  have := ((h.setQ t (read_mem_bytes 16 a s)).setG n (a + signExtend 64 imm)).next_of h rfl
  simp only [a, read_mem_bytes_eq, h.g, h.mem, s'] at this ⊢
  exact this

theorem sim_ldrD (h : Sim P base m s v) {t n : Reg} {imm : BitVec 9} (hn : n ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.ldrD t n imm)) s) (exec m (.ldrD t n imm) v) := by
  let a : BitVec 64 := r (.GPR n) s
  let s' := w (.GPR n) (a + signExtend 64 imm) (w (.SFP t) (setWidth 128 (read_mem_bytes 8 a s)) s)
  have e : exec_inst (arm pc (.ldrD t n imm)) s = w .PC (r .PC s + 4#64) s' := by
    simp [exec_inst, arm, LDST.exec_reg_imm_post_indexed, LDST.exec_reg_imm_common,
      LDST.supported_reg_imm, LDST.reg_imm_constrain_unpredictable, LDST.reg_imm_operation,
      read_gpr, write_gpr, write_sfp, write_pc, read_pc, hn, s', a]
    rfl
  rw [e]
  have := ((h.setQ t (setWidth 128 (read_mem_bytes 8 a s))).setG n (a + signExtend 64 imm)).next_of h rfl
  simp only [a, read_mem_bytes_eq, h.g, h.mem, s'] at this ⊢
  exact this

theorem sim_ldrB (h : Sim P base m s v) {t n : Reg} {imm : BitVec 9} (hn : n ≠ 31#5)
    (ht : t ≠ 31#5) (hnt : n ≠ t) :
    Sim P base m (exec_inst (arm pc (.ldrB t n imm)) s) (exec m (.ldrB t n imm) v) := by
  let a : BitVec 64 := r (.GPR n) s
  let s' := w (.GPR n) (a + signExtend 64 imm)
    (w (.GPR t) (setWidth 64 (read_mem_bytes 1 a s)) s)
  have e : exec_inst (arm pc (.ldrB t n imm)) s = w .PC (r .PC s + 4#64) s' := by
    simp [exec_inst, arm, LDST.exec_reg_imm_post_indexed, LDST.exec_reg_imm_common,
      LDST.supported_reg_imm, LDST.reg_imm_constrain_unpredictable, LDST.reg_imm_operation,
      read_gpr, write_gpr, write_gpr_zr, write_pc, read_pc, hn, ht, hnt, s', a]
  rw [e]
  have := ((h.setG t (setWidth 64 (read_mem_bytes 1 a s))).setG n (a + signExtend 64 imm)).next_of h rfl
  simp only [a, read_mem_bytes_eq, h.g, h.mem, s'] at this ⊢
  exact this

end

end Count
