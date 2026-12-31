//! The structs and enums of a program, and `Held`: the pointer by which a type
//! holds values of itself. Rust frees what a pointer holds by a call for each
//! level, which overflows the stack for a value of a million levels.

use super::{bare, listed, plain, read, reg_ty, Emit, R};
use crate::ir::{Func, Reg};
use crate::types::Ty;
use std::fmt::Write as _;

/// The `Held` of the emitted program.
pub(super) const RUNTIME_HELD: &str = "
/// A pointer by which a type holds values of itself. What lies more than 500
/// of them deep is put on a list and freed or compared after the rest, not by
/// one more call.
struct Held<T: ?Sized + 'static>(Option<Rc<T>>);

thread_local! {
    static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LATER: std::cell::RefCell<Vec<Box<dyn std::any::Any>>> = const { std::cell::RefCell::new(Vec::new()) };
    static EQ_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static EQ_LATER: std::cell::RefCell<Vec<Box<dyn FnOnce() -> bool>>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl<T: ?Sized> Drop for Held<T> {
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
            LATER.with_borrow_mut(|later| later.push(Box::new(rc)));
        }
    }
}

#[inline(never)]
fn free_later() {
    while let Some(rc) = LATER.with_borrow_mut(Vec::pop) {
        drop(rc);
    }
}

impl<T: ?Sized> Clone for Held<T> {
    fn clone(&self) -> Self {
        Held(self.0.clone())
    }
}

impl<T: ?Sized + PartialEq + 'static> PartialEq for Held<T> {
    fn eq(&self, other: &Self) -> bool {
        let (Some(a), Some(b)) = (&self.0, &other.0) else {
            return self.0.is_none() && other.0.is_none();
        };
        let depth = EQ_DEPTH.get();
        if depth < 500 {
            EQ_DEPTH.set(depth + 1);
            let mut ok = a == b;
            if depth == 0 {
                ok = eq_later(ok);
            }
            EQ_DEPTH.set(depth);
            ok
        } else {
            let (a, b) = (Rc::clone(a), Rc::clone(b));
            EQ_LATER.with_borrow_mut(|later| later.push(Box::new(move || a == b)));
            true
        }
    }
}

#[inline(never)]
fn eq_later(mut ok: bool) -> bool {
    while ok {
        let Some(check) = EQ_LATER.with_borrow_mut(Vec::pop) else {
            break;
        };
        ok = check();
    }
    EQ_LATER.with_borrow_mut(Vec::clear);
    ok
}

impl<T: ?Sized> std::ops::Deref for Held<T> {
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
            let text = match &t {
                Ty::Fn(ps, r) => {
                    let (ps, r) = (self.tys(ps)?, self.ty(r)?);
                    let ps: String = ps.iter().map(|p| format!(", {p}")).collect();
                    format!(
                        "#[derive(Clone)]\nstruct T{i}(Held<dyn Fn(&mut Rt{ps}) -> Result<{r}, Box<Fault>>>);\n\n\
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

    /// Writes `fn show` (flat for a single leaf type, or iterative with
    /// `enum Show` so nested values of any depth can be printed).
    pub(super) fn show_fns(&mut self) -> R<()> {
        let Some(t0) = self.shows.first().cloned() else {
            return Ok(());
        };
        let rust0 = self.ty(&t0)?;
        let body0 = self.show_body(&t0)?;
        if self.shows.len() == 1 && !body0.contains("work.push(") {
            let _ = writeln!(
                self.out,
                "\nfn show0(v: &{rust0}, arg: bool, out: &mut String) {{\n    {}\n}}",
                body0.trim()
            );
            return Ok(());
        }
        let mut variants = format!("\nenum Show<'a> {{ Str(&'static str), S0(&'a {rust0}, bool)");
        let mut arms = format!("        Show::S0(v, arg) => {{ {} }}\n", body0.trim());
        let mut i = 1;
        while let Some(t) = self.shows.get(i).cloned() {
            let rust = self.ty(&t)?;
            let _ = write!(variants, ", S{i}(&'a {rust}, bool)");
            let body = self.show_body(&t)?;
            let _ = writeln!(arms, "        Show::S{i}(v, arg) => {{ {} }}", body.trim());
            i += 1;
        }
        variants.push_str(" }\n");
        self.out.push_str(&variants);
        let _ = writeln!(
            self.out,
            "fn show0(v: &{rust0}, arg: bool, out: &mut String) {{\n    \
             let mut work = vec![Show::S0(v, arg)];\n    \
             while let Some(item) = work.pop() {{ match item {{\n        \
             Show::Str(s) => out.push_str(s),\n{arms}    }}}}\n}}"
        );
        Ok(())
    }

    /// `open a, b close`, each field after its name if it has one.
    fn show_fields(&mut self, open: char, close: char, fields: &[(Option<String>, Ty)]) -> String {
        let mut text = format!(
            "                out.push({open:?});\n                work.push(Show::Str({:?}));\n",
            close.to_string()
        );
        for (i, (name, t)) in fields.iter().enumerate().rev() {
            let _ = writeln!(
                text,
                "                work.push(Show::{}(&v.{i}, false));",
                self.show(t)
            );
            let mut before = if i > 0 { ", " } else { "" }.to_string();
            if let Some(name) = name {
                let _ = write!(before, "{name} := ");
            }
            if !before.is_empty() {
                let _ = writeln!(text, "                work.push(Show::Str({before:?}));");
            }
        }
        text
    }

    fn show_variants(&mut self, t: &Ty, variants: &[(String, Vec<Ty>)]) -> String {
        let made = self.made(t);
        let mut text = "                match &**v {\n".to_string();
        for (v, (name, ts)) in variants.iter().enumerate() {
            let binds = listed((0..ts.len()).map(|k| format!("a{k}")));
            let _ = writeln!(text, "                    {made}::V{v}({binds}) => {{");
            let wrap = !ts.is_empty();
            if wrap {
                text += "                        if arg {\n                            out.push('(');\n                            work.push(Show::Str(\")\"));\n                        }\n";
            }
            let _ = writeln!(text, "                        out.push_str({name:?});");
            for (k, t) in ts.iter().enumerate().rev() {
                let show = self.show(t);
                let _ = writeln!(
                    text,
                    "                        work.push(Show::{show}(a{k}, true));\n                        work.push(Show::Str(\" \"));"
                );
            }
            text += "                    }\n";
        }
        text + "                }\n"
    }

    fn show_body(&mut self, t: &Ty) -> R<String> {
        Ok(match t {
            Ty::Secret(_) => "                out.push_str(\"<secret>\");\n".to_string(),
            Ty::Fn(..) => "                out.push_str(\"<fn>\");\n".to_string(),
            Ty::Int => "                wrap(out, v.to_string(), arg && *v < 0);\n".to_string(),
            Ty::Nat | Ty::Fin(_) | Ty::Bool => {
                "                out.push_str(&v.to_string());\n".to_string()
            }
            Ty::F64 | Ty::F32 => {
                "                wrap(out, format!(\"{v:?}\"), arg && v.is_sign_negative() && !v.is_nan());\n"
                    .to_string()
            }
            Ty::Str => "                quoted(out, v);\n".to_string(),
            Ty::Vec(e, _) => format!(
                "                out.push('[');\n                work.push(Show::Str(\"]\"));\n                \
                 for (i, x) in v.iter().enumerate().rev() {{\n                    \
                 work.push(Show::{}(x, false));\n                    \
                 if i > 0 {{\n                        work.push(Show::Str(\", \"));\n                    }}\n                }}\n",
                self.show(e)
            ),
            Ty::Tuple(ts) => {
                let fields: Vec<_> = ts.iter().map(|t| (None, t.clone())).collect();
                self.show_fields('(', ')', &fields)
            }
            Ty::Named(name, args) if self.sum(name)? => {
                let variants = self.fields(name, args)?;
                self.show_variants(t, &variants)
            }
            Ty::Named(name, args) => {
                let fields = self.fields(name, args)?;
                let fields: Vec<_> = fields
                    .into_iter()
                    .flat_map(|(name, ts)| ts.into_iter().map(move |t| (Some(name.clone()), t)))
                    .collect();
                self.show_fields('{', '}', &fields)
            }
            Ty::Param(_) | Ty::Var(_) => return Err("a type that is not known".to_string()),
        })
    }
}
