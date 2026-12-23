import Count.Correct
import RuchyCount

/-!
The machine code of `count.s` gives what the Ruchy program `count.ruchy` gives.
-/

namespace Count

/-- **The machine code and the Ruchy program give the same number.**

For every list of bytes and every byte, from a state as in `count_correct`: the
Ruchy function `count` returns a number `k`, whatever built-in functions there
are, and the machine code gets to its return address with `k` in `x0`. What
`count_correct` says of memory, of the registers and of what is read holds of the
same run. -/
theorem same_as_ruchy (s : ArmState) (base : BitVec 64) (xs : List (BitVec 8)) (c : BitVec 8)
    (h_program : ∀ i (h : i < words.length),
      fetch_inst (base + BitVec.ofNat 64 (4 * i)) s = some words[i])
    (h_pc : r .PC s = base)
    (h_err : r .ERR s = .None)
    (h_len : BitVec.toNat (r (.GPR 1#5) s) = xs.length)
    (h_mem : ∀ i (h : i < xs.length), read_mem (r (.GPR 0#5) s + BitVec.ofNat 64 i) s = xs[i])
    (h_byte : BitVec.setWidth 8 (r (.GPR 2#5) s) = c) :
    ∃ n k,
      (∀ prim fuel, Ruchy.countProg.run prim (fuel + 1) "count" [Ruchy.bytes xs, .nat c.toNat] = .ok (.nat k)) ∧
      r .ERR (run n s) = .None ∧
      r .PC (run n s) = r (.GPR 30#5) s ∧
      BitVec.toNat (r (.GPR 0#5) (run n s)) = k ∧
      (run n s).mem = s.mem ∧
      (∀ i : BitVec 5, 18#5 ≤ i → r (.GPR i) (run n s) = r (.GPR i) s) ∧
      ∀ i : BitVec 5, 8#5 ≤ i → i ≤ 15#5 →
        BitVec.setWidth 64 (r (.SFP i) (run n s)) = BitVec.setWidth 64 (r (.SFP i) s) := by
  obtain ⟨n, h1, h2, h3, h4, h5, h6, _⟩ :=
    count_correct s base xs c h_program h_pc h_err h_len h_mem h_byte
  have hl : xs.length < Ruchy.natEnd := by
    rw [← h_len]; exact (r (.GPR 1#5) s).isLt
  exact ⟨n, xs.count c, fun prim fuel => Ruchy.count_means prim fuel xs c hl, h1, h2, h3, h4, h5, h6⟩

end Count
