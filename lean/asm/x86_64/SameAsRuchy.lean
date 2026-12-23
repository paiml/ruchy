import Count.Correct
import RuchyCount

/-!
The machine code of `count.s` gives what the Ruchy program `count.ruchy` gives.
-/

namespace Count

open Kraken.X64

/-- **The machine code and the Ruchy program give the same number.**

For every list of bytes and every byte, from a state as in `count_correct`: the
Ruchy function `count` returns a number `k`, whatever built-in functions there
are, and the machine code gets to its return address with `k` in `rax`. What
`count_correct` says of memory, of the registers and of what is read holds of the
same run. -/
theorem same_as_ruchy (code : Int64 → UInt8) (base : Int64) (s : MachineData)
    (xs : List UInt8) (c : UInt8) (ra : UInt64)
    (h_code : ∀ i (h : i < bytes.length), code (base + .ofNat i) = bytes[i])
    (h_mem : ∀ i (h : i < xs.length), s.dmem[s.regs.rdi.toBitVec + .ofNat 64 i]? = some xs[i])
    (h_rsi : s.regs.rsi.toNat = xs.length)
    (h_rdx : s.regs.rdx.toUInt8 = c)
    (h_ra : Mem.loadInt s.dmem s.regs.rsp 8 = some (ra.toNat : Int)) :
    ∃ k,
      (∀ prim fuel, Ruchy.countProg.run prim (fuel + 1) "count"
        [Ruchy.bytes (xs.map UInt8.toBitVec), .nat c.toNat] = .ok (.nat k)) ∧
      Eventually (step code)
        (fun t =>
          t.pc = ra.toInt64 ∧
          t.data.regs.rax.toNat = k ∧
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
  refine ⟨xs.count c, fun prim fuel => ?_, count_correct code base s xs c ra h_code h_mem h_rsi
    h_rdx h_ra⟩
  have hl : (xs.map UInt8.toBitVec).length < Ruchy.natEnd := by
    rw [List.length_map, ← h_rsi]; exact s.regs.rsi.toNat_lt
  have hc : (xs.map UInt8.toBitVec).count c.toBitVec = xs.count c :=
    List.countP_map .. |>.trans (List.countP_congr fun x _ => by
      simp only [Function.comp_apply, beq_iff_eq]; exact UInt8.toBitVec_inj)
  rw [← hc]
  exact Ruchy.count_means prim fuel _ c.toBitVec hl

end Count
