//! Writes `map`, `fold` and `sum` over functions known by name as plain
//! loops: see `fusion` for which.

use super::{own, read, Emit, R};
use crate::ir::{Func, Op, Reg};

impl<'m> Emit<'m> {
    /// Calls of the functions in `chain`, each on what the last one gave.
    fn steps(&self, chain: &[String], first: &str) -> R<String> {
        let mut steps = String::new();
        let mut from = first;
        for name in chain {
            steps += &format!("let mid = f{}(rt, {from})?; ", self.fn_at(name)?);
            from = "mid";
        }
        Ok(steps)
    }

    fn sum_of_map(&self, f: &Func, xs: Reg) -> R<Option<String>> {
        let Some((chain, xs)) = self.plan.fused_maps.get(&xs) else {
            return Ok(None);
        };
        let xs = read(f, *xs)?;
        let body = match &chain[..] {
            [one] => format!("t += f{}(rt, x.clone())?;", self.fn_at(one)?),
            _ => format!(
                "let mid = x.clone(); {}t += mid;",
                self.steps(chain, "mid")?
            ),
        };
        Ok(Some(format!(
            "{{ let xs = {xs}; let mut t = 0.0f64; for x in xs.iter() {{ {body} }} t }}"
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
                let (xs, steps) = (read(f, *xs)?, self.steps(chain, "x.clone()")?);
                format!("{{ let xs = {xs}; let mut acc = {init}; for x in xs.iter() {{ {steps}acc = f{at}(rt, acc, mid)?; }} acc }}")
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
        let (xs, steps, item) = match self.plan.fused_maps.get(&xs) {
            Some((chain, xs)) => (*xs, self.steps(chain, "x.clone()")?, "mid"),
            None => (xs, String::new(), "x.clone()"),
        };
        let xs = read(f, xs)?;
        Ok(Some(format!(
            "{{ let xs = {xs}; let mut out = Vec::with_capacity(xs.len()); for x in xs.iter() {{ {steps}out.push(f{at}(rt, {item})?); }} Rc::new(out) }}"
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
