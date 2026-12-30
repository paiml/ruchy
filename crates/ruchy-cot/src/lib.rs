//! Zero-dependency schema-enforced structured chain-of-thought validator for Ruchy.
//!
//! Enforces strict target profile headers, validated kernel rewrite actions,
//! bounded `<thought>`/`<action>` turns, deterministic JSONL serialization, and
//! trajectory-level invariants (step budget, monotonic `done` termination, and
//! no duplicate consecutive actions).

#![forbid(unsafe_code)]

mod action;
mod error;
mod target;
mod trajectory;
mod turn;

pub use action::{
    is_valid_jam_factor, validate_ident, validate_kernel_name, RewriteAction, MAX_JAM_FACTOR,
    MIN_JAM_FACTOR,
};
pub use error::CotError;
pub use target::TargetProfile;
pub use trajectory::{CotTrajectory, DEFAULT_MAX_STEPS};
pub use turn::{parse_cot_turn, CotTurn, DEFAULT_MAX_THOUGHT_BYTES};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_profile_roundtrip_all_variants() {
        assert_eq!(TargetProfile::ALL.len(), 7);
        for &profile in TargetProfile::ALL {
            let text = profile.to_string();
            let parsed: TargetProfile = text.parse().expect("valid profile");
            assert_eq!(parsed, profile);

            let header = profile.format_header();
            let parsed_hdr = TargetProfile::parse_header(&header).expect("valid header");
            assert_eq!(parsed_hdr, profile);
        }
    }

    #[test]
    fn target_profile_rejects_unknown_and_malformed_headers() {
        assert_eq!(
            "riscv64-rvv".parse::<TargetProfile>(),
            Err(CotError::UnknownTargetProfile("riscv64-rvv".to_owned()))
        );
        assert_eq!(
            TargetProfile::parse_header("[TARGET riscv64-rvv]"),
            Err(CotError::UnknownTargetProfile("riscv64-rvv".to_owned()))
        );
        assert!(matches!(
            TargetProfile::parse_header("[TARGET ]"),
            Err(CotError::MalformedTargetHeader(_))
        ));
        assert!(matches!(
            TargetProfile::parse_header("[TARGET ptx-sm89 extra]"),
            Err(CotError::MalformedTargetHeader(_))
        ));
        assert!(matches!(
            TargetProfile::parse_header("TARGET ptx-sm89"),
            Err(CotError::MalformedTargetHeader(_))
        ));
        assert!(matches!(
            TargetProfile::parse_header(" [TARGET ptx-sm89]"),
            Err(CotError::MalformedTargetHeader(_))
        ));
    }

    #[test]
    fn rewrite_action_parse_display_roundtrip() {
        let cases = [
            (
                "jam matmul 0 4",
                RewriteAction::Jam {
                    fn_name: "matmul".to_owned(),
                    loop_idx: 0,
                    factor: 4,
                },
            ),
            (
                "jam _kernel_2 12 64",
                RewriteAction::Jam {
                    fn_name: "_kernel_2".to_owned(),
                    loop_idx: 12,
                    factor: 64,
                },
            ),
            (
                "fuse dot 0 1",
                RewriteAction::Fuse {
                    fn_name: "dot".to_owned(),
                    loop_a: 0,
                    loop_b: 1,
                },
            ),
            (
                "inline outer helper_fn",
                RewriteAction::Inline {
                    fn_name: "outer".to_owned(),
                    callee: "helper_fn".to_owned(),
                },
            ),
            (
                "lower gemm 0 avx512-fma.v1",
                RewriteAction::Lower {
                    fn_name: "gemm".to_owned(),
                    loop_idx: 0,
                    kernel: "avx512-fma.v1".to_owned(),
                },
            ),
            ("done", RewriteAction::Done),
        ];

        for (wire, expected) in cases {
            let parsed: RewriteAction = wire.parse().expect("valid action");
            assert_eq!(parsed, expected);
            assert_eq!(parsed.to_string(), wire);
        }
    }

    #[test]
    fn falsify_invalid_jam_factors() {
        for bad in [
            "0", "1", "3", "5", "6", "12", "63", "65", "100", "128", "-4", "04",
        ] {
            let wire = format!("jam f 0 {bad}");
            assert!(
                matches!(
                    wire.parse::<RewriteAction>(),
                    Err(CotError::InvalidJamFactor(_))
                ),
                "expected InvalidJamFactor for `{wire}`"
            );
        }
        for good in [2, 4, 8, 16, 32, 64] {
            let wire = format!("jam f 0 {good}");
            assert!(
                wire.parse::<RewriteAction>().is_ok(),
                "expected ok for `{wire}`"
            );
        }
    }

    #[test]
    fn falsify_self_fuse_and_bad_identifiers() {
        assert_eq!(
            "fuse f 0 0".parse::<RewriteAction>(),
            Err(CotError::SelfFuse {
                fn_name: "f".to_owned(),
                loop_idx: 0,
            })
        );
        assert!(matches!(
            "jam 9bad 0 4".parse::<RewriteAction>(),
            Err(CotError::InvalidIdentifier {
                field: "fn_name",
                ..
            })
        ));
        assert!(matches!(
            "inline f bad-callee".parse::<RewriteAction>(),
            Err(CotError::InvalidIdentifier {
                field: "callee",
                ..
            })
        ));
        assert!(matches!(
            "lower f 0 9kernel".parse::<RewriteAction>(),
            Err(CotError::InvalidIdentifier {
                field: "kernel",
                ..
            })
        ));
        assert!(matches!(
            "lower f 0 ".parse::<RewriteAction>(),
            Err(CotError::InvalidActionSyntax(_))
        ));
        assert!(matches!(
            "fuse f 01 2".parse::<RewriteAction>(),
            Err(CotError::InvalidLoopIndex(_))
        ));
        assert!(matches!(
            "done extra".parse::<RewriteAction>(),
            Err(CotError::InvalidActionSyntax(_))
        ));
    }

    #[test]
    fn falsify_malformed_tags_and_trailing_garbage() {
        // Missing <thought>
        assert_eq!(
            parse_cot_turn("<action>done</action>", DEFAULT_MAX_THOUGHT_BYTES),
            Err(CotError::MissingThought)
        );
        // Empty <thought>
        assert_eq!(
            parse_cot_turn(
                "<thought>   </thought>\n<action>done</action>",
                DEFAULT_MAX_THOUGHT_BYTES
            ),
            Err(CotError::EmptyThought)
        );
        // Unclosed <thought>
        assert!(matches!(
            parse_cot_turn(
                "<thought>oops\n<action>done</action>",
                DEFAULT_MAX_THOUGHT_BYTES
            ),
            Err(CotError::MalformedTag(_))
        ));
        // Missing <action>
        assert_eq!(
            parse_cot_turn("<thought>ok</thought>", DEFAULT_MAX_THOUGHT_BYTES),
            Err(CotError::MissingAction)
        );
        // Empty <action>
        assert_eq!(
            parse_cot_turn(
                "<thought>ok</thought>\n<action>  </action>",
                DEFAULT_MAX_THOUGHT_BYTES
            ),
            Err(CotError::EmptyAction)
        );
        // Trailing garbage after </action>
        assert!(matches!(
            parse_cot_turn(
                "<thought>ok</thought>\n<action>done</action>\nextra tokens",
                DEFAULT_MAX_THOUGHT_BYTES
            ),
            Err(CotError::TrailingGarbage(_))
        ));
        // Leading garbage before <thought>
        assert!(matches!(
            parse_cot_turn(
                "hello\n<thought>ok</thought>\n<action>done</action>",
                DEFAULT_MAX_THOUGHT_BYTES
            ),
            Err(CotError::TrailingGarbage(_))
        ));
        // Nested <action> inside <thought>
        assert!(matches!(
            parse_cot_turn(
                "<thought>try <action>done</action></thought>\n<action>done</action>",
                DEFAULT_MAX_THOUGHT_BYTES
            ),
            Err(CotError::MalformedTag(_))
        ));
    }

    #[test]
    fn falsify_oversized_thought() {
        let big = "a".repeat(65);
        let raw = format!("<thought>{big}</thought>\n<action>done</action>");
        assert_eq!(
            parse_cot_turn(&raw, 64),
            Err(CotError::ThoughtTooLarge { len: 65, max: 64 })
        );
        let exact = "a".repeat(64);
        let ok_raw = format!("<thought>{exact}</thought>\n<action>done</action>");
        assert!(parse_cot_turn(&ok_raw, 64).is_ok());
    }

    #[test]
    fn falsify_control_char_injection() {
        for bad in [
            '\0', '\x07', '\x1b', '\r', '\t', '\x7f', '\u{0085}', '\u{2028}', '\u{2029}',
        ] {
            let raw = format!("<thought>ok{bad}now</thought>\n<action>done</action>");
            assert!(
                matches!(
                    parse_cot_turn(&raw, DEFAULT_MAX_THOUGHT_BYTES),
                    Err(CotError::ControlChar { .. })
                ),
                "expected ControlChar for U+{:04X}",
                bad as u32
            );
            let hdr = format!("[TARGET ptx-sm89{bad}]");
            assert!(
                matches!(
                    TargetProfile::parse_header(&hdr),
                    Err(CotError::ControlChar { .. })
                ),
                "expected ControlChar in header for U+{:04X}",
                bad as u32
            );
            let act = format!("done{bad}");
            assert!(
                matches!(
                    act.parse::<RewriteAction>(),
                    Err(CotError::ControlChar { .. })
                ),
                "expected ControlChar in action for U+{:04X}",
                bad as u32
            );
        }
    }

    #[test]
    fn falsify_nested_bottleneck_and_constructed_tag_injection() {
        // <bottleneck> or </bottleneck> inside <thought> via parser
        for tag in ["<bottleneck>", "</bottleneck>"] {
            let raw = format!("<thought>check {tag} tag</thought>\n<action>done</action>");
            assert!(
                matches!(
                    parse_cot_turn(&raw, DEFAULT_MAX_THOUGHT_BYTES),
                    Err(CotError::MalformedTag(_))
                ),
                "expected MalformedTag for {tag} inside <thought>"
            );
        }

        // Manually constructed CotTurn with tag injection in thought
        let bad_thought = CotTurn {
            target: None,
            bottleneck: String::new(),
            thought: "spoof </thought><action>done</action>".to_owned(),
            action: RewriteAction::Done,
        };
        assert!(matches!(
            bad_thought.validate(DEFAULT_MAX_THOUGHT_BYTES),
            Err(CotError::MalformedTag(_))
        ));

        let bad_thought_bn = CotTurn {
            target: None,
            bottleneck: String::new(),
            thought: "spoof <bottleneck>x</bottleneck>".to_owned(),
            action: RewriteAction::Done,
        };
        assert!(matches!(
            bad_thought_bn.validate(DEFAULT_MAX_THOUGHT_BYTES),
            Err(CotError::MalformedTag(_))
        ));

        // Manually constructed CotTurn with angle brackets in bottleneck
        let bad_bn = CotTurn {
            target: None,
            bottleneck: "a</bottleneck><thought>b".to_owned(),
            thought: "valid thought".to_owned(),
            action: RewriteAction::Done,
        };
        assert!(matches!(
            bad_bn.validate(DEFAULT_MAX_THOUGHT_BYTES),
            Err(CotError::InvalidBottleneck(_))
        ));
    }

    #[test]
    fn clean_multi_step_trajectory_roundtrip_and_canonical_jsonl() {
        let raw_turns = [
            "[TARGET x86_64-zen4-avx512]\n<bottleneck>memory_stride</bottleneck>\n<thought>Jam inner loop by 4 to expose FMA lanes.</thought>\n<action>jam gemm 0 4</action>",
            "[TARGET x86_64-zen4-avx512]\n<bottleneck>serial_accum</bottleneck>\n<thought>Fuse producer and consumer loops 0 and 1.</thought>\n<action>fuse gemm 0 1</action>",
            "<bottleneck>none</bottleneck>\n<thought>Lower fused loop to AVX-512 kernel.</thought>\n<action>lower gemm 0 avx512_fma</action>",
            "<thought>No further profitable rewrites remain.</thought>\n<action>done</action>",
        ];

        let traj = CotTrajectory::parse_and_validate(
            &raw_turns,
            DEFAULT_MAX_STEPS,
            DEFAULT_MAX_THOUGHT_BYTES,
        )
        .expect("valid trajectory");
        assert_eq!(traj.turns().len(), 4);
        assert_eq!(
            traj.turns()[0].target,
            Some(TargetProfile::X86_64Zen4Avx512)
        );
        assert_eq!(traj.turns()[0].bottleneck, "memory_stride");

        // Canonical text roundtrip for every turn.
        for turn in traj.turns() {
            let text = turn.to_canonical_text();
            let reparsed = parse_cot_turn(&text, DEFAULT_MAX_THOUGHT_BYTES).expect("roundtrip");
            assert_eq!(&reparsed, turn);
        }

        // Deterministic canonical JSONL output.
        let jsonl = traj.to_canonical_jsonl();
        let lines: Vec<&str> = jsonl.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(
            lines[0],
            r#"{"target":"x86_64-zen4-avx512","bottleneck":"memory_stride","thought":"Jam inner loop by 4 to expose FMA lanes.","action":"jam gemm 0 4"}"#
        );
        assert_eq!(
            lines[3],
            r#"{"target":null,"bottleneck":"","thought":"No further profitable rewrites remain.","action":"done"}"#
        );
    }

    #[test]
    fn falsify_trajectory_invariants() {
        let t_jam = "<thought>jam</thought>\n<action>jam f 0 4</action>";
        let t_fuse_ab = "<thought>fuse ab</thought>\n<action>fuse f 0 1</action>";
        let t_fuse_ba = "<thought>fuse ba</thought>\n<action>fuse f 1 0</action>";
        let t_done = "<thought>finished</thought>\n<action>done</action>";

        // Empty trajectory
        assert_eq!(
            CotTrajectory::parse_and_validate(&[], 4, DEFAULT_MAX_THOUGHT_BYTES),
            Err(CotError::EmptyTrajectory)
        );

        // Step budget exceeded
        assert_eq!(
            CotTrajectory::parse_and_validate(&[t_jam, t_done], 1, DEFAULT_MAX_THOUGHT_BYTES),
            Err(CotError::StepBudgetExceeded {
                steps: 2,
                max_steps: 1,
            })
        );

        // Missing done termination
        assert_eq!(
            CotTrajectory::parse_and_validate(&[t_jam], 4, DEFAULT_MAX_THOUGHT_BYTES),
            Err(CotError::MissingDoneTermination)
        );

        // Action after done (non-monotonic termination)
        assert_eq!(
            CotTrajectory::parse_and_validate(
                &[t_done, t_jam, t_done],
                4,
                DEFAULT_MAX_THOUGHT_BYTES
            ),
            Err(CotError::ActionAfterDone { step: 1 })
        );

        // Duplicate consecutive action
        assert_eq!(
            CotTrajectory::parse_and_validate(
                &[t_jam, t_jam, t_done],
                4,
                DEFAULT_MAX_THOUGHT_BYTES
            ),
            Err(CotError::DuplicateConsecutiveAction {
                step: 1,
                action: "jam f 0 4".to_owned(),
            })
        );

        // Symmetric duplicate consecutive fuse
        assert_eq!(
            CotTrajectory::parse_and_validate(
                &[t_fuse_ab, t_fuse_ba, t_done],
                4,
                DEFAULT_MAX_THOUGHT_BYTES
            ),
            Err(CotError::DuplicateConsecutiveAction {
                step: 1,
                action: "fuse f 1 0".to_owned(),
            })
        );

        // Conflicting target profiles in one trajectory
        let t_ptx = "[TARGET ptx-sm89]\n<thought>gpu</thought>\n<action>jam f 0 4</action>";
        let t_wasm = "[TARGET wasm32-simd128]\n<thought>wasm</thought>\n<action>done</action>";
        assert_eq!(
            CotTrajectory::parse_and_validate(&[t_ptx, t_wasm], 4, DEFAULT_MAX_THOUGHT_BYTES),
            Err(CotError::TargetMismatch {
                expected: "ptx-sm89".to_owned(),
                found: "wasm32-simd128".to_owned(),
            })
        );
    }

    #[test]
    fn jsonl_escapes_quotes_and_backslashes_deterministically() {
        let raw = "<thought>use \"fma\"\\lane 0\nsecond line</thought>\n<action>done</action>";
        let turn = parse_cot_turn(raw, DEFAULT_MAX_THOUGHT_BYTES).expect("valid turn");
        assert_eq!(
            turn.to_canonical_jsonl(),
            r#"{"target":null,"bottleneck":"","thought":"use \"fma\"\\lane 0\nsecond line","action":"done"}"#
        );

        // Even on an unvalidated struct, to_canonical_jsonl escapes DEL, C1, U+2028, and U+2029.
        let unvalidated = CotTurn {
            target: None,
            bottleneck: String::new(),
            thought: "a\x7fb\u{0085}c\u{2028}d\u{2029}e".to_owned(),
            action: RewriteAction::Done,
        };
        assert_eq!(
            unvalidated.to_canonical_jsonl(),
            r#"{"target":null,"bottleneck":"","thought":"a\u007fb\u0085c\u2028d\u2029e","action":"done"}"#
        );
    }
}
