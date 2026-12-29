//! Track 2 Verified Corpus Export (`ruchy corpus export --format aprtok-jsonl`).
//!
//! Deterministically packages verified `examples/yaml/` programs & ML kernels
//! (plus optional `--include-dir <label>=<dir>` sources such as `rosetta-ruchy`
//! and `ruchy-book`) into `corpus.aprtok.jsonl` + `aprtok.manifest.json` with
//! FIPS SHA-256 digests (`crate::lean::sha256`). Std-only Rust, zero `unsafe`.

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

fn collect_files(root: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", root.display()))?;
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.') || name == "target" || name == "node_modules" {
                continue;
            }
            collect_files(&path, out)?;
        } else if skin_for_path(&path).is_some() {
            out.push(path);
        }
    }
    Ok(())
}

/// Export one or more `(label, root_dir)` corpus directories into `out_dir`:
///   - `<out_dir>/corpus.aprtok.jsonl`
///   - `<out_dir>/aprtok.manifest.json`
pub fn export_aprtok(
    sources: &[(String, PathBuf)],
    out_dir: &Path,
) -> Result<ExportReceipt, String> {
    if sources.is_empty() {
        return Err("corpus export: anti-vacuity: no source directories given".to_string());
    }
    fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;

    let mut jsonl = String::new();
    let mut record_count = 0usize;
    let mut total_bytes = 0u64;
    let mut per_source = Vec::new();

    for (label, root) in sources {
        if !root.is_dir() {
            return Err(format!(
                "corpus export: missing directory {}",
                root.display()
            ));
        }
        let mut files = Vec::new();
        collect_files(root, &mut files)?;
        files.sort();

        let mut src_count = 0usize;
        for file in files {
            let content =
                fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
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
                "{{\"id\":{},\"source_name\":{},\"skin\":{},\"rel_path\":{},\"license\":\"Apache-2.0\",\"source_sha256\":{},\"bytes\":{},\"lines\":{},\"source\":{}}}",
                json_escape(&id),
                json_escape(label),
                json_escape(skin),
                json_escape(&rel),
                json_escape(&src_hash),
                bytes,
                lines,
                json_escape(&content),
            );
            record_count += 1;
            src_count += 1;
            total_bytes += bytes;
        }
        per_source.push((label.clone(), src_count));
    }

    if record_count == 0 {
        return Err("corpus export: anti-vacuity: 0 records found across all sources".to_string());
    }

    let corpus_path = out_dir.join("corpus.aprtok.jsonl");
    fs::write(&corpus_path, jsonl.as_bytes())
        .map_err(|e| format!("{}: {e}", corpus_path.display()))?;
    let corpus_sha256 = sha256_hex(jsonl.as_bytes());

    let mut manifest = String::new();
    let _ = writeln!(manifest, "{{");
    let _ = writeln!(manifest, "  \"schema\": \"aprtok-manifest/v1\",");
    let _ = writeln!(manifest, "  \"format\": \"aprtok-jsonl\",");
    let _ = writeln!(manifest, "  \"license\": \"Apache-2.0\",");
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

/// CLI handler: `ruchy corpus export --format aprtok-jsonl --out <dir> [--src <dir>] [--include-dir <label>=<dir> ...]`
pub fn cli(tail: &[String], help: &str) -> (Result<String, String>, u8) {
    if tail.is_empty() || tail[0] != "export" {
        return (Err(format!("usage: {help}")), 2);
    }
    let mut format = String::from("aprtok-jsonl");
    let mut out_dir: Option<PathBuf> = None;
    let mut primary_src = PathBuf::from("examples/yaml");
    let mut extra: Vec<(String, PathBuf)> = Vec::new();

    let mut i = 1;
    while i < tail.len() {
        match tail[i].as_str() {
            "--format" if i + 1 < tail.len() => {
                format = tail[i + 1].clone();
                i += 2;
            }
            "--out" if i + 1 < tail.len() => {
                out_dir = Some(PathBuf::from(&tail[i + 1]));
                i += 2;
            }
            "--src" if i + 1 < tail.len() => {
                primary_src = PathBuf::from(&tail[i + 1]);
                i += 2;
            }
            "--include-dir" if i + 1 < tail.len() => {
                let spec = &tail[i + 1];
                let Some((label, path)) = spec.split_once('=') else {
                    return (
                        Err(format!(
                            "corpus export: --include-dir expects <label>=<dir>, got '{spec}'\n"
                        )),
                        2,
                    );
                };
                extra.push((label.to_string(), PathBuf::from(path)));
                i += 2;
            }
            other => {
                return (
                    Err(format!(
                        "corpus export: unknown arg '{other}'\nusage: {help}"
                    )),
                    2,
                );
            }
        }
    }

    if format != "aprtok-jsonl" {
        return (
            Err(format!(
                "corpus export: unsupported --format '{format}' (expected aprtok-jsonl)\n"
            )),
            2,
        );
    }
    let Some(out_dir) = out_dir else {
        return (
            Err("corpus export: --out <dir> is required\n".to_string()),
            2,
        );
    };

    let mut sources = vec![("examples-yaml".to_string(), primary_src)];
    sources.extend(extra);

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
        let r2 = export_aprtok(&[("demo".to_string(), src_dir)], &out2).expect("exp2");
        assert_eq!(r1.record_count, 2);
        assert_eq!(r1.corpus_sha256, r2.corpus_sha256);
        assert_eq!(r1.manifest_sha256, r2.manifest_sha256);
        let _ = fs::remove_dir_all(&base);
    }
}
