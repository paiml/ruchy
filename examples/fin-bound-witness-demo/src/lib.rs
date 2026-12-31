//! Deterministic `Fin n` bound witness checker demo (`#738`).
//!
//! Validates function signatures containing dependent index types `Fin n`
//! (symbolic length variables or static non-zero lengths) and length-indexed
//! vector parameters `Vec T n`.
//!
//! A signature is accepted if and only if:
//! - all identifiers are valid ASCII identifiers without control or Bidi
//!   characters,
//! - parameter counts and type nesting depths stay within strict static bounds,
//! - parameter names are unique,
//! - no uninhabited `Fin 0` type appears anywhere in the signature, and
//! - every symbolic length variable `n` referenced by any `Fin n` in any
//!   parameter or return type is witnessed by at least one top-level
//!   `Vec T n` parameter.
//!
//! Accepted signatures produce a bounded canonical RFC 8259 JSON receipt and a
//! pure-Rust FIPS 180-4 SHA-256 digest.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Maximum number of parameters permitted in a single function signature.
pub const MAX_PARAMS: usize = 32;

/// Maximum length in bytes of any function, parameter, or size identifier.
pub const MAX_IDENT_LEN: usize = 64;

/// Maximum recursive nesting depth for compound types (`Vec`, `Tuple`).
pub const MAX_NESTING_DEPTH: usize = 16;

/// Maximum number of elements permitted in a single `Tuple` type.
pub const MAX_TUPLE_ELEMS: usize = 16;

/// Maximum byte length of a canonical JSON verification receipt.
pub const MAX_RECEIPT_BYTES: usize = 4096;

/// Length expression for `Fin` and `Vec` dependent types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SizeExpr {
    /// Symbolic length variable (for example, `n`).
    Var(String),
    /// Static compile-time length constant (for example, `8`).
    Const(u64),
}

/// Type expression supported by the `Fin n` witness checker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeExpr {
    /// Signed integer scalar.
    Int,
    /// Natural number scalar.
    Nat,
    /// Boolean scalar.
    Bool,
    /// Unit type.
    Unit,
    /// Dependent bounded index `Fin n` representing values in `0..n`.
    Fin(SizeExpr),
    /// Length-indexed vector `Vec T n`.
    Vec {
        /// Element type `T`.
        elem: Box<TypeExpr>,
        /// Vector length `n`.
        len: SizeExpr,
    },
    /// Heterogeneous tuple type.
    Tuple(Vec<TypeExpr>),
}

/// Named function parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamSpec {
    /// Parameter identifier.
    pub name: String,
    /// Parameter type expression.
    pub ty: TypeExpr,
}

/// Function signature submitted to the `Fin n` witness checker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnSignature {
    /// Function identifier.
    pub name: String,
    /// Ordered parameter list.
    pub params: Vec<ParamSpec>,
    /// Return type expression.
    pub ret: TypeExpr,
}

/// Mapping from a witnessed symbolic length variable to the parameter names
/// whose top-level `Vec T n` types witness it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WitnessBinding {
    /// Symbolic length variable name.
    pub var: String,
    /// Sorted parameter names that witness `var`.
    pub witness_params: Vec<String>,
}

/// Canonical verification receipt produced for an accepted function signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationReceipt {
    /// Verified function name.
    pub fn_name: String,
    /// Number of parameters in the signature.
    pub param_count: usize,
    /// All symbolic length variables witnessed by top-level `Vec T n` parameters.
    pub witnessed_vars: Vec<WitnessBinding>,
    /// All symbolic length variables referenced by `Fin n` types (sorted, unique).
    pub symbolic_fin_vars: Vec<String>,
    /// All static non-zero `Fin k` bounds referenced in the signature (sorted, unique).
    pub static_fin_bounds: Vec<u64>,
    /// Canonical RFC 8259 JSON representation of this receipt.
    pub canonical_json: String,
    /// Lowercase hex FIPS 180-4 SHA-256 digest of `canonical_json`.
    pub sha256: String,
}

/// Fail-closed validation errors returned by [`verify_signature`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WitnessError {
    /// An identifier contains a forbidden control or bidirectional character.
    ForbiddenControlChar {
        /// Where the offending identifier appeared.
        context: String,
        /// Unicode scalar value of the forbidden character.
        codepoint: u32,
    },
    /// An identifier is empty, exceeds [`MAX_IDENT_LEN`], or has invalid syntax.
    InvalidIdentifier {
        /// Where the offending identifier appeared.
        context: String,
        /// Explanation of why the identifier is invalid.
        reason: String,
    },
    /// Two parameters share the same identifier.
    DuplicateParam(String),
    /// Parameter count exceeds [`MAX_PARAMS`].
    TooManyParams {
        /// Actual number of parameters provided.
        actual: usize,
        /// Maximum permitted parameter count.
        max: usize,
    },
    /// Type nesting depth exceeds [`MAX_NESTING_DEPTH`].
    TypeNestingTooDeep {
        /// Maximum permitted depth.
        max: usize,
    },
    /// Tuple element count exceeds [`MAX_TUPLE_ELEMS`].
    TupleTooLarge {
        /// Actual tuple arity.
        actual: usize,
        /// Maximum permitted tuple arity.
        max: usize,
    },
    /// Uninhabited `Fin 0` type encountered.
    ZeroStaticFinBound {
        /// Where `Fin 0` appeared.
        context: String,
    },
    /// Symbolic `Fin n` variable is not witnessed by any top-level `Vec T n` parameter.
    UnwitnessedFinVar {
        /// Unwitnessed symbolic variable name.
        var: String,
        /// Where the unwitnessed `Fin` appeared.
        context: String,
    },
    /// Serialized receipt would exceed `max_bytes`.
    ReceiptTooLarge {
        /// Maximum permitted byte length.
        max_bytes: usize,
    },
    /// Frozen golden verification suite mismatch.
    GoldenMismatch(String),
}

impl fmt::Display for WitnessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ForbiddenControlChar { context, codepoint } => {
                write!(
                    f,
                    "forbidden control or bidi character U+{codepoint:04X} in {context}"
                )
            }
            Self::InvalidIdentifier { context, reason } => {
                write!(f, "invalid identifier in {context}: {reason}")
            }
            Self::DuplicateParam(name) => write!(f, "duplicate parameter name: {name}"),
            Self::TooManyParams { actual, max } => {
                write!(f, "too many parameters: {actual} exceeds maximum {max}")
            }
            Self::TypeNestingTooDeep { max } => {
                write!(f, "type nesting depth exceeds maximum {max}")
            }
            Self::TupleTooLarge { actual, max } => {
                write!(f, "tuple arity {actual} exceeds maximum {max}")
            }
            Self::ZeroStaticFinBound { context } => {
                write!(f, "uninhabited Fin 0 bound in {context}")
            }
            Self::UnwitnessedFinVar { var, context } => {
                write!(
                    f,
                    "unwitnessed Fin {var} in {context}: no top-level Vec T {var} parameter"
                )
            }
            Self::ReceiptTooLarge { max_bytes } => {
                write!(f, "canonical JSON receipt exceeds {max_bytes} bytes")
            }
            Self::GoldenMismatch(msg) => write!(f, "golden verification mismatch: {msg}"),
        }
    }
}

impl std::error::Error for WitnessError {}

/// Returns `true` if `ch` is a C0, DEL, C1, LS (`U+2028`), PS (`U+2029`), or
/// Unicode Bidi control character.
pub fn is_forbidden_control_or_bidi(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x061C
            | 0x200E
            | 0x200F
            | 0x2028
            | 0x2029
            | 0x202A..=0x202E
            | 0x2066..=0x2069
    )
}

/// Validates a function, parameter, or symbolic length identifier.
pub fn validate_ident(ident: &str, context: &str) -> Result<(), WitnessError> {
    for ch in ident.chars() {
        if is_forbidden_control_or_bidi(ch) {
            return Err(WitnessError::ForbiddenControlChar {
                context: context.to_owned(),
                codepoint: ch as u32,
            });
        }
    }
    if ident.is_empty() {
        return Err(WitnessError::InvalidIdentifier {
            context: context.to_owned(),
            reason: "identifier must not be empty".to_owned(),
        });
    }
    if ident.len() > MAX_IDENT_LEN {
        return Err(WitnessError::InvalidIdentifier {
            context: context.to_owned(),
            reason: format!("length {} exceeds maximum {MAX_IDENT_LEN}", ident.len()),
        });
    }
    let bytes = ident.as_bytes();
    if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') {
        return Err(WitnessError::InvalidIdentifier {
            context: context.to_owned(),
            reason: "identifier must start with ASCII letter or '_'".to_owned(),
        });
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(WitnessError::InvalidIdentifier {
            context: context.to_owned(),
            reason: "identifier must contain only ASCII alphanumerics and '_'".to_owned(),
        });
    }
    Ok(())
}

fn validate_and_collect_type(
    ty: &TypeExpr,
    context: &str,
    depth: usize,
    symbolic_fin_vars: &mut BTreeMap<String, String>,
    static_fin_bounds: &mut BTreeSet<u64>,
) -> Result<(), WitnessError> {
    if depth > MAX_NESTING_DEPTH {
        return Err(WitnessError::TypeNestingTooDeep {
            max: MAX_NESTING_DEPTH,
        });
    }
    match ty {
        TypeExpr::Int | TypeExpr::Nat | TypeExpr::Bool | TypeExpr::Unit => Ok(()),
        TypeExpr::Fin(SizeExpr::Const(0)) => Err(WitnessError::ZeroStaticFinBound {
            context: context.to_owned(),
        }),
        TypeExpr::Fin(SizeExpr::Const(k)) => {
            static_fin_bounds.insert(*k);
            Ok(())
        }
        TypeExpr::Fin(SizeExpr::Var(var)) => {
            validate_ident(var, context)?;
            symbolic_fin_vars
                .entry(var.clone())
                .or_insert_with(|| context.to_owned());
            Ok(())
        }
        TypeExpr::Vec { elem, len } => {
            if let SizeExpr::Var(var) = len {
                validate_ident(var, context)?;
            }
            validate_and_collect_type(
                elem,
                context,
                depth + 1,
                symbolic_fin_vars,
                static_fin_bounds,
            )
        }
        TypeExpr::Tuple(elems) => {
            if elems.len() > MAX_TUPLE_ELEMS {
                return Err(WitnessError::TupleTooLarge {
                    actual: elems.len(),
                    max: MAX_TUPLE_ELEMS,
                });
            }
            for elem in elems {
                validate_and_collect_type(
                    elem,
                    context,
                    depth + 1,
                    symbolic_fin_vars,
                    static_fin_bounds,
                )?;
            }
            Ok(())
        }
    }
}

/// Verifies a function signature using the default [`MAX_RECEIPT_BYTES`] limit.
pub fn verify_signature(sig: &FnSignature) -> Result<VerificationReceipt, WitnessError> {
    verify_signature_with_limit(sig, MAX_RECEIPT_BYTES)
}

/// Verifies a function signature and bounds the serialized canonical JSON
/// receipt to `max_receipt_bytes` before every append.
pub fn verify_signature_with_limit(
    sig: &FnSignature,
    max_receipt_bytes: usize,
) -> Result<VerificationReceipt, WitnessError> {
    validate_ident(&sig.name, "function name")?;

    if sig.params.len() > MAX_PARAMS {
        return Err(WitnessError::TooManyParams {
            actual: sig.params.len(),
            max: MAX_PARAMS,
        });
    }

    let mut seen_params: BTreeSet<&str> = BTreeSet::new();
    let mut witnessed_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut symbolic_fin_refs: BTreeMap<String, String> = BTreeMap::new();
    let mut static_fin_bounds: BTreeSet<u64> = BTreeSet::new();

    for param in &sig.params {
        validate_ident(&param.name, "parameter name")?;
        if !seen_params.insert(param.name.as_str()) {
            return Err(WitnessError::DuplicateParam(param.name.clone()));
        }
        let ctx = format!("parameter '{}'", param.name);
        validate_and_collect_type(
            &param.ty,
            &ctx,
            0,
            &mut symbolic_fin_refs,
            &mut static_fin_bounds,
        )?;
        // Only top-level `Vec T n` parameters witness symbolic length variable `n`.
        if let TypeExpr::Vec {
            len: SizeExpr::Var(var),
            ..
        } = &param.ty
        {
            witnessed_map
                .entry(var.clone())
                .or_default()
                .push(param.name.clone());
        }
    }

    validate_and_collect_type(
        &sig.ret,
        "return type",
        0,
        &mut symbolic_fin_refs,
        &mut static_fin_bounds,
    )?;

    for (var, ctx) in &symbolic_fin_refs {
        if !witnessed_map.contains_key(var) {
            return Err(WitnessError::UnwitnessedFinVar {
                var: var.clone(),
                context: ctx.clone(),
            });
        }
    }

    let mut witnessed_vars = Vec::with_capacity(witnessed_map.len());
    for (var, mut witness_params) in witnessed_map {
        witness_params.sort();
        witnessed_vars.push(WitnessBinding {
            var,
            witness_params,
        });
    }

    let symbolic_fin_vars: Vec<String> = symbolic_fin_refs.into_keys().collect();
    let static_fin_bounds_vec: Vec<u64> = static_fin_bounds.into_iter().collect();

    let canonical_json = render_canonical_receipt_json(
        &sig.name,
        sig.params.len(),
        &witnessed_vars,
        &symbolic_fin_vars,
        &static_fin_bounds_vec,
        max_receipt_bytes,
    )?;
    let sha256 = sha256_hex(canonical_json.as_bytes());

    Ok(VerificationReceipt {
        fn_name: sig.name.clone(),
        param_count: sig.params.len(),
        witnessed_vars,
        symbolic_fin_vars,
        static_fin_bounds: static_fin_bounds_vec,
        canonical_json,
        sha256,
    })
}

struct BoundedJsonWriter {
    buf: String,
    max_bytes: usize,
}

impl BoundedJsonWriter {
    fn new(max_bytes: usize) -> Self {
        Self {
            buf: String::new(),
            max_bytes,
        }
    }

    fn push_raw(&mut self, s: &str) -> Result<(), WitnessError> {
        if self.buf.len().saturating_add(s.len()) > self.max_bytes {
            return Err(WitnessError::ReceiptTooLarge {
                max_bytes: self.max_bytes,
            });
        }
        self.buf.push_str(s);
        Ok(())
    }

    fn push_json_string(&mut self, s: &str) -> Result<(), WitnessError> {
        self.push_raw("\"")?;
        for ch in s.chars() {
            match ch {
                '"' => self.push_raw("\\\"")?,
                '\\' => self.push_raw("\\\\")?,
                '\x08' => self.push_raw("\\b")?,
                '\x0C' => self.push_raw("\\f")?,
                '\n' => self.push_raw("\\n")?,
                '\r' => self.push_raw("\\r")?,
                '\t' => self.push_raw("\\t")?,
                c if is_forbidden_control_or_bidi(c) => {
                    let escaped = format!("\\u{:04x}", c as u32);
                    self.push_raw(&escaped)?;
                }
                c => {
                    let mut utf8 = [0u8; 4];
                    let encoded = c.encode_utf8(&mut utf8);
                    self.push_raw(encoded)?;
                }
            }
        }
        self.push_raw("\"")
    }

    fn finish(self) -> String {
        self.buf
    }
}

fn render_canonical_receipt_json(
    fn_name: &str,
    param_count: usize,
    witnessed_vars: &[WitnessBinding],
    symbolic_fin_vars: &[String],
    static_fin_bounds: &[u64],
    max_receipt_bytes: usize,
) -> Result<String, WitnessError> {
    let mut w = BoundedJsonWriter::new(max_receipt_bytes);
    w.push_raw("{\"fn_name\":")?;
    w.push_json_string(fn_name)?;
    w.push_raw(",\"param_count\":")?;
    w.push_raw(&param_count.to_string())?;
    w.push_raw(",\"static_fin_bounds\":[")?;
    for (i, bound) in static_fin_bounds.iter().enumerate() {
        if i > 0 {
            w.push_raw(",")?;
        }
        w.push_raw(&bound.to_string())?;
    }
    w.push_raw("],\"status\":\"accepted\",\"symbolic_fin_vars\":[")?;
    for (i, var) in symbolic_fin_vars.iter().enumerate() {
        if i > 0 {
            w.push_raw(",")?;
        }
        w.push_json_string(var)?;
    }
    w.push_raw("],\"witnessed_vars\":[")?;
    for (i, binding) in witnessed_vars.iter().enumerate() {
        if i > 0 {
            w.push_raw(",")?;
        }
        w.push_raw("{\"var\":")?;
        w.push_json_string(&binding.var)?;
        w.push_raw(",\"witness_params\":[")?;
        for (j, p) in binding.witness_params.iter().enumerate() {
            if j > 0 {
                w.push_raw(",")?;
            }
            w.push_json_string(p)?;
        }
        w.push_raw("]}")?;
    }
    w.push_raw("]}")?;
    Ok(w.finish())
}

/// Computes the pure-Rust FIPS 180-4 SHA-256 digest of `data`.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let off = i * 4;
            *word =
                u32::from_be_bytes([chunk[off], chunk[off + 1], chunk[off + 2], chunk[off + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Computes the lowercase hex FIPS 180-4 SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256_bytes(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// A golden accepted scenario with its frozen expected SHA-256 receipt digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldenScenario {
    /// Human-readable scenario identifier.
    pub id: &'static str,
    /// Function signature under test.
    pub signature: FnSignature,
    /// Frozen expected SHA-256 digest of the canonical JSON receipt.
    pub expected_sha256: &'static str,
}

/// Summary returned by [`verify_all`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiteSummary {
    /// Verified receipts for all golden accepted scenarios.
    pub receipts: Vec<VerificationReceipt>,
    /// Number of adversarial refusal cases verified.
    pub refusals_verified: usize,
}

fn param(name: &str, ty: TypeExpr) -> ParamSpec {
    ParamSpec {
        name: name.to_owned(),
        ty,
    }
}

fn vec_var(elem: TypeExpr, var: &str) -> TypeExpr {
    TypeExpr::Vec {
        elem: Box::new(elem),
        len: SizeExpr::Var(var.to_owned()),
    }
}

fn fin_var(var: &str) -> TypeExpr {
    TypeExpr::Fin(SizeExpr::Var(var.to_owned()))
}

fn fin_const(k: u64) -> TypeExpr {
    TypeExpr::Fin(SizeExpr::Const(k))
}

/// Returns the frozen golden accepted scenarios for the `Fin n` witness demo.
pub fn golden_scenarios() -> Vec<GoldenScenario> {
    vec![
        GoldenScenario {
            id: "vec_get",
            signature: FnSignature {
                name: "vec_get".to_owned(),
                params: vec![
                    param("xs", vec_var(TypeExpr::Int, "n")),
                    param("i", fin_var("n")),
                ],
                ret: TypeExpr::Int,
            },
            expected_sha256: "cac37344d4a0d4339bd6abe79c92b06af2a43e9aa6d67e9050f098a186f95e70",
        },
        GoldenScenario {
            id: "vec_swap_indices",
            signature: FnSignature {
                name: "vec_swap_indices".to_owned(),
                params: vec![
                    param("xs", vec_var(TypeExpr::Int, "n")),
                    param("i", fin_var("n")),
                    param("j", fin_var("n")),
                ],
                ret: TypeExpr::Tuple(vec![fin_var("n"), fin_var("n")]),
            },
            expected_sha256: "aa8c7da6ca4c500a178091ab5a0432936673c410053483e8525a0fe1ff6c255a",
        },
        GoldenScenario {
            id: "matrix_cell",
            signature: FnSignature {
                name: "matrix_cell".to_owned(),
                params: vec![
                    param("rows", vec_var(TypeExpr::Int, "r")),
                    param("cols", vec_var(TypeExpr::Int, "c")),
                    param("ri", fin_var("r")),
                    param("ci", fin_var("c")),
                ],
                ret: TypeExpr::Int,
            },
            expected_sha256: "290c5ff7ed60da45b43a1e7833dcd8a1f5db4d600ecc7e9bcfe31f1e87e776a0",
        },
        GoldenScenario {
            id: "static_nonzero_fin",
            signature: FnSignature {
                name: "static_nonzero_fin".to_owned(),
                params: vec![param("slot", fin_const(8))],
                ret: fin_const(4),
            },
            expected_sha256: "01a337a06fe8aac00219d8d7fee1ce3323620ad4c98da9fd3c4c81436f8ab996",
        },
        GoldenScenario {
            id: "nested_fin_in_vec",
            signature: FnSignature {
                name: "nested_fin_in_vec".to_owned(),
                params: vec![
                    param("xs", vec_var(fin_var("n"), "n")),
                    param("fallback", fin_var("n")),
                ],
                ret: fin_var("n"),
            },
            expected_sha256: "338074a163626de385fcf7d138770b338db8ac2fbf49f138c966049b0006f36f",
        },
        GoldenScenario {
            id: "pure_scalar_fn",
            signature: FnSignature {
                name: "pure_scalar_fn".to_owned(),
                params: vec![param("a", TypeExpr::Int), param("b", TypeExpr::Nat)],
                ret: TypeExpr::Bool,
            },
            expected_sha256: "aad79cb10e5d1a2ef0b9d7c5b20f440ba1e542aa473770404c7a9cb190be8b34",
        },
    ]
}

/// Computes receipts for all golden scenarios without comparing against frozen
/// digests (used by `--print-digests`).
pub fn compute_golden_receipts() -> Result<Vec<(String, VerificationReceipt)>, WitnessError> {
    let mut out = Vec::new();
    for scenario in golden_scenarios() {
        let receipt = verify_signature(&scenario.signature)?;
        out.push((scenario.id.to_owned(), receipt));
    }
    Ok(out)
}

/// Runs all golden accepted scenarios (checking frozen SHA-256 digests) and all
/// adversarial refusal checks.
pub fn verify_all() -> Result<SuiteSummary, WitnessError> {
    let mut receipts = Vec::new();
    for scenario in golden_scenarios() {
        let receipt = verify_signature(&scenario.signature)?;
        if receipt.sha256 != scenario.expected_sha256 {
            return Err(WitnessError::GoldenMismatch(format!(
                "scenario '{}': expected sha256 {}, got {}",
                scenario.id, scenario.expected_sha256, receipt.sha256
            )));
        }
        receipts.push(receipt);
    }

    let refusals_verified = verify_adversarial_refusals()?;
    Ok(SuiteSummary {
        receipts,
        refusals_verified,
    })
}

fn assert_refusal<F>(sig: &FnSignature, pred: F, msg: &str) -> Result<(), WitnessError>
where
    F: FnOnce(&WitnessError) -> bool,
{
    match verify_signature(sig) {
        Err(ref err) if pred(err) => Ok(()),
        _ => Err(WitnessError::GoldenMismatch(msg.to_owned())),
    }
}

fn verify_witness_refusals() -> Result<usize, WitnessError> {
    assert_refusal(
        &FnSignature {
            name: "bad_unwitnessed_param".to_owned(),
            params: vec![param("i", fin_var("n"))],
            ret: TypeExpr::Int,
        },
        |e| matches!(e, WitnessError::UnwitnessedFinVar { var, .. } if var == "n"),
        "expected UnwitnessedFinVar for unwitnessed parameter Fin n",
    )?;
    assert_refusal(
        &FnSignature {
            name: "bad_unwitnessed_ret".to_owned(),
            params: vec![param("xs", vec_var(TypeExpr::Int, "m"))],
            ret: fin_var("n"),
        },
        |e| matches!(e, WitnessError::UnwitnessedFinVar { var, .. } if var == "n"),
        "expected UnwitnessedFinVar for unwitnessed return Fin n",
    )?;
    assert_refusal(
        &FnSignature {
            name: "bad_ret_vec_witness".to_owned(),
            params: vec![param("i", fin_var("n"))],
            ret: vec_var(TypeExpr::Int, "n"),
        },
        |e| matches!(e, WitnessError::UnwitnessedFinVar { var, .. } if var == "n"),
        "expected UnwitnessedFinVar when Vec T n only appears in return type",
    )?;
    assert_refusal(
        &FnSignature {
            name: "bad_nested_vec_witness".to_owned(),
            params: vec![
                param("grid", vec_var(vec_var(TypeExpr::Int, "m"), "n")),
                param("col", fin_var("m")),
            ],
            ret: TypeExpr::Int,
        },
        |e| matches!(e, WitnessError::UnwitnessedFinVar { var, .. } if var == "m"),
        "expected UnwitnessedFinVar for inner nested Vec length",
    )?;
    assert_refusal(
        &FnSignature {
            name: "bad_fin_zero_param".to_owned(),
            params: vec![param("i", fin_const(0))],
            ret: TypeExpr::Int,
        },
        |e| matches!(e, WitnessError::ZeroStaticFinBound { .. }),
        "expected ZeroStaticFinBound for Fin 0 parameter",
    )?;
    assert_refusal(
        &FnSignature {
            name: "bad_fin_zero_ret".to_owned(),
            params: vec![param("x", TypeExpr::Int)],
            ret: fin_const(0),
        },
        |e| matches!(e, WitnessError::ZeroStaticFinBound { .. }),
        "expected ZeroStaticFinBound for Fin 0 return",
    )?;
    Ok(6)
}

fn verify_input_and_bound_refusals() -> Result<usize, WitnessError> {
    assert_refusal(
        &FnSignature {
            name: "bad_dup".to_owned(),
            params: vec![
                param("xs", vec_var(TypeExpr::Int, "n")),
                param("xs", fin_var("n")),
            ],
            ret: TypeExpr::Int,
        },
        |e| matches!(e, WitnessError::DuplicateParam(name) if name == "xs"),
        "expected DuplicateParam for duplicate parameter name",
    )?;
    assert_refusal(
        &FnSignature {
            name: String::new(),
            params: vec![],
            ret: TypeExpr::Unit,
        },
        |e| matches!(e, WitnessError::InvalidIdentifier { .. }),
        "expected InvalidIdentifier for empty function name",
    )?;
    assert_refusal(
        &FnSignature {
            name: "bad_\u{202E}name".to_owned(),
            params: vec![],
            ret: TypeExpr::Unit,
        },
        |e| {
            matches!(
                e,
                WitnessError::ForbiddenControlChar {
                    codepoint: 0x202E,
                    ..
                }
            )
        },
        "expected ForbiddenControlChar for U+202E Bidi RLO",
    )?;

    let too_many: Vec<ParamSpec> = (0..=MAX_PARAMS)
        .map(|idx| param(&format!("p{idx}"), TypeExpr::Int))
        .collect();
    assert_refusal(
        &FnSignature {
            name: "bad_arity".to_owned(),
            params: too_many,
            ret: TypeExpr::Unit,
        },
        |e| matches!(e, WitnessError::TooManyParams { .. }),
        "expected TooManyParams for excessive parameter count",
    )?;

    let tiny_limit_sig = FnSignature {
        name: "vec_get".to_owned(),
        params: vec![
            param("xs", vec_var(TypeExpr::Int, "n")),
            param("i", fin_var("n")),
        ],
        ret: TypeExpr::Int,
    };
    if !matches!(
        verify_signature_with_limit(&tiny_limit_sig, 32),
        Err(WitnessError::ReceiptTooLarge { max_bytes: 32 })
    ) {
        return Err(WitnessError::GoldenMismatch(
            "expected ReceiptTooLarge when receipt exceeds max_bytes".to_owned(),
        ));
    }
    Ok(5)
}

fn verify_adversarial_refusals() -> Result<usize, WitnessError> {
    Ok(verify_witness_refusals()? + verify_input_and_bound_refusals()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_fips_180_4_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn accepts_witnessed_fin_param_and_emits_canonical_json() {
        let sig = FnSignature {
            name: "vec_get".to_owned(),
            params: vec![
                param("xs", vec_var(TypeExpr::Int, "n")),
                param("i", fin_var("n")),
            ],
            ret: TypeExpr::Int,
        };
        let receipt = verify_signature(&sig).expect("witnessed signature must pass");
        assert_eq!(receipt.fn_name, "vec_get");
        assert_eq!(receipt.param_count, 2);
        assert_eq!(receipt.symbolic_fin_vars, vec!["n".to_owned()]);
        assert!(receipt.static_fin_bounds.is_empty());
        assert_eq!(
            receipt.witnessed_vars,
            vec![WitnessBinding {
                var: "n".to_owned(),
                witness_params: vec!["xs".to_owned()],
            }]
        );
        assert_eq!(
            receipt.canonical_json,
            "{\"fn_name\":\"vec_get\",\"param_count\":2,\"static_fin_bounds\":[],\"status\":\"accepted\",\"symbolic_fin_vars\":[\"n\"],\"witnessed_vars\":[{\"var\":\"n\",\"witness_params\":[\"xs\"]}]}"
        );
        assert_eq!(
            receipt.sha256,
            sha256_hex(receipt.canonical_json.as_bytes())
        );
    }

    #[test]
    fn accepts_multiple_witnesses_for_same_var_sorted() {
        let sig = FnSignature {
            name: "dot_at".to_owned(),
            params: vec![
                param("rhs", vec_var(TypeExpr::Int, "n")),
                param("lhs", vec_var(TypeExpr::Int, "n")),
                param("idx", fin_var("n")),
            ],
            ret: TypeExpr::Int,
        };
        let receipt = verify_signature(&sig).expect("multiple witnesses must pass");
        assert_eq!(receipt.witnessed_vars.len(), 1);
        assert_eq!(
            receipt.witnessed_vars[0].witness_params,
            vec!["lhs".to_owned(), "rhs".to_owned()]
        );
    }

    #[test]
    fn accepts_static_nonzero_fin_without_vec() {
        let sig = FnSignature {
            name: "fixed_slot".to_owned(),
            params: vec![param("idx", fin_const(16))],
            ret: fin_const(4),
        };
        let receipt = verify_signature(&sig).expect("static non-zero Fin must pass");
        assert_eq!(receipt.static_fin_bounds, vec![4, 16]);
        assert!(receipt.symbolic_fin_vars.is_empty());
        assert!(receipt.witnessed_vars.is_empty());
    }

    #[test]
    fn accepts_fin_in_return_tuple_when_witnessed_by_param() {
        let sig = FnSignature {
            name: "pair_idx".to_owned(),
            params: vec![param("xs", vec_var(TypeExpr::Int, "n"))],
            ret: TypeExpr::Tuple(vec![fin_var("n"), TypeExpr::Bool]),
        };
        let receipt = verify_signature(&sig).expect("witnessed return tuple Fin must pass");
        assert_eq!(receipt.symbolic_fin_vars, vec!["n".to_owned()]);
    }

    #[test]
    fn refuses_unwitnessed_fin_in_parameter() {
        let sig = FnSignature {
            name: "orphan_fin".to_owned(),
            params: vec![param("i", fin_var("n"))],
            ret: TypeExpr::Int,
        };
        let err = verify_signature(&sig).unwrap_err();
        assert_eq!(
            err,
            WitnessError::UnwitnessedFinVar {
                var: "n".to_owned(),
                context: "parameter 'i'".to_owned(),
            }
        );
    }

    #[test]
    fn refuses_unwitnessed_fin_in_return_type() {
        let sig = FnSignature {
            name: "orphan_ret".to_owned(),
            params: vec![param("xs", vec_var(TypeExpr::Int, "m"))],
            ret: fin_var("n"),
        };
        let err = verify_signature(&sig).unwrap_err();
        assert_eq!(
            err,
            WitnessError::UnwitnessedFinVar {
                var: "n".to_owned(),
                context: "return type".to_owned(),
            }
        );
    }

    #[test]
    fn refuses_vec_in_return_type_as_witness() {
        let sig = FnSignature {
            name: "ret_vec_only".to_owned(),
            params: vec![param("i", fin_var("n"))],
            ret: vec_var(TypeExpr::Int, "n"),
        };
        assert!(matches!(
            verify_signature(&sig),
            Err(WitnessError::UnwitnessedFinVar { ref var, .. }) if var == "n"
        ));
    }

    #[test]
    fn refuses_nested_vec_length_as_witness() {
        let sig = FnSignature {
            name: "nested_vec".to_owned(),
            params: vec![
                param("grid", vec_var(vec_var(TypeExpr::Int, "m"), "n")),
                param("col", fin_var("m")),
            ],
            ret: TypeExpr::Int,
        };
        assert!(matches!(
            verify_signature(&sig),
            Err(WitnessError::UnwitnessedFinVar { ref var, .. }) if var == "m"
        ));
    }

    #[test]
    fn refuses_tuple_nested_vec_length_as_witness() {
        let sig = FnSignature {
            name: "tuple_nested_vec".to_owned(),
            params: vec![
                param(
                    "pair",
                    TypeExpr::Tuple(vec![vec_var(TypeExpr::Int, "n"), TypeExpr::Bool]),
                ),
                param("idx", fin_var("n")),
            ],
            ret: TypeExpr::Int,
        };
        assert!(matches!(
            verify_signature(&sig),
            Err(WitnessError::UnwitnessedFinVar { ref var, .. }) if var == "n"
        ));
    }

    #[test]
    fn refuses_zero_static_fin_bound() {
        let sig = FnSignature {
            name: "empty_fin".to_owned(),
            params: vec![param("i", fin_const(0))],
            ret: TypeExpr::Unit,
        };
        assert!(matches!(
            verify_signature(&sig),
            Err(WitnessError::ZeroStaticFinBound { .. })
        ));
    }

    #[test]
    fn refuses_duplicate_parameter_names() {
        let sig = FnSignature {
            name: "dup_params".to_owned(),
            params: vec![param("x", TypeExpr::Int), param("x", TypeExpr::Bool)],
            ret: TypeExpr::Unit,
        };
        assert_eq!(
            verify_signature(&sig),
            Err(WitnessError::DuplicateParam("x".to_owned()))
        );
    }

    #[test]
    fn refuses_empty_and_malformed_identifiers() {
        for bad in [
            "",
            "1abc",
            "foo-bar",
            "foo bar",
            "a".repeat(MAX_IDENT_LEN + 1).as_str(),
        ] {
            let sig = FnSignature {
                name: bad.to_owned(),
                params: vec![],
                ret: TypeExpr::Unit,
            };
            assert!(
                matches!(
                    verify_signature(&sig),
                    Err(WitnessError::InvalidIdentifier { .. })
                ),
                "expected InvalidIdentifier for {bad:?}"
            );
        }
    }

    #[test]
    fn refuses_c0_del_c1_ls_ps_and_bidi_controls() {
        let bad_chars = [
            '\x00', '\x1B', '\x7F', '\u{0085}', '\u{061C}', '\u{200E}', '\u{200F}', '\u{2028}',
            '\u{2029}', '\u{202E}', '\u{2066}', '\u{2069}',
        ];
        for ch in bad_chars {
            let sig = FnSignature {
                name: format!("fn_{ch}_x"),
                params: vec![],
                ret: TypeExpr::Unit,
            };
            assert_eq!(
                verify_signature(&sig),
                Err(WitnessError::ForbiddenControlChar {
                    context: "function name".to_owned(),
                    codepoint: ch as u32,
                }),
                "expected ForbiddenControlChar for U+{:04X}",
                ch as u32
            );
        }
    }

    #[test]
    fn refuses_excessive_parameter_count() {
        let params: Vec<ParamSpec> = (0..=MAX_PARAMS)
            .map(|i| param(&format!("p{i}"), TypeExpr::Int))
            .collect();
        let sig = FnSignature {
            name: "too_many".to_owned(),
            params,
            ret: TypeExpr::Unit,
        };
        assert_eq!(
            verify_signature(&sig),
            Err(WitnessError::TooManyParams {
                actual: MAX_PARAMS + 1,
                max: MAX_PARAMS,
            })
        );
    }

    #[test]
    fn refuses_excessive_type_nesting_and_tuple_arity() {
        let mut ty = TypeExpr::Int;
        for _ in 0..=MAX_NESTING_DEPTH {
            ty = TypeExpr::Vec {
                elem: Box::new(ty),
                len: SizeExpr::Const(1),
            };
        }
        let deep_sig = FnSignature {
            name: "deep".to_owned(),
            params: vec![param("v", ty)],
            ret: TypeExpr::Unit,
        };
        assert_eq!(
            verify_signature(&deep_sig),
            Err(WitnessError::TypeNestingTooDeep {
                max: MAX_NESTING_DEPTH,
            })
        );

        let wide_tuple = FnSignature {
            name: "wide".to_owned(),
            params: vec![param(
                "t",
                TypeExpr::Tuple(vec![TypeExpr::Int; MAX_TUPLE_ELEMS + 1]),
            )],
            ret: TypeExpr::Unit,
        };
        assert_eq!(
            verify_signature(&wide_tuple),
            Err(WitnessError::TupleTooLarge {
                actual: MAX_TUPLE_ELEMS + 1,
                max: MAX_TUPLE_ELEMS,
            })
        );
    }

    #[test]
    fn bounded_json_writer_enforces_limit_before_append() {
        let sig = FnSignature {
            name: "vec_get".to_owned(),
            params: vec![
                param("xs", vec_var(TypeExpr::Int, "n")),
                param("i", fin_var("n")),
            ],
            ret: TypeExpr::Int,
        };
        let full = verify_signature(&sig).expect("default limit must succeed");
        let exact = verify_signature_with_limit(&sig, full.canonical_json.len())
            .expect("exact byte limit must succeed");
        assert_eq!(exact.sha256, full.sha256);
        assert_eq!(
            verify_signature_with_limit(&sig, full.canonical_json.len() - 1),
            Err(WitnessError::ReceiptTooLarge {
                max_bytes: full.canonical_json.len() - 1,
            })
        );
    }

    #[test]
    fn bounded_json_writer_escapes_special_and_bidi_chars() {
        let mut w = BoundedJsonWriter::new(128);
        w.push_json_string("a\"b\\c\n\u{2028}\u{202E}")
            .expect("escaping must fit");
        assert_eq!(w.finish(), "\"a\\\"b\\\\c\\n\\u2028\\u202e\"");
    }

    #[test]
    fn golden_suite_passes_all_scenarios_and_refusals() {
        let summary = verify_all().expect("golden verification suite must pass");
        assert_eq!(summary.receipts.len(), 6);
        assert_eq!(summary.refusals_verified, 11);
    }
}
