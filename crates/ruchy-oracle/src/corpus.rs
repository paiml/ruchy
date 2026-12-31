//! Deterministic synthetic Ruchy 5.0 diagnostic corpus generator,
//! stratified K-fold cross-validation, and high-level [`Oracle`] facade.

use crate::categories::{ErrorCategory, NUM_CLASSES};
use crate::features::{ErrorFeatures, FEATURE_DIM};
use crate::forest::{OracleConfig, OracleError, RandomForest, Rng};

/// A single labeled Ruchy 5.0 diagnostic record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticSample {
    /// Compiler or runtime phase (e.g. `"parse"`, `"typecheck"`, `"verify"`, `"runtime"`).
    pub phase: String,
    /// Diagnostic code (e.g. `"E0201"`).
    pub error_code: String,
    /// Human-readable error message.
    pub message: String,
    /// Offending source line.
    pub source_line: String,
    /// 1-based source line number.
    pub line_number: usize,
    /// Ground-truth error category.
    pub category: ErrorCategory,
}

impl DiagnosticSample {
    /// Extracts the fixed-width feature vector for this sample.
    #[must_use]
    pub fn features(&self) -> [f32; FEATURE_DIM] {
        ErrorFeatures::extract(
            &self.phase,
            &self.error_code,
            &self.message,
            &self.source_line,
            self.line_number,
        )
    }
}

/// Metrics returned by stratified K-fold cross-validation.
#[derive(Clone, Debug, PartialEq)]
pub struct CvMetrics {
    /// Overall accuracy across all folds (`0.0..=1.0`).
    pub accuracy: f32,
    /// Unweighted macro-averaged F1 score across classes present in the corpus (`0.0..=1.0`).
    pub macro_f1: f32,
    /// Per-fold accuracy scores.
    pub fold_accuracies: Vec<f32>,
    /// Sample standard deviation across fold accuracies.
    pub std_dev: f32,
    /// Total number of evaluated samples.
    pub total_samples: usize,
}

/// High-level error classification and fix-suggestion oracle.
#[derive(Clone, Debug, PartialEq)]
pub struct Oracle {
    forest: RandomForest,
}

impl Oracle {
    /// Trains an [`Oracle`] from a labeled diagnostic corpus.
    pub fn train(corpus: &[DiagnosticSample], config: &OracleConfig) -> Result<Self, OracleError> {
        let feat_samples: Vec<([f32; FEATURE_DIM], ErrorCategory)> =
            corpus.iter().map(|s| (s.features(), s.category)).collect();
        let forest = RandomForest::train(&feat_samples, config)?;
        Ok(Self { forest })
    }

    /// Classifies a diagnostic into its top [`ErrorCategory`] and confidence score.
    #[must_use]
    pub fn classify(
        &self,
        phase: &str,
        error_code: &str,
        message: &str,
        source_line: &str,
        line_number: usize,
    ) -> (ErrorCategory, f32) {
        let x = ErrorFeatures::extract(phase, error_code, message, source_line, line_number);
        self.forest.predict(&x)
    }

    /// Returns the top-`k` candidate categories with confidence scores.
    #[must_use]
    pub fn top_k(
        &self,
        phase: &str,
        error_code: &str,
        message: &str,
        source_line: &str,
        line_number: usize,
        k: usize,
    ) -> Vec<(ErrorCategory, f32)> {
        let x = ErrorFeatures::extract(phase, error_code, message, source_line, line_number);
        self.forest.top_k(&x, k)
    }

    /// Classifies a diagnostic and returns `(category, confidence, fix_suggestion)`.
    #[must_use]
    pub fn suggest_fix(
        &self,
        phase: &str,
        error_code: &str,
        message: &str,
        source_line: &str,
        line_number: usize,
    ) -> (ErrorCategory, f32, &'static str) {
        let (cat, conf) = self.classify(phase, error_code, message, source_line, line_number);
        (cat, conf, cat.fix_suggestion())
    }

    /// Serializes the trained oracle into a compact, checksummed binary representation.
    #[must_use]
    pub fn save_bytes(&self) -> Vec<u8> {
        self.forest.save_bytes()
    }

    /// Deserializes and validates an oracle from binary bytes produced by [`Self::save_bytes`].
    pub fn load_bytes(bytes: &[u8]) -> Result<Self, OracleError> {
        let forest = RandomForest::load_bytes(bytes)?;
        Ok(Self { forest })
    }

    /// Returns the underlying [`RandomForest`].
    #[must_use]
    pub fn forest(&self) -> &RandomForest {
        &self.forest
    }
}

struct ConfusionAccum {
    tp: [usize; NUM_CLASSES],
    fp: [usize; NUM_CLASSES],
    fn_: [usize; NUM_CLASSES],
    total_correct: usize,
    total_eval: usize,
}

impl ConfusionAccum {
    fn new() -> Self {
        Self {
            tp: [0; NUM_CLASSES],
            fp: [0; NUM_CLASSES],
            fn_: [0; NUM_CLASSES],
            total_correct: 0,
            total_eval: 0,
        }
    }

    fn record(&mut self, truth: ErrorCategory, pred: ErrorCategory) -> bool {
        let t_idx = truth.index();
        let p_idx = pred.index();
        self.total_eval += 1;
        if p_idx == t_idx {
            self.total_correct += 1;
            if t_idx < NUM_CLASSES {
                self.tp[t_idx] += 1;
            }
            true
        } else {
            if p_idx < NUM_CLASSES {
                self.fp[p_idx] += 1;
            }
            if t_idx < NUM_CLASSES {
                self.fn_[t_idx] += 1;
            }
            false
        }
    }

    fn macro_f1(&self) -> f32 {
        let mut f1_sum = 0.0_f64;
        let mut active = 0_usize;
        for c in 0..NUM_CLASSES {
            if self.tp[c] + self.fn_[c] == 0 {
                continue;
            }
            active += 1;
            let denom = 2 * self.tp[c] + self.fp[c] + self.fn_[c];
            if denom > 0 {
                #[allow(clippy::cast_precision_loss)]
                {
                    f1_sum += (2.0 * (self.tp[c] as f64)) / (denom as f64);
                }
            }
        }
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        if active == 0 {
            0.0
        } else {
            (f1_sum / (active as f64)) as f32
        }
    }
}

fn stratify_folds(
    encoded: &[([f32; FEATURE_DIM], ErrorCategory)],
    folds: usize,
    seed: u64,
) -> Vec<Vec<usize>> {
    let mut by_class: Vec<Vec<usize>> = vec![Vec::new(); NUM_CLASSES];
    for (i, &(_, cat)) in encoded.iter().enumerate() {
        let idx = cat.index();
        if idx < NUM_CLASSES {
            by_class[idx].push(i);
        }
    }
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); folds];
    let mut rng = Rng::new(seed ^ 0xA5A5_5A5A_1234_5678);
    let mut cursor = 0usize;
    for class_indices in &mut by_class {
        for i in (1..class_indices.len()).rev() {
            let j = rng.gen_range(i + 1);
            class_indices.swap(i, j);
        }
        for &sample_idx in class_indices.iter() {
            buckets[cursor % folds].push(sample_idx);
            cursor += 1;
        }
    }
    buckets
}

fn evaluate_fold(
    encoded: &[([f32; FEATURE_DIM], ErrorCategory)],
    buckets: &[Vec<usize>],
    fold_idx: usize,
    config: &OracleConfig,
    accum: &mut ConfusionAccum,
) -> Result<f32, OracleError> {
    let test_indices = &buckets[fold_idx];
    let mut train_data = Vec::with_capacity(encoded.len().saturating_sub(test_indices.len()));
    for (other_idx, bucket) in buckets.iter().enumerate() {
        if other_idx != fold_idx {
            for &si in bucket {
                train_data.push(encoded[si]);
            }
        }
    }
    let mut fold_cfg = config.clone();
    fold_cfg.seed = config
        .seed
        .wrapping_add((fold_idx as u64).wrapping_mul(997));
    let forest = RandomForest::train(&train_data, &fold_cfg)?;

    let mut fold_correct = 0_usize;
    for &si in test_indices {
        let (x, truth) = encoded[si];
        let (pred, _) = forest.predict(&x);
        if accum.record(truth, pred) {
            fold_correct += 1;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    Ok(if test_indices.is_empty() {
        0.0
    } else {
        (fold_correct as f32) / (test_indices.len() as f32)
    })
}

/// Evaluates [`RandomForest`] via deterministic stratified K-fold cross-validation.
pub fn evaluate_kfold(
    corpus: &[DiagnosticSample],
    config: &OracleConfig,
    folds: usize,
) -> Result<CvMetrics, OracleError> {
    config.validate()?;
    let encoded: Vec<([f32; FEATURE_DIM], ErrorCategory)> = corpus
        .iter()
        .filter(|s| s.category.index() < NUM_CLASSES)
        .map(|s| (s.features(), s.category))
        .collect();
    if encoded.is_empty() {
        return Err(OracleError::EmptyDataset);
    }
    if folds < 2 || folds > encoded.len() {
        return Err(OracleError::InvalidFoldCount);
    }

    let buckets = stratify_folds(&encoded, folds, config.seed);

    let mut accum = ConfusionAccum::new();
    let mut fold_accuracies = Vec::with_capacity(folds);
    for fold_idx in 0..folds {
        let acc = evaluate_fold(&encoded, &buckets, fold_idx, config, &mut accum)?;
        fold_accuracies.push(acc);
    }

    #[allow(clippy::cast_precision_loss)]
    let accuracy = if accum.total_eval == 0 {
        0.0
    } else {
        (accum.total_correct as f32) / (accum.total_eval as f32)
    };
    #[allow(clippy::cast_precision_loss)]
    let mean_fold: f32 = fold_accuracies.iter().sum::<f32>() / (fold_accuracies.len() as f32);
    #[allow(clippy::cast_precision_loss)]
    let denom = if fold_accuracies.len() > 1 {
        (fold_accuracies.len() - 1) as f32
    } else {
        1.0
    };
    let var = fold_accuracies
        .iter()
        .map(|&a| (a - mean_fold) * (a - mean_fold))
        .sum::<f32>()
        / denom;

    Ok(CvMetrics {
        accuracy,
        macro_f1: accum.macro_f1(),
        fold_accuracies,
        std_dev: var.sqrt(),
        total_samples: accum.total_eval,
    })
}

struct SampleCtx<'a> {
    variant: usize,
    v: &'a str,
    f: &'a str,
    t1: &'a str,
    t2: &'a str,
    fld: &'a str,
    eff: &'a str,
}

/// Generates a deterministic stratified synthetic corpus with `per_category` samples for each of the 27 concrete categories.
#[must_use]
pub fn generate_synthetic_corpus(per_category: usize, seed: u64) -> Vec<DiagnosticSample> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(per_category * NUM_CLASSES);

    let vars = [
        "count", "total", "acc", "idx", "node", "weight", "score", "buf",
    ];
    let funcs = [
        "compute",
        "step",
        "merge",
        "eval",
        "encode",
        "fold",
        "parse_row",
    ];
    let types = ["i64", "f64", "bool", "String", "Vec<f64>", "Option<i64>"];
    let fields = ["len", "rows", "bias", "rank", "capacity", "state"];
    let effects = ["IO", "State", "Fail", "Rand", "Clock"];

    for &cat in ErrorCategory::ALL {
        for i in 0..per_category {
            let ctx = SampleCtx {
                variant: (i + rng.gen_range(3)) % 3,
                v: vars[rng.gen_range(vars.len())],
                f: funcs[rng.gen_range(funcs.len())],
                t1: types[rng.gen_range(types.len())],
                t2: types[(rng.gen_range(types.len() - 1) + 1) % types.len()],
                fld: fields[rng.gen_range(fields.len())],
                eff: effects[rng.gen_range(effects.len())],
            };
            let line_no = 1 + rng.gen_range(400);
            let (code, msg, src) = sample_for_category(cat, &ctx);
            out.push(DiagnosticSample {
                phase: cat.phase_name().to_string(),
                error_code: code.to_string(),
                message: msg,
                source_line: src,
                line_number: line_no,
                category: cat,
            });
        }
    }

    out
}

fn pick3(variant: usize, a: String, b: String, c: String) -> String {
    match variant {
        0 => a,
        1 => b,
        _ => c,
    }
}

fn sample_for_category(cat: ErrorCategory, c: &SampleCtx<'_>) -> (&'static str, String, String) {
    match cat {
        ErrorCategory::LexInvalidToken
        | ErrorCategory::ParseUnexpectedToken
        | ErrorCategory::ParseUnclosedDelimiter
        | ErrorCategory::ParseMissingSemicolon
        | ErrorCategory::ParseInvalidExpression
        | ErrorCategory::TypeMismatch
        | ErrorCategory::TypeAnnotationNeeded
        | ErrorCategory::TypeArityMismatch
        | ErrorCategory::TypeInvalidField
        | ErrorCategory::TypeNotCallable => sample_syntax_and_type(cat, c),
        ErrorCategory::NameUndefinedVar
        | ErrorCategory::NameUndefinedFunction
        | ErrorCategory::NameDuplicateDefinition
        | ErrorCategory::FunctionReturnMismatch
        | ErrorCategory::ControlFlowBreakOutsideLoop
        | ErrorCategory::ControlFlowNonExhaustiveMatch
        | ErrorCategory::OwnershipBorrowConflict => sample_name_and_control(cat, c),
        _ => sample_verify_effect_runtime(cat, c),
    }
}

fn sample_syntax_and_type(cat: ErrorCategory, c: &SampleCtx<'_>) -> (&'static str, String, String) {
    let (v, f, t1, t2, fld) = (c.v, c.f, c.t1, c.t2, c.fld);
    match cat {
        ErrorCategory::LexInvalidToken => (
            "E0001",
            pick3(
                c.variant,
                format!("invalid token '@' near `{v}`"),
                format!("illegal character '\\u{{0007}}' in source around `{v}`"),
                format!("unexpected character '$' while lexing `{v}`"),
            ),
            format!("let {v} = @123;"),
        ),
        ErrorCategory::ParseUnexpectedToken => (
            "E0101",
            pick3(
                c.variant,
                format!("unexpected token `else` while parsing `{f}`"),
                format!("syntax error: expected token `=>`, found `=` near `{v}`"),
                format!("unexpected token `,` in parameter list of `{f}`"),
            ),
            format!("fn {f}({v}, , y) -> {t1}"),
        ),
        ErrorCategory::ParseUnclosedDelimiter => (
            "E0102",
            pick3(
                c.variant,
                format!("unclosed delimiter `(` in call to `{f}`"),
                format!("unterminated string literal on assignment to `{v}`"),
                format!("missing closing `}}` for block in `{f}`"),
            ),
            pick3(
                c.variant,
                format!("let {v} = {f}(1, 2;"),
                format!("let {v} = \"unterminated;"),
                format!("fn {f}() {{ let {v} = 1;"),
            ),
        ),
        ErrorCategory::ParseMissingSemicolon => (
            "E0103",
            pick3(
                c.variant,
                format!("expected `;` after statement binding `{v}`"),
                format!("missing `;` between expressions near `{v}`"),
                format!("missing semicolon at end of `let {v}` statement"),
            ),
            format!("let {v} = 10 let y = 20;"),
        ),
        ErrorCategory::ParseInvalidExpression => (
            "E0104",
            pick3(
                c.variant,
                format!("invalid expression on right-hand side of `{v}`"),
                format!("expected expression after binary operator near `{v}`"),
                format!("malformed expression in `{f}`"),
            ),
            format!("let {v} = + * 42;"),
        ),
        ErrorCategory::TypeMismatch => (
            "E0201",
            pick3(
                c.variant,
                format!("type mismatch for `{v}`: expected type `{t1}`, found `{t2}`"),
                format!("incompatible types: expected `{t1}`, found `{t2}` in `{f}`"),
                format!("type mismatch in binary operator: found `{t2}` where `{t1}` expected"),
            ),
            format!("let {v}: {t1} = {f}();"),
        ),
        ErrorCategory::TypeAnnotationNeeded => (
            "E0202",
            pick3(
                c.variant,
                format!("type annotation needed for `{v}`"),
                format!("cannot infer type for empty collection `{v}`"),
                format!("ambiguous type parameter in call to `{f}`: add type annotation"),
            ),
            format!("let {v} = Vec::new();"),
        ),
        ErrorCategory::TypeArityMismatch => (
            "E0203",
            pick3(
                c.variant,
                format!("arity mismatch: function `{f}` takes 2 arguments, found 3"),
                format!("wrong number of arguments in call to `{f}`: expected 1, found 0"),
                format!("function `{f}` takes 3 arguments but 1 was supplied"),
            ),
            format!("let {v} = {f}(1, 2, 3);"),
        ),
        ErrorCategory::TypeInvalidField => (
            "E0204",
            pick3(
                c.variant,
                format!("no field `{fld}` on type `{t1}`"),
                format!("unknown field `{fld}` accessed on `{v}`"),
                format!("field `{fld}` does not exist on record `{v}`"),
            ),
            format!("let x = {v}.{fld};"),
        ),
        _ => (
            "E0205",
            pick3(
                c.variant,
                format!("`{v}` of type `{t1}` is not callable"),
                format!("cannot call non-function value `{v}`"),
                format!("expected function, found `{t1}`: `{v}` is not a function"),
            ),
            format!("let x = {v}(1, 2);"),
        ),
    }
}

fn sample_name_and_control(
    cat: ErrorCategory,
    c: &SampleCtx<'_>,
) -> (&'static str, String, String) {
    let (v, f, t1, t2) = (c.v, c.f, c.t1, c.t2);
    match cat {
        ErrorCategory::NameUndefinedVar => (
            "E0301",
            pick3(
                c.variant,
                format!("undefined variable `{v}`"),
                format!("cannot find value `{v}`: not found in scope"),
                format!("unknown variable `{v}` referenced in `{f}`"),
            ),
            format!("let y = {v} + 1;"),
        ),
        ErrorCategory::NameUndefinedFunction => (
            "E0302",
            pick3(
                c.variant,
                format!("undefined function `{f}`"),
                format!("cannot find function `{f}` in this scope"),
                format!("unknown function `{f}` invoked near `{v}`"),
            ),
            format!("let {v} = {f}(x);"),
        ),
        ErrorCategory::NameDuplicateDefinition => (
            "E0303",
            pick3(
                c.variant,
                format!("duplicate definition of `{v}` in the same scope"),
                format!("symbol `{f}` is already defined in this module"),
                format!("redefined binding `{v}` conflicts with earlier declaration"),
            ),
            format!("fn {f}() -> {t1} {{ 0 }}"),
        ),
        ErrorCategory::FunctionReturnMismatch => (
            "E0304",
            pick3(
                c.variant,
                format!("mismatched return type in `{f}`: expected `{t1}`, found `{t2}`"),
                format!("function `{f}` return value has type `{t2}`, expected `{t1}`"),
                format!("return type mismatch on exit of `{f}`: found `{t2}`"),
            ),
            format!("fn {f}() -> {t1} {{ return {v}; }}"),
        ),
        ErrorCategory::ControlFlowBreakOutsideLoop => (
            "E0401",
            pick3(
                c.variant,
                format!("`break` outside of loop in `{f}`"),
                format!("`continue` cannot be used outside a loop near `{v}`"),
                "loop control `break` used outside of loop".to_string(),
            ),
            format!("if {v} > 0 {{ break; }}"),
        ),
        ErrorCategory::ControlFlowNonExhaustiveMatch => (
            "E0402",
            pick3(
                c.variant,
                format!("non-exhaustive match on `{v}`: missing arm `None`"),
                format!("match expression on `{v}` has missing arm not covered"),
                format!("non-exhaustive patterns in `match {v}`"),
            ),
            format!("match {v} {{ Some(x) => x }}"),
        ),
        _ => (
            "E0403",
            pick3(
                c.variant,
                format!("use after move of `{v}`: moved value borrowed here"),
                format!("cannot borrow `{v}` as mutable more than once at a time"),
                format!("borrow conflict: `{v}` does not live long enough (lifetime error)"),
            ),
            format!("let r = &mut {v}; {f}(&{v});"),
        ),
    }
}

fn sample_verify_effect_runtime(
    cat: ErrorCategory,
    c: &SampleCtx<'_>,
) -> (&'static str, String, String) {
    let (v, f, t1, t2, eff) = (c.v, c.f, c.t1, c.t2, c.eff);
    match cat {
        ErrorCategory::VerifyRequiresFailed => (
            "E0501",
            pick3(
                c.variant,
                format!("verification failed: `requires` precondition of `{f}` not established"),
                format!("precondition `requires {v} > 0` could not be proved at call site"),
                format!("contract requires clause failed for `{f}`"),
            ),
            format!("requires {v} > 0"),
        ),
        ErrorCategory::VerifyEnsuresFailed => (
            "E0502",
            pick3(
                c.variant,
                format!("verification failed: `ensures` postcondition of `{f}` not satisfied"),
                format!("postcondition `ensures result >= 0` failed for `{f}`"),
                format!("contract ensures clause could not be proved on `{f}`"),
            ),
            format!("ensures result >= {v}"),
        ),
        ErrorCategory::VerifyProofTimeout => (
            "E0503",
            pick3(
                c.variant,
                format!("proof obligation for `{f}` timed out in solver"),
                format!("verification timeout: proof failed to converge within budget for `{f}`"),
                format!("solver timed out discharging VC for `{v}`"),
            ),
            format!("assert {f}({v}) == {v};"),
        ),
        ErrorCategory::EffectUnhandled => (
            "E0601",
            pick3(
                c.variant,
                format!("unhandled effect `{eff}` performed in `{f}`"),
                format!("effect `{eff}` not handled: missing handler in enclosing scope"),
                format!("unhandled algebraic effect `{eff}` escaped `{f}`"),
            ),
            format!("perform {eff}::op({v});"),
        ),
        ErrorCategory::EffectResumeTypeMismatch => (
            "E0602",
            pick3(
                c.variant,
                format!("effect `resume` type mismatch in `{eff}` handler: expected `{t1}`, found `{t2}`"),
                format!("`resume` argument for `{eff}` has incompatible type `{t2}`"),
                format!("mismatch in `resume` value for effect `{eff}`"),
            ),
            format!("handle {eff}::op(x) => resume({v})"),
        ),
        ErrorCategory::TranspileUnsupportedConstruct => (
            "E0701",
            pick3(
                c.variant,
                format!("cannot transpile `{f}`: unsupported construct for Rust target"),
                format!("transpiler error: unsupported syntax in `{v}`"),
                format!("unsupported construct encountered during transpile of `{f}`"),
            ),
            format!("let {v} := dynamic_eval({f});"),
        ),
        ErrorCategory::WasmMemoryOutOfBounds => (
            "E0801",
            pick3(
                c.variant,
                format!("wasm trap: linear memory access out of bounds at `{v}`"),
                format!("wasm linear memory out of bounds in `{f}`"),
                format!("memory access out of bounds in wasm module `{f}`"),
            ),
            format!("wasm_load({v}, 65536);"),
        ),
        ErrorCategory::RuntimeDivisionByZero => (
            "E0901",
            pick3(
                c.variant,
                format!("runtime fault: division by zero evaluating `{v}`"),
                format!("attempt to divide by zero in `{f}`"),
                format!("runtime error: modulo by zero on `{v}`"),
            ),
            format!("let {v} = total / 0;"),
        ),
        ErrorCategory::RuntimeIndexOutOfBounds => (
            "E0902",
            pick3(
                c.variant,
                format!("runtime fault: index out of bounds on `{v}`"),
                format!("bounds check failed: index out of range in `{f}`"),
                format!("index out of bounds: length is 4, index is 9 on `{v}`"),
            ),
            format!("let x = {v}[9];"),
        ),
        ErrorCategory::RuntimeStackOverflow => (
            "E0903",
            pick3(
                c.variant,
                format!("runtime fault: stack overflow in `{f}` (max_call_depth exceeded)"),
                format!("maximum recursion depth exceeded in `{f}`: stack overflow"),
                format!("max_call_depth limit reached during recursive call `{f}`"),
            ),
            format!("fn {f}({v}) {{ {f}({v} + 1) }}"),
        ),
        _ => (
            "E9999",
            format!("unknown diagnostic near `{v}`"),
            format!("let {v} = 0;"),
        ),
    }
}
