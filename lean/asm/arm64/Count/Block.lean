import Count.Turn

/-!
A block: at most 63 turns, then the 16 counters are added to `x0`. And the loop
over the blocks.
-/

namespace Count

open BitVec

variable {m : Memory} {len : Nat}

/-- The bytes of a block when `x9` bytes are left: at most `x11`. -/
def least (x9 x11 : BitVec 64) : BitVec 64 :=
  if (if x9.toNat < x11.toNat then 0#1 else 1#1) = 0#1 then x9 else x11

theorem enter_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 19 ⟨g, q, c, z, 6⟩ = some v' ∧ v'.pc = 25 ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8, v'.g 9, v'.g 10, v'.g 11] =
        [g 0, g 1, g 2, g 8, g 9 - least (g 9) (g 11), least (g 9) (g 11), g 11] ∧
      v'.q 0 = q 0 ∧
      (List.range 16).map (fun k => v'.q (ctr k)) = (List.range 16).map (fun _ => 0#128) := by
  refine ⟨_, rfl, ?_, ?_, ?_, ?_⟩ <;> krfl

/-- Four counters added up. -/
def quad (q : Reg → BitVec 128) (a b c d : Reg) : BitVec 128 :=
  add16 (add16 (q a) (q b)) (add16 (q c) (q d))

theorem fold_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 22 ⟨g, q, c, z, 68⟩ = some v' ∧ v'.pc = (if g 9 = 0#64 then 90 else 6) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8, v'.g 9, v'.g 11] =
        [g 0 + setWidth 64 (add2
            (add2 (addl (quad q 1 2 3 4)) (addl (quad q 5 6 7 16)))
            (add2 (addl (quad q 17 18 19 20)) (addl (quad q 21 22 23 24)))),
          g 1, g 2, g 8, g 9, g 11] ∧
      v'.q 0 = q 0 := by
  refine ⟨_, rfl, ?_, ?_, ?_⟩ <;> krfl

theorem setWidth_addl (x : BitVec 128) : setWidth 64 (addl x) = BitVec.ofNat 64 (tot x) := by
  rw [addl_eq]
  apply BitVec.eq_of_toNat_eq
  simp only [toNat_setWidth, toNat_ofNat]
  omega

theorem tot_quad {q : Reg → BitVec 128} {a b c d : Reg} (ha : Le (q a) 63) (hb : Le (q b) 63)
    (hc : Le (q c) 63) (hd : Le (q d) 63) :
    tot (quad q a b c d) = tot (q a) + tot (q b) + tot (q c) + tot (q d) := by
  have h1 := tot_add16 ha hb (by omega)
  have h2 := tot_add16 hc hd (by omega)
  have h3 := tot_add16 h1.2 h2.2 (by omega)
  unfold quad
  rw [h3.1, h1.1, h2.1]
  omega

theorem fold_total {q : Reg → BitVec 128} (h : AllLe q 63) :
    setWidth 64 (add2
      (add2 (addl (quad q 1 2 3 4)) (addl (quad q 5 6 7 16)))
      (add2 (addl (quad q 17 18 19 20)) (addl (quad q 21 22 23 24)))) =
    BitVec.ofNat 64 (total q) := by
  rw [setWidth_add2, setWidth_add2, setWidth_add2, setWidth_addl, setWidth_addl, setWidth_addl,
    setWidth_addl, ← BitVec.ofNat_add, ← BitVec.ofNat_add, ← BitVec.ofNat_add,
    tot_quad (a := 1) (b := 2) (c := 3) (d := 4)
      (h 0 (by omega)) (h 1 (by omega)) (h 2 (by omega)) (h 3 (by omega)),
    tot_quad (a := 5) (b := 6) (c := 7) (d := 16)
      (h 4 (by omega)) (h 5 (by omega)) (h 6 (by omega)) (h 7 (by omega)),
    tot_quad (a := 17) (b := 18) (c := 19) (d := 20)
      (h 8 (by omega)) (h 9 (by omega)) (h 10 (by omega)) (h 11 (by omega)),
    tot_quad (a := 21) (b := 22) (c := 23) (d := 24)
      (h 12 (by omega)) (h 13 (by omega)) (h 14 (by omega)) (h 15 (by omega))]
  congr 1
  show _ = 0 + tot (q 1) + tot (q 2) + tot (q 3) + tot (q 4) + tot (q 5) + tot (q 6) + tot (q 7) +
    tot (q 16) + tot (q 17) + tot (q 18) + tot (q 19) + tot (q 20) + tot (q 21) + tot (q 22) +
    tot (q 23) + tot (q 24)
  omega

theorem least_eq {b : Nat} (hb : 256 * (b + 1) < 2 ^ 64) :
    least (BitVec.ofNat 64 (256 * (b + 1))) 16128#64 =
      BitVec.ofNat 64 (256 * (min b 62 + 1)) := by
  unfold least
  rw [toNat_ofNat, Nat.mod_eq_of_lt hb]
  by_cases h : 256 * (b + 1) < 16128
  · rw [ite_t (by simp; omega), show min b 62 = b by omega]
  · rw [ite_f (by simp; omega), show min b 62 = 62 by omega]

/-- What the program keeps from block to block. -/
structure KeptB (v v' : V) : Prop where
  g1 : v'.g 1 = v.g 1
  g2 : v'.g 2 = v.g 2
  g11 : v'.g 11 = v.g 11
  q0 : v'.q 0 = v.q 0

/-- One block, when `b + 1` turns are left: it takes `min b 62 + 1` of them. -/
theorem block {a : BitVec 64} {c : BitVec 8} {v : V} {p b t r : Nat} (hpc : v.pc = 6)
    (h8 : v.g 8 = a + BitVec.ofNat 64 p) (h9 : v.g 9 = BitVec.ofNat 64 (256 * (b + 1)))
    (hb : 256 * (b + 1) < 2 ^ 64) (h11 : v.g 11 = 16128#64) (hc : Dup (v.q 0) c)
    (ht : t = min b 62 + 1) (hr : r = b + 1 - t) (hl : p + 256 * t ≤ len) :
    ∃ v', Reach m a len v v' ∧ v'.pc = (if r = 0 then 90 else 6) ∧ KeptB v v' ∧
      v'.g 8 = a + BitVec.ofNat 64 (p + 256 * t) ∧ v'.g 9 = BitVec.ofNat 64 (256 * r) ∧
      v'.g 0 = v.g 0 + BitVec.ofNat 64 (cnt c (fun j => byte m a (p + j)) (256 * t)) := by
  obtain ⟨g, q, cf, zf, pc⟩ := v
  subst hpc
  simp only at h8 h9 h11 hc
  obtain ⟨v1, r1, e1, e2, e3, e4⟩ := enter_pc (m := m) g q cf zf
  simp only [List.cons.injEq, and_true] at e2
  obtain ⟨g0, g1, g2, g8, g9, g10, g11⟩ := e2
  rw [h9, h11, least_eq hb] at g9 g10
  have z : ∀ k, k < 16 → v1.q (ctr k) = 0#128 := fun k hk =>
    List.map_inj_left.mp e4 k (List.mem_range.mpr hk)
  obtain ⟨v2, r2, p2, k2, x8, le2, t2⟩ := turns (m := m) (len := len) (a := a) (c := c)
    (t := 0) (min b 62) e1 (g8.trans h8) g10 (by omega) (by rw [e3]; exact hc)
    (fun k hk => by rw [z k hk]; exact le_zero 0) (by omega) (by omega)
  have t0 : total v1.q = 0 := by
    unfold total
    rw [sumN_congr (fun k hk => by rw [z k hk, tot_zero])]
    exact sumN_zero 16
  rw [t0, Nat.zero_add] at t2
  obtain ⟨G, Q, cf2, zf2, pc2⟩ := v2
  simp only at p2 x8 le2 t2
  subst p2
  obtain ⟨v3, r3, p3, f2, f3⟩ := fold_pc (m := m) G Q cf2 zf2
  simp only [List.cons.injEq, and_true] at f2
  obtain ⟨G0, G1, G2, G8, G9, G11⟩ := f2
  have hG9 : G 9 = BitVec.ofNat 64 (256 * r) := by
    have := k2.g9
    simp only at this
    rw [this, g9, show 256 * (b + 1) = 256 * r + 256 * (min b 62 + 1) by omega]
    exact ofNat_sub_ofNat _ _
  refine ⟨v3, (Reach.trans (.of_none r1 (by krfl)) r2).trans (.of_none r3 (by krfl)), ?_,
    ⟨?_, ?_, ?_, ?_⟩, ?_, G9.trans hG9, ?_⟩
  · rw [p3, hG9]
    by_cases h0 : r = 0
    · subst h0; rfl
    · rw [ite_f h0, ite_f (fun h => h0 (by
        have := (ofNat_eq_zero (by omega)).mp h
        omega))]
  · exact G1.trans (k2.g1.trans g1)
  · exact G2.trans (k2.g2.trans g2)
  · exact G11.trans (k2.g11.trans g11)
  · exact f3.trans (k2.q0.trans e3)
  · rw [G8, x8, ht]
  · rw [G0, fold_total (fun k hk => (le2 k hk).mono (by omega)), t2, ht]
    have := k2.g0
    simp only at this
    rw [this, g0]

set_option maxRecDepth 1000 in  -- for `omega` with the numeral 256
/-- All blocks: from `.Lblock` to `.Lrest`. -/
theorem blocks {a : BitVec 64} {c : BitVec 8} (b : Nat) : ∀ {v : V} {p : Nat}, v.pc = 6 →
    v.g 8 = a + BitVec.ofNat 64 p → v.g 9 = BitVec.ofNat 64 (256 * (b + 1)) →
    256 * (b + 1) < 2 ^ 64 → v.g 11 = 16128#64 → Dup (v.q 0) c →
    p + 256 * (b + 1) ≤ len →
    ∃ v', Reach m a len v v' ∧ v'.pc = 90 ∧ KeptB v v' ∧
      v'.g 8 = a + BitVec.ofNat 64 (p + 256 * (b + 1)) ∧
      v'.g 0 = v.g 0 + BitVec.ofNat 64 (cnt c (fun j => byte m a (p + j)) (256 * (b + 1))) := by
  induction b using Nat.strongRecOn with
  | ind b ih =>
    intro v p hpc h8 h9 hb h11 hc hl
    obtain ⟨v1, r1, p1, k1, x8, x9, x0⟩ := block (m := m) (len := len) hpc h8 h9 hb h11 hc rfl rfl
      (by omega)
    by_cases h0 : b + 1 - (min b 62 + 1) = 0
    · have hm : min b 62 = b := by omega
      rw [ite_t h0] at p1
      rw [hm] at x8 x0
      exact ⟨v1, r1, p1, k1, x8, x0⟩
    · rw [ite_f h0] at p1
      have hr : b + 1 - (min b 62 + 1) = b - 63 + 1 := by omega
      have hm : min b 62 = 62 := by omega
      rw [hr] at x9
      rw [hm] at x8 x0
      obtain ⟨v2, r2, p2, k2, y8, y0⟩ := ih (b - 63) (by omega) p1 x8 x9 (by omega)
        (k1.g11.trans h11) (by rw [k1.q0]; exact hc) (by omega)
      have hs : 256 * (b + 1) = 256 * (62 + 1) + 256 * (b - 63 + 1) := by omega
      refine ⟨v2, r1.trans r2, p2, ⟨k2.g1.trans k1.g1, k2.g2.trans k1.g2, k2.g11.trans k1.g11,
        k2.q0.trans k1.q0⟩, ?_, ?_⟩
      · rw [y8, hs, Nat.add_assoc]
      · rw [y0, x0, hs, cnt_add, BitVec.ofNat_add, BitVec.add_assoc]
        congr 4
        funext j; rw [Nat.add_assoc]

end Count
