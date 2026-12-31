//! Error types for the AWS Lambda Custom Runtime wire protocol ABI.

use std::fmt;

/// Errors returned by endpoint parsing, HTTP framing, invocation decoding, or lifecycle transitions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AbiError {
    /// `AWS_LAMBDA_RUNTIME_API` endpoint string failed validation.
    InvalidEndpoint(&'static str),
    /// AWS Lambda request ID failed validation.
    InvalidRequestId(&'static str),
    /// Outgoing header value failed validation (e.g. CR/LF/control chars or empty).
    InvalidHeaderValue(&'static str),
    /// Outgoing or incoming body exceeded `MAX_BODY_BYTES`.
    PayloadTooLarge {
        /// Actual byte length.
        actual: usize,
        /// Maximum permitted byte length.
        max: usize,
    },
    /// Incoming HTTP/1.1 response violated strict wire framing or smuggling rules.
    MalformedHttp(&'static str),
    /// Incoming invocation response was missing required Lambda headers or had non-200 status.
    InvalidInvocation(&'static str),
    /// Runtime lifecycle state machine rejected an illegal transition or mismatched request ID.
    InvalidTransition {
        /// Current state name.
        from: &'static str,
        /// Attempted event or action name.
        event: &'static str,
    },
}

impl fmt::Display for AbiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEndpoint(msg) => write!(f, "invalid runtime endpoint: {msg}"),
            Self::InvalidRequestId(msg) => write!(f, "invalid request id: {msg}"),
            Self::InvalidHeaderValue(msg) => write!(f, "invalid header value: {msg}"),
            Self::PayloadTooLarge { actual, max } => {
                write!(f, "payload too large: {actual} bytes exceeds max {max}")
            }
            Self::MalformedHttp(msg) => write!(f, "malformed HTTP/1.1 response: {msg}"),
            Self::InvalidInvocation(msg) => write!(f, "invalid Lambda invocation event: {msg}"),
            Self::InvalidTransition { from, event } => {
                write!(f, "invalid runtime state transition from {from} on {event}")
            }
        }
    }
}

impl std::error::Error for AbiError {}
