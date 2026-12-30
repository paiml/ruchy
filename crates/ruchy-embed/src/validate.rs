//! Strict static validator for `total def` functions and slot effect policies.

use crate::effect::EffectSet;
use crate::syntax::{Expr, FnDecl, MatchArm, Pattern, Program, Stmt};
use crate::value::UnmeasuredReason;
use std::collections::{BTreeMap, BTreeSet};

/// Builtin / reserved host primitive effect table.
pub(crate) fn builtin_effect(name: &str) -> Option<EffectSet> {
    match name {
        "len" | "str_len" | "str_contains" | "str_starts_with" | "str_ends_with" | "str_concat"
        | "str_repeat" | "vec_len" | "vec_get" | "vec_push" | "map_get" | "map_has" | "abs"
        | "min" | "max" | "to_str" => Some(EffectSet::PURE),
        "print" | "read_file" | "write_file" | "append_file" | "remove_file" | "env_var"
        | "secret_file" | "secret_env" | "args" | "exit" => Some(EffectSet::IO),
        "exec" | "exec_ok" | "pipe" | "exec_timeout" => Some(EffectSet::EXEC),
        "tool" => Some(EffectSet::MCP),
        "lm_load_apr" | "lm_generate_verified" => Some(EffectSet::LM),
        _ => None,
    }
}

struct Validator<'a> {
    fn_map: BTreeMap<&'a str, &'a FnDecl>,
    host_effects: &'a BTreeMap<String, EffectSet>,
    visiting: BTreeSet<&'a str>,
    visited: BTreeSet<(&'a str, EffectSet)>,
}

/// Validates that `entry` is a `total def`, has an acyclic call graph of
/// `total def` functions with no `while` loops, has strictly pure contracts,
/// and only invokes effects permitted by `allowed_effects`.
pub(crate) fn validate_total(
    program: &Program,
    entry: &str,
    allowed_effects: EffectSet,
    host_effects: &BTreeMap<String, EffectSet>,
) -> Result<(), UnmeasuredReason> {
    let mut fn_map: BTreeMap<&str, &FnDecl> = BTreeMap::new();
    for f in &program.fns {
        if fn_map.insert(f.name.as_str(), f).is_some() {
            return Err(UnmeasuredReason::ParseError(format!(
                "duplicate function definition `{}`",
                f.name
            )));
        }
    }

    let Some(root) = fn_map.get(entry).copied() else {
        return Err(UnmeasuredReason::NonTotalCall(format!(
            "function `{entry}` not found"
        )));
    };
    if !root.total {
        return Err(UnmeasuredReason::NonTotalCall(format!(
            "`{entry}` is not declared `total def`"
        )));
    }

    let mut validator = Validator {
        fn_map,
        host_effects,
        visiting: BTreeSet::new(),
        visited: BTreeSet::new(),
    };
    validator.check_fn(root, allowed_effects)
}

impl<'a> Validator<'a> {
    fn check_fn(
        &mut self,
        decl: &'a FnDecl,
        allowed_effects: EffectSet,
    ) -> Result<(), UnmeasuredReason> {
        let name = decl.name.as_str();
        if self.visited.contains(&(name, allowed_effects)) {
            return Ok(());
        }
        if !decl.total {
            return Err(UnmeasuredReason::NonTotalCall(format!(
                "`{name}` is not declared `total def`"
            )));
        }
        if !self.visiting.insert(name) {
            return Err(UnmeasuredReason::NonTotalCall(format!(
                "recursive cycle involving `{name}` is forbidden in `total def`"
            )));
        }

        let mut locals: BTreeSet<String> = decl.params.iter().cloned().collect();
        let mut contract_callees: Vec<String> = Vec::new();
        self.scan_exprs(
            &decl.requires,
            name,
            EffectSet::PURE,
            &mut locals,
            &mut contract_callees,
        )?;
        let mut ensures_locals = locals.clone();
        ensures_locals.insert("result".to_owned());
        self.scan_exprs(
            &decl.ensures,
            name,
            EffectSet::PURE,
            &mut ensures_locals,
            &mut contract_callees,
        )?;
        self.check_callees(name, &contract_callees, EffectSet::PURE)?;

        let mut body_callees: Vec<String> = Vec::new();
        self.scan_expr(
            &decl.body,
            name,
            allowed_effects,
            &mut locals,
            &mut body_callees,
        )?;
        self.check_callees(name, &body_callees, allowed_effects)?;

        self.visiting.remove(name);
        self.visited.insert((name, allowed_effects));
        Ok(())
    }

    fn check_callees(
        &mut self,
        caller: &str,
        callees: &[String],
        allowed_effects: EffectSet,
    ) -> Result<(), UnmeasuredReason> {
        for callee in callees {
            let Some(target) = self.fn_map.get(callee.as_str()).copied() else {
                continue;
            };
            if self.visiting.contains(target.name.as_str()) {
                return Err(UnmeasuredReason::NonTotalCall(format!(
                    "recursive call from `{caller}` to `{callee}` is forbidden in `total def`"
                )));
            }
            if !target.total {
                return Err(UnmeasuredReason::NonTotalCall(format!(
                    "`{caller}` calls non-total function `{callee}`"
                )));
            }
            self.check_fn(target, allowed_effects)?;
        }
        Ok(())
    }

    fn check_effect(&self, name: &str, allowed_effects: EffectSet) -> Result<(), UnmeasuredReason> {
        let fx = self
            .host_effects
            .get(name)
            .copied()
            .or_else(|| builtin_effect(name));
        if let Some(fx) = fx {
            if !fx.within(allowed_effects) {
                return Err(UnmeasuredReason::EffectViolation(format!(
                    "`{name}` requires effect `{fx}`, allowed `{allowed_effects}`"
                )));
            }
        }
        Ok(())
    }

    fn scan_stmt(
        &self,
        stmt: &Stmt,
        fn_name: &str,
        allowed: EffectSet,
        locals: &mut BTreeSet<String>,
        callees: &mut Vec<String>,
    ) -> Result<(), UnmeasuredReason> {
        match stmt {
            Stmt::Let { name, value, .. } => {
                self.scan_expr(value, fn_name, allowed, locals, callees)?;
                locals.insert(name.clone());
                Ok(())
            }
            Stmt::Assign { value, .. } | Stmt::Expr(value) => {
                self.scan_expr(value, fn_name, allowed, locals, callees)
            }
            Stmt::For { var, lo, hi, body } => {
                self.scan_expr(lo, fn_name, allowed, locals, callees)?;
                self.scan_expr(hi, fn_name, allowed, locals, callees)?;
                let mut inner = locals.clone();
                inner.insert(var.clone());
                self.scan_stmts(body, fn_name, allowed, &mut inner, callees)
            }
            Stmt::While { .. } => Err(UnmeasuredReason::NonTotalCall(format!(
                "`{fn_name}` contains a `while` loop; `total def` permits only bounded `for` loops"
            ))),
        }
    }

    fn scan_stmts(
        &self,
        stmts: &[Stmt],
        fn_name: &str,
        allowed: EffectSet,
        locals: &mut BTreeSet<String>,
        callees: &mut Vec<String>,
    ) -> Result<(), UnmeasuredReason> {
        for s in stmts {
            self.scan_stmt(s, fn_name, allowed, locals, callees)?;
        }
        Ok(())
    }

    fn scan_exprs(
        &self,
        exprs: &[Expr],
        fn_name: &str,
        allowed: EffectSet,
        locals: &mut BTreeSet<String>,
        callees: &mut Vec<String>,
    ) -> Result<(), UnmeasuredReason> {
        for e in exprs {
            self.scan_expr(e, fn_name, allowed, locals, callees)?;
        }
        Ok(())
    }

    fn scan_match_arms(
        &self,
        arms: &[MatchArm],
        fn_name: &str,
        allowed: EffectSet,
        locals: &BTreeSet<String>,
        callees: &mut Vec<String>,
    ) -> Result<(), UnmeasuredReason> {
        for arm in arms {
            let mut inner = locals.clone();
            bind_pattern_names(&arm.pat, &mut inner);
            self.scan_expr(&arm.body, fn_name, allowed, &mut inner, callees)?;
        }
        Ok(())
    }

    fn scan_expr(
        &self,
        expr: &Expr,
        fn_name: &str,
        allowed: EffectSet,
        locals: &mut BTreeSet<String>,
        callees: &mut Vec<String>,
    ) -> Result<(), UnmeasuredReason> {
        match expr {
            Expr::Unit | Expr::Bool(_) | Expr::Int(_) | Expr::F64(_) | Expr::Str(_) => Ok(()),
            Expr::Var(name) => {
                if !locals.contains(name) {
                    self.check_effect(name, allowed)?;
                    callees.push(name.clone());
                }
                Ok(())
            }
            Expr::Call(name, args) => {
                self.check_effect(name, allowed)?;
                callees.push(name.clone());
                self.scan_exprs(args, fn_name, allowed, locals, callees)
            }
            Expr::Ctor(_, args) | Expr::List(args) => {
                self.scan_exprs(args, fn_name, allowed, locals, callees)
            }
            Expr::Record(fields) => {
                for (_, v) in fields {
                    self.scan_expr(v, fn_name, allowed, locals, callees)?;
                }
                Ok(())
            }
            Expr::Field(base, _) | Expr::Unary(_, base) => {
                self.scan_expr(base, fn_name, allowed, locals, callees)
            }
            Expr::Index(a, b) | Expr::Binary(_, a, b) => {
                self.scan_expr(a, fn_name, allowed, locals, callees)?;
                self.scan_expr(b, fn_name, allowed, locals, callees)
            }
            Expr::If {
                cond,
                then_branch,
                else_branch,
            } => {
                self.scan_expr(cond, fn_name, allowed, locals, callees)?;
                self.scan_expr(then_branch, fn_name, allowed, locals, callees)?;
                if let Some(eb) = else_branch {
                    self.scan_expr(eb, fn_name, allowed, locals, callees)?;
                }
                Ok(())
            }
            Expr::Match { scrutinee, arms } => {
                self.scan_expr(scrutinee, fn_name, allowed, locals, callees)?;
                self.scan_match_arms(arms, fn_name, allowed, locals, callees)
            }
            Expr::Block(stmts) => {
                let mut inner = locals.clone();
                self.scan_stmts(stmts, fn_name, allowed, &mut inner, callees)
            }
        }
    }
}

fn bind_pattern_names(pat: &Pattern, locals: &mut BTreeSet<String>) {
    match pat {
        Pattern::Var(name) => {
            locals.insert(name.clone());
        }
        Pattern::Variant(_, args) => {
            for a in args {
                bind_pattern_names(a, locals);
            }
        }
        Pattern::Wild | Pattern::Bool(_) | Pattern::Int(_) | Pattern::Str(_) => {}
    }
}
