//! `ruchy replace`: puts a faster body, written from a Ruchy definition,
//! into a function of a Rust file.
//!
//! The function keeps its name, signature and documentation. Its body is
//! replaced only when the new one gives the same result for every input
//! tried, the interpreter agrees, and it is faster by more than two runs
//! of the same code differ. A mark in the first line of the body says
//! which definition it came from; `--check` writes it again and compares.
//! With `--asm` the body may call machine code that Lean has proven, and
//! with `--avx2` the same safe Rust compiled for that. With `--recipes` it
//! also tries Lean-proven rewrite recipes (`inline`, `fuse`, `jam`) on the
//! definition. Compiler-flag schedules are intentionally omitted: flags belong
//! to the crate that takes the code.

use crate::why::{why, why_at};
mod avx2;
mod host;
mod machine;
mod measure;
mod page;
mod ptx;
mod source;
mod trial;

use crate::ir::{Func, Module};
use crate::ordered::Map;
use crate::rust::plain::{self, Lanes, Style};
use crate::types::{Size, Ty};
use crate::value::Value;
use measure::Speeds;
use page::{Outcome, Report};
use source::Found;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MARK: &str = "// ruchy replace ";
/// How much faster a body must be, whatever the noise.
const WIN: f64 = 1.02;
/// Cases for which the interpreter is asked.
const SPEC_CASES: usize = 2000;
/// The most values of one `Vec` parameter in most of those.
const SPEC_LEN: usize = 9;
/// The elements of all the cases with longer ones.
const SPEC_LONG: usize = 200_000;
/// How long the slices of the timings are.
const LENGTHS: [usize; 3] = [32, 1024, 16_384];

#[derive(Default)]
#[cfg_attr(test, derive(Debug))]
struct Args {
    def: String,
    target: String,
    have: String,
    check: bool,
    dry_run: bool,
    allow_tie: bool,
    edition: String,
    range: Option<(f64, f64)>,
    new_order: bool,
    ptx: bool,
    asm: bool,
    avx2: bool,
    recipes: bool,
    lengths: Vec<usize>,
    /// Where to write a page with what was measured.
    page: Option<String>,
}

impl Args {
    /// How long the slices are in the timings of such a command.
    fn usual(&self) -> &'static [usize] {
        match self.asm || self.avx2 {
            true => &machine::LENGTHS,
            false => &LENGTHS,
        }
    }

    /// What a mark says of the order of sums.
    fn order(&self) -> &'static str {
        if self.new_order {
            " new-order"
        } else {
            ""
        }
    }
}

/// An error, and the status to end with.
type Stop = (String, u8);

pub(crate) fn cli(args: &[String], help: &str) -> (Result<String, String>, u8) {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        return (Ok(help.to_string()), 0);
    }
    let done = parse(args).and_then(|a| {
        let done = match (a.check, a.ptx) {
            (true, _) => check(&a),
            (_, true) => kernel(&a),
            _ => replace(&a),
        };
        done.map_err(|e| (e, 1))
    });
    match done {
        Ok(text) => (Ok(text), 0),
        Err((e, status)) => (Err(format!("replace: {}\n", e.trim_end())), status),
    }
}

fn parse(args: &[String]) -> Result<Args, Stop> {
    let mut out = Args {
        edition: "2021".into(),
        ..Args::default()
    };
    let mut files = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || {
            let v = rest.next().cloned();
            v.ok_or_else(|| (format!("`{arg}` takes a value"), 2))
        };
        match arg.as_str() {
            "--check" => out.check = true,
            "--dry-run" => out.dry_run = true,
            "--allow-tie" => out.allow_tie = true,
            "--new-order" => out.new_order = true,
            "--ptx" => out.ptx = true,
            "--asm" => out.asm = true,
            "--avx2" => out.avx2 = true,
            "--recipes" => out.recipes = true,
            "--lengths" => {
                let text = value()?;
                out.lengths = lengths(&text).ok_or((
                    format!("`--lengths {text}` is not a list of whole numbers from 1 to 1000000"),
                    2,
                ))?;
            }
            "--report" => {
                let path = value()?;
                // So that a slip does not write over a source file.
                if !path.ends_with(".html") {
                    return Err((format!("`--report {path}` does not end in `.html`"), 2));
                }
                out.page = Some(path);
            }
            "--use" => out.have = value()?,
            "--edition" => out.edition = value()?,
            "--range" => {
                let text = value()?;
                out.range = Some(range(&text).ok_or((
                    format!("`--range {text}` is not `LOW:HIGH` with LOW below HIGH"),
                    2,
                ))?);
            }
            other if other.starts_with("--") => {
                return Err((format!("unknown option `{other}`"), 2))
            }
            file => files.push(file.to_string()),
        }
    }
    validate_args(&mut out, &files)?;
    Ok(out)
}

fn check_flag_conflicts(out: &Args) -> Result<(), Stop> {
    let any = |flags: &[bool]| flags.iter().any(|&b| b);
    let tuned = any(&[
        out.page.is_some(),
        out.new_order,
        out.allow_tie,
        out.range.is_some(),
    ]);
    let checks = [
        (
            out.check && out.page.is_some(),
            "`--check` measures nothing to report",
        ),
        (
            out.ptx
                && any(&[
                    tuned,
                    out.check,
                    !out.have.is_empty(),
                    !out.lengths.is_empty(),
                ]),
            "`--ptx` goes only with `--dry-run` and `--edition`",
        ),
        (
            out.asm && any(&[out.ptx, out.check, out.new_order, out.allow_tie]),
            "`--asm` goes without `--ptx`, `--check`, `--new-order` and `--allow-tie`",
        ),
        (
            out.avx2 && any(&[out.ptx, out.check, out.asm, out.allow_tie]),
            "`--avx2` goes without `--ptx`, `--check`, `--asm` and `--allow-tie`",
        ),
        (
            out.recipes && any(&[out.ptx, out.check, out.asm, out.avx2]),
            "`--recipes` goes without `--ptx`, `--check`, `--asm` and `--avx2`",
        ),
    ];
    if let Some((_, msg)) = checks.into_iter().find(|(bad, _)| *bad) {
        return Err((msg.into(), 2));
    }
    Ok(())
}

fn validate_args(out: &mut Args, files: &[String]) -> Result<(), Stop> {
    check_flag_conflicts(out)?;
    if out.lengths.is_empty() {
        out.lengths = out.usual().to_vec();
    }
    match (out.check, files) {
        (true, [file]) => out.target.clone_from(file),
        (false, [def, target]) => {
            out.def.clone_from(def);
            out.target.clone_from(target);
        }
        (true, _) => return Err(("`--check` takes one Rust file".into(), 2)),
        _ => return Err(("give `FILE.ruchy:DEF` and `FILE.rs:FN`".into(), 2)),
    }
    Ok(())
}

fn range(text: &str) -> Option<(f64, f64)> {
    let (lo, hi) = text.split_once(':')?;
    let (lo, hi) = (lo.parse::<f64>().ok()?, hi.parse::<f64>().ok()?);
    (lo.is_finite() && hi.is_finite() && lo < hi).then_some((lo, hi))
}

fn lengths(text: &str) -> Option<Vec<usize>> {
    let all: Option<Vec<usize>> = text.split(',').map(|n| n.trim().parse().ok()).collect();
    all.filter(|all| all.iter().all(|n| (1..=1_000_000).contains(n)))
}

/// `file:name`, the name after the last colon.
fn split(text: &str) -> Result<(&str, &str), String> {
    let parts = text
        .rsplit_once(':')
        .filter(|(a, b)| !a.is_empty() && !b.is_empty());
    parts.ok_or_else(|| format!("`{text}` is not `FILE:NAME`"))
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(why_at("read", path))
}

/// The words that are no name in Rust. `self` and `super` begin a path.
const KEYWORDS: [&str; 34] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "static", "struct", "trait", "true", "type", "unsafe", "while", "yield",
];

/// `exp_f64,ln_f64=my_ln`: the built-ins the Rust file has.
/// Names only: a mark that anyone may have edited is one place they are from.
fn have(text: &str) -> Result<Map<String, String>, String> {
    let name = |t: &str| {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        t.chars().all(word) && !t.starts_with(|c: char| c.is_ascii_digit()) && !t.is_empty()
    };
    let one = |t: &str| {
        let (ours, theirs) = t.split_once('=').unwrap_or((t, t));
        let (ours, theirs) = (ours.trim(), theirs.trim());
        // `sqrt_f64=return` would leave out what the definition says.
        let word = |t: &str| t != "crate" && KEYWORDS.contains(&t);
        let path = theirs.strip_prefix("::").unwrap_or(theirs);
        match name(ours) && path.split("::").all(|t| name(t) && !word(t)) {
            true => Ok((ours.to_string(), theirs.to_string())),
            false => Err(format!("`{t}` is not the name of a function")),
        }
    };
    text.split(',')
        .filter(|t| !t.trim().is_empty())
        .map(one)
        .collect()
}

fn compile(path: &Path) -> Result<Module, String> {
    module(&read(path)?, &path.display().to_string())
}

/// The program `src`; `name` says in which notation it is.
fn module(src: &str, name: &str) -> Result<Module, String> {
    let parsed = if crate::yaml::names(name) {
        crate::yaml::parse(src)
    } else if crate::english::names(name) {
        crate::english::parse(src)
    } else {
        crate::parse::parse(src)
    };
    let ast = parsed.map_err(|e| format!("{name}:{e}"))?;
    let typed = crate::check::check(&ast).map_err(|e| format!("{name}:{e}"))?;
    let module = crate::lower::lower(&typed);
    module.verify().map_err(why(name))?;
    let found = crate::oblige::all(&module, &crate::total::fallback_names(&typed));
    crate::oblige::secret(&module, &found).map_err(why(name))?;
    Ok(module)
}

fn definition<'m>(module: &'m Module, name: &str) -> Result<&'m Func, String> {
    let found = module.fns.iter().find(|f| f.name == name);
    found.ok_or_else(|| format!("the Ruchy file has no definition `{name}`"))
}

/// Refuses a definition that does not have the types of the function.
fn same_types(f: &Func, found: &Found) -> Result<(), String> {
    let theirs: Vec<String> = found.params.iter().map(|(_, t)| t.text()).collect();
    let ours: Vec<String> = f
        .params
        .iter()
        .map(|r| f.regs[*r as usize].to_string())
        .collect();
    let params = ours.len() == theirs.len()
        && f.params
            .iter()
            .zip(&found.params)
            .all(|(r, (_, t))| t.is(&f.regs[*r as usize]));
    for (r, (name, _)) in f.params.iter().zip(&found.params).filter(|_| params) {
        if let Ty::Vec(_, Size::Const(n)) = &f.regs[*r as usize] {
            return Err(format!(
                "`{name}` has {n} elements in the definition and any number in the function: \
                 write the definition for a `Vec` of any length"
            ));
        }
    }
    if params && !found.ret.slice && found.ret.is(&f.ret) {
        return match found.ret.most() {
            None => Ok(()),
            Some(_) => Err(format!(
                "the function returns `{}`, which not every `Nat` fits: let it return `u64` or `usize`",
                found.ret.item
            )),
        };
    }
    Err(format!(
        "the types differ: the definition is ({}) -> {} and the function ({}) -> {}",
        ours.join(", "),
        f.ret,
        theirs.join(", "),
        found.ret.text()
    ))
}

/// The styles, with the types the function has in Rust.
fn fitted(
    have: &Map<String, String>,
    found: &Found,
    attributes: &str,
) -> [(&'static str, Style); 9] {
    let small = |(name, ty): &(String, source::RustTy)| {
        (ty.most().is_some() || ty.item == "usize").then(|| (name.clone(), ty.item))
    };
    let mut all = styles(have, attributes);
    for (_, style) in &mut all {
        style.small = found.params.iter().filter_map(small).collect();
        style.to_usize = found.ret.item == "usize";
    }
    all
}

/// The styles tried, by the name written in the mark.
fn styles(have: &Map<String, String>, attributes: &str) -> [(&'static str, Style); 9] {
    [
        ("as-written", false, Lanes::Plain),
        ("fixed-bounds", true, Lanes::Plain),
        ("chunks", false, Lanes::Chunks),
        ("chunks-fixed-bounds", true, Lanes::Chunks),
        ("lanes", false, Lanes::Apart),
        ("lanes-fixed-bounds", true, Lanes::Apart),
        ("held", false, Lanes::Held),
        ("held-fixed-bounds", true, Lanes::Held),
        ("blocks", false, Lanes::Blocks),
    ]
    .map(|(name, fixed_bounds, lanes)| {
        let style = Style {
            fixed_bounds,
            lanes,
            have: have.clone(),
            attributes: attributes.to_string(),
            ..Style::default()
        };
        (name, style)
    })
}

/// A body as it is to stand in the file, with its mark.
#[derive(Clone)]
struct Way {
    style: &'static str,
    /// The body without its mark, and what the mark says after the style.
    body: String,
    words: String,
    /// The whole file with it.
    file: String,
}

impl Way {
    fn label(&self) -> String {
        let recipe = self
            .words
            .split_whitespace()
            .find_map(|w| w.strip_prefix("recipe="));
        match recipe {
            Some(r) => format!("{} ({r})", self.style),
            None => self.style.to_string(),
        }
    }

    fn new(
        style: &'static str,
        words: String,
        body: String,
        found: &Found,
        src: &str,
        args: &Args,
    ) -> Result<Way, String> {
        let (file, _) = split(&args.target)?;
        let from = from_folder_of(file, &args.def)?;
        let marked = format!("{MARK}{from} {style}{words}\n{body}");
        let file = with_body(src, found, &marked, folder(file), &args.edition);
        Ok(Way {
            style,
            body,
            words,
            file,
        })
    }
}

fn ways(f: &Func, found: &Found, src: &str, args: &Args) -> Result<Vec<Way>, String> {
    let mut out = Vec::new();
    push_ways(f, found, src, args, "", true, &mut out)?;
    Ok(out)
}

fn push_ways(
    f: &Func,
    found: &Found,
    src: &str,
    args: &Args,
    extra: &str,
    strict: bool,
    out: &mut Vec<Way>,
) -> Result<(), String> {
    let names: Vec<String> = found.params.iter().map(|(n, _)| n.clone()).collect();
    let have = have(&args.have)?;
    for (style, how) in fitted(&have, found, &found.attributes()) {
        let body = match plain::body(f, &names, &how) {
            Ok(b) => b,
            Err(e) if strict => return Err(e),
            Err(_) => continue,
        };
        if out.iter().any(|w| w.body == body) {
            continue;
        }
        let words = used(&have, &body) + args.order() + extra;
        out.push(Way::new(style, words, body, found, src, args)?);
    }
    Ok(())
}

/// Compact ` recipe=...` word for a mark (whitespace-free, injective).
fn recipe_word(steps: &[crate::recipe::Step]) -> Result<String, String> {
    if steps.is_empty() {
        return Ok(String::new());
    }
    let valid = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let mut items = Vec::with_capacity(steps.len());
    for s in steps {
        let ok = valid(&s.func)
            && match &s.what {
                crate::recipe::What::Inline(c) => valid(c),
                _ => true,
            };
        if !ok {
            return Err(format!("`{s}` cannot be written in a mark"));
        }
        items.push(s.to_string().replace(' ', ":"));
    }
    Ok(format!(" recipe={}", items.join(",")))
}

/// Parses the value after `recipe=` back into recipe steps, requiring exact
/// canonical form (injective round-trip with `recipe_word`).
fn parse_recipe_word(raw: &str) -> Result<Vec<crate::recipe::Step>, String> {
    if raw.is_empty() || raw.chars().any(char::is_whitespace) {
        return Err("invalid `recipe=` in mark".into());
    }
    let text: String = raw
        .split(',')
        .map(|s| format!("{}\n", s.replace(':', " ")))
        .collect();
    let steps = crate::recipe::parse(&text)?;
    if steps.is_empty() || recipe_word(&steps)? != format!(" recipe={raw}") {
        return Err(format!("non-canonical `recipe={raw}` in mark"));
    }
    Ok(steps)
}

/// Single-step rewrite recipes that target `def`.
fn recipe_candidates(module: &Module, def: &str) -> Vec<Vec<crate::recipe::Step>> {
    use crate::recipe::{Step, What};
    let mut out: Vec<Vec<Step>> = crate::rewrite::calls(module)
        .into_iter()
        .chain(crate::rewrite::pairs(module))
        .filter(|s| s.func == def)
        .map(|s| vec![s])
        .collect();
    for (func, which) in crate::rewrite::unjammed_nests(module) {
        if func == def {
            for turns in [2, 4, 8, 16] {
                out.push(vec![Step {
                    func: func.clone(),
                    what: What::Jam(which, turns),
                }]);
            }
        }
    }
    out
}

/// Applies `steps` to `module` (all targeting `def`) and requires Lean to
/// prove equivalence.
fn prove_recipe(
    module: &Module,
    def: &str,
    steps: &[crate::recipe::Step],
) -> Result<Module, String> {
    if !steps.iter().all(|s| s.func == def) {
        return Err(format!("recipe steps must all target `{def}`"));
    }
    let (fast, done) = crate::recipe::apply(module, steps)?;
    fast.verify_types()
        .map_err(why("the recipe version is no program"))?;
    let proof = crate::recipe::proof(module, &fast, &done, def)?;
    let proof = format!("-- lean/Ruchy {}\n{proof}", crate::lean_lib::key());
    if let Some(refused) = crate::judge::prove(&proof)? {
        return Err(format!("Lean refused recipe: {}", refused.trim_end()));
    }
    Ok(fast)
}

/// Rewrites of `def` that Lean proves give the same result as `module`.
fn add_recipe_ways(
    module: &Module,
    def: &str,
    found: &Found,
    src: &str,
    args: &Args,
    out: &mut Vec<Way>,
) -> Result<(), String> {
    if std::env::var_os(crate::lean::LEAN_VAR).is_none() {
        let version = crate::vc::LEAN_VERSION;
        return Err(format!(
            "`--recipes` needs Lean: {} is to name the binary of Lean {version}",
            crate::lean::LEAN_VAR
        ));
    }
    for steps in recipe_candidates(module, def) {
        let Ok((fast, done)) = crate::recipe::apply(module, &steps) else {
            continue;
        };
        if fast.verify_types().is_err() {
            continue;
        }
        let Ok(proof) = crate::recipe::proof(module, &fast, &done, def) else {
            continue;
        };
        let proof = format!("-- lean/Ruchy {}\n{proof}", crate::lean_lib::key());
        if crate::judge::prove(&proof)?.is_none() {
            if let (Ok(fast_fn), Ok(word)) = (definition(&fast, def), recipe_word(&steps)) {
                push_ways(fast_fn, found, src, args, &word, false, out)?;
            }
        }
    }
    Ok(())
}

/// Non-comment Rust tokens of `text`.
fn code_tokens(text: &str) -> Vec<(source::Piece, &str)> {
    source::pieces(text)
        .into_iter()
        .filter(|(p, _)| *p != source::Piece::Comment)
        .map(|(p, r)| (p, &text[r]))
        .collect()
}

/// Whether `toks[i..]` begins an index-based `for var in lo..hi {` loop header.
fn is_range_for_at(toks: &[(source::Piece, &str)], i: usize) -> bool {
    let Some((source::Piece::Word, name)) = toks.get(i + 1) else {
        return false;
    };
    if *name == "_" || !matches!(toks.get(i + 2), Some((source::Piece::Word, "in"))) {
        return false;
    }
    if matches!(toks.get(i + 3), Some((source::Piece::Sign, "&"))) {
        return false;
    }
    let mut depth = 0usize;
    for &(piece, tok) in &toks[i + 3..] {
        match (piece, tok) {
            (source::Piece::Sign, "(" | "[") => depth += 1,
            (source::Piece::Sign, ")" | "]") => depth = depth.saturating_sub(1),
            (source::Piece::Sign, "{") if depth == 0 => return false,
            (source::Piece::Sign, ".." | "..=") if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

/// Whether a generated body contains an index-based `for i in lo..hi` loop.
fn has_range_loop(body: &str) -> bool {
    let toks = code_tokens(body);
    (0..toks.len()).any(|i| toks[i] == (source::Piece::Word, "for") && is_range_for_at(&toks, i))
}

/// Finds the matching `[` for the closing `]` at `close`.
fn matching_bracket(toks: &[(source::Piece, &str)], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    for i in (0..=close).rev() {
        match toks[i] {
            (source::Piece::Sign, "]") => depth += 1,
            (source::Piece::Sign, "[") => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether outer attributes directly above a function already `allow(…needless_range_loop…)`.
fn has_range_loop_allow(before: &str) -> bool {
    let toks = code_tokens(before);
    let mut end = toks.len();
    while end >= 3 && toks[end - 1] == (source::Piece::Sign, "]") {
        let Some(open) = matching_bracket(&toks, end - 1) else {
            break;
        };
        if open == 0 || toks[open - 1] != (source::Piece::Sign, "#") {
            break;
        }
        let inner = &toks[open + 1..end - 1];
        let is_allow = inner.len() >= 3
            && inner[0] == (source::Piece::Word, "allow")
            && inner[1] == (source::Piece::Sign, "(");
        if is_allow && inner.contains(&(source::Piece::Word, "needless_range_loop")) {
            return true;
        }
        end = open - 1;
    }
    false
}

/// The file with another body in one function.
fn with_body(src: &str, found: &Found, body: &str, dir: &Path, edition: &str) -> String {
    let before = &src[..found.head.start];
    let allow = if body.starts_with(MARK) && has_range_loop(body) && !has_range_loop_allow(before) {
        "#[allow(clippy::needless_range_loop)]\n"
    } else {
        ""
    };
    let function = format!("{allow}{} {{\n{body}}}", found.head(src));
    let function = pretty(&function, dir, edition);
    let after = &src[found.body.end + 1..];
    format!("{before}{function}{after}")
}

/// Writes a function that builds a GPU kernel. It is not timed: that
/// takes a GPU, and the crates the file uses.
fn kernel(args: &Args) -> Result<String, String> {
    let (def_file, def) = split(&args.def)?;
    let (rust_file, name) = split(&args.target)?;
    let src = read(Path::new(rust_file))?;
    let found = source::find(&src, name)?;
    let body = crate::stack::deep(|| {
        let module = compile(Path::new(def_file))?;
        kernel_body(definition(&module, def)?, &found)
    })?;
    let from = from_folder_of(rust_file, &args.def)?;
    let marked = format!("{MARK}{from} {}\n{body}", ptx::STYLE);
    let file = with_body(&src, &found, &marked, folder(rust_file), &args.edition);
    if args.dry_run {
        let new = source::find(&file, name)?;
        let text = &file[new.head.start..=new.body.end];
        return Ok(format!("`{name}` would become:\n\n{text}\n"));
    }
    std::fs::write(rust_file, &file).map_err(|e| format!("write {rust_file}: {e}"))?;
    Ok(format!(
        "The kernel was written to {rust_file}. It was not run: compare it with the interpreter on a GPU.\n"
    ))
}

fn kernel_body(func: &Func, found: &Found) -> Result<String, String> {
    if found.ret != source::KERNEL || !found.params.is_empty() {
        return Err("a function for `--ptx` takes nothing and returns `PtxKernel`".into());
    }
    ptx::body(func)
}

/// ` use=…` with the built-ins of the file that a body calls.
fn used(have: &Map<String, String>, body: &str) -> String {
    let calls = |theirs: &str| body.contains(&format!("{theirs}("));
    let all = have.iter().filter(|(_, theirs)| calls(theirs));
    let all: Vec<String> = all
        .map(|(ours, theirs)| match ours == theirs {
            true => ours.clone(),
            false => format!("{ours}={theirs}"),
        })
        .collect();
    if all.is_empty() {
        return String::new();
    }
    format!(" use={}", all.join(","))
}

fn folder(file: &str) -> &Path {
    let dir = Path::new(file)
        .parent()
        .filter(|p| !p.as_os_str().is_empty());
    dir.unwrap_or(Path::new("."))
}

/// `def` with its file named from the folder of `target`.
fn from_folder_of(target: &str, def: &str) -> Result<String, String> {
    let (file, name) = split(def)?;
    let full = |p: &Path| p.canonicalize().map_err(why(&p.to_string_lossy()));
    let (to, dir) = (full(Path::new(file))?, full(folder(target))?);
    let shared = to
        .components()
        .zip(dir.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut path = PathBuf::new();
    for _ in dir.components().skip(shared) {
        path.push("..");
    }
    path.extend(to.components().skip(shared));
    let path = path.display().to_string();
    // A mark is words with spaces between them.
    if path.contains(char::is_whitespace) {
        return Err(format!("`{path}`: a mark cannot name a path with a space"));
    }
    Ok(format!("{path}:{name}"))
}

/// The function as `rustfmt` writes it, or with plain indentation when
/// there is no `rustfmt`.
fn pretty(function: &str, dir: &Path, edition: &str) -> String {
    let formatted = || -> Option<String> {
        use std::io::Write;
        let mut child = Command::new("rustfmt")
            .args(["--edition", edition])
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        child.stdin.take()?.write_all(function.as_bytes()).ok()?;
        let done = child.wait_with_output().ok()?;
        let text = String::from_utf8(done.stdout).ok()?;
        (done.status.success() && !text.is_empty()).then(|| text.trim_end().to_string())
    };
    formatted().unwrap_or_else(|| indented(function))
}

fn indented(text: &str) -> String {
    let (mut depth, mut out) = (0usize, String::new());
    for line in text.lines().map(str::trim) {
        let count = |c: &[char]| line.matches(c).count();
        let (open, close) = (count(&['{', '(', '[']), count(&['}', ')', ']']));
        let first = line.starts_with(['}', ')', ']']);
        out += &" ".repeat(4 * depth.saturating_sub(usize::from(first)));
        out += line;
        out.push('\n');
        depth = (depth + open).saturating_sub(close);
    }
    out.trim_end().to_string()
}

/// A function with all that is needed to time bodies for it.
struct Bench<'a> {
    name: &'a str,
    func: &'a Func,
    found: &'a Found,
    src: &'a str,
    args: &'a Args,
    numbers: Vec<f64>,
    whole: Vec<i128>,
    turning: Vec<usize>,
    spec: String,
    usual: Option<&'static str>,
}

impl Bench<'_> {
    fn run(&self, ways: &[Way]) -> Result<measure::Measured, String> {
        let files: Vec<String> = ways.iter().map(|w| w.file.clone()).collect();
        measure::run(&measure::Job {
            name: self.name,
            func: self.func,
            found: self.found,
            original: self.src,
            candidates: &files,
            edition: &self.args.edition,
            range: self.args.range,
            new_order: self.args.new_order,
            lengths: &self.args.lengths,
            numbers: self.numbers.clone(),
            whole: &self.whole,
            turning: &self.turning,
            spec: self.spec.clone(),
            usual: self.usual,
        })
        .map_err(|said| self.explained(said))
    }

    /// What `rustc` said, with the way out if the function is `const` and
    /// has what such a function cannot.
    fn explained(&self, said: String) -> String {
        let head = self.found.head(self.src);
        match said.contains(" in constant functions")
            && head.split_whitespace().any(|w| w == "const")
        {
            true => format!("a `const fn` cannot have this body; it can without `const`\n{said}"),
            false => said,
        }
    }
}

fn replace(args: &Args) -> Result<String, String> {
    let (def_file, def) = split(&args.def)?;
    let (rust_file, name) = split(&args.target)?;
    if let Some(page) = args.page.as_deref().filter(|p| !folder(p).is_dir()) {
        return Err(format!("{page}: there is no such folder"));
    }
    let def_src = read(Path::new(def_file))?;
    let module = crate::stack::deep(|| compile(Path::new(def_file)))?;
    let func = definition(&module, def)?;
    let src = read(Path::new(rust_file))?;
    let found = source::find(&src, name)?;
    same_types(func, &found)?;
    if args.new_order && !["f32", "f64"].contains(&found.ret.item) {
        return Err("`--new-order` is for a function that returns a float".into());
    }
    let mut ways = ways(func, &found, &src, args)?;
    if args.recipes {
        add_recipe_ways(&module, def, &found, &src, args, &mut ways)?;
    }
    let mut code = source::code(&src)[found.body.clone()].to_vec();
    code.extend(source::constants(&src, found.body.clone()));
    let (mut numbers, mut whole) = (source::numbers(&code), source::wholes(&code));
    constants(&func.body, &mut numbers);
    wholes(&func.body, &mut whole);
    let mut seen = std::collections::HashSet::new();
    numbers.retain(|n| seen.insert(n.to_bits()));
    if (args.asm || args.avx2) && (without_std(&src) || root_without_std(rust_file)) {
        return Err(NO_STD.into());
    }
    if args.avx2 {
        avx2::refused(func, &found)?;
    }
    let known = match args.asm {
        true => Some(machine::find(func, &found)?),
        // For its versions in safe Rust.
        false if args.avx2 => machine::find(func, &found).ok(),
        false => None,
    };
    let had = apply_known(
        known,
        &found,
        &src,
        args,
        &mut ways,
        &mut numbers,
        &mut whole,
    )?;
    let turning = turning(&numbers, args);
    let ask = || asked(&module, func, &found, &numbers, &turning, args.range);
    let spec = crate::stack::deep(ask)?;
    let bench = Bench {
        name,
        func,
        found: &found,
        src: &src,
        args,
        numbers,
        whole,
        turning,
        spec,
        usual: known.and_then(|k| k.usual),
    };
    if had.is_some() && !ways.is_empty() {
        let at = src.len() - src[found.body.start..].trim_start().len();
        let line = src[at..].lines().next().and_then(mark);
        let as_written = line.map(|m| again(args, &src, at, &m));
        as_written.unwrap_or(Ok(())).map_err(why(CHANGED))?;
    }
    let decided = match known {
        Some(known) if args.asm => bench.asm(known, had.map(|(on, _)| on), &mut ways),
        _ if args.avx2 => bench.avx2(wides(func, &found, &ways, args)?, &mut ways),
        _ => bench.safe(&ways),
    };
    finish_replace(
        args, &def_src, def, rust_file, name, func, &found, &src, &ways, decided?,
    )
}

#[allow(clippy::too_many_arguments)]
fn apply_known<'a>(
    known: Option<&machine::Known>,
    found: &Found,
    src: &'a str,
    args: &Args,
    ways: &mut Vec<Way>,
    numbers: &mut Vec<f64>,
    whole: &mut Vec<i128>,
) -> Result<Option<(Vec<machine::On<'a>>, &'a str)>, String> {
    let Some(known) = known else {
        return Ok(None);
    };
    let had = match args.asm {
        true => trial::already(known, found, src)?,
        false => None,
    };
    for (style, body) in known.safe(found) {
        ways.push(Way::new(style, String::new(), body, found, src, args)?);
    }
    if let Some((_, safe)) = &had {
        ways.retain(|w| w.style == *safe);
    }
    numbers.splice(0..0, known.turns.iter().copied());
    whole.splice(0..0, known.turns.iter().map(|n| *n as i128));
    Ok(had)
}

#[allow(clippy::too_many_arguments)]
fn finish_replace(
    args: &Args,
    def_src: &str,
    def: &str,
    rust_file: &str,
    name: &str,
    func: &Func,
    found: &Found,
    src: &str,
    ways: &[Way],
    decided: trial::Decided,
) -> Result<String, String> {
    let trial::Decided {
        measured,
        judged,
        best,
        said,
    } = decided;
    let mut out = report(name, ways, &judged, &measured, args, found) + &said;
    if measure::alike(func) {
        out += "  slices of one size were given one length; other lengths were not tried\n";
    }
    let outcome = match (best, args.dry_run) {
        (None, _) => Outcome::Unchanged,
        (_, true) => Outcome::Shown,
        _ => Outcome::Written,
    };
    let shown = best.unwrap_or_else(|| nearest(&judged));
    let way = &ways[shown];
    let new = source::find(&way.file, name)?;
    let after = &way.file[new.head.start..=new.body.end];
    match outcome {
        Outcome::Unchanged if judged.iter().any(|j| j.verdict == Verdict::Faster) => {
            out += "No body was kept, so nothing was changed.\n";
        }
        Outcome::Unchanged => {
            out += "No body is faster beyond the noise, so nothing was changed.\n";
        }
        Outcome::Shown => out += &format!("`{}` would become:\n\n{after}\n", way.style),
        Outcome::Written => {
            // The file may have been edited while it was measured.
            if read(Path::new(rust_file))? != src {
                return Err(format!(
                    "{rust_file} changed while it was measured; nothing was written"
                ));
            }
            std::fs::write(rust_file, &way.file).map_err(|e| format!("write {rust_file}: {e}"))?;
            out += &format!("`{}` was written to {rust_file}.\n", way.style);
        }
    }
    let Some(path) = &args.page else {
        return Ok(out);
    };
    let fast = if args.asm {
        machine::STYLE
    } else {
        avx2::STYLE
    };
    let labels: Vec<String> = ways.iter().map(Way::label).collect();
    let report = Report {
        name,
        command: command(args)?,
        outcome,
        definition: &page::definition(def_src, def),
        before: &no_folders(&src[found.head.start..=found.body.end]),
        after: &no_folders(after),
        shown,
        styles: labels.iter().map(String::as_str).collect(),
        judged: &judged,
        copy: &judge(&[], &measured.noise).speeds,
        shapes: &measure::shapes(found, &args.lengths),
        inputs: measured.inputs,
        wraps: measured.wraps,
        new_order: args.new_order,
        farthest: measured.farthest.as_deref(),
        range: args.range,
        alike: measure::alike(func),
        choice: (!said.is_empty()).then_some((fast, &said)),
        host: host::here(),
        version: env!("CARGO_PKG_VERSION"),
        features: &found.features,
        sources: [def_src, src].map(|s| crate::bake::hex_sha256(s.as_bytes())),
    };
    std::fs::write(path, report.page())
        .map_err(|e| format!("{out}The report was not written: {path}: {e}"))?;
    out += &format!("The report is in {path}.\n");
    Ok(out)
}

const CHANGED: &str = "the function is not as `ruchy replace` wrote it, so it gets no code \
                       for another processor; without its mark it is measured as it is";
const NO_STD: &str = "a crate with `no_std` cannot ask what the processor has, \
                      so it gets neither machine code nor AVX2";

/// Whether the file says that it has no `std`, always or for some features.
fn without_std(src: &str) -> bool {
    let code = source::code(src);
    let code: String = String::from_utf8_lossy(&code).split_whitespace().collect();
    code.split("#![").skip(1).any(|rest| {
        let some = rest
            .strip_prefix("cfg_attr(")
            .and_then(|r| r.split_once(")]"));
        rest.starts_with("no_std]")
            || some.is_some_and(|(all, _)| all.split(',').skip(1).any(|one| one == "no_std"))
    })
}

/// The same of the crate that the file is a part of: of a first file, at its
/// usual place or where `Cargo.toml` says, in a folder that the file is in.
/// The other targets of a package are crates of their own.
fn root_without_std(target: &str) -> bool {
    let full = std::fs::canonicalize(target).unwrap_or_default();
    let package = full
        .ancestors()
        .skip(1)
        .find(|d| d.join("Cargo.toml").is_file());
    let Some((dir, file)) = package.and_then(|d| Some((d, full.strip_prefix(d).ok()?))) else {
        return false;
    };
    let others = ["examples", "tests", "benches", "src/bin", "build.rs"];
    if others.iter().any(|other| file.starts_with(other)) {
        return false;
    }
    let toml = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
    // `path = "own.rs"` on a line of its own, or in `lib = { … }`. A name may
    // have the word in it too.
    let named = toml.match_indices("path").filter_map(|(at, key)| {
        let before = toml[..at].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || "-_".contains(c)) {
            return None;
        }
        let value = toml[at + key.len()..].trim_start().strip_prefix('=')?;
        let value = value.trim_start().strip_prefix(['"', '\''])?;
        let value = value.split(['"', '\'']).next()?;
        value
            .ends_with(".rs")
            .then(|| value.trim_start_matches("./"))
    });
    let roots: Vec<&Path> = ["src/lib.rs", "src/main.rs"]
        .into_iter()
        .chain(named)
        .map(Path::new)
        .collect();
    // A first file speaks for itself.
    !roots.contains(&file)
        && roots.iter().any(|root| {
            root.parent().is_some_and(|folder| file.starts_with(folder))
                && std::fs::read_to_string(dir.join(root)).is_ok_and(|src| without_std(&src))
        })
}

/// Code as a report shows it: a mark names the Ruchy file, not its folder,
/// which may hold the name of a user.
fn no_folders(code: &str) -> String {
    let line = |line: &str| match line.split_once(MARK) {
        Some((space, rest)) if space.trim().is_empty() => {
            let file = rest.rsplit(['/', '\\']).next().unwrap_or(rest);
            format!("{space}{MARK}{file}")
        }
        _ => line.to_string(),
    };
    let lines: Vec<String> = code.lines().map(line).collect();
    lines.join("\n")
}

/// The command as a report shows it: no folder is named.
fn command(args: &Args) -> Result<String, String> {
    let mut out = String::from("ruchy replace");
    for (given, option) in [
        (args.dry_run, "--dry-run"),
        (args.allow_tie, "--allow-tie"),
        (args.new_order, "--new-order"),
        (args.asm, "--asm"),
        (args.avx2, "--avx2"),
        (args.recipes, "--recipes"),
    ] {
        if given {
            out += &format!(" {option}");
        }
    }
    if args.lengths != args.usual() {
        let all: Vec<String> = args.lengths.iter().map(usize::to_string).collect();
        out += &format!(" --lengths {}", all.join(","));
    }
    if let Some((lo, hi)) = args.range {
        out += &format!(" --range {lo}:{hi}");
    }
    if !args.have.is_empty() {
        out += &format!(" --use {}", args.have);
    }
    if args.edition != "2021" {
        out += &format!(" --edition {}", args.edition);
    }
    for of in [&args.def, &args.target] {
        let (file, name) = split(of)?;
        let file = Path::new(file).file_name().unwrap_or_default();
        out += &format!(" {}:{name}", file.to_string_lossy());
    }
    Ok(out)
}

/// The numbers a definition is written with.
fn literals<'a>(ops: &'a [crate::ir::Op], out: &mut Vec<&'a crate::ir::Const>) {
    use crate::ir::Op;
    for op in ops {
        match op {
            Op::Const(_, one) => out.push(one),
            Op::If(_, a, b) => {
                literals(a, out);
                literals(b, out);
            }
            Op::Block(ops) | Op::Loop(ops) | Op::For(_, _, _, ops) => literals(ops, out),
            _ => {}
        }
    }
}

/// The whole numbers of a definition, each once and as it is.
fn wholes(ops: &[crate::ir::Op], out: &mut Vec<i128>) {
    use crate::ir::Const;
    let mut all = Vec::new();
    literals(ops, &mut all);
    out.extend(all.into_iter().filter_map(|one| match one {
        Const::Int(n) => Some(i128::from(*n)),
        Const::Nat(n) => Some(i128::from(*n)),
        _ => None,
    }));
    let mut seen = std::collections::HashSet::new();
    out.retain(|n| seen.insert(*n));
}

/// The numbers of a definition.
fn constants(ops: &[crate::ir::Op], out: &mut Vec<f64>) {
    use crate::ir::Const;
    let mut all = Vec::new();
    literals(ops, &mut all);
    out.extend(all.into_iter().filter_map(|one| match one {
        Const::F64(x) => Some(*x),
        Const::F32(x) => Some(f64::from(*x)),
        Const::Int(n) => Some(*n as f64),
        Const::Nat(n) => Some(*n as f64),
        _ => None,
    }));
    out.retain(|x| x.is_finite());
    let mut seen = std::collections::HashSet::new();
    out.retain(|x| seen.insert(x.to_bits()));
}

/// Inputs, and what the interpreter gives for each: a line for a case,
/// numbers as their bits in hexadecimal, a vector as `v` and its elements.
fn asked(
    module: &Module,
    f: &Func,
    found: &Found,
    numbers: &[f64],
    turning: &[usize],
    range: Option<(f64, f64)>,
) -> Result<String, String> {
    let ready = crate::vm::Ready::new(module, crate::vm::Engine::Interpreter);
    let ready = ready.map_err(|e| e.to_string())?;
    let turns = measure::turns(&numbers[..numbers.len().min(measure::FEW)]);
    let mut state = 0x5bec_u64;
    let mut out = String::new();
    let mut long = SPEC_LONG;
    for k in 0..SPEC_CASES {
        let mut length = next(&mut state) as usize % (SPEC_LEN + 1);
        // Every fourth case is as long as a number of the source, or near.
        if k % 4 == 0 && !turning.is_empty() {
            let near = turning[k / 4 % turning.len()];
            if near <= long {
                (length, long) = (near, long - near);
            }
        }
        let mut args = Vec::new();
        for (reg, (_, rust)) in f.params.iter().zip(&found.params) {
            let (item, len) = match &f.regs[*reg as usize] {
                Ty::Vec(item, Size::Const(n)) => (&**item, Some(*n as usize)),
                Ty::Vec(item, _) => (&**item, Some(length)),
                item => (item, None),
            };
            let mut one = || match (rust.most(), range) {
                (None, _) => sample(item, &turns, range, &mut state),
                (Some(most), range) => small(most, range, &mut state),
            };
            let (value, text) = match len {
                None => one(),
                Some(n) => {
                    let (values, words): (Vec<Value>, Vec<String>) = (0..n).map(|_| one()).unzip();
                    (Value::agg(values), format!("v{}", words.join(",")))
                }
            };
            args.push(value);
            out += &text;
            out.push(' ');
        }
        out += &match ready.call(&f.name, args, &|_| Ok(())) {
            Ok(v) => bits(&v).ok_or("the definition gives no number")?,
            Err(_) => "fault".to_string(),
        };
        out.push('\n');
    }
    Ok(out)
}

/// SplitMix64.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn sample(ty: &Ty, turns: &[f64], range: Option<(f64, f64)>, state: &mut u64) -> (Value, String) {
    let (lo, hi) = range.unwrap_or((-100.0, 100.0));
    let unit = (next(state) >> 11) as f64 / (1u64 << 53) as f64;
    let near = lo + (hi - lo) * unit;
    let edge = turns[next(state) as usize % turns.len()];
    let float = if next(state).is_multiple_of(3) {
        edge
    } else {
        near
    };
    let value = match ty {
        Ty::F64 => Value::F64(float),
        Ty::F32 => Value::F32(float as f32),
        Ty::Int => Value::Int(near.round() as i64),
        Ty::Nat => Value::Nat(near.round().max(0.0) as u64),
        _ => Value::Bool(unit < 0.5),
    };
    let text = bits(&value).unwrap_or_default();
    (value, text)
}

/// A whole number up to `most`: without a range any of them, and in every
/// other vector or so few different ones that some are equal.
fn small(most: u64, range: Option<(f64, f64)>, state: &mut u64) -> (Value, String) {
    let n = match range {
        Some(_) => match sample(&Ty::Nat, &[0.0], range, state).0 {
            Value::Nat(n) => n.min(most),
            _ => 0,
        },
        None if next(state) & 1 == 0 => next(state) % 4,
        None => next(state) & most,
    };
    let value = Value::Nat(n);
    let text = bits(&value).unwrap_or_default();
    (value, text)
}

fn bits(v: &Value) -> Option<String> {
    let bits = match v {
        Value::F64(x) => x.to_bits(),
        Value::F32(x) => u64::from(x.to_bits()),
        Value::Int(n) => *n as u64,
        Value::Nat(n) => *n,
        Value::Bool(b) => u64::from(*b),
        _ => return None,
    };
    Some(format!("{bits:x}"))
}

/// What the timings of one body say.
#[derive(Clone, Copy, PartialEq)]
#[cfg_attr(test, derive(Debug))]
enum Verdict {
    Faster,
    Same,
    Slower,
}

#[derive(Clone)]
struct Judged {
    verdict: Verdict,
    /// The median start, for each shape.
    speeds: Speeds,
    /// How far from 1 a speed must be to count, for each shape.
    band: Vec<f64>,
}

/// The two starts of the program that agree least with the claim decide:
/// faster in every start beyond the noise in one shape, and not slower
/// beyond it in the other.
fn judge(noise: &[Speeds], way: &[Speeds]) -> Judged {
    judge_by(WIN, noise, way)
}

fn judge_by(win: f64, noise: &[Speeds], way: &[Speeds]) -> Judged {
    let (mut speeds, mut band) = (Vec::new(), Vec::new());
    let (mut faster, mut slower) = (false, false);
    for shape in 0..way.first().map_or(0, Vec::len) {
        let far = noise.iter().map(|s| (s[shape].ratio.ln()).abs());
        let noisy = far.fold(WIN.ln(), f64::max);
        let gate = win.ln().max(noisy);
        let mut all: Vec<_> = way.iter().map(|s| s[shape]).collect();
        all.sort_by(|a, b| a.ratio.total_cmp(&b.ratio));
        let middle = all[all.len() / 2];
        speeds.push(middle);
        band.push(noisy.exp());
        faster |= all.iter().all(|s| s.ratio.ln() > gate);
        slower |= middle.ratio.ln() < -noisy;
    }
    let verdict = match (faster, slower) {
        (_, true) => Verdict::Slower,
        (true, false) => Verdict::Faster,
        _ => Verdict::Same,
    };
    Judged {
        verdict,
        speeds,
        band,
    }
}

/// The speeds of all shapes together.
fn gain(judged: &Judged) -> f64 {
    judged.speeds.iter().map(|s| s.ratio).product()
}

/// When none is chosen, the one that came nearest to it: a slower one only
/// if all are.
fn nearest(judged: &[Judged]) -> usize {
    let level = |k: &usize| judged[*k].verdict != Verdict::Slower;
    let best = (0..judged.len()).max_by(|a, b| {
        let by_gain = gain(&judged[*a]).total_cmp(&gain(&judged[*b]));
        level(a).cmp(&level(b)).then(by_gain)
    });
    best.unwrap_or(0)
}

fn pick(judged: &[Judged], allow_tie: bool) -> Option<usize> {
    let faster = (0..judged.len()).filter(|k| judged[*k].verdict == Verdict::Faster);
    let faster = faster.max_by(|a, b| gain(&judged[*a]).total_cmp(&gain(&judged[*b])));
    // Bodies that do not differ from the original do not differ from each
    // other: the first is the plainest.
    let same = judged.iter().position(|j| j.verdict == Verdict::Same);
    faster.or(same.filter(|_| allow_tie))
}

fn report(
    name: &str,
    ways: &[Way],
    judged: &[Judged],
    measured: &measure::Measured,
    args: &Args,
    found: &Found,
) -> String {
    let what = if args.new_order {
        "every new body gives the same result"
    } else {
        "the same result"
    };
    let mut out = format!(
        "{name}: {what} for {} inputs, {SPEC_CASES} of them asked of the interpreter\n",
        measured.inputs
    );
    if let Some(far) = &measured.farthest {
        out += &format!("  the new order moves a result by at most {far}\n");
    }
    if measured.wraps {
        out += "  without overflow checks the original wraps where the new body panics\n";
    }
    if let Some((lo, hi)) = args.range {
        out += &format!("  whole numbers and timings are for inputs from {lo} to {hi}\n");
    }
    let shapes = measure::shapes(found, &args.lengths);
    let wide = shapes.iter().map(String::len).max().unwrap_or(0);
    let copy = judge(&[], &measured.noise);
    for (k, shape) in shapes.iter().enumerate() {
        out += &format!(
            "  {:<19} {shape:<wide$} {:.3}x (the same code twice)\n",
            "original", copy.speeds[k].ratio
        );
    }
    for (way, j) in ways.iter().zip(judged) {
        let label = way.label();
        for (s, shape) in j.speeds.iter().zip(&shapes) {
            out += &format!(
                "  {label:<19} {shape:<wide$} {:.3}x ({:.2} ns, was {:.2} ns)\n",
                s.ratio, s.after, s.before
            );
        }
        let word = match j.verdict {
            Verdict::Faster => "faster",
            Verdict::Same => "no difference beyond the noise",
            Verdict::Slower => "slower",
        };
        out += &format!("  {label:<19} {word}\n");
    }
    out
}

/// One mark: the definition, the style and what comes after them.
struct Mark<'a> {
    from: &'a str,
    style: &'a str,
    words: Vec<&'a str>,
}

impl Mark<'_> {
    /// The built-ins used.
    fn used(&self) -> &str {
        let used = self.words.iter().find_map(|w| w.strip_prefix("use="));
        used.unwrap_or("")
    }

    /// The recipe applied to the definition, if any (rejects duplicates).
    fn recipe(&self) -> Result<Option<&str>, String> {
        let mut all = self.words.iter().filter_map(|w| w.strip_prefix("recipe="));
        let first = all.next();
        if all.next().is_some() {
            return Err("more than one `recipe=` in mark".into());
        }
        Ok(first)
    }
}

fn mark(line: &str) -> Option<Mark<'_>> {
    let mut words = line.trim().strip_prefix(MARK)?.split_whitespace();
    Some(Mark {
        from: words.next()?,
        style: words.next()?,
        words: words.collect(),
    })
}

/// Writes the body of every marked function again and compares.
fn check(args: &Args) -> Result<String, String> {
    let src = read(Path::new(&args.target))?;
    let (mut count, mut wrong) = (0, Vec::new());
    for (piece, at) in source::pieces(&src) {
        let (start, line) = (at.start, &src[at]);
        if piece != source::Piece::Comment || !line.starts_with(MARK) {
            continue;
        }
        count += 1;
        let done = mark(line)
            .ok_or_else(|| "the mark names no definition and style".to_string())
            .and_then(|m| crate::stack::deep(|| again(args, &src, start, &m)));
        if let Err(e) = done {
            let number = src[..start].matches('\n').count() + 1;
            wrong.push(format!("{}:{number}: {e}", args.target));
        }
    }
    if !wrong.is_empty() {
        return Err(wrong.join("\n"));
    }
    if count == 0 {
        return Err(format!(
            "{} has no function from `ruchy replace`",
            args.target
        ));
    }
    Ok(format!(
        "{}: {count} from `ruchy replace`, all as written\n",
        args.target
    ))
}

fn again(args: &Args, src: &str, at: usize, mark: &Mark) -> Result<(), String> {
    let (from, style) = (mark.from, mark.style);
    let (file, def) = split(from)?;
    let found = source::around(src, at)?;
    if Path::new(file).is_absolute() {
        return Err(format!(
            "`{file}`: a mark names a file from the folder it is in"
        ));
    }
    let mut module = compile(&folder(&args.target).join(file))?;
    if let Some(raw) = mark.recipe()? {
        let steps = parse_recipe_word(raw)?;
        module = prove_recipe(&module, def, &steps)?;
    }
    let func = definition(&module, def)?;
    if !src[found.body.start..at].trim().is_empty() {
        return Err("there is code above the mark; run `ruchy replace` again".to_string());
    }
    let line = src[at..].find('\n').map_or(src.len(), |n| at + n);
    let same = |body: &str| match tight(body) == tight(&src[line..found.body.end]) {
        true => Ok(()),
        false => Err(format!(
            "the body is not what `{from}` gives; run `ruchy replace` again"
        )),
    };
    if style == ptx::STYLE {
        return same(&kernel_body(func, &found)?);
    }
    same_types(func, &found)?;
    if style == machine::STYLE {
        let known = machine::find(func, &found)?;
        let on = known.marked(&mark.words)?;
        let safe = machine::safe_of(&mark.words);
        let safe = styled(func, &found, safe, mark.used(), "")?;
        return same(&known.body(&on, &safe, &found)?);
    }
    if style == avx2::STYLE {
        let (wide, from) = avx2::marked(&mark.words)?;
        let safe = machine::safe_of(&mark.words);
        let safe = styled(func, &found, safe, mark.used(), "")?;
        let wide = wide_styled(func, &found, wide, mark.used())?;
        return same(&avx2::body(&safe, &wide, from, func, &found));
    }
    let own = found.attributes();
    same(&styled(func, &found, style, mark.used(), &own)?)
}

/// The lengths of slices around which a body may do something else.
fn turning(numbers: &[f64], args: &Args) -> Vec<usize> {
    let mut out = measure::turning(numbers);
    if args.avx2 {
        // So that what is compiled for AVX2 is asked for, too.
        let mut lengths: Vec<f64> = args.lengths.iter().map(|n| *n as f64).collect();
        lengths.sort_by(f64::total_cmp);
        out.extend(measure::turning(&lengths));
    }
    out
}

/// Each of the `ways` as it is compiled for AVX2.
fn wides(f: &Func, found: &Found, ways: &[Way], args: &Args) -> Result<Vec<avx2::Wide>, String> {
    let mut out = Vec::new();
    for Way { style, .. } in ways {
        let body = wide_styled(f, found, style, &args.have)?;
        out.push(avx2::Wide { style, body });
    }
    Ok(out)
}

/// The body of one style as it is compiled for AVX2, and for the fused steps
/// of FMA if it has one: without FMA each of these is a call.
fn wide_styled(func: &Func, found: &Found, style: &str, used: &str) -> Result<String, String> {
    let body = styled(func, found, style, used, avx2::ENABLE)?;
    match avx2::fuses(&body) {
        true => styled(func, found, style, used, avx2::ENABLE_FMA),
        false => Ok(body),
    }
}

/// The body of one style, or of a version in safe Rust that `--asm` knows.
fn styled(
    func: &Func,
    found: &Found,
    style: &str,
    used: &str,
    attributes: &str,
) -> Result<String, String> {
    let names: Vec<String> = found.params.iter().map(|(n, _)| n.clone()).collect();
    let all = fitted(&have(used)?, found, attributes);
    if let Some((_, how)) = all.iter().find(|(name, _)| *name == style) {
        return plain::body(func, &names, how);
    }
    let safe = machine::find(func, found).map(|known| known.safe(found));
    let mut safe = safe.unwrap_or_default().into_iter();
    let body = safe.find(|(name, _)| *name == style).map(|(_, body)| body);
    let body = body.ok_or_else(|| format!("no style `{style}`"))?;
    // A function that is not made a part of the body needs them itself.
    let apart = "#[inline(never)]\n";
    Ok(body.replace(apart, &format!("{attributes}{apart}")))
}

/// The pieces of a text, without what a formatter may change. A comment ends
/// with its line, so what follows it cannot be made a part of it.
fn tight(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (piece, at) in source::pieces(text) {
        let one = match piece {
            source::Piece::Comment => {
                let words: Vec<&str> = text[at].split_whitespace().collect();
                words.join(" ")
            }
            _ => text[at].to_string(),
        };
        let last = out.last().map(String::as_str);
        let gone = match one.as_str() {
            ")" | "]" | "}" => last == Some(","),
            // With `force_explicit_abi = false`.
            "fn" => last == Some("\"C\""),
            _ => false,
        };
        if gone {
            out.pop();
        }
        out.push(one);
    }
    out
}

#[cfg(test)]
mod avx2_tests;
#[cfg(test)]
mod machine_tests;
#[cfg(test)]
mod ptx_tests;
#[cfg(test)]
mod recipe_tests;
#[cfg(test)]
mod simulate;
#[cfg(test)]
mod tests;
