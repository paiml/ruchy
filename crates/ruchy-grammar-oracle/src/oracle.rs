//! Differential comparison harness between the independent grammar reader
//! and a reference Ruchy parser (either in-process via a closure or via the
//! `ruchy` CLI binary).

use crate::ast::canonical_dump;
use crate::error::OracleError;
use crate::parser::parse_program;
use std::fmt;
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

/// Classification of an accept/reject divergence between the oracle and reference parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DivergenceKind {
    /// The independent oracle accepted the program, but the reference parser rejected it.
    OracleAcceptedReferenceRejected,
    /// The independent oracle rejected the program, but the reference parser accepted it.
    OracleRejectedReferenceAccepted,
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
    /// Returns `true` when zero divergences were observed.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.divergences.is_empty()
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
        (ParserOutcome::Accept { dump }, ParserOutcome::Accept { .. }) => {
            CaseOutcome::AgreedAccept {
                oracle_dump: dump.unwrap_or_default(),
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

/// Runs `ruchy check <file>` as an external reference parser for a single source text.
///
/// Note: `ruchy check` performs both parsing and type checking, so positive
/// cases passed to this helper should be well-typed Ruchy programs, and
/// negative cases should be syntactically malformed programs.
pub fn run_ruchy_check_binary(ruchy_bin: &Path, src: &str) -> Result<ParserOutcome, OracleError> {
    let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let path = std::env::temp_dir().join(format!("ruchy_grammar_oracle_{pid}_{id}.ruchy"));
    std::fs::write(&path, src)
        .map_err(|e| OracleError::io(format!("failed to write {}: {e}", path.display())))?;
    let _guard = TempFileGuard(path.clone());

    let output = Command::new(ruchy_bin)
        .arg("check")
        .arg(&path)
        .output()
        .map_err(|e| OracleError::io(format!("failed to execute {}: {e}", ruchy_bin.display())))?;

    if output.status.success() {
        Ok(ParserOutcome::Accept { dump: None })
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let reason = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("exited with status {}", output.status)
        };
        Ok(ParserOutcome::Reject { reason })
    }
}

/// Runs the differential oracle against a real `ruchy` binary over `(name, src)` pairs.
pub fn compare_with_ruchy_binary(
    ruchy_bin: &Path,
    cases: &[(&str, &str)],
) -> Result<OracleReport, OracleError> {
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
