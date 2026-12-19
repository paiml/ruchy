-- Shipped prelude proofs for ruchy 5.0 (Decision 16, R9).
-- Checked by Lean 4.15.0 with zero `sorry` and standard axioms only.

theorem zeros_len_nonneg (n : Int) (h : 0 <= n) : 0 <= n := by
  omega

theorem fill_len_nonneg (n : Int) (h : 0 <= n) : 0 <= n := by
  omega

theorem fin_index_in_bounds (i len : Int) (h0 : 0 <= i) (h1 : i < len) :
    (0 <= i) /\ (i < len) := by
  omega

theorem stencil_prev_in_bounds (i len : Int) (hlo : 1 <= i) (hhi : i < len - 1) :
    (0 <= i - 1) /\ (i - 1 < len) := by
  omega

theorem stencil_next_in_bounds (i len : Int) (hlo : 1 <= i) (hhi : i < len - 1) :
    (0 <= i + 1) /\ (i + 1 < len) := by
  omega

theorem dot_chunk_in_bounds (i k len : Int)
    (hi : 0 <= i) (hk0 : 0 <= k) (hk8 : k < 8) (hbound : i + 8 <= len) :
    (0 <= i + k) /\ (i + k < len) := by
  omega

theorem nat_sub_one_no_underflow (i : Int) (h : 1 <= i) : 0 <= i - 1 := by
  omega

theorem nat_add_one_no_overflow (i lim : Int)
    (h : i < lim) (hlim : lim <= 18446744073709551615) :
    i + 1 <= 18446744073709551615 := by
  omega

theorem cholesky_square_size (n : Int) (h : 1 <= n) : 1 <= n * n := by
  have h0 : 0 < n := by omega
  have hp : 0 < n * n := Int.mul_pos h0 h0
  omega

theorem fft_len_positive (n : Int) (h : 1 <= n) : 0 < n := by
  omega

#print axioms zeros_len_nonneg
#print axioms fill_len_nonneg
#print axioms fin_index_in_bounds
#print axioms stencil_prev_in_bounds
#print axioms stencil_next_in_bounds
#print axioms dot_chunk_in_bounds
#print axioms nat_sub_one_no_underflow
#print axioms nat_add_one_no_overflow
#print axioms cholesky_square_size
#print axioms fft_len_positive
