//! Thin native compiler driver (`ruchy build`) over `crate::rust::emit` / `emit_proven` and `rustc`.
//! Strictly capped at <= 300 LOC (Fable52 diet audit).
use std::path::{Path, PathBuf};
use std::process::Command;

fn rej(msg: String) -> (String, u8) {
    (msg, 1)
}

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

fn rustc_version() -> Result<String, (String, u8)> {
    let out = Command::new("rustc")
        .arg("-V")
        .output()
        .map_err(|e| rej(format!("build: cannot run `rustc -V`: {e}\n")))?;
    if !out.status.success() {
        return Err(rej("build: `rustc -V` failed\n".into()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub(crate) fn cli(args: &[String], help: &str) -> (Result<String, String>, u8) {
    match cli_inner(args, help) {
        Ok(s) => (Ok(s), 0),
        Err((e, c)) => (Err(e), c),
    }
}

fn cli_inner(args: &[String], help: &str) -> Result<String, (String, u8)> {
    let (mut prove, mut native, mut size, mut emit_asm, mut strict) =
        (false, false, false, false, false);
    let (mut out_path, mut file, mut i) = (None::<PathBuf>, None::<String>, 0usize);
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => return Ok(help.to_string()),
            "--prove" => prove = true,
            "--native" => native = true,
            "--size" => size = true,
            "--asm" => emit_asm = true,
            "--strict" => strict = true,
            "-o" | "--out" => {
                i += 1;
                let p = args
                    .get(i)
                    .ok_or_else(|| ("build: -o/--out requires a path\n".into(), 2))?;
                out_path = Some(PathBuf::from(p));
            }
            other if !other.starts_with('-') && file.is_none() => file = Some(other.to_string()),
            other => return Err((format!("build: unexpected argument `{other}`\n"), 2)),
        }
        i += 1;
    }
    let file = file.ok_or_else(|| (help.to_string(), 2))?;
    let src =
        std::fs::read_to_string(&file).map_err(|e| rej(format!("build: read {file}: {e}\n")))?;
    let parsed = if crate::yaml::names(&file) {
        crate::yaml::parse(&src)
    } else if crate::english::names(&file) {
        crate::english::parse(&src)
    } else {
        crate::parse::parse(&src)
    };
    let ast = parsed.map_err(|e| rej(format!("build: parse {file}: {e}\n")))?;
    let typed =
        crate::check::check(&ast).map_err(|e| rej(format!("build: check {file}: {e}\n")))?;
    let module = crate::lower::lower(&typed);
    let (rs, proved_n, total_n) = if prove {
        let lean = std::env::var_os(crate::lean::LEAN_VAR).ok_or_else(|| {
            rej(format!(
                "build: --prove requires {} pointing to Lean {}\n",
                crate::lean::LEAN_VAR,
                crate::vc::LEAN_VERSION
            ))
        })?;
        let mut found = crate::oblige::all(&module, &[]);
        let lean_src = crate::vc::file(&module, &found);
        let printed = crate::lean::check(&lean, &lean_src, crate::lean::BUDGET)
            .map_err(|e| rej(format!("build: lean check failed: {e}\n")))?;
        crate::vc::mark(&module, &mut found, &printed)
            .map_err(|f| rej(format!("build: `{f}` theorem mismatch; nothing proven\n")))?;
        let pn = found
            .iter()
            .filter(|o| o.status == crate::oblige::Status::Proven)
            .count();
        if strict && pn < found.len() {
            return Err(rej(format!(
                "build: --strict refused unproved obligations ({pn}/{})\n",
                found.len()
            )));
        }
        let code = crate::rust::emit_proven(&module, &file, &found)
            .map_err(|e| rej(format!("build: transpile {file}: {e}\n")))?;
        (code, pn, found.len())
    } else {
        let tn = crate::oblige::all(&module, &[]).len();
        let code = crate::rust::emit(&module, &file)
            .map_err(|e| rej(format!("build: transpile {file}: {e}\n")))?;
        (code, 0, tn)
    };
    let rustc_ver = rustc_version()?;
    let dest = out_path.unwrap_or_else(|| {
        let p = Path::new(&file);
        p.with_file_name(
            p.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("ruchy_out"),
        )
    });
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent);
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
    std::fs::write(&tmp_rs, rs.as_bytes())
        .map_err(|e| rej(format!("build: write temp rs: {e}\n")))?;
    let flags = rustc_flags(size, native);
    let comp = Command::new("rustc")
        .args(&flags)
        .arg(&tmp_rs)
        .arg("-o")
        .arg(&dest)
        .output()
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp_rs);
            rej(format!("build: invoke rustc: {e}\n"))
        })?;
    if !comp.status.success() {
        let _ = std::fs::remove_file(&tmp_rs);
        return Err(rej(format!(
            "build: rustc failed:\n{}\n",
            String::from_utf8_lossy(&comp.stderr)
        )));
    }
    let mut asm_note = String::new();
    if emit_asm {
        let asm_path = PathBuf::from(format!("{}.s", dest.display()));
        let ao = Command::new("rustc")
            .args(&flags)
            .arg("--emit=asm")
            .arg(&tmp_rs)
            .arg("-o")
            .arg(&asm_path)
            .output()
            .map_err(|e| {
                let _ = std::fs::remove_file(&tmp_rs);
                rej(format!("build: invoke rustc --emit=asm: {e}\n"))
            })?;
        if !ao.status.success() {
            let _ = std::fs::remove_file(&tmp_rs);
            return Err(rej(format!(
                "build: rustc --emit=asm failed:\n{}\n",
                String::from_utf8_lossy(&ao.stderr)
            )));
        }
        let bc = std::fs::read_to_string(&asm_path)
            .unwrap_or_default()
            .matches("panic_bounds_check")
            .count();
        asm_note = format!(" asm={} panic_bounds_checks={bc}", asm_path.display());
    }
    let _ = std::fs::remove_file(&tmp_rs);
    let bytes = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    Ok(format!("built {} ({bytes} bytes, proved={proved_n}/{total_n}, flags=\"{}\", rustc=\"{rustc_ver}\"{asm_note})\n", dest.display(), flags.join(" ")))
}
