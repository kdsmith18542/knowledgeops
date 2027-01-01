//! Authenticated pruning index for compact exact top-k certificates.
//!
//! The index is a deterministic spatial binary tree over the pack entries. Each
//! node commits to a bounding box, norm bounds, entry count and smallest entry
//! id. The root of the tree is committed by the pack root in format 0.4.
//!
//! A node's box gives an upper bound on the cosine of every entry below it for
//! a given query. A certificate can therefore prune a whole subtree when that
//! upper bound is strictly below the k-th score.

use crate::merkle::{hash_domain, hex, parse_hex};
use crate::pack::{Entry, ModelBinding};
use crate::retrieval::{norm_squared, CosineScore};
use crate::wide::U384;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashSet;

pub const INDEX_LEAF_DOMAIN: &str = "knowledgeops:index-leaf:v1";
pub const INDEX_NODE_DOMAIN: &str = "knowledgeops:index-node:v1";
pub const INDEX_EMPTY_DOMAIN: &str = "knowledgeops:index-empty:v1";

pub const KIND_LEAF: &str = "leaf";
pub const KIND_INTERNAL: &str = "internal";

mod decimal_u128 {
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &u128, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(value)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u128, D::Error> {
        String::deserialize(d)?.parse().map_err(D::Error::custom)
    }
}

/// One node of the authenticated pruning index.
///
/// `min` and `max` are coordinate-wise bounds over every vector below the node.
/// `min_norm_squared` and `max_norm_squared` bound the squared Euclidean norms.
/// `min_id` is the lexicographically smallest entry id below the node.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct IndexNode {
    pub hash: String,
    /// `leaf` or `internal`.
    pub kind: String,
    pub count: usize,
    pub min_id: String,
    #[serde(with = "decimal_u128")]
    pub min_norm_squared: u128,
    #[serde(with = "decimal_u128")]
    pub max_norm_squared: u128,
    pub min: Vec<i32>,
    pub max: Vec<i32>,
    /// For a leaf, the entry leaf hash it commits to.
    pub entry_leaf: Option<String>,
    /// For an internal node, the child hashes.
    pub left: Option<String>,
    pub right: Option<String>,
}

fn encode_vector(vector: &[i32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

impl IndexNode {
    fn leaf(entry: &Entry, entry_leaf: [u8; 32]) -> Self {
        let norm = norm_squared(&entry.vector);
        let mut node = Self {
            hash: String::new(),
            kind: KIND_LEAF.into(),
            count: 1,
            min_id: entry.id.clone(),
            min_norm_squared: norm,
            max_norm_squared: norm,
            min: entry.vector.clone(),
            max: entry.vector.clone(),
            entry_leaf: Some(hex(&entry_leaf)),
            left: None,
            right: None,
        };
        node.hash = hex(&node.compute_hash().expect("leaf fields are valid"));
        node
    }

    fn internal(left: &Self, right: &Self) -> Self {
        let dimension = left.min.len();
        assert_eq!(right.min.len(), dimension);
        let min: Vec<i32> = left
            .min
            .iter()
            .zip(&right.min)
            .map(|(a, b)| (*a).min(*b))
            .collect();
        let max: Vec<i32> = left
            .max
            .iter()
            .zip(&right.max)
            .map(|(a, b)| (*a).max(*b))
            .collect();
        let mut node = Self {
            hash: String::new(),
            kind: KIND_INTERNAL.into(),
            count: left
                .count
                .checked_add(right.count)
                .expect("entry count fits in usize"),
            min_id: left.min_id.clone().min(right.min_id.clone()),
            min_norm_squared: left.min_norm_squared.min(right.min_norm_squared),
            max_norm_squared: left.max_norm_squared.max(right.max_norm_squared),
            min,
            max,
            entry_leaf: None,
            left: Some(left.hash.clone()),
            right: Some(right.hash.clone()),
        };
        node.hash = hex(&node.compute_hash().expect("internal fields are valid"));
        node
    }

    fn compute_hash(&self) -> Result<[u8; 32], String> {
        let count = (self.count as u64).to_le_bytes();
        let min_norm = self.min_norm_squared.to_le_bytes();
        let max_norm = self.max_norm_squared.to_le_bytes();
        let min = encode_vector(&self.min);
        let max = encode_vector(&self.max);
        match self.kind.as_str() {
            KIND_LEAF => {
                let leaf = self
                    .entry_leaf
                    .as_deref()
                    .and_then(parse_hex)
                    .ok_or_else(|| "leaf node needs a 64-hex entry_leaf".to_string())?;
                Ok(hash_domain(
                    INDEX_LEAF_DOMAIN,
                    &[
                        &leaf,
                        &count,
                        self.min_id.as_bytes(),
                        &min_norm,
                        &max_norm,
                        &min,
                        &max,
                    ],
                ))
            }
            KIND_INTERNAL => {
                let left = self
                    .left
                    .as_deref()
                    .and_then(parse_hex)
                    .ok_or_else(|| "internal node needs a 64-hex left hash".to_string())?;
                let right = self
                    .right
                    .as_deref()
                    .and_then(parse_hex)
                    .ok_or_else(|| "internal node needs a 64-hex right hash".to_string())?;
                Ok(hash_domain(
                    INDEX_NODE_DOMAIN,
                    &[
                        &left,
                        &right,
                        &count,
                        self.min_id.as_bytes(),
                        &min_norm,
                        &max_norm,
                        &min,
                        &max,
                    ],
                ))
            }
            other => Err(format!("unknown index node kind: {other:?}")),
        }
    }

    fn canonical_hash(text: &str, what: &str) -> Result<(), String> {
        let bytes =
            parse_hex(text).ok_or_else(|| format!("{what} is not 64 hexadecimal digits"))?;
        if hex(&bytes) != text {
            return Err(format!("{what} is not lowercase hexadecimal"));
        }
        Ok(())
    }

    /// Check the node record, its shape for `dimension` and its committed hash.
    pub(crate) fn validate(&self, expected_hash: &str, dimension: usize) -> Result<(), String> {
        Self::canonical_hash(&self.hash, "index node hash")?;
        if self.hash != expected_hash {
            return Err(format!(
                "index node hash {} does not match expected {expected_hash}",
                self.hash
            ));
        }
        if self.count == 0 {
            return Err("index node count is zero".into());
        }
        if self.min_id.is_empty() {
            return Err("index node min_id is empty".into());
        }
        if self.min.len() != dimension || self.max.len() != dimension {
            return Err(format!(
                "index node bounds have {} and {} dimensions, expected {dimension}",
                self.min.len(),
                self.max.len()
            ));
        }
        for (i, (low, high)) in self.min.iter().zip(&self.max).enumerate() {
            if low > high {
                return Err(format!(
                    "index node min {low} > max {high} at dimension {i}"
                ));
            }
        }
        if self.min_norm_squared == 0 {
            return Err("index node min_norm_squared is zero".into());
        }
        if self.min_norm_squared > self.max_norm_squared {
            return Err("index node min_norm_squared exceeds max_norm_squared".into());
        }
        match self.kind.as_str() {
            KIND_LEAF => {
                if self.count != 1 {
                    return Err("leaf index node count is not 1".into());
                }
                if self.left.is_some() || self.right.is_some() {
                    return Err("leaf index node has child hashes".into());
                }
                let entry_leaf = self
                    .entry_leaf
                    .as_deref()
                    .ok_or_else(|| "leaf index node has no entry_leaf".to_string())?;
                Self::canonical_hash(entry_leaf, "leaf index node entry_leaf")?;
                if self.min != self.max {
                    return Err("leaf index node min and max vectors differ".into());
                }
                let norm = norm_squared(&self.min);
                if self.min_norm_squared != norm || self.max_norm_squared != norm {
                    return Err("leaf index node norm does not match its vector".into());
                }
            }
            KIND_INTERNAL => {
                if self.count < 2 {
                    return Err("internal index node count is less than 2".into());
                }
                if self.entry_leaf.is_some() {
                    return Err("internal index node has an entry_leaf".into());
                }
                for (name, child) in [("left", &self.left), ("right", &self.right)] {
                    let child = child
                        .as_deref()
                        .ok_or_else(|| format!("internal index node has no {name} hash"))?;
                    Self::canonical_hash(child, &format!("index node {name} hash"))?;
                }
            }
            other => return Err(format!("unknown index node kind: {other:?}")),
        }
        let computed = hex(&self.compute_hash()?);
        if computed != self.hash {
            return Err(format!(
                "index node hash {} does not match its contents {computed}",
                self.hash
            ));
        }
        Ok(())
    }
}

/// Check that an internal node's bounds and links match its opened children.
pub(crate) fn parent_matches_children(
    parent: &IndexNode,
    left: &IndexNode,
    right: &IndexNode,
) -> Result<(), String> {
    if parent.kind != KIND_INTERNAL {
        return Err("opened parent is not an internal index node".into());
    }
    if parent.left.as_deref() != Some(left.hash.as_str())
        || parent.right.as_deref() != Some(right.hash.as_str())
    {
        return Err(format!(
            "index node {} has child links that do not match its children",
            parent.hash
        ));
    }
    let count = left
        .count
        .checked_add(right.count)
        .ok_or_else(|| "index node count overflow".to_string())?;
    if count != parent.count {
        return Err(format!(
            "index node count {} does not match children sum {count}",
            parent.count
        ));
    }
    let min: Vec<i32> = left
        .min
        .iter()
        .zip(&right.min)
        .map(|(a, b)| (*a).min(*b))
        .collect();
    let max: Vec<i32> = left
        .max
        .iter()
        .zip(&right.max)
        .map(|(a, b)| (*a).max(*b))
        .collect();
    let min_id = left.min_id.as_str().min(right.min_id.as_str());
    let min_norm = left.min_norm_squared.min(right.min_norm_squared);
    let max_norm = left.max_norm_squared.max(right.max_norm_squared);
    if parent.min != min
        || parent.max != max
        || parent.min_id != min_id
        || parent.min_norm_squared != min_norm
        || parent.max_norm_squared != max_norm
    {
        return Err(format!(
            "index node {} bounds do not match its children",
            parent.hash
        ));
    }
    Ok(())
}

pub(crate) enum BuiltNode {
    Leaf {
        node: IndexNode,
        entry_index: usize,
    },
    Internal {
        node: IndexNode,
        left: Box<BuiltNode>,
        right: Box<BuiltNode>,
    },
}

impl BuiltNode {
    pub(crate) fn node(&self) -> &IndexNode {
        match self {
            Self::Leaf { node, .. } | Self::Internal { node, .. } => node,
        }
    }

    pub(crate) fn contains_hit(&self, entries: &[Entry], hit_ids: &HashSet<String>) -> bool {
        match self {
            Self::Leaf { entry_index, .. } => hit_ids.contains(&entries[*entry_index].id),
            Self::Internal { left, right, .. } => {
                left.contains_hit(entries, hit_ids) || right.contains_hit(entries, hit_ids)
            }
        }
    }
}

fn build_node(entries: &[Entry], leaves: &[[u8; 32]], indices: &mut [usize]) -> BuiltNode {
    if indices.len() == 1 {
        let entry_index = indices[0];
        return BuiltNode::Leaf {
            node: IndexNode::leaf(&entries[entry_index], leaves[entry_index]),
            entry_index,
        };
    }
    let dimension = entries[indices[0]].vector.len();
    let mut lows = vec![i32::MAX; dimension];
    let mut highs = vec![i32::MIN; dimension];
    for &index in indices.iter() {
        let vector = &entries[index].vector;
        for (dimension, value) in vector.iter().enumerate() {
            lows[dimension] = lows[dimension].min(*value);
            highs[dimension] = highs[dimension].max(*value);
        }
    }
    let mut split = 0;
    let mut best_spread = -1i64;
    for dimension in 0..dimension {
        let spread = i64::from(highs[dimension]) - i64::from(lows[dimension]);
        if spread > best_spread {
            best_spread = spread;
            split = dimension;
        }
    }
    if best_spread > 0 {
        indices.sort_by(|&a, &b| {
            entries[a].vector[split]
                .cmp(&entries[b].vector[split])
                .then_with(|| entries[a].id.cmp(&entries[b].id))
        });
    } else {
        indices.sort_by(|&a, &b| entries[a].id.cmp(&entries[b].id));
    }
    let middle = indices.len() / 2;
    let (left_indices, right_indices) = indices.split_at_mut(middle);
    let left = build_node(entries, leaves, left_indices);
    let right = build_node(entries, leaves, right_indices);
    let node = IndexNode::internal(left.node(), right.node());
    BuiltNode::Internal {
        node,
        left: Box::new(left),
        right: Box::new(right),
    }
}

/// Build the deterministic pruning tree for `entries`.
pub(crate) fn build_index_tree(entries: &[Entry], model: &ModelBinding) -> Option<BuiltNode> {
    if entries.is_empty() {
        return None;
    }
    let leaves: Vec<[u8; 32]> = entries
        .iter()
        .map(|entry| crate::pack::entry_leaf_hash(entry, model))
        .collect();
    let mut indices: Vec<usize> = (0..entries.len()).collect();
    Some(build_node(entries, &leaves, &mut indices))
}

/// The index root committed by a pack. The empty pack has a fixed empty root
/// even though `build` refuses to create one.
pub fn index_root(entries: &[Entry], model: &ModelBinding) -> [u8; 32] {
    match build_index_tree(entries, model) {
        Some(tree) => parse_hex(&tree.node().hash).expect("index node hash is 64 hex digits"),
        None => hash_domain(INDEX_EMPTY_DOMAIN, &[]),
    }
}

/// Compare an upper bound on the cosine of every vector in `node` with
/// `threshold` (the k-th score for the same query).
///
/// The query norm cancels. For a positive dot bound the largest possible dot is
/// divided by the smallest possible norm; for a negative bound it is divided by
/// the largest possible norm. All comparisons use exact 384-bit integers.
pub(crate) fn node_upper_bound_cmp(
    node: &IndexNode,
    threshold: &CosineScore,
    query: &[i32],
) -> Result<Ordering, String> {
    if node.min.len() != query.len() || node.max.len() != query.len() {
        return Err(format!(
            "index node has {} dimensions, query has {}",
            node.min.len(),
            query.len()
        ));
    }
    let mut max_dot: i128 = 0;
    for (dimension, q) in query.iter().enumerate() {
        let bound = if *q >= 0 {
            node.max[dimension]
        } else {
            node.min[dimension]
        };
        let term = i128::from(*q) * i128::from(bound);
        max_dot = max_dot
            .checked_add(term)
            .ok_or_else(|| "index bound dot product overflowed".to_string())?;
    }
    let kth_dot = threshold.dot();
    let kth_norm = threshold.entry_norm_squared();
    if max_dot > 0 {
        if kth_dot <= 0 {
            return Ok(Ordering::Greater);
        }
        let dot_bound = max_dot as u128;
        let kth = kth_dot as u128;
        let left = U384::product(&[dot_bound, dot_bound, kth_norm]);
        let right = U384::product(&[kth, kth, node.min_norm_squared]);
        Ok(left.cmp(&right))
    } else if max_dot == 0 {
        Ok(0i128.cmp(&kth_dot))
    } else if kth_dot >= 0 {
        Ok(Ordering::Less)
    } else {
        let dot_bound = max_dot.unsigned_abs();
        let kth = kth_dot.unsigned_abs();
        let left = U384::product(&[dot_bound, dot_bound, kth_norm]);
        let right = U384::product(&[kth, kth, node.max_norm_squared]);
        Ok(left.cmp(&right).reverse())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::{build_pack, RawEntry};
    use std::cmp::Ordering;

    fn model(dimension: usize) -> ModelBinding {
        ModelBinding {
            name: "test".into(),
            weights_sha256: crate::pack::UNSPECIFIED.into(),
            config_sha256: crate::pack::UNSPECIFIED.into(),
            tokenizer_sha256: crate::pack::UNSPECIFIED.into(),
            arithmetic: "test".into(),
            activation_bits: 16,
            dimension,
        }
    }

    #[test]
    fn empty_root_is_stable() {
        let empty: Vec<Entry> = Vec::new();
        let model = model(1);
        assert_eq!(index_root(&empty, &model), index_root(&empty, &model));
    }

    fn check_sound(node: &BuiltNode, entries: &[Entry], query: &[i32], threshold: &CosineScore) {
        if node_upper_bound_cmp(node.node(), threshold, query).unwrap() == Ordering::Less {
            let mut leaves = Vec::new();
            collect_leaves(node, entries, &mut leaves);
            for entry in leaves {
                let score = CosineScore::new(&entry.vector, query).unwrap();
                assert_eq!(
                    score.cmp_for_same_query(threshold),
                    Ordering::Less,
                    "pruned bound hid entry {}",
                    entry.id
                );
            }
        }
        if let BuiltNode::Internal { left, right, .. } = node {
            check_sound(left, entries, query, threshold);
            check_sound(right, entries, query, threshold);
        }
    }

    fn collect_leaves<'a>(node: &'a BuiltNode, entries: &'a [Entry], out: &mut Vec<&'a Entry>) {
        match node {
            BuiltNode::Leaf { entry_index, .. } => out.push(&entries[*entry_index]),
            BuiltNode::Internal { left, right, .. } => {
                collect_leaves(left, entries, out);
                collect_leaves(right, entries, out);
            }
        }
    }

    #[test]
    fn pruning_bounds_never_hide_an_entry_that_should_be_returned() {
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 32) as u32
        };
        for case in 0..100 {
            let dimension = 1 + (next() % 4) as usize;
            let count = 2 + (next() % 9) as usize;
            let raw: Vec<RawEntry> = (0..count)
                .map(|i| RawEntry {
                    id: format!("e{i:02}"),
                    source: String::new(),
                    text: String::new(),
                    vector: (0..dimension)
                        .map(|_| match case % 3 {
                            0 => (next() % 7) as i32 - 3,
                            1 => next() as i32,
                            _ => next() as i32 % 100,
                        })
                        .collect(),
                })
                .filter(|entry| entry.vector.iter().any(|v| *v != 0))
                .collect();
            if raw.is_empty() {
                continue;
            }
            let pack = build_pack(model(dimension), "test".into(), raw).unwrap();
            let query: Vec<i32> = (0..dimension).map(|_| (next() % 7) as i32 - 3).collect();
            if query.iter().all(|v| *v == 0) {
                continue;
            }
            let tree = build_index_tree(&pack.entries, &pack.model).unwrap();
            for threshold_entry in &pack.entries {
                let threshold = CosineScore::new(&threshold_entry.vector, &query).unwrap();
                check_sound(&tree, &pack.entries, &query, &threshold);
            }
        }
    }
}
