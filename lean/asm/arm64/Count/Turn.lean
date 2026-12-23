import Count.Run

/-!
One turn of the inner loop: 256 bytes, 16 for each of the 16 counters.
-/

namespace Count

open BitVec Lean Meta Elab Tactic

/-- Close `a = b` by computation, done by the kernel alone. -/
elab "krfl" : tactic => do
  let g ← getMainGoal
  g.withContext do
    let t ← instantiateMVars (← g.getType)
    let some (ty, lhs, _) := t.eq? | throwError "krfl: not an equation"
    g.assign (mkApp2 (mkConst ``Eq.refl [← getLevel ty]) ty lhs)

variable {m : Memory} {len : Nat}

/-- Counter number `k`: v1 to v7 and v16 to v24. -/
def ctr (k : Nat) : Reg := if k < 7 then BitVec.ofNat 5 (k + 1) else BitVec.ofNat 5 (k + 9)

/-- The 16 bytes at `a + 16 * k`, as a pair load gets them. -/
def piece (m : Memory) (a : BitVec 64) (k : Nat) : BitVec 128 :=
  if k % 2 = 0 then extractLsb' 0 128 (rdm m 32 (a + BitVec.ofNat 64 (16 * k)))
  else extractLsb' 128 128 (rdm m 32 (a + BitVec.ofNat 64 (16 * (k - 1))))

theorem turn_pc (g : Reg → BitVec 64) (q : Reg → BitVec 128) (c z : BitVec 1) :
    ∃ v', runs m 43 ⟨g, q, c, z, 25⟩ = some v' ∧
      v'.pc = (if g 10 - 256#64 = 0#64 then 68 else 25) ∧
      [v'.g 0, v'.g 1, v'.g 2, v'.g 8, v'.g 9, v'.g 10, v'.g 11] =
        [g 0, g 1, g 2, g 8 + 256#64, g 9, g 10 - 256#64, g 11] ∧
      v'.q 0 = q 0 ∧
      (List.range 16).map (fun k => v'.q (ctr k)) =
        (List.range 16).map (fun k => sub16 (q (ctr k)) (cmp16 (piece m (g 8) k) (q 0))) := by
  refine ⟨_, rfl, ?_, ?_, ?_, ?_⟩
  · krfl
  · krfl
  · krfl
  · krfl

/-! ### The bytes that a turn looks at -/

theorem lane_extract (x : BitVec 256) (j i : Nat) (hi : i < 16) :
    lane (extractLsb' (128 * j) 128 x) i = elem_get x (16 * j + i) 8 := by
  apply BitVec.eq_of_getLsbD_eq
  intro k hk
  have h1 : i * 8 + k < 128 := by omega
  have h2 : 128 * j + (i * 8 + k) = (16 * j + i) * 8 + k := by omega
  simp [lane, elem_get, h1, h2, hk]

theorem add_ofNat (a : BitVec 64) (i j : Nat) :
    a + BitVec.ofNat 64 i + BitVec.ofNat 64 j = a + BitVec.ofNat 64 (i + j) := by
  rw [BitVec.add_assoc, BitVec.ofNat_add]

theorem lane_piece (m : Memory) (a : BitVec 64) (k i : Nat) (hi : i < 16) :
    lane (piece m a k) i = m (a + BitVec.ofNat 64 (16 * k + i)) := by
  unfold piece
  split
  · have := lane_extract (rdm m 32 (a + BitVec.ofNat 64 (16 * k))) 0 i hi
    rw [Nat.mul_zero] at this
    rw [this, elem_get_rdm m 32 _ _ (by omega), add_ofNat]
    congr 3
    omega
  · have := lane_extract (rdm m 32 (a + BitVec.ofNat 64 (16 * (k - 1)))) 1 i hi
    rw [Nat.mul_one] at this
    rw [this, elem_get_rdm m 32 _ _ (by omega), add_ofNat]
    congr 3
    omega

/-- Byte number `j` of the slice at `a`. -/
def byte (m : Memory) (a : BitVec 64) (j : Nat) : BitVec 8 := m (a + BitVec.ofNat 64 j)

theorem cnt_piece (m : Memory) (a : BitVec 64) (c : BitVec 8) (p k : Nat) :
    cnt c (lane (piece m (a + BitVec.ofNat 64 p) k)) 16 =
      cnt c (fun i => byte m a (p + (16 * k + i))) 16 :=
  cnt_congr fun i hi => by rw [lane_piece _ _ _ _ hi, add_ofNat]; rfl

/-- The sum of `n` pieces is the count over `16 * n` bytes. -/
theorem cnt_pieces (m : Memory) (a : BitVec 64) (c : BitVec 8) (p n : Nat) :
    sumN n (fun k => cnt c (lane (piece m (a + BitVec.ofNat 64 p) k)) 16) =
      cnt c (fun j => byte m a (p + j)) (16 * n) := by
  rw [sumN_congr (fun k _ => cnt_piece m a c p k)]
  exact sumN_mul n 16 (fun j => if byte m a (p + j) = c then 1 else 0)

/-! ### The turn loop -/

/-- The sum of all lanes of the 16 counters. -/
def total (q : Reg → BitVec 128) : Nat := sumN 16 (fun k => tot (q (ctr k)))

/-- All lanes of the 16 counters are at most `b`. -/
def AllLe (q : Reg → BitVec 128) (b : Nat) : Prop := ∀ k, k < 16 → Le (q (ctr k)) b

theorem ofNat_sub_ofNat (a b : Nat) :
    BitVec.ofNat 64 (a + b) - BitVec.ofNat 64 b = BitVec.ofNat 64 a := by
  rw [BitVec.ofNat_add, BitVec.add_sub_cancel]

theorem ofNat_eq_zero {n : Nat} (h : n < 2 ^ 64) : BitVec.ofNat 64 n = 0#64 ↔ n = 0 := by
  constructor
  · intro h1
    have := congrArg BitVec.toNat h1
    simp only [toNat_ofNat, Nat.mod_eq_of_lt h] at this
    simpa using this
  · intro h1; rw [h1]

/-- What the program keeps while it works on a block. -/
structure Kept (v v' : V) : Prop where
  g0 : v'.g 0 = v.g 0
  g1 : v'.g 1 = v.g 1
  g2 : v'.g 2 = v.g 2
  g9 : v'.g 9 = v.g 9
  g11 : v'.g 11 = v.g 11
  q0 : v'.q 0 = v.q 0

theorem Kept.trans {v v' v'' : V} (h1 : Kept v v') (h2 : Kept v' v'') : Kept v v'' :=
  ⟨h2.g0.trans h1.g0, h2.g1.trans h1.g1, h2.g2.trans h1.g2, h2.g9.trans h1.g9,
    h2.g11.trans h1.g11, h2.q0.trans h1.q0⟩

/-- One turn. -/
theorem turn {a : BitVec 64} {c : BitVec 8} {v : V} {p n t : Nat} (hpc : v.pc = 25)
    (h8 : v.g 8 = a + BitVec.ofNat 64 p) (h10 : v.g 10 = BitVec.ofNat 64 (256 * (n + 1)))
    (hn : n < 63) (hc : Dup (v.q 0) c) (ht : AllLe v.q t) (h254 : t ≤ 254)
    (hl : p + 256 ≤ len) :
    ∃ v', Reach m a len v v' ∧ v'.pc = (if n = 0 then 68 else 25) ∧ Kept v v' ∧
      v'.g 8 = a + BitVec.ofNat 64 (p + 256) ∧ v'.g 10 = BitVec.ofNat 64 (256 * n) ∧
      AllLe v'.q (t + 1) ∧
      total v'.q = total v.q + cnt c (fun j => byte m a (p + j)) 256 := by
  obtain ⟨g, q, cf, zf, pc⟩ := v
  subst hpc
  obtain ⟨v', hr, h1, h2, h3, h4⟩ := turn_pc (m := m) g q cf zf
  simp only [List.cons.injEq, and_true] at h2
  obtain ⟨g0, g1, g2, g8, g9, g10, g11⟩ := h2
  simp only at h8 h10 hc ht
  have h5 : g 10 - 256#64 = BitVec.ofNat 64 (256 * n) := by
    rw [h10, Nat.mul_succ]; exact ofNat_sub_ofNat _ _
  have h6 : ∀ k, k < 16 → v'.q (ctr k) =
      sub16 (q (ctr k)) (cmp16 (piece m (g 8) k) (q 0)) := fun k hk =>
    List.map_inj_left.mp h4 k (List.mem_range.mpr hk)
  refine ⟨v', .of_pairs (j := 8) hr (by krfl) h8 hl, ?_, ⟨g0, g1, g2, g9, g11, h3⟩, ?_,
    g10.trans h5, ?_, ?_⟩
  · rw [h1, h5]
    by_cases h0 : n = 0
    · subst h0; rfl
    · rw [ite_f h0, ite_f (fun h => h0 (by
        have := (ofNat_eq_zero (by omega)).mp h
        omega))]
  · rw [g8, h8]; exact add_ofNat _ _ _
  · intro k hk
    rw [h6 k hk]
    exact (count16 (ht k hk) h254 hc).2
  · unfold total
    rw [sumN_congr (fun k hk => by rw [h6 k hk, (count16 (ht k hk) h254 hc).1]), sumN_add, h8,
      cnt_pieces]

set_option maxRecDepth 1000 in  -- for `omega` with the numeral 256
/-- All turns of a block. -/
theorem turns {a : BitVec 64} {c : BitVec 8} (n : Nat) {v : V} {p t : Nat} (hpc : v.pc = 25)
    (h8 : v.g 8 = a + BitVec.ofNat 64 p) (h10 : v.g 10 = BitVec.ofNat 64 (256 * (n + 1)))
    (hn : n < 63) (hc : Dup (v.q 0) c) (ht : AllLe v.q t) (h254 : t + n ≤ 254)
    (hl : p + 256 * (n + 1) ≤ len) :
    ∃ v', Reach m a len v v' ∧ v'.pc = 68 ∧ Kept v v' ∧
      v'.g 8 = a + BitVec.ofNat 64 (p + 256 * (n + 1)) ∧ AllLe v'.q (t + n + 1) ∧
      total v'.q = total v.q + cnt c (fun j => byte m a (p + j)) (256 * (n + 1)) := by
  induction n generalizing v p t with
  | zero =>
    obtain ⟨v', h1, h2, h3, h4, _, h6, h7⟩ := turn (m := m) (len := len) hpc h8 h10 hn hc
      ht (by omega) (by omega)
    exact ⟨v', h1, h2, h3, h4, h6, h7⟩
  | succ n ih =>
    obtain ⟨v1, h1, h2, h3, h4, h5, h6, h7⟩ := turn (m := m) (len := len) hpc h8 h10 hn hc
      ht (by omega) (by omega)
    obtain ⟨v2, k1, k2, k3, k4, k6, k7⟩ := ih (by rw [h2]; rfl) h4 h5 (by omega)
      (by rw [h3.q0]; exact hc) h6 (by omega) (by omega)
    refine ⟨v2, h1.trans k1, k2, h3.trans k3, ?_, ?_, ?_⟩
    · rw [k4, show p + 256 + 256 * (n + 1) = p + 256 * (n + 1 + 1) by omega]
    · intro k hk; exact (k6 k hk).mono (by omega)
    · rw [k7, h7, show 256 * (n + 1 + 1) = 256 + 256 * (n + 1) by omega, cnt_add, Nat.add_assoc]
      congr 3
      funext j; rw [Nat.add_assoc]

end Count
