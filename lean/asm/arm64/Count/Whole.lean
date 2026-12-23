import Count.Rest

/-!
The steps of 64 bytes, the start of the function, and the whole run of the small
machine up to the return.
-/

namespace Count

open BitVec

variable {m : Memory} {len : Nat}

/-! ### Steps of 64 bytes -/

theorem do64_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 13 ⟨g, q, c, z, 95⟩ = some v' ∧
      v'.pc = (if g 9 - 64#64 = 0#64 then 108 else 95) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8, v'.g 9] = [g 0, g 1, g 2, g 8 + 64#64, g 9 - 64#64] ∧
      [v'.q 0, v'.q 1] = [q 0, sub16 (q 1)
        (add16 (add16 (cmp16 (piece m (g 8) 0) (q 0)) (cmp16 (piece m (g 8) 1) (q 0)))
          (add16 (cmp16 (piece m (g 8) 2) (q 0)) (cmp16 (piece m (g 8) 3) (q 0))))] := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

theorem cnt_four (m : Memory) (a : BitVec 64) (c : BitVec 8) (p : Nat) :
    cnt c (lane (piece m (a + BitVec.ofNat 64 p) 0)) 16 +
      cnt c (lane (piece m (a + BitVec.ofNat 64 p) 1)) 16 +
      cnt c (lane (piece m (a + BitVec.ofNat 64 p) 2)) 16 +
      cnt c (lane (piece m (a + BitVec.ofNat 64 p) 3)) 16 =
    cnt c (fun j => byte m a (p + j)) 64 := by
  have h := cnt_pieces m a c p 4
  simp only [sumN, Nat.zero_add] at h
  exact h

/-- One step of 64 bytes. -/
theorem sixtyfour {a : BitVec 64} {c : BitVec 8} {v : V} {p t n : Nat} (hpc : v.pc = 95)
    (h8 : v.g 8 = a + BitVec.ofNat 64 p) (h9 : v.g 9 = BitVec.ofNat 64 (64 * (n + 1)))
    (hn : n < 4) (hc : Dup (v.q 0) c) (ht : Le (v.q 1) t) (h251 : t ≤ 251)
    (hl : p + 64 ≤ len) :
    ∃ v', Reach m a len v v' ∧ v'.pc = (if n = 0 then 108 else 95) ∧ KeptR v v' ∧
      v'.g 8 = a + BitVec.ofNat 64 (p + 64) ∧ v'.g 9 = BitVec.ofNat 64 (64 * n) ∧
      Le (v'.q 1) (t + 4) ∧
      tot (v'.q 1) = tot (v.q 1) + cnt c (fun j => byte m a (p + j)) 64 := by
  obtain ⟨g, q, cf, zf, pc⟩ := v
  subst hpc
  obtain ⟨v1, r1, p1, e1, f1⟩ := do64_pc (m := m) g q cf zf
  simp only [List.cons.injEq, and_true] at e1 f1 h8 h9 hc ht
  obtain ⟨g0, g1, g2, g8, g9⟩ := e1
  obtain ⟨q0, q1⟩ := f1
  have h := count64 (x0 := piece m (g 8) 0) (x1 := piece m (g 8) 1) (x2 := piece m (g 8) 2)
    (x3 := piece m (g 8) 3) ht h251 hc
  rw [h9, Nat.mul_succ, ofNat_sub_ofNat] at p1 g9
  rw [pick (by omega)] at p1
  refine ⟨v1, .of_pairs (j := 2) r1 (by krfl) h8 hl, ?_, ⟨g0, g1, g2, q0⟩, ?_, g9, ?_, ?_⟩
  · rw [p1]
    by_cases h0 : n = 0
    · rw [ite_t h0, ite_t (by omega)]
    · rw [ite_f h0, ite_f (by omega)]
  · rw [g8, h8]; exact add_ofNat _ _ _
  · rw [q1]; exact h.2
  · rw [q1, h.1, h8, cnt_four]

theorem sixtyfours {a : BitVec 64} {c : BitVec 8} (n : Nat) : ∀ {v : V} {p t : Nat}, v.pc = 95 →
    v.g 8 = a + BitVec.ofNat 64 p → v.g 9 = BitVec.ofNat 64 (64 * (n + 1)) → n < 4 →
    Dup (v.q 0) c → Le (v.q 1) t → t + 4 * n ≤ 251 →
    p + 64 * (n + 1) ≤ len →
    ∃ v', Reach m a len v v' ∧ v'.pc = 108 ∧ KeptR v v' ∧
      v'.g 8 = a + BitVec.ofNat 64 (p + 64 * (n + 1)) ∧ Le (v'.q 1) (t + 4 * (n + 1)) ∧
      tot (v'.q 1) = tot (v.q 1) + cnt c (fun j => byte m a (p + j)) (64 * (n + 1)) := by
  induction n with
  | zero =>
    intro v p t hpc h8 h9 hn hc ht h251 hl
    obtain ⟨v1, r1, p1, k1, y8, _, y1, yt⟩ := sixtyfour (m := m) (len := len) hpc h8 h9 hn
      hc ht (by omega) (by omega)
    exact ⟨v1, r1, p1, k1, y8, y1, yt⟩
  | succ n ih =>
    intro v p t hpc h8 h9 hn hc ht h251 hl
    obtain ⟨v1, r1, p1, k1, x8, x9, x1, xt⟩ := sixtyfour (m := m) (len := len) hpc h8 h9 hn
      hc ht (by omega) (by omega)
    rw [ite_f (by omega)] at p1
    obtain ⟨v2, r2, p2, k2, y8, y1, yt⟩ := ih p1 x8 x9 (by omega) (by rw [k1.q0]; exact hc) x1
      (by omega) (by omega)
    refine ⟨v2, r1.trans r2, p2, k1.trans k2, ?_, y1.mono (by omega), ?_⟩
    · rw [y8, show p + 64 + 64 * (n + 1) = p + 64 * (n + 1 + 1) by omega]
    · rw [yt, xt, show 64 * (n + 1 + 1) = 64 + 64 * (n + 1) by omega, cnt_split, Nat.add_assoc]

/-! ### From `.Lrest` on -/

theorem low8_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 2 ⟨g, q, c, z, 90⟩ = some v' ∧
      v'.pc = (if g 1 &&& mask 1#1 0#6 7#6 = 0#64 then 133 else 92) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8] = [g 0, g 1 &&& mask 1#1 0#6 7#6, g 2, g 8] ∧
      v'.q 0 = q 0 := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

theorem has64_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 3 ⟨g, q, c, z, 92⟩ = some v' ∧
      v'.pc = (if g 1 &&& mask 1#1 58#6 1#6 = 0#64 then 108 else 95) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8, v'.g 9] =
        [g 0, g 1, g 2, g 8, g 1 &&& mask 1#1 58#6 1#6] ∧
      [v'.q 0, v'.q 1] = [q 0, 0#128] := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

/-- From `.Lrest` on: `x1 % 256` bytes are left. -/
theorem rest {a : BitVec 64} {c : BitVec 8} {v : V} {p len : Nat} (hpc : v.pc = 90)
    (h8 : v.g 8 = a + BitVec.ofNat 64 p) (h1 : v.g 1 = BitVec.ofNat 64 len)
    (h2 : setWidth 8 (v.g 2) = c) (hc : Dup (v.q 0) c) (hl : p + len % 256 ≤ len) :
    ∃ v', Reach m a len v v' ∧ v'.pc = 133 ∧
      v'.g 0 = v.g 0 + BitVec.ofNat 64 (cnt c (fun j => byte m a (p + j)) (len % 256)) := by
  obtain ⟨g, q, cf, zf, pc⟩ := v
  subst hpc
  obtain ⟨v1, r1, p1, e1, q0⟩ := low8_pc (m := m) g q cf zf
  simp only [List.cons.injEq, and_true] at e1 h8 h1 h2 hc
  obtain ⟨g0, g1, g2, g8⟩ := e1
  rw [h1, and255] at p1 g1
  rw [pick (by omega)] at p1
  by_cases h0 : len % 256 = 0
  · rw [ite_t h0] at p1
    refine ⟨v1, .of_none r1 (by krfl), p1, ?_⟩
    rw [g0, h0]
    exact (BitVec.add_zero _).symm
  · rw [ite_f h0] at p1
    obtain ⟨G, Q, cf2, zf2, pc2⟩ := v1
    simp only at p1 g0 g1 g2 g8 q0
    subst p1
    obtain ⟨v2, r2, p2, e2, f2⟩ := has64_pc (m := m) G Q cf2 zf2
    simp only [List.cons.injEq, and_true] at e2 f2
    obtain ⟨G0, G1, G2, G8, G9⟩ := e2
    obtain ⟨Q0, Q1⟩ := f2
    rw [g1, and192 (len % 256) (by omega)] at p2 G9
    rw [pick (by omega)] at p2
    by_cases h64 : len % 256 / 64 = 0
    · rw [ite_t (by omega)] at p2
      obtain ⟨v3, r3, p3, e3⟩ := under64 (m := m) (len := len) (c := c) p2 (G8.trans (g8.trans h8))
        (G1.trans g1) (by omega) (by rw [G2, g2]; exact h2) (by rw [Q0, q0]; exact hc)
        (by rw [Q1]; exact le_zero 12) (by omega)
      refine ⟨v3, (Reach.trans (.of_none r1 (by krfl)) (.of_none r2 (by krfl))).trans r3, p3, ?_⟩
      rw [e3, G0, g0, Q1, tot_zero, Nat.zero_add, show len % 256 % 64 = len % 256 by omega]
    · rw [ite_f (by omega)] at p2
      obtain ⟨v3, r3, p3, k3, y8, y1, yt⟩ := sixtyfours (m := m) (len := len) (a := a) (c := c)
        (p := p) (t := 0) (len % 256 / 64 - 1) p2 (G8.trans (g8.trans h8))
        (by rw [G9, show len % 256 / 64 - 1 + 1 = len % 256 / 64 by omega]) (by omega)
        (by rw [Q0, q0]; exact hc) (by rw [Q1]; exact le_zero 0) (by omega) (by omega)
      rw [show len % 256 / 64 - 1 + 1 = len % 256 / 64 by omega] at y8 y1 yt
      obtain ⟨v4, r4, p4, e4⟩ := under64 (m := m) (len := len) (c := c) p3 y8
        (k3.g1.trans (G1.trans g1)) (by omega) (by rw [k3.g2, G2, g2]; exact h2)
        (by rw [k3.q0, Q0, q0]; exact hc) (y1.mono (by omega)) (by omega)
      refine ⟨v4, ((Reach.trans (.of_none r1 (by krfl)) (.of_none r2 (by krfl))).trans r3).trans r4,
        p4, ?_⟩
      have hs : cnt c (fun j => byte m a (p + j)) (len % 256) =
          cnt c (fun j => byte m a (p + j)) (64 * (len % 256 / 64)) +
            cnt c (fun j => byte m a (p + 64 * (len % 256 / 64) + j)) (len % 256 % 64) := by
        rw [← cnt_split, show 64 * (len % 256 / 64) + len % 256 % 64 = len % 256 by omega]
      rw [e4, k3.g0, G0, g0, yt, Q1, tot_zero, Nat.zero_add, hs]

/-! ### The whole function -/

theorem maskHigh : mask 1#1 56#6 55#6 = 0xffffffffffffff00#64 := by decide +kernel

theorem bitsHigh : ∀ i, i < 64 → (0xffffffffffffff00#64).getLsbD i = decide (8 ≤ i) := by
  decide +kernel

theorem andHigh (n : Nat) :
    BitVec.ofNat 64 n &&& mask 1#1 56#6 55#6 = BitVec.ofNat 64 (256 * (n / 256)) := by
  have h : 256 * (n / 256) = (n >>> 8) <<< 8 := by
    rw [Nat.shiftLeft_eq, Nat.shiftRight_eq_div_pow]; omega
  rw [maskHigh, h]
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  rw [getLsbD_and, bitsHigh i hi, getLsbD_ofNat, getLsbD_ofNat, Nat.testBit_shiftLeft,
    Nat.testBit_shiftRight]
  by_cases h8 : 8 ≤ i
  · simp [h8, hi, show 8 + (i - 8) = i by omega]
  · simp [h8]

theorem start_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 5 ⟨g, q, c, z, 0⟩ = some v' ∧
      v'.pc = (if g 1 &&& mask 1#1 56#6 55#6 = 0#64 then 90 else 5) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8, v'.g 9] =
        [0#64, g 1, g 2, g 0 + 0#64, g 1 &&& mask 1#1 56#6 55#6] ∧
      v'.q 0 = dup16 (setWidth 8 (g 2)) := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

theorem most_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 1 ⟨g, q, c, z, 5⟩ = some v' ∧ v'.pc = 6 ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8, v'.g 9, v'.g 11] = [g 0, g 1, g 2, g 8, g 9, 16128#64] ∧
      v'.q 0 = q 0 := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

/-- The small machine gets from the first instruction to `ret`, with the count in `x0`. -/
theorem whole {v : V} {len : Nat} (hpc : v.pc = 0) (h1 : v.g 1 = BitVec.ofNat 64 len)
    (hlen : len < 2 ^ 64) :
    ∃ v', Reach m (v.g 0) len v v' ∧ v'.pc = 133 ∧
      v'.g 0 = BitVec.ofNat 64 (cnt (setWidth 8 (v.g 2)) (byte m (v.g 0)) len) := by
  obtain ⟨g, q, cf, zf, pc⟩ := v
  subst hpc
  obtain ⟨v1, r1, p1, e1, q0⟩ := start_pc (m := m) g q cf zf
  simp only [List.cons.injEq, and_true] at e1 h1
  obtain ⟨g0, g1, g2, g8, g9⟩ := e1
  have hc : Dup (v1.q 0) (setWidth 8 (g 2)) := by rw [q0]; exact dup_dup16 _
  rw [h1, andHigh] at p1 g9
  rw [pick (by omega)] at p1
  by_cases h0 : len / 256 = 0
  · rw [ite_t (by omega)] at p1
    obtain ⟨v2, r2, p2, e2⟩ := rest (m := m) (len := len) (a := g 0) (p := 0)
      (c := setWidth 8 (g 2)) p1 g8 (g1.trans h1) (by rw [g2]) hc (by omega)
    refine ⟨v2, .trans (.of_none r1 (by krfl)) r2, p2, ?_⟩
    rw [e2, g0, show len % 256 = len by omega, BitVec.zero_add]
    simp only [Nat.zero_add]
  · rw [ite_f (by omega)] at p1
    obtain ⟨G, Q, cf2, zf2, pc2⟩ := v1
    simp only at p1 g0 g1 g2 g8 g9 hc
    subst p1
    obtain ⟨v2, r2, p2, e2, f2⟩ := most_pc (m := m) G Q cf2 zf2
    simp only [List.cons.injEq, and_true] at e2
    obtain ⟨G0, G1, G2, G8, G9, G11⟩ := e2
    obtain ⟨v3, r3, p3, k3, y8, y0⟩ := blocks (m := m) (len := len) (a := g 0)
      (c := setWidth 8 (g 2)) (p := 0) (len / 256 - 1) p2 (G8.trans g8)
      (by rw [G9, g9, show len / 256 - 1 + 1 = len / 256 by omega]) (by omega) G11
      (by rw [f2]; exact hc) (by omega)
    rw [show len / 256 - 1 + 1 = len / 256 by omega] at y8 y0
    obtain ⟨v4, r4, p4, e4⟩ := rest (m := m) (len := len) (c := setWidth 8 (g 2)) p3 y8
      (k3.g1.trans (G1.trans (g1.trans h1))) (by rw [k3.g2, G2, g2])
      (by rw [k3.q0, f2]; exact hc) (by omega)
    refine ⟨v4, ((Reach.trans (.of_none r1 (by krfl)) (.of_none r2 (by krfl))).trans r3).trans r4,
      p4, ?_⟩
    have hs := cnt_split m (g 0) (setWidth 8 (g 2)) 0 (256 * (len / 256)) (len % 256)
    rw [show 256 * (len / 256) + len % 256 = len by omega] at hs
    rw [e4, y0, G0, g0, BitVec.zero_add, ← BitVec.ofNat_add, ← hs]
    simp only [Nat.zero_add]

end Count
