//! RUCHY-PRETRAIN-001 (`PV-RUCHY-ML-002`): Typed `apr-pretrain/v1` multi-skin
//! schema (`.yaml`, `.ruchy`, `.en`), formal invariant verification, and
//! std-only Rust + `pv` contract + Lean 4.37.1 obligation emission.

pub mod emit_rust;
pub mod schema;

use std::fs;
use std::path::Path;

/// `ruchy check --schema pretrain <file>`
pub fn cli_check(file: &str) -> Result<String, (String, i32)> {
    let text = fs::read_to_string(file).map_err(|e| (format!("{file}: {e}\n"), 1))?;
    let ir = schema::parse_auto(file, &text).map_err(|e| (format!("{file}: {e}\n"), 1))?;
    ir.validate().map_err(|e| (format!("{file}: {e}\n"), 1))?;
    let hash = ir.ir_sha256_hex();
    Ok(format!(
        "OK pretrain ir_sha256={hash} stages={} vocab_aligned={} global_batch_tokens={} total_steps={}\n",
        ir.stages.len(),
        ir.vocab_size_aligned,
        ir.batch.global_batch_tokens,
        ir.wsd.total_steps
    ))
}

/// `ruchy transpile --schema pretrain [--out <dir>] <file>`
pub fn cli_transpile(file: &str, out_dir: Option<&str>) -> Result<String, (String, i32)> {
    let text = fs::read_to_string(file).map_err(|e| (format!("{file}: {e}\n"), 1))?;
    let ir = schema::parse_auto(file, &text).map_err(|e| (format!("{file}: {e}\n"), 1))?;
    ir.validate().map_err(|e| (format!("{file}: {e}\n"), 1))?;
    let rust_src = emit_rust::emit_rust_config(&ir);
    if let Some(dir) = out_dir {
        let p = Path::new(dir);
        fs::create_dir_all(p).map_err(|e| (format!("{dir}: {e}\n"), 1))?;
        let contract = emit_rust::emit_pv_contract(&ir);
        let lean = emit_rust::emit_lean_obligations(&ir);
        fs::write(p.join("pretrain_cfg.rs"), &rust_src)
            .map_err(|e| (format!("{dir}/pretrain_cfg.rs: {e}\n"), 1))?;
        fs::write(p.join("pretrain.contract.yaml"), &contract)
            .map_err(|e| (format!("{dir}/pretrain.contract.yaml: {e}\n"), 1))?;
        fs::write(p.join("pretrain_obligations.lean"), &lean)
            .map_err(|e| (format!("{dir}/pretrain_obligations.lean: {e}\n"), 1))?;
        Ok(format!(
            "WROTE {dir}/pretrain_cfg.rs {dir}/pretrain.contract.yaml {dir}/pretrain_obligations.lean ir_sha256={}\n",
            ir.ir_sha256_hex()
        ))
    } else {
        Ok(rust_src)
    }
}
