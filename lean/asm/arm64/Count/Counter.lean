import Count.Vec

/-!
What one counting step does to a counter, and what the additions of counters do.
-/

namespace Count

open BitVec

/-- All 16 bytes of `x` are at most `b`. -/
def Le (x : BitVec 128) (b : Nat) : Prop := ∀ i, i < 16 → (lane x i).toNat ≤ b

theorem Le.mono {x : BitVec 128} {a b : Nat} (h : Le x a) (hab : a ≤ b) : Le x b :=
  fun i hi => Nat.le_trans (h i hi) hab

/-- All 16 bytes of `x` are `c`. -/
def Dup (x : BitVec 128) (c : BitVec 8) : Prop := ∀ i, i < 16 → lane x i = c

theorem dup_dup16 (c : BitVec 8) : Dup (dup16 c) c := fun i hi => lane_dup16 c i hi

theorem lane_zero (i : Nat) : lane 0#128 i = 0#8 := by
  apply BitVec.eq_of_getLsbD_eq; intro k hk; simp [lane, elem_get]

theorem le_zero (b : Nat) : Le 0#128 b := fun i _ => by rw [lane_zero]; simp

theorem tot_zero : tot 0#128 = 0 := by
  unfold tot; simp only [lane_zero]; exact sumN_zero 16

/-- Subtracting "all ones" adds one, if there is room. -/
theorem toNat_sub_mask (v : BitVec 8) (p : Prop) [Decidable p] (h : v.toNat ≤ 254) :
    (v - if p then 255#8 else 0#8).toNat = v.toNat + if p then 1 else 0 := by
  split <;> simp only [toNat_sub, toNat_ofNat] <;> omega

/-- `CMEQ` and `SUB`: the counter goes up by one in each lane that is equal. -/
theorem count16 {v x k : BitVec 128} {c : BitVec 8} {b : Nat} (hv : Le v b) (hb : b ≤ 254)
    (hk : Dup k c) :
    tot (sub16 v (cmp16 x k)) = tot v + cnt c (lane x) 16 ∧
      Le (sub16 v (cmp16 x k)) (b + 1) := by
  have h : ∀ i, i < 16 → (lane (sub16 v (cmp16 x k)) i).toNat =
      (lane v i).toNat + if lane x i = c then 1 else 0 := fun i hi => by
    rw [lane_sub16 _ _ _ hi, lane_cmp16 _ _ _ hi, hk i hi]
    exact toNat_sub_mask _ _ (Nat.le_trans (hv i hi) hb)
  refine ⟨?_, fun i hi => ?_⟩
  · unfold tot cnt
    rw [sumN_congr h, sumN_add]
  · rw [h i hi]
    have := hv i hi
    split <;> omega

/-- The same for the 8 low lanes. -/
theorem count8 {v x k : BitVec 128} {c : BitVec 8} {b : Nat} (hv : Le v b) (hb : b ≤ 254)
    (hk : Dup k c) :
    tot (sub16 v (cmp8 x k)) = tot v + cnt c (lane x) 8 ∧
      Le (sub16 v (cmp8 x k)) (b + 1) := by
  have h : ∀ i, i < 16 → (lane (sub16 v (cmp8 x k)) i).toNat =
      (lane v i).toNat + if i < 8 ∧ lane x i = c then 1 else 0 := fun i hi => by
    rw [lane_sub16 _ _ _ hi, lane_cmp8, hk i hi]
    exact toNat_sub_mask _ _ (Nat.le_trans (hv i hi) hb)
  refine ⟨?_, fun i hi => ?_⟩
  · unfold tot cnt
    rw [sumN_congr h, sumN_add, sumN_append 8 8 (fun i => if i < 8 ∧ lane x i = c then 1 else 0)]
    rw [@sumN_congr 8 (fun i => if 8 + i < 8 ∧ lane x (8 + i) = c then 1 else 0) (fun _ => 0)
      (fun i _ => ite_f (by omega)), sumN_zero]
    rw [@sumN_congr 8 (fun i => if i < 8 ∧ lane x i = c then 1 else 0)
      (fun i => if lane x i = c then 1 else 0) (fun i hi => by simp [hi])]
    omega
  · rw [h i hi]
    have := hv i hi
    split <;> omega

/-- `ADD .16B` of two counters, if there is room. -/
theorem tot_add16 {x y : BitVec 128} {a b : Nat} (hx : Le x a) (hy : Le y b) (h : a + b ≤ 255) :
    tot (add16 x y) = tot x + tot y ∧ Le (add16 x y) (a + b) := by
  have h : ∀ i, i < 16 → (lane (add16 x y) i).toNat = (lane x i).toNat + (lane y i).toNat :=
    fun i hi => by
      have h1 := hx i hi
      have h2 := hy i hi
      rw [lane_add16 _ _ _ hi, toNat_add]
      omega
  refine ⟨?_, fun i hi => ?_⟩
  · unfold tot
    rw [sumN_congr h, sumN_add]
  · rw [h i hi]
    have h1 := hx i hi
    have h2 := hy i hi
    omega

/-- Four comparisons, added in pairs and then subtracted from one counter. -/
theorem count64 {v x0 x1 x2 x3 k : BitVec 128} {c : BitVec 8} {b : Nat} (hv : Le v b)
    (hb : b ≤ 251) (hk : Dup k c) :
    tot (sub16 v (add16 (add16 (cmp16 x0 k) (cmp16 x1 k)) (add16 (cmp16 x2 k) (cmp16 x3 k)))) =
        tot v + (cnt c (lane x0) 16 + cnt c (lane x1) 16 + cnt c (lane x2) 16 + cnt c (lane x3) 16) ∧
      Le (sub16 v (add16 (add16 (cmp16 x0 k) (cmp16 x1 k)) (add16 (cmp16 x2 k) (cmp16 x3 k))))
        (b + 4) := by
  have h : ∀ i, i < 16 →
      (lane (sub16 v (add16 (add16 (cmp16 x0 k) (cmp16 x1 k))
        (add16 (cmp16 x2 k) (cmp16 x3 k)))) i).toNat =
      (lane v i).toNat + ((((if lane x0 i = c then 1 else 0) + (if lane x1 i = c then 1 else 0)) +
        (if lane x2 i = c then 1 else 0)) + (if lane x3 i = c then 1 else 0)) := fun i hi => by
    have h1 : (lane v i).toNat ≤ 251 := Nat.le_trans (hv i hi) hb
    rw [lane_sub16 _ _ _ hi, lane_add16 _ _ _ hi, lane_add16 _ _ _ hi, lane_add16 _ _ _ hi,
      lane_cmp16 _ _ _ hi, lane_cmp16 _ _ _ hi, lane_cmp16 _ _ _ hi, lane_cmp16 _ _ _ hi, hk i hi]
    generalize lane v i = w at h1 ⊢
    split <;> split <;> split <;> split <;>
      simp only [toNat_sub, toNat_add, toNat_ofNat] <;> omega
  refine ⟨?_, fun i hi => ?_⟩
  · unfold tot cnt
    rw [sumN_congr h, sumN_add, sumN_add, sumN_add, sumN_add]
  · rw [h i hi]
    have := hv i hi
    split <;> split <;> split <;> split <;> omega

end Count
