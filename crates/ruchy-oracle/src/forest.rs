//! Zero-dependency pure-Rust CART Decision Tree and Random Forest classifier
//! with compact, checksummed, fail-closed binary serialization.

use std::fmt;

use crate::categories::{ErrorCategory, NUM_CLASSES};
use crate::features::FEATURE_DIM;

/// Binary format magic header.
pub const MODEL_MAGIC: &[u8; 4] = b"RORC";

/// Current binary format version.
pub const MODEL_VERSION: u16 = 1;

/// Hard cap on serialized model size accepted by [`RandomForest::load_bytes`] (1 MiB).
///
/// Note: [`RandomForest::save_bytes`] is infallible and does not truncate large forests;
/// very large multi-tree configurations (approaching `MAX_TREES * MAX_NODES_PER_TREE`)
/// may serialize above 1 MiB and will be rejected by `load_bytes`.
pub const MAX_MODEL_BYTES: usize = 1024 * 1024;

/// Hard cap on trees in a forest.
pub const MAX_TREES: usize = 256;

/// Hard cap on tree depth.
pub const MAX_DEPTH: usize = 32;

/// Hard cap on nodes per tree during deserialization.
pub const MAX_NODES_PER_TREE: usize = 4096;

/// Minimum encoded bytes for a valid node (1-entry leaf: tag + len + cls + count).
const MIN_NODE_BYTES: usize = 5;

/// Minimum encoded bytes for a valid tree (node_count + at least 1 leaf node).
const MIN_TREE_BYTES: usize = 4 + MIN_NODE_BYTES;

/// Errors returned by oracle configuration, training, evaluation, or deserialization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OracleError {
    /// Configuration parameters failed validation.
    InvalidConfig(&'static str),
    /// Training or evaluation dataset was empty or contained no valid concrete classes.
    EmptyDataset,
    /// Cross-validation fold count was invalid.
    InvalidFoldCount,
    /// Serialized model bytes were truncated, malformed, oversized, or failed checksum/invariant checks.
    CorruptModel(&'static str),
}

impl fmt::Display for OracleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid oracle config: {msg}"),
            Self::EmptyDataset => write!(f, "dataset must contain at least one valid sample"),
            Self::InvalidFoldCount => {
                write!(f, "fold count must be at least 2 and <= dataset size")
            }
            Self::CorruptModel(msg) => write!(f, "corrupt oracle model: {msg}"),
        }
    }
}

impl std::error::Error for OracleError {}

/// Hyperparameters for training a [`RandomForest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OracleConfig {
    /// Number of trees in the forest (`1..=256`).
    pub n_trees: usize,
    /// Maximum depth of each tree (`1..=32`).
    pub max_depth: usize,
    /// Minimum number of samples required to split an internal node (`>= 2`).
    pub min_samples_split: usize,
    /// Number of candidate features sampled per split (`1..=FEATURE_DIM`).
    pub max_features: usize,
    /// Deterministic PRNG seed.
    pub seed: u64,
}

impl Default for OracleConfig {
    fn default() -> Self {
        Self {
            n_trees: 32,
            max_depth: 12,
            min_samples_split: 2,
            max_features: 8,
            seed: 0x5255_4348_595F_3136,
        }
    }
}

impl OracleConfig {
    /// Validates all configuration bounds.
    pub fn validate(&self) -> Result<(), OracleError> {
        if self.n_trees == 0 || self.n_trees > MAX_TREES {
            return Err(OracleError::InvalidConfig("n_trees must be in 1..=256"));
        }
        if self.max_depth == 0 || self.max_depth > MAX_DEPTH {
            return Err(OracleError::InvalidConfig("max_depth must be in 1..=32"));
        }
        if self.min_samples_split < 2 {
            return Err(OracleError::InvalidConfig("min_samples_split must be >= 2"));
        }
        if self.max_features == 0 || self.max_features > FEATURE_DIM {
            return Err(OracleError::InvalidConfig(
                "max_features must be in 1..=FEATURE_DIM",
            ));
        }
        Ok(())
    }
}

/// Deterministic xorshift64* PRNG (no external dependencies).
#[derive(Clone, Debug)]
pub(crate) struct Rng {
    state: u64,
}

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self { state }
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub(crate) fn gen_range(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        #[allow(clippy::cast_possible_truncation)]
        {
            (self.next_u64() % (upper as u64)) as usize
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum TreeNode {
    Leaf {
        /// Sparse class counts: `(class_index, count)` with strictly increasing `class_index < NUM_CLASSES` and `count > 0`.
        counts: Vec<(u8, u16)>,
    },
    Split {
        feature: u16,
        threshold: f32,
        left: u32,
        right: u32,
    },
}

/// A single CART classification tree stored as a flat acyclic node array.
#[derive(Clone, Debug, PartialEq)]
pub struct DecisionTree {
    nodes: Vec<TreeNode>,
}

impl DecisionTree {
    fn train(
        samples: &[([f32; FEATURE_DIM], usize)],
        indices: &[usize],
        config: &OracleConfig,
        rng: &mut Rng,
    ) -> Self {
        let mut nodes = Vec::new();
        let mut reserved = 1usize;
        build_node(samples, indices, 0, config, rng, &mut reserved, &mut nodes);
        Self { nodes }
    }

    fn predict_counts(&self, x: &[f32; FEATURE_DIM]) -> &[(u8, u16)] {
        let mut idx = 0usize;
        while idx < self.nodes.len() {
            match &self.nodes[idx] {
                TreeNode::Leaf { counts } => return counts,
                TreeNode::Split {
                    feature,
                    threshold,
                    left,
                    right,
                } => {
                    idx = if x[*feature as usize] <= *threshold {
                        *left as usize
                    } else {
                        *right as usize
                    };
                }
            }
        }
        &[]
    }
}

fn class_histogram(
    samples: &[([f32; FEATURE_DIM], usize)],
    indices: &[usize],
) -> [u32; NUM_CLASSES] {
    let mut hist = [0_u32; NUM_CLASSES];
    for &idx in indices {
        let c = samples[idx].1;
        if c < NUM_CLASSES {
            hist[c] = hist[c].saturating_add(1);
        }
    }
    hist
}

fn make_leaf(hist: &[u32; NUM_CLASSES]) -> TreeNode {
    let mut counts = Vec::new();
    for (c, &cnt) in hist.iter().enumerate() {
        if cnt > 0 {
            #[allow(clippy::cast_possible_truncation)]
            let capped = cnt.min(u32::from(u16::MAX)) as u16;
            #[allow(clippy::cast_possible_truncation)]
            counts.push((c as u8, capped));
        }
    }
    TreeNode::Leaf { counts }
}

fn gini_from_hist(hist: &[u32; NUM_CLASSES], total: u32) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let inv = 1.0 / f64::from(total);
    let mut sum_sq = 0.0;
    for &cnt in hist {
        if cnt > 0 {
            let p = f64::from(cnt) * inv;
            sum_sq += p * p;
        }
    }
    1.0 - sum_sq
}

fn is_pure(hist: &[u32; NUM_CLASSES]) -> bool {
    hist.iter().filter(|&&c| c > 0).count() <= 1
}

fn sample_feature_pool(k: usize, rng: &mut Rng) -> [usize; FEATURE_DIM] {
    let mut pool = [0usize; FEATURE_DIM];
    for (i, slot) in pool.iter_mut().enumerate() {
        *slot = i;
    }
    let limit = k.min(FEATURE_DIM);
    for i in 0..limit {
        let j = i + rng.gen_range(FEATURE_DIM - i);
        pool.swap(i, j);
    }
    pool
}

fn best_split_for_feature(
    samples: &[([f32; FEATURE_DIM], usize)],
    indices: &[usize],
    feat: usize,
    parent_gini: f64,
    pairs: &mut Vec<(f32, usize)>,
) -> Option<(f64, f32)> {
    pairs.clear();
    for &idx in indices {
        let v = samples[idx].0[feat];
        if v.is_finite() {
            pairs.push((v, samples[idx].1));
        }
    }
    if pairs.len() < 2 {
        return None;
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut left_hist = [0_u32; NUM_CLASSES];
    let mut right_hist = [0_u32; NUM_CLASSES];
    for &(_, cls) in pairs.iter() {
        right_hist[cls] = right_hist[cls].saturating_add(1);
    }
    #[allow(clippy::cast_possible_truncation)]
    let n_pairs = pairs.len() as u32;

    let mut best: Option<(f64, f32)> = None;
    for split_pos in 0..(pairs.len() - 1) {
        let (val, cls) = pairs[split_pos];
        left_hist[cls] = left_hist[cls].saturating_add(1);
        right_hist[cls] = right_hist[cls].saturating_sub(1);

        let next_val = pairs[split_pos + 1].0;
        if val == next_val {
            continue;
        }
        #[allow(clippy::cast_possible_truncation)]
        let mut threshold = (0.5 * (f64::from(val) + f64::from(next_val))) as f32;
        if !threshold.is_finite() {
            continue;
        }
        if threshold >= next_val {
            threshold = val;
        }
        #[allow(clippy::cast_possible_truncation)]
        let left_n = (split_pos + 1) as u32;
        let right_n = n_pairs - left_n;

        let weighted_gini = (f64::from(left_n) * gini_from_hist(&left_hist, left_n)
            + f64::from(right_n) * gini_from_hist(&right_hist, right_n))
            / f64::from(n_pairs);
        let gain = parent_gini - weighted_gini;

        if best.map_or(gain > 1e-12, |(bg, _)| gain > bg) {
            best = Some((gain, threshold));
        }
    }
    best
}

fn find_best_split(
    samples: &[([f32; FEATURE_DIM], usize)],
    indices: &[usize],
    parent_gini: f64,
    max_features: usize,
    rng: &mut Rng,
) -> Option<(usize, f32)> {
    let pool = sample_feature_pool(max_features, rng);
    let k = max_features.min(FEATURE_DIM);
    let mut pairs = Vec::with_capacity(indices.len());
    let mut best_gain = 1e-12_f64;
    let mut best: Option<(usize, f32)> = None;

    for &feat in &pool[..k] {
        if let Some((gain, thresh)) =
            best_split_for_feature(samples, indices, feat, parent_gini, &mut pairs)
        {
            if gain > best_gain {
                best_gain = gain;
                best = Some((feat, thresh));
            }
        }
    }
    best
}

fn partition_indices(
    samples: &[([f32; FEATURE_DIM], usize)],
    indices: &[usize],
    feat: usize,
    threshold: f32,
) -> (Vec<usize>, Vec<usize>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for &idx in indices {
        if samples[idx].0[feat] <= threshold {
            left.push(idx);
        } else {
            right.push(idx);
        }
    }
    (left, right)
}

fn build_node(
    samples: &[([f32; FEATURE_DIM], usize)],
    indices: &[usize],
    depth: usize,
    config: &OracleConfig,
    rng: &mut Rng,
    reserved: &mut usize,
    nodes: &mut Vec<TreeNode>,
) -> u32 {
    #[allow(clippy::cast_possible_truncation)]
    let my_idx = nodes.len() as u32;
    let hist = class_histogram(samples, indices);

    if depth >= config.max_depth
        || indices.len() < config.min_samples_split
        || is_pure(&hist)
        || *reserved + 2 > MAX_NODES_PER_TREE
    {
        nodes.push(make_leaf(&hist));
        return my_idx;
    }

    #[allow(clippy::cast_possible_truncation)]
    let parent_gini = gini_from_hist(&hist, indices.len() as u32);
    let Some((best_feat, best_thresh)) =
        find_best_split(samples, indices, parent_gini, config.max_features, rng)
    else {
        nodes.push(make_leaf(&hist));
        return my_idx;
    };

    let (left_indices, right_indices) = partition_indices(samples, indices, best_feat, best_thresh);
    if left_indices.is_empty() || right_indices.is_empty() {
        nodes.push(make_leaf(&hist));
        return my_idx;
    }

    *reserved += 2;
    nodes.push(TreeNode::Leaf { counts: Vec::new() });
    let left_child = build_node(
        samples,
        &left_indices,
        depth + 1,
        config,
        rng,
        reserved,
        nodes,
    );
    let right_child = build_node(
        samples,
        &right_indices,
        depth + 1,
        config,
        rng,
        reserved,
        nodes,
    );

    #[allow(clippy::cast_possible_truncation)]
    {
        nodes[my_idx as usize] = TreeNode::Split {
            feature: best_feat as u16,
            threshold: best_thresh,
            left: left_child,
            right: right_child,
        };
    }
    my_idx
}

/// Deterministic zero-dependency Random Forest classifier over [`ErrorCategory`].
#[derive(Clone, Debug, PartialEq)]
pub struct RandomForest {
    trees: Vec<DecisionTree>,
}

impl RandomForest {
    /// Trains a deterministic Random Forest on labeled feature vectors.
    pub fn train(
        samples: &[([f32; FEATURE_DIM], ErrorCategory)],
        config: &OracleConfig,
    ) -> Result<Self, OracleError> {
        config.validate()?;
        let filtered: Vec<([f32; FEATURE_DIM], usize)> = samples
            .iter()
            .filter_map(|&(x, cat)| {
                let idx = cat.index();
                (idx < NUM_CLASSES).then_some((x, idx))
            })
            .collect();
        if filtered.is_empty() {
            return Err(OracleError::EmptyDataset);
        }

        let mut rng = Rng::new(config.seed);
        let n = filtered.len();
        let mut trees = Vec::with_capacity(config.n_trees);
        let mut boot = Vec::with_capacity(n);

        for _ in 0..config.n_trees {
            boot.clear();
            for _ in 0..n {
                boot.push(rng.gen_range(n));
            }
            trees.push(DecisionTree::train(&filtered, &boot, config, &mut rng));
        }

        Ok(Self { trees })
    }

    /// Number of trees in the forest.
    #[must_use]
    pub fn n_trees(&self) -> usize {
        self.trees.len()
    }

    /// Returns averaged class probabilities across all trees.
    #[must_use]
    pub fn predict_proba(&self, x: &[f32; FEATURE_DIM]) -> [f32; NUM_CLASSES] {
        let mut probs = [0.0_f64; NUM_CLASSES];
        if self.trees.is_empty() {
            return [0.0_f32; NUM_CLASSES];
        }
        for tree in &self.trees {
            let counts = tree.predict_counts(x);
            let total: u32 = counts.iter().map(|&(_, c)| u32::from(c)).sum();
            if total == 0 {
                continue;
            }
            let inv = 1.0 / f64::from(total);
            for &(cls, cnt) in counts {
                probs[cls as usize] += f64::from(cnt) * inv;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let inv_trees = 1.0 / (self.trees.len() as f64);
        let mut out = [0.0_f32; NUM_CLASSES];
        for (o, &p) in out.iter_mut().zip(&probs) {
            #[allow(clippy::cast_possible_truncation)]
            {
                *o = (p * inv_trees) as f32;
            }
        }
        out
    }

    /// Predicts the highest-probability [`ErrorCategory`] and its confidence score in `[0.0, 1.0]`.
    #[must_use]
    pub fn predict(&self, x: &[f32; FEATURE_DIM]) -> (ErrorCategory, f32) {
        let probs = self.predict_proba(x);
        let mut best_idx = 0usize;
        let mut best_prob = -1.0_f32;
        for (i, &p) in probs.iter().enumerate() {
            if p > best_prob {
                best_prob = p;
                best_idx = i;
            }
        }
        if best_prob <= 0.0 {
            return (ErrorCategory::Unknown, 0.0);
        }
        let cat = ErrorCategory::from_index(best_idx).unwrap_or(ErrorCategory::Unknown);
        (cat, best_prob)
    }

    /// Returns the top-`k` predicted categories sorted by descending probability (tie-broken by class index).
    #[must_use]
    pub fn top_k(&self, x: &[f32; FEATURE_DIM], k: usize) -> Vec<(ErrorCategory, f32)> {
        if k == 0 {
            return Vec::new();
        }
        let probs = self.predict_proba(x);
        let mut ranked: Vec<(usize, f32)> = probs.iter().copied().enumerate().collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked
            .into_iter()
            .take(k.min(NUM_CLASSES))
            .map(|(idx, p)| {
                (
                    ErrorCategory::from_index(idx).unwrap_or(ErrorCategory::Unknown),
                    p,
                )
            })
            .collect()
    }

    /// Serializes the forest into a compact, deterministic binary blob with trailing FNV-1a-64 checksum.
    ///
    /// Note: this method is infallible; very large multi-tree forests (`n_trees * MAX_NODES_PER_TREE`)
    /// may exceed [`MAX_MODEL_BYTES`] (1 MiB) and will be rejected by [`Self::load_bytes`].
    #[must_use]
    pub fn save_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(MODEL_MAGIC);
        buf.extend_from_slice(&MODEL_VERSION.to_le_bytes());
        #[allow(clippy::cast_possible_truncation)]
        {
            buf.extend_from_slice(&(FEATURE_DIM as u16).to_le_bytes());
            buf.extend_from_slice(&(NUM_CLASSES as u16).to_le_bytes());
            buf.extend_from_slice(&(self.trees.len() as u16).to_le_bytes());
        }
        for tree in &self.trees {
            write_tree(tree, &mut buf);
        }
        let checksum = fnv1a_64(&buf);
        buf.extend_from_slice(&checksum.to_le_bytes());
        buf
    }

    /// Deserializes and strictly validates a binary model blob produced by [`Self::save_bytes`].
    pub fn load_bytes(bytes: &[u8]) -> Result<Self, OracleError> {
        let payload = verify_envelope(bytes)?;
        let mut reader = ByteReader::new(payload);
        let n_trees = read_header(&mut reader)?;
        if n_trees.saturating_mul(MIN_TREE_BYTES) > reader.remaining() {
            return Err(OracleError::CorruptModel("truncated tree table"));
        }
        let mut trees = Vec::with_capacity(n_trees);
        for _ in 0..n_trees {
            trees.push(read_tree(&mut reader)?);
        }
        if !reader.is_empty() {
            return Err(OracleError::CorruptModel("trailing garbage bytes"));
        }
        Ok(Self { trees })
    }
}

fn write_tree(tree: &DecisionTree, buf: &mut Vec<u8>) {
    #[allow(clippy::cast_possible_truncation)]
    buf.extend_from_slice(&(tree.nodes.len() as u32).to_le_bytes());
    for node in &tree.nodes {
        match node {
            TreeNode::Leaf { counts } => {
                buf.push(0u8);
                #[allow(clippy::cast_possible_truncation)]
                buf.push(counts.len() as u8);
                for &(cls, cnt) in counts {
                    buf.push(cls);
                    buf.extend_from_slice(&cnt.to_le_bytes());
                }
            }
            TreeNode::Split {
                feature,
                threshold,
                left,
                right,
            } => {
                buf.push(1u8);
                buf.extend_from_slice(&feature.to_le_bytes());
                buf.extend_from_slice(&threshold.to_le_bytes());
                buf.extend_from_slice(&left.to_le_bytes());
                buf.extend_from_slice(&right.to_le_bytes());
            }
        }
    }
}

fn verify_envelope(bytes: &[u8]) -> Result<&[u8], OracleError> {
    if bytes.len() > MAX_MODEL_BYTES {
        return Err(OracleError::CorruptModel("model exceeds MAX_MODEL_BYTES"));
    }
    if bytes.len() < 20 {
        return Err(OracleError::CorruptModel("truncated model header/checksum"));
    }
    let payload_len = bytes.len() - 8;
    let expected_sum = u64::from_le_bytes(
        bytes[payload_len..]
            .try_into()
            .map_err(|_| OracleError::CorruptModel("invalid checksum slice"))?,
    );
    if fnv1a_64(&bytes[..payload_len]) != expected_sum {
        return Err(OracleError::CorruptModel("checksum mismatch"));
    }
    Ok(&bytes[..payload_len])
}

fn read_header(reader: &mut ByteReader<'_>) -> Result<usize, OracleError> {
    if reader.read_exact(4)? != MODEL_MAGIC {
        return Err(OracleError::CorruptModel("bad magic header"));
    }
    if reader.read_u16()? != MODEL_VERSION {
        return Err(OracleError::CorruptModel("unsupported model version"));
    }
    if reader.read_u16()? as usize != FEATURE_DIM {
        return Err(OracleError::CorruptModel("feature_dim mismatch"));
    }
    if reader.read_u16()? as usize != NUM_CLASSES {
        return Err(OracleError::CorruptModel("n_classes mismatch"));
    }
    let n_trees = reader.read_u16()? as usize;
    if n_trees == 0 || n_trees > MAX_TREES {
        return Err(OracleError::CorruptModel("invalid n_trees"));
    }
    Ok(n_trees)
}

fn read_tree(reader: &mut ByteReader<'_>) -> Result<DecisionTree, OracleError> {
    let node_count = reader.read_u32()? as usize;
    if node_count == 0 || node_count > MAX_NODES_PER_TREE {
        return Err(OracleError::CorruptModel("invalid node count"));
    }
    if node_count.saturating_mul(MIN_NODE_BYTES) > reader.remaining() {
        return Err(OracleError::CorruptModel("truncated node table"));
    }
    let mut nodes = Vec::with_capacity(node_count);
    for node_idx in 0..node_count {
        let node = match reader.read_u8()? {
            0 => read_leaf_node(reader)?,
            1 => read_split_node(reader, node_idx, node_count)?,
            _ => return Err(OracleError::CorruptModel("unknown node tag")),
        };
        nodes.push(node);
    }
    Ok(DecisionTree { nodes })
}

fn read_leaf_node(reader: &mut ByteReader<'_>) -> Result<TreeNode, OracleError> {
    let n_entries = reader.read_u8()? as usize;
    if n_entries == 0 || n_entries > NUM_CLASSES {
        return Err(OracleError::CorruptModel("invalid leaf entry count"));
    }
    let mut counts = Vec::with_capacity(n_entries);
    let mut prev_cls: Option<u8> = None;
    for _ in 0..n_entries {
        let cls = reader.read_u8()?;
        if (cls as usize) >= NUM_CLASSES {
            return Err(OracleError::CorruptModel("class index out of range"));
        }
        if prev_cls.is_some_and(|prev| cls <= prev) {
            return Err(OracleError::CorruptModel(
                "unsorted or duplicate leaf class index",
            ));
        }
        prev_cls = Some(cls);
        let cnt = reader.read_u16()?;
        if cnt == 0 {
            return Err(OracleError::CorruptModel("zero leaf count"));
        }
        counts.push((cls, cnt));
    }
    Ok(TreeNode::Leaf { counts })
}

fn read_split_node(
    reader: &mut ByteReader<'_>,
    node_idx: usize,
    node_count: usize,
) -> Result<TreeNode, OracleError> {
    let feature = reader.read_u16()?;
    if (feature as usize) >= FEATURE_DIM {
        return Err(OracleError::CorruptModel("feature index out of range"));
    }
    let threshold = reader.read_f32()?;
    if !threshold.is_finite() {
        return Err(OracleError::CorruptModel("non-finite split threshold"));
    }
    let left = reader.read_u32()?;
    let right = reader.read_u32()?;
    let left_u = left as usize;
    let right_u = right as usize;
    if left_u <= node_idx || left_u >= node_count || right_u <= node_idx || right_u >= node_count {
        return Err(OracleError::CorruptModel(
            "child index out of range or cyclic",
        ));
    }
    if left_u == right_u {
        return Err(OracleError::CorruptModel(
            "degenerate split with identical children",
        ));
    }
    Ok(TreeNode::Split {
        feature,
        threshold,
        left,
        right,
    })
}

/// FNV-1a 64-bit checksum.
#[must_use]
pub(crate) fn fnv1a_64(data: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for &b in data {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

struct ByteReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn is_empty(&self) -> bool {
        self.pos == self.data.len()
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn read_exact(&mut self, n: usize) -> Result<&'a [u8], OracleError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or(OracleError::CorruptModel("reader offset overflow"))?;
        if end > self.data.len() {
            return Err(OracleError::CorruptModel("unexpected end of model buffer"));
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, OracleError> {
        Ok(self.read_exact(1)?[0])
    }

    fn read_u16(&mut self) -> Result<u16, OracleError> {
        let b = self.read_exact(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, OracleError> {
        let b = self.read_exact(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32(&mut self) -> Result<f32, OracleError> {
        let b = self.read_exact(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}
