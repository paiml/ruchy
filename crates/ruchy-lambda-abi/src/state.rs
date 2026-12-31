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
    initialized: bool,
}

impl Default for RuntimeMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeMachine {
    /// Creates a new state machine starting in [`RuntimeState::Idle`] prior to initialization.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: RuntimeState::Idle,
            initialized: false,
        }
    }

    /// Returns the current [`RuntimeState`].
    #[must_use]
    pub const fn state(&self) -> &RuntimeState {
        &self.state
    }

    /// Returns `true` once the runtime has entered the invocation loop via [`Self::begin_next`].
    #[must_use]
    pub const fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Transitions `Idle -> WaitingNext` when initiating `GET /invocation/next`.
    pub fn begin_next(&mut self) -> Result<(), AbiError> {
        match self.state {
            RuntimeState::Idle => {
                self.initialized = true;
                self.state = RuntimeState::WaitingNext;
                Ok(())
            }
            _ => Err(AbiError::InvalidTransition {
                from: self.state.name(),
                event: "begin_next",
            }),
        }
    }

    /// Transitions `WaitingNext -> Idle` when a `/invocation/next` poll fails or is cancelled.
    pub fn abort_next(&mut self) -> Result<(), AbiError> {
        match self.state {
            RuntimeState::WaitingNext => {
                self.state = RuntimeState::Idle;
                Ok(())
            }
            _ => Err(AbiError::InvalidTransition {
                from: self.state.name(),
                event: "abort_next",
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
    ///
    /// Only permitted before the invocation loop has started (`!is_initialized()`).
    pub fn fail_init(&mut self) -> Result<(), AbiError> {
        if !self.initialized && matches!(self.state, RuntimeState::Idle) {
            self.state = RuntimeState::InitFailed;
            Ok(())
        } else {
            Err(AbiError::InvalidTransition {
                from: self.state.name(),
                event: "fail_init",
            })
        }
    }
}
