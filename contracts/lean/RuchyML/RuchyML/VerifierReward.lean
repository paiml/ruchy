/-
  PV-RUCHY-ML-005: Deterministic Two-Mode RLVR Verifier Reward Soundness.
  Supports:
    - Synthesis mode (examples/yaml, rosetta-ruchy): [800..1000] when all gates pass, else 0.
    - Kernel-Optimization mode (Ruchy self-play): [500..1000] when all gates pass AND
      95% CI lower bound exceeds 1.02x (speedupLowBp > 10200), else 0.
  Pure Lean 4.37.1 core only (no external libraries).
-/

namespace Ruchy.ML.PV005

inductive VerifyMode where
  | synthesis
  | kernelOpt
  deriving DecidableEq, Repr

structure GateResult where
  parsed : Bool
  typeChecked : Bool
  sandboxOk : Bool
  parityOk : Bool
  leanOk : Bool
  timedOut : Bool
  deriving DecidableEq, Repr

def allGatesPassed (g : GateResult) : Bool :=
  g.parsed && g.typeChecked && g.sandboxOk && g.parityOk && g.leanOk && !g.timedOut

/-- Deterministic bounded integer reward in [0, 1000].
    `speedupLowBp` is the 95% CI lower bound in basis points (10000 = 1.00x, 10200 = 1.02x). -/
def scoreVerifier (mode : VerifyMode) (g : GateResult) (speedupLowBp perfBonus : Nat) : Nat :=
  if allGatesPassed g then
    match mode with
    | VerifyMode.synthesis => min (800 + perfBonus) 1000
    | VerifyMode.kernelOpt =>
        if 10200 < speedupLowBp then
          min (500 + perfBonus) 1000
        else
          0
  else
    0

theorem score_bounded (mode : VerifyMode) (g : GateResult) (lowBp b : Nat) :
    scoreVerifier mode g lowBp b ≤ 1000 := by
  unfold scoreVerifier
  cases h : allGatesPassed g
  · simp
  · simp only [↓reduceIte]
    cases mode with
    | synthesis => exact Nat.min_le_right (800 + b) 1000
    | kernelOpt =>
        by_cases hs : 10200 < lowBp
        · simp [hs, Nat.min_le_right]
        · simp [hs]

theorem timeout_zero_reward (mode : VerifyMode) (g : GateResult) (lowBp b : Nat)
    (h : g.timedOut = true) :
    scoreVerifier mode g lowBp b = 0 := by
  unfold scoreVerifier allGatesPassed
  simp [h]

theorem parity_fail_zero_reward (mode : VerifyMode) (g : GateResult) (lowBp b : Nat)
    (h : g.parityOk = false) :
    scoreVerifier mode g lowBp b = 0 := by
  unfold scoreVerifier allGatesPassed
  simp [h]

theorem lean_fail_zero_reward (mode : VerifyMode) (g : GateResult) (lowBp b : Nat)
    (h : g.leanOk = false) :
    scoreVerifier mode g lowBp b = 0 := by
  unfold scoreVerifier allGatesPassed
  simp [h]

theorem kernel_no_speedup_zero_reward (g : GateResult) (lowBp b : Nat)
    (h : lowBp ≤ 10200) :
    scoreVerifier VerifyMode.kernelOpt g lowBp b = 0 := by
  unfold scoreVerifier
  split
  · have hnot : ¬ (10200 < lowBp) := Nat.not_lt.mpr h
    simp [hnot]
  · rfl

end Ruchy.ML.PV005

#print axioms Ruchy.ML.PV005.score_bounded
#print axioms Ruchy.ML.PV005.timeout_zero_reward
#print axioms Ruchy.ML.PV005.parity_fail_zero_reward
#print axioms Ruchy.ML.PV005.lean_fail_zero_reward
#print axioms Ruchy.ML.PV005.kernel_no_speedup_zero_reward
