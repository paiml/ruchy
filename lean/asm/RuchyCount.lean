import Ruchy.Rel
/-!
The Ruchy function that counts, `count.ruchy`, means `List.count`. This is the
link between the program that a person writes and the theorems about machine
code.
-/
namespace Ruchy

/-- `count.ruchy`, as `ruchy judge --lean` prints it. A test compares the two. -/
def countProg : Prog := [
  { name := "main", params := [], body := [
      .const 0 (.nat 1),
      .const 1 (.nat 2),
      .const 2 (.nat 1),
      .agg 3 [0, 1, 2],
      .const 4 (.nat 1),
      .call 5 "count" [3, 4],
      .ret 5] },
  { name := "count", params := [0, 1], body := [
      .const 2 (.nat 0),
      .move 3 2,
      .const 4 (.nat 0),
      .len 5 0,
      .for_ false 6 4 5 [
        .index 7 0 6,
        .bin 8 .eq 7 1,
        .ite 8 [
          .const 9 (.nat 1),
          .bin 10 .add 3 9,
          .move 3 10,
          .agg 11 []] [],
        .agg 12 []],
      .move 13 3,
      .ret 13] }]

/-- The function `count` of it. -/
def countFn : Func := countProg[1]

/-- A vector of bytes, as the program has it. -/
def bytes (xs : List (BitVec 8)) : Val := .agg (xs.map fun b => Val.nat b.toNat).toArray

private def turnOf : List Op :=
  [.index 7 0 6, .bin 8 .eq 7 1,
    .ite 8 [.const 9 (.nat 1), .bin 10 .add 3 9, .move 3 10, .agg 11 []] [], .agg 12 []]

private theorem turn_next {c : Ctx} {xs : List (BitVec 8)} {b x : BitVec 8} {k s : Nat} {e : Env}
    (h0 : e 0 = bytes xs) (h1 : e 1 = .nat b.toNat) (h3 : e 3 = .nat s) (h6 : e 6 = .nat k)
    (hx : xs[k]? = some x) (hs : s + 1 < natEnd) :
    ∃ e1, evalOps c turnOf e = .next e1 ∧ e1 0 = bytes xs ∧ e1 1 = .nat b.toNat ∧
      e1 3 = .nat (s + if x == b then 1 else 0) := by
  have hi : indexOf (e 0) (e 6) = .ok (.nat x.toNat) := by
    rw [h0, h6]; simp [bytes, indexOf, placeOf, hx]
  by_cases hb : x = b
  · subst hb
    refine ⟨_, by
      simp [turnOf, evalOps, evalOp, hi, Out.into, Env.set, h1, bin, natBin, h3, natOut, hs]
      rfl, ?_⟩
    simp [Env.set, h0, h1]
  · have hn : ¬ x.toNat = b.toNat := fun h => hb (BitVec.eq_of_toNat_eq h)
    refine ⟨_, by
      simp [turnOf, evalOps, evalOp, hi, Out.into, Env.set, h1, bin, natBin, hn]
      rfl, ?_⟩
    simp [Env.set, h0, h1, h3, hb]

private theorem loop_next {c : Ctx} {xs : List (BitVec 8)} {b : BitVec 8} (hl : xs.length < natEnd) :
    ∀ (n k s : Nat) (e : Env), k + n = xs.length → s ≤ k → e 0 = bytes xs → e 1 = .nat b.toNat → e 3 = .nat s →
      ∃ e1, forN (evalOps c turnOf) 6 .nat k n e = .next e1 ∧ e1 3 = .nat (s + (xs.drop k).count b)
  | 0, k, s, e, hk, _, _, _, h3 => by
    refine ⟨_, rfl, ?_⟩
    rw [List.drop_of_length_le (by omega)]; simp [Env.set, h3]
  | n + 1, k, s, e, hk, hs, h0, h1, h3 => by
    have hlt : k < xs.length := by omega
    obtain ⟨e1, he, g0, g1, g3⟩ := turn_next (c := c) (xs := xs) (b := b) (x := xs[k]) (k := k) (s := s)
      (e := e.set 6 (.nat k)) (by simp [Env.set, h0]) (by simp [Env.set, h1]) (by simp [Env.set, h3]) (by simp [Env.set])
      (List.getElem?_eq_getElem hlt) (by omega)
    obtain ⟨e2, hf, g⟩ := loop_next hl n (k + 1) _ e1 (by omega) (by split <;> omega) g0 g1 g3
    refine ⟨e2, by rw [forN, he]; exact hf, ?_⟩
    rw [g, List.drop_eq_getElem_cons hlt, List.count_cons]
    congr 1; omega

/-- The registers before the loop. -/
private def start (xs : List (BitVec 8)) (b : BitVec 8) : Env :=
  (((((Env.set (fun _ => .undef) 1 (.nat b.toNat)).set 0 (bytes xs)).set 2 (.nat 0)).set 3 (.nat 0)).set 4
    (.nat 0)).set 5 (.nat xs.length)

/-- `count xs b` in Ruchy is `xs.count b`, for every list of bytes that a
vector can hold and every byte. -/
theorem count_means (prim : String → List Val → Out) (fuel : Nat) (xs : List (BitVec 8)) (b : BitVec 8)
    (hl : xs.length < natEnd) :
    countProg.run prim (fuel + 1) "count" [bytes xs, .nat b.toNat] = .ok (.nat (xs.count b)) := by
  let c : Ctx := ⟨countProg.run prim fuel, prim, fuel⟩
  obtain ⟨e1, he, h3⟩ := loop_next (c := c) (b := b) hl xs.length 0 0 (start xs b) (by omega) (by omega)
    (by simp [start, Env.set]) (by simp [start, Env.set]) (by simp [start, Env.set])
  have hloop : evalOp c (.for_ false 6 4 5 turnOf) (start xs b) = .next e1 := by
    rw [← he]
    simp [evalOp, turns, start, Env.set, hl, natEnd, turnOf, allKeep, Op.keeps]
  have hbody : evalOps c countFn.body (Env.set (Env.set (fun _ => .undef) 1 (.nat b.toNat)) 0 (bytes xs)) =
      .ret (.nat (xs.count b)) := by
    have hlen : lenOf (bytes xs) = .ok (.nat xs.length) := by simp [bytes, lenOf]
    have before : evalOps c [.const 2 (.nat 0), .move 3 2, .const 4 (.nat 0), .len 5 0]
        (Env.set (Env.set (fun _ => .undef) 1 (.nat b.toNat)) 0 (bytes xs)) = .next (start xs b) := by
      simp [evalOps, evalOp, start, Env.set, hlen, Out.into]
    show evalOps c ([.const 2 (.nat 0), .move 3 2, .const 4 (.nat 0), .len 5 0] ++
      [.for_ false 6 4 5 turnOf, .move 13 3, .ret 13]) _ = _
    rw [evalOps_append, before]
    show evalOps c [.for_ false 6 4 5 turnOf, .move 13 3, .ret 13] (start xs b) = _
    simp only [evalOps, hloop]
    simp [evalOp, Env.set, h3]
  have hp : countProg.find? (·.name = "count") = some countFn := rfl
  simp only [Prog.run, hp]
  show Func.run c countFn _ = _
  simp only [Func.run]
  rw [show bindAll countFn.params [bytes xs, .nat b.toNat] =
    some (Env.set (Env.set (fun _ => .undef) 1 (.nat b.toNat)) 0 (bytes xs)) from rfl]
  simp only [show countFn.requires = [] from rfl, show countFn.ensures = [] from rfl, evalConds, hbody]

end Ruchy
