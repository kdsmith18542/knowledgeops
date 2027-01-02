use crate::merkle::hex;
use crate::pack::{vector_sha256, verify_pack, Pack, TrustedRoot};
use crate::wide::U384;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// The ranking rule: cosine similarity in descending order, decided exactly with
/// integers, then entry id in ascending byte order. Packs name it in `ranking`.
pub const RANKING: &str = "cosine-exact/1";

pub const CLAIM_FORMAT: &str = "knowledgeops-retrieval-claim/1";

/// Number of decimal places in [`CosineScore::gap_at_least`].
const GAP_DECIMALS: usize = 12;
const GAP_SCALE: u128 = 10u128.pow(GAP_DECIMALS as u32);

/// An exact cosine similarity:
/// `dot / sqrt(entry_norm_squared * query_norm_squared)`.
///
/// The square root is usually irrational, so the score is kept as the three
/// integers that define it. In JSON each one is a decimal string.
///
/// A product of two `i32` values is at most 2^62 in magnitude, so for any vector
/// length that fits in a `usize` each of the three integers is at most 2^126.
/// Comparing two cosines multiplies three of them, which stays below 2^384.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    expecting = "an exact cosine score with dot, entry_norm_squared and query_norm_squared"
)]
pub struct CosineScore {
    #[serde(with = "decimal")]
    dot: i128,
    #[serde(with = "decimal")]
    entry_norm_squared: u128,
    #[serde(with = "decimal")]
    query_norm_squared: u128,
}

/// Integers as decimal strings, because JSON readers may round large numbers.
pub(crate) mod decimal {
    use serde::{de::Error, Deserialize, Deserializer, Serializer};
    use std::fmt::Display;
    use std::str::FromStr;

    pub fn serialize<T: Display, S: Serializer>(value: &T, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(value)
    }

    pub fn deserialize<'de, T, D>(d: D) -> Result<T, D::Error>
    where
        T: FromStr,
        T::Err: Display,
        D: Deserializer<'de>,
    {
        String::deserialize(d)?.parse().map_err(D::Error::custom)
    }
}

impl CosineScore {
    /// The cosine of `entry` and `query`. Fails if the lengths differ or either
    /// vector is all zeros, because a zero vector has no direction.
    pub fn new(entry: &[i32], query: &[i32]) -> Result<Self, String> {
        let dot = exact_dot(entry, query)?;
        let entry_norm_squared = norm_squared(entry);
        let query_norm_squared = norm_squared(query);
        if entry_norm_squared == 0 {
            return Err("entry vector is all zeros and has no cosine".into());
        }
        if query_norm_squared == 0 {
            return Err("query vector is all zeros and has no cosine".into());
        }
        Ok(Self {
            dot,
            entry_norm_squared,
            query_norm_squared,
        })
    }

    pub fn dot(&self) -> i128 {
        self.dot
    }

    pub fn entry_norm_squared(&self) -> u128 {
        self.entry_norm_squared
    }

    pub fn query_norm_squared(&self) -> u128 {
        self.query_norm_squared
    }

    /// Compare two cosines for the same query, exactly.
    ///
    /// The query length divides both sides and cancels. Scores with different
    /// signs are ordered by sign. Otherwise `a.dot^2 * b.entry_norm_squared` is
    /// compared with `b.dot^2 * a.entry_norm_squared`, and the result is reversed
    /// when both are negative.
    pub fn cmp_for_same_query(&self, other: &Self) -> Ordering {
        let sign = self.dot.signum();
        sign.cmp(&other.dot.signum()).then_with(|| {
            let (a, b) = (self.dot.unsigned_abs(), other.dot.unsigned_abs());
            let magnitude = U384::product(&[a, a, other.entry_norm_squared])
                .cmp(&U384::product(&[b, b, self.entry_norm_squared]));
            if sign < 0 {
                magnitude.reverse()
            } else {
                magnitude
            }
        })
    }

    /// The cosine in units of 10^-12, rounded down and rounded up.
    fn scaled_bounds(&self) -> (i128, i128) {
        let dot = self.dot.unsigned_abs();
        let target = U384::product(&[GAP_SCALE * GAP_SCALE, dot, dot]);
        // units^2 * norms <= scale^2 * dot^2 exactly when units <= scale * |cosine|.
        let square = |units: u128| {
            U384::product(&[
                units * units,
                self.entry_norm_squared,
                self.query_norm_squared,
            ])
        };
        let (mut low, mut high) = (0, GAP_SCALE);
        while low < high {
            let mid = (low + high).div_ceil(2);
            if square(mid) <= target {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        let down = low as i128;
        let up = down + i128::from(square(low) != target);
        if self.dot < 0 {
            (-up, -down)
        } else {
            (down, up)
        }
    }

    /// A lower bound, with 12 decimal places, on how far this cosine is above
    /// `other`. The true gap is less than 2 * 10^-12 above it. Returns zero when
    /// this cosine is not above `other` or the gap is too small to show.
    pub fn gap_at_least(&self, other: &Self) -> String {
        let units = (self.scaled_bounds().0 - other.scaled_bounds().1).max(0) as u128;
        format!(
            "{}.{:0width$}",
            units / GAP_SCALE,
            units % GAP_SCALE,
            width = GAP_DECIMALS
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoredEntry {
    pub id: String,
    pub source: String,
    pub score: CosineScore,
    pub tie_beyond_k: bool,
}

/// One result of a search.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ClaimedHit {
    pub id: String,
    pub source: String,
    pub score: CosineScore,
}

/// The result of a search, with the pack, query, `k` and ranking it is for. It is
/// what `query` prints. Nothing in it is trusted: a checker supplies the pack
/// root, the query and `k`, and every field has to agree with them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub format: String,
    pub pack_root: String,
    /// Computed from the query vector as an entry's `vector_sha256` is from its own.
    pub query_vector_sha256: String,
    pub k: usize,
    /// The ranking rule, [`RANKING`].
    pub ranking: String,
    pub hits: Vec<ClaimedHit>,
    /// Entries outside the hits whose cosine equals that of the last hit.
    pub ties_beyond_k: usize,
}

impl Claim {
    /// The true result of searching `pack`. Does not authenticate `pack`.
    pub fn exact(pack: &Pack, query: &[i32], k: usize) -> Result<Self, String> {
        let (hits, ties_beyond_k) = exact_top_k_with_ties(pack, query, k)?;
        Ok(Self {
            format: CLAIM_FORMAT.into(),
            pack_root: hex(&pack.header().pack_root()),
            query_vector_sha256: vector_sha256(query),
            k,
            ranking: RANKING.into(),
            hits: hits
                .into_iter()
                .map(|hit| ClaimedHit {
                    id: hit.id,
                    source: hit.source,
                    score: hit.score,
                })
                .collect(),
            ties_beyond_k,
        })
    }

    /// Read a claim. Missing and unknown fields and other formats are refused.
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| format!("parse claim: {e}"))?;
        let format = value.get("format").and_then(|format| format.as_str());
        if format != Some(CLAIM_FORMAT) {
            return Err(format!(
                "unsupported claim format: {} (expected {CLAIM_FORMAT}; run the search again with query)",
                format.unwrap_or("none")
            ));
        }
        serde_json::from_slice(bytes).map_err(|e| format!("parse claim: {e}"))
    }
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

pub(crate) fn norm_squared(vector: &[i32]) -> u128 {
    vector
        .iter()
        .map(|x| u128::from(x.unsigned_abs()) * u128::from(x.unsigned_abs()))
        .sum()
}

/// Every entry in ranking order. Does not authenticate `pack`.
pub(crate) fn rank_entries(pack: &Pack, query: &[i32]) -> Result<Vec<ScoredEntry>, String> {
    if query.len() != pack.model.dimension {
        return Err(format!(
            "query has {} dimensions, expected {}",
            query.len(),
            pack.model.dimension
        ));
    }
    let mut ranked = pack
        .entries
        .iter()
        .map(|e| {
            Ok(ScoredEntry {
                id: e.id.clone(),
                source: e.source.clone(),
                score: CosineScore::new(&e.vector, query)
                    .map_err(|error| format!("entry {}: {error}", e.id))?,
                tie_beyond_k: false,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    ranked.sort_by(|a, b| {
        b.score
            .cmp_for_same_query(&a.score)
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(ranked)
}

/// Exact top-k by cosine, and the number of entries outside the k results whose
/// cosine equals that of the k-th result.
pub fn exact_top_k_with_ties(
    pack: &Pack,
    query: &[i32],
    k: usize,
) -> Result<(Vec<ScoredEntry>, usize), String> {
    let mut ranked = rank_entries(pack, query)?;
    let ties = ties_beyond(&ranked, k);
    ranked.truncate(k);
    Ok((ranked, ties))
}

/// How many entries after the first `k` have the same cosine as the k-th.
pub(crate) fn ties_beyond(ranked: &[ScoredEntry], k: usize) -> usize {
    let (returned, excluded) = ranked.split_at(k.min(ranked.len()));
    returned.last().map_or(0, |last| {
        excluded
            .iter()
            .take_while(|e| e.score.cmp_for_same_query(&last.score).is_eq())
            .count()
    })
}

/// Verify `pack` against `trusted`, then compare `claim` with the exact result of
/// searching it for `query` and `k`.
pub fn verify_claimed_retrieval(
    pack: &Pack,
    trusted: &TrustedRoot,
    query: &[i32],
    k: usize,
    claim: &Claim,
) -> Result<(), Vec<String>> {
    verify_pack(pack, trusted)?;
    compare_with_exact_top_k(pack, query, k, claim)
}

/// Compare every field of `claim` with the exact result. Does not authenticate
/// `pack`.
pub(crate) fn compare_with_exact_top_k(
    pack: &Pack,
    query: &[i32],
    k: usize,
    claim: &Claim,
) -> Result<(), Vec<String>> {
    let exact = Claim::exact(pack, query, k).map_err(|e| vec![e])?;
    let mut errors = Vec::new();
    for (field, want, got) in [
        ("format", &exact.format, &claim.format),
        ("pack_root", &exact.pack_root, &claim.pack_root),
        (
            "query_vector_sha256",
            &exact.query_vector_sha256,
            &claim.query_vector_sha256,
        ),
        ("ranking", &exact.ranking, &claim.ranking),
    ] {
        if want != got {
            errors.push(format!("{field}: expected {want}, claimed {got}"));
        }
    }
    for (field, want, got) in [
        ("k", exact.k, claim.k),
        ("number of hits", exact.hits.len(), claim.hits.len()),
        ("ties_beyond_k", exact.ties_beyond_k, claim.ties_beyond_k),
    ] {
        if want != got {
            errors.push(format!("{field}: expected {want}, claimed {got}"));
        }
    }
    for (i, (want, got)) in exact.hits.iter().zip(&claim.hits).enumerate() {
        if want.id != got.id {
            errors.push(format!(
                "hit {i}: expected id {}, claimed {}",
                want.id, got.id
            ));
        }
        if want.source != got.source {
            errors.push(format!(
                "hit {i} {}: expected source {:?}, claimed {:?}",
                want.id, want.source, got.source
            ));
        }
        if want.score != got.score {
            errors.push(format!(
                "hit {i} {}: expected score {:?}, claimed {:?}",
                want.id, want.score, got.score
            ));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
