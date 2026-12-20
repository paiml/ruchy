//! Thin native compiler driver (`ruchy build`) over `crate::rust::emit` / `emit_proven` and `rustc`.
//! Strictly capped at <= 300 LOC (Fable52 diet audit).
use std::path::{Path, PathBuf};
use std::process::Command;
const OK: u8 = 0;
const USAGE: u8 = 2;
const REJECTED: u8 = 1;
fn rustc_flags(size: bool, native: bool) -> Vec<&'static str> {
    let mut flags = if size {
        vec![
            "-C",
            "opt-level=z",
            "-C",
            "panic=abort",
            "-C",
            "lto=fat",
            "-C",
            "codegen-units=1",
            "-C",
            "strip=symbols",
        ]
    } else {
        vec!["-C", "opt-level=3"]
    };
    if native {
        flags.extend(["-C", "target-cpu=native"]);
    }
    flags
}
fn rustc_version() -> Result<String, String> {
    let out = Command::new("rustc")
        .arg("-V")
        .output()
        .map_err(|e| format!("build: cannot run `rustc -V`: {e}"))?;
    if !out.status.success() {
        return Err("build: `rustc -V` failed".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
fn default_out_path(file: &str) -> PathBuf {
    let p = Path::new(file);
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("ruchy_out");
    p.with_file_name(stem)
}
pub(crate) fn cli(args: &[String], help: &str) -> (Result<String, String>, u8) {
    let (mut prove, mut native, mut size, mut emit_asm, mut strict) =
        (false, false, false, false, false);
    let mut out_path: Option<PathBuf> = None;
    let mut file: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => return (Ok(help.to_string()), OK),
            "--prove" => prove = true,
            "--native" => native = true,
            "--size" => size = true,
            "--asm" => emit_asm = true,
            "--strict" => strict = true,
            "-o" | "--out" => {
                i += 1;
                let Some(p) = args.get(i) else {
                    return (Err("build: -o/--out requires a path\n".into()), USAGE);
                };
                out_path = Some(PathBuf::from(p));
            }
            other if !other.starts_with('-') && file.is_none() => file = Some(other.to_string()),
            other => {
                return (
                    Err(format!("build: unexpected argument `{other}`\n")),
                    USAGE,
                )
            }
        }
        i += 1;
    }
    let Some(file) = file else {
        return (Err(help.to_string()), USAGE);
    };
    let src = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(e) => return (Err(format!("build: read {file}: {e}\n")), REJECTED),
    };
    let parsed = if crate::yaml::names(&file) {
        crate::yaml::parse(&src)
    } else if crate::english::names(&file) {
        crate::english::parse(&src)
    } else {
        crate::parse::parse(&src)
    };
    let ast = match parsed {
        Ok(a) => a,
        Err(e) => return (Err(format!("build: parse {file}: {e}\n")), REJECTED),
    };
    let typed = match crate::check::check(&ast) {
        Ok(t) => t,
        Err(e) => return (Err(format!("build: check {file}: {e}\n")), REJECTED),
    };
    let module = crate::lower::lower(&typed);
    let (rs, proved_n, total_n) = if prove {
        let Some(lean) = std::env::var_os(crate::lean::LEAN_VAR) else {
            return (
                Err(format!(
                    "build: --prove requires {} pointing to Lean {}\n",
                    crate::lean::LEAN_VAR,
                    crate::vc::LEAN_VERSION
                )),
                REJECTED,
            );
        };
        let mut found = crate::oblige::all(&module, &[]);
        let lean_src = crate::vc::file(&module, &found);
        let printed = match crate::lean::check(&lean, &lean_src, crate::lean::BUDGET) {
            Ok(p) => p,
            Err(e) => return (Err(format!("build: lean check failed: {e}\n")), REJECTED),
        };
        if let Err(func) = crate::vc::mark(&module, &mut found, &printed) {
            return (
                Err(format!(
                    "build: `{func}` theorem mismatch; nothing proven\n"
                )),
                REJECTED,
            );
        }
        let pn = found
            .iter()
            .filter(|o| o.status == crate::oblige::Status::Proven)
            .count();
        if strict && pn < found.len() {
            return (
                Err(format!(
                    "build: --strict refused unproved obligations ({pn}/{})\n",
                    found.len()
                )),
                REJECTED,
            );
        }
        let tn = found.len();
        match crate::rust::emit_proven(&module, &file, &found) {
            Ok(code) => (code, pn, tn),
            Err(e) => return (Err(format!("build: transpile {file}: {e}\n")), REJECTED),
        }
    } else {
        let tn = crate::oblige::all(&module, &[]).len();
        match crate::rust::emit(&module, &file) {
            Ok(code) => (code, 0, tn),
            Err(e) => return (Err(format!("build: transpile {file}: {e}\n")), REJECTED),
        }
    };
    let rustc_ver = match rustc_version() {
        Ok(v) => v,
        Err(e) => return (Err(format!("{e}\n")), REJECTED),
    };
    let dest = out_path.unwrap_or_else(|| default_out_path(&file));
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let safe_stem: String = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("out")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let tmp_rs =
        std::env::temp_dir().join(format!("ruchy_build_{}_{safe_stem}.rs", std::process::id()));
    if let Err(e) = std::fs::write(&tmp_rs, rs.as_bytes()) {
        return (Err(format!("build: write temp rs: {e}\n")), REJECTED);
    }
    let flags = rustc_flags(size, native);
    let comp = Command::new("rustc")
        .args(&flags)
        .arg(&tmp_rs)
        .arg("-o")
        .arg(&dest)
        .output();
    let comp = match comp {
        Ok(o) => o,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_rs);
            return (Err(format!("build: invoke rustc: {e}\n")), REJECTED);
        }
    };
    if !comp.status.success() {
        let _ = std::fs::remove_file(&tmp_rs);
        return (
            Err(format!(
                "build: rustc failed:\n{}\n",
                String::from_utf8_lossy(&comp.stderr)
            )),
            REJECTED,
        );
    }
    let mut asm_note = String::new();
    if emit_asm {
        let asm_path = PathBuf::from(format!("{}.s", dest.display()));
        let asm_out = Command::new("rustc")
            .args(&flags)
            .arg("--emit=asm")
            .arg(&tmp_rs)
            .arg("-o")
            .arg(&asm_path)
            .output();
        match asm_out {
            Ok(o) if o.status.success() => {
                let asm_txt = std::fs::read_to_string(&asm_path).unwrap_or_default();
                let bounds_checks = asm_txt.matches("panic_bounds_check").count();
                asm_note = format!(
                    " asm={} panic_bounds_checks={bounds_checks}",
                    asm_path.display()
                );
            }
            Ok(o) => {
                let _ = std::fs::remove_file(&tmp_rs);
                return (
                    Err(format!(
                        "build: rustc --emit=asm failed:\n{}\n",
                        String::from_utf8_lossy(&o.stderr)
                    )),
                    REJECTED,
                );
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp_rs);
                return (
                    Err(format!("build: invoke rustc --emit=asm: {e}\n")),
                    REJECTED,
                );
            }
        }
    }
    let _ = std::fs::remove_file(&tmp_rs);
    let bytes = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    (
        Ok(format!(
            "built {} ({bytes} bytes, proved={proved_n}/{total_n}, flags=\"{}\", rustc=\"{rustc_ver}\"{asm_note})\n",
            dest.display(),
            flags.join(" ")
        )),
        OK,
    )
}
