//! `ruchy replace --report`: one HTML page with what was measured. It
//! loads nothing, runs no script and holds the same facts as JSON.

use super::host::Host;
use super::machine;
use super::measure::Speed;
use super::{Judged, Verdict, SPEC_CASES};
use crate::json::Json;
use crate::lex::{lex, Tok};
use std::fmt::Write;

/// The name and version of the JSON in a page.
const SCHEMA: &str = "ruchy.replace.report/1";

/// What became of the Rust file.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Outcome {
    Written,
    /// With `--dry-run`: it would have been.
    Shown,
    Unchanged,
}

/// A page is made of this and nothing else.
pub(super) struct Report<'a> {
    pub name: &'a str,
    /// The command, with files named without their folders.
    pub command: String,
    pub outcome: Outcome,
    /// The definition and the function before and after.
    pub definition: &'a str,
    pub before: &'a str,
    pub after: &'a str,
    /// The style that is shown: the chosen one, or the nearest to it.
    pub shown: usize,
    pub styles: Vec<&'a str>,
    pub judged: &'a [Judged],
    /// The original against a copy of itself.
    pub copy: &'a [Speed],
    pub shapes: &'a [String],
    pub inputs: u64,
    /// The original gives a wrapped number where the new body panics.
    pub wraps: bool,
    pub new_order: bool,
    pub farthest: Option<&'a str>,
    pub range: Option<(f64, f64)>,
    /// Slices of one size were given one length.
    pub alike: bool,
    /// With `--asm` and `--avx2`: the style of that body, and how it did
    /// against the safe ones.
    pub choice: Option<(&'a str, &'a str)>,
    pub host: Host,
    /// Of Ruchy.
    pub version: &'a str,
    /// The target features both functions are compiled with.
    pub features: &'a [String],
    /// SHA-256 of the Ruchy file and of the Rust file as it was.
    pub sources: [String; 2],
}

/// A text for between tags and in attributes.
fn text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&#39;",
            c => out.push(c),
        }
    }
    out
}

/// The same, with what is between two backticks as code.
fn ticked(raw: &str) -> String {
    let raw = text(raw);
    let mut out = String::new();
    let mut rest = raw.as_str();
    while let Some((before, code, after)) = rest
        .split_once('`')
        .and_then(|(a, b)| b.split_once('`').map(|(b, c)| (a, b, c)))
    {
        let _ = write!(out, "{before}<code>{code}</code>");
        rest = after;
    }
    out + rest
}

/// `1234567` as `1,234,567`.
fn whole(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (k, c) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn word(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Faster => "faster",
        Verdict::Same => "no difference beyond the noise",
        Verdict::Slower => "slower",
    }
}

fn times(ratio: f64) -> String {
    match ratio {
        _ if !ratio.is_finite() || ratio <= 0.0 => "not measured".to_string(),
        100.0.. => format!("{ratio:.0}x"),
        10.0.. => format!("{ratio:.1}x"),
        _ => format!("{ratio:.2}x"),
    }
}

impl Report<'_> {
    fn verdict(&self) -> String {
        let best = &self.judged[self.shown];
        let any_faster = self.judged.iter().any(|j| j.verdict == Verdict::Faster);
        match (self.outcome, best.verdict) {
            (Outcome::Unchanged, Verdict::Faster) => {
                "Faster, not kept: the function was not changed".to_string()
            }
            (Outcome::Unchanged, _) if any_faster => {
                "Faster, not kept: the function was not changed".to_string()
            }
            (Outcome::Unchanged, Verdict::Slower) => {
                "Slower: the function was not changed".to_string()
            }
            (Outcome::Unchanged, _) => {
                "No faster beyond the noise: the function was not changed".to_string()
            }
            (done, how) => format!(
                "{}: the function {}",
                match how {
                    Verdict::Faster => "Faster",
                    _ => "No difference beyond the noise",
                },
                match done {
                    Outcome::Written => "was replaced",
                    _ => "would be replaced (this was a dry run)",
                }
            ),
        }
    }

    /// The body with `unsafe`: what is known of it, and its timings.
    fn choice(&self) -> String {
        let Some((style, said)) = self.choice else {
            return String::new();
        };
        let about = match style {
            machine::STYLE => "It calls machine code. Lean has proven, with a model of the processor, that its bytes give what the definition gives, for every slice. The Rust around them and the safe body beside them are not proven: they were tested, on this processor only.",
            _ => "It has safe Rust twice, in one style or in two. The second is compiled for AVX2 and is called, with one <code>unsafe</code>, where the processor has it. Both were tested as above, and nothing is proven of them.",
        };
        // The nearest body is shown too where nothing was changed.
        let kept = self.outcome != Outcome::Unchanged && self.styles[self.shown] == style;
        let kept = if kept {
            ""
        } else {
            "It was tried and not kept. "
        };
        // `rows512  64 long, one after another: 1.257x`, and what is said of them.
        let speed = |line: &&str| {
            let last = line.rsplit(' ').next().and_then(|w| w.strip_suffix('x'));
            last.is_some_and(|n| n.parse::<f64>().is_ok())
        };
        let (speeds, said): (Vec<&str>, Vec<&str>) = said.lines().map(str::trim).partition(speed);
        let mut out = format!("<h2>The body with <code>unsafe</code></h2>\n<p>{kept}{about}</p>\n");
        for line in said {
            let first = line.chars().next().map_or(0, char::len_utf8);
            let line = line[..first].to_uppercase() + &line[first..];
            let _ = writeln!(out, "<p>{}</p>", ticked(&line));
            if line.ends_with(':') {
                let speeds = text(&speeds.join("\n"));
                let _ = writeln!(out, "<pre tabindex=\"0\">{speeds}</pre>");
            }
        }
        out
    }

    /// What was compared, in words that claim no more than was done.
    fn compared(&self) -> String {
        let mut out = format!(
            "<p>Tested, not proved: {} for {} inputs. The Ruchy interpreter was asked for {} of them.</p>\n",
            if self.new_order {
                "every new body gave the same result as the others"
            } else {
                "every new body gave the result of the original"
            },
            whole(self.inputs),
            whole(SPEC_CASES as u64)
        );
        if self.new_order {
            out += "<p>The definition adds floats in another order than the original, so results may differ from it.";
            if let Some(far) = self.farthest {
                let _ = write!(
                    out,
                    " In a sample the most one moved was {}, which is not a bound.",
                    text(far)
                );
            }
            out += "</p>\n";
        }
        if self.wraps {
            out += "<p>Without overflow checks, as in a release build, the original gives a wrapped number for some inputs where the new body panics.</p>\n";
        }
        if let Some((lo, hi)) = self.range {
            let _ = writeln!(
                out,
                "<p>Whole numbers and timings are for inputs from {lo} to {hi}.</p>"
            );
        }
        if self.alike {
            out +=
                "<p>Slices of one size were given one length. Other lengths were not tried.</p>\n";
        }
        out
    }

    fn code(&self) -> String {
        let after = match self.outcome {
            Outcome::Unchanged => "Rust from Ruchy, not used",
            _ => "Rust from Ruchy",
        };
        let mut out = String::from("<div class=\"code\">\n");
        for (title, code) in [
            ("Ruchy definition", self.definition),
            ("Rust before", self.before),
            (after, self.after),
        ] {
            let _ = writeln!(
                out,
                "<section><h3>{title}</h3><pre tabindex=\"0\" aria-label=\"{title}\"><code>{}</code></pre></section>",
                text(code.trim_end())
            );
        }
        out + "</div>\n"
    }

    fn table(&self) -> String {
        let mut out = String::from("<div class=\"wide\" tabindex=\"0\" role=\"region\" aria-label=\"Every style tried\">\n<table>\n<thead><tr><th>Style</th><th>Calls</th><th class=\"n\">Before, ns</th><th class=\"n\">After, ns</th><th class=\"n\">Speed</th><th>Verdict on the style</th></tr></thead>\n<tbody>\n");
        let noise = ("original, twice", self.copy, "the noise");
        let tried = self.styles.iter().zip(self.judged);
        let tried = tried.map(|(style, j)| (*style, &j.speeds[..], word(j.verdict)));
        for (style, speeds, verdict) in std::iter::once(noise).chain(tried) {
            for (k, (shape, s)) in self.shapes.iter().zip(speeds).enumerate() {
                // The style and its verdict stand once beside all its rows.
                let once = |name: &str, kind: &str| match k {
                    0 => format!(
                        "<{kind} rowspan=\"{}\">{}</{kind}>",
                        speeds.len(),
                        text(name)
                    ),
                    _ => String::new(),
                };
                let _ = writeln!(
                    out,
                    "<tr>{}<td>{}</td><td class=\"n\">{:.2}</td><td class=\"n\">{:.2}</td><td class=\"n\">{}</td>{}</tr>",
                    once(style, "th"), text(shape), s.before, s.after, times(s.ratio), once(verdict, "td")
                );
            }
        }
        out + "</tbody>\n</table>\n</div>\n"
    }

    fn how(&self) -> String {
        let h = &self.host;
        let load = match h.load {
            Some(load) => format!(
                "{load:.1} running programs on {} threads when it ended",
                h.threads
            ),
            None => format!("not known, on {} threads", h.threads),
        };
        let mut options = "opt-level 3, no overflow checks in the timed build".to_string();
        if !self.features.is_empty() {
            let _ = write!(options, ", target features {}", self.features.join(", "));
        }
        let mut out = String::from("<dl>\n");
        for (name, value) in [
            ("Command", self.command.as_str()),
            ("Date (UTC)", &h.date),
            ("Processor", &h.cpu),
            ("System", &h.system),
            ("Load", &load),
            ("Compiler", &h.rustc),
            ("Options", &options),
            ("Ruchy", self.version),
            ("Ruchy file, SHA-256", &self.sources[0]),
            ("Rust file before, SHA-256", &self.sources[1]),
        ] {
            let _ = writeln!(out, "<dt>{name}</dt><dd>{}</dd>", text(value));
        }
        out + "</dl>\n"
    }

    fn json(&self) -> Json {
        let string = |s: &str| Json::Str(s.to_string());
        let number = |n: u64| i64::try_from(n).map_or(Json::Big(n), Json::Int);
        let maybe = |s: Option<Json>| s.unwrap_or(Json::Null);
        let object = |all: Vec<(&str, Json)>| {
            Json::Object(all.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
        };
        let speeds = |all: &[Speed], band: &[f64]| {
            let one = |(k, s): (usize, &Speed)| {
                let mut all = vec![
                    ("calls", string(&self.shapes[k])),
                    ("before_ns", Json::Float(s.before)),
                    ("after_ns", Json::Float(s.after)),
                    ("speed", Json::Float(s.ratio)),
                ];
                if let Some(band) = band.get(k) {
                    all.push(("noise", Json::Float(*band)));
                }
                object(all)
            };
            Json::Array(all.iter().enumerate().map(one).collect())
        };
        let tried = |(style, j): (&&str, &Judged)| {
            object(vec![
                ("style", string(style)),
                ("verdict", string(word(j.verdict))),
                ("timings", speeds(&j.speeds, &j.band)),
            ])
        };
        let outcome = match self.outcome {
            Outcome::Written => "written",
            Outcome::Shown => "dry run",
            Outcome::Unchanged => "unchanged",
        };
        let h = &self.host;
        object(vec![
            ("schema", string(SCHEMA)),
            ("function", string(self.name)),
            ("command", string(&self.command)),
            ("outcome", string(outcome)),
            ("shown", string(self.styles[self.shown])),
            ("inputs", number(self.inputs)),
            ("interpreter_inputs", number(SPEC_CASES as u64)),
            ("new_order", Json::Bool(self.new_order)),
            ("farthest", maybe(self.farthest.map(string))),
            (
                "range",
                maybe(
                    self.range
                        .map(|(a, b)| Json::Array(vec![Json::Float(a), Json::Float(b)])),
                ),
            ),
            ("one_length_for_equal_sizes", Json::Bool(self.alike)),
            ("original_wraps", Json::Bool(self.wraps)),
            (
                "unsafe_body",
                maybe(self.choice.map(|(_, said)| string(said.trim_end()))),
            ),
            ("original_twice", speeds(self.copy, &[])),
            (
                "styles",
                Json::Array(self.styles.iter().zip(self.judged).map(tried).collect()),
            ),
            (
                "target_features",
                Json::Array(self.features.iter().map(|f| string(f)).collect()),
            ),
            ("definition", string(self.definition)),
            ("rust_before", string(self.before)),
            ("rust_after", string(self.after)),
            (
                "host",
                object(vec![
                    ("date", string(&h.date)),
                    ("processor", string(&h.cpu)),
                    ("system", string(&h.system)),
                    ("threads", number(h.threads as u64)),
                    ("load", maybe(h.load.map(Json::Float))),
                    ("compiler", string(&h.rustc)),
                ]),
            ),
            ("ruchy", string(self.version)),
            ("definition_file_sha256", string(&self.sources[0])),
            ("rust_file_sha256", string(&self.sources[1])),
        ])
    }

    pub fn page(&self) -> String {
        let style = self.styles[self.shown];
        // Only strings hold these, and there the escapes mean the same;
        // no text can then end the element.
        let json = self.json().write();
        let json = json
            .replace('&', "\\u0026")
            .replace('<', "\\u003c")
            .replace('>', "\\u003e");
        format!(
            "<!doctype html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>{name}: ruchy replace</title>
<style>
{css}</style>
</head>
<body>
<main>
<h1>{name}</h1>
<p class=\"verdict\">{verdict}</p>
{compared}<h2>Speed of <code>{style}</code> against the original</h2>
<p class=\"soft\">Above 1 is faster. The gray band is what does not count: two copies of the original differed by that much, or it is under 2%. The scale is one of ratios: a bar for twice as fast is as long as one for half as fast.</p>
<div class=\"wide\" tabindex=\"0\" role=\"region\" aria-label=\"Speed\">
{chart}</div>
{choice}<h2>The code</h2>
{code}<h2>Every style tried</h2>
<p class=\"soft\">Nanoseconds for one call. Speed is the middle of many turns in which both ran one after the other, so it is not quite before divided by after. A style is slower if one kind of call is, and faster if one kind is in every start of the program and none is slower. A style that gives the same code as one above it is left out.</p>
{table}<h2>How it was measured</h2>
{how}</main>
<script type=\"application/json\" id=\"report\">{json}</script>
</body>
</html>
",
            name = text(self.name),
            css = include_str!("page.css"),
            verdict = text(&self.verdict()),
            compared = self.compared(),
            choice = self.choice(),
            code = self.code(),
            style = text(style),
            chart = chart(self.shapes, &self.judged[self.shown]),
            table = self.table(),
            how = self.how(),
        )
    }
}

const WIDTH: f64 = 760.0;
/// Where the bars may be, with room for a label at each side.
const PLOT: (f64, f64) = (320.0, 690.0);
const ROW: f64 = 32.0;

/// A bar for each shape from 1 to the speed, on a scale of ratios: twice
/// as fast is as long as half as fast.
fn chart(shapes: &[String], judged: &Judged) -> String {
    let usable = |x: f64| x.is_finite() && x > 0.0;
    let speeds: Vec<f64> = judged.speeds.iter().map(|s| s.ratio).collect();
    let mut far = 1.1f64.ln();
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    for band in judged.band.iter().filter(|x| usable(**x)) {
        far = far.max(band.ln());
    }
    for x in speeds.iter().filter(|x| usable(**x)) {
        (lo, hi) = (lo.min(x.ln()), hi.max(x.ln()));
    }
    (lo, hi) = (lo.min(-far), hi.max(far));
    let at = |x: f64| PLOT.0 + 40.0 + (x.ln() - lo) / (hi - lo) * (PLOT.1 - PLOT.0 - 40.0);
    let (one, low) = (at(1.0), ROW * shapes.len() as f64 + 8.0);
    let said: Vec<String> = shapes
        .iter()
        .zip(&speeds)
        .map(|(shape, x)| format!("{shape}: {}", times(*x)))
        .collect();
    let mut out = format!(
        "<svg viewBox=\"0 0 {WIDTH} {}\" role=\"img\" aria-labelledby=\"chart-title chart-desc\">\n<title id=\"chart-title\">Speed against the original</title>\n<desc id=\"chart-desc\">{}</desc>\n",
        low + 24.0,
        text(&said.join("; "))
    );
    for (k, (shape, x)) in shapes.iter().zip(&speeds).enumerate() {
        let top = ROW * k as f64 + 8.0;
        let _ = writeln!(out, "<g><title>{}</title>", text(&said[k]));
        let _ = writeln!(
            out,
            "<text x=\"0\" y=\"{:.1}\">{}</text>",
            top + 16.5,
            text(shape)
        );
        if let Some(band) = judged.band.get(k).filter(|x| usable(**x)) {
            let (left, right) = (at(1.0 / band), at(*band));
            let _ = writeln!(
                out,
                "<rect class=\"noise\" x=\"{left:.1}\" y=\"{top:.1}\" width=\"{:.1}\" height=\"24\"/>",
                right - left
            );
        }
        if usable(*x) {
            let _ = writeln!(
                out,
                "<path class=\"bar\" d=\"{}\"/>",
                bar(one, at(*x), top + 5.0)
            );
        }
        let (tip, anchor) = match usable(*x) && *x < 1.0 {
            true => (at(*x) - 8.0, "end"),
            false => (if usable(*x) { at(*x) } else { one } + 8.0, "start"),
        };
        let _ = writeln!(
            out,
            "<text x=\"{tip:.1}\" y=\"{:.1}\" text-anchor=\"{anchor}\">{}</text>\n</g>",
            top + 16.5,
            times(*x)
        );
    }
    let _ = writeln!(
        out,
        "<line class=\"one\" x1=\"{one:.1}\" y1=\"4\" x2=\"{one:.1}\" y2=\"{low:.1}\"/>\n<text class=\"tick\" x=\"{one:.1}\" y=\"{:.1}\" text-anchor=\"middle\">1x, the original</text>",
        low + 16.0
    );
    out + "</svg>\n"
}

/// 14 high, square at `from` and round at `to`.
fn bar(from: f64, to: f64, top: f64) -> String {
    let round = (to - from).abs().min(4.0);
    let side = if to < from { round } else { -round };
    format!(
        "M{from:.1} {top:.1}H{:.1}Q{to:.1} {top:.1} {to:.1} {:.1}V{:.1}Q{to:.1} {:.1} {:.1} {:.1}H{from:.1}Z",
        to + side,
        top + round,
        top + 14.0 - round,
        top + 14.0,
        to + side,
        top + 14.0,
    )
}

/// The lines of one definition of a Ruchy file, as the lexer divides it.
/// Other kinds of file are given whole.
pub(super) fn definition(src: &str, name: &str) -> String {
    let tokens = lex(src).unwrap_or_default();
    let real: Vec<usize> = (0..tokens.len())
        .filter(|k| {
            let layout = [Tok::Newline, Tok::Indent, Tok::Dedent, Tok::Eof];
            !layout.contains(&tokens[*k].0)
        })
        .collect();
    // The words that start a declaration are those `Parser::decl` takes. They
    // stand nowhere else at the start of a line, and any other line, such as
    // one with `else` or `|`, belongs to the declaration before it.
    let starts = |k: usize| {
        let first = real[k] == 0 || real[k - 1] + 1 < real[k];
        let word = &tokens[real[k]].0;
        first && matches!(word, Tok::Sym("def" | "total" | "tool" | "type"))
    };
    let mut firsts: Vec<usize> = (0..real.len()).filter(|k| starts(*k)).collect();
    firsts.push(real.len());
    let found = firsts.windows(2).find(|w| {
        let mut words = real[w[0]..w[1]].iter().map(|k| &tokens[*k].0);
        words.any(|t| *t == Tok::Sym("def"))
            && matches!(words.next(), Some(Tok::Lower(def)) if def == name)
    });
    let Some(w) = found else {
        return src.trim_end().to_string();
    };
    let line = |k: usize| tokens[real[k]].1.line as usize;
    let (from, to) = (line(w[0]), line(w[1] - 1));
    let lines: Vec<&str> = src.lines().skip(from - 1).take(to + 1 - from).collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests;
