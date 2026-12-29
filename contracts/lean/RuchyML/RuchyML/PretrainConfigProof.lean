/-
  PV-RUCHY-ML-002: Pre-Training Mixture Conservation, Tensor-Core Vocab Alignment,
  and WSD Schedule Soundness. Zero Mathlib, pure Lean 4.37.1 core.
-/

namespace Ruchy.ML.PV002

def sumBps : List Nat → Nat
  | [] => 0
  | w :: ws => w + sumBps ws

def alignVocab128 (baseVocab : Nat) : Nat :=
  ((baseVocab + 127) / 128) * 128

def ValidStage (weightsBps : List Nat) : Prop :=
  sumBps weightsBps = 10000

structure WsdSchedule where
  warmupSteps : Nat
  decaySteps : Nat
  totalSteps : Nat
  deriving DecidableEq, Repr

def ValidWsdSchedule (s : WsdSchedule) : Prop :=
  0 < s.totalSteps ∧ s.warmupSteps + s.decaySteps ≤ s.totalSteps

def plateauSteps (s : WsdSchedule) : Nat :=
  s.totalSteps - (s.warmupSteps + s.decaySteps)

theorem alignVocab128_multiple (v : Nat) :
    alignVocab128 v % 128 = 0 := by
  unfold alignVocab128
  exact Nat.mul_mod_left ((v + 127) / 128) 128

theorem alignVocab128_ge (v : Nat) :
    v ≤ alignVocab128 v := by
  unfold alignVocab128
  have hdiv : 128 * ((v + 127) / 128) + (v + 127) % 128 = v + 127 :=
    Nat.div_add_mod (v + 127) 128
  have hmod : (v + 127) % 128 < 128 := Nat.mod_lt (v + 127) (by decide : 0 < 128)
  omega

theorem wsd_plateau_exact (s : WsdSchedule) (h : ValidWsdSchedule s) :
    s.warmupSteps + plateauSteps s + s.decaySteps = s.totalSteps := by
  unfold ValidWsdSchedule at h
  unfold plateauSteps
  omega

theorem example_foundation_stage_valid :
    ValidStage [5500, 2500, 1500, 500] := by
  unfold ValidStage sumBps
  rfl

end Ruchy.ML.PV002

#print axioms Ruchy.ML.PV002.alignVocab128_multiple
#print axioms Ruchy.ML.PV002.alignVocab128_ge
#print axioms Ruchy.ML.PV002.wsd_plateau_exact
#print axioms Ruchy.ML.PV002.example_foundation_stage_valid
