//! Termination of `total` functions: which are proven to end, and the
//! reason given for each that is not.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::typed::Checked;

const TYPES: &str = "type L := | Nil | Cons Int L\n\
type T := | Leaf | Node T Int T\n\
type Rec := | R (Rec -> Int)\n\
type Box := {f : Int -> Int}\n";

fn checked(src: &str) -> Checked {
    let src = format!("{TYPES}{src}");
    let prog = parse(&src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    check(&prog).unwrap_or_else(|e| panic!("check: {e}\n{src}"))
}

/// Every `total` function of the program is proven.
fn proven(src: &str) {
    let c = checked(src);
    assert_eq!(c.fallbacks, Vec::new(), "{src}");
}

/// The functions not proven, each with its reason.
fn fallen(src: &str) -> Vec<(String, String)> {
    let c = checked(src);
    c.fallbacks.into_iter().map(|b| (b.func, b.msg)).collect()
}

/// The reason the one unproven function, `f`, is not proven.
fn why(src: &str) -> String {
    let all = fallen(src);
    assert_eq!(all.len(), 1, "{all:?}\n{src}");
    assert_eq!(all[0].0, "f", "{src}");
    let prefix = "`f` is not proven to end: ";
    assert!(all[0].1.starts_with(prefix), "{}", all[0].1);
    all[0].1[prefix.len()..].to_string()
}

#[test]
fn a_function_that_calls_nothing_is_proven() {
    proven("total def f (n : Int) : Int := n + 1");
    proven("total def f : Int := 42");
}

#[test]
fn a_function_not_marked_total_is_never_reported() {
    assert_eq!(fallen("def f (n : Nat) : Nat := f n"), Vec::new());
}

#[test]
fn recursion_on_a_smaller_number_is_proven() {
    proven(
        "total def f (n : Nat) : Nat :=\n  \
           match n\n  \
           | 0 => 1\n  \
           | k + 1 => n * f k",
    );
    proven(
        "total def f (n : Nat) : Nat :=\n  \
           match n\n  \
           | 0 => 0\n  \
           | 1 => 1\n  \
           | k + 2 => f k",
    );
}

#[test]
fn recursion_on_a_part_of_a_value_is_proven() {
    proven(
        "total def f (xs : L) : Int :=\n  \
           match xs\n  \
           | Nil => 0\n  \
           | Cons x rest => x + f rest",
    );
    proven(
        "total def f (t : T) : Int :=\n  \
           match t\n  \
           | Leaf => 0\n  \
           | Node l x r => f l + x + f r",
    );
}

#[test]
fn a_part_of_a_part_is_smaller() {
    proven(
        "total def f (xs : L) : Int :=\n  \
           match xs\n  \
           | Nil => 0\n  \
           | Cons x Nil => x\n  \
           | Cons x (Cons y rest) => x + y + f rest",
    );
    proven(
        "total def f (xs : L) : Int :=\n  \
           match xs\n  \
           | Nil => 0\n  \
           | Cons x rest =>\n    \
             match rest\n    \
             | Nil => x\n    \
             | Cons y more => f more",
    );
}

#[test]
fn a_name_for_a_smaller_value_is_smaller() {
    proven(
        "total def f (xs : L) : Int :=\n  \
           match xs\n  \
           | Nil => 0\n  \
           | Cons x rest =>\n    \
             let next := rest\n    \
             f next",
    );
}

#[test]
fn any_one_parameter_may_be_the_one_that_shrinks() {
    proven(
        "total def f (acc : Int) (xs : L) : Int :=\n  \
           match xs\n  \
           | Nil => acc\n  \
           | Cons x rest => f (acc + x) rest",
    );
}

#[test]
fn a_match_on_a_tuple_of_parameters_is_followed() {
    proven(
        "total def f (a : L) (b : L) : Int :=\n  \
           match (a, b)\n  \
           | (Cons x xs, Cons y ys) => x * y + f xs ys\n  \
           | _ => 0",
    );
}

#[test]
fn a_for_loop_and_built_ins_are_allowed() {
    proven(
        "total def f (n : Nat) : Int :=\n  \
           let mut acc := 0\n  \
           for i in 0..n do\n    \
             acc := acc + 1\n  \
           acc",
    );
    proven("total def f (xs : Vec f64 n) : f64 := sum (map (fun x => x * 2.0) xs)");
}

#[test]
fn a_call_to_a_proven_function_is_allowed_in_any_order() {
    proven(
        "total def f (n : Int) : Int := g n + 1\n\
         total def g (n : Int) : Int := h n\n\
         total def h (n : Int) : Int := n",
    );
}

#[test]
fn a_recursive_call_inside_a_fun_counts() {
    proven(
        "total def f (xs : L) : Int :=\n  \
           match xs\n  \
           | Nil => 0\n  \
           | Cons x rest =>\n    \
             let g := fun k => k + f rest\n    \
             g x",
    );
    assert_eq!(
        why("total def f (xs : L) : Int :=\n  \
               let g := fun k => f xs\n  \
               g 1"),
        "no parameter gets smaller at every call to itself"
    );
}

#[test]
fn a_while_loop_is_not_proven() {
    assert_eq!(
        why("total def f (n : Int) : Int :=\n  \
               let mut i := 0\n  \
               while i < n do\n    \
                 i := i + 1\n  \
               i"),
        "it has a `while` loop"
    );
}

#[test]
fn a_call_with_the_same_or_a_computed_argument_is_not_proven() {
    let none = "no parameter gets smaller at every call to itself";
    assert_eq!(why("total def f (n : Nat) : Nat := f n"), none);
    assert_eq!(
        why("total def f (n : Nat) : Nat := if n == 0 then 0 else f (n - 1)"),
        none
    );
    assert_eq!(
        why("total def f (xs : L) : Int :=\n  \
               match xs\n  \
               | Nil => 0\n  \
               | Cons x rest => f (Cons x rest)"),
        none
    );
}

#[test]
fn the_same_parameter_must_shrink_at_every_call() {
    assert_eq!(
        why("total def f (a : L) (b : L) : Int :=\n  \
               match (a, b)\n  \
               | (Cons x xs, Cons y ys) => f xs b + f a ys\n  \
               | _ => 0"),
        "no parameter gets smaller at every call to itself"
    );
}

#[test]
fn a_smaller_value_in_the_wrong_place_does_not_count() {
    assert_eq!(
        why("total def f (a : L) (b : L) : Int :=\n  \
               match a\n  \
               | Nil => 0\n  \
               | Cons x xs => f b xs"),
        "no parameter gets smaller at every call to itself"
    );
}

#[test]
fn a_name_that_hides_a_smaller_one_is_not_smaller() {
    let none = "no parameter gets smaller at every call to itself";
    assert_eq!(
        why("total def f (xs : L) : Int :=\n  \
               match xs\n  \
               | Nil => 0\n  \
               | Cons x rest =>\n    \
                 let rest := xs\n    \
                 f rest"),
        none
    );
    assert_eq!(
        why("total def f (xs : L) : Int :=\n  \
               match xs\n  \
               | Nil => 0\n  \
               | Cons x rest =>\n    \
                 let mut next := rest\n    \
                 next := xs\n    \
                 f next"),
        none
    );
    assert_eq!(
        why("total def f (xs : L) : Int :=\n  \
               match xs\n  \
               | Nil => 0\n  \
               | Cons x rest =>\n    \
                 let g := fun rest => f rest\n    \
                 g xs"),
        none
    );
}

#[test]
fn a_name_from_a_block_that_ended_is_gone() {
    // The inner `ys` is smaller than `xs`; the outer one is `xs` itself.
    assert_eq!(
        why("total def f (xs : L) : Int :=\n  \
               let ys := xs\n  \
               let n :=\n    \
                 match xs\n    \
                 | Nil => 0\n    \
                 | Cons x ys => x\n  \
               f ys"),
        "no parameter gets smaller at every call to itself"
    );
}

#[test]
fn a_function_defined_by_itself_is_not_proven() {
    assert_eq!(
        why("total def f : Int := f + 1"),
        "its value is defined by itself"
    );
}

#[test]
fn a_function_used_as_a_value_in_itself_is_not_proven() {
    let msg = "it uses itself as a value";
    assert_eq!(why("total def f (x : f64) : f64 := sum (map f [x])"), msg);
}

#[test]
fn a_call_to_a_function_not_marked_total_is_not_proven() {
    assert_eq!(
        fallen("def g (n : Int) : Int := n\ntotal def f (n : Int) : Int := g n"),
        vec![(
            "f".to_string(),
            "`f` is not proven to end: it uses `g`, which is not marked `total`".to_string()
        )]
    );
    assert_eq!(
        why("def g (n : Int) : Int := n\ntotal def f (xs : Vec Int n) : Vec Int n := map g xs"),
        "it uses `g`, which is not marked `total`"
    );
}

#[test]
fn functions_that_call_each_other_are_not_proven() {
    assert_eq!(
        fallen(
            "total def even (n : Nat) : Bool :=\n  \
               match n\n  \
               | 0 => true\n  \
               | k + 1 => odd k\n\
             total def odd (n : Nat) : Bool :=\n  \
               match n\n  \
               | 0 => false\n  \
               | k + 1 => even k"
        ),
        vec![
            (
                "even".to_string(),
                "`even` is not proven to end: it uses `odd`, which is not proven to end"
                    .to_string()
            ),
            (
                "odd".to_string(),
                "`odd` is not proven to end: it uses `even`, which is not proven to end"
                    .to_string()
            ),
        ]
    );
}

#[test]
fn a_caller_of_an_unproven_function_is_not_proven() {
    let all = fallen(
        "total def g (n : Nat) : Nat := g n\n\
         total def f (n : Nat) : Nat := g n",
    );
    assert_eq!(all.len(), 2);
    assert_eq!(
        all[1].1,
        "`f` is not proven to end: it uses `g`, which is not proven to end"
    );
}

#[test]
fn a_function_that_takes_a_function_is_not_proven() {
    let msg = "it takes a function, and a function from outside is not known to end";
    assert_eq!(
        why("total def f (g : Int -> Int) (n : Int) : Int := g n"),
        msg
    );
    assert_eq!(why("total def f (b : Box) : Int := 1"), msg);
    assert_eq!(why("total def f (r : Rec) : Int := 1"), msg);
    assert_eq!(why("total def f (o : Option (Int -> Int)) : Int := 1"), msg);
    assert_eq!(
        why("total def f (v : Vec (Int, Int -> Int) ?) : Int := 1"),
        msg
    );
}

#[test]
fn a_function_given_to_itself_through_a_type_is_not_proven() {
    let msg = "it calls a function value that takes a function";
    // `w (R w)` runs for ever.
    assert_eq!(
        why("total def f : Int :=\n  \
               let w : Rec -> Int := fun r =>\n    \
                 match r\n    \
                 | R g => g r\n  \
               w (R w)"),
        msg
    );
    assert_eq!(
        why("total def f : Vec Int 1 :=\n  \
               let w : Rec -> Int := fun r => 1\n  \
               map w [R w]"),
        msg
    );
}

#[test]
fn a_contract_is_held_to_the_same_rules() {
    assert_eq!(
        why("def g (n : Int) : Bool := true\n\
             total def f (n : Int) : Int requires g n := n"),
        "it uses `g`, which is not marked `total`"
    );
    assert_eq!(
        why("total def f (n : Nat) : Nat ensures f n == result := n"),
        "no parameter gets smaller at every call to itself"
    );
}

#[test]
fn the_ir_marks_only_a_proven_function_total() {
    let c = checked(
        "total def good (n : Int) : Int := n\n\
         total def bad (n : Int) : Int := bad n",
    );
    let dump = lower(&c).dump();
    assert!(dump.contains("\ntotal fn good(r0: Int) -> Int\n"), "{dump}");
    assert!(dump.contains("\nfn bad(r0: Int) -> Int\n"), "{dump}");
}

#[test]
fn a_declared_function_value_that_takes_a_function_is_not_called() {
    let c = checked(
        "total def z : Rec -> Int := fun r => 0\n\
         total def f : Int := z (R z)",
    );
    let all: Vec<_> = c.fallbacks.iter().map(|b| b.msg.as_str()).collect();
    let msg = "`f` is not proven to end: it calls a function value that takes a function";
    assert_eq!(all, vec![msg]);
}

#[test]
fn a_fun_that_names_the_variable_it_is_assigned_to_holds_the_old_value() {
    // `c x` calls the `fun` that `c` held before the assignment, so the
    // function ends, and it is proven. tests/suite/run.rs holds the rule that
    // a `fun` keeps the values from when it was made.
    let src = "total def f (n : Int) : Int :=\n  \
                 let mut c := fun x => 0\n  \
                 c := fun x => c x + 1\n  \
                 c n\n\
               def main : Int := f 5";
    proven(src);
    let module = lower(&checked(src));
    assert_eq!(
        ruchy::vm::run(&module).map_err(|e| e.to_string()),
        Ok("1".to_string())
    );
}
