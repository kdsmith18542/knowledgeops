//! Audit arithmetic for random-leaf sampling and returned-passage checks.
//!
//! The random-leaf formula is the standard sampling bound used by Amber
//! (`1 - C(n-m, k) / C(n, k)`); returned-passage auditing is exact when the
//! claimed top-k is checked against the committed pack. Both apply to wrong
//! vectors only when the checked entries are recomputed (see `recompute`).

/// Probability that a uniform sample of `samples` leaves without replacement
/// detects at least one corrupted leaf when `corrupted` of `entries` are bad.
pub fn leaf_detection_probability(entries: usize, corrupted: usize, samples: usize) -> f64 {
    if corrupted == 0 || samples == 0 || entries == 0 {
        return 0.0;
    }
    if corrupted >= entries {
        return 1.0;
    }
    let k = samples.min(entries);
    if k > entries - corrupted {
        return 1.0;
    }
    // P(miss) = product_{i=0}^{k-1} (entries - corrupted - i) / (entries - i)
    let mut miss = 1.0_f64;
    for i in 0..k {
        let num = (entries - corrupted - i) as f64;
        let den = (entries - i) as f64;
        miss *= num / den;
        if miss < 1e-300 {
            return 1.0;
        }
    }
    (1.0 - miss).clamp(0.0, 1.0)
}

/// Smallest uniform leaf sample size that reaches `confidence` for at least
/// one corrupted leaf, or `entries` if even sampling everything is required.
pub fn required_leaf_samples(entries: usize, corrupted: usize, confidence: f64) -> usize {
    if corrupted == 0 || entries == 0 {
        return 0;
    }
    if confidence <= 0.0 {
        return 0;
    }
    if confidence >= 1.0 {
        return entries;
    }
    let mut lo = 1usize;
    let mut hi = entries.min(entries.saturating_sub(corrupted) + 1);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if leaf_detection_probability(entries, corrupted, mid) >= confidence {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    lo
}

/// A single returned passage is checked exactly whenever it is returned; this
/// helper documents the two-part guarantee for a targeted single-leaf hijack:
/// a tampered returned passage is caught with probability 1, while a poisoned
/// leaf that is not returned is only exposed to the random-leaf sample. `entries`
/// counts the entries that the sample is drawn from.
pub fn targeted_hijack_detection(
    entries: usize,
    samples: usize,
    returned_passage_checked: bool,
) -> f64 {
    if returned_passage_checked {
        1.0
    } else if entries == 0 {
        0.0
    } else {
        samples.min(entries) as f64 / entries as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amber_example_is_reasonable() {
        let p = leaf_detection_probability(100, 10, 10);
        assert!((p - 0.6695).abs() < 0.01, "p={p}");
        let p0 = leaf_detection_probability(100, 0, 10);
        assert_eq!(p0, 0.0);
        let all = leaf_detection_probability(100, 100, 1);
        assert_eq!(all, 1.0);
    }

    #[test]
    fn required_samples_reaches_confidence() {
        let k = required_leaf_samples(1000, 10, 0.95);
        assert!(leaf_detection_probability(1000, 10, k) >= 0.95);
        assert!(k == 0 || leaf_detection_probability(1000, 10, k - 1) < 0.95);
    }

    #[test]
    fn targeted_returned_check_is_exact() {
        assert_eq!(targeted_hijack_detection(1000, 10, true), 1.0);
        assert_eq!(targeted_hijack_detection(1000, 10, false), 0.01);
    }
}
