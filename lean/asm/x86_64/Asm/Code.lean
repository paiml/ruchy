import Asm.Machine

/-!
A piece of code: its bytes, and the instructions that they decode to.
-/

namespace Asm

open Kraken.X64

/-- The memory operand `[b + d]`. -/
abbrev ptr (b : Reg64) (d : Int64) : AddrExpr :=
  { base := some (.reg b), idx := none, disp := .int64 d }

/-- The memory operand `[b + w * i + d]`, where `w` is 1, 2, 4 or 8 bytes. -/
abbrev scaled (b i : Reg64) (w : Width) (d : Int64) : AddrExpr :=
  { base := some (.reg b), idx := some { reg := i, scale := w }, disp := .int64 d }

/-- The memory operand `[b + i + d]`. -/
abbrev ptr2 (b i : Reg64) (d : Int64) : AddrExpr := scaled b i .W8 d

/-- The code from its byte `k` on, and whatever `r` says after the end. -/
def codeFrom (bytes : List UInt8) (k : Nat) (r : Nat → UInt8) (i : Nat) : UInt8 :=
  bytes.getD (k + i) (r i)

/-- A piece of code. -/
structure Code where
  bytes : List UInt8
  /-- Where each instruction begins, and what it is. -/
  listing : List (Nat × Decoded)
  /-- The bytes decode to the listing, whatever follows them. -/
  decodes : listing.map (fun e r => decode (codeFrom bytes e.1 r)) = listing.map fun e _ => some e.2

/-- Closes a goal `a = b` where the kernel finds by computation that both sides are the
same. -/
elab "kernel_rfl" : tactic => do
  let goal ← Lean.Elab.Tactic.getMainGoal
  let some (α, a, _) := (← goal.getType).eq? | throwError "kernel_rfl: not an equality"
  let u ← Lean.Meta.getLevel α
  goal.assign (Lean.mkApp2 (.const ``Eq.refl [u]) α a)

theorem Code.decode_listing {K : Code} {k : Nat} {d : Decoded} (h : (k, d) ∈ K.listing)
    (r : Nat → UInt8) : decode (codeFrom K.bytes k r) = some d :=
  congrFun (List.map_eq_map_iff.mp K.decodes (k, d) h) r

end Asm
