//! Anti-hack RLVR reward oracle & two-binary stdio JSON-RPC self-play teacher/student loop.

use crate::lm::model::{encode, TinyLm, CTX};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// Anti-hack RLVR reward: `R = A * (1 + 0.25 * clamp(B, 0, 1))`
/// where `A = 1` iff candidate parses, typechecks, and VM == JIT parity holds; `B` rewards conciseness.
pub fn rlvr_reward(candidate_src: &str, expected_out: Option<&str>) -> f64 {
    let Ok(ast) = crate::parse::parse(candidate_src) else {
        return 0.0;
    };
    let Ok(typed) = crate::check::check(&ast) else {
        return 0.0;
    };
    let module = crate::lower::lower(&typed);
    let Ok(vm) = crate::vm::run(&module) else {
        return 0.0;
    };
    let mut sink = Vec::new();
    let Ok(jit) = crate::vm::run_with(&module, &mut sink, crate::vm::Engine::Jit) else {
        return 0.0;
    };
    if vm != jit {
        return 0.0;
    }
    if let Some(exp) = expected_out {
        if vm.to_string().trim() != exp.trim() {
            return 0.0;
        }
    }
    let ops: usize = module.fns.iter().map(|f| f.body.len()).sum();
    let b = (1.0 - (ops as f64 / 64.0)).clamp(0.0, 1.0);
    1.0 + 0.25 * b
}

/// Serves a teacher `.apr` model over newline-delimited stdio JSON-RPC (`method: "propose"`).
pub fn serve_teacher(model: &TinyLm, sha: &str) -> Result<(), String> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| format!("serve-teacher stdin: {e}"))?;
        if line.trim().is_empty() {
            continue;
        }
        let req = crate::json::read(&line).map_err(|e| format!("serve-teacher json: {e}"))?;
        let id = match req.get("id") {
            Some(crate::json::Json::Int(n)) => *n,
            _ => 0,
        };
        let prompt = req
            .get("prompt")
            .and_then(|v| v.as_str())
            .unwrap_or("def main : Int := ");
        let (completion, lp) = model.complete(prompt, 12);
        let resp = crate::json::Json::Object(vec![
            ("id".into(), crate::json::Json::Int(id)),
            ("completion".into(), crate::json::Json::Str(completion)),
            ("logprob".into(), crate::json::Json::Float(lp)),
            ("sha256".into(), crate::json::Json::Str(sha.to_string())),
        ]);
        writeln!(stdout, "{}", resp.write()).map_err(|e| format!("serve-teacher stdout: {e}"))?;
        stdout
            .flush()
            .map_err(|e| format!("serve-teacher flush: {e}"))?;
    }
    Ok(())
}

/// Spawns a second `ruchy` binary (`--serve-teacher`) over stdio JSON-RPC, exchanges verified
/// proposals across `rounds`, updates the student via RLVR-weighted SGD, and monotonically
/// promotes ONLY if held-out cross-entropy loss strictly improves.
pub fn run_self_play(
    student_path: &Path,
    teacher_path: &Path,
    rounds: usize,
    out_path: &Path,
) -> Result<String, String> {
    let s_txt = std::fs::read_to_string(student_path)
        .map_err(|e| format!("self-play read student: {e}"))?;
    let (mut student, _) = TinyLm::from_apr_text(&s_txt)?;
    let exe = std::env::current_exe().map_err(|e| format!("self-play current_exe: {e}"))?;
    let mut child = Command::new(&exe)
        .args(["lm", "--serve-teacher", teacher_path.to_str().unwrap_or("")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("self-play spawn teacher: {e}"))?;
    let mut c_in = child.stdin.take().ok_or("self-play: no child stdin")?;
    let mut c_out = BufReader::new(child.stdout.take().ok_or("self-play: no child stdout")?);

    // Frozen verification tasks + held-out eval anchor (never leaked into prompts)
    let tasks = [
        ("def main : Int := ", "def main : Int := 2 + 2\n", "4"),
        (
            "def f (x : Int) : Int := ",
            "def f (x : Int) : Int := x + 1\ndef main : Int := f 41\n",
            "42",
        ),
        (
            "def sq (n : Int) : Int := ",
            "def sq (n : Int) : Int := n * n\ndef main : Int := sq 7\n",
            "49",
        ),
    ];
    let held_out = encode("def main : Int := 3 * 7 + 1\n");
    let loss_before = student
        .forward_loss_and_grad(&held_out[..held_out.len().min(CTX + 1)])
        .0;
    let mut candidate = student.clone();
    let mut verified_proposals = 0usize;

    for r in 0..rounds.max(1) {
        let (prompt, gold, expected) = tasks[r % tasks.len()];
        let req = crate::json::Json::Object(vec![
            ("id".into(), crate::json::Json::Int((r + 1) as i64)),
            ("method".into(), crate::json::Json::Str("propose".into())),
            ("prompt".into(), crate::json::Json::Str(prompt.into())),
        ]);
        writeln!(c_in, "{}", req.write()).map_err(|e| format!("self-play write: {e}"))?;
        c_in.flush().map_err(|e| format!("self-play flush: {e}"))?;
        let mut line = String::new();
        c_out
            .read_line(&mut line)
            .map_err(|e| format!("self-play read: {e}"))?;
        let resp = crate::json::read(&line).map_err(|e| format!("self-play resp json: {e}"))?;
        let comp = resp
            .get("completion")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let full = format!("{prompt}{comp}");
        let rw = rlvr_reward(&full, Some(expected));
        let train_src = if rw > 0.0 {
            verified_proposals += 1;
            full
        } else {
            gold.to_string()
        };
        let toks = encode(&train_src);
        let (_, grads) = candidate.forward_loss_and_grad(&toks[..toks.len().min(CTX + 1)]);
        let eff_lr = if rw > 0.0 { 0.08 * rw } else { 0.05 };
        candidate.step_sgd(&grads, eff_lr);
    }
    drop(c_in);
    let _ = child.wait();

    let loss_after = candidate
        .forward_loss_and_grad(&held_out[..held_out.len().min(CTX + 1)])
        .0;
    let promoted = loss_after < loss_before;
    if promoted {
        student = candidate;
    }
    let out_txt = student.to_apr_text();
    std::fs::write(out_path, out_txt.as_bytes()).map_err(|e| format!("self-play write: {e}"))?;
    let (_, sha) = TinyLm::from_apr_text(&out_txt)?;
    Ok(format!(
        "{{\"ok\":true,\"rounds\":{},\"verified_proposals\":{},\"loss_before\":{loss_before:.6},\"loss_after\":{loss_after:.6},\"promoted\":{promoted},\"sha256\":\"{sha}\"}}\n",
        rounds.max(1),
        verified_proposals
    ))
}
