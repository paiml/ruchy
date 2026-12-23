import Kraken.OmniSemantics
import Kraken.X64.Semantics

/-!
The processor as the theorem sees it: it fetches the bytes at the program counter,
decodes them, and does what Kraken says about the instruction.

Kraken has the meaning of instructions but no machine code. The decoder is ours. It
knows the instruction forms of `count.s` and `parse_simple.s` and no others: for all
other bytes it answers `none`, and then the machine is stuck. The names of the fields
are those of the processor's manual (Intel SDM, volume 2, chapter 2).
-/

namespace Asm

open Kraken.X64
open Kraken (Labels)

/-! ### Decoding -/

/-- A decoded instruction. -/
structure Decoded where
  /-- The instruction. A conditional jump goes to the label `"target"`. -/
  instr : Instr
  /-- How many bytes it has. -/
  len : Nat
  /-- For a conditional jump: how far the target is from the end of the instruction. For
  `jmp` Kraken has that distance in the instruction itself. -/
  rel : Int64 := 0
  deriving DecidableEq

/-- General register number `n`. -/
def gpr (n : Nat) : Reg64 :=
  [Reg64.rax, .rcx, .rdx, .rbx, .rsp, .rbp, .rsi, .rdi, .r8, .r9, .r10, .r11, .r12, .r13,
    .r14, .r15].getD n .rax

/-- Vector register number `n`. -/
def mm (n : Nat) : RegMm :=
  [RegMm.mm0, .mm1, .mm2, .mm3, .mm4, .mm5, .mm6, .mm7, .mm8, .mm9, .mm10, .mm11, .mm12,
    .mm13, .mm14, .mm15].getD n .mm0

/-- A vector register at the width that `VEX.L` gives. -/
def vreg : (w : AvxWidth) → Nat → AvxReg w
  | .W128, n => .xmm (mm n)
  | .W256, n => .ymm (mm n)
  | .W512, n => .zmm (mm n)

/-- One byte as a signed number: an immediate or a displacement. -/
def s8 (b : UInt8) : Int64 := .ofBitVec (b.toBitVec.signExtend 64)

/-- Four bytes from `i` on as a signed number, the lowest byte first. -/
def s32 (b : Nat → UInt8) (i : Nat) : Int64 :=
  .ofBitVec (((b (i + 3)).toBitVec ++ (b (i + 2)).toBitVec ++ (b (i + 1)).toBitVec ++
    (b i).toBitVec : BitVec 32).signExtend 64)

/-- What stands before the operands: the prefixes and the opcode. -/
structure Head where
  /-- Is there a VEX prefix? -/
  vex : Bool
  /-- The mandatory prefix: 0 for none, 1 for `66`, 2 for `F3`, 3 for `F2`. -/
  pp : Nat
  /-- The opcode map: 0 for one byte, 1 after `0F`, 2 after `0F 38`, 3 after `0F 3A`. -/
  map : Nat
  op : Nat
  /-- Is there a REX prefix? -/
  rex : Bool := false
  W : Bool := false
  /-- What the bits `R`, `X` and `B` add to a register number: 0 or 8. -/
  R : Nat := 0
  X : Nat := 0
  B : Nat := 0
  vvvv : Nat := 0
  L : Bool := false
  /-- How many bytes these are. -/
  len : Nat

/-- Reads the prefixes and the opcode. Byte `i` of the instruction is `b i`. -/
def head (b : Nat → UInt8) : Head :=
  let n i := (b i).toNat
  let bit (x k : Nat) : Bool := x / 2 ^ k % 2 = 1
  let ext (set : Bool) : Nat := if set then 8 else 0
  if n 0 = 0xC5 then
    -- In a VEX prefix R, X, B and vvvv are inverted.
    { vex := true, pp := n 1 % 4, map := 1, op := n 2, R := ext (!bit (n 1) 7),
      vvvv := 15 - n 1 / 8 % 16, L := bit (n 1) 2, len := 3 }
  else if n 0 = 0xC4 then
    { vex := true, pp := n 2 % 4, map := n 1 % 32, op := n 3, W := bit (n 2) 7,
      R := ext (!bit (n 1) 7), X := ext (!bit (n 1) 6), B := ext (!bit (n 1) 5),
      vvvv := 15 - n 2 / 8 % 16, L := bit (n 2) 2, len := 4 }
  else
    let f3 := n 0 = 0xF3
    let i := if f3 then 1 else 0
    let rex := n i / 16 = 4
    let j := if rex then i + 1 else i
    let esc := n j = 0x0F
    let k := if esc then j + 1 else j
    { vex := false, pp := if f3 then 2 else 0, map := if esc then 1 else 0, op := n k, rex,
      W := rex && bit (n i) 3, R := ext (rex && bit (n i) 2), X := ext (rex && bit (n i) 1),
      B := ext (rex && bit (n i) 0), len := k + 1 }

/-- The operand that is a register or in memory. -/
inductive RM
  | reg (n : Nat)
  | mem (a : AddrExpr)

/-- The operands: the `reg` field, the register or memory operand, and how many bytes
the instruction has up to here. -/
structure Args where
  reg : Nat
  rm : RM
  len : Nat

/-- Reads the ModRM byte and what belongs to it: the SIB byte and a displacement of 0 or
1 bytes. A memory operand must have a base register. -/
def args (b : Nat → UInt8) (h : Head) : Option Args :=
  let m := (b h.len).toNat
  let mod := m / 64
  let reg := m / 8 % 8 + h.R
  let rm := m % 8
  let mem (base : Nat) (idx : Option AddrIndex) (i : Nat) : Option Args :=
    let at_ (d : Int64) : RM := .mem { base := some (.reg (gpr base)), idx, disp := .int64 d }
    if mod = 0 then some { reg, rm := at_ 0, len := i }
    else if mod = 1 then some { reg, rm := at_ (s8 (b i)), len := i + 1 }
    else none
  if mod = 3 then some { reg, rm := .reg (rm + h.B), len := h.len + 1 }
  else if rm = 4 then
    let s := (b (h.len + 1)).toNat
    let index := s / 8 % 8 + h.X
    let scale := [Width.W8, .W16, .W32, .W64].getD (s / 64) .W8
    if s % 8 = 5 then none
    else mem (s % 8 + h.B) (if index = 4 then none else some ⟨gpr index, scale⟩) (h.len + 2)
  else if rm = 5 then none
  else mem (rm + h.B) none (h.len + 1)

/-- The operand as a general register or memory operand of 32 or 64 bits. -/
def RM.gp (w : Width) : RM → RegOrMem w
  | .reg n => .reg (.low (gpr n) w)
  | .mem a => .mem a

/-- Register number `n` as a byte register. Without REX, 4 to 7 are `ah` to `bh`, which we
do not need. -/
def byteReg (h : Head) (n : Nat) : Option (Reg .W8) :=
  if h.rex ∨ n < 4 then some (.low (gpr n) .W8) else none

/-- The operand as a byte operand. -/
def RM.gp8 (h : Head) : RM → Option (RegOrMem .W8)
  | .reg n => (byteReg h n).map .reg
  | .mem a => some (.mem a)

/-- The operand as a vector operand. -/
def RM.vec (w : AvxWidth) : RM → AvxRegOrMem w
  | .reg n => .avx (vreg w n)
  | .mem a => .mem a

/-- The condition of a conditional jump: the low half of its opcode. -/
def cond : Nat → Option CondCode
  | 2 => some .b
  | 4 => some .e
  | 5 => some .ne
  | 7 => some .a
  | _ => none

/-- The instructions without VEX prefix. -/
def plain (b : Nat → UInt8) (h : Head) : Option Decoded :=
  let w : Width := if h.W then .W64 else .W32
  let ins (o : Operation w) (len : Nat) : Option Decoded :=
    some { instr := .regular .W64 w o, len }
  let ins8 (o : Operation .W8) (len : Nat) : Option Decoded :=
    some { instr := .regular .W64 .W8 o, len }
  let jump (cc : Option CondCode) (len : Nat) (rel : Int64) : Option Decoded :=
    cc.map fun cc => { instr := .regular .W64 .W64 (.jcc cc "target"), len, rel }
  let goto (len : Nat) (rel : Int64) : Option Decoded :=
    some { instr := .regular .W64 .W64 (.jmp (.rel (.int64 rel))), len }
  match h.map, h.pp, h.op / 16, h.op % 16 with
  | 0, 0, 0x7, cc => jump (cond cc) (h.len + 1) (s8 (b h.len))
  | 1, 0, 0x8, cc => jump (cond cc) (h.len + 4) (s32 b h.len)
  | 0, 0, 0xC, 0x3 => some { instr := .regular .W64 .W64 .ret, len := h.len }
  | 0, 0, 0xE, 0x9 => goto (h.len + 4) (s32 b h.len)
  | 0, 0, 0xE, 0xB => goto (h.len + 1) (s8 (b h.len))
  | 0, 0, 0xB, r =>
    if h.rex ∨ r < 8 then none
    else ins (.mov (.reg (.low (gpr (r - 8)) w)) (.imm (.int64 (s32 b h.len)))) (h.len + 4)
  | map, pp, hi, lo =>
    (args b h).bind fun a =>
    let rm := a.rm.gp w
    let reg : Reg w := .low (gpr a.reg) w
    let digit := a.reg % 8
    let i8 := s8 (b a.len)
    match map, pp, hi, lo with
    | 0, 0, 0x0, 0x1 => ins (.add rm (.reg reg)) a.len
    | 0, 0, 0x0, 0x9 => ins (.or rm (.reg reg)) a.len
    | 0, 0, 0x2, 0x9 => ins (.sub rm (.reg reg)) a.len
    | 0, 0, 0x3, 0x1 => ins (.xor rm (.reg reg)) a.len
    | 0, 0, 0x3, 0x9 => ins (.cmp rm (.reg reg)) a.len
    | 0, 0, 0x8, 0x5 => ins (.test rm (.reg reg)) a.len
    | 0, 0, 0x8, 0x9 => ins (.mov rm (.reg reg)) a.len
    | 0, 0, 0x8, 0xD =>
      match a.rm with
      | .mem m => ins (.lea reg m) a.len
      | .reg _ => none
    | 0, 0, 0x8, 0x3 =>
      match digit with
      | 0 => ins (.add rm (.imm (.int64 i8))) (a.len + 1)
      | 4 => ins (.and rm (.imm (.int64 i8))) (a.len + 1)
      | 5 => ins (.sub rm (.imm (.int64 i8))) (a.len + 1)
      | 7 => ins (.cmp rm (.imm (.int64 i8))) (a.len + 1)
      | _ => none
    | 0, 0, 0xC, 0x1 =>
      match digit with
      | 4 => ins (.shl rm (.imm8 (.int64 i8))) (a.len + 1)
      | 5 => ins (.shr rm (.imm8 (.int64 i8))) (a.len + 1)
      | _ => none
    | 0, 0, 0xF, 0x7 => if digit = 3 then ins (.neg rm) a.len else none
    | 0, 0, 0xF, 0xF => if digit = 1 then ins (.dec rm) a.len else none
    | 1, 0, 0x4, 0x2 => ins (.cmovcc .b reg rm) a.len
    | 1, 2, 0xB, 0x8 => ins (.popcnt reg rm) a.len
    | _, _, _, _ =>
      (a.rm.gp8 h).bind fun rm8 =>
      match map, pp, hi, lo with
      | 0, 0, 0x3, 0x8 => (byteReg h a.reg).bind fun r => ins8 (.cmp rm8 (.reg r)) a.len
      | 0, 0, 0xF, 0x6 => if digit = 0 then ins8 (.test rm8 (.imm (.int64 i8))) (a.len + 1) else none
      | 1, 0, 0x9, 0x4 => ins8 (.setcc .e rm8) a.len
      | 1, 0, 0xB, 0x6 => ins (.movzx reg rm8) a.len
      | _, _, _, _ => none

/-- The instructions with VEX prefix. Those with two operands need `vvvv = 0`. -/
def vector (b : Nat → UInt8) (h : Head) : Option Decoded :=
  if h.map = 1 ∧ h.pp = 0 ∧ h.op = 0x77 then
    if h.L ∨ h.vvvv ≠ 0 then none else some { instr := .avx .W64 .W128 .vzeroupper, len := h.len }
  else
  (args b h).bind fun a =>
  let w : AvxWidth := if h.L then .W256 else .W128
  let ins (o : AvxOperation w) (len : Nat := a.len) : Option Decoded :=
    some { instr := .avx .W64 w o, len }
  let g : Width := if h.W then .W64 else .W32
  let ins' (o : Operation g) : Option Decoded :=
    if h.L then none else some { instr := .regular .W64 g o, len := a.len }
  let two (d : Option Decoded) : Option Decoded := if h.vvvv = 0 then d else none
  let dst : AvxRegOrMem w := .avx (vreg w a.reg)
  let src1 : AvxRegOrMem w := .avx (vreg w h.vvvv)
  let src2 := a.rm.vec w
  match h.map, h.pp, h.op / 16, h.op % 16 with
  | 1, 1, 0x6, 0x2 => ins (.vpunpckl .W32 dst src1 src2)
  | 1, 1, 0x6, 0x4 => ins (.vpcmpgt .W8 dst src1 src2)
  | 1, 1, 0x6, 0xC => ins (.vpunpckl .W64 dst src1 src2)
  | 1, 1, 0x6, 0xD => ins (.vpunpckh .W64 dst src1 src2)
  | 1, 1, 0x7, 0x4 => ins (.vpcmpeq .W8 dst src1 src2)
  | 1, 1, 0xD, 0x4 => ins (.vpadd .W64 dst src1 src2)
  | 1, 1, 0xD, 0xF => ins (.vpandn dst src1 src2)
  | 1, 1, 0xE, 0xB => ins (.vpor dst src1 src2)
  | 1, 1, 0xE, 0xF => ins (.vpxor dst src1 src2)
  | 1, 1, 0xF, 0x6 => ins (.vpsadbw dst src1 src2)
  | 1, 1, 0xF, 0x8 => ins (.vpsub .W8 dst src1 src2)
  | 1, 1, 0xF, 0xC => ins (.vpadd .W8 dst src1 src2)
  | 1, 2, 0x6, 0xF => two (ins (.vmovdqu dst src2))
  | 1, 1, 0x7, 0x3 =>
    -- The destination is in `vvvv`; `reg` belongs to the opcode.
    match a.reg % 8, a.rm with
    | 6, .reg n => ins (.vpsll .W64 src1 (.avx (vreg w n)) (.imm8 (.int64 (s8 (b a.len))))) (a.len + 1)
    | _, _ => none
  | 1, 1, 0x6, 0xE =>
    if h.L then none
    else two (some { instr := .avx .W64 .W128 (.vmovIn g (vreg .W128 a.reg) (a.rm.gp g)), len := a.len })
  | 1, 1, 0x7, 0xE =>
    if h.L then none
    else two (some { instr := .avx .W64 .W128 (.vmovOut g (a.rm.gp g) (vreg .W128 a.reg)), len := a.len })
  | 1, 2, 0x7, 0xE =>
    match h.L, a.rm with
    | false, .mem m =>
      two (some { instr := .avx .W64 .W128 (.vmovIn .W64 (vreg .W128 a.reg) (.mem m)), len := a.len })
    | _, _ => none
  | 1, 1, 0xD, 0x7 =>
    match a.rm with
    | .reg n => two (ins (.vpmovmskb (.low (gpr a.reg) .W32) (vreg w n)))
    | .mem _ => none
  | 2, 1, 0x5, 0x8 =>
    match h.W, a.rm with
    | false, .reg n => two (ins (.vpbroadcast .W32 (vreg w a.reg) (vreg .W128 n)))
    | _, _ => none
  | 2, 1, 0x7, 0x8 =>
    match h.W, a.rm with
    | false, .reg n => two (ins (.vpbroadcast .W8 (vreg w a.reg) (vreg .W128 n)))
    | _, _ => none
  | 2, 1, 0xF, 0x7 => ins' (.shlx (.low (gpr a.reg) g) (a.rm.gp g) (.low (gpr h.vvvv) g))
  | 2, 3, 0xF, 0x7 => ins' (.shrx (.low (gpr a.reg) g) (a.rm.gp g) (.low (gpr h.vvvv) g))
  | 3, 1, 0x4, 0x6 =>
    if h.W ∨ !h.L then none
    else some
      { instr := .avx .W64 .W256 (.vperm2i128 (.avx (vreg _ a.reg)) (.avx (vreg _ h.vvvv))
          (a.rm.vec _) (.int64 (s8 (b a.len)))), len := a.len + 1 }
  | _, _, _, _ => none

/-- The instruction that begins with the bytes `b 0`, `b 1`, ... -/
def decode (b : Nat → UInt8) : Option Decoded :=
  let h := head b
  if h.vex then vector b h else plain b h

/-! ### One step -/

/-- What the processor does with the instruction at the program counter, as Kraken says it.
`none` if the bytes there do not decode. The code is `code`: the byte at address `a` is
`code a`. -/
def effects (code : Int64 → UInt8) (s : MachineState) : Option Effects :=
  (decode fun i => code (s.pc + .ofNat i)).map fun d =>
    let next := s.pc + .ofNat d.len
    letI : Labels := ⟨fun _ => some (next + d.rel)⟩
    d.instr.interp s.data ⟨s.pc, next⟩ (fun t => .done ⟨t, next⟩) (fun pc t => .done ⟨t, pc⟩)

/-- One step of the processor. From the state `s` the step leads to states that satisfy
`post`, whatever values the undefined flags take. A step that Kraken gives no result does
not satisfy any `post`: that is so for bytes that do not decode, and for a load from an
address where the memory holds nothing. -/
def step (code : Int64 → UInt8) (s : MachineState) (post : MachineState → Prop) : Prop :=
  match effects code s with
  | none => False
  | some e => e.All post

end Asm
