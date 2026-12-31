//! Deterministic AWS Lambda Custom Runtime lifecycle state machine.

use crate::endpoint::RequestId;
use crate::error::AbiError;
use crate::http::InvocationEvent;

/// Current lifecycle state of a Lambda Custom Runtime worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuntimeState {
    /// Ready to poll `/invocation/next` or report `/init/error`.
    Idle,
    /// Waiting for an invocation event from `/invocation/next`.
    WaitingNext,
    /// Actively executing a handler for a specific `request_id` and `deadline_ms`.
    Handling {
        /// Validated request ID of the active invocation.
        request_id: RequestId,
        /// Invocation deadline in epoch milliseconds.
        deadline_ms: u64,
    },
    /// Terminal state after reporting a fatal runtime initialization error.
    InitFailed,
}

impl RuntimeState {
    /// Returns a static diagnostic label for this state.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::WaitingNext => "WaitingNext",
            Self::Handling { .. } => "Handling",
            Self::InitFailed => "InitFailed",
        }
    }
}

/// Pure, deterministic AWS Lambda runtime protocol state machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeMachine {
    state: RuntimeState,
}

impl Default for RuntimeMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeMachine {
    /// Creates a new state machine starting in [`RuntimeState::Idle`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: RuntimeState::Idle,
        }
    }

    /// Returns the current [`RuntimeState`].
    #[must_use]
    pub const fn state(&self) -> &RuntimeState {
        &self.state
    }

    /// Transitions `Idle -> WaitingNext` when initiating `GET /invocation/next`.
    pub fn begin_next(&mut self) -> Result<(), AbiError> {
        match self.state {
            RuntimeState::Idle => {
                self.state = RuntimeState::WaitingNext;
                Ok(())
            }
            _ => Err(AbiError::InvalidTransition {
                from: self.state.name(),
                event: "begin_next",
            }),
        }
    }

    /// Transitions `WaitingNext -> Handling` upon receiving a validated [`InvocationEvent`].
    pub fn on_invocation(&mut self, event: &InvocationEvent) -> Result<(), AbiError> {
        match self.state {
            RuntimeState::WaitingNext => {
                self.state = RuntimeState::Handling {
                    request_id: event.request_id.clone(),
                    deadline_ms: event.deadline_ms,
                };
                Ok(())
            }
            _ => Err(AbiError::InvalidTransition {
                from: self.state.name(),
                event: "on_invocation",
            }),
        }
    }

    /// Transitions `Handling -> Idle` upon completing `POST /invocation/{id}/response` for the active request ID.
    pub fn complete_response(&mut self, request_id: &RequestId) -> Result<(), AbiError> {
        match &self.state {
            RuntimeState::Handling {
                request_id: active, ..
            } if active == request_id => {
                self.state = RuntimeState::Idle;
                Ok(())
            }
            _ => Err(AbiError::InvalidTransition {
                from: self.state.name(),
                event: "complete_response",
            }),
        }
    }

    /// Transitions `Handling -> Idle` upon completing `POST /invocation/{id}/error` for the active request ID.
    pub fn complete_error(&mut self, request_id: &RequestId) -> Result<(), AbiError> {
        match &self.state {
            RuntimeState::Handling {
                request_id: active, ..
            } if active == request_id => {
                self.state = RuntimeState::Idle;
                Ok(())
            }
            _ => Err(AbiError::InvalidTransition {
                from: self.state.name(),
                event: "complete_error",
            }),
        }
    }

    /// Transitions `Idle -> InitFailed` upon reporting a fatal `POST /init/error`.
    pub fn fail_init(&mut self) -> Result<(), AbiError> {
        match self.state {
            RuntimeState::Idle => {
                self.state = RuntimeState::InitFailed;
                Ok(())
            }
            _ => Err(AbiError::InvalidTransition {
                from: self.state.name(),
                event: "fail_init",
            }),
        }
    }
}
