import Count.Code
import Parse.Code

/-!
Tests for the model, part one: writes tests to the standard output. Each has an
instruction of `count.s` or `parse_simple.s`, a random state, and the state after it as
the theorems' own function `Asm.effects` gives it. `conformance.c` runs them on the processor.
-/

open Kraken.X64 Asm

/-- The page that the instructions may read: 4096 bytes, and nothing around them. -/
def page : Nat := 0x20000000

/-- Where the instruction stands. -/
def place : Nat := 0x10000800

abbrev Rand := StateM UInt64

/-- The next number of the generator SplitMix64. -/
def rand : Rand UInt64 := do
  let s := (← get) + 0x9E3779B97F4A7C15
  set s
  let z := (s ^^^ (s >>> 30)) * 0xBF58476D1CE4E5B9
  let z := (z ^^^ (z >>> 27)) * 0x94D049BB133111EB
  return z ^^^ (z >>> 31)

def below (n : Nat) : Rand Nat := return (← rand).toNat % n

def pick {α : Type} [Inhabited α] (l : Array α) : Rand α := return l[← below l.size]!

/-- A byte, more often than by chance one of a few. -/
def someByte : Rand UInt8 := do
  if (← below 4) = 0 then return (← rand).toUInt8 else pick #[0, 1, 0x2f, 0x30, 0x39, 0x61, 0x7f, 0x80, 0xff]

/-- The contents of the page: chosen bytes, random bytes, and in the last quarter
addresses that a `ret` can go to. -/
def contents : Rand (Array UInt8) := do
  let mut a := #[]
  for i in [0:4096] do
    if i < 1536 then a := a.push (← someByte)
    else if i < 3072 then a := a.push (← rand).toUInt8
    else if i % 8 < 5 then a := a.push (← rand).toUInt8
    else a := a.push 0
  return a

/-- A number for a general register: small, near a power of two, equal to one that the
code compares with, or any. -/
def someWord : Rand (BitVec 64) := do
  let r ← rand
  let one : UInt64 := 1
  let w ← match ← below 9 with
    | 0 => return .ofNat 64 (← below 4)
    | 1 => return .ofNat 64 (← below 130)
    | 2 => pick #[3, 4, 7, 8, 15, 16, 31, 32, 37, 38, 47, 48, 63, 64, 65]
    | 3 => pure (one <<< (r % 64))
    | 4 => pure ((one <<< (r % 64)) - 1)
    | 5 => pure (0 - r % 130)
    | 6 => pure (r >>> 32)
    | _ => pure r
  return w.toBitVec

def ofWords (l : List UInt64) : BitVec 512 :=
  l.foldr (fun x acc => acc <<< 64 ||| x.toBitVec.setWidth 512) 0

/-- The contents of a vector register: chosen bytes, random bits, or all bits equal. -/
def someVector : Rand (BitVec 512) := do
  match ← below 6 with
  | 0 => return 0
  | 1 => return BitVec.allOnes 512
  | 2 | 3 =>
    let mut x : BitVec 512 := 0
    for _ in [0:64] do x := x <<< 8 ||| (← someByte).toBitVec.setWidth 512
    return x
  | _ =>
    let mut l := []
    for _ in [0:8] do l := (← rand) :: l
    return ofWords l

/-- The memory that an instruction reads, other than `ret`. -/
def operand : Instr → Option AddrExpr
  | .avx _ _ (.vpcmpeq _ _ _ (.mem a)) | .avx _ _ (.vpcmpgt _ _ _ (.mem a))
  | .avx _ _ (.vpor _ _ (.mem a)) | .avx _ _ (.vmovdqu _ (.mem a)) | .avx _ _ (.vmovIn _ _ (.mem a))
  | .regular _ _ (.cmp (.mem a) _) | .regular _ _ (.movzx _ (.mem a)) => some a
  | _ => none

/-- An address, mostly inside the page and sometimes across one of its ends. -/
def someAddress : Rand Nat := do
  match ← below 8 with
  | 0 => return page - 64 + (← below 128)
  | 1 => return page + 4096 - 64 + (← below 128)
  | _ => return page + (← below 4032)

def someState (i : Instr) (m : DataMem) : Rand MachineData := do
  let mut s : MachineData := { dmem := m }
  for n in [0:16] do
    let x ← if n > 0 ∧ (← below 8) = 0 then pure (s.regs.get64 (gpr (← below n))) else someWord
    s := { s with regs := s.regs.set64 (gpr n) x }
  for n in [0:16] do
    let x ← if n > 0 ∧ (← below 6) = 0 then
        -- a register that differs from another one in a single byte
        pure (s.zmms.get512 (mm (← below n)) ^^^
          ((← someByte).toBitVec.setWidth 512 <<< (8 * (← below 64))))
      else someVector
    s := { s with zmms := s.zmms.set512 (mm n) x }
  let f ← rand
  let bit (k : UInt64) : Bool := (f >>> k) % 2 = 1
  s := { s with status := ⟨bit 0, bit 1, bit 2, bit 3, bit 4, bit 5⟩, df := bit 6 }
  match operand i with
  | some ⟨some (.reg b), idx, .int64 d⟩ =>
    let index := match idx with
      | some ⟨r, w⟩ => s.regs.get64 r * .ofNat 64 w.bytes
      | none => 0
    s := { s with regs := s.regs.set64 b (.ofNat 64 (← someAddress) - index - d.toBitVec) }
  | _ => pure ()
  if i matches .regular _ _ .ret then
    let a ← match ← below 8 with
      | 0 => pick #[page - 8, page - 7, page - 1, page + 4089, page + 4095, page + 4096]
      | _ => return { s with regs := s.regs.set64 .rsp (.ofNat 64 (page + 3072 + 8 * (← below 128))) }
    s := { s with regs := s.regs.set64 .rsp (.ofNat 64 a) }
  return s

/-! ### Writing -/

def put (a : ByteArray) (x : UInt64) : ByteArray :=
  (List.range 8).foldl (fun a i => a.push (x >>> (8 * i.toUInt64)).toUInt8) a

/-- The flags as the processor has them in one register. -/
def flagWord (s : MachineData) : UInt64 :=
  let bit (b : Bool) (k : UInt64) : UInt64 := if b then 1 <<< k else 0
  bit s.status.cf 0 ||| bit s.status.pf 2 ||| bit s.status.af 4 ||| bit s.status.zf 6 |||
    bit s.status.sf 7 ||| bit s.df 10 ||| bit s.status.of 11

def putState (a : ByteArray) (pc : Int64) (s : MachineData) : ByteArray := Id.run do
  let mut a := put (put a pc.toUInt64) (flagWord s)
  for n in [0:16] do a := put a (.ofBitVec (s.regs.get64 (gpr n)))
  for n in [0:16] do
    let x := s.zmms.get512 (mm n)
    for k in [0:8] do a := put a (.ofBitVec (x.extractLsb' (64 * k) 64))
  return a

/-- One test: the instruction, the state before, whether the model is stuck, the flags
that the model leaves open, and the state after. -/
def test (instr : List UInt8) (d : Decoded) (m : DataMem) : Rand ByteArray := do
  let s ← someState d.instr m
  let mut a := put ByteArray.empty instr.length.toUInt64
  for i in [0:16] do a := a.push (instr.getD i 0xcc)
  let pc : Int64 := .ofNat place
  a := putState a pc s
  let code (x : Int64) : UInt8 := instr.getD (x - pc).toNatClampNeg 0xcc
  -- With all undefined bits 0, and with all of them 1.
  let after (h : UInt64) := (effects code ⟨s, pc⟩).map (·.run h)
  match after 0, after (0 - 1) with
  | some (.ok t), some (.ok u) =>
    a := put (put a 0) (flagWord t.data ^^^ flagWord u.data)
    return putState a t.pc t.data
  | _, _ => return putState (put (put a 1) 0) pc s

def main (args : List String) : IO Unit := do
  let some count := args.head?.bind String.toNat? | throw <| IO.userError "how many tests?"
  let out ← IO.getStdout
  let (memory, seed) := contents.run 20261223
  let m : DataMem := (List.range 4096).foldl
    (fun m i => m.insert (.ofNat 64 (page + i)) memory[i]!) ∅
  out.write ⟨memory⟩
  -- Each instruction once, also if it stands at several places.
  let all (c : Code) := c.listing.map fun e => ((c.bytes.drop e.1).take e.2.len, e.2)
  let instrs := (all Count.code ++ all Parse.code).foldl
    (fun l e => if l.any (·.1 = e.1) then l else e :: l) []
  let mut seed := seed
  for (b, d) in instrs.reverse do
    for _ in [0:count] do
      let (a, s) := (test b d m).run seed
      seed := s
      out.write a
  out.write (put ByteArray.empty 0)
  out.flush
