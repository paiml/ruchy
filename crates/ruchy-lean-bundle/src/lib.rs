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
pub use stage::{stage_bundle_atomic, verify_staged_bundle, StagedBundle, VerifiedBundle};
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
        assert_eq!(
            b_std_arch.validate(),
            Err(BundleError::UndeclaredArchIntrinsics { module: "std" })
        );

        let mut b_core_arch = valid_bundle();
        b_core_arch.rust_src = "use core::arch::aarch64;\npub fn k() {}\n".to_owned();
        assert_eq!(
            b_core_arch.validate(),
            Err(BundleError::UndeclaredArchIntrinsics { module: "core" })
        );

        // Explicitly declaring allow_arch_intrinsics permits safe arch reference.
        let b_core_arch_ok = b_core_arch.with_allow_arch_intrinsics(true);
        assert!(b_core_arch_ok.validate().is_ok());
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

        let _ = fs::remove_dir_all(&base);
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
