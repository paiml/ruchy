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
}
