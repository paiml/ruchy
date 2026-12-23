//! Lean 4.15.0 contract proving for `Kind::Ensures` (at every `Op::Ret`)
//! and `Kind::Requires` (at every `Op::Call` for non-public, non-escaping callees).
//!
//! Each contract obligation emits a single Lean theorem named `ob_{f}_n{number}` —
//! matching `src/contract.rs::id` 1:1 so `.lean` and `.contract.yaml` stay in lockstep.

use super::{walk_body, Walk};
use crate::ir::{Func, Module, Op, Reg};
use crate::oblige::{Kind, Obligation, Status};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// One proof site: `(theorem_sig_for_single_site, forall_prop_for_multi_site)`.
pub(super) type SiteGoal = (String, String);

pub(super) struct ContractGoals {
    pub(super) ensures: Vec<Option<Vec<SiteGoal>>>,
    pub(super) req_calls: Vec<(String, Vec<Option<SiteGoal>>)>,
}

/// The functions with calls that no walk records, so that their `requires`
/// is not settled by the calls that are: `main`, a tool and an exported
/// function are called from outside, a function that is a value may be called
/// anywhere, and a call in a contract is left out by the walk of a body.
fn escaped_fns(module: &Module) -> BTreeSet<&str> {
    fn scan<'a>(ops: &'a [Op], contract: bool, out: &mut BTreeSet<&'a str>) {
        for op in ops {
            match op {
                Op::FnRef(_, name) | Op::Closure(_, name, _) => {
                    out.insert(name.as_str());
                }
                Op::Call(_, name, _) if contract => {
                    out.insert(name.as_str());
                }
                Op::If(_, t, e) => {
                    scan(t, contract, out);
                    scan(e, contract, out);
                }
                Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => scan(b, contract, out),
                _ => {}
            }
        }
    }
    let mut out = BTreeSet::new();
    for f in &module.fns {
        if f.name == "main" || f.tool || f.export {
            out.insert(f.name.as_str());
        }
        scan(&f.body, false, &mut out);
        for c in f.requires.iter().chain(&f.ensures) {
            scan(&c.ops, true, &mut out);
        }
    }
    out
}

pub(super) fn module_contract_goals(module: &Module) -> Vec<ContractGoals> {
    let fns: BTreeMap<String, &Func> = module.fns.iter().map(|f| (f.name.clone(), f)).collect();
    module
        .fns
        .iter()
        .map(|func| {
            let walk = walk_body(func, &module.types, &fns);
            ContractGoals {
                ensures: walk.ensures_checks,
                req_calls: walk.req_checks,
            }
        })
        .collect()
}

fn group_req_calls<'a>(
    module: &'a Module,
    all: &[ContractGoals],
) -> BTreeMap<&'a str, Vec<Vec<Option<SiteGoal>>>> {
    let mut by_callee: BTreeMap<&str, Vec<Vec<Option<SiteGoal>>>> = BTreeMap::new();
    for cg in all {
        for (callee, stmts) in &cg.req_calls {
            if let Some(f) = module.fns.iter().find(|f| f.name == *callee) {
                by_callee
                    .entry(f.name.as_str())
                    .or_default()
                    .push(stmts.clone());
            }
        }
    }
    by_callee
}

fn emit_combined_theorem(text: &mut String, label: &str, thm: &str, sites: &[SiteGoal]) {
    if sites.len() == 1 {
        let _ = write!(
            text,
            "\n-- {label}\ntheorem {thm}{} := by\n  omega\n#print axioms {thm}\n",
            sites[0].0
        );
    } else {
        let joined = sites
            .iter()
            .map(|(_, fp)| format!("({fp})"))
            .collect::<Vec<_>>()
            .join(" /\\\n    ");
        let _ = write!(
            text,
            "\n-- {label}\ntheorem {thm} :\n    {joined} := by\n  repeat' constructor\n  all_goals (intros; omega)\n#print axioms {thm}\n"
        );
    }
}

/// Returns the exact theorem IDs (`ob_{f}_n{number}`) that `vc::file` emits for contracts.
pub(super) fn contract_theorem_ids(module: &Module, found: &[Obligation]) -> BTreeSet<String> {
    let all = module_contract_goals(module);
    let by_callee = group_req_calls(module, &all);
    let escaped = escaped_fns(module);
    let mut ids = BTreeSet::new();
    let mut at = 0;
    for (f, (func, cg)) in module.fns.iter().zip(&all).enumerate() {
        let own = found[at..]
            .iter()
            .take_while(|o| o.func == func.name)
            .count();
        let slice = &found[at..at + own];
        let mut ens_idx = 0usize;
        let mut req_idx = 0usize;
        for ob in slice {
            match ob.kind {
                Kind::Ensures => {
                    if let Some(Some(stmts)) = cg.ensures.get(ens_idx) {
                        if !stmts.is_empty() {
                            ids.insert(format!("ob_{f}_n{}", ob.number));
                        }
                    }
                    ens_idx += 1;
                }
                Kind::Requires => {
                    if !escaped.contains(func.name.as_str()) {
                        if let Some(calls) = by_callee.get(func.name.as_str()) {
                            if !calls.is_empty()
                                && calls
                                    .iter()
                                    .all(|c| c.get(req_idx).and_then(|s| s.as_ref()).is_some())
                            {
                                ids.insert(format!("ob_{f}_n{}", ob.number));
                            }
                        }
                    }
                    req_idx += 1;
                }
                _ => {}
            }
        }
        at += own;
    }
    ids
}

/// Emits contract theorems for function `f` (in `found` order, before body theorems).
pub(super) fn emit_fn_contract_theorems(
    f: usize,
    func: &Func,
    cg: &ContractGoals,
    mine: &[Obligation],
    by_callee: &BTreeMap<&str, Vec<Vec<Option<SiteGoal>>>>,
    escaped: &BTreeSet<&str>,
    text: &mut String,
) {
    let mut ens_idx = 0usize;
    let mut req_idx = 0usize;
    for ob in mine {
        match ob.kind {
            Kind::Ensures => {
                if let Some(Some(stmts)) = cg.ensures.get(ens_idx) {
                    if !stmts.is_empty() {
                        let thm = format!("ob_{f}_n{}", ob.number);
                        let label = format!("{}: `ensures` {}", func.name, ens_idx + 1);
                        emit_combined_theorem(text, &label, &thm, stmts);
                    }
                }
                ens_idx += 1;
            }
            Kind::Requires => {
                if !escaped.contains(func.name.as_str()) {
                    if let Some(calls) = by_callee.get(func.name.as_str()) {
                        if !calls.is_empty() {
                            let sites: Option<Vec<SiteGoal>> = calls
                                .iter()
                                .map(|c| c.get(req_idx).and_then(|s| s.clone()))
                                .collect();
                            if let Some(sites) = sites {
                                let thm = format!("ob_{f}_n{}", ob.number);
                                let label = format!("{}: `requires` {}", func.name, req_idx + 1);
                                emit_combined_theorem(text, &label, &thm, &sites);
                            }
                        }
                    }
                }
                req_idx += 1;
            }
            _ => {}
        }
    }
}

pub(super) struct ContractCtx<'a> {
    pub(super) all: Vec<ContractGoals>,
    pub(super) by_callee: BTreeMap<&'a str, Vec<Vec<Option<SiteGoal>>>>,
    pub(super) escaped: BTreeSet<&'a str>,
}

pub(super) fn contract_ctx(module: &Module) -> ContractCtx<'_> {
    let all = module_contract_goals(module);
    let by_callee = group_req_calls(module, &all);
    let escaped = escaped_fns(module);
    ContractCtx {
        all,
        by_callee,
        escaped,
    }
}

pub(super) fn mark_contracts(module: &Module, found: &mut [Obligation], proved: &BTreeSet<String>) {
    let mut at = 0;
    for (f, func) in module.fns.iter().enumerate() {
        let own = found[at..]
            .iter()
            .take_while(|o| o.func == func.name)
            .count();
        for ob in &mut found[at..at + own] {
            if matches!(ob.kind, Kind::Ensures | Kind::Requires) {
                let thm = format!("ob_{f}_n{}", ob.number);
                if proved.contains(&thm) {
                    ob.status = Status::Proven;
                }
            }
        }
        at += own;
    }
}

impl Walk<'_> {
    fn format_site_goal(&self, goal: &super::Prop) -> SiteGoal {
        let sig = self.format_lean(goal);
        let mut vars = goal.vars.clone();
        let mut used = vec![false; self.facts.len()];
        loop {
            let before = vars.len();
            for (fact, used) in self.facts.iter().zip(&mut used) {
                if fact.vars.is_empty() || !fact.vars.is_disjoint(&vars) {
                    *used = true;
                    vars.extend(&fact.vars);
                }
            }
            if vars.len() == before {
                break;
            }
        }
        let mut fp = String::new();
        if !vars.is_empty() {
            let names: Vec<String> = vars.iter().map(|v| format!("v{v}")).collect();
            let _ = write!(fp, "∀ ({} : Int), ", names.join(" "));
        }
        for (fact, used) in self.facts.iter().zip(&used) {
            if *used {
                let _ = write!(fp, "{} → ", fact.text);
            }
        }
        fp.push_str(&goal.text);
        (sig, fp)
    }

    pub(super) fn record_ensures(&mut self, ret_reg: Reg) {
        if self.quiet || self.func.ensures.is_empty() || self.ensures_checks.is_empty() {
            return;
        }
        let saved_quiet = self.quiet;
        let saved_state = self.state.clone();
        let saved_facts = self.facts.clone();
        let saved_next = self.next;
        let saved_products = self.products.clone();
        self.quiet = true;
        if let Some(res_reg) = self.func.result {
            let rv = self.get(ret_reg);
            self.set(res_reg, rv);
        }
        for (idx, cond) in self.func.ensures.iter().enumerate() {
            self.ops(&cond.ops);
            if let super::Val::Bool(prop) = self.get(cond.holds) {
                let sg = self.format_site_goal(&prop);
                if let Some(v) = self.ensures_checks[idx].as_mut() {
                    v.push(sg);
                }
            } else {
                self.ensures_checks[idx] = None;
            }
        }
        self.quiet = saved_quiet;
        self.state = saved_state;
        self.facts = saved_facts;
        self.next = saved_next;
        self.products = saved_products;
    }

    pub(super) fn record_requires(&mut self, callee: &Func, args: &[Reg]) {
        if self.quiet || callee.requires.is_empty() || callee.params.len() != args.len() {
            return;
        }
        let empty_fns = BTreeMap::new();
        let mut sub = Walk {
            func: callee,
            types: self.types,
            fns: &empty_fns,
            state: vec![super::Val::Other; callee.regs.len()],
            facts: self.facts.clone(),
            next: self.next,
            goals: Vec::new(),
            quiet: true,
            sizes: BTreeMap::new(),
            products: self.products.clone(),
            ensures_checks: Vec::new(),
            req_checks: Vec::new(),
        };
        for (&p, &a) in callee.params.iter().zip(args) {
            let v = self.get(a);
            if matches!(v, super::Val::Other) {
                sub.unknown(p);
            } else {
                sub.set(p, v);
            }
        }
        let mut stmts = Vec::with_capacity(callee.requires.len());
        for cond in &callee.requires {
            sub.ops(&cond.ops);
            if let super::Val::Bool(prop) = sub.get(cond.holds) {
                stmts.push(Some(sub.format_site_goal(&prop)));
                sub.given(prop);
            } else {
                stmts.push(None);
            }
        }
        self.req_checks.push((callee.name.clone(), stmts));
    }
}
