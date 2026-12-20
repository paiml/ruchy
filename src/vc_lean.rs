use super::*;
use std::fmt::Write;

/// The name of the theorem of place `goal` of function `func`, both
/// counted from 0.
pub fn name(func: usize, goal: usize) -> String {
    format!("ob_{func}_{goal}")
}

/// The Lean file of `module`: a theorem for each place that is stated,
/// each followed by a line that has Lean print what its proof rests on.
/// `found` is `oblige::all` of the module.
pub fn file(module: &Module, found: &[Obligation]) -> String {
    let mut text = format!(
        "-- The obligations of a ruchy program, for Lean {LEAN_VERSION}.\n\
         -- Each theorem is one place where the program could fault. A place\n\
         -- whose theorem `omega` proves cannot.\n"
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
                        "theorem {name}{lean} := by\n  omega\n#print axioms {name}\n"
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
pub(super) fn proved(printed: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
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
