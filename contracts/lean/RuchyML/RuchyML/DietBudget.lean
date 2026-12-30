/-
  PV-RUCHY-ML-001: Diet Budget Enforcement (Modernized to live paiml/ruchy v5.21+).
  Matches `tests/deps.rs` (Cargo.lock == 6, third-party crates == 0, per-file <= 2000 LOC,
  total src/ LOC < 72000). Pure Lean 4.37.1 core only (no external libraries).
-/

namespace Ruchy.ML.PV001

structure RepoMetrics where
  cargoLockPackages : Nat
  maxFileLoc : Nat
  totalSrcLoc : Nat
  thirdPartyCrates : Nat
  deriving DecidableEq, Repr

def DietCompliant (m : RepoMetrics) : Prop :=
  m.cargoLockPackages = 6 ∧
  m.maxFileLoc ≤ 2000 ∧
  m.totalSrcLoc < 72000 ∧
  m.thirdPartyCrates = 0

def checkDiet (m : RepoMetrics) : Bool :=
  decide (m.cargoLockPackages = 6) &&
  decide (m.maxFileLoc ≤ 2000) &&
  decide (m.totalSrcLoc < 72000) &&
  decide (m.thirdPartyCrates = 0)

theorem checkDiet_iff (m : RepoMetrics) :
    checkDiet m = true ↔ DietCompliant m := by
  unfold checkDiet DietCompliant
  simp [Bool.and_eq_true, and_assoc]

theorem extra_crate_rejected (m : RepoMetrics) (h : 6 < m.cargoLockPackages) :
    checkDiet m = false := by
  unfold checkDiet
  have hne : m.cargoLockPackages ≠ 6 := Nat.ne_of_gt h
  simp [hne]

theorem third_party_rejected (m : RepoMetrics) (h : 0 < m.thirdPartyCrates) :
    checkDiet m = false := by
  unfold checkDiet
  have hne : m.thirdPartyCrates ≠ 0 := Nat.ne_of_gt h
  simp [hne]

theorem file_loc_overflow_rejected (m : RepoMetrics) (h : 2000 < m.maxFileLoc) :
    checkDiet m = false := by
  unfold checkDiet
  have hnot : ¬ (m.maxFileLoc ≤ 2000) := Nat.not_le.mpr h
  simp [hnot]

theorem total_loc_overflow_rejected (m : RepoMetrics) (h : 72000 ≤ m.totalSrcLoc) :
    checkDiet m = false := by
  unfold checkDiet
  have hnot : ¬ (m.totalSrcLoc < 72000) := Nat.not_lt.mpr h
  simp [hnot]

end Ruchy.ML.PV001

#print axioms Ruchy.ML.PV001.checkDiet_iff
#print axioms Ruchy.ML.PV001.extra_crate_rejected
#print axioms Ruchy.ML.PV001.third_party_rejected
#print axioms Ruchy.ML.PV001.file_loc_overflow_rejected
#print axioms Ruchy.ML.PV001.total_loc_overflow_rejected
