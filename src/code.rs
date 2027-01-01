//! The bytecode the interpreter runs: each IR function as a flat list of
//! instructions over the same registers, with the structured control
//! flow turned into jumps.
//!
//! A function's contracts are part of its code. The `requires` come
//! first, each followed by a check. With `ensures`, every `ret` of the
//! body moves the value to the result register and jumps to the end,
//! where each `ensures` is checked before the one `ret`.

use crate::ast::{BinOp, UnOp};
use crate::ir::{Cond, Const, Func, Module, Op, Reg};
use crate::value::Value;
use std::collections::HashMap;
use std::rc::Rc;

/// The built-in functions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Prim {
    Sum,
    Map,
    Fold,
    Zeros,
    Fill,
    Fin,
    Nat,
    IntToF64,
    F64ToF32,
    F32ToF64,
    NatToF64,
    NatToF32,
    /// `wrapping_add`: the sum of two `Nat`s modulo 2^64.
    WrappingAdd,
    /// `wrapping_sub`: their difference modulo 2^64.
    WrappingSub,
    /// `wrapping_mul`: their product modulo 2^64.
    WrappingMul,
    SumF32,
    SqrtF64,
    SqrtF32,
    IsFiniteF64,
    IsFiniteF32,
    ExpF64,
    LnF64,
    SinF64,
    CosF64,
    TanhF64,
    AbsF64,
    FloorF64,
    CeilF64,
    TruncF64,
    NearestF64,
    Atan2F64,
    PowF64,
    MinF64,
    MaxF64,
    CopysignF64,
    AtanF64,
    AsinF64,
    AcosF64,
    SinhF64,
    CoshF64,
    Log2F64,
    Log10F64,
    TanF64,
    HypotF64,
    Expm1F64,
    Ln1pF64,
    SigmoidF64,
    SoftplusF64,
    ClampF64,
    LerpF64,
    SmoothstepF64,
    AbsF32,
    CeilF32,
    FloorF32,
    TruncF32,
    NearestF32,
    MinF32,
    MaxF32,
    CopysignF32,
    ClampF32,
    LerpF32,
    FmaF32,
    SmoothstepF32,
    HypotF32,
    Exp2F64,
    CbrtF64,
    ErfF64,
    GeluF64,
    SiluF64,
    SignF64,
    ReluF64,
    ReluF32,
    Cholesky,
    CholeskySolve,
    CholeskyF32,
    CholeskySolveF32,
    LuSolve,
    LuL,
    LuU,
    LuP,
    Syrk,
    Syr2k,
    Trmm,
    Symm,
    QrR,
    QrQ,
    QrSolve,
    Trsm,
    Fft,
    Ifft,
    Rfft,
    Irfft,
    Fft2,
    Fft3,
    Ifft3,
    FftBatched,
    Dft,
    Philox,
    Threefry,
    ThreefryF64,
    Tensor,
    Reshape,
    Einsum,
    Matmul,
    BatchMatmul,
    Outer,
    Trace,
    Csr,
    SparseIdentity,
    SparseDense,
    Spmm,
    Spgemm,
    Masked,
    ObservedCounts,
    FilterColumns,
    ColumnMeans,
    SparseColumnMeans,
    KnnGraph,
    ReadFile,
    /// `secret_file`: a file read as a `secret Str`.
    SecretFile,
    /// `secret.matches`: whether a secret is a given public text.
    SecretMatches,
    /// `secret_env`: a variable of the environment, as a secret.
    SecretEnv,
    /// `env_var`: a public variable of the environment (secret names refused).
    EnvVar,
    /// `args`: the command-line arguments given to the program.
    Args,
    /// `read_stdin`: reads standard input as UTF-8 text (16 MiB cap).
    ReadStdin,
    /// `read_tty_secret`: reads a hidden line from `/dev/tty` as a `secret Str`.
    ReadTtySecret,
    /// `declassify authorization`: the token the calls of tools send.
    Declassify,
    WriteFile,
    AppendFile,
    RemoveFile,
    PathExists,
    IsFile,
    IsDir,
    ListDir,
    MkdirP,
    Cwd,
    Realpath,
    MktempDir,
    RemoveTempDir,
    Exit,
    Print,
    Eprint,
    Exec,
    ExecOk,
    Pipe,
    ExecTimeout,
    ExecWith,
    JsonGet,
    StrSplit,
    StrLines,
    StrJoin,
    StrTrim,
    StrContains,
    StrStartsWith,
    StrEndsWith,
    StrReplace,
    StrSlice,
    ParseInt,
    IntToStr,
    NatToStr,
    PathJoin,
    PathDirname,
    PathBasename,
    PathExt,
    StrMatchGlob,
    /// The call of a tool on another server.
    McpCall,
}

impl Prim {
    pub fn named(name: &str) -> Option<Prim> {
        Some(match name {
            "sum" => Prim::Sum,
            "map" => Prim::Map,
            "fold" => Prim::Fold,
            "zeros" => Prim::Zeros,
            "fill" => Prim::Fill,
            "fin" => Prim::Fin,
            "nat" => Prim::Nat,
            "int_to_f64" => Prim::IntToF64,
            "f64_to_f32" => Prim::F64ToF32,
            "f32_to_f64" => Prim::F32ToF64,
            "nat_to_f64" => Prim::NatToF64,
            "nat_to_f32" => Prim::NatToF32,
            "wrapping_add" => Prim::WrappingAdd,
            "wrapping_sub" => Prim::WrappingSub,
            "wrapping_mul" => Prim::WrappingMul,
            "sum_f32" => Prim::SumF32,
            "sqrt_f64" => Prim::SqrtF64,
            "sqrt_f32" => Prim::SqrtF32,
            "is_finite_f64" => Prim::IsFiniteF64,
            "is_finite_f32" => Prim::IsFiniteF32,
            "exp_f64" => Prim::ExpF64,
            "ln_f64" => Prim::LnF64,
            "sin_f64" => Prim::SinF64,
            "cos_f64" => Prim::CosF64,
            "tanh_f64" => Prim::TanhF64,
            "abs_f64" => Prim::AbsF64,
            "floor_f64" => Prim::FloorF64,
            "ceil_f64" => Prim::CeilF64,
            "trunc_f64" => Prim::TruncF64,
            "nearest_f64" => Prim::NearestF64,
            "atan2_f64" => Prim::Atan2F64,
            "pow_f64" => Prim::PowF64,
            "min_f64" => Prim::MinF64,
            "max_f64" => Prim::MaxF64,
            "copysign_f64" => Prim::CopysignF64,
            "atan_f64" => Prim::AtanF64,
            "asin_f64" => Prim::AsinF64,
            "acos_f64" => Prim::AcosF64,
            "sinh_f64" => Prim::SinhF64,
            "cosh_f64" => Prim::CoshF64,
            "log2_f64" => Prim::Log2F64,
            "log10_f64" => Prim::Log10F64,
            "tan_f64" => Prim::TanF64,
            "hypot_f64" => Prim::HypotF64,
            "expm1_f64" => Prim::Expm1F64,
            "ln1p_f64" => Prim::Ln1pF64,
            "sigmoid_f64" => Prim::SigmoidF64,
            "softplus_f64" => Prim::SoftplusF64,
            "clamp_f64" => Prim::ClampF64,
            "lerp_f64" => Prim::LerpF64,
            "smoothstep_f64" => Prim::SmoothstepF64,
            "abs_f32" => Prim::AbsF32,
            "ceil_f32" => Prim::CeilF32,
            "floor_f32" => Prim::FloorF32,
            "trunc_f32" => Prim::TruncF32,
            "nearest_f32" => Prim::NearestF32,
            "min_f32" => Prim::MinF32,
            "max_f32" => Prim::MaxF32,
            "copysign_f32" => Prim::CopysignF32,
            "clamp_f32" => Prim::ClampF32,
            "lerp_f32" => Prim::LerpF32,
            "fma_f32" => Prim::FmaF32,
            "smoothstep_f32" => Prim::SmoothstepF32,
            "hypot_f32" => Prim::HypotF32,
            "exp2_f64" => Prim::Exp2F64,
            "cbrt_f64" => Prim::CbrtF64,
            "erf_f64" => Prim::ErfF64,
            "gelu_f64" => Prim::GeluF64,
            "silu_f64" => Prim::SiluF64,
            "sign_f64" => Prim::SignF64,
            "relu_f64" => Prim::ReluF64,
            "relu_f32" => Prim::ReluF32,
            "cholesky" => Prim::Cholesky,
            "cholesky_solve" => Prim::CholeskySolve,
            "cholesky_f32" => Prim::CholeskyF32,
            "cholesky_solve_f32" => Prim::CholeskySolveF32,
            "lu_solve" => Prim::LuSolve,
            "lu_l" => Prim::LuL,
            "lu_u" => Prim::LuU,
            "lu_p" => Prim::LuP,
            "syrk" => Prim::Syrk,
            "syr2k" => Prim::Syr2k,
            "trmm" => Prim::Trmm,
            "symm" => Prim::Symm,
            "qr_r" => Prim::QrR,
            "qr_q" => Prim::QrQ,
            "qr_solve" => Prim::QrSolve,
            "trsm" => Prim::Trsm,
            "fft" => Prim::Fft,
            "ifft" => Prim::Ifft,
            "rfft" => Prim::Rfft,
            "irfft" => Prim::Irfft,
            "fft2" => Prim::Fft2,
            "fft3" => Prim::Fft3,
            "ifft3" => Prim::Ifft3,
            "fft_batched" => Prim::FftBatched,
            "dft" => Prim::Dft,
            "philox" => Prim::Philox,
            "threefry" => Prim::Threefry,
            "threefry_f64" => Prim::ThreefryF64,
            "tensor" => Prim::Tensor,
            "reshape" => Prim::Reshape,
            "einsum" => Prim::Einsum,
            "matmul" => Prim::Matmul,
            "batch_matmul" => Prim::BatchMatmul,
            "outer" => Prim::Outer,
            "trace" => Prim::Trace,
            "csr" => Prim::Csr,
            "sparse_identity" => Prim::SparseIdentity,
            "sparse_dense" => Prim::SparseDense,
            "spmm" => Prim::Spmm,
            "spgemm" => Prim::Spgemm,
            "masked" => Prim::Masked,
            "observed_counts" => Prim::ObservedCounts,
            "filter_columns" => Prim::FilterColumns,
            "column_means" => Prim::ColumnMeans,
            "sparse_column_means" => Prim::SparseColumnMeans,
            "knn_graph" => Prim::KnnGraph,
            "read_file" => Prim::ReadFile,
            "secret_file" => Prim::SecretFile,
            "secret.matches" => Prim::SecretMatches,
            "secret_env" => Prim::SecretEnv,
            "env_var" => Prim::EnvVar,
            "args" => Prim::Args,
            "read_stdin" => Prim::ReadStdin,
            "read_tty_secret" => Prim::ReadTtySecret,
            "declassify.authorization" => Prim::Declassify,
            "write_file" => Prim::WriteFile,
            "append_file" => Prim::AppendFile,
            "remove_file" => Prim::RemoveFile,
            "path_exists" => Prim::PathExists,
            "is_file" => Prim::IsFile,
            "is_dir" => Prim::IsDir,
            "list_dir" => Prim::ListDir,
            "mkdir_p" => Prim::MkdirP,
            "cwd" => Prim::Cwd,
            "realpath" => Prim::Realpath,
            "mktemp_dir" => Prim::MktempDir,
            "remove_temp_dir" => Prim::RemoveTempDir,
            "exit" => Prim::Exit,
            "print" => Prim::Print,
            "eprint" => Prim::Eprint,
            "exec" => Prim::Exec,
            "exec_ok" => Prim::ExecOk,
            "pipe" => Prim::Pipe,
            "exec_timeout" => Prim::ExecTimeout,
            "exec_with" => Prim::ExecWith,
            "json_get" => Prim::JsonGet,
            "str_split" => Prim::StrSplit,
            "str_lines" => Prim::StrLines,
            "str_join" => Prim::StrJoin,
            "str_trim" => Prim::StrTrim,
            "str_contains" => Prim::StrContains,
            "str_starts_with" => Prim::StrStartsWith,
            "str_ends_with" => Prim::StrEndsWith,
            "str_replace" => Prim::StrReplace,
            "str_slice" => Prim::StrSlice,
            "parse_int" => Prim::ParseInt,
            "int_to_str" => Prim::IntToStr,
            "nat_to_str" => Prim::NatToStr,
            "path_join" => Prim::PathJoin,
            "path_dirname" => Prim::PathDirname,
            "path_basename" => Prim::PathBasename,
            "path_ext" => Prim::PathExt,
            "str_match_glob" => Prim::StrMatchGlob,
            "tool" => Prim::McpCall,
            _ => return None,
        })
    }

    pub fn arity(self) -> usize {
        match self {
            Prim::Sum
            | Prim::Zeros
            | Prim::Nat
            | Prim::IntToF64
            | Prim::F64ToF32
            | Prim::F32ToF64
            | Prim::NatToF64
            | Prim::NatToF32
            | Prim::SumF32
            | Prim::SqrtF64
            | Prim::SqrtF32
            | Prim::IsFiniteF64
            | Prim::IsFiniteF32
            | Prim::ExpF64
            | Prim::LnF64
            | Prim::SinF64
            | Prim::CosF64
            | Prim::TanhF64
            | Prim::AbsF64
            | Prim::FloorF64
            | Prim::CeilF64
            | Prim::TruncF64
            | Prim::NearestF64
            | Prim::AtanF64
            | Prim::AsinF64
            | Prim::AcosF64
            | Prim::SinhF64
            | Prim::CoshF64
            | Prim::Log2F64
            | Prim::Log10F64
            | Prim::TanF64
            | Prim::Expm1F64
            | Prim::Ln1pF64
            | Prim::SigmoidF64
            | Prim::SoftplusF64
            | Prim::AbsF32
            | Prim::CeilF32
            | Prim::FloorF32
            | Prim::TruncF32
            | Prim::NearestF32
            | Prim::Exp2F64
            | Prim::CbrtF64
            | Prim::ErfF64
            | Prim::GeluF64
            | Prim::SiluF64
            | Prim::SignF64
            | Prim::ReluF64
            | Prim::ReluF32
            | Prim::Rfft
            | Prim::SparseIdentity
            | Prim::ReadFile
            | Prim::SecretFile
            | Prim::SecretEnv
            | Prim::EnvVar
            | Prim::Args
            | Prim::ReadStdin
            | Prim::ReadTtySecret
            | Prim::Declassify
            | Prim::RemoveFile
            | Prim::PathExists
            | Prim::IsFile
            | Prim::IsDir
            | Prim::ListDir
            | Prim::MkdirP
            | Prim::Cwd
            | Prim::Realpath
            | Prim::MktempDir
            | Prim::RemoveTempDir
            | Prim::Exit
            | Prim::Print
            | Prim::Eprint
            | Prim::StrLines
            | Prim::StrTrim
            | Prim::ParseInt
            | Prim::IntToStr
            | Prim::NatToStr
            | Prim::PathDirname
            | Prim::PathBasename
            | Prim::PathExt => 1,
            Prim::Map
            | Prim::Fill
            | Prim::Fin
            | Prim::WrappingAdd
            | Prim::WrappingSub
            | Prim::WrappingMul
            | Prim::Cholesky
            | Prim::CholeskyF32
            | Prim::LuL
            | Prim::LuU
            | Prim::LuP
            | Prim::Fft
            | Prim::Ifft
            | Prim::Philox
            | Prim::Threefry
            | Prim::ThreefryF64
            | Prim::Atan2F64
            | Prim::PowF64
            | Prim::MinF64
            | Prim::MaxF64
            | Prim::CopysignF64
            | Prim::HypotF64
            | Prim::MinF32
            | Prim::MaxF32
            | Prim::CopysignF32
            | Prim::HypotF32
            | Prim::Tensor
            | Prim::Trace
            | Prim::SecretMatches
            | Prim::WriteFile
            | Prim::AppendFile
            | Prim::Exec
            | Prim::ExecOk
            | Prim::JsonGet
            | Prim::StrSplit
            | Prim::StrJoin
            | Prim::StrContains
            | Prim::StrStartsWith
            | Prim::StrEndsWith
            | Prim::PathJoin
            | Prim::StrMatchGlob => 2,
            Prim::Fold
            | Prim::ClampF64
            | Prim::LerpF64
            | Prim::SmoothstepF64
            | Prim::ClampF32
            | Prim::LerpF32
            | Prim::FmaF32
            | Prim::SmoothstepF32
            | Prim::CholeskySolve
            | Prim::CholeskySolveF32
            | Prim::LuSolve
            | Prim::QrR
            | Prim::QrQ
            | Prim::Irfft
            | Prim::Dft
            | Prim::Reshape
            | Prim::ExecTimeout
            | Prim::StrReplace
            | Prim::StrSlice => 3,
            Prim::QrSolve
            | Prim::Fft2
            | Prim::Matmul
            | Prim::BatchMatmul
            | Prim::Outer
            | Prim::McpCall
            | Prim::Pipe
            | Prim::KnnGraph => 4,
            Prim::Trmm
            | Prim::Fft3
            | Prim::Ifft3
            | Prim::FftBatched
            | Prim::Einsum
            | Prim::Csr
            | Prim::SparseDense
            | Prim::SparseColumnMeans
            | Prim::ExecWith => 5,
            Prim::Syrk | Prim::Trsm => 6,
            Prim::Syr2k
            | Prim::Symm
            | Prim::Spmm
            | Prim::Masked
            | Prim::ObservedCounts
            | Prim::ColumnMeans => 7,
            Prim::FilterColumns => 8,
            Prim::Spgemm => 10,
        }
    }
}

/// Registers in the argument list of the function: where they start and
/// how many.
pub(crate) type Args = (u32, u32);

#[derive(Clone, Copy)]
pub(crate) enum Ins {
    /// A constant of the function, by index.
    Const(Reg, u32),
    Move(Reg, Reg),
    Bin(Reg, BinOp, Reg, Reg),
    Un(Reg, UnOp, Reg),
    Call(Reg, u32, Args),
    Prim(Reg, Prim, Args),
    CallReg(Reg, Reg, Args),
    /// A function of the program as a value, with what it captured.
    Closure(Reg, u32, Args),
    PrimRef(Reg, Prim),
    /// A tuple, a record or a vector.
    Agg(Reg, Args),
    Variant(Reg, u32, Args),
    Get(Reg, Reg, u32),
    IsVariant(Reg, Reg, u32),
    Payload(Reg, Reg, u32, u32),
    Len(Reg, Reg),
    Index(Reg, Reg, Reg),
    SetIndex(Reg, Reg, Reg, Reg),
    SetField(Reg, Reg, u32, Reg),
    Jump(u32),
    /// Jumps when the register holds this `Bool`.
    JumpIf(Reg, bool, u32),
    /// Jumps unless the first register is below the second.
    ForTest(Reg, Reg, u32),
    /// Adds one to the register and jumps.
    ForNext(Reg, u32),
    /// Faults unless the register holds `true`: an `ensures` when the
    /// flag is set, a `requires` otherwise.
    Check(Reg, bool),
    Ret(Reg),
}

pub(crate) struct Code {
    pub name: String,
    pub params: Vec<Reg>,
    pub nregs: u32,
    pub ins: Vec<Ins>,
    pub args: Vec<Reg>,
    pub consts: Vec<Value>,
}

pub(crate) struct Program {
    pub fns: Vec<Code>,
    /// The declared types, and the types of each function marked
    /// `tool`: what a call of a tool on another server is written and
    /// read with.
    pub types: std::collections::BTreeMap<String, crate::types::TypeDef>,
    pub tools: HashMap<String, crate::mcp::Remote>,
}

/// The bytecode of a module that `verify` accepts.
pub(crate) fn compile(module: &Module) -> Result<Program, String> {
    let mut index = HashMap::new();
    for (i, f) in module.fns.iter().enumerate() {
        index.insert(f.name.as_str(), i as u32);
    }
    let mut fns = Vec::new();
    for f in &module.fns {
        let mut c = Compiler {
            index: &index,
            out: Code {
                name: f.name.clone(),
                params: f.params.clone(),
                nregs: f.regs.len() as u32,
                ins: Vec::new(),
                args: Vec::new(),
                consts: Vec::new(),
            },
            exits: Vec::new(),
            rets: Vec::new(),
            result: f.result.filter(|_| !f.ensures.is_empty()),
        };
        c.function(f).map_err(|msg| format!("{}: {msg}", f.name))?;
        drop_unread_units(&mut c.out);
        write_in_place(&mut c.out);
        fns.push(c.out);
    }
    let tools = module.fns.iter().filter(|f| f.tool).map(|f| {
        let params = f.params.iter().map(|r| f.regs[*r as usize].clone());
        let remote = crate::mcp::Remote {
            params: params.collect(),
            ret: f.ret.clone(),
        };
        (f.name.clone(), remote)
    });
    Ok(Program {
        fns,
        types: module.types.clone(),
        tools: tools.collect(),
    })
}

/// Turns each empty tuple that no instruction reads into a jump to the
/// next instruction. An assignment or a loop used as a statement makes
/// one, and it would be a new value each time round a loop.
fn drop_unread_units(code: &mut Code) {
    let read = reads(code);
    for (pc, ins) in code.ins.iter_mut().enumerate() {
        match *ins {
            Ins::Agg(d, (_, 0)) if read.get(d as usize) == Some(&0) => {
                *ins = Ins::Jump(pc as u32 + 1);
            }
            _ => {}
        }
    }
}

/// Has an instruction write its value where the copy after it puts
/// it, and takes the copy away: `p := f p` is then one instruction, and
/// the old value of `p` is not kept by a second register. Only for a
/// register nothing else reads, and a copy no jump goes to. An
/// instruction reads all its operands before it writes, and writes
/// nothing on a fault, so it may write over one of them.
fn write_in_place(code: &mut Code) {
    let read = reads(code);
    let mut landed = vec![false; code.ins.len() + 1];
    for ins in &mut code.ins {
        if let Some(to) = target(ins).and_then(|t| landed.get_mut(*t as usize)) {
            *to = true;
        }
    }
    let last = code.ins.len();
    for (pc, landed) in landed.iter().enumerate().take(last).skip(1) {
        let Ins::Move(to, from) = code.ins[pc] else {
            continue;
        };
        if *landed || read.get(from as usize) != Some(&1) || code.params.contains(&from) {
            continue;
        }
        if let Some(d) = written(&mut code.ins[pc - 1]).filter(|d| **d == from) {
            *d = to;
            code.ins[pc] = Ins::Jump(pc as u32 + 1);
        }
    }
    without_empty_jumps(code);
}

/// Takes away each jump to the instruction after it.
fn without_empty_jumps(code: &mut Code) {
    let mut place = Vec::with_capacity(code.ins.len() + 1);
    let mut kept = 0;
    for (pc, ins) in code.ins.iter().enumerate() {
        place.push(kept);
        kept += u32::from(!matches!(*ins, Ins::Jump(to) if to as usize == pc + 1));
    }
    place.push(kept);
    let mut pc = 0;
    code.ins.retain(|ins| {
        pc += 1;
        !matches!(*ins, Ins::Jump(to) if to as usize == pc)
    });
    for ins in &mut code.ins {
        if let Some(to) = target(ins) {
            *to = place[*to as usize];
        }
    }
}

/// How many times the function names each register to read it.
fn reads(code: &Code) -> Vec<u32> {
    let mut read = vec![0; code.nregs as usize];
    let mut mark = |r: Reg| {
        if let Some(times) = read.get_mut(r as usize) {
            *times += 1;
        }
    };
    code.args.iter().for_each(|r| mark(*r));
    for ins in &code.ins {
        match *ins {
            Ins::Move(_, a)
            | Ins::Un(_, _, a)
            | Ins::CallReg(_, a, _)
            | Ins::Get(_, a, _)
            | Ins::IsVariant(_, a, _)
            | Ins::Payload(_, a, _, _)
            | Ins::Len(_, a)
            | Ins::JumpIf(a, _, _)
            | Ins::ForNext(a, _)
            | Ins::Check(a, _)
            | Ins::Ret(a) => mark(a),
            Ins::Bin(_, _, a, b)
            | Ins::Index(_, a, b)
            | Ins::SetField(_, a, _, b)
            | Ins::ForTest(a, b, _) => {
                mark(a);
                mark(b);
            }
            Ins::SetIndex(_, a, b, c) => {
                mark(a);
                mark(b);
                mark(c);
            }
            _ => {}
        }
    }
    read
}

/// The register an instruction writes when it is done, if it is not a
/// loop counter.
fn written(ins: &mut Ins) -> Option<&mut Reg> {
    match ins {
        Ins::Const(d, _)
        | Ins::Move(d, _)
        | Ins::Bin(d, ..)
        | Ins::Un(d, ..)
        | Ins::Call(d, ..)
        | Ins::Prim(d, ..)
        | Ins::CallReg(d, ..)
        | Ins::Closure(d, ..)
        | Ins::PrimRef(d, _)
        | Ins::Agg(d, _)
        | Ins::Variant(d, ..)
        | Ins::Get(d, ..)
        | Ins::IsVariant(d, ..)
        | Ins::Payload(d, ..)
        | Ins::Len(d, _)
        | Ins::Index(d, ..)
        | Ins::SetIndex(d, ..)
        | Ins::SetField(d, ..) => Some(d),
        Ins::Jump(_)
        | Ins::JumpIf(..)
        | Ins::ForTest(..)
        | Ins::ForNext(..)
        | Ins::Check(..)
        | Ins::Ret(_) => None,
    }
}

struct Compiler<'m> {
    index: &'m HashMap<&'m str, u32>,
    out: Code,
    /// For each enclosing `block`, `loop` and `for`: the jumps that leave
    /// it, whose target is not known yet.
    exits: Vec<Vec<usize>>,
    /// The jumps to the `ensures`.
    rets: Vec<usize>,
    /// Where a `ret` puts the value when there are `ensures`.
    result: Option<Reg>,
}

/// The target of an instruction that jumps.
fn target(ins: &mut Ins) -> Option<&mut u32> {
    match ins {
        Ins::Jump(t) | Ins::JumpIf(_, _, t) | Ins::ForTest(_, _, t) | Ins::ForNext(_, t) => Some(t),
        _ => None,
    }
}

impl Compiler<'_> {
    fn function(&mut self, f: &Func) -> Result<(), String> {
        if f.result.is_none() && !f.ensures.is_empty() {
            return Err("`ensures` without a result register".to_string());
        }
        self.conds(&f.requires, false)?;
        self.ops(&f.body)?;
        if let Some(result) = self.result {
            for at in std::mem::take(&mut self.rets) {
                self.land(at);
            }
            self.conds(&f.ensures, true)?;
            self.emit(Ins::Ret(result));
        }
        Ok(())
    }

    fn conds(&mut self, conds: &[Cond], ensures: bool) -> Result<(), String> {
        for cond in conds {
            self.ops(&cond.ops)?;
            self.emit(Ins::Check(cond.holds, ensures));
        }
        Ok(())
    }

    fn emit(&mut self, ins: Ins) -> usize {
        self.out.ins.push(ins);
        self.out.ins.len() - 1
    }

    /// Makes the jump at `at` land on the next instruction.
    fn land(&mut self, at: usize) {
        let here = self.out.ins.len() as u32;
        if let Some(t) = target(&mut self.out.ins[at]) {
            *t = here;
        }
    }

    fn args(&mut self, regs: &[Reg]) -> Args {
        let start = self.out.args.len() as u32;
        self.out.args.extend_from_slice(regs);
        (start, regs.len() as u32)
    }

    fn ops(&mut self, ops: &[Op]) -> Result<(), String> {
        for op in ops {
            match self.plain(op)? {
                Some(ins) => {
                    self.emit(ins);
                }
                None => self.control(op)?,
            }
        }
        Ok(())
    }

    fn constant(&mut self, c: &Const) -> u32 {
        self.out.consts.push(match c {
            Const::Int(n) => Value::Int(*n),
            Const::Nat(n) => Value::Nat(*n),
            Const::F64(x) => Value::F64(*x),
            Const::F32(x) => Value::F32(*x),
            Const::Bool(b) => Value::Bool(*b),
            Const::Str(s) => Value::Str(Rc::from(s.as_str())),
        });
        self.out.consts.len() as u32 - 1
    }

    fn func(&self, name: &str) -> Result<u32, String> {
        let found = self.index.get(name).copied();
        found.ok_or_else(|| format!("no function `{name}`"))
    }

    /// The instruction for an operation that is one instruction; `None`
    /// for control flow.
    fn plain(&mut self, op: &Op) -> Result<Option<Ins>, String> {
        let prim = |name: &str| Prim::named(name).ok_or_else(|| format!("no built-in `{name}`"));
        Ok(Some(match op {
            Op::Const(d, c) => Ins::Const(*d, self.constant(c)),
            Op::Move(d, a) => Ins::Move(*d, *a),
            Op::Bin(d, bin, a, b) => Ins::Bin(*d, *bin, *a, *b),
            Op::Un(d, un, a) => Ins::Un(*d, *un, *a),
            Op::Call(d, name, args) => Ins::Call(*d, self.func(name)?, self.args(args)),
            Op::Prim(d, name, args) => Ins::Prim(*d, prim(name)?, self.args(args)),
            Op::CallReg(d, f, args) => Ins::CallReg(*d, *f, self.args(args)),
            Op::FnRef(d, name) => Ins::Closure(*d, self.func(name)?, (0, 0)),
            Op::PrimRef(d, name) => Ins::PrimRef(*d, prim(name)?),
            Op::Closure(d, name, caps) => Ins::Closure(*d, self.func(name)?, self.args(caps)),
            Op::Tuple(d, parts) | Op::Record(d, parts) | Op::List(d, parts) => {
                Ins::Agg(*d, self.args(parts))
            }
            Op::Variant(d, index, fields) => Ins::Variant(*d, *index, self.args(fields)),
            Op::Get(d, a, i) => Ins::Get(*d, *a, *i),
            Op::IsVariant(d, a, v) => Ins::IsVariant(*d, *a, *v),
            Op::Payload(d, a, v, i) => Ins::Payload(*d, *a, *v, *i),
            Op::Len(d, a) => Ins::Len(*d, *a),
            Op::Index(d, a, i) => Ins::Index(*d, *a, *i),
            Op::SetIndex(d, a, i, v) => Ins::SetIndex(*d, *a, *i, *v),
            Op::SetField(d, a, i, v) => Ins::SetField(*d, *a, *i, *v),
            _ => return Ok(None),
        }))
    }

    /// Runs `inner` as the content of something a `break` can leave, and
    /// makes those breaks land after it.
    fn left_by_break(
        &mut self,
        inner: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.exits.push(Vec::new());
        inner(self)?;
        for at in self.exits.pop().unwrap_or_default() {
            self.land(at);
        }
        Ok(())
    }

    fn control(&mut self, op: &Op) -> Result<(), String> {
        match op {
            Op::If(c, then, other) => {
                let skip_then = self.emit(Ins::JumpIf(*c, false, 0));
                self.ops(then)?;
                if other.is_empty() {
                    self.land(skip_then);
                } else {
                    let skip_other = self.emit(Ins::Jump(0));
                    self.land(skip_then);
                    self.ops(other)?;
                    self.land(skip_other);
                }
            }
            Op::Block(ops) => self.left_by_break(|c| c.ops(ops))?,
            Op::Loop(ops) => self.left_by_break(|c| {
                let head = c.out.ins.len() as u32;
                c.ops(ops)?;
                c.emit(Ins::Jump(head));
                Ok(())
            })?,
            Op::For(var, lo, hi, ops) => self.left_by_break(|c| {
                c.emit(Ins::Move(*var, *lo));
                let test = c.emit(Ins::ForTest(*var, *hi, 0));
                c.exits.last_mut().expect("pushed above").push(test);
                c.ops(ops)?;
                c.emit(Ins::ForNext(*var, test as u32));
                Ok(())
            })?,
            Op::Break(n) => {
                let jump = self.emit(Ins::Jump(0));
                let depth = (*n as usize).checked_add(1);
                let outer = depth.and_then(|d| self.exits.len().checked_sub(d));
                let Some(exits) = outer.and_then(|i| self.exits.get_mut(i)) else {
                    return Err(format!("`break {n}` has nothing to leave"));
                };
                exits.push(jump);
            }
            // `plain` takes every operation but these and `ret`.
            other => {
                let Op::Ret(r) = other else { return Ok(()) };
                self.ret(*r);
            }
        }
        Ok(())
    }

    fn ret(&mut self, r: Reg) {
        match self.result {
            Some(result) => {
                self.emit(Ins::Move(result, r));
                let jump = self.emit(Ins::Jump(0));
                self.rets.push(jump);
            }
            None => {
                self.emit(Ins::Ret(r));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_of_the_prelude_has_code_and_the_arity_of_its_type() {
        for (name, text, _) in crate::prelude::PRIMS {
            let prim = Prim::named(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(prim.arity(), text.matches(" -> ").count() - nested(text));
        }
        assert_eq!(Prim::named("nope"), None);
    }

    /// The arrows inside parentheses: those of an argument's own type.
    fn nested(text: &str) -> usize {
        let mut depth = 0;
        let mut count = 0;
        let bytes = text.as_bytes();
        for (i, b) in bytes.iter().enumerate() {
            match b {
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'-' if depth > 0 && bytes.get(i + 1) == Some(&b'>') => count += 1,
                _ => {}
            }
        }
        count
    }

    /// What compiling a `main` with this body, unverified, refuses.
    fn refused(body: Vec<Op>) -> String {
        let main = Func {
            name: "main".to_string(),
            total: false,
            tool: false,
            export: false,
            effects: crate::effect::Effects::PURE,
            params: Vec::new(),
            regs: vec![crate::types::Ty::Int],
            ret: crate::types::Ty::Int,
            body,
            requires: Vec::new(),
            result: None,
            ensures: Vec::new(),
        };
        let module = Module {
            types: std::collections::BTreeMap::new(),
            fns: vec![main],
        };
        compile(&module).err().unwrap_or_default()
    }

    #[test]
    fn a_module_that_was_not_verified_is_refused_not_miscompiled() {
        assert_eq!(
            refused(vec![Op::Call(0, "gone".to_string(), Vec::new())]),
            "main: no function `gone`"
        );
        assert_eq!(
            refused(vec![Op::Break(0)]),
            "main: `break 0` has nothing to leave"
        );
        assert_eq!(
            refused(vec![Op::Prim(0, "gone".to_string(), Vec::new())]),
            "main: no built-in `gone`"
        );
    }

    #[test]
    fn only_jumps_have_a_target() {
        assert!(target(&mut Ins::Ret(0)).is_none());
        assert!(target(&mut Ins::ForNext(0, 1)).is_some());
    }
}
