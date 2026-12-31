//! Live per-function call-trace aggregator and baseline-vs-candidate diffing.

use crate::error::ProfError;
use crate::wasm_index::WasmModuleIndex;
use std::collections::BTreeMap;

/// Default maximum call stack depth enforced during trace ingestion.
pub const DEFAULT_MAX_DEPTH: usize = 1024;

/// Single deterministic trace event emitted on function entry or exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceEvent {
    /// Function `func_idx` entered at monotonic `tick`.
    Enter { func_idx: u32, tick: u64 },
    /// Function `func_idx` exited at monotonic `tick`.
    Exit { func_idx: u32, tick: u64 },
}

/// Aggregated timing and call statistics for one function.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionProfile {
    /// Zero-based WASM function index.
    pub func_idx: u32,
    /// Display name resolved from `WasmModuleIndex` (or `func_<idx>`).
    pub name: String,
    /// Number of times this function was entered.
    pub calls: u64,
    /// Inclusive ticks (outermost activations only, so recursion is not double-counted).
    pub inclusive_ticks: u64,
    /// Exclusive (self) ticks, excluding time spent in callees.
    pub exclusive_ticks: u64,
    /// Exclusive share of `total_ticks` in `[0.0, 100.0]`.
    pub pct_exclusive: f64,
    /// WASM code body size in bytes (`0` if imported or no index provided).
    pub body_bytes: u32,
    /// Whether this function is imported.
    pub imported: bool,
}

/// Complete profile summary produced from a balanced trace.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileSummary {
    /// Sum of top-level elapsed ticks (equals sum of `exclusive_ticks` across all functions).
    pub total_ticks: u64,
    /// Total number of `Enter` + `Exit` events ingested.
    pub total_events: u64,
    /// Functions ranked by `exclusive_ticks` descending, then `func_idx` ascending.
    pub functions: Vec<FunctionProfile>,
}

/// Classification of a per-function timing change between baseline and candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffStatus {
    /// Candidate exclusive ticks decreased beyond the noise threshold.
    Improved,
    /// Candidate exclusive ticks increased beyond the noise threshold.
    Regressed,
    /// Change is within the noise threshold (or both are zero).
    Unchanged,
}

/// Per-function comparison between a baseline and candidate profile.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDiff {
    /// Zero-based WASM function index.
    pub func_idx: u32,
    /// Display name.
    pub name: String,
    /// Baseline exclusive ticks.
    pub baseline_exclusive: u64,
    /// Candidate exclusive ticks.
    pub candidate_exclusive: u64,
    /// Signed delta (`candidate - baseline`); positive means slower.
    pub delta_ticks: i128,
    /// Speedup ratio (`baseline / candidate`); `> 1.0` means candidate is faster.
    pub speedup: f64,
    /// Classification relative to the configured noise threshold.
    pub status: DiffStatus,
}

/// Full comparison between baseline and candidate `ProfileSummary` runs.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileDiff {
    /// Total ticks in the baseline run.
    pub baseline_total_ticks: u64,
    /// Total ticks in the candidate run.
    pub candidate_total_ticks: u64,
    /// Overall speedup (`baseline_total / candidate_total`).
    pub speedup: f64,
    /// Per-function diffs sorted by `delta_ticks.abs()` desc, then `func_idx` asc.
    pub entries: Vec<FunctionDiff>,
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    func_idx: u32,
    enter_tick: u64,
    child_ticks: u64,
}

#[derive(Default)]
struct Acc {
    calls: u64,
    inclusive_ticks: u64,
    exclusive_ticks: u64,
}

/// Stateful call-trace aggregator with strict stack-balance and tick validation.
pub struct Profiler {
    max_depth: usize,
    last_tick: Option<u64>,
    total_ticks: u64,
    total_events: u64,
    stack: Vec<Frame>,
    active_depth: BTreeMap<u32, u32>,
    stats: BTreeMap<u32, Acc>,
}

impl Default for Profiler {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_DEPTH)
    }
}

impl Profiler {
    /// Create a new profiler enforcing at most `max_depth` nested call frames.
    pub fn new(max_depth: usize) -> Self {
        Self {
            max_depth,
            last_tick: None,
            total_ticks: 0,
            total_events: 0,
            stack: Vec::new(),
            active_depth: BTreeMap::new(),
            stats: BTreeMap::new(),
        }
    }

    /// Ingest one `TraceEvent`, validating monotonicity, stack balance, and depth.
    /// Atomic: if an error is returned, profiler state is left completely unchanged.
    pub fn push(&mut self, event: TraceEvent) -> Result<(), ProfError> {
        let tick = match event {
            TraceEvent::Enter { tick, .. } | TraceEvent::Exit { tick, .. } => tick,
        };
        if let Some(prev) = self.last_tick {
            if tick < prev {
                return Err(ProfError::NonMonotonicTick { prev, got: tick });
            }
        }
        let next_events = self
            .total_events
            .checked_add(1)
            .ok_or(ProfError::TickOverflow)?;

        match event {
            TraceEvent::Enter { func_idx, tick } => self.on_enter(func_idx, tick)?,
            TraceEvent::Exit { func_idx, tick } => self.on_exit(func_idx, tick)?,
        }
        self.last_tick = Some(tick);
        self.total_events = next_events;
        Ok(())
    }

    /// Ingest a slice of events in order.
    pub fn extend(&mut self, events: &[TraceEvent]) -> Result<(), ProfError> {
        for &ev in events {
            self.push(ev)?;
        }
        Ok(())
    }

    fn on_enter(&mut self, func_idx: u32, tick: u64) -> Result<(), ProfError> {
        if self.stack.len() >= self.max_depth {
            return Err(ProfError::StackDepthExceeded {
                max: self.max_depth,
            });
        }
        let next_depth = self
            .active_depth
            .get(&func_idx)
            .copied()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(ProfError::TickOverflow)?;
        let next_calls = self
            .stats
            .get(&func_idx)
            .map_or(0, |a| a.calls)
            .checked_add(1)
            .ok_or(ProfError::TickOverflow)?;

        self.stack.push(Frame {
            func_idx,
            enter_tick: tick,
            child_ticks: 0,
        });
        self.active_depth.insert(func_idx, next_depth);
        self.stats.entry(func_idx).or_default().calls = next_calls;
        Ok(())
    }

    fn on_exit(&mut self, func_idx: u32, tick: u64) -> Result<(), ProfError> {
        let frame = match self.stack.last() {
            Some(&f) if f.func_idx == func_idx => f,
            Some(&f) => {
                return Err(ProfError::MismatchedExit {
                    expected: Some(f.func_idx),
                    got: func_idx,
                });
            }
            None => {
                return Err(ProfError::MismatchedExit {
                    expected: None,
                    got: func_idx,
                });
            }
        };

        let elapsed = tick - frame.enter_tick;
        let exclusive = elapsed
            .checked_sub(frame.child_ticks)
            .ok_or(ProfError::TickOverflow)?;
        let cur_depth = self
            .active_depth
            .get(&func_idx)
            .copied()
            .filter(|&d| d > 0)
            .ok_or(ProfError::TickOverflow)?;
        let is_outermost = cur_depth == 1;

        let cur_acc = self.stats.get(&func_idx);
        let next_excl = cur_acc
            .map_or(0, |a| a.exclusive_ticks)
            .checked_add(exclusive)
            .ok_or(ProfError::TickOverflow)?;
        let next_incl = if is_outermost {
            cur_acc
                .map_or(0, |a| a.inclusive_ticks)
                .checked_add(elapsed)
                .ok_or(ProfError::TickOverflow)?
        } else {
            cur_acc.map_or(0, |a| a.inclusive_ticks)
        };
        let parent_next = if self.stack.len() >= 2 {
            Some(
                self.stack[self.stack.len() - 2]
                    .child_ticks
                    .checked_add(elapsed)
                    .ok_or(ProfError::TickOverflow)?,
            )
        } else {
            None
        };
        let total_next = if parent_next.is_none() {
            Some(
                self.total_ticks
                    .checked_add(elapsed)
                    .ok_or(ProfError::TickOverflow)?,
            )
        } else {
            None
        };

        // Commit all mutations only after every check succeeds.
        self.stack.pop();
        self.active_depth.insert(func_idx, cur_depth - 1);
        let acc = self.stats.entry(func_idx).or_default();
        acc.exclusive_ticks = next_excl;
        acc.inclusive_ticks = next_incl;
        if let Some(child_ticks) = parent_next {
            if let Some(parent) = self.stack.last_mut() {
                parent.child_ticks = child_ticks;
            }
        } else if let Some(total) = total_next {
            self.total_ticks = total;
        }
        Ok(())
    }

    /// Finalize the trace and return a deterministically ranked `ProfileSummary`.
    pub fn finish(self, index: Option<&WasmModuleIndex>) -> Result<ProfileSummary, ProfError> {
        if !self.stack.is_empty() {
            return Err(ProfError::UnclosedFrames {
                depth: self.stack.len(),
            });
        }
        let mut functions = Vec::with_capacity(self.stats.len());
        for (func_idx, acc) in self.stats {
            let meta = index.and_then(|ix| ix.get(func_idx));
            let name = index.map_or_else(
                || format!("func_{func_idx}"),
                |ix| ix.display_name(func_idx),
            );
            let pct_exclusive = if self.total_ticks == 0 {
                0.0
            } else {
                (acc.exclusive_ticks as f64) * 100.0 / (self.total_ticks as f64)
            };
            functions.push(FunctionProfile {
                func_idx,
                name,
                calls: acc.calls,
                inclusive_ticks: acc.inclusive_ticks,
                exclusive_ticks: acc.exclusive_ticks,
                pct_exclusive,
                body_bytes: meta.map_or(0, |m| m.body_bytes),
                imported: meta.is_some_and(|m| m.imported),
            });
        }
        functions.sort_by(|a, b| {
            b.exclusive_ticks
                .cmp(&a.exclusive_ticks)
                .then_with(|| a.func_idx.cmp(&b.func_idx))
        });
        Ok(ProfileSummary {
            total_ticks: self.total_ticks,
            total_events: self.total_events,
            functions,
        })
    }
}

/// Compare a baseline and candidate profile using `noise_fraction` (e.g. `0.02` for 2%).
pub fn diff_profiles(
    baseline: &ProfileSummary,
    candidate: &ProfileSummary,
    noise_fraction: f64,
) -> ProfileDiff {
    let mut by_idx: BTreeMap<u32, (String, u64, u64)> = BTreeMap::new();
    for f in &baseline.functions {
        by_idx.insert(f.func_idx, (f.name.clone(), f.exclusive_ticks, 0));
    }
    for f in &candidate.functions {
        by_idx
            .entry(f.func_idx)
            .and_modify(|e| e.2 = f.exclusive_ticks)
            .or_insert_with(|| (f.name.clone(), 0, f.exclusive_ticks));
    }

    let threshold = noise_fraction.max(0.0);
    let mut entries = Vec::with_capacity(by_idx.len());
    for (func_idx, (name, base_ex, cand_ex)) in by_idx {
        let delta_ticks = i128::from(cand_ex) - i128::from(base_ex);
        let speedup = ratio(base_ex, cand_ex);
        let status = classify(base_ex, cand_ex, threshold);
        entries.push(FunctionDiff {
            func_idx,
            name,
            baseline_exclusive: base_ex,
            candidate_exclusive: cand_ex,
            delta_ticks,
            speedup,
            status,
        });
    }
    entries.sort_by(|a, b| {
        b.delta_ticks
            .abs()
            .cmp(&a.delta_ticks.abs())
            .then_with(|| a.func_idx.cmp(&b.func_idx))
    });

    ProfileDiff {
        baseline_total_ticks: baseline.total_ticks,
        candidate_total_ticks: candidate.total_ticks,
        speedup: ratio(baseline.total_ticks, candidate.total_ticks),
        entries,
    }
}

fn ratio(before: u64, after: u64) -> f64 {
    match (before, after) {
        (0, 0) => 1.0,
        (0, _) => 0.0,
        (_, 0) => f64::INFINITY,
        (b, a) => (b as f64) / (a as f64),
    }
}

fn classify(before: u64, after: u64, threshold: f64) -> DiffStatus {
    if before == after {
        return DiffStatus::Unchanged;
    }
    if before == 0 {
        return DiffStatus::Regressed;
    }
    let rel = (i128::from(after) - i128::from(before)) as f64 / (before as f64);
    if rel > threshold {
        DiffStatus::Regressed
    } else if rel < -threshold {
        DiffStatus::Improved
    } else {
        DiffStatus::Unchanged
    }
}
