use num_bigint::BigInt;
use num_traits::ToPrimitive;
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign};
use std::str::FromStr;

/// An exact signed integer count or quantity (rule 107.1).
///
/// Uses an inline `i64` fast path and promotes to `BigInt` on overflow,
/// demoting back to `i64` when the value fits again.
#[derive(Clone, ts_rs::TS)]
#[ts(export, type = "string")]
pub enum Qty {
    Small(i64),
    Big(BigInt),
}

impl Qty {
    pub const ZERO: Qty = Qty::Small(0);
    pub const ONE: Qty = Qty::Small(1);

    /// Normalizes a `BigInt`, converting to `Small(i64)` if it fits.
    pub fn from_bigint(b: BigInt) -> Self {
        if let Some(small) = b.to_i64() {
            Qty::Small(small)
        } else {
            Qty::Big(b)
        }
    }

    #[inline]
    pub fn is_zero(&self) -> bool {
        match self {
            Qty::Small(v) => *v == 0,
            Qty::Big(b) => b.sign() == num_bigint::Sign::NoSign,
        }
    }

    #[inline]
    pub fn is_positive(&self) -> bool {
        match self {
            Qty::Small(v) => *v > 0,
            Qty::Big(b) => b.sign() == num_bigint::Sign::Plus,
        }
    }

    #[inline]
    pub fn is_negative(&self) -> bool {
        match self {
            Qty::Small(v) => *v < 0,
            Qty::Big(b) => b.sign() == num_bigint::Sign::Minus,
        }
    }

    /// Checked subtraction for counts that refuses to go below zero.
    ///
    /// Returns `None` if `self < other`, otherwise returns `Some(self - other)`.
    pub fn checked_sub(&self, other: &Self) -> Option<Self> {
        if self < other {
            None
        } else {
            Some(self - other)
        }
    }

    /// Converts to `i64` if the value fits.
    pub fn to_i64(&self) -> Option<i64> {
        match self {
            Qty::Small(v) => Some(*v),
            Qty::Big(b) => b.to_i64(),
        }
    }

    /// Divides by `other`, rounding toward zero, as when a pile spreads evenly over
    /// another. Returns `None` when `other` is zero.
    pub fn div_whole(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (_, Qty::Small(0)) => None,
            (Qty::Small(a), Qty::Small(b)) => match a.checked_div(*b) {
                Some(q) => Some(Qty::Small(q)),
                None => Some(Qty::from_bigint(BigInt::from(*a) / BigInt::from(*b))),
            },
            _ => {
                let big = |q: &Qty| match q {
                    Qty::Small(v) => BigInt::from(*v),
                    Qty::Big(b) => b.clone(),
                };
                Some(Qty::from_bigint(big(self) / big(other)))
            }
        }
    }

    /// Converts to `usize` if the value fits and is non-negative.
    pub fn to_usize(&self) -> Option<usize> {
        match self {
            Qty::Small(v) => {
                if *v >= 0 {
                    usize::try_from(*v).ok()
                } else {
                    None
                }
            }
            Qty::Big(b) => b.to_usize(),
        }
    }
}

impl Default for Qty {
    fn default() -> Self {
        Qty::ZERO
    }
}

impl fmt::Debug for Qty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Qty::Small(v) => write!(f, "Qty({v})"),
            Qty::Big(b) => write!(f, "Qty({b})"),
        }
    }
}

impl fmt::Display for Qty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Qty::Small(v) => write!(f, "{v}"),
            Qty::Big(b) => write!(f, "{b}"),
        }
    }
}

impl FromStr for Qty {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        if let Ok(v) = trimmed.parse::<i64>() {
            return Ok(Qty::Small(v));
        }
        trimmed
            .parse::<BigInt>()
            .map(Qty::from_bigint)
            .map_err(|e| format!("Invalid integer string '{s}': {e}"))
    }
}

// Conversions
impl From<i64> for Qty {
    #[inline]
    fn from(v: i64) -> Self {
        Qty::Small(v)
    }
}

impl From<i32> for Qty {
    #[inline]
    fn from(v: i32) -> Self {
        Qty::Small(v as i64)
    }
}

impl From<u64> for Qty {
    #[inline]
    fn from(v: u64) -> Self {
        if let Ok(signed) = i64::try_from(v) {
            Qty::Small(signed)
        } else {
            Qty::Big(BigInt::from(v))
        }
    }
}

impl From<usize> for Qty {
    #[inline]
    fn from(v: usize) -> Self {
        if let Ok(signed) = i64::try_from(v) {
            Qty::Small(signed)
        } else {
            Qty::Big(BigInt::from(v))
        }
    }
}

impl From<u32> for Qty {
    #[inline]
    fn from(v: u32) -> Self {
        Qty::Small(v as i64)
    }
}

impl From<BigInt> for Qty {
    #[inline]
    fn from(b: BigInt) -> Self {
        Qty::from_bigint(b)
    }
}

// Equality and Hash: Equal values must have equal Hash and Eq whichever representation holds them.
impl PartialEq for Qty {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Qty::Small(a), Qty::Small(b)) => a == b,
            (Qty::Big(a), Qty::Big(b)) => a == b,
            (Qty::Small(a), Qty::Big(b)) => {
                if let Some(other_small) = b.to_i64() {
                    *a == other_small
                } else {
                    false
                }
            }
            (Qty::Big(a), Qty::Small(b)) => {
                if let Some(self_small) = a.to_i64() {
                    self_small == *b
                } else {
                    false
                }
            }
        }
    }
}

impl Eq for Qty {}

impl Hash for Qty {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Qty::Small(v) => v.hash(state),
            Qty::Big(b) => {
                if let Some(v) = b.to_i64() {
                    v.hash(state);
                } else {
                    b.hash(state);
                }
            }
        }
    }
}

// Comparison
impl PartialOrd for Qty {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Qty {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Qty::Small(a), Qty::Small(b)) => a.cmp(b),
            (Qty::Big(a), Qty::Big(b)) => a.cmp(b),
            (Qty::Small(a), Qty::Big(b)) => {
                if let Some(b_small) = b.to_i64() {
                    a.cmp(&b_small)
                } else {
                    BigInt::from(*a).cmp(b)
                }
            }
            (Qty::Big(a), Qty::Small(b)) => {
                if let Some(a_small) = a.to_i64() {
                    a_small.cmp(b)
                } else {
                    a.cmp(&BigInt::from(*b))
                }
            }
        }
    }
}

// Arithmetic Operations
impl Neg for Qty {
    type Output = Qty;

    fn neg(self) -> Self::Output {
        match self {
            Qty::Small(v) => match v.checked_neg() {
                Some(neg) => Qty::Small(neg),
                None => Qty::from_bigint(-BigInt::from(v)),
            },
            Qty::Big(b) => Qty::from_bigint(-b),
        }
    }
}

impl Neg for &Qty {
    type Output = Qty;

    fn neg(self) -> Self::Output {
        -self.clone()
    }
}

impl Add for &Qty {
    type Output = Qty;

    fn add(self, rhs: Self) -> Self::Output {
        match (self, rhs) {
            (Qty::Small(a), Qty::Small(b)) => match a.checked_add(*b) {
                Some(c) => Qty::Small(c),
                None => Qty::from_bigint(BigInt::from(*a) + BigInt::from(*b)),
            },
            (Qty::Small(a), Qty::Big(b)) => Qty::from_bigint(BigInt::from(*a) + b),
            (Qty::Big(a), Qty::Small(b)) => Qty::from_bigint(a + BigInt::from(*b)),
            (Qty::Big(a), Qty::Big(b)) => Qty::from_bigint(a + b),
        }
    }
}

impl Add for Qty {
    type Output = Qty;
    #[inline]
    fn add(self, rhs: Self) -> Self::Output {
        &self + &rhs
    }
}

impl Add<&Qty> for Qty {
    type Output = Qty;
    #[inline]
    fn add(self, rhs: &Qty) -> Self::Output {
        &self + rhs
    }
}

impl Add<i64> for &Qty {
    type Output = Qty;
    #[inline]
    fn add(self, rhs: i64) -> Self::Output {
        self + &Qty::Small(rhs)
    }
}

impl Add<i64> for Qty {
    type Output = Qty;
    #[inline]
    fn add(self, rhs: i64) -> Self::Output {
        &self + &Qty::Small(rhs)
    }
}

impl AddAssign for Qty {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        *self = &*self + &rhs;
    }
}

impl AddAssign<&Qty> for Qty {
    #[inline]
    fn add_assign(&mut self, rhs: &Qty) {
        *self = &*self + rhs;
    }
}

impl Sub for &Qty {
    type Output = Qty;

    fn sub(self, rhs: Self) -> Self::Output {
        match (self, rhs) {
            (Qty::Small(a), Qty::Small(b)) => match a.checked_sub(*b) {
                Some(c) => Qty::Small(c),
                None => Qty::from_bigint(BigInt::from(*a) - BigInt::from(*b)),
            },
            (Qty::Small(a), Qty::Big(b)) => Qty::from_bigint(BigInt::from(*a) - b),
            (Qty::Big(a), Qty::Small(b)) => Qty::from_bigint(a - BigInt::from(*b)),
            (Qty::Big(a), Qty::Big(b)) => Qty::from_bigint(a - b),
        }
    }
}

impl Sub for Qty {
    type Output = Qty;
    #[inline]
    fn sub(self, rhs: Self) -> Self::Output {
        &self - &rhs
    }
}

impl Sub<&Qty> for Qty {
    type Output = Qty;
    #[inline]
    fn sub(self, rhs: &Qty) -> Self::Output {
        &self - rhs
    }
}

impl Sub<Qty> for &Qty {
    type Output = Qty;
    #[inline]
    fn sub(self, rhs: Qty) -> Self::Output {
        self - &rhs
    }
}

impl Sub<i64> for &Qty {
    type Output = Qty;
    #[inline]
    fn sub(self, rhs: i64) -> Self::Output {
        self - &Qty::Small(rhs)
    }
}

impl Sub<i64> for Qty {
    type Output = Qty;
    #[inline]
    fn sub(self, rhs: i64) -> Self::Output {
        &self - &Qty::Small(rhs)
    }
}

impl SubAssign for Qty {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        *self = &*self - &rhs;
    }
}

impl SubAssign<&Qty> for Qty {
    #[inline]
    fn sub_assign(&mut self, rhs: &Qty) {
        *self = &*self - rhs;
    }
}

impl Mul for &Qty {
    type Output = Qty;

    fn mul(self, rhs: Self) -> Self::Output {
        match (self, rhs) {
            (Qty::Small(a), Qty::Small(b)) => match a.checked_mul(*b) {
                Some(c) => Qty::Small(c),
                None => Qty::from_bigint(BigInt::from(*a) * BigInt::from(*b)),
            },
            (Qty::Small(a), Qty::Big(b)) => Qty::from_bigint(BigInt::from(*a) * b),
            (Qty::Big(a), Qty::Small(b)) => Qty::from_bigint(a * BigInt::from(*b)),
            (Qty::Big(a), Qty::Big(b)) => Qty::from_bigint(a * b),
        }
    }
}

impl Mul for Qty {
    type Output = Qty;
    #[inline]
    fn mul(self, rhs: Self) -> Self::Output {
        &self * &rhs
    }
}

impl MulAssign for Qty {
    #[inline]
    fn mul_assign(&mut self, rhs: Self) {
        *self = &*self * &rhs;
    }
}

// Serde Serialization / Deserialization
impl Serialize for Qty {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Qty {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct QtyVisitor;

        impl Visitor<'_> for QtyVisitor {
            type Value = Qty;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a decimal integer string or number")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Qty::from_str(value).map_err(de::Error::custom)
            }

            fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(Qty::Small(value))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(Qty::from(value))
            }

            fn visit_i128<E>(self, value: i128) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if let Ok(small) = i64::try_from(value) {
                    Ok(Qty::Small(small))
                } else {
                    Ok(Qty::from_bigint(BigInt::from(value)))
                }
            }

            fn visit_u128<E>(self, value: u128) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if let Ok(small) = i64::try_from(value) {
                    Ok(Qty::Small(small))
                } else {
                    Ok(Qty::from_bigint(BigInt::from(value)))
                }
            }
        }

        deserializer.deserialize_any(QtyVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::hash_map::DefaultHasher;

    fn hash_val<T: Hash>(val: &T) -> u64 {
        let mut hasher = DefaultHasher::new();
        val.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn test_whole_division() {
        assert_eq!(Qty::from(7).div_whole(&Qty::from(2)), Some(Qty::from(3)));
        assert_eq!(Qty::from(7).div_whole(&Qty::ZERO), None);
        let huge: Qty = "40000000000000000000".parse().unwrap();
        assert_eq!(
            huge.div_whole(&Qty::from(4)),
            Some("10000000000000000000".parse().unwrap())
        );
        assert_eq!(huge.div_whole(&huge), Some(Qty::ONE));
    }

    #[test]
    fn test_small_arithmetic_and_promotion() {
        let a = Qty::from(i64::MAX);
        let b = Qty::from(1);
        let c = &a + &b;
        assert!(matches!(c, Qty::Big(_)));
        assert_eq!(c.to_string(), "9223372036854775808");

        // Demotion back to Small
        let d = &c - &b;
        assert!(matches!(d, Qty::Small(_)));
        assert_eq!(d, a);
    }

    #[test]
    fn test_hash_and_eq_consistency() {
        let small = Qty::Small(42);
        let big_normalized = Qty::from_bigint(BigInt::from(42));
        assert_eq!(small, big_normalized);
        assert_eq!(hash_val(&small), hash_val(&big_normalized));
    }

    #[test]
    fn test_checked_sub() {
        let count = Qty::from(10);
        assert_eq!(count.checked_sub(&Qty::from(3)), Some(Qty::from(7)));
        assert_eq!(count.checked_sub(&Qty::from(10)), Some(Qty::from(0)));
        assert_eq!(count.checked_sub(&Qty::from(11)), None);
    }

    #[test]
    fn test_serde() {
        let q = Qty::from(100_000_000_000_000_000i64);
        let json = serde_json::to_string(&q).expect("serialize");
        assert_eq!(json, "\"100000000000000000\"");
        let deserialized: Qty = serde_json::from_str(&json).expect("deserialize string");
        assert_eq!(deserialized, q);

        let deserialized_num: Qty = serde_json::from_str("42").expect("deserialize number");
        assert_eq!(deserialized_num, Qty::from(42));
    }
}
