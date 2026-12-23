import Count.Counter

/-!
A small machine with only the instruction forms that `count.s` uses. It exists
for the proof only: `Count/Sim*.lean` shows for each form that the Arm model
does the same step, and everything about loops is then proven on this machine.
-/

namespace Count

open BitVec

abbrev Reg := BitVec 5

/-- The instruction forms. `d`, `t`, `t2` are written, `n`, `m` are read; `k` is
the index of the instruction that a branch goes to. -/
inductive I where
  | addi (d n : Reg) (imm : BitVec 12)                        -- ADD Xd, Xn, #imm
  | subi (d n : Reg) (imm : BitVec 12)                        -- SUB Xd, Xn, #imm
  | movz (d : Reg) (imm : BitVec 16)                          -- MOVZ Xd, #imm
  | andi (d n : Reg) (N : BitVec 1) (immr imms : BitVec 6)    -- AND Xd, Xn, #mask
  | add (d n m : Reg)                                         -- ADD Xd, Xn, Xm
  | sub (d n m : Reg)                                         -- SUB Xd, Xn, Xm
  | cmp (n m : Reg)                                           -- SUBS XZR, Xn, Xm
  | cmpw (n m : Reg)                                          -- SUBS WZR, Wn, Wm
  | cselLo (d n m : Reg)                                      -- CSEL Xd, Xn, Xm, LO
  | csincNe (d n m : Reg)                                     -- CSINC Xd, Xn, Xm, NE
  | cbz (n : Reg) (k : Nat)                                   -- CBZ Xn, label
  | cbnz (n : Reg) (k : Nat)                                  -- CBNZ Xn, label
  | dup (d n : Reg)                                           -- DUP Vd.16B, Wn
  | movi0 (d : Reg)                                           -- MOVI Vd.2D, #0
  | ldp (t t2 n : Reg) (imm : BitVec 7)                       -- LDP Qt, Qt2, [Xn, #16*imm]
  | ldrQ (t n : Reg) (imm : BitVec 9)                         -- LDR Qt, [Xn], #imm
  | ldrD (t n : Reg) (imm : BitVec 9)                         -- LDR Dt, [Xn], #imm
  | ldrB (t n : Reg) (imm : BitVec 9)                         -- LDRB Wt, [Xn], #imm
  | cmeq (d n m : Reg)                                        -- CMEQ Vd.16B, Vn.16B, Vm.16B
  | cmeq8 (d n m : Reg)                                       -- CMEQ Vd.8B, Vn.8B, Vm.8B
  | vsub (d n m : Reg)                                        -- SUB Vd.16B, Vn.16B, Vm.16B
  | vadd (d n m : Reg)                                        -- ADD Vd.16B, Vn.16B, Vm.16B
  | vadd2 (d n m : Reg)                                       -- ADD Vd.2D, Vn.2D, Vm.2D
  | uaddlv (d n : Reg)                                        -- UADDLV Hd, Vn.16B
  | fmov (d n : Reg)                                          -- FMOV Xd, Dn
deriving DecidableEq, Repr

/-- The displacement field of a branch at index `pc` to index `k`. -/
def disp (pc k : Nat) : BitVec 19 := BitVec.ofInt 19 ((k : Int) - (pc : Int))

/-- The instruction as the decoder of the model gives it, at index `pc`. -/
def arm (pc : Nat) : I → ArmInst
  | .addi d n imm => .DPI (.Add_sub_imm
      { sf := 1#1, op := 0#1, S := 0#1, sh := 0#1, imm12 := imm, Rn := n, Rd := d })
  | .subi d n imm => .DPI (.Add_sub_imm
      { sf := 1#1, op := 1#1, S := 0#1, sh := 0#1, imm12 := imm, Rn := n, Rd := d })
  | .movz d imm => .DPI (.Move_wide_imm
      { sf := 1#1, opc := 0b10#2, hw := 0b00#2, imm16 := imm, Rd := d })
  | .andi d n N immr imms => .DPI (.Logical_imm
      { sf := 1#1, opc := 0b00#2, N, immr, imms, Rn := n, Rd := d })
  | .add d n m => .DPR (.Add_sub_shifted_reg
      { sf := 1#1, op := 0#1, S := 0#1, shift := 0#2, Rm := m, imm6 := 0#6, Rn := n, Rd := d })
  | .sub d n m => .DPR (.Add_sub_shifted_reg
      { sf := 1#1, op := 1#1, S := 0#1, shift := 0#2, Rm := m, imm6 := 0#6, Rn := n, Rd := d })
  | .cmp n m => .DPR (.Add_sub_shifted_reg
      { sf := 1#1, op := 1#1, S := 1#1, shift := 0#2, Rm := m, imm6 := 0#6, Rn := n, Rd := 31#5 })
  | .cmpw n m => .DPR (.Add_sub_shifted_reg
      { sf := 0#1, op := 1#1, S := 1#1, shift := 0#2, Rm := m, imm6 := 0#6, Rn := n, Rd := 31#5 })
  | .cselLo d n m => .DPR (.Conditional_select
      { sf := 1#1, op := 0#1, S := 0#1, Rm := m, cond := 0b0011#4, op2 := 0b00#2, Rn := n, Rd := d })
  | .csincNe d n m => .DPR (.Conditional_select
      { sf := 1#1, op := 0#1, S := 0#1, Rm := m, cond := 0b0001#4, op2 := 0b01#2, Rn := n, Rd := d })
  | .cbz n k => .BR (.Compare_branch { sf := 1#1, op := 0#1, imm19 := disp pc k, Rt := n })
  | .cbnz n k => .BR (.Compare_branch { sf := 1#1, op := 1#1, imm19 := disp pc k, Rt := n })
  | .dup d n => .DPSFP (.Advanced_simd_copy
      { Q := 1#1, op := 0#1, imm5 := 0b00001#5, imm4 := 0b0001#4, Rn := n, Rd := d })
  | .movi0 d => .DPSFP (.Advanced_simd_modified_immediate
      { Q := 1#1, op := 1#1, a := 0#1, b := 0#1, c := 0#1, cmode := 0b1110#4, o2 := 0#1,
        d := 0#1, e := 0#1, f := 0#1, g := 0#1, h := 0#1, Rd := d })
  | .ldp t t2 n imm => .LDST (.Reg_pair_signed_offset
      { opc := 0b10#2, V := 1#1, L := 1#1, imm7 := imm, Rt2 := t2, Rn := n, Rt := t })
  | .ldrQ t n imm => .LDST (.Reg_imm_post_indexed
      { size := 0b00#2, V := 1#1, opc := 0b11#2, imm9 := imm, Rn := n, Rt := t })
  | .ldrD t n imm => .LDST (.Reg_imm_post_indexed
      { size := 0b11#2, V := 1#1, opc := 0b01#2, imm9 := imm, Rn := n, Rt := t })
  | .ldrB t n imm => .LDST (.Reg_imm_post_indexed
      { size := 0b00#2, V := 0#1, opc := 0b01#2, imm9 := imm, Rn := n, Rt := t })
  | .cmeq d n m => .DPSFP (.Advanced_simd_three_same
      { Q := 1#1, U := 1#1, size := 0b00#2, Rm := m, opcode := 0b10001#5, Rn := n, Rd := d })
  | .cmeq8 d n m => .DPSFP (.Advanced_simd_three_same
      { Q := 0#1, U := 1#1, size := 0b00#2, Rm := m, opcode := 0b10001#5, Rn := n, Rd := d })
  | .vsub d n m => .DPSFP (.Advanced_simd_three_same
      { Q := 1#1, U := 1#1, size := 0b00#2, Rm := m, opcode := 0b10000#5, Rn := n, Rd := d })
  | .vadd d n m => .DPSFP (.Advanced_simd_three_same
      { Q := 1#1, U := 0#1, size := 0b00#2, Rm := m, opcode := 0b10000#5, Rn := n, Rd := d })
  | .vadd2 d n m => .DPSFP (.Advanced_simd_three_same
      { Q := 1#1, U := 0#1, size := 0b11#2, Rm := m, opcode := 0b10000#5, Rn := n, Rd := d })
  | .uaddlv d n => .DPSFP (.Advanced_simd_across_lanes
      { Q := 1#1, U := 1#1, size := 0b00#2, opcode := 0b00011#5, Rn := n, Rd := d })
  | .fmov d n => .DPSFP (.Conversion_between_FP_and_Int
      { sf := 1#1, S := 0#1, ftype := 0b01#2, rmode := 0b00#2, opcode := 0b110#3, Rn := n, Rd := d })

/-- The registers and flags. `pc` is the index of the next instruction. The
flags N and V are not kept: nothing reads them. -/
structure V where
  g : Reg → BitVec 64
  q : Reg → BitVec 128
  c : BitVec 1
  z : BitVec 1
  pc : Nat

/-- `f`, but `x` at `d`. -/
def upd {α : Type} (f : Reg → α) (d : Reg) (x : α) : Reg → α := fun i => if i = d then x else f i

/-- The mask of an `AND` immediate. -/
def mask (N : BitVec 1) (immr imms : BitVec 6) : BitVec 64 :=
  match decode_bit_masks N imms immr true 64 with
  | some (m, _) => m
  | none => 0#64

/-- One step of the small machine, with the memory `m`. -/
def exec (m : Memory) (i : I) (v : V) : V :=
  match i with
  | .addi d n imm => { v with g := upd v.g d (v.g n + setWidth 64 imm), pc := v.pc + 1 }
  | .subi d n imm => { v with g := upd v.g d (v.g n - setWidth 64 imm), pc := v.pc + 1 }
  | .movz d imm => { v with g := upd v.g d (setWidth 64 imm), pc := v.pc + 1 }
  | .andi d n N r s => { v with g := upd v.g d (v.g n &&& mask N r s), pc := v.pc + 1 }
  | .add d n m => { v with g := upd v.g d (v.g n + v.g m), pc := v.pc + 1 }
  | .sub d n m => { v with g := upd v.g d (v.g n - v.g m), pc := v.pc + 1 }
  | .cmp n m => { v with
      c := if (v.g n).toNat < (v.g m).toNat then 0#1 else 1#1
      z := if v.g n = v.g m then 1#1 else 0#1
      pc := v.pc + 1 }
  | .cmpw n m => { v with
      c := if (setWidth 32 (v.g n)).toNat < (setWidth 32 (v.g m)).toNat then 0#1 else 1#1
      z := if setWidth 32 (v.g n) = setWidth 32 (v.g m) then 1#1 else 0#1
      pc := v.pc + 1 }
  | .cselLo d n m => { v with
      g := upd v.g d (if v.c = 0#1 then v.g n else v.g m), pc := v.pc + 1 }
  | .csincNe d n m => { v with
      g := upd v.g d (if v.z = 0#1 then v.g n else v.g m + 1#64), pc := v.pc + 1 }
  | .cbz n k => { v with pc := if v.g n = 0#64 then k else v.pc + 1 }
  | .cbnz n k => { v with pc := if v.g n = 0#64 then v.pc + 1 else k }
  | .dup d n => { v with q := upd v.q d (dup16 (setWidth 8 (v.g n))), pc := v.pc + 1 }
  | .movi0 d => { v with q := upd v.q d 0#128, pc := v.pc + 1 }
  | .ldp t t2 n imm =>
    let x := rdm m 32 (v.g n + (signExtend 64 imm <<< 4))
    { v with q := upd (upd v.q t (extractLsb' 0 128 x)) t2 (extractLsb' 128 128 x),
             pc := v.pc + 1 }
  | .ldrQ t n imm => { v with
      q := upd v.q t (rdm m 16 (v.g n)), g := upd v.g n (v.g n + signExtend 64 imm),
      pc := v.pc + 1 }
  | .ldrD t n imm => { v with
      q := upd v.q t (setWidth 128 (rdm m 8 (v.g n))), g := upd v.g n (v.g n + signExtend 64 imm),
      pc := v.pc + 1 }
  | .ldrB t n imm => { v with
      g := upd (upd v.g t (setWidth 64 (rdm m 1 (v.g n)))) n (v.g n + signExtend 64 imm),
      pc := v.pc + 1 }
  | .cmeq d n m => { v with q := upd v.q d (cmp16 (v.q n) (v.q m)), pc := v.pc + 1 }
  | .cmeq8 d n m => { v with q := upd v.q d (cmp8 (v.q n) (v.q m)), pc := v.pc + 1 }
  | .vsub d n m => { v with q := upd v.q d (sub16 (v.q n) (v.q m)), pc := v.pc + 1 }
  | .vadd d n m => { v with q := upd v.q d (add16 (v.q n) (v.q m)), pc := v.pc + 1 }
  | .vadd2 d n m => { v with q := upd v.q d (add2 (v.q n) (v.q m)), pc := v.pc + 1 }
  | .uaddlv d n => { v with q := upd v.q d (addl (v.q n)), pc := v.pc + 1 }
  | .fmov d n => { v with g := upd v.g d (setWidth 64 (v.q n)), pc := v.pc + 1 }

/-- What an instruction loads: the address of the first byte, and how many bytes. -/
def load : I → V → List (BitVec 64 × Nat)
  | .ldp _ _ n imm, v => [(v.g n + (signExtend 64 imm <<< 4), 32)]
  | .ldrQ _ n _, v => [(v.g n, 16)]
  | .ldrD _ n _, v => [(v.g n, 8)]
  | .ldrB _ n _, v => [(v.g n, 1)]
  | _, _ => []

/-- What the proof about the forms asks of an instruction at index `pc`: general
registers are not number 31, the fields are ones that the model accepts, and a
branch goes where `k` says. -/
def ok (pc : Nat) : I → Bool
  | .addi d n _ | .subi d n _ => d ≠ 31#5 ∧ n ≠ 31#5
  | .movz d _ => d ≠ 31#5
  | .andi d n N r s => d ≠ 31#5 ∧ n ≠ 31#5 ∧ (decode_bit_masks N s r true 64).isSome
  | .add d n m | .sub d n m | .cselLo d n m | .csincNe d n m => d ≠ 31#5 ∧ n ≠ 31#5 ∧ m ≠ 31#5
  | .cmp n m | .cmpw n m => n ≠ 31#5 ∧ m ≠ 31#5
  | .cbz n k | .cbnz n k => n ≠ 31#5 ∧
      BitVec.ofNat 64 (4 * pc) + signExtend 64 (disp pc k ++ 0b00#2) = BitVec.ofNat 64 (4 * k)
  | .dup _ n => n ≠ 31#5
  | .movi0 _ => true
  | .ldp t t2 n _ => n ≠ 31#5 ∧ t ≠ t2
  | .ldrQ _ n _ | .ldrD _ n _ => n ≠ 31#5
  | .ldrB t n _ => n ≠ 31#5 ∧ t ≠ 31#5 ∧ n ≠ t
  | .cmeq .. | .cmeq8 .. | .vsub .. | .vadd .. | .vadd2 .. | .uaddlv .. => true
  | .fmov d _ => d ≠ 31#5

end Count
