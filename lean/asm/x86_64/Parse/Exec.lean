import Parse.Code
import Parse.Sums

/-!
What the runs of `parse` have in common: the invariant, and pairs of instructions that the
code has several times with other registers.
-/

namespace Parse

open Kraken.X64 Asm
open Ruchy (parse ahead part)

/-- A call of `parse`. -/
structure Ctx extends Asm.Ctx code where
  h_res : res = parse (xs.map UInt8.toBitVec) % 2 ^ 64

/-- What is left of the text from byte `o` on. -/
def Ctx.rest (C : Ctx) (o : Nat) : List (BitVec 8) := (C.xs.map UInt8.toBitVec).drop o

variable {C : Ctx} {v u : V} {o k n n' : Nat} {rel rel' : Int64}

theorem byte_rest (C : Ctx) (o i : Nat) : C.byte (o + i) = at_ (C.rest o) i := by
  rw [Ctx.rest, at_drop]
  simp only [Asm.Ctx.byte, at_, List.getD_eq_getElem?_getD, List.getElem?_map]
  cases C.xs[o + i]? <;> rfl

theorem rest_cons (C : Ctx) {o : Nat} (h : o < C.xs.length) :
    C.rest o = C.byte o :: C.rest (o + 1) := by
  rw [Ctx.rest, List.drop_eq_getElem_cons (by simpa using h)]
  simp [Ctx.rest, Asm.Ctx.byte, List.getD_eq_getElem?_getD, h]

theorem rest_end (C : Ctx) {o : Nat} (h : C.xs.length ≤ o) : C.rest o = [] :=
  List.drop_of_length_le (by simpa using h)

/-- The registers while the code runs: `rdi` points to byte `o`, `rsi` is the number of
bytes from there on, and `ymm6` and `ymm7` have the constants. -/
structure Inv (C : Ctx) (v : V) (o : Nat) : Prop where
  le : o ≤ C.xs.length
  rdi : v.g .rdi = C.p + .ofNat 64 o
  rsi : v.g .rsi = .ofNat 64 (C.xs.length - o)
  keep : Keep C.toCtx v.g
  mm6 : ∀ i, i < 32 → (v.q .mm6).lane 8 i = 48#8
  mm7 : v.q .mm7 = 0#512

theorem Inv.rsi_toNat (h : Inv C v o) : (v.g .rsi).toNat = C.xs.length - o := by
  rw [h.rsi, toNat_ofNat_lt (by have := C.h_len; omega)]

/-- The invariant at `.Lturn`. -/
structure Turn (C : Ctx) (v : V) (o : Nat) : Prop extends Inv C v o where
  sum : v.g .rax + six v.q + .ofNat 64 (parse (C.rest o)) = .ofNat 64 (parse (C.rest 0))

/-- The invariant at `.Ldigit`: `rdx` is the number so far that byte `o` is in. -/
structure Digit (C : Ctx) (v : V) (o : Nat) : Prop extends Inv C v o where
  sum : v.g .rax + six v.q +
    (v.g .rdx * .ofNat 64 (10 ^ ahead (C.rest o)) + .ofNat 64 (parse (C.rest o))) =
      .ofNat 64 (parse (C.rest 0))

theorem upd_upd {α β : Type} [DecidableEq α] (f : α → β) (d : α) (x y : β) :
    upd (upd f d y) d x = upd f d x := by
  funext r; unfold upd; split <;> rfl

/-! ### Two instructions at a time -/

/-- `vpcmpgtb d, ymm6, [rdi + m]` and `vpandn d, d, a`: the bytes of `a` stay where there
is a digit `m` places on. -/
theorem E_ifDigit {d a : RegMm} {e : Int64} (hd : listing.lookup k = some ⟨.avx .W64 .W256
      (.vpcmpgt .W8 (.avx (.ymm d)) (.avx (.ymm .mm6)) (.mem (ptr .rdi e))), n, rel⟩)
    (hd' : listing.lookup (k + n) = some ⟨.avx .W64 .W256
      (.vpandn (.avx (.ymm d)) (.avx (.ymm d)) (.avx (.ymm a))), n', rel'⟩)
    (m : Nat) (he : e.toBitVec = .ofNat 64 m) (had : a ≠ d)
    (h_rdi : v.g .rdi = C.p + .ofNat 64 o) (hl : o + m + 32 ≤ C.xs.length)
    (h6 : ∀ i, i < 32 → (v.q .mm6).lane 8 i = 48#8)
    (h : ∀ x, (∀ i, i < 32 →
        x.lane 8 i = ifDigit (at_ (C.rest o) (m + i)) ((v.q a).lane 8 i)) →
      C.E (k + n + n') ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_vpcmpgtb_mem (w := .W256) hd (o + m) hl (addr_start h_rdi he) fun y hy => ?_
  refine E_vpandn (w := .W256) hd' fun x hx => ?_
  rw [upd_upd]
  refine h x fun i hi => ?_
  rw [hx i hi, ← byte_rest, ← Nat.add_assoc]
  simp only [upd, ite_true, had, ite_false]
  rw [hy i hi, h6 i hi, ifDigit]

/-- `vpsadbw d, d, ymm7` and `vpaddq s, d, s`: the bytes of `d` are added to the sum `s`. -/
theorem E_addUp {d s : RegMm} (hd : listing.lookup k = some ⟨.avx .W64 .W256
      (.vpsadbw (.avx (.ymm d)) (.avx (.ymm d)) (.avx (.ymm .mm7))), n, rel⟩)
    (hd' : listing.lookup (k + n) = some ⟨.avx .W64 .W256
      (.vpadd .W64 (.avx (.ymm s)) (.avx (.ymm d)) (.avx (.ymm s))), n', rel'⟩)
    (hds : s ≠ d) (h7 : v.q .mm7 = 0#512) {j : Nat} {ys : List (BitVec 8)}
    (hb : ∀ i, i < 32 → (v.q d).lane 8 i = .ofNat 8 (adds ys j i))
    (h : ∀ x y, tot x = tot (v.q s) + .ofNat 64 (part j 32 ys) →
      C.E (k + n + n') ⟨v.g, upd (upd v.q d y) s x, v.c, v.z⟩) : C.E k v := by
  refine E_vpsadbw (w := .W256) hd h7 fun y hy => ?_
  refine E_vpaddq (w := .W256) hd' fun x hx => ?_
  refine h x y ?_
  rw [part_eq, ← tot_bytes (x := v.q d) (y := y) (fun i hi => hy i (show 8 * i < 32 by omega))
    fun i hi => by rw [hb i hi, BitVec.toNat_ofNat, Nat.mod_eq_of_lt (adds_lt ..)]]
  refine (tot_add fun i hi => hx i (show 8 * i < 32 by omega)).trans ?_
  simp only [upd, ite_true, hds, ite_false]
  exact BitVec.add_comm ..

theorem E_add {d a b : RegMm} (hd : listing.lookup k = some ⟨.avx .W64 .W256
      (.vpadd .W64 (.avx (.ymm d)) (.avx (.ymm a)) (.avx (.ymm b))), n, rel⟩)
    (h : ∀ x, tot x = tot (v.q a) + tot (v.q b) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v :=
  E_vpaddq (w := .W256) hd fun x hx => h x (tot_add fun i hi => hx i (show 8 * i < 32 by omega))

theorem E_shl3 {d a : RegMm} (hd : listing.lookup k = some ⟨.avx .W64 .W256
      (.vpsll .W64 (.avx (.ymm d)) (.avx (.ymm a)) (.imm8 (.int64 3))), n, rel⟩)
    (h : ∀ x, tot x = 8#64 * tot (v.q a) → C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v :=
  E_vpsllq (w := .W256) hd 3 rfl (by decide) fun x hx =>
    h x (tot_shl fun i hi => hx i (show 8 * i < 32 by omega))

/-- Four instructions: ten times the sum `a` is added to the sum `s`. -/
theorem E_addTen {a s : RegMm} {n1 n2 n3 n4 : Nat} {r1 r2 r3 r4 : Int64}
    (hd1 : listing.lookup k = some ⟨.avx .W64 .W256
      (.vpsll .W64 (.avx (.ymm .mm8)) (.avx (.ymm a)) (.imm8 (.int64 3))), n1, r1⟩)
    (hd2 : listing.lookup (k + n1) = some ⟨.avx .W64 .W256
      (.vpadd .W64 (.avx (.ymm a)) (.avx (.ymm a)) (.avx (.ymm a))), n2, r2⟩)
    (hd3 : listing.lookup (k + n1 + n2) = some ⟨.avx .W64 .W256
      (.vpadd .W64 (.avx (.ymm a)) (.avx (.ymm .mm8)) (.avx (.ymm a))), n3, r3⟩)
    (hd4 : listing.lookup (k + n1 + n2 + n3) = some ⟨.avx .W64 .W256
      (.vpadd .W64 (.avx (.ymm s)) (.avx (.ymm s)) (.avx (.ymm a))), n4, r4⟩)
    (ha : a ≠ .mm8) (hs : s ≠ .mm8) (hsa : s ≠ a)
    (h : ∀ w y x, tot x = tot (v.q s) + (8#64 * tot (v.q a) + (tot (v.q a) + tot (v.q a))) →
      C.E (k + n1 + n2 + n3 + n4) ⟨v.g, upd (upd (upd v.q .mm8 w) a y) s x, v.c, v.z⟩) :
    C.E k v := by
  refine E_shl3 hd1 fun w hw => ?_
  refine E_add hd2 fun z hz => ?_
  refine E_add hd3 fun y hy => ?_
  refine E_add hd4 fun x hx => ?_
  simp only [upd, ite_true, ha, hs, hsa, ha.symm, ite_false] at hz hy hx
  dsimp only
  rw [upd_upd]
  exact h w y x (by rw [hx, hy, hw, hz])

end Parse
