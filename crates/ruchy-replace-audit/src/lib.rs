//! Zero-dependency static expressibility auditor for external Rust hot-path
//! functions targeting `ruchy replace` (`#678`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod model;
mod report;
mod scanner;

pub use model::{
    AuditError, AuditVerdict, BlockerKind, CrateAuditReport, FnAuditRecord, MAX_FUNCTIONS,
    MAX_REPORT_BYTES, MAX_SOURCE_BYTES,
};
pub use report::{
    escape_json_str, render_json_report, render_markdown_report, sanitize_md_cell,
    MARKDOWN_DISCLAIMER,
};
pub use scanner::{audit_rust_source, strip_comments_and_literals};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_numeric_fn_is_expressible_now() {
        let src = r#"
/// Pure scalar polynomial kernel.
pub fn sin_small(x: f64) -> f64 {
    let x2 = x * x;
    x + x * x2 * (-1.0 / 6.0)
}
"#;
        let rep = audit_rust_source("aprender-fft", src).expect("audit ok");
        assert_eq!(rep.expressible_count, 1);
        assert_eq!(rep.blocked_count, 0);
        assert_eq!(rep.functions[0].name, "sin_small");
        assert_eq!(rep.functions[0].line, 3);
        assert_eq!(rep.functions[0].verdict, AuditVerdict::ExpressibleNow);
    }

    #[test]
    fn each_blocker_kind_is_detected_cleanly() {
        let src = r#"
pub fn mut_slice(out: &mut [f32]) { out[0] = 1.0; }
pub unsafe fn raw_unsafe(x: f32) -> f32 { x }
pub async fn async_work(x: f32) -> f32 { other(x).await }
pub fn generic_fn<T>(x: T) -> T { x }
pub fn alloc_fn(n: usize) -> Vec<f32> { vec![0.0; n] }
pub fn bitcast_fn(x: f32) -> u32 { x.to_bits() }
pub fn macro_fn(x: f32) -> f32 { println!("{}", x); x }
pub fn dyn_fn(f: &dyn Fn(f32) -> f32) -> f32 { f(1.0) }
"#;
        let rep = audit_rust_source("sample", src).expect("audit ok");
        assert_eq!(rep.expressible_count, 0);
        assert_eq!(rep.blocked_count, 8);

        let blockers_of = |name: &str| -> Vec<BlockerKind> {
            match &rep
                .functions
                .iter()
                .find(|f| f.name == name)
                .expect(name)
                .verdict
            {
                AuditVerdict::Blocked(b) => b.clone(),
                AuditVerdict::ExpressibleNow => panic!("{name} unexpectedly expressible"),
            }
        };

        assert_eq!(blockers_of("mut_slice"), vec![BlockerKind::MutSliceParam]);
        assert_eq!(blockers_of("raw_unsafe"), vec![BlockerKind::UnsafeBlock]);
        assert_eq!(
            blockers_of("async_work"),
            vec![BlockerKind::AsyncFn, BlockerKind::UnsupportedControlFlow]
        );
        assert_eq!(
            blockers_of("generic_fn"),
            vec![BlockerKind::GenericTypeParam]
        );
        assert_eq!(
            blockers_of("alloc_fn"),
            vec![BlockerKind::AllocatingType, BlockerKind::MacroInvocation]
        );
        assert_eq!(blockers_of("bitcast_fn"), vec![BlockerKind::FloatBitCast]);
        assert_eq!(blockers_of("macro_fn"), vec![BlockerKind::MacroInvocation]);
        assert_eq!(
            blockers_of("dyn_fn"),
            vec![BlockerKind::UnsupportedControlFlow]
        );

        // Every BlockerKind has non-empty tag & explanation.
        for kind in [
            BlockerKind::MutSliceParam,
            BlockerKind::UnsafeBlock,
            BlockerKind::GenericTypeParam,
            BlockerKind::AllocatingType,
            BlockerKind::FloatBitCast,
            BlockerKind::AsyncFn,
            BlockerKind::MacroInvocation,
            BlockerKind::UnsupportedControlFlow,
        ] {
            assert!(!kind.tag().is_empty());
            assert!(!kind.explanation().is_empty());
        }
    }

    #[test]
    fn lexical_stripper_ignores_comments_nested_blocks_raw_strings_chars_and_lifetimes() {
        let src = r####"
// unsafe fn fake_line_comment(x: &mut [f32]) { println!("hi"); }
/* outer /* nested &mut [f32] } unsafe fn fake_block() */ still comment */
pub fn real_with_lifetime<'a>(xs: &'a [f32]) -> f32 {
    let brace = '}';
    let escaped = '\'';
    let raw = r#"unsafe { } fn fake_in_raw(x: &mut [f32]) { Vec::new() }"#;
    let raw2 = br##"println!("not a macro") .to_bits() "# still raw"##;
    let _ = (brace, escaped, raw, raw2);
    xs[0]
}
"####;
        let rep = audit_rust_source("lex-test", src).expect("audit ok");
        assert_eq!(rep.functions.len(), 1);
        assert_eq!(rep.functions[0].name, "real_with_lifetime");
        assert_eq!(rep.functions[0].line, 4);
        assert_eq!(rep.functions[0].verdict, AuditVerdict::ExpressibleNow);
    }

    #[test]
    fn caps_reject_oversized_source_and_too_many_functions() {
        let huge = " ".repeat(MAX_SOURCE_BYTES + 1);
        assert_eq!(
            audit_rust_source("huge", &huge),
            Err(AuditError::SourceTooLarge {
                len: MAX_SOURCE_BYTES + 1,
                max: MAX_SOURCE_BYTES,
            })
        );

        let mut many = String::new();
        for i in 0..=MAX_FUNCTIONS {
            many.push_str(&format!("fn f{i}() {{}}\n"));
        }
        assert_eq!(
            audit_rust_source("many", &many),
            Err(AuditError::TooManyFunctions { max: MAX_FUNCTIONS })
        );
    }

    #[test]
    fn json_and_markdown_reports_escape_hostile_input_and_enforce_size_cap() {
        let report = CrateAuditReport {
            crate_name: "hostile\n|crate|`x`\\|\x1b\u{202e}\u{2028}".to_string(),
            functions: vec![FnAuditRecord {
                name: "f\r\n|bad".to_string(),
                line: 10,
                verdict: AuditVerdict::Blocked(vec![BlockerKind::MutSliceParam]),
                byte_len: 42,
            }],
            expressible_count: 0,
            blocked_count: 1,
        };

        let json = render_json_report(&report).expect("json ok");
        assert!(json.contains("\\u202e"));
        assert!(json.contains("\\u2028"));
        assert!(json.contains("\\u001b"));
        assert!(json.contains("\"mut_slice_param\""));

        let md = render_markdown_report(&report).expect("md ok");
        assert!(md.contains(MARKDOWN_DISCLAIMER));
        assert!(!md.contains('\r'));
        assert!(!md.contains('\x1b'));
        assert!(md.contains("\\\\\\|"));

        assert_eq!(sanitize_md_cell(""), "(empty)");
        assert_eq!(sanitize_md_cell(" "), "` `");
        assert_eq!(
            escape_json_str("a\x7f\u{0085}\u{200f}b"),
            "\"a\\u007f\\u0085\\u200fb\""
        );

        // Enforce MAX_REPORT_BYTES cleanly.
        let giant_name = "x".repeat(MAX_REPORT_BYTES + 1);
        let giant = CrateAuditReport {
            crate_name: giant_name,
            functions: Vec::new(),
            expressible_count: 0,
            blocked_count: 0,
        };
        assert_eq!(
            render_json_report(&giant),
            Err(AuditError::ReportTooLarge {
                max: MAX_REPORT_BYTES
            })
        );
        assert_eq!(
            render_markdown_report(&giant),
            Err(AuditError::ReportTooLarge {
                max: MAX_REPORT_BYTES
            })
        );
    }

    #[test]
    fn unicode_identifiers_and_bom_never_panic() {
        let src = "\u{feff}/// § section\npub fn café(π: f64) -> f64 { π * 2.0 }\n";
        let rep = audit_rust_source("unicode-crate", src).expect("unicode ok");
        assert_eq!(rep.functions.len(), 1);
        assert_eq!(rep.functions[0].name, "café");
        assert_eq!(rep.functions[0].verdict, AuditVerdict::ExpressibleNow);
    }

    #[test]
    fn array_return_and_unary_not_are_expressible() {
        let src = r#"
pub fn vec4_op(x: f32, flag: bool, mut done: bool) -> [f32; 4] {
    if !flag {
        while !done {
            done = !done;
        }
    }
    let y = if !done { x } else { -x };
    [y, y, y, y]
}
pub fn invert(x: bool) -> bool {
    return !x;
}
"#;
        let rep = audit_rust_source("arr-unary", src).expect("audit ok");
        assert_eq!(rep.functions.len(), 2);
        assert_eq!(rep.expressible_count, 2);
        assert_eq!(rep.blocked_count, 0);
    }

    #[test]
    fn impl_trait_async_blocks_and_nested_fn_blockers_are_caught() {
        let src = r#"
pub fn takes_impl(x: impl Copy) -> impl Copy { x }
pub fn has_async_block(x: f32) -> f32 {
    let _fut = async move { x };
    x
}
pub fn has_nested_mut(x: f32) -> f32 {
    fn inner(buf: &mut [f32]) { buf[0] = 0.0; }
    x
}
"#;
        let rep = audit_rust_source("fn-negatives", src).expect("audit ok");
        assert_eq!(rep.expressible_count, 0);
        assert_eq!(rep.blocked_count, 3);
        assert_eq!(
            rep.functions[0].verdict,
            AuditVerdict::Blocked(vec![BlockerKind::GenericTypeParam])
        );
        assert_eq!(
            rep.functions[1].verdict,
            AuditVerdict::Blocked(vec![BlockerKind::AsyncFn])
        );
        assert_eq!(
            rep.functions[2].verdict,
            AuditVerdict::Blocked(vec![BlockerKind::MutSliceParam])
        );
    }

    #[test]
    fn raw_identifiers_and_long_unicode_char_escapes_parse_cleanly() {
        let src = r#"
pub fn r#match(r#unsafe: f64, r#fn: f64) -> f64 {
    let ch = '\u{00_00_41}';
    let _ = ch;
    r#unsafe + r#fn
}
"#;
        let rep = audit_rust_source("raw-id", src).expect("audit ok");
        assert_eq!(rep.functions.len(), 1);
        assert_eq!(rep.functions[0].name, "r#match");
        assert_eq!(rep.functions[0].verdict, AuditVerdict::ExpressibleNow);
    }

    #[test]
    fn empty_crate_name_and_invalid_reports_are_rejected() {
        assert_eq!(
            audit_rust_source("   ", "pub fn f() {}"),
            Err(AuditError::EmptyCrateName)
        );

        let mismatched = CrateAuditReport {
            crate_name: "ok".to_string(),
            functions: vec![FnAuditRecord {
                name: "f".to_string(),
                line: 1,
                verdict: AuditVerdict::ExpressibleNow,
                byte_len: 10,
            }],
            expressible_count: 0,
            blocked_count: 1,
        };
        assert!(matches!(
            render_json_report(&mismatched),
            Err(AuditError::InvalidReport(_))
        ));

        let unsorted = CrateAuditReport {
            crate_name: "ok".to_string(),
            functions: vec![FnAuditRecord {
                name: "f".to_string(),
                line: 1,
                verdict: AuditVerdict::Blocked(vec![
                    BlockerKind::UnsafeBlock,
                    BlockerKind::MutSliceParam,
                ]),
                byte_len: 10,
            }],
            expressible_count: 0,
            blocked_count: 1,
        };
        assert!(matches!(
            render_markdown_report(&unsorted),
            Err(AuditError::InvalidReport(_))
        ));

        let empty_blocked = CrateAuditReport {
            crate_name: "ok".to_string(),
            functions: vec![FnAuditRecord {
                name: "f".to_string(),
                line: 1,
                verdict: AuditVerdict::Blocked(Vec::new()),
                byte_len: 10,
            }],
            expressible_count: 0,
            blocked_count: 1,
        };
        assert!(matches!(
            render_json_report(&empty_blocked),
            Err(AuditError::InvalidReport(_))
        ));
    }

    #[test]
    fn adversarial_unclosed_braces_and_lifetimes_run_in_linear_time() {
        let lifetimes = "'a ".repeat(35_000);
        let rep1 = audit_rust_source("lifetimes", &lifetimes).expect("linear lifetimes");
        assert_eq!(rep1.functions.len(), 0);

        let unclosed = "fn a() { ".repeat(12_000);
        let rep2 = audit_rust_source("unclosed", &unclosed).expect("linear unclosed");
        assert_eq!(rep2.functions.len(), 0);

        let nested_in_outer = format!("fn outer() {{ {} {{}} }}", "fn a() ".repeat(8_000));
        let rep3 = audit_rust_source("nested-fn", &nested_in_outer).expect("linear nested");
        assert_eq!(rep3.functions.len(), 1);

        let semi_chain = format!("{} ;", "fn a() ".repeat(8_000));
        let rep4 = audit_rust_source("semi-chain", &semi_chain).expect("linear semi");
        assert_eq!(rep4.functions.len(), 0);

        let leading_pad = format!(
            "{}{}",
            " ".repeat(900_000),
            (0..1000)
                .map(|i| format!("fn f{i}() {{}}\n"))
                .collect::<String>()
        );
        let rep5 = audit_rust_source("padded-fns", &leading_pad).expect("linear lines");
        assert_eq!(rep5.functions.len(), 1000);

        let impl_spam = "impl ".repeat(20_000);
        assert_eq!(
            audit_rust_source("impl-spam", &impl_spam)
                .expect("linear impl")
                .functions
                .len(),
            0
        );

        let trait_spam = "trait ".repeat(20_000);
        assert_eq!(
            audit_rust_source("trait-spam", &trait_spam)
                .expect("linear trait")
                .functions
                .len(),
            0
        );

        let impl_empty = format!("{} {{}}", "impl a ".repeat(10_000));
        assert_eq!(
            audit_rust_source("impl-empty", &impl_empty)
                .expect("linear impl empty")
                .functions
                .len(),
            0
        );

        let impl_semi = format!("{} ;", "impl a ".repeat(10_000));
        assert_eq!(
            audit_rust_source("impl-semi", &impl_semi)
                .expect("linear impl semi")
                .functions
                .len(),
            0
        );

        let impl_open = format!("{} {{", "impl a ".repeat(10_000));
        assert_eq!(
            audit_rust_source("impl-open", &impl_open)
                .expect("linear impl open")
                .functions
                .len(),
            0
        );

        let unclosed_impl = "impl Foo<T> { fn bad() { unsafe {} }";
        let rep6 = audit_rust_source("unclosed-impl", unclosed_impl).expect("audit ok");
        assert_eq!(rep6.functions.len(), 1);
        assert_eq!(rep6.functions[0].name, "bad");
        assert_eq!(
            rep6.functions[0].verdict,
            AuditVerdict::Blocked(vec![BlockerKind::UnsafeBlock])
        );
    }

    #[test]
    fn const_generic_braces_and_fat_arrows_preserve_body_scanning() {
        let src = r#"
pub fn cg_if(x: S<{ if 1 > 0 { 1 } else { 0 } }>) {
    unsafe { loop {} }
}
pub fn cg_match(x: S<{ match 1 { 0 => 1, _ => { 2 } } }>) {
    unsafe { loop {} }
}
"#;
        let rep = audit_rust_source("const-generic", src).expect("audit ok");
        assert_eq!(rep.functions.len(), 2);
        for rec in &rep.functions {
            assert_eq!(
                rec.verdict,
                AuditVerdict::Blocked(vec![BlockerKind::UnsafeBlock]),
                "failed on {}",
                rec.name
            );
        }
    }

    #[test]
    fn enclosing_generic_impl_and_trait_mark_methods_generic() {
        let src = r#"
impl<T> S<T> {
    pub fn id(x: T) -> T { x }
}
trait Foo<T> {
    fn default_id(x: T) -> T { x }
}
impl S<f64> {
    pub fn concrete(x: f64) -> f64 { x + 1.0 }
}
"#;
        let rep = audit_rust_source("enclosing-generics", src).expect("audit ok");
        assert_eq!(rep.functions.len(), 3);
        assert_eq!(
            rep.functions[0].verdict,
            AuditVerdict::Blocked(vec![BlockerKind::GenericTypeParam])
        );
        assert_eq!(
            rep.functions[1].verdict,
            AuditVerdict::Blocked(vec![BlockerKind::GenericTypeParam])
        );
        assert_eq!(rep.functions[2].verdict, AuditVerdict::ExpressibleNow);
    }

    #[test]
    fn labeled_break_with_unary_not_is_not_a_macro_and_zero_byte_len_is_rejected() {
        let src = r#"
pub fn labeled_break(x: bool) -> bool {
    'a: loop {
        break 'a !(x);
    }
}
"#;
        let rep = audit_rust_source("label-break", src).expect("audit ok");
        assert_eq!(rep.functions.len(), 1);
        assert_eq!(rep.functions[0].verdict, AuditVerdict::ExpressibleNow);

        let zero_len = CrateAuditReport {
            crate_name: "ok".to_string(),
            functions: vec![FnAuditRecord {
                name: "f".to_string(),
                line: 1,
                verdict: AuditVerdict::ExpressibleNow,
                byte_len: 0,
            }],
            expressible_count: 1,
            blocked_count: 0,
        };
        assert!(matches!(
            zero_len.validate(),
            Err(AuditError::InvalidReport(_))
        ));
    }
}
