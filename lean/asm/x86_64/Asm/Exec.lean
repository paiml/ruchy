import Kraken.X64.OmniSemantics
import Asm.Code
import Asm.Lanes

/-!
What each instruction form of the code does. One lemma for each form, about a view of the
state with the registers as functions. The lemmas run backwards: to show that the end is
reached from here, show that it is reached from the next instruction in the new state.
-/

namespace Asm

open Kraken.X64
open Kraken (Labels)

/-! ### The view of the state -/

/-- The function `f`, but with the value `x` at `d`. -/
def upd {α β : Type} [DecidableEq α] (f : α → β) (d : α) (x : β) : α → β :=
  fun r => if r = d then x else f r

/-- The registers and the two flags that the code tests. -/
structure V where
  g : Reg64 → BitVec 64
  q : RegMm → BitVec 512
  c : Bool
  z : Bool

/-- The state `s` looks like `v`, its memory is `m` and its direction flag `df`. -/
structure Sim (m : DataMem) (df : Bool) (v : V) (s : MachineData) : Prop where
  g : ∀ r, s.regs.get64 r = v.g r
  q : ∀ r, s.zmms.get512 r = v.q r
  c : s.status.cf = v.c
  z : s.status.zf = v.z
  mem : s.dmem = m
  df : s.df = df

theorem get64_set64 (s : Reg64s) (d r : Reg64) (x : BitVec 64) :
    (s.set64 d x).get64 r = upd s.get64 d x r := by
  cases d <;> cases r <;> rfl

theorem get512_set512 (s : RegZmms) (d r : RegMm) (x : BitVec 512) :
    (s.set512 d x).get512 r = upd s.get512 d x r := by
  by_cases h : r = d
  · subst h; simp only [upd, ite_true]; cases r <;> rfl
  · simp only [upd, h, ite_false]
    cases d <;> cases r <;> first | rfl | exact absurd rfl h

variable {m : DataMem} {df : Bool} {v : V} {s : MachineData}

/-- A general register and the flags change. -/
theorem Sim.setg (hs : Sim m df v s) {d : Reg64} {x y : BitVec 64} {st : StatusFlags} {c z : Bool}
    (hx : y = x) (hc : st.cf = c) (hz : st.zf = z) :
    Sim m df ⟨upd v.g d x, v.q, c, z⟩ ⟨s.regs.set64 d y, s.zmms, st, s.df, s.dmem⟩ :=
  { g := fun r => by
      show (s.regs.set64 d y).get64 r = upd v.g d x r
      rw [get64_set64, hx]; unfold upd; split
      · rfl
      · exact hs.g r
    q := hs.q, c := hc, z := hz, mem := hs.mem, df := hs.df }

/-- A vector register changes. -/
theorem Sim.setq (hs : Sim m df v s) {d : RegMm} {x : BitVec 512} :
    Sim m df ⟨v.g, upd v.q d x, v.c, v.z⟩ ⟨s.regs, s.zmms.set512 d x, s.status, s.df, s.dmem⟩ :=
  { q := fun r => by
      show (s.zmms.set512 d x).get512 r = upd v.q d x r
      rw [get512_set512]; unfold upd; split
      · rfl
      · exact hs.q r
    g := hs.g, c := hs.c, z := hs.z, mem := hs.mem, df := hs.df }

/-- Only the flags change. -/
theorem Sim.setf (hs : Sim m df v s) {st : StatusFlags} {c z : Bool} (hc : st.cf = c)
    (hz : st.zf = z) : Sim m df ⟨v.g, v.q, c, z⟩ ⟨s.regs, s.zmms, st, s.df, s.dmem⟩ :=
  { g := hs.g, q := hs.q, c := hc, z := hz, mem := hs.mem, df := hs.df }

/-! ### Reaching the end -/

/-- Everything that stays the same during a run: the code and where it lies, the state at
the entry, the bytes to look at, the return address, and the number to return. -/
structure Ctx (K : Code) where
  code : Int64 → UInt8
  base : Int64
  s0 : MachineData
  xs : List UInt8
  ra : BitVec 64
  res : Nat
  h_code : ∀ i (h : i < K.bytes.length), code (base + .ofNat i) = K.bytes[i]
  h_len : xs.length < 2 ^ 64
  h_mem : ∀ i (h : i < xs.length), s0.dmem.get? (s0.regs.rdi + .ofNat 64 i) = some xs[i]
  h_ra : Mem.loadInt s0.dmem s0.regs.rsp 8 = some (ra.toNat : Int)

/-- The registers that a function must give back as it got them. -/
def saved : List Reg64 := [.rbx, .rbp, .r12, .r13, .r14, .r15]

/-- What holds after the function has returned. -/
structure Ctx.Post {K : Code} (C : Ctx K) (t : MachineState) : Prop where
  pc : t.pc = .ofBitVec C.ra
  rax : (t.data.regs.get64 .rax).toNat = C.res
  rsp : t.data.regs.get64 .rsp = C.s0.regs.rsp + 8
  saved : ∀ r ∈ saved, t.data.regs.get64 r = C.s0.regs.get64 r
  df : t.data.df = C.s0.df
  mem : t.data.dmem = C.s0.dmem

/-- From the instruction at byte `k`, in every state that looks like `v`, the function
returns with the right result. -/
def Ctx.E {K : Code} (C : Ctx K) (k : Nat) (v : V) : Prop :=
  ∀ s, Sim C.s0.dmem C.s0.df v s → Eventually (step C.code) C.Post ⟨s, C.base + .ofNat k⟩

variable {K : Code} {C : Ctx K} {k n j : Nat} {rel : Int64}

theorem code_eq (C : Ctx K) (k : Nat) :
    (fun i => C.code (C.base + .ofNat k + .ofNat i)) =
      codeFrom K.bytes k (fun i => C.code (C.base + .ofNat k + .ofNat i)) := by
  funext i
  unfold codeFrom
  rw [List.getD_eq_getElem?_getD]
  by_cases h : k + i < K.bytes.length
  · rw [List.getElem?_eq_getElem h, Option.getD_some, ← C.h_code _ h, Int64.ofNat_add,
      Int64.add_assoc]
  · rw [List.getElem?_eq_none (by omega), Option.getD_none]

theorem mem_of_lookup {α β : Type} [BEq α] [LawfulBEq α] {a : α} {b : β} :
    ∀ {l : List (α × β)}, l.lookup a = some b → (a, b) ∈ l
  | [], h => by simp at h
  | (x, y) :: l, h => by
    rw [List.lookup_cons] at h
    split at h
    · next hx => rw [← eq_of_beq hx] ; cases h; exact List.mem_cons_self
    · exact List.mem_cons_of_mem _ (mem_of_lookup h)

/-- One step, for any instruction of the listing. -/
theorem E_of {i : Instr} (hd : K.listing.lookup k = some ⟨i, n, rel⟩)
    (H : ∀ s, Sim C.s0.dmem C.s0.df v s → ∀ L : Labels,
      (∀ l, L.label! l = C.base + (.ofNat (k + n) + rel)) →
      (i.interp s ⟨C.base + .ofNat k, C.base + .ofNat (k + n)⟩
        (fun t => .done ⟨t, C.base + .ofNat (k + n)⟩) (fun pc t => .done ⟨t, pc⟩)).All
          (Eventually (step C.code) C.Post)) : C.E k v := by
  intro s hs
  refine .step _ (Eventually (step C.code) C.Post) ?_ (fun _ h => h)
  unfold step effects
  rw [show (fun i => C.code ((⟨s, C.base + .ofNat k⟩ : MachineState).pc + .ofNat i)) =
    codeFrom K.bytes k _ from code_eq C k, K.decode_listing (mem_of_lookup hd), Option.map_some]
  have hn : C.base + .ofNat k + .ofNat n = C.base + .ofNat (k + n) := by
    rw [Int64.ofNat_add, Int64.add_assoc]
  simp only [hn]
  refine H s hs _ fun l => ?_
  rw [Labels.label!_of_label? (a := C.base + .ofNat k + .ofNat n + rel) rfl, hn, Int64.add_assoc]

/-! ### General registers -/

theorem getLsbD_shl {w m i : Nat} (x : BitVec w) (hi : i < w) :
    (x <<< m).getLsbD i = (decide (m ≤ i) && x.getLsbD (i - m)) := by
  rw [BitVec.getLsbD_shiftLeft]
  by_cases h : i < m
  · simp [h, show ¬ m ≤ i by omega]
  · simp [h, hi, show m ≤ i by omega]

theorem get_low (s : Reg64s) (r : Reg64) (w : Width) :
    s.get (.low r w) = (s.get64 r).setWidth w.bits := by
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  have : i < 64 := Nat.lt_of_lt_of_le hi (by cases w <;> decide)
  simp [Reg64s.get, Reg.base, Reg.offset, BitVec.take, BitVec.drop, hi, this]

/-- An instruction with operands of 64 or 32 bits writes the whole register. -/
theorem set_low64 (s : Reg64s) (r : Reg64) (x : BitVec 64) :
    s.set (.low r .W64) x = s.set64 r x := rfl

theorem set_low32 (s : Reg64s) (r : Reg64) (x : BitVec 32) :
    s.set (.low r .W32) x = s.set64 r (x.setWidth 64) := rfl

theorem toNat_low (x : BitVec 64) (h : x.toNat < 2 ^ 32) : (x.setWidth 32).toNat = x.toNat := by
  rw [BitVec.toNat_setWidth, Nat.mod_eq_of_lt h]

theorem cf_sub {w : Nat} (a b : BitVec w) :
    ((a - b).unsigned != a.unsigned - b.unsigned) = decide (a.toNat < b.toNat) := by
  have ha := a.isLt
  have hb := b.isLt
  unfold BitVec.unsigned
  rw [BitVec.toNat_sub, Bool.eq_iff_iff]
  simp only [bne_iff_ne, ne_eq, decide_eq_true_eq]
  by_cases h : a.toNat < b.toNat
  · rw [Nat.mod_eq_of_lt (by omega)]; omega
  · rw [show 2 ^ w - b.toNat + a.toNat = (a.toNat - b.toNat) + 2 ^ w by omega, Nat.add_mod_right,
      Nat.mod_eq_of_lt (by omega)]; omega

theorem zf_eq {w : Nat} (a : BitVec w) : (a == BitVec.zero w) = decide (a.toNat = 0) := by
  rw [Bool.eq_iff_iff]
  simp only [beq_iff_eq, decide_eq_true_eq]
  constructor
  · rintro rfl; rfl
  · intro h; exact BitVec.eq_of_toNat_eq h

/-- Computes what Kraken says about an instruction on general registers. -/
macro "exec" h:ident : tactic => `(tactic|
  simp only [Instr.interp, Operation.interp, Operand.interp, RegOrMem.interp, MachineData.set,
    MachineData.setReg, ConstExpr.interp!, CondCode.interp, Kraken.Effects.All,
    Kraken.Effects.All_require_read_access, require_exec_access, get_low, set_low64, set_low32,
    Sim.g $h, Sim.c $h, Sim.z $h, StatusFlags.from_result, ShiftCountExpr.interpMasked,
    ShiftCountExpr.interp, Width.bits, BitVec.truncate_eq_setWidth, BitVec.setWidth_eq])

theorem zf_sub {w : Nat} (a b : BitVec w) :
    ((a - b) == BitVec.zero w) = decide (a.toNat = b.toNat) := by
  have ha := a.isLt
  have hb := b.isLt
  rw [zf_eq, BitVec.toNat_sub]
  congr 1
  rw [eq_iff_iff]
  by_cases h : a.toNat < b.toNat
  · rw [Nat.mod_eq_of_lt (by omega)]; omega
  · rw [show 2 ^ w - b.toNat + a.toNat = (a.toNat - b.toNat) + 2 ^ w by omega, Nat.add_mod_right,
      Nat.mod_eq_of_lt (by omega)]; omega

section
variable {a b d : Reg64} {c : Int64}

theorem E_cmp64i (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.cmp (.reg (.low a .W64)) (.imm (.int64 c))), n, rel⟩)
    (m : Nat) (hm : c.toBitVec.toNat = m)
    (h : C.E (k + n) ⟨v.g, v.q, decide ((v.g a).toNat < m), decide ((v.g a).toNat = m)⟩) :
    C.E k v := by
  subst hm
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact h _ (hs.setf (cf_sub _ _) (zf_sub _ _))

theorem E_cmp32i (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.cmp (.reg (.low a .W32)) (.imm (.int64 c))), n, rel⟩)
    (m : Nat) (hm : (c.toBitVec.setWidth 32).toNat = m) (ha : (v.g a).toNat < 2 ^ 32)
    (h : C.E (k + n) ⟨v.g, v.q, decide ((v.g a).toNat < m), decide ((v.g a).toNat = m)⟩) :
    C.E k v := by
  subst hm
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  rw [← toNat_low _ ha] at h
  exact h _ (hs.setf (cf_sub _ _) (zf_sub _ _))

theorem E_cmp64 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.cmp (.reg (.low a .W64)) (.regOrMem (.reg (.low b .W64)))), n, rel⟩)
    (h : C.E (k + n) ⟨v.g, v.q, decide ((v.g a).toNat < (v.g b).toNat),
      decide ((v.g a).toNat = (v.g b).toNat)⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact h _ (hs.setf (cf_sub _ _) (zf_sub _ _))

theorem E_test64 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.test (.reg (.low a .W64)) (.regOrMem (.reg (.low a .W64)))), n, rel⟩)
    (h : C.E (k + n) ⟨v.g, v.q, false, decide ((v.g a).toNat = 0)⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact fun af => h _ (hs.setf rfl ((zf_eq _).trans (by rw [BitVec.and_self])))

theorem E_test32 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.test (.reg (.low a .W32)) (.regOrMem (.reg (.low a .W32)))), n, rel⟩)
    (ha : (v.g a).toNat < 2 ^ 32)
    (h : C.E (k + n) ⟨v.g, v.q, false, decide ((v.g a).toNat = 0)⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact fun af => h _ (hs.setf rfl ((zf_eq _).trans (by rw [BitVec.and_self, toNat_low _ ha])))

/-- `test r8, 64` looks at bit 6. -/
theorem E_test_bit6 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W8 (.test (.reg (.low a .W8)) (.imm (.int64 64))), n, rel⟩)
    (h : C.E (k + n) ⟨v.g, v.q, false, decide ((v.g a).toNat / 64 % 2 = 0)⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  refine fun af => h _ (hs.setf rfl ?_)
  have h8 : ∀ y : BitVec 8, (y &&& (64 : Int64).toBitVec.setWidth 8 == BitVec.zero 8) =
      decide (y.toNat / 64 % 2 = 0) := by decide
  refine (h8 _).trans ?_
  rw [BitVec.toNat_setWidth]
  congr 1
  rw [eq_iff_iff]
  omega

/-- `sub r32, i`, also if it borrows. -/
theorem E_sub32i_cf (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.sub (.reg (.low a .W32)) (.imm (.int64 c))), n, rel⟩)
    (m : Nat) (hm : (c.toBitVec.setWidth 32).toNat = m) (ha : (v.g a).toNat < 2 ^ 32)
    (h : ∀ x, (m ≤ (v.g a).toNat → x.toNat = (v.g a).toNat - m) →
      C.E (k + n) ⟨upd v.g a x, v.q, decide ((v.g a).toNat < m), decide ((v.g a).toNat = m)⟩) :
    C.E k v := by
  subst hm
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  rw [← toNat_low _ ha] at h
  refine h _ (fun hle => ?_) _ (hs.setg rfl (cf_sub _ _) (zf_sub _ _))
  rw [BitVec.toNat_setWidth, BitVec.toNat_sub]
  omega

theorem E_sub32i (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.sub (.reg (.low a .W32)) (.imm (.int64 c))), n, rel⟩)
    (m : Nat) (hm : (c.toBitVec.setWidth 32).toNat = m)
    (ha : (v.g a).toNat < 2 ^ 32) (hle : m ≤ (v.g a).toNat)
    (h : ∀ x cf, x.toNat = (v.g a).toNat - m →
      C.E (k + n) ⟨upd v.g a x, v.q, cf, decide ((v.g a).toNat = m)⟩) : C.E k v :=
  E_sub32i_cf hd m hm ha fun x hx => h x _ (hx hle)

/-- `sub r64, i` with its carry flag. -/
theorem E_sub64i_cf (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.sub (.reg (.low a .W64)) (.imm (.int64 c))), n, rel⟩)
    (h : ∀ zf, C.E (k + n)
      ⟨upd v.g a (v.g a - c.toBitVec), v.q, decide ((v.g a).toNat < c.toBitVec.toNat), zf⟩) :
    C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact h _ _ (hs.setg rfl (cf_sub _ _) rfl)

theorem E_sub64i (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.sub (.reg (.low a .W64)) (.imm (.int64 c))), n, rel⟩)
    (h : ∀ cf zf, C.E (k + n) ⟨upd v.g a (v.g a - c.toBitVec), v.q, cf, zf⟩) : C.E k v :=
  E_sub64i_cf hd fun zf => h _ zf

theorem E_add64i (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.add (.reg (.low a .W64)) (.imm (.int64 c))), n, rel⟩)
    (h : ∀ cf zf, C.E (k + n) ⟨upd v.g a (c.toBitVec + v.g a), v.q, cf, zf⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact h _ _ _ (hs.setg rfl rfl rfl)

theorem E_sub64 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.sub (.reg (.low a .W64)) (.regOrMem (.reg (.low b .W64)))), n, rel⟩)
    (hle : (v.g b).toNat ≤ (v.g a).toNat)
    (h : ∀ x cf zf, x.toNat = (v.g a).toNat - (v.g b).toNat →
      C.E (k + n) ⟨upd v.g a x, v.q, cf, zf⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  refine h _ _ _ ?_ _ (hs.setg rfl rfl rfl)
  have := (v.g a).isLt
  rw [BitVec.toNat_sub]; omega

theorem E_add64 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.add (.reg (.low d .W64)) (.regOrMem (.reg (.low a .W64)))), n, rel⟩)
    (h : ∀ cf zf, C.E (k + n) ⟨upd v.g d (v.g a + v.g d), v.q, cf, zf⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact h _ _ _ (hs.setg rfl rfl rfl)

theorem E_add32 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.add (.reg (.low d .W32)) (.regOrMem (.reg (.low a .W32)))), n, rel⟩)
    (hlt : (v.g d).toNat + (v.g a).toNat < 2 ^ 32)
    (h : ∀ x cf zf, x.toNat = (v.g d).toNat + (v.g a).toNat →
      C.E (k + n) ⟨upd v.g d x, v.q, cf, zf⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  refine h _ _ _ ?_ _ (hs.setg rfl rfl rfl)
  rw [BitVec.toNat_setWidth, BitVec.toNat_add, toNat_low _ (by omega), toNat_low _ (by omega)]
  omega

theorem E_dec64 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.dec (.reg (.low a .W64))), n, rel⟩)
    (ha : 0 < (v.g a).toNat)
    (h : ∀ x, x.toNat = (v.g a).toNat - 1 →
      C.E (k + n) ⟨upd v.g a x, v.q, v.c, decide (x.toNat = 0)⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  refine h _ ?_ _ (hs.setg rfl rfl (zf_eq _))
  have := (v.g a).isLt
  rw [BitVec.toNat_sub]
  rw [show (1 : BitVec 64).toNat = 1 from rfl]
  omega

theorem E_neg32 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.neg (.reg (.low a .W32))), n, rel⟩)
    (h0 : 0 < (v.g a).toNat) (ha : (v.g a).toNat < 2 ^ 32)
    (h : ∀ x cf zf, x.toNat = 2 ^ 32 - (v.g a).toNat →
      C.E (k + n) ⟨upd v.g a x, v.q, cf, zf⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  refine h _ _ _ ?_ _ (hs.setg rfl rfl rfl)
  rw [BitVec.toNat_setWidth, BitVec.toNat_neg, toNat_low _ ha]
  omega

/-- `xor r32, r32` with twice the same register gives zero. -/
theorem E_zero (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.xor (.reg (.low d .W32)) (.regOrMem (.reg (.low d .W32)))), n, rel⟩)
    (h : C.E (k + n) ⟨upd v.g d 0#64, v.q, false, true⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact fun af => h _ (hs.setg (by rw [BitVec.xor_self]; rfl) rfl (by rw [BitVec.xor_self]; rfl))

theorem E_and32i (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.and (.reg (.low a .W32)) (.imm (.int64 c))), n, rel⟩)
    (h : ∀ x, x = ((v.g a).setWidth 32 &&& c.toBitVec.setWidth 32).setWidth 64 →
      C.E (k + n) ⟨upd v.g a x, v.q, false, decide (x.toNat = 0)⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  refine fun af => h _ rfl _ (hs.setg rfl rfl ((zf_eq _).trans ?_))
  rw [BitVec.toNat_setWidth_of_le (by decide)]

theorem E_or64 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.or (.reg (.low d .W64)) (.regOrMem (.reg (.low a .W64)))), n, rel⟩)
    (h : ∀ x zf, (∀ i, i < 64 → x.getLsbD i = ((v.g d).getLsbD i || (v.g a).getLsbD i)) →
      C.E (k + n) ⟨upd v.g d x, v.q, false, zf⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact fun af => h _ _ (fun i _ => BitVec.getLsbD_or) _ (hs.setg rfl rfl rfl)

theorem E_or32 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.or (.reg (.low d .W32)) (.regOrMem (.reg (.low a .W32)))), n, rel⟩)
    (h : ∀ x zf, (∀ i, i < 32 → x.getLsbD i = ((v.g d).getLsbD i || (v.g a).getLsbD i)) →
      C.E (k + n) ⟨upd v.g d x, v.q, false, zf⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  refine fun af => h _ _ (fun i hi => ?_) _ (hs.setg rfl rfl rfl)
  simp only [BitVec.getLsbD_setWidth, BitVec.getLsbD_or, hi, show i < 64 by omega, decide_true,
    Bool.true_and]

theorem E_mov64 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.mov (.reg (.low d .W64)) (.regOrMem (.reg (.low a .W64)))), n, rel⟩)
    (h : C.E (k + n) ⟨upd v.g d (v.g a), v.q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact h _ (hs.setg rfl hs.c hs.z)

theorem E_mov32 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.mov (.reg (.low d .W32)) (.regOrMem (.reg (.low a .W32)))), n, rel⟩)
    (h : ∀ x, (∀ i, i < 32 → x.getLsbD i = (v.g a).getLsbD i) →
      C.E (k + n) ⟨upd v.g d x, v.q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  refine h _ (fun i hi => ?_) _ (hs.setg rfl hs.c hs.z)
  simp only [BitVec.getLsbD_setWidth, hi, show i < 64 by omega, decide_true, Bool.true_and]

theorem E_mov32i (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.mov (.reg (.low d .W32)) (.imm (.int64 c))), n, rel⟩)
    (h : C.E (k + n) ⟨upd v.g d ((c.toBitVec.setWidth 32).setWidth 64), v.q, v.c, v.z⟩) :
    C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact h _ (hs.setg rfl hs.c hs.z)

theorem E_movzx (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.movzx (.reg (.low d .W32)) (.reg (.low a .W8))), n, rel⟩)
    (h : ∀ x, (∀ i, i < 32 → x.getLsbD i = (decide (i < 8) && (v.g a).getLsbD i)) →
      C.E (k + n) ⟨upd v.g d x, v.q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  refine h _ (fun i hi => ?_) _ (hs.setg rfl hs.c hs.z)
  simp only [BitVec.getLsbD_setWidth, hi, show i < 64 by omega, decide_true, Bool.true_and]

theorem E_cmovb (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.cmovcc .c (.low d .W64) (.reg (.low a .W64))), n, rel⟩)
    (h : ∀ x, x = (if v.c then v.g a else v.g d) → C.E (k + n) ⟨upd v.g d x, v.q, v.c, v.z⟩) :
    C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact h _ rfl _ (hs.setg rfl hs.c hs.z)

/-- `sete` writes one byte. After `xor` the others are zero. -/
theorem E_sete (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W8 (.setcc .z (RegOrMem.reg (.low d .W8))), n, rel⟩)
    (h0 : v.g d = 0#64)
    (h : ∀ x, x.toNat = v.z.toNat → C.E (k + n) ⟨upd v.g d x, v.q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  have e : ∀ y : BitVec 8, s.regs.set (.low d .W8) y = s.regs.set64 d (y.setWidth 64) := by
    intro y
    show s.regs.set64 d ((s.regs.get64 d).replaceLow y) = _
    rw [hs.g, h0]
    congr 1
    exact (show ∀ y : BitVec 8, (0#64).replaceLow y = y.setWidth 64 by decide) y
  rw [e]
  refine h _ ?_ _ (hs.setg rfl hs.c hs.z)
  cases v.z <;> rfl

/-! ### Shifts and bits -/

theorem E_shl64i (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.shl (.reg (.low a .W64)) (.imm8 (.int64 c))), n, rel⟩)
    (m : Nat) (hm : (c.toBitVec.take 8).toNat &&& 63 = m) (h1 : 1 < m) (h64 : m < 64)
    (h : ∀ x cf zf, (∀ i, i < 64 → x.getLsbD i = (decide (m ≤ i) && (v.g a).getLsbD (i - m))) →
      C.E (k + n) ⟨upd v.g a x, v.q, cf, zf⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  simp only [hm, h64, beq_iff_eq, show m ≠ 0 by omega, show m ≠ 1 by omega, ite_false, ite_true,
    Kraken.Effects.All]
  refine fun af of => h _ _ _ (fun i hi => ?_) _ (hs.setg rfl rfl rfl)
  exact getLsbD_shl _ hi

theorem E_shr64i (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.shr (.reg (.low a .W64)) (.imm8 (.int64 c))), n, rel⟩)
    (m : Nat) (hm : (c.toBitVec.take 8).toNat &&& 63 = m) (h1 : 1 < m) (h64 : m < 64)
    (h : ∀ x cf, x.toNat = (v.g a).toNat / 2 ^ m →
      C.E (k + n) ⟨upd v.g a x, v.q, cf, decide (x.toNat = 0)⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  simp only [hm, h64, beq_iff_eq, show m ≠ 0 by omega, show m ≠ 1 by omega, ite_false, ite_true,
    Kraken.Effects.All]
  refine fun af of => h _ _ ?_ _ (hs.setg rfl rfl (zf_eq _))
  rw [BitVec.ushiftRight_eq, BitVec.toNat_ushiftRight, Nat.shiftRight_eq_div_pow]

theorem E_shr32i (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.shr (.reg (.low a .W32)) (.imm8 (.int64 c))), n, rel⟩)
    (m : Nat) (hm : (c.toBitVec.take 8).toNat &&& 31 = m) (h1 : 1 < m) (h32 : m < 32)
    (h : ∀ x cf zf, (∀ i, i < 32 → x.getLsbD i = (decide (m + i < 32) && (v.g a).getLsbD (m + i))) →
      C.E (k + n) ⟨upd v.g a x, v.q, cf, zf⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  simp only [hm, h32, beq_iff_eq, show m ≠ 0 by omega, show m ≠ 1 by omega, ite_false, ite_true,
    Kraken.Effects.All]
  refine fun af of => h _ _ _ (fun i hi => ?_) _ (hs.setg rfl rfl rfl)
  simp only [BitVec.ushiftRight_eq, BitVec.getLsbD_setWidth, BitVec.getLsbD_ushiftRight,
    show i < 64 by omega, decide_true, Bool.true_and]

theorem and63 (x : Nat) : x &&& 63 = x % 64 := Nat.and_two_pow_sub_one_eq_mod x 6
theorem and31 (x : Nat) : x &&& 31 = x % 32 := Nat.and_two_pow_sub_one_eq_mod x 5

theorem E_shlx64 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.shlx (.low d .W64) (.reg (.low a .W64)) (.low b .W64)), n, rel⟩)
    (m : Nat) (hm : (v.g b).toNat % 64 = m)
    (h : ∀ x, (∀ i, i < 64 → x.getLsbD i = (decide (m ≤ i) && (v.g a).getLsbD (i - m))) →
      C.E (k + n) ⟨upd v.g d x, v.q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  rw [and63, hm]
  exact h _ (fun i hi => getLsbD_shl _ hi) _ (hs.setg rfl hs.c hs.z)

theorem E_shrx64 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.shrx (.low d .W64) (.reg (.low a .W64)) (.low b .W64)), n, rel⟩)
    (m : Nat) (hm : (v.g b).toNat % 64 = m)
    (h : ∀ x, (∀ i, i < 64 → x.getLsbD i = (v.g a).getLsbD (m + i)) →
      C.E (k + n) ⟨upd v.g d x, v.q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  rw [and63, hm]
  exact h _ (fun i _ => BitVec.getLsbD_ushiftRight ..) _ (hs.setg rfl hs.c hs.z)

theorem E_shlx32 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.shlx (.low d .W32) (.reg (.low a .W32)) (.low b .W32)), n, rel⟩)
    (m : Nat) (hm : (v.g b).toNat = m) (hb : m < 32)
    (h : ∀ x, (∀ i, i < 32 → x.getLsbD i = (decide (m ≤ i) && (v.g a).getLsbD (i - m))) →
      C.E (k + n) ⟨upd v.g d x, v.q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  rw [and31, toNat_low _ (by omega), hm, Nat.mod_eq_of_lt hb]
  refine h _ (fun i hi => ?_) _ (hs.setg rfl hs.c hs.z)
  rw [BitVec.getLsbD_setWidth, getLsbD_shl _ hi, BitVec.getLsbD_setWidth]
  simp only [show i < 64 by omega, show i - m < 32 by omega, decide_true, Bool.true_and]

theorem E_popcnt64 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.popcnt (.low d .W64) (.reg (.low a .W64))), n, rel⟩)
    (h : ∀ x zf, x.toNat = cnt (v.g a).getLsbD 64 → C.E (k + n) ⟨upd v.g d x, v.q, false, zf⟩) :
    C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  exact h _ _ (toNat_cpop _) _ (hs.setg rfl rfl rfl)

theorem E_popcnt32 (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.popcnt (.low d .W32) (.reg (.low a .W32))), n, rel⟩)
    (h : ∀ x zf, x.toNat = cnt (v.g a).getLsbD 32 → C.E (k + n) ⟨upd v.g d x, v.q, false, zf⟩) :
    C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  refine h _ _ ?_ _ (hs.setg rfl rfl rfl)
  rw [BitVec.toNat_setWidth_of_le (by decide), toNat_cpop]
  exact cnt_congr fun i hi => by rw [BitVec.getLsbD_setWidth]; simp [hi]

/-! ### Jumps -/

theorem E_jcc {cc : CondCode} {t : Bool} (j : Nat)
    (hd : K.listing.lookup k = some ⟨.regular .W64 .W64 (.jcc cc "target"), n, rel⟩)
    (hj : Int64.ofNat (k + n) + rel = Int64.ofNat j)
    (ht : ∀ f : StatusFlags, f.cf = v.c → f.zf = v.z → cc.interp f = t)
    (h1 : t = true → C.E j v) (h0 : t = false → C.E (k + n) v) : C.E k v := by
  refine E_of hd fun s hs L hL => ?_
  simp only [Instr.interp, Operation.interp,
    ht _ hs.c hs.z, hL, hj]
  cases t with
  | true => exact h1 rfl _ hs
  | false => exact h0 rfl _ hs

theorem E_jb (j : Nat)
    (hd : K.listing.lookup k = some ⟨.regular .W64 .W64 (.jcc .c "target"), n, rel⟩)
    (hj : Int64.ofNat (k + n) + rel = Int64.ofNat j)
    (h1 : v.c = true → C.E j v) (h0 : v.c = false → C.E (k + n) v) : C.E k v :=
  E_jcc j hd hj (fun _ hc _ => hc) h1 h0

theorem E_je (j : Nat)
    (hd : K.listing.lookup k = some ⟨.regular .W64 .W64 (.jcc .z "target"), n, rel⟩)
    (hj : Int64.ofNat (k + n) + rel = Int64.ofNat j)
    (h1 : v.z = true → C.E j v) (h0 : v.z = false → C.E (k + n) v) : C.E k v :=
  E_jcc j hd hj (fun _ _ hz => hz) h1 h0

theorem E_jne (j : Nat)
    (hd : K.listing.lookup k = some ⟨.regular .W64 .W64 (.jcc .nz "target"), n, rel⟩)
    (hj : Int64.ofNat (k + n) + rel = Int64.ofNat j)
    (h1 : v.z = false → C.E j v) (h0 : v.z = true → C.E (k + n) v) : C.E k v :=
  E_jcc j hd hj (fun _ _ hz => congrArg (!·) hz) (fun h => h1 (by simpa using h))
    (fun h => h0 (by simpa using h))

theorem E_ja (j : Nat)
    (hd : K.listing.lookup k = some ⟨.regular .W64 .W64 (.jcc .a "target"), n, rel⟩)
    (hj : Int64.ofNat (k + n) + rel = Int64.ofNat j)
    (h1 : v.c = false → v.z = false → C.E j v) (h0 : v.c = true ∨ v.z = true → C.E (k + n) v) :
    C.E k v :=
  E_jcc j hd hj (fun _ hc hz => show (!_ && !_) = (!v.c && !v.z) by rw [hc, hz])
    (fun h => h1 (by simp_all) (by simp_all)) (fun h => h0 (by
      cases hc : v.c <;> cases hz : v.z <;> simp_all))

theorem E_jmp {to : Int64} (j : Nat) (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.jmp (.rel (.int64 to))), n, rel⟩)
    (hj : Int64.ofNat (k + n) + to = Int64.ofNat j) (h : C.E j v) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  simp only [Instr.interp, Operation.interp, RelRegOrMem.interp, ConstExpr.interp!,
    Int64.ofBitVec_toBitVec, Int64.add_assoc, hj]
  exact h _ hs

/-! ### Memory -/

theorem All_load {s : MachineData} {addr : BitVec 64} {w : Width} {i : Int}
    {ret : w.type → MachineData → Effects} {post : MachineState → Prop}
    (h : Mem.loadInt s.dmem addr w.bytes = some i) (hk : (ret (.ofInt _ i) s).All post) :
    (s.load addr w ret).All post := by
  unfold MachineData.load
  rw [Kraken.Effects.All_require_read_access]
  simp only [h]
  exact hk

/-- The address of the first byte. -/
abbrev Ctx.p (C : Ctx K) : BitVec 64 := C.s0.regs.rdi

/-- Byte `i` of the slice. -/
def Ctx.byte (C : Ctx K) (i : Nat) : BitVec 8 := (C.xs.getD i 0).toBitVec

/-- A load of `n` bytes inside the slice. -/
theorem load_slice (C : Ctx K) {o n : Nat} (h : o + n ≤ C.xs.length) :
    ∃ z, Mem.loadInt C.s0.dmem (C.p + .ofNat 64 o) n = some z ∧
      ∀ w i, i < n → 8 * i + 8 ≤ w →
        (BitVec.ofInt w z).lane 8 i = C.byte (o + i) := by
  refine loadInt_bytes (f := fun i => C.xs.getD (o + i) 0) fun i hi => ?_
  rw [BitVec.add_assoc, ← BitVec.ofNat_add, C.h_mem (o + i) (by omega)]
  simp [List.getD_eq_getElem?_getD, show o + i < C.xs.length by omega]

theorem addr_ptr {L : Labels} (g : Reg64s) (p : Std.Rco Int64) (b : Reg64) (e : Int64) :
    (@AddrExpr.interp L ⟨.W64⟩ (ptr b e) g p : BitVec 64) = g.get64 b + e.toBitVec := by
  simp only [AddrExpr.interp, ConstExpr.interp!, BitVec.toAddressSize, take_eq, BitVec.signed,
    Width.bits, BitVec.setWidth_eq, Int.add_zero, BitVec.ofInt_add, BitVec.ofInt_toInt]
  rw [← Int64.toInt_toBitVec, BitVec.ofInt_toInt]

theorem addr_scaled {L : Labels} (g : Reg64s) (p : Std.Rco Int64) (b i : Reg64) (w : Width)
    (e : Int64) : (@AddrExpr.interp L ⟨.W64⟩ (scaled b i w e) g p : BitVec 64) =
      g.get64 b + g.get64 i * .ofNat 64 w.bytes + e.toBitVec := by
  simp only [AddrExpr.interp, ConstExpr.interp!, BitVec.toAddressSize, take_eq, BitVec.signed,
    Width.bits, BitVec.setWidth_eq, BitVec.ofInt_add, BitVec.ofInt_mul, BitVec.ofInt_natCast,
    BitVec.ofInt_toInt]
  rw [← Int64.toInt_toBitVec, BitVec.ofInt_toInt]

/-- What a memory operand means, in terms of the view. -/
def V.addr (v : V) (m : AddrExpr) : Option (BitVec 64) :=
  match m with
  | ⟨some (.reg b), none, .int64 e⟩ => some (v.g b + e.toBitVec)
  | ⟨some (.reg b), some ⟨i, w⟩, .int64 e⟩ =>
    some (v.g b + v.g i * .ofNat 64 w.bytes + e.toBitVec)
  | _ => none

theorem addr_eq {L : Labels} (hs : Sim m df v s) (p : Std.Rco Int64) {a : AddrExpr} {x : BitVec 64}
    (h : v.addr a = some x) : (@AddrExpr.interp L ⟨.W64⟩ a s.regs p : BitVec 64) = x := by
  unfold V.addr at h
  split at h
  · cases h; rw [← hs.g]; exact addr_ptr ..
  · cases h; rw [← hs.g, ← hs.g]; exact addr_scaled ..
  · cases h

/-- `lea` gives the address itself. -/
theorem E_lea {e : AddrExpr} {x : BitVec 64} (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W64 (.lea (.low d .W64) e), n, rel⟩) (he : v.addr e = some x)
    (h : C.E (k + n) ⟨upd v.g d x, v.q, v.c, v.z⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  exec hs
  rw [addr_eq hs _ he]
  exact h _ (hs.setg rfl hs.c hs.z)

/-- `movzx r32, byte [m]` -/
theorem E_movzx_mem {e : AddrExpr} (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W32 (.movzx (.reg (.low d .W32)) (RegOrMem.mem (w := .W8) e)), n, rel⟩)
    (o : Nat) (ho : o < C.xs.length) (he : v.addr e = some (C.p + .ofNat 64 o))
    (h : ∀ x, x.toNat = (C.byte o).toNat → C.E (k + n) ⟨upd v.g d x, v.q, v.c, v.z⟩) :
    C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  obtain ⟨z, hz, hl⟩ := load_slice C (o := o) (n := 1) (by omega)
  exec hs
  rw [addr_eq hs _ he]
  refine All_load (i := z) (by rw [hs.mem]; exact hz) (h _ ?_ _ (hs.setg rfl hs.c hs.z))
  have h0 := hl 8 0 (by decide) (by decide)
  rw [show (BitVec.ofInt 8 z).lane 8 0 = BitVec.ofInt 8 z by simp [BitVec.lane]] at h0
  rw [show BitVec.ofInt Width.W8.bits z = _ from h0, Nat.add_zero,
    BitVec.toNat_setWidth_of_le (by decide), BitVec.toNat_setWidth_of_le (by decide)]

/-- `cmp byte [m], r8`: the zero flag says whether byte `o` is the one in the register. -/
theorem E_cmp8 {e : AddrExpr} (hd : K.listing.lookup k = some
      ⟨.regular .W64 .W8 (.cmp (.mem e) (.regOrMem (.reg (.low a .W8)))), n, rel⟩)
    (o : Nat) (ho : o < C.xs.length)
    (he : v.addr e = some (C.p + .ofNat 64 o))
    (h : ∀ cf, C.E (k + n) ⟨v.g, v.q, cf, C.byte o == (v.g a).setWidth 8⟩) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  obtain ⟨z, hz, hl⟩ := load_slice C (o := o) (n := 1) (by omega)
  exec hs
  rw [addr_eq hs _ he]
  refine All_load (i := z) (by rw [hs.mem]; exact hz) (h _ _ (hs.setf rfl ?_))
  have h0 := hl 8 0 (by decide) (by decide)
  rw [show (BitVec.ofInt 8 z).lane 8 0 = BitVec.ofInt 8 z by simp [BitVec.lane]] at h0
  refine (zf_sub _ _).trans ?_
  rw [show BitVec.ofInt Width.W8.bits z = _ from h0, hs.g, Nat.add_zero, Bool.eq_iff_iff]
  simp only [decide_eq_true_eq, beq_iff_eq]
  exact BitVec.toNat_inj

theorem E_ret (hd : K.listing.lookup k = some ⟨.regular .W64 .W64 .ret, n, rel⟩)
    (h_rsp : v.g .rsp = C.s0.regs.rsp) (h_saved : ∀ r ∈ saved, v.g r = C.s0.regs.get64 r)
    (h_rax : (v.g .rax).toNat = C.res) : C.E k v := by
  refine E_of hd fun s hs _ _ => ?_
  simp only [Instr.interp, Operation.interp]
  refine All_load (i := C.ra.toNat) (by rw [hs.mem, hs.g, h_rsp]; exact C.h_ra) ?_
  refine .done _ ⟨?_, ?_, ?_, ?_, hs.df, hs.mem⟩
  · show Int64.ofBitVec (BitVec.ofInt 64 _) = _
    rw [BitVec.ofInt_natCast, BitVec.ofNat_toNat, BitVec.setWidth_eq]
  · show ((s.regs.set64 .rsp _).get64 .rax).toNat = _
    rw [get64_set64, ← h_rax, ← hs.g]; rfl
  · show (s.regs.set64 .rsp _).get64 .rsp = _
    rw [get64_set64, ← h_rsp, ← hs.g]; rfl
  · intro r hr
    show (s.regs.set64 .rsp _).get64 r = _
    rw [get64_set64, ← h_saved r hr, ← hs.g]
    unfold upd
    split
    · next h => subst h; simp [saved] at hr
    · rfl

end

end Asm
