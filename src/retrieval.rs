use crate::pack::{verify_pack, Pack, TrustedRoot};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoredEntry {
    pub id: String,
    pub source: String,
    pub score: i128,
    pub tie_beyond_k: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ClaimedHit {
    pub id: String,
    #[serde(default)]
    pub score: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct QueryOutput {
    pub id: String,
    pub source: String,
    pub score: String,
}

pub fn exact_dot(a: &[i32], b: &[i32]) -> Result<i128, String> {
    if a.len() != b.len() {
        return Err(format!("dimension mismatch: {} vs {}", a.len(), b.len()));
    }
    let mut sum: i128 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        sum += (*x as i128) * (*y as i128);
    }
    Ok(sum)
}

/// Exact top-k with tie detection: a returned item at the k-th boundary can have
/// another item with the same score outside the k results.
pub fn exact_top_k_with_ties(
    pack: &Pack,
    query: &[i32],
    k: usize,
) -> Result<(Vec<ScoredEntry>, usize), String> {
    if query.len() != pack.model.dimension {
        return Err(format!(
            "query has {} dimensions, expected {}",
            query.len(),
            pack.model.dimension
        ));
    }
    let mut scored: Vec<(String, String, i128)> = pack
        .entries
        .iter()
        .map(|e| Ok((e.id.clone(), e.source.clone(), exact_dot(&e.vector, query)?)))
        .collect::<Result<_, String>>()?;
    scored.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    let take = k.min(scored.len());
    let kth_score = scored.get(take.saturating_sub(1)).map(|x| x.2);
    let tie_count = if take == 0 || take == scored.len() {
        0
    } else {
        scored[take..]
            .iter()
            .take_while(|x| Some(x.2) == kth_score)
            .count()
    };
    let out = scored
        .into_iter()
        .take(take)
        .map(|(id, source, score)| ScoredEntry {
            id,
            source,
            score,
            tie_beyond_k: false,
        })
        .collect();
    Ok((out, tie_count))
}

pub fn output_hits(hits: &[ScoredEntry]) -> Vec<QueryOutput> {
    hits.iter()
        .map(|h| QueryOutput {
            id: h.id.clone(),
            source: h.source.clone(),
            score: h.score.to_string(),
        })
        .collect()
}

/// Verify `pack` against `trusted`, then compare the claimed hits with the exact
/// top-k computed from it.
pub fn verify_claimed_retrieval(
    pack: &Pack,
    trusted: &TrustedRoot,
    query: &[i32],
    k: usize,
    claimed: &[ClaimedHit],
) -> Result<(), Vec<String>> {
    verify_pack(pack, trusted)?;
    compare_with_exact_top_k(pack, query, k, claimed)
}

/// Compare the claimed hits with the exact top-k. Does not authenticate `pack`.
pub(crate) fn compare_with_exact_top_k(
    pack: &Pack,
    query: &[i32],
    k: usize,
    claimed: &[ClaimedHit],
) -> Result<(), Vec<String>> {
    let (expected, _) = exact_top_k_with_ties(pack, query, k).map_err(|e| vec![e])?;
    let mut errors = Vec::new();
    if claimed.len() != expected.len() {
        errors.push(format!(
            "claimed {} hits, exact top-{k} has {}",
            claimed.len(),
            expected.len()
        ));
    }
    for (i, (want, got)) in expected.iter().zip(claimed.iter()).enumerate() {
        if want.id != got.id {
            errors.push(format!(
                "hit {i}: expected id {} (score {}), claimed {}",
                want.id, want.score, got.id
            ));
        }
        if let Some(score) = &got.score {
            if score != &want.score.to_string() {
                errors.push(format!(
                    "hit {i} {}: expected score {}, claimed {}",
                    want.id, want.score, score
                ));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
