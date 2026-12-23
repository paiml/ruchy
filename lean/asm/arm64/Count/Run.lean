import Count.Code
import Count.SimVector

/-!
Whole runs: the model follows the small machine for any number of steps.
-/

namespace Count

open BitVec

/-- The words lie in the program memory of the model from `base` on. -/
def Loaded (P : Program) (base : BitVec 64) (ws : List (BitVec 32)) : Prop :=
  ∀ i (h : i < ws.length), P.find? (base + BitVec.ofNat 64 (4 * i)) = some ws[i]

theorem decoded_at {i : Nat} {x : I} (h : code[i]? = some x) :
    ∃ w, ∃ hi : i < words.length, words[i] = w ∧ decode_raw_inst w = some (arm i x) := by
  have hi : i < code.length := (List.getElem?_eq_some_iff.mp h).1
  have h1 := congrArg (fun l => l[i]?) decoded
  simp only [List.getElem?_map] at h1
  rw [List.getElem?_append_left (by simpa using hi), List.getElem?_mapIdx, h] at h1
  cases hw : words[i]? with
  | none => rw [hw] at h1; simp at h1
  | some w =>
    rw [hw] at h1
    obtain ⟨h2, h3⟩ := List.getElem?_eq_some_iff.mp hw
    exact ⟨w, h2, h3, by simpa using h1⟩

theorem ok_at {i : Nat} {x : I} (h : code[i]? = some x) : ok i x = true := by
  refine code_ok _ (List.mem_of_getElem? (i := i) ?_)
  rw [List.getElem?_mapIdx, h]
  rfl

variable {P : Program} {base : BitVec 64} {m : Memory} {s : ArmState} {v : V}

theorem sim_step (hP : Loaded P base words) (h : Sim P base m s v) {x : I}
    (hx : code[v.pc]? = some x) : Sim P base m (stepi s) (exec m x v) := by
  obtain ⟨w, hi, h1, h2⟩ := decoded_at hx
  have hf : fetch_inst (base + BitVec.ofNat 64 (4 * v.pc)) s = some w := by
    unfold fetch_inst; rw [h.prog, hP _ hi, h1]
  rw [stepi_eq_of_fetch_inst_of_decode_raw_inst s _ _ _ h.err h.pc hf h2]
  have hk := ok_at hx
  cases x <;> simp only [ok, Bool.decide_and, Bool.and_eq_true, decide_eq_true_eq] at hk
  case addi => exact sim_addi h hk.1
  case subi => exact sim_subi h hk.1
  case movz => exact sim_movz h hk
  case andi => exact sim_andi h hk.2.1 hk.2.2
  case add => exact sim_add h hk.1 hk.2.1 hk.2.2
  case sub => exact sim_sub h hk.1 hk.2.1 hk.2.2
  case cmp => exact sim_cmp h hk.1 hk.2
  case cmpw => exact sim_cmpw h hk.1 hk.2
  case cselLo => exact sim_cselLo h hk.1 hk.2.1 hk.2.2
  case csincNe => exact sim_csincNe h hk.1 hk.2.1 hk.2.2
  case cbz => exact sim_cbz h hk.1 rfl hk.2
  case cbnz => exact sim_cbnz h hk.1 rfl hk.2
  case dup => exact sim_dup h
  case movi0 => exact sim_movi0 h
  case ldp => exact sim_ldp h hk.1 hk.2
  case ldrQ => exact sim_ldrQ h hk
  case ldrD => exact sim_ldrD h hk
  case ldrB => exact sim_ldrB h hk.1 hk.2.1 hk.2.2
  case cmeq => exact sim_cmeq h
  case cmeq8 => exact sim_cmeq8 h
  case vsub => exact sim_vsub h
  case vadd => exact sim_vadd h
  case vadd2 => exact sim_vadd2 h
  case uaddlv => exact sim_uaddlv h
  case fmov => exact sim_fmov h

/-- `n` steps of the small machine, if they stay inside `code`. -/
def runs (m : Memory) : Nat → V → Option V
  | 0, v => some v
  | n + 1, v =>
    match code[v.pc]? with
    | some x => runs m n (exec m x v)
    | none => none

theorem sim_runs (hP : Loaded P base words) {n : Nat} {v' : V} (h : Sim P base m s v)
    (hr : runs m n v = some v') : Sim P base m (run n s) v' := by
  induction n generalizing s v with
  | zero => simp only [runs, Option.some.injEq] at hr; subst hr; exact h
  | succ n ih =>
    rw [run_opener_general]
    unfold runs at hr
    split at hr
    · rename_i x hx
      exact ih (sim_step hP h hx) hr
    · simp at hr

theorem runs_add {a b : Nat} {v v' v'' : V} (h1 : runs m a v = some v')
    (h2 : runs m b v' = some v'') : runs m (a + b) v = some v'' := by
  induction a generalizing v with
  | zero => simp only [runs, Option.some.injEq] at h1; subst h1; rw [Nat.zero_add]; exact h2
  | succ a ih =>
    rw [Nat.succ_add]
    unfold runs at h1 ⊢
    split at h1
    · rename_i x hx
      exact ih h1
    · simp at h1

theorem runs_prefix {n k : Nat} {v v' : V} (h : runs m n v = some v') (hk : k ≤ n) :
    ∃ w, runs m k v = some w := by
  induction k generalizing n v with
  | zero => exact ⟨v, rfl⟩
  | succ k ih =>
    obtain ⟨n, rfl⟩ : ∃ j, n = j + 1 := ⟨n - 1, by omega⟩
    unfold runs at h ⊢
    split at h
    · exact ih h (by omega)
    · simp at h

/-! ### What the program loads -/

/-- All loads of `n` steps. -/
def loads (m : Memory) : Nat → V → List (BitVec 64 × Nat)
  | 0, _ => []
  | n + 1, v =>
    match code[v.pc]? with
    | some x => load x v ++ loads m n (exec m x v)
    | none => []

theorem loads_succ {n : Nat} {v : V} {x : I} (h : code[v.pc]? = some x) :
    loads m (n + 1) v = load x v ++ loads m n (exec m x v) := by
  simp only [loads, h]

theorem loads_add {i j : Nat} {v v' : V} (h : runs m i v = some v') :
    loads m (i + j) v = loads m i v ++ loads m j v' := by
  induction i generalizing v with
  | zero => simp only [runs, Option.some.injEq] at h; subst h; rw [Nat.zero_add]; rfl
  | succ i ih =>
    unfold runs at h
    split at h
    · rename_i x hx
      rw [Nat.succ_add, loads_succ hx, loads_succ hx, ih h, List.append_assoc]
    · simp at h

/-- A step is the same with another memory `m'` that agrees on what the step loads. -/
theorem exec_other {m' : Memory} {x : I} (h : ∀ l ∈ load x v, rdm m' l.2 l.1 = rdm m l.2 l.1) :
    exec m' x v = exec m x v := by
  cases x
  case ldp => simp only [exec, h _ (List.mem_singleton.mpr rfl)]
  case ldrQ => simp only [exec, h _ (List.mem_singleton.mpr rfl)]
  case ldrD => simp only [exec, h _ (List.mem_singleton.mpr rfl)]
  case ldrB => simp only [exec, h _ (List.mem_singleton.mpr rfl)]
  all_goals rfl

/-- So are whole runs. -/
theorem runs_other {m' : Memory} {n k : Nat} {v : V}
    (h : ∀ l ∈ loads m n v, rdm m' l.2 l.1 = rdm m l.2 l.1) (hk : k ≤ n) :
    runs m' k v = runs m k v := by
  induction k generalizing n v with
  | zero => rfl
  | succ k ih =>
    obtain ⟨n, rfl⟩ : ∃ j, n = j + 1 := ⟨n - 1, by omega⟩
    unfold runs
    split
    · rename_i x hx
      rw [loads_succ hx] at h
      simp only [List.mem_append] at h
      rw [exec_other (fun l hl => h l (.inl hl))]
      exact ih (fun l hl => h l (.inr hl)) (by omega)
    · rfl

/-- The load `x` stays inside the slice of `len` bytes at `a`. -/
def Inside (a : BitVec 64) (len : Nat) (x : BitVec 64 × Nat) : Prop :=
  ∃ i, x.1 = a + BitVec.ofNat 64 i ∧ i + x.2 ≤ len

theorem Inside.rdm_other {m' : Memory} {a : BitVec 64} {len : Nat} {x : BitVec 64 × Nat}
    (h : Inside a len x)
    (hm : ∀ i, i < len → m' (a + BitVec.ofNat 64 i) = m (a + BitVec.ofNat 64 i)) :
    rdm m' x.2 x.1 = rdm m x.2 x.1 := by
  obtain ⟨i, h1, h2⟩ := h
  refine rdm_congr fun j hj => ?_
  rw [h1, BitVec.add_assoc, ← BitVec.ofNat_add]
  exact hm _ (by omega)

variable {a : BitVec 64} {len : Nat}

/-- The small machine gets from `v` to `v'`, and what it loads on the way is inside
the slice of `len` bytes at `a`. -/
def Reach (m : Memory) (a : BitVec 64) (len : Nat) (v v' : V) : Prop :=
  ∃ n, runs m n v = some v' ∧ ∀ x ∈ loads m n v, Inside a len x

theorem Reach.of_loads {n : Nat} {v v' : V} {l : List (BitVec 64 × Nat)}
    (h : runs m n v = some v') (hl : loads m n v = l) (hi : ∀ x ∈ l, Inside a len x) :
    Reach m a len v v' := ⟨n, h, hl ▸ hi⟩

theorem Reach.of_none {n : Nat} {v v' : V} (h : runs m n v = some v') (hl : loads m n v = []) :
    Reach m a len v v' := .of_loads h hl (by simp)

/-- One load of `k` bytes, `p` bytes after the start of the slice. -/
theorem Reach.of_one {n p k : Nat} {b : BitVec 64} {v v' : V} (h : runs m n v = some v')
    (hl : loads m n v = [(b, k)]) (hb : b = a + BitVec.ofNat 64 p) (hk : p + k ≤ len) :
    Reach m a len v v' :=
  .of_loads h hl fun x hx => by rw [List.mem_singleton.mp hx]; exact ⟨p, hb, hk⟩

/-- `j` pair loads, one after the other, the first one `p` bytes after the start of
the slice. -/
theorem Reach.of_pairs {n p j : Nat} {b : BitVec 64} {v v' : V} (h : runs m n v = some v')
    (hl : loads m n v = (List.range j).map (fun k => (b + BitVec.ofNat 64 (32 * k), 32)))
    (hb : b = a + BitVec.ofNat 64 p) (hk : p + 32 * j ≤ len) : Reach m a len v v' :=
  .of_loads h hl fun x hx => by
    obtain ⟨k, hk, rfl⟩ := List.mem_map.mp hx
    have := List.mem_range.mp hk
    exact ⟨p + 32 * k, by rw [hb, BitVec.add_assoc, BitVec.ofNat_add], by simp only; omega⟩

theorem Reach.trans {v v' v'' : V} (h1 : Reach m a len v v') (h2 : Reach m a len v' v'') :
    Reach m a len v v'' := by
  obtain ⟨i, h1, l1⟩ := h1
  obtain ⟨j, h2, l2⟩ := h2
  refine ⟨i + j, runs_add h1 h2, fun x hx => ?_⟩
  rw [loads_add h1] at hx
  rcases List.mem_append.mp hx with hx | hx
  · exact l1 x hx
  · exact l2 x hx

/-! ### Registers that the program never writes -/

/-- The general registers that a form writes. -/
def wrG : I → List Reg
  | .addi d .. | .subi d .. | .movz d _ | .andi d .. | .add d .. | .sub d .. | .cselLo d ..
  | .csincNe d .. | .fmov d _ => [d]
  | .ldrQ _ n _ | .ldrD _ n _ => [n]
  | .ldrB t n _ => [t, n]
  | _ => []

/-- The vector registers that a form writes. -/
def wrQ : I → List Reg
  | .dup d _ | .movi0 d | .cmeq d .. | .cmeq8 d .. | .vsub d .. | .vadd d .. | .vadd2 d ..
  | .uaddlv d _ | .ldrQ d .. | .ldrD d .. => [d]
  | .ldp t t2 .. => [t, t2]
  | _ => []

theorem exec_g {x : I} {i : Reg} (h : i ∉ wrG x) : (exec m x v).g i = v.g i := by
  cases x <;> simp_all [wrG, exec, upd]

theorem exec_q {x : I} {i : Reg} (h : i ∉ wrQ x) : (exec m x v).q i = v.q i := by
  cases x <;> simp_all [wrQ, exec, upd]

theorem runs_g {i : Reg} (h : ∀ x ∈ code, i ∉ wrG x) {n : Nat} {v v' : V}
    (hr : runs m n v = some v') : v'.g i = v.g i := by
  induction n generalizing v with
  | zero => simp only [runs, Option.some.injEq] at hr; subst hr; rfl
  | succ n ih =>
    unfold runs at hr
    split at hr
    · rename_i x hx
      rw [ih hr, exec_g (h x (List.mem_of_getElem? hx))]
    · simp at hr

theorem runs_q {i : Reg} (h : ∀ x ∈ code, i ∉ wrQ x) {n : Nat} {v v' : V}
    (hr : runs m n v = some v') : v'.q i = v.q i := by
  induction n generalizing v with
  | zero => simp only [runs, Option.some.injEq] at hr; subst hr; rfl
  | succ n ih =>
    unfold runs at hr
    split at hr
    · rename_i x hx
      rw [ih hr, exec_q (h x (List.mem_of_getElem? hx))]
    · simp at hr

/-- x12 to x30 and sp are never written (nor x3 to x7). -/
theorem keepG : ∀ i : Reg, 12#5 ≤ i → ∀ x ∈ code, i ∉ wrG x := by decide +kernel

/-- v8 to v15 are never written (nor v29 to v31). -/
theorem keepQ : ∀ i : Reg, 8#5 ≤ i → i ≤ 15#5 → ∀ x ∈ code, i ∉ wrQ x := by decide +kernel

end Count
