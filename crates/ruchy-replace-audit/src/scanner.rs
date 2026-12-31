//! Pure-Rust lexical comment/literal stripper and function expressibility scanner.

use crate::model::{
    AuditError, AuditVerdict, BlockerKind, CrateAuditReport, FnAuditRecord, MAX_FUNCTIONS,
    MAX_SOURCE_BYTES,
};
use std::collections::BTreeSet;

const ALLOC_TYPES: [&str; 7] = [
    "Vec", "String", "Box", "BTreeMap", "HashMap", "BTreeSet", "HashSet",
];

const NON_MACRO_KEYWORDS: [&str; 19] = [
    "if", "while", "return", "match", "else", "break", "continue", "in", "as", "let", "yield",
    "const", "static", "ref", "mut", "move", "loop", "for", "where",
];

/// Strip comments (`//`, nested `/* ... */`) and string/byte/char literals from Rust source,
/// replacing stripped bytes with ASCII spaces while preserving `\n` so line numbers stay exact.
pub fn strip_comments_and_literals(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;

    while i < b.len() {
        if b[i] == b'/' && b.get(i + 1) == Some(&b'/') {
            i = skip_line_comment(b, i, &mut out);
        } else if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
            i = skip_block_comment(b, i, &mut out);
        } else if let Some(next) = try_skip_raw_string(b, i, &mut out) {
            i = next;
        } else if let Some(next) = try_skip_quoted_string(b, i, &mut out) {
            i = next;
        } else if let Some(next) = try_skip_char_literal(src, i, &mut out) {
            i = next;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }

    String::from_utf8(out).unwrap_or_default()
}

fn push_blank(byte: u8, out: &mut Vec<u8>) {
    out.push(if byte == b'\n' { b'\n' } else { b' ' });
}

fn skip_line_comment(b: &[u8], mut i: usize, out: &mut Vec<u8>) -> usize {
    while i < b.len() && b[i] != b'\n' {
        out.push(b' ');
        i += 1;
    }
    i
}

fn skip_block_comment(b: &[u8], mut i: usize, out: &mut Vec<u8>) -> usize {
    let mut depth = 1usize;
    out.extend_from_slice(b"  ");
    i += 2;
    while i < b.len() && depth > 0 {
        if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
            depth += 1;
            out.extend_from_slice(b"  ");
            i += 2;
        } else if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
            depth -= 1;
            out.extend_from_slice(b"  ");
            i += 2;
        } else {
            push_blank(b[i], out);
            i += 1;
        }
    }
    i
}

fn parse_raw_string_prefix(b: &[u8], i: usize) -> Option<(usize, usize)> {
    if i > 0 && is_ascii_ident_cont(b[i - 1]) {
        return None;
    }
    let mut p = if matches!(b[i], b'b' | b'c') && b.get(i + 1) == Some(&b'r') {
        i + 2
    } else if b[i] == b'r' {
        i + 1
    } else {
        return None;
    };
    let hash_start = p;
    while p < b.len() && b[p] == b'#' {
        p += 1;
    }
    if b.get(p) != Some(&b'"') {
        return None;
    }
    Some((p + 1, p - hash_start))
}

fn try_skip_raw_string(b: &[u8], i: usize, out: &mut Vec<u8>) -> Option<usize> {
    let (mut p, hashes) = parse_raw_string_prefix(b, i)?;
    for &byte in &b[i..p] {
        push_blank(byte, out);
    }
    while p < b.len() {
        let cur = b[p];
        push_blank(cur, out);
        p += 1;
        if cur == b'"' && has_n_hashes(b, p, hashes) {
            out.resize(out.len() + hashes, b' ');
            return Some(p + hashes);
        }
    }
    Some(p)
}

fn has_n_hashes(b: &[u8], start: usize, n: usize) -> bool {
    let Some(slice) = b.get(start..start + n) else {
        return false;
    };
    slice.iter().all(|&c| c == b'#')
}

fn try_skip_quoted_string(b: &[u8], i: usize, out: &mut Vec<u8>) -> Option<usize> {
    let mut p = i;
    if matches!(b[p], b'b' | b'c') && b.get(p + 1) == Some(&b'"') {
        if i > 0 && is_ascii_ident_cont(b[i - 1]) {
            return None;
        }
        out.extend_from_slice(b"  ");
        p += 2;
    } else if b[p] == b'"' {
        out.push(b' ');
        p += 1;
    } else {
        return None;
    }
    while p < b.len() {
        let cur = b[p];
        push_blank(cur, out);
        p += 1;
        if cur == b'\\' && p < b.len() {
            push_blank(b[p], out);
            p += 1;
        } else if cur == b'"' {
            return Some(p);
        }
    }
    Some(p)
}

fn try_skip_char_literal(src: &str, i: usize, out: &mut Vec<u8>) -> Option<usize> {
    let b = src.as_bytes();
    let mut p = i;
    if b[p] == b'b' && b.get(p + 1) == Some(&b'\'') {
        if i > 0 && is_ascii_ident_cont(b[i - 1]) {
            return None;
        }
        p += 1;
    } else if b[p] != b'\'' {
        return None;
    }

    let end = find_char_lit_end(src, p)?;
    for &byte in &b[i..end] {
        push_blank(byte, out);
    }
    Some(end)
}

fn find_unicode_escape_end(b: &[u8], mut p: usize) -> Option<usize> {
    let mut has_hex = false;
    while p < b.len() {
        let c = b[p];
        if c.is_ascii_hexdigit() {
            has_hex = true;
            p += 1;
        } else if c == b'_' {
            p += 1;
        } else if c == b'}' {
            return (has_hex && b.get(p + 1) == Some(&b'\'')).then_some(p + 2);
        } else {
            return None;
        }
    }
    None
}

fn find_escaped_char_end(b: &[u8], open: usize) -> Option<usize> {
    if b.get(open + 2) == Some(&b'u') && b.get(open + 3) == Some(&b'{') {
        return find_unicode_escape_end(b, open + 4);
    }
    let mut p = open + 3;
    let limit = b.len().min(open + 7);
    while p < limit {
        if b[p] == b'\'' {
            return Some(p + 1);
        }
        if b[p] == b'\n' {
            return None;
        }
        p += 1;
    }
    None
}

fn find_char_lit_end(src: &str, open: usize) -> Option<usize> {
    let b = src.as_bytes();
    let first = *b.get(open + 1)?;
    if first == b'\\' {
        return find_escaped_char_end(b, open);
    }
    if first == b'\'' || first == b'\n' {
        return None;
    }
    // `b[open] == b'\''` is ASCII, so `open + 1` is always a valid UTF-8 boundary (O(1)).
    let ch = src[open + 1..].chars().next()?;
    let close = open + 1 + ch.len_utf8();
    (b.get(close) == Some(&b'\'')).then_some(close + 1)
}

fn is_ascii_ident_cont(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn is_ident_start_char(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn is_ident_cont_char(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

fn is_ident_token(text: &str) -> bool {
    text.starts_with("r#") || text.chars().next().is_some_and(is_ident_start_char)
}

fn try_scan_raw_ident(clean: &str, start: usize) -> Option<usize> {
    let rest = clean[start..].strip_prefix("r#")?;
    let first = rest.chars().next()?;
    if !is_ident_start_char(first) {
        return None;
    }
    let mut end = start + 2 + first.len_utf8();
    for ch in clean[end..].chars() {
        if is_ident_cont_char(ch) {
            end += ch.len_utf8();
        } else {
            break;
        }
    }
    Some(end)
}

#[derive(Debug, Clone, Copy)]
struct Token<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

fn tokenize(clean: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < clean.len() {
        let Some(ch) = clean[i..].chars().next() else {
            break;
        };
        if ch.is_whitespace() {
            i += ch.len_utf8();
            continue;
        }
        let start = i;
        if let Some(end) = try_scan_raw_ident(clean, start) {
            i = end;
        } else if is_ident_start_char(ch) {
            i += ch.len_utf8();
            for next in clean[i..].chars() {
                if is_ident_cont_char(next) {
                    i += next.len_utf8();
                } else {
                    break;
                }
            }
        } else {
            i += ch.len_utf8();
        }
        out.push(Token {
            text: &clean[start..i],
            start,
            end: i,
        });
    }
    out
}

fn build_brace_matches(tokens: &[Token<'_>]) -> Vec<Option<usize>> {
    let mut matches = vec![None; tokens.len()];
    let mut stack = Vec::new();
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.text == "{" {
            stack.push(idx);
        } else if tok.text == "}" {
            if let Some(open) = stack.pop() {
                matches[open] = Some(idx);
            }
        }
    }
    matches
}

fn advance_line(clean: &str, cursor: &mut (usize, usize), target_byte: usize) -> usize {
    if target_byte > cursor.0 {
        cursor.1 += clean[cursor.0..target_byte]
            .bytes()
            .filter(|&c| c == b'\n')
            .count();
        cursor.0 = target_byte;
    }
    cursor.1
}

fn header_has_generic(header: &[Token<'_>]) -> bool {
    let angle_pos = if header.first().is_some_and(|t| t.text == "impl") {
        1
    } else {
        2
    };
    if header.get(angle_pos).is_some_and(|t| t.text == "<")
        && has_non_lifetime_generic(header, angle_pos)
    {
        return true;
    }
    header.iter().any(|t| t.text == "where")
}

fn scan_generic_block(
    tokens: &[Token<'_>],
    brace_matches: &[Option<usize>],
    idx: usize,
    generic_ends: &mut Vec<usize>,
) -> Option<usize> {
    match find_fn_body_open(tokens, idx + 1) {
        BodyOpen::Found(open) => {
            if let Some(close) = brace_matches[open] {
                if header_has_generic(&tokens[idx..open]) {
                    generic_ends.push(close);
                }
            }
            Some(open + 1)
        }
        BodyOpen::NoBody(stop) => Some(stop + 1),
        BodyOpen::NextFn(next_fn) => Some(next_fn),
        BodyOpen::Eof => None,
    }
}

fn scan_functions(
    clean: &str,
    tokens: &[Token<'_>],
    brace_matches: &[Option<usize>],
) -> Result<Vec<FnAuditRecord>, AuditError> {
    let mut functions = Vec::new();
    let mut generic_ends: Vec<usize> = Vec::new();
    let mut line_cursor = (0usize, 1usize);
    let mut idx = 0usize;

    while idx < tokens.len() {
        while generic_ends.last().is_some_and(|&end| idx > end) {
            generic_ends.pop();
        }
        match tokens[idx].text {
            "impl" | "trait" => {
                let Some(next) = scan_generic_block(tokens, brace_matches, idx, &mut generic_ends)
                else {
                    break;
                };
                idx = next;
            }
            "fn" => {
                let in_generic = !generic_ends.is_empty();
                match try_audit_fn(
                    clean,
                    tokens,
                    brace_matches,
                    idx,
                    in_generic,
                    &mut line_cursor,
                ) {
                    FnScanOutcome::Audited(record, next_idx) => {
                        if functions.len() >= MAX_FUNCTIONS {
                            return Err(AuditError::TooManyFunctions { max: MAX_FUNCTIONS });
                        }
                        functions.push(record);
                        idx = next_idx;
                    }
                    FnScanOutcome::Advance(next_idx) => idx = next_idx,
                    FnScanOutcome::Eof => break,
                }
            }
            _ => idx += 1,
        }
    }
    Ok(functions)
}

/// Audit all top-level and `impl` `fn` definitions in `src` for `ruchy replace` expressibility.
pub fn audit_rust_source(crate_name: &str, src: &str) -> Result<CrateAuditReport, AuditError> {
    if crate_name.trim().is_empty() {
        return Err(AuditError::EmptyCrateName);
    }
    if src.len() > MAX_SOURCE_BYTES {
        return Err(AuditError::SourceTooLarge {
            len: src.len(),
            max: MAX_SOURCE_BYTES,
        });
    }

    let clean = strip_comments_and_literals(src);
    let tokens = tokenize(&clean);
    let brace_matches = build_brace_matches(&tokens);
    let functions = scan_functions(&clean, &tokens, &brace_matches)?;

    let expressible_count = functions
        .iter()
        .filter(|r| matches!(r.verdict, AuditVerdict::ExpressibleNow))
        .count();
    let blocked_count = functions.len() - expressible_count;

    Ok(CrateAuditReport {
        crate_name: crate_name.to_string(),
        functions,
        expressible_count,
        blocked_count,
    })
}

enum FnScanOutcome {
    Audited(FnAuditRecord, usize),
    Advance(usize),
    Eof,
}

enum BodyOpen {
    Found(usize),
    NoBody(usize),
    NextFn(usize),
    Eof,
}

fn is_arrow_gt(tokens: &[Token<'_>], idx: usize) -> bool {
    idx > 0 && matches!(tokens[idx - 1].text, "-" | "=") && tokens[idx - 1].end == tokens[idx].start
}

#[derive(Default)]
struct SigDepth {
    paren: usize,
    angle: usize,
    bracket: usize,
    brace: usize,
}

impl SigDepth {
    fn step(&mut self, tokens: &[Token<'_>], abs: usize) -> Option<BodyOpen> {
        let flat = self.paren == 0 && self.bracket == 0 && self.brace == 0;
        let at_top = flat && self.angle == 0;
        match tokens[abs].text {
            "(" => self.paren += 1,
            ")" => self.paren = self.paren.saturating_sub(1),
            "[" => self.bracket += 1,
            "]" => self.bracket = self.bracket.saturating_sub(1),
            "{" if at_top => return Some(BodyOpen::Found(abs)),
            "{" => self.brace += 1,
            "}" => self.brace = self.brace.saturating_sub(1),
            "<" if flat => self.angle += 1,
            ">" if flat && !is_arrow_gt(tokens, abs) => {
                self.angle = self.angle.saturating_sub(1);
            }
            ";" if at_top => return Some(BodyOpen::NoBody(abs)),
            "fn" if at_top && tokens.get(abs + 1).is_some_and(|t| is_ident_token(t.text)) => {
                return Some(BodyOpen::NextFn(abs));
            }
            _ => {}
        }
        None
    }
}

fn find_fn_body_open(tokens: &[Token<'_>], start: usize) -> BodyOpen {
    let mut depth = SigDepth::default();
    for abs in start..tokens.len() {
        if let Some(found) = depth.step(tokens, abs) {
            return found;
        }
    }
    BodyOpen::Eof
}

fn try_audit_fn(
    clean: &str,
    tokens: &[Token<'_>],
    brace_matches: &[Option<usize>],
    fn_idx: usize,
    in_generic_block: bool,
    line_cursor: &mut (usize, usize),
) -> FnScanOutcome {
    let Some(name_tok) = tokens.get(fn_idx + 1) else {
        return FnScanOutcome::Eof;
    };
    if !is_ident_token(name_tok.text) {
        return FnScanOutcome::Advance(fn_idx + 1);
    }

    let body_open = match find_fn_body_open(tokens, fn_idx + 2) {
        BodyOpen::Found(pos) => pos,
        BodyOpen::NoBody(stop) => return FnScanOutcome::Advance(stop + 1),
        BodyOpen::NextFn(next_fn) => return FnScanOutcome::Advance(next_fn),
        BodyOpen::Eof => return FnScanOutcome::Eof,
    };
    let Some(body_close) = brace_matches[body_open] else {
        return FnScanOutcome::Advance(body_open + 1);
    };

    let mut blockers = BTreeSet::new();
    if in_generic_block {
        blockers.insert(BlockerKind::GenericTypeParam);
    }
    check_header_qualifiers(tokens, fn_idx, &mut blockers);
    check_signature(&tokens[fn_idx..body_open], &mut blockers);
    check_body(&tokens[body_open..=body_close], &mut blockers);

    let verdict = if blockers.is_empty() {
        AuditVerdict::ExpressibleNow
    } else {
        AuditVerdict::Blocked(blockers.into_iter().collect())
    };
    let fn_start = tokens[fn_idx].start;
    let line = advance_line(clean, line_cursor, fn_start);
    let byte_len = tokens[body_close].end.saturating_sub(fn_start);

    FnScanOutcome::Audited(
        FnAuditRecord {
            name: name_tok.text.to_string(),
            line,
            verdict,
            byte_len,
        },
        body_close + 1,
    )
}

fn check_header_qualifiers(
    tokens: &[Token<'_>],
    fn_idx: usize,
    blockers: &mut BTreeSet<BlockerKind>,
) {
    let mut back = fn_idx;
    let mut steps = 0usize;
    while back > 0 && steps < 6 {
        back -= 1;
        steps += 1;
        match tokens[back].text {
            "async" => {
                blockers.insert(BlockerKind::AsyncFn);
            }
            "unsafe" => {
                blockers.insert(BlockerKind::UnsafeBlock);
            }
            "pub" | "const" | "extern" | "crate" | "super" | "self" | "(" | ")" | "in" => {}
            _ => break,
        }
    }
}

fn check_signature(sig: &[Token<'_>], blockers: &mut BTreeSet<BlockerKind>) {
    if sig.get(2).is_some_and(|t| t.text == "<") && has_non_lifetime_generic(sig, 2) {
        blockers.insert(BlockerKind::GenericTypeParam);
    }

    for (i, tok) in sig.iter().enumerate() {
        match tok.text {
            "where" | "impl" => {
                blockers.insert(BlockerKind::GenericTypeParam);
            }
            "unsafe" => {
                blockers.insert(BlockerKind::UnsafeBlock);
            }
            "dyn" => {
                blockers.insert(BlockerKind::UnsupportedControlFlow);
            }
            "&" if is_mut_ref(sig, i) => {
                blockers.insert(BlockerKind::MutSliceParam);
            }
            t if ALLOC_TYPES.contains(&t) => {
                blockers.insert(BlockerKind::AllocatingType);
            }
            _ => {}
        }
        if is_macro_invocation(sig, i) {
            blockers.insert(BlockerKind::MacroInvocation);
        }
    }
}

fn has_non_lifetime_generic(sig: &[Token<'_>], open_angle: usize) -> bool {
    let mut depth = 0usize;
    let mut i = open_angle;
    while i < sig.len() {
        match sig[i].text {
            "<" => depth += 1,
            ">" => {
                depth -= 1;
                if depth == 0 {
                    return false;
                }
            }
            "'" => {
                i += 1;
            }
            t if is_ident_token(t) => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

fn is_mut_ref(tokens: &[Token<'_>], amp_idx: usize) -> bool {
    let next = tokens.get(amp_idx + 1).map(|t| t.text);
    if next == Some("mut") {
        return true;
    }
    next == Some("'") && tokens.get(amp_idx + 3).map(|t| t.text) == Some("mut")
}

fn is_macro_invocation(tokens: &[Token<'_>], idx: usize) -> bool {
    if idx > 0 && tokens[idx - 1].text == "'" {
        return false;
    }
    let tok = tokens[idx];
    if !is_ident_token(tok.text) || NON_MACRO_KEYWORDS.contains(&tok.text) {
        return false;
    }
    if tokens.get(idx + 1).is_none_or(|b| b.text != "!") {
        return false;
    }
    let Some(after) = tokens.get(idx + 2) else {
        return false;
    };
    if matches!(after.text, "(" | "[" | "{") {
        return true;
    }
    tok.text == "macro_rules" && is_ident_token(after.text)
}

fn scan_nested_header(
    body: &[Token<'_>],
    i: usize,
    scanned_until: &mut usize,
    blockers: &mut BTreeSet<BlockerKind>,
) {
    if i < *scanned_until {
        return;
    }
    let is_fn = body[i].text == "fn";
    if is_fn && body.get(i + 1).is_none_or(|t| !is_ident_token(t.text)) {
        return;
    }
    let start = if is_fn { i + 2 } else { i + 1 };
    match find_fn_body_open(body, start) {
        BodyOpen::Found(open) => {
            if is_fn {
                check_signature(&body[i..open], blockers);
            } else if header_has_generic(&body[i..open]) {
                blockers.insert(BlockerKind::GenericTypeParam);
            }
            *scanned_until = open;
        }
        BodyOpen::NoBody(stop) => *scanned_until = stop + 1,
        BodyOpen::NextFn(next_fn) => *scanned_until = next_fn,
        BodyOpen::Eof => *scanned_until = body.len(),
    }
}

fn check_body(body: &[Token<'_>], blockers: &mut BTreeSet<BlockerKind>) {
    let mut scanned_until = 0usize;
    for (i, tok) in body.iter().enumerate() {
        match tok.text {
            "async" => {
                blockers.insert(BlockerKind::AsyncFn);
            }
            "unsafe" => {
                blockers.insert(BlockerKind::UnsafeBlock);
            }
            "dyn" => {
                blockers.insert(BlockerKind::UnsupportedControlFlow);
            }
            "await" if i > 0 && body[i - 1].text == "." => {
                blockers.insert(BlockerKind::UnsupportedControlFlow);
            }
            "to_bits" | "from_bits" => {
                blockers.insert(BlockerKind::FloatBitCast);
            }
            "&" if is_mut_ref(body, i) => {
                blockers.insert(BlockerKind::MutSliceParam);
            }
            "fn" | "impl" | "trait" => {
                scan_nested_header(body, i, &mut scanned_until, blockers);
            }
            t if ALLOC_TYPES.contains(&t) => {
                blockers.insert(BlockerKind::AllocatingType);
            }
            _ => {}
        }
        if is_macro_invocation(body, i) {
            blockers.insert(BlockerKind::MacroInvocation);
        }
    }
}
