import Ruchy.Ir
/-!
The built-ins that make, check, sum and convert, for running a program in
Lean. The proofs of the rewrites do not use them: those hold whatever the
built-ins do. A built-in that is not here is `stuck`.
-/
namespace Ruchy

def f64Of (x : UInt64) : Float := .ofBits x

/-- The smaller or, with `up`, the larger of two; a NaN if one is. -/
def f64Pick (up : Bool) (a b : Float) : Val :=
  if a.isNaN || b.isNaN then f64Val (0.0 / 0.0)
  else if a < b then f64Val (if up then b else a)
  else if b < a then f64Val (if up then a else b)
  else f64Val (if (a.toBits >>> 63 == 1) != up then a else b)

def sumOf : List Val → Out
  | xs => go xs (.f64 0)
where
  go : List Val → Val → Out
    | [], s => .ok s
    | x :: xs, s => match bin .add s x with
      | .ok s => go xs s
      | r => r

def prims (f : String) (args : List Val) : Out :=
  match f, args with
  | "zeros", [.nat n] => .ok (.agg (.replicate n (.f64 0)))
  | "fill", [.nat n, v] => .ok (.agg (.replicate n v))
  | "fin", [.agg xs, .nat i] => if i < xs.size then .ok (.nat i) else .fault (.index i xs.size)
  | "nat", [.nat n] => .ok (.nat n)
  | "sum", [.agg xs] => sumOf xs.toList
  | "int_to_f64", [.int i] => .ok (f64Val (Int64.ofInt i).toFloat)
  | "nat_to_f64", [.nat n] => .ok (f64Val n.toUInt64.toFloat)
  | "nat_to_f32", [.nat n] => .ok (f32Val n.toUInt64.toFloat32)
  | "f64_to_f32", [.f64 x] => .ok (f32Val (f64Of x).toFloat32)
  | "f32_to_f64", [.f32 x] => .ok (f64Val (Float32.ofBits x).toFloat)
  | "sqrt_f64", [.f64 x] => .ok (f64Val (f64Of x).sqrt)
  | "sqrt_f32", [.f32 x] => .ok (f32Val (Float32.ofBits x).sqrt)
  | "abs_f64", [.f64 x] => .ok (f64Val (f64Of x).abs)
  | "floor_f64", [.f64 x] => .ok (f64Val (f64Of x).floor)
  | "min_f64", [.f64 x, .f64 y] => .ok (f64Pick false (f64Of x) (f64Of y))
  | "max_f64", [.f64 x, .f64 y] => .ok (f64Pick true (f64Of x) (f64Of y))
  | "wrapping_add", [.nat a, .nat b] => .ok (.nat ((a + b) % 2 ^ 64))
  | "wrapping_sub", [.nat a, .nat b] => .ok (.nat ((a + 2 ^ 64 - b) % 2 ^ 64))
  | "wrapping_mul", [.nat a, .nat b] => .ok (.nat (a * b % 2 ^ 64))
  | _, _ => .stuck

/-! ### The text of a value -/

partial def Val.text : Val → String
  | .undef => "undef"
  | .nat n => s!"nat {n}"
  | .int i => s!"int {i}"
  | .f64 b => s!"f64 {b}"
  | .f32 b => s!"f32 {b}"
  | .bool b => s!"bool {b}"
  | .str b => s!"str {b}"
  | .agg xs => s!"({", ".intercalate (xs.toList.map Val.text)})"
  | .variant t xs => s!"{t}({", ".intercalate (xs.toList.map Val.text)})"

def Out.text : Out → String
  | .ok v => v.text
  | .fault .overflow => "fault: overflow"
  | .fault .divideByZero => "fault: divide by zero"
  | .fault (.index i n) => s!"fault: index {i} of {n}"
  | .fault (.requires f) => s!"fault: requires of {f}"
  | .fault (.ensures f) => s!"fault: ensures of {f}"
  | .fault .memory => "fault: memory"
  | .stuck => "stuck"
  | .timeout => "timeout"

end Ruchy
