use crate::action::RewriteAction;
use crate::error::CotError;
use crate::target::TargetProfile;

/// Default maximum byte length permitted inside `<thought>...</thought>`.
pub const DEFAULT_MAX_THOUGHT_BYTES: usize = 512;

/// A single schema-enforced chain-of-thought optimization turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CotTurn {
    pub target: Option<TargetProfile>,
    pub bottleneck: String,
    pub thought: String,
    pub action: RewriteAction,
}

impl CotTurn {
    /// Validates all schema invariants of a `CotTurn`.
    pub fn validate(&self, max_thought_bytes: usize) -> Result<(), CotError> {
        check_single_line_no_control(&self.bottleneck)?;
        if !self.bottleneck.is_empty() && self.bottleneck.trim().is_empty() {
            return Err(CotError::InvalidBottleneck(
                "bottleneck must not be whitespace-only".to_owned(),
            ));
        }
        if self.bottleneck.contains('<') || self.bottleneck.contains('>') {
            return Err(CotError::InvalidBottleneck(
                "bottleneck must not contain angle brackets".to_owned(),
            ));
        }
        check_multiline_no_control(&self.thought)?;
        if has_nested_section_tag(&self.thought) {
            return Err(CotError::MalformedTag(
                "nested section tag inside <thought>".to_owned(),
            ));
        }
        if self.thought.trim().is_empty() {
            return Err(CotError::EmptyThought);
        }
        if self.thought.len() > max_thought_bytes {
            return Err(CotError::ThoughtTooLarge {
                len: self.thought.len(),
                max: max_thought_bytes,
            });
        }
        self.action.validate()?;
        Ok(())
    }

    /// Formats the turn in canonical tagged text form suitable for round-trip
    /// parsing via [`parse_cot_turn`].
    #[must_use]
    pub fn to_canonical_text(&self) -> String {
        let mut out = String::new();
        if let Some(target) = self.target {
            out.push_str(&target.format_header());
            out.push('\n');
        }
        if !self.bottleneck.is_empty() {
            out.push_str("<bottleneck>");
            out.push_str(&self.bottleneck);
            out.push_str("</bottleneck>\n");
        }
        out.push_str("<thought>");
        out.push_str(&self.thought);
        out.push_str("</thought>\n<action>");
        out.push_str(&self.action.to_string());
        out.push_str("</action>");
        out
    }

    /// Serializes the turn as a deterministic single-line JSONL record with
    /// fixed key order (`target`, `bottleneck`, `thought`, `action`).
    #[must_use]
    pub fn to_canonical_jsonl(&self) -> String {
        let mut out = String::with_capacity(96 + self.bottleneck.len() + self.thought.len());
        out.push_str("{\"target\":");
        match self.target {
            Some(profile) => push_json_str(&mut out, profile.as_str()),
            None => out.push_str("null"),
        }
        out.push_str(",\"bottleneck\":");
        push_json_str(&mut out, &self.bottleneck);
        out.push_str(",\"thought\":");
        push_json_str(&mut out, &self.thought);
        out.push_str(",\"action\":");
        push_json_str(&mut out, &self.action.to_string());
        out.push('}');
        out
    }
}

/// Strictly parses a structured CoT turn.
///
/// Accepted grammar (only ASCII spaces and `\n` permitted between sections):
/// 1. Optional `[TARGET <profile>]` header line.
/// 2. Optional `<bottleneck>...</bottleneck>` single-line section.
/// 3. Required non-empty `<thought>...</thought>` section (`<= max_thought_bytes`).
/// 4. Required non-empty `<action>...</action>` section with a valid [`RewriteAction`].
///
/// Rejects disallowed control characters, missing/empty/duplicate/nested tags,
/// oversized thoughts, illegal actions, and any trailing garbage.
pub fn parse_cot_turn(input: &str, max_thought_bytes: usize) -> Result<CotTurn, CotError> {
    check_multiline_no_control(input)?;

    let rest = skip_ws(input);
    let (target, rest) = parse_optional_target(rest)?;
    let (bottleneck, rest) = parse_optional_bottleneck(rest)?;
    let (thought, rest) = parse_required_thought(rest, max_thought_bytes)?;
    let (action, rest) = parse_required_action(rest)?;

    let trailing = skip_ws(rest);
    if !trailing.is_empty() {
        return Err(CotError::TrailingGarbage(snippet(trailing)));
    }

    let turn = CotTurn {
        target,
        bottleneck,
        thought,
        action,
    };
    turn.validate(max_thought_bytes)?;
    Ok(turn)
}

fn parse_optional_target(rest: &str) -> Result<(Option<TargetProfile>, &str), CotError> {
    if !rest.starts_with('[') {
        return Ok((None, rest));
    }
    let line_end = rest.find('\n').unwrap_or(rest.len());
    let line = rest[..line_end].trim_end_matches(' ');
    let profile = TargetProfile::parse_header(line)?;
    let next = skip_ws(&rest[line_end..]);
    if next.starts_with("[TARGET") {
        return Err(CotError::DuplicateTargetHeader);
    }
    Ok((Some(profile), next))
}

fn parse_optional_bottleneck(rest: &str) -> Result<(String, &str), CotError> {
    if !rest.starts_with("<bottleneck>") {
        return Ok((String::new(), rest));
    }
    let (raw_bn, after) = take_tag(rest, "bottleneck")?;
    if raw_bn.contains('\n') {
        return Err(CotError::InvalidBottleneck(
            "bottleneck must be single-line".to_owned(),
        ));
    }
    let bn = raw_bn.trim_matches(' ');
    if bn.is_empty() {
        return Err(CotError::InvalidBottleneck(
            "bottleneck must not be empty".to_owned(),
        ));
    }
    if bn.contains('<') || bn.contains('>') {
        return Err(CotError::InvalidBottleneck(
            "bottleneck must not contain angle brackets".to_owned(),
        ));
    }
    let next = skip_ws(after);
    if next.starts_with("<bottleneck>") {
        return Err(CotError::DuplicateBottleneck);
    }
    Ok((bn.to_owned(), next))
}

fn parse_required_thought(
    rest: &str,
    max_thought_bytes: usize,
) -> Result<(String, &str), CotError> {
    if !rest.starts_with("<thought>") {
        if rest.starts_with("<action>") || rest.is_empty() {
            return Err(CotError::MissingThought);
        }
        return Err(CotError::TrailingGarbage(snippet(rest)));
    }
    let (raw_thought, after_thought) = take_tag(rest, "thought")?;
    if has_nested_section_tag(raw_thought) {
        return Err(CotError::MalformedTag(
            "nested section tag inside <thought>".to_owned(),
        ));
    }
    if raw_thought.len() > max_thought_bytes {
        return Err(CotError::ThoughtTooLarge {
            len: raw_thought.len(),
            max: max_thought_bytes,
        });
    }
    let thought = raw_thought.trim();
    if thought.is_empty() {
        return Err(CotError::EmptyThought);
    }
    Ok((thought.to_owned(), skip_ws(after_thought)))
}

fn has_nested_section_tag(body: &str) -> bool {
    body.contains("<bottleneck>")
        || body.contains("</bottleneck>")
        || body.contains("<thought>")
        || body.contains("</thought>")
        || body.contains("<action>")
        || body.contains("</action>")
}

fn parse_required_action(rest: &str) -> Result<(RewriteAction, &str), CotError> {
    if !rest.starts_with("<action>") {
        if rest.is_empty() {
            return Err(CotError::MissingAction);
        }
        if rest.starts_with("<thought>") {
            return Err(CotError::MalformedTag(
                "duplicate <thought> section".to_owned(),
            ));
        }
        return Err(CotError::TrailingGarbage(snippet(rest)));
    }
    let (raw_action, after_action) = take_tag(rest, "action")?;
    if raw_action.contains('\n') {
        return Err(CotError::InvalidActionSyntax(raw_action.to_owned()));
    }
    if raw_action.contains('<') || raw_action.contains('>') {
        return Err(CotError::MalformedTag(
            "nested angle bracket inside <action>".to_owned(),
        ));
    }
    let action: RewriteAction = raw_action.parse()?;
    Ok((action, after_action))
}

fn is_disallowed_control(ch: char) -> bool {
    ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}')
}

fn check_multiline_no_control(s: &str) -> Result<(), CotError> {
    for (idx, ch) in s.char_indices() {
        if is_disallowed_control(ch) && ch != '\n' {
            return Err(CotError::ControlChar {
                byte_offset: idx,
                code: ch as u32,
            });
        }
    }
    Ok(())
}

fn check_single_line_no_control(s: &str) -> Result<(), CotError> {
    for (idx, ch) in s.char_indices() {
        if is_disallowed_control(ch) {
            return Err(CotError::ControlChar {
                byte_offset: idx,
                code: ch as u32,
            });
        }
    }
    Ok(())
}

fn skip_ws(s: &str) -> &str {
    s.trim_start_matches([' ', '\n'])
}

fn take_tag<'a>(input: &'a str, name: &str) -> Result<(&'a str, &'a str), CotError> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let Some(after_open) = input.strip_prefix(&open) else {
        return Err(CotError::MalformedTag(format!("expected {open}")));
    };
    let Some(close_idx) = after_open.find(&close) else {
        return Err(CotError::MalformedTag(format!("unclosed {open}")));
    };
    let body = &after_open[..close_idx];
    let rest = &after_open[close_idx + close.len()..];
    Ok((body, rest))
}

fn snippet(s: &str) -> String {
    let limit = 40;
    let mut end = s.len().min(limit);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

/// Appends a JSON-escaped string literal (including quotes) per RFC 8259.
pub(crate) fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                use core::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
