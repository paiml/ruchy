//! The obligations as Lean theorems: that they are the places `prove`
//! lists, and that Lean proves only what cannot fault.
//!
//! The tests that run Lean are ignored unless asked for: they need the
//! variable `RUCHY_LEAN` to name the binary of the pinned Lean.

use ruchy::check::check;
use ruchy::ir::{Module, Op};
use ruchy::lower::lower;
use ruchy::oblige::{all, of, Kind, Status};
use ruchy::parse::parse;
use ruchy::rust::{emit, emit_proven};
use ruchy::vc::{file, goals, mark, weakened, Weak, LEAN_VERSION};
use ruchy::vm::{run_with, Engine};
use std::process::Command;

fn module(src: &str) -> Module {
    let prog = parse(src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    let checked = check(&prog).unwrap_or_else(|e| panic!("check: {e}\n{src}"));
    lower(&checked)
}

/// A program, and for each place of it that can fault, in the order of
/// `prove`, whether Lean must prove it (`P`) or must not (`C`).
const CASES: &[(&str, &str)] = &[
    // The planted faults of the specification: none may be proven.
    (
        "def f (a : Int) : Int := a + 1\n\
         def main : Int := f 9223372036854775807\n",
        "C",
    ),
    (
        "def f (v : Vec Int 3) (i : Nat) : Int := v[i]\n\
         def main : Int := f [1, 2, 3] 3\n",
        "C",
    ),
    (
        "def f (a : Int) (b : Int) : Int := a / b\n\
         def main : Int := f (0 - 9223372036854775807 - 1) (0 - 1)\n",
        "CPPP",
    ),
    (
        "def f (a : Int) (b : Int) : Int := a % b\n\
         def main : Int := f (0 - 9223372036854775807 - 1) (0 - 1)\n",
        "CPPP",
    ),
    (
        "def f (a : Int) : Int := -a\n\
         def main : Int := f (0 - 9223372036854775807 - 1)\n",
        "CPP",
    ),
    ("def main : Int := 9223372036854775807 + 1\n", "C"),
    ("def main : Int := 1 / 0\n", "C"),
    (
        "def f (a : Nat) (b : Nat) : Nat := a - b\n\
         def main : Nat := f 1 2\n",
        "C",
    ),
    (
        "def f (a : Int) (b : Int) : Int := a * b\n\
         def main : Int := f 4611686018427387904 2\n",
        "C",
    ),
    // A `requires` is known in the body.
    (
        "def f (a : Int) : Int requires a < 100 := a + 1\n\
         def main : Int := f 5\n",
        "P",
    ),
    (
        "def f (a : Int) (b : Int) : Int requires b > 0 := a / b\n\
         def main : Int := f 7 2\n",
        "P",
    ),
    // Not zero is not enough for an `Int`: the least one over -1.
    (
        "def f (a : Int) (b : Int) : Int requires b != 0 := a / b\n\
         def main : Int := f (0 - 9223372036854775807 - 1) (0 - 1)\n",
        "CPPP",
    ),
    (
        "def f (a : Nat) (b : Nat) : Nat requires b != 0 := a / b\n\
         def main : Nat := f 7 2\n",
        "P",
    ),
    (
        "def f (a : Int) : Int requires a > 0 - 5 := -a\n\
         def main : Int := f 3\n",
        "PP",
    ),
    (
        "def f (a : Int) : Int requires a >= 0 requires a < 1000 := a * 2\n\
         def main : Int := f 3\n",
        "P",
    ),
    // The places of a contract itself: a `requires` knows those before
    // it, an `ensures` knows nothing.
    (
        "def f (a : Int) : Int requires a < 10 requires a + 1 > 0 ensures result - 1 > 0 := a\n\
         def main : Int := f 5\n",
        "PC",
    ),
    (
        "def f (a : Int) : Int requires a + 1 > 0 := a\n\
         def main : Int := f 9223372036854775807\n",
        "C",
    ),
    // What a condition says holds in its branch, and only there.
    (
        "def f (v : Vec Int 3) (i : Nat) : Int := if i < v.len then v[i] else 0\n\
         def main : Int := f [1, 2, 3] 3\n",
        "P",
    ),
    (
        "def f (v : Vec Int 3) (i : Nat) : Int := if i >= v.len then 0 else v[i]\n\
         def main : Int := f [1, 2, 3] 3\n",
        "P",
    ),
    (
        "def f (v : Vec Int 3) (i : Nat) : Int :=\n  \
           let mut s := 0\n  \
           if i < v.len then\n    \
             s := v[i]\n  \
           v[i] + s\n\
         def main : Int := f [1, 2, 3] 7\n",
        "PCC",
    ),
    (
        "def f (a : Nat) (b : Nat) : Nat := if a >= b then a - b else 0\n\
         def main : Nat := f 1 2\n",
        "P",
    ),
    // After an `if`, a value is what one of the branches left.
    (
        "def f (c : Bool) : Int :=\n  \
           let v := [1, 2, 3]\n  \
           let x := if c then 1 else 2\n  \
           v[x]\n\
         def main : Int := f true\n",
        "P",
    ),
    (
        "def f (c : Bool) : Int :=\n  \
           let v := [1, 2, 3]\n  \
           let x := if c then 1 else 3\n  \
           v[x]\n\
         def main : Int := f false\n",
        "C",
    ),
    // What a loop writes is not known in it or after it.
    (
        "def f (v : Vec Int 3) : Int :=\n  \
           let mut i := 0\n  \
           while i < 10 do\n    \
             i := i + 1\n  \
           v[i]\n\
         def main : Int := f [1, 2, 3]\n",
        "PC",
    ),
    (
        "def f (v : Vec Int 3) : Int :=\n  \
           let mut i := 0\n  \
           let mut s := 0\n  \
           while i < 10 do\n    \
             s := v[i]\n    \
             i := i + 1\n  \
           s\n\
         def main : Int := f [1, 2, 3]\n",
        "CP",
    ),
    // The counter of a `for` is below the high bound only while the
    // body leaves the bound alone.
    (
        "def f (n : Nat) : f64 :=\n  \
           let mut xs := zeros n\n  \
           for i in 0..n do\n    \
             xs[i] := 1.0\n  \
           if n > 0 then xs[0] else 0.0\n\
         def main : f64 := f 4\n",
        "PP",
    ),
    (
        "def f (v : Vec Int ?) : Int :=\n  \
           let mut n := 3\n  \
           let mut s := 0\n  \
           for i in 0..n do\n    \
             if n < 6 then\n      \
               n := n + 1\n    \
             s := v[i]\n  \
           s\n\
         def main : Int := f [1, 2, 3]\n",
        "PC",
    ),
    (
        "def main : Int :=\n  \
           let v := [1, 2, 3]\n  \
           let mut n := 3\n  \
           let mut s := 0\n  \
           for i in 0..n do\n    \
             n := 2\n    \
             s := v[i]\n  \
           s\n",
        "P",
    ),
    // A vector keeps its length in a loop only when the loop does no
    // more than replace its elements.
    (
        "def main : f64 :=\n  \
           let mut xs := zeros 4\n  \
           for i in 0..4 do\n    \
             xs[i] := 1.0\n    \
             xs := zeros 2\n  \
           xs[0]\n",
        "CC",
    ),
    (
        "def main : f64 :=\n  \
           let mut xs := zeros 4\n  \
           for i in 0..4 do\n    \
             xs[i] := 1.0\n  \
           xs[3]\n",
        "PP",
    ),
    // `fill n v` has length `n`, as `zeros n` has.
    (
        "def main : Nat :=\n  \
           let mut ix := fill 4 0\n  \
           for i in 0..4 do\n    \
             ix[i] := 7\n  \
           ix[3]\n",
        "PP",
    ),
    ("def main : Nat :=\n  let ix := fill 4 0\n  ix[4]\n", "C"),
    // A `Fin n` is below the length of each `Vec T n`: the index by
    // one read from a vector is proven from its type, and `fin a i`
    // has the obligation an index has.
    (
        "def gather (d : Vec f64 n) (ix : Vec (Fin n) m) : f64 :=\n  \
           let mut t := 0.0\n  \
           for i in 0..ix.len do\n    \
             t := t + d[ix[i]]\n  \
           t\n\
         def main : f64 :=\n  \
           let d := [1.0, 2.0, 3.0]\n  \
           let ix := [fin d 2, fin d 0]\n  \
           gather d ix\n",
        "PPPP",
    ),
    // Not of a vector of another size, by name or by number.
    (
        "def other (d : Vec f64 n) (e : Vec f64 m) (i : Fin n) : f64 := e[i]\n\
         def main : f64 :=\n  \
           let a := [1.0, 2.0]\n  \
           other a [1.0, 2.0, 3.0] (fin a 1)\n",
        "CP",
    ),
    (
        "def short (d : Vec f64 2) (i : Fin 3) : f64 := d[i]\n\
         def main : f64 :=\n  \
           let a := [1.0, 2.0, 3.0]\n  \
           short [1.0, 2.0] (fin a 2)\n",
        "CP",
    ),
    // A smaller size is enough, and `nat` keeps what is known.
    (
        "def long (d : Vec f64 4) (i : Fin 3) : f64 := d[nat i]\n\
         def main : f64 := long [1.0, 2.0, 3.0, 4.0] (fin [0, 0, 0] 0)\n",
        "PP",
    ),
    // Numbers alone, none below zero: Lean must still read them as
    // integers. Read as natural numbers, `0 - 4` is 0, the product is 0
    // and "fits" is proven of a product that does not fit. Found by
    // `tests/fuzz.rs`, seed 38.
    (
        "def main : Int := (0 - 4 - 15185002500) * (0 - 3037000500)\n",
        "PPPC",
    ),
    // The same of a natural number: `2 - 3` does not fit, and is not 0.
    (
        "def main : f64 :=\n  \
           let a : Nat := 2\n  \
           let d := [1.0]\n  \
           d[a - 3]\n",
        "CP",
    ),
    // A write through a place is proven as a read is.
    (
        "def set (d : Vec f64 n) (i : Fin n) : Vec f64 n :=\n  \
           let mut e := d\n  \
           e[i] := 9.0\n  \
           e\n\
         def main : Vec f64 2 :=\n  \
           let a := [1.0, 2.0]\n  \
           set a (fin a 1)\n",
        "PP",
    ),
    // `fin` of a number that is not known to be a place is checked.
    (
        "def place (d : Vec f64 n) (i : Nat) : Fin n := fin d i\n\
         def main : Nat := nat (place [1.0, 2.0] 2)\n",
        "C",
    ),
    // The length a type states is the length of the vector: two
    // vectors of one size name are as long as each other, a vector of
    // another name is not known to be, and a literal size is a number.
    (
        "def pick (d : Vec f64 n) (e : Vec f64 n) (i : Nat) : f64 :=\n  \
           if i < e.len then d[i] else 0.0\n\
         def main : f64 := pick [1.0, 2.0] [3.0, 4.0] 1\n",
        "P",
    ),
    (
        "def pick (d : Vec f64 n) (e : Vec f64 m) (i : Nat) : f64 :=\n  \
           if i < e.len then d[i] else 0.0\n\
         def main : f64 := pick [1.0, 2.0] [3.0, 4.0, 5.0] 2\n",
        "C",
    ),
    (
        "def third (d : Vec f64 3) (i : Nat) : f64 :=\n  \
           if i < 3 then d[i] else d[3]\n\
         def main : f64 := third [1.0, 2.0, 3.0] 2\n",
        "PC",
    ),
    // A vector of a named size that a loop writes keeps the size.
    (
        "def total_of (d : Vec f64 n) (e : Vec f64 n) : f64 :=\n  \
           let mut w := e\n  \
           let mut s := 0.0\n  \
           for i in 0..d.len do\n    \
             w := d\n    \
             s := s + w[i]\n  \
           s\n\
         def main : f64 := total_of [1.0, 2.0] [3.0, 4.0]\n",
        "P",
    ),
    // The remainder by a literal is below it, and not below zero only
    // when the dividend is not.
    (
        "def f (i : Nat) : Int :=\n  \
           let v := [1, 2, 3]\n  \
           v[i % 3]\n\
         def main : Int := f 7\n",
        "PP",
    ),
    (
        "def f (i : Int) : Int := 9223372036854775805 + i % 3\n\
         def main : Int := f 2\n",
        "PP",
    ),
    (
        "def f (i : Int) : Int := 9223372036854775806 + i % 3\n\
         def main : Int := f 2\n",
        "PC",
    ),
    (
        "def f (i : Int) : Int := i % 3 - 9223372036854775806\n\
         def main : Int := f (0 - 2)\n",
        "PPP",
    ),
    (
        "def f (i : Int) : Int := i % 3 - 9223372036854775807\n\
         def main : Int := f (0 - 2)\n",
        "PCP",
    ),
    // What a call gives is any value of its type.
    (
        "def g (i : Nat) : Nat := i\n\
         def f (v : Vec Int 3) : Int := v[g 5]\n\
         def main : Int := f [1, 2, 3]\n",
        "C",
    ),
    // A product of two unknowns. The row `i` of a table with `d` rows of
    // `d` elements ends before the table does, and `i * d` fits where
    // `d * d` did.
    (
        "def f (d : Nat) : Nat :=\n  \
           let mut a := fill (d * d) 0\n  \
           for i in 0..d do\n    \
             for j in 0..i + 1 do\n      \
               a[i * d + j] := 7\n  \
           if a.len > 0 then a[0] else 0\n\
         def main : Nat := f 3\n",
        "CPPPPP",
    ),
    // One row too many, and one column.
    (
        "def f (d : Nat) : Nat :=\n  \
           let mut a := fill (d * d) 0\n  \
           for i in 0..d + 1 do\n    \
             for j in 0..i + 1 do\n      \
               a[i * d + j] := 7\n  \
           if a.len > 0 then a[0] else 0\n\
         def main : Nat := f 3\n",
        "CCPCCCP",
    ),
    (
        "def f (d : Nat) : Nat :=\n  \
           let mut a := fill (d * d) 0\n  \
           for i in 0..d do\n    \
             for j in 0..i + 2 do\n      \
               a[i * d + j] := 7\n  \
           if a.len > 0 then a[0] else 0\n\
         def main : Nat := f 3\n",
        "CCPPCP",
    ),
    // Two rows at a time, each factor on either side.
    (
        "def f (x : Vec Nat n) (m : Nat) (d : Nat) : Nat requires x.len == m * d :=\n  \
           let mut s := 0\n  \
           for h in 0..m / 2 do\n    \
             let r := (h * 2) * d\n    \
             let q := d * (h * 2 + 1)\n    \
             for j in 0..d do\n      \
               if x[r + j] < x[q + j] then\n        \
                 s := j\n  \
           s\n\
         def main : Nat := f [1, 2, 3, 4, 5, 6] 3 2\n",
        "PPPPPPPPPPC",
    ),
    // The second row of the two is one too far. That its start fits is so,
    // but not proven: no fact says that equal factors give equal products.
    (
        "def f (x : Vec Nat n) (m : Nat) (d : Nat) : Nat requires x.len == m * d :=\n  \
           let mut s := 0\n  \
           for h in 0..m / 2 do\n    \
             let r := (h * 2) * d\n    \
             let q := (h * 2 + 2) * d\n    \
             for j in 0..d do\n      \
               if x[r + j] < x[q + j] then\n        \
                 s := j\n  \
           s\n\
         def main : Nat := f [1, 2, 3, 4] 2 2\n",
        "PPPPPCPPCCC",
    ),
    // A table of tables.
    (
        "def f (x : Vec Nat n) (h : Nat) (m : Nat) (d : Nat) : Nat requires x.len == h * m * d :=\n  \
           let mut s := 0\n  \
           for k in 0..h do\n    \
             for r in 0..m do\n      \
               for j in 0..d do\n        \
                 s := x[(k * m + r) * d + j]\n  \
           s\n\
         def main : Nat := f [1, 2, 3, 4, 5, 6, 7, 8] 2 2 2\n",
        "PPPPPCC",
    ),
    // The same product, whichever factor comes first.
    (
        "def f (a : Nat) (b : Nat) : Nat := a * b - b * a\n\
         def main : Nat := f 3 4\n",
        "CPP",
    ),
    // A product is not zero where no factor is, and has a sign.
    (
        "def f (a : Nat) (b : Nat) : Nat := if a > 0 && b > 0 then 10 / (a * b) else 0\n\
         def main : Nat := f 2 3\n",
        "CP",
    ),
    (
        "def f (a : Nat) (b : Nat) : Nat := if a > 0 then 10 / (a * b) else 0\n\
         def main : Nat := f 2 0\n",
        "CC",
    ),
    (
        "def f (a : Int) (b : Int) : Int := if a < 0 && b < 0 then 10 / (a * b) else 0\n\
         def main : Int := f (-2) (-3)\n",
        "CPPP",
    ),
    (
        "def f (a : Int) (b : Int) : Int := if a < 0 && b >= 0 then 10 / (a * b) else 0\n\
         def main : Int := f (-2) 0\n",
        "CCP",
    ),
    // What orders two products can come after them: a condition, a
    // `requires`, a range, an index that was checked, what a call ensures.
    (
        "def f (a : Nat) (b : Nat) (c : Nat) : Nat :=\n  \
           let p := a * c\n  \
           let q := b * c\n  \
           if a < b then q - p else if a > b then p - q else 0\n\
         def main : Nat := f 3 4 5\n",
        "CCPP",
    ),
    (
        "def f (a : Nat) (b : Nat) (c : Nat) : Nat :=\n  \
           let p := a * c\n  \
           let q := b * c\n  \
           if a > b then q - p else 0\n\
         def main : Nat := f 4 3 5\n",
        "CCC",
    ),
    (
        "def f (a : Nat) (b : Nat) : Nat :=\n  \
           let p := a * b\n  \
           if a > 0 && b > 0 then 10 / p else 0\n\
         def main : Nat := f 2 3\n",
        "CP",
    ),
    (
        "def f (a : Nat) (b : Nat) (c : Nat) : Nat\n  \
           requires a * c <= 1000\n  \
           requires b * c <= 1000\n  \
           requires a < b := b * c - a * c\n\
         def main : Nat := f 2 3 4\n",
        "PPPCC",
    ),
    (
        "def f (a : Nat) (b : Nat) (c : Nat) : Nat :=\n  \
           let p := a * c\n  \
           let q := b * c\n  \
           let mut s := 0\n  \
           for i in a..b do\n    \
             s := q - p\n  \
           s\n\
         def main : Nat := f 2 4 3\n",
        "CCP",
    ),
    (
        "def f (x : Vec Nat n) (a : Nat) (c : Nat) : Nat :=\n  \
           let p := a * c\n  \
           let q := x.len * c\n  \
           let y := x[a]\n  \
           q - p + y\n\
         def main : Nat := f [1, 2, 3] 1 4\n",
        "CCCPC",
    ),
    (
        "def f (x : Vec Nat n) (a : Nat) (c : Nat) : Nat :=\n  \
           let p := a * c\n  \
           let q := x.len * c\n  \
           let i := fin x a\n  \
           q - p + x[i]\n\
         def main : Nat := f [1, 2, 3] 1 4\n",
        "CCCPPC",
    ),
    (
        "def g (a : Nat) (b : Nat) : Nat requires a < b ensures a < b := b - a\n\
         def f (a : Nat) (b : Nat) (c : Nat) : Nat :=\n  \
           let p := a * c\n  \
           let q := b * c\n  \
           let r := g a b\n  \
           q - p + r\n\
         def main : Nat := f 2 4 3\n",
        "PCCPC",
    ),
    // Numbers that an `if` chose. The bounds of each go on to the next.
    (
        "def f (c : Nat) (d : Nat) (x : Nat) (s : Nat) : Nat :=\n  \
           if c < 256 && d < 256 && x < 4294967296 && s < 4611686018427387904 then\n    \
             let k := if c >= 48 then x else 0\n    \
             let t := s + (x - k)\n    \
             let y := k * 10 + (if c >= 48 then c - 48 else 0)\n    \
             let l := if d >= 48 then y else 0\n    \
             t + (y - l) + (l * 10 + (if d >= 48 then d - 48 else 0))\n  \
           else\n    \
             0\n\
         def main : Nat := f 49 44 7 0\n",
        "PPPPPPPPPPP",
    ),
    (
        "def f (c : Nat) (d : Nat) (x : Nat) (s : Nat) : Nat :=\n  \
           if c < 256 && d < 256 && x < 1000000 && s < 1000000 then\n    \
             let t := if c >= 48 then s else s + x\n    \
             let y := if c >= 48 then x * 10 + (c - 48) else 0\n    \
             let u := if d >= 48 then t else t + y\n    \
             let z := if d >= 48 then y * 10 + (d - 48) else 0\n    \
             u + z\n  \
           else\n    \
             0\n\
         def main : Nat := f 49 44 7 0\n",
        "PPPPPPPPP",
    ),
    // What holds on the side that was not taken says nothing.
    (
        "def f (c : Nat) : Nat :=\n  \
           let d := if c >= 48 then c - 48 else 0\n  \
           (c - 48) + d\n\
         def main : Nat := f 3\n",
        "PCC",
    ),
    (
        "def f (x : Nat) (y : Nat) (c : Nat) : Nat :=\n  \
           let s := if c > 0 then x + y else x\n  \
           x + y - s\n\
         def main : Nat := f 18446744073709551615 1 0\n",
        "CCP",
    ),
    (
        "def f (x : Nat) (c : Nat) : Nat :=\n  \
           let s := if c > 0 then 3 * x else 0\n  \
           3 * x - s\n\
         def main : Nat := f 18446744073709551615 0\n",
        "CCP",
    ),
    // An `Int` may be below 0.
    (
        "def f (c : Int) : Int :=\n  \
           let d := if c > 2 then c - 3 else c\n  \
           0 - 9223372036854775807 - 1 + d\n\
         def main : Int := f (0 - 1)\n",
        "PPPCP",
    ),
    // The digit of a byte: the difference wraps for a byte below `0`, so the
    // place is in the vector by a `requires`, or by one comparison.
    (
        "def f (v : Vec f64 10) (c : Nat) : f64 requires c >= 48 && c < 58 := v[wrapping_sub c 48]\n\
         def main : f64 := f [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0] 57\n",
        "P",
    ),
    (
        "def f (v : Vec f64 10) (c : Nat) : f64 requires c < 58 := v[wrapping_sub c 48]\n\
         def main : f64 := f [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0] 47\n",
        "C",
    ),
    (
        "def f (v : Vec f64 10) (c : Nat) : f64 :=\n  \
           let d := wrapping_sub c 48\n  \
           if d < 10 then v[d] else 0.5\n\
         def main : f64 := f [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0] 3\n",
        "P",
    ),
    // The other way round: what the one comparison says of the byte.
    (
        "def f (c : Nat) : Nat requires wrapping_sub c 48 < 10 := c - 48\n\
         def main : Nat := f 50\n",
        "P",
    ),
    // A sum that wraps: to `a - 1`, unless `a` is 0.
    (
        "def f (v : Vec Int 4) (a : Nat) : Int requires a > 0 && a <= 4 := v[wrapping_add a 18446744073709551615]\n\
         def main : Int := f [1, 2, 3, 4] 4\n",
        "P",
    ),
    (
        "def f (v : Vec Int 4) (a : Nat) : Int requires a <= 4 := v[wrapping_add a 18446744073709551615]\n\
         def main : Int := f [1, 2, 3, 4] 0\n",
        "C",
    ),
    // A product with a number: one that fits, and one that need not.
    (
        "def f (v : Vec Int 10) (a : Nat) : Int requires a < 4 := v[wrapping_mul a 3]\n\
         def main : Int := f [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] 3\n",
        "P",
    ),
    (
        "def f (v : Vec Int 4) (a : Nat) : Int requires a < 4 := v[wrapping_mul a 9223372036854775809]\n\
         def main : Int := f [1, 2, 3, 4] 1\n",
        "C",
    ),
    // The place in a table: its row by a number, and by an unknown.
    (
        "def f (v : Vec Int 12) (i j : Nat) : Int requires i < 4 requires j < 3 :=\n  \
           v[wrapping_add (wrapping_mul i 3) j]\n\
         def main : Int := f [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] 3 2\n",
        "P",
    ),
    (
        "def f (v : Vec Int 12) (i j : Nat) : Int requires i < 5 requires j < 3 :=\n  \
           v[wrapping_add (wrapping_mul i 3) j]\n\
         def main : Int := f [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] 4 0\n",
        "C",
    ),
    (
        "def f (v : Vec f64 ?) (n d i j : Nat) : f64\n  \
           requires n * d == v.len requires i < n requires j < d := v[wrapping_add (wrapping_mul i d) j]\n\
         def main : f64 := f [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] 2 3 1 2\n",
        "PC",
    ),
    (
        "def f (v : Vec f64 ?) (n d i j : Nat) : f64\n  \
           requires n * d == v.len requires j < d := v[wrapping_add (wrapping_mul i d) j]\n\
         def main : f64 := f [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] 2 3 2 0\n",
        "CC",
    ),
    // A step of a hash, cut to the size of the vector.
    (
        "def f (v : Vec f64 8) (h k : Nat) : f64 := v[wrapping_mul (wrapping_add h k) 1099511628211 % 8]\n\
         def main : f64 := f [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] 14695981039346656037 97\n",
        "PP",
    ),
    // A difference that did not wrap, one that did, and one taken back.
    (
        "def f (a b : Nat) : Nat := if a >= b then a - wrapping_sub a b else 0\n\
         def main : Nat := f 7 5\n",
        "P",
    ),
    (
        "def f (a b : Nat) : Nat := a - wrapping_sub a b\n\
         def main : Nat := f 5 7\n",
        "C",
    ),
    (
        "def f (v : Vec Int 4) (a b : Nat) : Int requires a < 4 := v[wrapping_sub (wrapping_add a b) b]\n\
         def main : Int := f [1, 2, 3, 4] 2 18446744073709551615\n",
        "P",
    ),
    // Two numbers written out: 2, and the greatest `Nat`.
    (
        "def f (v : Vec Int 3) : Vec Int 2 := [v[wrapping_mul 9223372036854775809 2], v[wrapping_sub 2 3]]\n\
         def main : Vec Int 2 := f [1, 2, 3]\n",
        "PC",
    ),
    // A sum too long to repeat, made in one branch: its bounds hold after it.
    (
        "def f (a : Nat) (b : Nat) (d : Nat) (e : Nat) (g : Nat) (h : Nat) (c : Nat) : Nat\n  \
           requires a < 9 && b < 9 && d < 9 && e < 9 && g < 9 && h < 9 :=\n  \
           let mut s := a\n  \
           if c > 3 then\n    \
             s := a * 3 + b * 5 + d * 7 + e * 9 + g * 11 + h * 13 + (a + b) * 17 + (d + e) * 19\n  \
           s + 1\n\
         def main : Nat := f 1 2 3 4 5 6 7\n",
        "PPPPPPPPPPPPPPPPPP",
    ),
    // A `Fin n` says that `n` is not 0 only where one was made: not after a
    // loop of no turns, not before it is made, and not in an `ensures`.
    (
        "def f (v : Vec Int n) : Int :=\n  let mut s := 0\n  for i in 0..v.len do\n    \
           let k := fin v i\n    s := v[k]\n  if v.len == 0 then v[999] else s\n\
         def main : Int :=\n  let e : Vec Int 0 := []\n  f e\n",
        "PPC",
    ),
    (
        "def f (v : Vec Int n) : Int :=\n  let mut s := 0\n  for i in 0..2 do\n    \
           s := if v.len == 0 then v[999] else s\n    let k := fin v 0\n    s := v[k]\n  s\n\
         def main : Int :=\n  let e : Vec Int 0 := []\n  f e\n",
        "CCP",
    ),
    (
        "def f (v : Vec Int n) : Int ensures if v.len == 0 then v[999] == 0 else true :=\n  \
           if v.len > 0 then\n    let k := fin v 0\n    v[k]\n  else\n    0\n\
         def main : Int :=\n  let e : Vec Int 0 := []\n  f e\n",
        "PPC",
    ),
];

/// The corpus programs, which the walk must also number as `prove` does.
fn corpus() -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let mut all = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{e}")) {
        let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
        if path.extension().is_some_and(|x| x == "ruchy") {
            all.push(std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}")));
        }
    }
    assert!(all.len() >= 8);
    all
}

#[test]
fn the_walk_finds_the_places_prove_lists_in_the_same_order() {
    let contracts = "def f (v : Vec Int 3) (n : Int) : Int requires n * 1 > 0 requires n > 1 \
                     ensures result - 1 > 0 :=\n  \
                       let mut s := 0\n  \
                       for i in 0..3 do\n    \
                         s := s + v[i]\n  \
                       while s < n do\n    \
                         s := s * 2\n  \
                       if s > 9 then s - 1 else s + 1\n";
    let builtins = "def g (a : Vec f64 4) : Result (Vec f64 ?) SolveError := cholesky a 2\n\
                    def h : Vec f64 ? -> Nat -> Result (Vec f64 ?) SolveError := cholesky\n\
                    def k (a : Nat) (b : f64) : f64 := -b + 1.0 * (if a + a - a * a / a % a > 0 then b else 2.0)\n";
    let mut sources: Vec<String> = CASES.iter().map(|c| c.0.to_string()).collect();
    sources.extend(corpus());
    sources.push(contracts.to_string());
    sources.push(builtins.to_string());
    let mut places = 0;
    for src in &sources {
        let module = module(src);
        for func in &module.fns {
            let listed: Vec<Kind> = of(func, false).iter().map(|o| o.kind).collect();
            let whole = |k: &&Kind| matches!(k, Kind::Ends | Kind::Requires | Kind::Ensures);
            let first = listed.iter().take_while(whole).count();
            let walked: Vec<Kind> = goals(func).iter().map(|g| g.kind).collect();
            assert_eq!(walked, listed[first..], "{}\n{src}", func.name);
            places += walked.len();
        }
    }
    assert!(places > 90, "{places}");
}

#[test]
fn a_place_the_walk_cannot_state_has_no_theorem() {
    let module = module("def g (a : Vec f64 4) : Result (Vec f64 ?) SolveError := cholesky a 2\n");
    let stated: Vec<(Kind, bool)> = module
        .fns
        .iter()
        .flat_map(goals)
        .map(|g| (g.kind, g.lean.is_some()))
        .collect();
    assert_eq!(stated, [(Kind::Prim, false)]);
    let text = file(&module, &all(&module, &[]));
    assert_eq!(text.matches("-- not stated\n").count(), 1);
    assert_eq!(text.matches("\ntheorem ").count(), 0);
}

/// The theorem of a `requires` is about the calls the walk sees. It has none
/// when there may be others: from outside, or in a contract.
#[test]
fn a_requires_with_calls_the_walk_does_not_see_has_no_theorem() {
    let stated = |def: &str, rest: &str| {
        let src = format!("{def} g (n : Nat) : Bool requires n <= 5 := n <= 3\n{rest}\n");
        let module = module(&src);
        file(&module, &all(&module, &[])).contains("-- g: `requires` 1\n")
    };
    assert!(stated("def", "def main : Bool := g 2"));
    assert!(!stated("tool def", "def main : Bool := g 2"));
    for contract in ["requires g n", "ensures g n"] {
        let f = format!("def f (n : Nat) : Nat {contract} := n");
        let main = "def main : Nat := if g 2 then f 9 else 0";
        assert!(!stated("def", &format!("{f}\n{main}")), "{contract}");
    }
}

#[test]
fn the_lean_file_of_a_small_program() {
    let module = module(
        "def f (v : Vec Int ?) (i : Nat) : Int requires i < 2 := if i < v.len then v[i + 1] else 0\n",
    );
    let text = file(&module, &all(&module, &[]));
    let wanted = format!(
        "-- The obligations of a ruchy program, for Lean {LEAN_VERSION}.\n\
         -- Each theorem is one place where the program could fault. A place\n\
         -- whose theorem `omega` proves cannot.\n\
         \n\
         -- f#1 the result of a `+` fits\n\
         theorem ob_0_0 (v0 v1 : Int)\n    \
             (h0 : (((0 : Int) <= v0) /\\ (v0 <= (18446744073709551615 : Int))))\n    \
             (h1 : (((0 : Int) <= v1) /\\ (v1 <= (18446744073709551615 : Int))))\n    \
             (h2 : (v1 < (2 : Int)))\n    \
             (h3 : (v1 < v0)) :\n    \
             (((0 : Int) <= (v1 + (1 : Int))) /\\ ((v1 + (1 : Int)) <= (18446744073709551615 : Int))) := by\n  \
           omega\n\
         #print axioms ob_0_0\n\
         \n\
         -- f#2 an index is inside its vector\n\
         theorem ob_0_1 (v0 v1 : Int)\n    \
             (h0 : (((0 : Int) <= v0) /\\ (v0 <= (18446744073709551615 : Int))))\n    \
             (h1 : (((0 : Int) <= v1) /\\ (v1 <= (18446744073709551615 : Int))))\n    \
             (h2 : (v1 < (2 : Int)))\n    \
             (h3 : (v1 < v0))\n    \
             (h4 : (((0 : Int) <= (v1 + (1 : Int))) /\\ ((v1 + (1 : Int)) <= (18446744073709551615 : Int)))) :\n    \
             (((0 : Int) <= (v1 + (1 : Int))) /\\ ((v1 + (1 : Int)) < v0)) := by\n  \
           first\n  \
           | (clear h4; omega)\n  \
           | omega\n\
         #print axioms ob_0_1\n"
    );
    assert_eq!(text, wanted);
}

/// A sum is not stated where nothing is known of one side: no proof can be.
#[test]
fn a_sum_that_no_proof_could_show_to_fit_has_no_theorem() {
    let stated = |of: &str, body: &str| {
        let src = format!("def f (x : {of}) (y : {of}) : {of} :=\n  {body}\n");
        theorems(&src).len()
    };
    for body in [
        "x + 1",
        "1 + x",
        "x + y",
        "x - 1",
        "x - y",
        "x * 2",
        "2 * x",
        "1 - x",
        "x % 7 + y",
        "y - x % 7",
    ] {
        // The remainder is.
        let others = usize::from(body.contains('%'));
        assert_eq!(stated("Nat", body), others, "{body}");
    }
    // Each of these fits, whatever `x` is, or is known to be small enough,
    // or the other side has to do with it.
    for body in [
        "x + 0",
        "0 + x",
        "x - 0",
        "x * 1",
        "1 * x",
        "x * 0",
        "0 * x",
        "18446744073709551615 - x",
        "x - x",
        "x + x",
        "x * y",
        "if x < 9 then x + 1 else 0",
        "if y < x then x - y else 0",
    ] {
        assert_eq!(stated("Nat", body), 1, "{body}");
    }
    // The first is that 1 can be negated.
    assert_eq!(stated("Int", "(-1) - x"), 2);
    assert_eq!(stated("Int", "0 - x"), 0);
    // Such a sum still fits where the program goes on.
    let (facts, _) = theorems("def f (x : Nat) : Nat := x + 7 - 7\n").remove(0);
    let fits = "((v0 + (7 : Int)) <= (18446744073709551615 : Int))";
    assert!(facts.iter().any(|f| f.contains(fits)), "{facts:?}");
}

/// The theorems of the places of `f` in `src`, in order: what each takes
/// as true, one text a fact, and what it states.
fn theorems(src: &str) -> Vec<(Vec<String>, String)> {
    let module = module(src);
    let text = file(&module, &all(&module, &[]));
    let of_f = text.split("\n-- ").filter(|part| part.starts_with("f#"));
    let stated = of_f.filter_map(|part| part.split_once("theorem "));
    stated
        .map(|(_, stated)| {
            let (given, goal) = stated.rsplit_once(" :\n").expect("a goal");
            let facts = given.lines().skip(1);
            let bare = |fact: &str| {
                let (_, fact) = fact.split_once(" : ").expect("a fact");
                fact.strip_suffix(')').expect("a bracket").to_string()
            };
            let goal = goal.lines().next().expect("a goal").trim();
            let goal = goal.strip_suffix(" := by").expect("a proof");
            (facts.map(bare).collect(), goal.to_string())
        })
        .collect()
}

/// What is taken as true of a number that wrapped: its exact value over the
/// integers, and on which side of the sum, difference or product it lies.
#[test]
fn a_number_that_wrapped_is_stated_by_its_exact_value() {
    for (index, exact) in [
        ("wrapping_add a b", "(v1 + v2)"),
        ("wrapping_sub a 48", "(v1 - (48 : Int))"),
        ("wrapping_mul 31 b", "((31 : Int) * v2)"),
    ] {
        let src = format!("def f (v : Vec f64 ?) (a b : Nat) : f64 := v[{index}]\n");
        let all = theorems(&src);
        assert_eq!(all.len(), 1, "{index}");
        let (facts, goal) = &all[0];
        let side = if index.starts_with("wrapping_sub") {
            format!("({exact} <= v3)")
        } else {
            format!("(v3 <= {exact})")
        };
        let value = format!("(v3 = ({exact} % (18446744073709551616 : Int)))");
        let wrapped: Vec<&String> = facts.iter().filter(|f| f.contains('%')).collect();
        assert_eq!(wrapped, [&format!("({value} /\\ {side})")]);
        assert_eq!(goal, "(((0 : Int) <= v3) /\\ (v3 < v0))");
    }
}

/// The chain of a hash is long: a theorem takes the last of its steps only,
/// and its proof tries without them first.
#[test]
fn a_theorem_takes_the_last_few_numbers_that_wrapped() {
    let steps = "  h := wrapping_mul (wrapping_add h k) 31\n".repeat(20);
    let src = format!(
        "def f (v : Vec f64 8) (k : Nat) : f64 :=\n  let mut h := k\n{steps}  v[wrapping_sub h 48]\n"
    );
    let stated = theorems(&src);
    let (facts, goal) = stated.last().expect("a theorem");
    let number = |text: &str, before: &str| -> u32 {
        let (_, rest) = text.split_once(before).expect(before);
        let end = rest.find(|c: char| !c.is_ascii_digit());
        rest[..end.expect("an end")].parse().expect("a number")
    };
    let wrapped = facts.iter().filter(|f| f.contains('%'));
    let wrapped: Vec<u32> = wrapped.map(|f| number(f, "((v")).collect();
    // Each number that wrapped is one unknown, so the last follow each other.
    let index = number(goal, " <= v");
    assert_eq!(wrapped, (index - 7..=index).collect::<Vec<u32>>());

    let module = module(&src);
    let text = file(&module, &all(&module, &[]));
    let last = text.rsplit("theorem ").next().expect("a theorem");
    let clear = last.lines().find(|line| line.contains("| (clear "));
    assert_eq!(clear.map(|line| line.matches(" h").count()), Some(8));
}

/// What is stated of the number the last `if` of `body` chose, which is in
/// `r`: the facts of the last theorem that say "or", and its bounds.
fn chosen(body: &str) -> (usize, String) {
    let src = format!(
        "def f (x : Nat) (y : Nat) (c : Nat) : Nat :=\n  let r := {body}\n  r + r\n\
         def main : Nat := f 1 2 3\n"
    );
    let all = theorems(&src);
    let (facts, _) = all.last().expect("a theorem");
    let or = facts.iter().filter(|f| f.contains(r"\/")).count();
    let last = facts.last().expect("a fact");
    (or, last.clone())
}

/// `v0`, `v1` and `v2` are `x`, `y` and `c`.
#[test]
fn the_bounds_of_a_chosen_number_are_those_of_what_it_was_made_of() {
    let any = "(18446744073709551615 : Int)";
    for (body, most) in [
        ("if c > 3 then x else 0", "v0"),
        ("if c > 3 then 9 else x", "((9 : Int) + v0)"),
        ("if c > 3 then x else x + y", "(v0 + v1)"),
        ("if c > 3 then x + x else y + x", "((v0 * (2 : Int)) + v1)"),
        ("if c > 3 then x - y else 0", "v0"),
        ("if c > 3 then x - (y + 2) else x", "v0"),
        (
            "if c > 3 then x * 10 + (c - 3) else 0",
            "((v0 * (10 : Int)) + v2)",
        ),
        (
            "if c > 3 then 10 * (x + 1) else 4",
            "((10 : Int) + (v0 * (10 : Int)))",
        ),
        // Not known to be 0 or more where the side was not taken.
        ("if c > 3 then x - (y - c) else 0", any),
        ("if c > 3 then x / 3 else 0", any),
        // The same number again: what it is made of leads back to it.
        ("if c > 3 then x % 7 * 1 else 0", any),
        ("if c > 3 then x % 7 + 3 - 3 else 0", any),
        ("if c > 3 then x + 3 - 3 else 0", "v0"),
        ("if c > 3 then x - y + y else 0", "v0"),
        // A number that wrapped is made of nothing: it may lie on either side.
        ("if c > 3 then wrapping_add x 1 else 0", any),
        ("if c > 3 then wrapping_sub x y else 0", any),
        ("if c > 3 then wrapping_mul x 3 else 0", any),
    ] {
        let (or, last) = chosen(body);
        assert_eq!(or, 2, "{body}");
        assert!(last.starts_with("(((0 : Int) <= v"), "{body}: {last}");
        assert!(last.ends_with(&format!(" <= {most}))")), "{body}: {last}");
    }
}

/// `t` is a register of one side alone, and `x - 1` is stated once.
#[test]
fn nothing_is_stated_of_what_one_side_keeps_to_itself() {
    let (or, _) = chosen("if c > 3 && x > 0 then (x - 1) * (x - 1) else 0");
    assert_eq!(or, 2);
}

/// The facts of the last theorem of `f` that say "or".
fn compared(src: &str) -> Vec<String> {
    let (facts, _) = theorems(src).pop().expect("a theorem");
    facts.into_iter().filter(|f| f.contains(r"\/")).collect()
}

/// `f` of three numbers: `p` and `q` are the products, `body` what follows.
fn of_products(p: &str, q: &str, body: &str) -> String {
    format!(
        "def f (a : Nat) (b : Nat) (c : Nat) : Nat :=\n  \
           let p := {p}\n  let q := {q}\n  {body}\n"
    )
}

#[test]
fn two_products_are_compared_only_where_the_facts_order_their_factors() {
    let step = "((v1 <= v0) \\/ ((v3 + v2) <= v4))";
    let back = "((v0 <= v1) \\/ ((v4 + v2) <= v3))";
    for p in ["a * c", "c * a"] {
        for q in ["b * c", "c * b"] {
            // Nothing puts `a` below `b`, or `b` below `a`.
            assert!(compared(&of_products(p, q, "p + q")).is_empty());
            let known =
                |cond: &str| compared(&of_products(p, q, &format!("if {cond} then p + q else 0")));
            assert_eq!(known("a < b"), [step], "{p} {q}");
            assert_eq!(known("b < a"), [back], "{p} {q}");
            assert_eq!(known("a > b"), [back], "{p} {q}");
            // By way of another number, and from both sides.
            assert_eq!(known("a < c && c <= b")[..], [step], "{p} {q}");
            assert_eq!(known("a == b").len(), 2, "{p} {q}");
            // Below a number that is written tells nothing of `b`.
            assert!(known("a < 9 && 3 < b").iter().all(|f| f != step));
        }
    }
    // No factor in common.
    let src = of_products("a * a", "b * c", "if a < b then p + q else 0");
    assert!(compared(&src).is_empty());
}

#[test]
fn a_fact_of_two_products_is_stated_once() {
    let body = "if a < b then (if a < b then (if a <= b then q - p else 0) else 0) else 0";
    let src = of_products("a * c", "b * c", body);
    assert_eq!(compared(&src).len(), 1);
    // The products come after what orders them.
    let after = "def f (a : Nat) (b : Nat) (c : Nat) : Nat requires a < b := b * c - a * c\n";
    let (facts, goal) = theorems(after).remove(2);
    let steps: Vec<_> = facts.iter().filter(|f| f.contains(r"\/")).collect();
    assert_eq!(steps, ["((v1 <= v0) \\/ ((v4 + v2) <= v3))"]);
    assert!(goal.contains("(v3 - v4)"), "{goal}");
}

#[test]
fn a_product_has_one_name_until_its_loop_is_over() {
    // `omega` sees each product once: what it is, then its name alone.
    let named = |facts: &[String]| facts.iter().filter(|f| f.contains(" * ")).count();
    let (facts, goal) = theorems(&of_products("a * b", "b * a", "p + q")).remove(2);
    assert_eq!(named(&facts), 1, "{facts:?}");
    assert!(goal.contains("(v3 + v3)"), "{goal}");
    let src = "def f (d : Nat) (c : Nat) : Nat :=\n  \
                 let mut s := 0\n  \
                 for i in 0..d do\n    \
                   s := i * c\n  \
                 d * c\n";
    let all = theorems(src);
    assert_eq!(all.len(), 2);
    assert_eq!(named(&all[0].0), 1);
    assert_eq!(named(&all[1].0), 1, "{:?}", all[1]);
    // Of rows that lie a number apart one has a name, and the others are it
    // and a multiple of `d`.
    let rows = "def f (r : Nat) (d : Nat) : Nat := (r + 1) * d - r * d\n";
    let (facts, goal) = theorems(rows).pop().expect("a theorem");
    let equal = facts.iter().filter(|f| f.starts_with("(v2 = "));
    assert_eq!(equal.count(), 1, "{facts:?}");
    assert!(!facts.iter().any(|f| f.contains("v3")), "{facts:?}");
    let apart = "(v2 - (v2 + ((-1 : Int) * v1)))";
    assert!(goal.contains(apart), "{goal}");
}

#[test]
fn only_a_theorem_lean_proved_marks_its_obligation() {
    let src = "def f (a : Int) (b : Int) : Int requires b > 0 && a < 9 := (a + 1) / b\n";
    let module = module(src);
    let sound = "[propext, Classical.choice, Quot.sound]";
    let statuses = |printed: &str| {
        let mut found = all(&module, &[]);
        mark(&module, &mut found, printed).unwrap_or_else(|f| panic!("{f}"));
        let proven = |o: &ruchy::oblige::Obligation| o.status == Status::Proven;
        found.iter().map(proven).collect::<Vec<bool>>()
    };
    // The `requires` is not a theorem, whatever Lean prints.
    let both =
        format!("'ob_0_0' depends on axioms: {sound}\n'ob_0_1' depends on axioms: {sound}\n");
    assert_eq!(statuses(&both), [false, true, true]);
    let one = format!(
        "x.lean:5:2: error: omega could not prove the goal\n\
         'ob_0_0' depends on axioms: [sorryAx]\n'ob_0_1' depends on axioms: {sound}\n"
    );
    assert_eq!(statuses(&one), [false, false, true]);
    assert_eq!(statuses(""), [false, false, false]);
    // A name that is no theorem of the module marks nothing.
    let other =
        format!("'ob_1_0' depends on axioms: {sound}\n'ob_0_2' depends on axioms: {sound}\n");
    assert_eq!(statuses(&other), [false, false, false]);

    // Obligations that are not those of the module: nothing is marked.
    let mut found = all(&module, &[]);
    found[1].kind = Kind::Sub;
    assert_eq!(mark(&module, &mut found, &both), Err("f".to_string()));
    assert!(found.iter().all(|o| o.status == Status::Checked));
    let mut short = all(&module, &[]);
    short.truncate(1);
    assert_eq!(mark(&module, &mut short, &both), Err("f".to_string()));
}

/// Which places of a `main` built by hand Lean proves, and whether the
/// interpreter faults on it. The registers: 0 a vector of three, 1 the
/// low bound 0, 2 the high bound 3, 3 a counter, 4 the number 1, 5 an
/// element, 6 `true`.
fn by_hand(body: Vec<Op>) -> (String, bool) {
    use ruchy::ir::Const;
    use ruchy::types::{Size, Ty};
    let mut ops = vec![
        Op::Const(5, Const::Int(7)),
        Op::List(0, vec![5, 5, 5]),
        Op::Const(1, Const::Nat(0)),
        Op::Const(2, Const::Nat(3)),
        Op::Const(3, Const::Nat(0)),
        Op::Const(4, Const::Nat(1)),
        Op::Const(6, Const::Bool(true)),
    ];
    ops.extend(body);
    ops.push(Op::Ret(5));
    let vector = Ty::Vec(Box::new(Ty::Int), Size::Const(3));
    let main = ruchy::ir::Func {
        name: "main".to_string(),
        total: false,
        tool: false,
        export: false,
        effects: ruchy::effect::Effects::PURE,
        params: Vec::new(),
        regs: vec![
            vector,
            Ty::Nat,
            Ty::Nat,
            Ty::Nat,
            Ty::Nat,
            Ty::Int,
            Ty::Bool,
        ],
        ret: Ty::Int,
        body: ops,
        requires: Vec::new(),
        result: None,
        ensures: Vec::new(),
    };
    let module = Module {
        types: std::collections::BTreeMap::new(),
        fns: vec![main],
    };
    module.verify().unwrap_or_else(|e| panic!("{e}"));
    let mut found = all(&module, &[]);
    let text = file(&module, &found);
    let printed =
        ruchy::lean::check(&lean(), &text, ruchy::lean::BUDGET).unwrap_or_else(|e| panic!("{e}"));
    mark(&module, &mut found, &printed).unwrap_or_else(|f| panic!("{f}"));
    let letter = |o: &ruchy::oblige::Obligation| if o.status == Status::Proven { 'P' } else { 'C' };
    let faults = run_with(&module, &mut Vec::new(), Engine::Interpreter).is_err();
    (found.iter().map(letter).collect(), faults)
}

/// IR the lowering never gives: a `for` whose body moves its bound or
/// its counter, and a `block` left by a `break`.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn lean_proves_nothing_that_can_fault_in_ir_built_by_hand() {
    use ruchy::ast::BinOp;
    let index = Op::Index(5, 0, 3);
    let counted = |body: Vec<Op>| vec![Op::For(3, 1, 2, body)];
    assert_eq!(
        by_hand(counted(vec![index.clone()])),
        ("P".to_string(), false)
    );
    // The body moves the high bound: the counter passes the end.
    let moved = counted(vec![Op::Bin(2, BinOp::Add, 2, 4), index.clone()]);
    assert_eq!(by_hand(moved), ("CC".to_string(), true));
    // The body moves the counter.
    let jumped = counted(vec![Op::Bin(3, BinOp::Add, 3, 4), index.clone()]);
    assert_eq!(by_hand(jumped), ("CC".to_string(), true));
    // A `break` leaves the block with the counter at 9; the write of 0
    // after it does not run.
    let left = vec![
        Op::Block(vec![
            Op::If(
                6,
                vec![Op::Const(3, ruchy::ir::Const::Nat(9)), Op::Break(0)],
                Vec::new(),
            ),
            Op::Const(3, ruchy::ir::Const::Nat(0)),
        ]),
        index.clone(),
    ];
    assert_eq!(by_hand(left), ("C".to_string(), true));
    // With no `break`, the write of 0 does run.
    let stayed = vec![
        Op::Block(vec![
            Op::Const(3, ruchy::ir::Const::Nat(9)),
            Op::Const(3, ruchy::ir::Const::Nat(0)),
        ]),
        index,
    ];
    assert_eq!(by_hand(stayed), ("P".to_string(), false));
}

/// A call that writes its result over its own argument: what the callee
/// ensures is of the argument as it was.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn a_call_over_its_argument_ensures_nothing_false() {
    let mut module = module(
        "def inc (x : Nat) : Nat ensures result == x + 999 := x + 999\n\
         def main : Int :=\n  let a : Nat := 0\n  let b := inc a\n  [7][b]\n",
    );
    let main = module.fns.iter_mut().find(|f| f.name == "main").unwrap();
    let mut over = None;
    for op in &mut main.body {
        match op {
            Op::Call(d, _, args) => {
                over = Some((*d, args[0]));
                *d = args[0];
            }
            Op::Move(_, i) | Op::Index(_, _, i) if over.is_some_and(|(d, _)| d == *i) => {
                *i = over.unwrap().1;
            }
            _ => {}
        }
    }
    assert!(over.is_some());
    module.verify().unwrap_or_else(|e| panic!("{e}"));
    let ran = run_with(&module, &mut Vec::new(), Engine::Interpreter);
    assert!(ran.is_err(), "{ran:?}");
    let mut found = all(&module, &[]);
    let text = file(&module, &found);
    let printed =
        ruchy::lean::check(&lean(), &text, ruchy::lean::BUDGET).unwrap_or_else(|e| panic!("{e}"));
    mark(&module, &mut found, &printed).unwrap_or_else(|f| panic!("{f}"));
    let index = |o: &&ruchy::oblige::Obligation| o.func == "main" && o.kind == Kind::Index;
    let index = found.iter().find(index).unwrap();
    assert_eq!(index.status, Status::Checked, "{text}");
}

/// `--only` asks for a part of the obligations. Whether a `requires` holds is
/// still asked of every caller, and what is left out is counted.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn a_part_of_a_program_is_proven_as_in_the_whole() {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("vc-only.ruchy");
    let src = "def helper (x : Nat) : Nat requires x < 5 := x\n\
               def helper_ok : Nat := helper 2\n\
               def test_it : Bool requires 1 == 2 := true\n\
               def never : Bool := if false then test_it else false\n\
               def main : Nat := helper 99 + 1\n";
    std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
    let prove = |only: &str| {
        let mut ruchy = Command::new(env!("CARGO_BIN_EXE_ruchy"));
        ruchy.args(["prove", "--strict", "--only", only]).arg(&path);
        let out = ruchy.env(ruchy::lean::LEAN_VAR, lean()).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        (out.status.code(), said)
    };
    let (status, said) = prove("helper");
    assert_eq!(status, Some(1), "{said}");
    let line = "helper#0 `requires` 1 holds at each call: checked at run time\n";
    assert!(said.starts_with(line), "{said}");
    let others = "\nnot asked for: 2 obligations of functions that do not start with `helper`\n";
    assert!(said.contains(others), "{said}");
    // `ruchy test` calls a test whatever the program does.
    let (status, said) = prove("test_");
    assert_eq!(status, Some(1), "{said}");
    assert!(
        said.starts_with("test_it#0 `requires` 1 holds at each call: checked"),
        "{said}"
    );
}

/// The Lean binary the ignored tests run.
fn lean() -> std::ffi::OsString {
    let name = ruchy::lean::LEAN_VAR;
    std::env::var_os(name).unwrap_or_else(|| panic!("{name} does not name the Lean binary"))
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn lean_proves_what_cannot_fault_and_nothing_that_can() {
    let mut faulted = Vec::new();
    for (n, (src, wanted)) in CASES.iter().enumerate() {
        let module = module(src);
        let mut found = all(&module, &[]);
        let text = file(&module, &found);
        let printed = ruchy::lean::check(&lean(), &text, ruchy::lean::BUDGET)
            .unwrap_or_else(|e| panic!("{e}"));
        mark(&module, &mut found, &printed).unwrap_or_else(|f| panic!("{f}\n{src}"));
        let whole = |k: Kind| matches!(k, Kind::Ends | Kind::Requires | Kind::Ensures);
        let got: String = found
            .iter()
            .filter(|o| !whole(o.kind))
            .map(|o| if o.status == Status::Proven { 'P' } else { 'C' })
            .collect();
        assert_eq!(&got, wanted, "{src}\n{text}\n{printed}");
        // The interpreter is the specification: a program that faults
        // has a place that is not proven.
        let ran = run_with(&module, &mut Vec::new(), Engine::Interpreter);
        if ran.is_err() {
            faulted.push(n);
            assert!(got.contains('C'), "{src}: {ran:?}");
        }
    }
    assert_eq!((CASES.len(), faulted.len()), (96, 45), "{faulted:?}");
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn lean_checks_the_corpus() {
    let mut proven = 0;
    for src in corpus() {
        let module = module(&src);
        let mut found = all(&module, &[]);
        let text = file(&module, &found);
        let printed = ruchy::lean::check(&lean(), &text, ruchy::lean::BUDGET)
            .unwrap_or_else(|e| panic!("{e}"));
        mark(&module, &mut found, &printed).unwrap_or_else(|f| panic!("{f}\n{src}"));
        proven += found.iter().filter(|o| o.status == Status::Proven).count();
        // No corpus program faults, so nothing here can show a wrong
        // proof; the count shows the proofs are found at all.
        assert!(run_with(&module, &mut Vec::new(), Engine::Interpreter).is_ok());
    }
    assert!(proven >= 10, "{proven}");
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn lean_stops_at_its_budget() {
    let text = "theorem ob_0_0 : True := by\n  trivial\n#print axioms ob_0_0\n";
    let all =
        ruchy::lean::check(&lean(), text, ruchy::lean::BUDGET).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        all.contains("'ob_0_0' does not depend on any axioms"),
        "{all}"
    );
    let none = ruchy::lean::check(&lean(), text, std::time::Duration::ZERO);
    assert_eq!(none, Ok(String::new()));
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn prove_marks_what_lean_proved() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join("vc-prove.ruchy");
    let src = "def f (a : Int) : Int requires a < 100 := a + 1\ndef g (a : Int) : Int := a + 1\n";
    std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
    let ruchy = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .args(args)
            .arg(&path)
            .env(ruchy::lean::LEAN_VAR, lean())
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    let report = format!(
        "f#0 `requires` 1 holds at each call: checked at run time\n\
         f#1 the result of a `+` fits: proven\n\
         g#0 the result of a `+` fits: checked at run time\n\
         3 obligations: 1 proven, 2 checked at run time\n\
         taken as given: the reading of the source into IR, and no built-in\n\
         proofs checked by Lean {LEAN_VERSION}\n"
    );
    assert_eq!(ruchy(&["prove"]), (Some(0), report.clone()));
    assert_eq!(ruchy(&["prove", "--strict"]), (Some(1), report));
}

/// A program that says it is Lean and leaves a file when it is run.
#[cfg(unix)]
fn decoy(name: &str, says: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let mark = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.ran"));
    let _ = std::fs::remove_file(&mark);
    let script = script(
        name,
        &format!("echo ran > '{}'\necho '{says}'\n", mark.display()),
    );
    (script, mark)
}

/// A program for `sh` in the place of Lean.
fn script(name: &str, text: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{text}")).unwrap_or_else(|e| panic!("{e}"));
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&path, mode).unwrap_or_else(|e| panic!("{e}"));
    path
}

/// Says the version Lean is asked for first.
fn version() -> String {
    format!(
        "if [ \"$1\" = --version ]; then echo 'Lean (version {LEAN_VERSION}, a decoy)'; exit; fi\n"
    )
}

#[cfg(unix)]
#[test]
fn only_prove_starts_lean() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join("vc-run.ruchy");
    let src = "def test_one : Bool := true\ndef main : Int := 6 * 7\n";
    std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
    let (script, mark) = decoy("vc-decoy-lean", "Lean (version 0.0.0, a decoy)");
    let ruchy = |command: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .arg(command)
            .arg(&path)
            .env(ruchy::lean::LEAN_VAR, &script)
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.code(), text(&out.stdout), text(&out.stderr))
    };
    for command in ["run", "check", "test", "ir", "lean"] {
        let (status, _, err) = ruchy(command);
        assert_eq!((status, err.as_str()), (Some(0), ""), "{command}");
        assert!(!mark.exists(), "`{command}` started Lean");
    }
    assert_eq!(ruchy("run").1, "42\n");
    // `prove` and `transpile` do start it, and refuse a Lean that is not
    // the pinned one.
    for command in ["prove", "transpile"] {
        let _ = std::fs::remove_file(&mark);
        let (status, out, err) = ruchy(command);
        assert!(mark.exists(), "{command}");
        let wanted = format!(
            "{}: RUCHY_LEAN: Lean {LEAN_VERSION} is needed, and the binary says \
             `Lean (version 0.0.0, a decoy)`\n",
            path.display()
        );
        assert_eq!((status, out.as_str(), err), (Some(1), "", wanted));
    }
}

#[cfg(unix)]
#[test]
fn a_lean_that_proves_nothing_marks_nothing() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join("vc-silent.ruchy");
    std::fs::write(&path, "def main : Int := 6 * 7\n").unwrap_or_else(|e| panic!("{e}"));
    let says = format!("Lean (version {LEAN_VERSION}, a decoy)");
    let (script, _) = decoy("vc-silent-lean", &says);
    let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .arg("prove")
        .arg(&path)
        .env(ruchy::lean::LEAN_VAR, &script)
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    let report = format!(
        "main#0 the result of a `*` fits: checked at run time\n\
         1 obligations: 0 proven, 1 checked at run time\n\
         taken as given: the reading of the source into IR, and no built-in\n\
         proofs checked by Lean {LEAN_VERSION}\n"
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), report);
    // A path that names no program is an error, not a silent skip.
    let none = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .arg("prove")
        .arg(&path)
        .env(ruchy::lean::LEAN_VAR, dir.join("vc-no-such-lean"))
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(none.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&none.stderr).contains("RUCHY_LEAN: "));
}

/// A Lean that a signal ended, as when memory is short, may not have got to
/// every theorem: its answer is not kept for the next run.
#[test]
fn the_answer_of_a_lean_that_was_killed_is_not_kept() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("vc-killed");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    let source = dir.join("a.ruchy");
    std::fs::write(&source, "def main : Int := 6 * 7\n").unwrap_or_else(|e| panic!("{e}"));
    let ran = dir.join("ran");
    let ran = ran.display();
    let text = format!(
        "if [ ! -e '{ran}' ]; then : > '{ran}'; kill -9 $$; fi\n\
         echo \"'ob_0_0' depends on axioms: [propext]\"\n"
    );
    let lean = script("vc-killed-lean", &(version() + &text));
    for proven in [0, 1, 1] {
        let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .arg("prove")
            .arg(&source)
            .env(ruchy::lean::LEAN_VAR, &lean)
            .env("RUCHY_PROOF_CACHE", dir.join("cache"))
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(said.contains(&format!(": {proven} proven, ")), "{said}");
    }
}

/// A long file goes to more than one Lean, and what they print is put
/// together in the order of the file.
#[test]
fn a_long_file_is_read_in_parts_and_the_answers_are_put_together() {
    let script = script("vc-parts-lean", &(version() + "echo begins; cat \"$1\"\n"));
    // 60 numbers, each made of the one before.
    let mut src = String::from("def f (x0 : Nat) : Nat :=\n");
    for n in 1..=60 {
        src += &format!("  let x{n} := x{} / 2 + {n}\n", n - 1);
    }
    src += "  x60\ndef main : Nat := f 7\n";
    let module = module(&src);
    let file = file(&module, &all(&module, &[]));
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let wanted = file.len().div_ceil(1 << 16).min(cores).min(8);
    let printed = ruchy::lean::check_uncached(script.as_os_str(), &file, ruchy::lean::BUDGET);
    let printed = printed.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(printed.matches("begins\n").count(), wanted);
    assert_eq!(printed.replace("begins\n", ""), file);
    assert!(file.len() > 1 << 19, "{}", file.len());
}

/// What a Lean that proved every theorem of `text` would print.
fn all_proved(text: &str) -> String {
    let names = text
        .lines()
        .filter_map(|l| l.strip_prefix("#print axioms "));
    names
        .map(|n| format!("'{n}' does not depend on any axioms\n"))
        .collect()
}

/// A vector filled in a `for` and read: both indices are proven.
const SWEEP: &str = "def f (n : Nat) : f64 :=\n  \
                       let mut xs := zeros n\n  \
                       for i in 0..n do\n    \
                         xs[i] := 1.0\n  \
                       if n > 0 then xs[0] else 0.0\n\
                     def main : f64 := f 4\n";

/// The Rust of `module` when every theorem of it is proven.
fn rust_with_all_proved(module: &Module) -> String {
    let mut found = all(module, &[]);
    let printed = all_proved(&file(module, &found));
    mark(module, &mut found, &printed).unwrap_or_else(|f| panic!("{f}"));
    emit_proven(module, "program", &found).unwrap_or_else(|e| panic!("{e}"))
}

/// The theorem named before each `unsafe` block of `rust`. Fails on a
/// block with none.
fn unsafes(rust: &str) -> Vec<String> {
    let blocks = rust.match_indices("unsafe {");
    blocks
        .map(|(at, _)| {
            let before = rust[..at].strip_suffix(" */ ");
            let id = before.and_then(|b| b.rsplit_once("/* PROOF: "));
            let id = id.unwrap_or_else(|| panic!("an `unsafe` with no proof:\n{rust}"));
            assert!(id.1.starts_with("ob_"), "{}", id.1);
            id.1.to_string()
        })
        .collect()
}

#[test]
fn a_proven_index_is_unchecked_and_names_its_theorem() {
    const FORBID: &str = "#![forbid(unsafe_code)]";
    let module = module(SWEEP);
    let plain = emit(&module, "program").unwrap_or_else(|e| panic!("{e}"));
    assert!(plain.contains(FORBID) && !plain.contains("unsafe {"));
    // With nothing proven, the Rust is the Rust with every check.
    let found = all(&module, &[]);
    assert_eq!(emit_proven(&module, "program", &found), Ok(plain.clone()));
    let rust = rust_with_all_proved(&module);
    assert_eq!(unsafes(&rust), ["ob_0_0", "ob_0_1"], "{rust}");
    assert!(rust.contains("get_unchecked_mut(r") && rust.contains(".get_unchecked(r"));
    assert!(!rust.contains(FORBID) && rust.contains("// `unsafe`: 2 places"));
    assert!(
        !rust.contains("at(i128::from(r"),
        "a check is left:\n{rust}"
    );
    // The proofs of another program are refused.
    let other = all(&self::module("def main : Int := 1 + 2\n"), &[]);
    let refused = emit_proven(&module, "program", &other);
    assert_eq!(
        refused,
        Err("`f`: the proofs are not of its obligations".to_string())
    );
}

#[test]
fn a_weaker_statement_of_an_index_allows_no_unchecked_access() {
    let module = module(SWEEP);
    let plain = emit(&module, "program").unwrap_or_else(|e| panic!("{e}"));
    for weak in [Weak::IndexFloor, Weak::IndexEnd] {
        // Lean would prove the weaker theorem: it follows from the
        // stronger one. The emitter must not take it.
        let (text, rust) = weakened(weak, || {
            let text = file(&module, &all(&module, &[]));
            (text, rust_with_all_proved(&module))
        });
        assert_ne!(text, file(&module, &all(&module, &[])), "{weak:?}");
        assert_eq!(rust, plain, "{weak:?}");
    }
    assert_eq!(unsafes(&rust_with_all_proved(&module)).len(), 2);
}

#[test]
fn proven_arithmetic_is_wrapping_and_not_unsafe() {
    let src = "def f (a : Int) (b : Int) : Int requires a < 99 && b < 99 :=\n  \
                 (a + b) * (a - b) / 3 % 5 + -a\n\
               def main : Int := f 7 2\n";
    let module = module(src);
    let rust = rust_with_all_proved(&module);
    assert!(unsafes(&rust).is_empty());
    assert!(rust.contains("#![forbid(unsafe_code)]"));
    for word in ["add", "sub", "mul", "div", "rem", "neg"] {
        let call = format!(".wrapping_{word}(");
        assert!(rust.contains(&call), "{word}:\n{rust}");
    }
    let body = rust.split("\n// f\n").nth(1).unwrap_or_default();
    let body = body.split("\n// main\n").next().unwrap_or_default();
    assert!(
        !body.contains("checked_") && !body.contains("div_i64"),
        "{body}"
    );
}

/// A byte of a string whose place is proven, taken twice: as a number,
/// and to choose from a table.
const BYTES: &str = "def bytes (s : Str) (t : Vec Nat 3) : Nat :=\n  \
                       let mut n := 0\n  \
                       for i in 0..s.len do\n    \
                         n := n % 1000 * 3 + s[i] + t[i % 3]\n  \
                       n\n\
                     def main : Nat := bytes \"A\u{e9}C\" [1, 2, 3]\n";

#[test]
fn proven_bytes_of_a_string_are_read_as_bytes() {
    let module = module(BYTES);
    let rust = rust_with_all_proved(&module);
    assert_eq!(unsafes(&rust).len(), 2, "{rust}");
    let mut out = Vec::new();
    let value = run_with(&module, &mut out, Engine::Interpreter).expect("a value");
    let want = (format!("{value}\n"), String::new(), Some(0));
    assert_eq!(built(&rust, 9_000), want, "{rust}");
}

/// Builds `rust` and runs it: what it prints, and its status.
fn built(rust: &str, n: usize) -> (String, String, Option<i32>) {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("vc-rust-{n}"));
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.join("main.rs"), rust).unwrap_or_else(|e| panic!("{e}"));
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let made = Command::new(rustc)
        .args(["--edition", "2021", "-O", "-o", "program", "main.rs"])
        .current_dir(&dir)
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    let errors = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "rustc: {errors}\n{rust}");
    let ran = Command::new(dir.join("program"))
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (text(&ran.stdout), text(&ran.stderr), ran.status.code())
}

/// Elements of `x`, 3 rows of 4, and of `a`, 4 by 4, in loops over rows.
/// The last loop writes `a` at two rows, one of them the first.
const ROWS: &str = "def f (x : Vec f64 12) : f64 :=\n  \
                      let mut a := zeros 16\n  \
                      for r in 0..3 do\n    \
                        for i in 0..4 do\n      \
                          for j in 0..i + 1 do\n        \
                            a[i * 4 + j] := a[i * 4 + j] + x[r * 4 + i] * x[r * 4 + j]\n  \
                      for i in 1..4 do\n    \
                        for j in 0..4 do\n      \
                          a[j] := a[j] + a[i * 4 + j]\n  \
                      a[0] + 10.0 * a[1] + 100.0 * a[2] + 1000.0 * a[3]\n\
                    def main : f64 := f [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 1.0, 2.0, 3.0]\n";

#[test]
fn proven_elements_of_a_row_are_reached_from_its_start() {
    let module = module(ROWS);
    let rust = rust_with_all_proved(&module);
    let rows = rust.matches(" as usize);").count();
    assert!(rows >= 4 && rust.contains("let q0 = p"), "{rust}");
    let places = unsafes(&rust).len();
    assert!(rust.contains(&format!("// `unsafe`: {places} places")));
    // Each such element has the check of its theorem in a debug build.
    let through = rust
        .lines()
        .filter(|l| l.contains("unsafe {") && l.contains("*q"));
    let through: Vec<&str> = through.collect();
    assert!(through.len() >= 4, "{rust}");
    for line in through {
        let count = |what: &str| line.matches(what).count();
        assert_eq!(count("debug_assert!("), count("unsafe {"), "{line}");
    }
    let mut out = Vec::new();
    let value = run_with(&module, &mut out, Engine::Interpreter);
    let value = value.unwrap_or_else(|fault| panic!("{fault}"));
    let want = (format!("{value}\n"), String::new(), Some(0));
    assert_eq!(built(&rust, 1000), want, "{rust}");
}

/// Two loops over four rows of `x` at a time, the second with a loop in it.
const FOUR: &str = "def f (x : Vec f64 ?) (d : Nat) : f64 :=\n  \
                      let mut a := zeros 16\n  \
                      let mut b := 0.0\n  \
                      for h in 0..2 do\n    \
                        let r0 := (h * 4) * d\n    \
                        let r1 := (h * 4 + 1) * d\n    \
                        let r2 := (h * 4 + 2) * d\n    \
                        let r3 := (h * 4 + 3) * d\n    \
                        for i in 0..d do\n      \
                          let v := x[r0 + i] - x[r1 + i] + x[r2 + i] * x[r3 + i]\n      \
                          b := b * 0.5 + v\n      \
                          for j in 0..d do\n        \
                            a[i * d + j] := a[i * d + j] + v * x[r0 + j] + x[r1 + j] + x[r2 + j] + x[r3 + j]\n  \
                      for i in 0..16 do\n    \
                        b := b * 1.5 + a[i]\n  \
                      b\n\
                    def main : f64 :=\n  \
                      let mut x := zeros 32\n  \
                      for i in 0..32 do\n    \
                        x[i] := nat_to_f64 (i * i % 11)\n  \
                      f x 4\n";

/// The rows are counted on from each other, and the four pointers to them
/// are made once, before the loop with the inner loop, which makes only the
/// one to `a`, as it is written.
#[test]
fn rows_of_a_block_are_made_once_and_counted_on() {
    let module = module(FOUR);
    let rust = rust_with_all_proved(&module);
    let after = |l: &&str| l.contains("/* PROOF: ") && !l.contains("as usize");
    let sums = rust.lines().filter(after).filter(|l| {
        let (_, sum) = l.split_once("*/ r").unwrap_or_default();
        let (row, more) = sum.split_once(".wrapping_add(").unwrap_or_default();
        row != "1" && more == "r1);"
    });
    assert_eq!(sums.count(), 3, "{rust}");
    let at = |what: &str| rust.find(what).unwrap_or_else(|| panic!("{what}:\n{rust}"));
    assert!(at("let q3 = p0") < at("'l1: for"), "{rust}");
    assert_eq!(rust.matches(".as_ptr()").count(), 1, "{rust}");
    assert_eq!(rust.matches(".as_mut_ptr()").count(), 1, "{rust}");
    let value = run_with(&module, &mut Vec::new(), Engine::Interpreter);
    let value = value.unwrap_or_else(|fault| panic!("{fault}"));
    let want = (format!("{value}\n"), String::new(), Some(0));
    assert_eq!(built(&rust, 1003), want, "{rust}");
}

/// Neighbours in a vector that is only read come from windows, unless the
/// loop is known to be short; elements that are further apart do not.
#[test]
fn proven_neighbours_have_windows_in_a_long_loop() {
    let windows = |range: &str, value: &str| {
        let src = format!(
            "def f (x : Vec f64 ?) (d : Nat) (h : Nat) : f64 :=\n  \
               let mut a := zeros 600\n  \
               for i in {range} do\n    \
                 a[i] := {value}\n  \
               a[2] + a[200]\n\
             def main : f64 := f (fill 600 1.5) 300 1\n"
        );
        let module = module(&src);
        let rust = rust_with_all_proved(&module);
        let value = run_with(&module, &mut Vec::new(), Engine::Interpreter);
        let value = value.unwrap_or_else(|fault| panic!("{fault}"));
        (rust.contains("Some(w0)"), rust, value.to_string())
    };
    let three = "x[i - 1] + x[i] + x[i + 1]";
    // `f` with every place proven, as the interpreter runs it.
    let ran = |range: &str, value: &str, n: usize, sum: &str| {
        let (long, rust, value) = windows(range, value);
        assert!(long && value == sum, "{range}: {value}");
        let want = (format!("{sum}\n"), String::new(), Some(0));
        assert_eq!(built(&rust, n), want, "{rust}");
    };
    ran("1..d", three, 1004, "9.0");
    ran("1..d", "x[i] * 2.0 + x[i + 4]", 1005, "9.0");
    assert_eq!(windows("1..200", three).2, "4.5");
    assert!(windows("h * 64..h * 64 + 129", three).0);
    for short in ["1..129", "h * 64..h * 64 + 128", "h..h + 3"] {
        assert!(!windows(short, three).0, "{short}");
    }
    assert!(windows("1..200", "x[i] + x[i + 4]").0);
    for far in ["x[i] + x[i + 5]", "x[i] + x[i + d]", "x[i] + x[i]"] {
        assert!(!windows("1..200", far).0, "{far}");
    }
}

/// A pointer is made for elements that are proven and for no other: with
/// one element of a written vector unproven, all of that vector's in the
/// loop go through the slice, as a pointer and it must not be mixed.
#[test]
fn a_vector_with_an_unproven_element_is_not_reached_from_a_row() {
    let module = module(ROWS);
    let mut found = all(&module, &[]);
    let plain = emit(&module, "program").unwrap_or_else(|e| panic!("{e}"));
    assert!(!plain.contains(".as_ptr()") && !plain.contains(".as_mut_ptr()"));
    let printed = all_proved(&file(&module, &found));
    mark(&module, &mut found, &printed).unwrap_or_else(|f| panic!("{f}"));
    let whole = emit_proven(&module, "program", &found).unwrap_or_else(|e| panic!("{e}"));
    let made = |rust: &str| rust.matches(".as_mut_ptr()").count();
    assert_eq!(made(&whole), 2, "{whole}");
    let index: Vec<usize> = (0..found.len())
        .filter(|k| found[*k].kind == Kind::Index)
        .collect();
    let ids: std::collections::BTreeSet<String> = unsafes(&whole).into_iter().collect();
    assert_eq!(ids.len(), index.len(), "{whole}");
    let mut fewer = Vec::new();
    for (n, k) in index.into_iter().enumerate() {
        let proven = std::mem::replace(&mut found[k].status, Status::Checked);
        let rust = emit_proven(&module, "program", &found).unwrap_or_else(|e| panic!("{e}"));
        if made(&rust) == 1 {
            fewer.push(n);
        }
        // The theorems named are all but one.
        let named: std::collections::BTreeSet<String> = unsafes(&rust).into_iter().collect();
        assert_eq!(named.len(), ids.len() - 1, "{rust}");
        assert!(named.is_subset(&ids), "{rust}");
        found[k].status = proven;
    }
    // Places 0 and 3 are of `a` in the first loop, and 4 to 6 in the
    // second. Place 2 is `x[r * 4 + j]`: unproven it has a window, and a
    // loop that runs over windows makes no pointers.
    assert_eq!(fewer, [0, 2, 3, 4, 5, 6]);
}

/// `x` is only read, by its rows, and the innermost loop also uses all
/// of it: passes it on, and copies it. It is then not held as a slice, and no
/// pointer may be made to it.
#[test]
fn a_vector_the_loop_also_uses_whole_is_not_reached_from_a_row() {
    let passed = ROWS
        .replace("* x[r * 4 + j]\n", "* x[r * 4 + j] + g x\n")
        .replace("def f (x", "def g (x : Vec f64 12) : f64 := x[0]\ndef f (x");
    let copied = ROWS
        .replace("let mut a", "let mut z := zeros 12\n  let mut a")
        .replace("* x[r * 4 + j]\n", "* x[r * 4 + j]\n        z := x\n")
        .replace("a[0] + 10.0", "z[1] + a[0] + 10.0");
    for (n, src) in [passed, copied].iter().enumerate() {
        assert_ne!(src, ROWS);
        let module = module(src);
        let rust = rust_with_all_proved(&module);
        assert!(!rust.contains(".as_ptr()"), "{rust}");
        assert!(rust.contains(".as_mut_ptr()"), "{rust}");
        let value = run_with(&module, &mut Vec::new(), Engine::Interpreter);
        let value = value.unwrap_or_else(|fault| panic!("{fault}"));
        let want = (format!("{value}\n"), String::new(), Some(0));
        assert_eq!(built(&rust, 1001 + n), want, "{rust}");
    }
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn the_rust_without_the_proven_checks_runs_as_the_interpreter() {
    let mut sources: Vec<String> = CASES.iter().map(|c| c.0.to_string()).collect();
    sources.extend(corpus());
    sources.push(BYTES.to_string());
    // The normal equations of R4 on 100 rows, which run in blocks.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/bench/r4/fixed-large.ruchy");
    let fixed = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{e}"));
    let sizes = [
        ("1048576", "1600"),
        ("0..65536", "0..100"),
        ("zeros 65536", "zeros 100"),
    ];
    let fixed = sizes
        .iter()
        .fold(fixed, |src, (of, to)| src.replace(of, to));
    sources.push(fixed.replace("0..80", "0..3"));
    let mut blocks = 0;
    let (mut compared, mut dropped, mut unchecked) = (0, 0, 0);
    for (n, src) in sources.iter().enumerate() {
        let module = module(src);
        let mut found = all(&module, &[]);
        let text = file(&module, &found);
        let printed = ruchy::lean::check(&lean(), &text, ruchy::lean::BUDGET)
            .unwrap_or_else(|e| panic!("{e}"));
        mark(&module, &mut found, &printed).unwrap_or_else(|f| panic!("{f}\n{src}"));
        let rust = match emit_proven(&module, "program", &found) {
            Ok(rust) => rust,
            Err(why) => {
                assert!(why.starts_with(ruchy::rust::NOT_YET), "{why}\n{src}");
                continue;
            }
        };
        dropped += rust.matches("/* PROOF: ").count();
        blocks += rust.matches(".saturating_sub(n").count();
        unchecked += unsafes(&rust).len();
        let mut out = Vec::new();
        let ran = run_with(&module, &mut out, Engine::Interpreter);
        let out = String::from_utf8_lossy(&out).into_owned();
        let want = match ran {
            Ok(value) => (format!("{out}{value}\n"), String::new(), Some(0)),
            Err(fault) => (out, format!("program: fault: {fault}\n"), Some(3)),
        };
        assert_eq!(built(&rust, n), want, "{src}\n{rust}");
        compared += 1;
    }
    // Enough was compared, and enough of it had checks removed, for the
    // comparison to say something.
    assert!(
        compared >= 40 && dropped >= 30 && unchecked >= 8 && blocks >= 1,
        "{compared} {dropped} {unchecked} {blocks}"
    );
}

#[test]
fn user_proofs_parse_valid_helpers_and_obligations() {
    let src = r#"
-- Helper fact: squares are non-negative.
theorem sq_nonneg (x : Int) : (0 : Int) <= x * x := by
  rcases Int.le_total 0 x with h | h
  · exact Int.mul_nonneg h h
  · exact Int.mul_nonneg_of_nonpos_of_nonpos h h

/- Nested /- comment with sorry and axiom inside -/ is ignored. -/
theorem am_gm (a b : Int) : (2 : Int) * (a * b) <= a * a + b * b := by
  have h := sq_nonneg (a - b)
  have heq : (a - b) * (a - b) = a * a + b * b - (2 : Int) * (a * b) := by
    rw [Int.sub_mul, Int.mul_sub, Int.mul_sub, Int.mul_comm b a]
    omega
  omega

theorem ob_0_0 (v0 : Int) (h0 : ((0 : Int) <= v0)) : ((0 : Int) <= v0) := by
  exact h0
"#;
    let user = ruchy::vc_user::UserProofs::parse(src).expect("valid user proofs");
    assert!(user.has_obligation("ob_0_0"));
    assert!(!user.has_obligation("ob_0_1"));
    assert!(user.has_helpers());
    assert_eq!(user.theorem_names(), &["sq_nonneg", "am_gm", "ob_0_0"]);

    let prog = module(
        "def f (a : Int) : Int requires a < 100 := a + 1\n\
         def main : Int := f 1\n",
    );
    let found = all(&prog, &[]);
    let text = ruchy::vc_user::file_with_proofs(&prog, &found, &user);
    assert!(text.contains("namespace RuchyUserProofs\n"), "{text}");
    assert!(text.contains("\nend RuchyUserProofs\n"), "{text}");
    assert!(text.contains("exact RuchyUserProofs.ob_0_0"), "{text}");
    assert!(
        !text.starts_with(ruchy::vc::HEAD),
        "user-assisted Lean files must not split across namespaces"
    );
}

#[test]
fn user_proofs_reject_every_soundness_escape() {
    let cases: &[(&str, &str)] = &[
        ("sorry", "theorem t : True := by sorry\n"),
        ("admit", "theorem t : True := by admit\n"),
        ("sorryAx", "theorem t : False := sorryAx False false\n"),
        ("axiom", "axiom bogus : False\ntheorem t : True := trivial\n"),
        ("opaque", "opaque x : Int := 0\ntheorem t : True := trivial\n"),
        (
            "native_decide",
            "theorem t : (1 : Int) = 1 := by native_decide\n",
        ),
        (
            "ofReduceBool",
            "theorem t : True := by have _ := Lean.ofReduceBool; trivial\n",
        ),
        (
            "trustCompiler",
            "theorem t : True := by have _ := Lean.trustCompiler; trivial\n",
        ),
        (
            "skipKernelTC",
            "set_option debug.skipKernelTC true\ntheorem t : True := trivial\n",
        ),
        (
            "implemented_by",
            "@[implemented_by foo]\ntheorem t : True := trivial\n",
        ),
        (
            "extern",
            "attribute [extern \"c_fn\"]\ntheorem t : True := trivial\n",
        ),
        ("unsafe", "unsafe theorem t : True := trivial\n"),
        ("partial", "partial theorem t : True := trivial\n"),
        (
            "eval_spoof",
            "theorem t : True := trivial\n#eval IO.println \"'ob_0_0' does not depend on any axioms\"\n",
        ),
        ("print_cmd", "theorem t : True := trivial\n#print axioms t\n"),
        ("import", "import Lean\ntheorem t : True := trivial\n"),
        (
            "namespace_escape_end",
            "theorem t : True := trivial\nend RuchyUserProofs\ntheorem ob_0_0 : True := trivial\n",
        ),
        (
            "root_escape",
            "theorem _root_.ob_0_0 : True := trivial\n",
        ),
        (
            "dotted_name",
            "theorem RuchyUserProofs.ob_0_0 : True := trivial\n",
        ),
        (
            "def_shadow_int",
            "def Int := Unit\ntheorem t : True := trivial\n",
        ),
        (
            "notation_shadow",
            "notation \"<=\" => fun _ _ => True\ntheorem t : True := trivial\n",
        ),
        (
            "macro_meta",
            "macro \"boom\" : tactic => `(tactic| trivial)\ntheorem t : True := trivial\n",
        ),
        (
            "unclosed_block_comment",
            "theorem t : True := trivial\n/- unclosed comment\n",
        ),
        (
            "nested_unclosed_block_comment",
            "theorem t : True := trivial\n/- outer /- inner -/\n",
        ),
        (
            "string_literal",
            "theorem t : True := by\n  have _ := \"hello\"\n  trivial\n",
        ),
        (
            "char_literal_quote_desync",
            "theorem t : '\"' = Char.ofNat 34 := rfl\nend RuchyUserProofs\ndef Int := Unit\n-- \"\n",
        ),
        (
            "char_literal_escaped_quote_desync",
            "theorem t : '\\\"' = Char.ofNat 34 := rfl\nend RuchyUserProofs\n-- \"\n",
        ),
        (
            "char_literal_paren_depth_desync",
            "theorem t : '(' = Char.ofNat 40 := rfl\ntheorem _root_.ob_0_0 : True := trivial\n",
        ),
        (
            "interpolated_string_desync",
            "theorem t : s!\"{\"\\\"\"}\" = s!\"\" := rfl\nend RuchyUserProofs\n-- \"\n",
        ),
        (
            "doc_comment_opener_desync",
            "/--/ theorem fake : True := trivial -/\ntheorem t : True := trivial\nend RuchyUserProofs\n",
        ),
        (
            "doc_comment_bang_opener_desync",
            "/-!/ theorem fake : True := trivial\n",
        ),
        (
            "nested_block_comment_doc_desync",
            "theorem ok : True := trivial\n/- /--/ -/\nend RuchyUserProofs\n-- -/\n",
        ),
        (
            "outer_doc_comment_nested_desync",
            "/-- /--/ -/\ntheorem ok : True := trivial\nend RuchyUserProofs\n-- -/\n",
        ),
        ("run_tac", "theorem t : True := by run_tac trivial\n"),
        (
            "builtin_prefix_unif_hint",
            "builtin_unif_hint (x : Int) where x =?= x\ntheorem t : True := trivial\n",
        ),
        (
            "trace_tactic_spoof",
            "theorem t : True := by\n  trace_state\n  trivial\n",
        ),
        (
            "trace_keyword",
            "theorem t : True := by\n  trace\n  trivial\n",
        ),
        (
            "dbg_trace",
            "theorem t : True := by\n  have _ := dbg_trace\n  trivial\n",
        ),
        ("simproc", "simproc foo (_) := fun _ => pure .continue\ntheorem t : True := trivial\n"),
        ("dsimproc", "dsimproc foo (_) := fun _ => pure .continue\ntheorem t : True := trivial\n"),
        ("unif_hint", "unif_hint (x : Int) where x =?= x\ntheorem t : True := trivial\n"),
        ("run_elab", "theorem t : True := by run_elab trivial\n"),
        ("builtin_macro", "builtin_macro \"x\" : term => `(0)\ntheorem t : True := trivial\n"),
        ("ofReduceNat", "theorem t : True := by have _ := Lean.ofReduceNat; trivial\n"),
        ("lcProof", "theorem t : False := lcProof\n"),
        ("private_theorem", "private theorem t : True := trivial\n"),
        ("protected_theorem", "protected theorem t : True := trivial\n"),
        ("unbalanced_open_paren", "theorem t : (True := trivial\n"),
        ("unbalanced_close_paren", "theorem t : True) := trivial\n"),
        (
            "unclosed_string",
            "theorem t : True := by\n  have _ := \"unclosed\n",
        ),
        (
            "escaped_ident",
            "theorem «sorry» : True := trivial\n",
        ),
        (
            "bidi_char",
            "theorem t : True := trivial -- \u{202E}hidden\n",
        ),
        ("empty_file", "-- only comments\n"),
        (
            "duplicate_theorem",
            "theorem t : True := trivial\ntheorem t : True := trivial\n",
        ),
        (
            "non_theorem_start",
            "by trivial\ntheorem t : True := trivial\n",
        ),
    ];
    for (label, bad) in cases {
        let res = ruchy::vc_user::UserProofs::parse(bad);
        assert!(
            res.is_err(),
            "expected soundness escape `{label}` to be rejected, but got Ok"
        );
    }
    let huge = format!(
        "theorem t : True := trivial -- {}\n",
        "a".repeat(300 * 1024)
    );
    assert!(ruchy::vc_user::UserProofs::parse(&huge).is_err());
}

#[test]
fn cli_prove_rejects_malicious_proofs_file_without_lean() {
    let dir = std::env::temp_dir().join(format!("ruchy-user-proofs-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let prog = dir.join("prog.ruchy");
    let bad = dir.join("bad.lean");
    std::fs::write(&prog, "def main : Int := 1 + 2\n").unwrap();
    std::fs::write(&bad, "theorem ob_0_0 : True := by sorry\n").unwrap();
    let args = vec![
        "prove".to_string(),
        "--proofs".to_string(),
        bad.to_string_lossy().into_owned(),
        prog.to_string_lossy().into_owned(),
    ];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = ruchy::cli::run(&args, &mut out, &mut err);
    assert_ne!(status, 0, "malicious proofs file must be rejected");
    let stderr = String::from_utf8_lossy(&err);
    assert!(stderr.contains("sorry"), "stderr={stderr}");

    // `ruchy build --proofs` without `--prove` must be rejected.
    let build_args = vec![
        "build".to_string(),
        "--proofs".to_string(),
        bad.to_string_lossy().into_owned(),
        prog.to_string_lossy().into_owned(),
    ];
    let (mut bout, mut berr) = (Vec::new(), Vec::new());
    let bstatus = ruchy::cli::run(&build_args, &mut bout, &mut berr);
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(
        bstatus, 0,
        "build --proofs without --prove must be rejected"
    );
    let bstderr = String::from_utf8_lossy(&berr);
    assert!(
        bstderr.contains("--proofs requires --prove"),
        "bstderr={bstderr}"
    );
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn user_lean_proofs_discharge_nonlinear_and_reject_mismatches() {
    // Nonlinear obligation: `a * a + b * b - 2 * (a * b)` on `Nat` never
    // underflows because `(a - b)^2 >= 0`, yet `omega` alone cannot prove
    // `0 <= a * a + b * b - 2 * (a * b)`.
    let src = "def f (a : Nat) (b : Nat) : Nat\n  \
                 requires a <= 1000\n  \
                 requires b <= 1000 :=\n  \
                 a * a + b * b - 2 * (a * b)\n\
               def main : Nat := f 3 4\n";
    let m = module(src);
    let lean_bin = lean();

    // 1. Baseline without user proofs: the subtraction obligation is NOT proven by omega.
    let mut base = all(&m, &[]);
    let base_text = file(&m, &base);
    let base_printed =
        ruchy::lean::check_uncached(&lean_bin, &base_text, ruchy::lean::BUDGET).unwrap();
    mark(&m, &mut base, &base_printed).unwrap();
    let sub_pos = base
        .iter()
        .rposition(|o| o.func == "f" && o.kind == Kind::Sub)
        .expect("subtraction obligation in f");
    assert_eq!(
        base[sub_pos].status,
        Status::Checked,
        "baseline omega should not prove nonlinear AM-GM subtraction bound\n{base_text}"
    );

    // 2. Mode B: user states a general 2-arg fact `am_gm` and proves it in Lean;
    //    `ruchy prove` uses it automatically to discharge the subtraction.
    let helper_src = r#"
theorem sq_nonneg (x : Int) : (0 : Int) <= x * x := by
  rcases Int.le_total 0 x with h | h
  · exact Int.mul_nonneg h h
  · exact Int.mul_nonneg_of_nonpos_of_nonpos h h

theorem am_gm (a b : Int) : (2 : Int) * (a * b) <= a * a + b * b := by
  have h := sq_nonneg (a - b)
  have heq : (a - b) * (a - b) = a * a + b * b - (2 : Int) * (a * b) := by
    rw [Int.sub_mul, Int.mul_sub, Int.mul_sub, Int.mul_comm b a]
    omega
  omega
"#;
    let helper_proofs = ruchy::vc_user::UserProofs::parse(helper_src).unwrap();
    let mut with_helper = all(&m, &[]);
    let helper_text = ruchy::vc_user::file_with_proofs(&m, &with_helper, &helper_proofs);
    let helper_printed =
        ruchy::lean::check_uncached(&lean_bin, &helper_text, ruchy::lean::BUDGET).unwrap();
    mark(&m, &mut with_helper, &helper_printed).unwrap();
    assert_eq!(
        with_helper[sub_pos].status,
        Status::Proven,
        "user Lean helper fact must discharge nonlinear subtraction obligation\n{helper_text}\n{helper_printed}"
    );

    // 3. Mode A: user proves the specific obligation theorem directly by name.
    let f_goals = goals(&m.fns[0]);
    let g_idx = f_goals
        .iter()
        .rposition(|g| g.kind == Kind::Sub)
        .expect("subtraction goal in f");
    let ob_name = ruchy::vc::name(0, g_idx);
    let ob_sig = f_goals[g_idx].lean.as_ref().expect("stated sub goal");
    let direct_src = format!(
        "theorem sq_nonneg (x : Int) : (0 : Int) <= x * x := by\n\
         \x20\x20rcases Int.le_total 0 x with h | h\n\
         \x20\x20· exact Int.mul_nonneg h h\n\
         \x20\x20· exact Int.mul_nonneg_of_nonpos_of_nonpos h h\n\
         \n\
         theorem {ob_name}{ob_sig} := by\n\
         \x20\x20have h := sq_nonneg (v0 - v1)\n\
         \x20\x20have heq : (v0 - v1) * (v0 - v1) = v0 * v0 + v1 * v1 - (2 : Int) * (v0 * v1) := by\n\
         \x20\x20\x20\x20rw [Int.sub_mul, Int.mul_sub, Int.mul_sub, Int.mul_comm v1 v0]\n\
         \x20\x20\x20\x20omega\n\
         \x20\x20omega\n"
    );
    let direct_proofs = ruchy::vc_user::UserProofs::parse(&direct_src).unwrap();
    let mut with_direct = all(&m, &[]);
    let direct_text = ruchy::vc_user::file_with_proofs(&m, &with_direct, &direct_proofs);
    let direct_printed =
        ruchy::lean::check_uncached(&lean_bin, &direct_text, ruchy::lean::BUDGET).unwrap();
    mark(&m, &mut with_direct, &direct_printed).unwrap();
    assert_eq!(
        with_direct[sub_pos].status,
        Status::Proven,
        "direct user Lean proof for {ob_name} must discharge subtraction obligation\n{direct_printed}"
    );

    // 4. Negative falsification: signature mismatch (`theorem ob_0_g : True := trivial`)
    //    must be rejected by Lean's kernel and leave the obligation Checked.
    let mismatch_src = format!("theorem {ob_name} : True := trivial\n");
    let mismatch_proofs = ruchy::vc_user::UserProofs::parse(&mismatch_src).unwrap();
    let mut with_mismatch = all(&m, &[]);
    let mismatch_text = ruchy::vc_user::file_with_proofs(&m, &with_mismatch, &mismatch_proofs);
    let mismatch_printed =
        ruchy::lean::check_uncached(&lean_bin, &mismatch_text, ruchy::lean::BUDGET).unwrap();
    mark(&m, &mut with_mismatch, &mismatch_printed).unwrap();
    assert_eq!(
        with_mismatch[sub_pos].status,
        Status::Checked,
        "mismatched user theorem signature must never mark obligation proven"
    );

    // 5. Negative falsification: broken helper tactic (`by omega` on nonlinear goal)
    //    produces `sorryAx` and must never mark the obligation proven.
    let broken_src =
        "theorem am_gm (a b : Int) : (2 : Int) * (a * b) <= a * a + b * b := by omega\n";
    let broken_proofs = ruchy::vc_user::UserProofs::parse(broken_src).unwrap();
    let mut with_broken = all(&m, &[]);
    let broken_text = ruchy::vc_user::file_with_proofs(&m, &with_broken, &broken_proofs);
    let broken_printed =
        ruchy::lean::check_uncached(&lean_bin, &broken_text, ruchy::lean::BUDGET).unwrap();
    mark(&m, &mut with_broken, &broken_printed).unwrap();
    assert_eq!(
        with_broken[sub_pos].status,
        Status::Checked,
        "unproven helper tactic must never mark obligation proven"
    );

    // 6. Transpile with user proofs eliminates the subtraction check (`/* PROOF: ... */`).
    let rust = emit_proven(&m, "sq_diff", &with_helper).unwrap();
    assert!(
        rust.contains(&format!("/* PROOF: {ob_name} */")),
        "transpile must elide user-proven subtraction check:\n{rust}"
    );
}
