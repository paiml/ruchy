import Ruchy.Rel
import Ruchy.Prims
/-!
The Ruchy function that adds the numbers of a text, `parse.ruchy`, means a sum
over the digits: each digit counts for itself, times ten for every digit that
follows it directly. A digit looks only at what is behind it, so a text may be
cut at any place, and that is what the proofs about machine code use.
-/
namespace Ruchy

/-- `parse.ruchy`, as `ruchy judge --lean` prints it. A test compares the two. -/
def parseProg : Prog := [
  { name := "main", params := [], body := [
      .const 0 (.nat 49),
      .const 1 (.nat 50),
      .const 2 (.nat 44),
      .const 3 (.nat 51),
      .agg 4 [0, 1, 2, 3],
      .call 5 "parse" [4],
      .ret 5] },
  { name := "parse", params := [0], body := [
      .const 1 (.nat 0),
      .move 2 1,
      .const 3 (.nat 0),
      .move 4 3,
      .const 5 (.nat 0),
      .len 6 0,
      .for_ false 7 5 6 [
        .index 8 0 7,
        .const 9 (.nat 48),
        .bin 10 .ge 8 9,
        .ite 10 [
          .const 12 (.nat 10),
          .prim 13 "wrapping_mul" [4, 12],
          .const 14 (.nat 48),
          .prim 15 "wrapping_sub" [8, 14],
          .prim 16 "wrapping_add" [13, 15],
          .move 4 16,
          .agg 17 [],
          .move 11 17] [
          .prim 18 "wrapping_add" [2, 4],
          .move 2 18,
          .const 19 (.nat 0),
          .move 4 19,
          .agg 20 [],
          .move 11 20]],
      .prim 21 "wrapping_add" [2, 4],
      .ret 21] }]

/-- The function `parse` of it. -/
def parseFn : Func := parseProg[1]

/-- How many digits stand at the start of a text. -/
def ahead : List (BitVec 8) → Nat
  | [] => 0
  | b :: xs => if 48 ≤ b.toNat then ahead xs + 1 else 0

/-- What one byte adds, before `xs`. -/
def worth (b : BitVec 8) (xs : List (BitVec 8)) : Nat :=
  if 48 ≤ b.toNat then (b.toNat - 48) * 10 ^ ahead xs else 0

/-- The sum of the numbers in a text. -/
def parse : List (BitVec 8) → Nat
  | [] => 0
  | b :: xs => worth b xs + parse xs

/-- A vector of bytes, as the program has it. -/
def text (xs : List (BitVec 8)) : Val := .agg (xs.map fun b => Val.nat b.toNat).toArray

/-! Whole numbers from 0 to 2^64 - 1, as the program's built-ins work on them. -/

@[irreducible] def add64 (a b : Nat) : Nat := (a + b) % 2 ^ 64
@[irreducible] def sub64 (a b : Nat) : Nat := (a + 2 ^ 64 - b) % 2 ^ 64
@[irreducible] def mul64 (a b : Nat) : Nat := a * b % 2 ^ 64

/-- What the three built-ins that the program uses give. -/
structure Wraps (prim : String → List Val → Out) : Prop where
  add : ∀ a b, prim "wrapping_add" [.nat a, .nat b] = .ok (.nat (add64 a b))
  sub : ∀ a b, prim "wrapping_sub" [.nat a, .nat b] = .ok (.nat (sub64 a b))
  mul : ∀ a b, prim "wrapping_mul" [.nat a, .nat b] = .ok (.nat (mul64 a b))

/-- The built-ins of the model are such. -/
theorem prims_wraps : Wraps prims := by
  constructor <;> intro a b <;> simp only [prims, add64, sub64, mul64]

/-- What the program holds when a digit has come: the sum so far, the number
that it is in, and what is behind. -/
def held (s f : Nat) (xs : List (BitVec 8)) : Nat := (s + f * 10 ^ ahead xs + parse xs) % 2 ^ 64

private theorem held_digit {b : BitVec 8} {s f : Nat} {xs : List (BitVec 8)} (h : 48 ≤ b.toNat) :
    held s (add64 (mul64 f 10) (sub64 b.toNat 48)) xs = held s f (b :: xs) := by
  have hq : f * 10 + (b.toNat - 48) =
      2 ^ 64 * ((f * 10 + (b.toNat - 48)) / 2 ^ 64) + add64 (mul64 f 10) (sub64 b.toNat 48) := by
    have := b.isLt
    simp only [add64, mul64, sub64]; omega
  generalize (f * 10 + (b.toNat - 48)) / 2 ^ 64 = q at hq
  generalize add64 (mul64 f 10) (sub64 b.toNat 48) = r at hq
  simp only [held, parse, worth, ahead, h, ite_true, Nat.pow_succ]
  generalize 10 ^ ahead xs = p
  generalize b.toNat - 48 = d at hq
  have e : s + f * (p * 10) + (d * p + parse xs) = s + r * p + parse xs + 2 ^ 64 * (q * p) := by
    have := congrArg (· * p) hq
    simp only [Nat.add_mul] at this
    rw [Nat.mul_comm p 10, ← Nat.mul_assoc f, ← Nat.mul_assoc (2 ^ 64)]
    omega
  rw [e, Nat.add_mul_mod_self_left]

private theorem held_other {b : BitVec 8} {s f : Nat} {xs : List (BitVec 8)} (h : ¬ 48 ≤ b.toNat) :
    held (add64 s f) 0 xs = held s f (b :: xs) := by
  simp only [held, parse, worth, ahead, h, ite_false, add64]
  omega

/-- The body of the loop. -/
private def turnOf (add sub mul : String) : List Op := [
  .index 8 0 7, .const 9 (.nat 48), .bin 10 .ge 8 9,
  .ite 10 [
    .const 12 (.nat 10), .prim 13 mul [4, 12], .const 14 (.nat 48), .prim 15 sub [8, 14],
    .prim 16 add [13, 15], .move 4 16, .agg 17 [], .move 11 17] [
    .prim 18 add [2, 4], .move 2 18, .const 19 (.nat 0), .move 4 19, .agg 20 [], .move 11 20]]

/-- A turn of the loop, for built-ins of any name and meaning: with those of the
program Lean's kernel would work out numbers to see that two values differ. -/
private theorem turn_any {c : Ctx} {add sub mul : String} {fa fs fm : Nat → Nat → Nat}
    (wa : ∀ a b, c.prim add [.nat a, .nat b] = .ok (.nat (fa a b)))
    (ws : ∀ a b, c.prim sub [.nat a, .nat b] = .ok (.nat (fs a b)))
    (wm : ∀ a b, c.prim mul [.nat a, .nat b] = .ok (.nat (fm a b))) {v : Val} {x k s f : Nat} {e : Env}
    (h0 : e 0 = v) (h2 : e 2 = .nat s) (h4 : e 4 = .nat f) (h7 : e 7 = .nat k) (hi : indexOf v (.nat k) = .ok (.nat x)) :
    ∃ e1, evalOps c (turnOf add sub mul) e = .next e1 ∧ e1 0 = v ∧
      e1 2 = .nat (if 48 ≤ x then s else fa s f) ∧ e1 4 = .nat (if 48 ≤ x then fa (fm f 10) (fs x 48) else 0) := by
  have hi : indexOf (e 0) (e 7) = .ok (.nat x) := by rw [h0, h7, hi]
  by_cases hb : 48 ≤ x
  · refine ⟨_, by
      simp [turnOf, evalOps, evalOp, hi, Out.into, Env.set, bin, natBin, hb, h4, wm, ws, wa]
      rfl, ?_⟩
    simp [Env.set, h0, h2, hb]
  · refine ⟨_, by
      simp [turnOf, evalOps, evalOp, hi, Out.into, Env.set, bin, natBin, hb, h2, h4, wa]
      rfl, ?_⟩
    simp [Env.set, h0, hb]

private theorem turn_next {c : Ctx} (w : Wraps c.prim) {xs : List (BitVec 8)} {x : BitVec 8} {k s f : Nat} {e : Env}
    (h0 : e 0 = text xs) (h2 : e 2 = .nat s) (h4 : e 4 = .nat f) (h7 : e 7 = .nat k)
    (hx : xs[k]? = some x) (rest : List (BitVec 8)) :
    ∃ e1 s1 f1, evalOps c (turnOf "wrapping_add" "wrapping_sub" "wrapping_mul") e = .next e1 ∧ e1 0 = text xs ∧
      e1 2 = .nat s1 ∧ e1 4 = .nat f1 ∧ held s1 f1 rest = held s f (x :: rest) := by
  obtain ⟨e1, he, g0, g2, g4⟩ := turn_any w.add w.sub w.mul h0 h2 h4 h7
    (x := x.toNat) (by simp [text, indexOf, placeOf, hx])
  refine ⟨e1, _, _, he, g0, g2, g4, ?_⟩
  by_cases hb : 48 ≤ x.toNat
  · simp only [hb, ite_true]; exact held_digit hb
  · simp only [hb, ite_false]; exact held_other hb

private theorem loop_next {c : Ctx} (w : Wraps c.prim) {xs : List (BitVec 8)} :
    ∀ (n k s f : Nat) (e : Env), k + n = xs.length → e 0 = text xs → e 2 = .nat s → e 4 = .nat f →
      ∃ e1 s1 f1, forN (evalOps c (turnOf "wrapping_add" "wrapping_sub" "wrapping_mul")) 7 .nat k n e = .next e1 ∧ e1 2 = .nat s1 ∧ e1 4 = .nat f1 ∧
        (s1 + f1) % 2 ^ 64 = held s f (xs.drop k)
  | 0, k, s, f, e, hk, _, h2, h4 => by
    refine ⟨_, s, f, rfl, by simp [Env.set, h2], by simp [Env.set, h4], ?_⟩
    rw [List.drop_of_length_le (by omega)]; simp [held, ahead, parse]
  | n + 1, k, s, f, e, hk, h0, h2, h4 => by
    have hlt : k < xs.length := by omega
    obtain ⟨e1, s1, f1, he, g0, g2, g4, g⟩ := turn_next (c := c) w (xs := xs) (x := xs[k]) (k := k) (s := s) (f := f)
      (e := e.set 7 (.nat k)) (by simp [Env.set, h0]) (by simp [Env.set, h2]) (by simp [Env.set, h4])
      (by simp [Env.set]) (List.getElem?_eq_getElem hlt) (xs.drop (k + 1))
    obtain ⟨e2, s2, f2, hf, i2, i4, i⟩ := loop_next w n (k + 1) s1 f1 e1 (by omega) g0 g2 g4
    refine ⟨e2, s2, f2, by rw [forN, he]; exact hf, i2, i4, ?_⟩
    rw [i, g, ← List.drop_eq_getElem_cons hlt]

/-- The registers before the loop. -/
private def start (xs : List (BitVec 8)) : Env :=
  ((((((Env.set (fun _ => .undef) 0 (text xs)).set 1 (.nat 0)).set 2 (.nat 0)).set 3 (.nat 0)).set 4 (.nat 0)).set 5
    (.nat 0)).set 6 (.nat xs.length)

/-- `parse xs` in Ruchy is the sum of the numbers, for every list of bytes that
a vector can hold. -/
theorem parse_means {prim : String → List Val → Out} (w : Wraps prim) (fuel : Nat) (xs : List (BitVec 8))
    (hl : xs.length < natEnd) :
    parseProg.run prim (fuel + 1) "parse" [text xs] = .ok (.nat (parse xs % 2 ^ 64)) := by
  let body := turnOf "wrapping_add" "wrapping_sub" "wrapping_mul"
  let c : Ctx := ⟨parseProg.run prim fuel, prim, fuel⟩
  obtain ⟨e1, s1, f1, he, h2, h4, h⟩ := loop_next (c := c) w (xs := xs) xs.length 0 0 0 (start xs) (by omega)
    (by simp [start, Env.set]) (by simp [start, Env.set]) (by simp [start, Env.set])
  have hloop : evalOp c (.for_ false 7 5 6 body) (start xs) = .next e1 := by
    rw [← he]
    simp [evalOp, turns, start, Env.set, hl, natEnd, body, turnOf, allKeep, Op.keeps]
  have hbody : evalOps c parseFn.body (Env.set (fun _ => .undef) 0 (text xs)) = .ret (.nat (parse xs % 2 ^ 64)) := by
    have hlen : lenOf (text xs) = .ok (.nat xs.length) := by simp [text, lenOf]
    have before : evalOps c [.const 1 (.nat 0), .move 2 1, .const 3 (.nat 0), .move 4 3, .const 5 (.nat 0), .len 6 0]
        (Env.set (fun _ => .undef) 0 (text xs)) = .next (start xs) := by
      simp [evalOps, evalOp, start, Env.set, hlen, Out.into]
    show evalOps c ([.const 1 (.nat 0), .move 2 1, .const 3 (.nat 0), .move 4 3, .const 5 (.nat 0), .len 6 0] ++
      [.for_ false 7 5 6 body, .prim 21 "wrapping_add" [2, 4], .ret 21]) _ = _
    rw [evalOps_append, before]
    show evalOps c [.for_ false 7 5 6 body, .prim 21 "wrapping_add" [2, 4], .ret 21] (start xs) = _
    simp only [evalOps, hloop]
    have : c.prim = prim := rfl
    simp only [evalOp, Env.set, h2, h4, this, List.map, w.add, Out.into]
    simp [add64, h, held]
  have hp : parseProg.find? (·.name = "parse") = some parseFn := rfl
  simp only [Prog.run, hp]
  show Func.run c parseFn _ = _
  simp only [Func.run]
  rw [show bindAll parseFn.params [text xs] = some (Env.set (fun _ => .undef) 0 (text xs)) from rfl]
  simp only [show parseFn.requires = [] from rfl, show parseFn.ensures = [] from rfl, evalConds, hbody]

end Ruchy
