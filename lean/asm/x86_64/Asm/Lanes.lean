import Asm.Sums

/-!
Vectors, lane by lane. `x.lane c i` is lane `i` of `x`, cut into lanes of `c` bits. The
lemmas say what the lanes are after each of Kraken's vector operations.
-/

namespace Asm

open Kraken.X64

theorem getLsbD_lane {w : Nat} (x : BitVec w) (c i j : Nat) :
    (x.lane c i).getLsbD j = (decide (j < c) && x.getLsbD (c * i + j)) := by
  simp [BitVec.lane, BitVec.getLsbD_extractLsb']

/-- A register and its low part have the same lanes, as far as the part goes. -/
theorem lane_setWidth {m n c i : Nat} (x : BitVec m) (h : c * i + c ≤ n) :
    (x.setWidth n).lane c i = x.lane c i := by
  apply BitVec.eq_of_getLsbD_eq
  intro j hj
  simp only [getLsbD_lane, BitVec.getLsbD_setWidth, hj, decide_true, Bool.true_and]
  simp [show c * i + j < n by omega]

theorem take_eq {m : Nat} (x : BitVec m) (n : Nat) : x.take n = x.setWidth n := by
  apply BitVec.eq_of_getLsbD_eq
  intro j hj
  simp [BitVec.take, hj]

/-- A lane of a wider lane is a lane of the vector. -/
theorem lane_lane {w c : Nat} (x : BitVec w) {k i j : Nat} (hj : j < k) :
    (x.lane (c * k) i).lane c j = x.lane c (k * i + j) := by
  apply BitVec.eq_of_getLsbD_eq
  intro b hb
  have h := Nat.mul_le_mul_left c (show j + 1 ≤ k from hj)
  rw [Nat.mul_add, Nat.mul_one] at h
  simp only [getLsbD_lane, hb, show c * j + b < c * k by omega, decide_true, Bool.true_and]
  rw [Nat.mul_add, ← Nat.mul_assoc, Nat.add_assoc]

theorem lane_zero {w : Nat} (c i : Nat) : (0#w).lane c i = 0#c := by
  apply BitVec.eq_of_getLsbD_eq
  intro j hj
  simp [getLsbD_lane]

theorem lane_or {w : Nat} (x y : BitVec w) (c i : Nat) :
    (x ||| y).lane c i = x.lane c i ||| y.lane c i := by
  apply BitVec.eq_of_getLsbD_eq
  intro j hj
  simp only [getLsbD_lane, BitVec.getLsbD_or, hj, decide_true, Bool.true_and]

theorem lane_andn {w c i : Nat} (x y : BitVec w) (h : c * i + c ≤ w) :
    (~~~x &&& y).lane c i = ~~~x.lane c i &&& y.lane c i := by
  apply BitVec.eq_of_getLsbD_eq
  intro j hj
  simp only [getLsbD_lane, BitVec.getLsbD_and, BitVec.getLsbD_not, hj,
    show c * i + j < w by omega, decide_true, Bool.true_and]

theorem lane_ofLanes {W : AvxWidth} {L : LaneWidth} (f : Fin (W.bits / L.bits) → BitVec L.bits)
    (h : L.bits ≤ W.bits) {i : Nat} (hi : i < W.bits / L.bits) :
    (BitVec.ofLanes W L f h).lane L.bits i = f ⟨i, hi⟩ := by
  have hc : 0 < L.bits := by cases L <;> decide
  have hmul := LaneWidth.bits_mul_div L W h
  apply BitVec.eq_of_getLsbD_eq
  intro j hj
  have h1 : (L.bits * i + j) / L.bits = i := by
    rw [Nat.mul_add_div hc, Nat.div_eq_of_lt hj, Nat.add_zero]
  have h2 : (L.bits * i + j) % L.bits = j := by rw [Nat.mul_add_mod, Nat.mod_eq_of_lt hj]
  have h3 : L.bits * i + j < W.bits := by
    have := Nat.mul_le_mul_left L.bits (show i + 1 ≤ W.bits / L.bits by omega)
    rw [hmul, Nat.mul_add] at this; omega
  rw [getLsbD_lane, BitVec.ofLanes, BitVec.getLsbD_cast, BitVec.getLsbD_flattenList]
  simp only [List.length_reverse, List.length_map, List.length_finRange, hmul, h1, h2, h3, hj,
    decide_true, Bool.true_and]
  rw [List.getElem?_reverse (by simp only [List.length_map, List.length_finRange]; omega)]
  simp only [List.length_map, List.length_finRange,
    show W.bits / L.bits - 1 - (W.bits / L.bits - 1 - i) = i by omega, List.getElem?_map,
    List.getElem?_eq_getElem (show i < (List.finRange (W.bits / L.bits)).length by simpa using hi),
    List.getElem_finRange, Option.map_some, Option.getD_some]
  rfl

theorem tuple_get_ofFn {α : Type} : ∀ {n : Nat} (f : Fin n → α) (i : Fin n),
    Tuple.get (Tuple.ofFn f) i = f i
  | 0, _, i => i.elim0
  | 1, f, i => by
    have : i = 0 := Fin.fin_one_eq_zero i
    subst this; rfl
  | n + 2, f, ⟨0, _⟩ => rfl
  | n + 2, f, ⟨i + 1, h⟩ => by
    simp only [Tuple.ofFn, Tuple.get]
    rw [tuple_get_ofFn]
    rfl

theorem lanes_get_ofFn {L : LaneWidth} {W : AvxWidth} (f : Fin (W.bits / L.bits) → BitVec L.bits)
    (h : L.bits < W.bits) (i : Fin (W.bits / L.bits)) : (Lanes.ofFn L W f h).get i = f i := by
  cases L <;> cases W <;>
    first | exact absurd h (by decide) | exact tuple_get_ofFn f i

/-- An operation on each pair of lanes. -/
theorem lane_packedBinOp {W : AvxWidth} (L : LaneWidth)
    (op : BitVec L.bits → BitVec L.bits → BitVec L.bits) (a b : BitVec W.bits)
    (h : L.bits < W.bits) {i : Nat} (hi : i < W.bits / L.bits) :
    (BitVec.packedBinOp L op a b h).lane L.bits i = op (a.lane L.bits i) (b.lane L.bits i) := by
  unfold BitVec.packedBinOp Lanes.toBitVec
  rw [lane_ofLanes _ _ hi]
  simp only [Lanes.zipWith, BitVec.toLanes, lanes_get_ofFn, BitVec.lane]

/-- A function on each lane. -/
theorem lane_mapLanes {W : AvxWidth} (L : LaneWidth) (f : BitVec L.bits → BitVec L.bits)
    (a : BitVec W.bits) (h : L.bits < W.bits) {i : Nat} (hi : i < W.bits / L.bits) :
    (BitVec.mapLanes L f a h).lane L.bits i = f (a.lane L.bits i) := by
  unfold BitVec.mapLanes Lanes.toBitVec
  rw [lane_ofLanes _ _ hi]
  simp only [Lanes.map, BitVec.toLanes, lanes_get_ofFn, BitVec.lane]

theorem lane_unpack {W : AvxWidth} (L : LaneWidth) (high : Bool) (a b : BitVec W.bits)
    (h : L.bits ≤ W.bits) {i : Nat} (hi : i < W.bits / L.bits) :
    (BitVec.unpack L high a b h).lane L.bits i =
      (if i % 2 == 0 then a else b).lane L.bits (2 * (64 / L.bits) * (i / (2 * (64 / L.bits))) +
        (if high then 64 / L.bits else 0) + i % (2 * (64 / L.bits)) / 2) := by
  unfold BitVec.unpack
  exact lane_ofLanes _ _ hi

theorem unpack_low64 (a b : BitVec 128) (h) :
    (BitVec.unpack (w := .W128) .W64 false a b h).lane 64 0 = a.lane 64 0 ∧
      (BitVec.unpack (w := .W128) .W64 false a b h).lane 64 1 = b.lane 64 0 := by
  have h0 := lane_unpack (W := .W128) .W64 false a b h (i := 0) (by decide)
  have h1 := lane_unpack (W := .W128) .W64 false a b h (i := 1) (by decide)
  exact ⟨by simpa using h0, by simpa using h1⟩

theorem unpack_low32 (a b : BitVec 128) (h) :
    (BitVec.unpack (w := .W128) .W32 false a b h).lane 32 0 = a.lane 32 0 ∧
      (BitVec.unpack (w := .W128) .W32 false a b h).lane 32 1 = b.lane 32 0 := by
  have h0 := lane_unpack (W := .W128) .W32 false a b h (i := 0) (by decide)
  have h1 := lane_unpack (W := .W128) .W32 false a b h (i := 1) (by decide)
  exact ⟨by simpa using h0, by simpa using h1⟩

theorem unpack_high64 (a b : BitVec 128) (h) :
    (BitVec.unpack (w := .W128) .W64 true a b h).lane 64 0 = a.lane 64 1 := by
  have h0 := lane_unpack (W := .W128) .W64 true a b h (i := 0) (by decide)
  simpa using h0

/-- `permute2Halves` with the immediate 1 takes the high half of the first operand and then
its low half. -/
theorem lane_swap (a b : BitVec 256) :
    (a.permute2Halves b 1#8).lane 64 0 = a.lane 64 2 ∧
      (a.permute2Halves b 1#8).lane 64 1 = a.lane 64 3 := by
  have e : a.permute2Halves b 1#8 = Lanes.toBitVec (laneW := .W128) (simdW := .W256)
      (a.lane 128 1, a.lane 128 0) := by
    simp [BitVec.permute2Halves, BitVec.toBitVec128x2, BitVec.ofBitVec128x2]
    rfl
  have h : (a.permute2Halves b 1#8).lane (64 * 2) 0 = a.lane (64 * 2) 1 := by
    rw [e]
    exact lane_ofLanes (W := .W256) (L := .W128) _ _ (i := 0) (by decide)
  have h0 := congrArg (BitVec.lane 64 0) h
  have h1 := congrArg (BitVec.lane 64 1) h
  rw [lane_lane _ (by decide), lane_lane _ (by decide)] at h0 h1
  exact ⟨h0, h1⟩

/-- Equal lanes of `c` bytes have equal bytes. -/
theorem lane8_of_lane {m m' c j j' i : Nat} {y : BitVec m} {z : BitVec m'}
    (h : y.lane (8 * c) j = z.lane (8 * c) j') (hi : i < c) :
    y.lane 8 (c * j + i) = z.lane 8 (c * j' + i) := by
  rw [← lane_lane y hi, h, lane_lane _ hi]

theorem setWidth_lane {m c n : Nat} (x : BitVec m) (h : c ≤ n) :
    (x.setWidth n).setWidth c = x.lane c 0 := by
  apply BitVec.eq_of_getLsbD_eq
  intro j hj
  simp only [getLsbD_lane, BitVec.getLsbD_setWidth, hj, show j < n by omega, decide_true,
    Bool.true_and, Nat.mul_zero, Nat.zero_add]

theorem getLsbD_byteSigns {W : AvxWidth} (a : BitVec W.bits) (i : Nat) :
    a.byteSigns.getLsbD i = (decide (i < W.bytes) && (a.lane 8 i).msb) := by
  unfold BitVec.byteSigns
  rw [BitVec.getLsbD_cast, BitVec.getLsbD_ofBoolListLE]
  by_cases h : i < W.bytes
  · simp [h]
  · simp [h]

/-- `vpsadbw` with zero adds the eight bytes of a lane. -/
theorem toNat_sumAbsDiff_zero (a : BitVec 64) :
    (a.sumAbsDiff 0#64).toNat = sumN 8 fun i => (a.lane 8 i).toNat := by
  have h : ∀ i, (if a.lane 8 i < (0#64).lane 8 i then (0#64).lane 8 i - a.lane 8 i
      else a.lane 8 i - (0#64).lane 8 i) = a.lane 8 i := by
    intro i
    rw [lane_zero, ite_eq_right (by simp [BitVec.lt_def])]
    simp
  unfold BitVec.sumAbsDiff
  simp only [h]
  have b : ∀ i, (a.lane 8 i).toNat < 256 := fun i => (a.lane 8 i).isLt
  have b0 := b 0; have b1 := b 1; have b2 := b 2; have b3 := b 3
  have b4 := b 4; have b5 := b 5; have b6 := b 6; have b7 := b 7
  simp only [show List.range 8 = [0, 1, 2, 3, 4, 5, 6, 7] from rfl, List.foldl, sumN,
    BitVec.toNat_add, BitVec.toNat_setWidth, BitVec.toNat_ofNat]
  omega

/-! ### Loads -/

theorem mapM_some {α β : Type} (g : α → Option β) (f : α → β) :
    ∀ l : List α, (∀ i, i ∈ l → g i = some (f i)) → (l.map g).mapM id = some (l.map f)
  | [], _ => rfl
  | a :: l, h => by
    rw [List.map_cons, List.mapM_cons, mapM_some g f l fun i hi => h i (List.mem_cons_of_mem _ hi)]
    simp [h a List.mem_cons_self]

theorem ofBytes_nat (bs : List UInt8) : Int.ofBytes bs = (Nat.ofBytes bs : Int) := by
  induction bs with
  | nil => rfl
  | cons b bs ih =>
    show Int.ofBytes bs * 256 + b.toNat = ((Nat.ofBytes bs * 256 + b.toNat : Nat) : Int)
    rw [ih]; omega

theorem testBit_ofBytes (bs : List UInt8) : ∀ i (h : i < bs.length) j, j < 8 →
    (Nat.ofBytes bs).testBit (8 * i + j) = bs[i].toNat.testBit j := by
  induction bs with
  | nil => intro i h; simp at h
  | cons b bs ih =>
    intro i h j hj
    show (Nat.ofBytes bs * 256 + b.toNat).testBit _ = _
    rw [Nat.mul_comm, show 256 = 2 ^ 8 from rfl, Nat.testBit_two_pow_mul_add _ b.toNat_lt]
    match i with
    | 0 => simp [hj]
    | i + 1 =>
      rw [ite_eq_right (by omega), show 8 * (i + 1) + j - 8 = 8 * i + j by omega,
        ih i (by simpa using h) j hj]
      simp

/-- If the memory holds the bytes `f 0`, ..., `f (n - 1)` from the address `a` on, then a load
gives them. -/
theorem loadInt_bytes {m : DataMem} {a : BitVec 64} {n : Nat} {f : Nat → UInt8}
    (h : ∀ i, i < n → m.get? (a + .ofNat 64 i) = some (f i)) :
    ∃ z, Mem.loadInt m a n = some z ∧
      ∀ w i, i < n → 8 * i + 8 ≤ w → (BitVec.ofInt w z).lane 8 i = (f i).toBitVec := by
  refine ⟨Int.ofBytes ((List.range n).map f), ?_, ?_⟩
  · unfold Mem.loadInt Mem.loadBytes
    rw [mapM_some _ f _ fun i hi => h i (List.mem_range.mp hi)]
    rfl
  · intro w i hi hw
    rw [ofBytes_nat, BitVec.ofInt_natCast]
    apply BitVec.eq_of_getLsbD_eq
    intro j hj
    rw [getLsbD_lane, BitVec.getLsbD_ofNat, testBit_ofBytes _ i (by simpa using hi) j hj]
    simp only [hj, show 8 * i + j < w by omega, decide_true, Bool.true_and, List.getElem_map,
      List.getElem_range]
    rfl

end Asm
