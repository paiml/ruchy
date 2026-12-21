//! Anti-hack RLVR reward oracle & two-binary stdio JSON-RPC self-play teacher/student loop.
//! Every verified round synthesizes a 5-artifact bundle: `.ruchy`, `.rs`, `.lean`, `.rt`, `.contract.yaml`.

use crate::lm::model::{encode, TinyLm, CTX};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

pub struct VerifiedBundle {
    pub rs_src: String,
    pub lean_src: String,
    pub rattle_src: String,
    pub pv_yaml: String,
    pub ops: usize,
    pub proved: usize,
    pub total: usize,
    pub lean_status: &'static str,
    pub rust_status: &'static str,
    pub rattle_status: &'static str,
}

fn emit_rattle_for_bundle(module: &crate::ir::Module) -> (String, &'static str) {
    match crate::rattle::emit(module) {
        Ok(src) => (src, crate::rattle::RattleStatus::EmittedUnchecked.as_str()),
        Err(_) => (String::new(), crate::rattle::RattleStatus::Refused.as_str()),
    }
}

pub fn verify_bundle(src: &str, expected: Option<&str>, strict: bool) -> Option<VerifiedBundle> {
    let typed = crate::check::check(&crate::parse::parse(src).ok()?).ok()?;
    let module = crate::lower::lower(&typed);
    let vm = crate::vm::run(&module).ok()?;
    let jit = crate::vm::run_with(&module, &mut Vec::new(), crate::vm::Engine::Jit).ok()?;
    if vm != jit || expected.is_some_and(|e| vm.to_string().trim() != e.trim()) {
        return None;
    }
    module.verify().ok()?;
    let fell = crate::total::fallback_names(&typed);
    let mut found = crate::oblige::all(&module, &fell);
    crate::sites::check(&module.dump(), &found).ok()?;
    let lean_src = crate::vc::file(&module, &found);
    let lean_ran = std::env::var_os(crate::lean::LEAN_VAR).is_some_and(|lean| {
        crate::lean::check_uncached(&lean, &lean_src, crate::lean::BUDGET)
            .ok()
            .is_some_and(|p| crate::vc::mark(&module, &mut found, &p).is_ok())
    });
    crate::oblige::secret(&module, &found).ok()?;
    let total = found.len();
    let proved = found
        .iter()
        .filter(|o| o.status == crate::oblige::Status::Proven)
        .count();
    if strict && (!lean_ran || proved < total) {
        return None;
    }
    let rs_src = crate::rust::emit_proven(&module, "self_play.ruchy", &found).ok()?;
    let pv_yaml = crate::contract::file(&module, &found, "self_play.ruchy", "self_play").ok()?;
    let (rattle_src, rattle_status) = emit_rattle_for_bundle(&module);
    let ops = module.fns.iter().map(|f| f.body.len()).sum();
    let lean_status = if total == 0 {
        "no-obligations"
    } else if lean_ran && proved == total {
        "proved"
    } else {
        "emitted-unchecked"
    };
    let rust_status = if lean_ran && proved > 0 {
        "proved-elided"
    } else {
        "emitted-checked"
    };
    Some(VerifiedBundle {
        rs_src,
        lean_src,
        rattle_src,
        pv_yaml,
        ops,
        proved,
        total,
        lean_status,
        rust_status,
        rattle_status,
    })
}

pub fn rlvr_reward(candidate_src: &str, expected_out: Option<&str>) -> f64 {
    let Some(b) = verify_bundle(candidate_src, expected_out, false) else {
        return 0.0;
    };
    let concise = (1.0 - (b.ops as f64 / 64.0)).clamp(0.0, 1.0);
    let bonus = if b.total > 0 && b.proved == b.total && b.lean_status == "proved" {
        0.10
    } else {
        0.0
    };
    1.0 + 0.15 * concise + bonus
}

fn scan_ir_stats(
    ops: &[crate::ir::Op],
    reads: &mut std::collections::BTreeSet<crate::ir::Reg>,
    arith_or_call: &mut usize,
    eq_branches: &mut usize,
) {
    for op in ops {
        let (_, r) = crate::verify::parts(op);
        reads.extend(r);
        match op {
            crate::ir::Op::Bin(_, bop, _, _) => match bop {
                crate::ast::BinOp::Add
                | crate::ast::BinOp::Sub
                | crate::ast::BinOp::Mul
                | crate::ast::BinOp::Div
                | crate::ast::BinOp::Rem => *arith_or_call += 1,
                crate::ast::BinOp::Eq => *eq_branches += 1,
                _ => {}
            },
            crate::ir::Op::Call(..) => {
                *arith_or_call += 1;
            }
            crate::ir::Op::For(_, _, _, b) | crate::ir::Op::Loop(b) => {
                *arith_or_call += 1;
                scan_ir_stats(b, reads, arith_or_call, eq_branches);
            }
            crate::ir::Op::If(_, t, e) => {
                scan_ir_stats(t, reads, arith_or_call, eq_branches);
                scan_ir_stats(e, reads, arith_or_call, eq_branches);
            }
            crate::ir::Op::Block(b) => scan_ir_stats(b, reads, arith_or_call, eq_branches),
            _ => {}
        }
    }
}

/// Static AST/IR anti-hack inspector (`FALSIFY-RUCHY-02`): rejects constant programs,
/// unused-parameter functions, and hardcoded input-equality lookup tables.
pub fn is_non_constant_program(module: &crate::ir::Module, fn_name: &str) -> bool {
    let Some(f) = module.fns.iter().find(|f| f.name == fn_name) else {
        return false;
    };
    let mut reads = std::collections::BTreeSet::new();
    let (mut arith_or_call, mut eq_branches) = (0usize, 0usize);
    scan_ir_stats(&f.body, &mut reads, &mut arith_or_call, &mut eq_branches);
    // Also scan helper functions so lookup tables hidden in helpers cannot bypass.
    for other in &module.fns {
        if other.name != fn_name {
            let mut h_reads = std::collections::BTreeSet::new();
            scan_ir_stats(
                &other.body,
                &mut h_reads,
                &mut arith_or_call,
                &mut eq_branches,
            );
        }
    }
    if f.params.is_empty() {
        return false;
    }
    if !f.params.iter().all(|p| reads.contains(p)) {
        return false;
    }
    if eq_branches >= 2 && eq_branches >= arith_or_call {
        return false;
    }
    arith_or_call > 0
}

/// Alpha-normalized IR structure SHA-256 (`FALSIFY-RUCHY-02` novelty dedup):
/// variable/function renaming yields the exact same digest.
pub fn ast_norm_sha256(module: &crate::ir::Module) -> String {
    let mut norm = String::new();
    for (i, f) in module.fns.iter().enumerate() {
        let _ = writeln!(norm, "fn f{i} params={:?} ret={:?}", f.params, f.ret);
        let _ = writeln!(norm, "{:?}", f.body);
    }
    crate::bake::hex_sha256(norm.as_bytes())
}

/// Deterministic lexer/grammar valid-next-token mask for grammar-guided `TinyLm` sampling.
pub fn grammar_token_mask(prefix: &str) -> [bool; crate::lm::model::VOCAB] {
    let mut mask = [false; crate::lm::model::VOCAB];
    // Allow printable ASCII (32..=126), newline (127), and keyword tokens (2..=31);
    // block <bos> (0) and control chars; allow <eos> (1) only after non-empty expression.
    let trimmed = prefix.trim_end();
    let expects_expr = trimmed.ends_with(":=")
        || trimmed.ends_with('+')
        || trimmed.ends_with('-')
        || trimmed.ends_with('*')
        || trimmed.ends_with("then")
        || trimmed.ends_with("else")
        || trimmed.ends_with("if");
    if !expects_expr && !trimmed.is_empty() {
        mask[1] = true;
    }
    for (t, slot) in mask.iter_mut().enumerate().take(128).skip(2) {
        *slot = if expects_expr {
            // Digits, lowercase identifiers, parens, spaces, or expression keywords
            (48..=57).contains(&t)
                || (97..=122).contains(&t)
                || matches!(t, 32 | 40 | 45 | 8 | 22 | 23)
        } else {
            t != 0
        };
    }
    mask
}

/// Anti-hack multi-input RLVR reward (`FALSIFY-RUCHY-02`, Unified Spec v3.1):
/// Requires `K >= 8` hidden input cases, non-constant data-dependent IR, 0-ULP VM == JIT
/// parity across every case, `sites::check`, and `oblige::secret`.
pub fn rlvr_reward_multi(candidate_src: &str, fn_name: &str, cases: &[(String, String)]) -> f64 {
    if cases.len() < 8 {
        return 0.0;
    }
    let Ok(parsed) = crate::parse::parse(candidate_src) else {
        return 0.0;
    };
    let Ok(typed) = crate::check::check(&parsed) else {
        return 0.0;
    };
    let module = crate::lower::lower(&typed);
    if !is_non_constant_program(&module, fn_name) || module.verify().is_err() {
        return 0.0;
    }
    for (call_expr, expected) in cases {
        let harness = format!("{candidate_src}\ndef main : Int := {call_expr}\n");
        let Ok(hp) = crate::parse::parse(&harness) else {
            return 0.0;
        };
        let Ok(ht) = crate::check::check(&hp) else {
            return 0.0;
        };
        let hm = crate::lower::lower(&ht);
        let (Ok(vm), Ok(jit)) = (
            crate::vm::run(&hm),
            crate::vm::run_with(&hm, &mut Vec::new(), crate::vm::Engine::Jit),
        ) else {
            return 0.0;
        };
        if vm != jit || vm.to_string().trim() != expected.trim() {
            return 0.0;
        }
    }
    let fell = crate::total::fallback_names(&typed);
    let mut found = crate::oblige::all(&module, &fell);
    if crate::sites::check(&module.dump(), &found).is_err()
        || crate::oblige::secret(&module, &found).is_err()
    {
        return 0.0;
    }
    let lean_src = crate::vc::file(&module, &found);
    let lean_ran = std::env::var_os(crate::lean::LEAN_VAR).is_some_and(|lean| {
        crate::lean::check_uncached(&lean, &lean_src, crate::lean::BUDGET)
            .ok()
            .is_some_and(|p| crate::vc::mark(&module, &mut found, &p).is_ok())
    });
    let total = found.len().max(1) as f64;
    let proved = found
        .iter()
        .filter(|o| o.status == crate::oblige::Status::Proven)
        .count() as f64;
    let proof_bonus = if lean_ran {
        0.35 * (proved / total)
    } else {
        0.0
    };
    let elide_bonus = if lean_ran {
        0.10 * (proved / total).min(1.0)
    } else {
        0.0
    };
    let rattle_bonus = if crate::rattle::emit(&module).is_ok() {
        0.05
    } else {
        0.0
    };
    0.50 + proof_bonus + elide_bonus + rattle_bonus
}

pub fn serve_teacher(model: &TinyLm, sha: &str) -> Result<(), String> {
    let mut stdout = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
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

pub fn run_self_play(s: &Path, t: &Path, rounds: usize, out: &Path) -> Result<String, String> {
    run_self_play_emit(s, t, rounds, out, None, false)
}

fn write_hash(p: &Path, body: &str) -> Result<String, String> {
    std::fs::write(p, body.as_bytes())
        .map_err(|e| format!("self-play write {}: {e}", p.display()))?;
    Ok(crate::bake::hex_sha256(&std::fs::read(p).map_err(|e| {
        format!("self-play read {}: {e}", p.display())
    })?))
}

fn ok_cmd(bin: &str, args: &[&str]) -> bool {
    Command::new(bin)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn emit_round(dir: &Path, k: usize, src: &str, b: &VerifiedBundle) -> Result<String, String> {
    let items = [
        ("ruchy", format!("round_{k}.ruchy"), src, "vm-jit-parity"),
        (
            "rust",
            format!("round_{k}.rs"),
            b.rs_src.as_str(),
            b.rust_status,
        ),
        (
            "lean",
            format!("round_{k}.lean"),
            b.lean_src.as_str(),
            b.lean_status,
        ),
        (
            "rattle",
            format!("round_{k}.rt"),
            b.rattle_src.as_str(),
            b.rattle_status,
        ),
        (
            "pv_contract",
            format!("round_{k}.contract.yaml"),
            b.pv_yaml.as_str(),
            "emitted-unchecked",
        ),
    ];
    let mut row = format!(
        "{{\"round\":{k},\"proved\":{},\"total\":{}",
        b.proved, b.total
    );
    for (key, name, body, mut st) in items {
        let p = dir.join(&name);
        let h = write_hash(&p, body)?;
        let ps = p.to_str().unwrap_or("");
        if key == "pv_contract" && ok_cmd("pv", &["validate", ps]) {
            st = "schema-checked";
        }
        if key == "rattle" && st == "emitted-unchecked" {
            if let Some(r) = std::env::var_os(crate::rattle::RATTLE_VAR) {
                if let Ok(verified) = crate::rattle::check_in_fresh_tempdir(
                    Path::new(&r),
                    body,
                    crate::rattle::PINNED_RATTLE_SHA256,
                    true,
                ) {
                    st = verified.as_str();
                }
            }
        }
        let _ = write!(
            row,
            ",\"{key}\":{{\"file\":\"{name}\",\"sha256\":\"{h}\",\"status\":\"{st}\"}}"
        );
    }
    row.push_str(
        "}
",
    );
    Ok(row)
}

pub fn run_self_play_emit(
    student_path: &Path,
    teacher_path: &Path,
    rounds: usize,
    out_path: &Path,
    emit_dir: Option<&Path>,
    strict: bool,
) -> Result<String, String> {
    let s_txt = std::fs::read_to_string(student_path)
        .map_err(|e| format!("self-play read student: {e}"))?;
    let (mut student, _) = TinyLm::from_apr_text(&s_txt)?;
    if let Some(dir) = emit_dir {
        if std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!(
                "self-play: refusing symlink --emit-dir {}",
                dir.display()
            ));
        }
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("self-play mkdir {}: {e}", dir.display()))?;
    }
    let exe = std::env::current_exe().map_err(|e| format!("self-play current_exe: {e}"))?;
    let mut child = Command::new(&exe)
        .args(["lm", "--serve-teacher", teacher_path.to_str().unwrap_or("")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("self-play spawn teacher: {e}"))?;
    let (mut c_in, mut c_out) = (
        child.stdin.take().ok_or("self-play: no child stdin")?,
        BufReader::new(child.stdout.take().ok_or("self-play: no child stdout")?),
    );
    let tasks = [
        ("def main : Int := ", "def main : Int := 2 + 2\n", "4"),
        ("def f (x : Int) : Int := ", "def f (x : Int) : Int := if x > -1000 && x < 1000 then x + 1 else 0\ndef main : Int := f 41\n", "42"),
        ("def sq (n : Int) : Int := ", "def sq (n : Int) : Int := if n >= 0 && n <= 1000 then n * 7 else 0\ndef main : Int := sq 7\n", "49"),
    ];
    let held_out = encode("def main : Int := 3 * 7 + 1\n");
    let loss_before = student
        .forward_loss_and_grad(&held_out[..held_out.len().min(CTX + 1)])
        .0;
    let (mut candidate, mut verified_proposals, mut emitted_bundles, mut proved_total) =
        (student.clone(), 0usize, 0usize, 0usize);
    let mut manifest = String::new();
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
        let comp = crate::json::read(&line)
            .map_err(|e| format!("self-play resp json: {e}"))?
            .get("completion")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let full = format!("{prompt}{comp}");
        let rw = rlvr_reward(&full, Some(expected));
        let train_src = if rw > 0.0 {
            verified_proposals += 1;
            full
        } else {
            gold.to_string()
        };
        if let Some(dir) = emit_dir {
            let b = verify_bundle(&train_src, Some(expected), strict).ok_or_else(|| {
                format!(
                    "self-play: round {} failed 5-artifact verification (strict={strict})",
                    r + 1
                )
            })?;
            manifest.push_str(&emit_round(dir, r + 1, &train_src, &b)?);
            emitted_bundles += 1;
            proved_total += b.proved;
        }
        let toks = encode(&train_src);
        let (_, grads) = candidate.forward_loss_and_grad(&toks[..toks.len().min(CTX + 1)]);
        candidate.step_sgd(&grads, if rw > 0.0 { 0.08 * rw } else { 0.05 });
    }
    drop(c_in);
    let _ = child.wait();
    if let Some(dir) = emit_dir {
        std::fs::write(dir.join("triples.jsonl"), manifest.as_bytes())
            .map_err(|e| format!("self-play write triples.jsonl: {e}"))?;
    }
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
    Ok(format!("{{\"ok\":true,\"rounds\":{},\"verified_proposals\":{verified_proposals},\"emitted_bundles\":{emitted_bundles},\"proved_obligations\":{proved_total},\"loss_before\":{loss_before:.6},\"loss_after\":{loss_after:.6},\"promoted\":{promoted},\"sha256\":\"{sha}\"}}\n", rounds.max(1)))
}

/// Commitment hash matching `contracts/sealed-test-commitment-v1.yaml`.
pub const SEALED_TEST_COMMITMENT_SHA256: &str =
    "c39d4530f4a7acae5dbb47cfefb38a31cef7d0810dfc70782789d44011c7772f";

/// Deterministic parametric sealed-test task (300 distinct tasks, 2 visible examples
/// in prompt, and K=8 per-task seeded hidden inputs disjoint from visible examples).
fn sealed_task(seed: u64, task_id: usize) -> (String, Vec<(String, String)>) {
    let kind = (task_id / 100) % 3;
    let a = ((task_id % 25) + 1) as i64;
    let b = ((task_id % 100) / 25) as i64 * 3 - 4;
    let eval_fn = |x: i64| match kind {
        0 => a * x + b,
        1 => x * x + a * x + b,
        _ => a * x - b,
    };
    let (y1, y2) = (eval_fn(1), eval_fn(2));
    let prompt = format!("-- ex: f(1)={y1}, f(2)={y2}\ndef f (x : Int) : Int := ");
    let mut cases = Vec::with_capacity(8);
    let mut used = std::collections::BTreeSet::from([1i64, 2i64]);
    let mut step = 0u64;
    while cases.len() < 8 {
        let mut z = seed
            .wrapping_add((task_id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
            .wrapping_add(step.wrapping_mul(0xBF58_476D_1CE4_E5B9));
        step += 1;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let x = ((z ^ (z >> 31)) % 41) as i64 - 20;
        if used.insert(x) {
            cases.push((format!("f ({x})"), eval_fn(x).to_string()));
        }
    }
    (prompt, cases)
}

fn sample_grammar_masked(
    lm: &TinyLm,
    prompt: &str,
    max_tokens: usize,
    temperature: f64,
    top_k: usize,
    seed: u64,
) -> String {
    let mut toks = encode(prompt);
    toks.pop();
    let mut gen = Vec::new();
    let mut cur = prompt.to_string();
    let mut rng = seed ^ 0xA076_1D64_78BD_642F;
    for _ in 0..max_tokens.min(32) {
        let mask = grammar_token_mask(&cur);
        let (next, _) = lm.next_token_sampled(&toks, temperature, top_k, Some(&mask), &mut rng);
        if next == 1 {
            break;
        }
        toks.push(next);
        gen.push(next);
        cur = format!("{prompt}{}", crate::lm::model::decode(&gen));
    }
    crate::lm::model::decode(&gen)
}

/// Evaluate `trained` (M1) vs `grammar-guided + random weights` control (M0) on `N >= 300`
/// paired sealed tasks with `K = 8` hidden input checks and write `self-play-scorecard.json`.
pub fn eval_sealed_scorecard(
    trained: &TinyLm,
    seed: u64,
    n_tasks: usize,
    out_path: &Path,
) -> Result<String, String> {
    let n = n_tasks.max(300);
    let control = TinyLm::new(seed ^ 0xDEAD_BEEF_CAFE_BABEu64);
    let (mut c0, mut c1, mut c0_5, mut c1_5) = (
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
    );
    let eval_one = |lm: &TinyLm, prompt: &str, cases: &[(String, String)], tid: u64, k: u64| {
        let temp = if k == 0 { 0.01 } else { 0.7 };
        let s = seed
            .wrapping_add(tid.wrapping_mul(0x9E37_79B9_7F4A_7C15))
            .wrapping_add(k.wrapping_mul(0xBF58_476D_1CE4_E5B9));
        let comp = sample_grammar_masked(lm, prompt, 12, temp, 8, s);
        let full = format!("{prompt}{comp}");
        usize::from(rlvr_reward_multi(&full, "f", cases) > 0.0)
    };
    for i in 0..n {
        let (prompt, cases) = sealed_task(seed, i);
        let p0 = eval_one(&control, &prompt, &cases, i as u64, 0);
        let p1 = eval_one(trained, &prompt, &cases, i as u64, 0);
        c0.push(p0);
        c1.push(p1);
        let mut p0_k = p0;
        let mut p1_k = p1;
        for k in 1..5 {
            if p0_k == 0 {
                p0_k = eval_one(&control, &prompt, &cases, i as u64, k);
            }
            if p1_k == 0 {
                p1_k = eval_one(trained, &prompt, &cases, i as u64, k);
            }
        }
        c0_5.push(p0_k);
        c1_5.push(p1_k);
    }
    let fmt_arr =
        |v: &[usize]| -> String { v.iter().map(usize::to_string).collect::<Vec<_>>().join(",") };
    let m1_bytes = trained.to_apr_v2()?;
    let m1_sha = crate::bake::hex_sha256(&m1_bytes);
    let (s0, s1): (usize, usize) = (c0.iter().sum(), c1.iter().sum());
    let (s0_5, s1_5): (usize, usize) = (c0_5.iter().sum(), c1_5.iter().sum());
    let json = format!(
        "{{\n  \"schema_version\": \"ruchy-self-play-scorecard-v1\",\n  \"n_tasks\": {n},\n  \"k_hidden\": 8,\n  \"seed\": {seed},\n  \"commitment_sha256\": \"{SEALED_TEST_COMMITMENT_SHA256}\",\n  \"m1_apr_v2_sha256\": \"{m1_sha}\",\n  \"control_p1_total\": {s0},\n  \"trained_p1_total\": {s1},\n  \"control_p5_total\": {s0_5},\n  \"trained_p5_total\": {s1_5},\n  \"control_pass\": [{}],\n  \"trained_pass\": [{}],\n  \"control_pass5\": [{}],\n  \"trained_pass5\": [{}]\n}}\n",
        fmt_arr(&c0),
        fmt_arr(&c1),
        fmt_arr(&c0_5),
        fmt_arr(&c1_5),
    );
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("eval-scorecard mkdir: {e}"))?;
        }
    }
    std::fs::write(out_path, json.as_bytes()).map_err(|e| format!("eval-scorecard write: {e}"))?;
    Ok(format!(
        "{{\"ok\":true,\"n_tasks\":{n},\"control_p1\":{s0},\"trained_p1\":{s1},\"control_p5\":{s0_5},\"trained_p5\":{s1_5},\"m1_apr_v2_sha256\":\"{m1_sha}\"}}\n"
    ))
}
