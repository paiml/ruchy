//! Thin native compiler driver (`ruchy build`) over `crate::rust::emit` / `emit_proven` and `rustc`.
//! Enforces `module.verify()`, `sites::check`, `oblige::secret`, and uncached Lean 4.15.0 proofs.
use std::path::{Path, PathBuf};
use std::process::Command;
fn rej(msg: String) -> (String, u8) {
    (msg, 1)
}
fn rustc_flags(size: bool, native: bool) -> Vec<&'static str> {
    let mut f = if size {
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
        f.push("-C");
        f.push("target-cpu=native");
    }
    f
}
fn run_rustc(
    flags: &[&str],
    extra: Option<&str>,
    src: &Path,
    out: &Path,
    tmp: &Path,
) -> Result<(), (String, u8)> {
    let mut cmd = Command::new("rustc");
    cmd.args(flags);
    if let Some(x) = extra {
        cmd.arg(x);
    }
    let r = cmd.arg(src).arg("-o").arg(out).output().map_err(|e| {
        let _ = std::fs::remove_dir_all(tmp);
        rej(format!("build: invoke rustc: {e}\n"))
    })?;
    if !r.status.success() {
        let _ = std::fs::remove_dir_all(tmp);
        return Err(rej(format!(
            "build: rustc failed:\n{}\n",
            String::from_utf8_lossy(&r.stderr)
        )));
    }
    Ok(())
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
    let (mut schedule, mut policy_path) = (None::<crate::rust::RustSchedule>, None::<String>);
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => return Ok(help.to_string()),
            "--prove" => prove = true,
            "--native" => native = true,
            "--size" => size = true,
            "--asm" => emit_asm = true,
            "--strict" => strict = true,
            "--schedule" => {
                i += 1;
                let s = args
                    .get(i)
                    .ok_or_else(|| ("build: --schedule requires s0|s1|s2|s3\n".into(), 2))?;
                schedule = Some(crate::rust::RustSchedule::parse(s).ok_or_else(|| {
                    (
                        format!("build: invalid --schedule `{s}` (expected s0|s1|s2|s3)\n"),
                        2,
                    )
                })?);
            }
            "--policy" => {
                i += 1;
                policy_path = Some(
                    args.get(i)
                        .ok_or_else(|| ("build: --policy requires an .apr path\n".into(), 2))?
                        .clone(),
                );
            }
            "-o" | "--out" => {
                i += 1;
                out_path =
                    Some(PathBuf::from(args.get(i).ok_or_else(|| {
                        ("build: -o/--out requires a path\n".into(), 2)
                    })?));
            }
            other if !other.starts_with('-') && file.is_none() => file = Some(other.to_string()),
            other => return Err((format!("build: unexpected argument `{other}`\n"), 2)),
        }
        i += 1;
    }
    if strict && !prove {
        return Err(("build: --strict requires --prove\n".into(), 2));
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
    module
        .verify()
        .map_err(|e| rej(format!("build: verify {file}: {e}\n")))?;
    let fell = crate::total::fallback_names(&typed);
    let mut found = crate::oblige::all(&module, &fell);
    crate::sites::check(&module.dump(), &found)
        .map_err(|e| rej(format!("build: sites {file}: {e}\n")))?;
    let chosen_schedule = if let Some(s) = schedule {
        s
    } else if let Some(ref ppath) = policy_path {
        let txt = std::fs::read_to_string(ppath)
            .map_err(|e| rej(format!("build: read policy {ppath}: {e}\n")))?;
        let (pol, _) = crate::policy::AprPolicy::from_apr_text(&txt)
            .map_err(|e| rej(format!("build: parse policy {ppath}: {e}\n")))?;
        crate::policy::select_rust_schedule(&pol, &module)
    } else if prove {
        crate::rust::RustSchedule::SliceWrapping
    } else {
        crate::rust::RustSchedule::SliceChecked
    };
    let (rs, proved_n, total_n) = if prove {
        let lean = std::env::var_os(crate::lean::LEAN_VAR).ok_or_else(|| {
            rej(format!(
                "build: --prove requires {} pointing to Lean {}\n",
                crate::lean::LEAN_VAR,
                crate::vc::LEAN_VERSION
            ))
        })?;
        let printed = crate::lean::check_uncached(
            &lean,
            &crate::vc::file(&module, &found),
            crate::lean::BUDGET,
        )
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
        crate::oblige::secret(&module, &found).map_err(|e| rej(format!("build: {file}:{e}\n")))?;
        (
            crate::rust::emit_proven_with_schedule(&module, &file, &found, chosen_schedule)
                .map_err(|e| rej(format!("build: transpile {file}: {e}\n")))?,
            pn,
            found.len(),
        )
    } else {
        crate::oblige::secret(&module, &found).map_err(|e| rej(format!("build: {file}:{e}\n")))?;
        (
            crate::rust::emit_with_schedule(&module, &file, chosen_schedule)
                .map_err(|e| rej(format!("build: transpile {file}: {e}\n")))?,
            0,
            found.len(),
        )
    };
    let rv = Command::new("rustc")
        .arg("-V")
        .output()
        .map_err(|e| rej(format!("build: cannot run `rustc -V`: {e}\n")))?;
    if !rv.status.success() {
        return Err(rej("build: `rustc -V` failed\n".into()));
    }
    let rustc_ver = String::from_utf8_lossy(&rv.stdout).trim().to_string();
    let dest = out_path.unwrap_or_else(|| {
        Path::new(&file).with_file_name(
            Path::new(&file)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("ruchy_out"),
        )
    });
    if let Some(p) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(p)
            .map_err(|e| rej(format!("build: mkdir {}: {e}\n", p.display())))?;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let tmp = std::env::temp_dir().join(format!("ruchy-build-{}-{nanos}", std::process::id()));
    std::fs::create_dir(&tmp).map_err(|e| rej(format!("build: mkdir {}: {e}\n", tmp.display())))?;
    let tmp_rs = tmp.join("main.rs");
    std::fs::write(&tmp_rs, rs.as_bytes()).map_err(|e| {
        let _ = std::fs::remove_dir_all(&tmp);
        rej(format!("build: write temp rs: {e}\n"))
    })?;
    let flags = rustc_flags(size, native);
    run_rustc(&flags, None, &tmp_rs, &dest, &tmp)?;
    let mut asm_note = String::new();
    if emit_asm {
        let asm_path = PathBuf::from(format!("{}.s", dest.display()));
        run_rustc(&flags, Some("--emit=asm"), &tmp_rs, &asm_path, &tmp)?;
        let asm_txt = std::fs::read_to_string(&asm_path).map_err(|e| {
            let _ = std::fs::remove_dir_all(&tmp);
            rej(format!("build: read asm {}: {e}\n", asm_path.display()))
        })?;
        asm_note = format!(
            " asm={} panic_bounds_checks={}",
            asm_path.display(),
            asm_txt.matches("panic_bounds_check").count()
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
    let bytes = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    Ok(format!("built {} ({bytes} bytes, proved={proved_n}/{total_n}, schedule={}, flags=\"{}\", rustc=\"{rustc_ver}\"{asm_note})\n", dest.display(), chosen_schedule.as_str(), flags.join(" ")))
}
