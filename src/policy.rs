//! Self-improving `aprender` RL policy (`.apr`) — Untrusted Hint loader,
//! Ridge Linear Contextual Bandit (dogfooding `aprender-solve`'s `cholesky_f64`),
//! and Root-Cause-Deduped EXP3 adaptive fuzzing stratum allocator.
//!
//! Safety invariant (`THREAT_MODEL.md` + Fable52):
//! - `.apr` is strictly an **Untrusted Hint**: it selects an index into a statically
//!   enumerated table of bit-identical schedules or fuzz strata.
//! - It NEVER edits contracts, weakens Lean 4.15.0 proofs, or introduces `unsafe`.
//! - Codegen is a pure deterministic function of `(source, apr_sha256)`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Context feature dimension for kernel/schedule selection.
pub const CTX_DIM: usize = 6;

/// Hard Stage-A gate outcome: any failure rejects the observation (R = -inf).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageAGate {
    pub deps_locked_6: bool,
    pub lean_proved: bool,
    pub four_engine_bit_exact: bool,
    pub oracle_ulp_within_budget: bool,
}

impl StageAGate {
    pub fn passes(self) -> bool {
        self.deps_locked_6
            && self.lean_proved
            && self.four_engine_bit_exact
            && self.oracle_ulp_within_budget
    }
}

/// One arm of the deterministic Ridge Linear Contextual Bandit.
#[derive(Clone, Debug)]
pub struct BanditArm {
    pub name: String,
    /// `A = X^T X + lambda * I` (d x d row-major SPD matrix)
    pub a_mat: Vec<f64>,
    /// `b = X^T r` (length d)
    pub b_vec: Vec<f64>,
    /// Cached closed-form ridge posterior `theta = A^{-1} b` solved via `aprender-solve` Cholesky
    pub theta: Vec<f64>,
    pub updates: u64,
}

impl BanditArm {
    pub fn new(name: impl Into<String>, dim: usize, lambda: f64) -> Self {
        let mut a_mat = vec![0.0; dim * dim];
        for i in 0..dim {
            a_mat[i * dim + i] = lambda;
        }
        Self {
            name: name.into(),
            a_mat,
            b_vec: vec![0.0; dim],
            theta: vec![0.0; dim],
            updates: 0,
        }
    }

    /// Deterministic ridge update using `aprender-solve::cholesky_f64` (zero third-party deps).
    pub fn observe(&mut self, ctx: &[f64], reward: f64, gate: StageAGate) -> bool {
        if !gate.passes() || !reward.is_finite() || ctx.len() != self.b_vec.len() {
            return false;
        }
        if ctx.iter().any(|x| !x.is_finite()) {
            return false;
        }
        let d = self.b_vec.len();
        for i in 0..d {
            self.b_vec[i] += ctx[i] * reward;
            for j in 0..d {
                self.a_mat[i * d + j] += ctx[i] * ctx[j];
            }
        }
        // Dogfood aprender-solve 0.82.0 Cholesky factorization for exact ridge posterior!
        if let Ok(chol) = trueno_solve::cholesky_f64(&self.a_mat, d) {
            if let Ok(sol) = chol.solve(&self.b_vec) {
                if sol.iter().all(|v| v.is_finite()) {
                    self.theta = sol;
                    self.updates += 1;
                    return true;
                }
            }
        }
        false
    }

    /// Deterministic no-FMA dot product `x · theta`.
    pub fn score(&self, ctx: &[f64]) -> f64 {
        let mut acc = 0.0f64;
        for (&x, &w) in ctx.iter().zip(&self.theta) {
            acc += x * w;
        }
        acc
    }
}

/// Deterministic Ridge Linear Contextual Bandit (`policy/aprender-tuner.apr`).
#[derive(Clone, Debug)]
pub struct AprPolicy {
    pub schema: String,
    pub dim: usize,
    pub arms: Vec<BanditArm>,
}

impl AprPolicy {
    pub fn new(dim: usize, lambda: f64, arm_names: &[&str]) -> Self {
        Self {
            schema: "aprender-rl-policy-v1".to_string(),
            dim,
            arms: arm_names
                .iter()
                .map(|&n| BanditArm::new(n, dim, lambda))
                .collect(),
        }
    }

    /// Pure deterministic greedy selection (`argmax_a x · theta_a`, lexicographic tie-break).
    pub fn select_arm(&self, ctx: &[f64]) -> usize {
        let mut best_idx = 0usize;
        let mut best_score = f64::NEG_INFINITY;
        for (idx, arm) in self.arms.iter().enumerate() {
            let s = arm.score(ctx);
            if s > best_score {
                best_score = s;
                best_idx = idx;
            }
        }
        best_idx
    }

    /// Serializes the policy to deterministic text `.apr` format with embedded SHA-256 digest.
    #[cfg(not(target_family = "wasm"))]
    pub fn to_apr_text(&self) -> String {
        let mut body = String::new();
        let _ = writeln!(body, "schema: {}", self.schema);
        let _ = writeln!(body, "dim: {}", self.dim);
        let _ = writeln!(body, "arms: {}", self.arms.len());
        for arm in &self.arms {
            let weights: Vec<String> = arm
                .theta
                .iter()
                .map(|w| format!("{:016x}", w.to_bits()))
                .collect();
            let _ = writeln!(
                body,
                "arm: {} {} {}",
                arm.name,
                arm.updates,
                weights.join(",")
            );
        }
        let digest = crate::lean::sha256(body.as_bytes());
        let mut hex = String::with_capacity(64);
        for b in digest {
            let _ = write!(hex, "{b:02x}");
        }
        format!("{body}sha256: {hex}\n")
    }

    /// Parses and SHA-256 verifies an `.apr` policy file (refuses any 1-byte tamper).
    #[cfg(not(target_family = "wasm"))]
    pub fn from_apr_text(text: &str) -> Result<(Self, String), String> {
        let (body, sha_line) = text
            .rsplit_once("sha256: ")
            .ok_or_else(|| "policy refused: missing `sha256:` footer".to_string())?;
        let expected_sha = sha_line.trim().to_string();
        let digest = crate::lean::sha256(body.as_bytes());
        let mut actual_sha = String::with_capacity(64);
        for b in digest {
            let _ = write!(actual_sha, "{b:02x}");
        }
        if actual_sha != expected_sha {
            return Err(format!(
                "policy refused: SHA-256 mismatch (expected {expected_sha}, got {actual_sha})"
            ));
        }
        let mut schema = String::new();
        let mut dim = 0usize;
        let mut arms = Vec::new();
        for line in body.lines() {
            if let Some(v) = line.strip_prefix("schema: ") {
                schema = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("dim: ") {
                dim = v
                    .trim()
                    .parse()
                    .map_err(|_| "policy refused: invalid dim".to_string())?;
            } else if let Some(v) = line.strip_prefix("arm: ") {
                let parts: Vec<&str> = v.split_whitespace().collect();
                if parts.len() != 3 {
                    return Err("policy refused: malformed arm line".to_string());
                }
                let name = parts[0].to_string();
                let updates: u64 = parts[1]
                    .parse()
                    .map_err(|_| "policy refused: invalid updates".to_string())?;
                let theta: Result<Vec<f64>, String> = parts[2]
                    .split(',')
                    .map(|h| {
                        u64::from_str_radix(h, 16)
                            .map(f64::from_bits)
                            .map_err(|_| format!("policy refused: invalid f64 hex `{h}`"))
                    })
                    .collect();
                let theta = theta?;
                if theta.len() != dim {
                    return Err("policy refused: arm weight dim mismatch".to_string());
                }
                let mut arm = BanditArm::new(name, dim, 1.0);
                arm.b_vec = theta.clone();
                arm.theta = theta;
                arm.updates = updates;
                arms.push(arm);
            }
        }
        if schema != "aprender-rl-policy-v1" || dim == 0 || arms.is_empty() {
            return Err("policy refused: invalid schema, dim, or empty arms".to_string());
        }
        Ok((Self { schema, dim, arms }, actual_sha))
    }
}

/// Root-Cause-Deduped EXP3 adaptive fuzzing stratum allocator.
/// Deduplicates findings by `(prim, fault_kind, shape_class)` so the allocator
/// can NEVER farm a single bug or get rewarded for leaving bug-rich strata unfixed.
#[derive(Clone, Debug)]
pub struct DedupedExp3 {
    pub weights: Vec<f64>,
    pub gamma: f64,
    pub seen_root_causes: BTreeSet<String>,
}

impl DedupedExp3 {
    pub fn new(num_strata: usize, gamma: f64) -> Self {
        Self {
            weights: vec![1.0; num_strata],
            gamma: gamma.clamp(0.01, 0.5),
            seen_root_causes: BTreeSet::new(),
        }
    }

    pub fn probs(&self) -> Vec<f64> {
        let k = self.weights.len() as f64;
        let sum: f64 = self.weights.iter().sum();
        self.weights
            .iter()
            .map(|&w| (1.0 - self.gamma) * (w / sum) + self.gamma / k)
            .collect()
    }

    /// Deterministic stratum draw from uniform `u in [0, 1)`.
    pub fn select(&self, u: f64) -> usize {
        let ps = self.probs();
        let mut cdf = 0.0;
        for (i, p) in ps.iter().enumerate() {
            cdf += *p;
            if u < cdf {
                return i;
            }
        }
        ps.len() - 1
    }

    /// Records a candidate defect signature. Returns `true` iff it is a NEW distinct root cause.
    pub fn observe(&mut self, stratum: usize, root_cause: Option<&str>) -> bool {
        let Some(sig) = root_cause else {
            return false;
        };
        if !self.seen_root_causes.insert(sig.to_string()) {
            // Duplicate root cause -> 0 reward (prevents bug-farming!)
            return false;
        }
        let ps = self.probs();
        let p = ps[stratum].max(1e-6);
        let k = self.weights.len() as f64;
        let est = 1.0 / p;
        let factor = crate::det_math::exp_f64((self.gamma * est / k).min(5.0));
        self.weights[stratum] *= factor;
        // Normalize weights to prevent float overflow over long runs
        let max_w = self.weights.iter().copied().fold(1.0f64, f64::max);
        for w in &mut self.weights {
            *w /= max_w;
        }
        true
    }
}
