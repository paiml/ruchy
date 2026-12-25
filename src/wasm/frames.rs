//! The registers of the calls in progress.
//!
//! The interpreter ends a program whose calls in progress hold more than
//! `MAX_STACK_REGISTERS` registers. A module has to count them only if it can
//! get there: with so few registers in a function that `MAX_CALL_DEPTH` comes
//! first, or with no function that calls itself, nothing is written.

use crate::ir::{Func, Op, Reg};
use crate::ordered::Set;
use crate::types::Ty;
use crate::vm::{MAX_CALL_DEPTH, MAX_STACK_REGISTERS};
use std::collections::HashMap;

/// Whether the calls in progress of these functions can hold more registers
/// than the interpreter allows.
pub(super) fn counted(fns: &[&Func]) -> bool {
    let by_name: HashMap<&str, &Func> = fns.iter().map(|f| (f.name.as_str(), *f)).collect();
    let unknown = fns.iter().any(|f| takes_functions(f));
    // Each function that does not call itself is in progress once at most.
    let once: usize = fns.iter().map(|f| f.regs.len()).sum();
    let again = fns.iter().filter(|f| {
        let mut called = Vec::new();
        super::callees(f, &mut called);
        unknown || super::reachable(&by_name, &called).contains(f.name.as_str())
    });
    let most = again.map(|f| f.regs.len()).max().unwrap_or(0);
    once.saturating_add(most.saturating_mul(MAX_CALL_DEPTH)) > MAX_STACK_REGISTERS
}

/// Whether a function value comes to `f` from elsewhere, so that what it calls
/// is not among the functions it names.
fn takes_functions(f: &Func) -> bool {
    fn given(ops: &[Op], function: &dyn Fn(&Reg) -> bool) -> bool {
        ops.iter().any(|op| {
            let named = matches!(
                op,
                Op::FnRef(..) | Op::Closure(..) | Op::PrimRef(..) | Op::Move(..)
            );
            (!named && crate::verify::parts(op).0.iter().any(function))
                || (crate::rust::inner(op).into_iter()).any(|ops| given(ops, function))
        })
    }
    let function = |r: &Reg| matches!(f.regs.get(*r as usize), Some(Ty::Fn(..)));
    f.params.iter().any(function) || crate::rust::runs(f).any(|ops| given(ops, &function))
}

/// The names a module exports of itself.
pub(super) const OWN: [&str; 4] = ["memory", "__ruchy_fault", "__ruchy_depth", "__ruchy_heap"];

/// Refuses to export a function under a name the module has for itself: no
/// host takes a module with two exports of one name.
pub(super) fn exportable(names: &Set<&str>) -> Result<(), String> {
    match OWN.iter().find(|own| names.contains(*own)) {
        Some(name) => Err(format!(
            "direct WASM exports `{name}` of its own; give the function another name to export it"
        )),
        None => Ok(()),
    }
}
