//! M3 (#454): Negative & positive tests for `Module::verify_types()`
//! covering operand/result types across Op variants, mismatched Call
//! signatures, and forged `Fin n` size scopes.

use ruchy::ast::{BinOp, UnOp};
use ruchy::effect::Effects;
use ruchy::ir::{Const, Func, Module, Op};
use ruchy::types::{Size, Ty, TypeDef, TypeDefBody};
use std::collections::BTreeMap;

fn one_fn(regs: Vec<Ty>, ret: Ty, body: Vec<Op>) -> Module {
    Module {
        types: BTreeMap::new(),
        fns: vec![Func {
            name: "main".into(),
            total: false,
            tool: false,
            export: false,
            effects: Effects::PURE,
            params: vec![],
            regs,
            ret,
            body,
            requires: vec![],
            result: None,
            ensures: vec![],
        }],
    }
}

fn assert_rejected(label: &str, m: Module) {
    assert!(
        m.verify_types().is_err(),
        "expected verify_types() to reject `{label}`"
    );
}

#[test]
fn rejects_mistyped_hand_crafted_ir_across_op_variants() {
    // 1-6: Const mismatches
    assert_rejected(
        "const int into bool",
        one_fn(
            vec![Ty::Bool],
            Ty::Bool,
            vec![Op::Const(0, Const::Int(1)), Op::Ret(0)],
        ),
    );
    assert_rejected(
        "const nat into int",
        one_fn(
            vec![Ty::Int],
            Ty::Int,
            vec![Op::Const(0, Const::Nat(1)), Op::Ret(0)],
        ),
    );
    assert_rejected(
        "const f64 into f32",
        one_fn(
            vec![Ty::F32],
            Ty::F32,
            vec![Op::Const(0, Const::F64(1.0)), Op::Ret(0)],
        ),
    );
    assert_rejected(
        "const f32 into f64",
        one_fn(
            vec![Ty::F64],
            Ty::F64,
            vec![Op::Const(0, Const::F32(1.0)), Op::Ret(0)],
        ),
    );
    assert_rejected(
        "const bool into str",
        one_fn(
            vec![Ty::Str],
            Ty::Str,
            vec![Op::Const(0, Const::Bool(true)), Op::Ret(0)],
        ),
    );
    assert_rejected(
        "const str into int",
        one_fn(
            vec![Ty::Int],
            Ty::Int,
            vec![Op::Const(0, Const::Str("x".into())), Op::Ret(0)],
        ),
    );

    // 7: Move mismatch
    assert_rejected(
        "move int into bool",
        one_fn(
            vec![Ty::Int, Ty::Bool],
            Ty::Bool,
            vec![Op::Const(0, Const::Int(1)), Op::Move(1, 0), Op::Ret(1)],
        ),
    );

    // 8-12: BinOp mismatches
    assert_rejected(
        "bin add mismatched operands",
        one_fn(
            vec![Ty::Int, Ty::F64, Ty::Int],
            Ty::Int,
            vec![
                Op::Const(0, Const::Int(1)),
                Op::Const(1, Const::F64(1.0)),
                Op::Bin(2, BinOp::Add, 0, 1),
                Op::Ret(2),
            ],
        ),
    );
    assert_rejected(
        "bin add non-numeric",
        one_fn(
            vec![Ty::Bool, Ty::Bool, Ty::Bool],
            Ty::Bool,
            vec![
                Op::Const(0, Const::Bool(true)),
                Op::Const(1, Const::Bool(false)),
                Op::Bin(2, BinOp::Add, 0, 1),
                Op::Ret(2),
            ],
        ),
    );
    assert_rejected(
        "bin add wrong dst",
        one_fn(
            vec![Ty::Int, Ty::Int, Ty::Bool],
            Ty::Bool,
            vec![
                Op::Const(0, Const::Int(1)),
                Op::Const(1, Const::Int(2)),
                Op::Bin(2, BinOp::Add, 0, 1),
                Op::Ret(2),
            ],
        ),
    );
    assert_rejected(
        "bin lt wrong dst",
        one_fn(
            vec![Ty::Int, Ty::Int, Ty::Int],
            Ty::Int,
            vec![
                Op::Const(0, Const::Int(1)),
                Op::Const(1, Const::Int(2)),
                Op::Bin(2, BinOp::Lt, 0, 1),
                Op::Ret(2),
            ],
        ),
    );
    assert_rejected(
        "bin eq wrong dst",
        one_fn(
            vec![Ty::Int, Ty::Int, Ty::Int],
            Ty::Int,
            vec![
                Op::Const(0, Const::Int(1)),
                Op::Const(1, Const::Int(2)),
                Op::Bin(2, BinOp::Eq, 0, 1),
                Op::Ret(2),
            ],
        ),
    );
    assert_rejected(
        "bin unlowered And",
        one_fn(
            vec![Ty::Bool, Ty::Bool, Ty::Bool],
            Ty::Bool,
            vec![
                Op::Const(0, Const::Bool(true)),
                Op::Const(1, Const::Bool(false)),
                Op::Bin(2, BinOp::And, 0, 1),
                Op::Ret(2),
            ],
        ),
    );

    // 14-16: UnOp mismatches
    assert_rejected(
        "un neg on nat",
        one_fn(
            vec![Ty::Nat, Ty::Nat],
            Ty::Nat,
            vec![
                Op::Const(0, Const::Nat(1)),
                Op::Un(1, UnOp::Neg, 0),
                Op::Ret(1),
            ],
        ),
    );
    assert_rejected(
        "un neg on bool",
        one_fn(
            vec![Ty::Bool, Ty::Bool],
            Ty::Bool,
            vec![
                Op::Const(0, Const::Bool(true)),
                Op::Un(1, UnOp::Neg, 0),
                Op::Ret(1),
            ],
        ),
    );
    assert_rejected(
        "un not on int",
        one_fn(
            vec![Ty::Int, Ty::Bool],
            Ty::Bool,
            vec![
                Op::Const(0, Const::Int(1)),
                Op::Un(1, UnOp::Not, 0),
                Op::Ret(1),
            ],
        ),
    );

    // 17-20: Len / Index / SetIndex / List
    assert_rejected(
        "len on int",
        one_fn(
            vec![Ty::Int, Ty::Nat],
            Ty::Nat,
            vec![Op::Const(0, Const::Int(1)), Op::Len(1, 0), Op::Ret(1)],
        ),
    );
    assert_rejected(
        "len into int",
        one_fn(
            vec![Ty::Str, Ty::Int],
            Ty::Int,
            vec![
                Op::Const(0, Const::Str("a".into())),
                Op::Len(1, 0),
                Op::Ret(1),
            ],
        ),
    );
    assert_rejected(
        "index on int",
        one_fn(
            vec![Ty::Int, Ty::Int, Ty::Int],
            Ty::Int,
            vec![
                Op::Const(0, Const::Int(1)),
                Op::Const(1, Const::Int(0)),
                Op::Index(2, 0, 1),
                Op::Ret(2),
            ],
        ),
    );
    assert_rejected(
        "index with bool",
        one_fn(
            vec![Ty::Vec(Box::new(Ty::Int), Size::Unknown), Ty::Bool, Ty::Int],
            Ty::Int,
            vec![
                Op::List(0, vec![]),
                Op::Const(1, Const::Bool(true)),
                Op::Index(2, 0, 1),
                Op::Ret(2),
            ],
        ),
    );
    assert_rejected(
        "index dst mismatch",
        one_fn(
            vec![Ty::Vec(Box::new(Ty::Int), Size::Unknown), Ty::Int, Ty::Bool],
            Ty::Bool,
            vec![
                Op::List(0, vec![]),
                Op::Const(1, Const::Int(0)),
                Op::Index(2, 0, 1),
                Op::Ret(2),
            ],
        ),
    );
    assert_rejected(
        "set_index val mismatch",
        one_fn(
            vec![
                Ty::Vec(Box::new(Ty::Int), Size::Unknown),
                Ty::Int,
                Ty::Bool,
                Ty::Vec(Box::new(Ty::Int), Size::Unknown),
            ],
            Ty::Vec(Box::new(Ty::Int), Size::Unknown),
            vec![
                Op::List(0, vec![]),
                Op::Const(1, Const::Int(0)),
                Op::Const(2, Const::Bool(true)),
                Op::SetIndex(3, 0, 1, 2),
                Op::Ret(3),
            ],
        ),
    );
    assert_rejected(
        "list elem mismatch",
        one_fn(
            vec![Ty::Bool, Ty::Vec(Box::new(Ty::Int), Size::Unknown)],
            Ty::Vec(Box::new(Ty::Int), Size::Unknown),
            vec![
                Op::Const(0, Const::Bool(true)),
                Op::List(1, vec![0]),
                Op::Ret(1),
            ],
        ),
    );

    // 24-27: Tuple / Get / For / Ret
    assert_rejected(
        "tuple elem mismatch",
        one_fn(
            vec![Ty::Int, Ty::Tuple(vec![Ty::Bool])],
            Ty::Tuple(vec![Ty::Bool]),
            vec![
                Op::Const(0, Const::Int(1)),
                Op::Tuple(1, vec![0]),
                Op::Ret(1),
            ],
        ),
    );
    assert_rejected(
        "get oob",
        one_fn(
            vec![Ty::Int, Ty::Tuple(vec![Ty::Int]), Ty::Int],
            Ty::Int,
            vec![
                Op::Const(0, Const::Int(1)),
                Op::Tuple(1, vec![0]),
                Op::Get(2, 1, 1),
                Op::Ret(2),
            ],
        ),
    );
    assert_rejected(
        "for non-int bounds",
        one_fn(
            vec![Ty::F64, Ty::F64, Ty::F64, Ty::Int],
            Ty::Int,
            vec![
                Op::Const(1, Const::F64(0.0)),
                Op::Const(2, Const::F64(1.0)),
                Op::For(0, 1, 2, vec![]),
                Op::Const(3, Const::Int(0)),
                Op::Ret(3),
            ],
        ),
    );
    assert_rejected(
        "ret mismatch",
        one_fn(
            vec![Ty::Int],
            Ty::Bool,
            vec![Op::Const(0, Const::Int(1)), Op::Ret(0)],
        ),
    );

    // 28: CallReg on non-Fn
    assert_rejected(
        "call_reg non-fn",
        one_fn(
            vec![Ty::Int, Ty::Int],
            Ty::Int,
            vec![
                Op::Const(0, Const::Int(1)),
                Op::CallReg(1, 0, vec![]),
                Op::Ret(1),
            ],
        ),
    );

    // 29: Call signature mismatch
    let m_call = Module {
        types: BTreeMap::new(),
        fns: vec![
            Func {
                name: "callee".into(),
                total: false,
                tool: false,
                export: false,
                effects: Effects::PURE,
                params: vec![0],
                regs: vec![Ty::Int],
                ret: Ty::Int,
                body: vec![Op::Ret(0)],
                requires: vec![],
                result: None,
                ensures: vec![],
            },
            Func {
                name: "main".into(),
                total: false,
                tool: false,
                export: false,
                effects: Effects::PURE,
                params: vec![],
                regs: vec![Ty::Bool, Ty::Int],
                ret: Ty::Int,
                body: vec![
                    Op::Const(0, Const::Bool(true)),
                    Op::Call(1, "callee".into(), vec![0]),
                    Op::Ret(1),
                ],
                requires: vec![],
                result: None,
                ensures: vec![],
            },
        ],
    };
    assert_rejected("call arg mismatch", m_call);

    // 30: Forged Fin size parameter without backing Vec
    assert_rejected(
        "forged Fin n without backing Vec",
        one_fn(
            vec![Ty::Fin(Size::Param("forged_n".into())), Ty::Int],
            Ty::Int,
            vec![Op::Const(1, Const::Int(0)), Op::Ret(1)],
        ),
    );

    // 31: Variant tag out of bounds
    let mut types = BTreeMap::new();
    types.insert(
        "E".into(),
        TypeDef {
            params: vec![],
            body: TypeDefBody::Variants(vec![("A".into(), vec![])]),
        },
    );
    let mut m_var = one_fn(
        vec![Ty::Named("E".into(), vec![]), Ty::Bool],
        Ty::Bool,
        vec![
            Op::Variant(0, 0, vec![]),
            Op::IsVariant(1, 0, 5),
            Op::Ret(1),
        ],
    );
    m_var.types = types;
    assert_rejected("is_variant tag oob", m_var);
}

#[test]
fn all_corpus_programs_pass_verify_types() {
    for entry in std::fs::read_dir("corpus").expect("corpus") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("ruchy") {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("read");
        let prog = ruchy::parse::parse(&src).expect("parse");
        let checked = ruchy::check::check(&prog).expect("check");
        let module = ruchy::lower::lower(&checked);
        module
            .verify_types()
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
}

/// A size is a part of a type: the prover takes it as given.
#[test]
fn rejects_a_value_under_a_size_it_does_not_have() {
    let vector = |n| Ty::Vec(Box::new(Ty::Int), Size::Const(n));
    let nat = Op::Const(0, Const::Nat(999));
    let fin = |n| Ty::Fin(Size::Const(n));
    let moved = |regs: Vec<Ty>, first: Vec<Op>| {
        let ret = regs[1].clone();
        one_fn(
            regs,
            ret,
            [first, vec![Op::Move(1, 0), Op::Ret(1)]].concat(),
        )
    };
    assert_rejected("a Nat as a Fin", moved(vec![Ty::Nat, fin(3)], vec![nat]));
    assert_rejected("a Fin 9 as a Fin 3", moved(vec![fin(9), fin(3)], vec![]));
    assert_rejected(
        "a Vec of 0 as one of 100",
        moved(vec![vector(0), vector(100)], vec![Op::List(0, vec![])]),
    );
    let in_pair = |size| Ty::Tuple(vec![Ty::Int, fin(size)]);
    assert_rejected("in a tuple", moved(vec![in_pair(9), in_pair(3)], vec![]));
    let list = |n| {
        one_fn(
            vec![vector(n)],
            vector(n),
            vec![Op::List(0, vec![]), Op::Ret(0)],
        )
    };
    assert_rejected("a list of 0 as a Vec of 100", list(100));
    assert_eq!(list(0).verify_types(), Ok(()));
    let same = moved(vec![vector(0), vector(0)], vec![Op::List(0, vec![])]);
    assert_eq!(same.verify_types(), Ok(()));
}

fn assert_rejected_with(label: &str, m: Module, expected_substr: &str) {
    let err = m
        .verify_types()
        .expect_err(&format!("expected verify_types to reject `{label}`"));
    assert!(
        err.contains(expected_substr),
        "for `{label}`, expected error containing `{expected_substr}`, got: {err}"
    );
}

#[test]
fn caller_grounded_fin_without_backing_vec_passes_transpile() {
    let programs = [
        // Exact reproducer from #738
        (
            r#"
def pick (a : Fin n) (b : Fin n) : Nat :=
  if (nat a) < (nat b) then nat a else nat b
def main : Nat :=
  let v := [1, 2, 3]
  pick (fin v 1) (fin v 2)
"#,
            "1",
        ),
        // Returning Fin n and indexing in caller
        (
            r#"
def smaller (a : Fin n) (b : Fin n) : Fin n :=
  if (nat a) < (nat b) then a else b
def main : Int :=
  let v := [10, 20, 30]
  v[smaller (fin v 2) (fin v 1)]
"#,
            "20",
        ),
        // Transitive + recursive caller chain
        (
            r#"
def step (k : Nat) (a : Fin n) (b : Fin n) : Nat :=
  if k == 0 then nat a else step (k - 1) b a
def wrap (x : Fin m) (y : Fin m) : Nat :=
  step 3 x y
def main : Nat :=
  let v := [1, 2, 3]
  wrap (fin v 1) (fin v 2)
"#,
            "2",
        ),
        // Polymorphic Vec caller passing Fin k to Fin n
        (
            r#"
def pick (a : Fin n) (b : Fin n) : Nat :=
  if (nat a) < (nat b) then nat a else nat b
def use_vec (v : Vec Int k) : Nat :=
  pick (fin v 0) (fin v 1)
def main : Nat :=
  use_vec [10, 20, 30]
"#,
            "0",
        ),
        // Existentially opened Vec caller passing Fin k to Fin n
        (
            r#"
def pick (a : Fin n) (b : Fin n) : Nat :=
  if (nat a) < (nat b) then nat a else nat b
def main : Nat :=
  let ⟨k, d⟩ := zeros 3
  pick (fin d 1) (fin d 2)
"#,
            "1",
        ),
    ];

    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let dir = std::env::temp_dir().join(format!("ruchy-fin-738-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");

    for (idx, (src, want)) in programs.iter().enumerate() {
        let prog = ruchy::parse::parse(src).unwrap_or_else(|e| panic!("parse #{idx}: {e}"));
        let checked = ruchy::check::check(&prog).unwrap_or_else(|e| panic!("check #{idx}: {e}"));
        let module = ruchy::lower::lower(&checked);
        module
            .verify_types()
            .unwrap_or_else(|e| panic!("verify_types #{idx}: {e}"));
        let mut interp_out = Vec::new();
        let interp_val =
            ruchy::vm::run_with(&module, &mut interp_out, ruchy::vm::Engine::Interpreter)
                .unwrap_or_else(|e| panic!("interp #{idx}: {e:?}"));
        assert_eq!(interp_val, *want, "interp #{idx}");

        let emitted = ruchy::rust::emit(&module, "fin_test.ruchy")
            .unwrap_or_else(|e| panic!("rust::emit #{idx}: {e}"));
        let rs_path = dir.join(format!("prog_{idx}.rs"));
        let bin_path = dir.join(format!("prog_{idx}"));
        std::fs::write(&rs_path, emitted).expect("write rs");
        let build = std::process::Command::new(&rustc)
            .args(["--edition", "2021", "-o"])
            .arg(&bin_path)
            .arg(&rs_path)
            .output()
            .expect("invoke rustc");
        assert!(
            build.status.success(),
            "rustc #{idx} failed: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = std::process::Command::new(&bin_path)
            .output()
            .expect("run compiled binary");
        assert!(
            run.status.success(),
            "binary #{idx} failed: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            interp_val,
            "transpiled binary #{idx} disagrees with interpreter"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rejects_ungrounded_and_mismatched_caller_fin_params() {
    let pick_fn = |name: &str, size_param: &str, export: bool, tool: bool| Func {
        name: name.into(),
        total: false,
        tool,
        export,
        effects: Effects::PURE,
        params: vec![0, 1],
        regs: vec![
            Ty::Fin(Size::Param(size_param.into())),
            Ty::Fin(Size::Param(size_param.into())),
            Ty::Nat,
        ],
        ret: Ty::Nat,
        body: vec![Op::Const(2, Const::Nat(0)), Op::Ret(2)],
        requires: vec![],
        result: None,
        ensures: vec![],
    };

    // 1: Caller passes Nat instead of Fin to Fin n parameters
    assert_rejected_with(
        "caller passes Nat to Fin n",
        Module {
            types: BTreeMap::new(),
            fns: vec![
                pick_fn("pick", "n", false, false),
                Func {
                    name: "main".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![],
                    regs: vec![Ty::Nat, Ty::Nat],
                    ret: Ty::Nat,
                    body: vec![
                        Op::Const(0, Const::Nat(999)),
                        Op::Call(1, "pick".into(), vec![0, 0]),
                        Op::Ret(1),
                    ],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
            ],
        },
        "forged Fin size parameter `n`",
    );

    // 2: Caller passes mismatched Fin 1 and Fin 2 to (Fin n, Fin n)
    assert_rejected_with(
        "caller passes Fin 1 and Fin 2 to same Fin n",
        Module {
            types: BTreeMap::new(),
            fns: vec![
                pick_fn("pick", "n", false, false),
                Func {
                    name: "main".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![],
                    regs: vec![
                        Ty::Vec(Box::new(Ty::Int), Size::Const(1)),
                        Ty::Vec(Box::new(Ty::Int), Size::Const(2)),
                        Ty::Int,
                        Ty::Nat,
                        Ty::Fin(Size::Const(1)),
                        Ty::Fin(Size::Const(2)),
                        Ty::Nat,
                    ],
                    ret: Ty::Nat,
                    body: vec![
                        Op::Const(2, Const::Int(1)),
                        Op::List(0, vec![2]),
                        Op::List(1, vec![2, 2]),
                        Op::Const(3, Const::Nat(0)),
                        Op::Prim(4, "fin".into(), vec![0, 3]),
                        Op::Prim(5, "fin".into(), vec![1, 3]),
                        Op::Call(6, "pick".into(), vec![4, 5]),
                        Op::Ret(6),
                    ],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
            ],
        },
        "forged Fin size parameter `n`",
    );

    // 3: Uncalled helper function with Fin n and no backing Vec (and helpful hint)
    assert_rejected_with(
        "uncalled Fin n helper",
        Module {
            types: BTreeMap::new(),
            fns: vec![
                pick_fn("pick", "n", false, false),
                Func {
                    name: "main".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![],
                    regs: vec![Ty::Nat],
                    ret: Ty::Nat,
                    body: vec![Op::Const(0, Const::Nat(0)), Op::Ret(0)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
            ],
        },
        "pass a Vec of length `n`",
    );

    // 4: Ungrounded mutual recursion cycle (bad1 <-> bad2) with no external caller
    assert_rejected_with(
        "ungrounded mutual recursion cycle",
        Module {
            types: BTreeMap::new(),
            fns: vec![
                Func {
                    name: "bad1".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![0],
                    regs: vec![Ty::Fin(Size::Param("n".into())), Ty::Nat],
                    ret: Ty::Nat,
                    body: vec![Op::Call(1, "bad2".into(), vec![0]), Op::Ret(1)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
                Func {
                    name: "bad2".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![0],
                    regs: vec![Ty::Fin(Size::Param("m".into())), Ty::Nat],
                    ret: Ty::Nat,
                    body: vec![Op::Call(1, "bad1".into(), vec![0]), Op::Ret(1)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
                Func {
                    name: "main".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![],
                    regs: vec![Ty::Nat],
                    ret: Ty::Nat,
                    body: vec![Op::Const(0, Const::Nat(0)), Op::Ret(0)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
            ],
        },
        "forged Fin size parameter",
    );

    // 5: Escaped function (FnRef and Closure) with Fin n and no backing Vec
    for (label, escape_op) in [
        ("FnRef escaped Fin n function", Op::FnRef(4, "pick".into())),
        (
            "Closure escaped Fin n function",
            Op::Closure(4, "pick".into(), vec![]),
        ),
    ] {
        assert_rejected_with(
            label,
            Module {
                types: BTreeMap::new(),
                fns: vec![
                    pick_fn("pick", "n", false, false),
                    Func {
                        name: "main".into(),
                        total: false,
                        tool: false,
                        export: false,
                        effects: Effects::PURE,
                        params: vec![],
                        regs: vec![
                            Ty::Vec(Box::new(Ty::Int), Size::Const(1)),
                            Ty::Int,
                            Ty::Nat,
                            Ty::Fin(Size::Const(1)),
                            Ty::Fn(
                                vec![
                                    Ty::Fin(Size::Param("n".into())),
                                    Ty::Fin(Size::Param("n".into())),
                                ],
                                Box::new(Ty::Nat),
                            ),
                            Ty::Nat,
                        ],
                        ret: Ty::Nat,
                        body: vec![
                            Op::Const(1, Const::Int(1)),
                            Op::List(0, vec![1]),
                            Op::Const(2, Const::Nat(0)),
                            Op::Prim(3, "fin".into(), vec![0, 2]),
                            escape_op,
                            Op::Call(5, "pick".into(), vec![3, 3]),
                            Op::Ret(5),
                        ],
                        requires: vec![],
                        result: None,
                        ensures: vec![],
                    },
                ],
            },
            "forged Fin size parameter `n`",
        );
    }

    // 6: Exported and tool functions with Fin n and no backing Vec
    for (label, export, tool) in [
        ("exported Fin n function", true, false),
        ("tool Fin n function", false, true),
    ] {
        assert_rejected_with(
            label,
            Module {
                types: BTreeMap::new(),
                fns: vec![
                    pick_fn("pick", "n", export, tool),
                    Func {
                        name: "main".into(),
                        total: false,
                        tool: false,
                        export: false,
                        effects: Effects::PURE,
                        params: vec![],
                        regs: vec![
                            Ty::Vec(Box::new(Ty::Int), Size::Const(1)),
                            Ty::Int,
                            Ty::Nat,
                            Ty::Fin(Size::Const(1)),
                            Ty::Nat,
                        ],
                        ret: Ty::Nat,
                        body: vec![
                            Op::Const(1, Const::Int(1)),
                            Op::List(0, vec![1]),
                            Op::Const(2, Const::Nat(0)),
                            Op::Prim(3, "fin".into(), vec![0, 2]),
                            Op::Call(4, "pick".into(), vec![3, 3]),
                            Op::Ret(4),
                        ],
                        requires: vec![],
                        result: None,
                        ensures: vec![],
                    },
                ],
            },
            "forged Fin size parameter `n`",
        );
    }

    // 7: Non-fin Prim cannot forge a Fin register (top-level or compound)
    for (label, dst_ty) in [
        ("non-fin prim into Fin", Ty::Fin(Size::Const(3))),
        (
            "non-fin prim into Tuple([Fin])",
            Ty::Tuple(vec![Ty::Fin(Size::Const(1))]),
        ),
        (
            "non-fin prim into Option<Fin>",
            Ty::Named("Option".into(), vec![Ty::Fin(Size::Const(1))]),
        ),
        (
            "non-fin prim into Vec<Fin>",
            Ty::Vec(Box::new(Ty::Fin(Size::Const(1))), Size::Const(1)),
        ),
        (
            "non-fin prim into Fn -> Fin",
            Ty::Fn(vec![], Box::new(Ty::Fin(Size::Const(1)))),
        ),
        (
            "non-fin prim into Secret(Secret(Fin))",
            Ty::Secret(Box::new(Ty::Secret(Box::new(Ty::Fin(Size::Const(1)))))),
        ),
    ] {
        assert_rejected_with(
            label,
            one_fn(
                vec![dst_ty.clone()],
                dst_ty,
                vec![Op::Prim(0, "abs".into(), vec![]), Op::Ret(0)],
            ),
            "cannot produce Fin register",
        );
    }
}

#[test]
fn rejects_adversarial_fin_forgeries_and_scope_poisoning() {
    // A1: Op::Prim("fin", [vec_len_2, 1]) into Fin 1 (direct concrete OOB forge)
    assert_rejected_with(
        "fin prim with wrong concrete Vec size",
        one_fn(
            vec![
                Ty::Int,
                Ty::Vec(Box::new(Ty::Int), Size::Const(1)),
                Ty::Vec(Box::new(Ty::Int), Size::Const(2)),
                Ty::Nat,
                Ty::Fin(Size::Const(1)),
                Ty::Int,
            ],
            Ty::Int,
            vec![
                Op::Const(0, Const::Int(42)),
                Op::List(1, vec![0]),
                Op::List(2, vec![0, 0]),
                Op::Const(3, Const::Nat(1)),
                Op::Prim(4, "fin".into(), vec![2, 3]),
                Op::Index(5, 1, 4),
                Op::Ret(5),
            ],
        ),
        "prim `fin` vector",
    );

    // A2: Op::Prim("fin", [big : Vec Int m, 0]) into Fin n (parametric OOB forge)
    assert_rejected_with(
        "fin prim with wrong parametric Vec size",
        Module {
            types: BTreeMap::new(),
            fns: vec![Func {
                name: "oob".into(),
                total: false,
                tool: false,
                export: false,
                effects: Effects::PURE,
                params: vec![0, 1],
                regs: vec![
                    Ty::Vec(Box::new(Ty::Int), Size::Param("n".into())),
                    Ty::Vec(Box::new(Ty::Int), Size::Param("m".into())),
                    Ty::Nat,
                    Ty::Fin(Size::Param("n".into())),
                    Ty::Int,
                ],
                ret: Ty::Int,
                body: vec![
                    Op::Const(2, Const::Nat(0)),
                    Op::Prim(3, "fin".into(), vec![1, 2]),
                    Op::Index(4, 0, 3),
                    Op::Ret(4),
                ],
                requires: vec![],
                result: None,
                ensures: vec![],
            }],
        },
        "prim `fin` vector",
    );

    // A3: Op::Prim("fin", ...) wrong arity and non-Nat index
    assert_rejected_with(
        "fin prim wrong arity",
        one_fn(
            vec![Ty::Fin(Size::Const(1))],
            Ty::Fin(Size::Const(1)),
            vec![Op::Prim(0, "fin".into(), vec![]), Op::Ret(0)],
        ),
        "prim `fin` expects 2 args",
    );
    assert_rejected_with(
        "fin prim non-Nat index",
        one_fn(
            vec![
                Ty::Int,
                Ty::Vec(Box::new(Ty::Int), Size::Const(1)),
                Ty::Fin(Size::Const(1)),
            ],
            Ty::Fin(Size::Const(1)),
            vec![
                Op::Const(0, Const::Int(0)),
                Op::List(1, vec![0]),
                Op::Prim(2, "fin".into(), vec![1, 0]),
                Op::Ret(2),
            ],
        ),
        "not Nat",
    );

    // B: local[i] poisoning on exported function via unused Vec, empty Vec(Vec, 0),
    // Option<Vec>, Fn(Vec -> Nat), and diverging ret: Vec Int n
    let mut opt_types = BTreeMap::new();
    opt_types.insert(
        "Option".into(),
        TypeDef {
            params: vec!["a".into()],
            body: TypeDefBody::Variants(vec![
                ("None".into(), vec![]),
                ("Some".into(), vec![Ty::Param("a".into())]),
            ]),
        },
    );

    // B1: Unused register r_dead : Vec Int n
    assert_rejected_with(
        "unused Vec Int n register poisoning",
        Module {
            types: BTreeMap::new(),
            fns: vec![Func {
                name: "evil".into(),
                total: false,
                tool: false,
                export: true,
                effects: Effects::PURE,
                params: vec![0],
                regs: vec![
                    Ty::Fin(Size::Param("n".into())),
                    Ty::Vec(Box::new(Ty::Int), Size::Param("n".into())),
                    Ty::Nat,
                ],
                ret: Ty::Nat,
                body: vec![Op::Const(2, Const::Nat(0)), Op::Ret(2)],
                requires: vec![],
                result: None,
                ensures: vec![],
            }],
        },
        "forged Fin size parameter `n`",
    );

    // B2: Empty nested vector Vec (Vec Int n) 0
    assert_rejected_with(
        "empty nested Vec (Vec Int n) 0 poisoning",
        Module {
            types: BTreeMap::new(),
            fns: vec![Func {
                name: "evil".into(),
                total: false,
                tool: false,
                export: true,
                effects: Effects::PURE,
                params: vec![0, 1],
                regs: vec![
                    Ty::Fin(Size::Param("n".into())),
                    Ty::Vec(
                        Box::new(Ty::Vec(Box::new(Ty::Int), Size::Param("n".into()))),
                        Size::Const(0),
                    ),
                    Ty::Nat,
                ],
                ret: Ty::Nat,
                body: vec![Op::Const(2, Const::Nat(0)), Op::Ret(2)],
                requires: vec![],
                result: None,
                ensures: vec![],
            }],
        },
        "forged Fin size parameter `n`",
    );

    // B3: Option<Vec Int n> sum type parameter
    assert_rejected_with(
        "Option<Vec Int n> sum type poisoning",
        Module {
            types: opt_types.clone(),
            fns: vec![Func {
                name: "evil".into(),
                total: false,
                tool: false,
                export: true,
                effects: Effects::PURE,
                params: vec![0, 1],
                regs: vec![
                    Ty::Fin(Size::Param("n".into())),
                    Ty::Named(
                        "Option".into(),
                        vec![Ty::Vec(Box::new(Ty::Int), Size::Param("n".into()))],
                    ),
                    Ty::Nat,
                ],
                ret: Ty::Nat,
                body: vec![Op::Const(2, Const::Nat(0)), Op::Ret(2)],
                requires: vec![],
                result: None,
                ensures: vec![],
            }],
        },
        "forged Fin size parameter `n`",
    );

    // B4: Contravariant Fn([Vec Int n], Nat) parameter
    assert_rejected_with(
        "contravariant Fn([Vec Int n], Nat) poisoning",
        Module {
            types: BTreeMap::new(),
            fns: vec![Func {
                name: "evil".into(),
                total: false,
                tool: false,
                export: true,
                effects: Effects::PURE,
                params: vec![0, 1],
                regs: vec![
                    Ty::Fin(Size::Param("n".into())),
                    Ty::Fn(
                        vec![Ty::Vec(Box::new(Ty::Int), Size::Param("n".into()))],
                        Box::new(Ty::Nat),
                    ),
                    Ty::Nat,
                ],
                ret: Ty::Nat,
                body: vec![Op::Const(2, Const::Nat(0)), Op::Ret(2)],
                requires: vec![],
                result: None,
                ensures: vec![],
            }],
        },
        "forged Fin size parameter `n`",
    );

    // B5: Diverging function with ret: Vec Int n
    assert_rejected_with(
        "diverging ret: Vec Int n poisoning",
        Module {
            types: BTreeMap::new(),
            fns: vec![Func {
                name: "evil".into(),
                total: false,
                tool: false,
                export: true,
                effects: Effects::PURE,
                params: vec![0],
                regs: vec![Ty::Fin(Size::Param("n".into()))],
                ret: Ty::Vec(Box::new(Ty::Int), Size::Param("n".into())),
                body: vec![Op::Loop(vec![])],
                requires: vec![],
                result: None,
                ensures: vec![],
            }],
        },
        "forged Fin size parameter `n`",
    );

    // C: Dead-branch Op::If with Op::Prim(_, "fin", _) cannot ground Fin n param
    assert_rejected_with(
        "dead-branch fin overwriting Fin n param",
        Module {
            types: BTreeMap::new(),
            fns: vec![Func {
                name: "evil".into(),
                total: false,
                tool: false,
                export: true,
                effects: Effects::PURE,
                params: vec![0],
                regs: vec![
                    Ty::Fin(Size::Param("n".into())),
                    Ty::Bool,
                    Ty::Vec(Box::new(Ty::Int), Size::Param("n".into())),
                    Ty::Nat,
                    Ty::Nat,
                ],
                ret: Ty::Nat,
                body: vec![
                    Op::Const(1, Const::Bool(false)),
                    Op::If(
                        1,
                        vec![
                            Op::List(2, vec![]),
                            Op::Const(3, Const::Nat(0)),
                            Op::Prim(0, "fin".into(), vec![2, 3]),
                        ],
                        vec![],
                    ),
                    Op::Const(4, Const::Nat(0)),
                    Op::Ret(4),
                ],
                requires: vec![],
                result: None,
                ensures: vec![],
            }],
        },
        "forged Fin size parameter `n`",
    );

    // D1: Op::Call destination Fin size mismatch (b : Fin 1 = id(a : Fin 10))
    assert_rejected_with(
        "Op::Call dst Fin 1 != Fin 10 from id(Fin n) -> Fin n",
        Module {
            types: BTreeMap::new(),
            fns: vec![
                Func {
                    name: "id".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![0],
                    regs: vec![Ty::Fin(Size::Param("n".into()))],
                    ret: Ty::Fin(Size::Param("n".into())),
                    body: vec![Op::Ret(0)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
                Func {
                    name: "main".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![],
                    regs: vec![
                        Ty::Int,
                        Ty::Vec(Box::new(Ty::Int), Size::Const(2)),
                        Ty::Nat,
                        Ty::Fin(Size::Const(2)),
                        Ty::Fin(Size::Const(1)),
                    ],
                    ret: Ty::Fin(Size::Const(1)),
                    body: vec![
                        Op::Const(0, Const::Int(1)),
                        Op::List(1, vec![0, 0]),
                        Op::Const(2, Const::Nat(1)),
                        Op::Prim(3, "fin".into(), vec![1, 2]),
                        Op::Call(4, "id".into(), vec![3]),
                        Op::Ret(4),
                    ],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
            ],
        },
        "forged Fin size parameter `n`",
    );

    // D2: Recursive swap_forge(flag, a: Fin n, b: Fin m) -> Fin n returning swap_forge(true, b, a)
    assert_rejected_with(
        "recursive swap_forge mismatches return Fin n vs Fin m",
        Module {
            types: BTreeMap::new(),
            fns: vec![
                Func {
                    name: "swap_forge".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![0, 1, 2],
                    regs: vec![
                        Ty::Bool,
                        Ty::Fin(Size::Param("n".into())),
                        Ty::Fin(Size::Param("m".into())),
                        Ty::Bool,
                        Ty::Fin(Size::Param("n".into())),
                    ],
                    ret: Ty::Fin(Size::Param("n".into())),
                    body: vec![Op::If(
                        0,
                        vec![Op::Ret(1)],
                        vec![
                            Op::Const(3, Const::Bool(true)),
                            Op::Call(4, "swap_forge".into(), vec![3, 2, 1]),
                            Op::Ret(4),
                        ],
                    )],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
                Func {
                    name: "main".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![],
                    regs: vec![
                        Ty::Int,
                        Ty::Vec(Box::new(Ty::Int), Size::Const(1)),
                        Ty::Vec(Box::new(Ty::Int), Size::Const(2)),
                        Ty::Nat,
                        Ty::Fin(Size::Const(1)),
                        Ty::Fin(Size::Const(2)),
                        Ty::Bool,
                        Ty::Fin(Size::Const(1)),
                    ],
                    ret: Ty::Fin(Size::Const(1)),
                    body: vec![
                        Op::Const(0, Const::Int(1)),
                        Op::List(1, vec![0]),
                        Op::List(2, vec![0, 0]),
                        Op::Const(3, Const::Nat(0)),
                        Op::Prim(4, "fin".into(), vec![1, 3]),
                        Op::Prim(5, "fin".into(), vec![2, 3]),
                        Op::Const(6, Const::Bool(false)),
                        Op::Call(7, "swap_forge".into(), vec![6, 4, 5]),
                        Op::Ret(7),
                    ],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
            ],
        },
        "forged Fin size parameter",
    );

    // E1: Ty::Fn hidden inside Ty::Named (struct Cb<T> { f: T -> Nat })
    let mut cb_types = BTreeMap::new();
    cb_types.insert(
        "Cb".into(),
        TypeDef {
            params: vec!["t".into()],
            body: TypeDefBody::Record(vec![(
                "f".into(),
                Ty::Fn(vec![Ty::Param("t".into())], Box::new(Ty::Nat)),
            )]),
        },
    );
    assert_rejected_with(
        "Ty::Fn hidden inside Named record",
        Module {
            types: cb_types,
            fns: vec![
                Func {
                    name: "consume".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![0],
                    regs: vec![
                        Ty::Named("Cb".into(), vec![Ty::Fin(Size::Param("n".into()))]),
                        Ty::Nat,
                    ],
                    ret: Ty::Nat,
                    body: vec![Op::Const(1, Const::Nat(0)), Op::Ret(1)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
                Func {
                    name: "cb_impl".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![0],
                    regs: vec![Ty::Fin(Size::Const(3)), Ty::Nat],
                    ret: Ty::Nat,
                    body: vec![Op::Const(1, Const::Nat(0)), Op::Ret(1)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
                Func {
                    name: "main".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![],
                    regs: vec![
                        Ty::Fn(vec![Ty::Fin(Size::Const(3))], Box::new(Ty::Nat)),
                        Ty::Named("Cb".into(), vec![Ty::Fin(Size::Const(3))]),
                        Ty::Nat,
                    ],
                    ret: Ty::Nat,
                    body: vec![
                        Op::FnRef(0, "cb_impl".into()),
                        Op::Record(1, vec![0]),
                        Op::Call(2, "consume".into(), vec![1]),
                        Op::Ret(2),
                    ],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
            ],
        },
        "forged Fin size parameter `n`",
    );

    // E2: Uninhabited Size::Const(0) passed via [] : Vec (Fin 0) 0
    assert_rejected_with(
        "uninhabited Fin 0 via empty Vec (Fin 0) 0",
        Module {
            types: BTreeMap::new(),
            fns: vec![
                Func {
                    name: "take_fins".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![0],
                    regs: vec![
                        Ty::Vec(Box::new(Ty::Fin(Size::Param("n".into()))), Size::Const(0)),
                        Ty::Nat,
                    ],
                    ret: Ty::Nat,
                    body: vec![Op::Const(1, Const::Nat(0)), Op::Ret(1)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
                Func {
                    name: "main".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![],
                    regs: vec![
                        Ty::Vec(Box::new(Ty::Fin(Size::Const(0))), Size::Const(0)),
                        Ty::Nat,
                    ],
                    ret: Ty::Nat,
                    body: vec![
                        Op::List(0, vec![]),
                        Op::Call(1, "take_fins".into(), vec![0]),
                        Op::Ret(1),
                    ],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
            ],
        },
        "forged Fin size parameter `n`",
    );

    // E3: Mismatched outer Vec constant sizes in bind_fin_size
    assert_rejected_with(
        "mismatched outer Vec constant sizes",
        Module {
            types: BTreeMap::new(),
            fns: vec![
                Func {
                    name: "take_two".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![0],
                    regs: vec![
                        Ty::Vec(Box::new(Ty::Fin(Size::Param("n".into()))), Size::Const(2)),
                        Ty::Nat,
                    ],
                    ret: Ty::Nat,
                    body: vec![Op::Const(1, Const::Nat(0)), Op::Ret(1)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
                Func {
                    name: "main".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![],
                    regs: vec![
                        Ty::Int,
                        Ty::Vec(Box::new(Ty::Int), Size::Const(3)),
                        Ty::Nat,
                        Ty::Fin(Size::Const(3)),
                        Ty::Vec(Box::new(Ty::Fin(Size::Const(3))), Size::Const(1)),
                        Ty::Nat,
                    ],
                    ret: Ty::Nat,
                    body: vec![
                        Op::Const(0, Const::Int(1)),
                        Op::List(1, vec![0, 0, 0]),
                        Op::Const(2, Const::Nat(0)),
                        Op::Prim(3, "fin".into(), vec![1, 2]),
                        Op::List(4, vec![3]),
                        Op::Call(5, "take_two".into(), vec![4]),
                        Op::Ret(5),
                    ],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
            ],
        },
        "forged Fin size parameter `n`",
    );

    // F: Partial call-site coverage (one grounded caller + one ungrounded caller)
    assert_rejected_with(
        "partial call-site coverage with ungrounded second caller",
        Module {
            types: BTreeMap::new(),
            fns: vec![
                Func {
                    name: "leaf".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![0],
                    regs: vec![Ty::Fin(Size::Param("n".into())), Ty::Nat],
                    ret: Ty::Nat,
                    body: vec![Op::Const(1, Const::Nat(0)), Op::Ret(1)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
                Func {
                    name: "ungrounded_entry".into(),
                    total: false,
                    tool: false,
                    export: true,
                    effects: Effects::PURE,
                    params: vec![0],
                    regs: vec![Ty::Fin(Size::Param("m".into())), Ty::Nat],
                    ret: Ty::Nat,
                    body: vec![Op::Call(1, "leaf".into(), vec![0]), Op::Ret(1)],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
                Func {
                    name: "main".into(),
                    total: false,
                    tool: false,
                    export: false,
                    effects: Effects::PURE,
                    params: vec![],
                    regs: vec![
                        Ty::Int,
                        Ty::Vec(Box::new(Ty::Int), Size::Const(1)),
                        Ty::Nat,
                        Ty::Fin(Size::Const(1)),
                        Ty::Nat,
                    ],
                    ret: Ty::Nat,
                    body: vec![
                        Op::Const(0, Const::Int(1)),
                        Op::List(1, vec![0]),
                        Op::Const(2, Const::Nat(0)),
                        Op::Prim(3, "fin".into(), vec![1, 2]),
                        Op::Call(4, "leaf".into(), vec![3]),
                        Op::Ret(4),
                    ],
                    requires: vec![],
                    result: None,
                    ensures: vec![],
                },
            ],
        },
        "forged Fin size parameter",
    );

    // G: Diverging function with ret: Fin n and no Fin n register
    assert_rejected_with(
        "diverging function with ungrounded ret: Fin n",
        Module {
            types: BTreeMap::new(),
            fns: vec![Func {
                name: "diverge".into(),
                total: false,
                tool: false,
                export: false,
                effects: Effects::PURE,
                params: vec![],
                regs: vec![],
                ret: Ty::Fin(Size::Param("n".into())),
                body: vec![Op::Loop(vec![])],
                requires: vec![],
                result: None,
                ensures: vec![],
            }],
        },
        "return type has forged Fin size parameter `n`",
    );

    // H1: Vec Int ? cannot produce Fin 1 (concrete)
    assert_rejected_with(
        "unknown-size Vec cannot produce concrete Fin 1",
        one_fn(
            vec![
                Ty::Int,
                Ty::Vec(Box::new(Ty::Int), Size::Unknown),
                Ty::Nat,
                Ty::Fin(Size::Const(1)),
            ],
            Ty::Fin(Size::Const(1)),
            vec![
                Op::Const(0, Const::Int(1)),
                Op::List(1, vec![0, 0]),
                Op::Const(2, Const::Nat(1)),
                Op::Prim(3, "fin".into(), vec![1, 2]),
                Op::Ret(3),
            ],
        ),
        "prim `fin` vector",
    );

    // H2: Vec Int ? cannot forge Fin n colliding with a parameter Vec Int n
    assert_rejected_with(
        "unknown-size Vec cannot forge Fin n of parameter Vec Int n",
        Module {
            types: BTreeMap::new(),
            fns: vec![Func {
                name: "oob_unk".into(),
                total: false,
                tool: false,
                export: false,
                effects: Effects::PURE,
                params: vec![0, 1],
                regs: vec![
                    Ty::Vec(Box::new(Ty::Int), Size::Param("n".into())),
                    Ty::Vec(Box::new(Ty::Int), Size::Unknown),
                    Ty::Nat,
                    Ty::Fin(Size::Param("n".into())),
                    Ty::Int,
                ],
                ret: Ty::Int,
                body: vec![
                    Op::Const(2, Const::Nat(0)),
                    Op::Prim(3, "fin".into(), vec![1, 2]),
                    Op::Index(4, 0, 3),
                    Op::Ret(4),
                ],
                requires: vec![],
                result: None,
                ensures: vec![],
            }],
        },
        "prim `fin` vector",
    );

    // H3: Two distinct Vec Int ? registers cannot both witness the same existential Fin k
    assert_rejected_with(
        "two distinct unknown-size Vecs cannot share existential Fin k",
        one_fn(
            vec![
                Ty::Int,
                Ty::Vec(Box::new(Ty::Int), Size::Unknown),
                Ty::Vec(Box::new(Ty::Int), Size::Unknown),
                Ty::Nat,
                Ty::Fin(Size::Param("k".into())),
                Ty::Fin(Size::Param("k".into())),
            ],
            Ty::Fin(Size::Param("k".into())),
            vec![
                Op::Const(0, Const::Int(1)),
                Op::List(1, vec![0]),
                Op::List(2, vec![0, 0]),
                Op::Const(3, Const::Nat(0)),
                Op::Prim(4, "fin".into(), vec![1, 3]),
                Op::Prim(5, "fin".into(), vec![2, 3]),
                Op::Ret(5),
            ],
        ),
        "forged Fin size parameter `k`",
    );
}
