use crate::pack::Pack;
use crate::retrieval::{rank_entries, ties_beyond, CosineScore, RANKING};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MarginInfo {
    /// The ranking rule, [`RANKING`].
    pub ranking: String,
    pub kth_score: Option<CosineScore>,
    pub best_excluded_score: Option<CosineScore>,
    /// Lower bound on the cosine gap between the two scores; see
    /// [`CosineScore::gap_at_least`].
    pub margin_at_least: Option<String>,
    pub ties_beyond_k: usize,
}

/// Cosine gap between the k-th returned entry and the best excluded entry.
/// A smaller margin means a small vector change can move the boundary.
pub fn retrieval_margin(pack: &Pack, query: &[i32], k: usize) -> Result<MarginInfo, String> {
    if k == 0 {
        return Err("k must be at least 1".into());
    }
    let ranked = rank_entries(pack, query)?;
    let kth_score = ranked.iter().take(k).next_back().map(|e| e.score);
    let best_excluded_score = ranked.get(k).map(|e| e.score);
    Ok(MarginInfo {
        ranking: RANKING.into(),
        kth_score,
        best_excluded_score,
        margin_at_least: kth_score
            .zip(best_excluded_score)
            .map(|(kth, excluded)| kth.gap_at_least(&excluded)),
        ties_beyond_k: ties_beyond(&ranked, k),
    })
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AuditPlan {
    /// The ranking rule, [`RANKING`].
    pub ranking: String,
    /// See [`MarginInfo::margin_at_least`].
    pub margin_at_least: Option<String>,
    pub returned: Vec<String>,
    pub boundary: Vec<String>,
    pub sampled: Vec<String>,
    pub all_targets: Vec<String>,
    /// Entries that `sampled` was drawn from: all except the returned and
    /// boundary ones.
    pub random_population: usize,
    /// The chance that the random samples include one bad entry of that
    /// population, if its maker could not predict the seed. Null if the
    /// population is empty. Entries must be recomputed to show that they are bad.
    pub chance_samples_include_one_bad_entry: Option<f64>,
}

/// The ids of the exact top `k` and of the `boundary` entries ranked after them.
/// Does not authenticate `pack`.
pub(crate) fn searched_entries(
    pack: &Pack,
    query: &[i32],
    k: usize,
    boundary: usize,
) -> Result<(Vec<String>, Vec<String>), String> {
    if k == 0 {
        return Err("k must be at least 1".into());
    }
    let mut ids = rank_entries(pack, query)?.into_iter().map(|x| x.id);
    let returned = ids.by_ref().take(k).collect();
    Ok((returned, ids.take(boundary).collect()))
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

/// Build an audit plan: the returned top k, the entries just outside it, and
/// samples of the rest chosen by `seed`. The margin is reported for information
/// and does not affect the plan. [`crate::recompute`] carries out an audit.
pub fn plan_retrieval_audit(
    pack: &Pack,
    query: &[i32],
    k: usize,
    boundary: usize,
    samples: usize,
    seed: u64,
) -> Result<AuditPlan, String> {
    let margin = retrieval_margin(pack, query, k)?;
    let (returned, boundary) = searched_entries(pack, query, k, boundary)?;
    let remaining: Vec<String> = rank_entries(pack, query)?
        .into_iter()
        .skip(returned.len() + boundary.len())
        .map(|x| x.id)
        .collect();
    let sampled: Vec<String> = if remaining.is_empty() {
        Vec::new()
    } else {
        sample_indices(remaining.len(), samples, seed)
            .into_iter()
            .map(|i| remaining[i].clone())
            .collect()
    };
    let all_targets = [&returned, &boundary, &sampled]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let chance = (!remaining.is_empty()).then(|| sampled.len() as f64 / remaining.len() as f64);
    Ok(AuditPlan {
        ranking: RANKING.into(),
        margin_at_least: margin.margin_at_least,
        returned,
        boundary,
        sampled,
        all_targets,
        random_population: remaining.len(),
        chance_samples_include_one_bad_entry: chance,
    })
}
