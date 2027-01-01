use crate::bounds::leaf_detection_probability;
use crate::pack::Pack;
use crate::retrieval::exact_top_k_with_ties;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarginInfo {
    pub kth_score: Option<i128>,
    pub best_excluded_score: Option<i128>,
    pub margin: Option<i128>,
    pub ties_beyond_k: usize,
}

/// Exact score gap between the k-th returned entry and the best excluded entry.
/// A smaller margin means a small vector change can move the boundary.
pub fn retrieval_margin(pack: &Pack, query: &[i32], k: usize) -> Result<MarginInfo, String> {
    if k == 0 {
        return Err("k must be at least 1".into());
    }
    let (hits, ties) = exact_top_k_with_ties(pack, query, k)?;
    let kth_score = hits.last().map(|h| h.score);
    let mut all: Vec<(String, i128)> = pack
        .entries
        .iter()
        .map(|e| Ok((e.id.clone(), crate::retrieval::exact_dot(&e.vector, query)?)))
        .collect::<Result<_, String>>()?;
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let best_excluded_score = all.get(hits.len()).map(|x| x.1);
    let margin = match (kth_score, best_excluded_score) {
        (Some(kth), Some(excluded)) => Some(kth - excluded),
        _ => None,
    };
    Ok(MarginInfo {
        kth_score,
        best_excluded_score,
        margin,
        ties_beyond_k: ties,
    })
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AuditPlan {
    pub query_margin: Option<String>,
    pub returned: Vec<String>,
    pub boundary: Vec<String>,
    pub sampled: Vec<String>,
    pub all_targets: Vec<String>,
    pub leaf_detection_if_all_sampled: f64,
}

fn sample_indices(n: usize, k: usize, seed: u64) -> Vec<usize> {
    let k = k.min(n);
    let mut chosen = HashSet::with_capacity(k);
    let mut out = Vec::with_capacity(k);
    let mut state = seed;
    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    while out.len() < k {
        let idx = (next(&mut state) % n as u64) as usize;
        if chosen.insert(idx) {
            out.push(idx);
        }
    }
    out
}

/// Build a budgeted audit plan: always verify returned top-k, include a
/// margin-boundary window, then add deterministic leaf samples from the rest.
pub fn plan_retrieval_audit(
    pack: &Pack,
    query: &[i32],
    k: usize,
    boundary: usize,
    samples: usize,
    seed: u64,
) -> Result<AuditPlan, String> {
    if k == 0 {
        return Err("k must be at least 1".into());
    }
    let margin = retrieval_margin(pack, query, k)?;
    let mut all: Vec<(String, i128)> = pack
        .entries
        .iter()
        .map(|e| Ok((e.id.clone(), crate::retrieval::exact_dot(&e.vector, query)?)))
        .collect::<Result<_, String>>()?;
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let returned: Vec<String> = all.iter().take(k).map(|x| x.0.clone()).collect();
    let boundary_ids: Vec<String> = all
        .iter()
        .skip(k)
        .take(boundary)
        .map(|x| x.0.clone())
        .collect();
    let mut selected: HashSet<String> = returned
        .iter()
        .chain(boundary_ids.iter())
        .cloned()
        .collect();
    let remaining: Vec<String> = all
        .iter()
        .map(|x| x.0.clone())
        .filter(|id| !selected.contains(id))
        .collect();
    let mut sampled = Vec::new();
    if !remaining.is_empty() && samples > 0 {
        for idx in sample_indices(remaining.len(), samples, seed) {
            let id = remaining[idx].clone();
            if selected.insert(id.clone()) {
                sampled.push(id);
            }
        }
    }
    let mut all_targets = Vec::new();
    for id in returned
        .iter()
        .chain(boundary_ids.iter())
        .chain(sampled.iter())
    {
        if !all_targets.contains(id) {
            all_targets.push(id.clone());
        }
    }
    let n = pack.entries.len();
    let sampled_count = all_targets.len().min(n);
    Ok(AuditPlan {
        query_margin: margin.margin.map(|m| m.to_string()),
        returned,
        boundary: boundary_ids,
        sampled,
        all_targets,
        leaf_detection_if_all_sampled: leaf_detection_probability(n, 1, sampled_count),
    })
}
