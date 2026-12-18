//! Expressions.

use super::finish::Need;
use super::{len_of, Fx, R};
use crate::ast::{Arm, BinOp, Expr, ExprKind, UnOp};
use crate::lex::Pos;
use crate::typed::{TArm, TExpr, TKind};
use crate::types::{Size, Ty, TypeDef, TypeDefBody};
use crate::Error;
use std::collections::HashMap;

/// What checking one expression gives, before its position is attached.
pub(crate) type K = (TKind, Ty);

/// A record type: its name, its definition and its fields.
type RecordType<'a> = (&'a String, &'a TypeDef, &'a Vec<(String, Ty)>);

fn boxed(e: TExpr) -> Box<TExpr> {
    Box::new(e)
}

/// The type arguments of a declared type, by parameter name.
fn args_by_name(params: &[String], args: &[Ty]) -> HashMap<String, Ty> {
    params.iter().cloned().zip(args.iter().cloned()).collect()
}

impl<'a> Fx<'a> {
    pub(crate) fn infer(&mut self, e: &Expr) -> R<TExpr> {
        self.expr(e, None)
    }

    /// Checks the expression where a value of type `want` is expected.
    pub(crate) fn check(&mut self, e: &Expr, want: &Ty) -> R<TExpr> {
        self.expr(e, Some(want))
    }

    fn expr(&mut self, e: &Expr, want: Option<&Ty>) -> R<TExpr> {
        let pos = e.pos;
        let (kind, ty) = match &e.kind {
            ExprKind::Int(n) => (TKind::Int(*n), self.st.fresh_int()),
            ExprKind::Float(x) => (TKind::Float(*x), Ty::F64),
            ExprKind::Str(s) => (TKind::Str(s.clone()), Ty::Str),
            ExprKind::Bool(b) => (TKind::Bool(*b), Ty::Bool),
            ExprKind::Var(name) => self.var(name, pos)?,
            ExprKind::Ctor(name) => self.ctor(name, &[], want, pos)?,
            ExprKind::App(f, args) => self.app(f, args, want, pos)?,
            ExprKind::Bin(op, a, b) => self.bin(*op, a, b, pos)?,
            ExprKind::Un(op, a) => self.un(*op, a, pos)?,
            ExprKind::If(c, t, f) => self.if_(c, t, f.as_deref(), want)?,
            ExprKind::Match(s, arms) => self.match_(s, arms, want)?,
            ExprKind::Fun(params, body) => self.fun(params, body, want, pos)?,
            ExprKind::Field(inner, name) => self.field(inner, name, pos)?,
            ExprKind::Proj(inner, i) => self.proj(inner, *i, pos)?,
            ExprKind::Index(xs, i) => self.index(xs, i, pos)?,
            ExprKind::Try(inner) => self.try_(inner, pos)?,
            ExprKind::Tuple(items) => self.tuple(items, want)?,
            ExprKind::List(items) => self.list(items, want)?,
            ExprKind::Record(fields) => self.record(fields, want, pos)?,
            ExprKind::Block(stmts) => self.block(stmts, want, false)?,
        };
        if let Some(w) = want {
            self.coerce(&ty, w, pos)?;
        }
        Ok(TExpr { kind, ty, pos })
    }

    /// A lower-case name: a local, then a function, then a built-in, then
    /// a size.
    fn var(&mut self, name: &str, pos: Pos) -> R<K> {
        if let Some(l) = self.lookup(name) {
            return Ok((TKind::Local(name.to_string()), l.ty.clone()));
        }
        let env = self.env;
        let (scheme, kind) = if let Some(s) = env.fns.get(name) {
            (s, TKind::Global(name.to_string()))
        } else if let Some(s) = env.prims.get(name) {
            (s, TKind::Prim(name.to_string()))
        } else {
            return self.size_value(name, pos);
        };
        let (params, ret) = self.st.instantiate(scheme);
        if matches!(kind, TKind::Prim(_)) {
            let used = (name.to_string(), params.clone(), ret.clone(), pos);
            self.prim_uses.push(used);
        }
        let ty = if params.is_empty() {
            ret
        } else {
            Ty::Fn(params, Box::new(ret))
        };
        Ok((kind, ty))
    }

    /// A size name as a value: the length of a visible vector of that size.
    fn size_value(&mut self, name: &str, pos: Pos) -> R<K> {
        if !self.sizes.iter().any(|s| s == name) {
            return Err(Error::at(pos, format!("unknown name `{name}`")));
        }
        for (i, l) in self.locals.iter().enumerate().rev() {
            let has_size = match self.st.shallow(&l.ty) {
                Ty::Vec(_, s) => self.st.shallow_size(&s) == Size::Param(name.to_string()),
                _ => false,
            };
            let shadowed = self.locals[i + 1..].iter().any(|m| m.name == l.name);
            if has_size && !shadowed {
                return Ok(len_of(&l.name, l.ty.clone(), pos));
            }
        }
        Err(Error::at(
            pos,
            format!(
                "the size `{name}` is not the length of a vector in scope, so it has no value here"
            ),
        ))
    }

    fn ctor(&mut self, name: &str, args: &[Expr], want: Option<&Ty>, pos: Pos) -> R<K> {
        let env = self.env;
        let Some(info) = env.ctors.get(name) else {
            return Err(Error::at(pos, format!("unknown constructor `{name}`")));
        };
        let targs: Vec<Ty> = info.params.iter().map(|_| self.st.fresh()).collect();
        let ty = Ty::Named(info.ty.clone(), targs.clone());
        if let Some(w) = want {
            // Learn the type arguments from what is expected, where that
            // is this type. A different type is reported by the caller.
            if matches!(self.st.shallow(w), Ty::Named(n, _) if n == info.ty) {
                self.coerce(&ty, w, pos)?;
            }
        }
        if args.len() != info.fields.len() {
            return Err(Error::at(
                pos,
                format!(
                    "constructor `{name}` takes {} fields, found {}",
                    info.fields.len(),
                    args.len()
                ),
            ));
        }
        let by_name = args_by_name(&info.params, &targs);
        let mut out = Vec::new();
        for (arg, field) in args.iter().zip(&info.fields) {
            out.push(self.check(arg, &field.subst(&by_name, &HashMap::new()))?);
        }
        let kind = TKind::Ctor {
            ty: info.ty.clone(),
            index: info.index,
            args: out,
        };
        Ok((kind, ty))
    }

    /// An application. The number of arguments is exactly the number of
    /// parameters.
    fn app(&mut self, f: &Expr, args: &[Expr], want: Option<&Ty>, pos: Pos) -> R<K> {
        if let ExprKind::Ctor(name) = &f.kind {
            return self.ctor(name, args, want, pos);
        }
        let tf = self.infer(f)?;
        let not_fn = |fx: &Self| {
            let shown = fx.show(&tf.ty);
            Error::at(
                f.pos,
                format!("this has type {shown} and cannot be applied"),
            )
        };
        let (params, ret) = match self.st.shallow(&tf.ty) {
            Ty::Fn(params, ret) => (params, *ret),
            Ty::Var(_) => {
                let params: Vec<Ty> = args.iter().map(|_| self.st.fresh()).collect();
                let ret = self.st.fresh();
                let shape = Ty::Fn(params.clone(), Box::new(ret.clone()));
                self.st.unify(&tf.ty, &shape).map_err(|_| not_fn(self))?;
                (params, ret)
            }
            _ => return Err(not_fn(self)),
        };
        if params.len() != args.len() {
            return Err(Error::at(
                pos,
                format!("expected {} arguments, found {}", params.len(), args.len()),
            ));
        }
        // The arguments that are not `fun`s are checked first, so that the
        // parameter types of the `fun`s are known from them where possible.
        let mut out: Vec<Option<TExpr>> = args.iter().map(|_| None).collect();
        for funs in [false, true] {
            for (i, a) in args.iter().enumerate() {
                if matches!(a.kind, ExprKind::Fun(..)) == funs {
                    out[i] = Some(self.check(a, &params[i])?);
                }
            }
        }
        let args = out.into_iter().flatten().collect();
        Ok((TKind::App(boxed(tf), args), ret))
    }

    /// The type without its outer `secret`, and whether it had one.
    fn strip_secret(&self, t: &Ty) -> (Ty, bool) {
        match self.st.shallow(t) {
            Ty::Secret(inner) => (*inner, true),
            other => (other, false),
        }
    }

    /// A binary operator. With a `secret` operand the result is `secret`.
    fn bin(&mut self, op: BinOp, a: &Expr, b: &Expr, pos: Pos) -> R<K> {
        if matches!(op, BinOp::And | BinOp::Or) {
            let ta = self.check(a, &Ty::Bool)?;
            let tb = self.check(b, &Ty::Bool)?;
            return Ok((TKind::Bin(op, boxed(ta), boxed(tb)), Ty::Bool));
        }
        let (ta, tb) = (self.infer(a)?, self.infer(b)?);
        let (ia, sa) = self.strip_secret(&ta.ty);
        let (ib, sb) = self.strip_secret(&tb.ty);
        let sym = op.symbol();
        if self.st.unify(&ia, &ib).is_err() {
            let (x, y) = (self.show(&ta.ty), self.show(&tb.ty));
            return Err(Error::at(
                pos,
                format!("`{sym}` needs two operands of one type, found {x} and {y}"),
            ));
        }
        let (need, res) = match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                (Need::Num, ia.clone())
            }
            BinOp::Eq | BinOp::Ne => (Need::Eq, Ty::Bool),
            _ => (Need::Ord, Ty::Bool),
        };
        self.needs.push((need, ia, pos, format!("`{sym}`")));
        let ty = if sa || sb { Ty::secret(res) } else { res };
        Ok((TKind::Bin(op, boxed(ta), boxed(tb)), ty))
    }

    fn un(&mut self, op: UnOp, a: &Expr, pos: Pos) -> R<K> {
        let ta = self.infer(a)?;
        let (inner, _) = self.strip_secret(&ta.ty);
        match op {
            UnOp::Neg => self.needs.push((Need::Neg, inner, pos, "`-`".to_string())),
            UnOp::Not => {
                if self.st.unify(&inner, &Ty::Bool).is_err() {
                    let shown = self.show(&ta.ty);
                    return Err(Error::at(pos, format!("`!` needs a Bool, found {shown}")));
                }
            }
        }
        let ty = ta.ty.clone();
        Ok((TKind::Un(op, boxed(ta)), ty))
    }

    fn if_(&mut self, c: &Expr, t: &Expr, f: Option<&Expr>, want: Option<&Ty>) -> R<K> {
        let tc = self.check(c, &Ty::Bool)?;
        let Some(f) = f else {
            let tt = self.check(t, &Ty::unit())?;
            return Ok((TKind::If(boxed(tc), boxed(tt), None), Ty::unit()));
        };
        let (tt, ty) = match want {
            Some(w) => (self.check(t, w)?, w.clone()),
            None => {
                let tt = self.infer(t)?;
                let ty = tt.ty.clone();
                (tt, ty)
            }
        };
        let tf = self.check(f, &ty)?;
        Ok((TKind::If(boxed(tc), boxed(tt), Some(boxed(tf))), ty))
    }

    fn match_(&mut self, s: &Expr, arms: &[Arm], want: Option<&Ty>) -> R<K> {
        let ts = self.infer(s)?;
        let mut ty = want.cloned();
        let mut out = Vec::new();
        for arm in arms {
            let mark = self.locals.len();
            let pat = self.match_pattern(&arm.pat, &ts.ty, arm.body.pos)?;
            let body = match &ty {
                Some(t) => self.check(&arm.body, t)?,
                None => {
                    let body = self.infer(&arm.body)?;
                    ty = Some(body.ty.clone());
                    body
                }
            };
            self.locals.truncate(mark);
            out.push(TArm { pat, body });
        }
        // The grammar gives a `match` at least one arm.
        let ty = ty.unwrap_or_else(Ty::unit);
        Ok((TKind::Match(boxed(ts), out), ty))
    }

    fn fun(&mut self, params: &[String], body: &Expr, want: Option<&Ty>, pos: Pos) -> R<K> {
        let named: Vec<&String> = params.iter().filter(|p| *p != "_").collect();
        if let Some(i) = (1..named.len()).find(|&i| named[..i].contains(&named[i])) {
            return Err(Error::at(
                pos,
                format!("parameter `{}` is repeated", named[i]),
            ));
        }
        let expected = match want.map(|w| self.st.shallow(w)) {
            Some(Ty::Fn(p, r)) if p.len() == params.len() => Some((p, *r)),
            _ => None,
        };
        let (ptys, ret) = match expected {
            Some((p, r)) => (p, Some(r)),
            None => (params.iter().map(|_| self.st.fresh()).collect(), None),
        };
        let mark = self.locals.len();
        self.lambda_depth += 1;
        for (name, ty) in params.iter().zip(&ptys) {
            if name != "_" {
                self.bind(name, ty.clone(), false);
            }
        }
        let tb = match &ret {
            Some(r) => self.check(body, r)?,
            None => self.infer(body)?,
        };
        self.lambda_depth -= 1;
        self.locals.truncate(mark);
        let ret = ret.unwrap_or_else(|| tb.ty.clone());
        let ty = Ty::Fn(ptys.clone(), Box::new(ret));
        let params = params.iter().cloned().zip(ptys).collect();
        Ok((TKind::Fun(params, boxed(tb)), ty))
    }

    /// `e.name`: a record field, or `len` of a vector or a string.
    fn field(&mut self, inner: &Expr, name: &str, pos: Pos) -> R<K> {
        let te = self.infer(inner)?;
        let env = self.env;
        match self.st.shallow(&te.ty) {
            Ty::Vec(..) | Ty::Str if name == "len" => Ok((TKind::Len(boxed(te)), Ty::Nat)),
            Ty::Var(_) => Err(Error::at(
                pos,
                format!("the type of this must be known before `.{name}`; add an annotation"),
            )),
            Ty::Named(ty_name, targs) => {
                let def = &env.types[&ty_name];
                let found = match &def.body {
                    TypeDefBody::Record(fields) => fields.iter().position(|(n, _)| n == name),
                    TypeDefBody::Variants(_) => None,
                };
                let (Some(i), TypeDefBody::Record(fields)) = (found, &def.body) else {
                    return Err(self.no_field(&te.ty, name, pos));
                };
                let by_name = args_by_name(&def.params, &targs);
                let ty = fields[i].1.subst(&by_name, &HashMap::new());
                Ok((TKind::Field(boxed(te), i as u32), ty))
            }
            _ => Err(self.no_field(&te.ty, name, pos)),
        }
    }

    fn no_field(&self, ty: &Ty, name: &str, pos: Pos) -> Error {
        let shown = self.show(ty);
        Error::at(pos, format!("type {shown} has no field `{name}`"))
    }

    fn proj(&mut self, inner: &Expr, i: u32, pos: Pos) -> R<K> {
        let te = self.infer(inner)?;
        match self.st.shallow(&te.ty) {
            Ty::Tuple(items) => match items.get(i as usize) {
                Some(ty) => Ok((TKind::Proj(boxed(te), i), ty.clone())),
                None => Err(Error::at(
                    pos,
                    format!("a tuple of {} has no component {i}", items.len()),
                )),
            },
            Ty::Var(_) => Err(Error::at(
                pos,
                format!("the type of this must be known before `.{i}`; add an annotation"),
            )),
            _ => {
                let shown = self.show(&te.ty);
                Err(Error::at(pos, format!("type {shown} is not a tuple")))
            }
        }
    }

    fn index(&mut self, xs: &Expr, i: &Expr, pos: Pos) -> R<K> {
        let txs = self.infer(xs)?;
        let not_vec = |fx: &Self| {
            let shown = fx.show(&txs.ty);
            Error::at(pos, format!("type {shown} cannot be indexed"))
        };
        let elem = match self.st.shallow(&txs.ty) {
            Ty::Vec(elem, _) => *elem,
            Ty::Var(_) => {
                let elem = self.st.fresh();
                let shape = Ty::Vec(Box::new(elem.clone()), self.st.fresh_size());
                self.st.unify(&txs.ty, &shape).map_err(|_| not_vec(self))?;
                elem
            }
            _ => return Err(not_vec(self)),
        };
        let ti = self.check(i, &Ty::Nat)?;
        Ok((TKind::Index(boxed(txs), boxed(ti)), elem))
    }

    /// `e?`: the value inside, or return the error or absence at once.
    fn try_(&mut self, inner: &Expr, pos: Pos) -> R<K> {
        if self.lambda_depth > 0 || self.contract {
            return Err(Error::at(
                pos,
                "`?` cannot be used inside a `fun` or a contract",
            ));
        }
        let te = self.infer(inner)?;
        let named = |name: &str, args: Vec<Ty>| Ty::Named(name.to_string(), args);
        let (ok, family) = match self.st.shallow(&te.ty) {
            Ty::Named(n, a) if n == "Option" => {
                (a[0].clone(), named("Option", vec![self.st.fresh()]))
            }
            Ty::Named(n, a) if n == "Result" => {
                let family = named("Result", vec![self.st.fresh(), a[1].clone()]);
                (a[0].clone(), family)
            }
            _ => {
                let shown = self.show(&te.ty);
                return Err(Error::at(
                    pos,
                    format!("`?` needs an Option or a Result, found {shown}"),
                ));
            }
        };
        let ret = self.ret.clone();
        if self.st.unify(&ret, &family).is_err() {
            let (shown, ret) = (self.show(&te.ty), self.show(&ret));
            return Err(Error::at(
                pos,
                format!("`?` on {shown} cannot return from a function whose result is {ret}"),
            ));
        }
        Ok((TKind::Try(boxed(te)), ok))
    }

    fn tuple(&mut self, items: &[Expr], want: Option<&Ty>) -> R<K> {
        let wants = match want.map(|w| self.st.shallow(w)) {
            Some(Ty::Tuple(ws)) if ws.len() == items.len() => Some(ws),
            _ => None,
        };
        let mut out = Vec::new();
        for (i, item) in items.iter().enumerate() {
            out.push(match &wants {
                Some(ws) => self.check(item, &ws[i])?,
                None => self.infer(item)?,
            });
        }
        let tys = wants.unwrap_or_else(|| out.iter().map(|t| t.ty.clone()).collect());
        Ok((TKind::Tuple(out), Ty::Tuple(tys)))
    }

    fn list(&mut self, items: &[Expr], want: Option<&Ty>) -> R<K> {
        let wanted = match want.map(|w| self.st.shallow(w)) {
            Some(Ty::Vec(elem, _)) => Some(*elem),
            _ => None,
        };
        let mut out = Vec::new();
        let elem = match wanted {
            // The expected element type reaches every item.
            Some(elem) => {
                for item in items {
                    out.push(self.check(item, &elem)?);
                }
                elem
            }
            None => self.list_alone(items, &mut out)?,
        };
        let ty = Ty::Vec(Box::new(elem), Size::Const(items.len() as u64));
        Ok((TKind::List(out), ty))
    }

    /// The items of a list whose type nothing around it gives, and the
    /// type of its elements: that of the first secret item, or else of
    /// the first item. So one secret item makes the others secret too,
    /// wherever in the list it stands.
    fn list_alone(&mut self, items: &[Expr], out: &mut Vec<TExpr>) -> R<Ty> {
        for item in items {
            out.push(self.infer(item)?);
        }
        let is_secret = |t: &&TExpr| matches!(self.st.shallow(&t.ty), Ty::Secret(_));
        let elem = match out.iter().find(is_secret).or(out.first()) {
            Some(lead) => lead.ty.clone(),
            None => self.st.fresh(),
        };
        for item in out.iter() {
            self.coerce(&item.ty, &elem, item.pos)?;
        }
        Ok(elem)
    }

    /// The record type of a literal: the expected one if it is a record
    /// type, or else the one with exactly these field names.
    fn record_type(
        &self,
        fields: &[(String, Expr)],
        wanted: Option<&String>,
        pos: Pos,
    ) -> R<RecordType<'a>> {
        let env = self.env;
        let mut found = Vec::new();
        for (name, def) in &env.types {
            let TypeDefBody::Record(decl) = &def.body else {
                continue;
            };
            if wanted == Some(name) {
                return Ok((name, def, decl));
            }
            let same = decl.len() == fields.len()
                && decl.iter().all(|(n, _)| fields.iter().any(|(m, _)| m == n));
            if same {
                found.push((name, def, decl));
            }
        }
        if let [one] = found[..] {
            return Ok(one);
        }
        let msg = if found.is_empty() {
            "no record type has exactly these fields".to_string()
        } else {
            let names: Vec<&str> = found.iter().map(|f| f.0.as_str()).collect();
            format!(
                "more than one record type has these fields ({}); add an annotation",
                names.join(", ")
            )
        };
        Err(Error::at(pos, msg))
    }

    /// A record literal. Its type is the expected record type, or else
    /// the one record type with exactly these field names.
    fn record(&mut self, fields: &[(String, Expr)], want: Option<&Ty>, pos: Pos) -> R<K> {
        let wanted = match want.map(|w| self.st.shallow(w)) {
            Some(Ty::Named(n, _)) => Some(n),
            _ => None,
        };
        let (name, def, decl) = self.record_type(fields, wanted.as_ref(), pos)?;
        let targs: Vec<Ty> = def.params.iter().map(|_| self.st.fresh()).collect();
        let ty = Ty::Named(name.clone(), targs.clone());
        if let Some(w) = want {
            if wanted.as_ref() == Some(name) {
                self.coerce(&ty, w, pos)?;
            }
        }
        let by_name = args_by_name(&def.params, &targs);
        let mut out: Vec<(u32, TExpr)> = Vec::new();
        for (field, value) in fields {
            let Some(i) = decl.iter().position(|(n, _)| n == field) else {
                return Err(Error::at(pos, format!("`{name}` has no field `{field}`")));
            };
            if out.iter().any(|(j, _)| *j == i as u32) {
                return Err(Error::at(pos, format!("field `{field}` is written twice")));
            }
            let want = decl[i].1.subst(&by_name, &HashMap::new());
            out.push((i as u32, self.check(value, &want)?));
        }
        if let Some((missing, _)) = decl
            .iter()
            .enumerate()
            .find(|(i, _)| !out.iter().any(|(j, _)| *j == *i as u32))
        {
            let missing = &decl[missing].0;
            return Err(Error::at(
                pos,
                format!("field `{missing}` of `{name}` is missing"),
            ));
        }
        Ok((TKind::Record(out), ty))
    }
}
