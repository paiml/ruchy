//! Zero-dependency side-by-side self-check comparison engine, bit-exact kernel
//! verifier, and offline HTML5/SVG + JSON report generator for Ruchy.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod report;
pub mod schema;
pub mod verify;

pub use report::{escape_html, render_html_report, render_json_summary, MAX_REPORT_BYTES};
pub use schema::{
    ComparisonCase, ComparisonSet, Explanation, HostProvenance, Outcome, SelfCheckError,
    SelfCheckReport, TimingRecord, BROWSER_NATIVE_DISCLAIMER, MAX_CANDIDATES, MAX_CASES,
    MAX_ID_LEN, MAX_SOURCE_BYTES, MAX_TEXT_LEN, MAX_TITLE_LEN,
};
pub use verify::{
    default_catalog, eq_f32_bits, eq_f64_bits, f32_edge_grid, f64_edge_grid, verify_f32_grid,
    verify_f64_grid, verify_i64_grid,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_provenance() -> HostProvenance {
        HostProvenance {
            host_arch: "x86_64-linux".to_string(),
            date_utc: "2026-12-31".to_string(),
            compiler_version: "rustc 1.91.0".to_string(),
        }
    }

    #[test]
    fn default_catalog_is_valid_bit_exact_and_honestly_shows_wins_ties_losses() {
        let report = default_catalog(sample_provenance());
        report.validate().expect("default catalog must validate");
        assert_eq!(report.cases.len(), 8);
        assert!(report.cases.iter().all(|c| c.bit_exact));

        let (wins, ties, losses) = report.counts();
        assert!(wins >= 1, "expected at least one Win");
        assert!(ties >= 1, "expected at least one Tie");
        assert!(losses >= 1, "expected at least one Loss");
        assert_eq!(wins + ties + losses, report.cases.len());
    }

    #[test]
    fn bit_exact_helpers_distinguish_signed_zero_subnormals_and_canonical_nan() {
        assert!(!eq_f64_bits(-0.0, 0.0));
        assert!(eq_f64_bits(-0.0, -0.0));
        assert!(eq_f64_bits(f64::NAN, f64::from_bits(0x7ff8_0000_0000_0001)));
        assert!(eq_f64_bits(
            f64::MIN_POSITIVE / 2.0,
            f64::MIN_POSITIVE / 2.0
        ));
        assert!(!eq_f64_bits(f64::NEG_INFINITY, f64::INFINITY));

        assert!(!eq_f32_bits(-0.0, 0.0));
        assert!(eq_f32_bits(f32::NAN, f32::from_bits(0x7fc0_0001)));

        let err = verify_f64_grid(&[-0.0], |x| x, |_| 0.0).unwrap_err();
        assert!(matches!(err, SelfCheckError::BitMismatch { index: 0, .. }));

        let err32 = verify_f32_grid(&[1.0], |x| x, |x| x + f32::EPSILON).unwrap_err();
        assert!(matches!(
            err32,
            SelfCheckError::BitMismatch { index: 0, .. }
        ));

        let err_i64 = verify_i64_grid(&[&[1, 2]], |s| s.to_vec(), |_| vec![1, 3]).unwrap_err();
        assert!(matches!(
            err_i64,
            SelfCheckError::BitMismatch { index: 0, .. }
        ));
    }

    #[test]
    fn html_and_json_reports_are_deterministic_offline_and_separate_native_from_wasm() {
        let report = default_catalog(sample_provenance());
        let html1 = render_html_report(&report).expect("render html 1");
        let html2 = render_html_report(&report).expect("render html 2");
        assert_eq!(html1, html2);
        assert!(html1.contains("<svg "));
        assert!(html1.contains(BROWSER_NATIVE_DISCLAIMER));
        assert!(html1.contains("Plain Rust"));
        assert!(html1.contains("Ruchy Source"));
        assert!(html1.contains("Ruchy-Emitted Rust"));
        assert!(!html1.contains("<script"));
        assert!(!html1.contains("http://"));
        assert!(!html1.contains("https://"));

        let json1 = render_json_summary(&report).expect("render json 1");
        let json2 = render_json_summary(&report).expect("render json 2");
        assert_eq!(json1, json2);
        assert!(json1.contains("\"wins\":"));
        assert!(json1.contains("\"ties\":"));
        assert!(json1.contains("\"losses\":"));
    }

    #[test]
    fn html_report_neutralizes_xss_script_style_attr_and_control_char_injections() {
        let mut report = default_catalog(HostProvenance {
            host_arch: "x86_64\" onerror=\"alert(1)".to_string(),
            date_utc: "2026-12-31</style><script>alert(1)</script>".to_string(),
            compiler_version: "rustc\u{0000}\u{0007}1.91".to_string(),
        });
        report.cases[0].title = "<script>evil()</script>".to_string();
        report.cases[0].plain_rust = "</code></pre><img src=x onerror=alert(1)>".to_string();
        report.cases[0].explanation.rejected_candidates =
            vec!["'\"<svg onload=alert(1)>".to_string()];

        let html = render_html_report(&report).expect("render escaped html");
        assert!(!html.contains("<script>"));
        assert!(!html.contains("<img "));
        assert!(!html.contains("<svg onload="));
        assert!(!html.contains('\u{0000}'));
        assert!(!html.contains('\u{0007}'));
        assert!(html.contains("&lt;script&gt;evil()&lt;/script&gt;"));
        assert!(html.contains("&quot; onerror=&quot;alert(1)"));
    }

    #[test]
    fn validation_enforces_caps_ids_and_non_zero_metrics() {
        let base = default_catalog(sample_provenance());

        let mut dup = base.clone();
        dup.cases.push(base.cases[0].clone());
        assert!(matches!(
            dup.validate(),
            Err(SelfCheckError::DuplicateId { .. })
        ));

        let mut empty_id = base.clone();
        empty_id.cases[0].id.clear();
        assert!(matches!(
            empty_id.validate(),
            Err(SelfCheckError::EmptyField { field: "case.id" })
        ));

        let mut bad_id = base.clone();
        bad_id.cases[0].id = "bad id/with spaces".to_string();
        assert!(matches!(
            bad_id.validate(),
            Err(SelfCheckError::InvalidId { .. })
        ));

        let mut too_many = base.clone();
        too_many.cases = (0..=MAX_CASES)
            .map(|i| {
                let mut c = base.cases[0].clone();
                c.id = format!("case-{i}");
                c
            })
            .collect();
        assert!(matches!(
            too_many.validate(),
            Err(SelfCheckError::LimitExceeded { field: "cases", .. })
        ));

        let mut big_src = base.clone();
        big_src.cases[0].plain_rust = "a".repeat(MAX_SOURCE_BYTES + 1);
        assert!(matches!(
            big_src.validate(),
            Err(SelfCheckError::LimitExceeded {
                field: "case.plain_rust",
                ..
            })
        ));

        let mut zero_ns = base.clone();
        zero_ns.cases[0].timing.native_ns = 0;
        assert!(matches!(
            zero_ns.validate(),
            Err(SelfCheckError::InvalidTiming { .. })
        ));

        let mut zero_wasm = base.clone();
        zero_wasm.cases[0].timing.wasm_ns = Some(0);
        assert!(matches!(
            zero_wasm.validate(),
            Err(SelfCheckError::InvalidTiming { .. })
        ));

        let mut zero_insns = base.clone();
        zero_insns.cases[0].explanation.instruction_count_ruchy = 0;
        assert!(matches!(
            zero_insns.validate(),
            Err(SelfCheckError::InvalidInstructionCount { .. })
        ));
    }

    #[test]
    fn bidi_and_c1_controls_are_stripped_in_html_and_escaped_in_json() {
        let mut report = default_catalog(sample_provenance());
        report.cases[0].title = "safe\u{202E}evil\u{0085}quote\"\\ctrl\u{0001}".to_string();
        report.cases[0].plain_rust = "fn f() { /* \u{2066}\u{061C}\u{009B} */ }".to_string();

        let html = render_html_report(&report).expect("html");
        assert!(!html.contains('\u{202E}'));
        assert!(!html.contains('\u{0085}'));
        assert!(!html.contains('\u{2066}'));
        assert!(!html.contains('\u{061C}'));
        assert!(!html.contains('\u{009B}'));
        assert!(!html.contains('\u{0001}'));

        let json = render_json_summary(&report).expect("json");
        assert!(json.contains("\\u202e"));
        assert!(json.contains("\\u0085"));
        assert!(json.contains("\\u0001"));
        assert!(json.contains("\\\"\\\\"));
    }

    #[test]
    fn control_only_and_whitespace_only_fields_are_rejected() {
        let base = default_catalog(sample_provenance());
        for bad in ["\0", "\u{0007}", "\u{202E}", "\u{0085}", "   \n\t  "] {
            let mut r_title = base.clone();
            r_title.cases[0].title = bad.to_string();
            assert!(matches!(
                r_title.validate(),
                Err(SelfCheckError::EmptyField {
                    field: "case.title"
                })
            ));

            let mut r_src = base.clone();
            r_src.cases[0].plain_rust = bad.to_string();
            assert!(matches!(
                r_src.validate(),
                Err(SelfCheckError::EmptyField {
                    field: "case.plain_rust"
                })
            ));
        }
    }

    #[test]
    fn empty_grids_and_empty_case_list_are_rejected() {
        assert!(matches!(
            verify_f64_grid(&[], |x| x, |x| x),
            Err(SelfCheckError::EmptyField { field: "inputs" })
        ));
        assert!(matches!(
            verify_f32_grid(&[], |x| x, |x| x),
            Err(SelfCheckError::EmptyField { field: "inputs" })
        ));
        assert!(matches!(
            verify_i64_grid(&[], |s| s.to_vec(), |s| s.to_vec()),
            Err(SelfCheckError::EmptyField { field: "inputs" })
        ));

        let empty_report = SelfCheckReport {
            provenance: sample_provenance(),
            cases: Vec::new(),
        };
        assert!(matches!(
            empty_report.validate(),
            Err(SelfCheckError::EmptyField { field: "cases" })
        ));
    }

    #[test]
    fn max_report_bytes_enforced_in_html_and_json_and_svg_labels_clamped() {
        let base = default_catalog(sample_provenance());

        // SVG label truncation and extreme ratio formatting
        let mut svg_rep = base.clone();
        svg_rep.cases[0].id = "a-very-long-comparison-case-identifier-over-28-chars".to_string();
        svg_rep.cases[0].explanation.instruction_count_plain = 50_000;
        svg_rep.cases[0].explanation.instruction_count_ruchy = 1;
        let html = render_html_report(&svg_rep).expect("svg html");
        assert!(html.contains("a-very-long-comparison-ca..."));
        assert!(html.contains(">9999x"));

        // Exceed MAX_REPORT_BYTES (4 MiB) in HTML via 30 cases * 3 * 50 KiB = ~4.5 MiB
        let big_code = "x".repeat(50 * 1024);
        let mut big_html = base.clone();
        big_html.cases = (0..30)
            .map(|i| {
                let mut c = base.cases[0].clone();
                c.id = format!("big-html-{i}");
                c.plain_rust = big_code.clone();
                c.ruchy_source = big_code.clone();
                c.ruchy_emitted_rust = big_code.clone();
                c
            })
            .collect();
        assert!(matches!(
            render_html_report(&big_html),
            Err(SelfCheckError::LimitExceeded {
                field: "report",
                ..
            })
        ));

        // Exceed MAX_REPORT_BYTES (4 MiB) in JSON via 256 cases * 64 candidates * 300 bytes (~4.9 MiB)
        let cand = "c".repeat(300);
        let mut big_json = base.clone();
        big_json.cases = (0..MAX_CASES)
            .map(|i| {
                let mut c = base.cases[0].clone();
                c.id = format!("big-json-{i}");
                c.explanation.rejected_candidates = vec![cand.clone(); MAX_CANDIDATES];
                c
            })
            .collect();
        assert!(matches!(
            render_json_summary(&big_json),
            Err(SelfCheckError::LimitExceeded {
                field: "report",
                ..
            })
        ));
    }
}
