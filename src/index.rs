//! Authenticated pruning index for compact exact top-k certificates.
//!
//! The index is a deterministic spatial binary tree over the pack entries. Each
//! node commits to a bounding box, norm bounds, entry count and smallest entry
//! id. The root of the tree is committed by the pack root in format 0.4.
//!
//! A node's box gives an upper bound on the cosine of every entry below it for
//! a given query. A certificate can therefore prune a whole subtree when that
//! upper bound is strictly below the k-th score.

use crate::merkle::hash_domain;
use crate::pack::{vector_bytes, Entry, ModelBinding};
use crate::retrieval::{norm_squared, CosineScore};
use crate::wide::U384;
use std::cmp::Ordering;
use std::collections::HashSet;

pub const INDEX_LEAF_DOMAIN: &str = "knowledgeops:index-leaf:v1";
pub const INDEX_NODE_DOMAIN: &str = "knowledgeops:index-node:v1";
pub const INDEX_EMPTY_DOMAIN: &str = "knowledgeops:index-empty:v1";

/// One node of the authenticated pruning index.
///
/// `min` and `max` are coordinate-wise bounds over every vector below the node.
/// `min_norm_squared` and `max_norm_squared` bound the squared Euclidean norms.
/// `min_id` is the lexicographically smallest entry id below the node. `hash`
/// commits to all of them and to the entry leaf or the two child hashes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndexNode {
    pub(crate) hash: [u8; 32],
    pub(crate) count: usize,
    pub(crate) min_id: String,
    pub(crate) min_norm_squared: u128,
    pub(crate) max_norm_squared: u128,
    pub(crate) min: Vec<i32>,
    pub(crate) max: Vec<i32>,
}

impl IndexNode {
    pub(crate) fn leaf(id: &str, vector: &[i32], entry_leaf: &[u8; 32]) -> Self {
        let norm = norm_squared(vector);
        Self {
            hash: [0; 32],
            count: 1,
            min_id: id.to_owned(),
            min_norm_squared: norm,
            max_norm_squared: norm,
            min: vector.to_vec(),
            max: vector.to_vec(),
        }
        .hashed(INDEX_LEAF_DOMAIN, &[entry_leaf])
    }

    /// The parent of two nodes with vectors of the same length. Its bounds follow
    /// from the children, so nobody has to state them.
    pub(crate) fn internal(left: &Self, right: &Self) -> Result<Self, String> {
        debug_assert_eq!(left.min.len(), right.min.len());
        let count = left
            .count
            .checked_add(right.count)
            .ok_or_else(|| "index node count overflow".to_string())?;
        let min = left.min.iter().zip(&right.min);
        let max = left.max.iter().zip(&right.max);
        Ok(Self {
            hash: [0; 32],
            count,
            min_id: left.min_id.as_str().min(&right.min_id).to_owned(),
            min_norm_squared: left.min_norm_squared.min(right.min_norm_squared),
            max_norm_squared: left.max_norm_squared.max(right.max_norm_squared),
            min: min.map(|(a, b)| *a.min(b)).collect(),
            max: max.map(|(a, b)| *a.max(b)).collect(),
        }
        .hashed(INDEX_NODE_DOMAIN, &[&left.hash, &right.hash]))
    }

    /// An internal node known only by its stated fields and child hashes. The
    /// fields mean nothing until the hash is found under a trusted index root.
    pub(crate) fn stated(mut self, left: &[u8; 32], right: &[u8; 32]) -> Result<Self, String> {
        if self.count < 2 {
            return Err("pruned subtree count is less than 2".into());
        }
        if self.min_id.is_empty() {
            return Err("pruned subtree min_id is empty".into());
        }
        if self.min_norm_squared == 0 {
            return Err("pruned subtree min_norm_squared is zero".into());
        }
        if self.min_norm_squared > self.max_norm_squared {
            return Err("pruned subtree min_norm_squared exceeds max_norm_squared".into());
        }
        self = self.hashed(INDEX_NODE_DOMAIN, &[left, right]);
        Ok(self)
    }

    fn hashed(mut self, domain: &str, committed: &[&[u8; 32]]) -> Self {
        let count = (self.count as u64).to_le_bytes();
        let min_norm = self.min_norm_squared.to_le_bytes();
        let max_norm = self.max_norm_squared.to_le_bytes();
        let min = vector_bytes(&self.min);
        let max = vector_bytes(&self.max);
        let mut parts: Vec<&[u8]> = committed.iter().map(|hash| hash.as_slice()).collect();
        parts.extend([
            count.as_slice(),
            self.min_id.as_bytes(),
            &min_norm,
            &max_norm,
            &min,
            &max,
        ]);
        self.hash = hash_domain(domain, &parts);
        self
    }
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
            node: IndexNode::leaf(
                &entries[entry_index].id,
                &entries[entry_index].vector,
                &leaves[entry_index],
            ),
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
    let node = IndexNode::internal(left.node(), right.node()).expect("entry count fits in usize");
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
        Some(tree) => tree.node().hash,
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
