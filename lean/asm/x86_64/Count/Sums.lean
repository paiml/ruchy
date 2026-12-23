import Kraken.X64.OmniSemantics

/-!
Sums, and how many of the first `n` values of a function are true.
-/

namespace Count

/-- `f 0 + f 1 + ... + f (n - 1)` -/
def sumN : Nat → (Nat → Nat) → Nat
  | 0, _ => 0
  | n + 1, f => sumN n f + f n

theorem sumN_congr {n : Nat} {f g : Nat → Nat} (h : ∀ i, i < n → f i = g i) :
    sumN n f = sumN n g := by
  induction n with
  | zero => rfl
  | succ n ih =>
    simp only [sumN]
    rw [ih (fun i hi => h i (by omega)), h n (by omega)]

theorem sumN_add (n : Nat) (f g : Nat → Nat) :
    sumN n (fun i => f i + g i) = sumN n f + sumN n g := by
  induction n with
  | zero => rfl
  | succ n ih => simp only [sumN, ih]; omega

theorem sumN_le {n b : Nat} {f : Nat → Nat} (h : ∀ i, i < n → f i ≤ b) :
    sumN n f ≤ n * b := by
  induction n with
  | zero => simp [sumN]
  | succ n ih =>
    have h1 := ih (fun i hi => h i (by omega))
    have h2 := h n (by omega)
    simp only [sumN, Nat.succ_mul]
    omega

theorem sumN_append (a b : Nat) (f : Nat → Nat) :
    sumN (a + b) f = sumN a f + sumN b (fun i => f (a + i)) := by
  induction b with
  | zero => simp [sumN]
  | succ b ih =>
    show sumN (a + b) f + f (a + b) = _
    rw [ih]; simp only [sumN, Nat.add_assoc]

theorem sumN_mul (a b : Nat) (f : Nat → Nat) :
    sumN a (fun k => sumN b (fun i => f (b * k + i))) = sumN (b * a) f := by
  induction a with
  | zero => simp [sumN]
  | succ a ih => simp only [sumN, ih, Nat.mul_succ, sumN_append]

theorem sumN_zero (n : Nat) : sumN n (fun _ => 0) = 0 := by
  induction n with
  | zero => rfl
  | succ n ih => simp only [sumN, ih]

/-- The order of two sums does not matter. -/
theorem sumN_comm (a b : Nat) (f : Nat → Nat → Nat) :
    sumN a (fun i => sumN b fun j => f i j) = sumN b (fun j => sumN a fun i => f i j) := by
  induction a with
  | zero => simp only [sumN, sumN_zero]
  | succ a ih => simp only [sumN, ih, sumN_add]

/-- How many of `f 0`, ..., `f (n - 1)` are true. -/
def cnt (f : Nat → Bool) (n : Nat) : Nat := sumN n fun i => (f i).toNat

theorem cnt_add (f : Nat → Bool) (a b : Nat) :
    cnt f (a + b) = cnt f a + cnt (fun i => f (a + i)) b :=
  sumN_append ..

theorem cnt_congr {f g : Nat → Bool} {n : Nat} (h : ∀ i, i < n → f i = g i) :
    cnt f n = cnt g n :=
  sumN_congr (fun i hi => by simp only [h i hi])

theorem cnt_le (f : Nat → Bool) (n : Nat) : cnt f n ≤ n := by
  have := sumN_le (n := n) (b := 1) (f := fun i => (f i).toNat) fun i _ => Bool.toNat_le _
  simpa [cnt] using this

/-- Values that are false do not count. -/
theorem cnt_below {f : Nat → Bool} {n m : Nat} (hn : n ≤ m)
    (h : ∀ i, n ≤ i → i < m → f i = false) : cnt f m = cnt f n := by
  obtain ⟨k, rfl⟩ := Nat.exists_eq_add_of_le hn
  rw [cnt_add, show cnt (fun i => f (n + i)) k = 0 from ?_, Nat.add_zero]
  rw [cnt, sumN_congr (g := fun _ => 0) fun i hi => by
    simp [h (n + i) (by omega) (by omega)]]
  exact sumN_zero k

/-- On the elements of a list, `cnt` is `List.count`. -/
theorem cnt_list (c : UInt8) (xs : List UInt8) (f : Nat → Bool)
    (h : ∀ i (hi : i < xs.length), f i = (xs[i] == c)) : cnt f xs.length = xs.count c := by
  induction xs generalizing f with
  | nil => rfl
  | cons x xs ih =>
    have h0 : f 0 = (x == c) := h 0 (by simp)
    have h1 := ih (fun i => f (1 + i)) (fun i hi => by
      have := h (1 + i) (by simp; omega)
      simpa [Nat.add_comm 1 i] using this)
    rw [List.length_cons, Nat.add_comm, cnt_add, h1, List.count_cons]
    simp only [cnt, sumN, h0]
    cases x == c <;> simp [Nat.add_comm]

/-- `popcnt` counts the bits that are set. -/
theorem toNat_cpop {w : Nat} (x : BitVec w) : x.cpop.toNat = cnt x.getLsbD w := by
  have h : ∀ n acc, x.cpopNatRec n acc = acc + cnt x.getLsbD n := by
    intro n
    induction n with
    | zero => intro acc; rfl
    | succ n ih =>
      intro acc
      rw [BitVec.cpopNatRec_succ, ih]
      show _ = acc + (cnt x.getLsbD n + (x.getLsbD n).toNat)
      omega
  rw [BitVec.toNat_cpop, h, Nat.zero_add]

end Count
