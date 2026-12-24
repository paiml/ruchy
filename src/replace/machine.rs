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
    /// What the machine code and the bodies below give.
    gives: &'static str,
    /// An input of `n` elements to time it with, in Rust: `r` gives numbers
    /// drawn at random. `None`: each element is drawn by itself.
    pub usual: Option<&'static str>,
    /// The fastest versions in safe Rust we know, written by hand: a name
    /// and a body. They are compared with the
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

static KNOWN: [Known; 2] = [COUNT, PARSE];

const COUNT: Known = Known {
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
    gives: "usize",
    usual: None,
    safe: &[
        ("iter", include_str!("machine/count/iter.rs")),
        ("runs64", include_str!("machine/count/runs64.rs")),
        ("lanes128", include_str!("machine/count/lanes128.rs")),
        ("folded128", include_str!("machine/count/folded128.rs")),
        ("tiers", include_str!("machine/count/tiers.rs")),
    ],
    turns: &[16.0, 32.0, 64.0, 128.0, 256.0, 1024.0, 3968.0, 4032.0],
};

const PARSE: Known = Known {
    program: include_str!("../../lean/asm/parse.ruchy"),
    def: "parse",
    params: &[("xs", "&[u8]")],
    takes: "xs: *const u8, len: usize",
    given: "xs.as_ptr(), xs.len()",
    length: "xs",
    codes: &[Code {
        arch: "x86_64",
        name: "x86-64",
        proof: "lean/asm/x86_64",
        abi: "sysv64",
        text: include_str!("../../lean/asm/x86_64/parse_simple.bytes"),
        features: &["avx2"],
    }],
    gives: "u64",
    // Numbers of up to six digits, as in the text of `bench/r4`. Of bytes at
    // random most would be digits, and the numbers long.
    usual: Some(
        "let mut run = 0;
(vec_of(n, || {
    run = if run < 6 && r.below(7) > 0 { run + 1 } else { 0 };
    if run > 0 { 48 + r.below(10) as u8 } else { 44 }
}),)",
    ),
    safe: &[("rows512", include_str!("machine/parse/rows512.rs"))],
    turns: &[24.0, 32.0, 38.0, 64.0, 518.0, 550.0, 1030.0],
};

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

    /// The processors there is code for.
    pub fn processors(&self) -> String {
        let all: Vec<&str> = self.codes.iter().map(|c| c.name).collect();
        all.join(" and ")
    }

    /// The bodies in safe Rust, with their names.
    pub fn safe(&self, found: &Found) -> Vec<(&'static str, String)> {
        let all = self.safe.iter();
        let names = self.names(found);
        let body = |text: &str| match text.contains("fn ") && !names.is_empty() {
            // A function in the text may have the name of a parameter.
            true => format!("{names}{{\n{}}}\n", self.result(text, found)),
            false => names.clone() + &self.result(text, found),
        };
        all.map(|(name, text)| (*name, body(text))).collect()
    }

    /// The parameters under the names the texts have for them.
    fn names(&self, found: &Found) -> String {
        let theirs: Vec<&str> = found.params.iter().map(|(name, _)| name.as_str()).collect();
        let ours: Vec<&str> = self.params.iter().map(|(name, _)| *name).collect();
        if ours == theirs {
            return String::new();
        }
        match (&ours[..], &theirs[..]) {
            ([one], [other]) => format!("let {one} = {other};\n"),
            _ => format!("let ({}) = ({});\n", ours.join(", "), theirs.join(", ")),
        }
    }

    /// The body that calls the machine code on the processors `on`, and
    /// has the body `safe` for all others and for short slices. Each way
    /// ends in one call, so the one for short slices has only a comparison
    /// more than `safe` alone.
    pub fn body(&self, on: &[On], safe: &str, found: &Found) -> Result<String, String> {
        let (all, names) = found.takes_and_names();
        let ret = found.ret.text();
        let [short, long, machine] =
            ["safe", "long", "code"].map(|name| free(name, found, &[safe]));
        let mut out = format!("#[inline(always)]\nfn {short}({all}) -> {ret} {{\n{safe}}}\n");
        for (code, from) in self.codes(on) {
            let naked = self.naked(code, &machine)?;
            let Code { arch, .. } = code;
            let call = format!("unsafe {{ {machine}({}) }}", self.given);
            let call = match found.ret.item == self.gives {
                true => call,
                false => format!("let n = {call};\n{}", self.wider("n", found)),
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
unsafe extern {:?} fn {machine}({}) -> {} {{
core::arch::naked_asm!(
{lines})
}}
",
            bytes.len(),
            code.name,
            code.proof,
            code.abi,
            self.takes,
            self.gives,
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

    /// The body `text`, in a function that may return the other of `usize` and
    /// `u64`.
    fn result(&self, text: &str, found: &Found) -> String {
        let text = text.trim_end();
        let (lets, last) = text.rsplit_once('\n').unwrap_or(("", text));
        let last = match last.contains(" + ") && found.ret.item != self.gives {
            true => self.wider(&format!("({last})"), found),
            false => self.wider(last, found),
        };
        format!("{lets}\n{last}\n").trim_start().to_string()
    }

    fn wider(&self, value: &str, found: &Found) -> String {
        match found.ret.item {
            item if item == self.gives => value.to_string(),
            other => format!("{value} as {other}"),
        }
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

fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|w| w == word)
}

/// A name for a function in the body that no parameter has, and none of the
/// `bodies` in it: they may call one of that name in the file.
pub(super) fn free(name: &str, found: &Found, bodies: &[&str]) -> String {
    let mut name = name.to_string();
    while found.params.iter().any(|(theirs, _)| *theirs == name)
        || bodies.iter().any(|body| has_word(body, &name))
    {
        name.push('_');
    }
    name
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
