import Parse.Turn
import Parse.Number

/-!
The theorem about `parse`, and a second one that shows that its hypotheses can be met.
-/

namespace Parse

open Kraken.X64 Asm
open Ruchy (parse)

variable {C : Ctx} {v : V}

/-- The first loop. `r` bytes are left. -/
theorem loop (r : Nat) : ∀ {v : V} {o : Nat}, o + r = C.xs.length → Turn C v o → C.E 0x2c v := by
  induction r using Nat.strongRecOn with
  | ind r ih =>
  intro v o hr h
  have next : ∀ u o', o < o' → Turn C u o' → C.E 0x2c u := fun u o' ho hu =>
    ih (C.xs.length - o') (by have := hu.le; omega) (by have := hu.le; omega) hu
  exact turn h (fun u hu => next u _ (by omega) hu) fun u hu => one_number next hu

/-- From the first instruction on. -/
theorem whole (C : Ctx) {v : V} (h_rdi : v.g .rdi = C.p) (h_rsi : (v.g .rsi).toNat = C.xs.length)
    (hk : Keep C.toCtx v.g) : C.E 0 v := by
  refine E_zero rfl ?_
  refine E_mov32i rfl ?_
  refine E_vmovd32 rfl fun x hx => ?_
  refine E_vpbroadcastd (w := .W256) rfl fun y hy => ?_
  refine E_vzero (w := .W128) rfl ?_
  refine E_vzero (w := .W128) rfl ?_
  refine E_vzero (w := .W128) rfl ?_
  refine E_vzero (w := .W128) rfl ?_
  refine E_vzero (w := .W128) rfl ?_
  refine E_vzero (w := .W128) rfl ?_
  refine E_vzero (w := .W128) rfl ?_
  refine loop C.xs.length (o := 0) (Nat.zero_add _) ?_
  exact
    { le := Nat.zero_le _
      rdi := h_rdi.trans (BitVec.add_zero _).symm
      rsi := eq_ofNat h_rsi
      keep := by keep hk
      mm6 := fun i hi => by
        refine (hy i hi).trans ?_
        show x.lane 8 (i % 4) = _
        have c : (((0x30303030 : Int64).toBitVec.setWidth 32).setWidth 64).setWidth 32 =
            (0x30303030#32).lane (8 * 4) 0 := by decide
        have e : x.lane (8 * 4) 0 = _ := hx.trans c
        have := lane8_of_lane e (Nat.mod_lt i (show 0 < 4 by decide))
        rw [Nat.mul_zero, Nat.zero_add] at this
        rw [this]
        have : ∀ j, j < 4 → (0x30303030#32).lane 8 j = 48#8 := by decide
        exact this _ (Nat.mod_lt i (by decide))
      mm7 := rfl
      sum := by
        show 0#64 + (tot 0#512 + 9#64 * tot 0#512 + 90#64 * tot 0#512 + 900#64 * tot 0#512 +
          9000#64 * tot 0#512 + 90000#64 * tot 0#512) + _ = _
        rw [tot_zero]
        simp only [BitVec.mul_zero, BitVec.zero_add, BitVec.add_zero] }

/-- `parse` returns the sum of the numbers in a text, modulo 2^64.

`code` is the memory with the code: at `base` it has the 376 bytes of `parse_simple.s`. The
text is `xs`; it may be empty. `s` is any state in which the arguments are where the calling
convention puts them and `rsp` points to the return address `ra`. `Ruchy.parse` is the sum,
in `RuchyParse.lean`.

`Eventually (step code) P ⟨s, base⟩` says: whatever values the processor leaves in flags
that the manual calls undefined, after finitely many instructions a state is reached for
which `P` holds. A load from an address where the memory `s.dmem` holds nothing makes
`step` false. We ask only for the bytes of `xs` and for the 8 bytes of the return address,
so the code reads nothing else. -/
theorem parse_correct (code : Int64 → UInt8) (base : Int64) (s : MachineData)
    (xs : List UInt8) (ra : UInt64)
    (h_code : ∀ i (h : i < bytes.length), code (base + .ofNat i) = bytes[i])
    (h_mem : ∀ i (h : i < xs.length), s.dmem[s.regs.rdi.toBitVec + .ofNat 64 i]? = some xs[i])
    (h_rsi : s.regs.rsi.toNat = xs.length)
    (h_ra : Mem.loadInt s.dmem s.regs.rsp 8 = some (ra.toNat : Int)) :
    Eventually (step code)
      (fun t =>
        t.pc = ra.toInt64 ∧
        t.data.regs.rax.toNat = parse (xs.map UInt8.toBitVec) % 2 ^ 64 ∧
        t.data.dmem = s.dmem ∧
        t.data.regs.rsp = s.regs.rsp + 8 ∧
        t.data.regs.rbx = s.regs.rbx ∧
        t.data.regs.rbp = s.regs.rbp ∧
        t.data.regs.r12 = s.regs.r12 ∧
        t.data.regs.r13 = s.regs.r13 ∧
        t.data.regs.r14 = s.regs.r14 ∧
        t.data.regs.r15 = s.regs.r15 ∧
        t.data.df = s.df)
      ⟨s, base⟩ := by
  have h_len : xs.length < 2 ^ 64 := h_rsi ▸ s.regs.rsi.toNat_lt
  let C : Ctx := ⟨⟨code, base, s, xs, ra.toBitVec, parse (xs.map UInt8.toBitVec) % 2 ^ 64,
    h_code, h_len, fun i hi => (Std.ExtHashMap.get?_eq_getElem? ..).trans (h_mem i hi), h_ra⟩, rfl⟩
  exact C.returns (whole C (v := C.entry) rfl h_rsi C.keep_entry)

/-- For every list that fits into the memory together with a return address there is a state
that meets the hypotheses of `parse_correct`. Its memory holds the list and the return
address and nothing else. -/
theorem hypotheses_can_be_met (xs : List UInt8) (h : xs.length + 8 ≤ 2 ^ 64) :
    ∃ (code : Int64 → UInt8) (base : Int64) (s : MachineData) (ra : UInt64),
      (∀ i (h : i < bytes.length), code (base + .ofNat i) = bytes[i]) ∧
      (∀ i (h : i < xs.length), s.dmem[s.regs.rdi.toBitVec + .ofNat 64 i]? = some xs[i]) ∧
      s.regs.rsi.toNat = xs.length ∧
      Mem.loadInt s.dmem s.regs.rsp 8 = some (ra.toNat : Int) ∧
      (∀ a : BitVec 64, s.dmem[a]? ≠ none →
        (a - s.regs.rdi.toBitVec).toNat < xs.length ∨ (a - s.regs.rsp.toBitVec).toNat < 8) := by
  obtain ⟨code, base, s, ra, h1, h2, h3, _, h5⟩ := start_exists bytes xs 0 (by decide +kernel) h
  exact ⟨code, base, s, ra, h1, h2, h3, h5⟩

end Parse

#print axioms Parse.parse_correct
#print axioms Parse.hypotheses_can_be_met
