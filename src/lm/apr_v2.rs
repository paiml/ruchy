//! Pure-`std` binary `APR\0` v2 container codec (`FALSIFY-RUCHY-06`, `APR-AUDIT-01`, `C-07`).
//!
//! Wire-compatible with `paiml/aprender` `crates/apr-format/src/v2/{header_impl.rs,tensor_index_impl.rs}`
//! (`origin/main` `31881470fa`):
//! - 64-byte header: `0..4` `b"APR\0"`, `4..6` `(2, 0)`, `6..8` `flags = 0x0400` (`LAYOUT_ROW_MAJOR`),
//!   `8..12` `tensor_count: u32` LE, `12..20` `metadata_offset: u64` LE (`64`),
//!   `20..24` `metadata_size: u32` LE, `24..32` `tensor_index_offset: u64` LE,
//!   `32..40` `data_offset: u64` LE (`% 64 == 0`), `40..44` header IEEE CRC32 (`[0..40] || [44..64]`),
//!   `44..64` reserved `[0u8; 20]`.
//! - Upstream JSON metadata keys (`architecture`, `hidden_size`, `num_layers`, `num_heads`,
//!   `max_position_embeddings`, `vocab_size`, `license`, `data_source`, `data_license`, `custom`).
//! - `TensorDType::F64 = 3`, 64-byte aligned `f64` LE payloads, materialized `lm_head.weight`
//!   (`nbytes > 0`, `#3903`), strict file-extent bounds (`#2612`), and trailing 4-byte IEEE CRC32.

use crate::why::why;
pub const MAGIC_V2: [u8; 4] = *b"APR\0";
pub const HEADER_SIZE_V2: usize = 64;
pub const FLAGS_ROW_MAJOR: u16 = 0x0400;
pub const DTYPE_F64: u8 = 3;
const ALIGN: usize = 64;

/// Standard IEEE 802.3 CRC32 (bit-exact with `apr_format::crc32::crc32`).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn align64(n: usize) -> usize {
    (n + (ALIGN - 1)) & !(ALIGN - 1)
}

#[derive(Clone, Debug)]
pub struct AprV2Tensor {
    pub name: String,
    pub shape: Vec<usize>,
    pub data: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct AprV2Meta {
    pub architecture: String,
    pub hidden_size: usize,
    pub num_layers: usize,
    pub num_heads: usize,
    pub max_position_embeddings: usize,
    pub vocab_size: usize,
    pub steps: u64,
    pub host_tuned: bool,
}

impl AprV2Meta {
    fn to_json(&self) -> String {
        format!(
            "{{\"architecture\":\"{}\",\"hidden_size\":{},\"num_layers\":{},\"num_heads\":{},\"max_position_embeddings\":{},\"vocab_size\":{},\"license\":\"MIT OR Apache-2.0\",\"data_source\":\"paiml/ruchy-corpus\",\"data_license\":\"MIT OR Apache-2.0\",\"custom\":{{\"ruchy_version\":\"{}\",\"steps\":{},\"host_tuned\":{}}}}}",
            self.architecture,
            self.hidden_size,
            self.num_layers,
            self.num_heads,
            self.max_position_embeddings,
            self.vocab_size,
            env!("CARGO_PKG_VERSION"),
            self.steps,
            self.host_tuned
        )
    }
}

fn header_crc(hdr: &[u8; HEADER_SIZE_V2]) -> u32 {
    let mut buf = [0u8; 60];
    buf[..40].copy_from_slice(&hdr[..40]);
    buf[40..60].copy_from_slice(&hdr[44..64]);
    crc32(&buf)
}

/// Serialize metadata + F64 tensors into a validated binary `APR\0` v2 container.
pub fn write_v2(meta: &AprV2Meta, tensors: &[AprV2Tensor]) -> Result<Vec<u8>, String> {
    if tensors.is_empty() {
        return Err("apr-v2: tensor list must be non-empty".into());
    }
    for t in tensors {
        let expected: usize = t.shape.iter().product();
        if t.data.is_empty() || t.data.len() != expected {
            return Err(format!(
                "apr-v2: tensor `{}` empty or shape mismatch",
                t.name
            ));
        }
        if t.data.iter().any(|x| !x.is_finite()) {
            return Err(format!("apr-v2: tensor `{}` contains NaN or Inf", t.name));
        }
    }

    let mut sorted: Vec<&AprV2Tensor> = tensors.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    for w in sorted.windows(2) {
        if w[0].name == w[1].name {
            return Err(format!("apr-v2: duplicate tensor `{}`", w[0].name));
        }
    }
    for t in &sorted {
        let elems = t
            .shape
            .iter()
            .try_fold(1usize, |acc, &d| acc.checked_mul(d))
            .ok_or_else(|| format!("apr-v2: shape overflow for `{}`", t.name))?;
        if elems != t.data.len() {
            return Err(format!(
                "apr-v2: shape product {elems} != data len {} for `{}`",
                t.data.len(),
                t.name
            ));
        }
    }

    let meta_bytes = meta.to_json().into_bytes();
    let meta_off = HEADER_SIZE_V2;
    let index_off = align64(meta_off + meta_bytes.len());

    // Build tensor index entries in strictly ascending name order (apr-format v0.82.0)
    let mut index_bytes = Vec::new();
    let mut rel_off = 0usize;
    let mut payload = Vec::new();
    for t in &sorted {
        let name_b = t.name.as_bytes();
        index_bytes.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        index_bytes.extend_from_slice(name_b);
        index_bytes.push(DTYPE_F64);
        index_bytes.push(t.shape.len() as u8);
        for &d in &t.shape {
            index_bytes.extend_from_slice(&(d as u64).to_le_bytes());
        }
        let nbytes = t.data.len() * 8;
        index_bytes.extend_from_slice(&(rel_off as u64).to_le_bytes());
        index_bytes.extend_from_slice(&(nbytes as u64).to_le_bytes());

        payload.resize(rel_off, 0);
        for &v in &t.data {
            payload.extend_from_slice(&v.to_le_bytes());
        }
        rel_off = align64(rel_off + nbytes);
    }
    payload.resize(rel_off, 0);

    let data_off = align64(index_off + index_bytes.len());
    let mut hdr = [0u8; HEADER_SIZE_V2];
    hdr[0..4].copy_from_slice(&MAGIC_V2);
    hdr[4] = 2;
    hdr[5] = 0;
    hdr[6..8].copy_from_slice(&FLAGS_ROW_MAJOR.to_le_bytes());
    hdr[8..12].copy_from_slice(&(tensors.len() as u32).to_le_bytes());
    hdr[12..20].copy_from_slice(&(meta_off as u64).to_le_bytes());
    hdr[20..24].copy_from_slice(&(meta_bytes.len() as u32).to_le_bytes());
    hdr[24..32].copy_from_slice(&(index_off as u64).to_le_bytes());
    hdr[32..40].copy_from_slice(&(data_off as u64).to_le_bytes());
    let hcrc = header_crc(&hdr);
    hdr[40..44].copy_from_slice(&hcrc.to_le_bytes());

    let mut out = Vec::with_capacity(data_off + payload.len() + 4);
    out.extend_from_slice(&hdr);
    out.extend_from_slice(&meta_bytes);
    out.resize(index_off, 0);
    out.extend_from_slice(&index_bytes);
    out.resize(data_off, 0);
    out.extend_from_slice(&payload);
    let fcrc = crc32(&out);
    out.extend_from_slice(&fcrc.to_le_bytes());
    Ok(out)
}

/// Strictly deserialize & validate a binary `APR\0` v2 container (rejecting v1 `APRN`,
/// bad header/footer CRC32, truncation, misalignment, 0-byte tensors, and NaN/Inf).
pub fn read_v2(bytes: &[u8]) -> Result<(crate::json::Json, Vec<AprV2Tensor>), String> {
    if bytes.len() < HEADER_SIZE_V2 + 4 {
        return Err("apr-v2: file too small".into());
    }
    let body_len = bytes.len() - 4;
    let footer_crc = u32::from_le_bytes(bytes[body_len..].try_into().unwrap());
    if crc32(&bytes[..body_len]) != footer_crc {
        return Err("apr-v2: trailing file CRC32 mismatch".into());
    }
    let hdr: [u8; HEADER_SIZE_V2] = bytes[..HEADER_SIZE_V2].try_into().unwrap();
    if hdr[0..4] != MAGIC_V2 {
        return Err("apr-v2: invalid magic (expected APR\\0; v1 APRN refused)".into());
    }
    if hdr[4] != 2 {
        return Err(format!("apr-v2: unsupported major version {}", hdr[4]));
    }
    let flags = u16::from_le_bytes(hdr[6..8].try_into().unwrap());
    if flags != FLAGS_ROW_MAJOR {
        return Err(format!("apr-v2: unsupported flags 0x{flags:04x}"));
    }
    let expected_hcrc = u32::from_le_bytes(hdr[40..44].try_into().unwrap());
    if header_crc(&hdr) != expected_hcrc {
        return Err("apr-v2: header CRC32 mismatch".into());
    }
    let tensor_count = u32::from_le_bytes(hdr[8..12].try_into().unwrap()) as usize;
    let meta_off = u64::from_le_bytes(hdr[12..20].try_into().unwrap()) as usize;
    let meta_size = u32::from_le_bytes(hdr[20..24].try_into().unwrap()) as usize;
    let index_off = u64::from_le_bytes(hdr[24..32].try_into().unwrap()) as usize;
    let data_off = u64::from_le_bytes(hdr[32..40].try_into().unwrap()) as usize;

    if tensor_count == 0
        || !data_off.is_multiple_of(ALIGN)
        || meta_off < HEADER_SIZE_V2
        || meta_off.saturating_add(meta_size) > index_off
        || index_off > data_off
        || data_off > body_len
    {
        return Err("apr-v2: invalid section offsets or alignment".into());
    }
    let meta_str = std::str::from_utf8(&bytes[meta_off..meta_off + meta_size])
        .map_err(|_| "apr-v2: invalid UTF-8 metadata".to_string())?;
    let meta_json = crate::json::read(meta_str).map_err(why("apr-v2: bad JSON"))?;

    let mut pos = index_off;
    let mut tensors = Vec::with_capacity(tensor_count);
    let mut prev_name: Option<String> = None;
    for _ in 0..tensor_count {
        if pos + 2 > data_off {
            return Err("apr-v2: truncated tensor index".into());
        }
        let nlen = u16::from_le_bytes(bytes[pos..pos + 2].try_into().unwrap()) as usize;
        pos += 2;
        if pos + nlen + 2 > data_off {
            return Err("apr-v2: truncated tensor name".into());
        }
        let name = std::str::from_utf8(&bytes[pos..pos + nlen])
            .map_err(|_| "apr-v2: non-UTF8 tensor name".to_string())?
            .to_string();
        if let Some(ref prev) = prev_name {
            if name <= *prev {
                return Err(format!(
                    "apr-v2: tensor index not strictly sorted (`{name}` after `{prev}`)"
                ));
            }
        }
        prev_name = Some(name.clone());
        pos += nlen;
        let dtype = bytes[pos];
        let ndim = bytes[pos + 1] as usize;
        pos += 2;
        if dtype != DTYPE_F64 || pos + ndim * 8 + 16 > data_off {
            return Err(format!(
                "apr-v2: unsupported dtype {dtype} or truncated dims"
            ));
        }
        let mut shape = Vec::with_capacity(ndim);
        for _ in 0..ndim {
            shape.push(u64::from_le_bytes(bytes[pos..pos + 8].try_into().unwrap()) as usize);
            pos += 8;
        }
        let rel_off = u64::from_le_bytes(bytes[pos..pos + 8].try_into().unwrap()) as usize;
        let nbytes = u64::from_le_bytes(bytes[pos + 8..pos + 16].try_into().unwrap()) as usize;
        pos += 16;
        let expected_elems = shape
            .iter()
            .try_fold(1usize, |acc, &d| acc.checked_mul(d))
            .ok_or_else(|| format!("apr-v2: shape overflow for `{name}`"))?;
        let start = data_off.saturating_add(rel_off);
        let end = start.saturating_add(nbytes);
        if nbytes == 0
            || !nbytes.is_multiple_of(8)
            || nbytes / 8 != expected_elems
            || end > body_len
        {
            return Err(format!(
                "apr-v2: tensor `{name}` out of bounds, empty, or shape mismatch"
            ));
        }
        let mut data = Vec::with_capacity(nbytes / 8);
        for &chunk in bytes[start..end].as_chunks::<8>().0 {
            let v = f64::from_le_bytes(chunk);
            if !v.is_finite() {
                return Err(format!("apr-v2: tensor `{name}` has NaN or Inf"));
            }
            data.push(v);
        }
        tensors.push(AprV2Tensor { name, shape, data });
    }
    Ok((meta_json, tensors))
}
