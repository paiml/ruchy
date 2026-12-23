import Ruchy.Ir
/-!
A check that two programs are the same text, which the kernel can compute.
-/
namespace Ruchy

/-- Numbers, `Bool`s and strings: what a constant can be. -/
def Val.same : Val → Val → Bool
  | .nat a, .nat b => Nat.beq a b
  | .int a, .int b => decide (a = b)
  | .f64 a, .f64 b => Nat.beq a.toNat b.toNat
  | .f32 a, .f32 b => Nat.beq a.toNat b.toNat
  | .bool a, .bool b => a == b
  | .str a, .str b => decide (a = b)
  | _, _ => false

theorem Val.same_eq : ∀ {a b : Val}, a.same b = true → a = b := by
  intro a b h
  cases a <;> cases b <;> simp only [Val.same] at h <;> first
    | (cases h; done)
    | exact congrArg _ (Nat.eq_of_beq_eq_true h)
    | exact congrArg _ (of_decide_eq_true h)
    | exact congrArg _ (eq_of_beq h)
    | exact congrArg _ (UInt64.toNat_inj.mp (Nat.eq_of_beq_eq_true h))
    | exact congrArg _ (UInt32.toNat_inj.mp (Nat.eq_of_beq_eq_true h))

mutual

def Op.same : Op → Op → Bool
  | .const d v, .const d' v' => Nat.beq d d' && v.same v'
  | .move d a, .move d' a' => Nat.beq d d' && Nat.beq a a'
  | .bin d o a b, .bin d' o' a' b' => Nat.beq d d' && decide (o = o') && Nat.beq a a' && Nat.beq b b'
  | .un d o a, .un d' o' a' => Nat.beq d d' && decide (o = o') && Nat.beq a a'
  | .call d f as, .call d' f' as' => Nat.beq d d' && decide (f = f') && decide (as = as')
  | .prim d f as, .prim d' f' as' => Nat.beq d d' && decide (f = f') && decide (as = as')
  | .agg d as, .agg d' as' => Nat.beq d d' && decide (as = as')
  | .variant d t as, .variant d' t' as' => Nat.beq d d' && Nat.beq t t' && decide (as = as')
  | .get d a i, .get d' a' i' => Nat.beq d d' && Nat.beq a a' && Nat.beq i i'
  | .isVariant d a t, .isVariant d' a' t' => Nat.beq d d' && Nat.beq a a' && Nat.beq t t'
  | .payload d a t i, .payload d' a' t' i' => Nat.beq d d' && Nat.beq a a' && Nat.beq t t' && Nat.beq i i'
  | .len d a, .len d' a' => Nat.beq d d' && Nat.beq a a'
  | .index d a i, .index d' a' i' => Nat.beq d d' && Nat.beq a a' && Nat.beq i i'
  | .setIndex d a i v, .setIndex d' a' i' v' => Nat.beq d d' && Nat.beq a a' && Nat.beq i i' && Nat.beq v v'
  | .setField d a i v, .setField d' a' i' v' => Nat.beq d d' && Nat.beq a a' && Nat.beq i i' && Nat.beq v v'
  | .ite c t f, .ite c' t' f' => Nat.beq c c' && allSame t t' && allSame f f'
  | .block b, .block b' => allSame b b'
  | .loop b, .loop b' => allSame b b'
  | .for_ z i l h b, .for_ z' i' l' h' b' => (z == z') && Nat.beq i i' && Nat.beq l l' && Nat.beq h h' && allSame b b'
  | .brk n, .brk n' => Nat.beq n n'
  | .ret a, .ret a' => Nat.beq a a'
  | _, _ => false

def allSame : List Op → List Op → Bool
  | [], [] => true
  | a :: as, b :: bs => a.same b && allSame as bs
  | _, _ => false

end

theorem nat_same {a b : Nat} (h : Nat.beq a b = true) : a = b := Nat.eq_of_beq_eq_true h

mutual

theorem Op.same_eq : ∀ {a b : Op}, a.same b = true → a = b
  | .ite c t f, b, h => by
    cases b <;> simp only [Op.same, Bool.and_eq_true] at h <;> try (cases h; done)
    obtain ⟨⟨h1, h2⟩, h3⟩ := h
    rw [nat_same h1, allSame_eq h2, allSame_eq h3]
  | .block x, b, h => by
    cases b <;> simp only [Op.same] at h <;> try (cases h; done)
    rw [allSame_eq h]
  | .loop x, b, h => by
    cases b <;> simp only [Op.same] at h <;> try (cases h; done)
    rw [allSame_eq h]
  | .for_ z i l r x, b, h => by
    cases b <;> simp only [Op.same, Bool.and_eq_true] at h <;> try (cases h; done)
    obtain ⟨⟨⟨⟨h0, h1⟩, h2⟩, h3⟩, h4⟩ := h
    rw [eq_of_beq h0, nat_same h1, nat_same h2, nat_same h3, allSame_eq h4]
  | .const d v, b, h => by
    cases b <;> simp only [Op.same, Bool.and_eq_true] at h <;> try (cases h; done)
    rw [nat_same h.1, Val.same_eq h.2]
  | .move .., b, h | .bin .., b, h | .un .., b, h | .call .., b, h | .prim .., b, h | .agg .., b, h
  | .variant .., b, h | .get .., b, h | .isVariant .., b, h | .payload .., b, h | .len .., b, h
  | .index .., b, h | .setIndex .., b, h | .setField .., b, h | .brk _, b, h | .ret _, b, h => by
    cases b <;> simp only [Op.same, Bool.and_eq_true, decide_eq_true_eq, Nat.beq_eq] at h <;> first
      | (cases h; done)
      | simp only [h]

theorem allSame_eq : ∀ {a b : List Op}, allSame a b = true → a = b
  | [], [], _ => rfl
  | a :: as, b :: bs, h => by
    simp only [allSame, Bool.and_eq_true] at h
    rw [Op.same_eq h.1, allSame_eq h.2]
  | [], _ :: _, h => by cases h
  | _ :: _, [], h => by cases h

end

def sameConds : List Cond → List Cond → Bool
  | [], [] => true
  | a :: as, b :: bs => allSame a.ops b.ops && Nat.beq a.reg b.reg && sameConds as bs
  | _, _ => false

theorem sameConds_eq : ∀ {a b : List Cond}, sameConds a b = true → a = b
  | [], [], _ => rfl
  | ⟨x, r⟩ :: as, ⟨y, s⟩ :: bs, h => by
    simp only [sameConds, Bool.and_eq_true] at h
    rw [show x = y from allSame_eq h.1.1, show r = s from nat_same h.1.2, sameConds_eq h.2]
  | [], _ :: _, h => by cases h
  | _ :: _, [], h => by cases h

def Func.same (f g : Func) : Bool :=
  decide (f.name = g.name) && decide (f.params = g.params) && allSame f.body g.body
    && sameConds f.requires g.requires && Nat.beq f.result g.result && sameConds f.ensures g.ensures

theorem Func.same_eq {f g : Func} (h : f.same g = true) : f = g := by
  obtain ⟨n, p, b, r, s, e⟩ := f
  obtain ⟨n', p', b', r', s', e'⟩ := g
  simp only [Func.same, Bool.and_eq_true, decide_eq_true_eq] at h
  obtain ⟨⟨⟨⟨⟨h1, h2⟩, h3⟩, h4⟩, h5⟩, h6⟩ := h
  rw [h1, h2, allSame_eq h3, sameConds_eq h4, nat_same h5, sameConds_eq h6]

def Prog.same : Prog → Prog → Bool
  | [], [] => true
  | f :: fs, g :: gs => f.same g && Prog.same fs gs
  | _, _ => false

theorem Prog.same_eq : ∀ {p q : Prog}, p.same q = true → p = q
  | [], [], _ => rfl
  | f :: fs, g :: gs, h => by
    simp only [Prog.same, Bool.and_eq_true] at h
    rw [Func.same_eq h.1, Prog.same_eq (p := fs) (q := gs) h.2]
  | [], _ :: _, h => by cases h
  | _ :: _, [], h => by cases h

end Ruchy
