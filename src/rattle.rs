//! Rattle (`.rt`, `#![dialect(Rust)]`) lowering and anti-spoofing x86-64 Linux verifier.
//!
//! Unified Spec v3.1 (Phase 2.1–2.2, Opus #9–#10, C-06, FALSIFY-RUCHY-05):
//! - Stage 1 subset: scalar `Int` (`i64`), `Nat` (`u64`), `Bool` (`bool`), `let`, `if`, calls.
//! - Stage 2 subset: bounded `for` loops and read-only `Vec Int` (`&[i64]`) slice indexing/`len`.
//! - Explicitly refuses closures/`FnRef`, CoW `SetIndex`, `f32`/`f64`, `Str`, `Prim`,
//!   `Tuple`/`Record`/`Variant`, unbounded `Loop`, and `std::io` (zero `{ 0 }` stubs).
//! - Never emits Ruchy `requires`/`ensures` as proved Rattle contracts (`THREAT_MODEL.md:25`).
//! - Pre-exec SHA-256 binary pin + fresh-tempdir `.verdict`/`\x7fELF` verification on x86-64 Linux.

use crate::ast::{BinOp, UnOp};
use crate::ir::{Const, Module, Op, Reg};
use crate::types::Ty;
use std::fmt::Write as _;

/// Environment variable pointing to a prebuilt, digest-pinned x86-64 Linux Rattle binary.
pub const RATTLE_VAR: &str = "RUCHY_RATTLE";

/// Compiled-in SHA-256 allowlist for trusted x86-64 Linux Rattle (`commit 3237c1496`) binaries.
/// Empty until the one-time `~/src/rattle` bootstrap digest is recorded on `intel` (fail-closed).
pub const PINNED_RATTLE_SHA256: &[&str] = &[];

/// Honest Rattle verification status (never conflating `--unproved` or stubs with proof).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RattleStatus {
    Refused,
    EmittedUnchecked,
    Parsed,
    BuiltUnproved,
    MemorySafeProved,
    ContractProved,
}

impl RattleStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::EmittedUnchecked => "emitted-unchecked",
            Self::Parsed => "parsed",
            Self::BuiltUnproved => "built-unproved",
            Self::MemorySafeProved => "memory-safe-proved",
            Self::ContractProved => "contract-proved",
        }
    }
}

fn rt_ty(ty: &Ty, param: bool) -> Result<&'static str, String> {
    match ty {
        Ty::Tuple(ts) if ts.is_empty() => Ok("()"),
        Ty::Int => Ok("i64"),
        Ty::Nat | Ty::Fin(_) => Ok("u64"),
        Ty::Bool => Ok("bool"),
        Ty::Vec(elem, _) if param && matches!(elem.as_ref(), Ty::Int) => Ok("&[i64]"),
        other => Err(format!("rattle subset refuses type `{other}`")),
    }
}

fn rt_zero(ty: &Ty) -> Result<&'static str, String> {
    match ty {
        Ty::Tuple(ts) if ts.is_empty() => Ok("()"),
        Ty::Int => Ok("0i64"),
        Ty::Nat | Ty::Fin(_) => Ok("0u64"),
        Ty::Bool => Ok("false"),
        other => Err(format!("rattle subset refuses local type `{other}`")),
    }
}

fn rt_ident(name: &str) -> String {
    if name == "main" {
        "ruchy_main".to_string()
    } else {
        format!("r_{name}")
    }
}

fn emit_ops(ops: &[Op], out: &mut String, indent: usize) -> Result<(), String> {
    let pad = " ".repeat(indent);
    for op in ops {
        match op {
            Op::Tuple(d, args) if args.is_empty() => {
                let _ = writeln!(out, "{pad}v{d} = ();");
            }
            Op::Const(d, c) => match c {
                Const::Int(n) => {
                    let _ = writeln!(out, "{pad}v{d} = {n}i64;");
                }
                Const::Nat(n) => {
                    let _ = writeln!(out, "{pad}v{d} = {n}u64;");
                }
                Const::Bool(b) => {
                    let _ = writeln!(out, "{pad}v{d} = {b};");
                }
                other => return Err(format!("rattle subset refuses constant `{other:?}`")),
            },
            Op::Move(d, a) => {
                let _ = writeln!(out, "{pad}v{d} = v{a};");
            }
            Op::Un(d, u, a) => {
                let sym = match u {
                    UnOp::Neg => "-",
                    UnOp::Not => "!",
                };
                let _ = writeln!(out, "{pad}v{d} = {sym}v{a};");
            }
            Op::Bin(d, bop, a, b) => {
                let sym = match bop {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    BinOp::Rem => "%",
                    BinOp::Eq => "==",
                    BinOp::Ne => "!=",
                    BinOp::Lt => "<",
                    BinOp::Le => "<=",
                    BinOp::Gt => ">",
                    BinOp::Ge => ">=",
                    BinOp::And => "&&",
                    BinOp::Or => "||",
                };
                let _ = writeln!(out, "{pad}v{d} = v{a} {sym} v{b};");
            }
            Op::Len(d, a) => {
                let _ = writeln!(out, "{pad}v{d} = v{a}.len() as u64;");
            }
            Op::Index(d, a, i) => {
                let _ = writeln!(out, "{pad}v{d} = v{a}[v{i} as usize];");
            }
            Op::Call(d, callee, args) => {
                let ps: Vec<String> = args.iter().map(|r| format!("v{r}")).collect();
                let _ = writeln!(out, "{pad}v{d} = {}({});", rt_ident(callee), ps.join(", "));
            }
            Op::If(c, then_ops, else_ops) => {
                let _ = writeln!(out, "{pad}if v{c} {{");
                emit_ops(then_ops, out, indent + 4)?;
                let _ = writeln!(out, "{pad}}} else {{");
                emit_ops(else_ops, out, indent + 4)?;
                let _ = writeln!(out, "{pad}}}");
            }
            Op::For(v, lo, hi, body) => {
                let _ = writeln!(out, "{pad}v{v} = v{lo};");
                let _ = writeln!(out, "{pad}while v{v} < v{hi} {{");
                emit_ops(body, out, indent + 4)?;
                let _ = writeln!(out, "{pad}    v{v} = v{v} + 1;");
                let _ = writeln!(out, "{pad}}}");
            }
            Op::Block(body) => {
                let _ = writeln!(out, "{pad}{{");
                emit_ops(body, out, indent + 4)?;
                let _ = writeln!(out, "{pad}}}");
            }
            Op::Break(0) => {
                let _ = writeln!(out, "{pad}break;");
            }
            Op::Ret(r) => {
                let _ = writeln!(out, "{pad}return v{r};");
            }
            other => {
                return Err(format!(
                    "rattle subset refuses IR op `{}` (closures/CoW/floats/prims/ADTs/loops unsupported)",
                    std::any::type_name_of_val(other)
                ));
            }
        }
    }
    Ok(())
}

/// Emit `#![dialect(Rust)]` Rattle source for the supported Stage 1–2 subset.
/// Deterministically returns `Err` for out-of-subset IR (zero `{ 0 }` stubs).
pub fn emit(module: &Module) -> Result<String, String> {
    if module.fns.is_empty() {
        return Err("rattle subset refuses empty module".into());
    }
    let mut out = String::from(
        "#![dialect(Rust)]\n// Emitted by Ruchy (Stage 1-2 scalar/slice subset; memory safety only).\n// Note: #![dialect(Rust)] panics/aborts on overflow or OOB (Ruchy returns Fault).\n\n",
    );
    let mut has_main = false;
    for f in &module.fns {
        if f.name == "main" {
            has_main = true;
        }
        let ret_ty = rt_ty(&f.ret, false)?;
        let mut params = Vec::with_capacity(f.params.len());
        for &p in &f.params {
            let ty = f
                .regs
                .get(p as usize)
                .ok_or_else(|| format!("rattle: missing param reg {p}"))?;
            params.push(format!("v{p}: {}", rt_ty(ty, true)?));
        }
        let _ = writeln!(
            out,
            "fn {}({}) -> {ret_ty} {{",
            rt_ident(&f.name),
            params.join(", ")
        );
        for (idx, ty) in f.regs.iter().enumerate() {
            let r = idx as Reg;
            if !f.params.contains(&r) {
                let _ = writeln!(
                    out,
                    "    let mut v{r}: {} = {};",
                    rt_ty(ty, false)?,
                    rt_zero(ty)?
                );
            }
        }
        emit_ops(&f.body, &mut out, 4)?;
        out.push_str("}\n\n");
    }
    if has_main {
        out.push_str("fn main() -> u8 {\n    let _ = ruchy_main();\n    0\n}\n");
    }
    Ok(out)
}

#[cfg(not(target_family = "wasm"))]
pub fn verify_binary_digest(bin: &std::path::Path, allowlist: &[&str]) -> Result<String, String> {
    let real = std::fs::canonicalize(bin)
        .map_err(|e| format!("rattle: cannot resolve {}: {e}", bin.display()))?;
    let bytes =
        std::fs::read(&real).map_err(|e| format!("rattle: cannot read {}: {e}", real.display()))?;
    let actual = crate::bake::hex_sha256(&bytes);
    if !allowlist.iter().any(|&a| a == actual) {
        return Err(format!(
            "untrusted RUCHY_RATTLE binary {} (sha256={actual} not in pinned allowlist)",
            real.display()
        ));
    }
    Ok(actual)
}

#[cfg(not(target_family = "wasm"))]
pub fn check_in_fresh_tempdir(
    bin: &std::path::Path,
    rt_src: &str,
    allowlist: &[&str],
    proved: bool,
) -> Result<RattleStatus, String> {
    if !(cfg!(target_os = "linux") && cfg!(target_arch = "x86_64")) {
        return Err("rattle verification is x86-64 Linux only".into());
    }
    // Pre-exec SHA-256 verification BEFORE spawning; execute the canonicalized path
    // to prevent symlink races between hashing and exec (FALSIFY-RUCHY-05, Fable52 P1 #10).
    let real_bin = std::fs::canonicalize(bin)
        .map_err(|e| format!("rattle: cannot resolve {}: {e}", bin.display()))?;
    let _digest = verify_binary_digest(&real_bin, allowlist)?;

    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir =
        std::env::temp_dir().join(format!("ruchy-rattle-{}-{seq}-{nanos}", std::process::id()));
    // Atomic mkdir (never create_dir_all on existing dir) so stale .verdict files cannot persist.
    std::fs::create_dir(&dir)
        .map_err(|e| format!("rattle: fresh tempdir create {}: {e}", dir.display()))?;
    std::fs::create_dir(dir.join("src"))
        .map_err(|e| format!("rattle: fresh tempdir src {}: {e}", dir.display()))?;
    let res = (|| -> Result<RattleStatus, String> {
        std::fs::write(dir.join("src/main.rt"), rt_src.as_bytes())
            .map_err(|e| format!("rattle: write main.rt: {e}"))?;
        let mut cmd = std::process::Command::new(&real_bin);
        cmd.current_dir(&dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if proved {
            cmd.args(["build", "src/main.rt"]);
        } else {
            cmd.args(["build", "--unproved", "src/main.rt"]);
        }
        let status = cmd
            .status()
            .map_err(|e| format!("rattle: spawn failed: {e}"))?;
        if !status.success() {
            return Err(format!("rattle exited with {status}"));
        }
        let artifact = if proved {
            dir.join("main.verdict")
        } else {
            dir.join("main")
        };
        let bytes = std::fs::read(&artifact)
            .map_err(|_| format!("rattle: missing fresh artifact {}", artifact.display()))?;
        if bytes.len() < 4 || &bytes[..4] != b"\x7fELF" {
            return Err(format!(
                "rattle: artifact {} is not a valid ELF binary",
                artifact.display()
            ));
        }
        Ok(if proved {
            RattleStatus::MemorySafeProved
        } else {
            RattleStatus::BuiltUnproved
        })
    })();
    let _ = std::fs::remove_dir_all(&dir);
    res
}
