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


theorem rect_mul_step (i r c : Int)
    (hi0 : 0 <= i) (hir : i < r) (hc0 : 0 <= c) :
    0 <= i * c /\ i * c + c <= r * c := by
  constructor
  · exact Int.mul_nonneg hi0 hc0
  · have h1 : i + 1 <= r := by omega
    have hmul : (i + 1) * c <= r * c := Int.mul_le_mul_of_nonneg_right h1 hc0
    have hdist : (i + 1) * c = i * c + c := by rw [Int.add_mul, Int.one_mul]
    omega

theorem rect_index_in_bounds (i r j c : Int)
    (hi0 : 0 <= i) (hir : i < r) (hj0 : 0 <= j) (hjc : j < c) :
    0 <= i * c + j /\ i * c + j < r * c := by
  have hc0 : 0 <= c := by omega
  have hstep := rect_mul_step i r c hi0 hir hc0
  omega

-- The emitted Rust takes the `n` elements from `b` on of a vector as a
-- slice, with every check, before a loop with a variable `j < n`. `b` is a
-- sum of parts that are the same at every turn. These are why the loop then
-- adds without a check (`src/rust/window.rs`): the place `b + j` is in the
-- vector, and each sum on the way to it does not overflow. Such a sum is
-- `p + j`, where `p` is the parts added so far and `q` the others, in
-- whatever order the program adds them and `j`.
theorem window_place_in_bounds (b j n len : Int)
    (hb : 0 <= b) (hj : 0 <= j) (hjn : j < n) (hfit : b + n <= len) :
    0 <= b + j /\ b + j < len := by
  omega

theorem window_part_no_overflow (p q j n len : Int)
    (hp : 0 <= p) (hq : 0 <= q) (hj : 0 <= j) (hjn : j < n)
    (hfit : p + q + n <= len) (hlen : len <= 18446744073709551615) :
    0 <= p + j /\ p + j <= 18446744073709551615 := by
  omega

-- Where a loop takes a number `d` from its variable, as in `a[i - 1]`, the
-- slice starts at the variable's first value `lo`, less `d`, with a check
-- of that difference. So `i - d` needs none, and it is as far from the
-- start of the slice as `i` is from `lo`: with `j = i - lo` the two
-- theorems above hold of it and of every sum after it.
theorem window_difference_no_underflow (d lo i : Int)
    (hd : 0 <= d) (hlo : d <= lo) (hi : lo <= i) :
    0 <= i - d /\ i - d <= i /\ i - d = (lo - d) + (i - lo) := by
  omega

-- A loop over the rows `r` with `lo <= r < m` takes the elements from
-- `lo * d` to `m * d` once, with every check, and gives its turns `d` of
-- them each, in order. So the turn of `r` gets the elements from `r * d` on:
-- they start `(r - lo) * d` after the first, all are in what was taken, and
-- `r * d` needs no check.
theorem window_row_in_bounds (lo r m d len : Int)
    (hlo : 0 <= lo) (hr : lo <= r) (hm : r < m) (hd : 0 <= d)
    (hfit : m * d <= len) (hlen : len <= 18446744073709551615) :
    lo * d + (r - lo) * d = r * d /\ 0 <= r * d /\ r * d + d <= m * d /\
      r * d <= 18446744073709551615 := by
  have hstart : lo * d + (r - lo) * d = r * d := by
    rw [<- Int.add_mul]
    congr 1
    omega
  have hzero : 0 <= r * d := Int.mul_nonneg (by omega) hd
  have hstep : (r + 1) * d <= m * d := Int.mul_le_mul_of_nonneg_right (by omega) hd
  have hnext : (r + 1) * d = r * d + d := by rw [Int.add_mul, Int.one_mul]
  omega

-- A nest that adds the rows `r` of a table into a small one is run eight
-- rows at a time: `src/rust/jam.rs`. That keeps the order of the sums of an
-- element if two different turns of the loops over `i` and `j` never have
-- the same element. Its place is `c + ci * i + cj * j`, where `j` runs
-- over at most `w + 1` values from `lo` and `cj * w < ci`.
theorem fold_places_differ (c ci cj lo w i j i2 j2 : Int)
    (hcj : 1 <= cj) (hw : cj * w < ci) (hj : lo <= j) (hjw : j <= lo + w)
    (hj2 : lo <= j2) (hj2w : j2 <= lo + w)
    (hsame : c + ci * i + cj * j = c + ci * i2 + cj * j2) :
    i = i2 /\ j = j2 := by
  have hw0 : 0 <= w := by omega
  have hci : 0 < ci := by
    have : 0 <= cj * w := Int.mul_nonneg (by omega) hw0
    omega
  -- A later `i` puts the place further than `j` can bring it back.
  have apart : forall a b x y : Int, a < b -> x <= lo + w -> lo <= y ->
      ci * a + cj * x < ci * b + cj * y := by
    intro a b x y hab hx hy
    have h1 : ci * (a + 1) <= ci * b := Int.mul_le_mul_of_nonneg_left (by omega) (by omega)
    have h2 : cj * x <= cj * (y + w) := Int.mul_le_mul_of_nonneg_left (by omega) (by omega)
    rw [Int.mul_add, Int.mul_one] at h1
    rw [Int.mul_add] at h2
    omega
  have hi : i = i2 := by
    rcases Int.lt_trichotomy i i2 with h | h | h
    . have := apart i i2 j j2 h hjw hj2
      omega
    . exact h
    . have := apart i2 i j2 j h hj2w hj
      omega
  subst hi
  refine And.intro rfl ?_
  exact Int.eq_of_mul_eq_mul_left (a := cj) (by omega) (by omega)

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
#print axioms rect_mul_step
#print axioms rect_index_in_bounds
#print axioms window_place_in_bounds
#print axioms window_part_no_overflow
#print axioms window_difference_no_underflow
#print axioms window_row_in_bounds
#print axioms fold_places_differ
