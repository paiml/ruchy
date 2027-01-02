/-
  PV-RUCHY-ML-004: GPU Tile-Index Safety & Proof-Gated Bounds Elision.
  Bounds checks in PTX/WGSL are elided strictly when Lean discharges exact tile
  coverage and emits a verified ProofReceipt (fail-closed otherwise).
  Pure Lean 4.37.1 core only (no external libraries).
-/

namespace Ruchy.ML.PV004

structure TileLaunch where
  gridBlocks : Nat
  tileDim : Nat
  totalLen : Nat
  hExactCover : gridBlocks * tileDim = totalLen

def flatIndex (tileDim blockIdx threadIdx : Nat) : Nat :=
  blockIdx * tileDim + threadIdx

/-- Safe bounds-check elision: if launch covers totalLen cleanly, every thread index is in-bounds. -/
theorem thread_index_in_bounds (L : TileLaunch) (blockIdx threadIdx : Nat)
    (hBlock : blockIdx < L.gridBlocks)
    (hThread : threadIdx < L.tileDim) :
    flatIndex L.tileDim blockIdx threadIdx < L.totalLen := by
  unfold flatIndex
  rw [← L.hExactCover]
  have h1 : blockIdx + 1 ≤ L.gridBlocks := hBlock
  have h2 : (blockIdx + 1) * L.tileDim ≤ L.gridBlocks * L.tileDim :=
    Nat.mul_le_mul_right L.tileDim h1
  have h3 : blockIdx * L.tileDim + threadIdx < (blockIdx + 1) * L.tileDim := by
    rw [Nat.add_mul, Nat.one_mul]
    exact Nat.add_lt_add_left hThread (blockIdx * L.tileDim)
  exact Nat.lt_of_lt_of_le h3 h2

structure ProofReceipt where
  leanExitZero : Bool
  zeroIncomplete : Bool
  zeroMathlib : Bool
  irHashMatches : Bool
  deriving DecidableEq, Repr

def allowBoundsElision (r : ProofReceipt) : Bool :=
  r.leanExitZero && r.zeroIncomplete && r.zeroMathlib && r.irHashMatches

/-- Fail-closed gate: any missing receipt property strictly forbids bounds elision. -/
theorem elision_requires_verified_receipt (r : ProofReceipt)
    (h : allowBoundsElision r = true) :
    r.leanExitZero = true ∧ r.zeroIncomplete = true ∧
    r.zeroMathlib = true ∧ r.irHashMatches = true := by
  unfold allowBoundsElision at h
  simp [Bool.and_eq_true] at h
  exact ⟨h.1.1.1, h.1.1.2, h.1.2, h.2⟩

end Ruchy.ML.PV004

#print axioms Ruchy.ML.PV004.thread_index_in_bounds
#print axioms Ruchy.ML.PV004.elision_requires_verified_receipt
