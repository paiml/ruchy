import Parse.Exec

/-!
The second loop, which reads one number byte by byte, and the end of the function, which
puts the six sums together.
-/

namespace Parse

open Kraken.X64 Asm
open Ruchy (parse ahead)

variable {C : Ctx} {v : V} {o : Nat}

/-- After the last byte: `rdx` has the last number. -/
theorem finish (hk : Keep C.toCtx v.g)
    (h : v.g .rax + six v.q + v.g .rdx = .ofNat 64 (parse (C.rest 0))) : C.E 0x106 v := by
  refine E_add64 rfl fun _ _ => ?_
  refine E_addTen rfl rfl rfl rfl (by decide) (by decide) (by decide) fun _ _ y4 h4 => ?_
  refine E_addTen rfl rfl rfl rfl (by decide) (by decide) (by decide) fun _ _ y3 h3 => ?_
  refine E_addTen rfl rfl rfl rfl (by decide) (by decide) (by decide) fun _ _ y2 h2 => ?_
  refine E_addTen rfl rfl rfl rfl (by decide) (by decide) (by decide) fun _ _ y1 h1 => ?_
  refine E_shl3 rfl fun w hw => ?_
  refine E_add rfl fun e he => ?_
  refine E_add rfl fun y0 h0 => ?_
  have s : tot y0 = six v.q := six_eq v.q h4 h3 h2 h1 (he.trans (congrArg (· + tot y1) hw)) h0
  refine E_vswap rfl fun a a0 a1 => ?_
  refine E_vpaddq (w := .W256) rfl fun b hb => ?_
  refine E_vhigh rfl fun c hc => ?_
  refine E_vpaddq (w := .W128) rfl fun d hd => ?_
  refine E_vmovq_out rfl ?_
  refine E_add64 rfl fun _ _ => ?_
  refine E_vzeroupper rfl fun _ => ?_
  have t : d.lane 64 0 = tot y0 := by
    refine (hd 0 (by decide)).trans ?_
    show b.lane 64 0 + c.lane 64 0 = _
    rw [show c.lane 64 0 = b.lane 64 1 from hc,
      show b.lane 64 0 = y0.lane 64 0 + a.lane 64 0 from hb 0 (by decide),
      show b.lane 64 1 = y0.lane 64 1 + a.lane 64 1 from hb 1 (by decide),
      show a.lane 64 0 = y0.lane 64 2 from a0, show a.lane 64 1 = y0.lane 64 3 from a1, tot]
    ac_rfl
  have k : Keep C.toCtx (upd (upd (upd v.g .rax (v.g .rdx + v.g .rax)) .rcx (d.lane 64 0)) .rax
      (d.lane 64 0 + (v.g .rdx + v.g .rax))) := by keep hk
  refine E_ret rfl k.rsp k.saved ?_
  show (d.lane 64 0 + (v.g .rdx + v.g .rax)).toNat = _
  rw [t, s, show six v.q + (v.g .rdx + v.g .rax) = v.g .rax + six v.q + v.g .rdx by ac_rfl, h,
    BitVec.toNat_ofNat, C.h_res]
  rfl

/-- The loop over the bytes of one number. `r` bytes are left. After the byte that ends
the number the first loop goes on. -/
theorem number (next : ∀ u o', o < o' → Turn C u o' → C.E 0x2c u) :
    ∀ (r : Nat) {v : V} {i : Nat}, o ≤ i → i + r = C.xs.length → Digit C v i → C.E 0xe2 v
  | 0, v, i, _, hr, h => by
    have hs := h.rsi_toNat
    refine E_sub64i_cf rfl fun _ => ?_
    refine E_jb 0x106 rfl (by decide) (fun _ => ?_) (fun hc => ?_)
    · have sum := h.sum
      rw [rest_end C (by omega)] at sum
      have e : v.g .rax + six v.q + v.g .rdx = .ofNat 64 (parse (C.rest 0)) := by
        simpa [ahead, parse] using sum
      exact finish (by keep h.keep) e
    · exact absurd (show (v.g .rsi).toNat < 1 by omega) (of_decide_eq_false hc)
  | r + 1, v, i, ho, hr, h => by
    have hs := h.rsi_toNat
    refine E_sub64i_cf rfl fun _ => ?_
    refine E_jb 0x106 rfl (by decide) (fun hc => ?_) (fun _ => ?_)
    · have : (v.g .rsi).toNat < 1 := of_decide_eq_true hc
      omega
    refine E_movzx_mem rfl (i + 0) (by omega) (addr_start h.rdi rfl) fun b hb => ?_
    refine E_add64i rfl fun _ _ => ?_
    refine E_sub32i_cf rfl 48 rfl (show b.toNat < _ by have := (C.byte (i + 0)).isLt; omega)
      fun d hd => ?_
    have hb : b.toNat = (C.byte i).toNat := hb
    have hd : 48 ≤ b.toNat → d.toNat = b.toNat - 48 := hd
    have e_rdi : (1 : Int64).toBitVec + v.g .rdi = C.p + .ofNat 64 (i + 1) := by
      rw [h.rdi, BitVec.add_comm, BitVec.add_assoc, show (1 : Int64).toBitVec = .ofNat 64 1 from rfl,
        ← BitVec.ofNat_add]
    have e_rsi : v.g .rsi - (1 : Int64).toBitVec = .ofNat 64 (C.xs.length - (i + 1)) := by
      rw [h.rsi, show C.xs.length - i = C.xs.length - (i + 1) + 1 by omega, BitVec.ofNat_add]
      exact BitVec.add_sub_cancel ..
    have sum := h.sum
    rw [rest_cons C (show i < C.xs.length by omega)] at sum
    refine E_jb 0xfe rfl (by decide) (fun hc => ?_) (fun hc => ?_)
    · -- no digit
      have hc : b.toNat < 48 := of_decide_eq_true hc
      obtain ⟨h1, h2⟩ := other_step (b := C.byte i) (ys := C.rest (i + 1)) (by omega)
      refine E_add64 rfl fun _ _ => ?_
      refine E_jmp 0x2c rfl (by decide) (next _ (i + 1) (by omega) ?_)
      exact
        { le := by omega, rdi := e_rdi, rsi := e_rsi, keep := by keep h.keep, mm6 := h.mm6
          mm7 := h.mm7
          sum := by
            refine Eq.trans ?_ sum
            show v.g .rdx + v.g .rax + six v.q + _ = _
            rw [h1, h2, Nat.pow_zero, show BitVec.ofNat 64 1 = 1#64 from rfl, BitVec.mul_one]
            ac_rfl }
    · -- a digit
      have hc : ¬ b.toNat < 48 := of_decide_eq_false hc
      rw [digit_step _ (show 48 ≤ (C.byte i).toNat by omega)] at sum
      refine E_lea rfl (congrArg some (BitVec.add_zero _)) ?_
      refine E_lea rfl (congrArg some (BitVec.add_zero _)) ?_
      refine E_jmp 0xe2 rfl (by decide) (number next r (i := i + 1) (by omega) (by omega) ?_)
      exact
        { le := by omega, rdi := e_rdi, rsi := e_rsi, keep := by keep h.keep, mm6 := h.mm6
          mm7 := h.mm7
          sum := by
            refine Eq.trans ?_ sum
            rw [← hb, ← hd (by omega), BitVec.ofNat_toNat, BitVec.setWidth_eq]
            rfl }

/-- One number, from its first byte on, or from anywhere in it. -/
theorem one_number (next : ∀ u o', o < o' → Turn C u o' → C.E 0x2c u) (h : Turn C v o) :
    C.E 0xe0 v := by
  refine E_zero rfl ?_
  refine number next (C.xs.length - o) (Nat.le_refl o) (by have := h.le; omega) ?_
  exact
    { le := h.le, rdi := h.rdi, rsi := h.rsi, keep := by keep h.keep, mm6 := h.mm6, mm7 := h.mm7
      sum := by
        refine Eq.trans ?_ h.sum
        show v.g .rax + six v.q + (0#64 * _ + _) = _
        rw [BitVec.zero_mul, BitVec.zero_add] }

end Parse
