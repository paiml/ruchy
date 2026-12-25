//! Finds one function in a Rust file: enough of Rust's syntax for its
//! signature and its body, and no more.

use crate::types::Ty;
use std::collections::HashSet;
use std::ops::Range;

#[cfg_attr(test, derive(Debug))]
pub(super) struct Found {
    /// From `pub`, `const` or `fn` to the `{`.
    pub head: Range<usize>,
    /// Where a parameter is `mut`, which no body of ours needs.
    pub muts: Vec<Range<usize>>,
    /// Between the braces.
    pub body: Range<usize>,
    pub params: Vec<(String, RustTy)>,
    pub ret: RustTy,
    /// The names in its `#[target_feature(enable = "…")]`.
    pub features: Vec<String>,
    /// Whether it can be called without `unsafe`.
    pub direct: bool,
    /// It is there only if some `cfg` holds.
    pub cfg: bool,
}

impl Found {
    /// The parameters with their types, for a function that has the same,
    /// and the names alone, for a call of it.
    pub fn takes_and_names(&self) -> (String, String) {
        let (mut takes, mut names) = (Vec::new(), Vec::new());
        for (name, ty) in &self.params {
            takes.push(format!("{name}: {}", ty.text()));
            names.push(name.as_str());
        }
        (takes.join(", "), names.join(", "))
    }

    /// The head as it stands before a body of ours.
    pub fn head(&self, src: &str) -> String {
        let (mut out, mut from) = (String::new(), self.head.start);
        for word in &self.muts {
            out += &src[from..word.start];
            from = word.end;
        }
        out + src[from..self.head.end].trim_end()
    }

    /// The attribute, for a function that its body calls.
    pub fn attributes(&self) -> String {
        if self.features.is_empty() {
            return String::new();
        }
        format!(
            "#[target_feature(enable = {:?})]\n",
            self.features.join(",")
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub(super) struct RustTy {
    pub item: &'static str,
    pub slice: bool,
}

/// What a function that builds a GPU kernel returns.
pub(super) const KERNEL: RustTy = RustTy {
    item: "PtxKernel",
    slice: false,
};

const SCALARS: [(&str, Ty); 9] = [
    ("f64", Ty::F64),
    ("f32", Ty::F32),
    ("i64", Ty::Int),
    ("u64", Ty::Nat),
    ("bool", Ty::Bool),
    ("u8", Ty::Nat),
    ("u16", Ty::Nat),
    ("u32", Ty::Nat),
    ("usize", Ty::Nat),
];

impl RustTy {
    fn parse(text: &str) -> Result<RustTy, String> {
        let tight: String = text.split_whitespace().collect();
        let item = tight.strip_prefix("&[").and_then(|t| t.strip_suffix(']'));
        let name = item.unwrap_or(&tight);
        let known = SCALARS.iter().find(|(n, _)| *n == name);
        known.map_or_else(
            || {
                Err(format!(
                    "the type `{}` is not one of f64, f32, i64, u64, u32, u16, u8, usize, bool, or a slice of them",
                    text.trim()
                ))
            },
            |(item, _)| {
                Ok(RustTy {
                    item,
                    slice: name.len() < tight.len(),
                })
            },
        )
    }

    /// The greatest value, where it is less than that of a `Nat`. A `usize`
    /// has 64 bits where `ruchy replace` measures.
    pub fn most(&self) -> Option<u64> {
        match self.item {
            "u8" => Some(u8::MAX.into()),
            "u16" => Some(u16::MAX.into()),
            "u32" => Some(u32::MAX.into()),
            _ => None,
        }
    }

    /// Whether a value of this type is a Ruchy value of type `ty`.
    pub fn is(&self, ty: &Ty) -> bool {
        let item = match (self.slice, ty) {
            (true, Ty::Vec(item, _)) => item,
            (false, ty) => ty,
            _ => return false,
        };
        SCALARS.iter().any(|(n, t)| *n == self.item && t == item)
    }

    pub fn text(&self) -> String {
        if self.slice {
            format!("&[{}]", self.item)
        } else {
            self.item.to_string()
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Piece {
    Comment,
    /// A string or a character.
    Literal,
    /// A name or a number; `1.5` is three pieces.
    Word,
    Sign,
}

/// The signs that are more than one byte, each before what it starts with.
const SIGNS: [&str; 24] = [
    "..=", "...", "<<=", ">>=", "&&", "||", "==", "!=", "<=", ">=", "->", "=>", "::", "..", "<<",
    ">>", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=",
];

/// The pieces of a Rust file, without the spaces between them.
pub(super) fn pieces(src: &str) -> Vec<(Piece, Range<usize>)> {
    let b = src.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let word = word_end(b, i);
        let (piece, end) = match literal_end(b, i).filter(|end| *end > i) {
            Some(end) if b[i] == b'/' => (Piece::Comment, end),
            Some(end) => (Piece::Literal, end),
            None if word > i + 1 || is_word(b[i]) => (Piece::Word, word),
            None => {
                let sign = SIGNS.iter().find(|s| b[i..].starts_with(s.as_bytes()));
                (Piece::Sign, i + sign.map_or(1, |s| s.len()))
            }
        };
        out.push((piece, i..end));
        i = end;
    }
    out
}

/// The file with every byte of a comment, a string or a character
/// replaced by a space, so that what is left is code. Same length.
pub(super) fn code(src: &str) -> Vec<u8> {
    let mut out = src.as_bytes().to_vec();
    for (piece, at) in pieces(src) {
        if matches!(piece, Piece::Comment | Piece::Literal) {
            for c in out[at].iter_mut().filter(|c| **c != b'\n') {
                *c = b' ';
            }
        }
    }
    out
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

/// The end of the word at `i`, or of the one byte there.
fn word_end(b: &[u8], i: usize) -> usize {
    let len = b[i..].iter().take_while(|c| is_word(**c)).count();
    i + len.max(1)
}

/// Where the comment or literal that starts at `i` ends.
fn literal_end(b: &[u8], i: usize) -> Option<usize> {
    let rest = &b[i..];
    if rest.starts_with(b"//") {
        let line = rest.iter().position(|c| *c == b'\n');
        return Some(i + line.unwrap_or(rest.len()));
    }
    if rest.starts_with(b"/*") {
        return Some(comment_end(b, i));
    }
    // b"…", r"…", br#"…"#, c"…" and the like.
    let prefix = rest.iter().take_while(|c| c.is_ascii_lowercase()).count();
    let raw = rest[..prefix].contains(&b'r');
    if prefix <= 2 && rest[..prefix].iter().all(|c| b"brc".contains(c)) {
        let hashes = rest[prefix..].iter().take_while(|c| **c == b'#').count();
        if rest.get(prefix + hashes) == Some(&b'"') && (raw || hashes == 0) {
            return Some(string_end(
                b,
                i + prefix + hashes + 1,
                raw.then_some(hashes),
            ));
        }
    }
    (rest[0] == b'\'').then(|| char_end(b, i))
}

/// Comments nest.
fn comment_end(b: &[u8], mut i: usize) -> usize {
    let mut depth = 0;
    while i < b.len() {
        if b[i..].starts_with(b"/*") {
            depth += 1;
            i += 2;
        } else if b[i..].starts_with(b"*/") {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    b.len()
}

/// The end of a string whose text starts at `i`; `raw` counts its `#`s.
fn string_end(b: &[u8], mut i: usize, raw: Option<usize>) -> usize {
    while i < b.len() {
        match (b[i], raw) {
            (b'\\', None) => i += 1,
            (b'"', None) => return i + 1,
            (b'"', Some(n)) => {
                let close = b[i + 1..].iter().take(n).filter(|c| **c == b'#').count();
                if close == n {
                    return i + 1 + n;
                }
            }
            _ => {}
        }
        i += 1;
    }
    b.len()
}

/// The end of a character literal, or `i` when it is a lifetime.
fn char_end(b: &[u8], i: usize) -> usize {
    if b.get(i + 1) == Some(&b'\\') {
        let close = b.iter().skip(i + 3).position(|c| *c == b'\'');
        return close.map_or(b.len(), |n| i + 4 + n);
    }
    let text = std::str::from_utf8(&b[i + 1..]).unwrap_or("");
    let len = text.chars().next().map_or(0, char::len_utf8);
    if b.get(i + 1 + len) == Some(&b'\'') {
        i + len + 2
    } else {
        i
    }
}

/// The place after the bracket that closes the one at `open`.
fn close(code: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (k, c) in code.iter().enumerate().skip(open) {
        depth += i32::from(b"([{".contains(c)) - i32::from(b")]}".contains(c));
        if depth == 0 {
            return Some(k + 1);
        }
    }
    None
}

/// The functions that stand by themselves in the file: name, and the
/// place of the `fn`.
fn functions(code: &[u8]) -> Vec<(String, usize)> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i < code.len() {
        if b"([{".contains(&code[i]) {
            i = close(code, i).unwrap_or(code.len());
            continue;
        }
        let end = word_end(code, i);
        if &code[i..end] == b"fn" {
            let gap = code[end..].iter().take_while(|c| c.is_ascii_whitespace());
            let start = end + gap.count();
            if start < code.len() && start > end {
                let name = &code[start..word_end(code, start)];
                out.push((String::from_utf8_lossy(name).into_owned(), i));
            }
        }
        i = end;
    }
    out
}

pub(super) fn find(src: &str, name: &str) -> Result<Found, String> {
    let code = code(src);
    let all = functions(&code);
    let mut here = all.iter().filter(|(n, _)| n == name);
    let (_, at) = here
        .next()
        .ok_or_else(|| format!("no function `{name}` that stands by itself in the file"))?;
    if here.next().is_some() {
        return Err(format!("the file has more than one function `{name}`"));
    }
    signature(src, &code, name, *at)
}

/// The function whose body holds the byte at `at`.
pub(super) fn around(src: &str, at: usize) -> Result<Found, String> {
    let code = code(src);
    for (name, start) in functions(&code) {
        if start < at {
            if let Ok(f) = signature(src, &code, &name, start) {
                if f.body.contains(&at) {
                    return Ok(f);
                }
            }
        }
    }
    Err("the mark is not in a function that stands by itself".into())
}

fn signature(src: &str, code: &[u8], name: &str, at: usize) -> Result<Found, String> {
    let bad = |what: &str| format!("`{name}` {what}");
    // What is before `fn` belongs to it back to the end of the last item
    // or attribute.
    let before = code[..at].iter().rposition(|c| b";}])".contains(c));
    let start = match before {
        Some(k) if code[k] == b')' => code[..k].iter().rposition(|c| b";}]".contains(c)),
        other => other,
    }
    .map_or(0, |k| k + 1);
    let words = String::from_utf8_lossy(&code[start..at]).into_owned();
    let is = |what: &str| words.split_whitespace().any(|w| w == what);
    if is("async") || is("extern") {
        return Err(bad("is `async` or `extern`"));
    }
    let head = start + words.len() - words.trim_start().len();
    let open = code[at..].iter().position(|c| b"(<{;".contains(c));
    let open = open.map(|k| at + k).filter(|k| code[*k] == b'(');
    let open = open.ok_or_else(|| bad("has type parameters or lifetimes"))?;
    let shut = close(code, open).ok_or_else(|| bad("has no end"))?;
    let brace = code[shut..].iter().position(|c| *c == b'{');
    let brace = shut + brace.ok_or_else(|| bad("has no body"))?;
    let end = close(code, brace).ok_or_else(|| bad("has no end"))?;
    let text = |r: Range<usize>| String::from_utf8_lossy(&code[r]).into_owned();
    let after = text(shut..brace);
    let ret = after.trim().strip_prefix("->");
    let ret = ret.ok_or_else(|| bad("returns nothing"))?;
    let mut params = Vec::new();
    for param in text(open + 1..shut - 1).split(',') {
        if param.trim().is_empty() {
            continue;
        }
        let (var, ty) = param.split_once(':').ok_or_else(|| bad("takes `self`"))?;
        let var = var.trim();
        let own = var.strip_prefix("mut");
        let own = own.filter(|name| name.starts_with(char::is_whitespace));
        let var = own.unwrap_or(var).trim();
        if var == "_" || word_end(var.as_bytes(), 0) != var.len() {
            return Err(bad(&format!(
                "has the parameter `{var}`, which is not a name"
            )));
        }
        params.push((var.to_string(), RustTy::parse(ty)?));
    }
    debug_assert!(src.is_char_boundary(head));
    // No type that is known has a `mut` in it.
    let (mut muts, mut k) = (Vec::new(), open + 1);
    while k < shut {
        let end = word_end(code, k).max(k + 1);
        if &code[k..end] == b"mut" {
            // A comment that follows is blank in `code`, and stays.
            muts.push(k..end + usize::from(src.as_bytes()[end] == b' '));
        }
        k = end;
    }
    let (features, cfg) = features(src, code, head).map_err(|what| bad(&what))?;
    Ok(Found {
        head: head..brace,
        muts,
        body: brace + 1..end - 1,
        params,
        ret: match ret.trim() == KERNEL.item {
            true => KERNEL,
            false => RustTy::parse(ret)?,
        },
        direct: features.is_empty() && !is("unsafe"),
        features,
        cfg,
    })
}

/// What the attributes before `head` enable, and whether one is a `cfg`.
fn features(src: &str, code: &[u8], head: usize) -> Result<(Vec<String>, bool), String> {
    let (mut out, mut end, mut cfg) = (Vec::new(), head, false);
    loop {
        let before = String::from_utf8_lossy(&code[..end]).trim_end().len();
        if before == 0 || code[before - 1] != b']' {
            return Ok((out, cfg));
        }
        let mut depth = 0i32;
        let open = code[..before].iter().rposition(|c| {
            depth += i32::from(*c == b']') - i32::from(*c == b'[');
            depth == 0
        });
        let Some(open) = open.filter(|k| *k > 0 && code[k - 1] == b'#') else {
            return Ok((out, cfg));
        };
        let text = &src[open + 1..before - 1];
        let mut all = pieces(text);
        all.retain(|(piece, _)| *piece != Piece::Comment);
        let is = |at: &Range<usize>| &text[at.clone()] == "target_feature";
        cfg |= all.iter().any(|(_, at)| &text[at.clone()] == "cfg");
        if all.first().is_some_and(|(_, at)| is(at)) {
            let texts = all.iter().filter(|(piece, _)| *piece == Piece::Literal);
            let names = texts
                .filter_map(|(_, at)| text[at.clone()].split('"').nth(1))
                .flat_map(|n| n.split(','))
                .map(|n| n.trim().to_string());
            out.extend(names.filter(|n| !n.is_empty()));
        } else if all.iter().any(|(_, at)| is(at)) {
            return Err("has a `target_feature` inside another attribute".to_string());
        }
        end = open - 1;
    }
}

/// The numbers written in a piece of code.
pub(super) fn numbers(code: &[u8]) -> Vec<f64> {
    literals(code).iter().filter_map(|t| number(t)).collect()
}

/// The whole numbers written in a piece of code, each as it is.
pub(super) fn wholes(code: &[u8]) -> Vec<i128> {
    literals(code).iter().filter_map(|t| whole(t)).collect()
}

/// `1_000u64`, `0x3e8` and `1000`: the same number.
fn whole(text: &str) -> Option<i128> {
    let (radix, digits) = match text.get(..2) {
        Some("0x") => (16, &text[2..]),
        Some("0o") => (8, &text[2..]),
        Some("0b") => (2, &text[2..]),
        _ => (10, text),
    };
    let end = digits.find(|c: char| !c.is_digit(radix));
    let (digits, rest) = digits.split_at(end.unwrap_or(digits.len()));
    let typed = rest.is_empty() || rest.starts_with(['i', 'u']);
    i128::from_str_radix(digits, radix).ok().filter(|_| typed)
}

/// `1.5e-3`, `2f64`, or a whole number.
fn number(text: &str) -> Option<f64> {
    if let Some(n) = whole(text) {
        return Some(n as f64);
    }
    let end = text.find(|c: char| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E'));
    let digits = &text[..end.unwrap_or(text.len())];
    digits.trim_end_matches('.').parse().ok()
}

fn literals(code: &[u8]) -> Vec<String> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i < code.len() {
        if !code[i].is_ascii_digit() {
            i = word_end(code, i);
            continue;
        }
        let mut end = i;
        while end < code.len() && number_byte(code, end) {
            end += 1;
        }
        out.push(String::from_utf8_lossy(&code[i..end]).replace('_', ""));
        i = end;
    }
    out
}

/// The values of the constants of the file that a piece of it names.
pub(super) fn constants(src: &str, body: Range<usize>) -> Vec<u8> {
    let all = pieces(src);
    let text = |k: usize| all.get(k).map_or("", |(_, at)| &src[at.clone()]);
    let named: HashSet<&str> = (0..all.len())
        .filter(|k| all[*k].0 == Piece::Word && body.contains(&all[*k].1.start))
        .map(text)
        .collect();
    let (code, mut out) = (code(src), Vec::new());
    for k in 0..all.len() {
        let name = k + 1 + usize::from(text(k + 1) == "mut");
        if matches!(text(k), "const" | "static") && named.contains(text(name)) {
            let value = (k..all.len()).find(|k| text(*k) == "=");
            // Not the `;` of `[0; 4]` or of a block.
            let mut open = 0;
            let end = value.and_then(|v| {
                (v..all.len()).find(|k| {
                    match text(*k) {
                        "(" | "[" | "{" => open += 1,
                        ")" | "]" | "}" => open -= 1,
                        _ => {}
                    }
                    open == 0 && text(*k) == ";"
                })
            });
            if let (Some(value), Some(end)) = (value, end) {
                out.push(b' ');
                out.extend(&code[all[value].1.end..all[end].1.start]);
            }
        }
    }
    out
}

/// Whether the byte at `k` goes on a number: `1.5e-3`, but not `0..n`.
fn number_byte(code: &[u8], k: usize) -> bool {
    match code[k] {
        b'.' => code.get(k + 1) != Some(&b'.') && code[k - 1] != b'.',
        // The `E` of `0x1E+5` is a digit.
        b'-' | b'+' => {
            let word = |c: &&u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.');
            let from = k - code[..k].iter().rev().take_while(word).count();
            matches!(code[k - 1], b'e' | b'E') && !code[from..].starts_with(b"0x")
        }
        c => c.is_ascii_alphanumeric() || c == b'_',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_and_comments_are_not_code() {
        let src = "// fn a() {\n/* fn /* b */ { */ \"fn c() { \\\" \" r#\"fn \"d\" {\"# '{' '\\'' &'a x '\\u{7b}' br\"{\" 'é' z";
        let left = String::from_utf8(code(src)).expect("same bytes");
        assert_eq!(left.len(), src.len());
        let words: Vec<&str> = left.split_whitespace().collect();
        assert_eq!(words, ["&'a", "x", "z"]);
    }

    #[test]
    fn a_function_is_found_with_its_signature() {
        let src = "mod m { fn f() {} }\n/// Doc { \n#[inline(always)]\npub(crate) fn f(mut x: f64, /* c, */ ys: & [ f32 ],) -> bool { let s = \"}\"; { x > 0.0 } }\n";
        let f = find(src, "f").expect("found");
        assert_eq!(&src[f.body.clone()], " let s = \"}\"; { x > 0.0 } ");
        let head = "pub(crate) fn f(x: f64, /* c, */ ys: & [ f32 ],) -> bool";
        assert_eq!(f.head(src), head);
        let two = "fn f(a: u8, mut\n  b: u8, /* mut */ mut mute: u8) -> u8 { 1 }";
        let head = "fn f(a: u8, \n  b: u8, /* mut */ mute: u8) -> u8";
        assert_eq!(find(two, "f").expect("found").head(two), head);
        let three = "fn f(mut/* k */ a: u8, mut// k\nb: u8) -> u8 { 1 }";
        let head = "fn f(/* k */ a: u8, // k\nb: u8) -> u8";
        assert_eq!(find(three, "f").expect("found").head(three), head);
        let names: Vec<(&str, String)> = f
            .params
            .iter()
            .map(|(n, t)| (n.as_str(), t.text()))
            .collect();
        assert_eq!(
            names,
            [("x", "f64".to_string()), ("ys", "&[f32]".to_string())]
        );
        assert_eq!(f.ret.text(), "bool");
        assert!(around(src, f.body.start + 3).is_ok());
        assert!(around(src, 3).is_err());
    }

    #[test]
    fn what_cannot_be_replaced_is_named() {
        for (src, says) in [
            ("fn g() -> f64 { 1.0 }", "no function `f`"),
            (
                "fn f() -> f64 { 1.0 } fn f() -> f64 { 1.0 }",
                "more than one",
            ),
            ("fn f<T>(x: T) -> f64 { 1.0 }", "type parameters"),
            ("async fn f() -> f64 { 1.0 }", "`async`"),
            ("fn f(x: String) -> f64 { 1.0 }", "the type `String`"),
            ("fn f((a, b): f64) -> f64 { 1.0 }", "`f`"),
            ("fn f(_: f64) -> f64 { 1.0 }", "not a name"),
            ("fn f(&self) -> f64 { 1.0 }", "`self`"),
            ("fn f(x: f64) { }", "returns nothing"),
            ("fn f(x: f64)", "no body"),
            ("fn f(x: f64", "no end"),
            ("fn f(x: f64) -> f64 {", "no end"),
        ] {
            let e = find(src, "f").expect_err(src);
            assert!(e.contains(says), "{src}: {e}");
        }
    }

    #[test]
    fn the_features_of_a_function_are_read() {
        let of = |src: &str| {
            let f = find(src, "f").expect("found");
            (f.features.join(" "), f.direct, f.attributes())
        };
        let src = "#[target_feature(enable = \"sse2\")]\nfn g() {}\n#[target_feature(enable = \"avx2, fma\")]\n/// Doc ]\n#[inline]\npub unsafe fn f() -> f64 { 1.0 }";
        let line = "#[target_feature(enable = \"avx2,fma\")]\n";
        assert_eq!(of(src), ("avx2 fma".into(), false, line.into()));
        let two = "#[target_feature(enable = \"avx2\", enable = \"fma\")] fn f() -> f64 { 1.0 }";
        assert_eq!(of(two), ("avx2 fma".into(), false, line.into()));
        let none = |direct| (String::new(), direct, String::new());
        assert_eq!(of("#[inline] fn f() -> f64 { 1.0 }"), none(true));
        assert_eq!(of("unsafe fn f() -> f64 { 1.0 }"), none(false));
        let noted =
            "#[/* a */ target_feature(/* \" */ enable = r\"avx2,fma\")] fn f() -> f64 { 1.0 }";
        assert_eq!(of(noted), ("avx2 fma".into(), false, line.into()));
        let inside = "#[cfg_attr(unix, target_feature(enable = \"avx2\"))] fn f() -> f64 { 1.0 }";
        let said = find(inside, "f").expect_err("not read");
        assert_eq!(said, "`f` has a `target_feature` inside another attribute");
        for (src, cfg) in [
            ("#[inline] #[cfg(unix)] fn f() -> f64 { 1.0 }", true),
            ("#[cfg_attr(unix, cfg(unix))] fn f() -> f64 { 1.0 }", true),
            (
                "#[cfg(unix)] fn g() {} #[inline] fn f() -> f64 { 1.0 }",
                false,
            ),
        ] {
            assert_eq!(find(src, "f").expect("found").cfg, cfg, "{src}");
        }
    }

    #[test]
    fn constants_that_are_named_are_read() {
        let src = "const N: usize = 1_024;\nstatic W: [f64; 2] = [0.5, 3.0 /* 9 */];\nconst M: u8 = 7;\nfn f(x: usize) -> usize { x % N + W.len() }";
        let body = find(src, "f").expect("found").body;
        assert_eq!(numbers(&constants(src, body)), [1024.0, 0.5, 3.0]);
        let src =
            "const B: u8 = { let a = [1; 2]; a[0] + 3 }; static mut C: u8 = 4;\nfn f() -> u8 { B + C }";
        let body = find(src, "f").expect("found").body;
        assert_eq!(numbers(&constants(src, body)), [1.0, 2.0, 0.0, 3.0, 4.0]);
    }

    #[test]
    fn numbers_are_read_from_code() {
        let got = numbers(b"x1 + 1.5e-3 * 709.782_712 - 2f64; 0..7; 1.0.max(3)");
        assert_eq!(got, [1.5e-3, 709.782_712, 2.0, 0.0, 7.0, 1.0, 3.0]);
        let code = b"12u8 + 0x1E_240 + 0b11usize + 0o17 + 1_0i32 + 3f32 + 0xffff_ffff_ffff_fffb";
        let whole = [12, 123_456, 3, 15, 10, 0xffff_ffff_ffff_fffb];
        assert_eq!(wholes(code), whole);
        assert_eq!(numbers(code)[..6], [12.0, 123_456.0, 3.0, 15.0, 10.0, 3.0]);
        // The last `E` is a digit, and the `+` no part of the number.
        assert_eq!(numbers(b"0x1E+5 1.0E+5"), [30.0, 5.0, 100_000.0]);
    }
}
