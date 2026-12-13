use crate::qty::Qty;
use mtg_ir::CoinSide;
use num_bigint::BigUint;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rng {
    s: [u64; 4],
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    scripted_coins: VecDeque<CoinSide>,
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    scripted_faces: VecDeque<u32>,
}

/// A result a test fixes for the next coin flip or die roll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptedResult {
    Coin(CoinSide),
    Face(u32),
}

const SEATING_STREAM: u64 = 0x5ea7;

impl Rng {
    pub fn seating_from_game_seed(seed: u64) -> Self {
        Self::seed_from_u64(seed.rotate_left(32) ^ SEATING_STREAM)
    }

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
            scripted_coins: VecDeque::new(),
            scripted_faces: VecDeque::new(),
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

    pub fn script_results(&mut self, results: impl IntoIterator<Item = ScriptedResult>) {
        for result in results {
            match result {
                ScriptedResult::Coin(side) => self.scripted_coins.push_back(side),
                ScriptedResult::Face(face) => self.scripted_faces.push_back(face),
            }
        }
    }

    pub fn flip_coin(&mut self) -> CoinSide {
        if let Some(side) = self.scripted_coins.pop_front() {
            return side;
        }
        if self.next_bounded(2) == 0 {
            CoinSide::Heads
        } else {
            CoinSide::Tails
        }
    }

    /// The face a die with `sides` faces shows, from 1 to `sides`.
    pub fn roll_die(&mut self, sides: u32) -> u32 {
        let sides = sides.max(1);
        if let Some(face) = self.scripted_faces.pop_front() {
            return face.clamp(1, sides);
        }
        self.next_bounded(u64::from(sides)) as u32 + 1
    }

    pub fn next_bounded(&mut self, n: u64) -> u64 {
        if n <= 1 {
            return 0;
        }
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

    pub fn shuffle_multiset<T: Clone>(&mut self, items: Vec<(T, Qty)>) -> Vec<(T, Qty)> {
        let mut remaining: Vec<(T, Qty)> = items
            .into_iter()
            .filter(|(_, qty)| qty.is_positive())
            .collect();
        let mut total = remaining.iter().fold(Qty::ZERO, |acc, (_, q)| acc + q);
        let mut out: Vec<(T, Qty)> = Vec::new();
        let mut last_run_input: Option<usize> = None;
        let mut input_index: Vec<usize> = (0..remaining.len()).collect();
        while !remaining.is_empty() {
            if remaining.len() == 1 {
                let (item, qty) = remaining.remove(0);
                let id = input_index.remove(0);
                if last_run_input == Some(id) {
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
            let id = input_index[idx];
            remaining[idx].1 -= &Qty::ONE;
            total -= &Qty::ONE;
            if last_run_input == Some(id) {
                if let Some(last) = out.last_mut() {
                    last.1 += &Qty::ONE;
                }
            } else {
                out.push((remaining[idx].0.clone(), Qty::ONE));
            }
            last_run_input = Some(id);
            if remaining[idx].1.is_zero() {
                remaining.remove(idx);
                input_index.remove(idx);
            }
        }
        out
    }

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
        const SHUFFLES: u32 = 4000;
        const CARDS: u32 = 4;
        let expected_first_a = SHUFFLES / CARDS;
        let tolerance = expected_first_a * 15 / 100;
        let mut rng = Rng::seed_from_u64(99);
        let mut first_a = 0u32;
        for _ in 0..SHUFFLES {
            let out = rng.shuffle_multiset(vec![('a', Qty::from(1)), ('b', Qty::from(3))]);
            if out[0].0 == 'a' {
                first_a += 1;
            }
        }
        assert!(
            first_a.abs_diff(expected_first_a) < tolerance,
            "got {first_a}, expected about {expected_first_a}"
        );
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
