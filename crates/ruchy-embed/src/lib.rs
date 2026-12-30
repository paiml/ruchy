//! Zero-dependency embedded Ruchy evaluator and typed host ABI.
//!
//! Designed for embedding total, effect-checked, fuel-bounded Ruchy scripts
//! directly inside Rust host tools without shelling out or depending on
//! external crates.

#![forbid(unsafe_code)]

mod effect;
mod eval;
mod syntax;
mod validate;
mod value;

pub use effect::EffectSet;
pub use eval::{Engine, FuelLimits};
pub use value::{FromRuchyValue, IntoRuchyValue, UnmeasuredReason, Value, Verdict};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn typed_roundtrip_via_host_abi() {
        let mut map = BTreeMap::new();
        map.insert("cpu".to_owned(), 8i64);
        map.insert("mem_gb".to_owned(), 64i64);

        let v_map = map.clone().into_ruchy_value();
        assert_eq!(BTreeMap::<String, i64>::from_ruchy_value(v_map), Ok(map));

        assert_eq!(i64::from_ruchy_value(42i64.into_ruchy_value()), Ok(42i64));
        assert_eq!(u64::from_ruchy_value(99u64.into_ruchy_value()), Ok(99u64));
        assert_eq!(f64::from_ruchy_value(3.5f64.into_ruchy_value()), Ok(3.5f64));
        assert_eq!(bool::from_ruchy_value(true.into_ruchy_value()), Ok(true));
        assert_eq!(
            String::from_ruchy_value("ok".into_ruchy_value()),
            Ok("ok".to_owned())
        );
        assert_eq!(
            Vec::<i64>::from_ruchy_value(vec![1i64, 2, 3].into_ruchy_value()),
            Ok(vec![1i64, 2, 3])
        );
        assert_eq!(
            Option::<String>::from_ruchy_value(Some("yes".to_owned()).into_ruchy_value()),
            Ok(Some("yes".to_owned()))
        );
        assert_eq!(
            Option::<String>::from_ruchy_value(None::<String>.into_ruchy_value()),
            Ok(None)
        );
        assert_eq!(
            Verdict::from_ruchy_value(Verdict::Pass.into_ruchy_value()),
            Ok(Verdict::Pass)
        );
        assert_eq!(
            Verdict::from_ruchy_value(Verdict::Fail("drift".to_owned()).into_ruchy_value()),
            Ok(Verdict::Fail("drift".to_owned()))
        );
        assert_eq!(<()>::from_ruchy_value(().into_ruchy_value()), Ok(()));
    }

    #[test]
    fn total_def_bounded_for_loop_and_verdict_pass() {
        let src = "\
total def sum_to (n : Int) : Int :=
  let mut acc := 0
  for i in 0..n do
    acc := acc + i
  acc

total def decide_budget (n : Int) : Verdict :=
  let total := sum_to(n)
  if total >= 10 then Pass else Fail(\"below threshold\")
";
        let engine = Engine::decide();
        let sum: i64 = engine
            .call_total(src, "sum_to", &[5i64.into_ruchy_value()])
            .expect("sum_to succeeds");
        assert_eq!(sum, 10);

        assert_eq!(
            engine.eval_verdict(src, "decide_budget", &[5i64.into_ruchy_value()]),
            Verdict::Pass
        );
        assert_eq!(
            engine.eval_verdict(src, "decide_budget", &[3i64.into_ruchy_value()]),
            Verdict::Fail("below threshold".to_owned())
        );
    }

    #[test]
    fn falsify_planted_while_loop_rejected_as_non_total() {
        let src = "\
total def spin (n : Int) : Int :=
  let mut i := 0
  while i < n do
    i := i + 1
  i
";
        let engine = Engine::decide();
        let err = engine
            .call_total::<i64>(src, "spin", &[10i64.into_ruchy_value()])
            .unwrap_err();
        assert!(
            matches!(err, UnmeasuredReason::NonTotalCall(_)),
            "expected NonTotalCall, got {err:?}"
        );
    }

    #[test]
    fn falsify_planted_direct_and_mutual_recursion_rejected_as_non_total() {
        let direct = "\
total def loop_rec (n : Int) : Int :=
  if n <= 0 then 0 else loop_rec(n - 1)
";
        let mutual = "\
total def a (n : Int) : Int :=
  if n <= 0 then 0 else b(n - 1)

total def b (n : Int) : Int :=
  if n <= 0 then 0 else a(n - 1)
";
        let engine = Engine::decide();
        assert!(matches!(
            engine.call_total::<i64>(direct, "loop_rec", &[5i64.into_ruchy_value()]),
            Err(UnmeasuredReason::NonTotalCall(_))
        ));
        assert!(matches!(
            engine.call_total::<i64>(mutual, "a", &[5i64.into_ruchy_value()]),
            Err(UnmeasuredReason::NonTotalCall(_))
        ));
    }

    #[test]
    fn falsify_non_total_entry_or_callee_rejected() {
        let src = "\
def helper (x : Int) : Int := x + 1

total def entry (x : Int) : Int := helper(x)
";
        let engine = Engine::decide();
        assert!(matches!(
            engine.call_total::<i64>(src, "helper", &[1i64.into_ruchy_value()]),
            Err(UnmeasuredReason::NonTotalCall(_))
        ));
        assert!(matches!(
            engine.call_total::<i64>(src, "entry", &[1i64.into_ruchy_value()]),
            Err(UnmeasuredReason::NonTotalCall(_))
        ));
    }

    #[test]
    fn falsify_huge_bounded_loop_hits_fuel_exhausted() {
        let src = "\
total def heavy (n : Int) : Int :=
  let mut acc := 0
  for i in 0..n do
    acc := acc + 1
  acc
";
        let engine = Engine::decide().with_limits(FuelLimits {
            max_steps: 200,
            ..FuelLimits::default()
        });
        assert_eq!(
            engine.call_total::<i64>(src, "heavy", &[1_000_000i64.into_ruchy_value()]),
            Err(UnmeasuredReason::FuelExhausted)
        );
    }

    #[test]
    fn falsify_memory_cap_hits_memory_limit_exceeded() {
        let src = "\
total def blow_mem (n : Int) : Str :=
  str_repeat(\"abcdefgh\", n)
";
        let engine = Engine::decide().with_limits(FuelLimits {
            max_memory_bytes: 1024,
            ..FuelLimits::default()
        });
        assert_eq!(
            engine.call_total::<String>(src, "blow_mem", &[10_000i64.into_ruchy_value()]),
            Err(UnmeasuredReason::MemoryLimitExceeded)
        );
    }

    #[test]
    fn falsify_output_cap_hits_output_limit_exceeded() {
        let src = "\
total def noisy (s : Str) : Unit :=
  print(s)
";
        let engine = Engine::new()
            .with_allowed_effects(EffectSet::IO)
            .with_limits(FuelLimits {
                max_output_bytes: 8,
                ..FuelLimits::default()
            });
        assert_eq!(
            engine.call_total::<()>(src, "noisy", &["0123456789abcdef".into_ruchy_value()]),
            Err(UnmeasuredReason::OutputLimitExceeded)
        );
    }

    #[test]
    fn falsify_effect_violation_rejected_per_slot() {
        let mut decide_engine = Engine::decide();
        decide_engine.register_host("file_exists", EffectSet::READ, |_| Ok(Value::Bool(true)));

        let read_script = "\
total def probe (p : Str) : Verdict :=
  if file_exists(p) then Pass else Fail(\"missing\")
";
        // `decide` slot is pure -> calling `read` host function fails closed with EffectViolation.
        assert!(matches!(
            decide_engine.call_total::<Verdict>(
                read_script,
                "probe",
                &["/etc/hosts".into_ruchy_value()]
            ),
            Err(UnmeasuredReason::EffectViolation(_))
        ));

        // `check` slot allows `read` -> succeeds, while `change` host function is still rejected.
        let mut check_engine = Engine::check();
        check_engine.register_host("file_exists", EffectSet::READ, |_| Ok(Value::Bool(true)));
        check_engine.register_host("remove_file_host", EffectSet::CHANGE, |_| Ok(Value::Unit));

        assert_eq!(
            check_engine.eval_verdict(read_script, "probe", &["/etc/hosts".into_ruchy_value()]),
            Verdict::Pass
        );

        let mutate_script = "\
total def bad_check (p : Str) : Verdict :=
  remove_file_host(p)
  Pass
";
        assert!(matches!(
            check_engine.eval_verdict(mutate_script, "bad_check", &["/tmp/x".into_ruchy_value()]),
            Verdict::Unmeasured(UnmeasuredReason::EffectViolation(_))
        ));
    }

    #[test]
    fn effect_set_u16_matches_nine_effects() {
        assert_eq!(std::mem::size_of::<EffectSet>(), std::mem::size_of::<u16>());
        assert!(!EffectSet::PURE.requires_result());
        assert!(!EffectSet::SHACL.requires_result());
        assert!(!EffectSet::COMPUTE.requires_result());
        assert!(EffectSet::READ.requires_result());
        assert!(EffectSet::CHANGE.requires_result());
        assert!(EffectSet::IO.requires_result());
        assert!(EffectSet::EXEC.requires_result());
        assert!(EffectSet::MCP.requires_result());
        assert!(EffectSet::LM.requires_result());
    }

    #[test]
    fn falsify_unclosed_paren_in_type_annotation_returns_parse_error() {
        let engine = Engine::decide();
        for bad in [
            "total def f : (",
            "total def f (x : (Int) : Int := x",
            "total def f : Int :=\n  let x : (Int := 1\n  x\n",
        ] {
            let err = engine.call_total::<i64>(bad, "f", &[]).unwrap_err();
            assert!(
                matches!(err, UnmeasuredReason::ParseError(_)),
                "expected ParseError for `{bad}`, got {err:?}"
            );
        }
    }

    #[test]
    fn falsify_deep_unary_pattern_loop_and_chain_rejected_without_overflow() {
        let engine = Engine::decide();

        let deep_unary = format!("total def f : Int := {}1\n", "-".repeat(200));
        assert!(matches!(
            engine.call_total::<i64>(&deep_unary, "f", &[]),
            Err(UnmeasuredReason::ParseError(_))
        ));

        let deep_pat = format!(
            "total def f (x : Int) : Int :=\n  match x\n    | {}0{} => 1\n    | _ => 0\n",
            "A(".repeat(200),
            ")".repeat(200)
        );
        assert!(matches!(
            engine.call_total::<i64>(&deep_pat, "f", &[0i64.into_ruchy_value()]),
            Err(UnmeasuredReason::ParseError(_))
        ));

        let deep_loops = format!(
            "total def f : Int :=\n  {}0\n",
            "for i in 0..1 do ".repeat(200)
        );
        assert!(matches!(
            engine.call_total::<i64>(&deep_loops, "f", &[]),
            Err(UnmeasuredReason::ParseError(_))
        ));

        let deep_chain = format!("total def f : Int := 1{}\n", " + 1".repeat(300));
        assert!(matches!(
            engine.call_total::<i64>(&deep_chain, "f", &[]),
            Err(UnmeasuredReason::ParseError(_))
        ));
    }

    #[test]
    fn falsify_clone_amplification_and_vec_push_caught_by_memory_limit() {
        let engine = Engine::decide().with_limits(FuelLimits {
            max_memory_bytes: 2048,
            ..FuelLimits::default()
        });

        let clone_amp = "\
total def amp : Vec :=
  let s := str_repeat(\"A\", 512)
  [s, s, s, s, s, s]
";
        assert_eq!(
            engine.call_total::<Value>(clone_amp, "amp", &[]),
            Err(UnmeasuredReason::MemoryLimitExceeded)
        );

        let push_amp = "\
total def grow : Vec :=
  let s := str_repeat(\"B\", 256)
  let mut xs := []
  for i in 0..16 do
    xs := vec_push(xs, s)
  xs
";
        assert_eq!(
            engine.call_total::<Value>(push_amp, "grow", &[]),
            Err(UnmeasuredReason::MemoryLimitExceeded)
        );

        let huge_src = format!("total def f : Int := 1 -- {}", "x".repeat(3000));
        assert_eq!(
            engine.call_total::<i64>(&huge_src, "f", &[]),
            Err(UnmeasuredReason::MemoryLimitExceeded)
        );
    }

    #[test]
    fn requires_and_ensures_contracts_enforced_and_purity_checked() {
        let src = "\
total def inc_pos (x : Int) : Int requires x > 0 ensures result > x :=
  x + 1

total def broken_ensures (x : Int) : Int ensures result > x :=
  x
";
        let engine = Engine::decide();
        assert_eq!(
            engine.call_total::<i64>(src, "inc_pos", &[5i64.into_ruchy_value()]),
            Ok(6)
        );
        assert!(matches!(
            engine.call_total::<i64>(src, "inc_pos", &[0i64.into_ruchy_value()]),
            Err(UnmeasuredReason::RuntimeError(_))
        ));
        assert!(matches!(
            engine.call_total::<i64>(src, "broken_ensures", &[5i64.into_ruchy_value()]),
            Err(UnmeasuredReason::RuntimeError(_))
        ));

        let mut check_engine = Engine::check();
        check_engine.register_host("probe_ok", EffectSet::READ, |_| Ok(Value::Bool(true)));
        let impure_contract = "\
total def bad (x : Int) : Int requires probe_ok() :=
  x
";
        assert!(matches!(
            check_engine.call_total::<i64>(impure_contract, "bad", &[1i64.into_ruchy_value()]),
            Err(UnmeasuredReason::EffectViolation(_))
        ));
    }

    #[test]
    fn nat_and_int_interoperability() {
        let src = "\
total def check_nat (n : Nat) : Verdict :=
  if n == 0 then Pass
  else if n > 0 && (n + 1) == 6 && min(n, 3) == 3 && (-n) == -5 then
    match n
      | 5 => Pass
      | _ => Fail(\"match mismatch\")
  else
    Fail(\"arithmetic mismatch\")
";
        let engine = Engine::decide();
        assert_eq!(
            engine.eval_verdict(src, "check_nat", &[0usize.into_ruchy_value()]),
            Verdict::Pass
        );
        assert_eq!(
            engine.eval_verdict(src, "check_nat", &[5u64.into_ruchy_value()]),
            Verdict::Pass
        );

        let nat_loop = "\
total def sum_nat (n : Nat) : Int :=
  let mut acc := 0
  for i in 0..n do
    acc := acc + i
  acc
";
        assert_eq!(
            engine.call_total::<i64>(nat_loop, "sum_nat", &[5u64.into_ruchy_value()]),
            Ok(10)
        );

        let huge_nat = (i64::MAX as u64 + 1).into_ruchy_value();
        let add_zero = "total def id (n : Nat) : Int := n + 0\n";
        assert_eq!(
            engine.call_total::<i64>(add_zero, "id", std::slice::from_ref(&huge_nat)),
            Err(UnmeasuredReason::RuntimeError(
                "integer overflow".to_owned()
            ))
        );
        assert!(matches!(
            engine.call_total::<i64>(nat_loop, "sum_nat", &[huge_nat]),
            Err(UnmeasuredReason::RuntimeError(ref msg)) if msg.contains("integer overflow")
        ));

        let rem_overflow = "total def f (a : Int) : Int := a % -1\n";
        assert_eq!(
            engine.call_total::<i64>(rem_overflow, "f", &[i64::MIN.into_ruchy_value()]),
            Err(UnmeasuredReason::RuntimeError(
                "integer overflow".to_owned()
            ))
        );
    }

    #[test]
    fn falsify_nested_parenthesized_chain_rejected_by_combined_depth() {
        let engine = Engine::decide();
        let nested_chains = format!(
            "total def f : Int := {}1{}\n",
            "(".repeat(20),
            format!("{})", " + 1".repeat(20)).repeat(20)
        );
        assert!(matches!(
            engine.call_total::<i64>(&nested_chains, "f", &[]),
            Err(UnmeasuredReason::ParseError(_))
        ));

        // Right-spine nested `if`/block chains must preserve caller chain_depth.
        let mut right_spine = String::from("total def f : Int :=\n");
        for lvl in 0..10 {
            let pad = "  ".repeat(lvl + 1);
            right_spine.push_str(&format!("{pad}1{} + (if true then\n", " + 1".repeat(30)));
        }
        right_spine.push_str(&format!("{}0\n", "  ".repeat(11)));
        for lvl in (0..10).rev() {
            let pad = "  ".repeat(lvl + 1);
            right_spine.push_str(&format!("{pad}else 0)\n"));
        }
        assert!(matches!(
            engine.call_total::<i64>(&right_spine, "f", &[]),
            Err(UnmeasuredReason::ParseError(_))
        ));

        // Left-spine nested `if`/block chains must propagate peak chain_depth out of blocks.
        let mut left_spine = String::from("total def f : Int :=\n");
        for lvl in 0..10 {
            let pad = "  ".repeat(lvl + 1);
            left_spine.push_str(&format!("{pad}(if true then\n"));
        }
        left_spine.push_str(&format!("{}1{}\n", "  ".repeat(11), " + 1".repeat(30)));
        for lvl in (0..10).rev() {
            let pad = "  ".repeat(lvl + 1);
            left_spine.push_str(&format!("{pad}else 0){}\n", " + 1".repeat(30)));
        }
        assert!(matches!(
            engine.call_total::<i64>(&left_spine, "f", &[]),
            Err(UnmeasuredReason::ParseError(_))
        ));
    }

    #[test]
    fn falsify_literal_amplification_and_bounded_format_io() {
        let engine = Engine::decide().with_limits(FuelLimits {
            max_memory_bytes: 2048,
            ..FuelLimits::default()
        });
        let lit_amp = format!(
            "total def lit : Str := \"{}\"\n\ntotal def boom : Vec := [lit(), lit(), lit(), lit(), lit()]\n",
            "A".repeat(600)
        );
        assert_eq!(
            engine.call_total::<Value>(&lit_amp, "boom", &[]),
            Err(UnmeasuredReason::MemoryLimitExceeded)
        );

        // `to_str(1e308)` formats to 309 bytes and must enforce exact memory cap.
        let float_engine = Engine::decide().with_limits(FuelLimits {
            max_memory_bytes: 256,
            ..FuelLimits::default()
        });
        let fmt_float = "total def f (x : F64) : Str := to_str(x)\n";
        assert_eq!(
            float_engine.call_total::<String>(fmt_float, "f", &[1e308_f64.into_ruchy_value()]),
            Err(UnmeasuredReason::MemoryLimitExceeded)
        );

        // `print([0, 0, 0, 0, 0])` formats to 15 bytes + newline (16 bytes) and must NOT false-positive.
        let io_engine = Engine::new()
            .with_allowed_effects(EffectSet::IO)
            .with_limits(FuelLimits {
                max_output_bytes: 32,
                ..FuelLimits::default()
            });
        let small_print = "total def p : Unit := print([0, 0, 0, 0, 0])\n";
        assert_eq!(io_engine.call_total::<()>(small_print, "p", &[]), Ok(()));
    }
}
