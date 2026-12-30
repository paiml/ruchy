//! Typed `apr-pretrain/v1` IR and multi-skin parsers (`.yaml`, `.ruchy`, `.en`).
//! Zero third-party crates, zero `unsafe`, deterministic canonical IR bytes + SHA-256.

use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Input skin supported by `RUCHY-PRETRAIN-001`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PretrainSkin {
    Yaml,
    Ruchy,
    English,
}

/// One domain weight inside a training stage, expressed in exact integer basis points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixtureWeight {
    pub domain: String,
    pub bps: u64,
}

/// One curriculum stage whose domain weights must conserve 10,000 basis points (100.00%).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageSpec {
    pub name: String,
    pub weights: Vec<MixtureWeight>,
}

/// Deterministic batch geometry (`PV-RUCHY-ML-002`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchGeometry {
    pub seq_len: u64,
    pub micro_batch_size: u64,
    pub dp_world_size: u64,
    pub global_batch_tokens: u64,
}

/// Warmup-Stable-Decay (WSD) schedule (`PV-RUCHY-ML-002`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WsdSchedule {
    pub warmup_steps: u64,
    pub decay_steps: u64,
    pub total_steps: u64,
}

/// Canonical typed IR for `apr-pretrain/v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PretrainIr {
    pub model_name: String,
    pub base_vocab_size: u64,
    pub vocab_size_aligned: u64,
    pub batch: BatchGeometry,
    pub wsd: WsdSchedule,
    pub stages: Vec<StageSpec>,
}

fn validate_stage(stage: &StageSpec) -> Result<(), String> {
    if stage.name.trim().is_empty() {
        return Err("pretrain: stage name must not be empty".to_string());
    }
    if stage.weights.is_empty() {
        return Err(format!(
            "pretrain: stage '{}' has 0 mixture weights",
            stage.name
        ));
    }
    let mut sum = 0u64;
    let mut seen_domains = BTreeSet::new();
    for w in &stage.weights {
        if w.domain.trim().is_empty() {
            return Err(format!("pretrain: empty domain in stage '{}'", stage.name));
        }
        if !seen_domains.insert(w.domain.as_str()) {
            return Err(format!(
                "pretrain: duplicate domain '{}' in stage '{}'",
                w.domain, stage.name
            ));
        }
        if w.bps == 0 {
            return Err(format!(
                "pretrain: zero weight for domain '{}' in stage '{}'",
                w.domain, stage.name
            ));
        }
        sum = sum
            .checked_add(w.bps)
            .ok_or_else(|| format!("pretrain: weight overflow in stage '{}'", stage.name))?;
    }
    if sum != 10_000 {
        return Err(format!(
            "pretrain: stage '{}' mixture sum is {sum} bps, expected exactly 10000",
            stage.name
        ));
    }
    Ok(())
}

impl PretrainIr {
    /// Enforce all four `PV-RUCHY-ML-002` pre-flight invariants.
    pub fn validate(&self) -> Result<(), String> {
        if self.model_name.trim().is_empty() {
            return Err("pretrain: model_name must not be empty".to_string());
        }
        self.validate_vocab()?;
        self.validate_batch()?;
        self.validate_wsd()?;
        if self.stages.is_empty() {
            return Err("pretrain: at least one stage is required".to_string());
        }
        let mut seen_stages = BTreeSet::new();
        for stage in &self.stages {
            if !seen_stages.insert(stage.name.as_str()) {
                return Err(format!("pretrain: duplicate stage name '{}'", stage.name));
            }
            validate_stage(stage)?;
        }
        Ok(())
    }

    fn validate_vocab(&self) -> Result<(), String> {
        if self.base_vocab_size == 0 {
            return Err("pretrain: base_vocab_size must be > 0".to_string());
        }
        if self.vocab_size_aligned < self.base_vocab_size {
            return Err(format!(
                "pretrain: vocab_size_aligned ({}) < base_vocab_size ({})",
                self.vocab_size_aligned, self.base_vocab_size
            ));
        }
        if !self.vocab_size_aligned.is_multiple_of(128) {
            return Err(format!(
                "pretrain: vocab_size_aligned ({}) is not a multiple of 128",
                self.vocab_size_aligned
            ));
        }
        Ok(())
    }

    fn validate_batch(&self) -> Result<(), String> {
        let b = self.batch;
        if b.seq_len == 0
            || b.micro_batch_size == 0
            || b.dp_world_size == 0
            || b.global_batch_tokens == 0
        {
            return Err("pretrain: all batch geometry dimensions must be > 0".to_string());
        }
        let step_unit = b
            .seq_len
            .checked_mul(b.micro_batch_size)
            .and_then(|v| v.checked_mul(b.dp_world_size))
            .ok_or_else(|| "pretrain: batch geometry multiplication overflow".to_string())?;
        if !b.global_batch_tokens.is_multiple_of(step_unit) {
            return Err(format!(
                "pretrain: global_batch_tokens ({}) not divisible by seq_len*micro_batch*dp ({step_unit})",
                b.global_batch_tokens
            ));
        }
        Ok(())
    }

    fn validate_wsd(&self) -> Result<(), String> {
        if self.wsd.total_steps == 0 {
            return Err("pretrain: total_steps must be > 0".to_string());
        }
        let wd = self
            .wsd
            .warmup_steps
            .checked_add(self.wsd.decay_steps)
            .ok_or_else(|| "pretrain: warmup_steps + decay_steps overflow".to_string())?;
        if wd >= self.wsd.total_steps {
            return Err(format!(
                "pretrain: warmup_steps ({}) + decay_steps ({}) must be < total_steps ({}) for positive plateau",
                self.wsd.warmup_steps, self.wsd.decay_steps, self.wsd.total_steps
            ));
        }
        Ok(())
    }

    /// Deterministic, length-prefixed canonical IR byte representation (independent of input skin).
    pub fn canonical_bytes(&self) -> Vec<u8> {
        fn push_lp(out: &mut Vec<u8>, tag: &str, val: &str) {
            out.extend_from_slice(tag.as_bytes());
            out.push(b':');
            out.extend_from_slice(val.len().to_string().as_bytes());
            out.push(b':');
            out.extend_from_slice(val.as_bytes());
            out.push(b'\n');
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"apr-pretrain/v1\n");
        push_lp(&mut out, "model", &self.model_name);
        let _ = std::io::Write::write_fmt(
            &mut out,
            format_args!(
                "base_vocab={}\naligned_vocab={}\nbatch={}:{}:{}:{}\nwsd={}:{}:{}\nstages={}\n",
                self.base_vocab_size,
                self.vocab_size_aligned,
                self.batch.seq_len,
                self.batch.micro_batch_size,
                self.batch.dp_world_size,
                self.batch.global_batch_tokens,
                self.wsd.warmup_steps,
                self.wsd.decay_steps,
                self.wsd.total_steps,
                self.stages.len()
            ),
        );
        for st in &self.stages {
            let mut weights = st.weights.clone();
            weights.sort_by(|a, b| a.domain.cmp(&b.domain).then_with(|| a.bps.cmp(&b.bps)));
            push_lp(&mut out, "stage", &st.name);
            let _ =
                std::io::Write::write_fmt(&mut out, format_args!("weights={}\n", weights.len()));
            for w in &weights {
                push_lp(&mut out, "domain", &w.domain);
                let _ = std::io::Write::write_fmt(&mut out, format_args!("bps={}\n", w.bps));
            }
        }
        out
    }

    /// FIPS SHA-256 hex digest of the canonical typed IR (`PV-RUCHY-ML-002`).
    pub fn ir_sha256_hex(&self) -> String {
        let bytes = self.canonical_bytes();
        let digest = crate::lean::sha256(&bytes);
        let mut hex = String::with_capacity(64);
        for b in digest {
            let _ = write!(hex, "{b:02x}");
        }
        hex
    }
}

/// Auto-detect skin from file extension (`.yaml`/`.yml`, `.ruchy`, `.en`).
pub fn detect_skin(path: &str) -> PretrainSkin {
    if path.ends_with(".ruchy") {
        PretrainSkin::Ruchy
    } else if path.ends_with(".en") || path.ends_with(".txt") {
        PretrainSkin::English
    } else {
        PretrainSkin::Yaml
    }
}

/// Parse a pre-training manifest in any supported skin into canonical `PretrainIr`.
pub fn parse_auto(path: &str, text: &str) -> Result<PretrainIr, String> {
    parse_skin(detect_skin(path), text)
}

/// Parse a pre-training manifest for an explicit skin.
pub fn parse_skin(skin: PretrainSkin, text: &str) -> Result<PretrainIr, String> {
    match skin {
        PretrainSkin::Yaml => parse_yaml(text),
        PretrainSkin::Ruchy => parse_ruchy(text),
        PretrainSkin::English => parse_english(text),
    }
}

#[derive(Default)]
struct Builder {
    model_name: Option<String>,
    base_vocab_size: Option<u64>,
    vocab_size_aligned: Option<u64>,
    seq_len: Option<u64>,
    micro_batch_size: Option<u64>,
    dp_world_size: Option<u64>,
    global_batch_tokens: Option<u64>,
    warmup_steps: Option<u64>,
    decay_steps: Option<u64>,
    total_steps: Option<u64>,
    stages: Vec<StageSpec>,
}

fn set_once<T>(slot: &mut Option<T>, key: &str, val: T) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("pretrain: duplicate key '{key}'"));
    }
    *slot = Some(val);
    Ok(())
}

impl Builder {
    fn set_kv(&mut self, key: &str, val: &str) -> Result<(), String> {
        let v = val.trim().trim_matches('"').trim_matches('\'');
        let parse_u64 = |k: &str| {
            v.replace('_', "")
                .parse::<u64>()
                .map_err(|_| format!("pretrain: invalid integer for {k}: '{v}'"))
        };
        match key {
            "model" | "model_name" => set_once(&mut self.model_name, "model_name", v.to_string())?,
            "base_vocab_size" => set_once(&mut self.base_vocab_size, key, parse_u64(key)?)?,
            "vocab_size_aligned" => set_once(&mut self.vocab_size_aligned, key, parse_u64(key)?)?,
            "seq_len" => set_once(&mut self.seq_len, key, parse_u64(key)?)?,
            "micro_batch_size" => set_once(&mut self.micro_batch_size, key, parse_u64(key)?)?,
            "dp_world_size" | "data_parallel_world_size" => {
                set_once(&mut self.dp_world_size, "dp_world_size", parse_u64(key)?)?
            }
            "global_batch_tokens" => set_once(&mut self.global_batch_tokens, key, parse_u64(key)?)?,
            "warmup_steps" => set_once(&mut self.warmup_steps, key, parse_u64(key)?)?,
            "decay_steps" => set_once(&mut self.decay_steps, key, parse_u64(key)?)?,
            "total_steps" => set_once(&mut self.total_steps, key, parse_u64(key)?)?,
            "schema" | "version" => {}
            other => return Err(format!("pretrain: unknown key '{other}'")),
        }
        Ok(())
    }

    fn finish(mut self) -> Result<PretrainIr, String> {
        let req =
            |opt: Option<u64>, name: &str| opt.ok_or_else(|| format!("pretrain: missing '{name}'"));
        for stage in &mut self.stages {
            stage.weights.sort_by(|a, b| a.domain.cmp(&b.domain));
        }
        Ok(PretrainIr {
            model_name: self
                .model_name
                .ok_or_else(|| "pretrain: missing 'model_name'".to_string())?,
            base_vocab_size: req(self.base_vocab_size, "base_vocab_size")?,
            vocab_size_aligned: req(self.vocab_size_aligned, "vocab_size_aligned")?,
            batch: BatchGeometry {
                seq_len: req(self.seq_len, "seq_len")?,
                micro_batch_size: req(self.micro_batch_size, "micro_batch_size")?,
                dp_world_size: req(self.dp_world_size, "dp_world_size")?,
                global_batch_tokens: req(self.global_batch_tokens, "global_batch_tokens")?,
            },
            wsd: WsdSchedule {
                warmup_steps: req(self.warmup_steps, "warmup_steps")?,
                decay_steps: req(self.decay_steps, "decay_steps")?,
                total_steps: req(self.total_steps, "total_steps")?,
            },
            stages: self.stages,
        })
    }
}

fn strip_comment<'a>(raw: &'a str, marker: &str) -> &'a str {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = raw.as_bytes();
    let m = marker.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && in_double {
            i += 2;
            continue;
        }
        if b == b'"' && !in_single {
            in_double = !in_double;
        } else if b == b'\'' && !in_double {
            in_single = !in_single;
        } else if !in_single && !in_double && bytes[i..].starts_with(m) {
            return &raw[..i];
        }
        i += 1;
    }
    raw
}

fn push_weight(b: &mut Builder, dom: &str, val: &str, skin: &str) -> Result<(), String> {
    let bps = val
        .trim()
        .trim_end_matches(',')
        .replace('_', "")
        .parse::<u64>()
        .map_err(|_| format!("pretrain {skin}: bad bps for '{dom}': '{val}'"))?;
    let cur = b
        .stages
        .last_mut()
        .ok_or_else(|| format!("pretrain {skin}: weight outside stage"))?;
    cur.weights.push(MixtureWeight {
        domain: dom.trim().trim_matches('"').trim_matches('\'').to_string(),
        bps,
    });
    Ok(())
}

fn parse_yaml_stage_line(
    b: &mut Builder,
    trimmed: &str,
    in_weights: &mut bool,
) -> Result<(), String> {
    if let Some(rest) = trimmed.strip_prefix("- name:") {
        *in_weights = false;
        let name = rest.trim().trim_matches('"').trim_matches('\'').to_string();
        b.stages.push(StageSpec {
            name,
            weights: Vec::new(),
        });
        return Ok(());
    }
    if trimmed == "weights:" {
        *in_weights = true;
        return Ok(());
    }
    if *in_weights {
        let (dom, val) = trimmed
            .split_once(':')
            .ok_or_else(|| format!("pretrain yaml: bad weight entry '{trimmed}'"))?;
        return push_weight(b, dom, val, "yaml");
    }
    Err(format!(
        "pretrain yaml: unexpected line in stages block: '{trimmed}'"
    ))
}

fn parse_yaml(text: &str) -> Result<PretrainIr, String> {
    let mut b = Builder::default();
    let mut in_stages = false;
    let mut in_weights = false;

    for raw in text.lines() {
        let line = strip_comment(raw, "#").trim_end();
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if line.len() == line.trim_start().len() {
            in_stages = trimmed == "stages:";
            in_weights = false;
            if !in_stages {
                let (k, v) = trimmed.split_once(':').ok_or_else(|| {
                    format!("pretrain yaml: expected key: value, got '{trimmed}'")
                })?;
                b.set_kv(k.trim(), v.trim())?;
            }
        } else if in_stages {
            parse_yaml_stage_line(&mut b, trimmed, &mut in_weights)?;
        } else {
            return Err(format!(
                "pretrain yaml: unexpected indented line outside stages: '{trimmed}'"
            ));
        }
    }
    b.finish()
}

fn parse_ruchy(text: &str) -> Result<PretrainIr, String> {
    let mut b = Builder::default();
    let mut in_stage = false;

    for raw in text.lines() {
        let line = strip_comment(raw, "--").trim();
        if line.is_empty() || line == "pretrain {" {
            continue;
        }
        if line == "}" {
            in_stage = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix("stage ") {
            let name = rest
                .trim_end_matches('{')
                .trim()
                .trim_matches('"')
                .to_string();
            b.stages.push(StageSpec {
                name,
                weights: Vec::new(),
            });
            in_stage = true;
            continue;
        }
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| format!("pretrain ruchy: expected key = value, got '{line}'"))?;
        if in_stage {
            push_weight(&mut b, k, v, "ruchy")?;
        } else {
            b.set_kv(k.trim(), v.trim().trim_end_matches(','))?;
        }
    }
    b.finish()
}

fn parse_english_stage(b: &mut Builder, rest: &str) -> Result<(), String> {
    let (name, wlist) = rest
        .split_once(':')
        .ok_or_else(|| format!("pretrain en: expected 'Stage <name>: ...', got '{rest}'"))?;
    let mut weights = Vec::new();
    for item in wlist.split(',') {
        let parts: Vec<&str> = item.split_whitespace().collect();
        if parts.len() != 2 {
            return Err(format!("pretrain en: bad weight '{item}'"));
        }
        let bps = parts[1]
            .replace('_', "")
            .parse::<u64>()
            .map_err(|_| format!("pretrain en: bad bps '{}'", parts[1]))?;
        weights.push(MixtureWeight {
            domain: parts[0].trim_matches('"').trim_matches('\'').to_string(),
            bps,
        });
    }
    b.stages.push(StageSpec {
        name: name.trim().trim_matches('"').trim_matches('\'').to_string(),
        weights,
    });
    Ok(())
}

fn parse_english_vocab(b: &mut Builder, rest: &str) -> Result<(), String> {
    let parts: Vec<&str> = rest.split(" aligned to ").collect();
    if parts.len() != 2 {
        return Err(format!("pretrain en: bad Vocab clause '{rest}'"));
    }
    b.set_kv("base_vocab_size", parts[0])?;
    b.set_kv("vocab_size_aligned", parts[1])
}

fn parse_english_batch(b: &mut Builder, rest: &str) -> Result<(), String> {
    let toks: Vec<&str> = rest.split_whitespace().collect();
    let [a, seq, c, micro, e, dp, g, global] = toks.as_slice() else {
        return Err(format!("pretrain en: bad Batch clause '{rest}'"));
    };
    if (*a, *c, *e, *g) != ("seq", "micro", "dp", "global") {
        return Err(format!("pretrain en: bad Batch labels '{rest}'"));
    }
    b.set_kv("seq_len", seq)?;
    b.set_kv("micro_batch_size", micro)?;
    b.set_kv("dp_world_size", dp)?;
    b.set_kv("global_batch_tokens", global)
}

fn parse_english_schedule(b: &mut Builder, rest: &str) -> Result<(), String> {
    let toks: Vec<&str> = rest.split_whitespace().collect();
    let [a, w, c, d, e, tot] = toks.as_slice() else {
        return Err(format!("pretrain en: bad Schedule clause '{rest}'"));
    };
    if (*a, *c, *e) != ("warmup", "decay", "total") {
        return Err(format!("pretrain en: bad Schedule labels '{rest}'"));
    }
    b.set_kv("warmup_steps", w)?;
    b.set_kv("decay_steps", d)?;
    b.set_kv("total_steps", tot)
}

fn parse_english_sentence(b: &mut Builder, line: &str) -> Result<(), String> {
    let Some((head, rest)) = line.split_once(' ') else {
        return Err(format!("pretrain en: unrecognized sentence '{line}'"));
    };
    match head {
        "Model" => b.set_kv("model_name", rest),
        "Vocab" => parse_english_vocab(b, rest),
        "Batch" => parse_english_batch(b, rest),
        "Schedule" => parse_english_schedule(b, rest),
        "Stage" => parse_english_stage(b, rest),
        _ => Err(format!("pretrain en: unrecognized sentence '{line}'")),
    }
}

fn parse_english(text: &str) -> Result<PretrainIr, String> {
    let mut b = Builder::default();
    for raw in text.lines() {
        let line = strip_comment(raw, "#").trim().trim_end_matches('.');
        if !line.is_empty() {
            parse_english_sentence(&mut b, line)?;
        }
    }
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_YAML: &str = "\
schema: apr-pretrain/v1
model_name: ruchy-7b-sovereign
base_vocab_size: 151936
vocab_size_aligned: 152064
seq_len: 4096
micro_batch_size: 2
dp_world_size: 8
global_batch_tokens: 262144
warmup_steps: 1000
decay_steps: 2000
total_steps: 10000
stages:
  - name: foundation
    weights:
      code: 5500
      math: 2500
      web: 1500
      docs: 500
";

    const SAMPLE_RUCHY: &str = "\
pretrain {
  model_name = \"ruchy-7b-sovereign\"
  base_vocab_size = 151936
  vocab_size_aligned = 152064
  seq_len = 4096
  micro_batch_size = 2
  dp_world_size = 8
  global_batch_tokens = 262144
  warmup_steps = 1000
  decay_steps = 2000
  total_steps = 10000
  stage \"foundation\" {
    docs = 500
    web = 1500
    math = 2500
    code = 5500
  }
}
";

    const SAMPLE_EN: &str = "\
Model ruchy-7b-sovereign.
Vocab 151936 aligned to 152064.
Batch seq 4096 micro 2 dp 8 global 262144.
Schedule warmup 1000 decay 2000 total 10000.
Stage foundation: math 2500, code 5500, docs 500, web 1500.
";

    #[test]
    fn three_skins_lower_to_byte_identical_ir_and_sha256() {
        let y = parse_skin(PretrainSkin::Yaml, SAMPLE_YAML).expect("yaml");
        let r = parse_skin(PretrainSkin::Ruchy, SAMPLE_RUCHY).expect("ruchy");
        let e = parse_skin(PretrainSkin::English, SAMPLE_EN).expect("english");
        y.validate().expect("yaml valid");
        r.validate().expect("ruchy valid");
        e.validate().expect("english valid");
        assert_eq!(y.canonical_bytes(), r.canonical_bytes());
        assert_eq!(y.canonical_bytes(), e.canonical_bytes());
        assert_eq!(y.ir_sha256_hex(), r.ir_sha256_hex());
        assert_eq!(y.ir_sha256_hex(), e.ir_sha256_hex());
        println!("PV-RUCHY-ML-002 3-skin IR SHA-256 = {}", y.ir_sha256_hex());
    }

    #[test]
    fn falsify_mixture_sum_not_10000_rejected() {
        let bad = SAMPLE_YAML.replace("docs: 500", "docs: 499");
        let ir = parse_skin(PretrainSkin::Yaml, &bad).expect("parse");
        assert!(ir.validate().is_err());
    }

    #[test]
    fn falsify_unaligned_vocab_rejected() {
        let bad = SAMPLE_YAML.replace("vocab_size_aligned: 152064", "vocab_size_aligned: 152065");
        let ir = parse_skin(PretrainSkin::Yaml, &bad).expect("parse");
        assert!(ir.validate().is_err());
    }

    #[test]
    fn falsify_indivisible_batch_geometry_rejected() {
        let bad = SAMPLE_YAML.replace("global_batch_tokens: 262144", "global_batch_tokens: 262145");
        let ir = parse_skin(PretrainSkin::Yaml, &bad).expect("parse");
        assert!(ir.validate().is_err());
    }

    #[test]
    fn falsify_zero_plateau_wsd_rejected() {
        let bad = SAMPLE_YAML.replace("decay_steps: 2000", "decay_steps: 9000");
        let ir = parse_skin(PretrainSkin::Yaml, &bad).expect("parse");
        assert!(ir.validate().is_err());
    }

    #[test]
    fn falsify_duplicate_domain_and_stage_rejected() {
        let dup_domain = SAMPLE_YAML.replace("docs: 500", "code: 500");
        let ir = parse_skin(PretrainSkin::Yaml, &dup_domain).expect("parse");
        assert!(ir.validate().is_err());

        let dup_stage =
            format!("{SAMPLE_YAML}  - name: foundation\n    weights:\n      code: 10000\n");
        let ir2 = parse_skin(PretrainSkin::Yaml, &dup_stage).expect("parse");
        assert!(ir2.validate().is_err());
    }

    #[test]
    fn falsify_malformed_yaml_and_duplicate_key_rejected() {
        let bad_indent = format!("  stray_key: 1\n{SAMPLE_YAML}");
        assert!(parse_skin(PretrainSkin::Yaml, &bad_indent).is_err());

        let bad_stage_key = SAMPLE_YAML.replace("weights:", "weight:");
        assert!(parse_skin(PretrainSkin::Yaml, &bad_stage_key).is_err());

        let dup_key = format!("{SAMPLE_YAML}seq_len: 2048\n");
        assert!(parse_skin(PretrainSkin::Yaml, &dup_key).is_err());
    }

    #[test]
    fn canonical_bytes_prevent_delimiter_collisions() {
        let mut a = parse_skin(PretrainSkin::Yaml, SAMPLE_YAML).expect("parse");
        let mut b = a.clone();
        a.stages = vec![StageSpec {
            name: "x|a=5000".to_string(),
            weights: vec![MixtureWeight {
                domain: "b".to_string(),
                bps: 10_000,
            }],
        }];
        b.stages = vec![StageSpec {
            name: "x".to_string(),
            weights: vec![MixtureWeight {
                domain: "a=5000|b".to_string(),
                bps: 10_000,
            }],
        }];
        assert_ne!(a.canonical_bytes(), b.canonical_bytes());
        assert_ne!(a.ir_sha256_hex(), b.ir_sha256_hex());
    }
}
