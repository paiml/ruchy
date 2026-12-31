//! Pure-Rust FIPS 180-4 SHA-256 and 5-gram contamination detector for sealed tasks.

use crate::error::BenchError;
use crate::tasks::SealedTask;
use std::collections::BTreeSet;
use std::fmt::Write;

/// Maximum cumulative corpus bytes scanned in one contamination check (16 MiB).
pub const MAX_CORPUS_BYTES: usize = 16 * 1024 * 1024;
/// Token n-gram width used for overlap detection.
pub const NGRAM_SIZE: usize = 5;

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

const SHA256_H0: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// Compute FIPS 180-4 SHA-256 digest bytes.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut h = SHA256_H0;
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.as_chunks::<64>().0 {
        compress_block(&mut h, block);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn compress_block(h: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for (i, slot) in w.iter_mut().enumerate().take(16) {
        let j = i * 4;
        *slot = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = hh
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);

        hh = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }

    let delta = [a, b, c, d, e, f, g, hh];
    for (slot, val) in h.iter_mut().zip(delta) {
        *slot = slot.wrapping_add(val);
    }
}

/// Compute lowercase hex-encoded FIPS 180-4 SHA-256 digest.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256_bytes(data);
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

/// Reason a sealed task was flagged as contaminated by a corpus document.
#[derive(Debug, Clone, PartialEq)]
pub enum LeakReason {
    /// Exact normalized text SHA-256 digest match.
    ExactHash { sha256: String },
    /// Token 5-gram Jaccard similarity exceeded `max_ngram_jaccard`.
    NgramOverlap { jaccard: f64, threshold: f64 },
}

/// One detected contamination leak linking a sealed task to a corpus entry.
#[derive(Debug, Clone, PartialEq)]
pub struct ContaminationLeak {
    /// Offending sealed task slug.
    pub task_id: String,
    /// Zero-based index into `corpus_texts`.
    pub corpus_index: usize,
    /// Classification and metric for the leak.
    pub reason: LeakReason,
}

/// Summary report produced by `check_contamination`.
#[derive(Debug, Clone, PartialEq)]
pub struct ContaminationReport {
    /// Number of sealed tasks checked.
    pub checked_tasks: usize,
    /// Number of corpus texts checked.
    pub checked_corpus_docs: usize,
    /// Total bytes across `corpus_texts`.
    pub total_corpus_bytes: usize,
    /// Detected leaks (empty means clean).
    pub leaks: Vec<ContaminationLeak>,
}

impl ContaminationReport {
    /// Returns `true` when zero leaks were detected.
    pub fn is_clean(&self) -> bool {
        self.leaks.is_empty()
    }
}

/// Tokenize text into lowercase ASCII alphanumeric tokens.
pub fn normalize_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Extract the set of contiguous `n`-grams from a token sequence.
pub fn token_ngrams(tokens: &[String], n: usize) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if n == 0 || tokens.len() < n {
        return out;
    }
    for win in tokens.windows(n) {
        out.insert(win.join(" "));
    }
    out
}

fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count();
    let union = a.len() + b.len() - inter;
    if union == 0 {
        0.0
    } else {
        (inter as f64) / (union as f64)
    }
}

/// Check `tasks` against `corpus_texts` for exact normalized-text hashes and 5-gram overlap.
pub fn check_contamination(
    tasks: &[SealedTask],
    corpus_texts: &[&str],
    max_ngram_jaccard: f64,
) -> Result<ContaminationReport, BenchError> {
    if !max_ngram_jaccard.is_finite() || !(0.0..=1.0).contains(&max_ngram_jaccard) {
        return Err(BenchError::InvalidThreshold(max_ngram_jaccard));
    }
    let total_corpus_bytes = validate_corpus_bytes(corpus_texts)?;
    let task_sigs = build_task_signatures(tasks);

    let mut leaks = Vec::new();
    for (corpus_index, doc) in corpus_texts.iter().enumerate() {
        scan_corpus_doc(corpus_index, doc, &task_sigs, max_ngram_jaccard, &mut leaks);
    }

    Ok(ContaminationReport {
        checked_tasks: tasks.len(),
        checked_corpus_docs: corpus_texts.len(),
        total_corpus_bytes,
        leaks,
    })
}

fn validate_corpus_bytes(corpus_texts: &[&str]) -> Result<usize, BenchError> {
    let mut total: usize = 0;
    for doc in corpus_texts {
        total = total
            .checked_add(doc.len())
            .ok_or(BenchError::CorpusTooLarge {
                total: usize::MAX,
                max: MAX_CORPUS_BYTES,
            })?;
        if total > MAX_CORPUS_BYTES {
            return Err(BenchError::CorpusTooLarge {
                total,
                max: MAX_CORPUS_BYTES,
            });
        }
    }
    Ok(total)
}

type TaskSig<'a> = (&'a str, String, BTreeSet<String>);

fn build_task_signatures(tasks: &[SealedTask]) -> Vec<TaskSig<'_>> {
    let mut out = Vec::with_capacity(tasks.len());
    for t in tasks {
        let tokens = normalize_tokens(&t.prompt);
        let norm_joined = tokens.join(" ");
        let hash = sha256_hex(norm_joined.as_bytes());
        let ngrams = token_ngrams(&tokens, NGRAM_SIZE);
        out.push((t.id.as_str(), hash, ngrams));
    }
    out
}

fn scan_corpus_doc(
    corpus_index: usize,
    doc: &str,
    task_sigs: &[TaskSig<'_>],
    max_ngram_jaccard: f64,
    leaks: &mut Vec<ContaminationLeak>,
) {
    let tokens = normalize_tokens(doc);
    let norm_joined = tokens.join(" ");
    let doc_hash = sha256_hex(norm_joined.as_bytes());
    let doc_ngrams = token_ngrams(&tokens, NGRAM_SIZE);

    for (task_id, task_hash, task_ngrams) in task_sigs {
        if *task_hash == doc_hash && !norm_joined.is_empty() {
            leaks.push(ContaminationLeak {
                task_id: (*task_id).to_string(),
                corpus_index,
                reason: LeakReason::ExactHash {
                    sha256: doc_hash.clone(),
                },
            });
            continue;
        }
        let score = jaccard(task_ngrams, &doc_ngrams);
        if score > max_ngram_jaccard {
            leaks.push(ContaminationLeak {
                task_id: (*task_id).to_string(),
                corpus_index,
                reason: LeakReason::NgramOverlap {
                    jaccard: score,
                    threshold: max_ngram_jaccard,
                },
            });
        }
    }
}
