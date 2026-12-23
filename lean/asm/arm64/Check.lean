import SameAsRuchy

/-!
`check.sh` runs this file. It fails if the words in the file `count.words` are not
the words of the theorem, or if a theorem rests on an axiom other than the three
standard ones, and prints these axioms.
-/

open Lean

/-- The word that a line of eight hexadecimal digits stands for. -/
def parseWord (line : String) : Option (BitVec 32) := do
  guard (line.length = 8)
  let digits := "0123456789abcdef".toList
  let n ← line.toList.foldlM (init := 0) fun n c => do
    let d := digits.idxOf c
    guard (d < 16)
    return 16 * n + d
  return BitVec.ofNat 32 n

#eval show IO Unit from do
  let lines := (← IO.FS.lines "count.words").toList
  unless lines.map parseWord = Count.words.map some do
    throw <| IO.userError "count.words does not hold the words of the theorem"
  IO.println s!"count.words holds the {lines.length} words of the theorem"

#eval show Elab.Command.CommandElabM Unit from do
  for theorem_ in [``Count.count_correct, ``Count.same_as_ruchy, ``Count.hypotheses_can_be_met] do
    for a in ← collectAxioms theorem_ do
      unless [``propext, ``Classical.choice, ``Quot.sound].contains a do
        throwError "{theorem_} rests on {a}"

#print axioms Count.count_correct
#print axioms Count.same_as_ruchy
#print axioms Count.hypotheses_can_be_met
