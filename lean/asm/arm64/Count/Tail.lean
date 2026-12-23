import Count.Block

/-!
The rest of fewer than 256 bytes, from `.Lrest` to `.Ldone`.
-/

namespace Count

open BitVec

variable {m : Memory} {len : Nat}

/-! ### The masks -/

theorem mask255 : mask 1#1 0#6 7#6 = 255#64 := by decide +kernel
theorem mask192 : mask 1#1 58#6 1#6 = 192#64 := by decide +kernel
theorem mask63 : mask 1#1 0#6 5#6 = 63#64 := by decide +kernel
theorem mask48 : mask 1#1 60#6 1#6 = 48#64 := by decide +kernel
theorem mask8 : mask 1#1 61#6 0#6 = 8#64 := by decide +kernel
theorem mask7 : mask 1#1 0#6 2#6 = 7#64 := by decide +kernel

theorem and255 (n : Nat) : BitVec.ofNat 64 n &&& mask 1#1 0#6 7#6 = BitVec.ofNat 64 (n % 256) := by
  rw [mask255]
  apply BitVec.eq_of_toNat_eq
  rw [toNat_and, toNat_ofNat, toNat_ofNat]
  show (n % 2 ^ 64) &&& (2 ^ 8 - 1) = _
  rw [Nat.and_two_pow_sub_one_eq_mod, toNat_ofNat]
  omega

theorem and192 : ∀ r, r < 256 →
    BitVec.ofNat 64 r &&& mask 1#1 58#6 1#6 = BitVec.ofNat 64 (64 * (r / 64)) := by
  rw [mask192]; decide +kernel

theorem and63 : ∀ r, r < 256 →
    BitVec.ofNat 64 r &&& mask 1#1 0#6 5#6 = BitVec.ofNat 64 (r % 64) := by
  rw [mask63]; decide +kernel

theorem and48 : ∀ r, r < 64 →
    BitVec.ofNat 64 r &&& mask 1#1 60#6 1#6 = BitVec.ofNat 64 (16 * (r / 16)) := by
  rw [mask48]; decide +kernel

theorem and8 : ∀ r, r < 64 →
    BitVec.ofNat 64 r &&& mask 1#1 61#6 0#6 = BitVec.ofNat 64 (8 * (r / 8 % 2)) := by
  rw [mask8]; decide +kernel

theorem and7 : ∀ r, r < 64 →
    BitVec.ofNat 64 r &&& mask 1#1 0#6 2#6 = BitVec.ofNat 64 (r % 8) := by
  rw [mask7]; decide +kernel

/-- The branch at the end of a loop, or over one. -/
theorem pick {n : Nat} (h : n < 2 ^ 64) (i j : Nat) :
    (if BitVec.ofNat 64 n = 0#64 then i else j) = if n = 0 then i else j := by
  by_cases h0 : n = 0
  · subst h0; rfl
  · rw [ite_f h0, ite_f (fun h1 => h0 ((ofNat_eq_zero h).mp h1))]

/-! ### Single bytes -/

theorem rdm_one (m : Memory) (a : BitVec 64) : rdm m 1 a = m a := by
  have h := elem_get_rdm m 1 a 0 (by omega)
  rw [show a + BitVec.ofNat 64 0 = a from BitVec.add_zero a] at h
  rw [← h]
  apply BitVec.eq_of_getLsbD_eq
  intro k hk
  have : k < 8 := by omega
  simp [elem_get, this]

/-- `x0` after the comparison of the byte `b` with `x2`. -/
def bump (x0 : BitVec 64) (b : BitVec 8) (x2 : BitVec 64) : BitVec 64 :=
  if (if setWidth 32 (setWidth 64 b) = setWidth 32 x2 then 1#1 else 0#1) = 0#1 then x0
  else x0 + 1#64

theorem cnt_one (c : BitVec 8) (f : Nat → BitVec 8) :
    cnt c f 1 = if f 0 = c then 1 else 0 := by simp [cnt, sumN]

theorem byte_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 5 ⟨g, q, c, z, 128⟩ = some v' ∧
      v'.pc = (if g 1 - 1#64 = 0#64 then 133 else 128) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8] =
        [bump (g 0) (rdm m 1 (g 8)) (g 2), g 1 - 1#64, g 2, g 8 + 1#64] := by
  refine ⟨_, rfl, ?_, ?_⟩ <;> krfl

theorem bump_eq (x0 : BitVec 64) (b c : BitVec 8) :
    bump x0 b (setWidth 64 c) = x0 + BitVec.ofNat 64 (if b = c then 1 else 0) := by
  have h : setWidth 32 (setWidth 64 b) = setWidth 32 (setWidth 64 c) ↔ b = c := by
    constructor
    · intro h
      apply BitVec.eq_of_toNat_eq
      have h1 := congrArg BitVec.toNat h
      have := b.isLt; have := c.isLt
      simp only [toNat_setWidth] at h1
      omega
    · intro h; rw [h]
  unfold bump
  by_cases h1 : b = c
  · rw [ite_t (h.mpr h1), ite_f (by decide), ite_t h1]
  · rw [ite_f (fun h2 => h1 (h.mp h2)), ite_t rfl, ite_f h1]
    exact (BitVec.add_zero x0).symm

theorem bytes {a : BitVec 64} {c : BitVec 8} (n : Nat) : ∀ {v : V} {p : Nat}, v.pc = 128 →
    v.g 8 = a + BitVec.ofNat 64 p → v.g 1 = BitVec.ofNat 64 (n + 1) → n + 1 < 2 ^ 64 →
    v.g 2 = setWidth 64 c → p + (n + 1) ≤ len →
    ∃ v', Reach m a len v v' ∧ v'.pc = 133 ∧
      v'.g 0 = v.g 0 + BitVec.ofNat 64 (cnt c (fun j => byte m a (p + j)) (n + 1)) := by
  induction n with
  | zero =>
    intro v p hpc h8 h1 _ h2 hl
    obtain ⟨g, q, cf, zf, pc⟩ := v
    subst hpc
    obtain ⟨v1, r1, p1, e1⟩ := byte_pc (m := m) g q cf zf
    simp only [List.cons.injEq, and_true] at e1 h8 h1 h2
    obtain ⟨g0, g1, g2, g8⟩ := e1
    refine ⟨v1, .of_one (k := 1) r1 (by krfl) h8 hl, ?_, ?_⟩
    · rw [p1, h1]; rfl
    · rw [g0, h2, rdm_one, bump_eq, h8]
      rw [Nat.zero_add, cnt_one]; rfl
  | succ n ih =>
    intro v p hpc h8 h1 hn h2 hl
    obtain ⟨g, q, cf, zf, pc⟩ := v
    subst hpc
    obtain ⟨v1, r1, p1, e1⟩ := byte_pc (m := m) g q cf zf
    simp only [List.cons.injEq, and_true] at e1 h8 h1 h2
    obtain ⟨g0, g1, g2, g8⟩ := e1
    rw [h1, ofNat_sub_ofNat] at p1 g1
    rw [pick (by omega), ite_f (by omega)] at p1
    obtain ⟨v2, r2, p2, e2⟩ := ih p1 (p := p + 1) (by rw [g8, h8]; exact add_ofNat _ _ _) g1
      (by omega) (g2.trans h2) (by omega)
    have key : cnt c (fun j => byte m a (p + j)) (n + 1 + 1) =
        (if byte m a p = c then 1 else 0) + cnt c (fun j => byte m a (p + 1 + j)) (n + 1) := by
      rw [Nat.add_comm (n + 1) 1, cnt_add _ _ 1 (n + 1), cnt_one]
      simp only [Nat.add_assoc, Nat.add_zero]
    refine ⟨v2, .trans (.of_one (k := 1) r1 (by krfl) h8 (by omega)) r2, p2, ?_⟩
    rw [e2, g0, h2, rdm_one, bump_eq, h8, key, BitVec.add_assoc, ← BitVec.ofNat_add]
    rfl

/-! ### The sum of the counter `v1` -/

theorem sum_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 5 ⟨g, q, c, z, 122⟩ = some v' ∧
      v'.pc = (if g 1 &&& mask 1#1 0#6 2#6 = 0#64 then 133 else 127) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8] =
        [g 0 + setWidth 64 (addl (q 1)), g 1 &&& mask 1#1 0#6 2#6, g 2, g 8] := by
  refine ⟨_, rfl, ?_, ?_⟩ <;> krfl

theorem low_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 1 ⟨g, q, c, z, 127⟩ = some v' ∧ v'.pc = 128 ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8] = [g 0, g 1, g 2 &&& mask 1#1 0#6 7#6, g 8] := by
  refine ⟨_, rfl, ?_, ?_⟩ <;> krfl

theorem low_byte (x : BitVec 64) : x &&& mask 1#1 0#6 7#6 = setWidth 64 (setWidth 8 x) := by
  have h := and255 x.toNat
  rw [BitVec.ofNat_toNat, BitVec.setWidth_eq] at h
  rw [h]
  apply BitVec.eq_of_toNat_eq
  simp only [toNat_setWidth, toNat_ofNat, Nat.reducePow]

/-- From `.Lsum` on: `x1 % 8` bytes are left. -/
theorem lsum {a : BitVec 64} {c : BitVec 8} {v : V} {p r : Nat} (hpc : v.pc = 122)
    (h8 : v.g 8 = a + BitVec.ofNat 64 p) (h1 : v.g 1 = BitVec.ofNat 64 r) (hr : r < 64)
    (h2 : setWidth 8 (v.g 2) = c) (hl : p + r % 8 ≤ len) :
    ∃ v', Reach m a len v v' ∧ v'.pc = 133 ∧
      v'.g 0 = v.g 0 +
        BitVec.ofNat 64 (tot (v.q 1) + cnt c (fun j => byte m a (p + j)) (r % 8)) := by
  obtain ⟨g, q, cf, zf, pc⟩ := v
  subst hpc
  obtain ⟨v1, r1, p1, e1⟩ := sum_pc (m := m) g q cf zf
  simp only [List.cons.injEq, and_true] at e1 h8 h1 h2
  obtain ⟨g0, g1, g2, g8⟩ := e1
  rw [h1, and7 r hr] at p1 g1
  rw [pick (by omega)] at p1
  rw [setWidth_addl] at g0
  by_cases h0 : r % 8 = 0
  · rw [ite_t h0] at p1
    refine ⟨v1, .of_none r1 (by krfl), p1, ?_⟩
    rw [g0, h0]; rfl
  · rw [ite_f h0] at p1
    obtain ⟨G, Q, cf2, zf2, pc2⟩ := v1
    simp only at p1 g0 g1 g2 g8
    subst p1
    obtain ⟨v2, r2, p2, e2⟩ := low_pc (m := m) G Q cf2 zf2
    simp only [List.cons.injEq, and_true] at e2
    obtain ⟨G0, G1, G2, G8⟩ := e2
    obtain ⟨v3, r3, p3, e3⟩ := bytes (m := m) (len := len) (a := a) (c := c) (r % 8 - 1) p2
      (G8.trans (g8.trans h8))
      (by rw [G1, g1, show r % 8 - 1 + 1 = r % 8 by omega]) (by omega)
      (by rw [G2, g2, low_byte, h2]) (by omega)
    refine ⟨v3, (Reach.trans (.of_none r1 (by krfl)) (.of_none r2 (by krfl))).trans r3, p3, ?_⟩
    rw [e3, G0, g0, show r % 8 - 1 + 1 = r % 8 by omega, BitVec.add_assoc, ← BitVec.ofNat_add]

end Count
