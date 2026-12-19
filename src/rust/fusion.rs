//! Pure-pipeline fusion and zero-`dyn Fn` call-site analysis for Rust emission.
//!
//! Runs strictly BEFORE `verify_types -> oblige -> vc -> sites -> emit` when
//! transforming IR, and provides read-only analysis during `emit` so direct
//! `map(fn_ref, xs)`, `fold(fn_ref, init, xs)`, and `sum(map(fn_ref, xs))`
//! pipelines compile to tight loops with zero `Rc<dyn Fn>` boxing and zero
//! intermediate `Vec` allocation while preserving exact left-to-right IEEE-754
//! evaluation order.

use crate::ir::{Func, Op, Reg};
use std::collections::{HashMap, HashSet};

/// Analysis of a function body for direct `FnRef` specialization and
/// `sum(map(f, xs))` pure-pipeline fusion.
#[derive(Default)]
pub(crate) struct FusionPlan {
    /// Registers defined as a direct `Op::FnRef(reg, name)` (never overwritten).
    pub fn_refs: HashMap<Reg, String>,
    /// Registers defined as `Op::Prim(dst, "map", [f_reg, xs_reg])` whose ONLY
    /// consumer is `Op::Prim(sum_dst, "sum", [dst])` where `f_reg` is a known
    /// `FnRef`. Maps `dst -> (fn_name, xs_reg)` so `map` is skipped and `sum`
    /// emits a single fused accumulation loop.
    pub fused_maps: HashMap<Reg, (String, Reg)>,
    /// Registers that are consumed exclusively by a fused `sum(map(..))` and
    /// therefore should not allocate an intermediate `Vec`.
    pub skip_map_dsts: HashSet<Reg>,
}

/// Analyze a function body to find direct `FnRef` bindings and single-use
/// `sum(map(f, xs))` pure pipelines.
pub(crate) fn analyze(f: &Func) -> FusionPlan {
    let mut plan = FusionPlan::default();
    let mut def_count: HashMap<Reg, usize> = HashMap::new();
    let mut use_count: HashMap<Reg, usize> = HashMap::new();
    count_defs_uses(&f.body, &mut def_count, &mut use_count);

    // Collect single-definition FnRef registers (straight-line top-level).
    for op in &f.body {
        if let Op::FnRef(d, name) = op {
            if def_count.get(d).copied().unwrap_or(0) == 1 {
                plan.fn_refs.insert(*d, name.clone());
            }
        }
    }

    // Find straight-line `r_map = map(f, xs)` immediately or later consumed
    // ONLY by `r_sum = sum(r_map)` with no intervening mutation of `xs`.
    let mut pending_maps: HashMap<Reg, (String, Reg)> = HashMap::new();
    for op in &f.body {
        match op {
            Op::Prim(d, name, args) if name == "map" && args.len() == 2 => {
                if def_count.get(d).copied().unwrap_or(0) == 1
                    && use_count.get(d).copied().unwrap_or(0) == 1
                {
                    if let Some(fn_name) = plan.fn_refs.get(&args[0]) {
                        pending_maps.insert(*d, (fn_name.clone(), args[1]));
                    }
                }
            }
            Op::Prim(_, name, args) if name == "sum" && args.len() == 1 => {
                if let Some((fn_name, xs)) = pending_maps.remove(&args[0]) {
                    plan.skip_map_dsts.insert(args[0]);
                    plan.fused_maps.insert(args[0], (fn_name, xs));
                }
            }
            _ => {
                // If an op writes to a register that a pending map reads (`xs`),
                // invalidate that pending map so we never reorder across writes.
                let (dst, _) = crate::verify::parts(op);
                if let Some(w) = dst {
                    pending_maps.retain(|_, (_, xs)| *xs != w);
                }
            }
        }
    }

    plan
}

fn count_defs_uses(ops: &[Op], defs: &mut HashMap<Reg, usize>, uses: &mut HashMap<Reg, usize>) {
    for op in ops {
        let (dst, read) = crate::verify::parts(op);
        if let Some(d) = dst {
            *defs.entry(d).or_insert(0) += 1;
        }
        for r in read {
            *uses.entry(r).or_insert(0) += 1;
        }
        if let Op::For(v, _, _, _) = op {
            *defs.entry(*v).or_insert(0) += 1;
        }
        for sub in super::inner(op) {
            count_defs_uses(sub, defs, uses);
        }
    }
}

/// True if a function is a leaf function (makes no calls to any Ruchy function
/// or higher-order `map`/`fold`), so `rt.depth` and `rt.regs` need only be
/// range-checked without mutating `rt` on entry and exit.
pub(crate) fn is_leaf(f: &Func) -> bool {
    fn has_call(ops: &[Op]) -> bool {
        ops.iter().any(|op| match op {
            Op::Call(..) | Op::CallReg(..) => true,
            Op::Prim(_, name, _) if name == "map" || name == "fold" => true,
            _ => super::inner(op).into_iter().any(has_call),
        })
    }
    !has_call(&f.body)
}
