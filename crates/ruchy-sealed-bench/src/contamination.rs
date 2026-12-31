//! Pure-Rust streaming FIPS 180-4 SHA-256 and 5-gram contamination detector for sealed tasks.

use crate::error::BenchError;
use crate::tasks::SealedTask;
use std::collections::BTreeSet;
use std::fmt::Write;

/// Maximum cumulative corpus bytes scanned in one contamination check (16 MiB).
pub const MAX_CORPUS_BYTES: usize = 16 * 1024 * 1024;
/// Maximum cumulative task text bytes scanned in one contamination check (16 MiB).
pub const MAX_TASK_TEXT_BYTES: usize = 16 * 1024 * 1024;
/// Maximum number of sealed tasks accepted by `check_contamination`.
pub const MAX_TASKS: usize = 4_096;
/// Maximum number of corpus documents accepted by `check_contamination`.
pub const MAX_CORPUS_DOCS: usize = 65_536;
/// Maximum number of leaks recorded in one `ContaminationReport`.
pub const MAX_LEAKS: usize = 4_096;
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

/// Compute FIPS 180-4 SHA-256 digest bytes in streaming fashion (zero full-input copy).
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut h = SHA256_H0;
    let (blocks, rem) = data.as_chunks::<64>();
    for block in blocks {
        compress_block(&mut h, block);
    }

    let mut tail = [0u8; 128];
    tail[..rem.len()].copy_from_slice(rem);
    tail[rem.len()] = 0x80;
    let total_tail = if rem.len() < 56 { 64 } else { 128 };
    let bit_len = (data.len() as u64)
        .checked_mul(8)
        .expect("FIPS 180-4 message bit length must fit in u64");
    tail[total_tail - 8..total_tail].copy_from_slice(&bit_len.to_be_bytes());

    let (tail_blocks, _) = tail[..total_tail].as_chunks::<64>();
    for block in tail_blocks {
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
    /// Token n-gram similarity (`max(jaccard, task_containment)`) exceeded threshold.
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

pub(crate) fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// Strip zero-width / soft-hyphen characters, collapse whitespace to `' '`, and lowercase.
/// Preserves operators and non-ASCII symbols so `"a + b"` != `"a - b"` and `"∀ ∧ ∨ ¬"` is non-empty.
pub fn normalize_exact_text(text: &str) -> String {
    let stripped: String = text.chars().filter(|&c| !is_invisible(c)).collect();
    stripped
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Tokenize text into lowercase ASCII alphanumeric tokens after stripping zero-width chars.
pub fn normalize_tokens(text: &str) -> Vec<String> {
    let stripped: String = text.chars().filter(|&c| !is_invisible(c)).collect();
    stripped
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Extract the set of contiguous `n`-grams from a token sequence (`1 <= n <= 16`).
pub fn token_ngrams(tokens: &[String], n: usize) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if n == 0 || n > 16 || tokens.len() < n {
        return out;
    }
    for win in tokens.windows(n) {
        out.insert(win.join(" "));
    }
    out
}

fn fnv1a_ngram(win: &[String]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (i, tok) in win.iter().enumerate() {
        if i > 0 {
            h ^= u64::from(b' ');
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        for &b in tok.as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

fn token_ngram_hashes(tokens: &[String], n: usize) -> BTreeSet<u64> {
    let mut out = BTreeSet::new();
    if n == 0 || n > 16 || tokens.len() < n {
        return out;
    }
    for win in tokens.windows(n) {
        out.insert(fnv1a_ngram(win));
    }
    out
}

fn overlap_score(task_grams: &BTreeSet<u64>, doc_grams: &BTreeSet<u64>) -> f64 {
    if task_grams.is_empty() || doc_grams.is_empty() {
        return 0.0;
    }
    let inter = task_grams.intersection(doc_grams).count();
    let union = task_grams.len() + doc_grams.len() - inter;
    let jaccard = if union == 0 {
        0.0
    } else {
        (inter as f64) / (union as f64)
    };
    let containment = (inter as f64) / (task_grams.len() as f64);
    jaccard.max(containment)
}

/// Check `tasks` against `corpus_texts` for exact normalized-text hashes and n-gram overlap.
pub fn check_contamination(
    tasks: &[SealedTask],
    corpus_texts: &[&str],
    max_ngram_jaccard: f64,
) -> Result<ContaminationReport, BenchError> {
    if !max_ngram_jaccard.is_finite() || !(0.0..=1.0).contains(&max_ngram_jaccard) {
        return Err(BenchError::InvalidThreshold(max_ngram_jaccard));
    }
    if tasks.len() > MAX_TASKS {
        return Err(BenchError::TooManyTasks {
            count: tasks.len(),
            max: MAX_TASKS,
        });
    }
    if corpus_texts.len() > MAX_CORPUS_DOCS {
        return Err(BenchError::TooManyCorpusDocs {
            count: corpus_texts.len(),
            max: MAX_CORPUS_DOCS,
        });
    }
    let total_corpus_bytes = validate_corpus_bytes(corpus_texts)?;
    validate_task_bytes(tasks)?;
    let task_sigs = build_task_signatures(tasks);

    let mut leaks = Vec::new();
    for (corpus_index, doc) in corpus_texts.iter().enumerate() {
        if leaks.len() >= MAX_LEAKS {
            break;
        }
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

fn validate_task_bytes(tasks: &[SealedTask]) -> Result<(), BenchError> {
    let mut total: usize = 0;
    for t in tasks {
        let len = t
            .title
            .len()
            .saturating_add(t.prompt.len())
            .saturating_add(t.contract_signature.len());
        total = total.checked_add(len).ok_or(BenchError::TaskTextTooLarge {
            total: usize::MAX,
            max: MAX_TASK_TEXT_BYTES,
        })?;
        if total > MAX_TASK_TEXT_BYTES {
            return Err(BenchError::TaskTextTooLarge {
                total,
                max: MAX_TASK_TEXT_BYTES,
            });
        }
    }
    Ok(())
}

struct TaskSig<'a> {
    id: &'a str,
    prompt_hash: String,
    sig_hash: String,
    full_hash: String,
    prompt_width: usize,
    prompt_ngrams: BTreeSet<u64>,
    sig_width: usize,
    sig_ngrams: BTreeSet<u64>,
}

fn build_task_signatures(tasks: &[SealedTask]) -> Vec<TaskSig<'_>> {
    let mut out = Vec::with_capacity(tasks.len());
    for t in tasks {
        let prompt_norm = normalize_exact_text(&t.prompt);
        let prompt_hash = sha256_hex(prompt_norm.as_bytes());
        let sig_norm = normalize_exact_text(&t.contract_signature);
        let sig_hash = sha256_hex(sig_norm.as_bytes());
        let full_text = format!("{} {} {}", t.title, t.prompt, t.contract_signature);
        let full_norm = normalize_exact_text(&full_text);
        let full_hash = sha256_hex(full_norm.as_bytes());

        let prompt_tokens = normalize_tokens(&t.prompt);
        let prompt_width = prompt_tokens.len().min(NGRAM_SIZE);
        let prompt_ngrams = token_ngram_hashes(&prompt_tokens, prompt_width);

        let sig_tokens = normalize_tokens(&t.contract_signature);
        let sig_width = sig_tokens.len().min(NGRAM_SIZE);
        let sig_ngrams = token_ngram_hashes(&sig_tokens, sig_width);

        out.push(TaskSig {
            id: t.id.as_str(),
            prompt_hash,
            sig_hash,
            full_hash,
            prompt_width,
            prompt_ngrams,
            sig_width,
            sig_ngrams,
        });
    }
    out
}

fn cached_doc_ngrams<'a>(
    cache: &'a mut [Option<BTreeSet<u64>>; NGRAM_SIZE],
    doc_tokens: &[String],
    width: usize,
) -> &'a BTreeSet<u64> {
    let slot = &mut cache[width - 1];
    slot.get_or_insert_with(|| token_ngram_hashes(doc_tokens, width))
}

fn scan_corpus_doc(
    corpus_index: usize,
    doc: &str,
    task_sigs: &[TaskSig<'_>],
    max_ngram_jaccard: f64,
    leaks: &mut Vec<ContaminationLeak>,
) {
    let doc_norm = normalize_exact_text(doc);
    if doc_norm.is_empty() {
        return;
    }
    let doc_hash = sha256_hex(doc_norm.as_bytes());
    let doc_tokens = normalize_tokens(doc);
    let mut gram_cache: [Option<BTreeSet<u64>>; NGRAM_SIZE] = [None, None, None, None, None];

    for sig in task_sigs {
        if leaks.len() >= MAX_LEAKS {
            break;
        }
        if sig.prompt_hash == doc_hash || sig.sig_hash == doc_hash || sig.full_hash == doc_hash {
            leaks.push(ContaminationLeak {
                task_id: sig.id.to_string(),
                corpus_index,
                reason: LeakReason::ExactHash {
                    sha256: doc_hash.clone(),
                },
            });
            continue;
        }
        let prompt_score = if sig.prompt_width > 0 {
            let doc_grams = cached_doc_ngrams(&mut gram_cache, &doc_tokens, sig.prompt_width);
            overlap_score(&sig.prompt_ngrams, doc_grams)
        } else {
            0.0
        };
        let sig_score = if sig.sig_width > 0 {
            let doc_grams = cached_doc_ngrams(&mut gram_cache, &doc_tokens, sig.sig_width);
            overlap_score(&sig.sig_ngrams, doc_grams)
        } else {
            0.0
        };
        let score = prompt_score.max(sig_score);
        if score > max_ngram_jaccard {
            leaks.push(ContaminationLeak {
                task_id: sig.id.to_string(),
                corpus_index,
                reason: LeakReason::NgramOverlap {
                    jaccard: score,
                    threshold: max_ngram_jaccard,
                },
            });
        }
    }
}
