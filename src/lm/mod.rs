//! Embedded deterministic causal Transformer LM (`ruchy lm`) + two-binary `--self-play`.

pub mod model;
#[cfg(not(target_family = "wasm"))]
pub mod self_play;

#[cfg(not(target_family = "wasm"))]
use model::{encode, TinyLm, CTX};
#[cfg(not(target_family = "wasm"))]
use std::path::{Path, PathBuf};

#[cfg(not(target_family = "wasm"))]
fn collect_corpus(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let rd = std::fs::read_dir(dir).map_err(|e| format!("lm: read {}: {e}", dir.display()))?;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file()
            && matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("ruchy" | "yaml" | "yml")
            )
        {
            files.push(p);
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(format!("lm: no .ruchy/.yaml files in {}", dir.display()));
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
            if toks.len() < 2 {
                continue;
            }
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
    let total: f64 = wins.iter().map(|w| lm.forward_loss_and_grad(w).0).sum();
    total / wins.len() as f64
}

#[cfg(not(target_family = "wasm"))]
pub fn cli(args: &[String], help: &str) -> (Result<String, String>, u8) {
    const OK: u8 = 0;
    const REJECTED: u8 = 1;
    const USAGE: u8 = 2;
    match args {
        [] => (Ok(help.to_string()), OK),
        [flag] if flag == "--help" || flag == "-h" => (Ok(help.to_string()), OK),
        [f, out] if f == "--init" => init_cmd(out, 42),
        [f, out, sf, seed] if f == "--init" && sf == "--seed" => match seed.parse::<u64>() {
            Ok(s) => init_cmd(out, s),
            Err(_) => (Err("lm --init: invalid --seed\n".into()), USAGE),
        },
        [f, inp, dir, sf, steps, of, out]
            if f == "--pretrain" && sf == "--steps" && of == "--out" =>
        {
            let Ok(n_steps) = steps.parse::<usize>() else {
                return (Err("lm --pretrain: invalid --steps\n".into()), USAGE);
            };
            let txt = match std::fs::read_to_string(inp) {
                Ok(t) => t,
                Err(e) => return (Err(format!("lm --pretrain: {e}\n")), REJECTED),
            };
            let (mut lm, _) = match TinyLm::from_apr_text(&txt) {
                Ok(v) => v,
                Err(e) => return (Err(format!("{e}\n")), REJECTED),
            };
            let files = match collect_corpus(Path::new(dir)) {
                Ok(v) => v,
                Err(e) => return (Err(format!("{e}\n")), REJECTED),
            };
            let wins = windows_of(&files);
            if wins.is_empty() {
                return (
                    Err("lm --pretrain: no token windows in corpus\n".into()),
                    REJECTED,
                );
            }
            let before = eval_corpus(&lm, &files);
            for step in 0..n_steps {
                let w = &wins[step % wins.len()];
                let (loss, g) = lm.forward_loss_and_grad(w);
                if !loss.is_finite() || !lm.step_sgd(&g, 0.08) {
                    return (
                        Err("lm --pretrain: non-finite loss or gradient\n".into()),
                        REJECTED,
                    );
                }
            }
            let after = eval_corpus(&lm, &files);
            let out_txt = lm.to_apr_text();
            if let Err(e) = std::fs::write(out, out_txt.as_bytes()) {
                return (Err(format!("lm --pretrain write: {e}\n")), REJECTED);
            }
            let sha = TinyLm::from_apr_text(&out_txt)
                .map(|(_, s)| s)
                .unwrap_or_default();
            (
                Ok(format!(
                    "{{\"ok\":true,\"steps\":{n_steps},\"loss_before\":{before:.6},\"loss_after\":{after:.6},\"sha256\":\"{sha}\"}}\n"
                )),
                OK,
            )
        }
        [f, model, dir] if f == "--eval" => {
            let txt = match std::fs::read_to_string(model) {
                Ok(t) => t,
                Err(e) => return (Err(format!("lm --eval: {e}\n")), REJECTED),
            };
            let (lm, sha) = match TinyLm::from_apr_text(&txt) {
                Ok(v) => v,
                Err(e) => return (Err(format!("{e}\n")), REJECTED),
            };
            let files = match collect_corpus(Path::new(dir)) {
                Ok(v) => v,
                Err(e) => return (Err(format!("{e}\n")), REJECTED),
            };
            let loss = eval_corpus(&lm, &files);
            let ppl = crate::det_math::exp_f64(loss.min(20.0));
            (
                Ok(format!(
                    "{{\"ok\":true,\"files\":{},\"loss\":{loss:.6},\"perplexity\":{ppl:.4},\"sha256\":\"{sha}\"}}\n",
                    files.len()
                )),
                OK,
            )
        }
        [f, model, prompt] if f == "--complete" => {
            let txt = match std::fs::read_to_string(model) {
                Ok(t) => t,
                Err(e) => return (Err(format!("lm --complete: {e}\n")), REJECTED),
            };
            let (lm, _) = match TinyLm::from_apr_text(&txt) {
                Ok(v) => v,
                Err(e) => return (Err(format!("{e}\n")), REJECTED),
            };
            let (comp, lp) = lm.complete(prompt, 24);
            (
                Ok(format!(
                    "{{\"completion\":{:?},\"logprob\":{lp:.6}}}\n",
                    comp
                )),
                OK,
            )
        }
        [f, model] if f == "--serve-teacher" => {
            let txt = match std::fs::read_to_string(model) {
                Ok(t) => t,
                Err(e) => return (Err(format!("lm --serve-teacher: {e}\n")), REJECTED),
            };
            let (lm, sha) = match TinyLm::from_apr_text(&txt) {
                Ok(v) => v,
                Err(e) => return (Err(format!("{e}\n")), REJECTED),
            };
            match self_play::serve_teacher(&lm, &sha) {
                Ok(()) => (Ok(String::new()), OK),
                Err(e) => (Err(format!("{e}\n")), REJECTED),
            }
        }
        [f, student, teacher, rf, rounds, of, out]
            if f == "--self-play" && rf == "--rounds" && of == "--out" =>
        {
            let Ok(r) = rounds.parse::<usize>() else {
                return (Err("lm --self-play: invalid --rounds\n".into()), USAGE);
            };
            match self_play::run_self_play(
                Path::new(student),
                Path::new(teacher),
                r,
                Path::new(out),
            ) {
                Ok(s) => (Ok(s), OK),
                Err(e) => (Err(format!("{e}\n")), REJECTED),
            }
        }
        _ => (Err(format!("lm: invalid arguments\n{help}")), USAGE),
    }
}

#[cfg(not(target_family = "wasm"))]
fn init_cmd(out: &str, seed: u64) -> (Result<String, String>, u8) {
    let lm = TinyLm::new(seed);
    let txt = lm.to_apr_text();
    if let Err(e) = std::fs::write(out, txt.as_bytes()) {
        return (Err(format!("lm --init: {e}\n")), 1);
    }
    let sha = TinyLm::from_apr_text(&txt)
        .map(|(_, s)| s)
        .unwrap_or_default();
    (
        Ok(format!(
            "{{\"ok\":true,\"seed\":{seed},\"params\":{},\"sha256\":\"{sha}\"}}\n",
            model::N_PARAMS
        )),
        0,
    )
}
