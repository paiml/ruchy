import Count.Sim

/-!
The forms on general registers.
-/

namespace Count

open BitVec

section
variable {P : Program} {base : BitVec 64} {m : Memory} {s : ArmState} {v : V} {pc : Nat}

theorem zero_append (x : BitVec 12) : 0#52 ++ x = setWidth 64 x := by
  apply BitVec.eq_of_toNat_eq
  have := x.isLt
  have h : BitVec.toNat (0#52 ++ x) = 0 <<< 12 ||| x.toNat := BitVec.toNat_append _ _
  rw [h, toNat_setWidth, Nat.zero_shiftLeft, Nat.zero_or]
  omega

theorem sim_addi (h : Sim P base m s v) {d n : Reg} {imm : BitVec 12} (hd : d ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.addi d n imm)) s) (exec m (.addi d n imm) v) := by
  have e : exec_inst (arm pc (.addi d n imm)) s =
      w (.GPR d) ((r (.GPR n) s : BitVec 64) + setWidth 64 imm) (w .PC (r .PC s + 4#64) s) := by
    simp [exec_inst, arm, DPI.exec_add_sub_imm, read_gpr, write_gpr, write_gpr_zr, write_pc,
      read_pc, hd, awc_add, zero_append]
  rw [e, h.g]
  exact h.next.setG d _

theorem sim_subi (h : Sim P base m s v) {d n : Reg} {imm : BitVec 12} (hd : d ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.subi d n imm)) s) (exec m (.subi d n imm) v) := by
  have e : exec_inst (arm pc (.subi d n imm)) s =
      w (.GPR d) ((r (.GPR n) s : BitVec 64) - setWidth 64 imm) (w .PC (r .PC s + 4#64) s) := by
    simp [exec_inst, arm, DPI.exec_add_sub_imm, read_gpr, write_gpr, write_gpr_zr, write_pc,
      read_pc, hd, awc_sub, zero_append]
  rw [e, h.g]
  exact h.next.setG d _

theorem movz_value (x : BitVec 16) : partInstall 0 16 x (0#64) = setWidth 64 x := by
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  simp [partInstall, hi]

theorem sim_movz (h : Sim P base m s v) {d : Reg} {imm : BitVec 16} (hd : d ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.movz d imm)) s) (exec m (.movz d imm) v) := by
  have e : exec_inst (arm pc (.movz d imm)) s =
      w .PC (r .PC (w (.GPR d) (setWidth 64 imm) s) + 4#64) (w (.GPR d) (setWidth 64 imm) s) := by
    simp [exec_inst, arm, DPI.exec_move_wide_imm, write_gpr, write_gpr_zr, write_pc,
      read_pc, hd, movz_value]
  rw [e]
  exact (h.setG d _).next

theorem sim_andi (h : Sim P base m s v) {d n : Reg} {N : BitVec 1} {immr imms : BitVec 6}
    (hn : n ≠ 31#5) (hi : (decode_bit_masks N imms immr true 64).isSome) :
    Sim P base m (exec_inst (arm pc (.andi d n N immr imms)) s)
      (exec m (.andi d n N immr imms) v) := by
  have e : exec_inst (arm pc (.andi d n N immr imms)) s =
      w (.GPR d) ((r (.GPR n) s : BitVec 64) &&& mask N immr imms)
        (w .PC (r .PC s + 4#64) s) := by
    obtain ⟨⟨a, b⟩, hx⟩ := Option.isSome_iff_exists.mp hi
    simp [exec_inst, arm, DPI.exec_logical_imm, DPI.exec_logical_imm_op, DPI.decode_op, read_gpr,
      read_gpr_zr, write_gpr, write_pc, read_pc, hn, mask, hx]
  rw [e, h.g]
  exact h.next.setG d _

theorem sim_add (h : Sim P base m s v) {d n k : Reg} (hd : d ≠ 31#5) (hn : n ≠ 31#5)
    (hk : k ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.add d n k)) s) (exec m (.add d n k) v) := by
  have e : exec_inst (arm pc (.add d n k)) s =
      w (.GPR d) ((r (.GPR n) s : BitVec 64) + r (.GPR k) s) (w .PC (r .PC s + 4#64) s) := by
    simp [exec_inst, arm, DPR.exec_add_sub_shifted_reg, read_gpr, read_gpr_zr, write_gpr,
      write_gpr_zr, write_pc, read_pc, hd, hn, hk, decode_shift, shift_reg, awc_add]
  rw [e, h.g, h.g]
  exact h.next.setG d _

theorem sim_sub (h : Sim P base m s v) {d n k : Reg} (hd : d ≠ 31#5) (hn : n ≠ 31#5)
    (hk : k ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.sub d n k)) s) (exec m (.sub d n k) v) := by
  have e : exec_inst (arm pc (.sub d n k)) s =
      w (.GPR d) ((r (.GPR n) s : BitVec 64) - r (.GPR k) s) (w .PC (r .PC s + 4#64) s) := by
    simp [exec_inst, arm, DPR.exec_add_sub_shifted_reg, read_gpr, read_gpr_zr, write_gpr,
      write_gpr_zr, write_pc, read_pc, hd, hn, hk, decode_shift, shift_reg, awc_sub]
  rw [e, h.g, h.g]
  exact h.next.setG d _

theorem sim_cmp (h : Sim P base m s v) {n k : Reg} (hn : n ≠ 31#5) (hk : k ≠ 31#5) :
    Sim P base m (exec_inst (arm pc (.cmp n k)) s) (exec m (.cmp n k) v) := by
  have e : exec_inst (arm pc (.cmp n k)) s =
      write_pstate (AddWithCarry (r (.GPR n) s : BitVec 64) (~~~ (r (.GPR k) s : BitVec 64)) 1#1).2
        (w .PC (r .PC s + 4#64) s) := by
    simp [exec_inst, arm, DPR.exec_add_sub_shifted_reg, read_gpr, read_gpr_zr,
      write_gpr_zr, write_pc, read_pc, hn, hk, decode_shift, shift_reg]
  rw [e, h.g, h.g]
  have := h.next.setFlags (AddWithCarry (v.g n) (~~~ (v.g k)) 1#1).2
  rw [awc_sub_c, awc_sub_z] at this
  exact this

theorem sim_cbz (h : Sim P base m s v) {n : Reg} {k : Nat} (hn : n ≠ 31#5) (hpc : v.pc = pc)
    (hk : BitVec.ofNat 64 (4 * pc) + signExtend 64 (disp pc k ++ 0b00#2) = BitVec.ofNat 64 (4 * k)) :
    Sim P base m (exec_inst (arm pc (.cbz n k)) s) (exec m (.cbz n k) v) := by
  have e : exec_inst (arm pc (.cbz n k)) s =
      w .PC (if (r (.GPR n) s : BitVec 64) = 0#64 then
        r .PC s + signExtend 64 (disp pc k ++ 0b00#2) else r .PC s + 4#64) s := by
    simp [exec_inst, arm, BR.exec_compare_branch, BR.Compare_branch_inst.condition_holds,
      BR.Compare_branch_inst.branch_taken_pc, read_gpr, read_gpr_zr, write_pc, read_pc, hn]
  rw [e, h.g]
  by_cases h0 : v.g n = 0#64
  · simp only [exec, h0, ite_true]
    exact h.setPC _ _ (by rw [h.pc, hpc, BitVec.add_assoc, hk])
  · simp only [exec, h0, ite_false]
    exact h.next

theorem sim_cbnz (h : Sim P base m s v) {n : Reg} {k : Nat} (hn : n ≠ 31#5) (hpc : v.pc = pc)
    (hk : BitVec.ofNat 64 (4 * pc) + signExtend 64 (disp pc k ++ 0b00#2) = BitVec.ofNat 64 (4 * k)) :
    Sim P base m (exec_inst (arm pc (.cbnz n k)) s) (exec m (.cbnz n k) v) := by
  have e : exec_inst (arm pc (.cbnz n k)) s =
      w .PC (if (r (.GPR n) s : BitVec 64) = 0#64 then r .PC s + 4#64 else
        r .PC s + signExtend 64 (disp pc k ++ 0b00#2)) s := by
    simp [exec_inst, arm, BR.exec_compare_branch, BR.Compare_branch_inst.condition_holds,
      BR.Compare_branch_inst.branch_taken_pc, read_gpr, read_gpr_zr, write_pc, read_pc, hn]
  rw [e, h.g]
  by_cases h0 : v.g n = 0#64
  · simp only [exec, h0, ite_true]
    exact h.next
  · simp only [exec, h0, ite_false]
    exact h.setPC _ _ (by rw [h.pc, hpc, BitVec.add_assoc, hk])

end

end Count
