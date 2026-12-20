//! Compact deterministic causal Transformer LM (`det_math`, zero FMA, single-threaded).
//! Produces byte-identical `.apr` SHA-256 weights on x86-64 and ARM64 Linux.

use crate::det_math::{exp_f64, ln_f64, tanh_f64};

pub const VOCAB: usize = 128;
pub const D: usize = 16;
pub const HEADS: usize = 2;
pub const HD: usize = D / HEADS;
pub const FF: usize = 32;
pub const CTX: usize = 16;

const KW: [&str; 30] = [
    "def ",
    "let ",
    "mut ",
    "for ",
    "in ",
    "do\n",
    "if ",
    "then ",
    "else ",
    "requires ",
    "ensures ",
    "total ",
    "export ",
    "Int",
    "Nat",
    "f64",
    "Vec ",
    " := ",
    " -> ",
    "..",
    "return ",
    "true",
    "false",
    "main",
    "body:",
    "args:",
    "returns:",
    "def:",
    "  ",
    "\n",
];

/// Deterministic lexer-aligned encoder (`0=<bos>`, `1=<eos>`, `2..32=keywords`, `32..127=ASCII`, `127=\n`).
pub fn encode(src: &str) -> Vec<usize> {
    let mut out = vec![0usize];
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &bytes[i..];
        let mut matched = None;
        for (k, kw) in KW.iter().enumerate() {
            if rest.starts_with(kw.as_bytes()) {
                matched = Some((k + 2, kw.len()));
                break;
            }
        }
        if let Some((tok, step)) = matched {
            out.push(tok);
            i += step;
        } else {
            let b = bytes[i];
            let tok = if (32..127).contains(&b) {
                b as usize
            } else if b == 10 {
                127
            } else {
                32
            };
            out.push(tok);
            i += 1;
        }
    }
    out.push(1);
    out
}

pub fn decode(tokens: &[usize]) -> String {
    let mut s = String::new();
    for &t in tokens {
        match t {
            0 | 1 => {}
            2..=31 => s.push_str(KW[t - 2]),
            32..=126 => s.push(t as u8 as char),
            127 => s.push('\n'),
            _ => {}
        }
    }
    s
}

/// Parameter layout offsets in flat `params: Vec<f64>`.
const OFF_EMB: usize = 0;
const OFF_POS: usize = OFF_EMB + VOCAB * D;
const OFF_WQ: usize = OFF_POS + CTX * D;
const OFF_WK: usize = OFF_WQ + D * D;
const OFF_WV: usize = OFF_WK + D * D;
const OFF_WO: usize = OFF_WV + D * D;
const OFF_FF1: usize = OFF_WO + D * D;
const OFF_FF2: usize = OFF_FF1 + D * FF;
const OFF_HEAD: usize = OFF_FF2 + FF * D;
pub const N_PARAMS: usize = OFF_HEAD + D * VOCAB;

#[derive(Clone, Debug)]
pub struct TinyLm {
    pub params: Vec<f64>,
    pub steps: u64,
}

impl TinyLm {
    pub fn new(seed: u64) -> Self {
        let mut s = seed ^ 0x9E37_79B9_7F4A_7C15;
        let mut params = Vec::with_capacity(N_PARAMS);
        for _ in 0..N_PARAMS {
            s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = s;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            let u = ((z >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
            params.push((u - 0.5) * 0.2);
        }
        Self { params, steps: 0 }
    }

    /// Exact forward cross-entropy loss and analytic gradient over `tokens` (`len >= 2`, `<= CTX + 1`).
    pub fn forward_loss_and_grad(&self, tokens: &[usize]) -> (f64, Vec<f64>) {
        let t_len = (tokens.len().saturating_sub(1)).min(CTX);
        let mut g = vec![0.0_f64; N_PARAMS];
        if t_len == 0 {
            return (0.0, g);
        }
        let p = &self.params;
        // 1. Embeddings: x[t][d] = emb[tok] + pos[t]
        let mut x = vec![0.0_f64; t_len * D];
        for t in 0..t_len {
            let tok = tokens[t].min(VOCAB - 1);
            for d in 0..D {
                x[t * D + d] = p[OFF_EMB + tok * D + d] + p[OFF_POS + t * D + d];
            }
        }
        // 2. Q, K, V projections
        let mut q = vec![0.0_f64; t_len * D];
        let mut k = vec![0.0_f64; t_len * D];
        let mut v = vec![0.0_f64; t_len * D];
        for t in 0..t_len {
            for j in 0..D {
                let (mut sq, mut sk, mut sv) = (0.0, 0.0, 0.0);
                for i in 0..D {
                    let xv = x[t * D + i];
                    sq += xv * p[OFF_WQ + i * D + j];
                    sk += xv * p[OFF_WK + i * D + j];
                    sv += xv * p[OFF_WV + i * D + j];
                }
                q[t * D + j] = sq;
                k[t * D + j] = sk;
                v[t * D + j] = sv;
            }
        }
        // 3. Multi-head causal self-attention
        let inv_sqrt_hd = 1.0 / crate::det_math::sqrt_f64(HD as f64);
        let mut attn = vec![0.0_f64; HEADS * t_len * t_len];
        let mut ctx = vec![0.0_f64; t_len * D];
        for h in 0..HEADS {
            for t in 0..t_len {
                let mut scores = [0.0_f64; CTX];
                let mut mx = f64::NEG_INFINITY;
                for s in 0..=t {
                    let mut dot = 0.0;
                    for d in 0..HD {
                        dot += q[t * D + h * HD + d] * k[s * D + h * HD + d];
                    }
                    scores[s] = dot * inv_sqrt_hd;
                    if scores[s] > mx {
                        mx = scores[s];
                    }
                }
                let mut sum = 0.0;
                for sc in scores.iter_mut().take(t + 1) {
                    *sc = exp_f64(*sc - mx);
                    sum += *sc;
                }
                for s in 0..=t {
                    let w = scores[s] / sum;
                    attn[(h * t_len + t) * t_len + s] = w;
                    for d in 0..HD {
                        ctx[t * D + h * HD + d] += w * v[s * D + h * HD + d];
                    }
                }
            }
        }
        // 4. Output projection + residual: h1 = x + ctx @ Wo
        let mut h1 = x.clone();
        for t in 0..t_len {
            for j in 0..D {
                let mut s = 0.0;
                for i in 0..D {
                    s += ctx[t * D + i] * p[OFF_WO + i * D + j];
                }
                h1[t * D + j] += s;
            }
        }
        // 5. FFN with det_math tanh + residual: h2 = h1 + tanh(h1 @ Wff1) @ Wff2
        let mut ff_act = vec![0.0_f64; t_len * FF];
        let mut h2 = h1.clone();
        for t in 0..t_len {
            for j in 0..FF {
                let mut s = 0.0;
                for i in 0..D {
                    s += h1[t * D + i] * p[OFF_FF1 + i * FF + j];
                }
                ff_act[t * FF + j] = tanh_f64(s);
            }
            for j in 0..D {
                let mut s = 0.0;
                for i in 0..FF {
                    s += ff_act[t * FF + i] * p[OFF_FF2 + i * D + j];
                }
                h2[t * D + j] += s;
            }
        }
        // 6. LM head logits + softmax cross-entropy loss
        let inv_t = 1.0 / (t_len as f64);
        let mut loss = 0.0;
        let mut dh2 = vec![0.0_f64; t_len * D];
        for t in 0..t_len {
            let mut logits = [0.0_f64; VOCAB];
            let mut mx = f64::NEG_INFINITY;
            for v_id in 0..VOCAB {
                let mut s = 0.0;
                for i in 0..D {
                    s += h2[t * D + i] * p[OFF_HEAD + i * VOCAB + v_id];
                }
                logits[v_id] = s;
                if s > mx {
                    mx = s;
                }
            }
            let mut sum = 0.0;
            for l in &mut logits {
                *l = exp_f64(*l - mx);
                sum += *l;
            }
            let target = tokens[t + 1].min(VOCAB - 1);
            let prob_t = (logits[target] / sum).max(1e-30);
            loss -= ln_f64(prob_t) * inv_t;
            for v_id in 0..VOCAB {
                let dl = (logits[v_id] / sum - if v_id == target { 1.0 } else { 0.0 }) * inv_t;
                for i in 0..D {
                    g[OFF_HEAD + i * VOCAB + v_id] += h2[t * D + i] * dl;
                    dh2[t * D + i] += p[OFF_HEAD + i * VOCAB + v_id] * dl;
                }
            }
        }
        // 7. Backward through FFN + residual
        let mut dh1 = dh2.clone();
        for t in 0..t_len {
            let mut dff = [0.0_f64; FF];
            for i in 0..FF {
                let mut s = 0.0;
                for j in 0..D {
                    g[OFF_FF2 + i * D + j] += ff_act[t * FF + i] * dh2[t * D + j];
                    s += p[OFF_FF2 + i * D + j] * dh2[t * D + j];
                }
                let a = ff_act[t * FF + i];
                dff[i] = s * (1.0 - a * a);
            }
            for i in 0..D {
                for j in 0..FF {
                    g[OFF_FF1 + i * FF + j] += h1[t * D + i] * dff[j];
                    dh1[t * D + i] += p[OFF_FF1 + i * FF + j] * dff[j];
                }
            }
        }
        // 8. Backward through Wo + residual
        let mut dx = dh1.clone();
        let mut dctx = vec![0.0_f64; t_len * D];
        for t in 0..t_len {
            for i in 0..D {
                for j in 0..D {
                    g[OFF_WO + i * D + j] += ctx[t * D + i] * dh1[t * D + j];
                    dctx[t * D + i] += p[OFF_WO + i * D + j] * dh1[t * D + j];
                }
            }
        }
        // 9. Backward through causal attention
        let mut dq = vec![0.0_f64; t_len * D];
        let mut dk = vec![0.0_f64; t_len * D];
        let mut dv = vec![0.0_f64; t_len * D];
        for h in 0..HEADS {
            for t in 0..t_len {
                let mut dw = [0.0_f64; CTX];
                let mut dot_wdw = 0.0;
                for s in 0..=t {
                    let w = attn[(h * t_len + t) * t_len + s];
                    let mut acc = 0.0;
                    for d in 0..HD {
                        let dc = dctx[t * D + h * HD + d];
                        acc += dc * v[s * D + h * HD + d];
                        dv[s * D + h * HD + d] += w * dc;
                    }
                    dw[s] = acc;
                    dot_wdw += w * acc;
                }
                for s in 0..=t {
                    let w = attn[(h * t_len + t) * t_len + s];
                    let dscore = w * (dw[s] - dot_wdw) * inv_sqrt_hd;
                    for d in 0..HD {
                        dq[t * D + h * HD + d] += dscore * k[s * D + h * HD + d];
                        dk[s * D + h * HD + d] += dscore * q[t * D + h * HD + d];
                    }
                }
            }
        }
        // 10. Backward through Q, K, V + embeddings
        for t in 0..t_len {
            for i in 0..D {
                let xv = x[t * D + i];
                for j in 0..D {
                    g[OFF_WQ + i * D + j] += xv * dq[t * D + j];
                    g[OFF_WK + i * D + j] += xv * dk[t * D + j];
                    g[OFF_WV + i * D + j] += xv * dv[t * D + j];
                    dx[t * D + i] += p[OFF_WQ + i * D + j] * dq[t * D + j]
                        + p[OFF_WK + i * D + j] * dk[t * D + j]
                        + p[OFF_WV + i * D + j] * dv[t * D + j];
                }
            }
            let tok = tokens[t].min(VOCAB - 1);
            for d in 0..D {
                g[OFF_EMB + tok * D + d] += dx[t * D + d];
                g[OFF_POS + t * D + d] += dx[t * D + d];
            }
        }
        (loss, g)
    }

    pub fn step_sgd(&mut self, grads: &[f64], lr: f64) -> bool {
        if !lr.is_finite()
            || grads.len() != self.params.len()
            || grads.iter().any(|g| !g.is_finite())
        {
            return false;
        }
        for (w, &gr) in self.params.iter_mut().zip(grads.iter()) {
            let next = *w - lr * gr.clamp(-5.0, 5.0);
            if !next.is_finite() {
                return false;
            }
            *w = next;
        }
        self.steps += 1;
        true
    }

    pub fn next_token_greedy(&self, prefix: &[usize]) -> (usize, f64) {
        let slice = &prefix[prefix.len().saturating_sub(CTX)..];
        let (t_len, p) = (slice.len(), &self.params);
        let (mut x, mut q, mut k, mut v) = (
            vec![0.0; t_len * D],
            vec![0.0; t_len * D],
            vec![0.0; t_len * D],
            vec![0.0; t_len * D],
        );
        for t in 0..t_len {
            let tok = slice[t].min(VOCAB - 1);
            for d in 0..D {
                x[t * D + d] = p[OFF_EMB + tok * D + d] + p[OFF_POS + t * D + d];
            }
            for j in 0..D {
                for i in 0..D {
                    let xv = x[t * D + i];
                    q[t * D + j] += xv * p[OFF_WQ + i * D + j];
                    k[t * D + j] += xv * p[OFF_WK + i * D + j];
                    v[t * D + j] += xv * p[OFF_WV + i * D + j];
                }
            }
        }
        let (t, inv_s) = (t_len - 1, 1.0 / crate::det_math::sqrt_f64(HD as f64));
        let mut ctx = [0.0_f64; D];
        for h in 0..HEADS {
            let mut sc = [0.0_f64; CTX];
            let mut mx = f64::NEG_INFINITY;
            for s_i in 0..=t {
                for d in 0..HD {
                    sc[s_i] += q[t * D + h * HD + d] * k[s_i * D + h * HD + d];
                }
                sc[s_i] *= inv_s;
                if sc[s_i] > mx {
                    mx = sc[s_i];
                }
            }
            let sum: f64 = (0..=t)
                .map(|i| {
                    sc[i] = exp_f64(sc[i] - mx);
                    sc[i]
                })
                .sum();
            for s_i in 0..=t {
                let w = sc[s_i] / sum;
                for d in 0..HD {
                    ctx[h * HD + d] += w * v[s_i * D + h * HD + d];
                }
            }
        }
        let mut h1 = [0.0_f64; D];
        for j in 0..D {
            h1[j] = x[t * D + j] + (0..D).map(|i| ctx[i] * p[OFF_WO + i * D + j]).sum::<f64>();
        }
        let mut ffa = [0.0_f64; FF];
        for j in 0..FF {
            ffa[j] = tanh_f64((0..D).map(|i| h1[i] * p[OFF_FF1 + i * FF + j]).sum());
        }
        let mut h2 = h1;
        for j in 0..D {
            h2[j] += (0..FF)
                .map(|i| ffa[i] * p[OFF_FF2 + i * D + j])
                .sum::<f64>();
        }
        let (mut logits, mut mx, mut best) = ([0.0_f64; VOCAB], f64::NEG_INFINITY, 1usize);
        for v_id in 0..VOCAB {
            let s: f64 = (0..D).map(|i| h2[i] * p[OFF_HEAD + i * VOCAB + v_id]).sum();
            logits[v_id] = s;
            if s > mx {
                mx = s;
                best = v_id;
            }
        }
        let sum: f64 = logits.iter().map(|&l| exp_f64(l - mx)).sum();
        (best, ln_f64((exp_f64(logits[best] - mx) / sum).max(1e-30)))
    }

    pub fn complete(&self, prompt: &str, max_tokens: usize) -> (String, f64) {
        let mut toks = encode(prompt);
        toks.pop(); // drop trailing <eos>
        let mut gen = Vec::new();
        let mut lp = 0.0;
        for _ in 0..max_tokens.min(64) {
            let (next, p) = self.next_token_greedy(&toks);
            if next == 1 {
                break;
            }
            toks.push(next);
            gen.push(next);
            lp += p;
        }
        (decode(&gen), lp)
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn to_apr_text(&self) -> String {
        use std::fmt::Write as _;
        let mut body = format!(
            "schema: aprender-lm-v1\nvocab: {VOCAB}\nd_model: {D}\nheads: {HEADS}\nctx: {CTX}\nsteps: {}\nweights: ",
            self.steps
        );
        for (i, w) in self.params.iter().enumerate() {
            if i > 0 {
                body.push(',');
            }
            let _ = write!(body, "{:016x}", w.to_bits());
        }
        body.push('\n');
        let digest = crate::lean::sha256(body.as_bytes());
        let mut sha = String::with_capacity(64);
        for b in digest {
            let _ = write!(sha, "{b:02x}");
        }
        format!("{body}sha256: {sha}\n")
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn from_apr_text(text: &str) -> Result<(Self, String), String> {
        use std::fmt::Write as _;
        let (body, sha_line) = text
            .rsplit_once("sha256: ")
            .ok_or_else(|| "lm refused: missing sha256 footer".to_string())?;
        let expected = sha_line.trim();
        let mut actual = String::with_capacity(64);
        for b in crate::lean::sha256(body.as_bytes()) {
            let _ = write!(actual, "{b:02x}");
        }
        if actual != expected {
            return Err(format!(
                "lm refused: SHA-256 mismatch (expected {expected}, got {actual})"
            ));
        }
        let (mut schema, mut steps, mut params) = (String::new(), 0u64, Vec::new());
        for line in body.lines() {
            if let Some(v) = line.strip_prefix("schema: ") {
                schema = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("steps: ") {
                steps = v
                    .trim()
                    .parse()
                    .map_err(|_| "lm refused: invalid steps".to_string())?;
            } else if let Some(v) = line.strip_prefix("weights: ") {
                params = v
                    .trim()
                    .split(",")
                    .map(|h| {
                        u64::from_str_radix(h, 16)
                            .map(f64::from_bits)
                            .map_err(|_| "lm refused: invalid hex weight".to_string())
                    })
                    .collect::<Result<Vec<f64>, _>>()?;
            }
        }
        if schema != "aprender-lm-v1"
            || params.len() != N_PARAMS
            || params.iter().any(|x| !x.is_finite())
        {
            return Err(
                "lm refused: invalid schema, param count, or non-finite weight".to_string(),
            );
        }
        Ok((Self { params, steps }, actual))
    }
}
