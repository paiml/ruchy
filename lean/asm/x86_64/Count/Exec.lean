import Asm.Run
import Count.Code

/-!
What the runs of `count` have in common, and the instructions that compare with the byte
that is looked for.
-/

namespace Count

open Kraken.X64 Asm

/-- A call of `count`: `c` is the byte that is looked for. -/
structure Ctx extends Asm.Ctx code where
  c : UInt8
  h_res : res = xs.count c

variable {C : Ctx} {v : V} {k n : Nat} {rel : Int64}

/-- Is byte `i` equal to the byte that is looked for? -/
def Ctx.hit (C : Ctx) (i : Nat) : Bool := C.xs.getD i 0 == C.c

theorem count_eq (C : Ctx) : cnt C.hit C.xs.length = C.xs.count C.c :=
  cnt_list _ _ _ fun i hi => by simp [Ctx.hit, List.getD_eq_getElem?_getD, hi]

theorem byte_eq (C : Ctx) (i : Nat) : (C.byte i == C.c.toBitVec) = C.hit i := by
  rw [Bool.eq_iff_iff]
  simp only [Asm.Ctx.byte, Ctx.hit, beq_iff_eq, UInt8.toBitVec_inj]

/-- `cmp byte [m], r8`: the zero flag says whether byte `o` is a hit. -/
theorem E_cmp_hit {a : Reg64} {e : AddrExpr} (hd : listing.lookup k = some
      ⟨.regular .W64 .W8 (.cmp (.mem e) (.regOrMem (.reg (.low a .W8)))), n, rel⟩)
    (o : Nat) (ho : o < C.xs.length)
    (he : v.addr e = some (C.p + .ofNat 64 o)) (ha : (v.g a).setWidth 8 = C.c.toBitVec)
    (h : ∀ cf, C.E (k + n) ⟨v.g, v.q, cf, C.hit o⟩) : C.E k v :=
  E_cmp8 hd o ho he fun cf => by rw [ha, byte_eq]; exact h cf

/-- `vpcmpeqb d, a, [m]`, where every byte of `a` is the byte that is looked for: the
result has 255 for each hit from byte `o` on. -/
theorem E_vpcmpeqb_hit {w : AvxWidth} {a d : RegMm} {e : AddrExpr} (hd : listing.lookup k = some
      ⟨.avx .W64 w (.vpcmpeq .W8 (.avx (yr w d)) (.avx (yr w a)) (.mem e)), n, rel⟩)
    (o : Nat) (ho : o + w.bytes ≤ C.xs.length)
    (he : v.addr e = some (C.p + .ofNat 64 o))
    (ha : ∀ i, i < w.bytes → (v.q a).lane 8 i = C.c.toBitVec)
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = if C.hit (o + i) then 255#8 else 0#8) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v :=
  E_vpcmpeqb_mem hd o ho he fun x hx => h x fun i hi => by
    rw [hx i hi, ha i hi, eq8, ← byte_eq]
    simp only [beq_iff_eq, eq_comm (a := C.c.toBitVec)]

theorem E_ret' (hd : listing.lookup k = some ⟨.regular .W64 .W64 .ret, n, rel⟩)
    (hk : Keep C.toCtx v.g) (h : (v.g .rax).toNat = cnt C.hit C.xs.length) : C.E k v :=
  E_ret hd hk.rsp hk.saved (h.trans ((count_eq C).trans C.h_res.symm))

end Count
