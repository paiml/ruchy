-- Shipped prelude proofs for ruchy 5.0 (Decision 16, R9).
-- Checked by Lean with zero `sorry` and standard axioms only.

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

-- `if a >= b then a - b else 0`, however its comparison and its sides are
-- turned, is the difference that stops at 0, and where the program takes
-- `a - b` that fits. So the emitted Rust writes `a.saturating_sub(b)`, with
-- no check (`src/rust/choice.rs`). `-` on `Nat` is that difference here.
theorem difference_stops_at_zero (a b : Nat) :
    (if a >= b then a - b else 0) = a - b /\
    (if a > b then a - b else 0) = a - b /\
    (if a < b then 0 else a - b) = a - b /\
    (if a <= b then 0 else a - b) = a - b /\
    (b <= a -> ((a - b : Nat) : Int) = (a : Int) - (b : Int) /\ a - b <= a) := by
  refine And.intro ?_ (And.intro ?_ (And.intro ?_ (And.intro ?_ ?_)))
  . split <;> omega
  . split <;> omega
  . split <;> omega
  . split <;> omega
  . omega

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

-- What the proofs of a program are told of a product of two unknowns
-- (`src/vc_mul.rs`). `omega` itself takes `x * y` as one more unknown.
-- Each holds of any numbers of the type: a `Nat` is an `Int` not below 0.
theorem product_sign (x y : Int) :
    (0 <= x /\ 0 <= y -> 0 <= x * y) /\ (0 < x /\ 0 < y -> 0 < x * y) /\
      (x < 0 /\ y < 0 -> 0 < x * y) /\ (x < 0 /\ 0 < y -> x * y < 0) /\
      (0 < x /\ y < 0 -> x * y < 0) :=
  And.intro (fun h => Int.mul_nonneg h.1 h.2) <|
    And.intro (fun h => Int.mul_pos h.1 h.2) <|
      And.intro (fun h => Int.mul_pos_of_neg_of_neg h.1 h.2) <|
        And.intro (fun h => Int.mul_neg_of_neg_of_pos h.1 h.2)
          (fun h => Int.mul_neg_of_pos_of_neg h.1 h.2)

theorem product_at_least_factor (x y : Int) (hx : 0 <= x) (hy : 0 <= y) :
    0 <= x * y /\ (x <= 0 \/ y <= x * y) := by
  refine And.intro (Int.mul_nonneg hx hy) ?_
  by_cases h : x <= 0
  . exact Or.inl h
  . have h1 : 1 * y <= x * y := Int.mul_le_mul_of_nonneg_right (by omega) hy
    omega

theorem square_at_least_root (x : Int) : 0 <= x * x /\ x <= x * x := by
  by_cases h : 0 <= x
  . have h1 := product_at_least_factor x x h h
    omega
  . have h1 : 0 < x * x := Int.mul_pos_of_neg_of_neg (by omega) (by omega)
    omega

-- The rows `a` and `b` of a table with `c` columns: `rect_mul_step` with
-- the order of the two as a case.
theorem product_next_row (a b c : Int) (hc : 0 <= c) :
    b <= a \/ a * c + c <= b * c := by
  by_cases h : b <= a
  . exact Or.inl h
  . have h1 : (a + 1) * c <= b * c := Int.mul_le_mul_of_nonneg_right (by omega) hc
    have h2 : (a + 1) * c = a * c + c := by rw [Int.add_mul, Int.one_mul]
    omega

theorem product_apart (a n c : Int) : (a + n) * c = a * c + n * c :=
  Int.add_mul a n c

-- `src/vc_join.rs` states a bound of a number that an `if` chose: a sum of
-- terms `e` that are 0 or more, each as often as on the side that has it
-- more often. Such a sum is no less than what either side gives, where a
-- difference counts as its first part.
theorem chosen_sum_grows (e m n r s : Int)
    (he : 0 <= e) (hmn : m <= n) (hrs : r <= s) : m * e + r <= n * e + s := by
  have h : m * e <= n * e := Int.mul_le_mul_of_nonneg_right hmn he
  omega

theorem chosen_multiple_at_most (x t n : Int) (hn : 0 <= n) (hx : x <= t) :
    x * n <= t * n :=
  Int.mul_le_mul_of_nonneg_right hx hn

theorem chosen_difference_at_most (x y t : Int) (hy : 0 <= y) (hx : x <= t) :
    x - y <= t := by
  omega

theorem chosen_at_most (x y v t : Int)
    (hx : x <= t) (hy : y <= t) (hv : v = x \/ v = y) : v <= t := by
  omega

-- `src/vc_walk.rs` states the result of `wrapping_add`, `wrapping_sub` and
-- `wrapping_mul` as the result over the integers `% 2^64`. This is what 64-bit
-- arithmetic gives, also for a difference below 0, as Lean's `%` is never
-- below 0 where the divisor is above it.
theorem wrapped_sum (a b : UInt64) :
    ((a + b).toNat : Int) = ((a.toNat : Int) + b.toNat) % 18446744073709551616 := by
  rw [UInt64.toNat_add]
  omega

theorem wrapped_difference (a b : UInt64) :
    ((a - b).toNat : Int) = ((a.toNat : Int) - b.toNat) % 18446744073709551616 := by
  have ha : a.toNat < 18446744073709551616 := a.toBitVec.isLt
  have hb : b.toNat < 18446744073709551616 := b.toBitVec.isLt
  rw [UInt64.toNat_sub]
  omega

theorem wrapped_product (a b : UInt64) :
    ((a * b).toNat : Int) = ((a.toNat : Int) * b.toNat) % 18446744073709551616 := by
  rw [UInt64.toNat_mul]
  omega

-- A sum or a product of such numbers is never less than what is left of it,
-- and a difference never more.
theorem wrapped_at_most (t : Int) (h : 0 <= t) : t % 18446744073709551616 <= t := by
  omega

theorem wrapped_at_least (x y : Int) (hx : x < 18446744073709551616) (hy : 0 <= y) :
    x - y <= (x - y) % 18446744073709551616 := by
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

-- `for i in 0..a.len do s := s + a[i] * b[i]` over bytes is added up by
-- blocks in a small type (`src/rust/plain/blocks.rs`). With no term above
-- `most`, no sum of a block of at most `long` terms is above `long * most`,
-- which the small type holds, so the additions in it need no check.
theorem block_sum_fits (xs : List Nat) (most long : Nat)
    (hx : forall x, x ∈ xs -> x <= most) (hl : xs.length <= long) :
    xs.sum <= long * most := by
  have h : xs.sum <= xs.length * most := by
    clear hl
    induction xs with
    | nil => simp
    | cons x xs ih =>
      have h1 := hx x (List.mem_cons_self ..)
      have h2 := ih (fun y hy => hx y (List.mem_cons_of_mem _ hy))
      simp only [List.sum_cons, List.length_cons, Nat.succ_mul]
      omega
  exact Nat.le_trans h (Nat.mul_le_mul_right most hl)

-- The sum `s` before a block and every sum in it are at most the sum after
-- it. So the check after each block fails exactly when one of the checks at
-- every term would have.
theorem block_sum_grows (s : Nat) (xs ys : List Nat) :
    s + xs.sum <= s + (xs ++ ys).sum := by
  induction xs with
  | nil => simp
  | cons x xs ih => simp only [List.cons_append, List.sum_cons]; omega

#print axioms zeros_len_nonneg
#print axioms fill_len_nonneg
#print axioms fin_index_in_bounds
#print axioms stencil_prev_in_bounds
#print axioms stencil_next_in_bounds
#print axioms dot_chunk_in_bounds
#print axioms nat_sub_one_no_underflow
#print axioms difference_stops_at_zero
#print axioms nat_add_one_no_overflow
#print axioms cholesky_square_size
#print axioms fft_len_positive
#print axioms rect_mul_step
#print axioms product_sign
#print axioms product_at_least_factor
#print axioms square_at_least_root
#print axioms product_next_row
#print axioms product_apart
#print axioms chosen_sum_grows
#print axioms chosen_multiple_at_most
#print axioms chosen_difference_at_most
#print axioms chosen_at_most
#print axioms wrapped_sum
#print axioms wrapped_difference
#print axioms wrapped_product
#print axioms wrapped_at_most
#print axioms wrapped_at_least
#print axioms rect_index_in_bounds
#print axioms window_place_in_bounds
#print axioms window_part_no_overflow
#print axioms window_difference_no_underflow
#print axioms window_row_in_bounds
#print axioms fold_places_differ
#print axioms block_sum_fits
#print axioms block_sum_grows
