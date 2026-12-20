
use super::*;

#[test]
fn only_the_whole_statement_of_an_index_allows_an_unchecked_access() {
    assert!(inside("(((0 : Int) <= v1) /\\ (v1 < v2))"));
    assert!(inside("(((0 : Int) <= (v1 + 1)) /\\ ((v1 + 1) < 4))"));
    assert!(inside(
        "(((0 : Int) <= ((v1 * (-3)) / 2 % 5)) /\\ (((v1 * (-3)) / 2 % 5) < (v2 - 1)))"
    ));
    for less in [
        "(v1 < v2)",
        "(((0 : Int) <= v1) /\\ (v1 <= v2))",
        "(((0 : Int) <= v1) /\\ (v3 < v2))",
        "(((0 : Int) <= v1) /\\ (v1 < v2)",
        "(((0 : Int) <= v1) \\/ (v1 < v2))",
        "(((0 : Int) <= v1) /\\ (v1 < v2) /\\ (0 < 1))",
        "(((0 : Int) <= v1) /\\ (v1 < v2) \\/ (v3 < 4))",
        "(((0 : Int) <= v1) /\\ (v1 < v2) <-> (v3 < 4))",
        "(((0 : Int) <= v1 < v2) /\\ (v1 < v2 < v3))",
        "(((0 : Int) <= v1) /\\ (v1 < v2 -> False))",
        "(((0 : Int) <= ) /\\ ( < v2))",
        "(((1 : Int) <= v1) /\\ (v1 < v2))",
        // The 0 without its type: Lean could read it as a natural number.
        "((0 <= v1) /\\ (v1 < v2))",
        "",
    ] {
        assert!(!inside(less), "{less}");
    }
}

#[test]
fn a_proof_is_one_that_rests_only_on_the_axioms_of_the_logic() {
    let printed = "'ob_0_0' depends on axioms: [propext, Classical.choice, Quot.sound]\n\
                       'ob_0_1' depends on axioms: [propext, sorryAx]\n\
                       x.lean:9:2: error: omega could not prove the goal\n\
                       'ob_0_2' does not depend on any axioms\n\
                       'ob_0_3' depends on axioms: [propext,\n Quot.sound]\n\
                       'ob_0_4' depends on axioms: [propext, mine]\n\
                       'ob_0_5' depends on axioms: [propext\n";
    let names: Vec<String> = proved(printed).into_iter().collect();
    assert_eq!(names, ["ob_0_0", "ob_0_2", "ob_0_3"]);
    assert!(proved("").is_empty());
    assert!(proved("'ob_0_0").is_empty());
}

#[test]
fn a_literal_is_written_with_its_type() {
    assert_eq!(lit(-3).text, "(-3 : Int)");
    assert_eq!(lit(3).text, "(3 : Int)");
    assert_eq!(
        within(&lit(1), -2, 2).text,
        "(((-2 : Int) <= (1 : Int)) /\\ ((1 : Int) <= (2 : Int)))"
    );
}
