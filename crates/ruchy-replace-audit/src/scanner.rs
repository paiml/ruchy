//! Pure-Rust lexical comment/literal stripper and function expressibility scanner.

use crate::model::{
    AuditError, AuditVerdict, BlockerKind, CrateAuditReport, FnAuditRecord, MAX_FUNCTIONS,
    MAX_SOURCE_BYTES,
};
use std::collections::BTreeSet;

const ALLOC_TYPES: [&str; 7] = [
    "Vec", "String", "Box", "BTreeMap", "HashMap", "BTreeSet", "HashSet",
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
        } else if let Some(next) = try_skip_char_literal(b, i, &mut out) {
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
    if i > 0 && is_ident_cont(b[i - 1]) {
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
        if i > 0 && is_ident_cont(b[i - 1]) {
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

fn try_skip_char_literal(b: &[u8], i: usize, out: &mut Vec<u8>) -> Option<usize> {
    let mut p = i;
    let is_byte_char = b[p] == b'b' && b.get(p + 1) == Some(&b'\'');
    if is_byte_char {
        if i > 0 && is_ident_cont(b[i - 1]) {
            return None;
        }
        p += 1;
    } else if b[p] != b'\'' {
        return None;
    }

    // Distinguish char literal from lifetime (`'a`, `'static`, `'_`):
    // a char literal closes with `'` after an escape sequence or one UTF-8 scalar.
    let end = find_char_lit_end(b, p)?;
    for &byte in &b[i..end] {
        push_blank(byte, out);
    }
    Some(end)
}

fn find_escaped_char_end(b: &[u8], open: usize) -> Option<usize> {
    let mut p = open + 3;
    let limit = b.len().min(open + 13);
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

fn find_char_lit_end(b: &[u8], open: usize) -> Option<usize> {
    let first = *b.get(open + 1)?;
    if first == b'\\' {
        return find_escaped_char_end(b, open);
    }
    if first == b'\'' || first == b'\n' {
        return None;
    }
    let rest = std::str::from_utf8(b.get(open + 1..)?).ok()?;
    let ch = rest.chars().next()?;
    let close = open + 1 + ch.len_utf8();
    (b.get(close) == Some(&b'\'')).then_some(close + 1)
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_ident_cont(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

#[derive(Debug, Clone, Copy)]
struct Token<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

fn tokenize(clean: &str) -> Vec<Token<'_>> {
    let b = clean.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        if is_ident_start(b[i]) {
            i += 1;
            while i < b.len() && is_ident_cont(b[i]) {
                i += 1;
            }
        } else {
            i += 1;
        }
        out.push(Token {
            text: &clean[start..i],
            start,
            end: i,
        });
    }
    out
}

/// Audit all top-level and `impl` `fn` definitions in `src` for `ruchy replace` expressibility.
pub fn audit_rust_source(crate_name: &str, src: &str) -> Result<CrateAuditReport, AuditError> {
    if src.len() > MAX_SOURCE_BYTES {
        return Err(AuditError::SourceTooLarge {
            len: src.len(),
            max: MAX_SOURCE_BYTES,
        });
    }

    let clean = strip_comments_and_literals(src);
    let tokens = tokenize(&clean);
    let mut functions = Vec::new();
    let mut idx = 0usize;

    while idx < tokens.len() {
        if tokens[idx].text == "fn" {
            if let Some((record, next_idx)) = try_audit_fn(&clean, &tokens, idx) {
                if functions.len() >= MAX_FUNCTIONS {
                    return Err(AuditError::TooManyFunctions { max: MAX_FUNCTIONS });
                }
                functions.push(record);
                idx = next_idx;
                continue;
            }
        }
        idx += 1;
    }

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

fn find_fn_body_open(tokens: &[Token<'_>], start: usize) -> Option<usize> {
    let mut paren_depth = 0usize;
    let mut angle_depth = 0usize;
    for (offset, tok) in tokens[start..].iter().enumerate() {
        match tok.text {
            "(" => paren_depth += 1,
            ")" => paren_depth = paren_depth.saturating_sub(1),
            "<" if paren_depth == 0 => angle_depth += 1,
            ">" if paren_depth == 0 => angle_depth = angle_depth.saturating_sub(1),
            ";" if paren_depth == 0 && angle_depth == 0 => return None,
            "{" if paren_depth == 0 && angle_depth == 0 => return Some(start + offset),
            _ => {}
        }
    }
    None
}

fn try_audit_fn(
    clean: &str,
    tokens: &[Token<'_>],
    fn_idx: usize,
) -> Option<(FnAuditRecord, usize)> {
    let name_tok = tokens.get(fn_idx + 1)?;
    if !name_tok
        .text
        .as_bytes()
        .first()
        .copied()
        .is_some_and(is_ident_start)
    {
        return None;
    }

    let body_open = find_fn_body_open(tokens, fn_idx + 2)?;
    let body_close = find_matching_brace(tokens, body_open)?;

    let mut blockers = BTreeSet::new();
    check_header_qualifiers(tokens, fn_idx, &mut blockers);
    check_signature(&tokens[fn_idx..body_open], &mut blockers);
    check_body(&tokens[body_open..=body_close], &mut blockers);

    let verdict = if blockers.is_empty() {
        AuditVerdict::ExpressibleNow
    } else {
        AuditVerdict::Blocked(blockers.into_iter().collect())
    };
    let fn_start = tokens[fn_idx].start;
    let line = clean[..fn_start].bytes().filter(|&c| c == b'\n').count() + 1;
    let byte_len = tokens[body_close].end.saturating_sub(fn_start);

    Some((
        FnAuditRecord {
            name: name_tok.text.to_string(),
            line,
            verdict,
            byte_len,
        },
        body_close + 1,
    ))
}

fn find_matching_brace(tokens: &[Token<'_>], open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, tok) in tokens[open_idx..].iter().enumerate() {
        if tok.text == "{" {
            depth += 1;
        } else if tok.text == "}" {
            depth -= 1;
            if depth == 0 {
                return Some(open_idx + offset);
            }
        }
    }
    None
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
    // Check generic parameter list immediately after `fn <name>`
    if sig.get(2).is_some_and(|t| t.text == "<") && has_non_lifetime_generic(sig, 2) {
        blockers.insert(BlockerKind::GenericTypeParam);
    }

    for (i, tok) in sig.iter().enumerate() {
        match tok.text {
            "where" => {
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
                // Skip lifetime identifier `'a`
                i += 1;
            }
            t if t.as_bytes().first().copied().is_some_and(is_ident_start) => return true,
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
    // `&'a mut`
    next == Some("'") && tokens.get(amp_idx + 3).map(|t| t.text) == Some("mut")
}

fn is_macro_invocation(tokens: &[Token<'_>], idx: usize) -> bool {
    let tok = tokens[idx];
    if !tok
        .text
        .as_bytes()
        .first()
        .copied()
        .is_some_and(is_ident_start)
    {
        return false;
    }
    let Some(bang) = tokens.get(idx + 1) else {
        return false;
    };
    if bang.text != "!" {
        return false;
    }
    // Distinguish `ident!` from `ident != ...` (adjacent `!=`).
    tokens
        .get(idx + 2)
        .is_none_or(|after| !(after.text == "=" && after.start == bang.end))
}

fn check_body(body: &[Token<'_>], blockers: &mut BTreeSet<BlockerKind>) {
    for (i, tok) in body.iter().enumerate() {
        match tok.text {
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
