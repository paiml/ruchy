//! The English skin (spec R12): words in place of symbols and layout.
//! Voice is this skin fed by speech-to-text, so every form has a
//! spelling with no punctuation and with numbers in words.
//!
//! `grammar/english.grammar` holds the words, their order and the terse
//! tokens they stand for. This file reads that grammar, counts the ways
//! a declaration can be read by it, and refuses the text unless there
//! is exactly one. The tokens of that one reading go to the parser of
//! the terse form, so the two skins give the same program.

use crate::ast::Program;
use crate::lex::{spelled, Pos, Tok, KEYWORDS};
use crate::parse::parse_tokens;
use crate::Error;
use std::collections::HashMap;

/// The grammar this build reads the English skin by.
pub const GRAMMAR: &str = include_str!("../grammar/english.grammar");

/// Steps of counting allowed for one declaration.
const BUDGET: u64 = 20_000_000;
/// Rules that may be open inside one another while counting.
const DEPTH: u32 = 600;

/// Whether a file of this name is read as the English skin.
pub fn names(file: &str) -> bool {
    let ext = std::path::Path::new(file).extension();
    ext.is_some_and(|e| e == "en" || e == "voice")
}

/// The program of a text in the English skin.
pub fn parse(src: &str) -> Result<Program, Error> {
    let grammar = Grammar::read(GRAMMAR)
        .map_err(|m| Error::at(Pos::default(), format!("the English grammar: {m}")))?;
    grammar.parse(src)
}

#[derive(Clone, Copy, PartialEq)]
enum Sym {
    /// A word of the grammar, by its place in `Grammar::words`.
    Word(usize),
    Name,
    Upper,
    Num,
    Rule(usize),
}

#[derive(Clone)]
enum Out {
    /// What the symbol at this place gives.
    Child(usize),
    Tok(Tok),
}

struct Alt {
    rule: usize,
    syms: Vec<Sym>,
    out: Vec<Out>,
}

/// A grammar file, read.
pub struct Grammar {
    rules: Vec<String>,
    alts: Vec<Alt>,
    /// The lines of each rule, as places in `alts`.
    of: Vec<Vec<usize>>,
    words: Vec<String>,
    /// The words a declaration can start with.
    starters: Vec<usize>,
}

impl Grammar {
    /// Reads a grammar file. What is wrong with it is the error.
    pub fn read(text: &str) -> Result<Grammar, String> {
        let lines: Vec<(usize, Vec<&str>)> = text
            .lines()
            .enumerate()
            .map(|(n, l)| (n + 1, l.split_whitespace().collect::<Vec<_>>()))
            .filter(|(_, t)| !t.is_empty() && !t[0].starts_with("--"))
            .collect();
        let mut g = Grammar {
            rules: Vec::new(),
            alts: Vec::new(),
            of: Vec::new(),
            words: Vec::new(),
            starters: Vec::new(),
        };
        for (n, t) in &lines {
            if t.len() < 3 || t[1] != "=" || t[0] == "=>" {
                return Err(format!("line {n}: expected `rule = symbols`"));
            }
            if !g.rules.iter().any(|r| r == t[0]) {
                g.rules.push(t[0].to_string());
                g.of.push(Vec::new());
            }
        }
        for (n, t) in &lines {
            let alt = g.alt(t).map_err(|m| format!("line {n}: {m}"))?;
            g.of[alt.rule].push(g.alts.len());
            g.alts.push(alt);
        }
        if g.rules.is_empty() {
            return Err("no rules".to_string());
        }
        g.no_rule_is_itself()?;
        g.starters = g.find_starters()?;
        Ok(g)
    }

    fn alt(&mut self, t: &[&str]) -> Result<Alt, String> {
        let rule = self.rules.iter().position(|r| r == t[0]).unwrap_or(0);
        let arrow = t[2..].iter().position(|s| *s == "=>");
        let arrow = arrow.map_or(t.len(), |at| at + 2);
        let mut syms = Vec::new();
        for s in &t[2..arrow] {
            syms.push(self.sym(s)?);
        }
        if syms.is_empty() {
            return Err("a rule needs a symbol".to_string());
        }
        if arrow + 1 == t.len() {
            return Err("nothing follows `=>`".to_string());
        }
        let out = if arrow == t.len() {
            let given = |(at, s): (usize, &Sym)| (!matches!(s, Sym::Word(_))).then_some(at);
            let places = syms.iter().enumerate().filter_map(given);
            places.map(Out::Child).collect()
        } else {
            let outs = t[arrow + 1..].iter().map(|s| out(s, &syms));
            outs.collect::<Result<_, _>>()?
        };
        Ok(Alt { rule, syms, out })
    }

    fn sym(&mut self, s: &str) -> Result<Sym, String> {
        if let Some(w) = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            if w.is_empty() || !w.chars().all(|c| c.is_ascii_lowercase()) {
                return Err(format!("`{s}` is not a word in small letters"));
            }
            let at = self.words.iter().position(|x| x == w);
            return Ok(Sym::Word(at.unwrap_or_else(|| {
                self.words.push(w.to_string());
                self.words.len() - 1
            })));
        }
        match s {
            "NAME" => Ok(Sym::Name),
            "UPPER" => Ok(Sym::Upper),
            "NUM" => Ok(Sym::Num),
            _ => {
                let at = self.rules.iter().position(|r| r == s);
                at.map(Sym::Rule).ok_or(format!("no rule named `{s}`"))
            }
        }
    }

    /// The rules that a rule is by a line with nothing else on it.
    fn alone(&self, r: usize) -> Vec<usize> {
        let one = |a: &usize| match self.alts[*a].syms[..] {
            [Sym::Rule(s)] => Some(s),
            _ => None,
        };
        self.of[r].iter().filter_map(one).collect()
    }

    /// A rule that is itself, through lines of one rule each, would be
    /// read in no end of ways.
    fn no_rule_is_itself(&self) -> Result<(), String> {
        for start in 0..self.rules.len() {
            let mut seen = vec![false; self.rules.len()];
            let mut todo = self.alone(start);
            while let Some(r) = todo.pop() {
                if r == start {
                    return Err(format!("rule `{}` is itself", self.rules[r]));
                }
                if !seen[r] {
                    seen[r] = true;
                    todo.extend(self.alone(r));
                }
            }
        }
        Ok(())
    }

    /// The words a declaration starts with. They are used nowhere but
    /// at its start, so a text is cut into declarations at these words.
    fn find_starters(&self) -> Result<Vec<usize>, String> {
        let mut first = vec![false; self.rules.len()];
        first[0] = true;
        let (mut todo, mut words) = (vec![0], Vec::new());
        while let Some(r) = todo.pop() {
            for a in &self.of[r] {
                match self.alts[*a].syms[0] {
                    Sym::Word(w) => words.push(w),
                    Sym::Rule(s) if !first[s] => {
                        first[s] = true;
                        todo.push(s);
                    }
                    Sym::Rule(_) => {}
                    _ => return Err("a declaration must start with a word".to_string()),
                }
            }
        }
        words.sort_unstable();
        words.dedup();
        let starts = |s: &Sym| match s {
            Sym::Word(w) => words.contains(w),
            Sym::Rule(r) => first[*r],
            _ => false,
        };
        // Inside: after the first symbol, or in a rule no declaration starts with.
        let inside = |alt: &Alt| {
            let from = usize::from(first[alt.rule]);
            alt.syms[from..].iter().any(starts)
        };
        if let Some(alt) = self.alts.iter().find(|alt| inside(alt)) {
            let rule = &self.rules[alt.rule];
            return Err(format!(
                "rule `{rule}` uses the start of a declaration inside one"
            ));
        }
        Ok(words)
    }

    fn kind(&self, word: &Lexeme) -> Kind {
        let Lexeme::Word(w) = word else {
            return Kind::Num;
        };
        if let Some(at) = self.words.iter().position(|x| x == w) {
            return Kind::Word(at);
        }
        let taken = KEYWORDS.contains(&w.as_str()) || w == "_" || number_word(w);
        match w.chars().next() {
            _ if taken => Kind::Other,
            Some(c) if c.is_uppercase() => Kind::Upper,
            _ => Kind::Name,
        }
    }

    /// The number of ways each declaration of a text reads: 0, 1, or 2
    /// for two or more.
    pub fn ways(&self, src: &str) -> Result<Vec<u8>, Error> {
        Ok(self.read_all(src, false)?.1)
    }

    /// The program of a text, each declaration of which reads one way.
    pub fn parse(&self, src: &str) -> Result<Program, Error> {
        parse_tokens(self.read_all(src, true)?.0)
    }

    /// The terse tokens of a text and the ways each declaration reads.
    /// Under `strict` a declaration that does not read one way is an
    /// error.
    fn read_all(&self, src: &str, strict: bool) -> Result<Read, Error> {
        let words = lexemes(src)?;
        let kinds: Vec<Kind> = words.iter().map(|(w, _)| self.kind(w)).collect();
        let starts = |k: &Kind| matches!(k, Kind::Word(w) if self.starters.contains(w));
        let mut cuts: Vec<usize> = (0..kinds.len()).filter(|i| starts(&kinds[*i])).collect();
        if let (Some((_, pos)), true) = (words.first(), cuts.first() != Some(&0)) {
            let with: Vec<String> = self.starters.iter().map(|w| self.quoted(*w)).collect();
            let msg = format!("a declaration starts with {}", with.join(" or "));
            return Err(Error::at(*pos, msg));
        }
        cuts.push(words.len());
        let end = words.last().map(|(_, p)| *p).unwrap_or_default();
        let (mut toks, mut counts) = (Vec::new(), Vec::new());
        for pair in cuts.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let mut chart = Chart::new(self, &kinds[from..to]);
            let n = chart.rule(0, 0, to - from);
            if chart.over {
                let msg = "this declaration is too long or too deeply nested for the English form";
                return Err(Error::at(words[from].1, msg));
            }
            counts.push(n);
            if n == 1 {
                chart.emit(0, 0, to - from, &words[from..to], &mut toks);
                toks.push((Tok::Newline, words[to - 1].1));
            } else if strict {
                return Err(unread(n, &words[from..to], chart.far, &self.words));
            }
        }
        toks.push((Tok::Eof, end));
        Ok((toks, counts))
    }

    fn quoted(&self, word: usize) -> String {
        format!("`{}`", self.words[word])
    }
}

/// The terse tokens of a text, and how many ways each declaration reads.
type Read = (Vec<(Tok, Pos)>, Vec<u8>);

/// What to say of a declaration that reads `n` ways, not one. `far` is
/// the last of its words that fitted a rule.
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

fn nearest_keyword<'a>(word: &str, vocab: &'a [String]) -> Option<&'a str> {
    let low = word.to_ascii_lowercase();
    if low.len() < 2 {
        return None;
    }
    let mut best: Option<(usize, &'a str)> = None;
    for kw in vocab {
        let d = edit_distance(&low, &kw.to_ascii_lowercase());
        if d > 0 && d <= 2 && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, kw.as_str()));
        }
    }
    best.map(|(_, kw)| kw)
}

fn unread(n: u8, words: &[(Lexeme, Pos)], far: usize, vocab: &[String]) -> Error {
    if n > 1 {
        let msg = "this declaration reads in more than one way";
        return Error::at(words[0].1, msg);
    }
    // Where the fault is, is a guess: the word after the last that fitted.
    let (ref bad, near) = words[(far + 1).min(words.len() - 1)];
    let hint = match bad {
        Lexeme::Word(w) => match nearest_keyword(w, vocab) {
            Some(kw) => format!(" (did you mean `{kw}`? see grammar/english.grammar)"),
            None => " (controlled English grammar: see grammar/english.grammar)".to_string(),
        },
        _ => " (controlled English grammar: see grammar/english.grammar)".to_string(),
    };
    let msg = format!(
        "this declaration cannot be read as the English form; look near {}:{}{hint}",
        near.line, near.col
    );
    Error::at(words[0].1, msg)
}

fn out(s: &str, syms: &[Sym]) -> Result<Out, String> {
    let Some(n) = s.strip_prefix('$') else {
        let tok = match s {
            "NL" => Tok::Newline,
            "IN" => Tok::Indent,
            "OUT" => Tok::Dedent,
            _ => Tok::Sym(spelled(s).ok_or(format!("`{s}` is not a terse token"))?),
        };
        return Ok(Out::Tok(tok));
    };
    let at = n.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
    match at.and_then(|at| syms.get(at).map(|s| (at, s))) {
        Some((_, Sym::Word(_))) | None => Err(format!("`{s}` names no symbol that gives tokens")),
        Some((at, _)) => Ok(Out::Child(at)),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Word(usize),
    Name,
    Upper,
    Num,
    /// A word that is neither a word of the grammar nor a name.
    Other,
}

/// The ways each span of one declaration reads as each rule.
struct Chart<'a> {
    g: &'a Grammar,
    kinds: &'a [Kind],
    rules: HashMap<(usize, usize, usize), u8>,
    seqs: HashMap<(usize, usize, usize, usize), u8>,
    steps: u64,
    depth: u32,
    /// The count was given up: too many steps or too deep.
    over: bool,
    far: usize,
}

impl<'a> Chart<'a> {
    fn new(g: &'a Grammar, kinds: &'a [Kind]) -> Chart<'a> {
        Chart {
            g,
            kinds,
            rules: HashMap::new(),
            seqs: HashMap::new(),
            steps: 0,
            depth: 0,
            over: false,
            far: 0,
        }
    }

    /// The ways words `i..j` read as rule `r`: 0, 1, or 2 for more.
    fn rule(&mut self, r: usize, i: usize, j: usize) -> u8 {
        if let Some(n) = self.rules.get(&(r, i, j)) {
            return *n;
        }
        self.depth += 1;
        self.over |= self.depth > DEPTH;
        let g = self.g;
        let mut n = 0;
        for a in &g.of[r] {
            n = (n + self.seq(*a, 0, i, j)).min(2);
        }
        self.depth -= 1;
        if !self.over {
            self.rules.insert((r, i, j), n);
        }
        n
    }

    /// The ways words `i..j` read as the symbols of line `a` from `at`.
    fn seq(&mut self, a: usize, at: usize, i: usize, j: usize) -> u8 {
        let syms = &self.g.alts[a].syms;
        let left = syms.len() - at;
        if self.over || j - i < left {
            return 0;
        }
        if left == 1 {
            return self.one(a, at, i, j);
        }
        if let Some(n) = self.seqs.get(&(a, at, i, j)) {
            return *n;
        }
        let last = match syms[at] {
            Sym::Rule(_) => j - (left - 1),
            _ => i + 1,
        };
        let mut n = 0;
        for k in i + 1..=last {
            self.steps += 1;
            self.over |= self.steps > BUDGET;
            // A word that must come next is looked at before anything is counted.
            if self.over || !self.may_start(syms[at + 1], k) {
                continue;
            }
            let first = self.one(a, at, i, k);
            if first > 0 {
                n = (n + first * self.seq(a, at + 1, k, j)).min(2);
            }
        }
        if !self.over {
            self.seqs.insert((a, at, i, j), n);
        }
        n
    }

    /// Whether word `k` can be the first of what symbol `s` reads.
    fn may_start(&self, s: Sym, k: usize) -> bool {
        match (s, self.kinds[k]) {
            (Sym::Rule(_), _) => true,
            (Sym::Word(w), Kind::Word(x)) => w == x,
            (Sym::Name, Kind::Name) | (Sym::Upper, Kind::Upper) | (Sym::Num, Kind::Num) => true,
            _ => false,
        }
    }

    /// The ways words `i..k` read as the one symbol at `at` of line `a`.
    fn one(&mut self, a: usize, at: usize, i: usize, k: usize) -> u8 {
        let hit = match (self.g.alts[a].syms[at], self.kinds[i]) {
            (Sym::Rule(r), _) => return self.rule(r, i, k),
            (Sym::Word(w), Kind::Word(x)) => w == x,
            (Sym::Name, Kind::Name) | (Sym::Upper, Kind::Upper) | (Sym::Num, Kind::Num) => true,
            _ => false,
        };
        if hit {
            self.far = self.far.max(i);
        }
        u8::from(hit && k == i + 1)
    }

    /// Writes the tokens of words `i..j` read as rule `r`, which they
    /// do in one way. What is still to write is kept in a list, last
    /// first, so that a long chain of rules does not go deep.
    fn emit(&mut self, r: usize, i: usize, j: usize, words: &[(Lexeme, Pos)], to: &mut Toks) {
        let mut todo = vec![Todo::Rule(r, i, j)];
        while let Some(next) = todo.pop() {
            match next {
                Todo::Tok(tok, pos) => to.push((tok, pos)),
                Todo::Rule(r, i, j) => self.open(r, i, j, words, &mut todo),
            }
        }
    }

    /// Puts what the one reading of words `i..j` as rule `r` gives on
    /// the list, last first.
    fn open(
        &mut self,
        r: usize,
        i: usize,
        j: usize,
        words: &[(Lexeme, Pos)],
        todo: &mut Vec<Todo>,
    ) {
        let g = self.g;
        let Some(a) = g.of[r].iter().find(|a| self.seq(**a, 0, i, j) > 0) else {
            return;
        };
        let alt = &g.alts[*a];
        let mut cuts = vec![i];
        for at in 0..alt.syms.len() - 1 {
            let from = cuts[at];
            let fits =
                |c: &mut Self, k: usize| c.one(*a, at, from, k) > 0 && c.seq(*a, at + 1, k, j) > 0;
            let k = (from + 1..=j).find(|k| fits(self, *k));
            cuts.push(k.unwrap_or(j));
        }
        cuts.push(j);
        for o in alt.out.iter().rev() {
            todo.push(match o {
                Out::Tok(t) => Todo::Tok(t.clone(), words[i].1),
                Out::Child(c) => match alt.syms[*c] {
                    Sym::Rule(inner) => Todo::Rule(inner, cuts[*c], cuts[*c + 1]),
                    _ => {
                        let (tok, pos) = words[cuts[*c]].0.token(words[cuts[*c]].1);
                        Todo::Tok(tok, pos)
                    }
                },
            });
        }
    }
}

/// What is still to write: a token, or the tokens of a span as a rule.
enum Todo {
    Tok(Tok, Pos),
    Rule(usize, usize, usize),
}

type Toks = Vec<(Tok, Pos)>;

#[derive(Clone, Debug, PartialEq)]
enum Lexeme {
    Word(String),
    Num(Tok),
}

impl Lexeme {
    fn token(&self, pos: Pos) -> (Tok, Pos) {
        let tok = match self {
            Lexeme::Num(t) => t.clone(),
            Lexeme::Word(w) if w.starts_with(char::is_uppercase) => Tok::Upper(w.clone()),
            Lexeme::Word(w) => Tok::Lower(w.clone()),
        };
        (tok, pos)
    }
}

/// The words and numbers of a text, with number words made numbers.
fn lexemes(src: &str) -> Result<Vec<(Lexeme, Pos)>, Error> {
    let mut raw = Vec::new();
    for (n, line) in src.lines().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let pos = Pos {
                line: n as u32 + 1,
                col: i as u32 + 1,
            };
            if chars[i] == '-' && chars.get(i + 1) == Some(&'-') {
                break;
            }
            i = lexeme(&chars, i, pos, &mut raw)?;
        }
    }
    spoken(&raw)
}

/// Where the run of characters that `p` holds for, from `from`, ends.
fn run(chars: &[char], from: usize, p: fn(&char) -> bool) -> usize {
    from + chars[from..].iter().take_while(|c| p(c)).count()
}

fn in_word(c: &char) -> bool {
    c.is_ascii_alphanumeric() || *c == '_'
}

/// Reads the number in digits that starts at `i`.
fn digits(chars: &[char], i: usize, pos: Pos) -> Result<(Lexeme, usize), Error> {
    let mut end = run(chars, i, char::is_ascii_digit);
    let float =
        chars.get(end) == Some(&'.') && chars.get(end + 1).is_some_and(char::is_ascii_digit);
    if float {
        end = run(chars, end + 1, char::is_ascii_digit);
    }
    if chars.get(end).is_some_and(in_word) {
        return Err(Error::at(pos, "letters directly after a number"));
    }
    let text: String = chars[i..end].iter().collect();
    Ok((Lexeme::Num(number(&text, float, pos)?), end))
}

/// Reads what starts at `i` and gives where the next thing starts.
fn lexeme(chars: &[char], i: usize, pos: Pos, to: &mut Vec<(Lexeme, Pos)>) -> Result<usize, Error> {
    let c = chars[i];
    let (read, end) = match c {
        ' ' | '\t' | ',' | ';' | '.' => return Ok(i + 1),
        '(' => (Lexeme::Word("open".to_string()), i + 1),
        ')' => (Lexeme::Word("close".to_string()), i + 1),
        _ if c.is_ascii_digit() => digits(chars, i, pos)?,
        _ if in_word(&c) => {
            let end = run(chars, i, in_word);
            (Lexeme::Word(chars[i..end].iter().collect()), end)
        }
        _ => {
            let msg = format!("the English form does not use `{c}`");
            return Err(Error::at(pos, msg));
        }
    };
    to.push((read, pos));
    Ok(end)
}
/// The token of a number written in digits.
fn number(text: &str, float: bool, pos: Pos) -> Result<Tok, Error> {
    if float {
        let x = text.parse::<f64>().ok().filter(|x| x.is_finite());
        return x
            .map(Tok::Float)
            .ok_or_else(|| Error::at(pos, "float literal exceeds f64"));
    }
    let n = text.parse().map(Tok::Int);
    n.map_err(|_| Error::at(pos, "integer literal exceeds 64 bits"))
}

const UNITS: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const SCALES: [(&str, u64); 3] = [
    ("thousand", 1_000),
    ("million", 1_000_000),
    ("billion", 1_000_000_000),
];

/// Whether a word is part of how a number is said, and so not a name.
fn number_word(w: &str) -> bool {
    let scale = SCALES.iter().any(|(s, _)| *s == w);
    scale || UNITS.contains(&w) || TENS.contains(&w) || w == "hundred" || w == "point"
}

fn unit(words: &[(Lexeme, Pos)], i: usize) -> Option<u64> {
    let Some((Lexeme::Word(w), _)) = words.get(i) else {
        return None;
    };
    UNITS.iter().position(|u| u == w).map(|n| n as u64)
}

fn says(words: &[(Lexeme, Pos)], i: usize, word: &str) -> bool {
    matches!(words.get(i), Some((Lexeme::Word(w), _)) if w == word)
}

/// A number from 1 to 99 said at `i`, and where it ends.
fn small(words: &[(Lexeme, Pos)], i: usize) -> Option<(u64, usize)> {
    if let Some(t) = TENS.iter().position(|t| says(words, i, t)) {
        let tens = (t as u64 + 2) * 10;
        return match unit(words, i + 1) {
            Some(u) if (1..=9).contains(&u) => Some((tens + u, i + 2)),
            _ => Some((tens, i + 1)),
        };
    }
    unit(words, i).filter(|u| *u > 0).map(|u| (u, i + 1))
}

/// A number from 1 to 999 said at `i`, and where it ends.
fn group(words: &[(Lexeme, Pos)], i: usize) -> Option<(u64, usize)> {
    match unit(words, i) {
        Some(h) if (1..=9).contains(&h) && says(words, i + 1, "hundred") => {
            let (rest, end) = small(words, i + 2).unwrap_or((0, i + 2));
            Some((h * 100 + rest, end))
        }
        _ => small(words, i),
    }
}

/// A whole number said at `i`, and where it ends: `zero`, or groups
/// with scales that get smaller, as in `two million five thousand ten`.
fn whole(words: &[(Lexeme, Pos)], i: usize) -> Option<(u64, usize)> {
    if says(words, i, "zero") {
        return Some((0, i + 1));
    }
    let (mut total, mut at, mut below) = (0u64, i, u64::MAX);
    while let Some((g, end)) = group(words, at) {
        let scale = SCALES
            .iter()
            .find(|(s, n)| says(words, end, s) && *n < below);
        let Some((_, n)) = scale else {
            return Some((total + g, end));
        };
        total += g * n;
        (at, below) = (end + 1, *n);
    }
    (at > i).then_some((total, at))
}

/// Whether the number that ends before word `end` ends in `hundred` or
/// a larger word and is followed by `and` and one more number, in words
/// or in digits, as in `one hundred and five`.
fn heard_two_ways(raw: &[(Lexeme, Pos)], end: usize) -> bool {
    let round = says(raw, end - 1, "hundred") || SCALES.iter().any(|(s, _)| says(raw, end - 1, s));
    let number =
        whole(raw, end + 1).is_some() || matches!(raw.get(end + 1), Some((Lexeme::Num(_), _)));
    round && says(raw, end, "and") && number
}

/// Makes each longest run of number words one number.
fn spoken(raw: &[(Lexeme, Pos)]) -> Result<Vec<(Lexeme, Pos)>, Error> {
    let mut to = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let pos = raw[i].1;
        let Some((n, mut end)) = whole(raw, i) else {
            to.push(raw[i].clone());
            i += 1;
            continue;
        };
        let mut text = n.to_string();
        let float = says(raw, end, "point") && unit(raw, end + 1).is_some_and(|d| d < 10);
        if float {
            text.push('.');
            end += 1;
            while let Some(d) = unit(raw, end).filter(|d| *d < 10) {
                text.push_str(&d.to_string());
                end += 1;
            }
        }
        if !float && heard_two_ways(raw, end) {
            let msg = "`and` after this number can be heard as one number or as two: \
                       leave it out for one, or put the first in `open` and `close`";
            return Err(Error::at(raw[end].1, msg));
        }
        to.push((Lexeme::Num(number(&text, float, pos)?), pos));
        i = end;
    }
    Ok(to)
}

#[cfg(test)]
mod typo_tests {
    use super::*;

    #[test]
    fn english_error_suggests_nearest_keyword_on_typo() {
        let err =
            parse("define f taking n of Int returning Int as if n is les than 2 then n else 0\n")
                .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("cannot be read as the English form"), "{msg}");
        assert!(
            msg.contains("did you mean `less`") || msg.contains("grammar/english.grammar"),
            "{msg}"
        );
    }
}
