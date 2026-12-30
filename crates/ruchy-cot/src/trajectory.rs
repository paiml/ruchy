use crate::action::RewriteAction;
use crate::error::CotError;
use crate::target::TargetProfile;
use crate::turn::{parse_cot_turn, CotTurn};

/// Default maximum number of turns in a single optimization trajectory.
pub const DEFAULT_MAX_STEPS: usize = 16;

/// A validated multi-step chain-of-thought optimization trajectory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CotTrajectory {
    pub turns: Vec<CotTurn>,
}

impl CotTrajectory {
    /// Wraps a sequence of turns into a trajectory (call [`Self::validate`] to
    /// enforce trajectory-level invariants).
    #[must_use]
    pub const fn new(turns: Vec<CotTurn>) -> Self {
        Self { turns }
    }

    /// Returns the turns in this trajectory.
    #[must_use]
    pub fn turns(&self) -> &[CotTurn] {
        &self.turns
    }

    /// Parses each raw turn and validates the full trajectory against
    /// `max_steps` and `max_thought_bytes`.
    pub fn parse_and_validate(
        raw_turns: &[&str],
        max_steps: usize,
        max_thought_bytes: usize,
    ) -> Result<Self, CotError> {
        check_step_budget(raw_turns.len(), max_steps)?;
        let mut turns = Vec::with_capacity(raw_turns.len());
        for raw in raw_turns {
            turns.push(parse_cot_turn(raw, max_thought_bytes)?);
        }
        let traj = Self { turns };
        traj.validate(max_steps, max_thought_bytes)?;
        Ok(traj)
    }

    /// Validates step budget, per-turn schema, target consistency, monotonic
    /// `Done` termination, and zero duplicate consecutive actions.
    pub fn validate(&self, max_steps: usize, max_thought_bytes: usize) -> Result<(), CotError> {
        check_step_budget(self.turns.len(), max_steps)?;

        let mut expected_target: Option<TargetProfile> = None;
        let last_idx = self.turns.len() - 1;

        for (idx, turn) in self.turns.iter().enumerate() {
            turn.validate(max_thought_bytes)?;
            check_target_consistency(&mut expected_target, turn.target)?;
            check_turn_progression(&self.turns, idx, last_idx)?;
        }

        if self.turns[last_idx].action != RewriteAction::Done {
            return Err(CotError::MissingDoneTermination);
        }

        Ok(())
    }

    /// Serializes the trajectory as deterministic newline-delimited JSONL.
    #[must_use]
    pub fn to_canonical_jsonl(&self) -> String {
        let mut out = String::new();
        for (idx, turn) in self.turns.iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            out.push_str(&turn.to_canonical_jsonl());
        }
        out
    }
}

fn check_step_budget(steps: usize, max_steps: usize) -> Result<(), CotError> {
    if steps == 0 {
        return Err(CotError::EmptyTrajectory);
    }
    if steps > max_steps {
        return Err(CotError::StepBudgetExceeded { steps, max_steps });
    }
    Ok(())
}

fn check_target_consistency(
    expected: &mut Option<TargetProfile>,
    target: Option<TargetProfile>,
) -> Result<(), CotError> {
    let Some(found) = target else {
        return Ok(());
    };
    match *expected {
        None => {
            *expected = Some(found);
            Ok(())
        }
        Some(prev) if prev != found => Err(CotError::TargetMismatch {
            expected: prev.as_str().to_owned(),
            found: found.as_str().to_owned(),
        }),
        Some(_) => Ok(()),
    }
}

fn check_turn_progression(turns: &[CotTurn], idx: usize, last_idx: usize) -> Result<(), CotError> {
    let turn = &turns[idx];
    if idx < last_idx && turn.action == RewriteAction::Done {
        return Err(CotError::ActionAfterDone { step: idx + 1 });
    }
    if idx > 0 && turns[idx - 1].action.is_equivalent(&turn.action) {
        return Err(CotError::DuplicateConsecutiveAction {
            step: idx,
            action: turn.action.to_string(),
        });
    }
    Ok(())
}
