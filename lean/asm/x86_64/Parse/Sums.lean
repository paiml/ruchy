import Asm.Run
import Digits

/-!
The sums that the code makes, without the code: what the comparisons leave of a byte, the
six sums of a block, and four lanes of 64 bits as one number modulo 2^64.
-/

namespace Parse

open Kraken.X64 Asm Ruchy

/-! ### Bytes -/

/-- What `vpcmpgtb` with 48 and `vpandn` leave of `a`: `a` if `b` is a digit, else 0. -/
def ifDigit (b a : BitVec 8) : BitVec 8 := ~~~gt8 48#8 b &&& a

theorem ifDigit_eq {b : BitVec 8} (a : BitVec 8) (h : b.msb = false) :
    ifDigit b a = if 48 ≤ b.toNat then a else 0#8 := by
  have : ∀ b : BitVec 8, b.msb = false → gt8 48#8 b = if 48 ≤ b.toNat then 0#8 else 255#8 := by decide
  rw [ifDigit, this b h]
  split
  · rw [show ~~~0#8 = BitVec.allOnes 8 from rfl, BitVec.allOnes_and]
  · rw [show ~~~255#8 = 0#8 from rfl, BitVec.zero_and]

/-- Byte `i` of a text; 0 behind its end. -/
def at_ (ys : List (BitVec 8)) (i : Nat) : BitVec 8 := ys.getD i 0#8

theorem at_drop (ys : List (BitVec 8)) (o i : Nat) : at_ (ys.drop o) i = at_ ys (o + i) := by
  simp only [at_, List.getD_eq_getElem?_getD, List.getElem?_drop]

theorem digitAt_eq (ys : List (BitVec 8)) (i : Nat) : digitAt ys i = decide (48 ≤ (at_ ys i).toNat) := by
  simp only [digitAt, at_, List.getD_eq_getElem?_getD]
  cases ys[i]? <;> simp

/-- What byte `i` adds to sum number `k`: its value, if `k` or more digits follow it. -/
def adds (ys : List (BitVec 8)) (k i : Nat) : Nat :=
  if k ≤ ahead (ys.drop (i + 1)) then value (at_ ys i) else 0

theorem adds_le (ys : List (BitVec 8)) (k i : Nat) : adds ys k i ≤ value (at_ ys i) := by
  unfold adds; split <;> omega

theorem adds_lt (ys : List (BitVec 8)) (k i : Nat) : adds ys k i < 2 ^ 8 := by
  have := adds_le ys k i
  have := (at_ ys i).isLt
  unfold value at *; omega

/-- The first of the seven steps of a turn. -/
theorem adds_zero {ys : List (BitVec 8)} {i : Nat} (h : (at_ ys i).msb = false) :
    ifDigit (at_ ys i) (at_ ys i - 48#8) = .ofNat 8 (adds ys 0 i) := by
  have : ∀ b : BitVec 8, (if 48 ≤ b.toNat then b - 48#8 else 0#8) = .ofNat 8 (b.toNat - 48) := by decide
  rw [ifDigit_eq _ h, this]
  simp only [adds, Nat.zero_le, ite_true, value]

/-- The others: one digit more must follow. -/
theorem adds_succ {ys : List (BitVec 8)} {k i : Nat} (h : (at_ ys (k + 1 + i)).msb = false) :
    ifDigit (at_ ys (k + 1 + i)) (.ofNat 8 (adds ys k i)) = .ofNat 8 (adds ys (k + 1) i) := by
  have e := ahead_succ k (ys.drop (i + 1))
  rw [digitAt_eq, at_drop, show i + 1 + k = k + 1 + i by omega, decide_eq_true_eq] at e
  rw [ifDigit_eq _ h]
  simp only [adds, e]
  by_cases h1 : k ≤ ahead (ys.drop (i + 1)) <;> by_cases h2 : 48 ≤ (at_ ys (k + 1 + i)).toNat <;>
    simp [h1, h2]

/-- The sum number `k` of a block. -/
theorem part_eq (k : Nat) : ∀ (n : Nat) (ys : List (BitVec 8)), part k n ys = sumN n (adds ys k)
  | 0, _ => rfl
  | n + 1, [] => by
    rw [sumN_congr (g := fun _ => 0) fun i _ => by simp [adds, at_, value], sumN_zero]; rfl
  | n + 1, y :: ys => by
    rw [Nat.add_comm n 1, sumN_append, Nat.add_comm 1 n, part, part_eq k n ys]
    congr 1
    · simp [sumN, adds, at_]
    · exact sumN_congr fun i _ => by simp [adds, at_, Nat.add_comm 1 i]

/-! ### Four lanes as one number -/

/-- The sum of the four lanes of 64 bits. -/
def tot (x : BitVec 512) : BitVec 64 := x.lane 64 0 + x.lane 64 1 + x.lane 64 2 + x.lane 64 3

theorem tot_zero : tot 0#512 = 0#64 := by simp only [tot, lane_zero]; rfl

theorem tot_add {x y z : BitVec 512} (h : ∀ i, i < 4 → z.lane 64 i = x.lane 64 i + y.lane 64 i) :
    tot z = tot x + tot y := by
  simp only [tot, h 0 (by decide), h 1 (by decide), h 2 (by decide), h 3 (by decide)]
  ac_rfl

theorem shl3 (x : BitVec 64) : x <<< 3 = 8#64 * x := by
  rw [BitVec.shiftLeft_eq_mul_twoPow, BitVec.mul_comm]; rfl

theorem tot_shl {x z : BitVec 512} (h : ∀ i, i < 4 → z.lane 64 i = x.lane 64 i <<< 3) :
    tot z = 8#64 * tot x := by
  simp only [tot, h 0 (by decide), h 1 (by decide), h 2 (by decide), h 3 (by decide), shl3,
    BitVec.mul_add]

/-- After `vpsadbw` the four lanes together are the sum of the 32 bytes. -/
theorem tot_bytes {x y : BitVec 512} {f : Nat → Nat}
    (h : ∀ i, i < 4 → (y.lane 64 i).toNat = sumN 8 fun j => (x.lane 8 (8 * i + j)).toNat)
    (hf : ∀ i, i < 32 → (x.lane 8 i).toNat = f i) : tot y = .ofNat 64 (sumN 32 f) := by
  have e : ∀ i, i < 4 → y.lane 64 i = .ofNat 64 (sumN 8 fun j => f (8 * i + j)) := fun i hi =>
    eq_ofNat ((h i hi).trans (sumN_congr fun j hj => hf _ (by omega)))
  rw [show (32 : Nat) = 8 * 4 from rfl, ← sumN_mul 4 8 f]
  simp only [tot, e 0 (by decide), e 1 (by decide), e 2 (by decide), e 3 (by decide),
    ← BitVec.ofNat_add]
  rw [show ∀ g, sumN 4 g = g 0 + g 1 + g 2 + g 3 from fun g => by simp only [sumN, Nat.zero_add]]

/-! ### The six sums -/

/-- What the registers `ymm0` to `ymm5` stand for. -/
def six (q : RegMm → BitVec 512) : BitVec 64 :=
  tot (q .mm0) + 9#64 * tot (q .mm1) + 90#64 * tot (q .mm2) + 900#64 * tot (q .mm3) +
    9000#64 * tot (q .mm4) + 90000#64 * tot (q .mm5)

/-- A block in the six sums is a block less in the text. -/
theorem six_block {q r : RegMm → BitVec 512} {ys : List (BitVec 8)} (h6 : part 6 32 ys = 0)
    (h0 : tot (r .mm0) = tot (q .mm0) + .ofNat 64 (part 0 32 ys))
    (h1 : tot (r .mm1) = tot (q .mm1) + .ofNat 64 (part 1 32 ys))
    (h2 : tot (r .mm2) = tot (q .mm2) + .ofNat 64 (part 2 32 ys))
    (h3 : tot (r .mm3) = tot (q .mm3) + .ofNat 64 (part 3 32 ys))
    (h4 : tot (r .mm4) = tot (q .mm4) + .ofNat 64 (part 4 32 ys))
    (h5 : tot (r .mm5) = tot (q .mm5) + .ofNat 64 (part 5 32 ys)) :
    six r + .ofNat 64 (parse (ys.drop 32)) = six q + .ofNat 64 (parse ys) := by
  rw [parse_block 32 ys h6]
  simp only [six, h0, h1, h2, h3, h4, h5, BitVec.ofNat_add, BitVec.ofNat_mul, BitVec.mul_add]
  ac_rfl

/-- One byte in the number `f` that it is in: a digit. -/
theorem digit_step {b : BitVec 8} {ys : List (BitVec 8)} (f : BitVec 64) (h : 48 ≤ b.toNat) :
    f * .ofNat 64 (10 ^ ahead (b :: ys)) + .ofNat 64 (parse (b :: ys)) =
      (.ofNat 64 (b.toNat - 48) + (f + f * 4#64) * 2#64) * .ofNat 64 (10 ^ ahead ys) +
        .ofNat 64 (parse ys) := by
  simp only [ahead, parse, worth, h, ite_true, Nat.pow_succ, BitVec.ofNat_add, BitVec.ofNat_mul]
  generalize BitVec.ofNat 64 (10 ^ ahead ys) = p
  generalize BitVec.ofNat 64 (b.toNat - 48) = d
  generalize BitVec.ofNat 64 (parse ys) = r
  grind

/-- Any other byte ends the number. -/
theorem other_step {b : BitVec 8} {ys : List (BitVec 8)} (h : ¬ 48 ≤ b.toNat) :
    ahead (b :: ys) = 0 ∧ parse (b :: ys) = parse ys := by
  simp only [ahead, parse, worth, h, ite_false, Nat.zero_add, and_self]

/-- The sums put together: ten times each, from `ymm5` down, and nine times the last. -/
theorem six_eq (q : RegMm → BitVec 512) {y4 y3 y2 y1 e y0 : BitVec 64}
    (h4 : y4 = tot (q .mm4) + (8#64 * tot (q .mm5) + (tot (q .mm5) + tot (q .mm5))))
    (h3 : y3 = tot (q .mm3) + (8#64 * y4 + (y4 + y4)))
    (h2 : y2 = tot (q .mm2) + (8#64 * y3 + (y3 + y3)))
    (h1 : y1 = tot (q .mm1) + (8#64 * y2 + (y2 + y2)))
    (he : e = 8#64 * y1 + y1) (h0 : y0 = tot (q .mm0) + e) : y0 = six q := by
  unfold six
  grind

end Parse
