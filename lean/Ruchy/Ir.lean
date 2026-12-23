/-!
What Ruchy's IR means. The interpreter (`src/vm.rs`) is the specification;
this file says the same in Lean, and `tests/lean_ir.rs` runs both.

Two limits of the interpreter are not here: how deep calls may go and how
many registers they may hold. What a built-in does is a parameter, so what
is proven for a program holds whatever they do, as long as each gives the
same for the same arguments. The arithmetic of floats is Lean's own, which
is that of the processor and which no proof can look into.
-/
namespace Ruchy

abbrev Reg := Nat

/-- The numbers a `Nat` can hold are those below this one. -/
abbrev natEnd : Nat := 18446744073709551616

inductive Fault where
  | overflow
  | divideByZero
  | index (i : Int) (len : Nat)
  | requires (f : String)
  | ensures (f : String)
  | memory

/-- What a register holds; `undef` if nothing was written to it. -/
inductive Val where
  | undef
  | nat (n : Nat)
  | int (i : Int)
  | f64 (bits : UInt64)
  | f32 (bits : UInt32)
  | bool (b : Bool)
  | str (bytes : List UInt8)
  /-- A tuple, a record or a vector. -/
  | agg (items : Array Val)
  | variant (tag : Nat) (items : Array Val)
  deriving Inhabited

inductive BinOp where
  | add | sub | mul | div | rem | eq | ne | lt | le | gt | ge
  deriving DecidableEq

inductive UnOp where
  | neg | not
  deriving DecidableEq

inductive Op where
  | const (d : Reg) (v : Val)
  | move (d a : Reg)
  | bin (d : Reg) (op : BinOp) (a b : Reg)
  | un (d : Reg) (op : UnOp) (a : Reg)
  | call (d : Reg) (f : String) (args : List Reg)
  | prim (d : Reg) (f : String) (args : List Reg)
  | agg (d : Reg) (args : List Reg)
  | variant (d : Reg) (tag : Nat) (args : List Reg)
  | get (d a : Reg) (i : Nat)
  | isVariant (d a : Reg) (tag : Nat)
  | payload (d a : Reg) (tag i : Nat)
  | len (d a : Reg)
  | index (d a i : Reg)
  | setIndex (d a i v : Reg)
  | setField (d a : Reg) (i : Nat) (v : Reg)
  | ite (c : Reg) (t f : List Op)
  | block (b : List Op)
  | loop (b : List Op)
  /-- Counts `i` from what `lo` holds up to what `hi` holds, which is not
  reached: `Int`s if `z`, and `Nat`s otherwise. -/
  | for_ (z : Bool) (i lo hi : Reg) (b : List Op)
  | brk (n : Nat)
  | ret (a : Reg)

/-- What an operation or a call gives. `stuck` is a program that the checker
refuses, or an operation this file has no meaning for: nothing is claimed of
it. `timeout` is a `loop` or a chain of calls longer than was asked for. -/
inductive Out where
  | ok (v : Val)
  | fault (f : Fault)
  | stuck
  | timeout

abbrev Env := Reg → Val

def Env.set (e : Env) (d : Reg) (v : Val) : Env := fun r => if r = d then v else e r

inductive Res where
  | next (e : Env)
  | brk (n : Nat) (e : Env)
  | ret (v : Val)
  | fault (f : Fault)
  | stuck
  | timeout

def Out.into (d : Reg) (e : Env) : Out → Res
  | .ok v => .next (e.set d v)
  | .fault f => .fault f
  | .stuck => .stuck
  | .timeout => .timeout

/-- A `Nat` if it fits. -/
def natOut (n : Nat) : Out := if n < natEnd then .ok (.nat n) else .fault .overflow

/-- An `Int` if it fits. -/
def intOut (i : Int) : Out :=
  if -9223372036854775808 ≤ i ∧ i ≤ 9223372036854775807 then .ok (.int i) else .fault .overflow

def natBin (x y : Nat) : BinOp → Out
  | .add => natOut (x + y)
  | .sub => if y ≤ x then .ok (.nat (x - y)) else .fault .overflow
  | .mul => natOut (x * y)
  | .div => if y = 0 then .fault .divideByZero else .ok (.nat (x / y))
  | .rem => if y = 0 then .fault .divideByZero else .ok (.nat (x % y))
  | .eq => .ok (.bool (x = y))
  | .ne => .ok (.bool (x ≠ y))
  | .lt => .ok (.bool (x < y))
  | .le => .ok (.bool (x ≤ y))
  | .gt => .ok (.bool (y < x))
  | .ge => .ok (.bool (y ≤ x))

def intBin (x y : Int) : BinOp → Out
  | .add => intOut (x + y)
  | .sub => intOut (x - y)
  | .mul => intOut (x * y)
  | .div => if y = 0 then .fault .divideByZero else intOut (x.tdiv y)
  | .rem =>
    if y = 0 then .fault .divideByZero
    else if x = -9223372036854775808 ∧ y = -1 then .fault .overflow
    else .ok (.int (x.tmod y))
  | .eq => .ok (.bool (x = y))
  | .ne => .ok (.bool (x ≠ y))
  | .lt => .ok (.bool (x < y))
  | .le => .ok (.bool (x ≤ y))
  | .gt => .ok (.bool (y < x))
  | .ge => .ok (.bool (y ≤ x))

/-- There is one NaN. -/
def f64Val (x : Float) : Val := .f64 (if x.isNaN then 0x7ff8000000000000 else x.toBits)

def f32Val (x : Float32) : Val := .f32 (if x.isNaN then 0x7fc00000 else x.toBits)

/-- The remainder of floats is not in here. -/
def f64Bin (x y : Float) : BinOp → Out
  | .add => .ok (f64Val (x + y))
  | .sub => .ok (f64Val (x - y))
  | .mul => .ok (f64Val (x * y))
  | .div => .ok (f64Val (x / y))
  | .rem => .stuck
  | .eq => .ok (.bool (x == y))
  | .ne => .ok (.bool !(x == y))
  | .lt => .ok (.bool (x < y))
  | .le => .ok (.bool (x ≤ y))
  | .gt => .ok (.bool (y < x))
  | .ge => .ok (.bool (y ≤ x))

def f32Bin (x y : Float32) : BinOp → Out
  | .add => .ok (f32Val (x + y))
  | .sub => .ok (f32Val (x - y))
  | .mul => .ok (f32Val (x * y))
  | .div => .ok (f32Val (x / y))
  | .rem => .stuck
  | .eq => .ok (.bool (x == y))
  | .ne => .ok (.bool !(x == y))
  | .lt => .ok (.bool (x < y))
  | .le => .ok (.bool (x ≤ y))
  | .gt => .ok (.bool (y < x))
  | .ge => .ok (.bool (y ≤ x))

/-- Two numbers of one type, or two `Bool`s or strings compared. Whole
vectors are not in here. -/
def bin (op : BinOp) : Val → Val → Out
  | .nat x, .nat y => natBin x y op
  | .int x, .int y => intBin x y op
  | .f64 x, .f64 y => f64Bin (.ofBits x) (.ofBits y) op
  | .f32 x, .f32 y => f32Bin (.ofBits x) (.ofBits y) op
  | .bool x, .bool y =>
    match op with
    | .eq => .ok (.bool (x == y))
    | .ne => .ok (.bool (x != y))
    | _ => .stuck
  | .str x, .str y =>
    match op with
    | .eq => .ok (.bool (x == y))
    | .ne => .ok (.bool (x != y))
    | _ => .stuck
  | _, _ => .stuck

def un : UnOp → Val → Out
  | .not, .bool b => .ok (.bool !b)
  | .neg, .int i => intOut (-i)
  | .neg, .f64 x => .ok (f64Val (-Float.ofBits x))
  | .neg, .f32 x => .ok (f32Val (-Float32.ofBits x))
  | _, _ => .stuck

def lenOf : Val → Out
  | .agg xs => .ok (.nat xs.size)
  | .str b => .ok (.nat b.length)
  | _ => .stuck

/-- The place an index names. -/
def placeOf : Val → Option Int
  | .nat i => some i
  | .int i => some i
  | _ => none

def indexOf (a i : Val) : Out :=
  match a, placeOf i with
  | .agg xs, some i =>
    if 0 ≤ i then match xs[i.toNat]? with | some v => .ok v | none => .fault (.index i xs.size)
    else .fault (.index i xs.size)
  | .str b, some i =>
    if 0 ≤ i then match b[i.toNat]? with | some v => .ok (.nat v.toNat) | none => .fault (.index i b.length)
    else .fault (.index i b.length)
  | _, _ => .stuck

def setIndexOf (a i v : Val) : Out :=
  match a, placeOf i with
  | .agg xs, some i =>
    if 0 ≤ i ∧ i.toNat < xs.size then .ok (.agg (xs.setIfInBounds i.toNat v)) else .fault (.index i xs.size)
  | _, _ => .stuck

def getOf (i : Nat) : Val → Out
  | .agg xs => match xs[i]? with | some v => .ok v | none => .stuck
  | _ => .stuck

def setFieldOf (i : Nat) : Val → Val → Out
  | .agg xs, v => if i < xs.size then .ok (.agg (xs.setIfInBounds i v)) else .stuck
  | _, _ => .stuck

def isVariantOf (tag : Nat) : Val → Out
  | .variant t _ => .ok (.bool (t = tag))
  | _ => .stuck

def payloadOf (tag i : Nat) : Val → Out
  | .variant t xs => if t = tag then (match xs[i]? with | some v => .ok v | none => .stuck) else .stuck
  | _ => .stuck

/-- What the operations of a function need from outside. -/
structure Ctx where
  call : String → List Val → Out
  /-- The built-ins. -/
  prim : String → List Val → Out
  /-- The most turns a `loop` is followed. -/
  turns : Nat

/-- A `break` that left the innermost `block`, `loop` or `for`. -/
def Res.leave : Res → Res
  | .brk 0 e => .next e
  | .brk (n + 1) e => .brk n e
  | r => r

/-- The turns of a `for` from one value to another: the first, how many
there are, and what the counter holds in each. -/
def turns : Bool → Val → Val → Option (Nat × Nat × (Nat → Val))
  | false, .nat l, .nat h => if l < natEnd ∧ h < natEnd then some (l, h - l, .nat) else none
  | true, .int l, .int h => some (0, (h - l).toNat, fun k => .int (l + k))
  | _, _, _ => none

/-- The zero of the numbers a loop counts. -/
def Val.zero : Val → Val
  | .int _ => .int 0
  | _ => .nat 0

/-- `n` turns from turn `lo` on, where `i` holds `w k` in turn `k`. No program
can read `i` afterwards (`Module::verify`); here it is zero then. -/
def forN (body : Env → Res) (i : Reg) (w : Nat → Val) : (lo n : Nat) → Env → Res
  | lo, 0, e => .next (e.set i (w lo).zero)
  | lo, n + 1, e =>
    match body (e.set i (w lo)) with
    | .next e => forN body i w (lo + 1) n e
    | r => r.leave

def loopN (body : Env → Res) : Nat → Env → Res
  | 0, _ => .timeout
  | n + 1, e =>
    match body e with
    | .next e => loopN body n e
    | r => r.leave

/-! What runs instead when these are compiled: the same with the registers
in a table, so that a long loop does not make each read slower. -/

/-- What the first registers hold. -/
def Env.table (e : Env) : Array Val := Array.ofFn (n := 64) fun i => e i

/-- `e`, where `t` is its table. -/
def Env.over (t : Array Val) (e : Env) (r : Reg) : Val :=
  match t[r]? with
  | some v => v
  | none => e r

theorem Env.over_table (e : Env) : Env.over e.table e = e := by
  funext r
  simp only [Env.over, Env.table, Array.getElem?_ofFn]
  by_cases h : r < 64 <;> simp [h]

/- The table is made here and not in a function that gives an `Env`: such
a one would make it again for each register read. -/
def forT (body : Env → Res) (i : Reg) (w : Nat → Val) : (lo n : Nat) → Env → Res
  | lo, 0, e => .next (e.set i (w lo).zero)
  | lo, n + 1, e =>
    let t := e.table
    match body (Env.set (Env.over t e) i (w lo)) with
    | .next e => forT body i w (lo + 1) n e
    | r => r.leave

def loopT (body : Env → Res) : Nat → Env → Res
  | 0, _ => .timeout
  | n + 1, e =>
    let t := e.table
    match body (Env.over t e) with
    | .next e => loopT body n e
    | r => r.leave

@[csimp] theorem forN_forT : @forN = @forT := by
  funext body i w lo n e
  induction n generalizing lo e with
  | zero => rfl
  | succ n ih => simp only [forN, forT, Env.over_table]; split <;> first | exact ih _ _ | rfl

@[csimp] theorem loopN_loopT : @loopN = @loopT := by
  funext body n e
  induction n generalizing e with
  | zero => rfl
  | succ n ih => simp only [loopN, loopT, Env.over_table]; split <;> first | exact ih _ | rfl

mutual

/-- No operation writes a register that `p` holds of. -/
def Op.keeps (p : Reg → Bool) : Op → Bool
  | .const d _ | .move d _ | .bin d _ _ _ | .un d _ _ | .call d _ _ | .prim d _ _
  | .agg d _ | .variant d _ _ | .get d _ _ | .isVariant d _ _ | .payload d _ _ _
  | .len d _ | .index d _ _ | .setIndex d _ _ _ | .setField d _ _ _ => !p d
  | .ite _ t f => allKeep p t && allKeep p f
  | .block b | .loop b => allKeep p b
  | .for_ _ i _ _ b => !p i && allKeep p b
  | .brk _ | .ret _ => true

def allKeep (p : Reg → Bool) : List Op → Bool
  | [] => true
  | op :: ops => op.keeps p && allKeep p ops

end

mutual

def evalOp (c : Ctx) : Op → Env → Res
  | .const d v, e => .next (e.set d v)
  | .move d a, e => .next (e.set d (e a))
  | .bin d op a b, e => (bin op (e a) (e b)).into d e
  | .un d op a, e => (un op (e a)).into d e
  | .call d f args, e => (c.call f (args.map e)).into d e
  | .prim d f args, e => (c.prim f (args.map e)).into d e
  | .agg d args, e => .next (e.set d (.agg (args.map e).toArray))
  | .variant d t args, e => .next (e.set d (.variant t (args.map e).toArray))
  | .get d a i, e => (getOf i (e a)).into d e
  | .isVariant d a t, e => (isVariantOf t (e a)).into d e
  | .payload d a t i, e => (payloadOf t i (e a)).into d e
  | .len d a, e => (lenOf (e a)).into d e
  | .index d a i, e => (indexOf (e a) (e i)).into d e
  | .setIndex d a i v, e => (setIndexOf (e a) (e i) (e v)).into d e
  | .setField d a i v, e => (setFieldOf i (e a) (e v)).into d e
  | .ite r t f, e =>
    match e r with
    | .bool true => evalOps c t e
    | .bool false => evalOps c f e
    | _ => .stuck
  | .block b, e => (evalOps c b e).leave
  | .loop b, e => loopN (evalOps c b) c.turns e
  /- The interpreter reads `i` and `hi` again before each turn. Ruchy's
  programs never write them in the body, so what that does is not said. -/
  | .for_ z i lo hi b, e =>
    match turns z (e lo) (e hi) with
    | some (l, n, w) =>
      if i ≠ hi ∧ allKeep (fun r => r == i || r == hi) b then forN (evalOps c b) i w l n e
      else .stuck
    | none => .stuck
  | .brk n, e => .brk n e
  | .ret a, e => .ret (e a)

def evalOps (c : Ctx) : List Op → Env → Res
  | [], e => .next e
  | op :: ops, e =>
    match evalOp c op e with
    | .next e => evalOps c ops e
    | r => r

end

/-- A condition of a contract: operations, and the register that must be true. -/
structure Cond where
  ops : List Op
  reg : Reg

structure Func where
  name : String
  params : List Reg
  body : List Op
  requires : List Cond := []
  result : Reg := 0
  ensures : List Cond := []

abbrev Prog := List Func

def evalConds (c : Ctx) (f : Fault) : List Cond → Env → Out
  | [], _ => .ok (.bool true)
  | k :: ks, e =>
    match evalOps c k.ops e with
    | .next e => match e k.reg with
      | .bool true => evalConds c f ks e
      | .bool false => .fault f
      | _ => .stuck
    | .fault f => .fault f
    | .timeout => .timeout
    | _ => .stuck

def bindAll : List Reg → List Val → Option Env
  | [], [] => some fun _ => .undef
  | r :: rs, v :: vs => (bindAll rs vs).map (·.set r v)
  | _, _ => none

def Func.run (c : Ctx) (f : Func) (args : List Val) : Out :=
  match bindAll f.params args with
  | none => .stuck
  | some e =>
    match evalConds c (.requires f.name) f.requires e with
    | .ok _ => match evalOps c f.body e with
      | .ret v => match evalConds c (.ensures f.name) f.ensures (e.set f.result v) with
        | .ok _ => .ok v
        | r => r
      | .fault f => .fault f
      | .timeout => .timeout
      | _ => .stuck
    | r => r

/-- The call `f args` in `p`, with at most `fuel` calls in each other and
`fuel` turns of each `loop`. -/
def Prog.run (p : Prog) (prim : String → List Val → Out) : (fuel : Nat) → String → List Val → Out
  | 0, _, _ => .timeout
  | fuel + 1, f, args =>
    match p.find? (·.name = f) with
    | some g => g.run ⟨p.run prim fuel, prim, fuel⟩ args
    | none => .stuck

end Ruchy
