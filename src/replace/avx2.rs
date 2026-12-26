//! Bodies for `ruchy replace --avx2`: safe Rust that is compiled a second
//! time, with the vectors of 32 bytes of AVX2, and called so where the
//! processor has them. Every other processor gets it as it always was.

use super::machine::free;
use super::source::Found;
use super::{have, used, Bench, Way};
use crate::ir::Func;
use crate::types::{Size, Ty};

pub(super) const STYLE: &str = "avx2";
/// What stands before a function that is compiled for AVX2.
pub(super) const ENABLE: &str = "#[target_feature(enable = \"avx2\")]\n";
/// The same for a body with fused steps. `rustc` fuses none that the body
/// does not ask for, so no result has another rounding.
pub(super) const ENABLE_FMA: &str = "#[target_feature(enable = \"avx2,fma\")]\n";

/// Whether a body has a multiplication and addition in one step.
pub(super) fn fuses(body: &str) -> bool {
    body.contains("mul_add(")
}

/// A body as it is compiled for AVX2, and its style.
pub(super) struct Wide {
    pub style: &'static str,
    pub body: String,
}

/// The slice whose length decides: the first that has not the same length
/// in every call.
fn slice<'a>(func: &Func, found: &'a Found) -> Option<&'a str> {
    let mut all = func.params.iter().zip(&found.params);
    let any = |reg: u32| match &func.regs[reg as usize] {
        Ty::Vec(_, size) => !matches!(size, Size::Const(_)),
        _ => false,
    };
    all.find(|(reg, _)| any(**reg))
        .map(|(_, (name, _))| name.as_str())
}

/// Why the function cannot have such a body, or why it cannot be timed.
pub(super) fn refused(func: &Func, found: &Found) -> Result<(), String> {
    if !found.features.is_empty() {
        return Err(
            "a function with `#[target_feature]` is compiled for its processor already".into(),
        );
    }
    if slice(func, found).is_none() {
        return Err("`--avx2` is for a function that takes a slice of any length".into());
    }
    #[cfg(target_arch = "x86_64")]
    let has = std::arch::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    let has = false;
    match has {
        true => Ok(()),
        false => Err("this processor has no AVX2, so a body with it cannot be timed here".into()),
    }
}

/// The body that is `wide` for slices from `from` long on where the
/// processor has AVX2 (and FMA, for a body with fused steps), and `safe`
/// otherwise.
pub(super) fn body(safe: &str, wide: &str, from: usize, func: &Func, found: &Found) -> String {
    let (takes, names) = found.takes_and_names();
    let ret = found.ret.text();
    let [short, long] = ["safe", "wide"].map(|name| free(name, found, &[safe, wide]));
    let slice = slice(func, found).unwrap_or_default();
    let again = format!("{short}({names})\n");
    let (enable, fma, has) = match fuses(wide) {
        true => (
            ENABLE_FMA,
            " && std::arch::is_x86_feature_detected!(\"fma\")",
            "AVX2 and FMA",
        ),
        false => (ENABLE, "", "AVX2"),
    };
    let wide = if wide == safe { &again } else { wide };
    format!(
        "#[inline(always)]
fn {short}({takes}) -> {ret} {{
{safe}}}
#[cfg(target_arch = \"x86_64\")]
{{
{enable}fn {long}({takes}) -> {ret} {{
{wide}}}
if {slice}.len() >= {from} && std::arch::is_x86_feature_detected!(\"avx2\"){fma} {{
// SAFETY: this processor has {has}.
return unsafe {{ {long}({names}) }};
}}
}}
{again}"
    )
}

/// What a mark says: the style of the body for AVX2, and from which length
/// on it is called.
pub(super) fn marked<'a>(words: &[&'a str]) -> Result<(&'a str, usize), String> {
    let said = |name: &str| words.iter().find_map(|w| w.strip_prefix(name));
    let from = said("from=").and_then(|n| n.parse().ok());
    said("wide=")
        .zip(from)
        .ok_or_else(|| "the mark names no style for AVX2, or no length".into())
}

impl Bench<'_> {
    pub fn with_avx2(&self, wide: &Wide, safe: &Way, from: usize) -> Result<Way, String> {
        let body = body(&safe.body, &wide.body, from, self.func, self.found);
        let used = used(&have(&self.args.have)?, &body);
        let order = self.args.order();
        let words = format!(
            " safe={} wide={} from={from}{used}{order}",
            safe.style, wide.style
        );
        Way::new(STYLE, words, body, self.found, self.src, self.args)
    }
}
