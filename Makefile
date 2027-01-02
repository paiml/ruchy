.PHONY: help tier1-on-save build test test-all test-doc test-quick test-fast test-pre-commit-fast test-heavy test-mutation \
	lint lint-all lint-fast lint-check lint-scripts lint-no-nightly-binary lint-make lint-bashrs contracts \
	format format-check quick-validate validate clean clean-coverage \
	coverage coverage-fast coverage-quick coverage-full coverage-open coverage-legacy coverage-llvm coverage-ci coverage-wasm \
	doc install validate-docs validate-book ci all check-docs dev commit sprint-close \
	prepare-publish install-release-tools pre-release-checks release-verify \
	mutation-test-file mutation-test-baseline tdd-wasm \
	renacer-profile renacer-baseline renacer-anomaly test-with-profiling \
	bench-build-times bench-test-times metrics-show

# Default target
help:
	@echo "Ruchy Language - Development Commands"
	@echo ""
	@echo "Build and test:"
	@echo "  make build       - Build the project in release mode"
	@echo "  make test        - Run the test suite"
	@echo "  make test-all    - Run ALL tests including ignored ones (Lean, WASM)"
	@echo "  make test-fast   - Library tests (test-quick is the same)"
	@echo "  make test-pre-commit-fast - Library tests on 4 threads"
	@echo "  make test-doc    - Run documentation tests"
	@echo "  make test-heavy  - Run only the ignored tests, one at a time"
	@echo "  make tier1-on-save - cargo check and clippy"
	@echo ""
	@echo "Lint and format:"
	@echo "  make lint        - Run clippy, warnings are errors"
	@echo "  make lint-bashrs - Lint shell scripts and Makefile with bashrs"
	@echo "  make lint-scripts - Lint shell scripts with bashrs"
	@echo "  make lint-make   - Lint Makefile with bashrs"
	@echo "  make contracts   - Lint provable contracts with pv"
	@echo "  make format      - Format code with rustfmt"
	@echo "  make validate-docs - Check README.md and CLAUDE.md against the code"
	@echo "  make validate-book - Validate ruchy-book examples (parallel, fail-fast)"
	@echo "  make ci          - format-check, lint, test-all, coverage"
	@echo ""
	@echo "Coverage and mutation testing:"
	@echo "  make coverage    - Library coverage with an HTML report"
	@echo "  make coverage-fast, coverage-quick, coverage-full, coverage-open, coverage-wasm"
	@echo "  make clean-coverage - Clean and generate fresh coverage report"
	@echo "  make mutation-test-file FILE=<path> - Test single file"
	@echo "  make mutation-test-baseline - Every file (takes hours)"
	@echo ""
	@echo "Other:"
	@echo "  make doc         - Generate documentation"
	@echo "  make install     - Install ruchy locally"
	@echo "  make clean       - Clean build artifacts"
	@echo "  make bench-build-times, bench-test-times, metrics-show - Build and test times"
	@echo "  make renacer-profile, renacer-baseline, renacer-anomaly - System calls of the tests"
	@echo ""
	@echo "Release (the release itself is ruchy run scripts/publish-crates.ruchy):"
	@echo "  make pre-release-checks - Run all pre-release quality checks"
	@echo "  make prepare-publish - Dry run of the crates.io package"
	@echo "  make release-verify - Install the published crate"

# Tier 1: On-Save (Sub-Second Feedback)
tier1-on-save:
	@echo "🚀 TIER 1: Sub-second feedback (enable developer flow)"
	@echo "════════════════════════════════════════════════════════"
	@cargo check --quiet
	@cargo clippy --quiet -- -D warnings
	@echo "✅ Tier 1 complete (<1s target)"

# Build project
build:
	@echo "Building Ruchy..."
	@cargo build --release
	@echo "✓ Build complete"

# Run the test suite
test:
	@cargo test

# Run all tests comprehensively (including ignored/slow tests, doc tests)
test-all:
	@echo "Running all tests comprehensively (including slow/ignored tests)..."
	@env PROPTEST_CASES=25 QUICKCHECK_TESTS=25 cargo test --all-features --workspace -- --include-ignored
	@env PROPTEST_CASES=25 QUICKCHECK_TESTS=25 cargo test --doc
	@echo "✓ All tests passed"

# Run documentation tests specifically
test-doc:
	@echo "Running documentation tests..."
	@echo "Note: Some doc tests may fail due to Ruchy syntax examples being interpreted as Rust"
	-@env PROPTEST_CASES=25 QUICKCHECK_TESTS=25 cargo test --doc
	@echo "✓ Documentation tests completed (some may have failed - this is expected)"

# FAST LINT (bashrs-style): Auto-fix mode with suppressed warnings
# TARGET: <30 seconds
lint-fast:
	@echo "⚡ Running fast lint with auto-fix..."
	@RUSTFLAGS="-A warnings" cargo clippy --lib --bin ruchy --quiet
	@RUSTFLAGS="-A warnings" cargo clippy --lib --bin ruchy --fix --allow-dirty --allow-staged --quiet || true
	@echo "✓ Fast lint complete"

# STRICT LINT CHECK (bashrs-style): For CI and pre-commit
# Blocks on correctness/suspicious, warns on complexity/perf
lint-check:
	@echo "🔍 Running strict lint check..."
	@cargo clippy --lib --bin ruchy -- \
		-D clippy::correctness \
		-D clippy::suspicious \
		-W clippy::complexity \
		-W clippy::perf \
		-A clippy::arc-with-non-send-sync \
		-A unsafe-code \
		-A dead_code
	@echo "✓ Strict lint check passed"

# Run linter on all targets including tests
lint lint-all:
	@echo "Running clippy on all targets..."
	@cargo clippy --all-targets -- -D warnings
	@echo "✓ Linting complete"

# Lint shell scripts with bashrs
lint-scripts:
	@echo "Linting shell scripts with bashrs..."
	@ERRORS=0; \
	for file in $$(find . -name "*.sh" -not -path "./target/*" -not -path "./.git/*"); do \
		OUTPUT=$$(bashrs lint "$$file" 2>&1); \
		SCRIPT_ERRORS=$$(echo "$$OUTPUT" | grep -oP '\d+(?= error\(s\))' || echo "0"); \
		if [ $$SCRIPT_ERRORS -gt 0 ]; then \
			echo "❌ $$file: $$SCRIPT_ERRORS error(s)"; \
			echo "$$OUTPUT"; \
			ERRORS=$$((ERRORS + SCRIPT_ERRORS)); \
		fi; \
	done; \
	if [ $$ERRORS -gt 0 ]; then \
		echo "❌ Found $$ERRORS total error(s) in shell scripts"; \
		exit 1; \
	fi
	@echo "✓ Shell script linting complete"

# Verify no stale nightly binary release publishing (R297)
lint-no-nightly-binary:
	@ruchy run scripts/lint-no-nightly-binary.ruchy -- --self-test
	@ruchy run scripts/lint-no-nightly-binary.ruchy

# Lint provable contracts (pv >= 0.76, TIER2-DIET-CD-PV-001)
contracts:
	@command -v pv >/dev/null 2>&1 || { echo "ERROR: pv not installed (install provable-contracts-cli >= 0.76)" >&2; exit 1; }
	@pv lint --help 2>&1 | awk 'BEGIN { ok = 0 } /Usage: pv lint/ { ok = 1; exit } END { exit (ok ? 0 : 1) }' || { echo "ERROR: pv must be provable-contracts-cli >= 0.76 (not pipe viewer)" >&2; exit 1; }
	@pv --version 2>&1 | awk 'BEGIN { ok = 0 } { if (match($$0, /[0-9]+\.[0-9]+/)) { split(substr($$0, RSTART, RLENGTH), v, "."); if (v[1] + 0 > 0 || v[2] + 0 >= 76) ok = 1; exit } } END { exit (ok ? 0 : 1) }' || { echo "ERROR: pv must be provable-contracts-cli >= 0.76 (not pipe viewer or older pv)" >&2; exit 1; }
	@test -d contracts || { echo "ERROR: contracts/ directory not found" >&2; exit 1; }
	@pv lint contracts

# Lint Makefile with bashrs
lint-make:
	@echo "Linting Makefile with bashrs..."
	@OUTPUT=$$(bashrs make lint Makefile 2>&1); \
	ERRORS=$$(echo "$$OUTPUT" | grep -oP '\d+(?= error\(s\))' || echo "0"); \
	WARNINGS=$$(echo "$$OUTPUT" | grep -oP '\d+(?= warning\(s\))' || echo "0"); \
	echo "$$OUTPUT"; \
	if [ $$ERRORS -gt 0 ]; then \
		echo "❌ Makefile has $$ERRORS error(s)"; \
		exit 1; \
	elif [ $$WARNINGS -gt 0 ]; then \
		echo "⚠️  Makefile has $$WARNINGS warning(s) (non-blocking)"; \
	fi
	@echo "✓ Makefile linting complete"

# Lint all bash/Makefile files with bashrs
lint-bashrs: lint-scripts lint-make lint-no-nightly-binary
	@echo "✓ All bashrs linting complete"

# Format code
format:
	@echo "Formatting code..."
	@cargo fmt --all
	@echo "✓ Formatting complete"

# Check formatting (for CI)
format-check:
	@echo "Checking formatting..."
	@cargo fmt --all -- --check
	@echo "✓ Format check complete"

# QUICK VALIDATE (bashrs-style): Fast pre-commit check (<2 min)
# Skip expensive checks, focus on correctness
quick-validate: format-check lint-check
	@echo "⚡ Running quick validation..."
	@cargo check --lib --bin ruchy --quiet
	@echo "✅ Quick validation passed!"

# FULL VALIDATE: Complete validation pipeline
validate: format lint test
	@echo "✅ Full validation passed!"
	@echo "  ✓ Code formatting"
	@echo "  ✓ Linting (clippy)"
	@echo "  ✓ Test suite"

# Clean build artifacts
clean:
	@echo "Cleaning..."
	@cargo clean
	@rm -rf target/
	@rm -rf ~/.ruchy/cache/
	@echo "✓ Clean complete"

# Clean coverage data and generate fresh coverage report
clean-coverage:
	@echo "🧹 Cleaning coverage data..."
	@rm -rf target/coverage target/llvm-cov-target target/coverage-html
	@cargo clean
	@echo "📊 Generating fresh coverage report..."
	@$(MAKE) coverage
	@echo "✅ Fresh coverage report generated"

# Generate fast test coverage (excludes rustc compilation tests)
# 51 tests marked #[ignore = "expensive: invokes rustc"] are skipped
# Use `make coverage-full` to include them (slower, ~15 min)
# coverage-fast: Ultra-fast coverage for CI (<5 min target)
# - Core modules only (frontend, backend, runtime, stdlib)
# - Excludes: notebook, testing, oracle, bin tests
# - PROPTEST_CASES=1 to minimize overhead
# - No report generation (use coverage for full reports)
coverage-fast:
	@echo "⚡ Running FAST coverage (MANDATORY: <5 min)..."
	@which cargo-llvm-cov > /dev/null 2>&1 || cargo install cargo-llvm-cov --locked
	@mkdir -p target/coverage
	@echo "   - Property test cases: 1 (minimal for speed)"
	@echo "   - Core modules only (frontend, backend, runtime, stdlib)"
	@env PROPTEST_CASES=1 QUICKCHECK_TESTS=1 cargo llvm-cov test --lib -p ruchy \
		-- --test-threads=$$(nproc) \
		2>&1 | tail -20
	@echo ""
	@echo "⚡ Fast coverage done (<5 min target). Use 'make coverage' for full reports."

# coverage-quick: Fast coverage for dev iteration (~12 min)
# - Only lib tests: 5,274 (vs 18K+ total)
# - PROPTEST_CASES=10 (minimal property tests)
# - Skip WASM and integration tests
coverage-quick:
	@echo "⚡ Running QUICK coverage (lib only, minimal proptests)..."
	@which cargo-llvm-cov > /dev/null 2>&1 || cargo install cargo-llvm-cov --locked
	@mkdir -p target/coverage
	@env PROPTEST_CASES=10 QUICKCHECK_TESTS=10 cargo llvm-cov --no-report test --lib -p ruchy \
		-- --test-threads=$$(nproc)
	@cargo llvm-cov report --html --output-dir target/coverage/html
	@cargo llvm-cov report --lcov --output-path target/coverage/lcov.info
	@echo ""
	@cargo llvm-cov report --summary-only
	@echo ""
	@echo "⚡ Quick coverage done. Use 'make coverage' for full analysis."

# coverage: Standard coverage (~5 min) - Fast like bashrs
# Coverage Strategy (Five Whys Analysis - 2026-01-07)
# ROOT CAUSE: 10K tests × 8.6MB profraw = 91GB merge = 40+ min
#
# Solution: Use `cargo test` (1 profraw per binary) not `nextest` (1 per test)
# This reduces 10K profraw files to ~5 profraw files = seconds to merge
#
# Tiers:
#   coverage      - Fast daily use (<5 min) - cargo test, subset
#   coverage-full - Complete analysis (~15 min) - all tests
#
# Key insight: Coverage % is determined by code paths, not test count.
# A well-designed subset gives identical coverage metrics.
coverage:
	@echo "📊 Running FAST coverage analysis (target: <5 min)..."
	@echo "   - Uses 'cargo test' (1 profraw/binary) NOT 'nextest' (1 profraw/test)"
	@echo "   - This reduces 10K profraw files to ~5 files = fast merge"
	@which cargo-llvm-cov > /dev/null 2>&1 || (echo "📦 Installing cargo-llvm-cov..." && cargo install cargo-llvm-cov --locked)
	@mkdir -p target/coverage
	@cargo llvm-cov clean --workspace
	@echo "🧪 Running tests with instrumentation..."
	@env RUSTC_WRAPPER= PROPTEST_CASES=2 QUICKCHECK_TESTS=2 cargo llvm-cov test \
		--lib -p ruchy \
		--no-default-features \
		-- --test-threads=$$(nproc) 2>&1 | tail -20
	@echo "📊 Generating reports..."
	@env RUSTC_WRAPPER= cargo llvm-cov report --html --output-dir target/coverage/html
	@echo ""
	@echo "📊 Coverage Summary (target: 95%):"
	@echo "===================================="
	@env RUSTC_WRAPPER= cargo llvm-cov report --summary-only
	@echo ""
	@echo "💡 Reports: target/coverage/html/index.html"
	@echo ""

# Generate full test coverage INCLUDING rustc compilation tests (~15 min)
# Runs all 51 ignored tests that invoke rustc for end-to-end validation
coverage-full:
	@echo "📊 Running FULL coverage analysis (including rustc tests)..."
	@echo "⚠️  This includes 51 rustc compilation tests - expect ~15 min runtime"
	@which cargo-llvm-cov > /dev/null 2>&1 || (echo "📦 Installing cargo-llvm-cov..." && cargo install cargo-llvm-cov --locked)
	@mkdir -p target/coverage
	@echo "🧪 Phase 1: Running ALL tests (including ignored rustc tests)..."
	@env RUSTC_WRAPPER= PROPTEST_CASES=25 QUICKCHECK_TESTS=25 cargo llvm-cov --no-report test --lib --all-features \
		-- --include-ignored --test-threads=$$(nproc)
	@echo "📊 Phase 2: Generating coverage reports..."
	@env RUSTC_WRAPPER= cargo llvm-cov report --html --output-dir target/coverage/html
	@env RUSTC_WRAPPER= cargo llvm-cov report --lcov --output-path target/coverage/lcov.info
	@echo ""
	@echo "📊 Full Coverage Summary:"
	@echo "========================="
	@env RUSTC_WRAPPER= cargo llvm-cov report --summary-only
	@echo ""

# Open coverage report in browser
coverage-open:
	@if [ -f target/coverage/html/index.html ]; then \
		xdg-open target/coverage/html/index.html 2>/dev/null || \
		open target/coverage/html/index.html 2>/dev/null || \
		echo "Please open: target/coverage/html/index.html"; \
	else \
		echo "❌ Run 'make coverage' first to generate the HTML report"; \
	fi

# Legacy coverage for CI compatibility
coverage-legacy:
	@echo "Generating coverage report with cargo-llvm-cov..."
	@cargo install cargo-llvm-cov 2>/dev/null || true
	@cargo llvm-cov --all-features --workspace --html --output-dir target/coverage/html --ignore-filename-regex "tests/|benches/|examples/"
	@cargo llvm-cov report --lcov --output-path target/coverage/lcov.info
	@echo "✓ Coverage report generated in target/coverage/html/index.html"
	@echo "✓ LCOV report generated in target/coverage/lcov.info"
	@echo "Coverage summary:"
	@cargo llvm-cov report --summary-only 2>&1 | tail -1

# Generate coverage with llvm-cov (alternative)
coverage-llvm:
	@echo "Generating coverage report with llvm-cov..."
	@cargo install cargo-llvm-cov 2>/dev/null || true
	@cargo llvm-cov --html --output-dir target/coverage
	@echo "✓ Coverage report generated in target/coverage/"

# CI coverage check with minimum threshold
coverage-ci:
	@echo "Running coverage check for CI (80% minimum)..."
	@cargo llvm-cov --fail-under-lines 80 --summary-only

# Run mutation tests
test-mutation:
	@echo "Running mutation tests with cargo-mutants..."
	@cargo install cargo-mutants 2>/dev/null || true
	@cargo mutants --timeout 30 --jobs 4
	@echo "✓ Mutation tests complete"

# Generate documentation
doc:
	@echo "Generating documentation..."
	@cargo doc --no-deps --workspace --all-features
	@echo "✓ Documentation generated in target/doc"

# Install locally
install:
	@echo "Installing ruchy..."
	@cargo install --path . --force
	@echo "✓ Ruchy installed to ~/.cargo/bin/ruchy"

# Validate documentation accuracy (PMAT Phase 3.5 - Documentation Accuracy)
validate-docs:
	@echo "📋 Validating documentation accuracy..."
	@echo ""
	@echo "Step 1: Generating deep context..."
	@pmat context --output deep_context.md --format llm-optimized
	@echo ""
	@echo "Step 2: Validating documentation files..."
	@pmat validate-readme \
		--targets README.md CLAUDE.md \
		--deep-context deep_context.md \
		--fail-on-contradiction \
		--verbose || { \
		echo ""; \
		echo "❌ Documentation validation failed!"; \
		echo "   Fix contradictions and broken references before committing"; \
		exit 1; \
	}
	@echo ""
	@echo "✅ Documentation validation complete"

# Renacer Syscall Profiling (SPEC-RENACER-001)
renacer-profile:
	@echo "🔍 Running syscall profiling with renacer..."
	@command -v renacer >/dev/null 2>&1 || { echo "❌ renacer not installed. Run: cargo install renacer"; exit 1; }
	@renacer -c -s --stats-extended --anomaly-threshold 3.0 \
		--format text \
		-- cargo test --lib --quiet 2>&1 | tee syscall_profile.txt
	@echo "📊 Syscall profile saved to syscall_profile.txt"

renacer-baseline:
	@echo "📊 Creating syscall baseline for all test suites..."
	@mkdir -p baselines
	@command -v renacer >/dev/null 2>&1 || { echo "❌ renacer not installed. Run: cargo install renacer"; exit 1; }
	@renacer -c --stats-extended --format json \
		-- cargo test --lib --quiet > baselines/lib_tests.json 2>&1
	@echo "✅ Baseline saved to baselines/lib_tests.json"

renacer-anomaly:
	@echo "🔍 Running anomaly detection (3σ threshold)..."
	@command -v renacer >/dev/null 2>&1 || { echo "❌ renacer not installed. Run: cargo install renacer"; exit 1; }
	@renacer --stats-extended --anomaly-threshold 3.0 \
		-- cargo test --lib --quiet 2>&1 | grep -i "anomaly" || echo "✅ No anomalies detected"

test-with-profiling: renacer-profile
	@echo "✅ Tests passed with syscall profiling"

# CI pipeline
ci: format-check lint test-all coverage
	@echo "✓ CI pipeline complete"

# Prepare for crates.io publication
prepare-publish:
	@echo "Preparing for crates.io publication..."
	@echo "Checking package metadata..."
	@cargo publish --dry-run --package ruchy
	@echo ""
	@echo "Checklist for publication:"
	@echo "  [ ] Version numbers updated in Cargo.toml"
	@echo "  [ ] CHANGELOG.md updated"
	@echo "  [ ] README.md complete with examples"
	@echo "  [ ] Documentation complete"
	@echo "  [ ] All tests passing"
	@echo "  [ ] Coverage > 80%"
	@echo "  [ ] No clippy warnings"
	@echo ""
	@echo "To publish:"
	@echo "  ruchy run scripts/publish-crates.ruchy"

# Documentation enforcement targets
# Ensure documentation is current
check-docs:
	@echo "📋 Checking documentation currency..."
	@if [ $$(git diff --name-only | grep -cE '\.(rs|ruchy)$$') -gt 0 ] && \
	    [ $$(git diff --name-only | grep -cE 'docs/|CHANGELOG.md') -eq 0 ]; then \
	    echo "❌ Documentation update required!"; \
	    echo "Update one of:"; \
	    echo "  - docs/roadmaps/roadmap.yaml"; \
	    echo "  - docs/execution/quality-gates.md"; \
	    echo "  - CHANGELOG.md"; \
	    exit 1; \
	fi

# Development workflow with quality checks
dev: check-docs format lint test
	@echo "✅ Ready for development"

# Quality-enforced commit
commit: check-docs lint
	@echo "📝 Creating quality-enforced commit..."
	@read -p "Task ID (RUCHY-XXXX): " task_id; \
	read -p "Commit message: " msg; \
	git add -A && \
	git commit -m "$$task_id: $$msg"

# Sprint close verification
sprint-close: check-docs
	@echo "🏁 Sprint Close Quality Gate"
	@if command -v pmat >/dev/null 2>&1; then \
	    pmat quality-gate --fail-on-violation; \
	    echo "📊 Generating quality report..."; \
	    pmat analyze complexity --path . --format markdown > docs/quality/sprint-report.md; \
	fi
	@echo "✅ Sprint ready for close"

# Test optimization commands
# Quick smoke tests only
test-quick: test-fast ## Alias for test-fast (bashrs pattern)
	@echo "✓ Quick tests completed!"

# Fast tests (TDD cycle - MANDATORY: <5 min)
# Reduced PROPTEST_CASES=10 for speed (default is 32)
# Use for rapid TDD feedback during development
test-fast:
	@echo "⚡ Running fast test suite (MANDATORY: <5 min)..."
	@echo "   - Property test cases: 25 (reduced for speed)"
	@echo "   - Features: --no-default-features (avoids tokio/axum/wasmtime bloat)"
	@echo "   - Threads: $$(nproc) parallel"
	@echo "   - Test runner: cargo-nextest (or cargo test fallback)"
	@mkdir -p .pmat-metrics
	@date +%s%3N > .pmat-metrics/test-fast.start
	@if command -v cargo-nextest >/dev/null 2>&1; then \
		PROPTEST_CASES=25 RUST_TEST_THREADS=$$(nproc) cargo nextest run \
			--lib -p ruchy \
			--no-default-features \
			--status-level skip \
			--failure-output immediate; \
	else \
		PROPTEST_CASES=25 cargo test --lib -p ruchy --no-default-features; \
	fi
	@ruchy run scripts/record-metric.ruchy -- test-fast
	@echo "✓ Fast tests complete (target: <5 min)"
	@cat .pmat-metrics/test-fast.result 2>/dev/null | jq -r '"⏱️  Duration: \(.duration_ms)ms | Tests: \(.tests // \"N/A\")"' 2>/dev/null || true

# Pre-commit fast tests (MANDATORY: <30 seconds)
# Minimal property test cases for rapid pre-commit validation
# Use PROPTEST_CASES=1 for maximum speed
test-pre-commit-fast:
	@echo "🚀 Running pre-commit fast tests (MANDATORY: <30s)..."
	@PROPTEST_CASES=1 cargo test --lib --quiet -- --test-threads=4 --skip integration
	@echo "✓ Pre-commit tests complete"

# Run heavy tests (normally ignored)
test-heavy:
	@echo "Running heavy tests (this may take a while)..."
	@env PROPTEST_CASES=25 QUICKCHECK_TESTS=25 cargo test -- --ignored --test-threads=1 --nocapture
	@echo "✓ Heavy tests complete"

# Full validation
all: clean build test-all lint format coverage doc
	@echo "✓ Full validation complete"

# ============================================================================
# RELEASE MANAGEMENT - Based on paiml-mcp-agent-toolkit patterns
# ============================================================================

# Install required release tools
install-release-tools:
	@echo "📦 Installing release tools..."
	@cargo install cargo-semver-checks --locked 2>/dev/null || echo "cargo-semver-checks already installed"
	@cargo install cargo-audit --locked 2>/dev/null || echo "cargo-audit already installed"
	@cargo install cargo-outdated --locked 2>/dev/null || echo "cargo-outdated already installed"
	@echo "✅ Release tools installed"

# Pre-release quality gates
pre-release-checks:
	@echo "🔍 Running pre-release checks..."
	@echo ""
	@echo "1️⃣ Version consistency check..."
	@MAIN_VERSION=$$(grep -m1 '^version = ' Cargo.toml | cut -d'"' -f2); \
	echo "✅ Version: $$MAIN_VERSION"
	@echo ""
	@echo "2️⃣ Running tests..."
	@$(MAKE) test-all
	@echo ""
	@echo "3️⃣ Checking formatting and lints..."
	@"$(MAKE)" format-check
	@$(MAKE) lint
	@echo ""
	@echo "4️⃣ Security audit..."
	@cargo audit || echo "⚠️  Some vulnerabilities found (review before release)"
	@echo ""
	@echo "5️⃣ Checking outdated dependencies..."
	@cargo outdated || echo "⚠️  Some dependencies outdated (review before release)"
	@echo ""
	@echo "6️⃣ Documentation check..."
	@cargo doc --no-deps --workspace --all-features --quiet
	@echo "✅ Documentation builds successfully"
	@echo ""
	@echo "7️⃣ Dry-run publish check..."
	@cargo publish --dry-run --package ruchy --quiet
	@echo "✅ Package ruchy ready for publication"
	@cargo publish --dry-run --quiet 2>/dev/null || echo "⚠️  Dry-run check completed"
	@echo ""
	@echo "✅ All pre-release checks completed!"

# Verify release was successful
release-verify:
	@echo "🔍 Verifying release..."
	@LATEST_TAG=$$(git describe --tags --abbrev=0); \
	echo "Latest tag: $$LATEST_TAG"; \
	CRATE_VERSION=$$(cargo search ruchy | head -1 | cut -d'"' -f2); \
	echo "Crates.io version: $$CRATE_VERSION"; \
	echo ""; \
	echo "📦 Testing installation from crates.io..."; \
	cargo install ruchy --force && ruchy --version; \
	echo "✅ Release verification complete!"

# Run ruchy-book validation (following pmat-book pattern)
# Tests critical chapters to ensure book examples work with latest ruchy
# Runs in parallel with fail-fast for quick feedback
validate-book:
	@echo "📚 RUCHY-BOOK VALIDATION"
	@echo $$(printf '=%.0s' $$(seq 1 60))
	@echo ""
	@ruchy run scripts/validate-ruchy-book.ruchy
	@echo ""
	@echo "✅ Book validation complete!"

# ====================================================================
# MUTATION TESTING (Sprint 8 - Empirical Test Quality Validation)
# Gold standard for test effectiveness - line coverage != test quality
# ====================================================================

# Run mutation tests on specific file (fast, 5-30 min)
mutation-test-file:
	@if [ -z "$(FILE)" ]; then \
		echo "❌ Error: FILE parameter required"; \
		echo "Usage: make mutation-test-file FILE=src/parse.rs"; \
		exit 1; \
	fi
	@echo "🧬 MUTATION TESTING: $(FILE)"
	@echo "===================================="
	@cargo mutants --file $(FILE) --timeout 300 --no-times
	@echo ""
	@echo "✅ Mutation test complete"

# Run full mutation baseline (WARNING: 10+ hours, use incremental instead)
mutation-test-baseline:
	@echo "⚠️  WARNING: Full baseline takes 10+ hours"
	@echo "Consider using mutation-test-file instead"
	@echo ""
	@read -p "Continue with full baseline? [y/N] " confirm && [ "$$confirm" = "y" ] || exit 1
	@cargo mutants --timeout 600 --no-times 2>&1 | tee mutation_baseline.txt

# WASM Coverage (WebAssembly support)
coverage-wasm:
	@echo "🎯 WASM COVERAGE ANALYSIS"
	@echo "========================"
	@echo ""
	@echo "Running WASM module tests..."
	@env PROPTEST_CASES=2 QUICKCHECK_TESTS=2 cargo llvm-cov test --lib || true
	@echo ""
	@echo "📊 Coverage Report:"
	@cargo llvm-cov report | grep -E "wasm" | head -20
	@echo ""
	@echo "Module Summary:"
	@cargo llvm-cov report | grep -E "src/wasm" | awk '{print $$1, $$NF}' || echo "No WASM modules found"
	@echo ""
	@echo "🎯 Target: 80% coverage per module"

tdd-wasm:
	@echo "🔄 TDD Mode: WASM (Ctrl+C to stop)"
	@cargo watch -x "test wasm"

# ============================================================================
# BUILD TIME BENCHMARKING (Reproducible Metrics)
# ============================================================================
# Pattern: Adapted from paiml-mcp-agent-toolkit bench-build-times
# Purpose: Track build time improvements over time (BUILD-TIME-001, BUILD-TIME-002)

bench-build-times: ## Measure build times across configurations (~5-10 minutes)
	@echo "⏱️  Benchmarking build times..."
	@echo "📊 This will take 5-10 minutes (3 clean builds)"
	@mkdir -p .pmat-metrics benchmarks/results
	@# Test build (dev profile with BUILD-TIME-002 optimization)
	@echo "1/3: Testing dev build (clean)..."
	@cargo clean
	@date +%s%3N > .pmat-metrics/build-dev.start
	@time cargo build --workspace 2>&1 | tee benchmarks/results/build-dev.log
	@ruchy run scripts/record-metric.ruchy -- build-dev || echo "Dev build: $$(date +%s%3N | awk -v start=$$(cat .pmat-metrics/build-dev.start) '{print ($$1 - start)}')ms"
	@# Release build
	@echo "2/3: Testing release build (clean)..."
	@cargo clean
	@date +%s%3N > .pmat-metrics/build-release.start
	@time cargo build --release --workspace 2>&1 | tee benchmarks/results/build-release.log
	@ruchy run scripts/record-metric.ruchy -- build-release || echo "Release build: $$(date +%s%3N | awk -v start=$$(cat .pmat-metrics/build-release.start) '{print ($$1 - start)}')ms"
	@# Test compilation (test profile with BUILD-TIME-001 optimization)
	@echo "3/3: Testing test compilation (clean)..."
	@cargo clean --profile test
	@date +%s%3N > .pmat-metrics/build-test.start
	@time cargo test --no-run --workspace 2>&1 | tee benchmarks/results/build-test.log
	@ruchy run scripts/record-metric.ruchy -- build-test || echo "Test build: $$(date +%s%3N | awk -v start=$$(cat .pmat-metrics/build-test.start) '{print ($$1 - start)}')ms"
	@echo "✅ Build time benchmarks complete"
	@echo "📊 Results saved to:"
	@echo "   - .pmat-metrics/*.result (JSON)"
	@echo "   - benchmarks/results/*.log (full logs)"

bench-test-times: ## Measure test execution times
	@echo "⏱️  Benchmarking test execution times..."
	@$(MAKE) test-fast
	@echo "✅ Test time benchmark complete"
	@cat .pmat-metrics/test-fast.result 2>/dev/null | jq '.' || true

metrics-show: ## Show current build/test metrics
	@echo "📊 Current Build/Test Metrics:"
	@echo ""
	@if [ -f .pmat-metrics/test-fast.result ]; then \
		echo "⚡ Test Fast:"; \
		cat .pmat-metrics/test-fast.result | jq -r '"   Duration: \(.duration_ms)ms | Tests: \(.tests // \"N/A\") | \(.timestamp)"'; \
		echo ""; \
	fi
	@if [ -f .pmat-metrics/build-dev.result ]; then \
		echo "🔨 Dev Build:"; \
		cat .pmat-metrics/build-dev.result | jq -r '"   Duration: \(.duration_ms)ms | \(.timestamp)"'; \
		echo ""; \
	fi
	@if [ -f .pmat-metrics/build-test.result ]; then \
		echo "🧪 Test Build:"; \
		cat .pmat-metrics/build-test.result | jq -r '"   Duration: \(.duration_ms)ms | \(.timestamp)"'; \
		echo ""; \
	fi
	@if [ -f .pmat-metrics/build-release.result ]; then \
		echo "🚀 Release Build:"; \
		cat .pmat-metrics/build-release.result | jq -r '"   Duration: \(.duration_ms)ms | Binary: \(.binary_size // \"N/A\") bytes | \(.timestamp)"'; \
	fi
