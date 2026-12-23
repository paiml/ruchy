import Count.SimMemory

/-!
The forms on vector registers.
-/

namespace Count

open BitVec

section
variable {P : Program} {base : BitVec 64} {m : Memory} {s : ArmState} {v : V} {pc : Nat}

theorem sim_dup (h : Sim P base m s v) {d n : Reg} :
    Sim P base m (exec_inst (arm pc (.dup d n)) s) (exec m (.dup d n) v) := by
  have e : exec_inst (arm pc (.dup d n)) s =
      w (.SFP d) (dup16 (setWidth 8 (r (.GPR n) s : BitVec 64))) (w .PC (r .PC s + 4#64) s) := by
    have h1 : lowest_set_bit 1#5 = 0 := by decide
    simp [exec_inst, arm, DPSFP.exec_advanced_simd_copy, DPSFP.exec_dup_general, h1, read_gpr,
      write_sfp, write_pc, read_pc, dup16]
    rfl
  rw [e, h.g]
  exact h.next.setQ d _

theorem sim_movi0 (h : Sim P base m s v) {d : Reg} :
    Sim P base m (exec_inst (arm pc (.movi0 d)) s) (exec m (.movi0 d) v) := by
  have e : exec_inst (arm pc (.movi0 d)) s = w (.SFP d) 0#128 (w .PC (r .PC s + 4#64) s) := by
    have h1 : DPSFP.AdvSIMDExpandImm 1#1 14#4 0#8 = 0#64 := by decide +kernel
    simp [exec_inst, arm, DPSFP.exec_advanced_simd_modified_immediate, DPSFP.decode_immediate_op,
      h1, write_sfp, write_pc, read_pc]
    rfl
  rw [e]
  exact h.next.setQ d _

theorem sim_cmeq (h : Sim P base m s v) {d n k : Reg} :
    Sim P base m (exec_inst (arm pc (.cmeq d n k)) s) (exec m (.cmeq d n k) v) := by
  have e : exec_inst (arm pc (.cmeq d n k)) s =
      w .PC (r .PC (w (.SFP d) (cmp16 (r (.SFP n) s) (r (.SFP k) s)) s) + 4#64)
        (w (.SFP d) (cmp16 (r (.SFP n) s) (r (.SFP k) s)) s) := by
    simp [exec_inst, arm, DPSFP.exec_advanced_simd_three_same, DPSFP.exec_compare_bitwise_vector,
      read_sfp, write_sfp, write_pc, read_pc, cmp16]
  rw [e, h.q, h.q]
  exact (h.setQ d _).next

theorem sim_cmeq8 (h : Sim P base m s v) {d n k : Reg} :
    Sim P base m (exec_inst (arm pc (.cmeq8 d n k)) s) (exec m (.cmeq8 d n k) v) := by
  have e : exec_inst (arm pc (.cmeq8 d n k)) s =
      w .PC (r .PC (w (.SFP d) (cmp8 (r (.SFP n) s) (r (.SFP k) s)) s) + 4#64)
        (w (.SFP d) (cmp8 (r (.SFP n) s) (r (.SFP k) s)) s) := by
    simp [exec_inst, arm, DPSFP.exec_advanced_simd_three_same, DPSFP.exec_compare_bitwise_vector,
      read_sfp, write_sfp, write_pc, read_pc, cmp8]
  rw [e, h.q, h.q]
  exact (h.setQ d _).next

theorem sim_vsub (h : Sim P base m s v) {d n k : Reg} :
    Sim P base m (exec_inst (arm pc (.vsub d n k)) s) (exec m (.vsub d n k) v) := by
  have e : exec_inst (arm pc (.vsub d n k)) s =
      w .PC (r .PC (w (.SFP d) (sub16 (r (.SFP n) s) (r (.SFP k) s)) s) + 4#64)
        (w (.SFP d) (sub16 (r (.SFP n) s) (r (.SFP k) s)) s) := by
    simp [exec_inst, arm, DPSFP.exec_advanced_simd_three_same, DPSFP.exec_binary_vector,
      read_sfp, write_sfp, write_pc, read_pc, sub16]
  rw [e, h.q, h.q]
  exact (h.setQ d _).next

theorem sim_vadd (h : Sim P base m s v) {d n k : Reg} :
    Sim P base m (exec_inst (arm pc (.vadd d n k)) s) (exec m (.vadd d n k) v) := by
  have e : exec_inst (arm pc (.vadd d n k)) s =
      w .PC (r .PC (w (.SFP d) (add16 (r (.SFP n) s) (r (.SFP k) s)) s) + 4#64)
        (w (.SFP d) (add16 (r (.SFP n) s) (r (.SFP k) s)) s) := by
    simp [exec_inst, arm, DPSFP.exec_advanced_simd_three_same, DPSFP.exec_binary_vector,
      read_sfp, write_sfp, write_pc, read_pc, add16]
  rw [e, h.q, h.q]
  exact (h.setQ d _).next

theorem sim_vadd2 (h : Sim P base m s v) {d n k : Reg} :
    Sim P base m (exec_inst (arm pc (.vadd2 d n k)) s) (exec m (.vadd2 d n k) v) := by
  have e : exec_inst (arm pc (.vadd2 d n k)) s =
      w .PC (r .PC (w (.SFP d) (add2 (r (.SFP n) s) (r (.SFP k) s)) s) + 4#64)
        (w (.SFP d) (add2 (r (.SFP n) s) (r (.SFP k) s)) s) := by
    simp [exec_inst, arm, DPSFP.exec_advanced_simd_three_same, DPSFP.exec_binary_vector,
      read_sfp, write_sfp, write_pc, read_pc, add2]
  rw [e, h.q, h.q]
  exact (h.setQ d _).next

theorem sim_uaddlv (h : Sim P base m s v) {d n : Reg} :
    Sim P base m (exec_inst (arm pc (.uaddlv d n)) s) (exec m (.uaddlv d n) v) := by
  have e : exec_inst (arm pc (.uaddlv d n)) s =
      w .PC (r .PC (w (.SFP d) (addl (r (.SFP n) s)) s) + 4#64)
        (w (.SFP d) (addl (r (.SFP n) s)) s) := by
    simp [exec_inst, arm, DPSFP.exec_advanced_simd_across_lanes, DPSFP.exec_add_long_across,
      read_sfp, write_sfp, write_pc, read_pc, addl]
  rw [e, h.q]
  exact (h.setQ d _).next

theorem extractLsb_low (x : BitVec 128) : extractLsb' 0 64 x = setWidth 64 x := by
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  simp [hi]

theorem lsb6 : BitVec.lsb 6#3 0 = 0#1 := by decide

theorem sim_fmov (h : Sim P base m s v) {d n : Reg} :
    Sim P base m (exec_inst (arm pc (.fmov d n)) s) (exec m (.fmov d n) v) := by
  have e : exec_inst (arm pc (.fmov d n)) s =
      w .PC (r .PC (w (.GPR d) (setWidth 64 (r (.SFP n) s : BitVec 128)) s) + 4#64)
        (w (.GPR d) (setWidth 64 (r (.SFP n) s : BitVec 128)) s) := by
    simp [exec_inst, arm, DPSFP.exec_conversion_between_FP_and_Int, DPSFP.exec_fmov_general,
      DPSFP.fmov_general_aux, Vpart_read, read_sfp, write_gpr, write_pc, read_pc, lsb6, extractLsb_low]
  rw [e, h.q]
  exact (h.setG d _).next

end

end Count
