//! Error types for kernel bundle validation, staging, and verification.

use std::fmt;
use std::path::PathBuf;

/// Errors returned by kernel bundle validation, atomic staging, and verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BundleError {
    /// `kernel_id` failed slug validation.
    InvalidKernelId { value: String, reason: &'static str },
    /// `theorem_name` failed Lean identifier path validation.
    InvalidTheoremName { value: String, reason: &'static str },
    /// A SHA-256 hex digest failed 64-lowercase-hex validation.
    InvalidSha256 { field: &'static str, value: String },
    /// One of the required bundle source files is empty or whitespace-only.
    EmptyContent { field: &'static str },
    /// A forbidden Lean soundness token appeared in `lean_proof`.
    ForbiddenLeanToken { token: String },
    /// A disallowed Lean `import` module appeared in `lean_proof`.
    ForbiddenLeanImport { module: String },
    /// `theorem_name` was not found as a valid declaration/reference in a required artifact.
    MissingTheoremReference {
        artifact: &'static str,
        theorem_name: String,
    },
    /// `rust_src` contained a forbidden `unsafe` token.
    ForbiddenRustUnsafe,
    /// `rust_src` contained a forbidden compile-time inclusion or linkage attribute.
    ForbiddenRustConstruct { construct: String },
    /// `rust_src` referenced architecture intrinsics (`arch`) without explicit declaration.
    UndeclaredArchIntrinsics { module: &'static str },
    /// A target directory, ancestor component, or staged file is a symlink.
    SymlinkPath { path: PathBuf },
    /// A path contained a disallowed parent-directory (`..`) component.
    ParentDirComponent { path: PathBuf },
    /// The staging target exists but is not a directory.
    NotADirectory { path: PathBuf },
    /// A staged bundle artifact exists but is not a regular file.
    NotAFile { path: PathBuf },
    /// A required staged artifact or manifest is missing on disk.
    MissingFile { path: PathBuf },
    /// A staged file exceeded the strict maximum allowed size.
    FileTooLarge {
        path: PathBuf,
        max_bytes: u64,
        actual_bytes: u64,
    },
    /// Manifest JSON failed strict parsing or schema validation.
    InvalidManifest { reason: String },
    /// Manifest metadata did not match the requested `kernel_id` or expected filename.
    ManifestMismatch {
        field: &'static str,
        expected: String,
        actual: String,
    },
    /// File byte length or SHA-256 digest did not match the staged manifest or pinned digest.
    DigestMismatch {
        artifact: &'static str,
        expected: String,
        actual: String,
    },
    /// Underlying filesystem or UTF-8 I/O failure.
    Io { path: PathBuf, message: String },
}

impl fmt::Display for BundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKernelId { value, reason } => {
                write!(f, "invalid kernel_id {value:?}: {reason}")
            }
            Self::InvalidTheoremName { value, reason } => {
                write!(f, "invalid theorem_name {value:?}: {reason}")
            }
            Self::InvalidSha256 { field, value } => {
                write!(f, "invalid 64-lowercase-hex sha256 for {field}: {value:?}")
            }
            Self::EmptyContent { field } => write!(f, "bundle field {field} must not be empty"),
            Self::ForbiddenLeanToken { token } => {
                write!(f, "forbidden Lean soundness token in lean_proof: {token}")
            }
            Self::ForbiddenLeanImport { module } => {
                write!(f, "forbidden Lean import in lean_proof: {module}")
            }
            Self::MissingTheoremReference {
                artifact,
                theorem_name,
            } => write!(f, "theorem_name {theorem_name:?} not found in {artifact}"),
            Self::ForbiddenRustUnsafe => {
                write!(f, "forbidden `unsafe` token in rust_src")
            }
            Self::ForbiddenRustConstruct { construct } => {
                write!(f, "forbidden Rust construct in rust_src: {construct}")
            }
            Self::UndeclaredArchIntrinsics { module } => write!(
                f,
                "undeclared `{module}` intrinsics usage in rust_src (set allow_arch_intrinsics = true)"
            ),
            Self::SymlinkPath { path } => {
                write!(f, "refusing symlink path: {}", path.display())
            }
            Self::ParentDirComponent { path } => {
                write!(
                    f,
                    "refusing parent-directory component in path: {}",
                    path.display()
                )
            }
            Self::NotADirectory { path } => {
                write!(
                    f,
                    "expected directory, found non-directory: {}",
                    path.display()
                )
            }
            Self::NotAFile { path } => {
                write!(
                    f,
                    "expected regular file, found non-file: {}",
                    path.display()
                )
            }
            Self::MissingFile { path } => {
                write!(f, "missing staged bundle file: {}", path.display())
            }
            Self::FileTooLarge {
                path,
                max_bytes,
                actual_bytes,
            } => write!(
                f,
                "file {} exceeds max size ({actual_bytes} > {max_bytes} bytes)",
                path.display()
            ),
            Self::InvalidManifest { reason } => write!(f, "invalid bundle manifest: {reason}"),
            Self::ManifestMismatch {
                field,
                expected,
                actual,
            } => write!(
                f,
                "manifest mismatch for {field}: expected {expected:?}, found {actual:?}"
            ),
            Self::DigestMismatch {
                artifact,
                expected,
                actual,
            } => write!(
                f,
                "digest mismatch for {artifact}: expected {expected}, actual {actual}"
            ),
            Self::Io { path, message } => {
                write!(f, "I/O error at {}: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for BundleError {}
