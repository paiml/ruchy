//! Strict validation gates for kernel bundles.

use crate::error::BundleError;

const MAX_KERNEL_ID_LEN: usize = 128;
const MAX_THEOREM_NAME_LEN: usize = 256;

/// Raw Lean soundness and metaprogramming escape tokens forbidden anywhere in `lean_proof`.
const FORBIDDEN_LEAN_TOKENS: [&str; 19] = [
    "sorry",
    "sorryAx",
    "admit",
    "axiom",
    "Mathlib",
    "native_decide",
    "implemented_by",
    "extern",
    "csimp",
    "unsafe",
    "skipKernelTC",
    "ofReduceBool",
    "ofReduceNat",
    "trustCompiler",
    "mkSorry",
    "axiomDecl",
    "elab",
    "run_cmd",
    "initialize",
];

/// Permitted Lean top-level import roots for standalone kernel proofs.
const ALLOWED_LEAN_IMPORT_ROOTS: [&str; 2] = ["Init", "AprenderLeanCore"];

/// Forbidden compile-time inclusion macros in `rust_src`.
const FORBIDDEN_RUST_MACROS: [&str; 3] = ["include", "include_str", "include_bytes"];

/// Forbidden attribute identifiers in `rust_src`.
const FORBIDDEN_RUST_ATTRS: [&str; 4] = ["path", "no_mangle", "export_name", "link_section"];

/// Validate `kernel_id` as a strict safe slug (`[a-z0-9_-]+`, non-empty, no `..`, no `/`).
pub fn validate_kernel_id(kernel_id: &str) -> Result<(), BundleError> {
    if kernel_id.is_empty() {
        return Err(BundleError::InvalidKernelId {
            value: kernel_id.to_owned(),
            reason: "must be non-empty",
        });
    }
    if kernel_id.len() > MAX_KERNEL_ID_LEN {
        return Err(BundleError::InvalidKernelId {
            value: kernel_id.to_owned(),
            reason: "exceeds maximum length of 128 bytes",
        });
    }
    if !kernel_id
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    {
        return Err(BundleError::InvalidKernelId {
            value: kernel_id.to_owned(),
            reason: "must match [a-z0-9_-]+",
        });
    }
    Ok(())
}

/// Validate `theorem_name` as a strict Lean identifier path (dot-separated segments, no bare `_`).
pub fn validate_theorem_name(theorem_name: &str) -> Result<(), BundleError> {
    if theorem_name.is_empty() {
        return Err(BundleError::InvalidTheoremName {
            value: theorem_name.to_owned(),
            reason: "must be non-empty",
        });
    }
    if theorem_name.len() > MAX_THEOREM_NAME_LEN {
        return Err(BundleError::InvalidTheoremName {
            value: theorem_name.to_owned(),
            reason: "exceeds maximum length of 256 bytes",
        });
    }
    for segment in theorem_name.split('.') {
        validate_theorem_segment(theorem_name, segment)?;
    }
    Ok(())
}

fn validate_theorem_segment(theorem_name: &str, segment: &str) -> Result<(), BundleError> {
    let err = |reason: &'static str| BundleError::InvalidTheoremName {
        value: theorem_name.to_owned(),
        reason,
    };
    if segment.is_empty() {
        return Err(err("must not contain empty path segments"));
    }
    if segment == "_" {
        return Err(err("must not contain a bare `_` segment"));
    }
    let mut bytes = segment.bytes();
    let first = bytes.next().unwrap_or(0);
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return Err(err("each segment must start with an ASCII letter or `_`"));
    }
    if !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'\'') {
        return Err(err(
            "segments may only contain ASCII letters, digits, `_`, or `'`",
        ));
    }
    if FORBIDDEN_LEAN_TOKENS.contains(&segment) {
        return Err(err(
            "must not use a forbidden Lean soundness keyword as a segment",
        ));
    }
    Ok(())
}

/// Validate a 64-character lowercase hexadecimal SHA-256 digest.
pub fn validate_sha256_hex(hex: &str, field: &'static str) -> Result<(), BundleError> {
    if hex.len() != 64
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(BundleError::InvalidSha256 {
            field,
            value: hex.to_owned(),
        });
    }
    Ok(())
}

/// Validate `lean_proof` against the raw-token Lean soundness gate, import allowlist,
/// and non-comment `theorem`/`lemma` declaration check.
pub fn validate_lean_proof(lean_proof: &str, theorem_name: &str) -> Result<(), BundleError> {
    validate_theorem_name(theorem_name)?;
    if lean_proof.trim().is_empty() {
        return Err(BundleError::EmptyContent {
            field: "lean_proof",
        });
    }
    for token in raw_ascii_words(lean_proof) {
        if FORBIDDEN_LEAN_TOKENS.contains(&token) {
            return Err(BundleError::ForbiddenLeanToken {
                token: token.to_owned(),
            });
        }
    }
    if contains_lean_hash_eval(lean_proof) {
        return Err(BundleError::ForbiddenLeanToken {
            token: "#eval".to_owned(),
        });
    }
    let stripped = strip_lean_comments_and_strings(lean_proof);
    check_lean_imports(&stripped)?;
    if !has_lean_theorem_decl(&stripped, theorem_name) {
        return Err(BundleError::MissingTheoremReference {
            artifact: "lean_proof",
            theorem_name: theorem_name.to_owned(),
        });
    }
    Ok(())
}

/// Validate `contract_yaml` is non-empty and declares a non-comment `theorem:` (or
/// `theorem_name:`) field referencing `theorem_name`.
pub fn validate_contract_yaml(contract_yaml: &str, theorem_name: &str) -> Result<(), BundleError> {
    validate_theorem_name(theorem_name)?;
    if contract_yaml.trim().is_empty() {
        return Err(BundleError::EmptyContent {
            field: "contract_yaml",
        });
    }
    if !has_yaml_theorem_field(contract_yaml, theorem_name) {
        return Err(BundleError::MissingTheoremReference {
            artifact: "contract_yaml",
            theorem_name: theorem_name.to_owned(),
        });
    }
    Ok(())
}

/// Validate `rust_src` against the Rust safety gate:
/// - Rejects any raw `unsafe` token unconditionally (without gluing `'` to identifiers).
/// - Rejects `include!`, `include_str!`, `include_bytes!`, `#[path]`, `#[no_mangle]`,
///   `#[export_name]`, and `#[link_section]`.
/// - Rejects any `arch` / `r#arch` identifier unless `allow_arch_intrinsics` is `true`.
pub fn validate_rust_src(rust_src: &str, allow_arch_intrinsics: bool) -> Result<(), BundleError> {
    if rust_src.trim().is_empty() {
        return Err(BundleError::EmptyContent { field: "rust_src" });
    }
    // Fail-closed raw word scan (splitting on `'`, punctuation, and whitespace).
    for token in raw_ascii_words(rust_src) {
        if token == "unsafe" {
            return Err(BundleError::ForbiddenRustUnsafe);
        }
    }
    scan_rust_tokens(rust_src, allow_arch_intrinsics)
}

/// Yield contiguous raw ASCII word tokens (`[A-Za-z0-9_]+`), intentionally excluding `'` so
/// Rust lifetimes/char literals (`unsafe'x`) and Lean char literals (`'a'sorry`) never glue
/// onto adjacent keywords.
fn raw_ascii_words(src: &str) -> impl Iterator<Item = &str> {
    let bytes = src.as_bytes();
    let mut pos = 0usize;
    std::iter::from_fn(move || {
        while pos < bytes.len() && !is_ascii_word_byte(bytes[pos]) {
            pos += 1;
        }
        if pos >= bytes.len() {
            return None;
        }
        let start = pos;
        while pos < bytes.len() && is_ascii_word_byte(bytes[pos]) {
            pos += 1;
        }
        Some(&src[start..pos])
    })
}

fn is_ascii_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_unicode_ident_path_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '\'' || ch == '.'
}

/// Check whether `needle` appears in `haystack` bounded by non-identifier-path Unicode chars.
pub(crate) fn contains_ident_path(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut search_from = 0usize;
    while search_from < haystack.len() {
        let Some(rel) = haystack[search_from..].find(needle) else {
            return false;
        };
        let start = search_from + rel;
        let end = start + needle.len();
        let left_ok = haystack[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !is_unicode_ident_path_char(c));
        let right_ok = haystack[end..]
            .chars()
            .next()
            .is_none_or(|c| !is_unicode_ident_path_char(c));
        if left_ok && right_ok {
            return true;
        }
        let step = haystack[start..].chars().next().map_or(1, char::len_utf8);
        search_from = start + step;
    }
    false
}

/// Detect `#eval` anywhere in raw Lean source (allowing whitespace between `#` and `eval`).
fn contains_lean_hash_eval(src: &str) -> bool {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if src[j..].starts_with("eval") {
                let after = j + 4;
                if src[after..]
                    .chars()
                    .next()
                    .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
                {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

/// Strip Lean `-- ...` line comments, nested `/- ... -/` block comments, and `"..."` string
/// literals, replacing them with spaces so token boundaries are preserved.
fn strip_lean_comments_and_strings(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'-' && bytes.get(i + 1) == Some(&b'-') {
            i = skip_to_newline(bytes, i + 2);
            out.push(' ');
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'-') {
            i = skip_lean_block_comment(bytes, i + 2);
            out.push(' ');
        } else if bytes[i] == b'"' {
            i = skip_quoted_string(bytes, i + 1);
            out.push(' ');
        } else {
            let ch = src[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn skip_to_newline(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    i
}

fn skip_lean_block_comment(bytes: &[u8], mut i: usize) -> usize {
    let mut depth = 1usize;
    while i < bytes.len() && depth > 0 {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'-') {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'-' && bytes.get(i + 1) == Some(&b'/') {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    i
}

fn skip_quoted_string(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
        } else if bytes[i] == b'"' {
            return i + 1;
        } else {
            i += 1;
        }
    }
    i
}

/// Reject any Lean `import <Module>` whose root segment is not in `ALLOWED_LEAN_IMPORT_ROOTS`.
fn check_lean_imports(stripped: &str) -> Result<(), BundleError> {
    for line in stripped.lines() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix("import") else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let module = rest.split_whitespace().next().unwrap_or("");
        let root = module.split('.').next().unwrap_or("");
        if module.is_empty() || !ALLOWED_LEAN_IMPORT_ROOTS.contains(&root) {
            return Err(BundleError::ForbiddenLeanImport {
                module: module.to_owned(),
            });
        }
    }
    Ok(())
}

/// Verify `stripped` contains a `theorem <theorem_name>` or `lemma <theorem_name>` declaration
/// with exact Unicode identifier-path boundaries.
fn has_lean_theorem_decl(stripped: &str, theorem_name: &str) -> bool {
    let mut tokens = stripped.split_whitespace();
    while let Some(tok) = tokens.next() {
        if tok == "theorem" || tok == "lemma" {
            if let Some(next) = tokens.next() {
                if starts_with_exact_ident_path(next, theorem_name) {
                    return true;
                }
            }
        }
    }
    false
}

fn starts_with_exact_ident_path(token: &str, ident_path: &str) -> bool {
    let Some(rest) = token.strip_prefix(ident_path) else {
        return false;
    };
    rest.chars()
        .next()
        .is_none_or(|c| !is_unicode_ident_path_char(c))
}

/// Verify `contract_yaml` contains a non-comment `theorem:` or `theorem_name:` key whose value
/// matches `theorem_name`.
fn has_yaml_theorem_field(contract_yaml: &str, theorem_name: &str) -> bool {
    for line in contract_yaml.lines() {
        let uncommented = strip_yaml_line_comment(line);
        let Some((key, raw_val)) = uncommented.split_once(':') else {
            continue;
        };
        let key_trimmed = key.trim().trim_start_matches('-').trim();
        if key_trimmed != "theorem" && key_trimmed != "theorem_name" {
            continue;
        }
        let val = raw_val.trim().trim_matches('"').trim_matches('\'').trim();
        if val == theorem_name && contains_ident_path(val, theorem_name) {
            return true;
        }
    }
    false
}

fn strip_yaml_line_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, ch) {
            (Some('"'), '\\') => escaped = true,
            (Some(q), c) if q == c => quote = None,
            (None, '\'' | '"') => quote = Some(ch),
            (None, '#') => return &line[..idx],
            _ => {}
        }
    }
    line
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum RustTok<'a> {
    Ident(&'a str),
    Bang,
    Hash,
    LBracket,
    RBracket,
    Other,
}

fn scan_rust_tokens(src: &str, allow_arch_intrinsics: bool) -> Result<(), BundleError> {
    let mut i = 0usize;
    let mut prev = RustTok::Other;
    let mut in_attr = false;
    let mut attr_bracket_depth = 0usize;

    while let Some(tok) = next_rust_tok(src, &mut i) {
        check_rust_token(prev, tok, allow_arch_intrinsics)?;
        update_attr_state(prev, tok, &mut in_attr, &mut attr_bracket_depth)?;
        prev = tok;
    }
    Ok(())
}

fn check_rust_token(
    prev: RustTok<'_>,
    tok: RustTok<'_>,
    allow_arch_intrinsics: bool,
) -> Result<(), BundleError> {
    if tok == RustTok::Ident("unsafe") {
        return Err(BundleError::ForbiddenRustUnsafe);
    }
    if !allow_arch_intrinsics && tok == RustTok::Ident("arch") {
        return Err(BundleError::UndeclaredArchIntrinsics { module: "arch" });
    }
    if tok == RustTok::Bang {
        if let RustTok::Ident(mac) = prev {
            if FORBIDDEN_RUST_MACROS.contains(&mac) {
                return Err(BundleError::ForbiddenRustConstruct {
                    construct: format!("{mac}!"),
                });
            }
        }
    }
    Ok(())
}

fn update_attr_state(
    prev: RustTok<'_>,
    tok: RustTok<'_>,
    in_attr: &mut bool,
    depth: &mut usize,
) -> Result<(), BundleError> {
    if tok == RustTok::LBracket && (prev == RustTok::Hash || prev == RustTok::Bang) && !*in_attr {
        *in_attr = true;
        *depth = 1;
        return Ok(());
    }
    if !*in_attr {
        return Ok(());
    }
    match tok {
        RustTok::LBracket => *depth += 1,
        RustTok::RBracket => {
            *depth = depth.saturating_sub(1);
            if *depth == 0 {
                *in_attr = false;
            }
        }
        RustTok::Ident(name) if FORBIDDEN_RUST_ATTRS.contains(&name) => {
            return Err(BundleError::ForbiddenRustConstruct {
                construct: format!("#[{name}]"),
            });
        }
        _ => {}
    }
    Ok(())
}

fn next_rust_tok<'a>(src: &'a str, i: &mut usize) -> Option<RustTok<'a>> {
    skip_rust_ws_and_comments(src, i);
    let ch = src[*i..].chars().next()?;
    let b = src.as_bytes()[*i];

    // Raw identifier `r#ident`.
    if b == b'r'
        && src.as_bytes().get(*i + 1) == Some(&b'#')
        && src
            .as_bytes()
            .get(*i + 2)
            .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
    {
        *i += 2;
        return Some(RustTok::Ident(take_rust_ident(src, i)));
    }
    if b.is_ascii_alphabetic() || b == b'_' {
        return Some(RustTok::Ident(take_rust_ident(src, i)));
    }
    *i += ch.len_utf8();
    match ch {
        '!' => Some(RustTok::Bang),
        '#' => Some(RustTok::Hash),
        '[' => Some(RustTok::LBracket),
        ']' => Some(RustTok::RBracket),
        _ => Some(RustTok::Other),
    }
}

fn take_rust_ident<'a>(src: &'a str, i: &mut usize) -> &'a str {
    let bytes = src.as_bytes();
    let start = *i;
    *i += 1;
    while *i < bytes.len() && is_ascii_word_byte(bytes[*i]) {
        *i += 1;
    }
    &src[start..*i]
}

fn skip_rust_ws_and_comments(src: &str, i: &mut usize) {
    let bytes = src.as_bytes();
    loop {
        skip_unicode_ws(src, i);
        let pair = (bytes.get(*i), bytes.get(*i + 1));
        match pair {
            (Some(b'/'), Some(b'/')) => *i = skip_to_newline(bytes, *i + 2),
            (Some(b'/'), Some(b'*')) => *i = skip_rust_block_comment(bytes, *i + 2),
            _ => break,
        }
    }
}

fn skip_unicode_ws(src: &str, i: &mut usize) {
    while let Some(ch) = src[*i..].chars().next() {
        if !ch.is_whitespace() {
            break;
        }
        *i += ch.len_utf8();
    }
}

fn skip_rust_block_comment(bytes: &[u8], mut i: usize) -> usize {
    let mut depth = 1usize;
    while i < bytes.len() && depth > 0 {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    i
}
