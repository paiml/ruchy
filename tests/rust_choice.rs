//! An `if` that only chooses a number gives what the interpreter gives
//! where the Rust is written without a jump (`src/rust/choice.rs`).
//!
//! No place of these programs faults, so all checks are taken as proven,
//! without Lean. The Rust is built with its debug checks.

#[path = "common/emitted.rs"]
mod emitted;
use emitted::both;

/// `a - b` or 0, eight ways round and three with a number written out.
/// Nothing in `others` is one.
#[test]
fn a_difference_that_stops_at_0_is_one_step() {
    let src = include_str!("choice/cut.ruchy");
    for (name, proven) in [("cut", true), ("cut-checked", false)] {
        let (text, _) = both(name, src, proven);
        assert_eq!(text.matches("saturating_sub(r").count(), 11, "{text}");
        assert!(!text.contains("select_unpredictable"), "{text}");
    }
}

/// Both sides are done where neither can fault. With no proof that is so
/// for sides that hold numbers, or do arithmetic on floats.
#[test]
fn a_choice_on_data_is_made_without_a_jump() {
    let src = include_str!("choice/data.ruchy");
    for (name, proven, chosen) in [("data", true, 8), ("data-checked", false, 5)] {
        let (text, _) = both(name, src, proven);
        assert_eq!(
            text.matches("select_unpredictable(r").count(),
            chosen,
            "{text}"
        );
        assert!(!text.contains("saturating_sub"), "{text}");
    }
}
