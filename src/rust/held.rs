//! The structs and enums of a program, and `Held`: the pointer by which a type
//! holds values of itself. Rust frees what a pointer holds by a call for each
//! level, which overflows the stack for a value of a million levels.

use super::{bare, listed, plain, read, reg_ty, Emit, R};
use crate::ir::{Func, Module, Reg};
use crate::types::{Size, Ty, TypeDef, TypeDefBody};
use std::fmt::Write as _;

pub(super) const MAX_MONO_TYPES: usize = 1024;
const MAX_TYPE_NODES: usize = 4096;
const MAX_REGULAR_STATES: usize = 2048;

fn charge_all(ts: &[Ty], budget: &mut usize) -> bool {
    for t in ts {
        if !charge_nodes(t, budget) {
            return false;
        }
    }
    true
}

fn charge_nodes(t: &Ty, budget: &mut usize) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    match t {
        Ty::Vec(e, _) | Ty::Secret(e) => charge_nodes(e, budget),
        Ty::Tuple(xs) | Ty::Named(_, xs) => charge_all(xs, budget),
        Ty::Fn(ps, r) => charge_all(ps, budget) && charge_nodes(r, budget),
        _ => true,
    }
}

fn any_contains_param(ts: &[Ty], name: &str) -> bool {
    for t in ts {
        if contains_param(t, name) {
            return true;
        }
    }
    false
}

fn contains_param(t: &Ty, name: &str) -> bool {
    match t {
        Ty::Param(p) => p == name,
        Ty::Vec(e, _) | Ty::Secret(e) => contains_param(e, name),
        Ty::Tuple(xs) | Ty::Named(_, xs) => any_contains_param(xs, name),
        Ty::Fn(ps, r) => any_contains_param(ps, name) || contains_param(r, name),
        _ => false,
    }
}

fn args_grow(args: &[Ty], params: &[String]) -> bool {
    for (i, arg) in args.iter().enumerate() {
        if let Some(p) = params.get(i) {
            if !matches!(bare(arg), Ty::Param(_)) && contains_param(arg, p) {
                return true;
            }
        }
    }
    false
}

fn subst_param(
    t: &Ty,
    name: &str,
    params: &[String],
    args: &[Ty],
    budget: &mut usize,
) -> Option<Ty> {
    for (i, p) in params.iter().enumerate() {
        if p == name && i < args.len() {
            if charge_nodes(&args[i], budget) {
                return Some(args[i].clone());
            }
            return None;
        }
    }
    Some(t.clone())
}

fn subst_ty(t: &Ty, params: &[String], args: &[Ty], budget: &mut usize) -> Option<Ty> {
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    Some(match t {
        Ty::Param(name) => subst_param(t, name, params, args, budget)?,
        Ty::Vec(e, _) => Ty::Vec(Box::new(subst_ty(e, params, args, budget)?), Size::Unknown),
        Ty::Secret(e) => Ty::secret(subst_ty(e, params, args, budget)?),
        Ty::Tuple(ts) => Ty::Tuple(subst_tys(ts, params, args, budget)?),
        Ty::Named(n, ts) => Ty::Named(n.clone(), subst_tys(ts, params, args, budget)?),
        Ty::Fn(ps, r) => Ty::Fn(
            subst_tys(ps, params, args, budget)?,
            Box::new(subst_ty(r, params, args, budget)?),
        ),
        _ => t.clone(),
    })
}

fn subst_tys(ts: &[Ty], params: &[String], args: &[Ty], budget: &mut usize) -> Option<Vec<Ty>> {
    let mut out = Vec::with_capacity(ts.len());
    for t in ts {
        out.push(subst_ty(t, params, args, budget)?);
    }
    Some(out)
}

fn push_named_all<'a>(
    module: &'a Module,
    root: &str,
    root_params: &[String],
    ts: &[Ty],
    seen: &mut Vec<(&'a str, Vec<Ty>)>,
) -> R<()> {
    for t in ts {
        push_named(module, root, root_params, t, seen)?;
    }
    Ok(())
}

fn record_named<'a>(
    module: &'a Module,
    root: &str,
    root_params: &[String],
    name: &str,
    args: &[Ty],
    seen: &mut Vec<(&'a str, Vec<Ty>)>,
) -> R<()> {
    push_named_all(module, root, root_params, args, seen)?;
    let Some((key, _)) = module.types.get_key_value(name) else {
        return Ok(());
    };
    let k = key.as_str();
    if k == root && args_grow(args, root_params) {
        return Err(format!(
            "non-regular recursive type `{root}` grows its type arguments and cannot be monomorphized"
        ));
    }
    for (sn, sa) in seen.iter() {
        if *sn == k && sa == args {
            return Ok(());
        }
    }
    if seen.len() >= MAX_REGULAR_STATES {
        return Err(format!(
            "non-regular recursive type `{root}` exceeds monomorphization state limit ({MAX_REGULAR_STATES})"
        ));
    }
    seen.push((k, args.to_vec()));
    Ok(())
}

fn push_named<'a>(
    module: &'a Module,
    root: &str,
    root_params: &[String],
    t: &Ty,
    seen: &mut Vec<(&'a str, Vec<Ty>)>,
) -> R<()> {
    match t {
        Ty::Vec(e, _) | Ty::Secret(e) => push_named(module, root, root_params, e, seen),
        Ty::Tuple(xs) => push_named_all(module, root, root_params, xs, seen),
        Ty::Fn(ps, r) => {
            push_named_all(module, root, root_params, ps, seen)?;
            push_named(module, root, root_params, r, seen)
        }
        Ty::Named(name, args) => record_named(module, root, root_params, name, args, seen),
        _ => Ok(()),
    }
}

fn expand_field<'a>(
    module: &'a Module,
    root: &str,
    root_params: &[String],
    cur_def: &TypeDef,
    cur_args: &[Ty],
    ft: &Ty,
    seen: &mut Vec<(&'a str, Vec<Ty>)>,
) -> R<()> {
    let mut budget = MAX_TYPE_NODES;
    let Some(inst) = subst_ty(ft, &cur_def.params, cur_args, &mut budget) else {
        return Err(format!(
            "non-regular recursive type `{root}` grows its type arguments and cannot be monomorphized"
        ));
    };
    push_named(module, root, root_params, &inst, seen)
}

fn check_root(module: &Module, root: &str, def: &TypeDef) -> R<()> {
    let mut init = Vec::with_capacity(def.params.len());
    for p in &def.params {
        init.push(Ty::Param(p.clone()));
    }
    let mut seen: Vec<(&str, Vec<Ty>)> = vec![(root, init)];
    let mut idx = 0;
    while idx < seen.len() {
        let cur_name = seen[idx].0;
        let cur_args = seen[idx].1.clone();
        idx += 1;
        let Some(cur_def) = module.types.get(cur_name) else {
            continue;
        };
        match &cur_def.body {
            TypeDefBody::Record(fs) => {
                for (_, ft) in fs {
                    expand_field(module, root, &def.params, cur_def, &cur_args, ft, &mut seen)?;
                }
            }
            TypeDefBody::Variants(vs) => {
                for (_, vts) in vs {
                    for ft in vts {
                        expand_field(module, root, &def.params, cur_def, &cur_args, ft, &mut seen)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Refuses non-regular (polymorphically recursive) declared types whose type
/// arguments grow along a recursion cycle.
pub(super) fn check_regular(module: &Module) -> R<()> {
    crate::stack::deep(|| {
        for (name, def) in &module.types {
            check_root(module, name.as_str(), def)?;
        }
        Ok(())
    })
}

/// The `Held` of the emitted program.
pub(super) const RUNTIME_HELD: &str = "
/// A pointer by which a type holds values of itself. What lies more than 500
/// of them deep is put on a list and freed after the rest, not by one more call.
struct Held<T: 'static>(Option<Rc<T>>);

thread_local! {
    static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LATER: std::cell::RefCell<Vec<Rc<dyn std::any::Any>>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl<T> Drop for Held<T> {
    #[inline]
    fn drop(&mut self) {
        if self.0.as_ref().is_none_or(|rc| Rc::strong_count(rc) > 1) {
            return;
        }
        let depth = DEPTH.get();
        if depth < 500 {
            DEPTH.set(depth + 1);
            self.0 = None;
            if depth == 0 {
                free_later();
            }
            DEPTH.set(depth);
        } else if let Some(rc) = self.0.take() {
            LATER.with_borrow_mut(|later| later.push(rc));
        }
    }
}

#[inline(never)]
fn free_later() {
    while let Some(rc) = LATER.with_borrow_mut(Vec::pop) {
        drop(rc);
    }
}

impl<T> Clone for Held<T> {
    fn clone(&self) -> Self {
        Held(self.0.clone())
    }
}

impl<T: PartialEq> PartialEq for Held<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T> std::ops::Deref for Held<T> {
    type Target = Rc<T>;
    fn deref(&self) -> &Rc<T> {
        self.0.as_ref().expect(\"it is taken only when it is freed\")
    }
}
";

impl Emit<'_> {
    /// Whether a value of type `from` can hold one of type `to`.
    fn leads(&self, from: &Ty, to: &Ty, seen: &mut Vec<Ty>) -> R<bool> {
        let parts = match bare(from) {
            Ty::Vec(item, _) => return self.leads(item, to, seen),
            Ty::Tuple(ts) => ts.clone(),
            Ty::Named(name, args) => {
                let fields = self.fields(name, args)?;
                fields.into_iter().flat_map(|(_, ts)| ts).collect()
            }
            _ => return Ok(false),
        };
        let from = plain(from, false);
        if from == *to {
            return Ok(true);
        }
        if seen.contains(&from) {
            return Ok(false);
        }
        if seen.len() >= MAX_MONO_TYPES {
            return Err(format!(
                "type nesting limit ({MAX_MONO_TYPES}) exceeded at `{from}`"
            ));
        }
        seen.push(from);
        for t in &parts {
            if self.leads(t, to, seen)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a field of type `field` in a value of type `of` is a `Held`.
    fn is_held(&self, of: &Ty, field: &Ty) -> R<bool> {
        let pointer = match bare(field) {
            Ty::Vec(..) => true,
            Ty::Named(name, _) => self.sum(name)?,
            _ => false,
        };
        Ok(pointer && self.leads(field, &plain(of, false), &mut Vec::new())?)
    }

    /// `value` as a field of type `field` in a value of type `of`.
    pub(super) fn keep(&self, of: &Ty, field: &Ty, value: String) -> R<String> {
        Ok(match self.is_held(of, field)? {
            true => format!("Held(Some({value}))"),
            false => value,
        })
    }

    /// The registers as the fields of the value in `d`.
    pub(super) fn kept(&self, f: &Func, d: Reg, items: &[Reg]) -> R<String> {
        let of = reg_ty(f, d)?;
        let kept = |r: &Reg| self.keep(of, reg_ty(f, *r)?, read(f, *r)?);
        Ok(listed(items.iter().map(kept).collect::<R<Vec<_>>>()?))
    }

    /// A copy of the field at `place` of a value of type `of`.
    pub(super) fn copied(&self, of: &Ty, field: &Ty, place: &str) -> R<String> {
        Ok(match self.is_held(of, field)? {
            true if place.contains('.') => format!("Rc::clone(&{place})"),
            true => format!("Rc::clone({place})"),
            false => format!("{place}.clone()"),
        })
    }

    fn listed_fields(&mut self, of: &Ty, ts: &[Ty]) -> R<String> {
        let mut fields = Vec::with_capacity(ts.len());
        for t in ts {
            let text = self.ty(t)?;
            fields.push(match self.is_held(of, t)? {
                true => text.replacen("Rc<", "Held<", 1),
                false => text,
            });
        }
        Ok(listed(fields))
    }

    /// Writes the structs and enums, those their fields need too.
    pub(super) fn types(&mut self) -> R<()> {
        let mut i = 0;
        while let Some(t) = self.made.get(i).cloned() {
            if i >= MAX_MONO_TYPES {
                return Err(format!(
                    "type monomorphization limit ({MAX_MONO_TYPES}) exceeded at `{t}`"
                ));
            }
            let text = match &t {
                Ty::Fn(ps, r) => {
                    let (ps, r) = (self.tys(ps)?, self.ty(r)?);
                    let ps: String = ps.iter().map(|p| format!(", {p}")).collect();
                    format!(
                        "#[derive(Clone)]\nstruct T{i}(Rc<dyn Fn(&mut Rt{ps}) -> Result<{r}, Box<Fault>>>);\n\n\
                         impl PartialEq for T{i} {{\n    fn eq(&self, _: &Self) -> bool {{\n        false\n    }}\n}}"
                    )
                }
                Ty::Named(name, args) if self.sum(name)? => {
                    let mut text = format!("#[derive(Clone, PartialEq)]\nenum T{i} {{\n");
                    for (v, (_, ts)) in self.fields(name, args)?.iter().enumerate() {
                        let _ = writeln!(text, "    V{v}({}),", self.listed_fields(&t, ts)?);
                    }
                    text + "}"
                }
                Ty::Named(name, args) => {
                    let fields = self.fields(name, args)?;
                    let ts: Vec<Ty> = fields.into_iter().flat_map(|(_, ts)| ts).collect();
                    let ts = self.listed_fields(&t, &ts)?;
                    format!("#[derive(Clone, PartialEq)]\nstruct T{i}({ts});")
                }
                Ty::Tuple(ts) => {
                    let ts = self.listed_fields(&t, ts)?;
                    format!("#[derive(Clone, PartialEq)]\nstruct T{i}({ts});")
                }
                _ => return Err("a type that is no struct and no enum".to_string()),
            };
            let _ = writeln!(self.out, "\n{text}");
            i += 1;
        }
        Ok(())
    }
}
