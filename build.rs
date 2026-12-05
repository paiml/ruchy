/// Build script for ruchy.
///
/// Exposes compile-time metadata as environment variables for use in the binary.
fn main() {
    // Re-run only when these files change
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=build.rs");

    // Expose build metadata as compile-time environment variables
    if let Ok(version) = std::env::var("CARGO_PKG_VERSION") {
        println!("cargo:rustc-env=RUCHY_VERSION={version}");
    }

    // Deterministic build timestamp (reproducible builds; avoids busting rustc cache)
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    let build_ts = resolve_build_timestamp(std::env::var("SOURCE_DATE_EPOCH").ok());
    println!("cargo:rustc-env=RUCHY_BUILD_TIMESTAMP={build_ts}");

    emit_simd_cfgs();
    enforce_contract_bindings();
    generate_rhl_parser();
}

/// Resolve `RUCHY_BUILD_TIMESTAMP` deterministically from `SOURCE_DATE_EPOCH`,
/// defaulting to `"0"` when unset so warm builds stay cache-clean.
fn resolve_build_timestamp(source_date_epoch: Option<String>) -> String {
    source_date_epoch.unwrap_or_else(|| "0".to_string())
}

/// Return `true` when `out_file` already exists and is at least as new as
/// both the grammar source and `build.rs`.
fn rhl_parser_is_fresh(
    out_file: &std::path::Path,
    grammar: &std::path::Path,
    build_script: &std::path::Path,
) -> bool {
    let Ok(out_mtime) = std::fs::metadata(out_file).and_then(|m| m.modified()) else {
        return false;
    };
    let Ok(grammar_mtime) = std::fs::metadata(grammar).and_then(|m| m.modified()) else {
        return false;
    };
    let Ok(build_mtime) = std::fs::metadata(build_script).and_then(|m| m.modified()) else {
        return false;
    };
    out_mtime >= grammar_mtime && out_mtime >= build_mtime
}

/// The RHL production grammar (RHL-1, spec RHL-001 plan D1).
const RHL_GRAMMAR: &str = "src/rhl/grammar.lalrpop";

/// Generate the RHL parser into `OUT_DIR/rhl/grammar.rs` (`src/rhl/mod.rs`
/// includes it). Only this one grammar is processed: `grammar/rhl.lalrpop` is
/// pre-registration data, and `grammar/fixtures/` holds a deliberately
/// ambiguous grammar that LALRPOP must reject.
fn generate_rhl_parser() {
    println!("cargo:rerun-if-changed={RHL_GRAMMAR}");
    let Some(out_dir) = std::env::var_os("OUT_DIR") else {
        panic!("RHL-1: cargo did not set OUT_DIR for the build script");
    };
    let rhl_out_dir = std::path::Path::new(&out_dir).join("rhl");
    let generated_file = rhl_out_dir.join("grammar.rs");
    if rhl_parser_is_fresh(
        &generated_file,
        std::path::Path::new(RHL_GRAMMAR),
        std::path::Path::new("build.rs"),
    ) {
        return;
    }
    // `process_file` rejects an in_dir (so no `use_cargo_dir_conventions()`),
    // and writes `<file stem>.rs` directly into the out dir it is given.
    if let Err(e) = lalrpop::Configuration::new()
        .set_out_dir(rhl_out_dir)
        .emit_rerun_directives(false)
        .process_file(RHL_GRAMMAR)
    {
        panic!("RHL-1: LALRPOP rejected {RHL_GRAMMAR}: {e}");
    }
}

/// Detect target features for SIMD availability reporting.
fn emit_simd_cfgs() {
    println!("cargo:rustc-check-cfg=cfg(has_avx2)");
    println!("cargo:rustc-check-cfg=cfg(has_neon)");

    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let target_features = std::env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();

    if target_arch == "x86_64" && target_features.contains("avx2") {
        println!("cargo:rustc-cfg=has_avx2");
    }
    if target_arch == "aarch64" && target_features.contains("neon") {
        println!("cargo:rustc-cfg=has_neon");
    }
}

/// The sibling `provable-contracts` binding manifest.
#[derive(serde::Deserialize)]
struct BindingFile {
    #[allow(dead_code)]
    version: String,
    bindings: Vec<Binding>,
}

/// One contract equation and its implementation status.
#[derive(serde::Deserialize)]
struct Binding {
    contract: String,
    equation: String,
    status: String,
}

/// `../provable-contracts/contracts/ruchy/binding.yaml` — the sibling checkout next to this
/// repository (the layout both developers and sovereign-ci use).
fn binding_manifest_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("provable-contracts/contracts/ruchy/binding.yaml")
}

/// `CONTRACT_<CONTRACT>_<EQUATION>` — the env var exported for a binding.
fn binding_env_var(b: &Binding) -> String {
    format!(
        "CONTRACT_{}_{}",
        b.contract
            .trim_end_matches(".yaml")
            .to_uppercase()
            .replace('-', "_"),
        b.equation.to_uppercase().replace('-', "_")
    )
}

/// Return `Some(binding_path)` only when `binding.yaml` exists so Cargo does
/// not treat a missing path as permanently dirty (forcing a rebuild on every
/// warm build) and never recursively walks a parent workspace directory.
fn binding_watch_path(binding_path: &std::path::Path) -> Option<&std::path::Path> {
    binding_path.exists().then_some(binding_path)
}

/// provable-contracts binding enforcement (AllImplemented).
///
/// With the sibling checkout present, every binding is exported as a `CONTRACT_*`
/// env var and any binding that is not `implemented` fails the build. Without it
/// the check is skipped *visibly* — a `cargo:warning` names the missing path —
/// because a gate that cannot run must never look like a gate that passed.
fn enforce_contract_bindings() {
    let binding_path = binding_manifest_path();
    if let Some(watch_path) = binding_watch_path(&binding_path) {
        println!("cargo:rerun-if-changed={}", watch_path.display());
    }

    if !binding_path.exists() {
        println!(
            "cargo:warning=[contract] {} not found; AllImplemented binding check skipped (no sibling provable-contracts checkout)",
            binding_path.display()
        );
        return;
    }
    let Ok(yaml) = std::fs::read_to_string(&binding_path) else {
        return;
    };
    // SEC-2 (#259): serde-saphyr, read as `src/yaml_io.rs` reads (YAML 1.2
    // booleans, `<<` an ordinary key), so the build reads what the crate reads.
    let opts = serde_saphyr::options! {
        strict_booleans: true,
        merge_keys: serde_saphyr::MergeKeyPolicy::AsOrdinary,
        with_snippet: false,
    };
    let Ok(bf) = serde_saphyr::from_str_with_options::<BindingFile>(&yaml, opts) else {
        return;
    };
    let (implemented, gaps) = export_bindings(&bf.bindings);
    report_gaps(implemented, bf.bindings.len() as u32, &gaps);
}

/// Export each binding's status as an env var; return the implemented count and
/// the env var names of every binding that is not implemented.
fn export_bindings(bindings: &[Binding]) -> (u32, Vec<String>) {
    let (mut implemented, mut gaps) = (0u32, Vec::new());
    for b in bindings {
        let var = binding_env_var(b);
        println!("cargo:rustc-env={var}={}", b.status);
        if b.status == "implemented" {
            implemented += 1;
        } else {
            gaps.push(var);
        }
    }
    (implemented, gaps)
}

/// Print the AllImplemented summary and fail the build on any gap.
fn report_gaps(implemented: u32, total: u32, gaps: &[String]) {
    println!(
        "cargo:warning=[contract] AllImplemented: {implemented}/{total} implemented, {} gaps",
        gaps.len()
    );
    if gaps.is_empty() {
        return;
    }
    for g in gaps {
        println!("cargo:warning=[contract] UNALLOWED GAP: {g}");
    }
    panic!(
        "[contract] AllImplemented: {} gap(s). Fix bindings or update status.",
        gaps.len()
    );
}
