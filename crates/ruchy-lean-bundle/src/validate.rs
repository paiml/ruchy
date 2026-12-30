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
    for token in raw_ascii_words(lean_proof) {
        if FORBIDDEN_LEAN_TOKENS.contains(&token) {
            return Err(BundleError::ForbiddenLeanToken {
                token: token.to_owned(),
            });
        }
    }
    if lean_proof.contains(['«', '»']) {
        return Err(BundleError::ForbiddenLeanToken {
            token: "«»".to_owned(),
        });
    }
    if let Some(prefix) = find_forbidden_lean_literal_prefix(lean_proof) {
        return Err(BundleError::ForbiddenLeanToken {
            token: prefix.to_owned(),
        });
    }
    if contains_lean_hash_eval(lean_proof) {
        return Err(BundleError::ForbiddenLeanToken {
            token: "#eval".to_owned(),
        });
    }
    let stripped = strip_lean_comments_and_strings(lean_proof);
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

/// Validate `contract_yaml` is non-empty and declares a non-comment, non-block-scalar
/// `theorem:` (or `theorem_name:`) field referencing `theorem_name` without conflicting keys.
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

/// Strip Lean `-- ...` line comments, nested `/- ... -/` block comments, `"..."` strings,
/// and `'...'` char literals (when `'` is not preceded by an identifier char).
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
        } else if bytes[i] == b'\'' && prev_allows_char_literal(src[..i].chars().next_back()) {
            if let Some(next_i) = try_skip_char_literal(src, i) {
                i = next_i;
                out.push(' ');
                continue;
            }
            out.push('\'');
            i += 1;
        } else {
            let ch = src[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Only treat `'` as a Lean char-literal opener when preceded by BOF, whitespace, or a
/// syntax delimiter (never after any identifier character, prime, `?`, `!`, or operator).
fn prev_allows_char_literal(prev: Option<char>) -> bool {
    prev.is_none_or(|c| {
        c.is_whitespace() || matches!(c, '(' | '[' | '{' | ',' | ':' | '=' | ';' | '|')
    })
}

/// Detect Lean interpolated strings (`s!"`, `m!"`, `f!"`) or raw strings (`r#"`, `r##"`).
fn find_forbidden_lean_literal_prefix(src: &str) -> Option<&'static str> {
    let bytes = src.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'!'
            && bytes.get(i + 1) == Some(&b'"')
            && i > 0
            && bytes[i - 1].is_ascii_alphabetic()
        {
            return Some("!\"");
        }
        if bytes[i] == b'r'
            && bytes.get(i + 1) == Some(&b'#')
            && matches!(bytes.get(i + 2), Some(b'"' | b'#'))
        {
            return Some("r#");
        }
    }
    None
}

/// Detect `@[... init ...]` attributes in comment/string-stripped Lean source.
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

enum YamlLineOutcome {
    Ignore,
    BlockScalar(isize),
    OpenQuote(char),
    Matched,
    Conflict,
}

/// Verify `contract_yaml` contains a non-comment, non-block-scalar, non-multiline-quoted
/// `theorem:` or `theorem_name:` key whose value matches `theorem_name`, and no conflicting
/// theorem key.
fn has_yaml_theorem_field(contract_yaml: &str, theorem_name: &str) -> bool {
    let mut state = YamlScanState::default();
    for line in contract_yaml.lines() {
        if !state.step(line, theorem_name) {
            return false;
        }
    }
    state.found && state.in_quote.is_none()
}

#[derive(Default)]
struct YamlScanState {
    found: bool,
    block_indent: Option<isize>,
    in_quote: Option<char>,
}

impl YamlScanState {
    fn step(&mut self, line: &str, theorem_name: &str) -> bool {
        if let Some(q) = self.in_quote {
            if !advance_quoted_scalar(line, q) {
                self.in_quote = None;
            }
            return true;
        }
        if line.trim().is_empty() {
            return true;
        }
        let indent = line.bytes().take_while(|&b| b == b' ').count() as isize;
        if self.skip_block_scalar_line(line, indent) {
            return true;
        }
        match inspect_yaml_theorem_line(line, indent, theorem_name) {
            YamlLineOutcome::Ignore => true,
            YamlLineOutcome::BlockScalar(base) => {
                self.block_indent = Some(base);
                true
            }
            YamlLineOutcome::OpenQuote(q) => {
                self.in_quote = Some(q);
                true
            }
            YamlLineOutcome::Matched => {
                self.found = true;
                true
            }
            YamlLineOutcome::Conflict => false,
        }
    }

    fn skip_block_scalar_line(&mut self, line: &str, indent: isize) -> bool {
        let is_doc_marker = indent == 0 && (is_yaml_doc_start(line) || line.trim() == "...");
        if let Some(base) = self.block_indent {
            if !is_doc_marker && indent > base {
                return true;
            }
            self.block_indent = None;
        }
        false
    }
}

fn is_yaml_doc_start(line: &str) -> bool {
    line.strip_prefix("---")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
}

fn inspect_yaml_theorem_line(line: &str, indent: isize, theorem_name: &str) -> YamlLineOutcome {
    if indent == 0 && line.trim() == "..." {
        return YamlLineOutcome::Ignore;
    }
    if indent == 0 && is_yaml_doc_start(line) {
        return inspect_yaml_doc_start_line(line);
    }
    let after_seq = strip_yaml_seq_prefixes(line.trim());
    if after_seq.is_empty() {
        return YamlLineOutcome::Ignore;
    }
    if let Some(q) = leading_quote_char(after_seq) {
        return if advance_quoted_scalar(&after_seq[1..], q) {
            YamlLineOutcome::OpenQuote(q)
        } else {
            YamlLineOutcome::Ignore
        };
    }
    if is_yaml_block_scalar_header(after_seq) {
        return YamlLineOutcome::BlockScalar(indent);
    }
    inspect_yaml_mapping_line(line, indent, theorem_name)
}

fn inspect_yaml_doc_start_line(line: &str) -> YamlLineOutcome {
    let rest = line.strip_prefix("---").unwrap_or("").trim();
    if is_yaml_block_scalar_header(rest) {
        return YamlLineOutcome::BlockScalar(-1);
    }
    if let Some(q) = leading_quote_char(rest) {
        if advance_quoted_scalar(&rest[1..], q) {
            return YamlLineOutcome::OpenQuote(q);
        }
    }
    YamlLineOutcome::Ignore
}

fn inspect_yaml_mapping_line(line: &str, indent: isize, theorem_name: &str) -> YamlLineOutcome {
    let uncommented = strip_yaml_line_comment(line);
    let Some((key, raw_val)) = uncommented.split_once(':') else {
        return YamlLineOutcome::Ignore;
    };
    let key_trimmed = strip_yaml_seq_prefixes(key.trim());
    let val_trimmed = raw_val.trim();
    if key_trimmed == "theorem" || key_trimmed == "theorem_name" {
        return match_yaml_theorem_value(val_trimmed, theorem_name);
    }
    if let Some(q) = leading_quote_char(val_trimmed) {
        return if advance_quoted_scalar(&val_trimmed[1..], q) {
            YamlLineOutcome::OpenQuote(q)
        } else {
            YamlLineOutcome::Ignore
        };
    }
    if is_yaml_block_scalar_header(val_trimmed) {
        return YamlLineOutcome::BlockScalar(indent);
    }
    YamlLineOutcome::Ignore
}

fn match_yaml_theorem_value(val_trimmed: &str, theorem_name: &str) -> YamlLineOutcome {
    if is_yaml_block_scalar_header(val_trimmed) {
        return YamlLineOutcome::Conflict;
    }
    if let Some(q) = leading_quote_char(val_trimmed) {
        if advance_quoted_scalar(&val_trimmed[1..], q) {
            return YamlLineOutcome::Conflict;
        }
        let inner = val_trimmed
            .strip_prefix(q)
            .and_then(|s| s.strip_suffix(q))
            .unwrap_or("")
            .trim();
        return if inner == theorem_name && contains_ident_path(inner, theorem_name) {
            YamlLineOutcome::Matched
        } else {
            YamlLineOutcome::Conflict
        };
    }
    if val_trimmed == theorem_name && contains_ident_path(val_trimmed, theorem_name) {
        YamlLineOutcome::Matched
    } else {
        YamlLineOutcome::Conflict
    }
}

fn strip_yaml_seq_prefixes(mut s: &str) -> &str {
    loop {
        if s == "-" {
            return "";
        }
        if let Some(rest) = s.strip_prefix("- ") {
            s = rest.trim_start();
            continue;
        }
        break;
    }
    s
}

fn leading_quote_char(s: &str) -> Option<char> {
    match s.as_bytes().first() {
        Some(b'\'') => Some('\''),
        Some(b'"') => Some('"'),
        _ => None,
    }
}

/// Scan `slice` inside an already-opened YAML quoted scalar (`'` or `"`).
/// Returns `true` if the scalar remains open at end of `slice`, or `false` as soon as the
/// matching closing quote is reached (ignoring any trailing `#` comment).
fn advance_quoted_scalar(slice: &str, quote: char) -> bool {
    if quote == '\'' {
        return advance_single_quoted(slice);
    }
    advance_double_quoted(slice)
}

fn advance_single_quoted(slice: &str) -> bool {
    let mut chars = slice.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            if chars.peek() == Some(&'\'') {
                let _ = chars.next();
            } else {
                return false;
            }
        }
    }
    true
}

fn advance_double_quoted(slice: &str) -> bool {
    let mut chars = slice.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            let _ = chars.next();
        } else if ch == '"' {
            return false;
        }
    }
    true
}

fn is_yaml_block_scalar_header(val: &str) -> bool {
    matches!(val.as_bytes().first(), Some(b'|' | b'>'))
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
