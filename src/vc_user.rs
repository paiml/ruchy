//! User-supplied Lean 4 proof validation and obligation bridging (#744).
//!
//! User proofs are statically checked for soundness escapes, isolated inside
//! `namespace RuchyUserProofs ... end RuchyUserProofs`, and verified by Lean's
//! kernel against Ruchy's canonical obligation signatures and `#print axioms`.

use crate::ir::Module;
use crate::oblige::Obligation;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::io::Read;

/// Isolated namespace wrapping user-supplied Lean 4 theorems.
pub const USER_NS: &str = "RuchyUserProofs";

/// Maximum accepted size of a user Lean proof file (256 KiB).
pub const MAX_USER_BYTES: usize = 256 * 1024;

/// Maximum `Int` variables to instantiate for 1-arg and 2-arg helper lemmas,
/// and maximum total helper instantiations emitted per obligation.
const MAX_UNARY_VARS: usize = 12;
const MAX_BINARY_VARS: usize = 6;
const MAX_HELPER_STEPS: usize = 64;

/// Identifiers forbidden anywhere (including as dot-separated segments) in
/// user-supplied Lean 4 proofs to prevent soundness escapes, metaprogramming,
/// stdout spoofing, namespace escape, and core-type shadowing.
const FORBIDDEN: &[&str] = &[
    // Proof escapes / unsoundness
    "sorry",
    "admit",
    "sorryAx",
    "axiom",
    "opaque",
    "constant",
    "unsafe",
    "partial",
    "native_decide",
    "ofReduceBool",
    "ofReduceNat",
    "trustCompiler",
    "implemented_by",
    "extern",
    "skipKernelTC",
    "debug",
    "lcProof",
    "lcErased",
    "lcCast",
    "lcUnreachable",
    // Stdout / trace / diagnostic tactics
    "trace",
    "trace_state",
    "dbg_trace",
    "show_term",
    // Commands / metaprogramming / environment mutation
    "set_option",
    "import",
    "export",
    "open",
    "attribute",
    "namespace",
    "end",
    "section",
    "variable",
    "universe",
    "universes",
    "include",
    "omit",
    "mutual",
    "noncomputable",
    "deriving",
    "private",
    "protected",
    "local",
    "scoped",
    "notation",
    "infix",
    "infixl",
    "infixr",
    "prefix",
    "postfix",
    "syntax",
    "macro",
    "macro_rules",
    "elab",
    "elab_rules",
    "run_elab",
    "term_elab",
    "command_elab",
    "builtin_syntax",
    "builtin_macro",
    "builtin_elab",
    "builtin_tactic",
    "builtin_notation",
    "builtin_infix",
    "builtin_infixl",
    "builtin_infixr",
    "builtin_prefix",
    "builtin_postfix",
    "declare_syntax_cat",
    "run_cmd",
    "run_meta",
    "run_tac",
    "init",
    "builtin_init",
    "initialize",
    "builtin_initialize",
    "register_simp_attr",
    "simproc",
    "dsimproc",
    "simproc_decl",
    "dsimproc_decl",
    "builtin_simproc",
    "builtin_dsimproc",
    "unif_hint",
    // Non-theorem declarations (prevent shadowing Int, Not, <=, etc.)
    "def",
    "abbrev",
    "structure",
    "inductive",
    "class",
    "instance",
    "coinductive",
    "example",
    // Namespace escape
    "_root_",
    USER_NS,
];

/// Validated user-supplied Lean 4 proof bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserProofs {
    source: String,
    obligations: BTreeSet<String>,
    helpers: Vec<(String, usize)>,
    all_theorems: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Ident(String),
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Colon,
    Assign,
    Other,
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '\'' | '.')
}

fn is_plain_theorem_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    is_ident_start(first)
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '\''))
        && !matches!(name, "theorem" | "by" | "where" | "in" | "let")
}

fn check_chars(source: &str) -> Result<(), String> {
    if source.len() > MAX_USER_BYTES {
        return Err(format!(
            "user Lean proofs exceed {MAX_USER_BYTES} byte limit ({} bytes)",
            source.len()
        ));
    }
    if source.contains("/--/") || source.contains("/-!/") {
        return Err(
            "ambiguous doc-comment opener `/--/` or `/-!/` is forbidden in user Lean proofs".into(),
        );
    }
    for c in source.chars() {
        if matches!(c, '«' | '»') {
            return Err(
                "escaped identifier delimiters `«`/`»` are forbidden in user Lean proofs".into(),
            );
        }
        let bad_ctrl = c.is_control() && !matches!(c, '\n' | '\r' | '\t');
        let bad_bidi = matches!(
            c,
            '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}'
        );
        if bad_ctrl || bad_bidi {
            return Err(format!(
                "forbidden control or invisible character U+{:04X} in user Lean proofs",
                c as u32
            ));
        }
    }
    Ok(())
}

/// Length of a Lean 4 block/doc comment opener at `i`: 3 for `/--` or `/-!`,
/// 2 for `/-`, or 0 otherwise.
fn block_comment_open_len(bytes: &[u8], i: usize) -> usize {
    if bytes.get(i) != Some(&b'/') || bytes.get(i + 1) != Some(&b'-') {
        return 0;
    }
    if matches!(bytes.get(i + 2), Some(b'-' | b'!')) {
        3
    } else {
        2
    }
}

fn skip_block_comment(bytes: &[u8], mut i: usize) -> Result<usize, String> {
    let mut depth = 1usize;
    i += block_comment_open_len(bytes, i);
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
    if depth > 0 {
        return Err("unclosed block comment `/-` in user Lean proofs".into());
    }
    Ok(i)
}

fn scan_ident(source: &str, mut i: usize) -> Result<(Tok, usize), String> {
    let bytes = source.as_bytes();
    let start = i;
    while i < bytes.len() {
        let ch = source[i..].chars().next().unwrap_or('\0');
        let ok = if i == start {
            is_ident_start(ch)
        } else {
            is_ident_continue(ch)
        };
        if !ok {
            break;
        }
        i += ch.len_utf8();
    }
    let ident = &source[start..i];
    for seg in ident.split('.') {
        if FORBIDDEN.contains(&seg) || seg.starts_with("builtin_") {
            return Err(format!("forbidden token `{seg}` in user Lean proofs"));
        }
    }
    Ok((Tok::Ident(ident.to_string()), i))
}

fn punct_tok(bytes: &[u8], i: usize) -> Option<(Tok, usize)> {
    let (tok, len) = match bytes[i] {
        b'(' => (Tok::LParen, 1),
        b')' => (Tok::RParen, 1),
        b'{' => (Tok::LBrace, 1),
        b'}' => (Tok::RBrace, 1),
        b'[' => (Tok::LBracket, 1),
        b']' => (Tok::RBracket, 1),
        b':' if bytes.get(i + 1) == Some(&b'=') => (Tok::Assign, 2),
        b':' => (Tok::Colon, 1),
        _ => return None,
    };
    Some((tok, i + len))
}

fn skip_line_comment(bytes: &[u8], mut i: usize) -> usize {
    i += 2;
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    i
}

fn skip_trivia(bytes: &[u8], i: usize) -> Result<Option<usize>, String> {
    let b = bytes[i];
    if b.is_ascii_whitespace() {
        return Ok(Some(i + 1));
    }
    if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
        return Ok(Some(skip_line_comment(bytes, i)));
    }
    if block_comment_open_len(bytes, i) > 0 {
        return Ok(Some(skip_block_comment(bytes, i)?));
    }
    Ok(None)
}

fn next_token(source: &str, bytes: &[u8], i: usize) -> Result<(Option<Tok>, usize), String> {
    if let Some(next) = skip_trivia(bytes, i)? {
        return Ok((None, next));
    }
    match bytes[i] {
        b'"' => Err("string literals (`\"`) are forbidden in user Lean proofs".into()),
        b'\'' => Err("character literals (`'`) are forbidden in user Lean proofs".into()),
        b'#' => Err("forbidden `#` command in user Lean proofs".into()),
        b'@' if bytes.get(i + 1) == Some(&b'[') => {
            Err("forbidden attribute `@[` in user Lean proofs".into())
        }
        _ => {
            if let Some((tok, next)) = punct_tok(bytes, i) {
                return Ok((Some(tok), next));
            }
            let ch = source[i..].chars().next().unwrap_or('\0');
            if is_ident_start(ch) {
                let (tok, next) = scan_ident(source, i)?;
                Ok((Some(tok), next))
            } else {
                Ok((Some(Tok::Other), i + ch.len_utf8()))
            }
        }
    }
}

fn tokenize(source: &str) -> Result<Vec<Tok>, String> {
    let bytes = source.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let (tok, next) = next_token(source, bytes, i)?;
        if let Some(t) = tok {
            out.push(t);
        }
        i = next;
    }
    Ok(out)
}

/// Parses one `(x y : Int)` binder group starting after `(`.
/// Returns `(var_count, next_index)` on match.
fn parse_int_group(tokens: &[Tok], mut idx: usize) -> Option<(usize, usize)> {
    let mut names = 0usize;
    while matches!(tokens.get(idx), Some(Tok::Ident(_))) {
        names += 1;
        idx += 1;
    }
    let is_colon = matches!(tokens.get(idx), Some(Tok::Colon));
    let is_int = matches!(tokens.get(idx + 1), Some(Tok::Ident(t)) if t == "Int");
    let is_close = matches!(tokens.get(idx + 2), Some(Tok::RParen));
    (names > 0 && is_colon && is_int && is_close).then_some((names, idx + 3))
}

/// Parses parenthesized `Int` binders between `theorem <name>` and the
/// top-level `:`. Returns `Some(arity)` if every binder is a plain `Int`
/// variable and `arity <= 2`; otherwise `None`.
fn parse_int_arity(tokens: &[Tok], mut idx: usize) -> Option<usize> {
    let mut arity = 0usize;
    while let Some(tok) = tokens.get(idx) {
        match tok {
            Tok::Colon => return (arity <= 2).then_some(arity),
            Tok::LParen => {
                let (names, next) = parse_int_group(tokens, idx + 1)?;
                arity += names;
                idx = next;
            }
            _ => return None,
        }
    }
    None
}

fn check_leading_theorem(tokens: &[Tok]) -> Result<(), String> {
    let Some(first) = tokens.first() else {
        return Err("user Lean proofs file contains no `theorem` declarations".into());
    };
    if !matches!(first, Tok::Ident(s) if s == "theorem") {
        return Err("user Lean proofs must begin with a `theorem` declaration".into());
    }
    Ok(())
}

fn validate_theorem_name<'a>(
    tokens: &'a [Tok],
    idx: usize,
    seen: &mut BTreeSet<String>,
) -> Result<&'a str, String> {
    let Some(Tok::Ident(name)) = tokens.get(idx + 1) else {
        return Err("expected theorem name after `theorem`".into());
    };
    if !is_plain_theorem_name(name) {
        return Err(format!("invalid theorem name `{name}` in user Lean proofs"));
    }
    if !seen.insert(name.clone()) {
        return Err(format!("duplicate theorem `{name}` in user Lean proofs"));
    }
    Ok(name.as_str())
}

fn update_depth(tok: &Tok, depth: &mut usize) -> Result<(), String> {
    match tok {
        Tok::LParen | Tok::LBrace | Tok::LBracket => *depth += 1,
        Tok::RParen | Tok::RBrace | Tok::RBracket => {
            *depth = depth
                .checked_sub(1)
                .ok_or_else(|| "unmatched closing delimiter in user Lean proofs".to_string())?;
        }
        _ => {}
    }
    Ok(())
}

impl UserProofs {
    /// Validates and parses a user-supplied Lean 4 proof source string.
    pub fn parse(source: &str) -> Result<Self, String> {
        check_chars(source)?;
        let tokens = tokenize(source)?;
        check_leading_theorem(&tokens)?;
        let mut obligations = BTreeSet::new();
        let mut helpers = Vec::new();
        let mut seen = BTreeSet::new();
        let mut all_theorems = Vec::new();
        let mut depth = 0usize;
        for (idx, tok) in tokens.iter().enumerate() {
            update_depth(tok, &mut depth)?;
            if matches!(tok, Tok::Ident(s) if s == "theorem") && depth == 0 {
                let name = validate_theorem_name(&tokens, idx, &mut seen)?;
                if name.starts_with("ob_") {
                    obligations.insert(name.to_string());
                } else if let Some(arity) = parse_int_arity(&tokens, idx + 2) {
                    helpers.push((name.to_string(), arity));
                }
                all_theorems.push(name.to_string());
            }
        }
        if depth != 0 {
            return Err("unclosed delimiter in user Lean proofs".into());
        }
        if all_theorems.is_empty() {
            return Err("user Lean proofs file contains no `theorem` declarations".into());
        }
        Ok(Self {
            source: source.to_string(),
            obligations,
            helpers,
            all_theorems,
        })
    }

    /// Reads and validates a user-supplied Lean 4 proof file from disk with a
    /// bounded read (`MAX_USER_BYTES + 1`) before allocating.
    pub fn from_file(path: &str) -> Result<Self, String> {
        let file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
        let mut buf = Vec::new();
        file.take((MAX_USER_BYTES + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| format!("{path}: {e}"))?;
        if buf.len() > MAX_USER_BYTES {
            return Err(format!(
                "{path}: user Lean proofs exceed {MAX_USER_BYTES} byte limit"
            ));
        }
        let src = String::from_utf8(buf).map_err(|e| format!("{path}: invalid UTF-8: {e}"))?;
        Self::parse(&src).map_err(|e| format!("{path}: {e}"))
    }

    /// Whether the user supplied a direct proof for obligation theorem `thm`.
    pub fn has_obligation(&self, thm: &str) -> bool {
        self.obligations.contains(thm)
    }

    /// Whether the user supplied any auto-instantiable helper theorems.
    pub fn has_helpers(&self) -> bool {
        !self.helpers.is_empty()
    }

    /// All theorem names declared in the user file.
    pub fn theorem_names(&self) -> &[String] {
        &self.all_theorems
    }

    /// Emits the isolated `namespace RuchyUserProofs ... end RuchyUserProofs` block.
    fn emit_prelude(&self, out: &mut String) {
        let _ = write!(
            out,
            "\nnamespace {USER_NS}\n{}\nend {USER_NS}\n",
            self.source.trim_end()
        );
    }

    /// Emits the tactic body bridging Ruchy's canonical `thm` signature to
    /// `RuchyUserProofs.{thm}`.
    fn direct_proof(&self, thm: &str, sig: &str) -> String {
        let (vars, hyps) = binder_names(sig);
        let mut all_args = vars.clone();
        all_args.extend(hyps.iter().cloned());
        let call = |args: &[String]| {
            if args.is_empty() {
                format!("exact {USER_NS}.{thm}")
            } else {
                format!("exact {USER_NS}.{thm} {}", args.join(" "))
            }
        };
        if hyps.is_empty() {
            format!("  {}\n", call(&all_args))
        } else {
            format!("  first\n  | {}\n  | {}\n", call(&all_args), call(&vars))
        }
    }

    /// Emits a bounded tactic branch instantiating user helper facts on the
    /// obligation's `Int` variables followed by `omega`.
    fn helper_branch(&self, sig: &str) -> Option<String> {
        if self.helpers.is_empty() {
            return None;
        }
        let (vars, _) = binder_names(sig);
        let mut steps = Vec::new();
        for (name, arity) in &self.helpers {
            push_helper_steps(name, *arity, &vars, &mut steps);
            if steps.len() >= MAX_HELPER_STEPS {
                break;
            }
        }
        if steps.is_empty() {
            return None;
        }
        steps.push("omega".into());
        Some(format!("({})", steps.join("; ")))
    }
}

fn push_step(steps: &mut Vec<String>, line: String) -> bool {
    if steps.len() >= MAX_HELPER_STEPS {
        return false;
    }
    steps.push(line);
    true
}

fn push_helper_steps(name: &str, arity: usize, vars: &[String], steps: &mut Vec<String>) {
    match arity {
        0 => {
            push_step(steps, format!("have _ := {USER_NS}.{name}"));
        }
        1 => {
            for v in vars.iter().take(MAX_UNARY_VARS) {
                if !push_step(steps, format!("have _ := {USER_NS}.{name} {v}")) {
                    return;
                }
            }
        }
        2 if vars.len() <= MAX_BINARY_VARS => {
            for u in vars {
                for v in vars {
                    if !push_step(steps, format!("have _ := {USER_NS}.{name} {u} {v}")) {
                        return;
                    }
                }
            }
        }
        _ => {}
    }
}

/// Rewrites one theorem block emitted by `vc::file` to bridge direct user
/// proofs or append user helper-lemma instantiation after the existing tactic.
fn rewrite_theorem_body(thm: &str, sig: &str, body: &str, user: &UserProofs) -> String {
    if user.has_obligation(thm) {
        return user.direct_proof(thm, sig);
    }
    if body.contains("repeat' constructor") {
        return body.to_string();
    }
    let Some(helper) = user.helper_branch(sig) else {
        return body.to_string();
    };
    if body.starts_with("  first\n") {
        format!("{body}  | {helper}\n")
    } else if body.trim().contains('\n') {
        let mut indented = String::new();
        for line in body.lines() {
            let _ = writeln!(indented, "    {}", line.trim_start());
        }
        format!("  first\n  | (\n{indented}  )\n  | {helper}\n")
    } else {
        let orig = body.trim();
        format!("  first\n  | ({orig})\n  | {helper}\n")
    }
}

/// Generates the Lean 4 obligation file for `module`, attaching validated
/// user-supplied Lean 4 proofs isolated in `namespace RuchyUserProofs` and
/// bridged against Ruchy's canonical obligation signatures.
pub fn file_with_proofs(module: &Module, found: &[Obligation], user: &UserProofs) -> String {
    let base = crate::vc::file(module, found);
    let mut out = format!(
        "-- The user-assisted obligations of a ruchy program, for Lean {}.\n\
         -- User proofs are isolated in `{USER_NS}` and verified by Lean's kernel\n\
         -- against Ruchy's canonical obligation signatures.\n",
        crate::vc::LEAN_VERSION
    );
    user.emit_prelude(&mut out);
    // Skip the 3-line default header of `vc::file`.
    let mut rest = base.splitn(4, '\n').nth(3).unwrap_or("");
    while let Some(pos) = rest.find("\ntheorem ") {
        out.push_str(&rest[..pos + 1]);
        rest = &rest[pos + 1..];
        let Some((hdr, after_hdr)) = rest.split_once(" := by\n") else {
            break;
        };
        let Some((body, after_body)) = after_hdr.split_once("#print axioms ") else {
            break;
        };
        let thm_and_sig = hdr.strip_prefix("theorem ").unwrap_or(hdr);
        let split_at = thm_and_sig
            .find([' ', '\n', ':'])
            .unwrap_or(thm_and_sig.len());
        let (thm, sig) = thm_and_sig.split_at(split_at);
        let new_body = rewrite_theorem_body(thm, sig, body, user);
        let _ = write!(out, "{hdr} := by\n{new_body}#print axioms ");
        rest = after_body;
    }
    out.push_str(rest);
    out
}

/// Extracts `(int_vars, hyp_names)` from a signature produced by `Walk::format_lean`.
fn binder_names(sig: &str) -> (Vec<String>, Vec<String>) {
    let head = sig.split_once(" :\n    ").map_or(sig, |(h, _)| h);
    let mut vars = Vec::new();
    let mut hyps = Vec::new();
    let mut skip_first = false;
    if let Some(first) = head.lines().next() {
        if let Some((names, _)) = first
            .strip_prefix(" (")
            .and_then(|rest| rest.split_once(" : Int)"))
        {
            if !names.contains(':') && !names.trim().is_empty() {
                for v in names.split_whitespace() {
                    vars.push(v.to_string());
                }
                skip_first = true;
            }
        }
    }
    for line in head.lines().skip(usize::from(skip_first)) {
        if let Some(rest) = line.trim_start().strip_prefix('(') {
            if let Some((name, _)) = rest.split_once(" : ") {
                hyps.push(name.trim().to_string());
            }
        }
    }
    (vars, hyps)
}
