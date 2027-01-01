//! Exact 384-bit unsigned products for comparing cosines without rounding.

use std::cmp::Ordering;

const LIMBS: usize = 6;

/// An unsigned 384-bit integer, least significant limb first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct U384([u64; LIMBS]);

impl U384 {
    /// The exact product of `factors`.
    ///
    /// # Panics
    ///
    /// Panics if the product does not fit in 384 bits. Three `u128` factors
    /// always fit.
    pub(crate) fn product(factors: &[u128]) -> Self {
        let mut one = [0; LIMBS];
        one[0] = 1;
        factors.iter().fold(Self(one), |acc, f| acc.times(*f))
    }

    fn times(self, factor: u128) -> Self {
        let mut out = [0u64; LIMBS];
        for (shift, limb) in [factor as u64, (factor >> 64) as u64]
            .into_iter()
            .enumerate()
        {
            let mut carry = 0u128;
            for (i, digit) in self.0.iter().enumerate() {
                let low = out.get(i + shift).copied().unwrap_or(0);
                let sum = u128::from(*digit) * u128::from(limb) + u128::from(low) + carry;
                match out.get_mut(i + shift) {
                    Some(slot) => *slot = sum as u64,
                    None => assert!(sum as u64 == 0, "product exceeds 384 bits"),
                }
                carry = sum >> 64;
            }
            assert!(carry == 0, "product exceeds 384 bits");
        }
        Self(out)
    }
}

impl Ord for U384 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.iter().rev().cmp(other.0.iter().rev())
    }
}

impl PartialOrd for U384 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn products_carry_across_limbs() {
        // (2^128 - 1)^3 = 2^384 - 3 * 2^256 + 3 * 2^128 - 1
        let max = U384::product(&[u128::MAX; 3]);
        assert_eq!(
            max,
            U384([u64::MAX, u64::MAX, 2, 0, u64::MAX - 2, u64::MAX])
        );
        assert_eq!(
            U384::product(&[1 << 126; 3]),
            U384([0, 0, 0, 0, 0, 1 << 58])
        );
        assert!(U384::product(&[1 << 64]) > U384::product(&[u128::from(u64::MAX)]));
    }

    #[test]
    #[should_panic(expected = "product exceeds 384 bits")]
    fn overflow_is_never_silent() {
        U384::product(&[u128::MAX, u128::MAX, u128::MAX, 2]);
    }
}
