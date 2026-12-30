//! Thin native compiler driver (`ruchy build`) over `crate::rust::emit` / `emit_proven` and `rustc`.
//! Enforces `module.verify()`, `sites::check`, `oblige::secret`, and uncached Lean proofs.
use std::path::{Path, PathBuf};
use std::process::Command;
fn rej(msg: String) -> (String, u8) {
    (msg, 1)
}
/// `build: <step> <file>: <the error>`, with the exit code of a rejection.
fn cannot<'a, E: std::fmt::Display>(
    step: &'a str,
    file: &'a str,
) -> impl FnOnce(E) -> (String, u8) + 'a {
    move |e| match file {
        "" => rej(format!("build: {step}: {e}\n")),
        _ => rej(format!("build: {step} {file}: {e}\n")),
    }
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

pub(crate) fn cli(
    args: &[String],
    help: &str,
    cli_proofs: Option<&str>,
) -> (Result<String, String>, u8) {
    match cli_inner(args, help, cli_proofs) {
        Ok(s) => (Ok(s), 0),
        Err((e, c)) => (Err(e), c),
    }
}

fn emit_for_build(
    module: &crate::ir::Module,
    file: &str,
    found: &mut [crate::oblige::Obligation],
    prove: bool,
    strict: bool,
    proofs_path: Option<&str>,
    schedule: crate::rust::RustSchedule,
) -> Result<(String, usize, usize), (String, u8)> {
    if !prove {
        crate::oblige::secret(module, found).map_err(|e| rej(format!("build: {file}:{e}\n")))?;
        let rs = crate::rust::emit_with_schedule(module, file, schedule)
            .map_err(cannot("transpile", file))?;
        return Ok((rs, 0, found.len()));
    }
    let lean = std::env::var_os(crate::lean::LEAN_VAR).ok_or_else(|| {
        rej(format!(
            "build: --prove requires {} pointing to Lean {}\n",
            crate::lean::LEAN_VAR,
            crate::vc::LEAN_VERSION
        ))
    })?;
    let user = proofs_path
        .map(crate::vc_user::UserProofs::from_file)
        .transpose()
        .map_err(cannot("proofs", ""))?;
    let lean_text = match user.as_ref() {
        Some(u) => crate::vc_user::file_with_proofs(module, found, u),
        None => crate::vc::file(module, found),
    };
    let printed = crate::lean::check_uncached(&lean, &lean_text, crate::lean::BUDGET)
        .map_err(cannot("lean check failed", ""))?;
    crate::vc::mark(module, found, &printed)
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
    crate::oblige::secret(module, found).map_err(|e| rej(format!("build: {file}:{e}\n")))?;
    let rs = crate::rust::emit_proven_with_schedule(module, file, found, schedule)
        .map_err(cannot("transpile", file))?;
    Ok((rs, pn, found.len()))
}

fn select_schedule(
    schedule: Option<crate::rust::RustSchedule>,
    policy_path: Option<&str>,
    prove: bool,
    module: &crate::ir::Module,
) -> Result<crate::rust::RustSchedule, (String, u8)> {
    if let Some(s) = schedule {
        return Ok(s);
    }
    if let Some(ppath) = policy_path {
        let txt = std::fs::read_to_string(ppath).map_err(cannot("read policy", ppath))?;
        let (pol, _) =
            crate::policy::AprPolicy::from_apr_text(&txt).map_err(cannot("parse policy", ppath))?;
        return Ok(crate::policy::select_rust_schedule(&pol, module));
    }
    Ok(if prove {
        crate::rust::RustSchedule::SliceWrapping
    } else {
        crate::rust::RustSchedule::SliceChecked
    })
}

fn parse_source(file: &str, src: &str) -> Result<crate::ast::Program, crate::Error> {
    if crate::yaml::names(file) {
        crate::yaml::parse(src)
    } else if crate::english::names(file) {
        crate::english::parse(src)
    } else {
        crate::parse::parse(src)
    }
}

fn validate_build_flags(prove: bool, strict: bool, has_proofs: bool) -> Result<(), (String, u8)> {
    if strict && !prove {
        return Err(("build: --strict requires --prove\n".into(), 2));
    }
    if has_proofs && !prove {
        return Err(("build: --proofs requires --prove\n".into(), 2));
    }
    Ok(())
}

fn cli_inner(
    args: &[String],
    help: &str,
    cli_proofs: Option<&str>,
) -> Result<String, (String, u8)> {
    let (mut prove, mut native, mut size, mut emit_asm, mut strict) =
        (false, false, false, false, false);
    let (mut out_path, mut file, mut i) = (None::<PathBuf>, None::<String>, 0usize);
    let (mut schedule, mut policy_path, mut proofs_path) = (
        None::<crate::rust::RustSchedule>,
        None::<String>,
        cli_proofs.map(str::to_string),
    );
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => return Ok(help.to_string()),
            "--prove" => prove = true,
            "--native" => native = true,
            "--size" => size = true,
            "--asm" => emit_asm = true,
            "--strict" => strict = true,
            "--proofs" => {
                i += 1;
                proofs_path = Some(
                    args.get(i)
                        .ok_or_else(|| ("build: --proofs requires a .lean path\n".into(), 2))?
                        .clone(),
                );
            }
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
    validate_build_flags(prove, strict, proofs_path.is_some())?;
    let file = file.ok_or_else(|| (help.to_string(), 2))?;
    let src = std::fs::read_to_string(&file).map_err(cannot("read", &file))?;
    let ast = parse_source(&file, &src).map_err(cannot("parse", &file))?;
    let typed = crate::check::check(&ast).map_err(cannot("check", &file))?;
    let module = crate::lower::lower(&typed);
    module.verify().map_err(cannot("verify", &file))?;
    let fell = crate::total::fallback_names(&typed);
    let mut found = crate::oblige::all(&module, &fell);
    crate::sites::check(&module.dump(), &found).map_err(cannot("sites", &file))?;
    let chosen_schedule = select_schedule(schedule, policy_path.as_deref(), prove, &module)?;
    let (rs, proved_n, total_n) = emit_for_build(
        &module,
        &file,
        &mut found,
        prove,
        strict,
        proofs_path.as_deref(),
        chosen_schedule,
    )?;
    let rv = Command::new("rustc")
        .arg("-V")
        .output()
        .map_err(cannot("cannot run `rustc -V`", ""))?;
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
    let tmp = crate::temp::folder("build").map_err(|e| rej(format!("build: {e}\n")))?;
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
