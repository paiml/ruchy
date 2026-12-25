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
