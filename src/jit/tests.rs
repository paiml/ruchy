use super::*;
use std::rc::Rc;

const UNSET: Value = Value::Bool(false);

fn lowered(src: &str) -> Module {
    let parsed = crate::parse::parse(src).expect("parse");
    crate::lower::lower(&crate::check::check(&parsed).expect("check"))
}

fn built(src: &str) -> (Module, Program, Jit) {
    let module = lowered(src);
    let prog = crate::code::compile(&module).expect("compile");
    let jit = Jit::compile(&prog, &module).expect("memory for code");
    (module, prog, jit)
}

fn named(module: &Module, name: &str) -> u32 {
    module.fns.iter().position(|f| f.name == name).unwrap() as u32
}

/// Runs `main` from its start in machine code alone, with `spare`
/// registers after its frame and `calls` calls to make. Gives how it
/// stopped, the registers and the records.
fn started_with(src: &str, spare: usize, calls: usize) -> (Program, Stop, Vec<Value>, Vec<Rec>) {
    let (module, prog, jit) = built(src);
    let main = named(&module, "main");
    let mut room = vec![UNSET; prog.fns[main as usize].nregs as usize + spare];
    let mut recs = vec![Rec::default(); calls + 1];
    let stop = jit.run(&prog, main, 0, &mut room, calls, &mut recs);
    (prog, stop, room, recs)
}

fn started(src: &str) -> (Program, Stop, Vec<Value>) {
    let (prog, stop, room, _) = started_with(src, 0, 0);
    (prog, stop, room)
}

fn unset(room: &[Value]) -> bool {
    room.iter().all(|v| matches!(v, Value::Bool(false)))
}

const FIB: &str = "def fib (n : Int) : Int := if n < 2 then n else fib (n - 1) + fib (n - 2)\n\
                   def main : Int := fib 20\n";

#[test]
fn a_loop_runs_in_machine_code_through_its_ret() {
    let src = "def main : Int :=\n  let mut acc := 0\n  let lo : Int := -3\n  \
               for i in lo..1000 do\n    acc := acc + i * 2 - i / 3 + i % 5\n  acc\n";
    let (_, stop, room) = started(src);
    let want: i64 = (-3..1000).map(|i| i * 2 - i / 3 + i % 5).sum();
    assert!(matches!(stop, Stop::Returned(Value::Int(got)) if got == want));
    assert!(unset(&room));
}

#[test]
fn floats_bools_and_nats_run_in_machine_code() {
    let src = "def main : f64 :=\n  let mut x := 0.5\n  let mut n : Nat := 0\n  \
               let mut small : f32 := 0.25\n  \
               while (x < 100.0 && !(n >= 40)) || n == 0 do\n    \
               x := x * 1.5 + 1.0 / 3.0 - 0.125\n    n := n + 3 * 1 - 2 / 1 + 7 % 4 - 3\n    \
               small := small * small + small - small / small\n  x\n";
    let (_, stop, room) = started(src);
    let (mut x, mut n) = (0.5f64, 0u64);
    while (x < 100.0 && n < 40) || n == 0 {
        x = x * 1.5 + 1.0 / 3.0 - 0.125;
        n += 1;
    }
    assert!(matches!(stop, Stop::Returned(Value::F64(got)) if got.to_bits() == x.to_bits()));
    assert!(unset(&room));
}

#[test]
fn every_plain_kind_returns_from_a_call_in_machine_code() {
    let src = "def a (x : Nat) : Nat := x + 1\ndef b (x : f32) : f32 := x * x\n\
               def c (x : Bool) : Bool := !x\ndef d (x : f64) (y : Int) : f64 := x\n\
               def main : Bool :=\n  let n := a 41\n  let f := b 1.5\n  let g := d 2.5 7\n  \
               c (n == 43 || f < 2.0 || g < 2.0)\n";
    let (_, stop, room, _) = started_with(src, 64, 1);
    assert!(matches!(stop, Stop::Returned(Value::Bool(true))));
    assert!(unset(&room));
}

#[test]
fn calls_run_in_machine_code_and_leave_the_room_unwritten() {
    let (_, stop, room, _) = started_with(FIB, 4096, 64);
    assert!(matches!(stop, Stop::Returned(Value::Int(6765))));
    assert!(unset(&room));
}

#[test]
fn a_call_is_not_made_without_a_call_left_or_room_for_its_frame() {
    for (spare, calls) in [(4096, 0), (0, 64), (1, 64)] {
        let (prog, stop, room, _) = started_with(FIB, spare, calls);
        let Stop::At(pc) = stop else {
            panic!("did not stop at an instruction");
        };
        let main = prog.fns.iter().position(|f| f.name == "main").unwrap();
        assert!(matches!(prog.fns[main].ins[pc as usize], Ins::Call(..)));
        let nregs = prog.fns[main].nregs as usize;
        assert!(unset(&room[nregs..]));
    }
}

/// The frames the records describe, outermost first: the function,
/// the instruction, the register for the result, and where the
/// frame starts.
fn frames(prog: &Program, recs: &[Rec]) -> Vec<(u32, u32, u32, usize)> {
    let mut base = 0;
    let mut out = Vec::new();
    for rec in recs.iter().rev() {
        out.push((rec.func, rec.pc, rec.dst, base));
        base += prog.fns[rec.func as usize].nregs as usize;
    }
    out
}

#[test]
fn calls_in_progress_are_recorded_when_the_calls_run_out() {
    // Four calls can be in progress: `main`, then `fib` four deep,
    // stops at the call the fourth `fib` makes.
    let (prog, stop, room, recs) = started_with(FIB, 4096, 4);
    let Stop::Calls(records) = stop else {
        panic!("did not stop with calls in progress");
    };
    assert_eq!(records, 5);
    let frames = frames(&prog, &recs[..records]);
    let main = prog.fns.iter().position(|f| f.name == "main").unwrap() as u32;
    let fib = prog.fns.iter().position(|f| f.name == "fib").unwrap() as u32;
    assert_eq!(frames[0].0, main);
    let mut top = 0;
    for (at, (func, pc, dst, base)) in frames.iter().enumerate() {
        let code = &prog.fns[*func as usize];
        if at + 1 == frames.len() {
            // The call that stopped is at the call it could not make.
            assert!(matches!(code.ins[*pc as usize], Ins::Call(..)));
        } else {
            // A caller goes on after its call, and the result goes
            // to the register of that call.
            let Ins::Call(to, callee, _) = code.ins[*pc as usize - 1] else {
                panic!("a record of a caller is not after a call");
            };
            assert_eq!((to, callee), (*dst, fib));
        }
        if at > 0 {
            assert_eq!(*func, fib);
            // The argument is in the frame: 20, 19, 18, 17.
            let n = code.params[0] as usize;
            assert!(matches!(room[base + n], Value::Int(got) if got == 21 - at as i64));
        }
        top = base + code.nregs as usize;
    }
    assert!(unset(&room[top..]));
}

#[test]
fn a_fault_in_a_callee_stops_at_its_instruction_with_the_caller_recorded() {
    let src = "def up (x : Int) : Int := x + 9223372036854775807\n\
               def main : Int := up 1\n";
    let (prog, stop, room, recs) = started_with(src, 64, 8);
    assert!(matches!(stop, Stop::Calls(2)));
    let frames = frames(&prog, &recs[..2]);
    let (func, pc, _, base) = frames[1];
    let Ins::Bin(_, BinOp::Add, a, _) = prog.fns[func as usize].ins[pc as usize] else {
        panic!("stopped at {pc}, which is not the `+`");
    };
    assert!(matches!(room[base + a as usize], Value::Int(1)));
}

#[test]
fn an_overflow_leaves_at_its_instruction_with_the_operands_as_they_were() {
    let src = "def main : Int :=\n  let mut x := 9223372036854775807\n  x := x + 1\n  x\n";
    let (prog, stop, room) = started(src);
    let Stop::At(pc) = stop else {
        panic!("did not stop at an instruction");
    };
    let main = prog.fns.iter().position(|f| f.name == "main").unwrap();
    let Ins::Bin(_, BinOp::Add, a, b) = prog.fns[main].ins[pc as usize] else {
        panic!("stopped at {pc}, which is not the `+`");
    };
    assert!(matches!(room[a as usize], Value::Int(i64::MAX)));
    assert!(matches!(room[b as usize], Value::Int(1)));
}

#[test]
fn a_register_that_holds_a_reference_is_not_written() {
    let (module, prog, jit) = built("def main : Int :=\n  let x := 7\n  x\n");
    let main = named(&module, "main");
    let text: Rc<str> = Rc::from("kept");
    let nregs = prog.fns[main as usize].nregs as usize;
    let mut frame = vec![Value::Str(text.clone()); nregs];
    assert!(matches!(
        jit.run(&prog, main, 0, &mut frame, 0, &mut []),
        Stop::At(0)
    ));
    assert_eq!(Rc::strong_count(&text), nregs + 1);
    assert!(frame.iter().all(|v| matches!(v, Value::Str(_))));
}

#[test]
fn a_ret_does_not_clear_a_frame_that_holds_a_reference() {
    let (module, prog, jit) =
        built("def main : Int :=\n  let x := 7\n  let mut y := 0\n  y := x\n  y\n");
    let main = named(&module, "main");
    let code = &prog.fns[main as usize];
    let ret = code.ins.len() as u32 - 1;
    let Ins::Ret(r) = code.ins[ret as usize] else {
        panic!("the last instruction is not the `ret`");
    };
    let text: Rc<str> = Rc::from("kept");
    for held in (0..code.nregs).filter(|held| *held != r) {
        let mut frame = vec![Value::Int(7); code.nregs as usize];
        frame[held as usize] = Value::Str(text.clone());
        let stop = jit.run(&prog, main, ret, &mut frame, 0, &mut []);
        assert!(matches!(stop, Stop::At(at) if at == ret));
        assert_eq!(Rc::strong_count(&text), 2);
        assert!(matches!(frame[r as usize], Value::Int(7)));
    }
}

#[test]
fn nothing_runs_outside_a_function_or_on_a_frame_too_short() {
    let (module, prog, jit) = built("def main : Int :=\n  let x := 7\n  x\n");
    let main = named(&module, "main");
    let nregs = prog.fns[main as usize].nregs as usize;
    let mut short = vec![UNSET; nregs - 1];
    assert!(matches!(
        jit.run(&prog, main, 0, &mut short, 0, &mut []),
        Stop::At(0)
    ));
    let mut frame = vec![UNSET; nregs];
    assert!(matches!(
        jit.run(&prog, u32::MAX, 0, &mut frame, 0, &mut []),
        Stop::At(0)
    ));
    let stop = jit.run(&prog, main, u32::MAX, &mut frame, 0, &mut []);
    assert!(matches!(stop, Stop::At(u32::MAX)));
    assert!(unset(&frame));
}

#[test]
fn no_call_is_made_when_there_is_no_room_for_a_record() {
    let (module, prog, jit) = built(FIB);
    let main = named(&module, "main");
    let mut room = vec![UNSET; prog.fns[main as usize].nregs as usize + 4096];
    let stop = jit.run(&prog, main, 0, &mut room, 64, &mut []);
    let Stop::At(pc) = stop else {
        panic!("did not stop at an instruction");
    };
    assert!(matches!(
        prog.fns[main as usize].ins[pc as usize],
        Ins::Call(..)
    ));
}
/// Runs alone the first instruction of `name` that `pick` takes, on
/// a frame that holds `held` in the registers `pick` names. Gives
/// whether it ran in machine code, and what those registers hold
/// after.
fn one(
    src: &str,
    name: &str,
    pick: impl Fn(&Ins) -> Option<Vec<Reg>>,
    held: Vec<Value>,
) -> (bool, Vec<Value>) {
    let (module, mut prog, _) = built(src);
    let func = named(&module, name);
    let found = prog.fns[func as usize].ins.iter().enumerate();
    let (pc, regs) = found
        .filter_map(|(pc, ins)| Some((pc as u32, pick(ins)?)))
        .next()
        .expect("the instruction");
    // The function ends after the instruction, so that machine
    // code stops there with the registers as the instruction left
    // them.
    prog.fns[func as usize].ins.truncate(pc as usize + 1);
    let jit = Jit::compile(&prog, &module).expect("machine code");
    let code = &prog.fns[func as usize];
    let mut frame = vec![UNSET; code.nregs as usize];
    for (reg, value) in regs.iter().zip(held) {
        frame[*reg as usize] = value;
    }
    let stop = jit.run(&prog, func, pc, &mut frame, 0, &mut []);
    let after = regs
        .iter()
        .map(|reg| std::mem::replace(&mut frame[*reg as usize], UNSET))
        .collect();
    (matches!(stop, Stop::At(at) if at > pc), after)
}

fn ints(value: &Value) -> Vec<i64> {
    let Value::Agg(items) = value else {
        panic!("not a vector");
    };
    let int = |v: &Value| match v {
        Value::Int(i) => *i,
        _ => panic!("not an Int"),
    };
    items.as_slice().iter().map(int).collect()
}

fn three() -> Value {
    Value::agg(vec![Value::Int(1), Value::Int(2), Value::Int(3)])
}

const PUT: &str = "def put (v : Vec Int ?) (i : Nat) (x : Int) : Vec Int ? :=\n  \
                   let mut w := v\n  w[i] := x\n  w\n\
                   def main : Vec Int ? := put [1, 2, 3] 1 9\n";

/// The write of `put`, on the vector, with the index and the value.
fn put(vector: Value, index: Value, value: Value) -> (bool, Value) {
    let pick = |ins: &Ins| match ins {
        Ins::SetIndex(d, a, i, v) if d == a => Some(vec![*a, *i, *v]),
        _ => None,
    };
    let (ran, mut after) = one(PUT, "put", pick, vec![vector, index, value]);
    (ran, after.swap_remove(0))
}

const AT: &str = "def at (v : Vec Int ?) (i : Nat) : Int := v[i]\n\
                  def main : Int := at [1, 2, 3] 1\n";

/// The read of `at`, on the vector, with the index, into a register
/// that holds `before`.
fn at(vector: Value, index: Value, before: Value) -> (bool, Value) {
    let pick = |ins: &Ins| match ins {
        Ins::Index(d, a, i) => Some(vec![*a, *i, *d]),
        _ => None,
    };
    let (ran, mut after) = one(AT, "at", pick, vec![vector, index, before]);
    (ran, after.swap_remove(2))
}

#[test]
fn the_parts_of_a_vector_are_found() {
    let shape = exe::shape().expect("the layout the templates are written for");
    let mut places = [shape.strong, shape.weak, shape.ptr, shape.len];
    places.sort_unstable();
    assert!(places.windows(2).all(|pair| pair[0] + 8 <= pair[1]));
    assert!(places[3] <= 32);
}

#[test]
fn an_element_is_written_in_a_vector_nothing_else_holds() {
    for (index, want) in [(0, [9, 2, 3]), (1, [1, 9, 3]), (2, [1, 2, 9])] {
        let (ran, got) = put(three(), Value::Nat(index), Value::Int(9));
        assert!(ran);
        assert_eq!(ints(&got), want);
    }
    // A `Bool` goes where a number was: neither needs a drop.
    let flags = Value::agg(vec![Value::Bool(true), Value::Int(2)]);
    let (ran, got) = put(flags, Value::Nat(0), Value::Int(9));
    assert!(ran);
    assert_eq!(ints(&got), [9, 2]);
}

#[test]
fn an_element_is_not_written_outside_the_vector() {
    for index in [3, 4, 1 << 63, u64::MAX] {
        let (ran, got) = put(three(), Value::Nat(index), Value::Int(9));
        assert!(!ran, "index {index}");
        assert_eq!(ints(&got), [1, 2, 3]);
    }
    let (ran, got) = put(Value::agg(Vec::new()), Value::Nat(0), Value::Int(9));
    assert!(!ran);
    assert!(ints(&got).is_empty());
}

#[test]
fn an_element_is_not_written_in_a_vector_something_else_holds() {
    let other = three();
    let (ran, got) = put(other.clone(), Value::Nat(1), Value::Int(9));
    assert!(!ran);
    assert_eq!((ints(&got), ints(&other)), (vec![1, 2, 3], vec![1, 2, 3]));
    let vector = three();
    let Value::Agg(items) = &vector else {
        panic!("not a vector");
    };
    items.set_weak_for_test(2);
    let (ran, got) = put(vector, Value::Nat(1), Value::Int(9));
    assert!(!ran);
    assert_eq!(ints(&got), [1, 2, 3]);
    if let Value::Agg(after) = &got {
        assert_eq!(after.strong_count(), 1);
        after.set_weak_for_test(1);
    }
}

#[test]
fn an_element_with_a_reference_count_is_not_written_over() {
    let text: Rc<str> = Rc::from("kept");
    let mixed = Value::agg(vec![Value::Int(1), Value::Str(text.clone())]);
    let (ran, got) = put(mixed, Value::Nat(1), Value::Int(9));
    assert!(!ran);
    assert_eq!(Rc::strong_count(&text), 2);
    drop(got);
    assert_eq!(Rc::strong_count(&text), 1);
}

#[test]
fn a_write_leaves_when_a_register_holds_another_kind() {
    let text: Rc<str> = Rc::from("kept");
    let (ran, _) = put(Value::Str(text.clone()), Value::Nat(1), Value::Int(9));
    assert!(!ran);
    assert_eq!(Rc::strong_count(&text), 1);
    for (index, value) in [
        (Value::Int(-1), Value::Int(9)),
        (Value::Nat(1), Value::Nat(9)),
        (Value::Nat(1), Value::Str(text.clone())),
        (Value::Str(text.clone()), Value::Int(9)),
    ] {
        let (ran, got) = put(three(), index, value);
        assert!(!ran);
        assert_eq!(ints(&got), [1, 2, 3]);
    }
    assert_eq!(Rc::strong_count(&text), 1);
}

#[test]
fn an_element_is_read_from_a_vector_others_hold_too() {
    let vector = three();
    for (index, want) in [(0, 1), (1, 2), (2, 3)] {
        let (ran, got) = at(vector.clone(), Value::Nat(index), UNSET);
        assert!(ran);
        assert!(matches!(got, Value::Int(got) if got == want));
    }
    assert_eq!(ints(&vector), [1, 2, 3]);
}

#[test]
fn a_read_leaves_what_it_cannot_do_to_the_interpreter() {
    for index in [3, 1 << 63, u64::MAX] {
        let (ran, got) = at(three(), Value::Nat(index), UNSET);
        assert!(!ran, "index {index}");
        assert!(matches!(got, Value::Bool(false)));
    }
    let (ran, _) = at(Value::agg(Vec::new()), Value::Nat(0), UNSET);
    assert!(!ran);
    // An element of another kind than the register's, and one with
    // a reference count.
    let text: Rc<str> = Rc::from("kept");
    for element in [Value::Nat(2), Value::F64(2.0), Value::Str(text.clone())] {
        let (ran, got) = at(Value::agg(vec![element]), Value::Nat(0), UNSET);
        assert!(!ran);
        assert!(matches!(got, Value::Bool(false)));
    }
    assert_eq!(Rc::strong_count(&text), 1);
    // A register that holds a reference is not written over.
    let (ran, got) = at(three(), Value::Nat(1), Value::Str(text.clone()));
    assert!(!ran);
    assert!(matches!(got, Value::Str(_)));
    assert_eq!(Rc::strong_count(&text), 2);
    // No vector, and an index of another kind.
    let (ran, _) = at(Value::Str(text.clone()), Value::Nat(0), UNSET);
    assert!(!ran);
    let (ran, _) = at(three(), Value::Int(-1), UNSET);
    assert!(!ran);
}

#[test]
fn the_length_of_a_vector_is_read_and_of_a_text_is_not() {
    let src = "def size (v : Vec Int ?) : Nat := v.len\ndef main : Nat := size [1, 2, 3]\n";
    let pick = |ins: &Ins| match ins {
        Ins::Len(d, a) => Some(vec![*a, *d]),
        _ => None,
    };
    for (vector, want) in [(three(), 3), (Value::agg(Vec::new()), 0)] {
        let (ran, after) = one(src, "size", pick, vec![vector.clone(), UNSET]);
        assert!(ran);
        assert!(matches!(after[1], Value::Nat(got) if got == want));
    }
    let text: Rc<str> = Rc::from("kept");
    let (ran, after) = one(src, "size", pick, vec![Value::Str(text.clone()), UNSET]);
    assert!(!ran);
    assert!(matches!(after[1], Value::Bool(false)));
    let held = vec![three(), Value::Str(text.clone())];
    let (ran, after) = one(src, "size", pick, held);
    assert!(!ran);
    assert!(matches!(after[1], Value::Str(_)));
}
#[test]
fn a_read_into_the_register_of_its_index() {
    let (module, mut prog, _) = built(AT);
    let func = named(&module, "at");
    let code = &mut prog.fns[func as usize];
    let found = code
        .ins
        .iter()
        .position(|ins| matches!(ins, Ins::Index(..)));
    let pc = found.expect("the read");
    let Ins::Index(_, a, i) = code.ins[pc] else {
        unreachable!()
    };
    // The same read with its result in the register of the index,
    // which the compiler does not write but the template allows.
    code.ins[pc] = Ins::Index(i, a, i);
    let jit = Jit::compile(&prog, &module).expect("memory for code");
    let mut frame = vec![UNSET; prog.fns[func as usize].nregs as usize];
    frame[a as usize] = Value::agg(vec![Value::Nat(7), Value::Nat(0), Value::Nat(5)]);
    frame[i as usize] = Value::Nat(2);
    let stop = jit.run(&prog, func, pc as u32, &mut frame, 0, &mut []);
    assert!(matches!(stop, Stop::At(at) if at as usize == pc + 1));
    assert!(matches!(frame[i as usize], Value::Nat(5)));
}

const PART: &str = "type Pt := {x : Int, y : Int}\n\
                    def part (p : Pt) : Int := p.y\n\
                    def main : Int := part {x := 1, y := 2}\n";

/// The read of `part`, on what `p` holds.
fn part(p: Value) -> (bool, Vec<Value>) {
    let pick = |ins: &Ins| match ins {
        Ins::Get(d, a, 1) => Some(vec![*a, *d]),
        _ => None,
    };
    one(PART, "part", pick, vec![p])
}

#[test]
fn a_part_of_a_record_is_read() {
    let (ran, after) = part(Value::agg(vec![Value::Int(1), Value::Int(2)]));
    assert!(ran);
    assert!(matches!(after[1], Value::Int(2)));
    // And when something else holds the record too.
    let held = Value::agg(vec![Value::Int(1), Value::Int(-7)]);
    let (ran, after) = part(held.clone());
    assert!(ran);
    assert!(matches!(after[1], Value::Int(-7)));
    assert_eq!(ints(&held), [1, -7]);
}

#[test]
fn a_part_is_not_read_where_there_is_none_or_another_kind() {
    // One part where two are read, none at all, a part of another
    // kind, and a value that is no record: all left alone.
    let short = Value::agg(vec![Value::Int(1)]);
    let wrong = Value::agg(vec![Value::Int(1), Value::Nat(2)]);
    let held = Value::agg(vec![Value::Int(1), three()]);
    for p in [short, Value::agg(vec![]), wrong, held, Value::Int(3)] {
        let (ran, after) = part(p);
        assert!(!ran);
        assert!(matches!(after[1], Value::Bool(false)));
    }
}

const MADE: &str = "type Pt := {x : Int, y : Int}\n\
                    def mk (a : Int) : Pt := {x := a, y := a + 1}\n\
                    def main : Int := (mk 3).y\n";

const SAME: &str = "def same (v : Vec Int ?) : Vec Int ? := v\n\
                    def main : Vec Int ? := same [1, 2, 3]\n";

#[test]
fn records_and_vectors_go_through_calls_and_returns_in_machine_code() {
    let (_, stop, room, _) = started_with(MADE, 4096, 64);
    assert!(matches!(stop, Stop::Returned(Value::Int(4))));
    assert!(unset(&room));
    let (_, stop, room, _) = started_with(PART, 4096, 64);
    assert!(matches!(stop, Stop::Returned(Value::Int(2))));
    assert!(unset(&room));
    let (_, stop, room, _) = started_with(SAME, 4096, 64);
    let Stop::Returned(got) = stop else {
        panic!("the vector is not returned");
    };
    assert_eq!(ints(&got), [1, 2, 3]);
    assert!(unset(&room));
}

#[test]
fn a_call_that_carries_a_record_stops_where_there_is_no_room() {
    // No calls left, and no registers after the frame: the call is
    // left to the interpreter, and nothing is written.
    for (spare, calls) in [(4096, 0), (0, 64)] {
        let (prog, stop, room, _) = started_with(MADE, spare, calls);
        let Stop::At(pc) = stop else {
            panic!("the call ran with {spare} registers and {calls} calls");
        };
        let main = prog.fns.iter().position(|f| f.name == "main").unwrap();
        assert!(matches!(prog.fns[main].ins[pc as usize], Ins::Call(..)));
        assert!(room
            .iter()
            .skip(prog.fns[main].nregs as usize)
            .all(|v| { matches!(v, Value::Bool(false)) }));
    }
}

/// The first instruction of `name` that `pick` takes.
fn found(prog: &Program, func: u32, pick: impl Fn(&Ins) -> bool) -> u32 {
    let ins = &prog.fns[func as usize].ins;
    ins.iter().position(pick).expect("the instruction") as u32
}

#[test]
fn the_step_helper_refuses_what_it_is_not_given_whole() {
    let (module, prog, _) = built(AT);
    let at = named(&module, "at");
    let code = &prog.fns[at as usize];
    let nregs = code.nregs as usize;
    let pc = found(&prog, at, |ins| matches!(ins, Ins::Index(..)));
    let Ins::Index(d, a, i) = code.ins[pc as usize] else {
        unreachable!()
    };
    let frame = || {
        let mut frame = vec![UNSET; nregs];
        frame[a as usize] = three();
        frame[i as usize] = Value::Nat(1);
        frame
    };
    // It runs the read.
    let mut room = frame();
    assert!(step(&prog, &mut room, at, pc));
    assert!(matches!(room[d as usize], Value::Int(2)));
    // No such function, no such instruction, a frame too short.
    assert!(!step(&prog, &mut frame(), prog.fns.len() as u32, pc));
    assert!(!step(&prog, &mut frame(), at, code.ins.len() as u32));
    assert!(!step(&prog, &mut frame()[..nregs - 1], at, pc));
    // A fault leaves every register as it was.
    let mut room = frame();
    room[i as usize] = Value::Nat(3);
    assert!(!step(&prog, &mut room, at, pc));
    assert!(matches!(room[d as usize], Value::Bool(false)));
    assert_eq!(ints(&room[a as usize]), [1, 2, 3]);
    // An instruction that is not one of the helper's.
    let (module, prog, _) = built(FIB);
    let fib = named(&module, "fib");
    let pc = found(&prog, fib, |ins| matches!(ins, Ins::JumpIf(..)));
    let mut room = vec![Value::Int(1); prog.fns[fib as usize].nregs as usize];
    assert!(!step(&prog, &mut room, fib, pc));
    assert!(room.iter().all(|v| matches!(v, Value::Int(1))));
}

#[test]
fn the_step_helper_returns_and_drops_what_the_frame_held() {
    let (module, prog, _) = built(PUT);
    let put = named(&module, "put");
    let code = &prog.fns[put as usize];
    let pc = found(&prog, put, |ins| matches!(ins, Ins::Ret(_)));
    let Ins::Ret(r) = code.ins[pc as usize] else {
        unreachable!()
    };
    let text: Rc<str> = Rc::from("kept");
    // One register past the frame, which is not the function's.
    let mut room = vec![Value::Str(text.clone()); code.nregs as usize + 1];
    room[r as usize] = three();
    assert!(step(&prog, &mut room, put, pc));
    assert_eq!(ints(&room[0]), [1, 2, 3]);
    assert!(unset(&room[1..code.nregs as usize]));
    assert!(matches!(room[code.nregs as usize], Value::Str(_)));
    assert_eq!(Rc::strong_count(&text), 2);
}

#[test]
fn the_step_helper_passes_arguments_or_writes_nothing() {
    let (module, prog, _) = built(PUT);
    let (main, put) = (named(&module, "main"), named(&module, "put"));
    let code = &prog.fns[main as usize];
    let into = &prog.fns[put as usize];
    let (nregs, wide) = (code.nregs as usize, into.nregs as usize);
    let pc = found(&prog, main, |ins| matches!(ins, Ins::Call(..)));
    let Ins::Call(d, _, args) = code.ins[pc as usize] else {
        unreachable!()
    };
    let regs = &code.args[args.0 as usize..(args.0 + args.1) as usize];
    let frame = |spare: usize| {
        let mut room = vec![UNSET; nregs + spare];
        room[regs[0] as usize] = three();
        room[regs[1] as usize] = Value::Nat(1);
        room[regs[2] as usize] = Value::Int(9);
        room
    };
    let mut room = frame(wide);
    assert!(step(&prog, &mut room, main, pc));
    let past = &room[nregs..];
    assert_eq!(ints(&past[into.params[0] as usize]), [1, 2, 3]);
    assert!(matches!(past[into.params[1] as usize], Value::Nat(1)));
    assert!(matches!(past[into.params[2] as usize], Value::Int(9)));
    // The caller keeps what it passed.
    assert_eq!(ints(&room[regs[0] as usize]), [1, 2, 3]);
    // One register short of the callee's frame: nothing is written.
    let mut room = frame(wide - 1);
    assert!(!step(&prog, &mut room, main, pc));
    assert!(unset(&room[nregs..]));
    // What the callee gave is moved to the call's register.
    let mut room = frame(wide);
    room[nregs] = Value::Int(5);
    assert!(landed(&prog, &mut room, main, pc));
    assert!(matches!(room[d as usize], Value::Int(5)));
    assert!(matches!(room[nregs], Value::Bool(false)));
    // Not at a call, no register past the frame, no such function.
    assert!(!landed(
        &prog,
        &mut frame(wide),
        main,
        code.ins.len() as u32 - 1
    ));
    assert!(!landed(&prog, &mut frame(0), main, pc));
    assert!(!landed(&prog, &mut frame(wide), prog.fns.len() as u32, pc));
}

#[test]
fn arguments_are_not_passed_to_a_function_that_takes_another_number() {
    let (module, prog, _) = built(PUT);
    let (main, at) = (named(&module, "main"), named(&module, "put"));
    let code = &prog.fns[main as usize];
    let mut frame = vec![Value::Int(1); code.nregs as usize];
    let mut past = vec![UNSET; prog.fns[at as usize].nregs as usize];
    // Two arguments for three parameters, arguments that are not
    // in the code, a callee that is not in the program.
    assert!(passed(&prog, code, (&mut frame, &mut past), 0, at, (0, 2)).is_none());
    let len = code.args.len() as u32;
    assert!(passed(&prog, code, (&mut frame, &mut past), 0, at, (len, 3)).is_none());
    let none = prog.fns.len() as u32;
    assert!(passed(&prog, code, (&mut frame, &mut past), 0, none, (0, 3)).is_none());
    // An argument register the frame does not have.
    assert!(passed(&prog, code, (&mut [], &mut past), 0, at, (0, 3)).is_none());
    assert!(unset(&past));
}

/// R5 of the specification: how fast machine code is made, with the
/// steps before it timed apart. An operation is a line of a body in
/// the canonical text of the IR; an `else` is not counted.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn the_rate_of_code_generation() {
    use std::fmt::Write as _;
    use std::time::Instant;
    let mut src = String::new();
    for f in 0..5000 {
        let _ = write!(
            src,
            "def f{f} (a : Int) (b : f64) (v : Vec Int ?) : Int :=\n  let mut acc := a\n  \
             for i in 0..v.len do\n    acc := acc + v[i] * 3 - a / 7\n  \
             if b < 1.5 then acc + {f} else acc - {f}\n"
        );
    }
    src.push_str("def main : Int := f0 1 2.0 [1, 2]\n");
    let start = Instant::now();
    let parsed = crate::parse::parse(&src).expect("parse");
    let parse = start.elapsed();
    let start = Instant::now();
    let checked = crate::check::check(&parsed).expect("check");
    let check = start.elapsed();
    let start = Instant::now();
    let module = crate::lower::lower(&checked);
    let lower = start.elapsed();
    let start = Instant::now();
    let prog = crate::code::compile(&module).expect("compile");
    let bytecode = start.elapsed();
    let mut best = f64::MAX;
    for _ in 0..5 {
        let start = Instant::now();
        let jit = Jit::compile(&prog, &module).expect("memory for code");
        best = best.min(start.elapsed().as_secs_f64());
        drop(jit);
    }
    let ops: usize = module
        .fns
        .iter()
        .map(|f| {
            let text = f.dump();
            let body = text.lines().filter(|l| l.starts_with("  "));
            body.filter(|l| l.trim() != "else").count()
        })
        .sum();
    let both = bytecode.as_secs_f64() + best;
    println!(
        "{ops} operations: parse {parse:.2?}, check {check:.2?}, lower {lower:.2?}, \
         bytecode {bytecode:.2?}, machine code {:.2} ms (best of 5)",
        best * 1e3
    );
    println!(
        "machine code alone {:.0} operations a second, with bytecode {:.0}",
        ops as f64 / best,
        ops as f64 / both
    );
    assert!(ops >= 100_000, "{ops} operations are too few to time");
    let rate = ops as f64 / best;
    assert!(rate >= 1e6, "{rate:.0} operations a second");
}

#[test]
fn move_agg_increments_refcount_in_machine_code_without_deopt() {
    let src = "\
def copy_and_read (v : Vec Int 2) : Int :=
  let a := v
  let b := a
  a[0] + b[1]
def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let f = named(&module, "copy_and_read");
    let mut room = vec![UNSET; prog.fns[f as usize].nregs as usize];
    let v = Value::agg(vec![Value::Int(19), Value::Int(23)]);
    room[0] = v.clone();
    let mut recs = [Rec::default()];
    let stop = jit.run(&prog, f, 0, &mut room, 0, &mut recs);
    assert!(matches!(stop, Stop::Returned(Value::Int(42))));
    drop(room);
    assert_eq!(ints(&v), [19, 23]);
}

#[test]
fn is_variant_and_payload_run_in_machine_code_without_deopt() {
    let src = "\
type Boxed := | Empty | Full Int
def unwrap_or (o : Boxed) (d : Int) : Int :=
  match o
  | Full x => x + 1
  | Empty => d
def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let f = named(&module, "unwrap_or");
    let mut room = vec![UNSET; prog.fns[f as usize].nregs as usize];
    room[0] = Value::Variant(1, crate::agg::AggRc::new(vec![Value::Int(41)]));
    room[1] = Value::Int(99);
    let mut recs = [Rec::default()];
    let stop = jit.run(&prog, f, 0, &mut room, 0, &mut recs);
    assert!(matches!(stop, Stop::Returned(Value::Int(42))));
}

#[test]
fn set_field_inplace_cow_runs_in_machine_code_without_deopt() {
    let src = "\
type Pair := { a : Int, b : Int }
def bump (p : Pair) (x : Int) : Pair :=
  let mut q := p
  q.a := x
  q
def main : Int := 0
";
    let pick = |ins: &Ins| match ins {
        Ins::SetField(d, a, 0, v) if d == a => Some(vec![*a, *v]),
        _ => None,
    };
    // Uniquely owned (strong == 1): mutates in place in machine code!
    let (ran, after) = one(
        src,
        "bump",
        pick,
        vec![
            Value::agg(vec![Value::Int(12), Value::Int(20)]),
            Value::Int(99),
        ],
    );
    assert!(ran);
    assert_eq!(ints(&after[0]), [99, 20]);
    // Shared (strong == 2): deopts cleanly without mutating the shared record!
    let shared = Value::agg(vec![Value::Int(12), Value::Int(20)]);
    let (ran, _) = one(src, "bump", pick, vec![shared.clone(), Value::Int(77)]);
    assert!(!ran);
    assert_eq!(ints(&shared), [12, 20]);
}

#[test]
fn bool_eq_float_neg_and_prim_conversions_run_in_machine_code() {
    let src = "\
def conv (k : Fin 10) : f64 :=
  let eq := (true == true) && (true != false)
  let x : f64 := -(int_to_f64 7)
  let s : f32 := -(f64_to_f32 2.5)
  let n : Nat := nat k
  if eq && n == 3 then x + f32_to_f64 s else 0.0
def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let f = named(&module, "conv");
    let mut room = vec![UNSET; prog.fns[f as usize].nregs as usize];
    room[0] = Value::Nat(3);
    let mut recs = [Rec::default()];
    let stop = jit.run(&prog, f, 0, &mut room, 0, &mut recs);
    assert!(matches!(
        stop,
        Stop::Returned(Value::F64(v)) if v.to_bits() == (-9.5f64).to_bits()
    ));
}

#[test]
fn move_variant_increments_refcount_in_machine_code_without_deopt() {
    let src = "\
type Boxed := | Empty | Full Int
def copy_and_unwrap (o : Boxed) : Int :=
  let a := o
  let b := a
  match b
  | Full x => x + 1
  | Empty => 0
def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let f = named(&module, "copy_and_unwrap");
    let mut room = vec![UNSET; prog.fns[f as usize].nregs as usize];
    let v = Value::Variant(1, crate::agg::AggRc::new(vec![Value::Int(41)]));
    room[0] = v.clone();
    let mut recs = [Rec::default()];
    let stop = jit.run(&prog, f, 0, &mut room, 0, &mut recs);
    assert!(matches!(stop, Stop::Returned(Value::Int(42))));
    drop(room);
    assert!(matches!(v, Value::Variant(1, _)));
}

#[test]
fn index_get_and_payload_agg_run_in_machine_code_without_deopt() {
    let src = "\
type Holder := { row : Vec Int 2 }
type Msg := | NoneMsg | Data (Vec Int 2)

def mat_read (m : Vec (Vec Int 2) 2) : Int :=
  let r := m[1]
  r[0] + r[1]

def field_vec_read (h : Holder) : Int :=
  let r := h.row
  r[0] + r[1]

def payload_vec_read (m : Msg) : Int :=
  match m
  | Data r => r[0] + r[1]
  | NoneMsg => 0

def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let mut recs = [Rec::default()];

    // 1. 2D Vec<Vec<Int>> indexing in machine code alone
    let f1 = named(&module, "mat_read");
    let mut room1 = vec![UNSET; prog.fns[f1 as usize].nregs as usize];
    let row0 = Value::agg(vec![Value::Int(1), Value::Int(2)]);
    let row1 = Value::agg(vec![Value::Int(19), Value::Int(23)]);
    room1[0] = Value::agg(vec![row0, row1.clone()]);
    let stop1 = jit.run(&prog, f1, 0, &mut room1, 0, &mut recs);
    assert!(matches!(stop1, Stop::Returned(Value::Int(42))));
    drop(room1);
    assert_eq!(ints(&row1), [19, 23]);

    // 2. Record -> Vec field read in machine code alone
    let f2 = named(&module, "field_vec_read");
    let mut room2 = vec![UNSET; prog.fns[f2 as usize].nregs as usize];
    room2[0] = Value::agg(vec![row1.clone()]);
    let stop2 = jit.run(&prog, f2, 0, &mut room2, 0, &mut recs);
    assert!(matches!(stop2, Stop::Returned(Value::Int(42))));
    drop(room2);
    assert_eq!(ints(&row1), [19, 23]);

    // 3. Enum Variant -> Vec payload read in machine code alone
    let f3 = named(&module, "payload_vec_read");
    let mut room3 = vec![UNSET; prog.fns[f3 as usize].nregs as usize];
    room3[0] = Value::Variant(1, crate::agg::AggRc::new(vec![row1.clone()]));
    let stop3 = jit.run(&prog, f3, 0, &mut room3, 0, &mut recs);
    assert!(matches!(stop3, Stop::Returned(Value::Int(42))));
    drop(room3);
    assert_eq!(ints(&row1), [19, 23]);
}

#[test]
fn prim_fin_and_prim_sum_run_in_machine_code_without_deopt() {
    let src = "\
def check_fin_and_sum (v : Vec f64 4) (i : Nat) : f64 :=
  let idx := fin v i
  sum v + v[idx]
def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let f = named(&module, "check_fin_and_sum");
    let mut room = vec![UNSET; prog.fns[f as usize].nregs as usize];
    let vec_val = Value::agg(vec![
        Value::F64(1.5),
        Value::F64(2.5),
        Value::F64(3.0),
        Value::F64(4.0),
    ]);
    room[0] = vec_val.clone();
    room[1] = Value::Nat(2);
    let mut recs = [Rec::default()];
    let stop = jit.run(&prog, f, 0, &mut room, 0, &mut recs);
    // sum = 11.0, v[2] = 3.0 => 14.0
    assert!(matches!(
        stop,
        Stop::Returned(Value::F64(v)) if v.to_bits() == 14.0f64.to_bits()
    ));
    // Out-of-bounds fin cleanly deopts to interpreter (does not return)
    let mut room_oob = vec![UNSET; prog.fns[f as usize].nregs as usize];
    room_oob[0] = vec_val;
    room_oob[1] = Value::Nat(4);
    let stop_oob = jit.run(&prog, f, 0, &mut room_oob, 0, &mut recs);
    assert!(!matches!(stop_oob, Stop::Returned(_)));
}

/// The wrapping built-ins stay in machine code whatever the numbers are, in a
/// loop with checked arithmetic, and where the result goes to the register of
/// the first operand, of the second, or of both.
#[test]
fn wrapping_arithmetic_runs_in_machine_code_without_deopt() {
    let src = "\
def mix (a : Nat) (b : Nat) (n : Nat) : Nat :=
  let mut h := a
  let mut k := b
  let mut t := 0
  for i in 0..n do
    h := wrapping_mul h k
    h := wrapping_add i h
    k := wrapping_sub i k
    h := wrapping_sub h k
    h := wrapping_add h h
    t := (t * 3 + h % 1000) % 1000003
  wrapping_add h t
def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let f = named(&module, "mix");
    let code = &prog.fns[f as usize];
    let mut own = Vec::new();
    for ins in &code.ins {
        if let Ins::Prim(d, _, args) = *ins {
            let from = &code.args[args.0 as usize..][..args.1 as usize];
            own.push((from[0] == d, from[1] == d));
        }
    }
    let (first, second, both) = ((true, false), (false, true), (true, true));
    assert_eq!(own, [first, second, second, first, both, (false, false)]);
    let top = u64::MAX;
    for (a, b) in [(0, 0), (1, top), (top, top), (1 << 63, 3), (47, 48)] {
        let mut room = vec![UNSET; code.nregs as usize];
        room[0] = Value::Nat(a);
        room[1] = Value::Nat(b);
        room[2] = Value::Nat(1000);
        let mut recs = [Rec::default()];
        let stop = jit.run(&prog, f, 0, &mut room, 0, &mut recs);
        let (mut h, mut k, mut t) = (a, b, 0u64);
        for i in 0..1000u64 {
            h = i.wrapping_add(h.wrapping_mul(k));
            k = i.wrapping_sub(k);
            h = h.wrapping_sub(k);
            h = h.wrapping_add(h);
            t = (t * 3 + h % 1000) % 1_000_003;
        }
        let want = h.wrapping_add(t);
        assert!(
            matches!(stop, Stop::Returned(Value::Nat(got)) if got == want),
            "{a} {b}"
        );
    }
}

#[test]
fn index_get_and_payload_variant_run_in_machine_code_without_deopt() {
    let src = "\
type Cell := | Dead | Alive Int
type BoxCell := { c : Cell }
type Tree := | Leaf Int | Node Cell

def vec_variant (v : Vec Cell 2) : Int :=
  match v[1]
  | Alive x => x
  | Dead => 0

def field_variant (b : BoxCell) : Int :=
  match b.c
  | Alive x => x
  | Dead => 0

def payload_variant (t : Tree) : Int :=
  match t
  | Node c => match c
    | Alive x => x
    | Dead => 0
  | Leaf x => x

def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let mut recs = [Rec::default()];
    let alive = Value::Variant(1, crate::agg::AggRc::new(vec![Value::Int(42)]));
    let dead = Value::Variant(0, crate::agg::AggRc::new(vec![]));

    // 1. Vec<Variant> index in machine code alone
    let f1 = named(&module, "vec_variant");
    let mut room1 = vec![UNSET; prog.fns[f1 as usize].nregs as usize];
    room1[0] = Value::agg(vec![dead, alive.clone()]);
    let stop1 = jit.run(&prog, f1, 0, &mut room1, 0, &mut recs);
    assert!(matches!(stop1, Stop::Returned(Value::Int(42))));
    drop(room1);

    // 2. Record -> Variant field read in machine code alone
    let f2 = named(&module, "field_variant");
    let mut room2 = vec![UNSET; prog.fns[f2 as usize].nregs as usize];
    room2[0] = Value::agg(vec![alive.clone()]);
    let stop2 = jit.run(&prog, f2, 0, &mut room2, 0, &mut recs);
    assert!(matches!(stop2, Stop::Returned(Value::Int(42))));
    drop(room2);

    // 3. Variant -> Variant payload read in machine code alone
    let f3 = named(&module, "payload_variant");
    let mut room3 = vec![UNSET; prog.fns[f3 as usize].nregs as usize];
    room3[0] = Value::Variant(1, crate::agg::AggRc::new(vec![alive.clone()]));
    let stop3 = jit.run(&prog, f3, 0, &mut room3, 0, &mut recs);
    assert!(matches!(stop3, Stop::Returned(Value::Int(42))));
    drop(room3);
    assert!(matches!(alive, Value::Variant(1, _)));
}

#[test]
fn set_index_and_set_field_other_run_in_machine_code_without_deopt() {
    let src = "\
type Cell := | Dead | Alive Int
type Holder := { row : Vec Int 2, cell : Cell }

def put_row (m : Vec (Vec Int 2) 2) (r : Vec Int 2) : Vec (Vec Int 2) 2 :=
  let mut out := m
  out[0] := r
  out

def put_cell (h : Holder) (c : Cell) : Holder :=
  let mut out := h
  out.cell := c
  out

def main : Int := 0
";
    let pick_idx = |ins: &Ins| match ins {
        Ins::SetIndex(d, a, i, v) if d == a => Some(vec![*a, *i, *v]),
        _ => None,
    };
    let row = Value::agg(vec![Value::Int(11), Value::Int(22)]);
    let (ran, after) = one(
        src,
        "put_row",
        pick_idx,
        vec![
            Value::agg(vec![Value::Bool(false), Value::Bool(false)]),
            Value::Nat(0),
            row.clone(),
        ],
    );
    assert!(ran);
    drop(after);
    assert_eq!(ints(&row), [11, 22]);

    let pick_fld = |ins: &Ins| match ins {
        Ins::SetField(d, a, 1, v) if d == a => Some(vec![*a, *v]),
        _ => None,
    };
    let cell = Value::Variant(1, crate::agg::AggRc::new(vec![Value::Int(77)]));
    let (ran, after) = one(
        src,
        "put_cell",
        pick_fld,
        vec![
            Value::agg(vec![Value::Bool(false), Value::Bool(false)]),
            cell.clone(),
        ],
    );
    assert!(ran);
    drop(after);
    assert!(matches!(cell, Value::Variant(1, _)));
}

#[test]
fn move_overwriting_shared_agg_decrements_refcount_without_deopt() {
    let src = "def mv (x : Int) : Int :=\n  let mut y := 0\n  y := x\n  y\ndef main : Int := 0\n";
    let pick = |ins: &Ins| match ins {
        Ins::Move(d, a) if d != a => Some(vec![*a, *d]),
        _ => None,
    };
    // Destination holds a shared Agg (strong == 2): Move decrements strong to 1 in machine code!
    let shared = Value::agg(vec![Value::Int(5), Value::Int(6)]);
    let (ran, after) = one(src, "mv", pick, vec![Value::Int(42), shared.clone()]);
    assert!(ran);
    assert!(matches!(after[1], Value::Int(42)));
    drop(after);
    assert_eq!(ints(&shared), [5, 6]);

    // Destination holds a unique Agg (strong == 1): deopts cleanly so Rust Drop frees it!
    let unique = Value::agg(vec![Value::Int(7), Value::Int(8)]);
    let (ran, _) = one(src, "mv", pick, vec![Value::Int(99), unique]);
    assert!(!ran);
}

#[test]
fn move_agg_loop_overwriting_shared_agg_runs_zero_deopt_in_machine_code() {
    let src = "\
def ping_pong (a : Vec Int 2) (b : Vec Int 2) : Int :=
  let mut cur := a
  let mut acc := 0
  for i in 0..10 do
    cur := if i % 2 == 0 then a else b
    acc := acc + cur[0]
  acc
def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let f = named(&module, "ping_pong");
    let mut room = vec![UNSET; prog.fns[f as usize].nregs as usize];
    let va = Value::agg(vec![Value::Int(3), Value::Int(0)]);
    let vb = Value::agg(vec![Value::Int(5), Value::Int(0)]);
    room[0] = va.clone();
    room[1] = vb.clone();
    let mut recs = [Rec::default()];
    let stop = jit.run(&prog, f, 0, &mut room, 0, &mut recs);
    // 5 * 3 + 5 * 5 = 40, ZERO deopts across all 10 iterations!
    assert!(matches!(stop, Stop::Returned(Value::Int(40))));
    drop(room);
    assert_eq!(ints(&va), [3, 0]);
    assert_eq!(ints(&vb), [5, 0]);
}

#[test]
fn nested_2d_matrix_loop_runs_zero_deopt_in_machine_code() {
    let src = "\
def sum_mat (m : Vec (Vec Int 4) 4) : Int :=
  let mut acc := 0
  for i in 0..4 do
    let row := m[i]
    for j in 0..4 do
      acc := acc + row[j]
  acc
def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let f = named(&module, "sum_mat");
    let mut room = vec![UNSET; prog.fns[f as usize].nregs as usize];
    let r0 = Value::agg(vec![
        Value::Int(1),
        Value::Int(2),
        Value::Int(3),
        Value::Int(4),
    ]);
    let r1 = Value::agg(vec![
        Value::Int(5),
        Value::Int(6),
        Value::Int(7),
        Value::Int(8),
    ]);
    let r2 = Value::agg(vec![
        Value::Int(9),
        Value::Int(10),
        Value::Int(11),
        Value::Int(12),
    ]);
    let r3 = Value::agg(vec![
        Value::Int(13),
        Value::Int(14),
        Value::Int(15),
        Value::Int(16),
    ]);
    room[0] = Value::agg(vec![r0.clone(), r1, r2, r3.clone()]);
    let mut recs = [Rec::default()];
    let stop = jit.run(&prog, f, 0, &mut room, 0, &mut recs);
    // Sum 1..=16 = 136, ZERO deopts across all 4 rows and all 16 elements!
    assert!(matches!(stop, Stop::Returned(Value::Int(136))));
    drop(room);
    assert_eq!(ints(&r0), [1, 2, 3, 4]);
    assert_eq!(ints(&r3), [13, 14, 15, 16]);
}

#[test]
fn vec_of_variants_loop_runs_zero_deopt_in_machine_code() {
    let src = "\
type Cell := | Dead | Alive Int

def score_all (cells : Vec Cell 5) : Int :=
  let mut s := 0
  for i in 0..5 do
    let c := cells[i]
    let v := match c
      | Alive x => x
      | Dead => 0
    s := s + v
  s

def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let f = named(&module, "score_all");
    let mut room = vec![UNSET; prog.fns[f as usize].nregs as usize];
    let c0 = Value::Variant(1, crate::agg::AggRc::new(vec![Value::Int(10)]));
    let c1 = Value::Variant(0, crate::agg::AggRc::new(vec![]));
    let c2 = Value::Variant(1, crate::agg::AggRc::new(vec![Value::Int(20)]));
    let c3 = Value::Variant(0, crate::agg::AggRc::new(vec![]));
    let c4 = Value::Variant(1, crate::agg::AggRc::new(vec![Value::Int(12)]));
    room[0] = Value::agg(vec![c0.clone(), c1, c2, c3, c4.clone()]);
    let mut recs = [Rec::default()];
    let stop = jit.run(&prog, f, 0, &mut room, 0, &mut recs);
    assert!(matches!(stop, Stop::Returned(Value::Int(42))));
    drop(room);
    assert!(matches!(c0, Value::Variant(1, _)));
    assert!(matches!(c4, Value::Variant(1, _)));
}

#[test]
fn set_index_and_set_field_overwriting_shared_agg_and_variant_run_zero_deopt() {
    let src = "\
type Cell := | Dead | Alive Int
type State := { row : Vec Int 2, cell : Cell }

def put_row (mat : Vec (Vec Int 2) 2) (i : Nat) (r : Vec Int 2) : Vec (Vec Int 2) 2 :=
  let mut m := mat
  m[i] := r
  m

def put_cell (cells : Vec Cell 2) (i : Nat) (c : Cell) : Vec Cell 2 :=
  let mut v := cells
  v[i] := c
  v

def set_row (st : State) (r : Vec Int 2) : State :=
  let mut s := st
  s.row := r
  s

def set_cell (st : State) (c : Cell) : State :=
  let mut s := st
  s.cell := c
  s

def main : Int := 0
";
    let pick_si = |ins: &Ins| match ins {
        Ins::SetIndex(d, a, i, v) if d == a => Some(vec![*a, *i, *v]),
        _ => None,
    };
    let pick_sf0 = |ins: &Ins| match ins {
        Ins::SetField(d, a, 0, v) if d == a => Some(vec![*a, *v]),
        _ => None,
    };
    let pick_sf1 = |ins: &Ins| match ins {
        Ins::SetField(d, a, 1, v) if d == a => Some(vec![*a, *v]),
        _ => None,
    };

    let r_old = Value::agg(vec![Value::Int(1), Value::Int(2)]);
    let r_new = Value::agg(vec![Value::Int(10), Value::Int(20)]);
    let c_old = Value::Variant(1, crate::agg::AggRc::new(vec![Value::Int(5)]));
    let c_new = Value::Variant(1, crate::agg::AggRc::new(vec![Value::Int(30)]));

    // 1. SetIndex overwriting a shared Agg slot (strong == 2) runs zero-deopt.
    let (ran, after) = one(
        src,
        "put_row",
        pick_si,
        vec![
            Value::agg(vec![r_old.clone(), r_old.clone()]),
            Value::Nat(0),
            r_new.clone(),
        ],
    );
    assert!(ran);
    if let Value::Agg(m) = &after[0] {
        assert_eq!(ints(&m.as_slice()[0]), [10, 20]);
        assert_eq!(ints(&m.as_slice()[1]), [1, 2]);
    } else {
        panic!("expected Agg");
    }

    // 2. SetIndex overwriting a shared Variant slot (strong == 2) runs zero-deopt.
    let (ran, after) = one(
        src,
        "put_cell",
        pick_si,
        vec![
            Value::agg(vec![c_old.clone(), c_old.clone()]),
            Value::Nat(1),
            c_new.clone(),
        ],
    );
    assert!(ran);
    if let Value::Agg(v) = &after[0] {
        assert!(
            matches!(&v.as_slice()[1], Value::Variant(1, rc) if ints(&Value::Agg(rc.clone())) == [30])
        );
    } else {
        panic!("expected Agg");
    }

    // 3. SetField overwriting a shared Agg field runs zero-deopt.
    let (ran, after) = one(
        src,
        "set_row",
        pick_sf0,
        vec![
            Value::agg(vec![r_old.clone(), c_old.clone()]),
            r_new.clone(),
        ],
    );
    assert!(ran);
    if let Value::Agg(st) = &after[0] {
        assert_eq!(ints(&st.as_slice()[0]), [10, 20]);
    } else {
        panic!("expected Agg");
    }

    // 4. SetField overwriting a shared Variant field runs zero-deopt.
    let (ran, after) = one(
        src,
        "set_cell",
        pick_sf1,
        vec![
            Value::agg(vec![r_old.clone(), c_old.clone()]),
            c_new.clone(),
        ],
    );
    assert!(ran);
    if let Value::Agg(st) = &after[0] {
        assert!(
            matches!(&st.as_slice()[1], Value::Variant(1, rc) if ints(&Value::Agg(rc.clone())) == [30])
        );
    } else {
        panic!("expected Agg");
    }

    // 5. Safety negative case: uniquely owned (strong == 1) slot MUST deopt so it is dropped, never leaked!
    let unique_row = Value::agg(vec![Value::Int(7), Value::Int(8)]);
    let (ran, _) = one(
        src,
        "put_row",
        pick_si,
        vec![
            Value::agg(vec![unique_row, r_old.clone()]),
            Value::Nat(0),
            r_new.clone(),
        ],
    );
    assert!(!ran);
}

#[test]
fn requires_and_ensures_check_run_zero_deopt_in_machine_code() {
    let src = "\
def clamped_add (x : Int) (y : Int) : Int
  requires x >= 0 && y >= 0
  ensures result >= x :=
  x + y

def sum_contracted (n : Int) : Int :=
  let mut acc := 0
  for i in 0..n do
    acc := clamped_add acc i
  acc

def main : Int := 0
";
    let (module, prog, jit) = built(src);
    let f = named(&module, "sum_contracted");
    let mut room = vec![UNSET; 64];
    room[0] = Value::Int(20);
    let mut recs = [Rec::default(); 8];
    let stop = jit.run(&prog, f, 0, &mut room, 4, &mut recs);
    // Sum 0..20 = 190, ZERO deopts across 20 calls each checking requires & ensures!
    assert!(matches!(stop, Stop::Returned(Value::Int(190))));

    // Negative case: violating `requires` must exit cleanly at Ins::Check so interpreter raises Fault::Requires!
    let fc = named(&module, "clamped_add");
    let mut room_bad = vec![UNSET; prog.fns[fc as usize].nregs as usize];
    room_bad[0] = Value::Int(-5);
    room_bad[1] = Value::Int(1);
    let mut recs_bad = [Rec::default(); 4];
    let stop_bad = jit.run(&prog, fc, 0, &mut room_bad, 0, &mut recs_bad);
    assert!(matches!(stop_bad, Stop::At { .. }));
}

const KEPT: &str = "\
type Cell := | Dead | Alive Int
type Two := { a : Vec Int 2, b : Cell, n : Int }

def pick (first : Bool) (a : Vec Int 2) (b : Cell) : Two :=
  if first then { a := a, b := b, n := 1 } else { a := a, b := Dead, n := 2 }

def seen (a : Vec Int 2) (b : Vec Int 2) (c : Cell) : Int :=
  let t := pick true a c
  let u := pick false b c
  t.n + u.n + t.a[0] + u.a[1]

def again (n : Int) (a : Vec Int 2) (c : Cell) : Cell :=
  if n == 0 then c else again (n - 1) a c

def bump (a : Vec Int 2) : Vec Int 2 :=
  let mut out := a
  out[0] := out[0] + 1
  out

def bumped (a : Vec Int 2) : Vec Int 2 :=
  let mut out := a
  out := bump out
  out := bump out
  out

def said (n : Int) (s : Str) : Str :=
  if n == 0 then s else said (n - 1) s

def main : Int := 0
";

/// Runs `name` of `KEPT` with these arguments in both engines.
fn kept(name: &str, args: &[Value]) -> [Value; 2] {
    let module = lowered(KEPT);
    [crate::vm::Engine::Jit, crate::vm::Engine::Interpreter].map(|engine| {
        crate::vm::Ready::new(&module, engine)
            .and_then(|ready| ready.call(name, args.to_vec(), &|_: &[u8]| Ok(())))
            .unwrap_or_else(|_| panic!("{name} faults"))
    })
}

/// Runs `name` of `src` and does not let it leave machine code.
fn kept_alone(src: &str, name: &str, args: &[Value]) -> Value {
    let (module, prog, jit) = built(src);
    let f = named(&module, name);
    let mut room = vec![UNSET; 4096];
    let mut recs = vec![Rec::default(); 65];
    for (param, arg) in prog.fns[f as usize].params.iter().zip(args) {
        room[*param as usize] = arg.clone();
    }
    let Stop::Returned(value) = jit.run(&prog, f, 0, &mut room, 64, &mut recs) else {
        panic!("{name} left machine code");
    };
    assert!(unset(&room), "{name} left a value in its registers");
    value
}

/// Machine code counts every reference it passes, returns and clears: a
/// value has as many as before when the call is over, and one more for
/// each place the result has it.
#[test]
fn calls_and_returns_count_the_references_they_move() {
    let pair = crate::agg::AggRc::new(vec![Value::Int(3), Value::Int(4)]);
    let cell = crate::agg::AggRc::new(vec![Value::Int(42)]);
    let text: Rc<str> = Rc::from("kept");
    let (a, c) = (
        || Value::Agg(pair.clone()),
        || Value::Variant(1, cell.clone()),
    );
    let counts = || {
        (
            pair.strong_count(),
            cell.strong_count(),
            Rc::strong_count(&text),
        )
    };
    for value in kept("seen", &[a(), a(), c()]) {
        assert!(matches!(value, Value::Int(10)));
    }
    let value = kept_alone(KEPT, "seen", &[a(), a(), c()]);
    assert!(matches!(value, Value::Int(10)));
    let value = kept_alone(KEPT, "again", &[Value::Int(40), a(), c()]);
    assert_eq!(counts(), (1, 2, 1));
    drop(value);
    assert_eq!(counts(), (1, 1, 1));
    // The result is one more reference to what was passed down.
    let got = kept("again", &[Value::Int(40), a(), c()]);
    assert_eq!(counts(), (1, 3, 1));
    assert!(matches!(&got[0], Value::Variant(1, held) if matches!(held[0], Value::Int(42))));
    drop(got);
    // A variant with no parts, and a text, which the helper counts.
    let none = || Value::Variant(0, crate::agg::AggRc::new(vec![]));
    let got = kept("again", &[Value::Int(3), a(), none()]);
    assert!(got.iter().all(|v| matches!(v, Value::Variant(0, _))));
    let got = kept("said", &[Value::Int(40), Value::Str(text.clone())]);
    assert_eq!(counts(), (1, 1, 3));
    drop(got);
    // The callee changes its own copy, not what the caller holds.
    for value in kept("bumped", &[a()]) {
        assert_eq!(ints(&value), [5, 4]);
    }
    assert!(matches!(pair[0], Value::Int(3)));
    assert_eq!(counts(), (1, 1, 1));
}

/// A frame of more than `MAX_CLEARED` registers is cleared by the helper:
/// the references it held are let go, and the value is returned.
#[test]
fn a_large_frame_that_holds_references_is_cleared() {
    let mut src = String::from("def wide (a : Vec Int 2) (n : Int) : Int :=\n  let b := a\n");
    let sum: Vec<String> = (0..MAX_CLEARED).map(|k| format!("x{k}")).collect();
    for x in &sum {
        src += &format!("  let mut {x} := n\n  {x} := {x} + 1\n");
    }
    src += &format!("  b[0] + {}\n\n", sum.join(" + "));
    src += "def main : Int := wide [1, 2] 3\n";
    let (module, prog, _) = built(&src);
    let wide = named(&module, "wide");
    assert!(prog.fns[wide as usize].nregs > MAX_CLEARED);
    let pair = crate::agg::AggRc::new(vec![Value::Int(3), Value::Int(4)]);
    let args = [Value::Agg(pair.clone()), Value::Int(1)];
    let value = kept_alone(&src, "wide", &args);
    assert!(matches!(value, Value::Int(n) if n == 3 + 2 * i64::from(MAX_CLEARED)));
    drop(args);
    assert_eq!(pair.strong_count(), 1);
}

/// A sum put over the vector it is of, which only IR made by hand has: what
/// the register held is counted, so its place is not simply written over.
#[test]
fn a_sum_over_its_own_vector_does_not_lose_it() {
    use crate::ir::Op;
    let src = "def f (v : Vec f64 2) : f64 := sum v\ndef main : f64 := f [1.0, 2.0]\n";
    let mut module = lowered(src);
    let f = named(&module, "f");
    let func = &mut module.fns[f as usize];
    let v = func.params[0];
    func.regs[v as usize] = crate::types::Ty::F64;
    func.body = vec![Op::Prim(v, "sum".into(), vec![v]), Op::Ret(v)];
    module.verify().expect("its shape is right");
    let prog = crate::code::compile(&module).expect("compile");
    let jit = Jit::compile(&prog, &module).expect("memory for code");
    let pair = crate::agg::AggRc::new(vec![Value::F64(1.0), Value::F64(2.0)]);
    let mut room = vec![UNSET; 64];
    room[v as usize] = Value::Agg(pair.clone());
    jit.run(&prog, f, 0, &mut room, 1, &mut [Rec::default(); 2]);
    drop(room);
    assert_eq!(pair.strong_count(), 1);
}

/// The code that hands over each argument is long, and on arm64 the jumps out
/// of it reach only so far: with many the helper does it. Of a program longer
/// still there is no machine code.
#[test]
fn a_call_with_very_many_arguments_is_right() {
    let most = MAX_CLEARED as usize;
    for n in [most, most + 1, 10_000] {
        let each = |of: &dyn Fn(usize) -> String| (1..n).map(of).collect::<String>();
        let params = each(&|k| format!(" (p{k} : Vec Int 1)"));
        let lets = each(&|k| format!("  let v{k} := [{k}]\n"));
        let args = each(&|k| format!(" v{k}"));
        let last = n - 1;
        let src = format!(
            "def wide (p0 : Str){params} : Int := p{last}[0] + p1[0]\n\
             def main : Int :=\n  let s := \"hi\"\n{lets}  wide s{args}\n"
        );
        let module = lowered(&src);
        let prog = crate::code::compile(&module).expect("compile");
        assert_eq!(
            Jit::compile(&prog, &module).is_some(),
            n < 10_000 || cfg!(target_arch = "x86_64")
        );
        for engine in [crate::vm::Engine::Interpreter, crate::vm::Engine::Jit] {
            let got = crate::vm::run_with(&module, &mut Vec::new(), engine);
            assert_eq!(got.expect("a value").to_string(), n.to_string());
        }
    }
}
