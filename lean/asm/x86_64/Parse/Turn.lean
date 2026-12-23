import Parse.Exec

/-!
A turn of the first loop: 32 bytes of the text go into the six sums, if the sums can hold
what these bytes are worth. If not, the turn has changed nothing that matters.
-/

namespace Parse

open Kraken.X64 Asm
open Ruchy (parse ahead part value)

variable {C : Ctx} {v : V} {o : Nat}

/-- What the first part of a turn leaves alone: all but `rcx` and `ymm8` to `ymm15`. -/
structure Same (u v : V) : Prop where
  g : ∃ x, u.g = upd v.g .rcx x
  q : ∀ r ∈ [RegMm.mm0, .mm1, .mm2, .mm3, .mm4, .mm5, .mm6, .mm7], u.q r = v.q r

theorem Same.six {u v : V} (h : Same u v) : six u.q = six v.q := by
  simp only [Parse.six, h.q _ (show RegMm.mm0 ∈ _ by simp), h.q _ (show RegMm.mm1 ∈ _ by simp),
    h.q _ (show RegMm.mm2 ∈ _ by simp), h.q _ (show RegMm.mm3 ∈ _ by simp),
    h.q _ (show RegMm.mm4 ∈ _ by simp), h.q _ (show RegMm.mm5 ∈ _ by simp)]

theorem Same.turn {u v : V} (s : Same u v) (h : Turn C v o) : Turn C u o := by
  obtain ⟨x, hx⟩ := s.g
  have ne : ∀ r, r ≠ Reg64.rcx → u.g r = v.g r := fun r hr => by rw [hx]; simp only [upd, hr, ite_false]
  exact
    { le := h.le
      rdi := (ne _ (by decide)).trans h.rdi
      rsi := (ne _ (by decide)).trans h.rsi
      keep := by rw [hx]; keep h.keep
      mm6 := fun i hi => by rw [s.q _ (by simp)]; exact h.mm6 i hi
      mm7 := (s.q _ (by simp)).trans h.mm7
      sum := by rw [ne _ (by decide), s.six]; exact h.sum }

/-- No bit from 32 on: a number below 2^32. -/
theorem toNat_lt_32 {x : BitVec 64} (h : ∀ i, 32 ≤ i → x.getLsbD i = false) : x.toNat < 2 ^ 32 :=
  Nat.lt_pow_two_of_testBit _ h

/-- A digit that is left after seven steps shows in the mask, unless it is 0. -/
theorem adds_six {ys : List (BitVec 8)} {i : Nat} (hy : (at_ ys i).msb = false)
    (h : (gt8 (.ofNat 8 (adds ys 6 i)) 0#8).msb = false) : adds ys 6 i = 0 := by
  have h1 : ∀ y : BitVec 8, y.msb = false → y.toNat < 128 := by decide
  have h2 : ∀ a, a < 128 → (gt8 (.ofNat 8 a) 0#8).msb = false → a = 0 := by decide
  have := h1 _ hy
  have := adds_le ys 6 i
  exact h2 _ (by unfold value at this; omega) h

/-- The first part of a turn: the values of the digits, seven times. -/
theorem look (h : Inv C v o) (hl : o + 38 ≤ C.xs.length)
    (no : ∀ u, Same u v → C.E 0xe0 u)
    (yes : ∀ u, Same u v → part 6 32 (C.rest o) = 0 →
      (∀ i, i < 32 → (u.q .mm8).lane 8 i = .ofNat 8 (adds (C.rest o) 0 i)) →
      (∀ i, i < 32 → (u.q .mm9).lane 8 i = .ofNat 8 (adds (C.rest o) 1 i)) →
      (∀ i, i < 32 → (u.q .mm10).lane 8 i = .ofNat 8 (adds (C.rest o) 2 i)) →
      (∀ i, i < 32 → (u.q .mm11).lane 8 i = .ofNat 8 (adds (C.rest o) 3 i)) →
      (∀ i, i < 32 → (u.q .mm12).lane 8 i = .ofNat 8 (adds (C.rest o) 4 i)) →
      (∀ i, i < 32 → (u.q .mm13).lane 8 i = .ofNat 8 (adds (C.rest o) 5 i)) →
      C.E 0x9b u) : C.E 0x36 v := by
  refine E_vload (w := .W256) rfl (o + 0) (show _ + 32 ≤ _ by omega) (addr_start h.rdi rfl)
    fun y hy => ?_
  refine E_vpor_mem (w := .W256) rfl (o + 6) (show _ + 32 ≤ _ by omega) (addr_start h.rdi rfl)
    fun j hj => ?_
  refine E_vpcmpgtb (w := .W256) rfl fun c hc => ?_
  refine E_vpsubb (w := .W256) rfl fun d hd => ?_
  refine E_vpandn (w := .W256) rfl fun x0 h0 => ?_
  refine E_ifDigit rfl rfl 1 rfl (by decide) h.rdi (by omega) h.mm6 fun x1 h1 => ?_
  refine E_ifDigit rfl rfl 2 rfl (by decide) h.rdi (by omega) h.mm6 fun x2 h2 => ?_
  refine E_ifDigit rfl rfl 3 rfl (by decide) h.rdi (by omega) h.mm6 fun x3 h3 => ?_
  refine E_ifDigit rfl rfl 4 rfl (by decide) h.rdi (by omega) h.mm6 fun x4 h4 => ?_
  refine E_ifDigit rfl rfl 5 rfl (by decide) h.rdi (by omega) h.mm6 fun x5 h5 => ?_
  refine E_ifDigit rfl rfl 6 rfl (by decide) h.rdi (by omega) h.mm6 fun x6 h6 => ?_
  refine E_vpcmpgtb (w := .W256) rfl fun g hg => ?_
  refine E_vpor (w := .W256) rfl fun t ht => ?_
  refine E_vpmovmskb (w := .W256) rfl (by decide) fun m hm => ?_
  have hm : ∀ i, m.getLsbD i = (decide (i < 32) && (t.lane 8 i).msb) := hm
  refine E_test32 rfl (toNat_lt_32 fun i hi => ?_) ?_
  · exact (hm i).trans (by rw [decide_eq_false (show ¬ i < 32 by omega), Bool.false_and])
  -- The bytes, in terms of the text.
  have y' : ∀ i, i < 32 → y.lane 8 i = at_ (C.rest o) i := fun i hi =>
    (hy i hi).trans (byte_rest C o i)
  have j' : ∀ i, i < 32 → j.lane 8 i = at_ (C.rest o) i ||| at_ (C.rest o) (6 + i) := fun i hi =>
    (hj i hi).trans (by rw [← y' i hi, ← byte_rest, ← Nat.add_assoc]; rfl)
  have x0' : ∀ i, i < 32 → x0.lane 8 i = ifDigit (at_ (C.rest o) i) (at_ (C.rest o) i - 48#8) := by
    intro i hi
    refine (h0 i hi).trans ?_
    show ~~~c.lane 8 i &&& d.lane 8 i = _
    rw [show c.lane 8 i = gt8 ((v.q .mm6).lane 8 i) (y.lane 8 i) from hc i hi,
      show d.lane 8 i = y.lane 8 i - (v.q .mm6).lane 8 i from hd i hi, h.mm6 i hi, y' i hi, ifDigit]
  have t' : ∀ i, i < 32 → t.lane 8 i =
      gt8 (x6.lane 8 i) 0#8 ||| (at_ (C.rest o) i ||| at_ (C.rest o) (6 + i)) := by
    intro i hi
    refine (ht i hi).trans ?_
    show g.lane 8 i ||| j.lane 8 i = _
    rw [show g.lane 8 i = gt8 (x6.lane 8 i) ((v.q .mm7).lane 8 i) from hg i hi, h.mm7, lane_zero,
      j' i hi]
  refine E_jne 0xe0 rfl (by decide) (fun _ => ?_) (fun hz => ?_)
  · exact no _ ⟨⟨m, rfl⟩, by simp [upd]⟩
  have hz' : m.toNat = 0 := of_decide_eq_true hz
  -- The mask is 0: no byte from 128 up, and no digit but 0 with six more behind it.
  have t0 : ∀ i, i < 32 → (gt8 (x6.lane 8 i) 0#8).msb = false ∧ (at_ (C.rest o) i).msb = false ∧
      (at_ (C.rest o) (6 + i)).msb = false := by
    intro i hi
    have := (hm i).symm.trans (by
      rw [BitVec.eq_of_toNat_eq (x := m) (y := 0#64) hz', BitVec.getLsbD_zero])
    rw [decide_eq_true hi, Bool.true_and, t' i hi] at this
    simpa only [BitVec.msb_or, Bool.or_eq_false_iff] using this
  have b : ∀ i, i < 38 → (at_ (C.rest o) i).msb = false := fun i hi => by
    by_cases hi' : i < 32
    · exact (t0 i hi').2.1
    · have := (t0 (i - 6) (by omega)).2.2
      rwa [show 6 + (i - 6) = i by omega] at this
  have a0 : ∀ i, i < 32 → x0.lane 8 i = .ofNat 8 (adds (C.rest o) 0 i) := fun i hi =>
    (x0' i hi).trans (adds_zero (b i (by omega)))
  have a1 : ∀ i, i < 32 → x1.lane 8 i = .ofNat 8 (adds (C.rest o) 1 i) := fun i hi =>
    (h1 i hi).trans ((congrArg _ (a0 i hi)).trans (adds_succ (b (0 + 1 + i) (by omega))))
  have a2 : ∀ i, i < 32 → x2.lane 8 i = .ofNat 8 (adds (C.rest o) 2 i) := fun i hi =>
    (h2 i hi).trans ((congrArg _ (a1 i hi)).trans (adds_succ (b (1 + 1 + i) (by omega))))
  have a3 : ∀ i, i < 32 → x3.lane 8 i = .ofNat 8 (adds (C.rest o) 3 i) := fun i hi =>
    (h3 i hi).trans ((congrArg _ (a2 i hi)).trans (adds_succ (b (2 + 1 + i) (by omega))))
  have a4 : ∀ i, i < 32 → x4.lane 8 i = .ofNat 8 (adds (C.rest o) 4 i) := fun i hi =>
    (h4 i hi).trans ((congrArg _ (a3 i hi)).trans (adds_succ (b (3 + 1 + i) (by omega))))
  have a5 : ∀ i, i < 32 → x5.lane 8 i = .ofNat 8 (adds (C.rest o) 5 i) := fun i hi =>
    (h5 i hi).trans ((congrArg _ (a4 i hi)).trans (adds_succ (b (4 + 1 + i) (by omega))))
  have a6 : ∀ i, i < 32 → x6.lane 8 i = .ofNat 8 (adds (C.rest o) 6 i) := fun i hi =>
    (h6 i hi).trans ((congrArg _ (a5 i hi)).trans (adds_succ (b (5 + 1 + i) (by omega))))
  refine yes _ ⟨⟨m, rfl⟩, by simp [upd]⟩ ?_ a0 a1 a2 a3 a4 a5
  rw [part_eq, sumN_congr (g := fun _ => 0) fun i hi => ?_, sumN_zero]
  exact adds_six (b i (by omega)) (by rw [← a6 i hi]; exact (t0 i hi).1)

/-- The second part: the values go into the six sums. -/
theorem addUp (h : Turn C v o) (hl : o + 38 ≤ C.xs.length) (h6 : part 6 32 (C.rest o) = 0)
    (b0 : ∀ i, i < 32 → (v.q .mm8).lane 8 i = .ofNat 8 (adds (C.rest o) 0 i))
    (b1 : ∀ i, i < 32 → (v.q .mm9).lane 8 i = .ofNat 8 (adds (C.rest o) 1 i))
    (b2 : ∀ i, i < 32 → (v.q .mm10).lane 8 i = .ofNat 8 (adds (C.rest o) 2 i))
    (b3 : ∀ i, i < 32 → (v.q .mm11).lane 8 i = .ofNat 8 (adds (C.rest o) 3 i))
    (b4 : ∀ i, i < 32 → (v.q .mm12).lane 8 i = .ofNat 8 (adds (C.rest o) 4 i))
    (b5 : ∀ i, i < 32 → (v.q .mm13).lane 8 i = .ofNat 8 (adds (C.rest o) 5 i))
    (next : ∀ u, Turn C u (o + 32) → C.E 0x2c u) : C.E 0x9b v := by
  refine E_addUp rfl rfl (by decide) h.mm7 b0 fun s0 _ h0 => ?_
  refine E_addUp rfl rfl (by decide) h.mm7 b1 fun s1 _ h1 => ?_
  refine E_addUp rfl rfl (by decide) h.mm7 b2 fun s2 _ h2 => ?_
  refine E_addUp rfl rfl (by decide) h.mm7 b3 fun s3 _ h3 => ?_
  refine E_addUp rfl rfl (by decide) h.mm7 b4 fun s4 _ h4 => ?_
  refine E_addUp rfl rfl (by decide) h.mm7 b5 fun s5 _ h5 => ?_
  refine E_add64i rfl fun _ _ => ?_
  refine E_sub64i rfl fun _ _ => ?_
  refine E_jmp 0x2c rfl (by decide) (next _ ?_)
  exact
    { le := by omega
      rdi := by
        show (32 : Int64).toBitVec + v.g .rdi = _
        rw [h.rdi, BitVec.add_comm, BitVec.add_assoc, show (32 : Int64).toBitVec = .ofNat 64 32 from rfl,
          ← BitVec.ofNat_add]
      rsi := by
        show v.g .rsi - (32 : Int64).toBitVec = _
        rw [h.rsi, show C.xs.length - o = C.xs.length - (o + 32) + 32 by omega, BitVec.ofNat_add]
        exact BitVec.add_sub_cancel ..
      keep := by keep h.keep
      mm6 := h.mm6
      mm7 := h.mm7
      sum := by
        refine Eq.trans ?_ h.sum
        rw [BitVec.add_assoc, BitVec.add_assoc,
          show C.rest (o + 32) = (C.rest o).drop 32 from (List.drop_drop ..).symm]
        exact congrArg (v.g .rax + ·) (six_block h6 h0 h1 h2 h3 h4 h5) }

/-- The whole turn, with the comparison in front of it. -/
theorem turn (h : Turn C v o) (next : ∀ u, Turn C u (o + 32) → C.E 0x2c u)
    (no : ∀ u, Turn C u o → C.E 0xe0 u) : C.E 0x2c v := by
  refine E_cmp64i rfl 38 rfl ?_
  refine E_jb 0xe0 rfl (by decide) (fun _ => no _ { h with }) (fun hc => ?_)
  have hr := h.rsi_toNat
  have hc' : ¬ (v.g .rsi).toNat < 38 := of_decide_eq_false hc
  have hl : o + 38 ≤ C.xs.length := by omega
  have h' : ∀ c z, Turn C ⟨v.g, v.q, c, z⟩ o := fun _ _ => { h with }
  refine look (h' _ _).toInv hl (fun u s => no u (s.turn (h' _ _))) fun u s h6 b0 b1 b2 b3 b4 b5 => ?_
  exact addUp (s.turn (h' _ _)) hl h6 b0 b1 b2 b3 b4 b5 next

end Parse
