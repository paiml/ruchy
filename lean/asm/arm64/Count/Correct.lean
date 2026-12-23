import Count.Whole

/-!
The theorem about the machine code of `count.s`.
-/

namespace Count

open BitVec

/-- The last step: `ret`. -/
theorem ret_step {P : Program} {base : BitVec 64} {m : Memory} {s : ArmState} {v : V}
    (hP : Loaded P base words) (h : Sim P base m s v) (hpc : v.pc = 133) :
    stepi s = w .PC (r (.GPR 30#5) s) s := by
  have hf : fetch_inst (base + BitVec.ofNat 64 (4 * v.pc)) s = some 0xd65f03c0#32 := by
    obtain ⟨hi, he⟩ := List.getElem?_eq_some_iff.mp
      (show words[133]? = some 0xd65f03c0#32 by decide +kernel)
    unfold fetch_inst; rw [h.prog, hpc, hP 133 hi, he]
  have hd : decode_raw_inst 0xd65f03c0#32 = some (.BR (.Uncond_branch_reg
      { opc := 0b0010#4, op2 := 0b11111#5, op3 := 0b000000#6, Rn := 30#5, op4 := 0b00000#5 })) := by
    decide +kernel
  rw [stepi_eq_of_fetch_inst_of_decode_raw_inst s _ _ _ h.err h.pc hf hd]
  simp [exec_inst, BR.exec_uncond_branch_reg, write_pc, read_gpr]

/-- With another memory, all registers are the same. -/
theorem r_other (fld : StateField) (s : ArmState) (m' : Memory) :
    r fld { s with mem := m' } = r fld s := by
  unfold r
  cases fld <;> rfl

/-- **The machine code counts the bytes that equal the given one.**

Let `s` be a state of the model of the Arm processor in which

* the words of `count.s` lie in the program memory from the address `base` on,
  the program counter is `base`, and there is no error;
* `x1`, read as a number, is the length of the list `xs`;
* the bytes of memory at `x0`, `x0 + 1`, ... are the elements of `xs`;
* the low 8 bits of `x2` are `c`.

Then after some number `n` of steps

* there is no error, and the program counter is the return address that `x30` held;
* `x0` is the number of elements of `xs` that equal `c`;
* all of memory is unchanged, and so are `x18` to `x30`, the stack pointer (register
  31), and the low 64 bits of `v8` to `v15`;
* nothing outside the slice was read: take any other memory `m'` that has the same
  bytes in the slice, and after each of the `n` steps the program counter and all
  registers are the same. (A load writes every byte that it reads to a register, so
  a load from outside the slice would make a difference for some `m'`.) -/
theorem count_correct (s : ArmState) (base : BitVec 64) (xs : List (BitVec 8)) (c : BitVec 8)
    (h_program : ∀ i (h : i < words.length),
      fetch_inst (base + BitVec.ofNat 64 (4 * i)) s = some words[i])
    (h_pc : r .PC s = base)
    (h_err : r .ERR s = .None)
    (h_len : BitVec.toNat (r (.GPR 1#5) s) = xs.length)
    (h_mem : ∀ i (h : i < xs.length), read_mem (r (.GPR 0#5) s + BitVec.ofNat 64 i) s = xs[i])
    (h_byte : BitVec.setWidth 8 (r (.GPR 2#5) s) = c) :
    ∃ n,
      r .ERR (run n s) = .None ∧
      r .PC (run n s) = r (.GPR 30#5) s ∧
      BitVec.toNat (r (.GPR 0#5) (run n s)) = xs.count c ∧
      (run n s).mem = s.mem ∧
      (∀ i : BitVec 5, 18#5 ≤ i → r (.GPR i) (run n s) = r (.GPR i) s) ∧
      (∀ i : BitVec 5, 8#5 ≤ i → i ≤ 15#5 →
        BitVec.setWidth 64 (r (.SFP i) (run n s)) = BitVec.setWidth 64 (r (.SFP i) s)) ∧
      ∀ m' : Memory,
        (∀ i (h : i < xs.length), m' (r (.GPR 0#5) s + BitVec.ofNat 64 i) = xs[i]) →
        ∀ k, k ≤ n →
          r .PC (run k { s with mem := m' }) = r .PC (run k s) ∧
          ∀ i : BitVec 5,
            r (.GPR i) (run k { s with mem := m' }) = r (.GPR i) (run k s) ∧
            r (.SFP i) (run k { s with mem := m' }) = r (.SFP i) (run k s) := by
  let v : V :=
    { g := fun i => r (.GPR i) s, q := fun i => r (.SFP i) s,
      c := r (.FLAG .C) s, z := r (.FLAG .Z) s, pc := 0 }
  have hs : Sim s.program base s.mem s v :=
    { prog := rfl, mem := rfl, err := h_err, pc := by rw [h_pc]; exact (BitVec.add_zero _).symm,
      g := fun _ => rfl, q := fun _ => rfl, c := rfl, z := rfl }
  have hP : Loaded s.program base words := fun i h => by
    have := h_program i h
    unfold fetch_inst at this
    exact this
  have hlt : xs.length < 2 ^ 64 := by rw [← h_len]; exact BitVec.isLt _
  obtain ⟨v', ⟨n, hn, hin⟩, hpc, h0⟩ := whole (m := s.mem) (v := v) (len := xs.length) rfl
    (by rw [← h_len]; exact (BitVec.ofNat_toNat _ _).symm ▸ (BitVec.setWidth_eq _).symm) hlt
  have hs' : Sim s.program base s.mem (run n s) v' := sim_runs hP hs hn
  have hlast : run (n + 1) s = w .PC (r (.GPR 30#5) (run n s)) (run n s) := by
    rw [run_plus, run_opener_general, run_opener_zero, ret_step hP hs' hpc]
  have keep : ∀ i : BitVec 5, 12#5 ≤ i → r (.GPR i) (run n s) = r (.GPR i) s := fun i hi => by
    rw [hs'.g i, runs_g (keepG i hi) hn]
  have hcnt : cnt c (byte s.mem (r (.GPR 0#5) s)) xs.length = xs.count c := cnt_list c xs _ h_mem
  refine ⟨n + 1, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · rw [hlast, r_of_w_different (by simp)]; exact hs'.err
  · rw [hlast, r_of_w_same]; exact keep 30#5 (by decide)
  · rw [hlast, r_of_w_different (by simp), hs'.g]
    show BitVec.toNat (v'.g 0) = _
    rw [h0]
    show BitVec.toNat (BitVec.ofNat 64 (cnt (BitVec.setWidth 8 (r (.GPR 2#5) s))
      (byte s.mem (r (.GPR 0#5) s)) xs.length)) = _
    rw [h_byte, hcnt, toNat_ofNat]
    exact Nat.mod_eq_of_lt (Nat.lt_of_le_of_lt List.count_le_length hlt)
  · rw [hlast, w_mem]; exact hs'.mem
  · intro i hi
    rw [hlast, r_of_w_different (by simp)]
    exact keep i (BitVec.le_trans (by decide) hi)
  · intro i h8 h15
    rw [hlast, r_of_w_different (by simp), hs'.q, runs_q (keepQ i h8 h15) hn]
  · intro m' hm k hk
    have hs2 : Sim s.program base m' { s with mem := m' } v :=
      { prog := rfl, mem := rfl, err := (r_other _ s m').trans h_err,
        pc := (r_other _ s m').trans hs.pc, g := fun _ => r_other _ s m',
        q := fun _ => r_other _ s m', c := r_other _ s m', z := r_other _ s m' }
    have other : ∀ j, j ≤ n → runs m' j v = runs s.mem j v := fun j hj =>
      runs_other (fun x hx => (hin x hx).rdm_other fun i hi =>
        (hm i hi).trans (h_mem i hi).symm) hj
    by_cases h : k ≤ n
    · obtain ⟨u, hu⟩ := runs_prefix hn h
      have h1 := sim_runs hP hs hu
      have h2 := sim_runs hP hs2 ((other k h).trans hu)
      exact ⟨h2.pc.trans h1.pc.symm, fun i =>
        ⟨(h2.g i).trans (h1.g i).symm, (h2.q i).trans (h1.q i).symm⟩⟩
    · obtain rfl : k = n + 1 := by omega
      have h2 := sim_runs hP hs2 ((other n (Nat.le_refl n)).trans hn)
      have hlast2 : run (n + 1) { s with mem := m' } =
          w .PC (r (.GPR 30#5) (run n { s with mem := m' })) (run n { s with mem := m' }) := by
        rw [run_plus, run_opener_general, run_opener_zero, ret_step hP h2 hpc]
      rw [hlast, hlast2]
      refine ⟨?_, fun i => ⟨?_, ?_⟩⟩
      · rw [r_of_w_same, r_of_w_same]; exact (h2.g _).trans (hs'.g _).symm
      · rw [r_of_w_different (by simp), r_of_w_different (by simp)]
        exact (h2.g i).trans (hs'.g i).symm
      · rw [r_of_w_different (by simp), r_of_w_different (by simp)]
        exact (h2.q i).trans (hs'.q i).symm

/-! ### The theorem is not empty -/

/-- The words at the addresses from `0x1000` on. -/
def programAt1000 : Program :=
  (List.range words.length).map (fun i => (0x1000#64 + BitVec.ofNat 64 (4 * i), words[i]!))

theorem programAt1000_find : ∀ i, i < words.length →
    programAt1000.find? (0x1000#64 + BitVec.ofNat 64 (4 * i)) = words[i]? := by decide +kernel

/-- For every list that fits into the memory and every byte there is a state that
meets the hypotheses of `count_correct`. -/
theorem hypotheses_can_be_met (xs : List (BitVec 8)) (c : BitVec 8) (h : xs.length < 2 ^ 64) :
    ∃ (s : ArmState) (base : BitVec 64),
      (∀ i (h : i < words.length),
        fetch_inst (base + BitVec.ofNat 64 (4 * i)) s = some words[i]) ∧
      r .PC s = base ∧
      r .ERR s = .None ∧
      BitVec.toNat (r (.GPR 1#5) s) = xs.length ∧
      (∀ i (h : i < xs.length), read_mem (r (.GPR 0#5) s + BitVec.ofNat 64 i) s = xs[i]) ∧
      BitVec.setWidth 8 (r (.GPR 2#5) s) = c := by
  let s0 : ArmState := { ArmState.default with
    program := programAt1000, mem := fun a => xs[a.toNat]?.getD 0#8 }
  let s := w .ERR .None (w .PC 0x1000#64 (w (.GPR 0#5) 0#64 (w (.GPR 1#5)
    (BitVec.ofNat 64 xs.length) (w (.GPR 2#5) (BitVec.setWidth 64 c) s0))))
  have hp : s.program = programAt1000 := by simp only [s, w_program, s0]
  refine ⟨s, 0x1000#64, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro i hi
    unfold fetch_inst
    rw [hp, programAt1000_find i hi, List.getElem?_eq_getElem hi]
  · simp only [s]
    rw [r_of_w_different (by simp), r_of_w_same]
  · simp only [s]
    rw [r_of_w_same]
  · simp only [s]
    rw [r_of_w_different (by simp), r_of_w_different (by simp), r_of_w_different (by simp),
      r_of_w_same]
    exact Nat.mod_eq_of_lt h
  · intro i hi
    have h0 : r (.GPR 0#5) s = 0#64 := by
      simp only [s]
      rw [r_of_w_different (by simp), r_of_w_different (by simp), r_of_w_same]
    have hm : s.mem = s0.mem := by simp only [s, w_mem]
    rw [h0]
    show s.mem (0#64 + BitVec.ofNat 64 i) = _
    rw [hm, BitVec.zero_add]
    show xs[(BitVec.ofNat 64 i).toNat]?.getD 0#8 = _
    rw [toNat_ofNat, Nat.mod_eq_of_lt (Nat.lt_trans hi h), List.getElem?_eq_getElem hi]
    rfl
  · simp only [s]
    rw [r_of_w_different (by simp), r_of_w_different (by simp), r_of_w_different (by simp),
      r_of_w_different (by simp), r_of_w_same]
    apply BitVec.eq_of_toNat_eq
    have := c.isLt
    simp only [toNat_setWidth]
    omega

end Count

#print axioms Count.count_correct
#print axioms Count.hypotheses_can_be_met
