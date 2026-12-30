//! The command line: `ruchy run`, `ruchy test`, `ruchy serve`,
//! `ruchy check`, `ruchy ir`, `ruchy prove`, `ruchy transpile` and
//! `ruchy wasm`.
//!
//! `run_with` takes the arguments and the three streams, so a test
//! drives it exactly as the binary does.

use crate::check::check;
use crate::ir::Module;
use crate::json::Json;
use crate::lower::lower;
use crate::mcp::Tool;
use crate::oblige::{Obligation, Status};
use crate::parse::parse;
use crate::vm;
use std::io::{BufRead, Write};

/// The command worked.
pub const OK: u8 = 0;
/// The program has a compile-time error or no `main` to run, or its
/// file cannot be read.
pub const REJECTED: u8 = 1;
/// The command line is not one this binary knows.
pub const USAGE: u8 = 2;
/// The program ran and faulted, or a test did not pass.
pub const FAULTED: u8 = 3;

const HELP: &str = "\
usage: ruchy <command> [--strict] <file>

  run <file>     run the program and print what `main` gives, after
                 what the program itself prints
                 A function declared as
                   tool def f (a : Int) : Result Int McpError :=
                     tool \"http://127.0.0.1:8080/mcp\"
                 is the tool `f` of the MCP server at that loopback
                 address; a call sends the token in RUCHY_MCP_TOKEN
  test <file>    run each function whose name starts with `test_`; it
                 takes no parameters, gives a `Bool` or a `Result Bool e`,
                 and passes when it gives `true` or `Ok true`
  serve <file>   serve each function marked `tool` over MCP on the
                 standard streams: one JSON-RPC message a line, until
                 the input ends
  serve --http <address> <file>
                 serve the tools over HTTP instead, at
                 http://<address>/mcp. The address is a loopback
                 address and a port in numbers, as in 127.0.0.1:8080;
                 port 0 takes a free one. Every request carries
                 `Authorization: Bearer <token>`: the token is read
                 from RUCHY_MCP_TOKEN, or made and printed when that is
                 not set. The address is printed on standard error.
  check <file>   report the first compile-time error, and each `total`
                 function not proven to end
  ir <file>      print the typed IR of the program
  prove <file>   print each obligation of the program, and whether it
                 is proven or checked at run time. When the variable
                 RUCHY_LEAN names the binary of Lean 4.37.1, Lean
                 checks the theorems of `lean`, and an obligation
                 whose theorem it proves is proven
  lean <file>    print the obligations that are stated as Lean 4
                 theorems, one for each place that could fault
  transpile <file>
                 print the program as one Rust source file that needs
                 only the standard library and runs as `run` does.
                 When RUCHY_LEAN names the binary of Lean 4.37.1, a
                 arithmetic check or index check whose theorem Lean
                 proves is left out, and an element read or written
                 without its check is in an `unsafe` block that
                 names the theorem
  transpile --out <directory> <file>
                 write three files into the directory, named as the
                 program is, and print their names: the Rust (`.rs`),
                 the Lean file of `lean` (`.lean`), and a pv contract
                 (`.contract.yaml`) that lists every obligation of
                 `prove`, whether it is proven, and its theorem
  transpile --check <directory> <file>
                 write nothing; report each of those three files that
                 is not, byte for byte, what `transpile --out` writes
                 for the program now, with the first line that differs
                 (no line for a file that is missing or is not text).
                 Name the program as it was named when they were
                 written, and set RUCHY_LEAN as it was set then
  wasm <file>    write beside the file a WebAssembly module (WASI
                 preview 1) that runs the program as `run` does; only
                 for a program whose `main` is `pure`. The variable
                 RUCHY_WASM_RUNTIME names the runtime that is packed
  judge <program> <recipe>
                 have Lean prove that a faster version gives the same, and
                 time the two; `judge --help` tells more
  replace <file.ruchy>:<def> <file.rs>:<fn>
                 put a faster body, written from the definition, into
                 a function of a Rust file; `replace --help` tells more

  --engine vm|jit
                 select the execution engine for `run` and `test`
                 (`vm` = bytecode interpreter, `jit` = native JIT
                 with interpreter fallback). Also read from
                 RUCHY_ENGINE (CLI flag takes precedence)
  --strict       with `prove`, reject a program with an obligation that
                 is not proven; with the other commands, reject one
                 with a `total` function not proven to
                 end; without it such a function runs as one not
                 marked `total`
  --version      print the version
  --help         print this text

every argument must be Unicode

exit status: 0 ok, 1 the program is rejected, 2 bad command line,
3 the program faulted or a test did not pass
";

/// `run_with` on the arguments as the system gives them and the
/// standard input. An argument that is not Unicode is a bad command
/// line: the name of a file is not guessed at.
pub fn run_os(
    args: impl Iterator<Item = std::ffi::OsString>,
    out: &mut (dyn Write + Send),
    err: &mut dyn Write,
) -> u8 {
    match args
        .map(std::ffi::OsString::into_string)
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(args) => {
            // Not locked: the lock cannot go to the thread that serves.
            let mut input = std::io::BufReader::new(std::io::stdin());
            run_with(&args, &mut input, out, err)
        }
        Err(_) => run(&[String::new(), String::new(), String::new()], out, err),
    }
}

/// `run_with` and nothing to read.
pub fn run(args: &[String], out: &mut (dyn Write + Send), err: &mut dyn Write) -> u8 {
    run_with(args, &mut std::io::empty(), out, err)
}

/// Runs the command `args` names (without the binary's own name) and
/// gives the exit status. Only `serve` reads `input`.
/// Environment variable selecting the execution engine (`vm` or `jit`).
pub const ENGINE_VAR: &str = "RUCHY_ENGINE";

fn parse_engine(name: &str) -> Result<vm::Engine, String> {
    match name {
        "vm" => Ok(vm::Engine::Interpreter),
        "jit" => Ok(vm::Engine::Jit),
        other => Err(format!("unknown engine `{other}`: expected `vm` or `jit`")),
    }
}

#[derive(Clone, Default)]
struct CliOpts {
    engine: Option<vm::Engine>,
    format_json: bool,
    only: Option<String>,
    proofs: Option<String>,
    runs: Option<usize>,
    bench_rust: bool,
}

fn parse_runs(val: &str) -> Result<usize, String> {
    match val.parse::<usize>() {
        Ok(n) if (1..=1001).contains(&n) => Ok(n),
        _ => Err(format!("invalid `--runs` `{val}`: expected 1..=1001")),
    }
}

/// The options that take a value, and what the value is.
const VALUED: [(&str, &str); 5] = [
    ("--engine", "a value (`vm` or `jit`)"),
    ("--format", "a value (`text` or `json`)"),
    ("--only", "a function prefix"),
    ("--proofs", "a Lean 4 proof file"),
    ("--runs", "a count (1..=1001)"),
];

impl CliOpts {
    fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        match (name, value) {
            ("--engine", _) => self.engine = Some(parse_engine(value)?),
            ("--format", "json") => self.format_json = true,
            ("--format", "text") => self.format_json = false,
            ("--format", other) => {
                return Err(format!(
                    "unknown format `{other}`: expected `text` or `json`"
                ))
            }
            ("--only", _) => self.only = Some(value.to_string()),
            ("--proofs", _) => self.proofs = Some(value.to_string()),
            _ => self.runs = Some(parse_runs(value)?),
        }
        Ok(())
    }
}

/// The engine, the options, and the arguments that are neither.
fn strip_opts(args: &[String]) -> Result<(vm::Engine, CliOpts, Vec<String>), String> {
    let mut opts = CliOpts::default();
    let mut rest = Vec::with_capacity(args.len());
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            rest.push(arg.clone());
            rest.extend(args.cloned());
            break;
        }
        let (name, given) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (arg.as_str(), None),
        };
        if arg == "--rust" {
            opts.bench_rust = true;
        } else if let Some((_, wants)) = VALUED.iter().find(|(n, _)| *n == name) {
            let value = given.or_else(|| args.next().map(String::as_str));
            let value = value.ok_or_else(|| format!("`{name}` requires {wants}"))?;
            opts.set(name, value)?;
        } else {
            rest.push(arg.clone());
        }
    }
    let engine = match opts.engine {
        Some(e) => e,
        None => match std::env::var(ENGINE_VAR) {
            Ok(v) if !v.is_empty() => parse_engine(&v)?,
            _ => vm::Engine::Jit,
        },
    };
    Ok((engine, opts, rest))
}

pub fn run_with(
    args: &[String],
    input: &mut (dyn BufRead + Send),
    out: &mut (dyn Write + Send),
    err: &mut dyn Write,
) -> u8 {
    let (text, status) = match strip_opts(args) {
        Ok((engine, opts, rest)) => dispatch(&rest, engine, &opts, input, out, err),
        Err(problem) => usage(&problem),
    };
    // A closed stream is not an error of the program: there is no one
    // left to tell.
    let _ = match text {
        Ok(text) => out.write_all(text.as_bytes()),
        Err(text) => err.write_all(text.as_bytes()),
    };
    status
}

/// The commands that need more of the system than WebAssembly has.
#[cfg(not(target_family = "wasm"))]
fn on_host(
    rest: &[String],
    opts: &CliOpts,
    out: &mut (dyn Write + Send),
    err: &mut dyn Write,
) -> Option<Outcome> {
    let format_json = opts.format_json;
    let (command, tail) = rest.split_first()?;
    let help = subcommand_help(command);
    Some(match (command.as_str(), tail) {
        ("bake", _) => bake_cli(tail),
        ("policy", _) => crate::policy::cli(tail, &help),
        ("lm", _) => crate::lm::cli(tail, &help),
        ("build", _) => crate::build::cli(tail, &help, opts.proofs.as_deref()),
        ("replace", _) => crate::replace::cli(tail, &help),
        ("judge", _) => crate::judge::cli(tail, &help),
        ("run", [flag, apr, file]) if flag == "--policy" && !file.starts_with("--") => {
            run_with_policy(apr, file, &[], format_json, out)
        }
        ("run", [flag, apr, file, sep, script_args @ ..])
            if flag == "--policy" && !file.starts_with("--") && sep == "--" =>
        {
            run_with_policy(apr, file, script_args, format_json, out)
        }
        ("serve", [flag, addr, file]) if flag == "--http" => serve_http(addr, file, err),
        _ => return None,
    })
}

#[cfg(target_family = "wasm")]
fn on_host(
    _: &[String],
    _: &CliOpts,
    _: &mut (dyn Write + Send),
    _: &mut dyn Write,
) -> Option<Outcome> {
    None
}

fn dispatch(
    rest: &[String],
    engine: vm::Engine,
    opts: &CliOpts,
    input: &mut (dyn BufRead + Send),
    out: &mut (dyn Write + Send),
    err: &mut dyn Write,
) -> Outcome {
    match rest {
        [flag] if flag == "--version" || flag == "-V" => {
            (Ok(format!("ruchy {}\n", env!("CARGO_PKG_VERSION"))), OK)
        }
        [flag] if flag == "--help" || flag == "-h" => (Ok(HELP.to_string()), OK),
        [command, flag] if (flag == "--help" || flag == "-h") && is_command(command) => {
            (Ok(subcommand_help(command)), OK)
        }
        _ => match on_host(rest, opts, out, err) {
            Some(done) => done,
            None => on_file(rest, engine, opts, input, out),
        },
    }
}

struct Target<'a> {
    command: &'a str,
    file: &'a str,
    strict: bool,
    script_args: &'a [String],
}

fn on_file(
    rest: &[String],
    engine: vm::Engine,
    opts: &CliOpts,
    input: &mut (dyn BufRead + Send),
    out: &mut (dyn Write + Send),
) -> Outcome {
    let format_json = opts.format_json;
    let mut run_cmd = |command, file, strict, script_args| {
        let target = Target {
            command,
            file,
            strict,
            script_args,
        };
        command_on(&target, engine, opts, input, out)
    };
    match rest {
        [command, file] if !file.starts_with("--") => run_cmd(command, file, false, &[]),
        [command, flag, file] if flag == "--strict" && !file.starts_with("--") => {
            run_cmd(command, file, true, &[])
        }
        [command, file, sep, script_args @ ..]
            if command == "run" && !file.starts_with("--") && sep == "--" =>
        {
            run_cmd(command, file, false, script_args)
        }
        [command, flag, file, sep, script_args @ ..]
            if command == "run" && flag == "--strict" && !file.starts_with("--") && sep == "--" =>
        {
            run_cmd(command, file, true, script_args)
        }
        [command, flag, dir, file] if command == "transpile" && flag == "--out" => {
            transpiled_to(dir, file, opts.proofs.as_deref())
        }
        [command, flag, dir, file] if command == "transpile" && flag == "--check" => {
            transpile_checked(dir, file, opts.proofs.as_deref())
        }
        [command, flag, file] if command == "wasm" && flag == "--direct" => {
            wasm_direct(file, &[], format_json)
        }
        [command, flag, f2, exports, file]
            if command == "wasm" && flag == "--direct" && f2 == "--export" =>
        {
            let list: Vec<&str> = exports.split(',').filter(|x| !x.is_empty()).collect();
            wasm_direct(file, &list, format_json)
        }
        _ => usage("expected a command and a file"),
    }
}

type Outcome = (Result<String, String>, u8);

fn usage(problem: &str) -> Outcome {
    (Err(format!("ruchy: {problem}\n{HELP}")), USAGE)
}

const COMMANDS: [&str; 15] = [
    "run",
    "check",
    "ir",
    "prove",
    "lean",
    "wasm",
    "transpile",
    "test",
    "bench",
    "serve",
    "bake",
    "build",
    "replace",
    "judge",
    "policy",
];

fn is_command(command: &str) -> bool {
    COMMANDS.contains(&command)
}

fn subcommand_help(command: &str) -> String {
    let summary = match command {
        "run" => "usage: ruchy run [--engine vm|jit] [--policy <file.apr>] [--format text|json] [--strict] <file> [-- <arg>...]\n\nRun the program and print what `main` gives, after what the program itself prints.\n",
        "test" => "usage: ruchy test [--engine vm|jit] [--format text|json] [--only <prefix>] [--strict] <file>\n\nRun each `test_*` function (0 args, returning `Bool` or `Result Bool e`).\n",
        "bench" => "usage: ruchy bench [--runs N] [--rust] [--format text|json] [--strict] <file>\n\nBenchmark interpreter vs JIT (and transpiled `rustc -O` with `--rust`) with exact parity verification.\n",
        "serve" => "usage: ruchy serve <file>\n       ruchy serve --http <loopback:port> <file>\n\nServe `tool` functions over MCP (stdio or loopback HTTP with Bearer token).\n",
        "check" => "usage: ruchy check [--strict] <file>\n\nType-check the program and report any `total` function not proven to end.\n",
        "ir" => "usage: ruchy ir [--format text|json] [--only <prefix>] [--strict] <file>\n\nPrint the typed IR of the program.\n",
        "prove" => "usage: ruchy prove [--strict] [--proofs <file.lean>] <file>\n\nPrint each obligation and whether it is proven (with RUCHY_LEAN=lean-4.37.1) or checked at run time.\n",
        "lean" => "usage: ruchy lean [--format text|json] [--only <prefix>] [--proofs <file.lean>] [--strict] <file>\n\nPrint the Lean 4.37.1 theorems for each place that could fault.\n",
        "transpile" => "usage: ruchy transpile [--format text|json] [--proofs <file.lean>] [--out <dir> | --check <dir>] <file>\n\nEmit std-only Rust (plus `.lean` and `.contract.yaml` with `--out`).\n",
        "wasm" => "usage: ruchy wasm [--strict] <file>\n       ruchy wasm --direct [--export <name,...>] <file>\n\nEmit a WebAssembly module (WASI preview 1) beside <file> for a `pure` `main`.\nWith --direct the module needs no host functions. A function that faults returns 0 and\nsets the global `__ruchy_fault`, which stays set until the host sets it to 0.\n",
        "build" => "usage: ruchy build [-o <out>] [--prove] [--proofs <file.lean>] [--native] [--size] [--asm] [--strict] <file>\n\nTranspile and compile a standalone native binary via rustc (with Lean 4.37.1 proven check elimination under --prove).\n",
        "judge" => "usage: ruchy judge [--record <tries.jsonl>] [--by <name>] [--no-timing] [--lean] [--code] <program> <recipe>\n       ruchy judge --search [--beam <N>] [--depth <N>] [--max-tries <N>] [--record <tries.jsonl>] [--by <name>] <program> <new recipe>\n\nApply a recipe to a program, have Lean prove that the result gives the same for every input, and time the two. With --search, try recipes and write down the fastest. Needs RUCHY_LEAN.\n\nA recipe has one step per line. A `for` loop goes by its number in the function, from 0.\n  inline <function> <called function>  the body of a function in place of the first call of it\n  fuse <function> <loop> <loop>        two loops as one\n  jam <function> <loop> <turns>        several turns of a loop at once, and the loops in them as one\n\n  --record <file>  add the try to a file, one line of JSON each\n  --by <name>      who made the recipe, for the record\n  --no-timing      stop after the proof\n  --search         try functions in place of their calls, loops as one, and 2 to 16 turns at once\n  --beam <N>       beam width for --search (default 4)\n  --depth <N>      maximum recipe depth for --search (default 4)\n  --max-tries <N>  maximum total candidate evaluations for --search (default 48)\n  --lean           print the Lean file and stop\n  --code           print the Rust of the version once it is proven, and stop\n",
        "replace" => "usage: ruchy replace [--dry-run] [--allow-tie] [--new-order] [--lengths N,..] [--range LOW:HIGH] [--use <built-in>[=<fn>],..] [--edition <year>] [--report <page.html>] <file.ruchy>:<def> <file.rs>:<fn>\n       ruchy replace --avx2 [any of these but --allow-tie] <file.ruchy>:<def> <file.rs>:<fn>\n       ruchy replace --asm [--dry-run] [--lengths N,..] <file.ruchy>:<def> <file.rs>:<fn>\n       ruchy replace --ptx [--dry-run] <file.ruchy>:<def> <file.rs>:<fn>\n       ruchy replace --check <file.rs>\n\nPut a faster body, written from the Ruchy definition, into a function of a Rust file. The file is changed only when the new body gives the same result for every input tried and is faster beyond the noise. With --new-order the result it must give is the interpreter's.\n\n  --check      write each marked body again and fail if it differs\n  --dry-run    print the function instead of changing the file\n  --allow-tie  also accept a body that is neither faster nor slower\n  --range      inputs for timings, and for whole numbers in comparisons\n  --new-order  the definition adds floats in another order: hold the bodies to it\n               and the interpreter, and say how far the results move\n  --lengths    how long slices are in timings (32,1024,16384;\n               with --avx2 or --asm 31,64,127,256,1000,16384)\n  --use        built-ins the Rust file has itself, such as exp_f64\n  --edition    the edition of the Rust file (2021)\n  --report     write an HTML page with the code, the timings of every style and\n               what was compared; also when nothing is changed\n  --avx2       the body may also be the same safe Rust compiled a second time, for\n               x86-64 processors with AVX2; whether there is one is asked when it\n               runs. It is kept, with one `unsafe`, only for lengths where it is\n               1.15 times as fast as the best without; shorter slices and other\n               processors get that. Needs `std` and Rust 1.88\n  --asm        the body may also call machine code, if there is code that Lean\n               has proven to give what this definition gives: so far for\n               counting a byte in a slice, as `count` in lean/asm/count.ruchy,\n               and on x86-64 for the sum of the numbers in a text, as `parse`\n               in lean/asm/parse.ruchy.\n               It is kept, with one `unsafe`, only for lengths where it is 1.15\n               times as fast as the best safe Rust; shorter slices and other\n               processors get safe Rust. Needs `std` and Rust 1.88\n  --ptx        the function builds a GPU kernel with `aprender-gpu`: it takes\n               nothing and returns `PtxKernel`. Thread `i` stores the\n               definition's result for `i`, its last parameter. The function\n               is written without a timing\n",
        "bake" => "usage: ruchy bake [--strict] [--out <dir>] [--archive <file.tar>] [--html <out.html>] <file>\n       ruchy bake --dir <src> --out <dir> | --verify <dir|tar> | --verify-dir <dir> | --stats <dir>\n\nBake, verify, or inspect deterministic, content-addressed simulation/kernel bundles.\n",

        "lm" => "usage: ruchy lm --init <out.apr> [--seed <u64>] | --pretrain <in.apr> <dir> --steps <N> --out <out.apr> | --eval <apr> <dir> | --complete <apr> <prompt> | --serve-teacher <apr> | --self-play <student.apr> <teacher.apr> --rounds <N> --out <out.apr>\n\nEmbedded deterministic causal Transformer LM & two-binary self-play.\n",
        "policy" => "usage: ruchy policy --self-test | --emit <apr> | --verify <apr> | --inspect <apr>\n       ruchy policy --observe <apr> <arm> <reward> <ctx> | --select <apr> <ctx>\n       ruchy policy --train <apr> <file> | --train-dir <apr> <dir> | --eval <apr> <dir> | --diff <old> <new> | --promote <old> <new> <dir> | --fuzz <rounds>\n\nManage, train, evaluate, diff, and promote SHA-256-sealed .apr Untrusted Hint RL policy bundles.\n",
        _ => HELP,
    };
    summary.to_string()
}

type Object = Vec<(String, Json)>;

/// One line of JSON, which begins with the name of the file.
fn document(file: &str, fields: Object) -> String {
    let mut all = vec![("file".to_string(), Json::Str(file.to_string()))];
    all.extend(fields);
    format!("{}\n", Json::Object(all).write())
}

/// The program with only the functions whose name begins with `prefix`.
fn only_fns(module: &Module, prefix: &str) -> Module {
    let fns = module.fns.iter().filter(|f| f.name.starts_with(prefix));
    Module {
        types: module.types.clone(),
        fns: fns.cloned().collect(),
    }
}

fn checked(file: &str, module: &Module, notes: String, fell: &[String], json: bool) -> Outcome {
    if json {
        let obs = crate::oblige::all(module, fell);
        let fields = vec![
            ("ok".into(), Json::Bool(true)),
            ("functions".into(), Json::Int(module.fns.len() as i64)),
            ("obligations".into(), Json::Int(obs.len() as i64)),
            ("notes".into(), Json::Str(notes)),
        ];
        return (Ok(document(file, fields)), OK);
    }
    match notes.is_empty() {
        true => (Ok(String::new()), OK),
        false => (Err(notes), OK),
    }
}

fn theorems(file: &str, module: &Module, fell: &[String], opts: &CliOpts) -> Outcome {
    let mut found = crate::oblige::all(module, fell);
    let filtered = opts.only.as_deref().map(|prefix| {
        found.retain(|o| o.func.starts_with(prefix));
        only_fns(module, prefix)
    });
    let target = filtered.as_ref().unwrap_or(module);
    let text = match load_user_proofs(opts.proofs.as_deref()) {
        Ok(Some(user)) => crate::vc_user::file_with_proofs(target, &found, &user),
        Ok(None) => crate::vc::file(target, &found),
        Err(problem) => return (Err(format!("{file}: {problem}\n")), REJECTED),
    };
    if opts.format_json {
        let fields = vec![
            ("obligations".into(), Json::Int(found.len() as i64)),
            ("lean".into(), Json::Str(text)),
        ];
        return (Ok(document(file, fields)), OK);
    }
    (Ok(text), OK)
}

fn dumped(file: &str, module: &Module, opts: &CliOpts) -> Outcome {
    let filtered = opts.only.as_deref().map(|prefix| only_fns(module, prefix));
    let module = filtered.as_ref().unwrap_or(module);
    if !opts.format_json {
        return (Ok(module.dump()), OK);
    }
    let one = |f: &crate::ir::Func| {
        Json::Object(vec![
            ("name".into(), Json::Str(f.name.clone())),
            ("params".into(), Json::Int(f.params.len() as i64)),
            ("regs".into(), Json::Int(f.regs.len() as i64)),
            ("total".into(), Json::Bool(f.total)),
            ("tool".into(), Json::Bool(f.tool)),
        ])
    };
    let fns = Json::Array(module.fns.iter().map(one).collect());
    (Ok(document(file, vec![("functions".into(), fns)])), OK)
}

fn command_on(
    target: &Target<'_>,
    engine: vm::Engine,
    opts: &CliOpts,
    input: &mut (dyn BufRead + Send),
    out: &mut (dyn Write + Send),
) -> Outcome {
    let Target {
        command,
        file,
        strict,
        script_args,
    } = *target;
    let format_json = opts.format_json;
    let only = opts.only.as_deref();
    if !is_command(command) {
        return usage(&format!("unknown command `{command}`"));
    }
    let src = match std::fs::read_to_string(file) {
        Ok(src) => src,
        Err(e) => return (Err(format!("{file}: {e}\n")), REJECTED),
    };
    // `prove` reports every obligation not proven, so the first is not
    // an error before the report.
    let compiled = compile(&src, file, strict && command != "prove");
    // The commands that look for proofs ask about secrets after looking;
    // for the others nothing more will be proven.
    let compiled = compiled.and_then(|c| match command {
        "prove" | "transpile" | "lean" => Ok(c),
        _ => no_secret_fault(c),
    });
    let (module, notes, fell, tools) = match compiled {
        Ok(compiled) => compiled,
        Err(problem) => {
            if format_json && matches!(command, "check" | "prove" | "test" | "bench") {
                let fields = vec![
                    ("ok".into(), Json::Bool(false)),
                    ("error".into(), Json::Str(problem)),
                ];
                return (Ok(document(file, fields)), REJECTED);
            }
            return (Err(format!("{file}:{problem}\n")), REJECTED);
        }
    };
    match command {
        "run" => ran(file, &module, script_args, engine, format_json, out),
        "test" => tested(file, &module, engine, format_json, only, out),
        "bench" => benched(file, &module, opts),
        "serve" if tools.is_empty() => {
            let none = format!("{file}: no function is marked `tool`\n");
            (Err(none), REJECTED)
        }
        "serve" => match crate::mcp::serve(&module, &tools, input, out) {
            Ok(()) => (Ok(String::new()), OK),
            Err(problem) => (Err(format!("{file}: {problem}\n")), FAULTED),
        },
        "wasm" => match pack(file, &src, &module) {
            Ok(written) => (Ok(format!("{written}\n")), OK),
            Err(problem) => (Err(format!("{file}: {problem}\n")), REJECTED),
        },
        "transpile" => transpiled(file, &module, &fell, format_json, opts.proofs.as_deref()),
        "check" => checked(file, &module, notes, &fell, format_json),
        "lean" => theorems(file, &module, &fell, opts),
        "prove" => proved(
            file,
            &module,
            &fell,
            strict,
            format_json,
            only,
            opts.proofs.as_deref(),
        ),
        _ => dumped(file, &module, opts),
    }
}

/// `ruchy transpile`: the Rust, without the checks Lean proves never to
/// fail when `RUCHY_LEAN` names the Lean binary.
fn transpiled(
    file: &str,
    module: &Module,
    fell: &[String],
    format_json: bool,
    proofs: Option<&str>,
) -> Outcome {
    let mut found = crate::oblige::all(module, fell);
    let text = load_user_proofs(proofs).and_then(|user| {
        module.verify()?;
        crate::sites::check(&module.dump(), &found)?;
        with_lean_proofs(module, &mut found, user.as_ref())?;
        crate::oblige::secret(module, &found)?;
        crate::rust::emit_proven(module, file, &found)
    });
    match text {
        Ok(text) if format_json => {
            let doc = Json::Object(vec![
                ("file".into(), Json::Str(file.to_string())),
                ("ok".into(), Json::Bool(true)),
                ("bytes".into(), Json::Int(text.len() as i64)),
                ("rust".into(), Json::Str(text)),
            ]);
            (Ok(format!("{}\n", doc.write())), OK)
        }
        Ok(text) => (Ok(text), OK),
        Err(problem) if format_json => {
            let doc = Json::Object(vec![
                ("file".into(), Json::Str(file.to_string())),
                ("ok".into(), Json::Bool(false)),
                ("error".into(), Json::Str(problem)),
            ]);
            (Ok(format!("{}\n", doc.write())), REJECTED)
        }
        Err(problem) => (Err(format!("{file}: {problem}\n")), REJECTED),
    }
}

/// What was compiled, unless a check that stays reads a `secret`: then
/// that, to follow the name of the file and a colon.
fn no_secret_fault(compiled: Compiled) -> Result<Compiled, String> {
    let found = crate::oblige::all(&compiled.0, &compiled.2);
    crate::oblige::secret(&compiled.0, &found).map_err(|problem| format!(" {problem}"))?;
    Ok(compiled)
}

fn format_proved_json(
    file: &str,
    found: &[Obligation],
    every: usize,
    proven: bool,
    status: u8,
) -> String {
    let items: Vec<crate::json::Json> = found
        .iter()
        .map(|o| {
            let st = if o.status == Status::Proven {
                "proven"
            } else {
                "checked"
            };
            Json::Object(vec![
                ("id".into(), Json::Str(format!("{}#{}", o.func, o.number))),
                ("func".into(), Json::Str(o.func.clone())),
                ("status".into(), Json::Str(st.into())),
                ("description".into(), Json::Str(format!("{:?}", o.kind))),
            ])
        })
        .collect();
    let proven_count = found.iter().filter(|o| o.status == Status::Proven).count();
    let checked_count = found.len() - proven_count;
    let doc = Json::Object(vec![
        ("file".into(), Json::Str(file.to_string())),
        ("proven_count".into(), Json::Int(proven_count as i64)),
        ("checked_count".into(), Json::Int(checked_count as i64)),
        ("total".into(), Json::Int(found.len() as i64)),
        (
            "not_asked_for".into(),
            Json::Int((every - found.len()) as i64),
        ),
        ("ok".into(), Json::Bool(status == OK)),
        ("all_proven".into(), Json::Bool(proven)),
        ("obligations".into(), Json::Array(items)),
    ]);
    format!("{}\n", doc.write())
}

fn prove_load_error(file: &str, problem: String, format_json: bool) -> Outcome {
    if format_json {
        let fields = vec![
            ("ok".into(), Json::Bool(false)),
            ("error".into(), Json::Str(problem)),
        ];
        return (Ok(document(file, fields)), REJECTED);
    }
    (Err(format!("{file}: {problem}\n")), REJECTED)
}

fn format_proved_text(
    module: &Module,
    found: &[Obligation],
    every: usize,
    only: Option<&str>,
    checked: &str,
    proven: bool,
) -> String {
    let given = crate::oblige::assumptions(module);
    let hint = if checked.is_empty() && !proven {
        "hint: set RUCHY_LEAN=/path/to/lean-4.37.1 to discharge obligations with Lean 4.37.1\n"
    } else {
        ""
    };
    let others = match (every - found.len(), only) {
        (n @ 1.., Some(prefix)) => {
            format!(
                "not asked for: {n} obligations of functions that do not start with `{prefix}`\n"
            )
        }
        _ => String::new(),
    };
    crate::oblige::report(found) + &others + &given + checked + hint
}

/// `ruchy prove`: the obligation report.
fn proved(
    file: &str,
    module: &Module,
    fell: &[String],
    strict: bool,
    format_json: bool,
    only: Option<&str>,
    proofs: Option<&str>,
) -> Outcome {
    let user = match load_user_proofs(proofs) {
        Ok(u) => u,
        Err(problem) => return prove_load_error(file, problem, format_json),
    };
    let mut found = crate::oblige::all(module, fell);
    if let Err(problem) = crate::sites::check(&module.dump(), &found) {
        return (Err(format!("{file}: {problem}\n")), REJECTED);
    }
    let every = found.len();
    let asked = |name: &str| only.is_none_or(|prefix| name.starts_with(prefix));
    // Whether a `requires` holds is a question to every caller, so with
    // one the whole program is looked at.
    let part = only.filter(|_| {
        let mut fns = module.fns.iter();
        fns.all(|f| !asked(&f.name) || f.requires.is_empty())
    });
    let filtered_mod = part.map(|_| Module {
        types: module.types.clone(),
        fns: module
            .fns
            .iter()
            .filter(|f| asked(&f.name))
            .cloned()
            .collect(),
    });
    let target_mod = filtered_mod.as_ref().unwrap_or(module);
    if part.is_some() {
        found.retain(|o| asked(&o.func));
    }
    let checked = if found.is_empty() {
        String::new()
    } else {
        match with_lean_proofs(target_mod, &mut found, user.as_ref()) {
            Ok(line) => line,
            Err(problem) => return (Err(format!("{file}: {problem}\n")), REJECTED),
        }
    };
    found.retain(|o| asked(&o.func));
    let asked_mod = Module {
        types: module.types.clone(),
        fns: target_mod
            .fns
            .iter()
            .filter(|f| asked(&f.name))
            .cloned()
            .collect(),
    };
    if let Err(problem) = crate::oblige::secret(&asked_mod, &found) {
        return (Err(format!("{file}: {problem}\n")), REJECTED);
    }
    let proven = found.iter().all(|o| o.status == Status::Proven);
    let status = if strict && !proven { REJECTED } else { OK };
    if format_json {
        return (
            Ok(format_proved_json(file, &found, every, proven, status)),
            status,
        );
    }
    let report = format_proved_text(module, &found, every, only, &checked, proven);
    (Ok(report), status)
}

/// The name three files share, and the text of each after its extension.
type Three = (String, [(&'static str, String); 3]);

/// The three texts of `transpile --out` for the program `file`, each
/// with the extension of its file, after the name the files share; or
/// what the command gives when the program is rejected.
fn three(file: &str, proofs: Option<&str>) -> Result<Three, Outcome> {
    let rejected = |problem: String| (Err(format!("{file}: {problem}\n")), REJECTED);
    let user = load_user_proofs(proofs).map_err(rejected)?;
    let src = std::fs::read_to_string(file).map_err(|e| rejected(e.to_string()))?;
    let (module, _, fell, _) = compile(&src, file, false)
        .map_err(|problem| (Err(format!("{file}:{problem}\n")), REJECTED))?;
    let stem = std::path::Path::new(file)
        .file_stem()
        .and_then(|s| s.to_str());
    let stem =
        stem.ok_or_else(|| rejected("the file has no name to give the three files".to_string()))?;
    let mut found = crate::oblige::all(&module, &fell);
    let rust = module
        .verify()
        .and_then(|()| crate::sites::check(&module.dump(), &found))
        .and_then(|()| with_lean_proofs(&module, &mut found, user.as_ref()))
        .and_then(|_| crate::oblige::secret(&module, &found))
        .and_then(|()| crate::rust::emit_proven(&module, file, &found))
        .map_err(rejected)?;
    let contract = crate::contract::file(&module, &found, file, stem).map_err(rejected)?;
    let lean = match user.as_ref() {
        Some(u) => crate::vc_user::file_with_proofs(&module, &found, u),
        None => crate::vc::file(&module, &found),
    };
    let texts = [("rs", rust), ("lean", lean), ("contract.yaml", contract)];
    Ok((stem.to_string(), texts))
}

/// `ruchy transpile --out`: the Rust of `transpile`, the Lean file and
/// the pv contract, written into `dir` under the name of the program.
/// Nothing is written when the program is rejected. The files are
/// written one after another: when one cannot be, those before it stay
/// and the command fails. A file that is the program under another
/// name is not written over, but a hard link to it is not seen.
fn transpiled_to(dir: &str, file: &str, proofs: Option<&str>) -> Outcome {
    let rejected = |problem: String| (Err(format!("{file}: {problem}\n")), REJECTED);
    let (stem, texts) = match three(file, proofs) {
        Ok(three) => three,
        Err(outcome) => return outcome,
    };
    let (dir, path) = (std::path::Path::new(dir), std::path::Path::new(file));
    let whole = |p: &std::path::Path| std::fs::canonicalize(p).ok();
    let mut names = String::new();
    for (extension, _) in &texts {
        let to = dir.join(format!("{stem}.{extension}"));
        if whole(&to).is_some_and(|t| Some(t) == whole(path)) {
            return rejected(format!(
                "{} would be written over the program",
                to.display()
            ));
        }
    }
    if let Err(e) = std::fs::create_dir_all(dir) {
        return rejected(format!("{}: {e}", dir.display()));
    }
    for (extension, text) in &texts {
        let to = dir.join(format!("{stem}.{extension}"));
        if let Err(e) = std::fs::write(&to, text) {
            return rejected(format!("{}: {e}", to.display()));
        }
        names.push_str(&format!("{}\n", to.display()));
    }
    (Ok(names), OK)
}

/// Where `has` first differs from `wants`: the number of the line, and
/// the line of each, or nothing where one has ended.
fn differs<'a>(has: &'a str, wants: &'a str) -> Option<(usize, &'a str, &'a str)> {
    let (mut has, mut wants) = (has.split('\n'), wants.split('\n'));
    let mut line = 1;
    loop {
        match (has.next(), wants.next()) {
            (None, None) => return None,
            (h, w) if h == w => line += 1,
            (h, w) => return Some((line, h.unwrap_or(""), w.unwrap_or(""))),
        }
    }
}

/// `ruchy transpile --check`: whether the three files in `dir` are what
/// `transpile --out` writes for the program now, byte for byte. A
/// contract that says `proven` of what is not, Rust with a check taken
/// out, and files of another program are all reported: every file that
/// differs is named with its first line that does.
fn transpile_checked(dir: &str, file: &str, proofs: Option<&str>) -> Outcome {
    let (stem, texts) = match three(file, proofs) {
        Ok(three) => three,
        Err(outcome) => return outcome,
    };
    let dir = std::path::Path::new(dir);
    let mut wrong = String::new();
    for (extension, wants) in &texts {
        let at = dir.join(format!("{stem}.{extension}"));
        let name = at.display();
        let bytes = match std::fs::read(&at) {
            Ok(bytes) => bytes,
            Err(e) => {
                wrong.push_str(&format!("{file}: {name}: {e}\n"));
                continue;
            }
        };
        if bytes == wants.as_bytes() {
            continue;
        }
        // The bytes differ. Where they are not text the lines can read
        // the same: the file is then named with no line.
        let has = String::from_utf8_lossy(&bytes);
        let Some((line, has, wants)) = differs(&has, wants) else {
            wrong.push_str(&format!(
                "{file}: {name}: not what `transpile` writes for this program, and not text\n"
            ));
            continue;
        };
        {
            wrong.push_str(&format!(
                "{file}: {name}:{line}: not what `transpile` writes for this program\n  \
                 has:   {has}\n  wants: {wants}\n"
            ));
        }
    }
    if wrong.is_empty() {
        (Ok(String::new()), OK)
    } else {
        (Err(wrong), REJECTED)
    }
}

fn load_user_proofs(path: Option<&str>) -> Result<Option<crate::vc_user::UserProofs>, String> {
    path.map(crate::vc_user::UserProofs::from_file).transpose()
}

/// Has Lean check the theorems of `module` when `RUCHY_LEAN` names the
/// Lean binary, and marks in `found` what it proved. Gives the line
/// that says so, or nothing when the variable is not set.
#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub(crate) fn with_lean(module: &Module, found: &mut [Obligation]) -> Result<String, String> {
    with_lean_proofs(module, found, None)
}

#[cfg(not(target_family = "wasm"))]
fn with_lean_proofs(
    module: &Module,
    found: &mut [Obligation],
    user: Option<&crate::vc_user::UserProofs>,
) -> Result<String, String> {
    use crate::lean::{check, BUDGET, LEAN_VAR};
    let Some(lean) = std::env::var_os(LEAN_VAR) else {
        return Ok(String::new());
    };
    let text = match user {
        Some(u) => crate::vc_user::file_with_proofs(module, found, u),
        None => crate::vc::file(module, found),
    };
    let printed = check(&lean, &text, BUDGET)?;
    crate::vc::mark(module, found, &printed).map_err(|func| {
        format!("`{func}`: the theorems are not those of its obligations; nothing is proven")
    })?;
    let version = crate::vc::LEAN_VERSION;
    Ok(format!("proofs checked by Lean {version}\n"))
}

#[cfg(target_family = "wasm")]
fn with_lean_proofs(
    _: &Module,
    _: &mut [Obligation],
    _: Option<&crate::vc_user::UserProofs>,
) -> Result<String, String> {
    Ok(String::new())
}

/// `ruchy serve --http`: says on `err` where the server is, then serves
/// until the process ends.
#[cfg(not(target_family = "wasm"))]
fn serve_http(addr: &str, file: &str, err: &mut dyn Write) -> Outcome {
    use crate::mcp_http::{bind, token, Limits, TOKEN_VAR};
    let rejected = |problem: String| (Err(format!("{file}: {problem}\n")), REJECTED);
    let listener = match bind(addr) {
        Ok(listener) => listener,
        Err(problem) => return rejected(problem),
    };
    // One that is no text is refused below, not passed over.
    let given = std::env::var_os(TOKEN_VAR).map(|t| t.to_string_lossy().into_owned());
    let (token, made) = match token(given) {
        Ok(token) => token,
        Err(problem) => return rejected(problem),
    };
    let stop = std::sync::atomic::AtomicBool::new(false);
    let said = |at: std::net::SocketAddr| {
        let token = if made {
            format!("ruchy: token {token}\n")
        } else {
            String::new()
        };
        // If no one can be told, they cannot call either; serving goes on.
        let _ = err.write_all(format!("ruchy: serving at http://{at}/mcp\n{token}").as_bytes());
        let _ = err.flush();
    };
    match serve_on(file, &listener, &token, Limits::default(), &stop, said) {
        Ok(()) => (Ok(String::new()), OK),
        Err(refused) => refused,
    }
}

/// Serves the tools of `file` over HTTP to the connections of
/// `listener` (see `mcp_http::serve`), after calling `ready` with the
/// address once the program is compiled.
#[cfg(not(target_family = "wasm"))]
pub fn serve_on(
    file: &str,
    listener: &std::net::TcpListener,
    token: &str,
    limits: crate::mcp_http::Limits,
    stop: &std::sync::atomic::AtomicBool,
    ready: impl FnOnce(std::net::SocketAddr),
) -> Result<(), (Result<String, String>, u8)> {
    let rejected = |problem: String| (Err(format!("{file}: {problem}\n")), REJECTED);
    let src =
        std::fs::read_to_string(file).map_err(|e| (Err(format!("{file}: {e}\n")), REJECTED))?;
    let (module, _, _, tools) = compile(&src, file, false)
        .and_then(no_secret_fault)
        .map_err(|problem| (Err(format!("{file}:{problem}\n")), REJECTED))?;
    if tools.is_empty() {
        return Err(rejected("no function is marked `tool`".to_string()));
    }
    let at = listener.local_addr().map_err(|e| rejected(e.to_string()))?;
    ready(at);
    crate::mcp_http::serve(&module, &tools, listener, token, limits, stop)
        .map_err(|problem| (Err(format!("{file}: {problem}\n")), FAULTED))
}

/// Runs `main` of the module and gives what `run` prints after it.
fn ran(
    file: &str,
    module: &Module,
    script_args: &[String],
    engine: vm::Engine,
    format_json: bool,
    out: &mut (dyn Write + Send),
) -> Outcome {
    let eng_name = match engine {
        vm::Engine::Interpreter => "vm",
        vm::Engine::Jit => "jit",
    };
    if format_json {
        let mut cap = Vec::new();
        let reply = |ok, mut extra: Object, status| {
            let mut fields = vec![
                ("engine".into(), Json::Str(eng_name.into())),
                ("ok".into(), Json::Bool(ok)),
            ];
            fields.append(&mut extra);
            (Ok(document(file, fields)), status)
        };
        return match vm::run_with_args(module, script_args, &mut cap, engine) {
            Ok(value) => reply(
                true,
                vec![
                    ("value".into(), Json::Str(value)),
                    (
                        "stdout".into(),
                        Json::Str(String::from_utf8_lossy(&cap).into_owned()),
                    ),
                ],
                OK,
            ),
            Err(vm::Fault::Exit(code)) => reply(
                code == 0,
                vec![
                    ("exit_code".into(), Json::Int(i64::from(code))),
                    (
                        "stdout".into(),
                        Json::Str(String::from_utf8_lossy(&cap).into_owned()),
                    ),
                ],
                code,
            ),
            Err(vm::Fault::Entry(problem)) => {
                reply(false, vec![("error".into(), Json::Str(problem))], REJECTED)
            }
            Err(fault) => reply(
                false,
                vec![("fault".into(), Json::Str(fault.to_string()))],
                FAULTED,
            ),
        };
    }
    match vm::run_with_args(module, script_args, out, engine) {
        Ok(value) => (Ok(format!("{value}\n")), OK),
        Err(vm::Fault::Exit(code)) => (Ok(String::new()), code),
        Err(vm::Fault::Entry(problem)) => (Err(format!("{file}: {problem}\n")), REJECTED),
        Err(fault) => (Err(format!("{file}: fault: {fault}\n")), FAULTED),
    }
}

/// Whether a function is a test: its name starts with `test_`.
/// A test that reads or writes gives a `Result`, as every function that
/// does must.
fn is_shaped(f: &crate::ir::Func) -> bool {
    use crate::types::Ty;
    let gives = match &f.ret {
        Ty::Bool => true,
        Ty::Named(name, of) => name == "Result" && of.first() == Some(&Ty::Bool),
        _ => false,
    };
    f.params.is_empty() && gives
}

fn is_test(name: &str) -> bool {
    name.starts_with("test_")
}

fn not_passed(result: &Result<String, vm::Fault>) -> Option<String> {
    match result {
        Ok(value) if value == "true" || value == "Ok true" => None,
        Ok(value) => Some(format!("gave {value}")),
        Err(fault) => Some(format!("fault: {fault}")),
    }
}

/// `ruchy test`: runs every function whose name starts with `test_`,
/// each from a fresh start and in the order of the file. A test takes
/// no parameters and gives a `Bool` or a `Result Bool e`; it passes
/// when it gives `true` or `Ok true`.
/// One line is given for each and one for the count. The status is
/// `FAULTED` when a test does not pass, and `REJECTED` when the file
/// has no tests or one of another shape.
fn tested(
    file: &str,
    module: &Module,
    engine: vm::Engine,
    format_json: bool,
    only: Option<&str>,
    out: &mut (dyn Write + Send),
) -> Outcome {
    let mut tests: Vec<_> = module.fns.iter().filter(|f| is_test(&f.name)).collect();
    if let Some(prefix) = only {
        tests.retain(|f| f.name.starts_with(prefix));
    }
    // With `--format json` every answer is a document.
    let refused = |problem: String, status| {
        if format_json {
            let error = ("error".into(), Json::Str(problem));
            let fields = vec![("ok".into(), Json::Bool(false)), error];
            return (Ok(document(file, fields)), status);
        }
        (Err(format!("{file}: {problem}\n")), status)
    };
    if tests.is_empty() {
        let none = match only {
            Some(p) => format!("no `test_*` function matches `--only {p}`"),
            None => "no function has a name that starts with `test_`".to_string(),
        };
        return refused(none, REJECTED);
    }
    if let Some(f) = tests.iter().find(|f| !is_shaped(f)) {
        let name = &f.name;
        let wrong = format!(
            "the test `{name}` must take no parameters and give a `Bool` or a `Result Bool e`"
        );
        return refused(wrong, REJECTED);
    }
    let names: Vec<&str> = tests.iter().map(|f| f.name.as_str()).collect();
    let mut printed = Vec::new();
    let out = if format_json { &mut printed } else { out };
    let ran = match vm::run_each(module, out, engine, &names) {
        Ok(ran) => ran,
        Err(fault) => return refused(format!("fault: {fault}"), FAULTED),
    };
    let (mut text, mut failed) = (String::new(), 0);
    let mut cases = Vec::with_capacity(names.len());
    for (name, result) in names.iter().zip(&ran) {
        let problem = not_passed(result);
        let ok = problem.is_none();
        failed += usize::from(!ok);
        text += &match &problem {
            None => format!("ok {name}\n"),
            Some(problem) => format!("FAILED {name}: {problem}\n"),
        };
        if format_json {
            cases.push(Json::Object(vec![
                ("name".into(), Json::Str((*name).to_string())),
                ("ok".into(), Json::Bool(ok)),
                ("detail".into(), Json::Str(problem.unwrap_or_default())),
            ]));
        }
    }
    let passed = names.len() - failed;
    let status = if failed == 0 { OK } else { FAULTED };
    if format_json {
        let printed = String::from_utf8_lossy(&printed).into_owned();
        let fields = vec![
            ("ok".into(), Json::Bool(failed == 0)),
            ("stdout".into(), Json::Str(printed)),
            ("passed".into(), Json::Int(passed as i64)),
            ("failed".into(), Json::Int(failed as i64)),
            ("cases".into(), Json::Array(cases)),
        ];
        return (Ok(document(file, fields)), status);
    }
    text += &format!("{passed} passed, {failed} failed\n");
    (Ok(text), status)
}

fn bench_transpiled_rust(
    file: &str,
    module: &Module,
    runs: usize,
) -> Result<(f64, String), String> {
    let rs = crate::rust::emit(module, file).map_err(|e| format!("{file}: {e}\n"))?;
    let dir = crate::temp::folder("bench").map_err(|e| format!("{file}: {e}\n"))?;
    let rs_path = dir.join("prog.rs");
    let bin_path = dir.join("prog");
    std::fs::write(&rs_path, &rs).map_err(|e| format!("{file}: {e}\n"))?;
    let compile = std::process::Command::new("rustc")
        .args(["-O", "--edition=2021"])
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .map_err(|e| format!("{file}: failed to run `rustc`: {e}\n"))?;
    if !compile.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(format!(
            "{file}: `rustc -O` failed: {}\n",
            String::from_utf8_lossy(&compile.stderr)
        ));
    }
    let mut times = Vec::with_capacity(runs);
    let mut last = String::new();
    for _ in 0..runs {
        let t0 = std::time::Instant::now();
        let out = std::process::Command::new(&bin_path)
            .output()
            .map_err(|e| format!("{file}: failed to run compiled binary: {e}\n"))?;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        if !out.status.success() {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(format!(
                "{file}: compiled Rust exited with {}: {}\n",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        times.push(ms);
        last = String::from_utf8_lossy(&out.stdout).trim().to_string();
    }
    let _ = std::fs::remove_dir_all(&dir);
    times.sort_by(f64::total_cmp);
    Ok((times[times.len() / 2], last))
}

/// The median time in milliseconds and the result of one engine.
fn bench_engine(
    file: &str,
    module: &Module,
    runs: usize,
    engine: vm::Engine,
) -> Result<(f64, String), String> {
    let mut times = Vec::with_capacity(runs);
    let mut last = String::new();
    for _ in 0..runs {
        let mut sink = Vec::new();
        let t0 = std::time::Instant::now();
        let res = vm::run_with(module, &mut sink, engine);
        last = res.map_err(|f| format!("{file}: fault: {f}\n"))?;
        times.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    Ok((times[times.len() / 2], last))
}

fn benched(file: &str, module: &Module, opts: &CliOpts) -> Outcome {
    match bench_all(file, module, opts) {
        Ok(text) => (Ok(text), OK),
        Err(problem) => (Err(problem), FAULTED),
    }
}

fn bench_all(file: &str, module: &Module, opts: &CliOpts) -> Result<String, String> {
    let runs = opts.runs.unwrap_or(11);
    let (vm_ms, vm_out) = bench_engine(file, module, runs, vm::Engine::Interpreter)?;
    let same = |name: &str, out: &str| match out == vm_out {
        true => Ok(()),
        false => Err(format!(
            "{file}: parity mismatch between vm (`{vm_out}`) and {name} (`{out}`)\n"
        )),
    };
    let faster = |ms: f64| if ms > 0.0 { vm_ms / ms } else { 1.0 };
    let (jit_ms, jit_out) = bench_engine(file, module, runs, vm::Engine::Jit)?;
    same("jit", &jit_out)?;
    let speedup = faster(jit_ms);
    let mut rust = None;
    if opts.bench_rust {
        let (ms, out) = bench_transpiled_rust(file, module, runs)?;
        same("rust", &out)?;
        rust = Some((ms, faster(ms)));
    }
    if opts.format_json {
        let mut fields = vec![
            ("runs".into(), Json::Int(runs as i64)),
            ("vm_median_ms".into(), Json::Float(vm_ms)),
            ("jit_median_ms".into(), Json::Float(jit_ms)),
            ("speedup".into(), Json::Float(speedup)),
            ("parity".into(), Json::Bool(true)),
        ];
        if let Some((ms, speedup)) = rust {
            fields.push(("rust_median_ms".into(), Json::Float(ms)));
            fields.push(("rust_speedup".into(), Json::Float(speedup)));
        }
        return Ok(document(file, fields));
    }
    let mut text = format!(
        "bench {file} (runs={runs})\n  vm:  {vm_ms:.3} ms (median)\n  jit: {jit_ms:.3} ms (median)\n"
    );
    text += &match rust {
        Some((ms, r)) => format!(
            "  rust: {ms:.3} ms (median, {r:.2}x vs vm)\n  speedup: {speedup:.2}x jit, {r:.2}x rust (parity: ok)\n"
        ),
        None => format!("  speedup: {speedup:.2}x (parity: ok)\n"),
    };
    Ok(text)
}

/// `ruchy run` on a program held as text, as a runtime built for
/// WebAssembly runs the program packed into it. `form` is the form the
/// text is in (see `crate::wasm`). The program is named `program` in
/// what is reported.
pub fn run_packed(src: &str, form: u8, out: &mut (dyn Write + Send), err: &mut dyn Write) -> u8 {
    let Ok(args) = std::env::args_os()
        .skip(1)
        .map(std::ffi::OsString::into_string)
        .collect::<Result<Vec<_>, _>>()
    else {
        let _ = err.write_all(b"ruchy: every argument must be Unicode\n");
        return USAGE;
    };
    run_packed_with_args(src, form, &args, out, err)
}

/// `run_packed` with explicit script arguments returned by `args ()`.
pub fn run_packed_with_args(
    src: &str,
    form: u8,
    script_args: &[String],
    out: &mut (dyn Write + Send),
    err: &mut dyn Write,
) -> u8 {
    // The name with an extension tells `compile` the form.
    let named = match form {
        crate::wasm::YAML => "program.yaml",
        crate::wasm::ENGLISH => "program.en",
        _ => PACKED,
    };
    let (text, status) = match compile(src, named, false).and_then(no_secret_fault) {
        Ok((module, ..)) => ran(
            PACKED,
            &module,
            script_args,
            vm::Engine::Interpreter,
            false,
            out,
        ),
        Err(problem) => (Err(format!("{PACKED}:{problem}\n")), REJECTED),
    };
    let _ = match text {
        Ok(text) => out.write_all(text.as_bytes()),
        Err(text) => err.write_all(text.as_bytes()),
    };
    status
}

const PACKED: &str = "program";

/// The variable that names the file of the runtime built for
/// WebAssembly.
pub const RUNTIME: &str = "RUCHY_WASM_RUNTIME";

/// Writes the WebAssembly module of the program beside `file`, with
/// `wasm` for its extension, and gives the name written; or why not.
fn wasm_direct(file: &str, exports: &[&str], format_json: bool) -> Outcome {
    let rejected = |problem: String| (Err(format!("{file}: {problem}\n")), REJECTED);
    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => return rejected(e.to_string()),
    };
    let (module, _, _, _) = match compile(&src, file, false).and_then(no_secret_fault) {
        Ok(c) => c,
        Err(problem) => return (Err(format!("{file}:{problem}\n")), REJECTED),
    };
    let to = std::path::Path::new(file).with_extension("wasm");
    let name = to.to_string_lossy().into_owned();
    if to == std::path::Path::new(file) {
        return rejected("the module would be written over the program".to_string());
    }
    let bytes = match crate::wasm::emit_direct(&module, exports) {
        Ok(b) => b,
        Err(problem) => return rejected(problem),
    };
    let byte_len = bytes.len();
    let part = to.with_extension(format!("wasm.{}.part", std::process::id()));
    let written = std::fs::write(&part, &bytes).and_then(|()| std::fs::rename(&part, &to));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&part);
        return rejected(format!("{name}: {e}"));
    }
    if format_json {
        let mut exps = vec![Json::Str("main".to_string())];
        for e in exports {
            if *e != "main" {
                exps.push(Json::Str((*e).to_string()));
            }
        }
        let doc = Json::Object(vec![
            ("file".into(), Json::Str(file.to_string())),
            ("wasm".into(), Json::Str(name)),
            ("bytes".into(), Json::Int(byte_len as i64)),
            ("exports".into(), Json::Array(exps)),
            ("wasi_imports".into(), Json::Int(0)),
        ]);
        return (Ok(format!("{}\n", doc.write())), OK);
    }
    (Ok(format!("{name}\n")), OK)
}

fn pack(file: &str, src: &str, module: &Module) -> Result<String, String> {
    let Some(main) = module.fns.iter().find(|f| f.name == "main") else {
        return Err("the program has no `main`".to_string());
    };
    if !main.params.is_empty() {
        return Err("`main` takes parameters".to_string());
    }
    if !main.effects.is_pure() {
        return Err(format!("{} `{}`", crate::wasm::REFUSED, main.effects));
    }
    let to = std::path::Path::new(file).with_extension("wasm");
    let name = to.to_string_lossy().into_owned();
    if to == std::path::Path::new(file) {
        return Err("the module would be written over the program".to_string());
    }
    let runtime = std::env::var_os(RUNTIME).ok_or_else(|| {
        format!(
            "{RUNTIME} does not name the runtime to pack; build it with `wasm/build.sh`              and set {RUNTIME}=/path/to/ruchy-wasm.wasm (see wasm/README.md)"
        )
    })?;
    // Two names of one file are the same once each is made whole.
    let whole = |p: &std::path::Path| std::fs::canonicalize(p).ok();
    if whole(&to).is_some_and(|t| Some(t) == whole(std::path::Path::new(&runtime))) {
        return Err("the module would be written over the runtime".to_string());
    }
    let runtime = std::fs::read(&runtime)
        .map_err(|e| format!("the runtime {}: {e}", runtime.to_string_lossy()))?;
    let form = if crate::yaml::names(file) {
        crate::wasm::YAML
    } else if crate::english::names(file) {
        crate::wasm::ENGLISH
    } else {
        crate::wasm::TERSE
    };
    let made = crate::wasm::emit(&runtime, src, form)?;
    // Written under another name and then renamed: a module of that
    // name from before, or a link of that name to another file, is
    // replaced and never written through.
    let part = to.with_extension(format!("wasm.{}.part", std::process::id()));
    let written = std::fs::write(&part, made).and_then(|()| std::fs::rename(&part, &to));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&part);
        return Err(format!("{name}: {e}"));
    }
    Ok(name)
}

/// What `compile` gives: the module, a line for each `total` function
/// not proven to end, the names of those functions, and the tools.
type Compiled = (Module, String, Vec<String>, Vec<Tool>);

/// The module of the program `src`, a line for each `total` function
/// not proven to end, the names of those functions, and the functions
/// marked `tool`; or what is
/// wrong, to follow the name `file` and a colon. Under `strict` the
/// first unproven function is what is wrong.
fn compile(src: &str, file: &str, strict: bool) -> Result<Compiled, String> {
    let program = if crate::yaml::names(file) {
        crate::yaml::parse(src)
    } else if crate::english::names(file) {
        crate::english::parse(src)
    } else {
        parse(src)
    };
    let program = program.map_err(|e| e.to_string())?;
    let checked = check(&program).map_err(|e| e.to_string())?;
    if let (true, Some(first)) = (strict, checked.fallbacks.first()) {
        return Err(format!(
            "{}:{}: {}",
            first.pos.line, first.pos.col, first.msg
        ));
    }
    let notes = checked.fallbacks.iter().map(|b| {
        let (line, col) = (b.pos.line, b.pos.col);
        format!("{file}:{line}:{col}: note: {}\n", b.msg)
    });
    let fell = checked.fallbacks.iter().map(|b| b.func.clone());
    let tools = checked.fns.iter().filter(|f| f.tool);
    let tools: Result<Vec<Tool>, crate::Error> = tools
        .map(|f| crate::mcp::tool_of(f, &checked.types))
        .collect();
    let tools = tools.map_err(|e| e.to_string())?;
    Ok((lower(&checked), notes.collect(), fell.collect(), tools))
}

/// The options of `bake` that take a value, and what the value is.
#[cfg(not(target_family = "wasm"))]
const BAKE_VALUED: [(&str, &str); 7] = [
    ("--out", "a directory"),
    ("--html", "an output .html path"),
    ("--archive", "a path"),
    ("--verify", "a directory or .tar path"),
    ("--dir", "a source directory"),
    ("--verify-dir", "a directory"),
    ("--stats", "a directory"),
];

#[cfg(not(target_family = "wasm"))]
#[derive(Default)]
struct BakeArgs {
    strict: bool,
    file: Option<String>,
    values: std::collections::HashMap<&'static str, String>,
}

#[cfg(not(target_family = "wasm"))]
impl BakeArgs {
    fn new(tail: &[String]) -> Result<BakeArgs, String> {
        let mut args = BakeArgs::default();
        let mut tail = tail.iter();
        while let Some(arg) = tail.next() {
            if arg == "--strict" {
                args.strict = true;
            } else if let Some((name, wants)) = BAKE_VALUED.iter().find(|(n, _)| n == arg) {
                let value = tail.next();
                let value = value.ok_or_else(|| format!("bake: {name} needs {wants}\n"))?;
                args.values.insert(name, value.clone());
            } else if !arg.starts_with('-') && args.file.is_none() {
                args.file = Some(arg.clone());
            } else {
                return Err(format!("bake: unexpected argument `{arg}`\n"));
            }
        }
        Ok(args)
    }

    fn path(&self, name: &str) -> Option<&std::path::Path> {
        self.values.get(name).map(std::path::Path::new)
    }
}

#[cfg(not(target_family = "wasm"))]
fn bake_cli(tail: &[String]) -> Outcome {
    use crate::bake;
    let args = match BakeArgs::new(tail) {
        Ok(args) => args,
        Err(problem) => return (Err(problem), USAGE),
    };
    let strict = args.strict;
    let out = args.path("--out").unwrap_or(std::path::Path::new("."));
    let done = if let Some(target) = args.path("--verify") {
        bake::verify(target)
    } else if let Some(target) = args.path("--verify-dir") {
        bake::verify_dir(target)
    } else if let Some(html) = args.path("--html") {
        let Some(file) = &args.file else {
            return (Err("bake --html: missing input file\n".into()), USAGE);
        };
        // This text ends its own line.
        return match bake::bake_html(file, html, strict) {
            Ok(text) => (Ok(text), OK),
            Err(problem) => (Err(format!("{problem}\n")), REJECTED),
        };
    } else if let Some(target) = args.path("--stats") {
        bake::stats_dir(target)
    } else if let Some(from) = args.path("--dir") {
        bake::bake_dir(from, out, strict)
    } else if let Some(file) = &args.file {
        bake::bake(file, out, args.path("--archive"), strict)
    } else {
        return (Err("bake: missing input file\n".into()), USAGE);
    };
    match done {
        Ok(text) => (Ok(format!("{text}\n")), OK),
        Err(problem) => (Err(format!("{problem}\n")), REJECTED),
    }
}

#[cfg(not(target_family = "wasm"))]
fn run_with_policy(
    apr_path: &str,
    file: &str,
    script_args: &[String],
    format_json: bool,
    out: &mut (dyn Write + Send),
) -> (Result<String, String>, u8) {
    let text = match std::fs::read_to_string(apr_path) {
        Ok(t) => t,
        Err(e) => return (Err(format!("run --policy: {apr_path}: {e}\n")), 1),
    };
    let (pol, _) = match crate::policy::AprPolicy::from_apr_text(&text) {
        Ok(v) => v,
        Err(e) => return (Err(format!("run --policy: {e}\n")), REJECTED),
    };
    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => return (Err(format!("{file}: {e}\n")), 1),
    };
    let module = match compile(&src, file, false).and_then(no_secret_fault) {
        Ok((module, ..)) => module,
        Err(why) => return (Err(format!("{file}:{why}\n")), REJECTED),
    };
    let ctx = crate::policy::module_features(&module, pol.dim);
    let engine = if !pol.arms.is_empty() {
        let idx = pol.select_arm(&ctx);
        if pol.arms[idx].name == "vm" {
            vm::Engine::Interpreter
        } else {
            vm::Engine::Jit
        }
    } else {
        vm::Engine::Jit
    };
    ran(file, &module, script_args, engine, format_json, out)
}
