//! The type checker: from the syntax tree to the typed program.
//!
//! Top-level functions state their types; the types of locals and of
//! `fun` parameters are inferred. Checked so far: names, types, sizes,
//! arity, mutability, `secret`, and that a `match` covers every case. Nothing in this crate takes a value
//! out of `secret` yet. Termination of `total` functions is looked for
//! in `total.rs`, and the effects of each function in `effect.rs`.

mod cover;
mod expr;
mod finish;
mod pat;
mod stmt;
mod store;

use crate::ast::{Decl, Expr, ExprKind, FnDecl, Program, TyExpr, TypeBody, TypeDecl};
use crate::lex::Pos;
use crate::ordered::Map;
use crate::parse::parse;
use crate::prelude;
use crate::typed::{Checked, TExpr, TFn, TKind};
use crate::types::{Scheme, Size, Ty, TypeDef, TypeDefBody};
use crate::Error;
use finish::Need;
use std::collections::{BTreeMap, HashMap};
use store::Store;

pub(crate) type R<T> = Result<T, Error>;

/// Checks a program. Stops at the first error.
pub fn check(prog: &Program) -> Result<Checked, Error> {
    crate::stack::deep(|| check_here(prog))
}

fn check_here(prog: &Program) -> Result<Checked, Error> {
    let env = Env::new(prog)?;
    let mut fns = Vec::new();
    for d in &prog.decls {
        if let Decl::Fn(f) = d {
            fns.push(check_fn(&env, f)?);
        }
    }
    crate::effect::infer(&mut fns, &env.types)?;
    let fallbacks = crate::total::fallbacks(&env.types, &fns);
    Ok(Checked {
        types: env.types,
        fns,
        fallbacks,
    })
}

/// A constructor of a sum type.
pub(crate) struct CtorInfo {
    pub ty: String,
    pub index: u32,
    pub params: Vec<String>,
    pub fields: Vec<Ty>,
}

/// Everything declared at the top level.
pub(crate) struct Env {
    pub arity: Map<String, usize>,
    pub types: BTreeMap<String, TypeDef>,
    pub ctors: HashMap<String, CtorInfo>,
    pub fns: HashMap<String, Scheme>,
    pub prims: prelude::Prims,
}

const BUILTIN_TYPE_NAMES: [&str; 8] = ["Int", "Nat", "f64", "f32", "Bool", "Str", "Vec", "Fin"];

impl Env {
    fn new(prog: &Program) -> R<Env> {
        let builtin = parse(prelude::TYPES)?;
        let mut type_decls: Vec<&TypeDecl> = Vec::new();
        let mut fn_decls: Vec<&FnDecl> = Vec::new();
        for d in builtin.decls.iter().chain(&prog.decls) {
            match d {
                Decl::Type(t) => type_decls.push(t),
                Decl::Fn(f) => fn_decls.push(f),
            }
        }
        let mut arity = Map::new();
        for t in &type_decls {
            if BUILTIN_TYPE_NAMES.contains(&t.name.as_str()) {
                return Err(Error::at(t.pos, format!("`{}` is a built-in type", t.name)));
            }
            if arity.insert(t.name.clone(), t.params.len()).is_some() {
                return Err(Error::at(
                    t.pos,
                    format!("type `{}` is declared twice", t.name),
                ));
            }
        }
        let mut env = Env {
            arity,
            types: BTreeMap::new(),
            ctors: HashMap::new(),
            fns: HashMap::new(),
            prims: prelude::Prims::new(),
        };
        for t in type_decls {
            env.add_type(t)?;
        }
        for f in fn_decls {
            env.add_fn(f)?;
        }
        Ok(env)
    }

    fn add_type(&mut self, d: &TypeDecl) -> R<()> {
        if let Some(p) = repeated(d.params.iter()) {
            return Err(Error::at(
                d.pos,
                format!("type parameter `{p}` is repeated"),
            ));
        }
        let mut r = Resolver {
            arity: &self.arity,
            ty_params: Names::Fixed(&d.params),
            sizes: Names::Fixed(&[]),
            pos: d.pos,
        };
        let body = match &d.body {
            TypeBody::Record(fields) => {
                if let Some(f) = repeated(fields.iter().map(|(n, _)| n)) {
                    return Err(Error::at(d.pos, format!("field `{f}` is repeated")));
                }
                let mut out = Vec::new();
                for (name, t) in fields {
                    out.push((name.clone(), r.ty(t)?));
                }
                TypeDefBody::Record(out)
            }
            TypeBody::Variants(variants) => {
                let mut out = Vec::new();
                for (index, (name, tys)) in variants.iter().enumerate() {
                    let fields = r.tys(tys)?;
                    let info = CtorInfo {
                        ty: d.name.clone(),
                        index: index as u32,
                        params: d.params.clone(),
                        fields: fields.clone(),
                    };
                    if self.ctors.insert(name.clone(), info).is_some() {
                        return Err(Error::at(
                            d.pos,
                            format!("constructor `{name}` is declared twice"),
                        ));
                    }
                    out.push((name.clone(), fields));
                }
                TypeDefBody::Variants(out)
            }
        };
        let def = TypeDef {
            params: d.params.clone(),
            body,
        };
        self.types.insert(d.name.clone(), def);
        Ok(())
    }

    /// Whether a value of the type can hold a `secret`, in the type as
    /// written or through the fields of a declared type. `seen` holds the
    /// declared types already entered.
    pub(crate) fn holds_secret(&self, ty: &Ty, seen: &mut Vec<String>) -> bool {
        if ty.has_secret() {
            return true;
        }
        match ty {
            Ty::Vec(elem, _) => self.holds_secret(elem, seen),
            Ty::Tuple(items) => items.iter().any(|t| self.holds_secret(t, seen)),
            Ty::Fn(params, ret) => {
                params.iter().any(|t| self.holds_secret(t, seen)) || self.holds_secret(ret, seen)
            }
            Ty::Named(name, args) => {
                if args.iter().any(|t| self.holds_secret(t, seen)) {
                    return true;
                }
                if seen.contains(name) {
                    return false;
                }
                seen.push(name.clone());
                let fields: Vec<&Ty> = match &self.types[name].body {
                    TypeDefBody::Record(fields) => fields.iter().map(|(_, t)| t).collect(),
                    TypeDefBody::Variants(variants) => {
                        variants.iter().flat_map(|(_, tys)| tys).collect()
                    }
                };
                fields.into_iter().any(|t| self.holds_secret(t, seen))
            }
            _ => false,
        }
    }

    fn add_fn(&mut self, f: &FnDecl) -> R<()> {
        let err = |msg: String| Err(Error::at(f.pos, msg));
        if self.prims.has(&f.name) {
            return err(format!("`{}` is a built-in function", f.name));
        }
        if let Some(p) = repeated(f.params.iter().map(|(n, _)| n)) {
            return err(format!("parameter `{p}` is repeated"));
        }
        let mut sizes = Vec::new();
        let mut r = Resolver {
            arity: &self.arity,
            ty_params: Names::Fixed(&[]),
            sizes: Names::Open(&mut sizes),
            pos: f.pos,
        };
        let mut params = Vec::new();
        for (_, t) in &f.params {
            params.push(r.ty(t)?);
        }
        // The result may use only sizes that the parameters brought in.
        let mut r = Resolver {
            arity: &self.arity,
            ty_params: Names::Fixed(&[]),
            sizes: Names::Fixed(&sizes),
            pos: f.pos,
        };
        let ret = r.ty(&f.ret)?;
        if let Some((p, _)) = f.params.iter().find(|(n, _)| sizes.contains(n)) {
            return err(format!("`{p}` is both a parameter and a size"));
        }
        let mut seen = Vec::new();
        if f.tool
            && params
                .iter()
                .chain([&ret])
                .any(|t| self.holds_secret(t, &mut seen))
        {
            return err("a tool cannot take or return a `secret` value".to_string());
        }
        let scheme = Scheme {
            ty_params: Vec::new(),
            size_params: sizes,
            params,
            ret,
        };
        if self.fns.insert(f.name.clone(), scheme).is_some() {
            return err(format!("function `{}` is declared twice", f.name));
        }
        Ok(())
    }
}

/// The first name that occurs twice.
fn repeated<'a>(names: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    let mut seen: Vec<&String> = Vec::new();
    for n in names {
        if seen.contains(&n) {
            return Some(n);
        }
        seen.push(n);
    }
    None
}

/// The names a written type may use: a fixed set, or any name, each new
/// one being added to the list.
pub(crate) enum Names<'a> {
    Fixed(&'a [String]),
    Open(&'a mut Vec<String>),
}

impl Names<'_> {
    fn accept(&mut self, name: &str) -> bool {
        match self {
            Names::Fixed(list) => list.iter().any(|n| n == name),
            Names::Open(list) => {
                if !list.iter().any(|n| n == name) {
                    list.push(name.to_string());
                }
                true
            }
        }
    }
}

/// Turns a written type into a type.
pub(crate) struct Resolver<'a> {
    pub arity: &'a Map<String, usize>,
    pub ty_params: Names<'a>,
    pub sizes: Names<'a>,
    /// Where errors are reported: written types carry no position.
    pub pos: Pos,
}

impl Resolver<'_> {
    fn err<T>(&self, msg: String) -> R<T> {
        Err(Error::at(self.pos, msg))
    }

    fn tys(&mut self, ts: &[TyExpr]) -> R<Vec<Ty>> {
        ts.iter().map(|t| self.ty(t)).collect()
    }

    pub(crate) fn ty(&mut self, t: &TyExpr) -> R<Ty> {
        match t {
            TyExpr::Name(name, args) => self.named(name, args),
            TyExpr::Size(_) | TyExpr::Unknown => {
                self.err("a size can stand only as the length of a `Vec`".to_string())
            }
            TyExpr::Tuple(items) => Ok(Ty::Tuple(self.tys(items)?)),
            TyExpr::Fn(params, ret) => Ok(Ty::Fn(self.tys(params)?, Box::new(self.ty(ret)?))),
            TyExpr::Secret(inner) => Ok(Ty::secret(self.ty(inner)?)),
        }
    }

    fn named(&mut self, name: &str, args: &[TyExpr]) -> R<Ty> {
        let simple = match name {
            "Int" => Some(Ty::Int),
            "Nat" => Some(Ty::Nat),
            "f64" => Some(Ty::F64),
            "f32" => Some(Ty::F32),
            "Bool" => Some(Ty::Bool),
            "Str" => Some(Ty::Str),
            _ => None,
        };
        if let Some(t) = simple {
            if args.is_empty() {
                return Ok(t);
            }
            return self.err(format!("`{name}` takes no type arguments"));
        }
        if name == "Vec" || name == "Fin" {
            return self.sized(name, args);
        }
        if let Some(&n) = self.arity.get(name) {
            if n != args.len() {
                return self.err(format!(
                    "`{name}` takes {n} type arguments, found {}",
                    args.len()
                ));
            }
            return Ok(Ty::Named(name.to_string(), self.tys(args)?));
        }
        self.ty_var(name, args)
    }

    /// `Vec T s` or `Fin s`: the two types that take a size.
    fn sized(&mut self, name: &str, args: &[TyExpr]) -> R<Ty> {
        match (name, args) {
            ("Vec", [elem, size]) => Ok(Ty::Vec(Box::new(self.ty(elem)?), self.size(size)?)),
            ("Vec", _) => {
                self.err("`Vec` takes an element type and a size, as in `Vec f64 n`".to_string())
            }
            (_, [size @ (TyExpr::Size(_) | TyExpr::Name(..))]) => Ok(Ty::Fin(self.size(size)?)),
            _ => self.err("`Fin` takes a size, as in `Fin n` or `Fin 3`".to_string()),
        }
    }

    /// A name that is no declared type: a type variable, where allowed.
    fn ty_var(&mut self, name: &str, args: &[TyExpr]) -> R<Ty> {
        if !is_lower(name) {
            return self.err(format!("unknown type `{name}`"));
        }
        if !args.is_empty() {
            return self.err(format!("the type variable `{name}` takes no arguments"));
        }
        if !self.ty_params.accept(name) {
            return self.err(format!(
                "unknown type `{name}`; a function cannot have type variables"
            ));
        }
        Ok(Ty::Param(name.to_string()))
    }

    fn size(&mut self, t: &TyExpr) -> R<Size> {
        match t {
            TyExpr::Size(n) => Ok(Size::Const(*n)),
            TyExpr::Unknown => Ok(Size::Unknown),
            TyExpr::Name(name, args)
                if args.is_empty() && is_lower(name) && name != "f64" && name != "f32" =>
            {
                if self.sizes.accept(name) {
                    Ok(Size::Param(name.clone()))
                } else {
                    self.err(format!("unknown size `{name}`"))
                }
            }
            _ => self.err("the length of a `Vec` is a number, a size name or `?`".to_string()),
        }
    }
}

fn is_lower(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_lowercase)
}

pub(crate) struct Local {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    /// How many `fun`s enclosed the binding.
    pub depth: u32,
}

/// The state of checking one function.
pub(crate) struct Fx<'a> {
    pub env: &'a Env,
    pub st: Store,
    /// Locals in scope, innermost last.
    pub locals: Vec<Local>,
    /// Size names in scope.
    pub sizes: Vec<String>,
    /// The result type of the function.
    pub ret: Ty,
    /// How many `fun`s enclose the expression being checked.
    pub lambda_depth: u32,
    /// Whether a contract is being checked.
    pub contract: bool,
    /// What operand types must satisfy, checked once all types are known.
    pub needs: Vec<(Need, Ty, Pos, String)>,
    /// Each use of a built-in: its name, and the parameter and result
    /// types it has at that use.
    pub prim_uses: Vec<(String, Vec<Ty>, Ty, Pos)>,
}

impl Fx<'_> {
    pub(crate) fn bind(&mut self, name: &str, ty: Ty, mutable: bool) {
        self.locals.push(Local {
            name: name.to_string(),
            ty,
            mutable,
            depth: self.lambda_depth,
        });
    }

    pub(crate) fn lookup(&self, name: &str) -> Option<&Local> {
        self.locals.iter().rev().find(|l| l.name == name)
    }

    /// The type as an error message shows it.
    pub(crate) fn show(&self, t: &Ty) -> String {
        self.st.zonk(t, true).to_string()
    }

    fn mismatch(&self, want: &Ty, got: &Ty, pos: Pos) -> Error {
        let (want, got) = (self.show(want), self.show(got));
        Error::at(pos, format!("expected {want}, found {got}"))
    }

    /// A value of type `got` is used where `want` is expected. Beyond
    /// equal types, a public value may be used as a `secret` one, and a
    /// vector of any length as one of unstated length.
    pub(crate) fn coerce(&mut self, got: &Ty, want: &Ty, pos: Pos) -> R<()> {
        let (g, w) = (self.st.shallow(got), self.st.shallow(want));
        // A number literal is public, though its type is not yet fixed.
        let open_var = matches!(g, Ty::Var(_)) && !self.st.is_literal(&g);
        if !open_var && !matches!(g, Ty::Secret(_)) {
            if let Ty::Secret(inner) = &w {
                return self
                    .coerce(&g, inner, pos)
                    .map_err(|_| self.mismatch(want, got, pos));
            }
        }
        let unified = match (&g, &w) {
            (Ty::Vec(ge, _), Ty::Vec(we, ws)) if self.st.shallow_size(ws) == Size::Unknown => {
                self.st.unify(ge, we)
            }
            _ => self.st.unify(&g, &w),
        };
        unified.map_err(|_| self.mismatch(want, got, pos))
    }

    /// The body of the function. Only its outermost block may open vectors.
    fn body(&mut self, e: &Expr, ret: &Ty) -> R<TExpr> {
        let ExprKind::Block(stmts) = &e.kind else {
            return self.check(e, ret);
        };
        let (kind, ty) = self.block(stmts, Some(ret), true)?;
        self.coerce(&ty, ret, e.pos)?;
        Ok(TExpr {
            kind,
            ty,
            pos: e.pos,
        })
    }
}

fn check_fn(env: &Env, f: &FnDecl) -> R<TFn> {
    let scheme = &env.fns[&f.name];
    let ret = scheme.ret.clone();
    let mut fx = Fx {
        env,
        st: Store::default(),
        locals: Vec::new(),
        sizes: scheme.size_params.clone(),
        ret: ret.clone(),
        lambda_depth: 0,
        contract: false,
        needs: Vec::new(),
        prim_uses: Vec::new(),
    };
    if !f.ensures.is_empty() && f.params.iter().any(|(n, _)| n == "result") {
        return Err(Error::at(
            f.pos,
            "a parameter cannot be named `result` in a function with `ensures`, where `result` is the value returned",
        ));
    }
    let names = f.params.iter().map(|(n, _)| n.clone());
    let params: Vec<(String, Ty)> = names.zip(scheme.params.iter().cloned()).collect();
    for (name, ty) in &params {
        fx.bind(name, ty.clone(), false);
    }
    fx.contract = true;
    let mut requires = Vec::new();
    for e in &f.requires {
        requires.push(fx.check(e, &Ty::Bool)?);
    }
    fx.contract = false;
    let mut body = fx.body(&f.body, &ret)?;
    fx.contract = true;
    fx.bind("result", ret.clone(), false);
    let mut ensures = Vec::new();
    for e in &f.ensures {
        ensures.push(fx.check(e, &Ty::Bool)?);
    }
    let mut all: Vec<&mut TExpr> = requires.iter_mut().chain(&mut ensures).collect();
    all.push(&mut body);
    fx.finish(&mut all)?;
    Ok(TFn {
        name: f.name.clone(),
        total: f.total,
        tool: f.tool,
        export: f.export,
        params,
        ret,
        requires,
        ensures,
        body,
        effects: crate::effect::Effects::PURE,
        pos: f.pos,
    })
}

/// The length of the named vector, as a value.
pub(crate) fn len_of(name: &str, ty: Ty, pos: Pos) -> (TKind, Ty) {
    let local = TExpr {
        kind: TKind::Local(name.to_string()),
        ty,
        pos,
    };
    (TKind::Len(Box::new(local)), Ty::Nat)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A start pays for the built-ins a program names, and no others.
    #[test]
    fn only_the_builtins_a_program_names_are_read() {
        for (body, read) in [
            ("1.0", 0),
            ("sqrt_f64 2.0", 1),
            ("sqrt_f64 (sqrt_f64 2.0) + nat_to_f64 3", 2),
        ] {
            let prog = parse(&format!("def main : f64 := {body}\n")).unwrap();
            let env = Env::new(&prog).unwrap();
            assert_eq!(env.prims.read(), 0, "{body}");
            for d in &prog.decls {
                if let Decl::Fn(f) = d {
                    check_fn(&env, f).unwrap();
                }
            }
            assert_eq!(env.prims.read(), read, "{body}");
        }
    }
}
