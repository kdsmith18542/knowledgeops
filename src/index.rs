//! Rounded vector copies, which let a certificate rule an entry out without its
//! vector.
//!
//! # Copy
//!
//! The copy of a vector `v` is a code `c` of the same length, in which every
//! number is an odd integer from -15 to 15, with `N = v.v` and `R = v.c`. It
//! follows from `v` by the integer rule in [`RoundedCopy::of`]. A pack's index
//! root is the Merkle root over every entry's leaf hash and copy, in pack order.
//!
//! # Bound
//!
//! Let `q` be a query, `Q = q.q`, `P = c.q` and `C = c.c`. Split `v` and `q` into
//! their parts along `c` and orthogonal to it:
//!
//! ```text
//! v.q = R*P/C + v'.q'      with |v'|^2 = N - R^2/C and |q'|^2 = Q - P^2/C
//! ```
//!
//! By the Cauchy-Schwarz inequality `v'.q' <= |v'| |q'|`, so
//!
//! ```text
//! C * v.q <= U = R*P + ceil(sqrt(N*C - R^2)) * ceil(sqrt(Q*C - P^2))
//! ```
//!
//! The entry is ruled out only if `U / (C * sqrt(N))` is strictly below
//! `D / sqrt(K)`, where `D` and `K` are the dot product and squared length of the
//! k-th result. All of this is integer arithmetic, and the only rounding raises
//! the bound, so a ruled-out entry is neither a result nor a tie.

use crate::merkle::{hash_domain, merkle_root};
use crate::pack::{entry_leaf_hash, Entry, ModelBinding};
use crate::packed::code_bytes;
use crate::retrieval::{norm_squared, CosineScore};
use crate::wide::U384;

pub const INDEX_LEAF_DOMAIN: &str = "knowledgeops:rounded-leaf:v1";

/// The largest number in a code.
pub(crate) const CODE_MAX: i8 = 15;
/// Steps between zero and the largest magnitude in a vector.
const STEPS: u64 = 256;
/// Number of code ranges tried for each vector.
const RANGES: usize = 32;
/// Numbers summed before a partial sum is moved to 128 bits. A product of a code
/// and an `i32` is below 2^35, so a partial sum is below 2^51.
const CHUNK: usize = 1 << 16;

/// A rounded copy of a vector. See the [module documentation](self).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundedCopy {
    pub code: Vec<i8>,
    /// The squared length of the vector.
    pub norm_squared: u128,
    /// The dot product of the vector and the code.
    pub dot: i128,
}

fn square(code: &[i8]) -> u128 {
    let chunks = code.chunks(CHUNK).map(|chunk| {
        let squares = chunk.iter().map(|c| u32::from(c.unsigned_abs()).pow(2));
        u128::from(squares.sum::<u32>())
    });
    chunks.sum()
}

fn dot(code: &[i8], vector: &[i32]) -> i128 {
    let chunks = code.chunks(CHUNK).zip(vector.chunks(CHUNK));
    let sums = chunks.map(|(code, vector)| {
        let products = code.iter().zip(vector);
        let products = products.map(|(c, x)| i64::from(*c) * i64::from(*x));
        i128::from(products.sum::<i64>())
    });
    sums.sum()
}

impl RoundedCopy {
    /// The copy of `vector`.
    ///
    /// With `L` the largest magnitude in the vector, a number `x` is at step
    /// `s = floor(256 * |x| / L)`, and range `j` gives it the code
    /// `2 * min(7, floor(s / j)) + 1` with the sign of `x`. Zero counts as
    /// positive. Of the ranges 1 to 32, the one whose code has the largest cosine
    /// with the vector is used, and the first of equals.
    pub fn of(vector: &[i32]) -> Self {
        let largest = vector.iter().map(|x| x.unsigned_abs()).max();
        let largest = u64::from(largest.unwrap_or(0).max(1));
        let steps = vector
            .iter()
            .map(|x| (STEPS * u64::from(x.unsigned_abs()) / largest) as usize);
        let steps: Vec<usize> = steps.collect();
        // How many numbers are at each step or above, and the sum of their sizes.
        let (mut counts, mut sizes) = ([0u128; STEPS as usize + 1], [0u128; STEPS as usize + 1]);
        for (step, x) in steps.iter().zip(vector) {
            counts[*step] += 1;
            sizes[*step] += u128::from(x.unsigned_abs());
        }
        for step in (0..STEPS as usize).rev() {
            counts[step] += counts[step + 1];
            sizes[step] += sizes[step + 1];
        }
        // R and C of every range. Passing step `t * j` raises a code from `2t - 1`
        // to `2t + 1`, and its square by `8t`.
        let (mut best, mut best_r, mut best_c) = (1, 0, 1);
        for j in 1..=RANGES {
            let (mut r, mut c) = (sizes[0], counts[0]);
            for t in 1..=CODE_MAX as usize / 2 {
                r += 2 * sizes[t * j];
                c += 8 * t as u128 * counts[t * j];
            }
            // R / sqrt(C) is larger. Both sides are positive.
            if U384::product(&[r, r, best_c]) > U384::product(&[best_r, best_r, c]) {
                (best, best_r, best_c) = (j, r, c);
            }
        }
        let code = steps.iter().zip(vector).map(|(step, x)| {
            let code = 2 * (step / best).min(CODE_MAX as usize / 2) as i8 + 1;
            if *x < 0 {
                -code
            } else {
                code
            }
        });
        let code: Vec<i8> = code.collect();
        Self {
            norm_squared: norm_squared(vector),
            dot: dot(&code, vector),
            code,
        }
    }

    /// The leaf of the index for an entry with this copy.
    pub(crate) fn leaf(&self, entry_leaf: &[u8; 32]) -> [u8; 32] {
        hash_domain(
            INDEX_LEAF_DOMAIN,
            &[
                entry_leaf,
                &self.norm_squared.to_le_bytes(),
                &self.dot.to_le_bytes(),
                &code_bytes(&self.code),
            ],
        )
    }

    /// Whether the bound shows that the vector behind this copy scores strictly
    /// below `kth` for `query`.
    ///
    /// Fails if the numbers contradict each other, or are too large for the
    /// arithmetic, which takes more than 2^27 dimensions for a true copy.
    pub(crate) fn is_below(&self, query: &[i32], kth: &CosineScore) -> Result<bool, String> {
        const TOO_LARGE: &str = "rounded copy has numbers that are too large";
        if self.code.len() != query.len() {
            return Err("rounded copy and query have different lengths".into());
        }
        if self.norm_squared == 0 {
            return Err("rounded copy has a length of zero".into());
        }
        let (c, p) = (square(&self.code), dot(&self.code, query));
        // ceil(sqrt(length * C - product^2))
        let across = |length: u128, product: i128| {
            let product = product.unsigned_abs();
            let squares = length.checked_mul(c).zip(product.checked_mul(product));
            let (whole, along) = squares.ok_or(TOO_LARGE)?;
            let rest = whole
                .checked_sub(along)
                .ok_or("rounded copy has a dot product above its lengths")?;
            let root = rest.isqrt();
            Ok::<_, String>(root + u128::from(root * root != rest))
        };
        let across = across(self.norm_squared, self.dot)?
            .checked_mul(across(kth.query_norm_squared(), p)?)
            .and_then(|product| i128::try_from(product).ok());
        let bound = self
            .dot
            .checked_mul(p)
            .zip(across)
            .and_then(|(along, across)| along.checked_add(across))
            .ok_or(TOO_LARGE)?;
        let scaled = kth.dot().unsigned_abs().checked_mul(c).ok_or(TOO_LARGE)?;
        // bound / (C * sqrt(N)) < D / sqrt(K)
        let order = bound.signum().cmp(&kth.dot().signum()).then_with(|| {
            let bound_size = bound.unsigned_abs();
            let order = U384::product(&[bound_size, bound_size, kth.entry_norm_squared()])
                .cmp(&U384::product(&[scaled, scaled, self.norm_squared]));
            if bound < 0 {
                order.reverse()
            } else {
                order
            }
        });
        Ok(order.is_lt())
    }
}

/// The index root over the leaf hashes of `entries`, given in the same order.
pub(crate) fn index_root_over<'a>(
    entries: impl Iterator<Item = (&'a Entry, [u8; 32])>,
) -> [u8; 32] {
    let leaves: Vec<[u8; 32]> = entries
        .map(|(entry, leaf)| RoundedCopy::of(&entry.vector).leaf(&leaf))
        .collect();
    merkle_root(&leaves)
}

/// The index root that a pack with these entries commits to.
pub fn index_root(entries: &[Entry], model: &ModelBinding) -> [u8; 32] {
    index_root_over(entries.iter().map(|e| (e, entry_leaf_hash(e, model))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(seed: u64) -> impl FnMut() -> i32 {
        let mut state = seed;
        move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 32) as i32
        }
    }

    /// The code of range `j`, straight from the rule.
    fn code_of_range(vector: &[i32], j: u64) -> Vec<i8> {
        let size = |x: &i32| u64::from(x.unsigned_abs());
        let largest = vector.iter().map(size).max().unwrap();
        let code = |x: &i32| (2 * (256 * size(x) / largest / j).min(7) + 1) as i8;
        let signed = |x: &i32| if *x < 0 { -code(x) } else { code(x) };
        vector.iter().map(signed).collect()
    }

    #[test]
    fn the_rule_is_fixed() {
        let copy = RoundedCopy::of(&[100, -50, 0, 7]);
        // Range 32: cells of 12.5, so the codes are 15, -9, 1 and 1.
        assert_eq!(copy.code, [15, -9, 1, 1]);
        assert_eq!((copy.norm_squared, copy.dot), (12_549, 1_957));
        assert_eq!(RoundedCopy::of(&[i32::MIN]).code, [-15]);

        let mut next = numbers(3);
        for case in 0..400 {
            let vector: Vec<i32> = (0..1 + case % 40).map(|_| next() >> (case % 31)).collect();
            if vector.iter().all(|x| *x == 0) {
                continue;
            }
            let copy = RoundedCopy::of(&vector);
            let codes: Vec<Vec<i8>> = (1..=32).map(|j| code_of_range(&vector, j)).collect();
            // R^2 * C' orders the cosines R / sqrt(C).
            let score = |code: &[i8]| (dot(code, &vector).unsigned_abs(), square(code));
            let first_best = codes.iter().find(|code| {
                let (r, c) = score(code);
                codes.iter().all(|other| {
                    let (s, d) = score(other);
                    U384::product(&[r, r, d]) >= U384::product(&[s, s, c])
                })
            });
            assert_eq!(Some(&copy.code), first_best, "{vector:?}");
        }
    }

    /// Small, large, equal, opposite and orthogonal vectors, with every entry as the
    /// k-th result in turn.
    #[test]
    fn a_ruled_out_vector_always_scores_strictly_lower() {
        let mut next = numbers(0x1234_5678_9abc_def0);
        let (mut ruled_out, mut pairs) = (0, 0);
        for case in 0..3_000 {
            let dimension = 1 + next().unsigned_abs() as usize % 12;
            let mut vector = || -> Vec<i32> {
                let number = |_| match case % 5 {
                    0 => next() % 4,
                    1 => next(),
                    2 => i32::MAX - (next() & 1),
                    3 => i32::MIN + (next() & 1),
                    _ => next() >> 20,
                };
                (0..dimension).map(number).collect()
            };
            let query = vector();
            let mut vectors: Vec<Vec<i32>> = (0..6).map(|_| vector()).collect();
            vectors.push(query.clone());
            vectors.push(query.iter().map(|x| x.saturating_neg()).collect());
            let scores: Vec<_> = vectors
                .iter()
                .filter_map(|v| Some((v, CosineScore::new(v, &query).ok()?)))
                .collect();
            for (vector, score) in &scores {
                let copy = RoundedCopy::of(vector);
                for (_, kth) in &scores {
                    pairs += 1;
                    if copy.is_below(&query, kth).unwrap() {
                        assert!(
                            score.cmp_for_same_query(kth).is_lt(),
                            "{vector:?} {query:?}"
                        );
                        ruled_out += 1;
                    }
                }
            }
        }
        assert!(ruled_out * 5 > pairs, "{ruled_out} of {pairs}");
    }

    #[test]
    fn contradictory_and_oversized_numbers_are_errors() {
        let query = [5, -3, 2];
        let kth = CosineScore::new(&[5, -3, 1], &query).unwrap();
        let good = RoundedCopy::of(&[-5, 3, 4]);
        assert_eq!(good.is_below(&query, &kth), Ok(true));
        let with = |norm_squared, dot| RoundedCopy {
            norm_squared,
            dot,
            code: good.code.clone(),
        };
        for (copy, reason) in [
            (with(0, 0), "length of zero"),
            (with(1, good.dot), "above its lengths"),
            (with(u128::MAX, good.dot), "too large"),
            (with(good.norm_squared, i128::MIN), "too large"),
            (with(u128::MAX / 400, 1), "too large"),
        ] {
            let error = copy.is_below(&query, &kth).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
        assert!(good.is_below(&query[..2], &kth).is_err());
    }
}
