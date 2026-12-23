import Count.Short

/-!
Inputs of more than 64 bytes. Blocks of at most 63 turns take 128 bytes a turn. Each of
the 32 bytes of `ymm1` counts the hits of one column: at most 4 a turn, so at most 252 in
a block, and it cannot overflow. After a block the 32 counters are added to `rax`. Then
at most 127 bytes are left: 64 if bit 6 of the length is set, and the rest as a part of
the last 64 bytes of the input.
-/

namespace Count

open Kraken.X64 Asm

variable {C : Ctx} {v : V} {n o : Nat}

/-- What holds between the parts of the long path: `rax` has the number of hits in the
first `o` bytes, and `rdi` points to the next one. -/
structure Mid (C : Ctx) (v : V) (n o : Nat) : Prop where
  len : C.xs.length = n
  rdi : v.g .rdi = C.p + .ofNat 64 o
  rsi : v.g .rsi = .ofNat 64 n
  rax : (v.g .rax).toNat = cnt C.hit o
  keep : Keep C.toCtx v.g
  mm0 : ∀ i, i < 32 → (v.q .mm0).lane 8 i = C.c.toBitVec

theorem Mid.rsi_toNat (h : Mid C v n o) : (v.g .rsi).toNat = n := by
  rw [h.rsi, toNat_ofNat_lt (h.len ▸ C.h_len)]

theorem toNat_add_lt {x y : BitVec 64} {a b : Nat} (hx : x.toNat = a) (hy : y.toNat = b)
    (h : a + b < 2 ^ 64) : (x + y).toNat = a + b := by
  rw [BitVec.toNat_add, hx, hy, Nat.mod_eq_of_lt h]

/-- The end of the long path. -/
theorem finish (hk : Keep C.toCtx v.g) (h : (v.g .rax).toNat = cnt C.hit C.xs.length) :
    C.E 0x128 v := by
  refine E_vzeroupper rfl fun _ => ?_
  exact E_ret' rfl hk h

/-! ### The last bytes -/

/-- Two masks of 32 bits make one of 64. -/
theorem join32 {f : Nat → Bool} {m1 m2 m3 m4 : BitVec 64}
    (h1 : ∀ i, m1.getLsbD i = (decide (i < 32) && f i))
    (h2 : ∀ i, m2.getLsbD i = (decide (i < 32) && f (32 + i)))
    (h3 : ∀ i, i < 64 → m3.getLsbD i = (decide (32 ≤ i) && m2.getLsbD (i - 32)))
    (h4 : ∀ i, i < 64 → m4.getLsbD i = (m3.getLsbD i || m1.getLsbD i)) :
    ∀ i, i < 64 → m4.getLsbD i = f i := by
  intro i hi
  rw [h4 i hi, h3 i hi, h2, h1]
  by_cases h : i < 32
  · simp [h, show ¬ 32 ≤ i by omega]
  · simp [h, show 32 ≤ i by omega, show i - 32 < 32 by omega, show 32 + (i - 32) = i by omega]

theorem toNat_and63 (y : BitVec 64) :
    ((y.setWidth 32 &&& (63 : Int64).toBitVec.setWidth 32).setWidth 64).toNat = y.toNat % 64 := by
  rw [BitVec.toNat_setWidth_of_le (by decide), BitVec.toNat_and,
    show ((63 : Int64).toBitVec.setWidth 32).toNat = 63 from rfl, and63, BitVec.toNat_setWidth]
  omega

/-- Fewer than 64 bytes are left. They are the end of the last 64 bytes. -/
theorem last (h : Mid C v n o) (h1 : 64 ≤ n) (h2 : o ≤ n) (h3 : n < o + 64) (h4 : o % 64 = 0) :
    C.E 0xf9 v := by
  have hl := h.len
  have hn := C.h_len
  have hr := h.rsi_toNat
  refine E_and32i rfl fun r hr1 => ?_
  have hr' : r.toNat = n - o := by
    rw [hr1]
    refine (toNat_and63 (v.g .rsi)).trans ?_
    omega
  refine E_je 0x128 rfl (by decide) (fun hz => ?_) (fun hz => ?_)
  · have hz' : r.toNat = 0 := of_decide_eq_true hz
    exact finish (by keep h.keep) (h.rax.trans (by rw [hl, show o = n by omega]))
  have hz' : ¬ r.toNat = 0 := of_decide_eq_false hz
  refine E_vpcmpeqb_hit rfl (o + (n - o) - 64) (by show _ + 32 ≤ _; omega)
    (addr_end h.rdi (eq_ofNat hr') (m := 64) rfl (by omega)) h.mm0 fun x1 hx1 => ?_
  refine E_vpcmpeqb_hit rfl (o + (n - o) - 32) (by show _ + 32 ≤ _; omega)
    (addr_end h.rdi (eq_ofNat hr') (m := 32) rfl (by omega)) h.mm0 fun x2 hx2 => ?_
  refine E_vpmovmskb rfl (by decide) fun m1 hm1 => ?_
  refine E_vpmovmskb rfl (by decide) fun m2 hm2 => ?_
  refine E_shl64i rfl 32 rfl (by decide) (by decide) fun m3 _ _ hm3 => ?_
  refine E_or64 rfl fun m4 _ hm4 => ?_
  refine E_neg32 rfl (show 0 < r.toNat by omega) (show r.toNat < _ by omega) fun s _ _ hs => ?_
  have hs' : s.toNat = 2 ^ 32 - r.toNat := hs
  refine E_shrx64 rfl (64 - (n - o)) (show s.toNat % 64 = _ by omega) fun m5 hm5 => ?_
  refine E_popcnt64 rfl fun t _ ht => ?_
  refine E_add64 rfl fun _ _ => ?_
  have b1 := mask_hit (x := x1) hm1 hx1
  have b2 := mask_hit (x := x2) hm2 hx2
  have b4 := join32 (f := fun i => C.hit (n - 64 + i)) (m1 := m1) (m2 := m2) (m3 := m3) (m4 := m4)
    (fun i => by rw [b1, show o + (n - o) - 64 = n - 64 by omega])
    (fun i => by rw [b2, show o + (n - o) - 32 + i = n - 64 + (32 + i) by omega]) hm3 hm4
  have ht' : t.toNat = cnt (fun i => C.hit (o + i)) (n - o) := by
    refine ht.trans ?_
    show cnt m5.getLsbD 64 = _
    have e : ∀ i, i < 64 → m5.getLsbD i = (decide (i < n - o) && C.hit (o + i)) := by
      intro i hi
      refine (hm5 i hi).trans ?_
      show m4.getLsbD _ = _
      by_cases hi' : i < n - o
      · rw [b4 _ (by omega), show n - 64 + (64 - (n - o) + i) = o + i by omega]
        simp [hi']
      · rw [BitVec.getLsbD_of_ge _ _ (by omega)]; simp [hi']
    rw [cnt_congr e, cnt_below (show n - o ≤ 64 by omega) fun i h _ => by
      simp [show ¬ i < n - o by omega]]
    exact cnt_congr fun i hi => by simp [hi]
  have hc : cnt C.hit n = cnt C.hit o + cnt (fun i => C.hit (o + i)) (n - o) := by
    rw [← cnt_add, show o + (n - o) = n by omega]
  have hb := cnt_le C.hit n
  refine finish (by keep h.keep) ?_
  rw [hl, hc, Nat.add_comm]
  exact toNat_add_lt ht' h.rax (by omega)

/-- Fewer than 128 bytes are left. If at least 64 of them, take 64 now. -/
theorem tail (h : Mid C v n o) (h1 : 64 ≤ n) (h2 : o ≤ n) (h3 : n < o + 128) (h4 : o % 128 = 0) :
    C.E 0xcf v := by
  have hl := h.len
  have hn := C.h_len
  have hr := h.rsi_toNat
  refine E_test_bit6 rfl ?_
  refine E_je 0xf9 rfl (by decide) (fun hz => ?_) (fun hz => ?_)
  · have hz' : (v.g .rsi).toNat / 64 % 2 = 0 := of_decide_eq_true hz
    exact last { h with } h1 h2 (by omega) (by omega)
  have hz' : ¬ (v.g .rsi).toNat / 64 % 2 = 0 := of_decide_eq_false hz
  refine E_vpcmpeqb_hit rfl (o + 0) (by show _ + 32 ≤ _; omega) (addr_start h.rdi rfl) h.mm0
    fun x1 hx1 => ?_
  refine E_vpcmpeqb_hit rfl (o + 32) (by show _ + 32 ≤ _; omega) (addr_start h.rdi rfl) h.mm0
    fun x2 hx2 => ?_
  refine E_vpmovmskb rfl (by decide) fun m1 hm1 => ?_
  refine E_vpmovmskb rfl (by decide) fun m2 hm2 => ?_
  refine E_shl64i rfl 32 rfl (by decide) (by decide) fun m3 _ _ hm3 => ?_
  refine E_or64 rfl fun m4 _ hm4 => ?_
  refine E_popcnt64 rfl fun t _ ht => ?_
  refine E_add64 rfl fun _ _ => ?_
  refine E_add64i rfl fun _ _ => ?_
  have b1 := mask_hit (x := x1) hm1 hx1
  have b2 := mask_hit (x := x2) hm2 hx2
  have b4 := join32 (f := fun i => C.hit (o + i)) (m1 := m1) (m2 := m2) (m3 := m3) (m4 := m4)
    (fun i => by rw [b1, Nat.add_zero]) (fun i => by rw [b2, Nat.add_assoc]) hm3 hm4
  have ht' : t.toNat = cnt (fun i => C.hit (o + i)) 64 := ht.trans (cnt_congr b4)
  have hb := cnt_le C.hit (o + 64)
  rw [cnt_add] at hb
  refine last (o := o + 64)
    { len := hl, rdi := ?_, rsi := h.rsi, rax := ?_, keep := by keep h.keep, mm0 := h.mm0 }
    h1 (by omega) (by omega) (by omega)
  · show (64 : Int64).toBitVec + v.g .rdi = _
    rw [h.rdi, BitVec.add_comm, BitVec.add_assoc, show (64 : Int64).toBitVec = .ofNat 64 64 from rfl,
      ← BitVec.ofNat_add]
  · rw [cnt_add, Nat.add_comm]
    exact toNat_add_lt ht' h.rax (by omega)

/-! ### The turns of a block -/

/-- The hits in column `i` of `T` turns that begin at byte `o`. -/
def col (C : Ctx) (o T i : Nat) : Nat :=
  sumN T fun t => sumN 4 fun w => (C.hit (o + (128 * t + (32 * w + i)))).toNat

theorem col_succ (C : Ctx) (o T i : Nat) :
    col C o (T + 1) i = col C o 1 i + col C (o + 128) T i := by
  unfold col
  rw [Nat.add_comm T 1, sumN_append]
  congr 1
  exact sumN_congr fun t _ => sumN_congr fun w _ => by
    rw [show o + (128 * (1 + t) + (32 * w + i)) = o + 128 + (128 * t + (32 * w + i)) by omega]

theorem col_le (C : Ctx) (o T i : Nat) : col C o T i ≤ T * 4 :=
  sumN_le fun _ _ => sumN_le (b := 1) fun _ _ => Bool.toNat_le _

/-- All columns together have all hits. -/
theorem col_sum (C : Ctx) (o T : Nat) :
    sumN 32 (col C o T) = cnt (fun k => C.hit (o + k)) (128 * T) := by
  unfold col
  rw [sumN_comm]
  refine (sumN_congr fun t _ => ?_).trans (sumN_mul T 128 fun k => (C.hit (o + k)).toNat)
  rw [sumN_comm]
  exact sumN_mul 4 32 fun j => (C.hit (o + (128 * t + j))).toNat

/-- Taking away four results of a comparison adds the number of hits. -/
theorem sub_masks (x : BitVec 8) (a b c d : Bool) :
    x - ((if a then 255#8 else 0#8) + (if b then 255#8 else 0#8) +
      ((if c then 255#8 else 0#8) + (if d then 255#8 else 0#8))) =
      x + .ofNat 8 (0 + a.toNat + b.toNat + c.toNat + d.toNat) := by
  rw [BitVec.sub_eq_add_neg]
  congr 1
  cases a <;> cases b <;> cases c <;> cases d <;> rfl

/-- `T` turns: from the state `v` to any state `u` that differs only in the registers that
the turns use. -/
theorem turns : ∀ (T : Nat) {v : V} {o : Nat}, 0 < T → (v.g .rdx).toNat = T →
    v.g .rdi = C.p + .ofNat 64 o → o + 128 * T ≤ C.xs.length →
    (∀ i, i < 32 → (v.q .mm0).lane 8 i = C.c.toBitVec) →
    (∀ u : V, u.g .rdi = C.p + .ofNat 64 (o + 128 * T) →
      (∀ r, r ≠ .rdi → r ≠ .rdx → u.g r = v.g r) → u.q .mm0 = v.q .mm0 → u.q .mm6 = v.q .mm6 →
      (∀ i, i < 32 → (u.q .mm1).lane 8 i = (v.q .mm1).lane 8 i + .ofNat 8 (col C o T i)) →
      C.E 0xac u) → C.E 0x80 v
  | 0, _, _, h, _, _, _, _, _ => absurd h (by decide)
  | T + 1, v, o, _, h_rdx, h_rdi, hT, h0, K => by
    refine E_vpcmpeqb_hit rfl (o + 0) (by show _ + 32 ≤ _; omega) (addr_start h_rdi rfl) h0
      fun x2 hx2 => ?_
    refine E_vpcmpeqb_hit rfl (o + 32) (by show _ + 32 ≤ _; omega) (addr_start h_rdi rfl) h0
      fun x3 hx3 => ?_
    refine E_vpcmpeqb_hit rfl (o + 64) (by show _ + 32 ≤ _; omega) (addr_start h_rdi rfl) h0
      fun x4 hx4 => ?_
    refine E_vpcmpeqb_hit rfl (o + 96) (by show _ + 32 ≤ _; omega) (addr_start h_rdi rfl) h0
      fun x5 hx5 => ?_
    refine E_vpaddb rfl fun y2 hy2 => ?_
    refine E_vpaddb rfl fun y4 hy4 => ?_
    refine E_vpaddb rfl fun z2 hz2 => ?_
    refine E_vpsubb rfl fun x1 hx1 => ?_
    refine E_sub64i rfl fun _ _ => ?_
    refine E_dec64 rfl (show 0 < (v.g .rdx).toNat by omega) fun d hd => ?_
    have hd' : d.toNat = T := by
      have : d.toNat = (v.g .rdx).toNat - 1 := hd
      omega
    have e1 : ∀ i, i < 32 → x1.lane 8 i = (v.q .mm1).lane 8 i + .ofNat 8 (col C o 1 i) := by
      intro i hi
      refine (hx1 i hi).trans ?_
      show (v.q .mm1).lane 8 i - z2.lane 8 i = _
      rw [show z2.lane 8 i = y2.lane 8 i + y4.lane 8 i from hz2 i hi,
        show y2.lane 8 i = x2.lane 8 i + x3.lane 8 i from hy2 i hi,
        show y4.lane 8 i = x4.lane 8 i + x5.lane 8 i from hy4 i hi, hx2 i hi, hx3 i hi, hx4 i hi,
        hx5 i hi, sub_masks]
      congr 2
      simp only [col, sumN]
      simp only [show o + 0 + i = o + (128 * 0 + (32 * 0 + i)) by omega,
        show o + 32 + i = o + (128 * 0 + (32 * 1 + i)) by omega,
        show o + 64 + i = o + (128 * 0 + (32 * 2 + i)) by omega,
        show o + 96 + i = o + (128 * 0 + (32 * 3 + i)) by omega, Nat.zero_add]
    have e2 : v.g .rdi - (-128 : Int64).toBitVec = C.p + .ofNat 64 (o + 128) := by
      rw [h_rdi, BitVec.sub_eq_add_neg, BitVec.add_assoc,
        show -(-128 : Int64).toBitVec = .ofNat 64 128 from rfl, ← BitVec.ofNat_add]
    have other : ∀ r, r ≠ Reg64.rdi → r ≠ .rdx →
        upd (upd v.g .rdi (v.g .rdi - (-128 : Int64).toBitVec)) .rdx d r = v.g r := by
      intro r h1 h2
      simp only [upd, h1, h2, ite_false]
    refine E_jne 0x80 rfl (by decide) (fun hz => ?_) (fun hz => ?_)
    · have hz' : ¬ d.toNat = 0 := of_decide_eq_false hz
      refine turns T (o := o + 128) (by omega) hd' e2 (by omega) h0 fun u hu hg q0 q6 q1 => ?_
      refine K u (hu.trans (by rw [show o + 128 + 128 * T = o + 128 * (T + 1) by omega]))
        (fun r h1 h2 => (hg r h1 h2).trans (other r h1 h2)) q0 q6 fun i hi => ?_
      refine (q1 i hi).trans ?_
      show x1.lane 8 i + _ = _
      rw [e1 i hi, col_succ C o T i, BitVec.add_assoc, ← BitVec.ofNat_add]
    · have hz' : d.toNat = 0 := of_decide_eq_true hz
      obtain rfl : T = 0 := by omega
      exact K _ e2 other rfl rfl e1

/-- The end of a block: the 32 counters are added to `rax`. -/
theorem block_end {T : Nat} (hT : T ≤ 63) (h6 : v.q .mm6 = 0#512)
    (h1 : ∀ i, i < 32 → (v.q .mm1).lane 8 i = .ofNat 8 (col C o T i))
    (h_rax : (v.g .rax).toNat = cnt C.hit o) (hn : o + 128 * T ≤ C.xs.length)
    (K : ∀ u : V, (u.g .rax).toNat = cnt C.hit (o + 128 * T) →
      (∀ r, r ≠ .rax → r ≠ .rdx → u.g r = v.g r) → u.q .mm0 = v.q .mm0 → u.q .mm6 = v.q .mm6 →
      C.E 0xca u) : C.E 0xac v := by
  have hl := C.h_len
  refine E_vpsadbw rfl h6 fun x1 hx1 => ?_
  refine E_vswap rfl fun x2 h20 h21 => ?_
  refine E_vpaddq (w := .W128) rfl fun x3 hx3 => ?_
  refine E_vhigh rfl fun x4 h4 => ?_
  refine E_vpaddq (w := .W128) rfl fun x5 hx5 => ?_
  refine E_vmovq_out rfl ?_
  refine E_add64 rfl fun _ _ => ?_
  -- One counter, and the eight counters of a lane.
  have b : ∀ i, i < 32 → ((v.q .mm1).lane 8 i).toNat = col C o T i := fun i hi => by
    have := col_le C o T i
    rw [h1 i hi, BitVec.toNat_ofNat, Nat.mod_eq_of_lt (by omega)]
  have s : ∀ i, i < 4 → (x1.lane 64 i).toNat = sumN 8 fun j => col C o T (8 * i + j) :=
    fun i hi => (hx1 i (show 8 * i < 32 by omega)).trans
      (sumN_congr fun j hj => b _ (by omega))
  have l : ∀ i, i < 4 → (x1.lane 64 i).toNat ≤ 8 * 252 := fun i hi => by
    rw [s i hi]
    exact sumN_le fun j _ => Nat.le_trans (col_le ..) (by omega)
  have e : x5.lane 64 0 = x1.lane 64 0 + x1.lane 64 2 + (x1.lane 64 1 + x1.lane 64 3) := by
    refine (hx5 0 (by decide)).trans ?_
    show x3.lane 64 0 + x4.lane 64 0 = _
    rw [show x4.lane 64 0 = x3.lane 64 1 from h4, show x3.lane 64 0 = x1.lane 64 0 + x2.lane 64 0
      from hx3 0 (by decide), show x3.lane 64 1 = x1.lane 64 1 + x2.lane 64 1 from
      hx3 1 (by decide), show x2.lane 64 0 = x1.lane 64 2 from h20,
      show x2.lane 64 1 = x1.lane 64 3 from h21]
  have t : (x5.lane 64 0).toNat = cnt (fun k => C.hit (o + k)) (128 * T) := by
    have l0 := l 0 (by decide); have l1 := l 1 (by decide)
    have l2 := l 2 (by decide); have l3 := l 3 (by decide)
    rw [← col_sum, ← sumN_mul 4 8 (col C o T)]
    rw [sumN_congr (n := 4) (g := fun i => (x1.lane 64 i).toNat) fun i hi => (s i hi).symm]
    simp only [sumN, Nat.zero_add]
    rw [e, BitVec.toNat_add, BitVec.toNat_add, BitVec.toNat_add]
    omega
  have hb := cnt_le C.hit (o + 128 * T)
  rw [cnt_add] at hb
  refine K _ ?_ (fun r h1 h2 => ?_) rfl rfl
  · rw [cnt_add, Nat.add_comm]
    exact toNat_add_lt t h_rax (by omega)
  · simp only [upd, h1, h2, ite_false]

/-- The blocks. `B` turns are left in all, `rcx` has that number. -/
theorem blocks (B : Nat) : ∀ {v : V} {o : Nat}, 0 < B → (v.g .rcx).toNat = B → Mid C v n o →
    v.q .mm6 = 0#512 → o + 128 * B ≤ n → n < o + 128 * B + 128 → o % 128 = 0 → C.E 0x6d v := by
  induction B using Nat.strongRecOn with
  | ind B ih =>
  intro v o hB h_rcx h h6 h1 h2 h3
  have hl := h.len
  refine E_mov32i rfl ?_
  refine E_cmp64 rfl ?_
  refine E_cmovb rfl fun d hd => ?_
  -- The number of turns in this block.
  have hT : d.toNat = min B 63 := by
    rw [hd]
    show (if decide ((v.g .rcx).toNat < 63) then v.g .rcx else 63#64).toNat = _
    by_cases c : (v.g .rcx).toNat < 63
    · rw [ite_eq_left (by simpa using c)]; omega
    · rw [ite_eq_right (by simpa using c)]
      show 63 = _
      omega
  refine E_sub64 rfl (show d.toNat ≤ (v.g .rcx).toNat by omega) fun r _ _ hr => ?_
  have hr' : r.toNat = (v.g .rcx).toNat - d.toNat := hr
  refine E_vzero (w := .W128) rfl ?_
  refine turns (min B 63) (o := o) (by omega) hT h.rdi (by omega) h.mm0 fun u hu hg q0 q6 q1 => ?_
  refine block_end (T := min B 63) (o := o) (by omega) (q6.trans h6) (fun i hi => (q1 i hi).trans ?_)
    ((congrArg BitVec.toNat (hg .rax (by decide) (by decide))).trans h.rax) (by omega)
    fun w w_rax wg w0 w6 => ?_
  · show (0#512).lane 8 i + _ = _
    rw [lane_zero, BitVec.zero_add]
  have g : ∀ r', r' ≠ Reg64.rax → r' ≠ .rdx → r' ≠ .rdi → r' ≠ .rcx → w.g r' = v.g r' := by
    intro r' a1 a2 a3 a4
    rw [wg r' a1 a2, hg r' a3 a2]
    simp only [upd, a2, a4, ite_false]
  have w_rcx : (w.g .rcx).toNat = B - min B 63 := by
    rw [wg .rcx (by decide) (by decide), hg .rcx (by decide) (by decide)]
    show r.toNat = _
    omega
  have m : Mid C w n (o + 128 * min B 63) :=
    { len := hl
      rdi := (wg .rdi (by decide) (by decide)).trans hu
      rsi := (g .rsi (by decide) (by decide) (by decide) (by decide)).trans h.rsi
      rax := w_rax
      keep := ⟨(g .rsp (by decide) (by decide) (by decide) (by decide)).trans h.keep.rsp,
        fun r' hr' => (g r' (by rintro rfl; simp [saved] at hr') (by rintro rfl; simp [saved] at hr')
          (by rintro rfl; simp [saved] at hr') (by rintro rfl; simp [saved] at hr')).trans
          (h.keep.saved r' hr')⟩
      mm0 := fun i hi => by rw [w0, q0]; exact h.mm0 i hi }
  refine E_test64 rfl ?_
  refine E_jne 0x6d rfl (by decide) (fun hz => ?_) (fun hz => ?_)
  · have hz' : ¬ (w.g .rcx).toNat = 0 := of_decide_eq_false hz
    exact ih (B - min B 63) (by omega) (by omega) w_rcx { m with } (w6.trans (q6.trans h6))
      (by omega) (by omega) (by omega)
  · have hz' : (w.g .rcx).toNat = 0 := of_decide_eq_true hz
    exact tail { m with } (by omega) (by omega) (by omega) (by omega)

/-- More than 64 bytes. -/
theorem path_long (h : Entry C v n 32) (h1 : 64 < n) : C.E 0x5e v := by
  have hr : (v.g .rsi).toNat = n := by rw [h.rsi, toNat_ofNat_lt (h.len ▸ C.h_len)]
  refine E_zero rfl ?_
  refine E_mov64 rfl ?_
  refine E_shr64i rfl 7 rfl (by decide) (by decide) fun b _ hb => ?_
  have hb' : b.toNat = n / 128 := by
    have : b.toNat = (v.g .rsi).toNat / 2 ^ 7 := hb
    rw [this, hr]
  have m : ∀ q : RegMm → BitVec 512, q .mm0 = v.q .mm0 → ∀ c z,
      Mid C ⟨upd (upd (upd v.g .rax 0#64) .rcx (v.g .rsi)) .rcx b, q, c, z⟩ n 0 := fun q hq c z =>
    { len := h.len, rdi := h.rdi, rsi := h.rsi, rax := rfl, keep := by keep h.keep
      mm0 := fun i hi => by show (q .mm0).lane 8 i = _; rw [hq]; exact h.mm0 i hi }
  refine E_je 0xcf rfl (by decide) (fun hz => ?_) (fun hz => ?_)
  · have hz' : b.toNat = 0 := of_decide_eq_true hz
    exact tail (m _ rfl _ _) (by omega) (by omega) (by omega) (by omega)
  · have hz' : ¬ b.toNat = 0 := of_decide_eq_false hz
    refine E_vzero (w := .W128) rfl ?_
    exact blocks (n / 128) (by omega) hb' (m (upd v.q .mm6 0#512) rfl _ _) rfl (by omega) (by omega) (by omega)

end Count
