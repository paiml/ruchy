import Asm.Exec

/-!
The same for the vector instructions. What they leave in a register is said byte by byte.
-/

namespace Asm

open Kraken.X64
open Kraken (Labels)

variable {df : Bool} {v : V} {s : MachineData}
variable {K : Code} {C : Ctx K} {k n : Nat} {rel : Int64} {w : AvxWidth} {a b d : RegMm}

/-- Vector register `r` at width `w`. -/
@[reducible] def yr : (w : AvxWidth) → RegMm → AvxReg w
  | .W128, r => .xmm r
  | .W256, r => .ymm r
  | .W512, r => .zmm r

theorem get_yr (s : RegZmms) (w : AvxWidth) (r : RegMm) :
    s.get (yr w r) = (s.get512 r).setWidth w.bits := by
  rw [← take_eq]; cases w <;> rfl

theorem set_yr (s : RegZmms) (w : AvxWidth) (r : RegMm) (x : BitVec w.bits) :
    s.set (yr w r) x = s.set512 r (x.setWidth 512) := by
  cases w
  · rfl
  · rfl
  · show s.set512 r x = _
    rw [show BitVec.setWidth 512 x = x from BitVec.setWidth_eq x]

theorem get_xmm (s : RegZmms) (r : RegMm) : s.get (.xmm r) = (s.get512 r).setWidth 128 :=
  get_yr s .W128 r

theorem get_ymm (s : RegZmms) (r : RegMm) : s.get (.ymm r) = (s.get512 r).setWidth 256 :=
  get_yr s .W256 r

theorem set_xmm (s : RegZmms) (r : RegMm) (x : BitVec 128) :
    s.set (.xmm r) x = s.set512 r (x.setWidth 512) := rfl

theorem set_ymm (s : RegZmms) (r : RegMm) (x : BitVec 256) :
    s.set (.ymm r) x = s.set512 r (x.setWidth 512) := rfl

/-- A vector operand in memory, inside the slice: it has bytes `o`, `o + 1`, ... -/
theorem All_vload {L : Labels} {e : AddrExpr} {p : Std.Rco Int64} {m : MachineData}
    {ret : w.type → MachineData → Effects} {post : MachineState → Prop} {o : Nat}
    (hs : Sim C.s0.dmem df v m) (ho : o + w.bytes ≤ C.xs.length)
    (he : v.addr e = some (C.p + .ofNat 64 o))
    (hk : ∀ x : BitVec w.bits, (∀ i, i < w.bytes → x.lane 8 i = C.byte (o + i)) →
      (ret x m).All post) :
    (m.loadAvx (@AddrExpr.interp L ⟨.W64⟩ e m.regs p : BitVec 64) w ret).All post := by
  obtain ⟨z, hz, hl⟩ := load_slice C ho
  rw [addr_eq hs _ he]
  exact Effects.All_loadAvx (i := z) (by simp) (by rw [hs.mem]; exact hz)
    (hk _ fun i hi => hl _ i hi (by
      cases w <;> simp only [AvxWidth.bytes, AvxWidth.bits] at hi ⊢ <;> omega))

/-- Computes what Kraken says about a vector instruction. -/
macro "vexec" h:ident : tactic => `(tactic|
  simp only [Instr.interp, AvxOperation.interp, AvxRegOrMem.interp, RegOrMem.interp,
    MachineData.setAvx, MachineData.setAvxReg, MachineData.setReg, MachineData.set,
    ConstExpr.interp!, Kraken.Effects.All, get_yr, set_yr, get_xmm, get_ymm, set_xmm, set_ymm,
    get_low, set_low64, set_low32,
    Sim.q $h, Sim.g $h, Width.bits, BitVec.truncate_eq_setWidth, BitVec.setWidth_eq])

/-- The lanes of the low part of a register that an instruction has written. -/
theorem lane_up {m c i : Nat} (x : BitVec m) (h : c * i + c ≤ 512) :
    (x.setWidth 512).lane c i = x.lane c i := lane_setWidth x h

theorem bytes_bits (w : AvxWidth) : w.bits = 8 * w.bytes ∧ w.bytes ≤ 64 ∧
    w.bits / LaneWidth.W8.bits = w.bytes := by cases w <;> decide

/-- The bytes of a packed operation on bytes. -/
theorem lane8_op (op : BitVec 8 → BitVec 8 → BitVec 8) (x y : BitVec w.bits)
    (h : LaneWidth.W8.bits < w.bits) {i : Nat} (hi : i < w.bytes) :
    ((BitVec.packedBinOp .W8 op x y h).setWidth 512).lane 8 i = op (x.lane 8 i) (y.lane 8 i) := by
  obtain ⟨h1, h2, h3⟩ := bytes_bits w
  rw [lane_up _ (by omega)]
  exact lane_packedBinOp .W8 op _ _ h (by omega)

theorem lane8_low (x : BitVec 512) {i : Nat} (hi : i < w.bytes) :
    (x.setWidth w.bits).lane 8 i = x.lane 8 i :=
  lane_setWidth _ (by have := bytes_bits w; omega)

theorem lane8_packed (op : BitVec 8 → BitVec 8 → BitVec 8) (x y : BitVec 512)
    (h : LaneWidth.W8.bits < w.bits) {i : Nat} (hi : i < w.bytes) :
    ((BitVec.packedBinOp .W8 op (x.setWidth w.bits) (y.setWidth w.bits) h).setWidth 512).lane 8 i =
      op (x.lane 8 i) (y.lane 8 i) := by
  rw [lane8_op _ _ _ _ hi, lane8_low _ hi, lane8_low _ hi]

theorem E_vpaddb (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpadd .W8 (.avx (yr w d)) (.avx (yr w a)) (.avx (yr w b))), n, rel⟩)
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = (v.q a).lane 8 i + (v.q b).lane 8 i) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  exact h _ (fun i hi => lane8_packed _ _ _ _ hi) _ hs.setq

theorem E_vpsubb (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpsub .W8 (.avx (yr w d)) (.avx (yr w a)) (.avx (yr w b))), n, rel⟩)
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = (v.q a).lane 8 i - (v.q b).lane 8 i) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  exact h _ (fun i hi => lane8_packed _ _ _ _ hi) _ hs.setq

/-- Comparison of bytes: 255 where they are equal, 0 elsewhere. -/
def eq8 (x y : BitVec 8) : BitVec 8 := if x = y then 255#8 else 0#8

theorem E_vpcmpeqb (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpcmpeq .W8 (.avx (yr w d)) (.avx (yr w a)) (.avx (yr w b))), n, rel⟩)
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = eq8 ((v.q a).lane 8 i) ((v.q b).lane 8 i)) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine h _ (fun i hi => ?_) _ hs.setq
  refine (lane8_packed _ _ _ _ hi).trans ?_
  simp only [eq8, beq_iff_eq]
  rfl

theorem E_vpcmpeqb_mem {e : AddrExpr} (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpcmpeq .W8 (.avx (yr w d)) (.avx (yr w a)) (.mem e)), n, rel⟩)
    (o : Nat) (ho : o + w.bytes ≤ C.xs.length)
    (he : v.addr e = some (C.p + .ofNat 64 o))
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = eq8 ((v.q a).lane 8 i) (C.byte (o + i))) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine All_vload hs ho he fun y hy => ?_
  simp only [hs.q]
  refine h _ (fun i hi => ?_) _ hs.setq
  refine (lane8_op _ _ _ _ hi).trans ?_
  rw [lane8_low _ hi, hy i hi]
  simp only [eq8, beq_iff_eq]
  rfl

/-- Comparison of signed bytes: 255 where the first is greater, 0 elsewhere. -/
def gt8 (x y : BitVec 8) : BitVec 8 := if y.slt x then 255#8 else 0#8

theorem E_vpcmpgtb (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpcmpgt .W8 (.avx (yr w d)) (.avx (yr w a)) (.avx (yr w b))), n, rel⟩)
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = gt8 ((v.q a).lane 8 i) ((v.q b).lane 8 i)) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  exact h _ (fun i hi => lane8_packed _ _ _ _ hi) _ hs.setq

theorem E_vpcmpgtb_mem {e : AddrExpr} (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpcmpgt .W8 (.avx (yr w d)) (.avx (yr w a)) (.mem e)), n, rel⟩)
    (o : Nat) (ho : o + w.bytes ≤ C.xs.length)
    (he : v.addr e = some (C.p + .ofNat 64 o))
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = gt8 ((v.q a).lane 8 i) (C.byte (o + i))) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine All_vload hs ho he fun y hy => ?_
  simp only [hs.q]
  refine h _ (fun i hi => ?_) _ hs.setq
  refine (lane8_op _ _ _ _ hi).trans ?_
  rw [lane8_low _ hi, hy i hi]
  rfl

/-- `vmovdqu` from memory. -/
theorem E_vload {e : AddrExpr} (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vmovdqu (.avx (yr w d)) (.mem e)), n, rel⟩)
    (o : Nat) (ho : o + w.bytes ≤ C.xs.length)
    (he : v.addr e = some (C.p + .ofNat 64 o))
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = C.byte (o + i)) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine All_vload hs ho he fun y hy => h _ (fun i hi => ?_) _ hs.setq
  rw [lane_up _ (by have := bytes_bits w; omega), hy i hi]

/-! ### Bitwise operations -/

theorem lane8_or (x y : BitVec w.bits) {i : Nat} (hi : i < w.bytes) :
    ((x ||| y).setWidth 512).lane 8 i = x.lane 8 i ||| y.lane 8 i := by
  rw [lane_up _ (by have := bytes_bits w; omega), lane_or]

theorem E_vpor (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpor (.avx (yr w d)) (.avx (yr w a)) (.avx (yr w b))), n, rel⟩)
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = (v.q a).lane 8 i ||| (v.q b).lane 8 i) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine h _ (fun i hi => ?_) _ hs.setq
  rw [lane8_or _ _ hi, lane8_low _ hi, lane8_low _ hi]

theorem E_vpor_mem {e : AddrExpr} (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpor (.avx (yr w d)) (.avx (yr w a)) (.mem e)), n, rel⟩)
    (o : Nat) (ho : o + w.bytes ≤ C.xs.length)
    (he : v.addr e = some (C.p + .ofNat 64 o))
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = (v.q a).lane 8 i ||| C.byte (o + i)) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine All_vload hs ho he fun y hy => ?_
  simp only [hs.q]
  refine h _ (fun i hi => ?_) _ hs.setq
  rw [lane8_or _ _ hi, lane8_low _ hi, hy i hi]

theorem E_vpandn (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpandn (.avx (yr w d)) (.avx (yr w a)) (.avx (yr w b))), n, rel⟩)
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = ~~~(v.q a).lane 8 i &&& (v.q b).lane 8 i) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine h _ (fun i hi => ?_) _ hs.setq
  have := bytes_bits w
  rw [lane_up _ (by omega), lane_andn _ _ (by omega), lane8_low _ hi, lane8_low _ hi]

theorem E_vpmovmskb {r : Reg64} (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpmovmskb (.low r .W32) (yr w a)), n, rel⟩) (hw : w ≠ .W512)
    (h : ∀ x, (∀ i, x.getLsbD i = (decide (i < w.bytes) && ((v.q a).lane 8 i).msb)) →
      C.E (k + n) ⟨upd v.g r x, v.q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine h _ (fun i => ?_) _ (hs.setg rfl hs.c hs.z)
  have hb : w.bytes ≤ 32 := by cases w <;> first | decide | exact absurd rfl hw
  rw [BitVec.getLsbD_setWidth, BitVec.getLsbD_setWidth, getLsbD_byteSigns]
  by_cases hi : i < w.bytes
  · rw [lane8_low _ hi]
    simp [hi, show i < 32 by omega, show i < 64 by omega]
  · simp [hi]

theorem E_vpbroadcastb (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpbroadcast .W8 (yr w d) (.xmm a)), n, rel⟩)
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = (v.q a).lane 8 0) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine h _ (fun i hi => ?_) _ hs.setq
  obtain ⟨h1, h2, h3⟩ := bytes_bits w
  rw [lane_up _ (by omega)]
  refine (lane_ofLanes (L := .W8) _ _ (by omega)).trans ?_
  rw [take_eq]
  exact setWidth_lane _ (by decide)

theorem E_vpbroadcastd (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpbroadcast .W32 (yr w d) (.xmm a)), n, rel⟩)
    (h : ∀ x, (∀ i, i < w.bytes → x.lane 8 i = (v.q a).lane 8 (i % 4)) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine h _ (fun i hi => ?_) _ hs.setq
  have hw : w.bits / LaneWidth.W32.bits * 4 = w.bytes ∧ w.bits = 8 * w.bytes ∧ w.bytes ≤ 64 := by
    cases w <;> decide
  have e := (lane_ofLanes (W := w) (L := .W32) (fun _ => ((v.q a).setWidth 128).take 32)
    (by cases w <;> decide) (i := i / 4) (by omega)).trans
    ((take_eq _ _).trans (setWidth_lane _ (by decide)))
  have := lane8_of_lane (c := 4) (j' := 0) e (Nat.mod_lt i (by decide))
  rw [Nat.div_add_mod, Nat.mul_zero, Nat.zero_add] at this
  rw [lane_up _ (by omega)]
  exact this

theorem E_vmovd32 {r : Reg64} (hd : K.listing.lookup k = some
      ⟨.avx .W64 .W128 (.vmovIn .W32 (.xmm d) (.reg (.low r .W32))), n, rel⟩)
    (h : ∀ x, x.lane 32 0 = (v.g r).setWidth 32 → C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) :
    C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine h _ ?_ _ hs.setq
  apply BitVec.eq_of_getLsbD_eq
  intro j hj
  simp only [getLsbD_lane, BitVec.getLsbD_setWidth]
  simp [hj, show j < 128 by omega, show j < 512 by omega]

theorem E_vmovd {r : Reg64} (hd : K.listing.lookup k = some
      ⟨.avx .W64 .W128 (.vmovIn .W32 (.xmm d) (.reg (.low r .W32))), n, rel⟩)
    (h : ∀ x, x.lane 8 0 = (v.g r).setWidth 8 → C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) :
    C.E k v :=
  E_vmovd32 hd fun x hx => h x <| by
    have := congrArg (BitVec.lane 8 0) hx
    rw [show (32 : Nat) = 8 * 4 from rfl, lane_lane _ (by decide)] at this
    refine this.trans ((lane_setWidth _ (by decide)).trans ?_)
    rw [← setWidth_lane (n := 64) _ (by decide), BitVec.setWidth_eq]

/-- `vmovd` and `vmovq` from memory. -/
theorem E_vmov_mem {W : Width} {e : AddrExpr} (hd : K.listing.lookup k = some
      ⟨.avx .W64 .W128 (.vmovIn W (.xmm d) (.mem e)), n, rel⟩)
    (o : Nat) (ho : o + W.bytes ≤ C.xs.length)
    (he : v.addr e = some (C.p + .ofNat 64 o))
    (h : ∀ x, (∀ i, i < W.bytes → x.lane 8 i = C.byte (o + i)) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  obtain ⟨z, hz, hl⟩ := load_slice C ho
  vexec hs
  rw [addr_eq hs _ he]
  refine All_load (i := z) (by rw [hs.mem]; exact hz) ?_
  refine h _ (fun i hi => ?_) _ hs.setq
  have hb : W.bits = 8 * W.bytes ∧ W.bytes ≤ 8 := by cases W <;> decide
  rw [lane_up _ (by omega)]
  exact (lane_setWidth _ (show 8 * i + 8 ≤ 128 by omega)).trans
    (hl _ i hi (show 8 * i + 8 ≤ W.bits by omega))

/-- `vpxor` with twice the same register gives zero. -/
theorem E_vzero (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpxor (.avx (yr w d)) (.avx (yr w a)) (.avx (yr w a))), n, rel⟩)
    (h : C.E (k + n) ⟨v.g, upd v.q d 0#512, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  rw [BitVec.xor_self, BitVec.setWidth_zero]
  exact h _ hs.setq

/-! ### Lanes of 64 bits -/

theorem lane64_op (op : BitVec 64 → BitVec 64 → BitVec 64) (x y : BitVec w.bits)
    (h : LaneWidth.W64.bits < w.bits) {i : Nat} (hi : 8 * i < w.bytes) :
    ((BitVec.packedBinOp .W64 op x y h).setWidth 512).lane 64 i =
      op (x.lane 64 i) (y.lane 64 i) := by
  have hw : w.bytes = 8 * (w.bits / LaneWidth.W64.bits) ∧ w.bytes ≤ 64 := by cases w <;> decide
  rw [lane_up _ (by omega)]
  exact lane_packedBinOp .W64 op _ _ h (by omega)

theorem lane64_low (x : BitVec 512) {i : Nat} (hi : 8 * i < w.bytes) :
    (x.setWidth w.bits).lane 64 i = x.lane 64 i :=
  lane_setWidth _ (by
    have hw : w.bits = 8 * w.bytes ∧ w.bytes % 8 = 0 := by cases w <;> decide
    omega)

theorem E_vpaddq (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpadd .W64 (.avx (yr w d)) (.avx (yr w a)) (.avx (yr w b))), n, rel⟩)
    (h : ∀ x, (∀ i, 8 * i < w.bytes → x.lane 64 i = (v.q a).lane 64 i + (v.q b).lane 64 i) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine h _ (fun i hi => ?_) _ hs.setq
  refine (lane64_op _ _ _ _ hi).trans ?_
  rw [lane64_low _ hi, lane64_low _ hi]

theorem E_vpsllq {c : Int64} (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpsll .W64 (.avx (yr w d)) (.avx (yr w a)) (.imm8 (.int64 c))), n, rel⟩)
    (m : Nat) (hm : (c.toBitVec.take 8).toNat = m) (h64 : m < 64)
    (h : ∀ x, (∀ i, 8 * i < w.bytes → x.lane 64 i = (v.q a).lane 64 i <<< m) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  subst hm
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  simp only [AvxShiftCount.interp, ConstExpr.interp!, hs.q]
  refine h _ (fun i hi => ?_) _ hs.setq
  have hw : w.bytes = 8 * (w.bits / LaneWidth.W64.bits) ∧ w.bits = 8 * w.bytes ∧ w.bytes ≤ 64 := by
    cases w <;> decide
  rw [lane_up _ (by omega)]
  refine (lane_mapLanes .W64 _ _ _ (by omega)).trans ?_
  rw [lane64_low _ hi]
  exact ite_eq_left h64

/-- `vpsadbw` with zero adds up the bytes of each lane. -/
theorem E_vpsadbw (hd : K.listing.lookup k = some
      ⟨.avx .W64 w (.vpsadbw (.avx (yr w d)) (.avx (yr w a)) (.avx (yr w b))), n, rel⟩)
    (hb : v.q b = 0#512)
    (h : ∀ x, (∀ i, 8 * i < w.bytes →
        (x.lane 64 i).toNat = sumN 8 fun j => ((v.q a).lane 8 (8 * i + j)).toNat) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  refine h _ (fun i hi => ?_) _ hs.setq
  refine (congrArg BitVec.toNat (lane64_op _ _ _ _ hi)).trans ?_
  rw [lane64_low _ hi, lane64_low _ hi, hb, lane_zero, toNat_sumAbsDiff_zero]
  exact sumN_congr fun j hj => by rw [show (64 : Nat) = 8 * 8 from rfl, lane_lane _ hj]

/-- `vperm2i128 d, a, a, 1` swaps the halves. -/
theorem E_vswap (hd : K.listing.lookup k = some
      ⟨.avx .W64 .W256 (.vperm2i128 (.avx (.ymm d)) (.avx (.ymm a)) (.avx (.ymm a)) (.int64 1)),
        n, rel⟩)
    (h : ∀ x, x.lane 64 0 = (v.q a).lane 64 2 → x.lane 64 1 = (v.q a).lane 64 3 →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  rw [show (1 : Int64).toBitVec.take 8 = 1#8 by decide]
  obtain ⟨h0, h1⟩ := lane_swap ((v.q a).setWidth 256) ((v.q a).setWidth 256)
  exact h _ ((lane_up _ (by decide)).trans (h0.trans (lane_setWidth _ (by decide))))
    ((lane_up _ (by decide)).trans (h1.trans (lane_setWidth _ (by decide)))) _ hs.setq

/-- `vpunpckhqdq d, a, a` brings the high half down. -/
theorem E_vhigh (hd : K.listing.lookup k = some
      ⟨.avx .W64 .W128 (.vpunpckh .W64 (.avx (.xmm d)) (.avx (.xmm a)) (.avx (.xmm a))), n, rel⟩)
    (h : ∀ x, x.lane 64 0 = (v.q a).lane 64 1 →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  exact h _ ((lane_up _ (by decide)).trans ((unpack_high64 _ _ _).trans
    (lane_setWidth _ (by decide)))) _ hs.setq

/-- `vpunpcklqdq d, a, b`: the low 8 bytes of `a`, then those of `b`. -/
theorem E_vlow8 (hd : K.listing.lookup k = some
      ⟨.avx .W64 .W128 (.vpunpckl .W64 (.avx (.xmm d)) (.avx (.xmm a)) (.avx (.xmm b))), n, rel⟩)
    (h : ∀ x, (∀ i, i < 8 → x.lane 8 i = (v.q a).lane 8 i) →
      (∀ i, i < 8 → x.lane 8 (8 + i) = (v.q b).lane 8 i) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  obtain ⟨h0, h1⟩ := unpack_low64 ((v.q a).setWidth 128) ((v.q b).setWidth 128) (by decide)
  refine h _ (fun i hi => ?_) (fun i hi => ?_) _ hs.setq
  · have := lane8_of_lane (c := 8) (j := 0) (j' := 0) ((lane_up _ (by decide)).trans (h0.trans
      (lane_setWidth _ (by decide)))) hi
    simpa using this
  · have := lane8_of_lane (c := 8) (j := 1) (j' := 0) ((lane_up _ (by decide)).trans (h1.trans
      (lane_setWidth _ (by decide)))) hi
    simpa using this

/-- `vpunpckldq d, a, b`: 4 bytes of `a`, then 4 of `b`; what follows does not matter. -/
theorem E_vlow4 (hd : K.listing.lookup k = some
      ⟨.avx .W64 .W128 (.vpunpckl .W32 (.avx (.xmm d)) (.avx (.xmm a)) (.avx (.xmm b))), n, rel⟩)
    (h : ∀ x, (∀ i, i < 4 → x.lane 8 i = (v.q a).lane 8 i) →
      (∀ i, i < 4 → x.lane 8 (4 + i) = (v.q b).lane 8 i) →
      C.E (k + n) ⟨v.g, upd v.q d x, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  obtain ⟨h0, h1⟩ := unpack_low32 ((v.q a).setWidth 128) ((v.q b).setWidth 128) (by decide)
  refine h _ (fun i hi => ?_) (fun i hi => ?_) _ hs.setq
  · have := lane8_of_lane (c := 4) (j := 0) (j' := 0) ((lane_up _ (by decide)).trans (h0.trans
      (lane_setWidth _ (by decide)))) hi
    simpa using this
  · have := lane8_of_lane (c := 4) (j := 1) (j' := 0) ((lane_up _ (by decide)).trans (h1.trans
      (lane_setWidth _ (by decide)))) hi
    simpa using this

/-- `vmovq r64, xmm` -/
theorem E_vmovq_out {r : Reg64} (hd : K.listing.lookup k = some
      ⟨.avx .W64 .W128 (.vmovOut .W64 (.reg (.low r .W64)) (.xmm a)), n, rel⟩)
    (h : C.E (k + n) ⟨upd v.g r ((v.q a).lane 64 0), v.q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  have e : ((v.q a).setWidth 128).setWidth 64 = (v.q a).lane 64 0 := setWidth_lane _ (by decide)
  simp only [take_eq]
  rw [e]
  exact h _ (hs.setg rfl hs.c hs.z)

/-- After `vzeroupper` we do not need to know anything about the vector registers. -/
theorem E_vzeroupper (hd : K.listing.lookup k = some ⟨.avx .W64 .W128 .vzeroupper, n, rel⟩)
    (h : ∀ q, C.E (k + n) ⟨v.g, q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  vexec hs
  generalize s.zmms.zeroUpper = q
  exact h q.get512 _
    { g := hs.g, q := fun _ => rfl, c := hs.c, z := hs.z, mem := hs.mem, df := hs.df }

end Asm
