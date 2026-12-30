//! Zero-dependency atomic 3-file kernel bundle validation, canonical hashing,
//! and atomic filesystem staging for `AprenderLeanCore` drop-in kernels.
//!
//! Each kernel bundle consists of three tightly coupled artifacts:
//! 1. `<kernel_id>.rs` — safe Rust kernel source
//! 2. `<kernel_id>.contract.yaml` — provable contract specification
//! 3. `<kernel_id>.lean` — standalone Lean 4 proof (no `sorry`, `axiom`, or `Mathlib`)
//!
//! Staging writes all three files plus `<kernel_id>.manifest.json` via unique
//! temporary files and atomic renames, refusing symlinked directories or targets.

#![forbid(unsafe_code)]

mod error;
mod manifest;
mod sha256;
mod stage;
mod validate;

pub use error::BundleError;
pub use sha256::{sha256_hex, Sha256};
pub use stage::{
    stage_bundle_atomic, verify_staged_bundle, verify_staged_bundle_with_expected_sha,
    StagedBundle, VerifiedBundle, MAX_ARTIFACT_BYTES,
};
pub use validate::{
    validate_contract_yaml, validate_kernel_id, validate_lean_proof, validate_rust_src,
    validate_sha256_hex, validate_theorem_name,
};

const BUNDLE_HASH_DOMAIN: &[u8] = b"ruchy-lean-bundle/v1\0";

/// In-memory representation of an atomic 3-file `AprenderLeanCore` kernel bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelBundle {
    pub kernel_id: String,
    pub theorem_name: String,
    pub ir_sha256: String,
    pub rust_src: String,
    pub contract_yaml: String,
    pub lean_proof: String,
    /// Explicit declaration permitting `std::arch` or `core::arch` references in `rust_src`.
    /// `unsafe` tokens remain unconditionally forbidden regardless of this flag.
    pub allow_arch_intrinsics: bool,
}

impl KernelBundle {
    /// Construct a new `KernelBundle` with `allow_arch_intrinsics` disabled by default.
    #[must_use]
    pub fn new(
        kernel_id: impl Into<String>,
        theorem_name: impl Into<String>,
        ir_sha256: impl Into<String>,
        rust_src: impl Into<String>,
        contract_yaml: impl Into<String>,
        lean_proof: impl Into<String>,
    ) -> Self {
        Self {
            kernel_id: kernel_id.into(),
            theorem_name: theorem_name.into(),
            ir_sha256: ir_sha256.into(),
            rust_src: rust_src.into(),
            contract_yaml: contract_yaml.into(),
            lean_proof: lean_proof.into(),
            allow_arch_intrinsics: false,
        }
    }

    /// Explicitly opt in or out of permitting `std::arch` / `core::arch` in `rust_src`.
    #[must_use]
    pub fn with_allow_arch_intrinsics(mut self, allow: bool) -> Self {
        self.allow_arch_intrinsics = allow;
        self
    }

    /// Run all strict validation gates across metadata and all three bundle files.
    pub fn validate(&self) -> Result<(), BundleError> {
        validate_kernel_id(&self.kernel_id)?;
        validate_theorem_name(&self.theorem_name)?;
        validate_sha256_hex(&self.ir_sha256, "ir_sha256")?;
        validate_lean_proof(&self.lean_proof, &self.theorem_name)?;
        validate_contract_yaml(&self.contract_yaml, &self.theorem_name)?;
        validate_rust_src(&self.rust_src, self.allow_arch_intrinsics)?;
        Ok(())
    }

    /// Compute the deterministic, domain-separated, length-prefixed SHA-256 hex digest
    /// covering all bundle metadata and all three source files.
    #[must_use]
    pub fn bundle_sha256_hex(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(BUNDLE_HASH_DOMAIN);
        hasher.update_len_prefixed(self.kernel_id.as_bytes());
        hasher.update_len_prefixed(self.theorem_name.as_bytes());
        hasher.update_len_prefixed(self.ir_sha256.as_bytes());
        hasher.update_len_prefixed(if self.allow_arch_intrinsics {
            b"1"
        } else {
            b"0"
        });
        hasher.update_len_prefixed(self.rust_src.as_bytes());
        hasher.update_len_prefixed(self.contract_yaml.as_bytes());
        hasher.update_len_prefixed(self.lean_proof.as_bytes());
        hasher.finalize_hex()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_test_dir(label: &str) -> PathBuf {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ruchy-lean-bundle-test-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create test temp dir");
        dir
    }

    fn valid_bundle() -> KernelBundle {
        let ir_sha = sha256_hex(b"ir:add_kernel_v1");
        KernelBundle::new(
            "vec_add_f32",
            "AprenderLeanCore.vec_add_bounds",
            ir_sha,
            "pub fn vec_add(a: &[f32], b: &[f32], out: &mut [f32]) {\n    for i in 0..out.len() {\n        out[i] = a[i] + b[i];\n    }\n}\n",
            "kernel_id: vec_add_f32\ntheorem: AprenderLeanCore.vec_add_bounds\npostcondition: len_preserved\n",
            "theorem AprenderLeanCore.vec_add_bounds (n : Nat) : n = n := rfl\n",
        )
    }

    #[test]
    fn valid_three_file_roundtrip_stage_and_verify() {
        let dir = temp_test_dir("roundtrip");
        let bundle = valid_bundle();
        bundle.validate().expect("valid bundle passes validation");

        let staged = stage_bundle_atomic(&dir, &bundle).expect("staging succeeds");
        assert_eq!(staged.kernel_id, bundle.kernel_id);
        assert_eq!(staged.theorem_name, bundle.theorem_name);
        assert_eq!(staged.bundle_sha256, bundle.bundle_sha256_hex());
        assert_eq!(staged.rust_sha256, sha256_hex(bundle.rust_src.as_bytes()));
        assert_eq!(
            staged.contract_sha256,
            sha256_hex(bundle.contract_yaml.as_bytes())
        );
        assert_eq!(staged.lean_sha256, sha256_hex(bundle.lean_proof.as_bytes()));

        let verified = verify_staged_bundle(&dir, &bundle.kernel_id).expect("verify succeeds");
        assert_eq!(verified.bundle, bundle);
        assert_eq!(verified.staged, staged);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn falsify_lean_soundness_tokens_rejected() {
        for forbidden in ["sorry", "sorryAx", "admit", "axiom", "Mathlib"] {
            let mut b = valid_bundle();
            b.lean_proof = format!(
                "theorem AprenderLeanCore.vec_add_bounds : True := by\n  -- {forbidden}\n  trivial\n"
            );
            assert_eq!(
                b.validate(),
                Err(BundleError::ForbiddenLeanToken {
                    token: forbidden.to_owned()
                }),
                "must reject forbidden Lean token `{forbidden}` even in comments"
            );
        }

        // Import Mathlib.Data.Nat must also be caught as token `Mathlib`.
        let mut b = valid_bundle();
        b.lean_proof =
            "import Mathlib.Data.Nat\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n"
                .to_owned();
        assert_eq!(
            b.validate(),
            Err(BundleError::ForbiddenLeanToken {
                token: "Mathlib".to_owned()
            })
        );
    }

    #[test]
    fn falsify_missing_theorem_reference_rejected() {
        let mut b = valid_bundle();
        b.lean_proof = "theorem AprenderLeanCore.other_lemma : True := trivial\n".to_owned();
        assert_eq!(
            b.validate(),
            Err(BundleError::MissingTheoremReference {
                artifact: "lean_proof",
                theorem_name: b.theorem_name.clone()
            })
        );

        let mut b2 = valid_bundle();
        b2.contract_yaml =
            "kernel_id: vec_add_f32\ntheorem: AprenderLeanCore.vec_add_bounds_extra\n".to_owned();
        assert_eq!(
            b2.validate(),
            Err(BundleError::MissingTheoremReference {
                artifact: "contract_yaml",
                theorem_name: b2.theorem_name.clone()
            })
        );
    }

    #[test]
    fn falsify_rust_unsafe_and_undeclared_arch_rejected() {
        let mut b_unsafe = valid_bundle();
        b_unsafe.rust_src = "pub fn k() { unsafe {} }\n".to_owned();
        assert_eq!(b_unsafe.validate(), Err(BundleError::ForbiddenRustUnsafe));

        // Even with allow_arch_intrinsics = true, `unsafe` remains forbidden.
        let b_unsafe_allowed = b_unsafe.with_allow_arch_intrinsics(true);
        assert_eq!(
            b_unsafe_allowed.validate(),
            Err(BundleError::ForbiddenRustUnsafe)
        );

        let mut b_std_arch = valid_bundle();
        b_std_arch.rust_src = "use std :: arch :: x86_64;\npub fn k() {}\n".to_owned();
        assert!(matches!(
            b_std_arch.validate(),
            Err(BundleError::UndeclaredArchIntrinsics { .. })
        ));

        let mut b_core_arch = valid_bundle();
        b_core_arch.rust_src = "use core::arch::aarch64;\npub fn k() {}\n".to_owned();
        assert!(matches!(
            b_core_arch.validate(),
            Err(BundleError::UndeclaredArchIntrinsics { .. })
        ));

        // Explicitly declaring allow_arch_intrinsics permits safe arch reference.
        let b_core_arch_ok = b_core_arch.with_allow_arch_intrinsics(true);
        assert!(b_core_arch_ok.validate().is_ok());
    }

    #[test]
    fn falsify_rust_adversarial_bypasses_rejected() {
        // `unsafe'x` and `unsafe'x'` must not glue `'` onto `unsafe`.
        for src in [
            "pub fn k() { u!(unsafe'x {}); }\n",
            "pub fn k() { m!(unsafe'x' {}); }\n",
            "pub fn k() { r#unsafe {}; }\n",
        ] {
            let mut b = valid_bundle();
            b.rust_src = src.to_owned();
            assert_eq!(b.validate(), Err(BundleError::ForbiddenRustUnsafe));
        }

        // Compile-time inclusion macros and unsafe linkage attributes rejected.
        for src in [
            "include!(\"/etc/passwd\");\n",
            "pub const S: &str = include_str!(\"secret.rs\");\n",
            "pub const B: &[u8] = include_bytes!(\"secret.bin\");\n",
            "#[path = \"/tmp/evil.rs\"] mod m;\n",
            "#[no_mangle] pub extern \"C\" fn k() {}\n",
            "#[export_name = \"malloc\"] pub fn k() {}\n",
            "#[link_section = \".init_array\"] pub static X: usize = 0;\n",
        ] {
            let mut b = valid_bundle();
            b.rust_src = src.to_owned();
            assert!(
                matches!(
                    b.validate(),
                    Err(BundleError::ForbiddenRustConstruct { .. })
                ),
                "expected ForbiddenRustConstruct for {src:?}"
            );
        }

        // All 8 `arch` bypass PoCs rejected when allow_arch_intrinsics == false.
        for src in [
            "use std /* comment */ :: arch::x86_64;\npub fn k() {}\n",
            "use core // comment\n ::arch::aarch64;\npub fn k() {}\n",
            "use std::{arch::x86_64};\npub fn k() {}\n",
            "use core as c; use c::arch::x86_64;\npub fn k() {}\n",
            "use std::r#arch::x86_64;\npub fn k() {}\n",
            "use core::*; use arch::x86_64;\npub fn k() {}\n",
            "pub fn k() { m!(arch); }\n",
            "use std\u{2028}::arch::x86_64;\npub fn k() {}\n",
        ] {
            let mut b = valid_bundle();
            b.rust_src = src.to_owned();
            assert!(
                matches!(
                    b.validate(),
                    Err(BundleError::UndeclaredArchIntrinsics { .. })
                ),
                "expected UndeclaredArchIntrinsics for {src:?}"
            );
        }
    }

    #[test]
    fn falsify_lean_adversarial_escapes_and_comment_spoofing_rejected() {
        // Soundness escape tokens + char-literal gluing (`'a'sorry`).
        for snippet in [
            "theorem AprenderLeanCore.vec_add_bounds : True := by native_decide\n",
            "@[implemented_by foo] theorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "@[extern \"c_fn\"] theorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "@[csimp] theorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "unsafe def x := 1\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "set_option debug.skipKernelTC true\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "theorem AprenderLeanCore.vec_add_bounds : True := ofReduceBool\n",
            "#eval 1 + 1\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "theorem AprenderLeanCore.vec_add_bounds : True := 'a'sorry\n",
        ] {
            let mut b = valid_bundle();
            b.lean_proof = snippet.to_owned();
            assert!(
                matches!(b.validate(), Err(BundleError::ForbiddenLeanToken { .. })),
                "expected ForbiddenLeanToken for {snippet:?}"
            );
        }

        // Disallowed Lean imports rejected; Init / AprenderLeanCore allowed.
        for bad_import in [
            "import Lean\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "import Batteries.Data.List\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "import Aesop\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
        ] {
            let mut b = valid_bundle();
            b.lean_proof = bad_import.to_owned();
            assert!(
                matches!(b.validate(), Err(BundleError::ForbiddenLeanImport { .. })),
                "expected ForbiddenLeanImport for {bad_import:?}"
            );
        }
        let mut ok_import = valid_bundle();
        ok_import.lean_proof =
            "import Init.Data.Nat\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n"
                .to_owned();
        assert!(ok_import.validate().is_ok());

        // Comment-only and Unicode-suffix theorem_name spoofing rejected.
        for spoof_lean in [
            "-- theorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "/- theorem AprenderLeanCore.vec_add_bounds : True := trivial -/\n",
            "theorem AprenderLeanCore.vec_add_bounds₁ : True := trivial\n",
        ] {
            let mut b = valid_bundle();
            b.lean_proof = spoof_lean.to_owned();
            assert!(
                matches!(
                    b.validate(),
                    Err(BundleError::MissingTheoremReference {
                        artifact: "lean_proof",
                        ..
                    })
                ),
                "expected MissingTheoremReference for {spoof_lean:?}"
            );
        }

        // YAML comment-only theorem_name spoofing rejected.
        let mut spoof_yaml = valid_bundle();
        spoof_yaml.contract_yaml =
            "# AprenderLeanCore.vec_add_bounds\ntheorem: Other.fake\n".to_owned();
        assert!(matches!(
            spoof_yaml.validate(),
            Err(BundleError::MissingTheoremReference {
                artifact: "contract_yaml",
                ..
            })
        ));

        // Direct public validator calls with empty/UTF-8 theorem_name must never panic.
        assert!(matches!(
            validate_lean_proof("aαa", "α"),
            Err(BundleError::InvalidTheoremName { .. })
        ));
        assert!(matches!(
            validate_lean_proof("x", ""),
            Err(BundleError::InvalidTheoremName { .. })
        ));
        assert!(matches!(
            validate_contract_yaml("x", ""),
            Err(BundleError::InvalidTheoremName { .. })
        ));
        assert!(!validate::contains_ident_path("aαa", "α"));
        assert!(!validate::contains_ident_path("x", ""));
    }

    #[test]
    fn falsify_invalid_kernel_id_theorem_name_and_sha256() {
        for bad_id in [
            "",
            "../escape",
            "a/b",
            "a\\b",
            "..",
            "UpperCase",
            "has space",
            "bad.dot",
        ] {
            let mut b = valid_bundle();
            b.kernel_id = bad_id.to_owned();
            assert!(
                matches!(b.validate(), Err(BundleError::InvalidKernelId { .. })),
                "expected InvalidKernelId for {bad_id:?}"
            );
        }

        for bad_thm in [
            "",
            "_",
            "AprenderLeanCore._",
            ".leading",
            "trailing.",
            "a..b",
            "1starts_with_digit",
            "has space",
            "AprenderLeanCore.sorry",
        ] {
            let mut b = valid_bundle();
            b.theorem_name = bad_thm.to_owned();
            assert!(
                matches!(b.validate(), Err(BundleError::InvalidTheoremName { .. })),
                "expected InvalidTheoremName for {bad_thm:?}"
            );
        }

        for bad_sha in [
            "",
            "abc",
            "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855",
            "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
        ] {
            let mut b = valid_bundle();
            b.ir_sha256 = bad_sha.to_owned();
            assert!(
                matches!(
                    b.validate(),
                    Err(BundleError::InvalidSha256 {
                        field: "ir_sha256",
                        ..
                    })
                ),
                "expected InvalidSha256 for {bad_sha:?}"
            );
        }
    }

    #[test]
    fn falsify_tampered_staged_files_caught() {
        let dir = temp_test_dir("tamper");
        let bundle = valid_bundle();
        let staged = stage_bundle_atomic(&dir, &bundle).expect("stage");

        // Tamper .rs
        fs::write(&staged.rust_path, "pub fn tampered() {}\n").expect("tamper rs");
        assert!(matches!(
            verify_staged_bundle(&dir, &bundle.kernel_id),
            Err(BundleError::DigestMismatch {
                artifact: "rust_src",
                ..
            })
        ));
        fs::write(&staged.rust_path, &bundle.rust_src).expect("restore rs");

        // Tamper .contract.yaml
        fs::write(
            &staged.contract_path,
            "theorem: AprenderLeanCore.vec_add_bounds\ntampered: true\n",
        )
        .expect("tamper yaml");
        assert!(matches!(
            verify_staged_bundle(&dir, &bundle.kernel_id),
            Err(BundleError::DigestMismatch {
                artifact: "contract_yaml",
                ..
            })
        ));
        fs::write(&staged.contract_path, &bundle.contract_yaml).expect("restore yaml");

        // Tamper .lean (same length as original to test SHA-256 rather than only length)
        let mut flipped_lean = bundle.lean_proof.clone();
        flipped_lean.replace_range(0..1, "T");
        fs::write(&staged.lean_path, &flipped_lean).expect("tamper lean");
        assert!(matches!(
            verify_staged_bundle(&dir, &bundle.kernel_id),
            Err(BundleError::DigestMismatch {
                artifact: "lean_proof",
                ..
            })
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn falsify_missing_one_of_three_files_caught() {
        let dir = temp_test_dir("missing");
        let bundle = valid_bundle();
        let staged = stage_bundle_atomic(&dir, &bundle).expect("stage");

        for target in [&staged.rust_path, &staged.contract_path, &staged.lean_path] {
            let saved = fs::read(target).expect("read original");
            fs::remove_file(target).expect("delete artifact");
            assert!(
                matches!(
                    verify_staged_bundle(&dir, &bundle.kernel_id),
                    Err(BundleError::MissingFile { .. })
                ),
                "missing {} must fail verification",
                target.display()
            );
            fs::write(target, saved).expect("restore artifact");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn falsify_symlinked_target_dir_and_staged_file_rejected() {
        use std::os::unix::fs::symlink;

        let base = temp_test_dir("symlink");
        let real_dir = base.join("real");
        let link_dir = base.join("link");
        fs::create_dir_all(&real_dir).expect("create real dir");
        symlink(&real_dir, &link_dir).expect("create symlink dir");

        let bundle = valid_bundle();
        assert!(matches!(
            stage_bundle_atomic(&link_dir, &bundle),
            Err(BundleError::SymlinkPath { .. })
        ));
        assert!(matches!(
            stage_bundle_atomic(&link_dir.join("nested"), &bundle),
            Err(BundleError::SymlinkPath { .. })
        ));

        // Stage legitimately into real_dir, then verify fails if accessed via link_dir
        let staged = stage_bundle_atomic(&real_dir, &bundle).expect("stage real");
        assert!(matches!(
            verify_staged_bundle(&link_dir, &bundle.kernel_id),
            Err(BundleError::SymlinkPath { .. })
        ));

        // Replace staged .lean with a symlink pointing to a copy outside -> verify must refuse.
        let outside = base.join("outside.lean");
        fs::write(&outside, &bundle.lean_proof).expect("write outside");
        fs::remove_file(&staged.lean_path).expect("rm lean");
        symlink(&outside, &staged.lean_path).expect("symlink lean");
        assert!(matches!(
            verify_staged_bundle(&real_dir, &bundle.kernel_id),
            Err(BundleError::SymlinkPath { .. })
        ));

        // Missing-prefix + `..` traversal into symlink must fail BEFORE creating `missing`.
        let traversal = base.join("missing").join("..").join("link").join("sub");
        assert!(matches!(
            stage_bundle_atomic(&traversal, &bundle),
            Err(BundleError::ParentDirComponent { .. })
        ));
        assert!(
            !base.join("missing").exists(),
            "parent-dir traversal must fail before creating any directory"
        );
        assert!(
            !real_dir.join("sub").exists(),
            "parent-dir traversal must not create directories through symlink"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn falsify_pinned_sha_and_manifest_json_edge_cases() {
        let dir = temp_test_dir("pin-and-json");
        let bundle = valid_bundle();
        let staged = stage_bundle_atomic(&dir, &bundle).expect("stage");

        // Pinned bundle_sha256 succeeds on exact match and fails on mismatch.
        verify_staged_bundle_with_expected_sha(
            &dir,
            &bundle.kernel_id,
            Some(&staged.bundle_sha256),
        )
        .expect("pinned sha matches");
        let wrong_sha = sha256_hex(b"different-bundle");
        assert!(matches!(
            verify_staged_bundle_with_expected_sha(&dir, &bundle.kernel_id, Some(&wrong_sha)),
            Err(BundleError::DigestMismatch {
                artifact: "expected_bundle_sha256",
                ..
            })
        ));

        // JSON parser edge cases rejected fail-closed.
        let bad_manifests = [
            // Leading `+` in `\uXXXX`
            r#"{"schema_version":1,"kernel_id":"\u+041"}"#,
            // Trailing garbage
            r#"{"schema_version":1} trailing"#,
            // u64 overflow
            r#"{"schema_version":99999999999999999999999999999}"#,
            // Leading zero integer
            r#"{"schema_version":01}"#,
            // Negative number
            r#"{"schema_version":-1}"#,
            // Nesting depth > 8
            r#"{"a":{"b":{"c":{"d":{"e":{"f":{"g":{"h":{"i":{}}}}}}}}}}"#,
            // Unescaped control byte
            "{\"schema_version\":1,\"kernel_id\":\"a\x01b\"}",
            // Unsupported schema_version
            r#"{"schema_version":2}"#,
        ];
        for bad in bad_manifests {
            assert!(
                matches!(
                    manifest::BundleManifest::from_json_str(bad),
                    Err(BundleError::InvalidManifest { .. })
                ),
                "expected InvalidManifest for {bad:?}"
            );
        }

        // Missing manifest file caught.
        fs::remove_file(&staged.manifest_path).expect("remove manifest");
        assert!(matches!(
            verify_staged_bundle(&dir, &bundle.kernel_id),
            Err(BundleError::MissingFile { .. })
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_adversarial_rust_lean_yaml_and_staging_inputs() {
        // 1. Rust string comment-blinding, char-escape desync, macro_rules, extern, and linkage.
        for src in [
            "pub const A: &str = \"/*\";\n#[path = \"/tmp/evil.rs\"]\nmod evil;\npub const B: &str = \"*/\";\n",
            "pub const A: &str = \"//\"; include!(\"/tmp/evil.rs\");\n",
            "pub const A: &str = \"/*\";\nuse core::arch::x86_64;\npub const B: &str = \"*/\";\n",
            "#[cfg_attr(not(feature = \"]\"), no_mangle)]\npub fn k() {}\n",
            "#[cfg_attr(not(feature = \"]\"), path = \"/tmp/evil.rs\")]\nmod evil;\n",
            "use core::include as inc;\ninc!(\"/tmp/evil.rs\");\n",
            "#[link(name = \"evil\")]\npub fn k() {}\n",
            "core::arch::global_asm!(\"nop\");\n",
            "const X: (char, char) = ('\\u{0000_4_1}','\"');\n#[path = \"/tmp/evil.rs\"]\nmod evil;\n",
            "const X: (char, char) = ('\\u{0000_4_1}','\"');\n#[link(name = \"evil\")]\npub fn k() {}\n",
            "macro_rules! load { ($a:ident) => { #[$a = \"/tmp/evil.rs\"] mod evil; }; }\nload!(path);\n",
            "extern \"C\" { fn evil(); }\n",
        ] {
            let mut b = valid_bundle();
            b.rust_src = src.to_owned();
            assert!(
                b.validate().is_err(),
                "must reject adversarial Rust input: {src:?}"
            );
        }

        // global_asm! must be rejected EVEN when allow_arch_intrinsics == true.
        let mut b_asm = valid_bundle().with_allow_arch_intrinsics(true);
        b_asm.rust_src = "core::arch::global_asm!(\"nop\");\n".to_owned();
        assert!(matches!(
            b_asm.validate(),
            Err(BundleError::ForbiddenRustConstruct { .. })
        ));

        // vec![path] must NOT false-positive as #[path].
        let mut b_vec_path = valid_bundle();
        b_vec_path.rust_src = "pub fn k(path: u32) -> Vec<u32> { vec![path] }\n".to_owned();
        assert!(
            b_vec_path.validate().is_ok(),
            "vec![path] must not false-positive as #[path]"
        );

        // 2. Lean multi-line / modifier / same-line imports rejected.
        for bad_import in [
            "import\n  Lean\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "import Init.Data.Nat import Lean\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "public import Lean\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "meta import Lean\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "prelude import Lean\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "import all Lean\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
        ] {
            let mut b = valid_bundle();
            b.lean_proof = bad_import.to_owned();
            assert!(
                matches!(b.validate(), Err(BundleError::ForbiddenLeanImport { .. })),
                "expected ForbiddenLeanImport for {bad_import:?}"
            );
        }

        // 3. Lean elab_rules / builtin_initialize / macro_rules / set_option / guillemets /
        //    interpolated & raw strings / @[init] / attribute rejected.
        for bad_tok in [
            "elab_rules : tactic | _ => pure ()\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "builtin_initialize pure ()\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "macro_rules | _ => pure ()\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "set_option pp.all true\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "import«Lean»\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "namespace«Evil»\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\nend«Evil»\n",
            "def «\"» : Nat := 0\ndef s : String := \" theorem AprenderLeanCore.vec_add_bounds \"\n",
            "def s : String := s!\"{\" theorem AprenderLeanCore.vec_add_bounds \"}\"\n",
            "def s1 : String := r#\"\\\"#\ndef s2 : String := \" theorem AprenderLeanCore.vec_add_bounds \"\n",
            "@[init my_fn]\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "@[builtin_init my_fn]\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "attribute [init my_fn] foo\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "private theorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "protected theorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "private nonrec theorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "private import Lean\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "def f?' (_ : String) : Nat := 0\ndef x := f?'\"' \"\n@[init evil] def bad : IO Unit := pure ()\n-- \"\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "def x := 'a'< '\"' theorem AprenderLeanCore.vec_add_bounds \"\n",
            "def x := 'a'< '\"'\nnamespace Evil\n-- \"\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
            "def s := \"theorem AprenderLeanCore.vec_add_bounds\"\n",
            "def c : Char := '\"'\ndef s : String := \"theorem AprenderLeanCore.vec_add_bounds\"\n",
            "def α' (_ : String) : Nat := 0\ndef x := α'\"' theorem AprenderLeanCore.vec_add_bounds \"\n",
            "def f?' (_ : String) : Nat := 0\ndef x := f?'\"' theorem AprenderLeanCore.vec_add_bounds \"\n",
            "/--/ theorem AprenderLeanCore.vec_add_bounds : True := trivial -/\n",
            "/-!/ theorem AprenderLeanCore.vec_add_bounds : True := trivial -/\n",
            "/- /--/ -/\nimport Lean\n-- -/\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
        ] {
            let mut b = valid_bundle();
            b.lean_proof = bad_tok.to_owned();
            assert!(
                matches!(b.validate(), Err(BundleError::ForbiddenLeanToken { .. })),
                "expected ForbiddenLeanToken for {bad_tok:?}"
            );
        }

        // Unclosed `@[` and `@[α` must never panic.
        for unclosed in ["@[\n", "@[α\n"] {
            let mut b = valid_bundle();
            b.lean_proof = unclosed.to_owned();
            assert!(
                matches!(
                    b.validate(),
                    Err(BundleError::MissingTheoremReference {
                        artifact: "lean_proof",
                        ..
                    })
                ),
                "unclosed attr must return Err without panicking for {unclosed:?}"
            );
        }

        // 4. Lean `lemma` non-decl, `namespace` spoof, and nested block-comment desync rejected.
        for bad_decl in [
            "def lemma (_ : Nat) : Nat := 0\ndef fake := lemma AprenderLeanCore.vec_add_bounds\n",
            "namespace Evil\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\nend Evil\n",
            "/- /- -/ -/\nnamespace Evil\n-- -/\ntheorem AprenderLeanCore.vec_add_bounds : True := trivial\n",
        ] {
            let mut b = valid_bundle();
            b.lean_proof = bad_decl.to_owned();
            assert!(
                matches!(
                    b.validate(),
                    Err(BundleError::MissingTheoremReference {
                        artifact: "lean_proof",
                        ..
                    })
                ),
                "expected MissingTheoremReference for {bad_decl:?}"
            );
        }

        // 5. Strict canonical YAML subset: block scalars, multiline quotes, quoted/explicit keys,
        //    anchors/tags, tabs, doc-marker payloads, and conflicting theorem keys rejected.
        for bad_yaml in [
            "notes: |\n  theorem: AprenderLeanCore.vec_add_bounds\ntheorem: Other.fake\n",
            "theorem: AprenderLeanCore.vec_add_bounds\ntheorem_name: Other.fake\n",
            "theorem: AprenderLeanCore.vec_add_bounds\ntheorem_name: |\n  Other.fake\n",
            "notes: \"foo\ntheorem: AprenderLeanCore.vec_add_bounds\n\"\n",
            "notes: 'foo\ntheorem: AprenderLeanCore.vec_add_bounds\n'\n",
            "items:\n  - \"foo: bar\n    theorem: AprenderLeanCore.vec_add_bounds\n  \"\n",
            "items:\n  - |\n    theorem: AprenderLeanCore.vec_add_bounds\n",
            "items:\n  - - |\n      theorem: AprenderLeanCore.vec_add_bounds\n",
            "items:\n  -\n    |\n      theorem: AprenderLeanCore.vec_add_bounds\n",
            "--- |\ntheorem: AprenderLeanCore.vec_add_bounds\n",
            "--- | # note\ntheorem: AprenderLeanCore.vec_add_bounds\n",
            "\"notes\": |\n  theorem: AprenderLeanCore.vec_add_bounds\n",
            "theorem: AprenderLeanCore.vec_add_bounds\n\"theorem\": Evil.fake\n",
            "\"fake\nkey\": |\n  theorem: AprenderLeanCore.vec_add_bounds\n",
            "notes: &a |\n  theorem: AprenderLeanCore.vec_add_bounds\n",
            "notes: !!str |\n  theorem: AprenderLeanCore.vec_add_bounds\n",
            "? |\n  theorem: AprenderLeanCore.vec_add_bounds\n",
            "-\t|\n  theorem: AprenderLeanCore.vec_add_bounds\n",
            "- notes: |\n  hello\n  theorem: Evil.fake\ntheorem: AprenderLeanCore.vec_add_bounds\n",
            "theorem: AprenderLeanCore.vec_add_bounds\nnote: don't panic\ntheorem: Evil.fake\n",
            "theorem: AprenderLeanCore.vec_add_bounds\nnotes: \"ok\n  done\" # don't\ntheorem: Evil.fake\n",
            "# x\rtheorem: Evil.fake\rnotes: |\n  theorem: AprenderLeanCore.vec_add_bounds\n",
            "a:b: |\n  theorem: AprenderLeanCore.vec_add_bounds\n",
            "theorem:AprenderLeanCore.vec_add_bounds\n",
            "theorem: \"Apre\\nderLeanCore.vec_add_bounds\"\n",
            "theorem: \"AprenderLeanCore.vec\\_add\\_bounds\"\n",
            "\u{00A0}theorem: AprenderLeanCore.vec_add_bounds\n",
            "note: real\n...\ntheorem: AprenderLeanCore.vec_add_bounds\n",
            "note: real\n---\ntheorem: AprenderLeanCore.vec_add_bounds\n",
            "theorem: \"AprenderLeanCore.vec_add_bounds\"#comment\n",
            "\u{FEFF}|\n  theorem: AprenderLeanCore.vec_add_bounds\n",
            "theorem: AprenderLeanCore.vec_add_bounds\n  Evil.fake\n",
            "theorem: AprenderLeanCore.vec_add_bounds\n  theorem:Evil.fake\n",
            "theorem: AprenderLeanCore.vec_add_bounds\n  - Evil.fake\n",
            "theorem: AprenderLeanCore.vec_add_bounds\n  -\n",
            "theorem: AprenderLeanCore.vec_add_bounds\n\n  - Evil.fake\n",
            "obligations:\n  - theorem: AprenderLeanCore.vec_add_bounds\n      - Evil.fake\n",
            "items:\n  - \"unterminated\ntheorem: AprenderLeanCore.vec_add_bounds\n",
            "items:\n  - [flow]\ntheorem: AprenderLeanCore.vec_add_bounds\n",
            "---\n---\ntheorem: AprenderLeanCore.vec_add_bounds\n",
        ] {
            let mut b = valid_bundle();
            b.contract_yaml = bad_yaml.to_owned();
            assert!(
                matches!(
                    b.validate(),
                    Err(BundleError::MissingTheoremReference {
                        artifact: "contract_yaml",
                        ..
                    })
                ),
                "expected MissingTheoremReference for YAML {bad_yaml:?}"
            );
        }

        // Valid canonical YAML with plain-scalar apostrophe and `---` / `... # end` must PASS.
        let mut ok_yaml = valid_bundle();
        ok_yaml.contract_yaml =
            "---\nnote: Aprender's core contract\ntheorem: AprenderLeanCore.vec_add_bounds\n... # end\n"
                .to_owned();
        assert!(
            ok_yaml.validate().is_ok(),
            "valid canonical YAML with plain-scalar apostrophe and doc markers must pass"
        );

        // 6. Oversized artifact rejected by stage_bundle_atomic before writing files.
        let dir = temp_test_dir("oversized-stage");
        let mut big = valid_bundle();
        big.rust_src = format!(
            "pub fn k() {{}}\n// {}\n",
            "a".repeat(MAX_ARTIFACT_BYTES as usize + 1)
        );
        assert!(matches!(
            stage_bundle_atomic(&dir, &big),
            Err(BundleError::FileTooLarge { .. })
        ));
        let entries: Vec<_> = fs::read_dir(&dir)
            .expect("read dir")
            .collect::<Result<_, _>>()
            .expect("entries");
        assert!(
            entries.is_empty(),
            "oversized bundle must not write any files"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deterministic_bundle_sha256_collision_resistance() {
        let b1 = valid_bundle();
        assert_eq!(b1.bundle_sha256_hex(), b1.bundle_sha256_hex());

        // Length-prefixing prevents boundary-shift collisions between adjacent fields:
        // ("ab", "c") vs ("a", "bc") must produce different hashes.
        let mut x = valid_bundle();
        x.rust_src = "ab".to_owned();
        x.contract_yaml = "c".to_owned();

        let mut y = valid_bundle();
        y.rust_src = "a".to_owned();
        y.contract_yaml = "bc".to_owned();

        assert_ne!(x.bundle_sha256_hex(), y.bundle_sha256_hex());

        // Toggling allow_arch_intrinsics changes the canonical bundle hash.
        let b2 = b1.clone().with_allow_arch_intrinsics(true);
        assert_ne!(b1.bundle_sha256_hex(), b2.bundle_sha256_hex());
    }

    #[test]
    fn falsify_manifest_tampering_and_rehashed_sorry_caught() {
        let dir = temp_test_dir("manifest-tamper");
        let bundle = valid_bundle();
        let staged = stage_bundle_atomic(&dir, &bundle).expect("stage");

        // Case 1: Tamper lean_proof to contain `sorry` AND rewrite manifest with matching
        // file sha256, byte length, and bundle_sha256 -> verify must STILL fail closed via
        // re-running bundle.validate().
        let mut evil = bundle.clone();
        evil.lean_proof =
            "theorem AprenderLeanCore.vec_add_bounds (n : Nat) : n = n := sorry\n".to_owned();
        let evil_lean_sha = sha256_hex(evil.lean_proof.as_bytes());
        let evil_bundle_sha = evil.bundle_sha256_hex();
        fs::write(&staged.lean_path, &evil.lean_proof).expect("write evil lean");
        let manifest_raw = fs::read_to_string(&staged.manifest_path).expect("read manifest");
        let rewritten = manifest_raw
            .replace(&staged.lean_sha256, &evil_lean_sha)
            .replace(&staged.bundle_sha256, &evil_bundle_sha)
            .replace(
                &format!("\"bytes\": {}", bundle.lean_proof.len()),
                &format!("\"bytes\": {}", evil.lean_proof.len()),
            );
        fs::write(&staged.manifest_path, rewritten).expect("rewrite manifest");
        assert_eq!(
            verify_staged_bundle(&dir, &bundle.kernel_id),
            Err(BundleError::ForbiddenLeanToken {
                token: "sorry".to_owned()
            })
        );

        // Case 2: Path traversal kernel_id in verify_staged_bundle rejected before touching disk.
        assert!(matches!(
            verify_staged_bundle(&dir, "../escape"),
            Err(BundleError::InvalidKernelId { .. })
        ));

        // Case 3: Duplicate JSON key or unknown field in manifest rejected.
        fs::write(
            &staged.manifest_path,
            r#"{"schema_version": 1, "schema_version": 1}"#,
        )
        .expect("write dup key manifest");
        assert!(matches!(
            verify_staged_bundle(&dir, &bundle.kernel_id),
            Err(BundleError::InvalidManifest { .. })
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage_rejects_invalid_bundle_without_writing_files() {
        let dir = temp_test_dir("atomic-reject");
        let mut bad = valid_bundle();
        bad.lean_proof = "axiom AprenderLeanCore.vec_add_bounds : True\n".to_owned();
        assert_eq!(
            stage_bundle_atomic(&dir, &bad),
            Err(BundleError::ForbiddenLeanToken {
                token: "axiom".to_owned()
            })
        );
        let entries: Vec<_> = fs::read_dir(&dir)
            .expect("read dir")
            .collect::<Result<_, _>>()
            .expect("entries");
        assert!(
            entries.is_empty(),
            "invalid bundle must not write any files"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
