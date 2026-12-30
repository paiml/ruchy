//! Strict validation gates for kernel bundles.
//!
//! Static lexical checks act as fail-closed defense-in-depth; full soundness
//! requires compiling staged Rust with `#![forbid(unsafe_code)]` and verifying
//! Lean proofs with `#print axioms`.

use crate::error::BundleError;

const MAX_KERNEL_ID_LEN: usize = 128;
const MAX_THEOREM_NAME_LEN: usize = 256;

/// Raw Lean soundness, metaprogramming, and elaboration escape tokens forbidden
/// unconditionally anywhere in `lean_proof`.
const FORBIDDEN_LEAN_TOKENS: [&str; 37] = [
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
    "elab_rules",
    "term_elab",
    "command_elab",
    "builtin_elab",
    "builtin_term_elab",
    "builtin_command_elab",
    "builtin_tactic",
    "run_cmd",
    "initialize",
    "builtin_initialize",
    "builtin_init",
    "attribute",
    "private",
    "protected",
    "macro_rules",
    "macro",
    "syntax",
    "declare_syntax_cat",
    "set_option",
    "addDecl",
];

/// Permitted Lean top-level import roots for standalone kernel proofs.
const ALLOWED_LEAN_IMPORT_ROOTS: [&str; 2] = ["Init", "AprenderLeanCore"];

/// Security-critical Rust keywords forbidden unconditionally in raw source words
/// (no comment/string skipping can ever hide them).
const FORBIDDEN_RUST_WORDS: [&str; 11] = [
    "include",
    "include_str",
    "include_bytes",
    "global_asm",
    "naked_asm",
    "no_mangle",
    "export_name",
    "link_section",
    "link_name",
    "macro_rules",
    "extern",
];

/// Attribute-scoped Rust identifiers forbidden inside `#[...]` / `#![...]`.
const FORBIDDEN_RUST_ATTRS: [&str; 2] = ["path", "link"];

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

/// Validate `lean_proof` against the raw-token Lean soundness gate, token-stream import
/// allowlist, and non-comment `theorem` declaration check.
pub fn validate_lean_proof(lean_proof: &str, theorem_name: &str) -> Result<(), BundleError> {
    validate_theorem_name(theorem_name)?;
    if lean_proof.trim().is_empty() {
        return Err(BundleError::EmptyContent {
            field: "lean_proof",
        });
    }
    check_lean_raw_tokens(lean_proof)?;
    let stripped = strip_lean_comments(lean_proof);
    if contains_lean_at_init_attr(lean_proof) || contains_lean_at_init_attr(&stripped) {
        return Err(BundleError::ForbiddenLeanToken {
            token: "@[init]".to_owned(),
        });
    }
    check_lean_imports(&stripped)?;
    if !has_lean_theorem_decl(&stripped, theorem_name) {
        return Err(BundleError::MissingTheoremReference {
            artifact: "lean_proof",
            theorem_name: theorem_name.to_owned(),
        });
    }
    Ok(())
}

fn check_lean_raw_tokens(lean_proof: &str) -> Result<(), BundleError> {
    for token in raw_ascii_words(lean_proof) {
        if FORBIDDEN_LEAN_TOKENS.contains(&token) {
            return Err(BundleError::ForbiddenLeanToken {
                token: token.to_owned(),
            });
        }
    }
    if lean_proof.contains('"') {
        return Err(BundleError::ForbiddenLeanToken {
            token: "\"".to_owned(),
        });
    }
    if lean_proof.contains(['«', '»']) {
        return Err(BundleError::ForbiddenLeanToken {
            token: "«»".to_owned(),
        });
    }
    if lean_proof.contains("/--/") {
        return Err(BundleError::ForbiddenLeanToken {
            token: "/--/".to_owned(),
        });
    }
    if lean_proof.contains("/-!/") {
        return Err(BundleError::ForbiddenLeanToken {
            token: "/-!/".to_owned(),
        });
    }
    if contains_lean_hash_eval(lean_proof) {
        return Err(BundleError::ForbiddenLeanToken {
            token: "#eval".to_owned(),
        });
    }
    Ok(())
}

/// Validate `contract_yaml` against the strict single-line canonical contract YAML subset
/// (no tabs, no block scalars `|`/`>`, no multiline quoted scalars, no quoted/explicit keys,
/// no anchors `&` / tags `!` / flow collections `{`/`[`) and verify a matching `theorem:` or
/// `theorem_name:` field with no conflicting theorem keys.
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

/// Validate `rust_src` against the fail-closed Rust safety gate:
/// - Unconditionally rejects `unsafe`, `include`, `include_str`, `include_bytes`, `global_asm`,
///   `naked_asm`, `no_mangle`, `export_name`, `link_section`, `link_name`, and (when
///   `!allow_arch_intrinsics`) `arch` in raw source words (no comment/string bypass possible).
/// - Rejects `#[path]` / `#![path]` and `#[link]` / `#![link]` via string- and comment-aware
///   attribute scanning.
pub fn validate_rust_src(rust_src: &str, allow_arch_intrinsics: bool) -> Result<(), BundleError> {
    if rust_src.trim().is_empty() {
        return Err(BundleError::EmptyContent { field: "rust_src" });
    }
    for token in raw_ascii_words(rust_src) {
        if token == "unsafe" {
            return Err(BundleError::ForbiddenRustUnsafe);
        }
        if FORBIDDEN_RUST_WORDS.contains(&token) {
            return Err(BundleError::ForbiddenRustConstruct {
                construct: token.to_owned(),
            });
        }
        if !allow_arch_intrinsics && token == "arch" {
            return Err(BundleError::UndeclaredArchIntrinsics { module: "arch" });
        }
    }
    scan_rust_attrs(rust_src)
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

/// Strip Lean `-- ...` line comments and nested `/- ... -/` (including `/--` and `/-!`
/// 3-char doc-comment openers). Double quotes are forbidden before this runs, so no string
/// or char-literal quote-desync is possible.
fn strip_lean_comments(src: &str) -> String {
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
        } else {
            let ch = src[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Detect `@[... init ...]` attributes in Lean source.
fn contains_lean_at_init_attr(stripped: &str) -> bool {
    let bytes = stripped.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'@' {
            if let Some(end) = check_lean_at_attr_for_init(stripped, i + 1) {
                if end {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn check_lean_at_attr_for_init(src: &str, mut i: usize) -> Option<bool> {
    let bytes = src.as_bytes();
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if bytes.get(i) != Some(&b'[') {
        return None;
    }
    let start = i + 1;
    let mut depth = 1usize;
    i = start;
    while i < bytes.len() && depth > 0 {
        match bytes[i] {
            b'[' => depth += 1,
            b']' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    let end = if depth == 0 { i - 1 } else { i };
    let body = &src[start..end];
    Some(raw_ascii_words(body).any(|w| w == "init"))
}

/// If `src[i..]` starts a char literal (`'c'`, `'\''`, `'\"'`, `'\\'`, `'\x..'`, `'\uXXXX'`,
/// or Rust `'\u{[0-9a-fA-F_]+}'`), return the byte index immediately after the closing `'`.
fn try_skip_char_literal(src: &str, i: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let next = *bytes.get(i + 1)?;
    if next == b'\\' {
        return try_skip_escaped_char_literal(src, i);
    }
    let ch = src[i + 1..].chars().next()?;
    let after = i + 1 + ch.len_utf8();
    (bytes.get(after) == Some(&b'\'')).then_some(after + 1)
}

fn try_skip_escaped_char_literal(src: &str, i: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let esc = *bytes.get(i + 2)?;
    if esc == b'u' && bytes.get(i + 3) == Some(&b'{') {
        return try_skip_rust_unicode_escape(bytes, i + 4);
    }
    if esc == b'x' && is_hex_slice(bytes, i + 3, 2) {
        return (bytes.get(i + 5) == Some(&b'\'')).then_some(i + 6);
    }
    if esc == b'u' && is_hex_slice(bytes, i + 3, 4) {
        return (bytes.get(i + 7) == Some(&b'\'')).then_some(i + 8);
    }
    let ch = src[i + 2..].chars().next()?;
    let after = i + 2 + ch.len_utf8();
    (bytes.get(after) == Some(&b'\'')).then_some(after + 1)
}

fn try_skip_rust_unicode_escape(bytes: &[u8], mut j: usize) -> Option<usize> {
    let mut saw_hex = false;
    while let Some(&b) = bytes.get(j) {
        if b.is_ascii_hexdigit() {
            saw_hex = true;
            j += 1;
        } else if b == b'_' {
            j += 1;
        } else {
            break;
        }
    }
    if saw_hex && bytes.get(j) == Some(&b'}') && bytes.get(j + 1) == Some(&b'\'') {
        Some(j + 2)
    } else {
        None
    }
}

fn is_hex_slice(bytes: &[u8], start: usize, len: usize) -> bool {
    bytes
        .get(start..start + len)
        .is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit))
}

fn skip_to_newline(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    i
}

fn skip_lean_block_comment(bytes: &[u8], mut i: usize) -> usize {
    if matches!(bytes.get(i), Some(b'-' | b'!')) {
        i += 1;
    }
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

/// Token-stream Lean import check: whenever `"import"` appears anywhere in `stripped`
/// (including multi-line `import\nLean`, multiple same-line imports, or after `public`/`meta`/
/// `private`/`prelude`), skip optional `"all"` and validate the module token against
/// `ALLOWED_LEAN_IMPORT_ROOTS` (forbidding guillemets `«`/`»`).
fn check_lean_imports(stripped: &str) -> Result<(), BundleError> {
    let mut tokens = stripped.split_whitespace();
    while let Some(tok) = tokens.next() {
        if tok != "import" {
            continue;
        }
        let mut module = tokens.next().unwrap_or("");
        if module == "all" {
            module = tokens.next().unwrap_or("");
        }
        let root = module.split('.').next().unwrap_or("");
        let has_guillemet = module.contains('«') || module.contains('»');
        if module.is_empty() || has_guillemet || !ALLOWED_LEAN_IMPORT_ROOTS.contains(&root) {
            return Err(BundleError::ForbiddenLeanImport {
                module: module.to_owned(),
            });
        }
    }
    Ok(())
}

/// Verify `stripped` contains no `namespace` scoping override and declares a public
/// `theorem <theorem_name>` (not `private` or `protected`) with exact Unicode boundaries.
fn has_lean_theorem_decl(stripped: &str, theorem_name: &str) -> bool {
    let tokens: Vec<&str> = stripped.split_whitespace().collect();
    if tokens.contains(&"namespace") {
        return false;
    }
    for idx in 0..tokens.len() {
        if tokens[idx] != "theorem" {
            continue;
        }
        let prev = idx.checked_sub(1).map(|p| tokens[p]);
        if matches!(prev, Some("private" | "protected")) {
            continue;
        }
        if let Some(&next) = tokens.get(idx + 1) {
            if starts_with_exact_ident_path(next, theorem_name) {
                return true;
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

/// Verify `contract_yaml` conforms to the strict single-line, single-document canonical
/// contract YAML subset and declares a matching `theorem:` or `theorem_name:` field with no
/// conflicting keys.
fn has_yaml_theorem_field(contract_yaml: &str, theorem_name: &str) -> bool {
    if !is_strict_yaml_chars(contract_yaml) {
        return false;
    }
    let mut state = StrictYamlDoc::default();
    for line in contract_yaml.lines() {
        if !state.step(line, theorem_name) {
            return false;
        }
    }
    state.matched
}

#[derive(Default)]
struct StrictYamlDoc {
    matched: bool,
    saw_content: bool,
    saw_doc_start: bool,
    saw_doc_end: bool,
    leaf_indent: Option<usize>,
}

impl StrictYamlDoc {
    fn step(&mut self, line: &str, theorem_name: &str) -> bool {
        let indent = line.bytes().take_while(|&b| b == b' ').count();
        let trimmed = &line[indent..];
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return true;
        }
        if self.saw_doc_end {
            return false;
        }
        if let Some(status) =
            check_yaml_col0_doc_marker(line, self.saw_content || self.saw_doc_start)
        {
            return self.apply_doc_marker(status);
        }
        if self.leaf_indent.is_some_and(|anchor| indent > anchor) {
            return false;
        }
        self.saw_content = true;
        match check_strict_yaml_content_line(trimmed, indent, theorem_name) {
            StrictYamlLine::Ok(next_leaf) => {
                self.leaf_indent = next_leaf;
                true
            }
            StrictYamlLine::Matched(next_leaf) => {
                self.matched = true;
                self.leaf_indent = next_leaf;
                true
            }
            StrictYamlLine::Reject => false,
        }
    }

    fn apply_doc_marker(&mut self, status: YamlDocMarker) -> bool {
        self.leaf_indent = None;
        match status {
            YamlDocMarker::StartOk => {
                self.saw_doc_start = true;
                true
            }
            YamlDocMarker::EndOk => {
                self.saw_doc_end = true;
                true
            }
            YamlDocMarker::Reject => false,
        }
    }
}

/// Restrict canonical contract YAML to printable ASCII (`' '..='~'`) plus `\n` / `\r\n`.
fn is_strict_yaml_chars(src: &str) -> bool {
    let bytes = src.as_bytes();
    src.char_indices()
        .all(|(idx, ch)| is_allowed_yaml_char(bytes, idx, ch))
}

fn is_allowed_yaml_char(bytes: &[u8], idx: usize, ch: char) -> bool {
    match ch {
        '\r' => bytes.get(idx + 1) == Some(&b'\n'),
        '\n' | ' '..='~' => true,
        _ => false,
    }
}

enum YamlDocMarker {
    StartOk,
    EndOk,
    Reject,
}

enum StrictYamlLine {
    Ok(Option<usize>),
    Matched(Option<usize>),
    Reject,
}

fn check_yaml_col0_doc_marker(line: &str, saw_content: bool) -> Option<YamlDocMarker> {
    if let Some(rest) = line.strip_prefix("---") {
        if rest.is_empty() || rest.starts_with(' ') {
            let tail_ok = is_valid_yaml_quoted_tail(rest);
            return Some(if !saw_content && tail_ok {
                YamlDocMarker::StartOk
            } else {
                YamlDocMarker::Reject
            });
        }
    }
    if let Some(rest) = line.strip_prefix("...") {
        if rest.is_empty() || rest.starts_with(' ') {
            return Some(if is_valid_yaml_quoted_tail(rest) {
                YamlDocMarker::EndOk
            } else {
                YamlDocMarker::Reject
            });
        }
    }
    None
}

fn check_strict_yaml_content_line(
    trimmed: &str,
    indent: usize,
    theorem_name: &str,
) -> StrictYamlLine {
    let (body, had_seq_prefix, body_offset) = strip_yaml_seq_prefixes(trimmed);
    if body.is_empty() {
        return StrictYamlLine::Ok(None);
    }
    if starts_with_forbidden_yaml_body(body) {
        return StrictYamlLine::Reject;
    }
    let Some((key, raw_val)) = split_yaml_mapping(body) else {
        if !had_seq_prefix || parse_strict_yaml_scalar(body).is_none() {
            return StrictYamlLine::Reject;
        }
        return StrictYamlLine::Ok(Some(indent));
    };
    let key_trimmed = key.trim_matches(' ');
    if !is_strict_yaml_key(key_trimmed) {
        return StrictYamlLine::Reject;
    }
    let Some(val) = parse_strict_yaml_scalar(raw_val.trim_start_matches(' ')) else {
        return StrictYamlLine::Reject;
    };
    let key_col = indent + body_offset + key.bytes().take_while(|&b| b == b' ').count();
    let next_leaf = (!val.is_empty()).then_some(key_col);
    if key_trimmed == "theorem" || key_trimmed == "theorem_name" {
        if val == theorem_name && contains_ident_path(&val, theorem_name) {
            StrictYamlLine::Matched(next_leaf)
        } else {
            StrictYamlLine::Reject
        }
    } else {
        StrictYamlLine::Ok(next_leaf)
    }
}

fn split_yaml_mapping(body: &str) -> Option<(&str, &str)> {
    if let Some((k, v)) = body.split_once(": ") {
        return Some((k, v));
    }
    body.strip_suffix(':').map(|k| (k, ""))
}

fn is_strict_yaml_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn starts_with_forbidden_yaml_body(body: &str) -> bool {
    matches!(
        body.as_bytes().first(),
        Some(b'\'' | b'"' | b'?' | b'&' | b'!' | b'|' | b'>' | b'{' | b'[')
    )
}

fn parse_strict_yaml_scalar(v: &str) -> Option<String> {
    match v.as_bytes().first() {
        Some(b'\'') => parse_single_line_single_quoted(&v[1..]),
        Some(b'"') => parse_single_line_double_quoted(&v[1..]),
        _ => parse_strict_plain_scalar(v),
    }
}

fn is_valid_yaml_quoted_tail(raw_tail: &str) -> bool {
    if raw_tail.bytes().all(|b| b == b' ') {
        return true;
    }
    raw_tail.starts_with(' ') && raw_tail.trim_start_matches(' ').starts_with('#')
}

fn parse_single_line_single_quoted(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if ch == '\'' {
            if chars.peek().is_some_and(|&(_, next)| next == '\'') {
                let _ = chars.next();
                out.push('\'');
                continue;
            }
            return is_valid_yaml_quoted_tail(&s[idx + 1..]).then_some(out);
        }
        out.push(ch);
    }
    None
}

fn parse_single_line_double_quoted(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.char_indices();
    while let Some((idx, ch)) = chars.next() {
        if ch == '\\' {
            match chars.next()? {
                (_, esc @ ('\\' | '"')) => out.push(esc),
                _ => return None,
            }
            continue;
        }
        if ch == '"' {
            return is_valid_yaml_quoted_tail(&s[idx + 1..]).then_some(out);
        }
        out.push(ch);
    }
    None
}

fn parse_strict_plain_scalar(v: &str) -> Option<String> {
    let bytes = v.as_bytes();
    let mut comment_start = v.len();
    for i in 0..bytes.len() {
        if bytes[i] == b'#' && (i == 0 || bytes[i - 1] == b' ') {
            comment_start = i;
            break;
        }
    }
    let val = v[..comment_start].trim_end_matches(' ');
    if matches!(
        val.as_bytes().first(),
        Some(b'|' | b'>' | b'&' | b'!' | b'{' | b'[')
    ) {
        return None;
    }
    Some(val.to_owned())
}

fn strip_yaml_seq_prefixes(mut s: &str) -> (&str, bool, usize) {
    let orig_len = s.len();
    let mut had_prefix = false;
    loop {
        if s == "-" {
            return ("", true, orig_len);
        }
        if let Some(rest) = s.strip_prefix("- ") {
            had_prefix = true;
            s = rest.trim_start_matches(' ');
            continue;
        }
        break;
    }
    (s, had_prefix, orig_len - s.len())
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

/// String-, char-, and comment-aware Rust attribute scanner rejecting `#[path]`, `#![path]`,
/// `#[link]`, and `#![link]`.
fn scan_rust_attrs(src: &str) -> Result<(), BundleError> {
    let mut i = 0usize;
    let mut prev2 = RustTok::Other;
    let mut prev = RustTok::Other;
    let mut in_attr = false;
    let mut depth = 0usize;

    while let Some(tok) = next_rust_tok(src, &mut i) {
        update_attr_state(prev2, prev, tok, &mut in_attr, &mut depth)?;
        prev2 = prev;
        prev = tok;
    }
    Ok(())
}

fn update_attr_state(
    prev2: RustTok<'_>,
    prev: RustTok<'_>,
    tok: RustTok<'_>,
    in_attr: &mut bool,
    depth: &mut usize,
) -> Result<(), BundleError> {
    let is_attr_open = tok == RustTok::LBracket
        && (prev == RustTok::Hash || (prev2 == RustTok::Hash && prev == RustTok::Bang));
    if is_attr_open && !*in_attr {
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
    if try_skip_rust_literal(src, i) {
        return Some(RustTok::Other);
    }
    let bytes = src.as_bytes();
    let b = bytes[*i];
    if b == b'r'
        && bytes.get(*i + 1) == Some(&b'#')
        && bytes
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

/// Skip Rust string (`"..."`, `b"..."`, `c"..."`), raw string (`r#*"..."#*`, `br#*"..."#*`,
/// `cr#*"..."#*`), and char/byte-char (`'c'`, `'\''`, `b'c'`) literals.
fn try_skip_rust_literal(src: &str, i: &mut usize) -> bool {
    let bytes = src.as_bytes();
    let b = bytes[*i];
    if b == b'"' {
        *i = skip_quoted_string(bytes, *i + 1);
        return true;
    }
    if b == b'\'' {
        if let Some(next_i) = try_skip_char_literal(src, *i) {
            *i = next_i;
            return true;
        }
        return false;
    }
    if b == b'r' {
        return try_skip_raw_string(bytes, i, *i + 1);
    }
    if b == b'b' || b == b'c' {
        return try_skip_prefixed_literal(src, i);
    }
    false
}

fn try_skip_prefixed_literal(src: &str, i: &mut usize) -> bool {
    let bytes = src.as_bytes();
    let next = bytes.get(*i + 1).copied();
    if next == Some(b'"') {
        *i = skip_quoted_string(bytes, *i + 2);
        return true;
    }
    if bytes[*i] == b'b' && next == Some(b'\'') {
        if let Some(next_i) = try_skip_char_literal(src, *i + 1) {
            *i = next_i;
            return true;
        }
    }
    if next == Some(b'r') {
        return try_skip_raw_string(bytes, i, *i + 2);
    }
    false
}

fn try_skip_raw_string(bytes: &[u8], i: &mut usize, start_after_r: usize) -> bool {
    let mut j = start_after_r;
    let mut hashes = 0usize;
    while bytes.get(j) == Some(&b'#') {
        hashes += 1;
        j += 1;
    }
    if bytes.get(j) != Some(&b'"') {
        return false;
    }
    j += 1; // consume opening '"'
    while j < bytes.len() {
        if bytes[j] == b'"' && has_n_hashes(bytes, j + 1, hashes) {
            *i = j + 1 + hashes;
            return true;
        }
        j += 1;
    }
    *i = bytes.len();
    true
}

fn has_n_hashes(bytes: &[u8], start: usize, n: usize) -> bool {
    start + n <= bytes.len() && bytes[start..start + n].iter().all(|&b| b == b'#')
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
