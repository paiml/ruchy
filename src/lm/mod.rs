//! Embedded deterministic causal Transformer LM (`ruchy lm`) + two-binary `--self-play`.

pub mod apr_v2;
pub mod model;
#[cfg(not(target_family = "wasm"))]
pub mod self_play;

#[cfg(not(target_family = "wasm"))]
use model::{encode, TinyLm, CTX};
#[cfg(not(target_family = "wasm"))]
use std::path::{Path, PathBuf};

#[cfg(not(target_family = "wasm"))]
fn load_lm(path: &str, ctx: &str) -> Result<(TinyLm, String), (String, u8)> {
    let bytes = std::fs::read(path).map_err(|e| (format!("{ctx}: {e}\n"), 1))?;
    if bytes.starts_with(b"APR\0") {
        let lm = TinyLm::from_apr_v2(&bytes).map_err(|e| (format!("{e}\n"), 1))?;
        let sha = crate::bake::hex_sha256(&bytes);
        return Ok((lm, sha));
    }
    let txt = String::from_utf8(bytes).map_err(|e| (format!("{ctx}: {e}\n"), 1))?;
    TinyLm::from_apr_text(&txt).map_err(|e| (format!("{e}\n"), 1))
}

#[cfg(not(target_family = "wasm"))]
fn collect_corpus(dir: &Path) -> Result<Vec<PathBuf>, (String, u8)> {
    let rd =
        std::fs::read_dir(dir).map_err(|e| (format!("lm: read {}: {e}\n", dir.display()), 1))?;
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && matches!(
                    p.extension().and_then(|e| e.to_str()),
                    Some("ruchy" | "yaml" | "yml")
                )
        })
        .collect();
    files.sort();
    if files.is_empty() {
        return Err((
            format!("lm: no .ruchy/.yaml files in {}\n", dir.display()),
            1,
        ));
    }
    Ok(files)
}

#[cfg(not(target_family = "wasm"))]
fn windows_of(files: &[PathBuf]) -> Vec<Vec<usize>> {
    let stride = (CTX / 2).max(1);
    let mut out = Vec::new();
    for f in files {
        if let Ok(src) = std::fs::read_to_string(f) {
            let toks = encode(&src);
            let mut pos = 0;
            while pos + 1 < toks.len() {
                let end = (pos + CTX + 1).min(toks.len());
                out.push(toks[pos..end].to_vec());
                if end == toks.len() {
                    break;
                }
                pos += stride;
            }
        }
    }
    out
}

#[cfg(not(target_family = "wasm"))]
fn eval_corpus(lm: &TinyLm, files: &[PathBuf]) -> f64 {
    let wins = windows_of(files);
    if wins.is_empty() {
        return 0.0;
    }
    wins.iter()
        .map(|w| lm.forward_loss_and_grad(w).0)
        .sum::<f64>()
        / wins.len() as f64
}

#[cfg(not(target_family = "wasm"))]
pub fn cli(args: &[String], help: &str) -> (Result<String, String>, u8) {
    match cli_inner(args, help) {
        Ok(s) => (Ok(s), 0),
        Err((e, code)) => (Err(e), code),
    }
}

#[cfg(not(target_family = "wasm"))]
fn cli_inner(args: &[String], help: &str) -> Result<String, (String, u8)> {
    match args {
        [] => Ok(help.to_string()),
        [flag] if flag == "--help" || flag == "-h" => Ok(help.to_string()),
        [f, out] if f == "--init" => init_cmd(out, 42),
        [f, out, sf, seed] if f == "--init" && sf == "--seed" => {
            let s = seed
                .parse::<u64>()
                .map_err(|_| ("lm --init: invalid --seed\n".into(), 2))?;
            init_cmd(out, s)
        }
        [f, inp, dir, sf, steps, of, out]
            if f == "--pretrain" && sf == "--steps" && of == "--out" =>
        {
            let n_steps = steps
                .parse::<usize>()
                .map_err(|_| ("lm --pretrain: invalid --steps\n".into(), 2))?;
            let (mut lm, _) = load_lm(inp, "lm --pretrain")?;
            let files = collect_corpus(Path::new(dir))?;
            let wins = windows_of(&files);
            if wins.is_empty() {
                return Err(("lm --pretrain: no token windows in corpus\n".into(), 1));
            }
            let before = eval_corpus(&lm, &files);
            for step in 0..n_steps {
                let (loss, g) = lm.forward_loss_and_grad(&wins[step % wins.len()]);
                if !loss.is_finite() || !lm.step_sgd(&g, 0.08) {
                    return Err(("lm --pretrain: non-finite loss or gradient\n".into(), 1));
                }
            }
            let after = eval_corpus(&lm, &files);
            let out_txt = lm.to_apr_text();
            std::fs::write(out, out_txt.as_bytes())
                .map_err(|e| (format!("lm --pretrain write: {e}\n"), 1))?;
            let sha = TinyLm::from_apr_text(&out_txt)
                .map(|(_, s)| s)
                .unwrap_or_default();
            Ok(format!("{{\"ok\":true,\"steps\":{n_steps},\"loss_before\":{before:.6},\"loss_after\":{after:.6},\"sha256\":\"{sha}\"}}\n"))
        }
        [f, model, dir] if f == "--eval" => {
            let (lm, sha) = load_lm(model, "lm --eval")?;
            let files = collect_corpus(Path::new(dir))?;
            let loss = eval_corpus(&lm, &files);
            let ppl = crate::det_math::exp_f64(loss.min(20.0));
            Ok(format!("{{\"ok\":true,\"files\":{},\"loss\":{loss:.6},\"perplexity\":{ppl:.4},\"sha256\":\"{sha}\"}}\n", files.len()))
        }
        [f, model, prompt] if f == "--complete" => {
            let (lm, _) = load_lm(model, "lm --complete")?;
            let (comp, lp) = lm.complete(prompt, 24);
            Ok(format!("{{\"completion\":{comp:?},\"logprob\":{lp:.6}}}\n"))
        }
        [f, inp, out] if f == "--export-v2" => {
            let (lm, _) = load_lm(inp, "lm --export-v2")?;
            let bytes = lm.to_apr_v2().map_err(|e| (format!("{e}\n"), 1))?;
            let _ = TinyLm::from_apr_v2(&bytes).map_err(|e| (format!("{e}\n"), 1))?;
            std::fs::write(out, &bytes).map_err(|e| (format!("lm --export-v2 write: {e}\n"), 1))?;
            let sha = crate::bake::hex_sha256(&bytes);
            Ok(format!(
                "{{\"ok\":true,\"format\":\"apr-v2-f64\",\"bytes\":{},\"sha256\":\"{sha}\"}}\n",
                bytes.len()
            ))
        }
        [f, model, out, rest @ ..] if f == "--eval-scorecard" => {
            let mut seed = 0x5EED_0520u64;
            let mut i = 0;
            while i < rest.len() {
                if rest[i] == "--seed" && i + 1 < rest.len() {
                    seed = rest[i + 1]
                        .parse::<u64>()
                        .map_err(|_| ("lm --eval-scorecard: invalid --seed\n".into(), 2))?;
                    i += 2;
                } else {
                    return Err((format!("lm: invalid arguments\n{help}"), 2));
                }
            }
            let (lm, _) = load_lm(model, "lm --eval-scorecard")?;
            self_play::eval_sealed_scorecard(&lm, seed, 300, Path::new(out))
                .map_err(|e| (format!("{e}\n"), 1))
        }
        [f, model] if f == "--serve-teacher" => {
            let (lm, sha) = load_lm(model, "lm --serve-teacher")?;
            self_play::serve_teacher(&lm, &sha)
                .map(|()| String::new())
                .map_err(|e| (format!("{e}\n"), 1))
        }
        [f, st, te, rf, rd, of, out, rest @ ..]
            if f == "--self-play" && rf == "--rounds" && of == "--out" =>
        {
            let (mut emit_dir, mut strict) = (None, false);
            let mut i = 0;
            while i < rest.len() {
                if rest[i] == "--emit-dir" && i + 1 < rest.len() {
                    emit_dir = Some(Path::new(rest[i + 1].as_str()));
                    i += 2;
                } else if rest[i] == "--strict" {
                    strict = true;
                    i += 1;
                } else {
                    return Err((format!("lm: invalid arguments\n{help}"), 2));
                }
            }
            let r = rd
                .parse::<usize>()
                .map_err(|_| ("lm --self-play: invalid --rounds\n".into(), 2))?;
            self_play::run_self_play_emit(
                Path::new(st),
                Path::new(te),
                r,
                Path::new(out),
                emit_dir,
                strict,
            )
            .map_err(|e| (format!("{e}\n"), 1))
        }
        _ => Err((format!("lm: invalid arguments\n{help}"), 2)),
    }
}

#[cfg(not(target_family = "wasm"))]
fn init_cmd(out: &str, seed: u64) -> Result<String, (String, u8)> {
    let txt = TinyLm::new(seed).to_apr_text();
    std::fs::write(out, txt.as_bytes()).map_err(|e| (format!("lm --init: {e}\n"), 1))?;
    let sha = TinyLm::from_apr_text(&txt)
        .map(|(_, s)| s)
        .unwrap_or_default();
    Ok(format!(
        "{{\"ok\":true,\"seed\":{seed},\"params\":{},\"sha256\":\"{sha}\"}}\n",
        model::N_PARAMS
    ))
}
