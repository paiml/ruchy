//! Differential comparison harness between the independent grammar reader
//! and a reference Ruchy parser (either in-process via a closure or via the
//! `ruchy` CLI binary).

use crate::ast::canonical_dump;
use crate::error::OracleError;
use crate::parser::parse_program;
use std::fmt;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Outcome of running a parser on a single source text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParserOutcome {
    /// Parser accepted the program, optionally providing a canonical dump.
    Accept { dump: Option<String> },
    /// Parser rejected the program with a diagnostic reason.
    Reject { reason: String },
}

impl ParserOutcome {
    #[must_use]
    pub const fn is_accept(&self) -> bool {
        matches!(self, Self::Accept { .. })
    }
}

/// Classification of an accept/reject or structural divergence between the oracle and reference parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DivergenceKind {
    /// The independent oracle accepted the program, but the reference parser rejected it.
    OracleAcceptedReferenceRejected,
    /// The independent oracle rejected the program, but the reference parser accepted it.
    OracleRejectedReferenceAccepted,
    /// Both parsers accepted the program, but their canonical dumps differed.
    CanonicalDumpMismatch,
}

impl fmt::Display for DivergenceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OracleAcceptedReferenceRejected => {
                write!(f, "oracle=ACCEPT, reference=REJECT")
            }
            Self::OracleRejectedReferenceAccepted => {
                write!(f, "oracle=REJECT, reference=ACCEPT")
            }
            Self::CanonicalDumpMismatch => {
                write!(f, "oracle=ACCEPT, reference=ACCEPT (dump mismatch)")
            }
        }
    }
}

/// Detailed record of a single divergence between the independent oracle and reference parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    pub name: String,
    pub kind: DivergenceKind,
    pub oracle_detail: String,
    pub reference_detail: String,
}

impl fmt::Display for Divergence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {} | oracle: {} | reference: {}",
            self.name, self.kind, self.oracle_detail, self.reference_detail
        )
    }
}

/// Comparison result for one program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaseOutcome {
    AgreedAccept {
        oracle_dump: String,
    },
    AgreedReject {
        oracle_reason: String,
        reference_reason: String,
    },
    Diverged(Divergence),
}

/// Aggregate report over a corpus of differential test cases.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct OracleReport {
    pub total: usize,
    pub agreed_accept: usize,
    pub agreed_reject: usize,
    pub divergences: Vec<Divergence>,
}

impl OracleReport {
    /// Returns `true` when at least one case ran and zero divergences were observed.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.total > 0 && self.divergences.is_empty()
    }
}

impl fmt::Display for OracleReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "oracle report: total={} agreed_accept={} agreed_reject={} divergences={}",
            self.total,
            self.agreed_accept,
            self.agreed_reject,
            self.divergences.len()
        )?;
        for div in &self.divergences {
            writeln!(f, "  DIVERGENCE {div}")?;
        }
        Ok(())
    }
}

/// Runs the independent grammar reader on `src` and returns its [`ParserOutcome`].
#[must_use]
pub fn run_oracle(src: &str) -> ParserOutcome {
    match parse_program(src) {
        Ok(program) => ParserOutcome::Accept {
            dump: Some(canonical_dump(&program)),
        },
        Err(err) => ParserOutcome::Reject {
            reason: err.to_string(),
        },
    }
}

/// Compares the independent grammar reader against `reference` on one named program.
pub fn compare_program(
    name: &str,
    src: &str,
    reference: impl FnOnce(&str) -> ParserOutcome,
) -> CaseOutcome {
    let oracle_res = run_oracle(src);
    let ref_res = reference(src);
    match (oracle_res, ref_res) {
        (ParserOutcome::Accept { dump: oracle_dump }, ParserOutcome::Accept { dump: ref_dump }) => {
            let oracle_text = oracle_dump.unwrap_or_default();
            if let Some(ref_text) = ref_dump {
                if ref_text != oracle_text {
                    return CaseOutcome::Diverged(Divergence {
                        name: name.to_string(),
                        kind: DivergenceKind::CanonicalDumpMismatch,
                        oracle_detail: oracle_text,
                        reference_detail: ref_text,
                    });
                }
            }
            CaseOutcome::AgreedAccept {
                oracle_dump: oracle_text,
            }
        }
        (
            ParserOutcome::Reject {
                reason: oracle_reason,
            },
            ParserOutcome::Reject {
                reason: reference_reason,
            },
        ) => CaseOutcome::AgreedReject {
            oracle_reason,
            reference_reason,
        },
        (ParserOutcome::Accept { dump }, ParserOutcome::Reject { reason }) => {
            CaseOutcome::Diverged(Divergence {
                name: name.to_string(),
                kind: DivergenceKind::OracleAcceptedReferenceRejected,
                oracle_detail: dump.unwrap_or_else(|| "accepted".to_string()),
                reference_detail: reason,
            })
        }
        (ParserOutcome::Reject { reason }, ParserOutcome::Accept { dump }) => {
            CaseOutcome::Diverged(Divergence {
                name: name.to_string(),
                kind: DivergenceKind::OracleRejectedReferenceAccepted,
                oracle_detail: reason,
                reference_detail: dump.unwrap_or_else(|| "accepted".to_string()),
            })
        }
    }
}

/// Compares the independent grammar reader against `reference` over a slice of `(name, src)` pairs.
pub fn compare_corpus(
    cases: &[(&str, &str)],
    reference: impl Fn(&str) -> ParserOutcome,
) -> OracleReport {
    let mut report = OracleReport::default();
    for &(name, src) in cases {
        report.total += 1;
        match compare_program(name, src, &reference) {
            CaseOutcome::AgreedAccept { .. } => report.agreed_accept += 1,
            CaseOutcome::AgreedReject { .. } => report.agreed_reject += 1,
            CaseOutcome::Diverged(div) => report.divergences.push(div),
        }
    }
    report
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn write_unique_temp_file(src: &str) -> Result<TempFileGuard, OracleError> {
    let pid = std::process::id();
    let dir = std::env::temp_dir();
    for _ in 0..64 {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("ruchy_grammar_oracle_{pid}_{id}.ruchy"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(src.as_bytes()).map_err(|e| {
                    let _ = std::fs::remove_file(&path);
                    OracleError::io(format!("failed to write {}: {e}", path.display()))
                })?;
                return Ok(TempFileGuard(path));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(OracleError::io(format!(
                    "failed to create {}: {e}",
                    path.display()
                )));
            }
        }
    }
    Err(OracleError::io(
        "failed to allocate unique temporary file for oracle",
    ))
}

fn has_panic_marker(stderr: &str) -> bool {
    stderr.lines().any(|line| {
        let trimmed = line.trim_start();
        (trimmed.starts_with("thread '")
            && (trimmed.contains("panicked at") || trimmed.contains("has overflowed its stack")))
            || trimmed.starts_with("fatal runtime error:")
    })
}

/// Runs `ruchy check <file>` as an external reference parser for a single source text.
///
/// Signal deaths (`code() == None`), Rust panics (exit 101 or line-anchored panic
/// markers on stderr with non-zero exit), and CLI usage errors (exit 2 or any exit
/// code other than 0/1) return `Err(OracleError)` so crashes and misconfigured
/// binaries can never be silently counted as `AgreedReject`.
///
/// Note: `ruchy check` runs the full frontend (lex + parse + type/name/contract
/// checking) and exits 1 for both syntax and semantic errors. Positive cases passed
/// to this helper must be well-typed Ruchy programs, and negative cases must be
/// syntactically malformed programs.
pub fn run_ruchy_check_binary(ruchy_bin: &Path, src: &str) -> Result<ParserOutcome, OracleError> {
    let guard = write_unique_temp_file(src)?;

    let output = Command::new(ruchy_bin)
        .arg("check")
        .arg(&guard.0)
        .output()
        .map_err(|e| OracleError::io(format!("failed to execute {}: {e}", ruchy_bin.display())))?;

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();

    match output.status.code() {
        Some(0) => Ok(ParserOutcome::Accept { dump: None }),
        Some(1) => {
            if has_panic_marker(&stderr) {
                return Err(OracleError::io(format!(
                    "reference binary panicked: {stderr}"
                )));
            }
            let reason = if !stderr.is_empty() {
                stderr
            } else if !stdout.is_empty() {
                stdout
            } else {
                "rejected with exit status 1".to_string()
            };
            Ok(ParserOutcome::Reject { reason })
        }
        Some(code) => Err(OracleError::io(format!(
            "reference binary exited with unexpected status {code}: {stderr}"
        ))),
        None => Err(OracleError::io(format!(
            "reference binary terminated by signal: {stderr}"
        ))),
    }
}

/// Verifies that `ruchy_bin` accepts a known-good canary program and rejects a
/// known-bad syntax canary program before trusting differential verdicts.
pub fn verify_ruchy_binary_canary(ruchy_bin: &Path) -> Result<(), OracleError> {
    let good = run_ruchy_check_binary(ruchy_bin, "def main : Int := 0\n")?;
    if !good.is_accept() {
        return Err(OracleError::io(format!(
            "reference binary failed known-good canary: {good:?}"
        )));
    }
    let bad = run_ruchy_check_binary(ruchy_bin, "def main : Int 0\n")?;
    if bad.is_accept() {
        return Err(OracleError::io(
            "reference binary accepted known-bad syntax canary",
        ));
    }
    Ok(())
}

/// Runs the differential oracle against a real `ruchy` binary over `(name, src)` pairs.
pub fn compare_with_ruchy_binary(
    ruchy_bin: &Path,
    cases: &[(&str, &str)],
) -> Result<OracleReport, OracleError> {
    verify_ruchy_binary_canary(ruchy_bin)?;
    let mut report = OracleReport::default();
    for &(name, src) in cases {
        let reference = run_ruchy_check_binary(ruchy_bin, src)?;
        report.total += 1;
        match compare_program(name, src, |_| reference) {
            CaseOutcome::AgreedAccept { .. } => report.agreed_accept += 1,
            CaseOutcome::AgreedReject { .. } => report.agreed_reject += 1,
            CaseOutcome::Diverged(div) => report.divergences.push(div),
        }
    }
    Ok(report)
}
