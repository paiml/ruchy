//! JSON, for the MCP layer: a value, a reader and a writer, on the
//! standard library alone.
//!
//! The reader is strict where two readers could disagree about what a
//! text means: a name given twice in one object, a lone surrogate, a
//! raw control character, a number written in a way JSON does not
//! have, and anything after the value are all refused. Nesting deeper
//! than `MAX_DEPTH` is refused, so the reader and whatever walks the
//! value after it use a bounded stack.
//!
//! A number written without a fraction or an exponent that fits `i64`
//! is a whole number and is kept exactly, and so is one above that
//! which fits `u64`; every other number is an `f64`.

use std::collections::HashSet;
use std::fmt::Write;

/// Deepest nesting of arrays and objects the reader accepts.
pub const MAX_DEPTH: u32 = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    /// A whole number above `i64::MAX`.
    Big(u64),
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    /// The members in the order written; no name is there twice.
    Object(Vec<(String, Json)>),
}

/// What is wrong with a text, and the byte where it was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Error {
    pub at: usize,
    pub msg: &'static str,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "byte {}: {}", self.at, self.msg)
    }
}

impl Json {
    /// The member of an object with this name.
    pub fn get(&self, name: &str) -> Option<&Json> {
        match self {
            Json::Object(members) => members.iter().find(|m| m.0 == name).map(|m| &m.1),
            _ => None,
        }
    }

    /// The whole number, if it fits. `-0` is one, and a float here: only
    /// a float keeps its sign.
    pub fn int(&self) -> Option<i64> {
        match self {
            Json::Int(n) => Some(*n),
            Json::Float(x) if x.to_bits() == (-0.0f64).to_bits() => Some(0),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The text of the value, on one line and with no spaces. A float
    /// that is not finite has no JSON form and is written as `null`.
    pub fn write(&self) -> String {
        let mut out = String::new();
        self.write_to(&mut out);
        out
    }

    fn write_to(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(n) => {
                let _ = write!(out, "{n}");
            }
            Json::Big(n) => {
                let _ = write!(out, "{n}");
            }
            Json::Float(x) if x.is_finite() => {
                // The debug form always has a fraction or an exponent,
                // so the reader gives a float back.
                let _ = write!(out, "{x:?}");
            }
            Json::Float(_) => out.push_str("null"),
            Json::Str(s) => write_str(s, out),
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_to(out);
                }
                out.push(']');
            }
            Json::Object(members) => {
                out.push('{');
                for (i, (name, value)) in members.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_str(name, out);
                    out.push(':');
                    value.write_to(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The value a text holds; the text is that value and nothing more.
pub fn read(src: &str) -> Result<Json, Error> {
    let mut r = Reader {
        src: src.as_bytes(),
        text: src,
        at: 0,
    };
    r.space();
    let value = r.value(0)?;
    r.space();
    if r.at != r.src.len() {
        return r.err("something after the value");
    }
    Ok(value)
}

/// Parses `src` as JSON and walks dot-separated `path`, stripping any leading `.`.
/// Returns `Ok(text)` (unquoted for strings, compact JSON otherwise),
/// `Err(NOT_FOUND)` for missing keys or out-of-bounds indices, or
/// `Err(NOT_TEXT)` for malformed JSON.
pub fn query(src: &str, path: &str) -> Result<String, u32> {
    let root = read(src).map_err(|_| crate::io::NOT_TEXT)?;
    let mut cur = &root;
    let path = path.strip_prefix('.').unwrap_or(path);
    if !path.is_empty() {
        for seg in path.split('.') {
            cur = match cur {
                Json::Object(members) => members.iter().find(|(k, _)| k == seg).map(|(_, v)| v),
                Json::Array(items) => {
                    if !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()) {
                        seg.parse::<usize>().ok().and_then(|i| items.get(i))
                    } else {
                        None
                    }
                }
                _ => None,
            }
            .ok_or(crate::io::NOT_FOUND)?;
        }
    }
    Ok(match cur {
        Json::Str(s) => s.clone(),
        other => other.write(),
    })
}

struct Reader<'a> {
    src: &'a [u8],
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn err<T>(&self, msg: &'static str) -> Result<T, Error> {
        Err(Error { at: self.at, msg })
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.at += 1;
        }
        found
    }

    fn word(&mut self, word: &str, value: Json) -> Result<Json, Error> {
        if self
            .text
            .get(self.at..)
            .is_some_and(|t| t.starts_with(word))
        {
            self.at += word.len();
            return Ok(value);
        }
        self.err("expected a value")
    }

    fn value(&mut self, depth: u32) -> Result<Json, Error> {
        match self.peek() {
            Some(b'n') => self.word("null", Json::Null),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'"') => self.string().map(Json::Str),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b'[' | b'{') if depth >= MAX_DEPTH => self.err("nested too deep"),
            Some(b'[') => self.array(depth + 1),
            Some(b'{') => self.object(depth + 1),
            _ => self.err("expected a value"),
        }
    }

    fn array(&mut self, depth: u32) -> Result<Json, Error> {
        self.at += 1;
        let mut items = Vec::new();
        self.space();
        if self.eat(b']') {
            return Ok(Json::Array(items));
        }
        loop {
            self.space();
            items.push(self.value(depth)?);
            self.space();
            if self.eat(b']') {
                return Ok(Json::Array(items));
            }
            if !self.eat(b',') {
                return self.err("expected `,` or `]`");
            }
        }
    }

    fn object(&mut self, depth: u32) -> Result<Json, Error> {
        self.at += 1;
        let mut members: Vec<(String, Json)> = Vec::new();
        // The names so far, so that a long object is read in time in
        // proportion to its length.
        let mut names = HashSet::new();
        self.space();
        if self.eat(b'}') {
            return Ok(Json::Object(members));
        }
        loop {
            self.member(depth, &mut members, &mut names)?;
            if self.eat(b'}') {
                return Ok(Json::Object(members));
            }
            if !self.eat(b',') {
                return self.err("expected `,` or `}`");
            }
        }
    }

    /// One `"name": value` of an object, and the space around it.
    fn member(
        &mut self,
        depth: u32,
        members: &mut Vec<(String, Json)>,
        names: &mut HashSet<String>,
    ) -> Result<(), Error> {
        self.space();
        if self.peek() != Some(b'"') {
            return self.err("expected a name in quotes");
        }
        let start = self.at;
        let name = self.string()?;
        if !names.insert(name.clone()) {
            self.at = start;
            return self.err("a name is given twice");
        }
        self.space();
        if !self.eat(b':') {
            return self.err("expected `:`");
        }
        self.space();
        members.push((name, self.value(depth)?));
        self.space();
        Ok(())
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        self.at - start
    }

    fn number(&mut self) -> Result<Json, Error> {
        let start = self.at;
        let exact = self.number_text()?;
        let text = self.text.get(start..self.at).unwrap_or("");
        if text == "-0" {
            return Ok(Json::Float(-0.0));
        }
        if let (true, Ok(n)) = (exact, text.parse::<i64>()) {
            return Ok(Json::Int(n));
        }
        if let (true, Ok(n)) = (exact, text.parse::<u64>()) {
            return Ok(Json::Big(n));
        }
        match text.parse::<f64>() {
            Ok(x) if x.is_finite() => Ok(Json::Float(x)),
            _ => {
                self.at = start;
                self.err("a number too large")
            }
        }
    }

    /// Passes the text of a number, and says whether it is written
    /// as a whole number (no `.` and no exponent).
    fn number_text(&mut self) -> Result<bool, Error> {
        self.eat(b'-');
        let lead = self.peek();
        let whole = self.digits();
        if whole == 0 || (whole > 1 && lead == Some(b'0')) {
            return self.err("not a number of JSON");
        }
        let mut exact = true;
        if self.eat(b'.') {
            exact = false;
            if self.digits() == 0 {
                return self.err("expected a digit after `.`");
            }
        }
        if self.eat(b'e') || self.eat(b'E') {
            exact = false;
            let _ = self.eat(b'+') || self.eat(b'-');
            if self.digits() == 0 {
                return self.err("expected a digit in the exponent");
            }
        }
        Ok(exact)
    }

    /// Four hexadecimal digits.
    fn hex4(&mut self) -> Result<u32, Error> {
        let digits = self.text.get(self.at..self.at + 4);
        let all_hex = digits.is_some_and(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
        match digits.map(|d| u32::from_str_radix(d, 16)) {
            Some(Ok(n)) if all_hex => {
                self.at += 4;
                Ok(n)
            }
            _ => self.err("expected four hexadecimal digits"),
        }
    }

    /// The character of a `\u` escape, whose `\u` is already read.
    fn escaped(&mut self) -> Result<char, Error> {
        let start = self.at;
        let first = self.hex4()?;
        let code = match first {
            0xD800..=0xDBFF => {
                if !(self.eat(b'\\') && self.eat(b'u')) {
                    self.at = start;
                    return self.err("half of a surrogate pair");
                }
                let second = self.hex4()?;
                if !(0xDC00..=0xDFFF).contains(&second) {
                    self.at = start;
                    return self.err("half of a surrogate pair");
                }
                0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
            }
            _ => first,
        };
        match char::from_u32(code) {
            Some(c) => Ok(c),
            None => {
                self.at = start;
                self.err("half of a surrogate pair")
            }
        }
    }

    fn string(&mut self) -> Result<String, Error> {
        self.at += 1;
        let mut out = String::new();
        loop {
            let run = self.at;
            while self
                .peek()
                .is_some_and(|b| b != b'"' && b != b'\\' && b >= 0x20)
            {
                self.at += 1;
            }
            // The run ends before an ASCII byte, so on a character boundary.
            out.push_str(self.text.get(run..self.at).unwrap_or(""));
            match self.peek() {
                Some(b'"') => {
                    self.at += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.at += 1;
                    out.push(self.escape()?);
                }
                Some(_) => return self.err("a control character in a string"),
                None => return self.err("the string does not end"),
            }
        }
    }

    /// The character of an escape, whose `\` is already read.
    fn escape(&mut self) -> Result<char, Error> {
        let c = match self.peek() {
            Some(b'"') => '"',
            Some(b'\\') => '\\',
            Some(b'/') => '/',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'u') => {
                self.at += 1;
                return self.escaped();
            }
            _ => return self.err("not an escape of JSON"),
        };
        self.at += 1;
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(members: &[(&str, Json)]) -> Json {
        Json::Object(
            members
                .iter()
                .map(|(n, v)| (n.to_string(), v.clone()))
                .collect(),
        )
    }

    #[test]
    fn every_kind_of_value_is_read() {
        let src = r#" {"a": null, "b": [true, false], "c": -12, "d": 1.5e2, "e": "x\ny", "f": {}, "g": []} "#;
        let want = obj(&[
            ("a", Json::Null),
            ("b", Json::Array(vec![Json::Bool(true), Json::Bool(false)])),
            ("c", Json::Int(-12)),
            ("d", Json::Float(150.0)),
            ("e", Json::Str("x\ny".to_string())),
            ("f", Json::Object(Vec::new())),
            ("g", Json::Array(Vec::new())),
        ]);
        let got = read(src).expect("read");
        assert_eq!(got, want);
        assert_eq!(got.get("c"), Some(&Json::Int(-12)));
        assert_eq!(got.get("e").and_then(Json::as_str), Some("x\ny"));
        assert_eq!(
            (got.get("zz"), Json::Null.get("a"), Json::Null.as_str()),
            (None, None, None)
        );
    }

    #[test]
    fn whole_numbers_are_exact_and_the_rest_are_floats() {
        assert_eq!(read("9223372036854775807"), Ok(Json::Int(i64::MAX)));
        assert_eq!(read("-9223372036854775808"), Ok(Json::Int(i64::MIN)));
        assert_eq!(read("9223372036854775808"), Ok(Json::Big(1 << 63)));
        assert_eq!(read("18446744073709551615"), Ok(Json::Big(u64::MAX)));
        assert_eq!(
            read("18446744073709551616"),
            Ok(Json::Float(18446744073709551616.0))
        );
        assert_eq!(
            read("-9223372036854775809"),
            Ok(Json::Float(-9223372036854775809.0))
        );
        let sign = |src: &str| match read(src) {
            Ok(Json::Float(x)) => x.is_sign_negative(),
            other => panic!("{other:?}"),
        };
        assert!(sign("-0") && sign("-0.0") && !sign("0.0"));
        assert_eq!(read("1.0"), Ok(Json::Float(1.0)));
        assert_eq!(read("1E+2"), Ok(Json::Float(100.0)));
        assert_eq!(read("2e-1"), Ok(Json::Float(0.2)));
        assert_eq!(read("1e999").map_err(|e| e.msg), Err("a number too large"));
    }

    #[test]
    fn strings_take_every_escape_and_pairs_of_surrogates() {
        let got = read(r#""\"\\\/\b\f\n\r\t\u00e9\ud83d\ude00é😀""#).expect("read");
        assert_eq!(got, Json::Str("\"\\/\u{8}\u{c}\n\r\té😀é😀".to_string()));
    }

    #[test]
    fn what_two_readers_could_read_two_ways_is_refused() {
        for (src, at, msg) in [
            (r#"{"a":1,"a":2}"#, 7, "a name is given twice"),
            (r#""\ud83d""#, 3, "half of a surrogate pair"),
            (r#""\ud83dx""#, 3, "half of a surrogate pair"),
            (r#""\ud83d\u0041""#, 3, "half of a surrogate pair"),
            (r#""\ude00""#, 3, "half of a surrogate pair"),
            ("\"a\tb\"", 2, "a control character in a string"),
            ("\"a\u{0}b\"", 2, "a control character in a string"),
            ("01", 2, "not a number of JSON"),
            ("-", 1, "not a number of JSON"),
            ("-x", 1, "not a number of JSON"),
            ("1.", 2, "expected a digit after `.`"),
            ("1e", 2, "expected a digit in the exponent"),
            ("1e+", 3, "expected a digit in the exponent"),
            ("+1", 0, "expected a value"),
            (".5", 0, "expected a value"),
            ("NaN", 0, "expected a value"),
            ("nul", 0, "expected a value"),
            ("tru", 0, "expected a value"),
            ("fals", 0, "expected a value"),
            ("", 0, "expected a value"),
            ("  ", 2, "expected a value"),
            ("1 2", 2, "something after the value"),
            ("[1,]", 3, "expected a value"),
            ("[1 2]", 3, "expected `,` or `]`"),
            ("[1", 2, "expected `,` or `]`"),
            ("{a:1}", 1, "expected a name in quotes"),
            (r#"{"a" 1}"#, 5, "expected `:`"),
            (r#"{"a":1,}"#, 7, "expected a name in quotes"),
            (r#"{"a":1 "b":2}"#, 7, "expected `,` or `}`"),
            (r#"{"a":"#, 5, "expected a value"),
            (r#""abc"#, 4, "the string does not end"),
            (r#""\x""#, 2, "not an escape of JSON"),
            (r#""\u12g4""#, 3, "expected four hexadecimal digits"),
            (r#""\u+123""#, 3, "expected four hexadecimal digits"),
            (r#""\u12"#, 3, "expected four hexadecimal digits"),
            ("'a'", 0, "expected a value"),
        ] {
            assert_eq!(read(src), Err(Error { at, msg }), "{src:?}");
        }
        let said = read("[1,]").expect_err("refused").to_string();
        assert_eq!(said, "byte 3: expected a value");
    }

    #[test]
    fn nesting_is_read_to_the_limit_and_refused_past_it() {
        let nest = |n: usize| "[".repeat(n) + &"]".repeat(n);
        assert!(read(&nest(MAX_DEPTH as usize)).is_ok());
        let over = read(&nest(MAX_DEPTH as usize + 1)).expect_err("refused");
        assert_eq!((over.at, over.msg), (MAX_DEPTH as usize, "nested too deep"));
        let objects = r#"{"a":"#.repeat(MAX_DEPTH as usize + 1);
        assert_eq!(read(&objects).expect_err("refused").msg, "nested too deep");
        // Far past the limit nothing is walked.
        assert_eq!(
            read(&"[".repeat(1_000_000)).expect_err("refused").msg,
            "nested too deep"
        );
    }

    #[test]
    fn what_is_written_reads_back_as_the_same_value() {
        let value = obj(&[
            ("s", Json::Str("q\"b\\n\nr\rt\tc\u{1}é😀/".to_string())),
            (
                "n",
                Json::Array(vec![Json::Int(i64::MIN), Json::Int(0), Json::Int(i64::MAX)]),
            ),
            (
                "u",
                Json::Array(vec![Json::Big(1 << 63), Json::Big(u64::MAX)]),
            ),
            (
                "x",
                Json::Array(vec![
                    Json::Float(1.0),
                    Json::Float(-0.5),
                    Json::Float(1e100),
                    Json::Float(1e-7),
                    Json::Float(f64::MAX),
                    Json::Float(f64::MIN_POSITIVE),
                    Json::Float(0.1 + 0.2),
                ]),
            ),
            (
                "b",
                Json::Array(vec![Json::Bool(true), Json::Bool(false), Json::Null]),
            ),
            ("", obj(&[("in", Json::Object(Vec::new()))])),
        ]);
        let text = value.write();
        assert_eq!(read(&text), Ok(value));
        assert!(!text.contains(' ') && !text.contains('\n'));
        assert!(
            text.starts_with(r#"{"s":"q\"b\\n\nr\rt\tc\u0001é😀/","n":[-9223372036854775808,0,"#)
        );
        assert!(text.contains("[1.0,-0.5,1e100,1e-7,"));
    }

    #[test]
    fn a_long_object_is_read_and_a_name_given_twice_in_it_is_found() {
        // About 4 MiB of names. With each name compared to all before
        // it this is 10^11 comparisons, and the test does not end.
        let mut text = String::from("{");
        for n in 0..500_000 {
            write!(text, "\"{n}\":0,").unwrap();
        }
        let twice = text.len();
        let whole = format!("{text}\"x\":0}}");
        let Ok(Json::Object(members)) = read(&whole) else {
            panic!("the object is not read");
        };
        assert_eq!(members.len(), 500_001);
        assert_eq!(members[499_999].0, "499999");
        let err = read(&format!("{text}\"7\":0}}")).unwrap_err();
        assert_eq!((err.at, err.msg), (twice, "a name is given twice"));
    }

    #[test]
    fn a_float_that_is_not_finite_is_written_as_null() {
        let value = Json::Array(vec![Json::Float(f64::NAN), Json::Float(f64::INFINITY)]);
        assert_eq!(value.write(), "[null,null]");
    }

    #[test]
    fn no_text_makes_the_reader_fail_in_another_way_than_a_refusal() {
        let src = r#"{"a":[1,-2.5e3,"x\u00e9\ud83d\ude00é",true,null],"b":{"c":false}}"#;
        let chars: Vec<char> = src.chars().collect();
        for cut in 0..=chars.len() {
            let _ = read(&chars[..cut].iter().collect::<String>());
        }
        for at in 0..chars.len() {
            for with in [
                '"', '\\', '{', '[', ',', ':', 'u', 'e', '-', '0', 'é', '\u{0}',
            ] {
                let mut changed = chars.clone();
                changed[at] = with;
                let _ = read(&changed.iter().collect::<String>());
            }
        }
    }

    #[test]
    fn query_walks_paths_and_formats_values() {
        let doc = r#"{"number":42,"state":"OPEN","author":{"login":"bot"},"labels":[{"name":"p0"}],"ok":true,"empty":null,"pi":3.5}"#;
        assert_eq!(query(doc, "state"), Ok("OPEN".to_string()));
        assert_eq!(query(doc, ".state"), Ok("OPEN".to_string()));
        assert_eq!(query(doc, "number"), Ok("42".to_string()));
        assert_eq!(query(doc, "author.login"), Ok("bot".to_string()));
        assert_eq!(query(doc, ".author.login"), Ok("bot".to_string()));
        assert_eq!(query(doc, "labels.0.name"), Ok("p0".to_string()));
        assert_eq!(query(doc, "ok"), Ok("true".to_string()));
        assert_eq!(query(doc, "empty"), Ok("null".to_string()));
        assert_eq!(query(doc, "pi"), Ok("3.5".to_string()));
        assert_eq!(query(doc, "author"), Ok(r#"{"login":"bot"}"#.to_string()));
        assert_eq!(query(doc, "labels"), Ok(r#"[{"name":"p0"}]"#.to_string()));
        assert_eq!(query(doc, ""), Ok(doc.to_string()));
        assert_eq!(query(doc, "."), Ok(doc.to_string()));
        assert_eq!(query(r#"[{"number":7}]"#, ".0.number"), Ok("7".to_string()));
        assert_eq!(query(doc, "missing"), Err(crate::io::NOT_FOUND));
        assert_eq!(query(doc, "labels.1.name"), Err(crate::io::NOT_FOUND));
        assert_eq!(query(doc, "labels.x"), Err(crate::io::NOT_FOUND));
        assert_eq!(query(doc, "state.sub"), Err(crate::io::NOT_FOUND));
        assert_eq!(query("{", "state"), Err(crate::io::NOT_TEXT));
    }
}
