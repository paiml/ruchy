//! The YAML skin: a program written as YAML documents, one declaration
//! in each, separated by `---` lines.
//!
//! YAML carries structure only: names, arguments, types, contracts and
//! the `total` and `tool` marks. A type, a contract and a body are text
//! in the terse form, and are parsed where they sit, so what is wrong
//! in one is reported at its place in the YAML file.
//!
//! ```yaml
//! def: dot
//! args: {a: Vec f64 n, b: Vec f64 n}
//! returns: f64
//! body: sum (a * b)
//! ---
//! type: Shape
//! variants:
//!   Circle: [f64]
//!   Empty: []
//! ```
//!
//! Only a small part of YAML is read, and it is read as YAML reads it:
//! block maps and lists, one-line `{..}` maps and `[..]` lists of plain
//! text, plain text, and literal blocks after `|`. Text is always text,
//! never a number or a truth value. Text that YAML would read another
//! way (it starts with a quote or a bracket, or holds `: ` or ` #`) is
//! refused with advice to put it in a block; quoted text, anchors, tags
//! and text folded over lines are not read at all.

use crate::ast::{Decl, Expr, FnDecl, Program, TyExpr, TypeBody, TypeDecl};
use crate::lex::{lex, Pos, Tok};
use crate::parse::{parse_contract_at, parse_expr_at, parse_type_at, remote};
use crate::Error;

type Res<T> = Result<T, Error>;

/// Whether a file of this name is read as the YAML skin.
pub fn names(file: &str) -> bool {
    let ext = std::path::Path::new(file).extension();
    ext.is_some_and(|e| e == "yaml" || e == "yml")
}

/// The program of a YAML file.
pub fn parse(src: &str) -> Res<Program> {
    let mut r = Reader {
        lines: src.lines().collect(),
        at: 0,
        depth: 0,
    };
    let mut decls = Vec::new();
    while let Some(line) = r.peek()? {
        if line.body == "---" && line.indent == 0 {
            r.at += 1;
            continue;
        }
        if line.indent != 0 {
            return Err(Error::at(
                line.pos(),
                "a declaration starts at the left edge",
            ));
        }
        let Node::Map(map) = r.map(0)? else {
            return Err(Error::at(line.pos(), "expected `def:` or `type:`"));
        };
        decls.push(decl(map, line.pos())?);
    }
    Ok(Program { decls })
}

/// Text and where it starts in the file.
#[derive(Clone, Debug, PartialEq)]
struct Text {
    text: String,
    pos: Pos,
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Text(Text),
    Map(Vec<(Text, Node)>),
    List(Vec<Node>),
    /// A key with nothing after it, at the place of the key.
    Empty(Pos),
}

impl Node {
    fn pos(&self) -> Pos {
        match self {
            Node::Text(t) => t.pos,
            Node::Map(m) => m.first().map(|e| e.0.pos).unwrap_or_default(),
            Node::List(l) => l.first().map(Node::pos).unwrap_or_default(),
            Node::Empty(pos) => *pos,
        }
    }
}

/// A line that is not blank and not a comment.
#[derive(Clone, Copy)]
struct Line<'a> {
    no: u32,
    indent: u32,
    body: &'a str,
}

impl Line<'_> {
    fn pos(&self) -> Pos {
        self.at(0)
    }

    /// The place of the byte `skip` of the body; columns count characters.
    fn at(&self, skip: usize) -> Pos {
        let before = self.body.get(..skip).unwrap_or(self.body);
        Pos {
            line: self.no,
            col: self.indent + 1 + before.chars().count() as u32,
        }
    }
}

struct Reader<'a> {
    lines: Vec<&'a str>,
    at: usize,
    /// How many maps and lists the one being read is inside.
    depth: u32,
}

/// A line split into its indentation and the rest, without spaces at
/// its end; a tab in the indentation is refused.
fn split(line: &str, no: u32) -> Res<Line<'_>> {
    let body = line.trim_start_matches(' ');
    let indent = (line.len() - body.len()) as u32;
    if body.starts_with('\t') {
        let pos = Pos {
            line: no,
            col: indent + 1,
        };
        return Err(Error::at(pos, "tab in indentation"));
    }
    Ok(Line {
        no,
        indent,
        body: body.trim_end(),
    })
}

impl<'a> Reader<'a> {
    /// The next line that is not blank and not a comment, left in place.
    fn peek(&mut self) -> Res<Option<Line<'a>>> {
        while let Some(raw) = self.lines.get(self.at) {
            let line = split(raw, self.at as u32 + 1)?;
            if !line.body.is_empty() && !line.body.starts_with('#') {
                return Ok(Some(line));
            }
            self.at += 1;
        }
        Ok(None)
    }

    /// The entries `name: ...` at one indentation.
    fn map(&mut self, indent: u32) -> Res<Node> {
        let mut entries: Vec<(Text, Node)> = Vec::new();
        while let Some(line) = self.peek()? {
            if line.indent < indent || (line.indent == 0 && line.body == "---") {
                break;
            }
            if line.indent > indent {
                return Err(Error::at(line.pos(), "indented more than what is above"));
            }
            let (key, rest) = key_of(line.body, line.pos())?;
            if entries.iter().any(|e| e.0.text == key.text) {
                let msg = format!("`{}` is given twice", key.text);
                return Err(Error::at(key.pos, msg));
            }
            self.at += 1;
            let value = self.value(line, rest, false)?;
            entries.push((key, value));
        }
        Ok(Node::Map(entries))
    }

    /// The items `- ...` at one indentation.
    fn list(&mut self, indent: u32) -> Res<Node> {
        let mut items = Vec::new();
        while let Some(line) = self.peek()? {
            let item = line.body == "-" || line.body.starts_with("- ");
            if line.indent < indent || (line.indent == indent && !item) {
                break;
            }
            if line.indent > indent {
                return Err(Error::at(line.pos(), "indented more than what is above"));
            }
            if line.body == "-" {
                return Err(Error::at(line.pos(), "an item with nothing in it"));
            }
            self.at += 1;
            items.push(self.value(line, 1, true)?);
        }
        Ok(Node::List(items))
    }

    /// What follows a key or a `-`: the rest of `line` from the byte
    /// `from` of its body, or what is on the lines below.
    fn value(&mut self, line: Line<'a>, from: usize, item: bool) -> Res<Node> {
        let after = line.body.get(from..).unwrap_or("");
        let rest = after.trim_start_matches(' ');
        let pos = line.at(from + after.len() - rest.len());
        if rest == "|" || rest == "|-" {
            return self.block(line.indent, pos);
        }
        if rest.is_empty() {
            return self.below(line, item);
        }
        if let Some(inner) = rest.strip_prefix('{') {
            return flow(inner, '}', pos).map(Node::Map).map_err(bracket);
        }
        if let Some(inner) = rest.strip_prefix('[') {
            let items = flow(inner, ']', pos).map_err(bracket)?;
            return Ok(Node::List(items.into_iter().map(|e| e.1).collect()));
        }
        plain(rest, pos, false).map(Node::Text)
    }

    /// The map or list on the lines below a key that has nothing after it.
    fn below(&mut self, line: Line<'a>, item: bool) -> Res<Node> {
        let Some(next) = self.peek()? else {
            return Ok(Node::Empty(line.pos()));
        };
        let listed = next.body == "-" || next.body.starts_with("- ");
        // YAML lets the list of a key start under the key itself.
        let under = next.indent == line.indent && listed && !item;
        if next.indent <= line.indent && !under {
            return Ok(Node::Empty(line.pos()));
        }
        if self.depth >= MAX_DEPTH {
            let why = format!(
                "nested too deep: more than {MAX_DEPTH} levels, one inside another; \
                 move the inner part into a function of its own"
            );
            return Err(Error::at(next.pos(), &why));
        }
        self.depth += 1;
        let node = match listed {
            true => self.list(next.indent),
            false => self.map(next.indent),
        };
        self.depth -= 1;
        node
    }

    /// The lines of a literal block: every line below that is blank or
    /// indented more than `indent`, with the indentation of the first
    /// taken off each.
    fn block(&mut self, indent: u32, mark: Pos) -> Res<Node> {
        let mut text = String::new();
        let mut first: Option<Line> = None;
        let mut blank = 0;
        while let Some(raw) = self.lines.get(self.at) {
            let line = split(raw, self.at as u32 + 1)?;
            if !line.body.is_empty() && line.indent <= indent {
                break;
            }
            self.at += 1;
            if line.body.is_empty() {
                blank += 1;
                continue;
            }
            let base = *first.get_or_insert(line);
            if line.indent < base.indent {
                return Err(Error::at(
                    line.pos(),
                    "indented less than the first line of its block",
                ));
            }
            if line.no != base.no {
                text.push_str(&"\n".repeat(blank + 1));
            }
            blank = 0;
            text.push_str(&" ".repeat((line.indent - base.indent) as usize));
            text.push_str(line.body);
        }
        match first {
            Some(base) => Ok(Node::Text(Text {
                text,
                pos: base.pos(),
            })),
            None => Err(Error::at(mark, "a block with nothing in it")),
        }
    }
}

/// The key that starts `body`, and the byte just past its colon.
fn key_of(body: &str, pos: Pos) -> Res<(Text, usize)> {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
    let len = body.find(|c| !word(c)).unwrap_or(body.len());
    let after = body.get(len..).unwrap_or("");
    let ends = after == ":" || after.starts_with(": ");
    if len == 0 || !ends {
        return Err(Error::at(pos, "expected `name:` and what it names"));
    }
    let text = body.get(..len).unwrap_or("").to_string();
    Ok((Text { text, pos }, len + 1))
}

/// The entries of a one-line `{a: x, b: y}` map, or the items of a
/// one-line `[x, y]` list with an empty key for each. `inner` is the
/// text after the opening bracket, which is at `open`.
fn flow(inner: &str, close: char, open: Pos) -> Res<Vec<(Text, Node)>> {
    let Some(inner) = inner.strip_suffix(close) else {
        let msg = format!("expected `{close}` at the end of the line");
        return Err(Error::at(open, msg));
    };
    let mut entries: Vec<(Text, Node)> = Vec::new();
    if inner.trim().is_empty() {
        return Ok(entries);
    }
    let mut col = open.col + 1;
    for piece in inner.split(',') {
        let part = piece.trim_start_matches(' ');
        let pos = Pos {
            line: open.line,
            col: col + (piece.len() - part.len()) as u32,
        };
        col += piece.chars().count() as u32 + 1;
        let part = part.trim_end();
        if part.is_empty() {
            return Err(Error::at(pos, "nothing between the commas"));
        }
        if close == ']' {
            let key = Text {
                text: String::new(),
                pos,
            };
            entries.push((key, Node::Text(plain(part, pos, true)?)));
            continue;
        }
        let (key, from) = key_of(part, pos)?;
        if entries.iter().any(|e| e.0.text == key.text) {
            let msg = format!("`{}` is given twice", key.text);
            return Err(Error::at(key.pos, msg));
        }
        let after = part.get(from..).unwrap_or("");
        let value = after.trim_start_matches(' ');
        let at = Pos {
            line: pos.line,
            col: pos.col + (part.len() - value.len()) as u32,
        };
        if value.is_empty() {
            return Err(Error::at(at, format!("`{}` names nothing", key.text)));
        }
        entries.push((key, Node::Text(plain(value, at, true)?)));
    }
    Ok(entries)
}

/// What is wrong in a one-line map or list, with advice for text of
/// the terse form that starts with a bracket.
fn bracket(e: Error) -> Error {
    if e.msg.ends_with(BLOCK) {
        return e;
    }
    let msg = format!(
        "{}; text that starts with a bracket goes on the lines below a `|`",
        e.msg
    );
    Error::at(e.pos, msg)
}

/// How deep maps and lists may be inside one another. A declaration
/// needs three levels.
const MAX_DEPTH: u32 = 32;

/// Advice given with every piece of text YAML would read another way.
const BLOCK: &str = "put it on the lines below a `|`";

/// Text written plainly, refused where YAML would not read it as that
/// text. Inside `{..}` and `[..]` brackets are refused too.
fn plain(text: &str, pos: Pos, bracketed: bool) -> Res<Text> {
    let refuse = |skip: usize, why: &str| {
        let before = text.get(..skip).unwrap_or(text);
        let at = Pos {
            line: pos.line,
            col: pos.col + before.chars().count() as u32,
        };
        Err(Error::at(at, format!("{why}: {BLOCK}")))
    };
    if let Some(at) = text.find('\t') {
        return refuse(at, "a tab, which YAML reads as a space in some places");
    }
    let first = text.chars().next().unwrap_or(' ');
    if "&*!|>'\"%@`{}[],#".contains(first) {
        return refuse(
            0,
            &format!("YAML does not read text that starts with `{first}` as text"),
        );
    }
    if ["- ", "? ", ": "].iter().any(|p| text.starts_with(p)) || ["-", "?", ":"].contains(&text) {
        return refuse(0, "YAML reads this start as structure");
    }
    if let Some(at) = text.find(": ") {
        return refuse(at, "YAML reads `: ` as the end of a name");
    }
    if text.ends_with(':') {
        return refuse(text.len() - 1, "YAML reads a `:` at the end as a name");
    }
    if let Some(at) = text.find(" #") {
        return refuse(at + 1, "YAML reads ` #` as the start of a comment");
    }
    if let (true, Some(at)) = (bracketed, text.find(['[', ']', '{', '}'])) {
        return refuse(at, "YAML does not read a bracket here as text");
    }
    Ok(Text {
        text: text.to_string(),
        pos,
    })
}

const FN_KEYS: &[&str] = &[
    "def", "total", "tool", "export", "args", "returns", "requires", "ensures", "body", "at",
];
const TYPE_KEYS: &[&str] = &["type", "params", "record", "variants"];

/// The entries of one declaration, taken out by name.
struct Entries {
    left: Vec<(Text, Node)>,
    pos: Pos,
}

impl Entries {
    fn take(&mut self, key: &str) -> Option<Node> {
        let at = self.left.iter().position(|e| e.0.text == key)?;
        Some(self.left.remove(at).1)
    }

    fn need(&mut self, key: &str) -> Res<Node> {
        let pos = self.pos;
        let missing = || Error::at(pos, format!("the declaration has no `{key}:`"));
        self.take(key).ok_or_else(missing)
    }

    fn text(&mut self, key: &str) -> Res<Text> {
        let node = self.need(key)?;
        text_of(node, key)
    }

    /// `true` or `false`, and `false` where the key is absent.
    fn mark(&mut self, key: &str) -> Res<bool> {
        let Some(node) = self.take(key) else {
            return Ok(false);
        };
        let t = text_of(node, key)?;
        match t.text.as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(Error::at(t.pos, format!("`{key}:` is `true` or `false`"))),
        }
    }
}

fn text_of(node: Node, key: &str) -> Res<Text> {
    match node {
        Node::Text(t) => Ok(t),
        other => Err(Error::at(
            other.pos(),
            format!("`{key}:` is text: put it on the same line, or on the lines below a `|`"),
        )),
    }
}

fn decl(map: Vec<(Text, Node)>, pos: Pos) -> Res<Decl> {
    let has = |key: &str| map.iter().any(|e| e.0.text == key);
    let keys = match (has("def"), has("type")) {
        (true, false) => FN_KEYS,
        (false, true) => TYPE_KEYS,
        _ => {
            return Err(Error::at(
                pos,
                "a declaration has `def:` or `type:`, and not both",
            ))
        }
    };
    if let Some((key, _)) = map.iter().find(|e| !keys.contains(&e.0.text.as_str())) {
        let msg = format!(
            "`{}:` is not known here; known are {}",
            key.text,
            keys.join(", ")
        );
        return Err(Error::at(key.pos, msg));
    }
    let entries = Entries { left: map, pos };
    if has_def(keys) {
        fn_decl(entries).map(Decl::Fn)
    } else {
        type_decl(entries).map(Decl::Type)
    }
}

fn has_def(keys: &[&str]) -> bool {
    keys.contains(&"def")
}

/// A name of the terse form: one token, lower-case or upper-case first.
fn name(t: &Text, upper: bool, what: &str) -> Res<String> {
    let toks = lex(&t.text).unwrap_or_default();
    match toks.first() {
        Some((Tok::Lower(n), _)) if !upper && *n == t.text => Ok(n.clone()),
        Some((Tok::Upper(n), _)) if upper && *n == t.text => Ok(n.clone()),
        _ => Err(Error::at(t.pos, format!("expected {what}"))),
    }
}

fn ty(node: Node, key: &str) -> Res<TyExpr> {
    let t = text_of(node, key)?;
    parse_type_at(&t.text, t.pos)
}

/// One contract as text, or a list of them.
fn contracts(node: Option<Node>, key: &str) -> Res<Vec<Expr>> {
    let texts = match node {
        None => Vec::new(),
        Some(Node::List(items)) if !items.is_empty() => items,
        Some(node @ Node::Text(_)) => vec![node],
        Some(other) => {
            return Err(Error::at(
                other.pos(),
                format!("`{key}:` is a contract or a list of contracts"),
            ))
        }
    };
    let mut out = Vec::new();
    for node in texts {
        let t = text_of(node, key)?;
        out.push(parse_contract_at(&t.text, t.pos)?);
    }
    Ok(out)
}

fn fn_decl(mut e: Entries) -> Res<FnDecl> {
    let named = e.text("def")?;
    let mut params = Vec::new();
    match e.take("args") {
        None | Some(Node::Empty(_)) => {}
        Some(Node::Map(args)) => {
            for (arg, node) in args {
                let arg_name = name(&arg, false, "a parameter name")?;
                params.push((arg_name, ty(node, &arg.text)?));
            }
        }
        Some(other) => {
            return Err(Error::at(
                other.pos(),
                "`args:` is a map from each parameter to its type",
            ))
        }
    }
    let ret = e.need("returns")?;
    let fn_name = name(&named, false, "a function name")?;
    let tool = e.mark("tool")?;
    let export = e.mark("export")?;
    // `at:` is the address of a tool that another server runs; it
    // stands where `body:` does, and only on a tool.
    let body = match e.take("at") {
        Some(node) if tool => {
            let at = text_of(node, "at")?;
            if let Some(body) = e.take("body") {
                return Err(Error::at(
                    body.pos(),
                    "a tool has `at:` or `body:`, not both",
                ));
            }
            remote(&at.text, &fn_name, &params, at.pos)?
        }
        Some(node) => {
            return Err(Error::at(
                node.pos(),
                "`at:` is for a function marked `tool`",
            ))
        }
        None => {
            let body = e.text("body")?;
            parse_expr_at(&body.text, body.pos)?
        }
    };
    Ok(FnDecl {
        name: fn_name,
        total: e.mark("total")?,
        tool,
        export,
        params,
        ret: ty(ret, "returns")?,
        requires: contracts(e.take("requires"), "requires")?,
        ensures: contracts(e.take("ensures"), "ensures")?,
        body,
        pos: named.pos,
    })
}

fn type_decl(mut e: Entries) -> Res<TypeDecl> {
    let named = e.text("type")?;
    let mut params = Vec::new();
    if let Some(node) = e.take("params") {
        let t = text_of(node, "params")?;
        for word in t.text.split_whitespace() {
            let word = Text {
                text: word.to_string(),
                pos: t.pos,
            };
            params.push(name(&word, false, "type parameters: lower-case names")?);
        }
    }
    let body = match (e.take("record"), e.take("variants")) {
        (Some(Node::Map(fields)), None) if !fields.is_empty() => {
            let mut out = Vec::new();
            for (field, node) in fields {
                let field_name = name(&field, false, "a field name")?;
                out.push((field_name, ty(node, &field.text)?));
            }
            TypeBody::Record(out)
        }
        (None, Some(Node::Map(variants))) if !variants.is_empty() => {
            let mut out = Vec::new();
            for (variant, node) in variants {
                let what = "a constructor name starting with a capital letter";
                out.push((name(&variant, true, what)?, parts(node, &variant.text)?));
            }
            TypeBody::Variants(out)
        }
        _ => {
            return Err(Error::at(
                e.pos,
                "a type has `record:`, a map from each field to its type, or `variants:`, \
                 a map from each constructor to the list of its types, and not both",
            ))
        }
    };
    Ok(TypeDecl {
        name: name(&named, true, "a type name starting with a capital letter")?,
        params,
        body,
        pos: named.pos,
    })
}

/// The types a constructor holds: a list, or nothing.
fn parts(node: Node, key: &str) -> Res<Vec<TyExpr>> {
    match node {
        Node::Empty(_) => Ok(Vec::new()),
        Node::List(items) => items.into_iter().map(|n| ty(n, key)).collect(),
        other => Err(Error::at(
            other.pos(),
            format!("`{key}:` is the list of the types it holds"),
        )),
    }
}
