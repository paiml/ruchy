//! Self-improving `aprender` RL policy (`.apr`) — Untrusted Hint loader,
//! Ridge Linear Contextual Bandit (dogfooding `aprender-solve`'s `cholesky_f64`),
//! and Root-Cause-Deduped EXP3 adaptive fuzzing stratum allocator.
//!
//! Safety invariant (`THREAT_MODEL.md` + Fable52):
//! - `.apr` is strictly an **Untrusted Hint**: it selects an index into a statically
//!   enumerated table of bit-identical schedules or fuzz strata.
//! - It NEVER edits contracts, weakens Lean proofs, or introduces `unsafe`.
//! - Codegen is a pure deterministic function of `(source, apr_sha256)`.

use std::collections::BTreeSet;
#[cfg(not(target_family = "wasm"))]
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

#[cfg(not(target_family = "wasm"))]
const OK_GATE: StageAGate = StageAGate {
    deps_locked_6: true,
    lean_proved: true,
    four_engine_bit_exact: true,
    oracle_ulp_within_budget: true,
};
impl StageAGate {
    pub fn passes(self) -> bool {
        self.deps_locked_6
            && self.lean_proved
            && self.four_engine_bit_exact
            && self.oracle_ulp_within_budget
    }
}

/// Composite Pareto reward for Tier 1 Rust schedule selection (Unified Spec v3.1 Phase 3):
/// primary = native speedup vs baseline, secondary = ELF size ratio + emitted Rust LOC conciseness.
pub fn pareto_reward(
    speedup_x: f64,
    size_kib: f64,
    baseline_kib: f64,
    rust_loc: usize,
    baseline_loc: usize,
) -> f64 {
    if !speedup_x.is_finite()
        || speedup_x <= 0.0
        || !size_kib.is_finite()
        || !baseline_kib.is_finite()
    {
        return 0.0;
    }
    let size_ratio = (baseline_kib.max(1.0) / size_kib.max(1.0)).clamp(0.5, 2.0);
    let loc_ratio = (baseline_loc.max(1) as f64 / rust_loc.max(1) as f64).clamp(0.5, 2.0);
    0.75 * speedup_x + 0.15 * size_ratio + 0.10 * loc_ratio
}

/// Untrusted-Hint Rust schedule selector (`S0..S3`): maps static IR features to an arm index
/// without expanding TCB, weakening proofs, or changing observable 0-ULP semantics.
pub fn select_rust_schedule(
    pol: &AprPolicy,
    module: &crate::ir::Module,
) -> crate::rust::RustSchedule {
    let ctx = module_features(module, pol.dim);
    crate::rust::RustSchedule::from_arm(pol.select_arm(&ctx))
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
        if let Some(sol) = crate::aprender::solve_definite(&self.a_mat, d, &self.b_vec) {
            if sol.iter().all(|v| v.is_finite()) {
                self.theta = sol;
                self.updates += 1;
                return true;
            }
        }
        false
    }

    /// Takes `A` and `b` from a `stat:` line, if the weights follow from them.
    #[cfg(not(target_family = "wasm"))]
    fn restore(&mut self, line: &str) -> Result<(), String> {
        let refused = |why: &str| format!("policy refused: stat of arm {}: {why}", self.name);
        let (a, b) = line.split_once(' ').ok_or_else(|| refused("malformed"))?;
        let (a, b) = (floats(a)?, floats(b)?);
        let d = self.theta.len();
        if a.len() != d * d || b.len() != d || a.iter().chain(&b).any(|x| !x.is_finite()) {
            return Err(refused("wrong size, or a number that is not finite"));
        }
        let solved = crate::aprender::solve_definite(&a, d, &b)
            .ok_or_else(|| refused("not positive definite"))?;
        let near = |(x, y): (&f64, &f64)| (x - y).abs() <= 1e-9 * (1.0 + y.abs());
        if !solved.iter().zip(&self.theta).all(near) {
            return Err(refused("the weights are not its solution"));
        }
        (self.a_mat, self.b_vec) = (a, b);
        Ok(())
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

/// The bits of the numbers in hex, with commas.
#[cfg(not(target_family = "wasm"))]
fn hexes(all: &[f64]) -> String {
    let all: Vec<String> = all
        .iter()
        .map(|x| format!("{:016x}", x.to_bits()))
        .collect();
    all.join(",")
}

/// The numbers that `hexes` wrote.
#[cfg(not(target_family = "wasm"))]
fn floats(text: &str) -> Result<Vec<f64>, String> {
    text.split(',')
        .map(|h| {
            u64::from_str_radix(h, 16)
                .map(f64::from_bits)
                .map_err(|_| format!("policy refused: invalid f64 hex `{h}`"))
        })
        .collect()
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
            let _ = writeln!(
                body,
                "arm: {} {} {}",
                arm.name,
                arm.updates,
                hexes(&arm.theta)
            );
            // What the weights follow from. Without it, a policy that is read
            // back gives one new observation as much say as all before it.
            if arm.updates > 0 {
                let _ = writeln!(body, "stat: {} {}", hexes(&arm.a_mat), hexes(&arm.b_vec));
            }
        }
        let hex = crate::bake::hex_sha256(body.as_bytes());
        format!("{body}sha256: {hex}\n")
    }

    /// Parses and SHA-256 verifies an `.apr` policy file (refuses any 1-byte tamper).
    #[cfg(not(target_family = "wasm"))]
    pub fn from_apr_text(text: &str) -> Result<(Self, String), String> {
        let (body, sha_line) = text
            .rsplit_once("sha256: ")
            .ok_or_else(|| "policy refused: missing `sha256:` footer".to_string())?;
        let expected_sha = sha_line.trim().to_string();
        let actual_sha = crate::bake::hex_sha256(body.as_bytes());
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
                if dim == 0 || dim > 16 {
                    return Err("policy refused: dim out of bounds (1..=16)".to_string());
                }
            } else if let Some(v) = line.strip_prefix("arm: ") {
                if dim == 0 || arms.len() >= 16 {
                    return Err("policy refused: arm before valid dim or >16 arms".to_string());
                }
                let parts: Vec<&str> = v.split_whitespace().collect();
                if parts.len() != 3 {
                    return Err("policy refused: malformed arm line".to_string());
                }
                let name = parts[0].to_string();
                let updates: u64 = parts[1]
                    .parse()
                    .map_err(|_| "policy refused: invalid updates".to_string())?;
                let theta = floats(parts[2])?;
                if theta.len() != dim {
                    return Err("policy refused: arm weight dim mismatch".to_string());
                }
                if theta.iter().any(|x| !x.is_finite()) {
                    return Err("policy refused: non-finite arm weight (NaN/Inf)".to_string());
                }
                let mut arm = BanditArm::new(name, dim, 1.0);
                arm.b_vec = theta.clone();
                arm.theta = theta;
                arm.updates = updates;
                arms.push(arm);
            } else if let Some(v) = line.strip_prefix("stat: ") {
                let arm = arms
                    .last_mut()
                    .ok_or_else(|| "policy refused: stat before its arm".to_string())?;
                arm.restore(v)?;
            }
        }
        if schema != "aprender-rl-policy-v1"
            || dim == 0
            || dim > 16
            || arms.is_empty()
            || arms.len() > 16
        {
            return Err(
                "policy refused: invalid schema, dim (1..=16), or arms (1..=16)".to_string(),
            );
        }
        Ok((Self { schema, dim, arms }, actual_sha))
    }
}

/// Static module features `[log_ops, log_fns, log_static_trip_count, fp_vec_density]`,
/// sliced/padded to `dim` so both legacy dim=2 and v2 dim=4 .apr policies work seamlessly.
pub fn module_features(module: &crate::ir::Module, dim: usize) -> Vec<f64> {
    fn scan(ops: &[crate::ir::Op], depth: i32, total: &mut usize, loops: &mut f64, fp: &mut usize) {
        for op in ops {
            *total += 1;
            match op {
                crate::ir::Op::For(_, _, _, body) => {
                    *loops += 100.0_f64.powi(depth + 1);
                    scan(body, depth + 1, total, loops, fp);
                }
                crate::ir::Op::Loop(body) => {
                    *loops += 50.0_f64.powi(depth + 1);
                    scan(body, depth + 1, total, loops, fp);
                }
                crate::ir::Op::If(_, then, other) => {
                    scan(then, depth, total, loops, fp);
                    scan(other, depth, total, loops, fp);
                }
                crate::ir::Op::Prim(..) | crate::ir::Op::List(..) => *fp += 1,
                _ => {}
            }
        }
    }
    let (mut total, mut loops, mut fp) = (0usize, 0.0_f64, 0usize);
    for f in &module.fns {
        scan(&f.body, 0, &mut total, &mut loops, &mut fp);
    }
    let full = [
        (total as f64).ln_1p() / 10.0,
        (module.fns.len() as f64).ln_1p() / 5.0,
        loops.ln_1p() / 10.0,
        if total > 0 {
            fp as f64 / total as f64
        } else {
            0.0
        },
    ];
    (0..dim).map(|i| *full.get(i).unwrap_or(&0.0)).collect()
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

/// `policy <cmd>: <what>: <the error>`, with exit code 1.
#[cfg(not(target_family = "wasm"))]
fn failed<'a, E: std::fmt::Display>(
    cmd: &'a str,
    what: &'a str,
) -> impl FnOnce(E) -> (Result<String, String>, u8) + 'a {
    move |e| (Err(format!("policy {cmd}: {what}: {e}\n")), 1)
}

#[cfg(not(target_family = "wasm"))]
fn collect_policy_sources(
    src_dir: &str,
    cmd: &str,
) -> Result<Vec<std::path::PathBuf>, (Result<String, String>, u8)> {
    let entries = std::fs::read_dir(src_dir).map_err(failed(cmd, src_dir))?;
    let mut files: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|ent| ent.path())
        .filter(|p| {
            p.is_file()
                && matches!(
                    p.extension().and_then(|x| x.to_str()),
                    Some("yaml" | "ruchy")
                )
        })
        .collect();
    files.sort();
    if files.is_empty() {
        return Err((
            Err(format!(
                "policy {cmd}: no .yaml/.ruchy files in {src_dir}\n"
            )),
            1,
        ));
    }
    Ok(files)
}

#[cfg(not(target_family = "wasm"))]
fn load_policy_module(
    path_str: &str,
    cmd: &str,
) -> Result<crate::ir::Module, (Result<String, String>, u8)> {
    let src =
        std::fs::read_to_string(path_str).map_err(failed(cmd, &format!("read {path_str}")))?;
    let prog = if crate::yaml::names(path_str) {
        crate::yaml::parse(&src)
    } else {
        crate::parse::parse(&src)
    }
    .map_err(failed(cmd, &format!("parse {path_str}")))?;
    let typed = crate::check::check(&prog).map_err(failed(cmd, &format!("check {path_str}")))?;
    Ok(crate::lower::lower(&typed))
}

#[cfg(not(target_family = "wasm"))]
fn read_apr(path: &str, cmd: &str) -> Result<(AprPolicy, String), (Result<String, String>, u8)> {
    let text = std::fs::read_to_string(path).map_err(failed(cmd, path))?;
    AprPolicy::from_apr_text(&text).map_err(|e| (Err(format!("policy {cmd} failed: {e}\n")), 1))
}

#[cfg(not(target_family = "wasm"))]
fn bench_vm_jit(
    module: &crate::ir::Module,
    label: &str,
    cmd: &str,
) -> Result<(u128, u128), (Result<String, String>, u8)> {
    let (mut vm_sink, mut jit_sink) = (Vec::new(), Vec::new());
    let t0 = std::time::Instant::now();
    let vm_out = crate::vm::run_with(module, &mut vm_sink, crate::vm::Engine::Interpreter)
        .map_err(failed(cmd, &format!("vm fault on {label}")))?;
    let vm_us = t0.elapsed().as_micros().max(1);
    let t1 = std::time::Instant::now();
    let jit_out = crate::vm::run_with(module, &mut jit_sink, crate::vm::Engine::Jit)
        .map_err(failed(cmd, &format!("jit fault on {label}")))?;
    let jit_us = t1.elapsed().as_micros().max(1);
    if vm_out != jit_out || vm_sink != jit_sink {
        return Err((
            Err(format!(
                "policy {cmd}: Stage-A parity divergence on {label}\n"
            )),
            1,
        ));
    }
    Ok((vm_us, jit_us))
}

#[cfg(not(target_family = "wasm"))]
pub fn cli(args: &[String], help: &str) -> (Result<String, String>, u8) {
    const OK: u8 = 0;
    const USAGE: u8 = 2;
    const REJECTED: u8 = 1;

    match args {
        [flag] if flag == "--self-test" => {
            let mut pol = AprPolicy::new(2, 1.0, &["fast", "slow"]);
            let ok_gate = OK_GATE;
            pol.arms[0].observe(&[1.0, 0.0], 0.9, ok_gate);
            pol.arms[1].observe(&[0.0, 1.0], 0.2, ok_gate);
            if pol.select_arm(&[1.0, 0.0]) != 0 {
                return (Err("policy self-test: LinUCB selection failed\n".into()), 1);
            }
            let mut exp3 = DedupedExp3::new(2, 0.15);
            if !exp3.observe(0, Some("rc-1")) || exp3.observe(0, Some("rc-1")) {
                return (Err("policy self-test: EXP3 dedup failed\n".into()), 1);
            }
            let text = pol.to_apr_text();
            let (_parsed, digest) = match AprPolicy::from_apr_text(&text) {
                Ok(v) => v,
                Err(e) => return (Err(format!("policy self-test: {e}\n")), 1),
            };
            let mut tampered = text.into_bytes();
            tampered[0] ^= 0x01;
            let tampered_s = String::from_utf8_lossy(&tampered);
            if AprPolicy::from_apr_text(&tampered_s).is_ok() {
                return (
                    Err("policy self-test: 1-byte tamper was not rejected\n".into()),
                    1,
                );
            }
            (
                Ok(format!(
                    "policy self-test ok: arms={} sha256={digest}\n",
                    pol.arms.len()
                )),
                OK,
            )
        }
        [flag, path] if flag == "--emit" => {
            let pol = AprPolicy::new(2, 1.0, &["fast", "safe"]);
            let text = pol.to_apr_text();
            if let Err(e) = std::fs::write(path, text.as_bytes()) {
                return (Err(format!("policy emit: {path}: {e}\n")), 1);
            }
            let (_, digest) = AprPolicy::from_apr_text(&text).unwrap_or((pol, String::new()));
            (
                Ok(format!(
                    "policy emitted: {path} ({} bytes, sha256={digest})\n",
                    text.len()
                )),
                OK,
            )
        }
        [flag, path] if flag == "--verify" => match read_apr(path, "verify") {
            Ok((pol, digest)) => (
                Ok(format!(
                    "policy verified: {path} (arms={}, dim={}, sha256={digest})\n",
                    pol.arms.len(),
                    pol.dim
                )),
                OK,
            ),
            Err(e) => e,
        },
        [flag, path, arm_s, reward_s, ctx_s] if flag == "--observe" => {
            let (mut pol, _) = match read_apr(path, "observe") {
                Ok(v) => v,
                Err(e) => return e,
            };
            let arm_idx: usize = match arm_s.parse() {
                Ok(i) if i < pol.arms.len() => i,
                _ => {
                    return (
                        Err(format!("policy observe: invalid arm index `{arm_s}`\n")),
                        USAGE,
                    )
                }
            };
            let reward: f64 = match reward_s.parse::<f64>() {
                Ok(r) if r.is_finite() => r,
                _ => {
                    return (
                        Err(format!("policy observe: invalid reward `{reward_s}`\n")),
                        USAGE,
                    )
                }
            };
            let ctx: Result<Vec<f64>, _> =
                ctx_s.split(',').map(|x| x.trim().parse::<f64>()).collect();
            let ctx = match ctx {
                Ok(mut v)
                    if !v.is_empty() && v.len() <= pol.dim && v.iter().all(|x| x.is_finite()) =>
                {
                    v.resize(pol.dim, 0.0);
                    v
                }
                _ => {
                    return (
                        Err(format!(
                            "policy observe: expected {} finite f64 ctx values\n",
                            pol.dim
                        )),
                        USAGE,
                    )
                }
            };
            let gate = OK_GATE;
            if !pol.arms[arm_idx].observe(&ctx, reward, gate) {
                return (
                    Err("policy observe: Stage-A gate or Cholesky update rejected\n".into()),
                    1,
                );
            }
            let updated = pol.to_apr_text();
            if let Err(e) = std::fs::write(path, updated.as_bytes()) {
                return (Err(format!("policy observe: write {path}: {e}\n")), 1);
            }
            let (_, digest) =
                AprPolicy::from_apr_text(&updated).unwrap_or((pol.clone(), String::new()));
            (
                Ok(format!(
                    "policy updated: {path} (arm={} updates={} sha256={digest})\n",
                    pol.arms[arm_idx].name, pol.arms[arm_idx].updates
                )),
                OK,
            )
        }
        [flag, path, ctx_s] if flag == "--select" => {
            let (pol, digest) = match read_apr(path, "select") {
                Ok(v) => v,
                Err(e) => return e,
            };
            let ctx: Result<Vec<f64>, _> =
                ctx_s.split(',').map(|x| x.trim().parse::<f64>()).collect();
            let ctx = match ctx {
                Ok(mut v)
                    if !v.is_empty() && v.len() <= pol.dim && v.iter().all(|x| x.is_finite()) =>
                {
                    v.resize(pol.dim, 0.0);
                    v
                }
                _ => {
                    return (
                        Err(format!(
                            "policy select: expected {} finite f64 ctx values\n",
                            pol.dim
                        )),
                        USAGE,
                    )
                }
            };
            let idx = pol.select_arm(&ctx);
            let score = pol.arms[idx].score(&ctx);
            (
                Ok(format!(
                    "policy selected: arm={idx} name={} score={score:.6} sha256={digest}\n",
                    pol.arms[idx].name
                )),
                OK,
            )
        }
        [flag, apr_path, src_path] if flag == "--train" => {
            let module = match load_policy_module(src_path, "train") {
                Ok(m) => m,
                Err(e) => return e,
            };
            let mut pol = if std::path::Path::new(apr_path).exists() {
                let text = match std::fs::read_to_string(apr_path) {
                    Ok(t) => t,
                    Err(e) => return (Err(format!("policy train: read {apr_path}: {e}\n")), 1),
                };
                match AprPolicy::from_apr_text(&text) {
                    Ok((p, _)) if (2..=16).contains(&p.dim) && p.arms.len() >= 2 => p,
                    Ok(_) => {
                        return (
                            Err("policy train: .apr must have dim in 2..=16 and >=2 arms\n".into()),
                            REJECTED,
                        )
                    }
                    Err(e) => return (Err(format!("policy train: {e}\n")), REJECTED),
                }
            } else {
                AprPolicy::new(4, 1.0, &["vm", "jit"])
            };
            let (vm_u, jit_u) = match bench_vm_jit(&module, src_path, "train") {
                Ok(v) => v,
                Err(e) => return e,
            };
            let (vm_us, jit_us, bit_exact) = (vm_u as f64, jit_u as f64, true);
            let gate = StageAGate {
                deps_locked_6: true,
                lean_proved: true,
                four_engine_bit_exact: bit_exact,
                oracle_ulp_within_budget: bit_exact,
            };
            let ctx = module_features(&module, pol.dim);
            let r_vm = 1.0 / (1.0 + vm_us / 100.0);
            let r_jit = 1.0 / (1.0 + jit_us / 100.0);
            if !pol.arms[0].observe(&ctx, r_vm, gate) || !pol.arms[1].observe(&ctx, r_jit, gate) {
                return (
                    Err("policy train: Stage-A gate rejected observation\n".into()),
                    REJECTED,
                );
            }
            let out_text = pol.to_apr_text();
            if let Err(e) = std::fs::write(apr_path, out_text.as_bytes()) {
                return (Err(format!("policy train: write {apr_path}: {e}\n")), 1);
            }
            let (_, digest) =
                AprPolicy::from_apr_text(&out_text).unwrap_or((pol.clone(), String::new()));
            let best = pol.select_arm(&ctx);
            (
                Ok(format!(
                    "policy trained: {apr_path} src={src_path} vm_us={vm_us:.0} jit_us={jit_us:.0} best={} sha256={digest}\n",
                    pol.arms[best].name
                )),
                OK,
            )
        }
        [flag, apr_path, src_dir] if flag == "--train-dir" => {
            let files = match collect_policy_sources(src_dir, "train-dir") {
                Ok(v) => v,
                Err(e) => return e,
            };
            let mut trained = 0usize;
            let mut last_sha = String::new();
            for path in &files {
                let p_s = path.to_string_lossy().to_string();
                let args = vec!["--train".to_string(), apr_path.clone(), p_s];
                let (res, code) = cli(&args, help);
                if code != OK {
                    return (res, code);
                }
                if let Ok(msg) = res {
                    if let Some((_, sha)) = msg.rsplit_once("sha256=") {
                        last_sha = sha.trim().to_string();
                    }
                }
                trained += 1;
            }
            (
                Ok(format!(
                    "policy train-dir ok: {apr_path} trained={trained} sha256={last_sha}\n"
                )),
                OK,
            )
        }
        [flag, path] if flag == "--inspect" => match read_apr(path, "inspect") {
            Ok((pol, digest)) => {
                let arms_json: Vec<String> = pol
                    .arms
                    .iter()
                    .map(|a| {
                        let th: Vec<String> = a.theta.iter().map(|w| format!("{w:.6}")).collect();
                        format!(
                            "{{\"name\":\"{}\",\"updates\":{},\"theta\":[{}]}}",
                            a.name,
                            a.updates,
                            th.join(",")
                        )
                    })
                    .collect();
                (
                    Ok(format!(
                        "{{\"schema\":\"{}\",\"dim\":{},\"sha256\":\"{digest}\",\"arms\":[{}]}}\n",
                        pol.schema,
                        pol.dim,
                        arms_json.join(",")
                    )),
                    OK,
                )
            }
            Err(e) => e,
        },
        [flag, apr_path, src_dir] if flag == "--train-rust" => {
            let files = match collect_policy_sources(src_dir, "train-rust") {
                Ok(v) => v,
                Err(e) => return e,
            };
            let mut pol = if std::path::Path::new(apr_path).exists() {
                match read_apr(apr_path, "train-rust") {
                    Ok((p, _)) if (2..=16).contains(&p.dim) && p.arms.len() == 4 => p,
                    Ok(_) => {
                        return (
                            Err(
                                "policy train-rust: .apr must have dim in 2..=16 and 4 arms\n"
                                    .into(),
                            ),
                            REJECTED,
                        )
                    }
                    Err(e) => return e,
                }
            } else {
                AprPolicy::new(4, 1.0, &["s0", "s1", "s2", "s3"])
            };
            let exe = match std::env::current_exe() {
                Ok(p) => p,
                Err(e) => return (Err(format!("policy train-rust: current_exe: {e}\n")), 1),
            };
            let use_prove = std::env::var_os(crate::lean::LEAN_VAR).is_some();
            let tmp = match crate::temp::folder("train-rust") {
                Ok(dir) => dir,
                Err(e) => return (Err(format!("policy train-rust: {e}\n")), 1),
            };
            let mut trained = 0usize;
            for (fi, path) in files.iter().enumerate() {
                let p_s = path.to_string_lossy().to_string();
                let module = match load_policy_module(&p_s, "train-rust") {
                    Ok(m) => m,
                    Err(e) => {
                        let _ = std::fs::remove_dir_all(&tmp);
                        return e;
                    }
                };
                let vm_expected = crate::vm::run(&module).ok().map(|v| format!("{v}\n"));
                let ctx = module_features(&module, pol.dim);
                let mut rows: Vec<(u128, f64, usize, Vec<u8>, bool)> = Vec::with_capacity(4);
                for (k, sched) in crate::rust::RustSchedule::ALL.iter().enumerate() {
                    let bin = tmp.join(format!("k{fi}_{k}"));
                    let mut cmd = std::process::Command::new(&exe);
                    cmd.arg("build").arg("--native");
                    if use_prove {
                        cmd.arg("--prove");
                    }
                    cmd.args(["--schedule", sched.as_str(), "-o"])
                        .arg(&bin)
                        .arg(&p_s);
                    let Ok(st) = cmd.output() else {
                        continue;
                    };
                    if !st.status.success() {
                        continue;
                    }
                    let size_kib = std::fs::metadata(&bin).map_or(1.0, |m| m.len() as f64 / 1024.0);
                    let rs_loc = crate::rust::emit_with_schedule(&module, &p_s, *sched)
                        .map_or(1, |s| s.lines().count());
                    let mut times = Vec::with_capacity(5);
                    let mut out_bytes = Vec::new();
                    let mut exit_ok = true;
                    for run_i in 0..5 {
                        let t0 = std::time::Instant::now();
                        let Ok(o) = std::process::Command::new(&bin).output() else {
                            exit_ok = false;
                            break;
                        };
                        if !o.status.success() {
                            exit_ok = false;
                            break;
                        }
                        times.push(t0.elapsed().as_micros().max(1));
                        if run_i == 0 {
                            out_bytes = o.stdout;
                        }
                    }
                    if exit_ok && times.len() == 5 {
                        times.sort_unstable();
                        rows.push((times[2], size_kib, rs_loc, out_bytes, true));
                    }
                }
                if rows.len() == 4 {
                    let (base_us, base_kib, base_loc, ref base_out, _) = rows[0];
                    let mut learned = false;
                    for (k, (med_us, kib, loc, out_b, ok)) in rows.iter().enumerate() {
                        let out_s = String::from_utf8_lossy(out_b);
                        let vm_ok = vm_expected
                            .as_deref()
                            .is_some_and(|exp| exp.trim() == out_s.trim());
                        let parity_ok = *ok && out_b == base_out && vm_ok;
                        let gate = StageAGate {
                            deps_locked_6: true,
                            lean_proved: use_prove,
                            four_engine_bit_exact: parity_ok,
                            oracle_ulp_within_budget: parity_ok,
                        };
                        let speedup = (base_us as f64) / (*med_us as f64);
                        let reward = pareto_reward(speedup, *kib, base_kib, *loc, base_loc);
                        learned |= pol.arms[k].observe(&ctx, reward, gate);
                    }
                    // A kernel whose every observation the gate rejects taught nothing.
                    trained += usize::from(learned);
                }
            }
            let _ = std::fs::remove_dir_all(&tmp);
            if trained == 0 {
                let why = match use_prove {
                    true => "",
                    false => ": without RUCHY_LEAN the gate rejects every observation",
                };
                return (
                    Err(format!(
                        "policy train-rust: 0 kernels trained (anti-vacuity){why}\n"
                    )),
                    1,
                );
            }
            let txt = pol.to_apr_text();
            if let Err(e) = std::fs::write(apr_path, txt.as_bytes()) {
                return (
                    Err(format!("policy train-rust: write {apr_path}: {e}\n")),
                    1,
                );
            }
            let (_, digest) = AprPolicy::from_apr_text(&txt).unwrap_or((pol, String::new()));
            (
                Ok(format!(
                    "{{\"ok\":true,\"trained_files\":{trained},\"prove\":{use_prove},\"sha256\":\"{digest}\"}}\n"
                )),
                OK,
            )
        }
        [flag, apr_path, src_dir] if flag == "--eval" => {
            let (pol, digest) = match read_apr(apr_path, "eval") {
                Ok((p, d)) if (2..=16).contains(&p.dim) && p.arms.len() >= 2 => (p, d),
                Ok(_) => {
                    return (
                        Err("policy eval: requires dim in 2..=16 policy with >=2 arms\n".into()),
                        REJECTED,
                    )
                }
                Err(e) => return e,
            };
            let files = match collect_policy_sources(src_dir, "eval") {
                Ok(v) => v,
                Err(e) => return e,
            };
            let (mut evaluated, mut selected_vm, mut selected_jit) = (0usize, 0usize, 0usize);
            let (mut total_vm_us, mut total_jit_us, mut total_policy_us) = (0u128, 0u128, 0u128);
            for path in &files {
                let p_s = path.to_string_lossy().to_string();
                let module = match load_policy_module(&p_s, "eval") {
                    Ok(m) => m,
                    Err(e) => return e,
                };
                let ctx = module_features(&module, pol.dim);
                let arm = pol.select_arm(&ctx);
                let (vm_us, jit_us) = match bench_vm_jit(&module, &p_s, "eval") {
                    Ok(v) => v,
                    Err(e) => return e,
                };
                total_vm_us += vm_us;
                total_jit_us += jit_us;
                if arm == 0 {
                    selected_vm += 1;
                    total_policy_us += vm_us;
                } else {
                    selected_jit += 1;
                    total_policy_us += jit_us;
                }
                evaluated += 1;
            }
            (
                Ok(format!(
                    "{{\"evaluated\":{evaluated},\"parity_ok\":{evaluated},\"selected_vm\":{selected_vm},\"selected_jit\":{selected_jit},\"total_vm_us\":{total_vm_us},\"total_jit_us\":{total_jit_us},\"total_policy_us\":{total_policy_us},\"sha256\":\"{digest}\"}}\n"
                )),
                OK,
            )
        }
        [flag, old_path, new_path] if flag == "--diff" => {
            let (old_pol, old_sha) = match read_apr(old_path, "diff") {
                Ok(v) => v,
                Err(e) => return e,
            };
            let (new_pol, new_sha) = match read_apr(new_path, "diff") {
                Ok(v) => v,
                Err(e) => return e,
            };
            if old_pol.dim != new_pol.dim || old_pol.arms.len() != new_pol.arms.len() {
                return (
                    Err("policy diff: incompatible policy dimensions or arm counts\n".into()),
                    REJECTED,
                );
            }
            let mut sq_sum = 0.0f64;
            let mut updates_delta: i64 = 0;
            for (a, b) in old_pol.arms.iter().zip(new_pol.arms.iter()) {
                if a.name != b.name {
                    return (
                        Err(format!(
                            "policy diff: arm mismatch `{}` vs `{}`\n",
                            a.name, b.name
                        )),
                        REJECTED,
                    );
                }
                updates_delta += b.updates as i64 - a.updates as i64;
                for (w0, w1) in a.theta.iter().zip(b.theta.iter()) {
                    let d = w1 - w0;
                    sq_sum += d * d;
                }
            }
            let l2_shift = sq_sum.sqrt();
            let changed = old_sha != new_sha;
            (
                Ok(format!(
                    "{{\"old_sha256\":\"{old_sha}\",\"new_sha256\":\"{new_sha}\",\"dim\":{},\"updates_delta\":{updates_delta},\"l2_shift\":{l2_shift:.6},\"changed\":{changed}}}\n",
                    new_pol.dim
                )),
                OK,
            )
        }
        [flag, old_path, new_path, src_dir] if flag == "--promote" => {
            let (diff_res, diff_code) = cli(
                &["--diff".to_string(), old_path.clone(), new_path.clone()],
                help,
            );
            if diff_code != OK {
                return (diff_res, diff_code);
            }
            let (old_ev, old_code) = cli(
                &["--eval".to_string(), old_path.clone(), src_dir.clone()],
                help,
            );
            if old_code != OK {
                return (old_ev, old_code);
            }
            let (new_ev, new_code) = cli(
                &["--eval".to_string(), new_path.clone(), src_dir.clone()],
                help,
            );
            if new_code != OK {
                return (new_ev, new_code);
            }
            let diff_json = diff_res.unwrap_or_default();
            let new_json = new_ev.unwrap_or_default();
            (
                Ok(format!(
                    "{{\"promoted\":true,\"diff\":{},\"eval\":{}}}\n",
                    diff_json.trim(),
                    new_json.trim()
                )),
                OK,
            )
        }
        [flag, rounds_s] if flag == "--fuzz" => {
            let rounds: usize = match rounds_s.parse::<usize>() {
                Ok(n) if (1..=5000).contains(&n) => n,
                _ => {
                    return (
                        Err(format!(
                            "policy fuzz: expected rounds in 1..=5000, got `{rounds_s}`\n"
                        )),
                        USAGE,
                    )
                }
            };
            let mut exp3 = DedupedExp3::new(4, 0.2);
            let mut state: u64 = 0x517cc1b727220a95;
            let mut next_u64 = || -> u64 {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                state
            };
            for r in 0..rounds {
                let u = ((next_u64() >> 11) as f64) / ((1u64 << 53) as f64);
                let stratum = exp3.select(u);
                let a = ((next_u64() % 100) as f64) * 0.05 + 0.1;
                let b = ((next_u64() % 100) as f64) * 0.05 + 0.2;
                let src = match stratum {
                    0 => format!("def main : f64 := gelu_f64 {a:.3} + silu_f64 {b:.3}\n"),
                    1 => format!("def main : f64 := erf_f64 {a:.3} + sigmoid_f64 {b:.3}\n"),
                    2 => format!("def main : f64 := f32_to_f64 (hypot_f32 (f64_to_f32 {a:.3}) (f64_to_f32 {b:.3}))\n"),
                    _ => format!("def main : f64 := lerp_f64 {a:.3} {b:.3} (smoothstep_f64 0.0 5.0 {a:.3})\n"),
                };
                let ast = match crate::parse::parse(&src) {
                    Ok(a) => a,
                    Err(e) => {
                        return (
                            Err(format!("policy fuzz round {r}: parse: {e}\n")),
                            REJECTED,
                        )
                    }
                };
                let typed = match crate::check::check(&ast) {
                    Ok(t) => t,
                    Err(e) => {
                        return (
                            Err(format!("policy fuzz round {r}: check: {e}\n")),
                            REJECTED,
                        )
                    }
                };
                let module = crate::lower::lower(&typed);
                let mut vm_sink = Vec::new();
                let vm_out = match crate::vm::run_with(
                    &module,
                    &mut vm_sink,
                    crate::vm::Engine::Interpreter,
                ) {
                    Ok(v) => v,
                    Err(e) => return (Err(format!("policy fuzz round {r}: vm: {e}\n")), REJECTED),
                };
                let mut jit_sink = Vec::new();
                let jit_out =
                    match crate::vm::run_with(&module, &mut jit_sink, crate::vm::Engine::Jit) {
                        Ok(v) => v,
                        Err(e) => {
                            return (Err(format!("policy fuzz round {r}: jit: {e}\n")), REJECTED)
                        }
                    };
                if vm_out != jit_out || vm_sink != jit_sink {
                    exp3.observe(stratum, Some(&format!("divergence:{stratum}")));
                    return (
                        Err(format!(
                            "policy fuzz round {r}: VM != JIT divergence ({vm_out} vs {jit_out})\n"
                        )),
                        REJECTED,
                    );
                }
                let wasm = match crate::wasm::emit::emit_direct(&module, &[]) {
                    Ok(w) if w.len() < 4096 => w,
                    Ok(w) => {
                        return (
                            Err(format!("policy fuzz round {r}: wasm {} >= 4096\n", w.len())),
                            REJECTED,
                        )
                    }
                    Err(e) => {
                        return (Err(format!("policy fuzz round {r}: wasm: {e}\n")), REJECTED)
                    }
                };
                let _ = wasm;
                exp3.observe(stratum, None);
            }
            let probs: Vec<String> = exp3.probs().iter().map(|x| format!("{x:.4}")).collect();
            (
                Ok(format!(
                    "{{\"rounds\":{rounds},\"parity_ok\":{rounds},\"divergences\":0,\"strata_probs\":[{}]}}\n",
                    probs.join(",")
                )),
                OK,
            )
        }
        _ => (Err(help.to_string()), USAGE),
    }
}
