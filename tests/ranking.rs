//! Exact cosine ranking, compared with an independent big-integer calculation.

use knowledgeops_pack::pack::{build_pack, check_consistency, ModelBinding, Pack, RawEntry};
use knowledgeops_pack::policy::retrieval_margin;
use knowledgeops_pack::retrieval::{
    exact_dot, exact_top_k_with_ties, parse_claimed, verify_claimed_retrieval, CosineScore, RANKING,
};
use std::cmp::Ordering;

/// Non-negative integers as base 10^9 digits, least significant first.
mod reference {
    use std::cmp::Ordering;

    const BASE: u64 = 1_000_000_000;

    fn trim(mut n: Vec<u64>) -> Vec<u64> {
        while n.last() == Some(&0) {
            n.pop();
        }
        n
    }

    pub fn int(mut value: u64) -> Vec<u64> {
        let mut out = Vec::new();
        while value > 0 {
            out.push(value % BASE);
            value /= BASE;
        }
        out
    }

    fn add(a: &[u64], b: &[u64]) -> Vec<u64> {
        let mut out = Vec::new();
        let mut carry = 0;
        for i in 0..a.len().max(b.len()) + 1 {
            let sum = a.get(i).unwrap_or(&0) + b.get(i).unwrap_or(&0) + carry;
            out.push(sum % BASE);
            carry = sum / BASE;
        }
        trim(out)
    }

    fn sub(a: &[u64], b: &[u64]) -> Vec<u64> {
        let mut out = Vec::new();
        let mut borrow = 0;
        for (i, digit) in a.iter().enumerate() {
            let take = b.get(i).unwrap_or(&0) + borrow;
            borrow = u64::from(*digit < take);
            out.push(digit + borrow * BASE - take);
        }
        trim(out)
    }

    pub fn mul(a: &[u64], b: &[u64]) -> Vec<u64> {
        let mut out = vec![0; a.len() + b.len() + 1];
        for (i, x) in a.iter().enumerate() {
            let mut carry = 0;
            for j in 0..=b.len() {
                let sum = out[i + j] + x * b.get(j).unwrap_or(&0) + carry;
                out[i + j] = sum % BASE;
                carry = sum / BASE;
            }
        }
        trim(out)
    }

    pub fn cmp(a: &[u64], b: &[u64]) -> Ordering {
        a.len()
            .cmp(&b.len())
            .then_with(|| a.iter().rev().cmp(b.iter().rev()))
    }

    /// The sign and magnitude of a dot product.
    fn dot(a: &[i32], b: &[i32]) -> (Ordering, Vec<u64>) {
        let (mut positive, mut negative) = (Vec::new(), Vec::new());
        for (x, y) in a.iter().zip(b) {
            let term = mul(
                &int(u64::from(x.unsigned_abs())),
                &int(u64::from(y.unsigned_abs())),
            );
            let side = if (*x < 0) == (*y < 0) {
                &mut positive
            } else {
                &mut negative
            };
            *side = add(side, &term);
        }
        match cmp(&positive, &negative) {
            Ordering::Less => (Ordering::Less, sub(&negative, &positive)),
            sign => (sign, sub(&positive, &negative)),
        }
    }

    pub fn cmp_cosines(a: &[i32], b: &[i32], query: &[i32]) -> Ordering {
        let ((sign_a, dot_a), (sign_b, dot_b)) = (dot(a, query), dot(b, query));
        if sign_a != sign_b {
            return sign_a.cmp(&sign_b);
        }
        let left = mul(&mul(&dot_a, &dot_a), &dot(b, b).1);
        let right = mul(&mul(&dot_b, &dot_b), &dot(a, a).1);
        if sign_a == Ordering::Less {
            cmp(&right, &left)
        } else {
            cmp(&left, &right)
        }
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    /// Small values give many ties; the others cover the full range and its ends.
    fn vector(&mut self, style: u64, dimension: usize) -> Vec<i32> {
        loop {
            let v: Vec<i32> = (0..dimension)
                .map(|_| {
                    let r = self.next();
                    match style {
                        0 => (r % 5) as i32 - 2,
                        1 => r as i32,
                        2 => i32::MAX - (r % 3) as i32,
                        _ => i32::MIN + (r % 3) as i32,
                    }
                })
                .collect();
            if v.iter().any(|x| *x != 0) {
                return v;
            }
        }
    }
}

fn pack(vectors: &[(&str, Vec<i32>)]) -> Pack {
    try_pack(vectors).unwrap()
}

fn try_pack(vectors: &[(&str, Vec<i32>)]) -> Result<Pack, String> {
    let model = ModelBinding {
        name: "test-model".into(),
        weights_sha256: "w".into(),
        config_sha256: "c".into(),
        tokenizer_sha256: "t".into(),
        arithmetic: "test".into(),
        activation_bits: 16,
        dimension: vectors[0].1.len(),
    };
    let raw = vectors
        .iter()
        .map(|(id, vector)| RawEntry {
            id: (*id).into(),
            source: String::new(),
            text: String::new(),
            vector: vector.clone(),
        })
        .collect();
    build_pack(model, "test".into(), raw)
}

fn ids(pack: &Pack, query: &[i32], k: usize) -> (Vec<String>, usize) {
    let (hits, ties) = exact_top_k_with_ties(pack, query, k).unwrap();
    (hits.into_iter().map(|h| h.id).collect(), ties)
}

#[test]
fn comparison_matches_independent_big_integers() {
    let mut random = Random(1);
    let mut seen = [0; 3];
    let mut differs_from_dot = 0;
    for case in 0..20_000 {
        let dimension = 1 + (random.next() % 6) as usize;
        let style = case % 4;
        let query_style = random.next() % 4;
        let query = random.vector(query_style, dimension);
        let a = random.vector(style, dimension);
        let b = random.vector(style, dimension);
        let score = |v: &[i32]| CosineScore::new(v, &query).unwrap();
        let expected = reference::cmp_cosines(&a, &b, &query);
        assert_eq!(
            score(&a).cmp_for_same_query(&score(&b)),
            expected,
            "{a:?} {b:?} {query:?}"
        );
        seen[(expected as i8 + 1) as usize] += 1;
        let by_dot = exact_dot(&a, &query)
            .unwrap()
            .cmp(&exact_dot(&b, &query).unwrap());
        differs_from_dot += usize::from(by_dot != expected);
    }
    assert!(seen.iter().all(|n| *n > 500), "{seen:?}");
    assert!(differs_from_dot > 500, "{differs_from_dot}");
}

#[test]
fn length_does_not_affect_rank() {
    let query = [10, 0];
    let long = vec![30, 40];
    let aligned = vec![3, 1];
    assert!(exact_dot(&long, &query).unwrap() > exact_dot(&aligned, &query).unwrap());
    let pack = pack(&[("long", long), ("aligned", aligned)]);
    assert_eq!(ids(&pack, &query, 1).0, ["aligned"]);
}

#[test]
fn negative_and_orthogonal_entries_are_ordered() {
    let pack = pack(&[
        ("opposite", vec![-1, 0]),
        ("away-long", vec![-10, 10]),
        ("orthogonal", vec![0, 7]),
        ("away", vec![-2, 1]),
        ("toward", vec![1, 5]),
    ]);
    let order = ["toward", "orthogonal", "away-long", "away", "opposite"];
    assert_eq!(ids(&pack, &[3, 0], 5).0, order);
}

#[test]
fn ties_are_exact_and_broken_by_id() {
    let pack = pack(&[
        ("c", vec![1, 2]),
        ("b", vec![1_000_000_000, 2_000_000_000]),
        ("a", vec![3, 6]),
        // Almost the same direction as b, and indistinguishable in f64.
        ("near", vec![1_000_000_000, 1_999_999_999]),
    ]);
    assert_eq!(
        ids(&pack, &[1, 2], 2),
        (vec!["a".to_string(), "b".into()], 1)
    );
    assert_eq!(ids(&pack, &[1, 2], 3).1, 0);
    let margin = retrieval_margin(&pack, &[1, 2], 3).unwrap();
    assert_eq!(margin.margin_at_least.as_deref(), Some("0.000000000000"));
    assert_eq!(margin.ties_beyond_k, 0);
}

#[test]
fn extreme_values_do_not_overflow() {
    let dimension = 100_000;
    let low = vec![i32::MIN; dimension];
    let mut almost = low.clone();
    almost[0] += 1;
    let pack = pack(&[
        ("almost", almost),
        ("high", vec![i32::MAX; dimension]),
        ("low", low.clone()),
    ]);
    assert_eq!(ids(&pack, &low, 3).0, ["low", "almost", "high"]);
    let score = CosineScore::new(&low, &low).unwrap();
    assert_eq!(score.dot(), 100_000 << 62);
    assert_eq!(score.entry_norm_squared(), 100_000 << 62);
    let opposite = CosineScore::new(&vec![i32::MAX; dimension], &low).unwrap();
    assert_eq!(score.gap_at_least(&opposite), "2.000000000000");
}

#[test]
fn gap_is_a_lower_bound() {
    let query = [1, 0];
    let score = |v: [i32; 2]| CosineScore::new(&v, &query).unwrap();
    // cos = 1/sqrt(2) = 0.70710678118654...; 3/5; 0; -1/sqrt(2)
    assert_eq!(score([1, 1]).gap_at_least(&score([3, 4])), "0.107106781186");
    assert_eq!(score([3, 4]).gap_at_least(&score([0, 1])), "0.600000000000");
    assert_eq!(
        score([0, 1]).gap_at_least(&score([-1, 1])),
        "0.707106781186"
    );
    assert_eq!(
        score([1, 1]).gap_at_least(&score([-1, 1])),
        "1.414213562372"
    );
    assert_eq!(score([3, 4]).gap_at_least(&score([1, 1])), "0.000000000000");
}

#[test]
fn zero_vectors_are_refused() {
    let error = try_pack(&[("a", vec![1, 0]), ("z", vec![0, 0])]).unwrap_err();
    assert_eq!(error, "entry z: vector is all zeros and has no cosine");

    let mut pack = pack(&[("a", vec![1, 0])]);
    assert!(exact_top_k_with_ties(&pack, &[0, 0], 1)
        .unwrap_err()
        .contains("query vector is all zeros"));
    pack.entries[0].vector = vec![0, 0];
    assert!(check_consistency(&pack)
        .unwrap_err()
        .contains(&"entry a: vector is all zeros and has no cosine".to_string()));
    assert!(exact_top_k_with_ties(&pack, &[1, 0], 1).is_err());
}

#[test]
fn claimed_scores_and_ranking_are_checked() {
    use knowledgeops_pack::pack::TrustedRoot;
    let pack = pack(&[("a", vec![3, 4]), ("b", vec![1, 5])]);
    let root = TrustedRoot::new(pack.header().pack_root());
    let score = |dot: &str| {
        serde_json::json!({
            "dot": dot, "entry_norm_squared": "25", "query_norm_squared": "4",
        })
    };
    let check = |claim: serde_json::Value| -> Result<(), String> {
        let hits = parse_claimed(&claim)?;
        verify_claimed_retrieval(&pack, &root, &[2, 0], 1, &hits).map_err(|e| e.join("\n"))
    };
    let hits = serde_json::json!([{"id": "a", "score": score("6")}]);
    check(hits.clone()).unwrap();
    check(serde_json::json!({"ranking": RANKING, "hits": hits})).unwrap();
    check(serde_json::json!([{"id": "a"}])).unwrap();

    let error = check(serde_json::json!({"ranking": "dot-product", "hits": hits})).unwrap_err();
    assert!(error.contains("not supported"));
    let error = check(serde_json::json!([{"id": "a", "score": score("7")}])).unwrap_err();
    assert!(error.contains("expected score"));
    let error = check(serde_json::json!([{"id": "a", "score": "6"}])).unwrap_err();
    assert!(error.contains("expected an exact cosine score"), "{error}");
}

#[test]
fn reference_arithmetic_is_sound() {
    // (10^9 + 1)^2 = 10^18 + 2 * 10^9 + 1
    let n = reference::int(1_000_000_001);
    assert_eq!(reference::mul(&n, &n), vec![1, 2, 1]);
    let big = reference::int(u64::MAX);
    assert_eq!(reference::cmp(&big, &n), Ordering::Greater);
}
