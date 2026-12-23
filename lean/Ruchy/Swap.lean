import Ruchy.Flow
/-!
Two lists of operations of which neither writes what the other names may
change places, and two loops over the same numbers may be one.
-/
namespace Ruchy

mutual

/-- The registers an operation names. -/
def Op.names (r : Reg) : Op → Bool
  | .const d _ => r == d
  | .move d a | .un d _ a | .get d a _ | .isVariant d a _ | .payload d a _ _ | .len d a => r == d || r == a
  | .bin d _ a b | .index d a b | .setField d a _ b => r == d || r == a || r == b
  | .setIndex d a i v => r == d || r == a || r == i || r == v
  | .call d _ args | .prim d _ args | .agg d args | .variant d _ args => r == d || args.any (r == ·)
  | .ite c t f => r == c || nameAll r t || nameAll r f
  | .block b | .loop b => nameAll r b
  | .for_ _ i lo hi b => r == i || r == lo || r == hi || nameAll r b
  | .brk _ => false
  | .ret a => r == a

def nameAll (r : Reg) : List Op → Bool
  | [] => false
  | op :: ops => op.names r || nameAll r ops

end

mutual

/-- What an operation does not name it does not need. -/
theorem Op.flow_names : ∀ (op : Op) (S : Regs), (∀ r, op.names r = true → S r = true) →
    ∃ S', op.flow S = some S'
  | .const d _, S, _ => ⟨_, rfl⟩
  | .move d a, S, h | .un d _ a, S, h | .get d a _, S, h | .isVariant d a _, S, h
  | .payload d a _ _, S, h | .len d a, S, h => by
    have : S a = true := h a (by simp [Op.names])
    exact ⟨_, by simp only [Op.flow]; rw [ite_eq_left this]⟩
  | .bin d _ a b, S, h | .index d a b, S, h | .setField d a _ b, S, h => by
    have h1 : S a = true := h a (by simp [Op.names])
    have h2 : S b = true := h b (by simp [Op.names])
    exact ⟨_, by simp only [Op.flow]; rw [ite_eq_left (by simp [h1, h2])]⟩
  | .setIndex d a i v, S, h => by
    have h1 : S a = true := h a (by simp [Op.names])
    have h2 : S i = true := h i (by simp [Op.names])
    have h3 : S v = true := h v (by simp [Op.names])
    exact ⟨_, by simp only [Op.flow]; rw [ite_eq_left (by simp [h1, h2, h3])]⟩
  | .call d _ args, S, h | .prim d _ args, S, h | .agg d args, S, h | .variant d _ args, S, h => by
    have : args.all S = true := by
      rw [List.all_eq_true]; intro r hr
      exact h r (by simp only [Op.names, Bool.or_eq_true, List.any_eq_true]; exact Or.inr ⟨r, hr, by simp⟩)
    exact ⟨_, by simp only [Op.flow]; rw [ite_eq_left this]⟩
  | .ite c t f, S, h => by
    have h1 : S c = true := h c (by simp [Op.names])
    obtain ⟨a, ha⟩ := flowAll_names t S fun r hr => h r (by simp [Op.names, hr])
    obtain ⟨b, hb⟩ := flowAll_names f S fun r hr => h r (by simp [Op.names, hr])
    exact ⟨_, by simp only [Op.flow]; rw [ite_eq_left h1, ha, hb]⟩
  | .block b, S, h | .loop b, S, h => by
    obtain ⟨a, ha⟩ := flowAll_names b S fun r hr => h r (by simp [Op.names, hr])
    exact ⟨_, by simp only [Op.flow]; rw [ha]; rfl⟩
  | .for_ _ i lo hi b, S, h => by
    have h1 : S lo = true := h lo (by simp [Op.names])
    have h2 : S hi = true := h hi (by simp [Op.names])
    obtain ⟨a, ha⟩ := flowAll_names b (S.add i) fun r hr => S.sub_add i r (h r (by simp [Op.names, hr]))
    exact ⟨_, by simp only [Op.flow]; rw [ite_eq_left (by simp [h1, h2]), ha]; rfl⟩
  | .brk _, S, _ => ⟨_, rfl⟩
  | .ret a, S, h => by
    have : S a = true := h a (by simp [Op.names])
    exact ⟨_, by simp only [Op.flow]; rw [ite_eq_left this]⟩

theorem flowAll_names : ∀ (ops : List Op) (S : Regs), (∀ r, nameAll r ops = true → S r = true) →
    ∃ S', flowAll S ops = some S'
  | [], S, _ => ⟨S, rfl⟩
  | op :: ops, S, h => by
    obtain ⟨S1, h1⟩ := op.flow_names S fun r hr => h r (by simp [nameAll, hr])
    obtain ⟨S2, h2⟩ := flowAll_names ops S1 fun r hr => op.flow_grows S S1 h1 r (h r (by simp [nameAll, hr]))
    exact ⟨S2, by simp only [flowAll]; rw [h1]; exact h2⟩

end

/-- Two envs that agree on a set that holds all that is named still do afterwards. -/
theorem sameOps {c c' : Ctx} (hc : c.Eqv c') (ops : List Op) (S : Regs)
    (hS : ∀ r, nameAll r ops = true → S r = true) {e e' : Env} (h : ∀ r, S r = true → e r = e' r) :
    Rel (fun a a' => ∀ r, S r = true → a r = a' r) (fun a a' => ∀ r, S r = true → a r = a' r)
      (evalOps c ops e) (evalOps c' ops e') := by
  obtain ⟨S', hS'⟩ := flowAll_names ops S hS
  have := flowOps hc (f := id) (fun _ _ h => h) ops S S' hS' e e' h
  rw [mapAll_id] at this
  exact this.mono (fun _ _ k r hr => k r (flowAll_grows ops S S' hS' r hr)) fun _ _ k => k

end Ruchy
