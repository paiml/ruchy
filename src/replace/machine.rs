//! Machine code for `ruchy replace --asm`.
//!
//! The code is not made here. It is in `lean/asm`, where Lean proves of its
//! bytes that they give what a Ruchy program gives. A definition that is
//! the same program gets a body that calls it, with a version in safe Rust
//! for every other processor.

use super::source::Found;
use crate::ir::Func;
use crate::types::{Size, Ty};
use std::fmt::Write as _;

/// The style of a body with machine code, as its mark names it.
pub(super) const STYLE: &str = "asm";
/// How much faster than safe Rust it must be, for one shape at least: it
/// takes an `unsafe`.
pub(super) const WIN: f64 = 1.15;
/// What a slice too short for it may pay for the test of its length, in
/// nanoseconds: about a call.
pub(super) const PRICE: f64 = 2.0;
/// How long the slices of the timings are: with and without elements left
/// over by a loop that takes 64 or 128 at a time.
pub(super) const LENGTHS: [usize; 6] = [31, 64, 127, 256, 1000, 16_384];

/// A processor the machine code is for, and from which length on it is
/// called: for shorter slices safe Rust was as fast or faster.
pub(super) type On<'a> = (&'a str, usize);

/// A program there is machine code for.
pub(super) struct Known {
    /// The program, and the name of the definition in it.
    program: &'static str,
    def: &'static str,
    /// The parameters: the names in the texts below, and their types.
    params: &'static [(&'static str, &'static str)],
    /// The parameters of the machine code, and what is given for them.
    takes: &'static str,
    given: &'static str,
    /// The slice whose length decides whether it is called.
    length: &'static str,
    codes: &'static [Code],
    /// The fastest versions in safe Rust we know, written by hand: a name
    /// and a body that gives a `usize`. They are compared with the
    /// interpreter as any body is, but nothing is proven about them.
    safe: &'static [(&'static str, &'static str)],
    /// The lengths around which one of the versions does something else.
    pub turns: &'static [f64],
}

/// The machine code for one kind of processor.
struct Code {
    /// As in `target_arch`, and for people.
    arch: &'static str,
    name: &'static str,
    /// The folder with the proof.
    proof: &'static str,
    /// The calling convention, by its name in Rust.
    abi: &'static str,
    /// Bytes in hexadecimal, or words of 32 bits.
    text: &'static str,
    /// What the processor must have beyond the least.
    features: &'static [&'static str],
}

static KNOWN: [Known; 1] = [Known {
    program: include_str!("../../lean/asm/count.ruchy"),
    def: "count",
    params: &[("xs", "&[u8]"), ("c", "u8")],
    takes: "xs: *const u8, len: usize, c: u8",
    given: "xs.as_ptr(), xs.len(), c",
    length: "xs",
    codes: &[
        Code {
            arch: "x86_64",
            name: "x86-64",
            proof: "lean/asm/x86_64",
            abi: "sysv64",
            text: include_str!("../../lean/asm/x86_64/count.bytes"),
            features: &["avx2", "bmi2", "popcnt"],
        },
        Code {
            arch: "aarch64",
            name: "arm64",
            proof: "lean/asm/arm64",
            abi: "C",
            text: include_str!("../../lean/asm/arm64/count.words"),
            features: &[],
        },
    ],
    safe: &[
        ("iter", include_str!("machine/count/iter.rs")),
        ("runs64", include_str!("machine/count/runs64.rs")),
        ("lanes128", include_str!("machine/count/lanes128.rs")),
        ("folded128", include_str!("machine/count/folded128.rs")),
        ("tiers", include_str!("machine/count/tiers.rs")),
    ],
    turns: &[16.0, 32.0, 64.0, 128.0, 256.0, 1024.0, 3968.0, 4032.0],
}];

/// The entry whose program is `f`, whatever the names in it.
pub(super) fn find(f: &Func, found: &Found) -> Result<&'static Known, String> {
    for known in &KNOWN {
        let module = super::module(known.program, known.def)?;
        let theirs = super::definition(&module, known.def)?;
        if !same(f, theirs) {
            continue;
        }
        if !found.features.is_empty() {
            return Err(
                "a function with `#[target_feature]` cannot have machine code: \
                        its safe version would lose them"
                    .into(),
            );
        }
        let types: Vec<String> = found.params.iter().map(|(_, ty)| ty.text()).collect();
        if !types
            .iter()
            .map(String::as_str)
            .eq(known.params.iter().map(|(_, ty)| *ty))
        {
            let want: Vec<&str> = known.params.iter().map(|(_, ty)| *ty).collect();
            return Err(format!(
                "the machine code for this definition takes ({}), and the function ({})",
                want.join(", "),
                types.join(", ")
            ));
        }
        return Ok(known);
    }
    let all: Vec<&str> = KNOWN.iter().map(|k| k.def).collect();
    Err(format!(
        "there is no proven machine code for this definition. There is for: {}, as in \
         lean/asm of github.com/paiml/ruchy",
        all.join(", ")
    ))
}

/// Whether two functions are one program, but for their names. A proof
/// about one holds for the other then.
fn same(a: &Func, b: &Func) -> bool {
    let body = |f: &Func| {
        let mut sizes = Vec::new();
        let regs: Vec<Ty> = f.regs.iter().map(|ty| unnamed(ty, &mut sizes)).collect();
        let ret = unnamed(&f.ret, &mut sizes);
        (regs, ret)
    };
    body(a) == body(b)
        && a.params == b.params
        && a.body == b.body
        && a.requires == b.requires
        && a.ensures == b.ensures
}

/// A type with its size names replaced by numbers, in their order.
fn unnamed(ty: &Ty, sizes: &mut Vec<String>) -> Ty {
    let Ty::Vec(item, size) = ty else {
        return ty.clone();
    };
    let item = Box::new(unnamed(item, sizes));
    let Size::Param(name) = size else {
        return Ty::Vec(item, size.clone());
    };
    let k = sizes.iter().position(|s| s == name).unwrap_or_else(|| {
        sizes.push(name.clone());
        sizes.len() - 1
    });
    Ty::Vec(item, Size::Param(k.to_string()))
}

impl Known {
    /// Whether there is code for the processor `arch`.
    pub fn has(&self, arch: &str) -> bool {
        self.codes.iter().any(|c| c.arch == arch)
    }

    /// The bodies in safe Rust, with their names.
    pub fn safe(&self, found: &Found) -> Vec<(&'static str, String)> {
        let all = self.safe.iter();
        all.map(|(name, text)| (*name, self.names(found) + &result(text, found)))
            .collect()
    }

    /// The parameters under the names the texts have for them.
    fn names(&self, found: &Found) -> String {
        let theirs: Vec<&str> = found.params.iter().map(|(name, _)| name.as_str()).collect();
        let ours: Vec<&str> = self.params.iter().map(|(name, _)| *name).collect();
        if ours == theirs {
            return String::new();
        }
        format!("let ({}) = ({});\n", ours.join(", "), theirs.join(", "))
    }

    /// The body that calls the machine code on the processors `on`, and
    /// has the body `safe` for all others and for short slices. Each way
    /// ends in one call, so the one for short slices has only a comparison
    /// more than `safe` alone.
    pub fn body(&self, on: &[On], safe: &str, found: &Found) -> Result<String, String> {
        let theirs = found.params.iter();
        let all: Vec<String> = theirs
            .map(|(n, ty)| format!("{n}: {}", ty.text()))
            .collect();
        let names: Vec<&str> = found.params.iter().map(|(n, _)| n.as_str()).collect();
        let (all, names, ret) = (all.join(", "), names.join(", "), found.ret.text());
        let [short, long, machine] = ["safe", "long", "code"].map(|name| free(name, found));
        let mut out = format!("#[inline(always)]\nfn {short}({all}) -> {ret} {{\n{safe}}}\n");
        for (code, from) in self.codes(on) {
            let naked = self.naked(code, &machine)?;
            let Code { arch, .. } = code;
            let call = format!("unsafe {{ {machine}({}) }}", self.given);
            let call = match found.ret.item {
                "usize" => call,
                _ => format!("let n = {call};\n{}", wider("n", found)),
            };
            let able: Vec<String> = code
                .features
                .iter()
                .map(|f| format!("std::arch::is_x86_feature_detected!({f:?})"))
                .collect();
            let test = match able.is_empty() {
                true => String::new(),
                false => format!(
                    "if !({}) {{\nreturn {short}({names});\n}}\n",
                    able.join("\n&& ")
                ),
            };
            let _ = write!(
                out,
                "#[cfg(all(target_arch = {arch:?}, target_pointer_width = \"64\", target_endian = \"little\", not(miri)))]
{{
{naked}#[inline(never)]
fn {long}({all}) -> {ret} {{
{test}{}// SAFETY: the code reads the slice and nothing else, writes only
// registers that a call may change, and this processor can run it.
{call}
}}
if {}.len() >= {from} {{
return {long}({names});
}}
}}
",
                self.names(found),
                self.length_of(found),
            );
        }
        Ok(format!("{out}{short}({names})\n"))
    }

    /// The parameter whose length decides, by its name in the function.
    fn length_of<'a>(&self, found: &'a Found) -> &'a str {
        let k = self
            .params
            .iter()
            .position(|(name, _)| *name == self.length);
        found.params[k.unwrap_or(0)].0.as_str()
    }

    /// The machine code for the processors `on`, always in one order.
    fn codes(&self, on: &[On]) -> Vec<(&Code, usize)> {
        let from = |c: &Code| on.iter().find(|(arch, _)| *arch == c.arch).map(|o| o.1);
        let all = self.codes.iter();
        all.filter_map(|c| from(c).map(|from| (c, from))).collect()
    }

    fn naked(&self, code: &Code, machine: &str) -> Result<String, String> {
        let bytes = code.bytes()?;
        let mut lines = String::new();
        for line in code.lines(&bytes) {
            let _ = writeln!(lines, "{line:?},");
        }
        Ok(format!(
            "// {} bytes of {} machine code. Lean proves that they give what the
// definition gives: {} in github.com/paiml/ruchy.
#[unsafe(naked)]
unsafe extern {:?} fn {machine}({}) -> usize {{
core::arch::naked_asm!(
{lines})
}}
",
            bytes.len(),
            code.name,
            code.proof,
            code.abi,
            self.takes,
        ))
    }

    /// The words of a mark after the style: the safe version, and for each
    /// processor the first half of the SHA-256 of the machine code and the
    /// length from which it is called.
    pub fn words(&self, on: &[On], safe: &str) -> Result<String, String> {
        let mut out = format!(" safe={safe}");
        for (code, from) in self.codes(on) {
            let _ = write!(out, " {}={}:{from}", code.arch, code.digest()?);
        }
        Ok(out)
    }

    /// The processors a mark names. Their machine code must be the one
    /// there is now.
    pub fn marked<'a>(&self, words: &[&'a str]) -> Result<Vec<On<'a>>, String> {
        let mut on = Vec::new();
        for (arch, rest) in words.iter().filter_map(|w| w.split_once('=')) {
            let Some(code) = self.codes.iter().find(|c| c.arch == arch) else {
                continue;
            };
            let (digest, from) = rest.split_once(':').unwrap_or((rest, ""));
            if code.digest()? != digest {
                return Err(format!(
                    "this version of ruchy has other machine code for {}: put the function back as it \
                     was and run `ruchy replace --asm` again",
                    code.name
                ));
            }
            let from = from.parse();
            on.push((arch, from.map_err(|_| "the mark names no length")?));
        }
        Ok(on)
    }

    /// What is said of the code on `arch`.
    pub fn about(&self, arch: &str) -> Result<String, String> {
        let code = self.codes.iter().find(|c| c.arch == arch);
        let code = code.ok_or_else(|| format!("no machine code for {arch}"))?;
        Ok(format!(
            "{} bytes for {}, proven in Lean: {}",
            code.bytes()?.len(),
            code.name,
            code.proof
        ))
    }
}

/// The safe version a mark names.
pub(super) fn safe_of<'a>(words: &[&'a str]) -> &'a str {
    let safe = words.iter().find_map(|w| w.strip_prefix("safe="));
    safe.unwrap_or("")
}

/// A name for a function in the body that no parameter has.
fn free(name: &str, found: &Found) -> String {
    let mut name = name.to_string();
    while found.params.iter().any(|(theirs, _)| *theirs == name) {
        name.push('_');
    }
    name
}

/// A body that gives a `usize`, in a function that may return a `u64`.
fn result(text: &str, found: &Found) -> String {
    let (lets, last) = text
        .trim_end()
        .rsplit_once('\n')
        .unwrap_or(("", text.trim_end()));
    let last = match last.contains(" + ") && found.ret.item != "usize" {
        true => wider(&format!("({last})"), found),
        false => wider(last, found),
    };
    format!("{lets}\n{last}\n").trim_start().to_string()
}

fn wider(value: &str, found: &Found) -> String {
    match found.ret.item {
        "usize" => value.to_string(),
        other => format!("{value} as {other}"),
    }
}

impl Code {
    /// The bytes in the order they have in memory.
    fn bytes(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        for word in self.text.split_whitespace() {
            let bad = |e| format!("{}: {word}: {e}", self.proof);
            match word.len() {
                2 => out.push(u8::from_str_radix(word, 16).map_err(bad)?),
                _ => out.extend(u32::from_str_radix(word, 16).map_err(bad)?.to_le_bytes()),
            }
        }
        Ok(out)
    }

    /// The lines of the assembler.
    fn lines(&self, bytes: &[u8]) -> Vec<String> {
        if self.arch == "x86_64" {
            let line = |row: &[u8]| {
                let all: Vec<String> = row.iter().map(|b| format!("0x{b:02x}")).collect();
                format!(".byte {}", all.join(","))
            };
            let start = std::iter::once(".balign 16".to_string());
            return start.chain(bytes.chunks(12).map(line)).collect();
        }
        let words: Vec<&str> = self.text.split_whitespace().collect();
        let line = |row: &[&str]| format!(".inst 0x{}", row.join(",0x"));
        words.chunks(5).map(line).collect()
    }

    fn digest(&self) -> Result<String, String> {
        Ok(crate::bake::hex_sha256(&self.bytes()?)[..16].to_string())
    }
}
