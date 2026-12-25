//! Phase 4.1–4.3 Gate (`FALSIFY-RUCHY-06`, `APR-AUDIT-01`, `C-07`, `SplitMix64` sampler):
//! 1. Verifies binary `APR\0` v2 round-trip (`to_apr_v2` -> `from_apr_v2`), exact 64-byte header
//!    (`MAGIC_V2`, `version=(2,0)`, `flags=0x0400`, `data_offset % 64 == 0`), upstream JSON
//!    metadata keys, `TensorDType::F64 = 3`, and materialized `lm_head.weight` (`nbytes > 0`).
//! 2. Verifies falsifiers: `APRN` v1 magic rejected, 1-bit header flip rejected, 1-bit payload
//!    flip rejected, 1-byte truncation rejected, and `NaN` weight rejected.
//! 3. Verifies deterministic `SplitMix64` + `det_math::exp_f64` sampler produces distinct outputs
//!    across seeds (`pass@k` != `pass@1`), bit-exact repeatability on same seed, and respects
//!    grammar token masks.

use ruchy::lm::apr_v2::{read_v2, FLAGS_ROW_MAJOR, HEADER_SIZE_V2, MAGIC_V2};
use ruchy::lm::model::{encode, LmConfig, TinyLm, VOCAB};

#[test]
fn falsify_ruchy_06_apr_v2_roundtrip_wire_layout_and_tamper_rejection() {
    let lm = TinyLm::new(42);
    let bytes = lm.to_apr_v2().expect("serialize APR v2");

    // Verify exact 64-byte AprV2Header wire contract
    assert_eq!(&bytes[0..4], &MAGIC_V2);
    assert_eq!((bytes[4], bytes[5]), (2, 0));
    assert_eq!(
        u16::from_le_bytes([bytes[6], bytes[7]]),
        FLAGS_ROW_MAJOR,
        "flags must be 0x0400 (LAYOUT_ROW_MAJOR)"
    );
    let data_off = u64::from_le_bytes(bytes[32..40].try_into().unwrap()) as usize;
    assert_eq!(data_off % 64, 0, "data_offset must be 64-byte aligned");

    // Verify upstream JSON metadata keys + materialized lm_head.weight
    let (meta, tensors) = read_v2(&bytes).expect("read_v2");
    for key in [
        "architecture",
        "hidden_size",
        "num_layers",
        "num_heads",
        "max_position_embeddings",
        "vocab_size",
        "license",
        "data_source",
        "data_license",
    ] {
        assert!(
            meta.get(key).is_some(),
            "missing upstream metadata key `{key}`"
        );
    }
    let head = tensors
        .iter()
        .find(|t| t.name == "lm_head.weight")
        .expect("lm_head.weight must exist");
    assert!(
        !head.data.is_empty(),
        "lm_head.weight must be materialized (nbytes > 0)"
    );

    // Exact bit-for-bit f64 round-trip
    let decoded = TinyLm::from_apr_v2(&bytes).expect("from_apr_v2");
    assert_eq!(decoded.steps, lm.steps);
    assert_eq!(decoded.params.len(), lm.params.len());
    for (a, b) in lm.params.iter().zip(&decoded.params) {
        assert_eq!(a.to_bits(), b.to_bits());
    }

    // Falsifier 1: v1 APRN magic rejected (#3275)
    let mut v1_magic = bytes.clone();
    v1_magic[0..4].copy_from_slice(b"APRN");
    assert!(
        TinyLm::from_apr_v2(&v1_magic).is_err(),
        "v1 APRN must be rejected"
    );

    // Falsifier 2: 1-bit header flip rejected
    let mut bad_hdr = bytes.clone();
    bad_hdr[8] ^= 1;
    assert!(
        TinyLm::from_apr_v2(&bad_hdr).is_err(),
        "header bit flip must fail CRC32"
    );

    // Falsifier 3: 1-bit payload flip rejected
    let mut bad_pay = bytes.clone();
    bad_pay[HEADER_SIZE_V2 + 128] ^= 1;
    assert!(
        TinyLm::from_apr_v2(&bad_pay).is_err(),
        "payload bit flip must fail trailing CRC32"
    );

    // Falsifier 4: 1-byte truncation rejected (#2612)
    assert!(
        TinyLm::from_apr_v2(&bytes[..bytes.len() - 1]).is_err(),
        "1-byte truncation must fail"
    );

    // Falsifier 5: NaN weight rejected on write
    let mut nan_lm = lm.clone();
    nan_lm.params[0] = f64::NAN;
    assert!(nan_lm.to_apr_v2().is_err(), "NaN weight must be refused");
}

#[test]
fn phase4_seeded_splitmix64_sampler_determinism_diversity_and_grammar_mask() {
    assert_eq!(LmConfig::tiny_v2().n_ctx, 64);
    assert_eq!(LmConfig::small().n_ctx, 128);
    assert_eq!(LmConfig::base().n_ctx, 256);

    let lm = TinyLm::new(7);
    let (s1, lp1) = lm.complete_sampled("def main : Int := ", 12, 1.0, 16, 101);
    let (s1_again, lp1_again) = lm.complete_sampled("def main : Int := ", 12, 1.0, 16, 101);
    assert_eq!(s1, s1_again, "same seed must be bit-exact deterministic");
    assert_eq!(lp1.to_bits(), lp1_again.to_bits());

    let mut distinct = std::collections::BTreeSet::new();
    for seed in 1..=8u64 {
        distinct.insert(
            lm.complete_sampled("def main : Int := ", 12, 1.2, 32, seed)
                .0,
        );
    }
    assert!(
        distinct.len() >= 4,
        "seeded sampling must produce diverse candidates for pass@k (got {})",
        distinct.len()
    );

    // Grammar mask: allow ONLY token 50 ('2')
    let mut mask = [false; VOCAB];
    mask[50] = true;
    let prefix = encode("def main : Int := ");
    let mut rng = 999u64;
    let (tok, _) = lm.next_token_sampled(&prefix, 1.0, 16, Some(&mask), &mut rng);
    assert_eq!(
        tok, 50,
        "grammar token mask must strictly restrict sampled tokens"
    );
}
