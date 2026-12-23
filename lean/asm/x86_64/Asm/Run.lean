import Asm.ExecV

/-!
Facts about a whole run: the registers that it must keep, the addresses that it reads, how
its end follows from its beginning, and a state from which it can start.
-/

namespace Asm

open Kraken.X64

variable {K : Code} {C : Ctx K} {v : V}

/-- The registers that the function must give back have their values from the entry. -/
structure Keep (C : Ctx K) (g : Reg64 → BitVec 64) : Prop where
  rsp : g .rsp = C.s0.regs.rsp
  saved : ∀ r ∈ saved, g r = C.s0.regs.get64 r

/-- The registers that the code writes. -/
def free : Reg64 → Bool
  | .rax | .rcx | .rdx | .rsi | .rdi => true
  | _ => false

/-- Writing one of the other registers does not disturb that. -/
theorem Keep.upd {g : Reg64 → BitVec 64} (h : Keep C g) {d : Reg64} {x : BitVec 64}
    (hd : free d = true) : Keep C (upd g d x) := by
  have ne : ∀ r, r ∈ Reg64.rsp :: Asm.saved → Asm.upd g d x r = g r := fun r hr => by
    unfold Asm.upd
    rw [ite_eq_right (by rintro rfl; cases r <;> simp_all [Asm.saved, free])]
  exact ⟨(ne _ (by simp)).trans h.rsp, fun r hr => (ne r (by simp [hr])).trans (h.saved r hr)⟩

macro "keep" h:term : tactic =>
  `(tactic| (repeat (refine Keep.upd ?_ rfl)) <;> exact $h)

theorem toNat_ofNat_lt {n : Nat} (h : n < 2 ^ 64) : (BitVec.ofNat 64 n).toNat = n := by
  rw [BitVec.toNat_ofNat, Nat.mod_eq_of_lt h]

theorem eq_ofNat {x : BitVec 64} {k : Nat} (h : x.toNat = k) : x = .ofNat 64 k := by
  rw [← h, BitVec.ofNat_toNat, BitVec.setWidth_eq]

/-- The address `[rdi + e]`, when `rdi` points to byte `o`. -/
theorem addr_start {o m : Nat} {e : Int64} (h : v.g .rdi = C.p + .ofNat 64 o)
    (he : e.toBitVec = .ofNat 64 m) :
    v.addr (ptr .rdi e) = some (C.p + .ofNat 64 (o + m)) := by
  show some (v.g .rdi + e.toBitVec) = _
  rw [h, he, BitVec.add_assoc, ← BitVec.ofNat_add]

/-- The address `[rdi + rsi - m]`, when `rdi` points to byte `o` and `rsi` is `r`. -/
theorem addr_end {o r m : Nat} {e : Int64} (h : v.g .rdi = C.p + .ofNat 64 o)
    (hr : v.g .rsi = .ofNat 64 r) (he : .ofNat 64 m + e.toBitVec = 0#64) (hm : m ≤ o + r) :
    v.addr (ptr2 .rdi .rsi e) = some (C.p + .ofNat 64 (o + r - m)) := by
  show some (v.g .rdi + v.g .rsi * 1#64 + e.toBitVec) = _
  rw [BitVec.mul_one]
  obtain ⟨d, hd⟩ := Nat.exists_eq_add_of_le hm
  rw [h, hr, BitVec.add_assoc C.p, ← BitVec.ofNat_add, hd, Nat.add_sub_cancel_left,
    Nat.add_comm m d, BitVec.ofNat_add, BitVec.add_assoc, BitVec.add_assoc, he, BitVec.add_zero]

/-! ### From the first instruction to the return -/

/-- The view of the state at the entry. -/
def Ctx.entry (C : Ctx K) : V :=
  ⟨C.s0.regs.get64, C.s0.zmms.get512, C.s0.status.cf, C.s0.status.zf⟩

theorem Ctx.keep_entry (C : Ctx K) : Keep C C.entry.g := ⟨rfl, fun _ _ => rfl⟩

/-- What the theorems about whole functions say, if the first instruction leads to the end. -/
theorem Ctx.returns (C : Ctx K) (h : C.E 0 C.entry) :
    Eventually (step C.code)
      (fun t =>
        t.pc = .ofBitVec C.ra ∧
        t.data.regs.rax.toNat = C.res ∧
        t.data.dmem = C.s0.dmem ∧
        t.data.regs.rsp = C.s0.regs.rsp + 8 ∧
        t.data.regs.rbx = C.s0.regs.rbx ∧
        t.data.regs.rbp = C.s0.regs.rbp ∧
        t.data.regs.r12 = C.s0.regs.r12 ∧
        t.data.regs.r13 = C.s0.regs.r13 ∧
        t.data.regs.r14 = C.s0.regs.r14 ∧
        t.data.regs.r15 = C.s0.regs.r15 ∧
        t.data.df = C.s0.df)
      ⟨C.s0, C.base⟩ := by
  have h := h C.s0 ⟨fun _ => rfl, fun _ => rfl, rfl, rfl, rfl, rfl⟩
  rw [show C.base + Int64.ofNat 0 = C.base from Int64.add_zero _] at h
  refine eventually_weaken _ _ _ _ (fun t ht => ?_) h
  have hs : ∀ r ∈ Asm.saved, UInt64.ofBitVec (t.data.regs.get64 r) = .ofBitVec (C.s0.regs.get64 r) :=
    fun r hr => congrArg _ (ht.saved r hr)
  exact ⟨ht.pc, ht.rax, ht.mem, congrArg UInt64.ofBitVec ht.rsp, hs .rbx (by simp [Asm.saved]),
    hs .rbp (by simp [Asm.saved]), hs .r12 (by simp [Asm.saved]), hs .r13 (by simp [Asm.saved]),
    hs .r14 (by simp [Asm.saved]), hs .r15 (by simp [Asm.saved]), ht.df⟩

/-! ### A state to start from -/

/-- A memory that holds `f 0`, ..., `f (n - 1)` at the addresses from 0 on, and nothing else. -/
theorem memory_exists (f : Nat → UInt8) : ∀ n, n ≤ 2 ^ 64 → ∃ m : DataMem,
    ∀ a : BitVec 64, m[a]? = if a.toNat < n then some (f a.toNat) else none
  | 0, _ => ⟨∅, fun a => by simp⟩
  | n + 1, h => by
    obtain ⟨m, hm⟩ := memory_exists f n (by omega)
    refine ⟨m.insert (.ofNat 64 n) (f n), fun a => ?_⟩
    have hn : (BitVec.ofNat 64 n).toNat = n := toNat_ofNat_lt (by omega)
    rw [Std.ExtHashMap.getElem?_insert, hm]
    by_cases h1 : BitVec.ofNat 64 n = a
    · subst h1; simp [hn]
    · have h2 : a.toNat ≠ n := fun h2 => h1 (eq_ofNat h2).symm
      simp only [beq_iff_eq, h1, ite_false]
      by_cases h3 : a.toNat < n
      · simp [h3, show a.toNat < n + 1 by omega]
      · simp [h3, show ¬ a.toNat < n + 1 by omega]

/-- For every list that fits into the memory together with a return address there is a state
as at a call. Its memory holds the list and the return address and nothing else. -/
theorem start_exists (bytes xs : List UInt8) (rdx : UInt64) (hb : bytes.length < 2 ^ 64)
    (h : xs.length + 8 ≤ 2 ^ 64) :
    ∃ (code : Int64 → UInt8) (base : Int64) (s : MachineData) (ra : UInt64),
      (∀ i (h : i < bytes.length), code (base + .ofNat i) = bytes[i]) ∧
      (∀ i (h : i < xs.length), s.dmem[s.regs.rdi.toBitVec + .ofNat 64 i]? = some xs[i]) ∧
      s.regs.rsi.toNat = xs.length ∧
      s.regs.rdx = rdx ∧
      Mem.loadInt s.dmem s.regs.rsp 8 = some (ra.toNat : Int) ∧
      (∀ a : BitVec 64, s.dmem[a]? ≠ none →
        (a - s.regs.rdi.toBitVec).toNat < xs.length ∨ (a - s.regs.rsp.toBitVec).toNat < 8) := by
  obtain ⟨m, hm⟩ := memory_exists (fun i => xs.getD i 0) (xs.length + 8) h
  let s : MachineData :=
    { regs := { rdi := 0, rsi := .ofNat xs.length, rdx, rsp := .ofNat xs.length }, dmem := m }
  have hn : (BitVec.ofNat 64 xs.length).toNat = xs.length := toNat_ofNat_lt (by omega)
  refine ⟨fun a => bytes.getD a.toBitVec.toNat 0, 0, s, 0, ?_, ?_, hn, rfl, ?_, ?_⟩
  · intro i hi
    have e : ((0 : Int64) + .ofNat i).toBitVec.toNat = i := by
      rw [Int64.zero_add]
      show (BitVec.ofNat 64 i).toNat = i
      exact toNat_ofNat_lt (by omega)
    show bytes.getD ((0 : Int64) + .ofNat i).toBitVec.toNat 0 = _
    rw [e, List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hi, Option.getD_some]
  · intro i hi
    show m[0#64 + .ofNat 64 i]? = _
    rw [BitVec.zero_add, hm, toNat_ofNat_lt (by omega)]
    simp [show i < xs.length + 8 by omega, hi]
  · show Mem.loadInt m (.ofNat 64 xs.length) 8 = _
    unfold Mem.loadInt Mem.loadBytes
    rw [mapM_some _ (fun _ => (0 : UInt8)) _ fun i hi => ?_]
    · rfl
    · have hi' : i < 8 := List.mem_range.mp hi
      rw [Std.ExtHashMap.get?_eq_getElem?, ← BitVec.ofNat_add, hm, toNat_ofNat_lt (by omega)]
      simp [show xs.length + i < xs.length + 8 by omega]
  · intro a ha
    show (a - 0#64).toNat < _ ∨ (a - BitVec.ofNat 64 xs.length).toNat < 8
    have ha' : a.toNat < xs.length + 8 := by
      by_cases h' : a.toNat < xs.length + 8
      · exact h'
      · exact absurd ((hm a).trans (by simp [h'])) ha
    rw [BitVec.sub_zero, BitVec.toNat_sub, hn]
    omega

end Asm
