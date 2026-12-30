//! Strict validation gates for kernel bundles.

use crate::error::BundleError;

const MAX_KERNEL_ID_LEN: usize = 128;
const MAX_THEOREM_NAME_LEN: usize = 256;

/// Raw Lean soundness tokens forbidden anywhere in `lean_proof`.
const FORBIDDEN_LEAN_TOKENS: [&str; 5] = ["sorry", "sorryAx", "admit", "axiom", "Mathlib"];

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

/// Validate `lean_proof` against the raw-token Lean soundness gate and theorem reference check.
pub fn validate_lean_proof(lean_proof: &str, theorem_name: &str) -> Result<(), BundleError> {
    if lean_proof.trim().is_empty() {
        return Err(BundleError::EmptyContent {
            field: "lean_proof",
        });
    }
    for token in raw_ident_tokens(lean_proof) {
        if FORBIDDEN_LEAN_TOKENS.contains(&token) {
            return Err(BundleError::ForbiddenLeanToken {
                token: token.to_owned(),
            });
        }
    }
    if !contains_ident_path(lean_proof, theorem_name) {
        return Err(BundleError::MissingTheoremReference {
            artifact: "lean_proof",
            theorem_name: theorem_name.to_owned(),
        });
    }
    Ok(())
}

/// Validate `contract_yaml` is non-empty and references `theorem_name`.
pub fn validate_contract_yaml(contract_yaml: &str, theorem_name: &str) -> Result<(), BundleError> {
    if contract_yaml.trim().is_empty() {
        return Err(BundleError::EmptyContent {
            field: "contract_yaml",
        });
    }
    if !contains_ident_path(contract_yaml, theorem_name) {
        return Err(BundleError::MissingTheoremReference {
            artifact: "contract_yaml",
            theorem_name: theorem_name.to_owned(),
        });
    }
    Ok(())
}

/// Validate `rust_src` against the Rust safety gate:
/// - Rejects any raw `unsafe` token unconditionally.
/// - Rejects `std::arch` and `core::arch` unless `allow_arch_intrinsics` is `true`.
pub fn validate_rust_src(rust_src: &str, allow_arch_intrinsics: bool) -> Result<(), BundleError> {
    if rust_src.trim().is_empty() {
        return Err(BundleError::EmptyContent { field: "rust_src" });
    }
    for token in raw_ident_tokens(rust_src) {
        if token == "unsafe" {
            return Err(BundleError::ForbiddenRustUnsafe);
        }
    }
    if !allow_arch_intrinsics {
        if let Some(module) = find_arch_intrinsic_ref(rust_src) {
            return Err(BundleError::UndeclaredArchIntrinsics { module });
        }
    }
    Ok(())
}

/// Yield contiguous raw identifier tokens (`[A-Za-z0-9_']+`) across the entire input,
/// regardless of comments or string literals.
fn raw_ident_tokens(src: &str) -> impl Iterator<Item = &str> {
    let bytes = src.as_bytes();
    let mut pos = 0usize;
    std::iter::from_fn(move || {
        while pos < bytes.len() && !is_ident_byte(bytes[pos]) {
            pos += 1;
        }
        if pos >= bytes.len() {
            return None;
        }
        let start = pos;
        while pos < bytes.len() && is_ident_byte(bytes[pos]) {
            pos += 1;
        }
        Some(&src[start..pos])
    })
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'\''
}

fn is_ident_path_byte(b: u8) -> bool {
    is_ident_byte(b) || b == b'.'
}

/// Check whether `needle` appears in `haystack` bounded by non-identifier-path characters.
fn contains_ident_path(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    let mut search_from = 0usize;
    while let Some(rel) = haystack[search_from..].find(needle) {
        let start = search_from + rel;
        let end = start + needle.len();
        let left_ok = start == 0 || !is_ident_path_byte(bytes[start - 1]);
        let right_ok = end == bytes.len() || !is_ident_path_byte(bytes[end]);
        if left_ok && right_ok {
            return true;
        }
        search_from = start + 1;
    }
    false
}

#[derive(Copy, Clone)]
enum RustTok<'a> {
    Ident(&'a str),
    ColonColon,
    Other,
}

fn next_rust_tok<'a>(src: &'a str, i: &mut usize) -> Option<RustTok<'a>> {
    let bytes = src.as_bytes();
    while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
        *i += 1;
    }
    let b = *bytes.get(*i)?;
    if b.is_ascii_alphabetic() || b == b'_' {
        let start = *i;
        *i += 1;
        while *i < bytes.len() && (bytes[*i].is_ascii_alphanumeric() || bytes[*i] == b'_') {
            *i += 1;
        }
        return Some(RustTok::Ident(&src[start..*i]));
    }
    if b == b':' && bytes.get(*i + 1) == Some(&b':') {
        *i += 2;
        return Some(RustTok::ColonColon);
    }
    *i += 1;
    Some(RustTok::Other)
}

/// Scan raw tokens for `std::arch` or `core::arch` (allowing arbitrary whitespace around `::`).
fn find_arch_intrinsic_ref(src: &str) -> Option<&'static str> {
    let mut i = 0usize;
    let mut prev2 = RustTok::Other;
    let mut prev1 = RustTok::Other;

    while let Some(cur) = next_rust_tok(src, &mut i) {
        if let (RustTok::Ident(root), RustTok::ColonColon, RustTok::Ident("arch")) =
            (prev2, prev1, cur)
        {
            match root {
                "std" => return Some("std"),
                "core" => return Some("core"),
                _ => {}
            }
        }
        prev2 = prev1;
        prev1 = cur;
    }
    None
}
