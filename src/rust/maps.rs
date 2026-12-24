//! Writes `map`, `fold` and `sum` over functions known by name as plain
//! loops: see `fusion` for which.

use super::{own, read, Emit, R};
use crate::ir::{Func, Op, Reg};

/// Keeps which calls are in progress: a call that faults does not put it
/// back.
const AT: &str = "let at = (rt.depth, rt.regs); ";

/// What `call` gives, for one `x` of `xs`. The interpreter gives all of `xs`
/// to the functions `before` it first. So if this one faults, they see the
/// other elements before that is told, and a fault of theirs is told instead.
/// They are pure: that they run on some a second time does not show.
fn after(before: &[String], call: &str) -> String {
    let mut again = String::new();
    for n in 0..before.len() {
        let mut from = "x.clone()";
        again += "for x in xs.iter() { ";
        for f in &before[..n] {
            again += &format!("let mid = {f}(rt, {from})?; ");
            from = "mid";
        }
        again += &format!("{}(rt, {from})?; }} ", before[n]);
    }
    format!("match {call} {{ Ok(mid) => mid, Err(e) => {{ (rt.depth, rt.regs) = at; {again}return Err(e); }} }}")
}

impl<'m> Emit<'m> {
    /// Calls of the functions in `chain` for one `x` of `xs`, each on what
    /// the last one gave; `mid` is what the last of them gives.
    fn steps(&self, chain: &[String]) -> R<String> {
        let fns = self.called(chain)?;
        let mut steps = String::new();
        for (n, f) in fns.iter().enumerate() {
            let call = match n {
                0 => format!("{f}(rt, x.clone())?"),
                _ => after(&fns[..n], &format!("{f}(rt, mid)")),
            };
            steps += &format!("let mid = {call}; ");
        }
        Ok(steps)
    }

    fn called(&self, chain: &[String]) -> R<Vec<String>> {
        let one = |name: &String| Ok(format!("f{}", self.fn_at(name)?));
        chain.iter().map(one).collect()
    }

    fn sum_of_map(&self, f: &Func, xs: Reg) -> R<Option<String>> {
        let Some((chain, xs)) = self.plan.fused_maps.get(&xs) else {
            return Ok(None);
        };
        let xs = read(f, *xs)?;
        let body = match &chain[..] {
            [one] => format!("t += f{}(rt, x.clone())?;", self.fn_at(one)?),
            _ => format!("{}t += mid;", self.steps(chain)?),
        };
        let at = if chain.len() > 1 { AT } else { "" };
        Ok(Some(format!(
            "{{ {at}let xs = {xs}; let mut t = 0.0f64; for x in xs.iter() {{ {body} }} t }}"
        )))
    }

    fn fold_by_name(&self, f: &Func, g: Reg, init: Reg, xs: Reg) -> R<Option<String>> {
        let Some(name) = self.plan.fn_refs.get(&g) else {
            return Ok(None);
        };
        let at = self.fn_at(name)?;
        let init = own(f, &self.taken, init)?;
        Ok(Some(
            if let Some((chain, xs)) = self.plan.fused_maps.get(&xs) {
                let (xs, steps) = (read(f, *xs)?, self.steps(chain)?);
                let next = after(&self.called(chain)?, &format!("f{at}(rt, acc, mid)"));
                format!("{{ {AT}let xs = {xs}; let mut acc = {init}; for x in xs.iter() {{ {steps}acc = {next}; }} acc }}")
            } else {
                let xs = read(f, xs)?;
                format!("{{ let mut acc = {init}; let xs = {xs}; for x in xs.iter() {{ acc = f{at}(rt, acc, x.clone())?; }} acc }}")
            },
        ))
    }

    fn map_by_name(&self, f: &Func, g: Reg, xs: Reg) -> R<Option<String>> {
        let Some(name) = self.plan.fn_refs.get(&g) else {
            return Ok(None);
        };
        let at = self.fn_at(name)?;
        let (xs, held, steps, next) = match self.plan.fused_maps.get(&xs) {
            Some((chain, xs)) => {
                let next = after(&self.called(chain)?, &format!("f{at}(rt, mid)"));
                (*xs, AT, self.steps(chain)?, next)
            }
            None => (xs, "", String::new(), format!("f{at}(rt, x.clone())?")),
        };
        let xs = read(f, xs)?;
        Ok(Some(format!(
            "{{ {held}let xs = {xs}; let mut out = Vec::with_capacity(xs.len()); for x in xs.iter() {{ {steps}out.push({next}); }} Rc::new(out) }}"
        )))
    }

    /// The value of `op` if it is such a built-in.
    pub(super) fn direct(&self, f: &Func, op: &Op) -> R<Option<(Reg, String)>> {
        let Op::Prim(d, name, args) = op else {
            return Ok(None);
        };
        let value = match (name.as_str(), &args[..]) {
            // Written with the `sum` or `fold` that reads it: no vector.
            ("map", _) if self.plan.skip_map_dsts.contains(d) => {
                Some("Rc::new(Vec::new())".to_string())
            }
            ("sum", [xs]) => self.sum_of_map(f, *xs)?,
            ("fold", [g, init, xs]) => self.fold_by_name(f, *g, *init, *xs)?,
            ("map", [g, xs]) => self.map_by_name(f, *g, *xs)?,
            _ => None,
        };
        Ok(value.map(|v| (*d, v)))
    }
}
