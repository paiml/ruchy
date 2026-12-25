use super::*;
use crate::ordered::Set;
use std::fmt::Write;

/// How each file begins: `lean::split` goes by it.
pub const HEAD: &str = "-- The obligations of a ruchy program";

/// The name of the theorem of place `goal` of function `func`, both
/// counted from 0.
pub fn name(func: usize, goal: usize) -> String {
    format!("ob_{func}_{goal}")
}

/// How many results of wrapping arithmetic a theorem takes by their exact
/// value. An index needs few, and each one of the long chain of a hash is
/// more work for `omega`.
const WRAPPED: usize = 8;

/// Whether `fact` is such an exact value, as `Walk::wrapped` states it. No
/// other fact has a remainder in it.
fn wrapped(fact: &Prop) -> bool {
    fact.text.contains(" % ")
}

/// How a theorem is proven: at first without the facts `late`.
fn proof(late: &[usize]) -> String {
    if late.is_empty() {
        return "  omega\n".to_string();
    }
    let names: Vec<String> = late.iter().map(|n| format!("h{n}")).collect();
    let names = names.join(" ");
    format!("  first\n  | (clear {names}; omega)\n  | omega\n")
}

impl Walk<'_> {
    /// Which facts share an unknown with `vars`, directly or through another
    /// fact; `vars` gets the unknowns of those too. Of the `wrapped` ones only
    /// the last few: a theorem with fewer facts says no less.
    fn linked(&self, vars: &mut Set<u32>) -> Vec<bool> {
        let mut used = vec![false; self.facts.len()];
        let mut room = WRAPPED;
        loop {
            let before = vars.len();
            // From the last fact back: what a number was made of comes before it.
            for (fact, used) in self.facts.iter().zip(&mut used).rev() {
                let shares = fact.vars.is_empty() || !fact.vars.is_disjoint(vars);
                if !*used && shares && (room > 0 || !wrapped(fact)) {
                    room -= usize::from(wrapped(fact));
                    *used = true;
                    vars.extend(&fact.vars);
                }
            }
            if vars.len() == before {
                return used;
            }
        }
    }

    /// The unknowns `goal` names and every fact `linked` to them, with the
    /// unknowns of those. Each fact once.
    pub(super) fn near(&self, goal: &Prop) -> (Set<u32>, Vec<&Prop>) {
        let mut vars = goal.vars.clone();
        let used = self.linked(&mut vars);
        let held = self.facts.iter().zip(&used).filter(|(_, used)| **used);
        let mut seen = HashSet::new();
        let once = held.filter(|(fact, _)| seen.insert(fact.text.as_str()));
        (vars, once.map(|(fact, _)| fact).collect())
    }

    /// The binders and the statement of the theorem of `goal`.
    pub(super) fn format_lean(&self, goal: &Prop) -> String {
        let (vars, facts) = self.near(goal);
        let mut text = String::new();
        if !vars.is_empty() {
            let names: Vec<String> = vars.iter().map(|v| format!("v{v}")).collect();
            let _ = write!(text, " ({} : Int)", names.join(" "));
        }
        for (n, fact) in facts.iter().enumerate() {
            let _ = write!(text, "\n    (h{n} : {})", fact.text);
        }
        let _ = write!(text, " :\n    {}", goal.text);
        text
    }

    /// Whether `a op b` cannot be shown to fit from `lo` to `hi`, as one of the
    /// two can be any number from `lo` to `hi`: all that is known of it is that
    /// it is one of these, and the other does not name it. No theorem is stated
    /// then, as the search for a proof would go through all that is known of
    /// the other. The sum of a loop is like this in most programs.
    ///
    /// Such a sum or difference fits only if the other is always one number,
    /// and such a product only if it is 0 or 1. A proof is looked for where the
    /// program writes that number.
    pub(super) fn hopeless(&self, op: BinOp, a: &Term, b: &Term, lo: i128, hi: i128) -> bool {
        let any = |t: &Term, other: &Term| {
            let named = t
                .vars
                .iter()
                .next()
                .is_some_and(|v| t.text == format!("v{v}"));
            let range = within(t, lo, hi).text;
            named
                && t.vars.is_disjoint(&other.vars)
                && (self.facts.iter()).all(|f| f.vars.is_disjoint(&t.vars) || f.text == range)
        };
        let (first, second) = match op {
            BinOp::Add => (b.lit != Some(0), a.lit != Some(0)),
            BinOp::Sub => (b.lit != Some(0), a.lit != Some(lo + hi)),
            _ => {
                let grows = |t: &Term| t.lit.is_some_and(|n| n != 0 && n != 1);
                (grows(b), grows(a))
            }
        };
        (first && any(a, b)) || (second && any(b, a))
    }

    /// Which facts of the theorem of `goal` the proof leaves out at first.
    /// One that an earlier theorem states follows from the others where that
    /// one is proven, one that says "or" may double the work, and few places
    /// need the exact value of a number that wrapped.
    pub(super) fn late(&self, goal: &Prop) -> Vec<usize> {
        let costs = |fact: &Prop| fact.text.contains(r"\/") || wrapped(fact);
        let late = |fact: &Prop| self.stated.contains(&fact.text) || costs(fact);
        let facts = self.near(goal).1.into_iter().enumerate();
        facts.filter(|(_, f)| late(f)).map(|(n, _)| n).collect()
    }
}

/// The Lean file of `module`: a theorem for each place that is stated,
/// each followed by a line that has Lean print what its proof rests on.
/// `found` is `oblige::all` of the module.
pub fn file(module: &Module, found: &[Obligation]) -> String {
    let mut text = format!(
        "{}, for Lean {LEAN_VERSION}.\n\
         -- Each theorem is one place where the program could fault. A place\n\
         -- whose theorem `omega` proves cannot.\n",
        HEAD
    );
    let cctx = contract::contract_ctx(module);
    let mut rest = found;
    for (f, func) in module.fns.iter().enumerate() {
        let goals = goals_in_module(func, module);
        let own = rest.iter().take_while(|o| o.func == func.name).count();
        let (mine, after) = rest.split_at(own);
        rest = after;
        contract::emit_fn_contract_theorems(
            f,
            func,
            &cctx.all[f],
            mine,
            &cctx.by_callee,
            &cctx.escaped,
            &mut text,
        );
        let first = mine.len().saturating_sub(goals.len());
        for (g, goal) in goals.iter().enumerate() {
            let what = match mine.get(first + g) {
                Some(o) => o.to_string(),
                None => format!("{}: a place `prove` does not list", func.name),
            };
            // The status is what `prove` says, not part of the statement.
            let what = what
                .rsplit_once(": ")
                .map_or(what.as_str(), |(head, _)| head);
            let _ = write!(text, "\n-- {what}\n");
            match &goal.lean {
                Some(lean) => {
                    let name = name(f, g);
                    let _ = write!(
                        text,
                        "theorem {name}{lean} := by\n{}#print axioms {name}\n",
                        proof(&goal.late)
                    );
                }
                None => text.push_str("-- not stated\n"),
            }
        }
    }
    text
}

/// The theorems Lean proved, by name, from what it printed for `file`:
/// those it says rest on nothing or only on the axioms of its logic.
pub(super) fn proved(printed: &str) -> Set<String> {
    let mut names = Set::new();
    let mut rest = printed;
    while let Some(at) = rest.find('\'') {
        rest = &rest[at + 1..];
        let Some((name, after)) = rest.split_once('\'') else {
            break;
        };
        let after = after.trim_start();
        let sound = if after.starts_with("does not depend on any axioms") {
            true
        } else if let Some(list) = after.strip_prefix("depends on axioms: [") {
            list.split_once(']').is_some_and(|(axioms, _)| {
                axioms
                    .split(',')
                    .all(|axiom| AXIOMS.contains(&axiom.trim()))
            })
        } else {
            false
        };
        if sound {
            names.insert(name.to_string());
        }
    }
    names
}

/// Marks as proven each obligation of `found` whose theorem Lean
/// proved, going by what Lean `printed` for the file of `module`. If a
/// place the walk found is not the kind `found` lists there, nothing is
/// marked and the function is named.
pub fn mark(module: &Module, found: &mut [Obligation], printed: &str) -> Result<(), String> {
    let proved = proved(printed);
    let mut marks = Vec::new();
    let mut at = 0;
    for (f, func) in module.fns.iter().enumerate() {
        let goals = goals_in_module(func, module);
        let own = found[at..]
            .iter()
            .take_while(|o| o.func == func.name)
            .count();
        let Some(first) = own.checked_sub(goals.len()) else {
            return Err(func.name.clone());
        };
        for (g, goal) in goals.iter().enumerate() {
            let slot = at + first + g;
            if found[slot].kind != goal.kind {
                return Err(func.name.clone());
            }
            if goal.lean.is_some() && proved.contains(&name(f, g)) {
                marks.push(slot);
            }
        }
        at += own;
    }
    for slot in marks {
        found[slot].status = Status::Proven;
    }
    contract::mark_contracts(module, found, &proved);
    Ok(())
}
