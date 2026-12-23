import Count.Long

/-!
The theorem about `count`, and a second one that shows that its hypotheses can be met.
-/

namespace Count

open Kraken.X64

/-- From the first instruction on. -/
theorem whole (C : Ctx) {v : V} (h_rdi : v.g .rdi = C.p) (h_rsi : (v.g .rsi).toNat = C.xs.length)
    (h_rdx : (v.g .rdx).setWidth 8 = C.c.toBitVec) (hk : Keep C v.g) : C.E 0 v := by
  have h_rdi' : v.g .rdi = C.p + .ofNat 64 0 := by rw [h_rdi, BitVec.add_zero]
  refine E_vmovd rfl fun x hx => ?_
  have hx' : x.lane 8 0 = C.c.toBitVec := hx.trans h_rdx
  refine E_cmp64i rfl 32 rfl ?_
  refine E_jb 0x12c rfl (by decide) (fun hc => ?_) (fun hc => ?_)
  · have h32 : (v.g .rsi).toNat < 32 := of_decide_eq_true hc
    refine E_vpbroadcastb (w := .W128) rfl fun y hy => ?_
    have e : ∀ c z, Entry C ⟨v.g, upd (upd v.q .mm0 x) .mm0 y, c, z⟩ C.xs.length 16 := fun c z =>
      ⟨rfl, h_rdi', eq_ofNat h_rsi, hk, fun i hi => (hy i hi).trans hx'⟩
    refine E_cmp32i rfl 16 rfl (show (v.g .rsi).toNat < _ by omega) ?_
    refine E_jb 0x157 rfl (by decide) (fun hc => ?_) (fun hc => ?_)
    · have h16 : (v.g .rsi).toNat < 16 := of_decide_eq_true hc
      refine E_cmp32i rfl 8 rfl (show (v.g .rsi).toNat < _ by omega) ?_
      refine E_jb 0x189 rfl (by decide) (fun hc => ?_) (fun hc => ?_)
      · have h8 : (v.g .rsi).toNat < 8 := of_decide_eq_true hc
        refine E_cmp32i rfl 4 rfl (show (v.g .rsi).toNat < _ by omega) ?_
        refine E_jb 0x1be rfl (by decide) (fun hc => ?_) (fun hc => ?_)
        · have h4 : (v.g .rsi).toNat < 4 := of_decide_eq_true hc
          exact path_bytes (e _ _) (by omega) h_rdx
        · have h4 : ¬ (v.g .rsi).toNat < 4 := of_decide_eq_false hc
          exact path4 (e _ _) (by omega) (by omega)
      · have h8 : ¬ (v.g .rsi).toNat < 8 := of_decide_eq_false hc
        exact path8 (e _ _) (by omega) (by omega)
    · have h16 : ¬ (v.g .rsi).toNat < 16 := of_decide_eq_false hc
      exact path16 (e _ _) (by omega) (by omega)
  · have h32 : ¬ (v.g .rsi).toNat < 32 := of_decide_eq_false hc
    refine E_vpbroadcastb (w := .W256) rfl fun y hy => ?_
    have e : ∀ c z, Entry C ⟨v.g, upd (upd v.q .mm0 x) .mm0 y, c, z⟩ C.xs.length 32 := fun c z =>
      ⟨rfl, h_rdi', eq_ofNat h_rsi, hk, fun i hi => (hy i hi).trans hx'⟩
    refine E_cmp64i rfl 64 rfl ?_
    refine E_ja 0x5e rfl (by decide) (fun hc hz => ?_) (fun hc => ?_)
    · have h1 : ¬ (v.g .rsi).toNat < 64 := of_decide_eq_false hc
      have h2 : ¬ (v.g .rsi).toNat = 64 := of_decide_eq_false hz
      exact path_long (e _ _) (by omega)
    · have h1 : (v.g .rsi).toNat < 64 ∨ (v.g .rsi).toNat = 64 :=
        hc.imp of_decide_eq_true of_decide_eq_true
      exact path32 (e _ _) (by omega) (by omega)

/-- `count` returns the number of bytes that are equal to `c`.

`code` is the memory with the code: at `base` it has the 469 bytes of `count.s`. The bytes
to look at are `xs`; there may be none. `s` is any state in which the arguments are where
the calling convention puts them and `rsp` points to the return address `ra`.

`Eventually (step code) P ⟨s, base⟩` says: whatever values the processor leaves in flags
that the manual calls undefined, after finitely many instructions a state is reached for
which `P` holds. A load from an address where the memory `s.dmem` holds nothing makes
`step` false. We ask only for the bytes of `xs` and for the 8 bytes of the return address,
so the code reads nothing else. -/
theorem count_correct (code : Int64 → UInt8) (base : Int64) (s : MachineData)
    (xs : List UInt8) (c : UInt8) (ra : UInt64)
    (h_code : ∀ i (h : i < bytes.length), code (base + .ofNat i) = bytes[i])
    (h_mem : ∀ i (h : i < xs.length), s.dmem[s.regs.rdi.toBitVec + .ofNat 64 i]? = some xs[i])
    (h_rsi : s.regs.rsi.toNat = xs.length)
    (h_rdx : s.regs.rdx.toUInt8 = c)
    (h_ra : Mem.loadInt s.dmem s.regs.rsp 8 = some (ra.toNat : Int)) :
    Eventually (step code)
      (fun t =>
        t.pc = ra.toInt64 ∧
        t.data.regs.rax.toNat = xs.count c ∧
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
  let C : Ctx := ⟨code, base, s, xs, c, ra.toBitVec, h_code, h_len,
    fun i hi => (Std.ExtHashMap.get?_eq_getElem? ..).trans (h_mem i hi), h_ra⟩
  have h_rdx' : s.regs.rdx.toBitVec.setWidth 8 = c.toBitVec := by
    rw [← h_rdx, UInt64.toBitVec_toUInt8]
  have h := whole C (v := ⟨s.regs.get64, s.zmms.get512, s.status.cf, s.status.zf⟩) rfl h_rsi h_rdx'
    ⟨rfl, fun _ _ => rfl⟩ s ⟨fun _ => rfl, fun _ => rfl, rfl, rfl, rfl, rfl⟩
  rw [show C.base + Int64.ofNat 0 = base from Int64.add_zero _] at h
  refine eventually_weaken _ _ _ _ (fun t ht => ?_) h
  have hs : ∀ r ∈ saved, UInt64.ofBitVec (t.data.regs.get64 r) = .ofBitVec (s.regs.get64 r) :=
    fun r hr => congrArg _ (ht.saved r hr)
  exact ⟨ht.pc, ht.rax, ht.mem, congrArg UInt64.ofBitVec ht.rsp, hs .rbx (by simp [saved]),
    hs .rbp (by simp [saved]), hs .r12 (by simp [saved]), hs .r13 (by simp [saved]),
    hs .r14 (by simp [saved]), hs .r15 (by simp [saved]), ht.df⟩

/-! ### The theorem is not empty -/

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

/-- For every list that fits into the memory together with a return address, and for every
byte, there is a state that meets the hypotheses of `count_correct`. Its memory holds the
list and the return address and nothing else. -/
theorem hypotheses_can_be_met (xs : List UInt8) (c : UInt8) (h : xs.length + 8 ≤ 2 ^ 64) :
    ∃ (code : Int64 → UInt8) (base : Int64) (s : MachineData) (ra : UInt64),
      (∀ i (h : i < bytes.length), code (base + .ofNat i) = bytes[i]) ∧
      (∀ i (h : i < xs.length), s.dmem[s.regs.rdi.toBitVec + .ofNat 64 i]? = some xs[i]) ∧
      s.regs.rsi.toNat = xs.length ∧
      s.regs.rdx.toUInt8 = c ∧
      Mem.loadInt s.dmem s.regs.rsp 8 = some (ra.toNat : Int) ∧
      (∀ a : BitVec 64, s.dmem[a]? ≠ none →
        (a - s.regs.rdi.toBitVec).toNat < xs.length ∨ (a - s.regs.rsp.toBitVec).toNat < 8) := by
  obtain ⟨m, hm⟩ := memory_exists (fun i => xs.getD i 0) (xs.length + 8) h
  let s : MachineData :=
    { regs := { rdi := 0, rsi := .ofNat xs.length, rdx := c.toUInt64, rsp := .ofNat xs.length },
      dmem := m }
  have hn : (BitVec.ofNat 64 xs.length).toNat = xs.length := toNat_ofNat_lt (by omega)
  refine ⟨fun a => bytes.getD a.toBitVec.toNat 0, 0, s, 0, ?_, ?_, hn, ?_, ?_, ?_⟩
  · intro i hi
    have : bytes.length = 469 := by decide +kernel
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
  · show c.toUInt64.toUInt8 = c
    simp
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

end Count

#print axioms Count.count_correct
#print axioms Count.hypotheses_can_be_met
