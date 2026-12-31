//! Ruchy 5.0 compiler, verifier, effect, WASM, and runtime error taxonomy.

/// Number of concrete trainable error categories (excludes [`ErrorCategory::Unknown`]).
pub const NUM_CLASSES: usize = 27;

/// Concrete Ruchy 5.0 error categories across all compiler and runtime phases.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum ErrorCategory {
    /// Invalid lexical token or illegal character.
    LexInvalidToken = 0,
    /// Unexpected token encountered during parsing.
    ParseUnexpectedToken = 1,
    /// Unclosed parenthesis, bracket, brace, or string literal.
    ParseUnclosedDelimiter = 2,
    /// Missing statement terminator or semicolon.
    ParseMissingSemicolon = 3,
    /// Malformed expression syntax.
    ParseInvalidExpression = 4,
    /// Incompatible types in expression or assignment.
    TypeMismatch = 5,
    /// Type inference requires an explicit type annotation.
    TypeAnnotationNeeded = 6,
    /// Wrong number of arguments passed to a function or constructor.
    TypeArityMismatch = 7,
    /// Access to a nonexistent struct/record field.
    TypeInvalidField = 8,
    /// Attempt to call a non-function value.
    TypeNotCallable = 9,
    /// Reference to an undefined variable or identifier.
    NameUndefinedVar = 10,
    /// Call to an undefined function.
    NameUndefinedFunction = 11,
    /// Duplicate definition in the same scope.
    NameDuplicateDefinition = 12,
    /// Function body return type disagrees with its signature.
    FunctionReturnMismatch = 13,
    /// `break` or `continue` used outside a loop.
    ControlFlowBreakOutsideLoop = 14,
    /// `match` expression does not cover all possible variants/values.
    ControlFlowNonExhaustiveMatch = 15,
    /// Ownership or borrow conflict (use after move or overlapping mutable borrow).
    OwnershipBorrowConflict = 16,
    /// Contract `requires` precondition failed verification.
    VerifyRequiresFailed = 17,
    /// Contract `ensures` postcondition failed verification.
    VerifyEnsuresFailed = 18,
    /// Proof obligation or solver timed out.
    VerifyProofTimeout = 19,
    /// Algebraic effect performed without an enclosing handler.
    EffectUnhandled = 20,
    /// `resume` value type does not match the effect operation return type.
    EffectResumeTypeMismatch = 21,
    /// Construct not supported by the Rust transpiler backend.
    TranspileUnsupportedConstruct = 22,
    /// WebAssembly linear memory access out of bounds.
    WasmMemoryOutOfBounds = 23,
    /// Integer or checked division/modulo by zero at runtime.
    RuntimeDivisionByZero = 24,
    /// Array/slice/vector index out of bounds at runtime.
    RuntimeIndexOutOfBounds = 25,
    /// Maximum call depth exceeded (infinite or overly deep recursion).
    RuntimeStackOverflow = 26,
    /// Fallback category for unrecognized diagnostics.
    Unknown = 255,
}

impl ErrorCategory {
    /// All concrete trainable error categories in canonical index order (`0..NUM_CLASSES`).
    pub const ALL: &'static [ErrorCategory] = &[
        Self::LexInvalidToken,
        Self::ParseUnexpectedToken,
        Self::ParseUnclosedDelimiter,
        Self::ParseMissingSemicolon,
        Self::ParseInvalidExpression,
        Self::TypeMismatch,
        Self::TypeAnnotationNeeded,
        Self::TypeArityMismatch,
        Self::TypeInvalidField,
        Self::TypeNotCallable,
        Self::NameUndefinedVar,
        Self::NameUndefinedFunction,
        Self::NameDuplicateDefinition,
        Self::FunctionReturnMismatch,
        Self::ControlFlowBreakOutsideLoop,
        Self::ControlFlowNonExhaustiveMatch,
        Self::OwnershipBorrowConflict,
        Self::VerifyRequiresFailed,
        Self::VerifyEnsuresFailed,
        Self::VerifyProofTimeout,
        Self::EffectUnhandled,
        Self::EffectResumeTypeMismatch,
        Self::TranspileUnsupportedConstruct,
        Self::WasmMemoryOutOfBounds,
        Self::RuntimeDivisionByZero,
        Self::RuntimeIndexOutOfBounds,
        Self::RuntimeStackOverflow,
    ];

    /// Converts a `u8` discriminant label to an [`ErrorCategory`], mapping invalid labels to [`ErrorCategory::Unknown`].
    #[must_use]
    pub const fn from_label(label: u8) -> Self {
        match label {
            0 => Self::LexInvalidToken,
            1 => Self::ParseUnexpectedToken,
            2 => Self::ParseUnclosedDelimiter,
            3 => Self::ParseMissingSemicolon,
            4 => Self::ParseInvalidExpression,
            5 => Self::TypeMismatch,
            6 => Self::TypeAnnotationNeeded,
            7 => Self::TypeArityMismatch,
            8 => Self::TypeInvalidField,
            9 => Self::TypeNotCallable,
            10 => Self::NameUndefinedVar,
            11 => Self::NameUndefinedFunction,
            12 => Self::NameDuplicateDefinition,
            13 => Self::FunctionReturnMismatch,
            14 => Self::ControlFlowBreakOutsideLoop,
            15 => Self::ControlFlowNonExhaustiveMatch,
            16 => Self::OwnershipBorrowConflict,
            17 => Self::VerifyRequiresFailed,
            18 => Self::VerifyEnsuresFailed,
            19 => Self::VerifyProofTimeout,
            20 => Self::EffectUnhandled,
            21 => Self::EffectResumeTypeMismatch,
            22 => Self::TranspileUnsupportedConstruct,
            23 => Self::WasmMemoryOutOfBounds,
            24 => Self::RuntimeDivisionByZero,
            25 => Self::RuntimeIndexOutOfBounds,
            26 => Self::RuntimeStackOverflow,
            _ => Self::Unknown,
        }
    }

    /// Returns the `u8` discriminant label for this category.
    #[must_use]
    pub const fn to_label(self) -> u8 {
        self as u8
    }

    /// Returns the dense class index (`0..NUM_CLASSES`) for concrete categories, or `NUM_CLASSES` for [`Self::Unknown`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Unknown => NUM_CLASSES,
            other => other as usize,
        }
    }

    /// Converts a dense class index (`0..NUM_CLASSES`) to a concrete [`ErrorCategory`].
    #[must_use]
    pub const fn from_index(index: usize) -> Option<Self> {
        if index < Self::ALL.len() {
            Some(Self::ALL[index])
        } else {
            None
        }
    }

    /// Returns the compiler or runtime phase name associated with this category.
    #[must_use]
    pub const fn phase_name(self) -> &'static str {
        match self {
            Self::LexInvalidToken => "lex",
            Self::ParseUnexpectedToken
            | Self::ParseUnclosedDelimiter
            | Self::ParseMissingSemicolon
            | Self::ParseInvalidExpression => "parse",
            Self::TypeMismatch
            | Self::TypeAnnotationNeeded
            | Self::TypeArityMismatch
            | Self::TypeInvalidField
            | Self::TypeNotCallable
            | Self::NameUndefinedVar
            | Self::NameUndefinedFunction
            | Self::NameDuplicateDefinition
            | Self::FunctionReturnMismatch
            | Self::ControlFlowBreakOutsideLoop
            | Self::ControlFlowNonExhaustiveMatch
            | Self::OwnershipBorrowConflict => "typecheck",
            Self::VerifyRequiresFailed | Self::VerifyEnsuresFailed | Self::VerifyProofTimeout => {
                "verify"
            }
            Self::EffectUnhandled | Self::EffectResumeTypeMismatch => "effect",
            Self::TranspileUnsupportedConstruct => "transpile",
            Self::WasmMemoryOutOfBounds => "wasm",
            Self::RuntimeDivisionByZero
            | Self::RuntimeIndexOutOfBounds
            | Self::RuntimeStackOverflow => "runtime",
            Self::Unknown => "unknown",
        }
    }

    /// Returns an actionable fix suggestion for this error category.
    #[must_use]
    pub const fn fix_suggestion(self) -> &'static str {
        match self {
            Self::LexInvalidToken => {
                "Remove or escape the invalid character or malformed literal token."
            }
            Self::ParseUnexpectedToken => {
                "Check syntax around the reported token for a missing operator, comma, or keyword."
            }
            Self::ParseUnclosedDelimiter => {
                "Close the unmatched parenthesis, bracket, brace, or string quote."
            }
            Self::ParseMissingSemicolon => {
                "Insert a terminating semicolon or newline between adjacent statements."
            }
            Self::ParseInvalidExpression => {
                "Rewrite the expression with valid operands and operator precedence."
            }
            Self::TypeMismatch => {
                "Convert the value explicitly or align the expression type with the expected type."
            }
            Self::TypeAnnotationNeeded => {
                "Add an explicit type annotation (e.g. `let x: i64 = ...`) to resolve inference."
            }
            Self::TypeArityMismatch => {
                "Pass the exact number of arguments required by the function signature."
            }
            Self::TypeInvalidField => {
                "Verify the field name and spelling against the struct or record definition."
            }
            Self::TypeNotCallable => {
                "Ensure the callee expression evaluates to a function or closure."
            }
            Self::NameUndefinedVar => {
                "Declare the variable with `let` before use or fix a spelling typo."
            }
            Self::NameUndefinedFunction => {
                "Import or define the function before calling it, or check its name."
            }
            Self::NameDuplicateDefinition => {
                "Rename the duplicate binding or remove the conflicting declaration in this scope."
            }
            Self::FunctionReturnMismatch => {
                "Update the function return type annotation or return a value matching the signature."
            }
            Self::ControlFlowBreakOutsideLoop => {
                "Move `break`/`continue` inside an enclosing loop or use `return` to exit a function."
            }
            Self::ControlFlowNonExhaustiveMatch => {
                "Add the missing match arms or a wildcard `_ => ...` fallback arm."
            }
            Self::OwnershipBorrowConflict => {
                "Shorten the borrow scope, clone the value, or avoid overlapping mutable borrows."
            }
            Self::VerifyRequiresFailed => {
                "Establish the callee's `requires` precondition before the call site."
            }
            Self::VerifyEnsuresFailed => {
                "Strengthen the function body or guard edge cases so the `ensures` postcondition holds."
            }
            Self::VerifyProofTimeout => {
                "Break the proof obligation into smaller lemmas or add intermediate `assert` hints."
            }
            Self::EffectUnhandled => {
                "Wrap the call in a `handle ... with` block or declare the effect on the enclosing function."
            }
            Self::EffectResumeTypeMismatch => {
                "Pass a value to `resume` whose type matches the effect operation's declared return type."
            }
            Self::TranspileUnsupportedConstruct => {
                "Replace the unsupported construct with a transpiler-compatible Ruchy subset form."
            }
            Self::WasmMemoryOutOfBounds => {
                "Check buffer offsets and lengths against the allocated WASM linear memory size."
            }
            Self::RuntimeDivisionByZero => {
                "Guard the divisor against zero (`if d != 0`) before dividing or taking modulo."
            }
            Self::RuntimeIndexOutOfBounds => {
                "Check that the index satisfies `0 <= idx < len` before indexing."
            }
            Self::RuntimeStackOverflow => {
                "Add a base case to terminate recursion or convert the recursion to an explicit loop."
            }
            Self::Unknown => {
                "Inspect the full diagnostic message and surrounding source context for details."
            }
        }
    }
}
