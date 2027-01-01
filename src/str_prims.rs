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
        _ => return Err(bad("a non-string built-in run as a string built-in")),
    })
}

fn str_arg<'a>(v: &'a Value, name: &str) -> Result<&'a str, Fault> {
    match v {
        Value::Str(s) => Ok(s),
        _ => Err(bad(&format!("`{name}` of a value that is not a Str"))),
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
        check(Prim::ParseInt, &[n]);
    }
}
