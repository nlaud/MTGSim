use crate::qty::Qty;
use num_bigint::BigUint;
use serde::{Deserialize, Serialize};

/// SplitMix64 generator used to seed xoshiro256**.
pub struct SplitMix64(u64);

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

/// In-house xoshiro256** pseudo-random number generator.
///
/// Deterministic and standalone so replay files never break across platform
/// or dependency versions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rng {
    s: [u64; 4],
    /// Results that scenario tests fix for the next coin flips and die rolls, oldest first.
    /// A coin is 1 for heads and 2 for tails; a die shows its face number. Empty in real games.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    script: Vec<u32>,
}

impl Rng {
    pub fn seed_from_u64(seed: u64) -> Self {
        let mut sm = SplitMix64::new(seed);
        let mut s = [0u64; 4];
        for entry in &mut s {
            *entry = sm.next_u64();
        }
        if s == [0, 0, 0, 0] {
            s[0] = 1;
        }
        Self {
            s,
            script: Vec::new(),
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        let result = (self.s[1].wrapping_mul(5)).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;

        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];

        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);

        result
    }

    /// Fixes the results of the next coin flips and die rolls (for scenario tests).
    pub fn script_rolls(&mut self, results: Vec<u32>) {
        self.script = results;
    }

    /// The outcome of a coin flip or die roll in `0..n`: a scripted result when a test fixed
    /// one, otherwise a uniform random integer.
    pub fn next_roll(&mut self, n: u64) -> u64 {
        if self.script.is_empty() {
            return self.next_bounded(n);
        }
        let result = u64::from(self.script.remove(0));
        result.saturating_sub(1).min(n.saturating_sub(1))
    }

    /// Uniform random integer in the half-open interval `0..n`.
    pub fn next_bounded(&mut self, n: u64) -> u64 {
        if n <= 1 {
            return 0;
        }
        // Lemire's nearly-divisionless bounded random
        let mut x = self.next_u64();
        let mut m = (x as u128) * (n as u128);
        let mut l = m as u64;
        if l < n {
            let t = (!n + 1) % n;
            while l < t {
                x = self.next_u64();
                m = (x as u128) * (n as u128);
                l = m as u64;
            }
        }
        (m >> 64) as u64
    }

    /// Uniform random quantity in `0..n`. `n` must be positive.
    pub fn next_below_qty(&mut self, n: &Qty) -> Qty {
        match n {
            Qty::Small(v) if *v > 0 => Qty::from(self.next_bounded(*v as u64)),
            Qty::Small(_) => Qty::ZERO,
            Qty::Big(b) => {
                let Some(bound) = b.to_biguint() else {
                    return Qty::ZERO;
                };
                let bits = bound.bits();
                let byte_len = bits.div_ceil(8) as usize;
                let excess_bits = (byte_len as u64) * 8 - bits;
                loop {
                    let mut bytes = Vec::with_capacity(byte_len);
                    while bytes.len() < byte_len {
                        bytes.extend_from_slice(&self.next_u64().to_le_bytes());
                    }
                    bytes.truncate(byte_len);
                    if excess_bits > 0
                        && let Some(top) = bytes.last_mut()
                    {
                        *top &= 0xffu8 >> excess_bits;
                    }
                    let candidate = BigUint::from_bytes_le(&bytes);
                    if candidate < bound {
                        return Qty::from(num_bigint::BigInt::from(candidate));
                    }
                }
            }
        }
    }

    /// Exact uniform random permutation of a multiset, given as `(item, count)` pairs.
    ///
    /// Each position is drawn with probability proportional to the remaining counts, so every
    /// distinct arrangement is equally likely. The result is run-length encoded, with adjacent
    /// draws of the same item merged. Once only one distinct item remains, its whole remaining
    /// count is emitted as a single run in O(1).
    pub fn shuffle_multiset<T: Clone>(&mut self, items: Vec<(T, Qty)>) -> Vec<(T, Qty)> {
        let mut remaining: Vec<(T, Qty)> = items
            .into_iter()
            .filter(|(_, qty)| qty.is_positive())
            .collect();
        let mut total = remaining.iter().fold(Qty::ZERO, |acc, (_, q)| acc + q);
        let mut out: Vec<(T, Qty)> = Vec::new();
        // Original index of the item behind the last emitted run.
        let mut last_item: Option<usize> = None;
        let mut order: Vec<usize> = (0..remaining.len()).collect();
        while !remaining.is_empty() {
            if remaining.len() == 1 {
                let (item, qty) = remaining.remove(0);
                let id = order.remove(0);
                if last_item == Some(id) {
                    if let Some(last) = out.last_mut() {
                        last.1 += &qty;
                    }
                } else {
                    out.push((item, qty));
                }
                break;
            }
            let mut pick = self.next_below_qty(&total);
            let mut idx = 0;
            for (i, (_, qty)) in remaining.iter().enumerate() {
                if pick < *qty {
                    idx = i;
                    break;
                }
                pick -= qty;
            }
            let id = order[idx];
            remaining[idx].1 -= &Qty::ONE;
            total -= &Qty::ONE;
            if last_item == Some(id) {
                if let Some(last) = out.last_mut() {
                    last.1 += &Qty::ONE;
                }
            } else {
                out.push((remaining[idx].0.clone(), Qty::ONE));
            }
            last_item = Some(id);
            if remaining[idx].1.is_zero() {
                remaining.remove(idx);
                order.remove(idx);
            }
        }
        out
    }

    /// In-place Fisher-Yates shuffle.
    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.next_bounded((i + 1) as u64) as usize;
            slice.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rng_determinism() {
        let mut rng1 = Rng::seed_from_u64(12345);
        let mut rng2 = Rng::seed_from_u64(12345);

        for _ in 0..100 {
            assert_eq!(rng1.next_u64(), rng2.next_u64());
        }
    }

    #[test]
    fn test_bounded() {
        let mut rng = Rng::seed_from_u64(42);
        for _ in 0..1000 {
            let val = rng.next_bounded(10);
            assert!(val < 10);
        }
    }
}

#[cfg(test)]
mod multiset_tests {
    use super::*;

    fn total(runs: &[(char, Qty)]) -> Qty {
        runs.iter().fold(Qty::ZERO, |a, (_, q)| a + q)
    }

    #[test]
    fn multiset_shuffle_keeps_counts_and_merges_runs() {
        let mut rng = Rng::seed_from_u64(7);
        let out = rng.shuffle_multiset(vec![('a', Qty::from(30)), ('b', Qty::from(30))]);
        assert_eq!(total(&out), Qty::from(60));
        for pair in out.windows(2) {
            assert_ne!(pair[0].0, pair[1].0, "adjacent runs must merge");
        }
        let a: Qty = out
            .iter()
            .filter(|(c, _)| *c == 'a')
            .fold(Qty::ZERO, |acc, (_, q)| acc + q);
        assert_eq!(a, Qty::from(30));
    }

    #[test]
    fn single_item_multiset_is_constant_time() {
        let mut rng = Rng::seed_from_u64(1);
        let big = Qty::from(1_000_000_000_000i64);
        let out = rng.shuffle_multiset(vec![('a', big.clone())]);
        assert_eq!(out, vec![('a', big)]);
    }

    #[test]
    fn multiset_shuffle_is_uniform_for_two_cards() {
        let mut rng = Rng::seed_from_u64(99);
        let mut first_a = 0u32;
        for _ in 0..4000 {
            let out = rng.shuffle_multiset(vec![('a', Qty::from(1)), ('b', Qty::from(3))]);
            if out[0].0 == 'a' {
                first_a += 1;
            }
        }
        // Expected 1000 of 4000 (probability 1/4).
        assert!((850..1150).contains(&first_a), "got {first_a}");
    }

    #[test]
    fn big_bound_stays_below_bound() {
        let mut rng = Rng::seed_from_u64(5);
        let n: Qty = "123456789012345678901234567890".parse().unwrap();
        for _ in 0..200 {
            assert!(rng.next_below_qty(&n) < n);
        }
    }
}
