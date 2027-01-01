use sha2::{Digest, Sha256};

pub const EMPTY_LEAF_DOMAIN: &str = "knowledgeops:empty-leaf:v1";
pub const NODE_DOMAIN: &str = "knowledgeops:node:v1";

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().into()
}

pub fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Domain-separated, length-prefixed hash. Every part is framed with its length
/// so distinct field splits cannot produce the same preimage.
pub fn hash_domain(domain: &str, parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(domain.as_bytes());
    h.update([0u8]);
    h.update((parts.len() as u64).to_le_bytes());
    for part in parts {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part);
    }
    h.finalize().into()
}

pub fn empty_leaf() -> [u8; 32] {
    hash_domain(EMPTY_LEAF_DOMAIN, &[])
}

fn tree_size(leaf_count: usize) -> usize {
    leaf_count.max(1).next_power_of_two()
}

pub fn merkle_root(leaves: &[[u8; 32]]) -> [u8; 32] {
    let size = tree_size(leaves.len());
    let empty = empty_leaf();
    let mut level: Vec<[u8; 32]> = (0..size)
        .map(|i| leaves.get(i).copied().unwrap_or(empty))
        .collect();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len() / 2);
        for pair in level.as_chunks::<2>().0 {
            next.push(hash_domain(NODE_DOMAIN, &[&pair[0], &pair[1]]));
        }
        level = next;
    }
    level[0]
}

pub fn merkle_proof(leaves: &[[u8; 32]], index: usize) -> Option<Vec<[u8; 32]>> {
    if index >= leaves.len() {
        return None;
    }
    let size = tree_size(leaves.len());
    let empty = empty_leaf();
    let mut level: Vec<[u8; 32]> = (0..size)
        .map(|i| leaves.get(i).copied().unwrap_or(empty))
        .collect();
    let mut idx = index;
    let mut siblings = Vec::new();
    while level.len() > 1 {
        let sibling = idx ^ 1;
        siblings.push(level[sibling]);
        let mut next = Vec::with_capacity(level.len() / 2);
        for pair in level.as_chunks::<2>().0 {
            next.push(hash_domain(NODE_DOMAIN, &[&pair[0], &pair[1]]));
        }
        level = next;
        idx /= 2;
    }
    Some(siblings)
}

/// Verify an inclusion proof. The tree is padded to a power of two and its root
/// does not encode `total_leaves`, so the caller must take the count from an
/// authenticated source, as `pack::verify_leaf_proof` does with the pack root.
pub fn verify_merkle_proof(
    leaf: [u8; 32],
    index: usize,
    total_leaves: usize,
    siblings: &[[u8; 32]],
    expected_root: [u8; 32],
) -> bool {
    if index >= total_leaves {
        return false;
    }
    let size = tree_size(total_leaves);
    let depth = size.trailing_zeros() as usize;
    if siblings.len() != depth {
        return false;
    }
    let mut cur = leaf;
    let mut idx = index;
    for sibling in siblings {
        if idx.is_multiple_of(2) {
            cur = hash_domain(NODE_DOMAIN, &[&cur, sibling]);
        } else {
            cur = hash_domain(NODE_DOMAIN, &[sibling, &cur]);
        }
        idx /= 2;
    }
    cur == expected_root
}

pub fn parse_hex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    let bytes = s.as_bytes();
    for i in 0..32 {
        let hi = (bytes[2 * i] as char).to_digit(16)?;
        let lo = (bytes[2 * i + 1] as char).to_digit(16)?;
        out[i] = ((hi << 4) | lo) as u8;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proof_round_trip() {
        let leaves: Vec<[u8; 32]> = (0..5u8).map(|i| sha256(&[i])).collect();
        let root = merkle_root(&leaves);
        for (i, leaf) in leaves.iter().enumerate() {
            let proof = merkle_proof(&leaves, i).unwrap();
            assert!(verify_merkle_proof(*leaf, i, leaves.len(), &proof, root));
            let mut bad = *leaf;
            bad[0] ^= 1;
            assert!(!verify_merkle_proof(bad, i, leaves.len(), &proof, root));
        }
    }

    #[test]
    fn empty_tree_root_is_stable() {
        assert_eq!(merkle_root(&[]), merkle_root(&[]));
        assert_eq!(merkle_root(&[]), empty_leaf());
    }
}
