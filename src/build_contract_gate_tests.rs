//! Regression tests for `build.rs` contract binding gate enforcement.
//!
//! Ensures `build.rs` fails closed when a sibling `binding.yaml` is empty,
//! unreadable, or malformed YAML rather than silently returning and letting
//! the build appear green.

#[allow(dead_code)]
mod build_rs {
    include!("../build.rs");

    #[test]
    #[should_panic(expected = "no bindings")]
    fn test_build_rs_empty_bindings_panics() {
        report_gaps(0, 0, &[]);
    }

    #[test]
    fn test_build_rs_does_not_swallow_binding_errors_silently() {
        let src = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("build.rs"),
        )
        .expect("read build.rs");
        assert!(
            !src.contains(
                "let Ok(yaml) = std::fs::read_to_string(&binding_path) else {\n        return;\n    };"
            ),
            "build.rs silently swallows unreadable binding.yaml instead of panicking"
        );
        assert!(
            !src.contains(
                "let Ok(bf) = serde_saphyr::from_str_with_options::<BindingFile>(&yaml, opts) else {\n        return;\n    };"
            ),
            "build.rs silently swallows malformed binding.yaml instead of panicking"
        );
    }
}
