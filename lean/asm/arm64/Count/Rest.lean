import Count.Tail

/-!
The steps of 64, 16 and 8 bytes of the rest, all counted in `v1`.
-/

namespace Count

open BitVec

variable {m : Memory} {len : Nat}

/-! ### At most one step of 8 bytes, from `.Lunder16` on -/

theorem has8_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 2 ⟨g, q, c, z, 117⟩ = some v' ∧
      v'.pc = (if g 1 &&& mask 1#1 61#6 0#6 = 0#64 then 122 else 119) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8] = [g 0, g 1, g 2, g 8] ∧
      [v'.q 0, v'.q 1] = [q 0, q 1] := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

theorem do8_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 3 ⟨g, q, c, z, 119⟩ = some v' ∧ v'.pc = 122 ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8] = [g 0, g 1, g 2, g 8 + 8#64] ∧
      v'.q 1 = sub16 (q 1) (cmp8 (setWidth 128 (rdm m 8 (g 8))) (q 0)) := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

theorem cnt_rdm8 (m : Memory) (a : BitVec 64) (c : BitVec 8) (p : Nat) :
    cnt c (lane (setWidth 128 (rdm m 8 (a + BitVec.ofNat 64 p)))) 8 =
      cnt c (fun j => byte m a (p + j)) 8 :=
  cnt_congr fun i hi => by
    rw [lane_setWidth, ite_t hi, elem_get_rdm m 8 _ _ hi, add_ofNat]; rfl

theorem cnt_rdm16 (m : Memory) (a : BitVec 64) (c : BitVec 8) (p : Nat) :
    cnt c (lane (rdm m 16 (a + BitVec.ofNat 64 p))) 16 = cnt c (fun j => byte m a (p + j)) 16 :=
  cnt_congr fun i hi => by
    unfold lane; rw [elem_get_rdm m 16 _ _ hi, add_ofNat]; rfl

/-- The counts of two stretches that follow each other. -/
theorem cnt_split (m : Memory) (a : BitVec 64) (c : BitVec 8) (p n k : Nat) :
    cnt c (fun j => byte m a (p + j)) (n + k) =
      cnt c (fun j => byte m a (p + j)) n + cnt c (fun j => byte m a (p + n + j)) k := by
  rw [cnt_add]
  simp only [Nat.add_assoc]

/-- From `.Lunder16` on: `x1 % 16` bytes are left. -/
theorem under16 {a : BitVec 64} {c : BitVec 8} {v : V} {p r t : Nat} (hpc : v.pc = 117)
    (h8 : v.g 8 = a + BitVec.ofNat 64 p) (h1 : v.g 1 = BitVec.ofNat 64 r) (hr : r < 64)
    (h2 : setWidth 8 (v.g 2) = c) (hc : Dup (v.q 0) c) (ht : Le (v.q 1) t) (h254 : t ≤ 254)
    (hl : p + r % 16 ≤ len) :
    ∃ v', Reach m a len v v' ∧ v'.pc = 133 ∧
      v'.g 0 = v.g 0 +
        BitVec.ofNat 64 (tot (v.q 1) + cnt c (fun j => byte m a (p + j)) (r % 16)) := by
  obtain ⟨g, q, cf, zf, pc⟩ := v
  subst hpc
  obtain ⟨v1, r1, p1, e1, f1⟩ := has8_pc (m := m) g q cf zf
  simp only [List.cons.injEq, and_true] at e1 f1 h8 h1 h2 hc ht
  obtain ⟨g0, g1, g2, g8⟩ := e1
  obtain ⟨q0, q1⟩ := f1
  rw [h1, and8 r hr, pick (by omega)] at p1
  by_cases h0 : r / 8 % 2 = 0
  · rw [ite_t (by omega)] at p1
    obtain ⟨v2, r2, p2, e2⟩ := lsum (m := m) (len := len) (c := c) p1 (g8.trans h8) (g1.trans h1) hr
      (by rw [g2]; exact h2) (by omega)
    refine ⟨v2, .trans (.of_none r1 (by krfl)) r2, p2, ?_⟩
    rw [e2, g0, q1, show r % 16 = r % 8 by omega]
  · rw [ite_f (by omega)] at p1
    obtain ⟨G, Q, cf2, zf2, pc2⟩ := v1
    simp only at p1 g0 g1 g2 g8 q0 q1
    subst p1
    obtain ⟨v2, r2, p2, e2, f2⟩ := do8_pc (m := m) G Q cf2 zf2
    simp only [List.cons.injEq, and_true] at e2
    obtain ⟨G0, G1, G2, G8⟩ := e2
    obtain ⟨v3, r3, p3, e3⟩ := lsum (m := m) (len := len) (c := c) (p := p + 8) p2
      (by rw [G8, g8, h8]; exact add_ofNat _ _ _) (G1.trans (g1.trans h1)) hr
      (by rw [G2, g2]; exact h2) (by omega)
    refine ⟨v3, (Reach.trans (.of_none r1 (by krfl))
      (.of_one (k := 8) r2 (by krfl) (g8.trans h8) (by omega))).trans r3, p3, ?_⟩
    rw [e3, G0, g0, f2, q0, q1, g8, h8, (count8 ht h254 hc).1, cnt_rdm8,
      show r % 16 = 8 + r % 8 by omega, cnt_split, Nat.add_assoc]

/-! ### Steps of 16 bytes -/

/-- What the loops of the rest keep. -/
structure KeptR (v v' : V) : Prop where
  g0 : v'.g 0 = v.g 0
  g1 : v'.g 1 = v.g 1
  g2 : v'.g 2 = v.g 2
  q0 : v'.q 0 = v.q 0

theorem KeptR.trans {v v' v'' : V} (h1 : KeptR v v') (h2 : KeptR v' v'') : KeptR v v'' :=
  ⟨h2.g0.trans h1.g0, h2.g1.trans h1.g1, h2.g2.trans h1.g2, h2.q0.trans h1.q0⟩

theorem do16_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 5 ⟨g, q, c, z, 112⟩ = some v' ∧
      v'.pc = (if g 9 - 16#64 = 0#64 then 117 else 112) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8, v'.g 9] = [g 0, g 1, g 2, g 8 + 16#64, g 9 - 16#64] ∧
      [v'.q 0, v'.q 1] = [q 0, sub16 (q 1) (cmp16 (rdm m 16 (g 8)) (q 0))] := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

theorem sixteens {a : BitVec 64} {c : BitVec 8} (n : Nat) : ∀ {v : V} {p t : Nat}, v.pc = 112 →
    v.g 8 = a + BitVec.ofNat 64 p → v.g 9 = BitVec.ofNat 64 (16 * (n + 1)) → n < 4 →
    Dup (v.q 0) c → Le (v.q 1) t → t + n ≤ 254 → p + 16 * (n + 1) ≤ len →
    ∃ v', Reach m a len v v' ∧ v'.pc = 117 ∧ KeptR v v' ∧
      v'.g 8 = a + BitVec.ofNat 64 (p + 16 * (n + 1)) ∧ Le (v'.q 1) (t + n + 1) ∧
      tot (v'.q 1) = tot (v.q 1) + cnt c (fun j => byte m a (p + j)) (16 * (n + 1)) := by
  induction n with
  | zero =>
    intro v p t hpc h8 h9 _ hc ht h254 hl
    obtain ⟨g, q, cf, zf, pc⟩ := v
    subst hpc
    obtain ⟨v1, r1, p1, e1, f1⟩ := do16_pc (m := m) g q cf zf
    simp only [List.cons.injEq, and_true] at e1 f1 h8 h9 hc ht
    obtain ⟨g0, g1, g2, g8, g9⟩ := e1
    obtain ⟨q0, q1⟩ := f1
    have h := count16 (x := rdm m 16 (g 8)) ht (by omega) hc
    refine ⟨v1, .of_one (k := 16) r1 (by krfl) h8 hl, ?_, ⟨g0, g1, g2, q0⟩, ?_, ?_, ?_⟩
    · rw [p1, h9]; rfl
    · rw [g8, h8]; exact add_ofNat _ _ _
    · rw [q1]; exact h.2
    · rw [q1, h.1, h8, cnt_rdm16]
  | succ n ih =>
    intro v p t hpc h8 h9 hn hc ht h254 hl
    obtain ⟨g, q, cf, zf, pc⟩ := v
    subst hpc
    obtain ⟨v1, r1, p1, e1, f1⟩ := do16_pc (m := m) g q cf zf
    simp only [List.cons.injEq, and_true] at e1 f1 h8 h9 hc ht
    obtain ⟨g0, g1, g2, g8, g9⟩ := e1
    obtain ⟨q0, q1⟩ := f1
    have h := count16 (x := rdm m 16 (g 8)) ht (by omega) hc
    rw [h9, Nat.mul_succ, ofNat_sub_ofNat] at p1 g9
    rw [pick (by omega), ite_f (by omega)] at p1
    obtain ⟨v2, r2, p2, k2, y8, y1, yt⟩ := ih p1 (p := p + 16) (t := t + 1)
      (by rw [g8, h8]; exact add_ofNat _ _ _) g9 (by omega) (by rw [q0]; exact hc)
      (by rw [q1]; exact h.2) (by omega) (by omega)
    refine ⟨v2, .trans (.of_one (k := 16) r1 (by krfl) h8 (by omega)) r2, p2,
      KeptR.trans ⟨g0, g1, g2, q0⟩ k2, ?_, ?_, ?_⟩
    · rw [y8, show p + 16 + 16 * (n + 1) = p + 16 * (n + 1 + 1) by omega]
    · exact y1.mono (by omega)
    · rw [yt, q1, h.1, h8, cnt_rdm16, show 16 * (n + 1 + 1) = 16 + 16 * (n + 1) by omega,
        cnt_split, Nat.add_assoc]

/-! ### From `.Lunder64` on -/

theorem low6_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 2 ⟨g, q, c, z, 108⟩ = some v' ∧
      v'.pc = (if g 1 &&& mask 1#1 0#6 5#6 = 0#64 then 122 else 110) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8] = [g 0, g 1 &&& mask 1#1 0#6 5#6, g 2, g 8] ∧
      [v'.q 0, v'.q 1] = [q 0, q 1] := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

theorem has16_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 2 ⟨g, q, c, z, 110⟩ = some v' ∧
      v'.pc = (if g 1 &&& mask 1#1 60#6 1#6 = 0#64 then 117 else 112) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8, v'.g 9] =
        [g 0, g 1, g 2, g 8, g 1 &&& mask 1#1 60#6 1#6] ∧
      [v'.q 0, v'.q 1] = [q 0, q 1] := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

/-- From `.Lunder64` on: `x1 % 64` bytes are left. -/
theorem under64 {a : BitVec 64} {c : BitVec 8} {v : V} {p r : Nat} (hpc : v.pc = 108)
    (h8 : v.g 8 = a + BitVec.ofNat 64 p) (h1 : v.g 1 = BitVec.ofNat 64 r) (hr : r < 256)
    (h2 : setWidth 8 (v.g 2) = c) (hc : Dup (v.q 0) c) (ht : Le (v.q 1) 12)
    (hl : p + r % 64 ≤ len) :
    ∃ v', Reach m a len v v' ∧ v'.pc = 133 ∧
      v'.g 0 = v.g 0 +
        BitVec.ofNat 64 (tot (v.q 1) + cnt c (fun j => byte m a (p + j)) (r % 64)) := by
  obtain ⟨g, q, cf, zf, pc⟩ := v
  subst hpc
  obtain ⟨v1, r1, p1, e1, f1⟩ := low6_pc (m := m) g q cf zf
  simp only [List.cons.injEq, and_true] at e1 f1 h8 h1 h2 hc ht
  obtain ⟨g0, g1, g2, g8⟩ := e1
  obtain ⟨q0, q1⟩ := f1
  rw [h1, and63 r hr] at p1 g1
  rw [pick (by omega)] at p1
  by_cases h0 : r % 64 = 0
  · rw [ite_t h0] at p1
    obtain ⟨v2, r2, p2, e2⟩ := lsum (m := m) (len := len) (c := c) p1 (g8.trans h8) g1 (by omega)
      (by rw [g2]; exact h2) (by omega)
    refine ⟨v2, .trans (.of_none r1 (by krfl)) r2, p2, ?_⟩
    rw [e2, g0, q1, h0]
  · rw [ite_f h0] at p1
    obtain ⟨G, Q, cf2, zf2, pc2⟩ := v1
    simp only at p1 g0 g1 g2 g8 q0 q1
    subst p1
    obtain ⟨v2, r2, p2, e2, f2⟩ := has16_pc (m := m) G Q cf2 zf2
    simp only [List.cons.injEq, and_true] at e2 f2
    obtain ⟨G0, G1, G2, G8, G9⟩ := e2
    obtain ⟨Q0, Q1⟩ := f2
    rw [g1, and48 (r % 64) (by omega)] at p2 G9
    rw [pick (by omega)] at p2
    by_cases h16 : r % 64 / 16 = 0
    · rw [ite_t (by omega)] at p2
      obtain ⟨v3, r3, p3, e3⟩ := under16 (m := m) (len := len) (c := c) p2 (G8.trans (g8.trans h8))
        (G1.trans g1) (by omega) (by rw [G2, g2]; exact h2) (by rw [Q0, q0]; exact hc)
        (by rw [Q1, q1]; exact ht) (by omega) (by omega)
      refine ⟨v3, (Reach.trans (.of_none r1 (by krfl)) (.of_none r2 (by krfl))).trans r3, p3, ?_⟩
      rw [e3, G0, g0, Q1, q1, show r % 64 % 16 = r % 64 by omega]
    · rw [ite_f (by omega)] at p2
      obtain ⟨v3, r3, p3, k3, y8, y1, yt⟩ := sixteens (m := m) (len := len) (a := a) (c := c)
        (p := p) (t := 12) (r % 64 / 16 - 1) p2 (G8.trans (g8.trans h8))
        (by rw [G9, show r % 64 / 16 - 1 + 1 = r % 64 / 16 by omega]) (by omega)
        (by rw [Q0, q0]; exact hc) (by rw [Q1, q1]; exact ht) (by omega) (by omega)
      rw [show r % 64 / 16 - 1 + 1 = r % 64 / 16 by omega] at y8 yt
      obtain ⟨v4, r4, p4, e4⟩ := under16 (m := m) (len := len) (c := c) p3 y8
        (k3.g1.trans (G1.trans g1)) (by omega) (by rw [k3.g2, G2, g2]; exact h2)
        (by rw [k3.q0, Q0, q0]; exact hc) y1 (by omega) (by omega)
      refine ⟨v4, ((Reach.trans (.of_none r1 (by krfl)) (.of_none r2 (by krfl))).trans r3).trans r4,
        p4, ?_⟩
      have hs : cnt c (fun j => byte m a (p + j)) (r % 64) =
          cnt c (fun j => byte m a (p + j)) (16 * (r % 64 / 16)) +
            cnt c (fun j => byte m a (p + 16 * (r % 64 / 16) + j)) (r % 64 % 16) := by
        rw [← cnt_split, show 16 * (r % 64 / 16) + r % 64 % 16 = r % 64 by omega]
      rw [e4, k3.g0, G0, g0, yt, Q1, q1, hs, Nat.add_assoc]

end Count
