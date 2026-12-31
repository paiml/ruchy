//! Deterministic fixed-width feature extraction for Ruchy 5.0 diagnostics.

/// Fixed width of the extracted feature vector.
pub const FEATURE_DIM: usize = 64;

/// Maximum number of bytes scanned per input string to bound extraction cost.
pub const MAX_INPUT_BYTES: usize = 16 * 1024;

const KEYWORD_GROUPS: [&[&str]; 31] = [
    &["invalid token", "illegal character", "unexpected character"], // 19
    &["unexpected token", "expected token", "syntax error"],         // 20
    &["unclosed", "unterminated", "missing closing"],                // 21
    &["semicolon", "expected `;`", "missing `;`"],                   // 22
    &["invalid expression", "expected expression", "malformed"],     // 23
    &["type mismatch", "expected type", "incompatible type"],        // 24
    &["type annotation", "cannot infer", "ambiguous type"],          // 25
    &["arity", "arguments", "expected ", "takes "],                  // 26
    &["no field", "unknown field", "field `"],                       // 27
    &["not callable", "cannot call", "not a function"],              // 28
    &[
        "undefined variable",
        "not found in scope",
        "unknown variable",
    ], // 29
    &[
        "undefined function",
        "unknown function",
        "cannot find function",
    ], // 30
    &["duplicate", "already defined", "redefined"],                  // 31
    &["return type", "return value", "mismatched return"],           // 32
    &["outside of loop", "outside a loop", "break", "continue"],     // 33
    &["non-exhaustive", "missing arm", "not covered"],               // 34
    &["borrow", "moved value", "use after move", "lifetime"],        // 35
    &["requires", "precondition"],                                   // 36
    &["ensures", "postcondition"],                                   // 37
    &["timeout", "timed out", "proof failed", "solver"],             // 38
    &["unhandled effect", "effect not handled", "missing handler"],  // 39
    &["resume"],                                                     // 40
    &["unsupported", "cannot transpile", "transpiler"],              // 41
    &["wasm", "linear memory", "memory access out of bounds"],       // 42
    &["division by zero", "divide by zero", "modulo by zero"],       // 43
    &["index out of bounds", "out of range", "bounds check"],        // 44
    &["stack overflow", "max_call_depth", "recursion depth"],        // 45
    &["found"],                                                      // 46
    &["mismatch"],                                                   // 47
    &["undefined"],                                                  // 48
    &["effect"],                                                     // 49
];

const CODE_PREFIX_GROUPS: [&[&str]; 10] = [
    &["E00", "LEX"],
    &["E01", "PAR"],
    &["E02", "TYP"],
    &["E03", "NAM"],
    &["E04", "CTL", "OWN"],
    &["E05", "VER", "VC"],
    &["E06", "EFF"],
    &["E07", "TRN"],
    &["E08", "WSM", "WASM"],
    &["E09", "RUN"],
];

/// Deterministic feature extractor turning diagnostic fields into a fixed `[f32; FEATURE_DIM]` vector.
pub struct ErrorFeatures;

impl ErrorFeatures {
    /// Extracts a deterministic, bounded feature vector from diagnostic metadata and source context.
    #[must_use]
    pub fn extract(
        phase: &str,
        error_code: &str,
        message: &str,
        source_line: &str,
        line_number: usize,
    ) -> [f32; FEATURE_DIM] {
        let mut f = [0.0_f32; FEATURE_DIM];
        let phase_s = truncate_utf8(phase, MAX_INPUT_BYTES).to_ascii_lowercase();
        let code_s = truncate_utf8(error_code, MAX_INPUT_BYTES).to_ascii_uppercase();
        let msg_s = truncate_utf8(message, MAX_INPUT_BYTES).to_ascii_lowercase();
        let src_s = truncate_utf8(source_line, MAX_INPUT_BYTES);

        extract_phase_features(&phase_s, &mut f);
        extract_code_features(&code_s, &mut f);
        extract_keyword_features(&msg_s, &mut f);
        extract_source_features(src_s, line_number, &mut f);
        f
    }
}

fn extract_phase_features(phase_s: &str, f: &mut [f32; FEATURE_DIM]) {
    let slot = match phase_s {
        "lex" | "lexer" => Some(0),
        "parse" | "parser" => Some(1),
        "typecheck" | "type" | "sema" => Some(2),
        "verify" | "proof" | "vc" => Some(3),
        "effect" | "effects" => Some(4),
        "transpile" | "codegen" => Some(5),
        "wasm" => Some(6),
        "jit" => Some(7),
        "runtime" | "eval" | "interp" => Some(8),
        _ => None,
    };
    if let Some(i) = slot {
        f[i] = 1.0;
    }
}

fn extract_code_features(code_s: &str, f: &mut [f32; FEATURE_DIM]) {
    for (i, prefixes) in CODE_PREFIX_GROUPS.iter().enumerate() {
        if prefixes.iter().any(|p| code_s.starts_with(p)) {
            f[9 + i] = 1.0;
        }
    }
}

fn extract_keyword_features(msg_s: &str, f: &mut [f32; FEATURE_DIM]) {
    for (i, group) in KEYWORD_GROUPS.iter().enumerate() {
        if group.iter().any(|kw| msg_s.contains(kw)) {
            f[19 + i] = 1.0;
        }
    }
}

fn extract_source_features(src_s: &str, line_number: usize, f: &mut [f32; FEATURE_DIM]) {
    let (mut parens, mut brackets, mut braces) = (0_i32, 0_i32, 0_i32);
    let (mut dquotes, mut squotes) = (0_u32, 0_u32);
    for b in src_s.bytes() {
        match b {
            b'(' => parens = parens.saturating_add(1),
            b')' => parens = parens.saturating_sub(1),
            b'[' => brackets = brackets.saturating_add(1),
            b']' => brackets = brackets.saturating_sub(1),
            b'{' => braces = braces.saturating_add(1),
            b'}' => braces = braces.saturating_sub(1),
            b'"' => dquotes = dquotes.saturating_add(1),
            b'\'' => squotes = squotes.saturating_add(1),
            _ => {}
        }
    }
    let src_lower = src_s.to_ascii_lowercase();
    f[50] = f32::from(u8::from(parens != 0));
    f[51] = f32::from(u8::from(brackets != 0));
    f[52] = f32::from(u8::from(braces != 0));
    f[53] = f32::from(u8::from(dquotes % 2 == 1));
    f[54] = f32::from(u8::from(squotes % 2 == 1));
    f[55] = f32::from(u8::from(src_s.contains("->")));
    f[56] = f32::from(u8::from(src_s.contains(":=")));
    f[57] = f32::from(u8::from(src_s.contains("::")));
    f[58] = f32::from(u8::from(
        src_s.contains("/ 0") || src_s.contains("/0") || src_s.contains("% 0"),
    ));
    f[59] = f32::from(u8::from(src_lower.contains("requires")));
    f[60] = f32::from(u8::from(src_lower.contains("ensures")));
    f[61] = f32::from(u8::from(
        src_lower.contains("effect")
            || src_lower.contains("handle")
            || src_lower.contains("resume"),
    ));
    f[62] = f32::from(u8::from(src_lower.contains("match ")));
    #[allow(clippy::cast_precision_loss)]
    let line_f = (line_number.min(100_000)) as f32;
    f[63] = 1.0 - 1.0 / (1.0 + line_f / 100.0);
}

fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}
