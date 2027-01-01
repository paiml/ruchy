//! Pure string manipulation and integer parsing built-ins.

use crate::aprender::{bad, err, variant, OK};
use crate::code::Prim;
use crate::io::NOT_TEXT;
use crate::value::Value;
use crate::vm::Fault;
use std::rc::Rc;

/// Runs one of the pure string / integer parsing built-ins.
pub(crate) fn call(prim: Prim, args: &[Value]) -> Result<Value, Fault> {
    Ok(match prim {
        Prim::StrSplit => str_split(&args[0], &args[1])?,
        Prim::StrLines => str_lines(&args[0])?,
        Prim::StrJoin => str_join(&args[0], &args[1])?,
        Prim::StrTrim => {
            let s = str_arg(&args[0], "str_trim")?;
            Value::Str(Rc::from(s.trim()))
        }
        Prim::StrContains => {
            let s = str_arg(&args[0], "str_contains")?;
            let needle = str_arg(&args[1], "str_contains")?;
            Value::Bool(s.contains(needle))
        }
        Prim::StrStartsWith => {
            let s = str_arg(&args[0], "str_starts_with")?;
            let prefix = str_arg(&args[1], "str_starts_with")?;
            Value::Bool(s.starts_with(prefix))
        }
        Prim::StrEndsWith => {
            let s = str_arg(&args[0], "str_ends_with")?;
            let suffix = str_arg(&args[1], "str_ends_with")?;
            Value::Bool(s.ends_with(suffix))
        }
        Prim::StrReplace => {
            let s = str_arg(&args[0], "str_replace")?;
            let from = str_arg(&args[1], "str_replace")?;
            let to = str_arg(&args[2], "str_replace")?;
            Value::Str(Rc::from(s.replace(from, to)))
        }
        Prim::StrSlice => str_slice(&args[0], &args[1], &args[2])?,
        Prim::ParseInt => parse_int(&args[0])?,
        Prim::IntToStr => Value::Str(Rc::from(int_arg(&args[0], "int_to_str")?.to_string())),
        Prim::NatToStr => Value::Str(Rc::from(nat_arg(&args[0], "nat_to_str")?.to_string())),
        Prim::PathJoin => {
            let a = str_arg(&args[0], "path_join")?;
            let b = str_arg(&args[1], "path_join")?;
            Value::Str(Rc::from(path_join(a, b)))
        }
        Prim::PathDirname => {
            let s = str_arg(&args[0], "path_dirname")?;
            Value::Str(Rc::from(path_dirname(s)))
        }
        Prim::PathBasename => {
            let s = str_arg(&args[0], "path_basename")?;
            Value::Str(Rc::from(path_basename(s)))
        }
        Prim::PathExt => {
            let s = str_arg(&args[0], "path_ext")?;
            Value::Str(Rc::from(path_ext(s)))
        }
        Prim::StrMatchGlob => {
            let text = str_arg(&args[0], "str_match_glob")?;
            let pat = str_arg(&args[1], "str_match_glob")?;
            Value::Bool(str_match_glob(text, pat))
        }
        _ => return Err(bad("a non-string built-in run as a string built-in")),
    })
}

fn str_arg<'a>(v: &'a Value, name: &str) -> Result<&'a str, Fault> {
    match v {
        Value::Str(s) => Ok(s),
        _ => Err(bad(&format!("`{name}` of a value that is not a Str"))),
    }
}

fn int_arg(v: &Value, name: &str) -> Result<i64, Fault> {
    match v {
        Value::Int(n) => Ok(*n),
        _ => Err(bad(&format!("`{name}` of a value that is not an Int"))),
    }
}

fn nat_arg(v: &Value, name: &str) -> Result<u64, Fault> {
    match v {
        Value::Nat(n) => Ok(*n),
        _ => Err(bad(&format!("`{name}` of a value that is not a Nat"))),
    }
}

fn str_split(s: &Value, sep: &Value) -> Result<Value, Fault> {
    let s = str_arg(s, "str_split")?;
    let sep = str_arg(sep, "str_split")?;
    let parts: Vec<Value> = if sep.is_empty() {
        s.chars()
            .map(|c| {
                let mut buf = [0u8; 4];
                Value::Str(Rc::from(&*c.encode_utf8(&mut buf)))
            })
            .collect()
    } else {
        s.split(sep)
            .map(|part| Value::Str(Rc::from(part)))
            .collect()
    };
    Ok(Value::agg(parts))
}

fn str_lines(s: &Value) -> Result<Value, Fault> {
    let s = str_arg(s, "str_lines")?;
    let lines: Vec<Value> = s.lines().map(|line| Value::Str(Rc::from(line))).collect();
    Ok(Value::agg(lines))
}

fn str_join(sep: &Value, xs: &Value) -> Result<Value, Fault> {
    let sep = str_arg(sep, "str_join")?;
    let Value::Agg(items) = xs else {
        return Err(bad("`str_join` of a value that is not a vector"));
    };
    let mut out = String::new();
    for (i, item) in items.as_slice().iter().enumerate() {
        let Value::Str(part) = item else {
            return Err(bad("`str_join` of a vector that is not Str"));
        };
        if i > 0 {
            out.push_str(sep);
        }
        out.push_str(part);
    }
    Ok(Value::Str(Rc::from(out)))
}

fn str_slice(s: &Value, start: &Value, end: &Value) -> Result<Value, Fault> {
    let s = str_arg(s, "str_slice")?;
    let start = nat_arg(start, "str_slice")?;
    let end = nat_arg(end, "str_slice")?;
    if start >= end {
        return Ok(Value::Str(Rc::from("")));
    }
    let Ok(start) = usize::try_from(start) else {
        return Ok(Value::Str(Rc::from("")));
    };
    let end = usize::try_from(end).unwrap_or(usize::MAX);
    let mut byte_start = None;
    let mut byte_end = s.len();
    for (ci, (bi, _)) in s.char_indices().enumerate() {
        if ci == start {
            byte_start = Some(bi);
        }
        if ci == end {
            byte_end = bi;
            break;
        }
    }
    let sliced = match byte_start {
        Some(bs) => &s[bs..byte_end],
        None => "",
    };
    Ok(Value::Str(Rc::from(sliced)))
}

fn parse_int(s: &Value) -> Result<Value, Fault> {
    let s = str_arg(s, "parse_int")?;
    Ok(match s.parse::<i64>() {
        Ok(n) => variant(OK, vec![Value::Int(n)]),
        Err(_) => err(NOT_TEXT, Vec::new()),
    })
}

fn path_join(a: &str, b: &str) -> String {
    if b.is_empty() {
        return a.to_string();
    }
    if a.is_empty() || b.starts_with('/') {
        return b.to_string();
    }
    let trimmed = a.trim_end_matches('/');
    if trimmed.is_empty() {
        format!("/{b}")
    } else {
        format!("{trimmed}/{b}")
    }
}

fn path_dirname(s: &str) -> &str {
    if s.is_empty() {
        return "";
    }
    let trimmed = s.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/";
    }
    match trimmed.rfind('/') {
        None => ".",
        Some(0) => "/",
        Some(idx) => {
            let parent = trimmed[..idx].trim_end_matches('/');
            if parent.is_empty() {
                "/"
            } else {
                parent
            }
        }
    }
}

fn path_basename(s: &str) -> &str {
    if s.is_empty() {
        return "";
    }
    let trimmed = s.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/";
    }
    match trimmed.rfind('/') {
        None => trimmed,
        Some(idx) => &trimmed[idx + 1..],
    }
}

fn path_ext(s: &str) -> &str {
    let base = path_basename(s);
    if base.is_empty() || base == "/" || base == "." || base == ".." {
        return "";
    }
    match base.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < base.len() => &base[dot + 1..],
        _ => "",
    }
}

/// Parses a `[...]` character class starting at `pat[start]` (`'['`),
/// returning `Some((matched, next_index))` if closed by `']'`, or `None` if
/// unclosed (in which case `'['` is treated as a literal character).
fn match_char_class(pat: &[char], start: usize, ch: char) -> Option<(bool, usize)> {
    let negate = matches!(pat.get(start + 1), Some('!' | '^'));
    let first = start + 1 + usize::from(negate);
    let mut j = first;
    let mut matched = false;
    while j < pat.len() {
        if pat[j] == ']' && j > first {
            return Some((matched ^ negate, j + 1));
        }
        let is_range = j + 2 < pat.len() && pat[j + 1] == '-' && pat[j + 2] != ']';
        if is_range {
            matched |= pat[j] <= ch && ch <= pat[j + 2];
            j += 3;
        } else {
            matched |= pat[j] == ch;
            j += 1;
        }
    }
    None
}

/// Matches a single non-`*` glob token at `pat[pi]` against `ch`, returning
/// `Some(next_pi)` on match or `None` on mismatch.
fn match_glob_atom(pat: &[char], pi: usize, ch: char) -> Option<usize> {
    match pat[pi] {
        '?' => Some(pi + 1),
        '\\' => match pat.get(pi + 1) {
            Some(&escaped) => (escaped == ch).then_some(pi + 2),
            None => ('\\' == ch).then_some(pi + 1),
        },
        '[' => match match_char_class(pat, pi, ch) {
            Some((true, next)) => Some(next),
            Some((false, _)) => None,
            None => ('[' == ch).then_some(pi + 1),
        },
        lit => (lit == ch).then_some(pi + 1),
    }
}

/// Linear-space, `O(|text| * |pattern|)` worst-case two-pointer glob matcher
/// supporting `*`, `?`, `[...]`/`[!...]`/`[^...]` (with `a-z` ranges), and `\`.
fn str_match_glob(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star_p: Option<usize> = None;
    let mut star_t: usize = 0;

    while ti < t.len() {
        if p.get(pi) == Some(&'*') {
            star_p = Some(pi);
            star_t = ti;
            pi += 1;
            continue;
        }
        if pi < p.len() {
            if let Some(next_pi) = match_glob_atom(&p, pi, t[ti]) {
                pi = next_pi;
                ti += 1;
                continue;
            }
        }
        let Some(sp) = star_p else {
            return false;
        };
        star_t += 1;
        ti = star_t;
        pi = sp + 1;
    }
    while p.get(pi) == Some(&'*') {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::equal;

    fn s(text: &str) -> Value {
        Value::Str(Rc::from(text))
    }

    fn strs(items: &[&str]) -> Value {
        Value::agg(items.iter().map(|t| s(t)).collect())
    }

    fn is(got: Value, want: Value) {
        assert_eq!(equal(&got, &want), Some(true));
    }

    #[test]
    fn pure_string_and_int_builtins_work() {
        is(
            call(Prim::StrSplit, &[s("a,b,,c"), s(",")]).unwrap(),
            strs(&["a", "b", "", "c"]),
        );
        is(
            call(Prim::StrSplit, &[s("aé😀"), s("")]).unwrap(),
            strs(&["a", "é", "😀"]),
        );
        is(call(Prim::StrSplit, &[s(""), s("")]).unwrap(), strs(&[]));
        is(
            call(Prim::StrLines, &[s("a\r\nb\nc\n")]).unwrap(),
            strs(&["a", "b", "c"]),
        );
        is(call(Prim::StrLines, &[s("")]).unwrap(), strs(&[]));
        is(
            call(Prim::StrJoin, &[s("-"), strs(&["a", "b", "c"])]).unwrap(),
            s("a-b-c"),
        );
        is(call(Prim::StrJoin, &[s("-"), strs(&[])]).unwrap(), s(""));
        is(call(Prim::StrTrim, &[s(" \t\r\nhi \n")]).unwrap(), s("hi"));
        is(
            call(Prim::StrContains, &[s("hello"), s("ell")]).unwrap(),
            Value::Bool(true),
        );
        is(
            call(Prim::StrContains, &[s("hello"), s("xyz")]).unwrap(),
            Value::Bool(false),
        );
        is(
            call(Prim::StrStartsWith, &[s("hello"), s("he")]).unwrap(),
            Value::Bool(true),
        );
        is(
            call(Prim::StrEndsWith, &[s("hello"), s("lo")]).unwrap(),
            Value::Bool(true),
        );
        is(
            call(Prim::StrReplace, &[s("a-b-a"), s("a"), s("xx")]).unwrap(),
            s("xx-b-xx"),
        );
        // UTF-8 char-index slicing with clamping and empty cases.
        is(
            call(
                Prim::StrSlice,
                &[s("héllo😀world"), Value::Nat(1), Value::Nat(6)],
            )
            .unwrap(),
            s("éllo😀"),
        );
        is(
            call(
                Prim::StrSlice,
                &[s("héllo😀"), Value::Nat(5), Value::Nat(99)],
            )
            .unwrap(),
            s("😀"),
        );
        is(
            call(Prim::StrSlice, &[s("abc"), Value::Nat(2), Value::Nat(2)]).unwrap(),
            s(""),
        );
        is(
            call(Prim::StrSlice, &[s("abc"), Value::Nat(3), Value::Nat(1)]).unwrap(),
            s(""),
        );
        is(
            call(Prim::StrSlice, &[s("abc"), Value::Nat(10), Value::Nat(20)]).unwrap(),
            s(""),
        );
        // parse_int: valid, negative, bounds, overflow, whitespace, invalid.
        is(
            call(Prim::ParseInt, &[s("42")]).unwrap(),
            variant(OK, vec![Value::Int(42)]),
        );
        is(
            call(Prim::ParseInt, &[s("-9223372036854775808")]).unwrap(),
            variant(OK, vec![Value::Int(i64::MIN)]),
        );
        is(
            call(Prim::ParseInt, &[s("9223372036854775807")]).unwrap(),
            variant(OK, vec![Value::Int(i64::MAX)]),
        );
        for bad_num in [
            "9223372036854775808",
            "-9223372036854775809",
            " 42",
            "42 ",
            "",
            "abc",
        ] {
            is(
                call(Prim::ParseInt, &[s(bad_num)]).unwrap(),
                err(NOT_TEXT, Vec::new()),
            );
        }
    }

    #[test]
    fn wrong_arg_types_return_internal_fault() {
        let n = Value::Nat(0);
        let check = |p: Prim, a: &[Value]| assert!(matches!(call(p, a), Err(Fault::Internal(_))));
        check(Prim::StrSplit, &[n.clone(), s(",")]);
        check(Prim::StrLines, std::slice::from_ref(&n));
        check(Prim::StrJoin, &[s(","), n.clone()]);
        check(Prim::StrJoin, &[s(","), Value::agg(vec![n.clone()])]);
        check(Prim::StrTrim, std::slice::from_ref(&n));
        check(Prim::StrContains, &[s("a"), n.clone()]);
        check(Prim::StrStartsWith, &[s("a"), n.clone()]);
        check(Prim::StrEndsWith, &[s("a"), n.clone()]);
        check(Prim::StrReplace, &[s("a"), s("a"), n.clone()]);
        check(Prim::StrSlice, &[s("a"), s("0"), n.clone()]);
        check(Prim::ParseInt, std::slice::from_ref(&n));
        check(Prim::IntToStr, std::slice::from_ref(&n));
        check(Prim::NatToStr, &[s("0")]);
        check(Prim::PathJoin, &[n.clone(), s("b")]);
        check(Prim::PathDirname, std::slice::from_ref(&n));
        check(Prim::PathBasename, std::slice::from_ref(&n));
        check(Prim::PathExt, std::slice::from_ref(&n));
        check(Prim::StrMatchGlob, &[s("a"), n]);
    }

    #[test]
    fn formatting_path_and_glob_builtins_work() {
        // int_to_str / nat_to_str
        is(
            call(Prim::IntToStr, &[Value::Int(i64::MIN)]).unwrap(),
            s("-9223372036854775808"),
        );
        is(call(Prim::IntToStr, &[Value::Int(0)]).unwrap(), s("0"));
        is(
            call(Prim::NatToStr, &[Value::Nat(u64::MAX)]).unwrap(),
            s("18446744073709551615"),
        );

        // path_join
        is(
            call(Prim::PathJoin, &[s("a/b"), s("c")]).unwrap(),
            s("a/b/c"),
        );
        is(
            call(Prim::PathJoin, &[s("a/b/"), s("c")]).unwrap(),
            s("a/b/c"),
        );
        is(
            call(Prim::PathJoin, &[s("/"), s("etc")]).unwrap(),
            s("/etc"),
        );
        is(
            call(Prim::PathJoin, &[s("a/b"), s("/abs")]).unwrap(),
            s("/abs"),
        );
        is(call(Prim::PathJoin, &[s(""), s("rel")]).unwrap(), s("rel"));
        is(call(Prim::PathJoin, &[s("a/b"), s("")]).unwrap(), s("a/b"));

        // path_dirname / path_basename / path_ext
        is(call(Prim::PathDirname, &[s("a/b/c.rs")]).unwrap(), s("a/b"));
        is(call(Prim::PathDirname, &[s("a/b/")]).unwrap(), s("a"));
        is(call(Prim::PathDirname, &[s("/a")]).unwrap(), s("/"));
        is(call(Prim::PathDirname, &[s("/")]).unwrap(), s("/"));
        is(call(Prim::PathDirname, &[s("file.rs")]).unwrap(), s("."));
        is(call(Prim::PathDirname, &[s("")]).unwrap(), s(""));

        is(
            call(Prim::PathBasename, &[s("a/b/c.rs")]).unwrap(),
            s("c.rs"),
        );
        is(call(Prim::PathBasename, &[s("a/b/")]).unwrap(), s("b"));
        is(call(Prim::PathBasename, &[s("/")]).unwrap(), s("/"));
        is(call(Prim::PathBasename, &[s("")]).unwrap(), s(""));

        is(call(Prim::PathExt, &[s("a/b/c.rs")]).unwrap(), s("rs"));
        is(
            call(Prim::PathExt, &[s("archive.tar.gz")]).unwrap(),
            s("gz"),
        );
        is(call(Prim::PathExt, &[s(".bashrc")]).unwrap(), s(""));
        is(call(Prim::PathExt, &[s("file.")]).unwrap(), s(""));
        is(call(Prim::PathExt, &[s("noext")]).unwrap(), s(""));

        // str_match_glob: *, ?, [a-z], [!0-9], escape, unclosed [, UTF-8, ReDoS
        is(
            call(Prim::StrMatchGlob, &[s("foo.ruchy"), s("*.ruchy")]).unwrap(),
            Value::Bool(true),
        );
        is(
            call(Prim::StrMatchGlob, &[s("foo.sh"), s("*.ruchy")]).unwrap(),
            Value::Bool(false),
        );
        is(
            call(Prim::StrMatchGlob, &[s("v5"), s("v[0-9]")]).unwrap(),
            Value::Bool(true),
        );
        is(
            call(Prim::StrMatchGlob, &[s("va"), s("v[!0-9]")]).unwrap(),
            Value::Bool(true),
        );
        is(
            call(Prim::StrMatchGlob, &[s("a*b"), s("a\\*b")]).unwrap(),
            Value::Bool(true),
        );
        is(
            call(Prim::StrMatchGlob, &[s("[abc"), s("[abc")]).unwrap(),
            Value::Bool(true),
        );
        let redos_text = "a".repeat(100);
        is(
            call(
                Prim::StrMatchGlob,
                &[s(&redos_text), s("*a*a*a*a*a*a*a*a*a*a*b")],
            )
            .unwrap(),
            Value::Bool(false),
        );
    }
}
