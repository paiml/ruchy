//! `ruchy bake` & `ruchy bake --verify` — deterministic, content-addressed
//! simulation & kernel baking (`ruchy-sim-bake-v1`, compatible with `aprender sim bake`).
//!
//! Zero third-party crates: uses `crate::lean::sha256` and a pure-std deterministic
//! POSIX ustar `.tar` writer/reader (`mtime=0`, `uid/gid=0`, sorted entries).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

fn hex_sha256(data: &[u8]) -> String {
    let d = crate::lean::sha256(data);
    let mut s = String::with_capacity(64);
    for b in d {
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn stem_of(file: &str) -> String {
    Path::new(file)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("sim")
        .to_string()
}

/// Deterministic POSIX ustar tar archive (sorted entries, mtime=0, uid/gid=0, mode=0644).
fn write_ustar(entries: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for (name, data) in entries {
        if name.len() > 99 {
            return Err(format!("tar entry name too long: `{name}`"));
        }
        let mut hdr = [0u8; 512];
        hdr[..name.len()].copy_from_slice(name.as_bytes());
        hdr[100..108].copy_from_slice(b"0000644\0");
        hdr[108..116].copy_from_slice(b"0000000\0");
        hdr[116..124].copy_from_slice(b"0000000\0");
        let sz = format!("{:011o}\0", data.len());
        hdr[124..136].copy_from_slice(sz.as_bytes());
        hdr[136..148].copy_from_slice(b"00000000000\0");
        hdr[148..156].copy_from_slice(b"        ");
        hdr[156] = b'0';
        hdr[257..263].copy_from_slice(b"ustar\0");
        hdr[263..265].copy_from_slice(b"00");
        let cksum: u32 = hdr.iter().map(|&b| u32::from(b)).sum();
        let ck = format!("{cksum:06o}\0 ");
        hdr[148..156].copy_from_slice(ck.as_bytes());
        out.extend_from_slice(&hdr);
        out.extend_from_slice(data);
        let pad = (512 - (data.len() % 512)) % 512;
        out.resize(out.len() + pad, 0);
    }
    out.resize(out.len() + 1024, 0); // two zero blocks
    Ok(out)
}

fn read_ustar(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut map = BTreeMap::new();
    let mut off = 0usize;
    while off + 512 <= bytes.len() {
        let hdr = &bytes[off..off + 512];
        if hdr.iter().all(|&b| b == 0) {
            break;
        }
        let name_end = hdr[..100].iter().position(|&b| b == 0).unwrap_or(100);
        let name = std::str::from_utf8(&hdr[..name_end])
            .map_err(|_| "invalid UTF-8 in tar header".to_string())?
            .to_string();
        let sz_raw = std::str::from_utf8(&hdr[124..136])
            .map_err(|_| "invalid size in tar header".to_string())?
            .trim_matches(|c: char| c == '\0' || c == ' ');
        let sz = usize::from_str_radix(sz_raw, 8)
            .map_err(|_| format!("invalid octal size `{sz_raw}` in tar header"))?;
        off += 512;
        if off + sz > bytes.len() {
            return Err(format!("truncated tar entry `{name}`"));
        }
        map.insert(name, bytes[off..off + sz].to_vec());
        let pad = (512 - (sz % 512)) % 512;
        off += sz + pad;
    }
    if map.is_empty() {
        return Err("empty tar archive".to_string());
    }
    Ok(map)
}

/// Bakes a Ruchy source (`.ruchy`, `.yaml`, `.en`) into a deterministic,
/// content-addressed bundle (`<stem>.wasm`, `<stem>.lean`, `<stem>.contract.yaml`,
/// `<stem>.bake.yaml`, plus optional deterministic `.tar`).
pub fn bake(
    file: &str,
    out_dir: &Path,
    archive: Option<&Path>,
    strict: bool,
) -> Result<String, String> {
    let src = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let prog = if crate::yaml::names(file) {
        crate::yaml::parse(&src).map_err(|e| format!("{file}:{e}"))?
    } else if crate::english::names(file) {
        crate::english::parse(&src).map_err(|e| format!("{file}:{e}"))?
    } else {
        crate::parse::parse(&src).map_err(|e| format!("{file}:{e}"))?
    };
    let typed = crate::check::check(&prog).map_err(|e| format!("{file}:{e}"))?;
    let fell: Vec<String> = crate::total::fallbacks(&typed.types, &typed.fns)
        .into_iter()
        .map(|f| f.func)
        .collect();
    let module = crate::lower::lower(&typed);
    module.verify()?;

    let mut found = crate::oblige::all(&module, &fell);
    let lean_src = crate::vc::file(&module, &found);
    if let Some(lean_bin) = std::env::var_os(crate::lean::LEAN_VAR) {
        let printed = crate::lean::check(&lean_bin, &lean_src, std::time::Duration::from_secs(60))?;
        crate::vc::mark(&module, &mut found, &printed)
            .map_err(|f| format!("lean mark mismatch in `{f}`"))?;
    }
    let total_ob = found.len();
    let proven_ob = found
        .iter()
        .filter(|o| o.status == crate::oblige::Status::Proven)
        .count();
    let checked_ob = total_ob - proven_ob;
    if strict && checked_ob > 0 {
        return Err(format!(
            "bake --strict refused: {checked_ob} of {total_ob} obligations remain checked at run time"
        ));
    }

    let wasm_bytes = crate::wasm::emit::emit_direct(&module, &[])?;
    if wasm_bytes.is_empty() {
        return Err("bake refused: empty wasm output".to_string());
    }
    if wasm_bytes.windows(4).any(|w| w == b"wasi") {
        return Err("bake refused: WASI import detected in Direct WASM".to_string());
    }

    // Cross-engine bit-exact parity gate (VM == JIT) when `main` takes 0 args
    let (golden_output, golden_sha) = if module
        .fns
        .iter()
        .any(|f| f.name == "main" && f.params.is_empty())
    {
        let vm_out = crate::vm::run(&module).map_err(|e| format!("vm fault: {e}"))?;
        let mut sink = Vec::new();
        let jit_out = crate::vm::run_with(&module, &mut sink, crate::vm::Engine::Jit)
            .map_err(|e| format!("jit fault: {e}"))?;
        if vm_out != jit_out {
            return Err(format!(
                "bake parity failure: VM `{}` != JIT `{}`",
                vm_out.trim(),
                jit_out.trim()
            ));
        }
        let trimmed = vm_out.trim().to_string();
        let gsha = hex_sha256(trimmed.as_bytes());
        (trimmed, gsha)
    } else {
        (String::new(), hex_sha256(b""))
    };

    let stem = stem_of(file);
    let contract_yaml = crate::contract::file(&module, &found, file, &stem)?;

    let src_sha = hex_sha256(src.as_bytes());
    let wasm_sha = hex_sha256(&wasm_bytes);
    let lean_sha = hex_sha256(lean_src.as_bytes());
    let contract_sha = hex_sha256(contract_yaml.as_bytes());

    let bake_yaml = format!(
        "schema: ruchy-sim-bake-v1\n\
         ruchy_version: {}\n\
         stem: {stem}\n\
         wasi_imports: 0\n\
         relaxed_simd: false\n\
         obligations_total: {total_ob}\n\
         obligations_proven: {proven_ob}\n\
         obligations_checked: {checked_ob}\n\
         golden_output: {golden_output}\n\
         golden_sha256: {golden_sha}\n\
         source_sha256: {src_sha}\n\
         wasm_sha256: {wasm_sha}\n\
         lean_sha256: {lean_sha}\n\
         contract_sha256: {contract_sha}\n",
        env!("CARGO_PKG_VERSION"),
    );

    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let f_wasm = format!("{stem}.wasm");
    let f_lean = format!("{stem}.lean");
    let f_contract = format!("{stem}.contract.yaml");
    let f_bake = format!("{stem}.bake.yaml");
    std::fs::write(out_dir.join(&f_wasm), &wasm_bytes).map_err(|e| e.to_string())?;
    std::fs::write(out_dir.join(&f_lean), lean_src.as_bytes()).map_err(|e| e.to_string())?;
    std::fs::write(out_dir.join(&f_contract), contract_yaml.as_bytes())
        .map_err(|e| e.to_string())?;
    std::fs::write(out_dir.join(&f_bake), bake_yaml.as_bytes()).map_err(|e| e.to_string())?;

    if let Some(tar_path) = archive {
        let mut entries: Vec<(&str, &[u8])> = vec![
            (f_bake.as_str(), bake_yaml.as_bytes()),
            (f_contract.as_str(), contract_yaml.as_bytes()),
            (f_lean.as_str(), lean_src.as_bytes()),
            (f_wasm.as_str(), &wasm_bytes),
        ];
        entries.sort_by_key(|(n, _)| *n);
        let tar_bytes = write_ustar(&entries)?;
        if let Some(parent) = tar_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        std::fs::write(tar_path, tar_bytes).map_err(|e| e.to_string())?;
    }

    Ok(format!(
        "bake ok: {stem} (wasm={}B, wasm_sha256={wasm_sha}, proven={proven_ob}/{total_ob})",
        wasm_bytes.len()
    ))
}

/// Verifies a baked directory or deterministic `.tar` archive against its `<stem>.bake.yaml`.
pub fn verify(target: &Path) -> Result<String, String> {
    let files: BTreeMap<String, Vec<u8>> = if target.is_file() {
        let raw = std::fs::read(target).map_err(|e| format!("{}: {e}", target.display()))?;
        read_ustar(&raw)?
    } else if target.is_dir() {
        let mut map = BTreeMap::new();
        for entry in std::fs::read_dir(target).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                    map.insert(
                        name.to_string(),
                        std::fs::read(&path).map_err(|e| e.to_string())?,
                    );
                }
            }
        }
        map
    } else {
        return Err(format!("{}: not a file or directory", target.display()));
    };

    let (bake_name, bake_bytes) = files
        .iter()
        .find(|(k, _)| k.ends_with(".bake.yaml"))
        .ok_or_else(|| "verify refused: no `.bake.yaml` receipt found".to_string())?;
    let bake_text = std::str::from_utf8(bake_bytes)
        .map_err(|_| format!("verify refused: `{bake_name}` is not UTF-8"))?;

    let mut kv: BTreeMap<&str, &str> = BTreeMap::new();
    for line in bake_text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            kv.insert(k.trim(), v.trim());
        }
    }
    if kv.get("schema") != Some(&"ruchy-sim-bake-v1") {
        return Err(
            "verify refused: unsupported or missing `schema: ruchy-sim-bake-v1`".to_string(),
        );
    }
    if kv.get("wasi_imports") != Some(&"0") {
        return Err("verify refused: `wasi_imports` must be 0".to_string());
    }
    let stem = kv
        .get("stem")
        .copied()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "verify refused: missing `stem`".to_string())?;

    for (ext, key) in [
        ("wasm", "wasm_sha256"),
        ("lean", "lean_sha256"),
        ("contract.yaml", "contract_sha256"),
    ] {
        let fname = format!("{stem}.{ext}");
        let expected = kv
            .get(key)
            .copied()
            .ok_or_else(|| format!("verify refused: missing `{key}`"))?;
        let data = files
            .get(&fname)
            .ok_or_else(|| format!("verify refused: missing artifact `{fname}`"))?;
        if data.is_empty() {
            return Err(format!("verify refused: empty artifact `{fname}`"));
        }
        let actual = hex_sha256(data);
        if actual != expected {
            return Err(format!(
                "verify refused: SHA-256 mismatch on `{fname}` (expected {expected}, got {actual})"
            ));
        }
    }

    Ok(format!(
        "bake verify ok: {stem} (wasm_sha256={})",
        kv["wasm_sha256"]
    ))
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = crate::lean::sha256(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

/// Batch-bakes every `.yaml` / `.ruchy` file in `src_dir` into `out_dir/<stem>/`
/// and writes a SHA-256-sealed `INDEX.txt` manifest (refusing empty directories).
pub fn bake_dir(src_dir: &Path, out_dir: &Path, strict: bool) -> Result<String, String> {
    let entries = std::fs::read_dir(src_dir)
        .map_err(|e| format!("bake --dir: cannot read {}: {e}", src_dir.display()))?;
    let mut files = Vec::new();
    for ent in entries {
        let ent = ent.map_err(|e| format!("bake --dir: {e}"))?;
        let path = ent.path();
        if path.is_file()
            && matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("yaml" | "ruchy")
            )
        {
            files.push(path);
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(format!(
            "bake --dir: refused empty directory {} (no .yaml or .ruchy files found)",
            src_dir.display()
        ));
    }
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("bake --dir: cannot create {}: {e}", out_dir.display()))?;

    let mut index_body = String::new();
    for path in &files {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("bake --dir: non-UTF8 filename {}", path.display()))?;
        let bundle_dir = out_dir.join(stem);
        let path_s = path.to_string_lossy();
        bake(&path_s, &bundle_dir, None, strict)?;
        let manifest_bytes =
            std::fs::read(bundle_dir.join(format!("{stem}.bake.yaml"))).map_err(|e| {
                format!(
                    "bake --dir: missing .bake.yaml in {}: {e}",
                    bundle_dir.display()
                )
            })?;
        let m_sha = sha256_hex(&manifest_bytes);
        index_body.push_str(&format!("{stem} {m_sha}\n"));
    }
    let idx_sha = sha256_hex(index_body.as_bytes());
    let index_text = format!("{index_body}index_sha256: {idx_sha}\n");
    std::fs::write(out_dir.join("INDEX.txt"), index_text.as_bytes())
        .map_err(|e| format!("bake --dir: cannot write INDEX.txt: {e}"))?;
    Ok(format!(
        "baked {} bundles into {} (index_sha256={idx_sha})",
        files.len(),
        out_dir.display()
    ))
}

/// Verifies `out_dir/INDEX.txt` (SHA-256 tamper check) and every listed bundle.
pub fn verify_dir(out_dir: &Path) -> Result<String, String> {
    let idx_path = out_dir.join("INDEX.txt");
    let text = std::fs::read_to_string(&idx_path)
        .map_err(|e| format!("bake --verify-dir: cannot read {}: {e}", idx_path.display()))?;
    let (body, footer) = text
        .rsplit_once("index_sha256: ")
        .ok_or_else(|| "bake --verify-dir: missing index_sha256 footer".to_string())?;
    let expected_idx = footer.trim();
    let actual_idx = sha256_hex(body.as_bytes());
    if actual_idx != expected_idx {
        return Err(format!(
            "bake --verify-dir: INDEX.txt SHA-256 mismatch (expected {expected_idx}, got {actual_idx})"
        ));
    }
    let mut count = 0usize;
    for line in body.lines() {
        let mut parts = line.split_whitespace();
        let (Some(stem), Some(expected_sha), None) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(format!("bake --verify-dir: malformed index line `{line}`"));
        };
        let bundle_dir = out_dir.join(stem);
        let manifest_bytes = std::fs::read(bundle_dir.join(format!("{stem}.bake.yaml")))
            .map_err(|e| format!("bake --verify-dir: missing .bake.yaml for `{stem}`: {e}"))?;
        let actual_sha = sha256_hex(&manifest_bytes);
        if actual_sha != expected_sha {
            return Err(format!(
                "bake --verify-dir: `{stem}` manifest SHA-256 mismatch"
            ));
        }
        verify(&bundle_dir)?;
        count += 1;
    }
    if count == 0 {
        return Err("bake --verify-dir: refused empty INDEX.txt".to_string());
    }
    Ok(format!(
        "verified {count} bundles in {} (index_sha256={actual_idx})",
        out_dir.display()
    ))
}

/// Verifies `out_dir/INDEX.txt` and emits deterministic JSON bundle size telemetry.
pub fn stats_dir(out_dir: &Path) -> Result<String, String> {
    verify_dir(out_dir)?;
    let idx_path = out_dir.join("INDEX.txt");
    let text = std::fs::read_to_string(&idx_path)
        .map_err(|e| format!("bake --stats: cannot read {}: {e}", idx_path.display()))?;
    let (body, footer) = text
        .rsplit_once("index_sha256: ")
        .ok_or_else(|| "bake --stats: missing index_sha256 footer".to_string())?;
    let idx_sha = footer.trim();
    let (mut bundles, mut total_bytes, mut max_bytes) = (0usize, 0usize, 0usize);
    for line in body.lines() {
        let Some(stem) = line.split_whitespace().next() else {
            continue;
        };
        let wasm_path = out_dir.join(stem).join(format!("{stem}.wasm"));
        let sz = std::fs::metadata(&wasm_path)
            .map_err(|e| format!("bake --stats: missing {}: {e}", wasm_path.display()))?
            .len() as usize;
        bundles += 1;
        total_bytes += sz;
        if sz > max_bytes {
            max_bytes = sz;
        }
    }
    let all_sub_4kib = max_bytes < 4096;
    Ok(format!(
        "{{\"bundles\":{bundles},\"total_wasm_bytes\":{total_bytes},\"max_wasm_bytes\":{max_bytes},\"all_sub_4kib\":{all_sub_4kib},\"index_sha256\":\"{idx_sha}\"}}"
    ))
}
