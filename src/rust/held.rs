//! The structs and enums of a program, and `Held`: the pointer by which a type
//! holds values of itself. Rust frees what a pointer holds by a call for each
//! level, which overflows the stack for a value of a million levels.

use super::{bare, listed, plain, read, reg_ty, Emit, R};
use crate::ir::{Func, Module, Reg};
use crate::types::{Ty, TypeDefBody};
use std::fmt::Write as _;
use std::slice::from_ref;

pub(super) const MAX_MONO_TYPES: usize = 1024;
const MAX_TYPE_DEPTH: usize = 64;

fn ty_metrics(ts: &[Ty]) -> (usize, bool) {
    let (mut n, mut param) = (0usize, false);
    for t in ts {
        let (s, p) = match t {
            Ty::Param(_) => (0, true),
            Ty::Vec(e, _) | Ty::Secret(e) => ty_metrics(from_ref(e)),
            Ty::Tuple(xs) | Ty::Named(_, xs) => ty_metrics(xs),
            Ty::Fn(ps, r) => {
                let ((s1, p1), (s2, p2)) = (ty_metrics(ps), ty_metrics(from_ref(r)));
                (s1.saturating_add(s2), p1 || p2)
            }
            _ => (0, false),
        };
        n = n.saturating_add(s).saturating_add(1);
        param |= p;
    }
    (n, param)
}

fn subst_ty(t: &Ty, params: &[String], args: &[Ty]) -> Ty {
    match t {
        Ty::Param(name) => {
            for (i, p) in params.iter().enumerate() {
                if p == name && i < args.len() {
                    return args[i].clone();
                }
            }
            t.clone()
        }
        Ty::Vec(e, s) => Ty::Vec(Box::new(subst_ty(e, params, args)), s.clone()),
        Ty::Secret(e) => Ty::Secret(Box::new(subst_ty(e, params, args))),
        Ty::Tuple(ts) => Ty::Tuple(subst_tys(ts, params, args)),
        Ty::Named(n, ts) => Ty::Named(n.clone(), subst_tys(ts, params, args)),
        Ty::Fn(ps, r) => Ty::Fn(
            subst_tys(ps, params, args),
            Box::new(subst_ty(r, params, args)),
        ),
        _ => t.clone(),
    }
}

fn subst_tys(ts: &[Ty], params: &[String], args: &[Ty]) -> Vec<Ty> {
    let mut out = Vec::with_capacity(ts.len());
    for t in ts {
        out.push(subst_ty(t, params, args));
    }
    out
}

fn check_cycle(key: &str, args: &[Ty], stack: &[(&str, Vec<Ty>)]) -> R<bool> {
    let (cur_size, cur_param) = ty_metrics(args);
    let mut prior = 0usize;
    for (pn, pa) in stack {
        if *pn != key {
            continue;
        }
        if pa == args {
            return Ok(true);
        }
        if cur_size > ty_metrics(pa).0 {
            if cur_param || prior > 0 {
                return Err(format!(
                    "non-regular recursive type `{key}` grows its type arguments and cannot be monomorphized"
                ));
            }
            prior += 1;
        }
    }
    Ok(false)
}

fn walk_named<'a>(
    module: &'a Module,
    name: &str,
    args: &[Ty],
    stack: &mut Vec<(&'a str, Vec<Ty>)>,
) -> R<()> {
    walk_tys(module, args, stack)?;
    let Some((key, def)) = module.types.get_key_value(name) else {
        return Ok(());
    };
    if check_cycle(key.as_str(), args, stack)? {
        return Ok(());
    }
    if stack.len() >= MAX_TYPE_DEPTH {
        return Err(format!(
            "recursive type `{key}` exceeds maximum nesting depth ({MAX_TYPE_DEPTH})"
        ));
    }
    stack.push((key.as_str(), args.to_vec()));
    let res = walk_body(module, def, args, stack);
    stack.pop();
    res
}

fn walk_body<'a>(
    module: &'a Module,
    def: &crate::types::TypeDef,
    args: &[Ty],
    stack: &mut Vec<(&'a str, Vec<Ty>)>,
) -> R<()> {
    match &def.body {
        TypeDefBody::Record(fs) => {
            for (_, ft) in fs {
                walk_tys(module, &[subst_ty(ft, &def.params, args)], stack)?;
            }
        }
        TypeDefBody::Variants(vs) => {
            for (_, vts) in vs {
                walk_tys(module, &subst_tys(vts, &def.params, args), stack)?;
            }
        }
    }
    Ok(())
}

fn walk_tys<'a>(module: &'a Module, ts: &[Ty], stack: &mut Vec<(&'a str, Vec<Ty>)>) -> R<()> {
    for t in ts {
        match t {
            Ty::Vec(e, _) | Ty::Secret(e) => walk_tys(module, from_ref(e), stack)?,
            Ty::Tuple(xs) => walk_tys(module, xs, stack)?,
            Ty::Fn(ps, r) => {
                walk_tys(module, ps, stack)?;
                walk_tys(module, from_ref(r), stack)?;
            }
            Ty::Named(name, args) => walk_named(module, name, args, stack)?,
            _ => {}
        }
    }
    Ok(())
}

/// Refuses non-regular (polymorphically recursive) declared types whose type
/// arguments grow along a recursion cycle.
pub(super) fn check_regular(module: &Module) -> R<()> {
    let mut stack = Vec::new();
    for (name, def) in &module.types {
        let mut params = Vec::with_capacity(def.params.len());
        for p in &def.params {
            params.push(Ty::Param(p.clone()));
        }
        walk_tys(module, &[Ty::Named(name.clone(), params)], &mut stack)?;
    }
    Ok(())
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
