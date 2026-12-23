import Count.Sums

/-!
The vector operations and the memory reads of the model, byte by byte.
-/

namespace Count

open BitVec

/-! ### Elements -/

theorem elem_get_elem_set {n w : Nat} (x : BitVec n) (v : BitVec w) (i j : Nat)
    (hj : (j + 1) * w ≤ n) :
    elem_get (elem_set x j w v) i w = if i = j then v else elem_get x i w := by
  apply BitVec.eq_of_getLsbD_eq
  intro k hk
  have hjw : j * w + w ≤ n := by rw [← Nat.succ_mul]; exact hj
  simp only [elem_get, elem_set, partInstall, BitVec.truncate_eq_setWidth,
    BitVec.getLsbD_extractLsb', getLsbD_or, getLsbD_and, getLsbD_not, getLsbD_shiftLeft,
    getLsbD_setWidth, getLsbD_allOnes]
  by_cases hij : i = j
  · subst hij
    have h1 : i * w + k < n := by omega
    have h2 : i * w + k - i * w = k := by omega
    have h3 : ¬ (i * w + k < i * w) := by omega
    have h4 : k < n := by omega
    simp [hk, h1, h2, h3, h4]
  · have : i * w + k < j * w ∨ j * w + w ≤ i * w + k := by
      rcases Nat.lt_or_gt_of_ne hij with h | h
      · left
        have := Nat.mul_le_mul_right w (show i + 1 ≤ j from h)
        rw [Nat.succ_mul] at this
        omega
      · right
        have := Nat.mul_le_mul_right w (show j + 1 ≤ i from h)
        rw [Nat.succ_mul] at this
        omega
    rcases this with h | h
    · by_cases hn : i * w + k < n
      · simp [hk, hij, h, hn]
      · have : (x.getLsbD (i * w + k)) = false := BitVec.getLsbD_of_ge _ _ (by omega)
        simp [hk, hij, h, this]
    · have h1 : ¬ (i * w + k < j * w) := by omega
      have h2 : w ≤ i * w + k - j * w := by omega
      by_cases hn : i * w + k < n
      · simp [hk, hij, h1, h2, hn]
      · have : (x.getLsbD (i * w + k)) = false := BitVec.getLsbD_of_ge _ _ (by omega)
        simp [hk, hij, h1, h2, this]

/-! ### The model's loops over the elements -/

theorem elem_get_binary_vector_op_aux {n w : Nat} (op : BitVec w → BitVec w → BitVec w)
    (x y : BitVec n) (E : Nat) (hE : E * w ≤ n) (k e : Nat) (z : BitVec n) (hk : E - e = k)
    (i : Nat) (hi : i < E) :
    elem_get (DPSFP.binary_vector_op_aux e E w op x y z) i w =
      if e ≤ i then op (elem_get x i w) (elem_get y i w) else elem_get z i w := by
  induction k generalizing e z with
  | zero =>
    rw [DPSFP.binary_vector_op_aux_of_not_lt (by omega), ite_f (by omega)]
  | succ k ih =>
    have he : e < E := by omega
    have hw : (e + 1) * w ≤ n := Nat.le_trans (Nat.mul_le_mul_right w he) hE
    rw [DPSFP.binary_vector_op_aux_of_lt he]
    simp only
    rw [ih (e + 1) _ (by omega), elem_get_elem_set _ _ _ _ hw]
    by_cases h1 : e = i
    · subst h1; simp
    · by_cases h2 : e + 1 ≤ i
      · rw [ite_t h2, ite_t (by omega)]
      · rw [ite_f h2, ite_f (by omega), ite_f (by omega)]

theorem elem_get_binary_vector_op {n w : Nat} (op : BitVec w → BitVec w → BitVec w)
    (x y : BitVec n) (i : Nat) (hi : i < n / w) :
    elem_get (DPSFP.binary_vector_op w op x y) i w = op (elem_get x i w) (elem_get y i w) := by
  unfold DPSFP.binary_vector_op
  rw [elem_get_binary_vector_op_aux op x y (n / w) (Nat.div_mul_le_self n w) _ 0 _ rfl i hi]
  simp

theorem elem_get_dup_aux {n w : Nat} (b : BitVec w) (E : Nat) (hE : E * w ≤ n) (k e : Nat)
    (z : BitVec n) (hk : E - e = k) (i : Nat) (hi : i < E) :
    elem_get (DPSFP.dup_aux e E w b z) i w = if e ≤ i then b else elem_get z i w := by
  induction k generalizing e z with
  | zero =>
    unfold DPSFP.dup_aux
    rw [ite_t (by omega), ite_f (by omega)]
  | succ k ih =>
    have he : e < E := by omega
    have hw : (e + 1) * w ≤ n := Nat.le_trans (Nat.mul_le_mul_right w he) hE
    unfold DPSFP.dup_aux
    rw [ite_f (by omega)]
    simp only
    rw [ih (e + 1) _ (by omega), elem_get_elem_set _ _ _ _ hw]
    by_cases h1 : e = i
    · subst h1; simp
    · by_cases h2 : e + 1 ≤ i
      · rw [ite_t h2, ite_t (by omega)]
      · rw [ite_f h2, ite_f (by omega), ite_f (by omega)]

theorem sum_elems_aux_eq {n w : Nat} (x : BitVec n) (E : Nat) (k e : Nat) (z : Int)
    (hk : E - e = k) :
    DPSFP.sum_elems_aux e E w true x z =
      z + ((sumN k (fun i => (elem_get x (e + i) w).toNat) : Nat) : Int) := by
  induction k generalizing e z with
  | zero =>
    rw [DPSFP.sum_elems_aux_of_not_lt (by omega)]
    simp [sumN]
  | succ k ih =>
    rw [DPSFP.sum_elems_aux_of_lt (by omega), ih (e + 1) _ (by omega), Nat.add_comm k 1,
      sumN_append]
    simp only [sumN, Int_with_unsigned, ite_true, Nat.add_zero, Nat.zero_add]
    have : (fun i => (elem_get x (e + 1 + i) w).toNat) =
        (fun i => (elem_get x (e + (1 + i)) w).toNat) := by
      funext i; rw [Nat.add_assoc]
    rw [this, show Int.ofNat (elem_get x e w).toNat = ((elem_get x e w).toNat : Int) from rfl]
    omega

/-! ### Memory -/

/-- The `n` bytes at `a`, the byte at `a` lowest. -/
def rdm (m : Memory) : (n : Nat) → BitVec 64 → BitVec (n * 8)
  | 0, _ => 0#0
  | n + 1, a => (rdm m n (a + 1#64) ++ (m a : BitVec 8)).cast (by omega)

theorem read_mem_bytes_eq (n : Nat) (a : BitVec 64) (s : ArmState) :
    read_mem_bytes n a s = rdm s.mem n a := by
  induction n generalizing a with
  | zero => rfl
  | succ n ih =>
    unfold read_mem_bytes rdm
    simp only [ih]
    rfl

/-- What is read depends only on the bytes that are read. -/
theorem rdm_congr {m m' : Memory} {n : Nat} {a : BitVec 64}
    (h : ∀ i, i < n → m' (a + BitVec.ofNat 64 i) = m (a + BitVec.ofNat 64 i)) :
    rdm m' n a = rdm m n a := by
  induction n generalizing a with
  | zero => rfl
  | succ n ih =>
    have h0 := h 0 (by omega)
    rw [show a + BitVec.ofNat 64 0 = a from BitVec.add_zero a] at h0
    have h1 : rdm m' n (a + 1#64) = rdm m n (a + 1#64) := ih fun i hi => by
      have := h (i + 1) (by omega)
      rwa [Nat.add_comm i 1, BitVec.ofNat_add, ← BitVec.add_assoc] at this
    simp only [rdm, h0, h1]

theorem elem_get_rdm (m : Memory) (n : Nat) (a : BitVec 64) (i : Nat) (hi : i < n) :
    elem_get (rdm m n a) i 8 = m (a + BitVec.ofNat 64 i) := by
  induction n generalizing a i with
  | zero => omega
  | succ n ih =>
    cases i with
    | zero =>
      apply BitVec.eq_of_getLsbD_eq
      intro k hk
      simp only [elem_get, rdm, getLsbD_extractLsb', getLsbD_cast, getLsbD_append]
      simp [hk]
    | succ i =>
      have h := ih (a + 1#64) i (by omega)
      rw [show a + 1#64 + BitVec.ofNat 64 i = a + BitVec.ofNat 64 (i + 1) by
        rw [BitVec.add_assoc, Nat.add_comm i 1, BitVec.ofNat_add]] at h
      rw [← h]
      apply BitVec.eq_of_getLsbD_eq
      intro k hk
      simp only [elem_get, rdm, getLsbD_extractLsb', getLsbD_cast, getLsbD_append]
      have h1 : ¬ ((i + 1) * 8 + k < 8) := by omega
      have h2 : (i + 1) * 8 + k - 8 = i * 8 + k := by omega
      simp [h1, h2]

/-! ### Vectors of 16 bytes -/

/-- Byte `i` of a vector. -/
abbrev lane (x : BitVec 128) (i : Nat) : BitVec 8 := elem_get x i 8

/-- The sum of the 16 bytes. -/
def tot (x : BitVec 128) : Nat := sumN 16 (fun i => (lane x i).toNat)

/-- `CMEQ .16B` -/
def cmp16 (x y : BitVec 128) : BitVec 128 :=
  DPSFP.binary_vector_op 8 (DPSFP.compare_bitwise_elem false) x y

/-- `CMEQ .8B` -/
def cmp8 (x y : BitVec 128) : BitVec 128 :=
  setWidth 128 (DPSFP.binary_vector_op 8 (DPSFP.compare_bitwise_elem false)
    (setWidth 64 x) (setWidth 64 y))

/-- `SUB .16B` -/
def sub16 (x y : BitVec 128) : BitVec 128 := DPSFP.binary_vector_op 8 BitVec.sub x y

/-- `ADD .16B` -/
def add16 (x y : BitVec 128) : BitVec 128 := DPSFP.binary_vector_op 8 BitVec.add x y

/-- `ADD .2D` -/
def add2 (x y : BitVec 128) : BitVec 128 := DPSFP.binary_vector_op 64 BitVec.add x y

/-- `DUP .16B` -/
def dup16 (b : BitVec 8) : BitVec 128 := DPSFP.dup_aux 0 16 8 b (BitVec.zero 128)

/-- `UADDLV H, .16B` -/
def addl (x : BitVec 128) : BitVec 128 :=
  setWidth 128 (BitVec.ofInt 16 (DPSFP.sum_elems_aux 0 16 8 true x 0))

theorem lane_cmp16 (x y : BitVec 128) (i : Nat) (hi : i < 16) :
    lane (cmp16 x y) i = if lane x i = lane y i then 255#8 else 0#8 := by
  unfold lane cmp16
  rw [elem_get_binary_vector_op _ _ _ _ (by omega)]
  simp only [DPSFP.compare_bitwise_elem]
  by_cases h : elem_get x i 8 = elem_get y i 8 <;> simp [h] <;> rfl

theorem lane_sub16 (x y : BitVec 128) (i : Nat) (hi : i < 16) :
    lane (sub16 x y) i = lane x i - lane y i :=
  elem_get_binary_vector_op _ _ _ _ (by omega)

theorem lane_add16 (x y : BitVec 128) (i : Nat) (hi : i < 16) :
    lane (add16 x y) i = lane x i + lane y i :=
  elem_get_binary_vector_op _ _ _ _ (by omega)

theorem lane_dup16 (b : BitVec 8) (i : Nat) (hi : i < 16) : lane (dup16 b) i = b := by
  unfold lane dup16
  rw [elem_get_dup_aux b 16 (by omega) _ 0 _ rfl i hi]
  simp

theorem lane_setWidth (y : BitVec 64) (i : Nat) :
    lane (setWidth 128 y) i = if i < 8 then elem_get y i 8 else 0#8 := by
  apply BitVec.eq_of_getLsbD_eq
  intro k hk
  simp only [lane, elem_get, getLsbD_extractLsb', getLsbD_setWidth]
  by_cases h : i < 8
  · have h1 : i * 8 + k < 128 := by omega
    simp [h, h1, getLsbD_extractLsb']
  · have h1 : y.getLsbD (i * 8 + k) = false := BitVec.getLsbD_of_ge _ _ (by omega)
    simp [h, h1]

theorem elem_get_setWidth (x : BitVec 128) (i : Nat) (hi : i < 8) :
    elem_get (setWidth 64 x) i 8 = lane x i := by
  apply BitVec.eq_of_getLsbD_eq
  intro k hk
  have h1 : i * 8 + k < 64 := by omega
  simp [lane, elem_get, getLsbD_extractLsb', h1]

theorem lane_cmp8 (x y : BitVec 128) (i : Nat) :
    lane (cmp8 x y) i = if i < 8 ∧ lane x i = lane y i then 255#8 else 0#8 := by
  unfold cmp8
  rw [lane_setWidth]
  by_cases h : i < 8
  · rw [ite_t h, elem_get_binary_vector_op _ _ _ _ (by omega), elem_get_setWidth _ _ h,
      elem_get_setWidth _ _ h]
    simp only [DPSFP.compare_bitwise_elem]
    by_cases h' : lane x i = lane y i <;> simp [h, h'] <;> rfl
  · simp [h]

theorem tot_le {x : BitVec 128} {b : Nat} (h : ∀ i, i < 16 → (lane x i).toNat ≤ b) :
    tot x ≤ 16 * b :=
  sumN_le h

theorem addl_eq (x : BitVec 128) : addl x = BitVec.ofNat 128 (tot x) := by
  have h : tot x ≤ 16 * 255 := tot_le (fun i _ => by have := (lane x i).isLt; omega)
  unfold addl
  rw [sum_elems_aux_eq x 16 16 0 0 rfl]
  have h2 : sumN 16 (fun i => (elem_get x (0 + i) 8).toNat) = tot x := by
    simp only [Nat.zero_add]; rfl
  rw [h2, Int.zero_add, BitVec.ofInt_natCast]
  apply BitVec.eq_of_toNat_eq
  simp only [toNat_setWidth, toNat_ofNat]
  omega

theorem setWidth_add2 (x y : BitVec 128) :
    setWidth 64 (add2 x y) = setWidth 64 x + setWidth 64 y := by
  have h (z : BitVec 128) : setWidth 64 z = elem_get z 0 64 := by
    apply BitVec.eq_of_getLsbD_eq
    intro k hk
    simp [elem_get, getLsbD_extractLsb', getLsbD_setWidth]
  rw [h, h, h]
  exact elem_get_binary_vector_op _ _ _ _ (by omega)

end Count
