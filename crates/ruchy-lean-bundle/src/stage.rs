//! Atomic staging and fail-closed verification for 3-file kernel bundles.

use crate::error::BundleError;
use crate::manifest::{BundleManifest, FileEntry, MANIFEST_SCHEMA_VERSION, MAX_MANIFEST_BYTES};
use crate::sha256::sha256_hex;
use crate::validate::{validate_kernel_id, validate_sha256_hex};
use crate::KernelBundle;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Maximum permitted byte length for each staged bundle artifact (`.rs`, `.contract.yaml`, `.lean`).
pub const MAX_ARTIFACT_BYTES: u64 = 4 * 1024 * 1024;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Metadata and exact per-file SHA-256 digests of an atomically staged kernel bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedBundle {
    pub kernel_id: String,
    pub theorem_name: String,
    pub ir_sha256: String,
    pub bundle_sha256: String,
    pub rust_path: PathBuf,
    pub rust_sha256: String,
    pub contract_path: PathBuf,
    pub contract_sha256: String,
    pub lean_path: PathBuf,
    pub lean_sha256: String,
    pub manifest_path: PathBuf,
    pub manifest_sha256: String,
}

/// Re-read and fully verified kernel bundle recovered from disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedBundle {
    pub bundle: KernelBundle,
    pub staged: StagedBundle,
}

/// Atomically stage a validated 3-file kernel bundle plus its integrity manifest into `dir`.
///
/// Validates `bundle` first, refuses `..` components and symlinked target directories or files,
/// creates missing directory components one step at a time while checking `symlink_metadata`,
/// writes `<kernel_id>.rs`, `<kernel_id>.contract.yaml`, `<kernel_id>.lean`, and
/// `<kernel_id>.manifest.json` via unique temp files + `sync_all` + `rename` + parent dir `fsync`,
/// cleaning up temp files on failure without deleting pre-existing valid files.
pub fn stage_bundle_atomic(dir: &Path, bundle: &KernelBundle) -> Result<StagedBundle, BundleError> {
    bundle.validate()?;
    ensure_safe_dir(dir, false)?;

    let rust_name = format!("{}.rs", bundle.kernel_id);
    let contract_name = format!("{}.contract.yaml", bundle.kernel_id);
    let lean_name = format!("{}.lean", bundle.kernel_id);
    let manifest_name = format!("{}.manifest.json", bundle.kernel_id);

    let rust_path = dir.join(&rust_name);
    let contract_path = dir.join(&contract_name);
    let lean_path = dir.join(&lean_name);
    let manifest_path = dir.join(&manifest_name);

    for target in [&rust_path, &contract_path, &lean_path, &manifest_path] {
        ensure_target_not_symlink_or_dir(target)?;
    }

    let rust_bytes = bundle.rust_src.as_bytes();
    let contract_bytes = bundle.contract_yaml.as_bytes();
    let lean_bytes = bundle.lean_proof.as_bytes();

    check_artifact_size(&rust_path, rust_bytes.len() as u64, MAX_ARTIFACT_BYTES)?;
    check_artifact_size(
        &contract_path,
        contract_bytes.len() as u64,
        MAX_ARTIFACT_BYTES,
    )?;
    check_artifact_size(&lean_path, lean_bytes.len() as u64, MAX_ARTIFACT_BYTES)?;

    let rust_sha256 = sha256_hex(rust_bytes);
    let contract_sha256 = sha256_hex(contract_bytes);
    let lean_sha256 = sha256_hex(lean_bytes);
    let bundle_sha256 = bundle.bundle_sha256_hex();

    let manifest = BundleManifest {
        schema_version: MANIFEST_SCHEMA_VERSION,
        kernel_id: bundle.kernel_id.clone(),
        theorem_name: bundle.theorem_name.clone(),
        ir_sha256: bundle.ir_sha256.clone(),
        allow_arch_intrinsics: bundle.allow_arch_intrinsics,
        bundle_sha256: bundle_sha256.clone(),
        rust: FileEntry {
            filename: rust_name,
            sha256: rust_sha256.clone(),
            bytes: rust_bytes.len() as u64,
        },
        contract_yaml: FileEntry {
            filename: contract_name,
            sha256: contract_sha256.clone(),
            bytes: contract_bytes.len() as u64,
        },
        lean_proof: FileEntry {
            filename: lean_name,
            sha256: lean_sha256.clone(),
            bytes: lean_bytes.len() as u64,
        },
    };
    let manifest_json = manifest.to_json_string();
    let manifest_bytes = manifest_json.as_bytes();
    check_artifact_size(
        &manifest_path,
        manifest_bytes.len() as u64,
        MAX_MANIFEST_BYTES as u64,
    )?;
    let manifest_sha256 = sha256_hex(manifest_bytes);

    let specs: [(&Path, &str, &[u8]); 4] = [
        (&rust_path, "rs", rust_bytes),
        (&contract_path, "contract.yaml", contract_bytes),
        (&lean_path, "lean", lean_bytes),
        (&manifest_path, "manifest.json", manifest_bytes),
    ];

    let staged_temps = write_staged_temps(dir, &bundle.kernel_id, &specs)?;
    commit_staged_temps(dir, &staged_temps)?;

    Ok(StagedBundle {
        kernel_id: bundle.kernel_id.clone(),
        theorem_name: bundle.theorem_name.clone(),
        ir_sha256: bundle.ir_sha256.clone(),
        bundle_sha256,
        rust_path,
        rust_sha256,
        contract_path,
        contract_sha256,
        lean_path,
        lean_sha256,
        manifest_path,
        manifest_sha256,
    })
}

/// Re-read and verify all 3 staged bundle files plus `<kernel_id>.manifest.json` from `dir`.
///
/// Fails closed if `dir` or any artifact is a symlink, if any file is missing or oversized, if
/// any byte length or SHA-256 digest differs from the manifest, or if any bundle validation
/// invariant fails.
///
/// Note: Callers verifying bundles stored in untrusted or shared directories should pin the
/// expected `bundle_sha256` externally via [`verify_staged_bundle_with_expected_sha`].
pub fn verify_staged_bundle(dir: &Path, kernel_id: &str) -> Result<VerifiedBundle, BundleError> {
    verify_staged_bundle_with_expected_sha(dir, kernel_id, None)
}

/// Re-read and verify a staged bundle, optionally pinning an externally trusted
/// `expected_bundle_sha256` digest to prevent manifest substitution or policy downgrade.
pub fn verify_staged_bundle_with_expected_sha(
    dir: &Path,
    kernel_id: &str,
    expected_bundle_sha256: Option<&str>,
) -> Result<VerifiedBundle, BundleError> {
    validate_kernel_id(kernel_id)?;
    if let Some(expected) = expected_bundle_sha256 {
        validate_sha256_hex(expected, "expected_bundle_sha256")?;
    }
    ensure_safe_dir(dir, true)?;

    let expected_rust_name = format!("{kernel_id}.rs");
    let expected_contract_name = format!("{kernel_id}.contract.yaml");
    let expected_lean_name = format!("{kernel_id}.lean");
    let manifest_name = format!("{kernel_id}.manifest.json");

    let rust_path = dir.join(&expected_rust_name);
    let contract_path = dir.join(&expected_contract_name);
    let lean_path = dir.join(&expected_lean_name);
    let manifest_path = dir.join(&manifest_name);

    let manifest_raw = read_regular_utf8_file(&manifest_path, MAX_MANIFEST_BYTES as u64)?;
    let manifest_sha256 = sha256_hex(manifest_raw.as_bytes());
    let manifest = BundleManifest::from_json_str(&manifest_raw)?;

    if manifest.kernel_id != kernel_id {
        return Err(BundleError::ManifestMismatch {
            field: "kernel_id",
            expected: kernel_id.to_owned(),
            actual: manifest.kernel_id,
        });
    }
    check_filename(
        "files.rust.filename",
        &expected_rust_name,
        &manifest.rust.filename,
    )?;
    check_filename(
        "files.contract_yaml.filename",
        &expected_contract_name,
        &manifest.contract_yaml.filename,
    )?;
    check_filename(
        "files.lean_proof.filename",
        &expected_lean_name,
        &manifest.lean_proof.filename,
    )?;

    let rust_src = read_regular_utf8_file(&rust_path, MAX_ARTIFACT_BYTES)?;
    let contract_yaml = read_regular_utf8_file(&contract_path, MAX_ARTIFACT_BYTES)?;
    let lean_proof = read_regular_utf8_file(&lean_path, MAX_ARTIFACT_BYTES)?;

    let rust_sha256 = verify_file_integrity("rust_src", &rust_src, &manifest.rust)?;
    let contract_sha256 =
        verify_file_integrity("contract_yaml", &contract_yaml, &manifest.contract_yaml)?;
    let lean_sha256 = verify_file_integrity("lean_proof", &lean_proof, &manifest.lean_proof)?;

    let bundle = KernelBundle {
        kernel_id: manifest.kernel_id,
        theorem_name: manifest.theorem_name,
        ir_sha256: manifest.ir_sha256,
        rust_src,
        contract_yaml,
        lean_proof,
        allow_arch_intrinsics: manifest.allow_arch_intrinsics,
    };

    // Re-run all strict bundle invariants on the re-read artifacts.
    bundle.validate()?;

    let computed_bundle_sha256 = bundle.bundle_sha256_hex();
    if computed_bundle_sha256 != manifest.bundle_sha256 {
        return Err(BundleError::DigestMismatch {
            artifact: "bundle_sha256",
            expected: manifest.bundle_sha256,
            actual: computed_bundle_sha256,
        });
    }
    if let Some(expected) = expected_bundle_sha256 {
        if computed_bundle_sha256 != expected {
            return Err(BundleError::DigestMismatch {
                artifact: "expected_bundle_sha256",
                expected: expected.to_owned(),
                actual: computed_bundle_sha256,
            });
        }
    }

    let staged = StagedBundle {
        kernel_id: bundle.kernel_id.clone(),
        theorem_name: bundle.theorem_name.clone(),
        ir_sha256: bundle.ir_sha256.clone(),
        bundle_sha256: computed_bundle_sha256,
        rust_path,
        rust_sha256,
        contract_path,
        contract_sha256,
        lean_path,
        lean_sha256,
        manifest_path,
        manifest_sha256,
    };

    Ok(VerifiedBundle { bundle, staged })
}

fn check_filename(field: &'static str, expected: &str, actual: &str) -> Result<(), BundleError> {
    if expected != actual {
        return Err(BundleError::ManifestMismatch {
            field,
            expected: expected.to_owned(),
            actual: actual.to_owned(),
        });
    }
    Ok(())
}

fn verify_file_integrity(
    artifact: &'static str,
    contents: &str,
    entry: &FileEntry,
) -> Result<String, BundleError> {
    let actual_len = contents.len() as u64;
    if actual_len != entry.bytes {
        return Err(BundleError::DigestMismatch {
            artifact,
            expected: format!("{} bytes", entry.bytes),
            actual: format!("{actual_len} bytes"),
        });
    }
    let actual_sha = sha256_hex(contents.as_bytes());
    if actual_sha != entry.sha256 {
        return Err(BundleError::DigestMismatch {
            artifact,
            expected: entry.sha256.clone(),
            actual: actual_sha,
        });
    }
    Ok(actual_sha)
}

fn write_staged_temps(
    dir: &Path,
    kernel_id: &str,
    specs: &[(&Path, &str, &[u8]); 4],
) -> Result<Vec<(PathBuf, PathBuf)>, BundleError> {
    let mut staged_temps = Vec::with_capacity(4);
    for &(final_path, tag, contents) in specs {
        match write_unique_temp(dir, kernel_id, tag, contents) {
            Ok(tmp_path) => staged_temps.push((tmp_path, final_path.to_path_buf())),
            Err(err) => {
                cleanup_temp_pairs(&staged_temps);
                return Err(err);
            }
        }
    }
    Ok(staged_temps)
}

fn commit_staged_temps(dir: &Path, staged_temps: &[(PathBuf, PathBuf)]) -> Result<(), BundleError> {
    if let Err(err) = ensure_safe_dir(dir, true) {
        cleanup_temp_pairs(staged_temps);
        return Err(err);
    }
    for (idx, (tmp_path, final_path)) in staged_temps.iter().enumerate() {
        if let Err(e) = fs::rename(tmp_path, final_path) {
            cleanup_temp_pairs(&staged_temps[idx..]);
            return Err(BundleError::Io {
                path: final_path.clone(),
                message: e.to_string(),
            });
        }
    }
    sync_dir_best_effort(dir);
    Ok(())
}

fn sync_dir_best_effort(dir: &Path) {
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
}

fn cleanup_temp_pairs(pairs: &[(PathBuf, PathBuf)]) {
    for (tmp, _) in pairs {
        let _ = fs::remove_file(tmp);
    }
}

/// First reject `..` across ALL components, then walk component-by-component verifying no
/// symlinks (creating missing directories one component at a time when `!must_exist`).
fn ensure_safe_dir(dir: &Path, must_exist: bool) -> Result<(), BundleError> {
    if dir.as_os_str().is_empty() {
        return Err(BundleError::NotADirectory {
            path: dir.to_path_buf(),
        });
    }
    for comp in dir.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(BundleError::ParentDirComponent {
                path: dir.to_path_buf(),
            });
        }
    }

    let components: Vec<Component<'_>> = dir.components().collect();
    let last_idx = components.len().saturating_sub(1);
    let mut prefix = PathBuf::new();

    for (idx, comp) in components.iter().enumerate() {
        prefix.push(comp.as_os_str());
        if matches!(comp, Component::RootDir | Component::Prefix(_)) {
            continue;
        }
        let is_final = idx == last_idx;
        ensure_dir_component(&prefix, must_exist, is_final)?;
    }
    Ok(())
}

fn check_artifact_size(path: &Path, actual_bytes: u64, max_bytes: u64) -> Result<(), BundleError> {
    if actual_bytes > max_bytes {
        return Err(BundleError::FileTooLarge {
            path: path.to_path_buf(),
            max_bytes,
            actual_bytes,
        });
    }
    Ok(())
}

fn ensure_dir_component(
    prefix: &Path,
    must_exist: bool,
    is_final: bool,
) -> Result<(), BundleError> {
    match fs::symlink_metadata(prefix) {
        Ok(meta) => check_existing_dir_component(prefix, &meta, is_final),
        Err(e) if e.kind() == io::ErrorKind::NotFound && !must_exist => {
            create_and_verify_dir(prefix)
        }
        Err(e) => Err(BundleError::Io {
            path: prefix.to_path_buf(),
            message: e.to_string(),
        }),
    }
}

fn check_existing_dir_component(
    prefix: &Path,
    meta: &fs::Metadata,
    is_final: bool,
) -> Result<(), BundleError> {
    if meta.file_type().is_symlink() {
        if !is_final && is_os_standard_root_symlink(prefix) {
            return Ok(());
        }
        return Err(BundleError::SymlinkPath {
            path: prefix.to_path_buf(),
        });
    }
    if !meta.file_type().is_dir() {
        return Err(BundleError::NotADirectory {
            path: prefix.to_path_buf(),
        });
    }
    Ok(())
}

fn create_and_verify_dir(prefix: &Path) -> Result<(), BundleError> {
    if let Err(err) = fs::create_dir(prefix) {
        if err.kind() != io::ErrorKind::AlreadyExists {
            return Err(BundleError::Io {
                path: prefix.to_path_buf(),
                message: err.to_string(),
            });
        }
    }
    let meta = fs::symlink_metadata(prefix).map_err(|err| BundleError::Io {
        path: prefix.to_path_buf(),
        message: err.to_string(),
    })?;
    verify_dir_metadata(prefix, &meta)
}

/// On macOS, permit OS-standard top-level root symlinks (`/var -> private/var`,
/// `/tmp -> private/tmp`, `/etc -> private/etc`) only as strict ancestors whose target matches
/// the exact OS-standard path and resolves to a directory.
#[cfg(target_os = "macos")]
fn is_os_standard_root_symlink(prefix: &Path) -> bool {
    let expected = match prefix.to_str() {
        Some("/var") => "private/var",
        Some("/tmp") => "private/tmp",
        Some("/etc") => "private/etc",
        _ => return false,
    };
    let target_ok = fs::read_link(prefix)
        .ok()
        .is_some_and(|t| t == Path::new(expected));
    target_ok && fs::metadata(prefix).map(|m| m.is_dir()).unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
fn is_os_standard_root_symlink(_prefix: &Path) -> bool {
    false
}

fn verify_dir_metadata(path: &Path, meta: &fs::Metadata) -> Result<(), BundleError> {
    if meta.file_type().is_symlink() {
        return Err(BundleError::SymlinkPath {
            path: path.to_path_buf(),
        });
    }
    if !meta.file_type().is_dir() {
        return Err(BundleError::NotADirectory {
            path: path.to_path_buf(),
        });
    }
    Ok(())
}

fn ensure_target_not_symlink_or_dir(path: &Path) -> Result<(), BundleError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(BundleError::SymlinkPath {
                    path: path.to_path_buf(),
                });
            }
            if !meta.file_type().is_file() {
                return Err(BundleError::NotAFile {
                    path: path.to_path_buf(),
                });
            }
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(BundleError::Io {
            path: path.to_path_buf(),
            message: e.to_string(),
        }),
    }
}

fn write_unique_temp(
    dir: &Path,
    kernel_id: &str,
    tag: &str,
    contents: &[u8],
) -> Result<PathBuf, BundleError> {
    let pid = std::process::id();
    for _ in 0..64 {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_path = dir.join(format!(".{kernel_id}.{tag}.tmp.{pid}.{seq}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
        {
            Ok(mut file) => {
                if let Err(e) = file.write_all(contents).and_then(|()| file.sync_all()) {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(BundleError::Io {
                        path: tmp_path,
                        message: e.to_string(),
                    });
                }
                return Ok(tmp_path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(BundleError::Io {
                    path: tmp_path,
                    message: e.to_string(),
                });
            }
        }
    }
    Err(BundleError::Io {
        path: dir.to_path_buf(),
        message: "failed to allocate unique temporary staging file".to_owned(),
    })
}

fn open_regular_nofollow(path: &Path) -> Result<File, BundleError> {
    check_symlink_fallback(path)?;
    let mut opts = OpenOptions::new();
    opts.read(true);
    apply_nofollow_nonblock_flags(&mut opts);

    match opts.open(path) {
        Ok(file) => Ok(file),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(BundleError::MissingFile {
            path: path.to_path_buf(),
        }),
        Err(e) => {
            if is_eloop(&e)
                || fs::symlink_metadata(path)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
            {
                return Err(BundleError::SymlinkPath {
                    path: path.to_path_buf(),
                });
            }
            Err(BundleError::Io {
                path: path.to_path_buf(),
                message: e.to_string(),
            })
        }
    }
}

#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "aarch64"),
    target_os = "macos"
))]
fn check_symlink_fallback(_path: &Path) -> Result<(), BundleError> {
    Ok(())
}

#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "aarch64"),
    target_os = "macos"
)))]
fn check_symlink_fallback(path: &Path) -> Result<(), BundleError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(BundleError::SymlinkPath {
            path: path.to_path_buf(),
        }),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(BundleError::MissingFile {
            path: path.to_path_buf(),
        }),
        Err(e) => Err(BundleError::Io {
            path: path.to_path_buf(),
            message: e.to_string(),
        }),
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn apply_nofollow_nonblock_flags(opts: &mut OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt;
    const O_NONBLOCK: i32 = 0o4000;
    const O_NOFOLLOW: i32 = 0o400_000;
    opts.custom_flags(O_NOFOLLOW | O_NONBLOCK);
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn apply_nofollow_nonblock_flags(opts: &mut OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt;
    const O_NONBLOCK: i32 = 0o4000;
    const O_NOFOLLOW: i32 = 0o100_000;
    opts.custom_flags(O_NOFOLLOW | O_NONBLOCK);
}

#[cfg(target_os = "macos")]
fn apply_nofollow_nonblock_flags(opts: &mut OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt;
    const O_NONBLOCK: i32 = 0x0004;
    const O_NOFOLLOW: i32 = 0x0100;
    opts.custom_flags(O_NOFOLLOW | O_NONBLOCK);
}

#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "aarch64"),
    target_os = "macos"
)))]
fn apply_nofollow_nonblock_flags(_opts: &mut OpenOptions) {}

fn is_eloop(err: &io::Error) -> bool {
    #[cfg(target_os = "linux")]
    const ELOOP: i32 = 40;
    #[cfg(target_os = "macos")]
    const ELOOP: i32 = 62;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    const ELOOP: i32 = -1;

    err.raw_os_error() == Some(ELOOP)
}

fn read_regular_utf8_file(path: &Path, max_bytes: u64) -> Result<String, BundleError> {
    let file = open_regular_nofollow(path)?;
    let meta = file.metadata().map_err(|e| BundleError::Io {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;
    if !meta.file_type().is_file() {
        return Err(BundleError::NotAFile {
            path: path.to_path_buf(),
        });
    }
    if meta.len() > max_bytes {
        return Err(BundleError::FileTooLarge {
            path: path.to_path_buf(),
            max_bytes,
            actual_bytes: meta.len(),
        });
    }
    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| BundleError::Io {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
    if buf.len() as u64 > max_bytes {
        return Err(BundleError::FileTooLarge {
            path: path.to_path_buf(),
            max_bytes,
            actual_bytes: buf.len() as u64,
        });
    }
    String::from_utf8(buf).map_err(|e| BundleError::Io {
        path: path.to_path_buf(),
        message: format!("invalid UTF-8: {e}"),
    })
}
