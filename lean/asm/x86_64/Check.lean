import SameAsRuchy

/-!
`check.sh` runs this file. It fails if the bytes in the files `count.bytes` and
`parse_simple.bytes` are not the bytes of the theorems, or if a theorem rests on an
axiom other than the three standard ones, and prints these axioms.
-/

open Lean

/-- The byte that two hexadecimal digits stand for. -/
def parseByte (word : String) : Option UInt8 := do
  guard (word.length = 2)
  let digits := "0123456789abcdef".toList
  let n ← word.toList.foldlM (init := 0) fun n c => do
    let d := digits.idxOf c
    guard (d < 16)
    return 16 * n + d
  return UInt8.ofNat n

#eval show IO Unit from do
  for (file, bytes) in [("count.bytes", Count.bytes), ("parse_simple.bytes", Parse.bytes)] do
    let words := (← IO.FS.lines file).toList.flatMap (·.splitOn " ")
    unless words.map parseByte = bytes.map some do
      throw <| IO.userError s!"{file} does not hold the bytes of the theorem"
    IO.println s!"{file} holds the {words.length} bytes of the theorem"

#eval show Elab.Command.CommandElabM Unit from do
  for theorem_ in [``Count.count_correct, ``Count.same_as_ruchy, ``Count.hypotheses_can_be_met,
      ``Parse.parse_correct, ``Parse.same_as_ruchy, ``Parse.hypotheses_can_be_met] do
    for a in ← collectAxioms theorem_ do
      unless [``propext, ``Classical.choice, ``Quot.sound].contains a do
        throwError "{theorem_} rests on {a}"

#print axioms Count.count_correct
#print axioms Count.same_as_ruchy
#print axioms Count.hypotheses_can_be_met
#print axioms Parse.parse_correct
#print axioms Parse.same_as_ruchy
#print axioms Parse.hypotheses_can_be_met
