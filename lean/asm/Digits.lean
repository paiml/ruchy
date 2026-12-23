import RuchyParse
/-!
The sum over the digits of a block, as machine code finds it: six sums of plain
digits, one for each number of digits that must stand behind. Both processors
use these theorems.
-/
namespace Ruchy

/-- What a byte is worth as a digit; 0 for every other byte. -/
def value (b : BitVec 8) : Nat := b.toNat - 48

theorem worth_eq (b : BitVec 8) (xs : List (BitVec 8)) : worth b xs = value b * 10 ^ ahead xs := by
  simp only [worth, value]
  split
  · rfl
  · rename_i h; rw [Nat.sub_eq_zero_of_le (by omega), Nat.zero_mul]

/-- The sum of the digits among the first `n` bytes that have `k` or more digits
directly behind them. -/
def part (k : Nat) : Nat → List (BitVec 8) → Nat
  | n + 1, b :: xs => (if k ≤ ahead xs then value b else 0) + part k n xs
  | _, _ => 0

private theorem weights : ∀ e, e < 6 → 10 ^ e = 1 + 9 * (if 1 ≤ e then 1 else 0) + 90 * (if 2 ≤ e then 1 else 0) +
    900 * (if 3 ≤ e then 1 else 0) + 9000 * (if 4 ≤ e then 1 else 0) + 90000 * (if 5 ≤ e then 1 else 0) := by
  decide

private theorem one_digit (v e : Nat) (h : (if 6 ≤ e then v else 0) = 0) :
    v * 10 ^ e = v + 9 * (if 1 ≤ e then v else 0) + 90 * (if 2 ≤ e then v else 0) + 900 * (if 3 ≤ e then v else 0) +
      9000 * (if 4 ≤ e then v else 0) + 90000 * (if 5 ≤ e then v else 0) := by
  by_cases he : 6 ≤ e
  · rw [ite_eq_left he] at h; subst h; simp
  · have : ∀ k, (if k ≤ e then v else 0) = v * (if k ≤ e then 1 else 0) := by intro k; split <;> simp
    rw [weights e (by omega)]; simp only [this, Nat.mul_add, Nat.mul_one, Nat.mul_left_comm v]

/-- A block of a text by its six sums, if no digit but 0 has six digits or more
behind it. -/
theorem parse_block : ∀ (n : Nat) (xs : List (BitVec 8)), part 6 n xs = 0 →
    parse xs = part 0 n xs + 9 * part 1 n xs + 90 * part 2 n xs + 900 * part 3 n xs + 9000 * part 4 n xs +
      90000 * part 5 n xs + parse (xs.drop n)
  | 0, xs, _ => by simp [part]
  | n + 1, [], _ => by simp [part, parse]
  | n + 1, b :: xs, h => by
    simp only [part, Nat.add_eq_zero_iff] at h
    have h1 := one_digit (value b) (ahead xs) h.1
    have h2 := parse_block n xs h.2
    simp only [parse, worth_eq, part, List.drop_succ_cons, Nat.zero_le, ite_true, h1]
    omega

/-- Whether the byte at `i` of a text is a digit; behind the end there is none. -/
def digitAt (xs : List (BitVec 8)) (i : Nat) : Bool := match xs[i]? with
  | some b => 48 ≤ b.toNat
  | none => false

/-- One digit more behind a place: as many as before, and the next byte. -/
theorem ahead_succ : ∀ (k : Nat) (xs : List (BitVec 8)), k + 1 ≤ ahead xs ↔ k ≤ ahead xs ∧ digitAt xs k = true
  | k, [] => by simp [ahead, digitAt]
  | 0, b :: xs => by
    simp only [ahead, digitAt, List.getElem?_cons_zero, decide_eq_true_eq]
    split <;> simp [*]
  | k + 1, b :: xs => by
    have := ahead_succ k xs
    simp only [ahead, digitAt, List.getElem?_cons_succ] at *
    split
    · simp only [Nat.add_le_add_iff_right]; exact this
    · simp

/-- The parts add up over a cut. -/
theorem part_add (k m : Nat) : ∀ (n : Nat) (xs : List (BitVec 8)), part k (n + m) xs = part k n xs + part k m (xs.drop n)
  | 0, xs => by simp [part]
  | n + 1, [] => by cases m <;> simp [part]
  | n + 1, b :: xs => by
    rw [Nat.add_right_comm]; simp only [part, List.drop_succ_cons, part_add k m n xs, Nat.add_assoc]

end Ruchy
