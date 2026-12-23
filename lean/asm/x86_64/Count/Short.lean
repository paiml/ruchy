import Count.ExecV

/-!
Inputs of at most 64 bytes. From 4 bytes on, two windows of the same size, one at the
start and one at the end, cover the input. Each gives a mask with one bit for each byte.
The second mask is shifted to its place, and where the windows overlap, both masks have
the same bits, so that `or` does not count a byte twice.
-/

namespace Count

open Kraken.X64

variable {C : Ctx} {v : V} {n : Nat}

/-! ### Facts for all paths -/

/-- The registers that the function must give back have their values from the entry. -/
structure Keep (C : Ctx) (g : Reg64 → BitVec 64) : Prop where
  rsp : g .rsp = C.s0.regs.rsp
  saved : ∀ r ∈ saved, g r = C.s0.regs.get64 r

/-- The registers that the code writes. -/
def free : Reg64 → Bool
  | .rax | .rcx | .rdx | .rsi | .rdi => true
  | _ => false

/-- Writing one of the other registers does not disturb that. -/
theorem Keep.upd {g : Reg64 → BitVec 64} (h : Keep C g) {d : Reg64} {x : BitVec 64}
    (hd : free d = true) : Keep C (upd g d x) := by
  have ne : ∀ r, r ∈ Reg64.rsp :: Count.saved → Count.upd g d x r = g r := fun r hr => by
    unfold Count.upd
    rw [ite_eq_right (by rintro rfl; cases r <;> simp_all [Count.saved, free])]
  exact ⟨(ne _ (by simp)).trans h.rsp, fun r hr => (ne r (by simp [hr])).trans (h.saved r hr)⟩

macro "keep" h:term : tactic =>
  `(tactic| (repeat (refine Keep.upd ?_ rfl)) <;> exact $h)

theorem E_ret' {k n : Nat} {rel : Int64}
    (hd : listing.lookup k = some ⟨.regular .W64 .W64 .ret, n, rel⟩) (hk : Keep C v.g)
    (h : (v.g .rax).toNat = cnt C.hit C.xs.length) : C.E k v := E_ret hd hk.rsp hk.saved h

/-- The address `[rdi + e]`, when `rdi` points to byte `o`. -/
theorem addr_start {o m : Nat} {e : Int64} (h : v.g .rdi = C.p + .ofNat 64 o)
    (he : e.toBitVec = .ofNat 64 m) :
    v.addr (ptr .rdi e) = some (C.p + .ofNat 64 (o + m)) := by
  show some (v.g .rdi + e.toBitVec) = _
  rw [h, he, BitVec.add_assoc, ← BitVec.ofNat_add]

/-- The address `[rdi + rsi - m]`, when `rdi` points to byte `o` and `rsi` is `r`. -/
theorem addr_end {o r m : Nat} {e : Int64} (h : v.g .rdi = C.p + .ofNat 64 o)
    (hr : v.g .rsi = .ofNat 64 r) (he : .ofNat 64 m + e.toBitVec = 0#64) (hm : m ≤ o + r) :
    v.addr (ptr2 .rdi .rsi e) = some (C.p + .ofNat 64 (o + r - m)) := by
  show some (v.g .rdi + v.g .rsi + e.toBitVec) = _
  obtain ⟨d, hd⟩ := Nat.exists_eq_add_of_le hm
  rw [h, hr, BitVec.add_assoc C.p, ← BitVec.ofNat_add, hd, Nat.add_sub_cancel_left,
    Nat.add_comm m d, BitVec.ofNat_add, BitVec.add_assoc, BitVec.add_assoc, he, BitVec.add_zero]

/-- The top bit of 255 is set, that of 0 is not. -/
theorem msb_ite (b : Bool) : (if b then 255#8 else 0#8 : BitVec 8).msb = b := by cases b <;> rfl

theorem toNat_ofNat_lt {n : Nat} (h : n < 2 ^ 64) : (BitVec.ofNat 64 n).toNat = n := by
  rw [BitVec.toNat_ofNat, Nat.mod_eq_of_lt h]

/-- The mask of a comparison has a bit for each hit. -/
theorem mask_hit {w o : Nat} {m : BitVec 64} {x : BitVec 512}
    (hm : ∀ i, m.getLsbD i = (decide (i < w) && (x.lane 8 i).msb))
    (hx : ∀ i, i < w → x.lane 8 i = if C.hit (o + i) then 255#8 else 0#8) :
    ∀ i, m.getLsbD i = (decide (i < w) && C.hit (o + i)) := by
  intro i
  rw [hm]
  by_cases hi : i < w
  · rw [hx i hi, msb_ite]
  · simp [hi]

/-! ### Two windows -/

theorem two_windows {w N : Nat} {f : Nat → Bool} {x y z : BitVec 64} (h1 : w ≤ n)
    (h2 : n ≤ 2 * w) (h3 : n ≤ N)
    (hx : ∀ i, i < N → x.getLsbD i = (decide (i < w) && f i))
    (hy : ∀ i, i < N → y.getLsbD i = (decide (i < w) && f (n - w + i)))
    (hz : ∀ i, i < N → z.getLsbD i =
      (x.getLsbD i || (decide (n - w ≤ i) && y.getLsbD (i - (n - w))))) :
    cnt z.getLsbD N = cnt f n := by
  have h : ∀ i, i < N → z.getLsbD i = (decide (i < n) && f i) := by
    intro i hi
    rw [hz i hi, hx i hi, hy _ (by omega)]
    by_cases c1 : i < n - w
    · simp [show ¬ n - w ≤ i by omega, show i < w by omega, show i < n by omega]
    · rw [show n - w + (i - (n - w)) = i by omega]
      by_cases c2 : i < n
      · simp [show n - w ≤ i by omega, c2, show i - (n - w) < w by omega]
      · simp [c2, show ¬ i < w by omega, show ¬ i - (n - w) < w by omega]
  rw [cnt_congr h, cnt_below h3 fun i h _ => by simp [show ¬ i < n by omega]]
  exact cnt_congr fun i hi => by simp [hi]

/-- What holds when one of the paths begins: the arguments are in their registers, and
the first `w` bytes of `ymm0` are the byte that is looked for. -/
structure Entry (C : Ctx) (v : V) (n w : Nat) : Prop where
  len : C.xs.length = n
  rdi : v.g .rdi = C.p + .ofNat 64 0
  rsi : v.g .rsi = .ofNat 64 n
  keep : Keep C v.g
  mm0 : ∀ i, i < w → (v.q .mm0).lane 8 i = C.c.toBitVec

/-- 32 to 64 bytes. -/
theorem path32 (h : Entry C v n 32) (h1 : 32 ≤ n) (h2 : n ≤ 64) : C.E 0x19 v := by
  have hl := h.len
  have hr : (v.g .rsi).toNat = n := by rw [h.rsi, toNat_ofNat_lt (by omega)]
  refine E_vpcmpeqb_mem rfl (0 + 0) (by show _ + 32 ≤ _; omega) (addr_start h.rdi rfl) h.mm0
    fun x1 hx1 => ?_
  refine E_vpcmpeqb_mem rfl (0 + n - 32) (by show _ + 32 ≤ _; omega)
    (addr_end h.rdi h.rsi (m := 32) rfl (by omega)) h.mm0 fun x2 hx2 => ?_
  refine E_vpmovmskb rfl (by decide) fun m1 hm1 => ?_
  refine E_vpmovmskb rfl (by decide) fun m2 hm2 => ?_
  refine E_sub32i rfl 32 rfl (show (v.g .rsi).toNat < _ by omega)
    (show _ ≤ (v.g .rsi).toNat by omega) fun r _ hr' => ?_
  have hr'' : r.toNat = n - 32 := hr ▸ hr'
  refine E_shlx64 rfl (n - 32) (show r.toNat % 64 = _ by omega) fun m3 hm3 => ?_
  refine E_or64 rfl fun m4 _ hm4 => ?_
  refine E_popcnt64 rfl fun t _ ht => ?_
  refine E_vzeroupper rfl fun _ => ?_
  refine E_ret' rfl (by keep h.keep) (ht.trans ?_)
  have b1 := mask_hit (x := x1) hm1 hx1
  have b2 := mask_hit (x := x2) hm2 hx2
  simp only [Nat.zero_add] at b1 b2
  rw [hl]
  exact two_windows (x := m1) (y := m2) (z := m4) h1 h2 h2 (fun i _ => b1 i) (fun i _ => b2 i)
    fun i hi => (hm4 i hi).trans (congrArg (m1.getLsbD i || ·) (hm3 i hi))

/-- 16 to 31 bytes. -/
theorem path16 (h : Entry C v n 16) (h1 : 16 ≤ n) (h2 : n < 32) : C.E 0x136 v := by
  have hl := h.len
  have hr : (v.g .rsi).toNat = n := by rw [h.rsi, toNat_ofNat_lt (by omega)]
  refine E_vpcmpeqb_mem rfl (0 + 0) (by show _ + 16 ≤ _; omega) (addr_start h.rdi rfl) h.mm0
    fun x1 hx1 => ?_
  refine E_vpcmpeqb_mem rfl (0 + n - 16) (by show _ + 16 ≤ _; omega)
    (addr_end h.rdi h.rsi (m := 16) rfl (by omega)) h.mm0 fun x2 hx2 => ?_
  refine E_vpmovmskb rfl (by decide) fun m1 hm1 => ?_
  refine E_vpmovmskb rfl (by decide) fun m2 hm2 => ?_
  refine E_sub32i rfl 16 rfl (show (v.g .rsi).toNat < _ by omega)
    (show _ ≤ (v.g .rsi).toNat by omega) fun r _ hr' => ?_
  refine E_shlx32 rfl (n - 16) (hr ▸ hr') (by omega) fun m3 hm3 => ?_
  refine E_or32 rfl fun m4 _ hm4 => ?_
  refine E_popcnt32 rfl fun t _ ht => ?_
  refine E_ret' rfl (by keep h.keep) (ht.trans ?_)
  have b1 := mask_hit (x := x1) hm1 hx1
  have b2 := mask_hit (x := x2) hm2 hx2
  simp only [Nat.zero_add] at b1 b2
  rw [hl]
  exact two_windows (x := m1) (y := m2) (z := m4) h1 (by omega) (by omega) (fun i _ => b1 i)
    (fun i _ => b2 i) fun i hi => (hm4 i hi).trans (congrArg (m1.getLsbD i || ·) (hm3 i hi))

/-- A bit of the mask, when the comparison was between registers. -/
theorem mask_eq8 {w i j : Nat} {m : BitVec 64} {x y z : BitVec 512}
    (hm : ∀ i, m.getLsbD i = (decide (i < w) && (x.lane 8 i).msb))
    (hx : ∀ i, i < w → x.lane 8 i = eq8 (y.lane 8 i) (z.lane 8 i))
    (hz : ∀ i, i < w → z.lane 8 i = C.c.toBitVec) (hi : i < w)
    (hy : y.lane 8 i = (C.xs.getD j 0).toBitVec) : m.getLsbD i = C.hit j := by
  rw [hm, hx i hi, hz i hi, hy, eq8]
  simp only [UInt8.toBitVec_inj, Ctx.hit, hi, decide_true, Bool.true_and]
  by_cases h : C.xs.getD j 0 = C.c
  · rw [ite_eq_left h, h, beq_self_eq_true]; rfl
  · rw [ite_eq_right h, beq_eq_false_iff_ne.mpr h]; rfl

/-- 8 to 15 bytes: the two windows of 8 bytes go into one register. -/
theorem path8 (h : Entry C v n 16) (h1 : 8 ≤ n) (h2 : n < 16) : C.E 0x15c v := by
  have hl := h.len
  have hr : (v.g .rsi).toNat = n := by rw [h.rsi, toNat_ofNat_lt (by omega)]
  refine E_vmov_mem rfl (0 + 0) (by show _ + 8 ≤ _; omega) (addr_start h.rdi rfl) fun x1 hx1 => ?_
  refine E_vmov_mem rfl (0 + n - 8) (by show _ + 8 ≤ _; omega)
    (addr_end h.rdi h.rsi (m := 8) rfl (by omega)) fun x2 hx2 => ?_
  refine E_vlow8 rfl fun x3 h31 h32 => ?_
  refine E_vpcmpeqb rfl fun x4 hx4 => ?_
  refine E_vpmovmskb rfl (by decide) fun m hm => ?_
  have b1 : ∀ i, i < 8 → m.getLsbD i = C.hit i := fun i hi =>
    mask_eq8 (y := x3) (z := v.q .mm0) hm hx4 h.mm0 (show i < 16 by omega)
      ((h31 i hi).trans ((hx1 i hi).trans (by simp only [Nat.zero_add])))
  have b2 : ∀ i, i < 8 → m.getLsbD (8 + i) = C.hit (n - 8 + i) := fun i hi =>
    mask_eq8 (y := x3) (z := v.q .mm0) hm hx4 h.mm0 (show 8 + i < 16 by omega)
      ((h32 i hi).trans ((hx2 i hi).trans (by simp only [Nat.zero_add])))
  have b3 : ∀ i, 16 ≤ i → m.getLsbD i = false := fun i hi => (hm i).trans (by
    show (decide (i < 16) && _) = _
    simp [show ¬ i < 16 by omega])
  refine E_mov32 rfl fun m1 hm1 => ?_
  refine E_shr32i rfl 8 rfl (by decide) (by decide) fun m2 _ _ hm2 => ?_
  refine E_movzx rfl fun m3 hm3 => ?_
  refine E_sub32i rfl 8 rfl (show (v.g .rsi).toNat < _ by omega)
    (show _ ≤ (v.g .rsi).toNat by omega) fun r _ hr' => ?_
  refine E_shlx32 rfl (n - 8) (hr ▸ hr') (by omega) fun m4 hm4 => ?_
  refine E_or32 rfl fun m5 _ hm5 => ?_
  refine E_popcnt32 rfl fun t _ ht => ?_
  refine E_ret' rfl (by keep h.keep) (ht.trans ?_)
  rw [hl]
  refine two_windows (w := 8) (x := m3) (y := m2) (z := m5) h1 (by omega) (by omega)
    (fun i hi => (hm3 i hi).trans ?_) (fun i hi => (hm2 i hi).trans ?_)
    fun i hi => (hm5 i hi).trans (congrArg (m3.getLsbD i || ·) (hm4 i hi))
  · show (_ && m.getLsbD i) = _
    by_cases hi8 : i < 8
    · rw [b1 i hi8]
    · simp [hi8]
  · show (_ && m1.getLsbD (8 + i)) = _
    by_cases hi8 : i < 8
    · rw [hm1 _ (by omega)]
      show (_ && m.getLsbD (8 + i)) = _
      rw [b2 i hi8]; simp [hi8, show 8 + i < 32 by omega]
    · by_cases h32 : 8 + i < 32
      · rw [hm1 _ h32]
        show (_ && m.getLsbD (8 + i)) = _
        rw [b3 _ (by omega)]; simp [hi8]
      · simp [hi8, h32]

theorem getLsbD_and15 (y : BitVec 64) {i : Nat} (hi : i < 32) :
    ((y.setWidth 32 &&& (15 : Int64).toBitVec.setWidth 32).setWidth 64).getLsbD i =
      (decide (i < 4) && y.getLsbD i) := by
  have h : ∀ j, j < 32 → ((15 : Int64).toBitVec.setWidth 32).getLsbD j = decide (j < 4) := by decide
  rw [BitVec.getLsbD_setWidth, BitVec.getLsbD_and, h i hi, BitVec.getLsbD_setWidth, Bool.and_comm]
  simp [hi, show i < 64 by omega, Bool.and_comm]

/-- 4 to 7 bytes: the same with windows of 4 bytes. -/
theorem path4 (h : Entry C v n 16) (h1 : 4 ≤ n) (h2 : n < 8) : C.E 0x18e v := by
  have hl := h.len
  have hr : (v.g .rsi).toNat = n := by rw [h.rsi, toNat_ofNat_lt (by omega)]
  refine E_vmov_mem rfl (0 + 0) (by show _ + 4 ≤ _; omega) (addr_start h.rdi rfl) fun x1 hx1 => ?_
  refine E_vmov_mem rfl (0 + n - 4) (by show _ + 4 ≤ _; omega)
    (addr_end h.rdi h.rsi (m := 4) rfl (by omega)) fun x2 hx2 => ?_
  refine E_vlow4 rfl fun x3 h31 h32 => ?_
  refine E_vpcmpeqb rfl fun x4 hx4 => ?_
  refine E_vpmovmskb rfl (by decide) fun m hm => ?_
  have b1 : ∀ i, i < 4 → m.getLsbD i = C.hit i := fun i hi =>
    mask_eq8 (y := x3) (z := v.q .mm0) hm hx4 h.mm0 (show i < 16 by omega)
      ((h31 i hi).trans ((hx1 i hi).trans (by simp only [Nat.zero_add])))
  have b2 : ∀ i, i < 4 → m.getLsbD (4 + i) = C.hit (n - 4 + i) := fun i hi =>
    mask_eq8 (y := x3) (z := v.q .mm0) hm hx4 h.mm0 (show 4 + i < 16 by omega)
      ((h32 i hi).trans ((hx2 i hi).trans (by simp only [Nat.zero_add])))
  refine E_mov32 rfl fun m1 hm1 => ?_
  refine E_shr32i rfl 4 rfl (by decide) (by decide) fun m2 _ _ hm2 => ?_
  refine E_and32i rfl fun m3 hm3 => ?_
  refine E_and32i rfl fun m4 hm4 => ?_
  refine E_sub32i rfl 4 rfl (show (v.g .rsi).toNat < _ by omega)
    (show _ ≤ (v.g .rsi).toNat by omega) fun r _ hr' => ?_
  refine E_shlx32 rfl (n - 4) (hr ▸ hr') (by omega) fun m5 hm5 => ?_
  refine E_or32 rfl fun m6 _ hm6 => ?_
  refine E_popcnt32 rfl fun t _ ht => ?_
  refine E_ret' rfl (by keep h.keep) (ht.trans ?_)
  rw [hl]
  refine two_windows (w := 4) (x := m3) (y := m4) (z := m6) h1 (by omega) (by omega)
    (fun i hi => ?_) (fun i hi => ?_)
    fun i hi => (hm6 i hi).trans (congrArg (m3.getLsbD i || ·) (hm5 i hi))
  · rw [hm3, getLsbD_and15 _ hi]
    show (_ && m.getLsbD i) = _
    by_cases hi4 : i < 4
    · rw [b1 i hi4]
    · simp [hi4]
  · rw [hm4, getLsbD_and15 _ hi]
    show (_ && m2.getLsbD i) = _
    by_cases hi4 : i < 4
    · rw [hm2 i hi]
      show (_ && (_ && m1.getLsbD (4 + i))) = _
      rw [hm1 _ (by omega)]
      show (_ && (_ && m.getLsbD (4 + i))) = _
      rw [b2 i hi4]; simp [hi4, show 4 + i < 32 by omega]
    · simp [hi4]

theorem eq_ofNat {x : BitVec 64} {k : Nat} (h : x.toNat = k) : x = .ofNat 64 k := by
  rw [← h, BitVec.ofNat_toNat, BitVec.setWidth_eq]

/-- At most 3 bytes, one at a time from the last to the first. `r` bytes are left. -/
theorem byte_loop (hn : C.xs.length < 32) : ∀ (r : Nat) {v : V}, 0 < r → r ≤ C.xs.length →
    v.g .rdi = C.p + .ofNat 64 0 → v.g .rsi = .ofNat 64 r → Keep C v.g →
    (v.g .rdx).setWidth 8 = C.c.toBitVec →
    (v.g .rax).toNat + cnt C.hit r = cnt C.hit C.xs.length → C.E 0x1c4 v
  | 0, _, h, _, _, _, _, _, _ => absurd h (by decide)
  | r + 1, v, _, hr, h_rdi, h_rsi, hk, h_rdx, h_rax => by
    have hs : cnt C.hit (r + 1) = cnt C.hit r + (C.hit r).toNat := rfl
    have hc := cnt_le C.hit C.xs.length
    have hr' : (v.g .rsi).toNat = r + 1 := by rw [h_rsi, toNat_ofNat_lt (by omega)]
    refine E_zero rfl ?_
    refine E_cmp8 rfl (0 + (r + 1) - 1) (by omega) (addr_end h_rdi h_rsi (m := 1) rfl (by omega))
      h_rdx fun _ => ?_
    refine E_sete rfl rfl fun y hy => ?_
    have hy' : y.toNat = (C.hit r).toNat := by
      rw [hy]
      show (C.hit (0 + (r + 1) - 1)).toNat = _
      rw [show 0 + (r + 1) - 1 = r by omega]
    refine E_add32 rfl (show (v.g .rax).toNat + y.toNat < _ by omega) fun a _ _ ha => ?_
    have ha' : a.toNat = (v.g .rax).toNat + y.toNat := ha
    refine E_sub32i rfl 1 rfl (show (v.g .rsi).toNat < _ by omega)
      (show _ ≤ (v.g .rsi).toNat by omega) fun q _ hq => ?_
    have hq' : q.toNat = (v.g .rsi).toNat - 1 := hq
    refine E_jne 0x1c4 rfl (by decide) (fun hz => ?_) (fun hz => ?_)
    · have hz' : ¬ (v.g .rsi).toNat = 1 := of_decide_eq_false hz
      exact byte_loop hn r (by omega) (by omega) h_rdi (eq_ofNat (show q.toNat = r by omega))
        (by keep hk) h_rdx
        (show a.toNat + cnt C.hit r = _ by omega)
    · have hz' : (v.g .rsi).toNat = 1 := of_decide_eq_true hz
      obtain rfl : r = 0 := by omega
      refine E_ret' rfl (by keep hk) (show a.toNat = _ from ?_)
      have : cnt C.hit 0 = 0 := rfl
      omega

/-- 0 to 3 bytes. -/
theorem path_bytes (h : Entry C v n 16) (h2 : n < 4) (h_rdx : (v.g .rdx).setWidth 8 = C.c.toBitVec) :
    C.E 0x1be v := by
  have hl := h.len
  have hr : (v.g .rsi).toNat = n := by rw [h.rsi, toNat_ofNat_lt (by omega)]
  refine E_zero rfl ?_
  refine E_test32 rfl (show (v.g .rsi).toNat < _ by omega) ?_
  refine E_je 0x1d4 rfl (by decide) (fun hz => ?_) (fun hz => ?_)
  · have hz' : (v.g .rsi).toNat = 0 := of_decide_eq_true hz
    refine E_ret' rfl (by keep h.keep) ?_
    rw [hl, ← hr, hz']; rfl
  · have hz' : ¬ (v.g .rsi).toNat = 0 := of_decide_eq_false hz
    exact byte_loop (by omega) n (by omega) (by omega) h.rdi h.rsi (by keep h.keep) h_rdx
      (by rw [hl]; exact Nat.zero_add _)

end Count
