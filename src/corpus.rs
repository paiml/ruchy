//! Track 2 Verified Corpus Export (`ruchy corpus export --format aprtok-jsonl`).
//!
//! Deterministically packages verified `examples/yaml/` programs & ML kernels
//! (plus optional `--include-dir <label>=<dir>` sources such as `rosetta-ruchy`
//! and `ruchy-book`) into `corpus.aprtok.jsonl` + `aprtok.manifest.json` with
//! FIPS SHA-256 digests (`crate::lean::sha256`). Std-only Rust, zero `unsafe`.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// Summary of an exported `aprtok-jsonl` corpus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportReceipt {
    pub record_count: usize,
    pub total_bytes: u64,
    pub corpus_sha256: String,
    pub manifest_sha256: String,
    pub sources: Vec<(String, usize)>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = crate::lean::sha256(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn skin_for_path(p: &Path) -> Option<&'static str> {
    match p.extension().and_then(|e| e.to_str()) {
        Some("yaml" | "yml") => Some("yaml"),
        Some("ruchy") => Some("ruchy"),
        Some("en") => Some("en"),
        _ => None,
    }
}

fn is_ignored_dir(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.starts_with('.') || name == "target" || name == "node_modules"
}

fn collect_files(root: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", root.display()))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() && !is_ignored_dir(&path) {
            collect_files(&path, out)?;
        } else if meta.is_file() && skin_for_path(&path).is_some() {
            out.push(path);
        }
    }
    Ok(())
}

fn license_for_source(label: &str, root: &Path) -> &'static str {
    let is_builtin_examples = root == Path::new("examples") || root == Path::new("examples/yaml");
    if label == "examples-yaml" && is_builtin_examples && root.is_relative() {
        "Apache-2.0"
    } else {
        "unknown"
    }
}

fn validate_non_symlink_dir(label: &str, root: &Path) -> Result<(), String> {
    if root.as_os_str().is_empty() {
        return Err(format!(
            "corpus export: source '{label}' path must not be empty"
        ));
    }
    let mut prefix = PathBuf::new();
    for comp in root.components() {
        match comp {
            std::path::Component::CurDir => continue,
            other => prefix.push(other.as_os_str()),
        }
        let meta = fs::symlink_metadata(&prefix)
            .map_err(|_| format!("corpus export: missing directory {}", root.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "corpus export: source '{}' must not traverse symlink: {}",
                label,
                prefix.display()
            ));
        }
    }
    let check_path = if prefix.as_os_str().is_empty() {
        Path::new(".")
    } else {
        prefix.as_path()
    };
    let meta = fs::symlink_metadata(check_path)
        .map_err(|_| format!("corpus export: missing directory {}", root.display()))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!(
            "corpus export: source '{}' must be a non-symlink directory: {}",
            label,
            root.display()
        ));
    }
    Ok(())
}

fn validate_sources(sources: &[(String, PathBuf)]) -> Result<(), String> {
    if sources.is_empty() {
        return Err("corpus export: anti-vacuity: no source directories given".to_string());
    }
    let mut seen_labels = BTreeSet::new();
    for (label, root) in sources {
        if label.trim().is_empty() {
            return Err("corpus export: source label must not be empty".to_string());
        }
        if !seen_labels.insert(label.as_str()) {
            return Err(format!("corpus export: duplicate source label '{label}'"));
        }
        validate_non_symlink_dir(label, root)?;
    }
    Ok(())
}

fn export_source_records(
    label: &str,
    root: &Path,
    license: &str,
    jsonl: &mut String,
) -> Result<(usize, u64), String> {
    let mut files = Vec::new();
    collect_files(root, &mut files)?;
    files.sort();

    let mut src_count = 0usize;
    let mut src_bytes = 0u64;
    for file in files {
        let content = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        if content.trim().is_empty() {
            continue;
        }
        let rel = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let skin = skin_for_path(&file).unwrap_or("ruchy");
        let bytes = content.len() as u64;
        let lines = content.lines().count();
        let src_hash = sha256_hex(content.as_bytes());
        let id = format!("{label}:{rel}");

        let _ = writeln!(
            jsonl,
            "{{\"id\":{},\"source_name\":{},\"skin\":{},\"rel_path\":{},\"license\":{},\"source_sha256\":{},\"bytes\":{},\"lines\":{},\"source\":{}}}",
            json_escape(&id),
            json_escape(label),
            json_escape(skin),
            json_escape(&rel),
            json_escape(license),
            json_escape(&src_hash),
            bytes,
            lines,
            json_escape(&content),
        );
        src_count += 1;
        src_bytes += bytes;
    }
    if src_count == 0 {
        return Err(format!(
            "corpus export: anti-vacuity: 0 records found in source '{label}' ({})",
            root.display()
        ));
    }
    Ok((src_count, src_bytes))
}

fn build_manifest(
    manifest_license: &str,
    corpus_sha256: &str,
    record_count: usize,
    total_bytes: u64,
    per_source: &[(String, usize)],
) -> String {
    let mut manifest = String::new();
    let _ = writeln!(manifest, "{{");
    let _ = writeln!(manifest, "  \"schema\": \"aprtok-manifest/v1\",");
    let _ = writeln!(manifest, "  \"format\": \"aprtok-jsonl\",");
    let _ = writeln!(manifest, "  \"license\": \"{manifest_license}\",");
    let _ = writeln!(manifest, "  \"digest_algo\": \"sha256\",");
    let _ = writeln!(manifest, "  \"corpus_file\": \"corpus.aprtok.jsonl\",");
    let _ = writeln!(manifest, "  \"corpus_sha256\": \"{corpus_sha256}\",");
    let _ = writeln!(manifest, "  \"record_count\": {record_count},");
    let _ = writeln!(manifest, "  \"total_bytes\": {total_bytes},");
    let _ = writeln!(manifest, "  \"sources\": [");
    for (i, (label, cnt)) in per_source.iter().enumerate() {
        let comma = if i + 1 < per_source.len() { "," } else { "" };
        let _ = writeln!(
            manifest,
            "    {{\"name\": {}, \"records\": {}}}{comma}",
            json_escape(label),
            cnt
        );
    }
    let _ = writeln!(manifest, "  ]");
    let _ = writeln!(manifest, "}}");
    manifest
}

/// Export one or more `(label, root_dir)` corpus directories into `out_dir`:
///   - `<out_dir>/corpus.aprtok.jsonl`
///   - `<out_dir>/aprtok.manifest.json`
pub fn export_aprtok(
    sources: &[(String, PathBuf)],
    out_dir: &Path,
) -> Result<ExportReceipt, String> {
    validate_sources(sources)?;
    fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;

    let mut jsonl = String::new();
    let mut record_count = 0usize;
    let mut total_bytes = 0u64;
    let mut per_source = Vec::new();
    let mut all_apache = true;
    let mut all_unknown = true;

    for (label, root) in sources {
        let license = license_for_source(label, root);
        if license != "Apache-2.0" {
            all_apache = false;
        }
        if license != "unknown" {
            all_unknown = false;
        }
        let (src_count, src_bytes) = export_source_records(label, root, license, &mut jsonl)?;
        record_count += src_count;
        total_bytes += src_bytes;
        per_source.push((label.clone(), src_count));
    }

    let corpus_path = out_dir.join("corpus.aprtok.jsonl");
    fs::write(&corpus_path, jsonl.as_bytes())
        .map_err(|e| format!("{}: {e}", corpus_path.display()))?;
    let corpus_sha256 = sha256_hex(jsonl.as_bytes());

    let manifest_license = if all_apache {
        "Apache-2.0"
    } else if all_unknown {
        "unknown"
    } else {
        "mixed"
    };
    let manifest = build_manifest(
        manifest_license,
        &corpus_sha256,
        record_count,
        total_bytes,
        &per_source,
    );

    let manifest_path = out_dir.join("aprtok.manifest.json");
    fs::write(&manifest_path, manifest.as_bytes())
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let manifest_sha256 = sha256_hex(manifest.as_bytes());

    Ok(ExportReceipt {
        record_count,
        total_bytes,
        corpus_sha256,
        manifest_sha256,
        sources: per_source,
    })
}

fn parse_include_dir(spec: &str) -> Result<(String, PathBuf), String> {
    let Some((label, path)) = spec.split_once('=') else {
        return Err(format!(
            "corpus export: --include-dir expects <label>=<dir>, got '{spec}'\n"
        ));
    };
    if label.trim().is_empty() || path.trim().is_empty() {
        return Err(format!(
            "corpus export: --include-dir requires non-empty <label>=<dir>, got '{spec}'\n"
        ));
    }
    Ok((label.to_string(), PathBuf::from(path)))
}

fn parse_export_args(
    tail: &[String],
    help: &str,
) -> Result<(PathBuf, Vec<(String, PathBuf)>), String> {
    let mut format = String::from("aprtok-jsonl");
    let mut out_dir: Option<PathBuf> = None;
    let mut primary_src = PathBuf::from("examples/yaml");
    let mut extra: Vec<(String, PathBuf)> = Vec::new();

    let mut i = 1;
    while i < tail.len() {
        let flag = tail[i].as_str();
        let next = tail.get(i + 1);
        match (flag, next) {
            ("--format", Some(val)) => format = val.clone(),
            ("--out", Some(val)) => out_dir = Some(PathBuf::from(val)),
            ("--src", Some(val)) => primary_src = PathBuf::from(val),
            ("--include-dir", Some(val)) => extra.push(parse_include_dir(val)?),
            _ => {
                return Err(format!(
                    "corpus export: unknown arg '{flag}'\nusage: {help}"
                ));
            }
        }
        i += 2;
    }

    if format != "aprtok-jsonl" {
        return Err(format!(
            "corpus export: unsupported --format '{format}' (expected aprtok-jsonl)\n"
        ));
    }
    let out_dir = out_dir.ok_or_else(|| "corpus export: --out <dir> is required\n".to_string())?;
    let mut sources = vec![("examples-yaml".to_string(), primary_src)];
    sources.extend(extra);
    Ok((out_dir, sources))
}

/// CLI handler: `ruchy corpus export --format aprtok-jsonl --out <dir> [--src <dir>] [--include-dir <label>=<dir> ...]`
pub fn cli(tail: &[String], help: &str) -> (Result<String, String>, u8) {
    if tail.is_empty() || tail[0] != "export" {
        return (Err(format!("usage: {help}")), 2);
    }
    let (out_dir, sources) = match parse_export_args(tail, help) {
        Ok(parsed) => parsed,
        Err(msg) => return (Err(msg), 2),
    };
    match export_aprtok(&sources, &out_dir) {
        Ok(r) => (
            Ok(format!(
                "EXPORTED records={} bytes={} corpus_sha256={} manifest_sha256={} out={}\n",
                r.record_count,
                r.total_bytes,
                r.corpus_sha256,
                r.manifest_sha256,
                out_dir.display()
            )),
            0,
        ),
        Err(e) => (Err(format!("{e}\n")), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_export_and_anti_vacuity() {
        let base = std::env::temp_dir().join(format!("ruchy-corpus-test-{}", std::process::id()));
        let empty_dir = base.join("empty");
        let src_dir = base.join("src");
        let out1 = base.join("out1");
        let out2 = base.join("out2");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&empty_dir).expect("mkdir empty");
        fs::create_dir_all(&src_dir).expect("mkdir src");

        // Anti-vacuity: empty dir fails
        assert!(export_aprtok(&[("e".to_string(), empty_dir.clone())], &out1).is_err());

        fs::write(src_dir.join("a.yaml"), "name: a\nval: \"hello\\nworld\"\n").expect("write a");
        fs::write(src_dir.join("b.ruchy"), "def f(x: Int) -> Int = x + 1\n").expect("write b");

        let r1 = export_aprtok(&[("demo".to_string(), src_dir.clone())], &out1).expect("exp1");
        let r2 = export_aprtok(&[("demo".to_string(), src_dir.clone())], &out2).expect("exp2");
        assert_eq!(r1.record_count, 2);
        assert_eq!(r1.corpus_sha256, r2.corpus_sha256);
        assert_eq!(r1.manifest_sha256, r2.manifest_sha256);

        // External dirs must not be hardcoded as Apache-2.0 (including in manifest)
        let jsonl = fs::read_to_string(out1.join("corpus.aprtok.jsonl")).expect("read jsonl");
        assert!(jsonl.contains("\"license\":\"unknown\""));
        let manifest =
            fs::read_to_string(out1.join("aprtok.manifest.json")).expect("read manifest");
        assert!(manifest.contains("\"license\": \"unknown\""));

        // External --src or traversal path must get "unknown", not "Apache-2.0"
        assert_eq!(license_for_source("examples-yaml", &src_dir), "unknown");
        assert_eq!(
            license_for_source("examples-yaml", Path::new("examples/../../outside")),
            "unknown"
        );
        assert_eq!(
            license_for_source("examples-yaml", Path::new("examples/yaml")),
            "Apache-2.0"
        );

        // Duplicate label, empty label, and empty extra include-dir must fail
        assert!(export_aprtok(
            &[
                ("demo".to_string(), src_dir.clone()),
                ("demo".to_string(), src_dir.clone())
            ],
            &out1
        )
        .is_err());
        assert!(export_aprtok(&[("".to_string(), src_dir.clone())], &out1).is_err());
        assert!(export_aprtok(
            &[
                ("demo".to_string(), src_dir.clone()),
                ("empty".to_string(), empty_dir)
            ],
            &out1
        )
        .is_err());

        let _ = fs::remove_dir_all(&base);
    }
}
