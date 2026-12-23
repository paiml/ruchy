import Arm.Exec

/-!
Sums, and the number of bytes that equal a given one.
-/

namespace Count

open BitVec

theorem ite_t {α : Type} {p : Prop} [Decidable p] {a b : α} (h : p) :
    (if p then a else b) = a := by simp [h]

theorem ite_f {α : Type} {p : Prop} [Decidable p] {a b : α} (h : ¬ p) :
    (if p then a else b) = b := by simp [h]

/-! ### Sums and counts -/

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

/-- How many of the bytes `f 0`, ..., `f (n - 1)` equal `c`. -/
def cnt (c : BitVec 8) (f : Nat → BitVec 8) (n : Nat) : Nat :=
  sumN n (fun i => if f i = c then 1 else 0)

theorem cnt_add (c : BitVec 8) (f : Nat → BitVec 8) (a b : Nat) :
    cnt c f (a + b) = cnt c f a + cnt c (fun i => f (a + i)) b :=
  sumN_append ..

theorem cnt_congr {c : BitVec 8} {f g : Nat → BitVec 8} {n : Nat}
    (h : ∀ i, i < n → f i = g i) : cnt c f n = cnt c g n :=
  sumN_congr (fun i hi => by simp only [h i hi])

/-- On the elements of a list, `cnt` is `List.count`. -/
theorem cnt_list (c : BitVec 8) (xs : List (BitVec 8)) (f : Nat → BitVec 8)
    (h : ∀ i (hi : i < xs.length), f i = xs[i]) :
    cnt c f xs.length = xs.count c := by
  induction xs generalizing f with
  | nil => rfl
  | cons x xs ih =>
    have h0 : f 0 = x := h 0 (by simp)
    have h1 := ih (fun i => f (1 + i)) (fun i hi => by
      have := h (1 + i) (by simp; omega)
      simpa [Nat.add_comm 1 i] using this)
    rw [List.length_cons, Nat.add_comm, cnt_add, h1, List.count_cons]
    simp only [cnt, sumN, h0, beq_iff_eq]
    omega

end Count
