//! Numbers that don't fit in the ones of Rust: the literals of `int256`, `float1024`...
//!
//! `Big` is an integer of any size. `float_bits` gives the bits of a decimal text in any of the wide
//! float types, rounded once to the nearest (ties to even).

use std::cmp::Ordering;

/// The wide sizes. Each one has an `intN` and an `uintN`, where the target can operate them.
pub const INT_SIZES: [i32; 5] = [128, 256, 512, 1024, 2048];

/// The sizes of the wide floats. Their operations need integers of twice the size.
pub const FLOAT_SIZES: [i32; 4] = [128, 256, 512, 1024];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Big {
    negative: bool,
    /// In base 2^32, the lowest digit first, without zeros at the end. Zero is empty.
    digits: Vec<u32>,
}

fn trim(mut v: Vec<u32>) -> Vec<u32> {
    while v.last() == Some(&0) {
        v.pop();
    }
    v
}

fn cmp(a: &[u32], b: &[u32]) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

fn add(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len().max(b.len()) + 1);
    let mut carry = 0u64;
    for i in 0..a.len().max(b.len()) {
        carry += *a.get(i).unwrap_or(&0) as u64 + *b.get(i).unwrap_or(&0) as u64;
        out.push(carry as u32);
        carry >>= 32;
    }
    out.push(carry as u32);
    trim(out)
}

/// For a >= b.
fn sub(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for (i, x) in a.iter().enumerate() {
        let v = *x as i64 - *b.get(i).unwrap_or(&0) as i64 + borrow;
        out.push(v as u32);
        borrow = v >> 32;
    }
    trim(out)
}

impl Big {
    fn new(negative: bool, digits: Vec<u32>) -> Self {
        let digits = trim(digits);
        Self { negative: negative && !digits.is_empty(), digits }
    }

    /// Only digits of the base `radix`, with an optional `-`.
    pub fn parse(text: &str, radix: u32) -> Option<Self> {
        let (negative, text) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let mut digits: Vec<u32> = vec![];
        for c in text.chars() {
            let mut carry = c.to_digit(radix)? as u64;
            for d in &mut digits {
                carry += *d as u64 * radix as u64;
                *d = carry as u32;
                carry >>= 32;
            }
            if carry > 0 {
                digits.push(carry as u32);
            }
        }
        Some(Self::new(negative, digits))
    }

    pub fn power(base: u32, exp: u32) -> Self {
        let mut out = Self::from(1);
        let mut square = Self::from(base as i128);
        let mut left = exp;
        while left > 0 {
            if left & 1 == 1 {
                out = out.mul(&square);
            }
            left >>= 1;
            if left > 0 {
                square = square.mul(&square);
            }
        }
        out
    }

    pub fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    pub fn is_negative(&self) -> bool {
        self.negative
    }

    pub fn to_i128(&self) -> Option<i128> {
        if self.digits.len() > 4 {
            return None;
        }
        let v = self.digits.iter().rev().fold(0u128, |v, d| v << 32 | *d as u128);
        match self.negative {
            true if v <= 1 << 127 => Some((v as i128).wrapping_neg()),
            false if v < 1 << 127 => Some(v as i128),
            _ => None,
        }
    }

    /// Bits of the absolute value.
    pub fn bits(&self) -> usize {
        self.digits.last().map_or(0, |d| self.digits.len() * 32 - d.leading_zeros() as usize)
    }

    /// The lowest bits of the absolute value are all zero?
    fn low_zeros(&self, count: usize) -> bool {
        (0..count).all(|i| self.digits.get(i / 32).is_none_or(|d| d >> (i % 32) & 1 == 0))
    }

    /// Does it fit in an integer of `size` bits?
    pub fn fits(&self, size: i32, signed: bool) -> bool {
        let size = size as usize;
        match (signed, self.negative) {
            (false, negative) => !negative && self.bits() <= size,
            (true, false) => self.bits() < size,
            (true, true) => self.bits() < size || (self.bits() == size && self.low_zeros(size - 1)),
        }
    }

    /// Bits from the first 1 to the last one: what a float needs to hold it exactly.
    pub fn significant_bits(&self) -> usize {
        let zeros = (0..self.digits.len() * 32).take_while(|i| self.low_zeros(i + 1)).count();
        self.bits() - zeros.min(self.bits())
    }

    pub fn neg(&self) -> Self {
        Self::new(!self.negative, self.digits.clone())
    }

    pub fn add(&self, other: &Self) -> Self {
        if self.negative == other.negative {
            return Self::new(self.negative, add(&self.digits, &other.digits));
        }
        match cmp(&self.digits, &other.digits) {
            Ordering::Less => Self::new(other.negative, sub(&other.digits, &self.digits)),
            _ => Self::new(self.negative, sub(&self.digits, &other.digits)),
        }
    }

    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.neg())
    }

    pub fn mul(&self, other: &Self) -> Self {
        let mut out = vec![0u32; self.digits.len() + other.digits.len() + 1];
        for (i, a) in self.digits.iter().enumerate() {
            let mut carry = 0u64;
            for (j, b) in other.digits.iter().enumerate() {
                carry += *a as u64 * *b as u64 + out[i + j] as u64;
                out[i + j] = carry as u32;
                carry >>= 32;
            }
            out[i + other.digits.len()] = carry as u32;
        }
        Self::new(self.negative != other.negative, out)
    }

    /// Quotient towards zero and remainder with the sign of `self`. `other` isn't zero.
    pub fn div_rem(&self, other: &Self) -> (Self, Self) {
        let mut quotient = vec![0u32; self.digits.len()];
        let mut rest: Vec<u32> = vec![];

        if let [d] = other.digits[..] {
            let mut left = 0u64;
            for (q, x) in quotient.iter_mut().zip(&self.digits).rev() {
                left = left << 32 | *x as u64;
                *q = (left / d as u64) as u32;
                left %= d as u64;
            }
            rest.push(left as u32);
        } else {
            for i in (0..self.bits()).rev() {
                let mut carry = self.digits[i / 32] >> (i % 32) & 1;
                for d in &mut rest {
                    let next = *d >> 31;
                    *d = *d << 1 | carry;
                    carry = next;
                }
                if carry > 0 {
                    rest.push(carry);
                }
                if cmp(&rest, &other.digits) != Ordering::Less {
                    rest = sub(&rest, &other.digits);
                    quotient[i / 32] |= 1 << (i % 32);
                }
            }
        }
        (Self::new(self.negative != other.negative, quotient), Self::new(self.negative, rest))
    }

    pub fn shl(&self, count: usize) -> Self {
        let mut out = vec![0u32; count / 32];
        let mut carry = 0u64;
        for d in &self.digits {
            carry |= (*d as u64) << (count % 32);
            out.push(carry as u32);
            carry >>= 32;
        }
        out.push(carry as u32);
        Self::new(self.negative, out)
    }

    /// Like the `>>` of an integer: rounds down.
    pub fn shr(&self, count: usize) -> Self {
        let at = |i: usize| *self.digits.get(i).unwrap_or(&0) as u64;
        let out = (count / 32..self.digits.len().max(count / 32))
            .map(|i| ((at(i) | at(i + 1) << 32) >> (count % 32)) as u32)
            .collect();
        let out = Self::new(self.negative, out);
        if self.negative && !self.low_zeros(count) { out.sub(&Self::from(1)) } else { out }
    }

    /// In two's complement, with `count` digits.
    fn complement(&self, count: usize) -> Vec<u32> {
        let mut carry = self.negative;
        (0..count)
            .map(|i| {
                let d = *self.digits.get(i).unwrap_or(&0);
                if !self.negative {
                    return d;
                }
                let (d, over) = (!d).overflowing_add(carry as u32);
                carry = over;
                d
            })
            .collect()
    }

    /// `and`, `or` or `xor`, digit by digit.
    pub fn bitwise(&self, other: &Self, op: impl Fn(u32, u32) -> u32) -> Self {
        let count = self.digits.len().max(other.digits.len()) + 1;
        let (a, b) = (self.complement(count), other.complement(count));
        let out: Vec<u32> = a.iter().zip(&b).map(|(a, b)| op(*a, *b)).collect();
        let negative = out[count - 1] >> 31 == 1;
        if !negative {
            return Self::new(false, out);
        }
        // the bits of a negative number: complement it again
        Self::new(true, Self { negative: true, digits: out }.complement(count))
    }
}

impl From<i128> for Big {
    fn from(v: i128) -> Self {
        let a = v.unsigned_abs();
        Self::new(v < 0, (0..4).map(|i| (a >> (32 * i)) as u32).collect())
    }
}

impl PartialOrd for Big {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => cmp(&self.digits, &other.digits),
            (true, true) => cmp(&other.digits, &self.digits),
        })
    }
}

impl std::fmt::Display for Big {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts = vec![];
        let mut left = self.clone();
        left.negative = false;
        let billion = Self::from(1_000_000_000);
        while !left.is_zero() {
            let (next, part) = left.div_rem(&billion);
            parts.push(*part.digits.first().unwrap_or(&0));
            left = next;
        }
        if self.negative {
            f.write_str("-")?;
        }
        write!(f, "{}", parts.pop().unwrap_or(0))?;
        parts.iter().rev().try_for_each(|p| write!(f, "{p:09}"))
    }
}

/// Bits of the exponent of a wide float. It is the interchange format of IEEE 754.
pub fn exponent_bits(size: i32) -> i32 {
    match size {
        128 => 15,
        256 => 19,
        512 => 23,
        _ => 27,
    }
}

/// Bits of the mantissa of a float, with the one that isn't written.
pub fn precision(size: i32) -> usize {
    match size {
        16 => 11,
        32 => 24,
        64 => 53,
        _ => (size - exponent_bits(size)) as usize,
    }
}

/// The sign bit of a float of `size` bits.
pub fn sign_bit(size: i32) -> Big {
    Big::from(1).shl(size as usize - 1)
}

/// An interval `low..=high` times 2^exp: where a number that was rounded on the way is.
#[derive(Clone)]
struct Range {
    low: Big,
    high: Big,
    exp: i64,
}

impl Range {
    fn exact(v: Big) -> Self {
        Self { low: v.clone(), high: v, exp: 0 }
    }

    /// Leaves about `bits` bits.
    fn cut(mut self, bits: usize) -> Self {
        let extra = self.high.bits().saturating_sub(bits);
        if extra > 0 {
            self.exp += extra as i64;
            self.low = self.low.shr(extra);
            let exact = self.high.low_zeros(extra);
            self.high = self.high.shr(extra);
            if !exact {
                self.high = self.high.add(&Big::from(1));
            }
        }
        self
    }

    fn mul(&self, other: &Self, bits: usize) -> Self {
        Self {
            low: self.low.mul(&other.low),
            high: self.high.mul(&other.high),
            exp: self.exp + other.exp,
        }
        .cut(bits)
    }

    fn div(&self, other: &Self, bits: usize) -> Self {
        let extra = other.high.bits() + bits;
        let (high, rest) = self.high.shl(extra).div_rem(&other.low);
        Self {
            low: self.low.shl(extra).div_rem(&other.high).0,
            high: if rest.is_zero() { high } else { high.add(&Big::from(1)) },
            exp: self.exp - other.exp - extra as i64,
        }
        .cut(bits)
    }

    fn power_of_ten(exp: u64, bits: usize) -> Self {
        let mut out = Self::exact(Big::from(1));
        let mut square = Self::exact(Big::from(10));
        let mut left = exp;
        while left > 0 {
            if left & 1 == 1 {
                out = out.mul(&square, bits);
            }
            left >>= 1;
            if left > 0 {
                square = square.mul(&square, bits);
            }
        }
        out
    }
}

/// `m * 2^exp`, or a little more if `!exact`, rounded to a float of `size` bits without the sign.
/// `None`: it's too big.
fn round(m: &Big, exact: bool, exp: i64, size: i32) -> Option<Big> {
    let frac = (size - 1 - exponent_bits(size)) as i64;
    let bias = (1i64 << (exponent_bits(size) - 1)) - 1;
    if m.is_zero() {
        return Some(Big::default());
    }

    // the exponent of the last bit of the result
    let last = (m.bits() as i64 + exp - 1 - frac).max(1 - bias - frac);
    let drop = last - exp;
    let mut kept = if drop <= 0 { m.shl(-drop as usize) } else { m.shr(drop.min(1 << 30) as usize) };
    if drop > 0 && drop <= m.bits() as i64 {
        let drop = drop as usize;
        let half = !m.shr(drop - 1).low_zeros(1);
        if half && (!m.low_zeros(drop - 1) || !exact || !kept.low_zeros(1)) {
            kept = kept.add(&Big::from(1));
        }
    }

    // the bit 1 that isn't written adds one to the exponent, and so does a carry
    let field = last + bias + frac - 1;
    let bits = Big::from(field as i128).shl(frac as usize).add(&kept);
    let infinity = Big::from(2 * bias as i128 + 1).shl(frac as usize);
    (bits < infinity).then_some(bits)
}

/// The bits of `v`, which is finite, in a wide float. It is always exact.
pub fn from_f64(v: f64, size: i32) -> Big {
    let bits = v.to_bits();
    let (exp, frac) = ((bits >> 52 & 0x7ff) as i64, (bits & ((1 << 52) - 1)) as i128);
    let mant = if exp == 0 { frac } else { frac + (1 << 52) };
    let out = round(&Big::from(mant), true, exp.max(1) - 1075, size).unwrap_or_default();
    if v.is_sign_negative() { out.add(&sign_bit(size)) } else { out }
}

/// The decimal number `text` without its fraction. `None`: it has thousands of digits.
pub fn integer(text: &str) -> Option<Big> {
    let (negative, digits, exp) = decimal(text)?;
    let out = match exp {
        _ if digits.is_zero() => digits,
        0..=5000 => digits.mul(&Big::power(10, exp as u32)),
        5001.. => return None,
        -5000..0 => digits.div_rem(&Big::power(10, -exp as u32)).0,
        _ => Big::default(),
    };
    Some(if negative { out.neg() } else { out })
}

/// `-1.5e-3` -> (true, 15, -4)
fn decimal(text: &str) -> Option<(bool, Big, i64)> {
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (number, exp) = match text.split_once(['e', 'E']) {
        Some((number, exp)) => {
            let huge = if exp.starts_with('-') { i64::MIN / 4 } else { i64::MAX / 4 };
            (number, exp.parse::<i64>().unwrap_or(huge))
        }
        None => (text, 0),
    };
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    let digits = Big::parse(&[whole, part].concat(), 10)?;
    Some((negative, digits, exp - part.len() as i64))
}

/// The bits of the decimal number `text` (`-1.5e-3`) in a float of `size` bits. `None`: it's too big.
pub fn float_bits(text: &str, size: i32) -> Option<Big> {
    let (negative, digits, exp) = decimal(text)?;
    let bits = if digits.is_zero() {
        Big::default()
    } else {
        // past these there is nothing but zero and infinity, whatever the digits are
        let limit = 1i64 << exponent_bits(size);
        let length = digits.bits() as i64 / 3;
        if exp > limit {
            return None;
        }
        if exp + length < -limit {
            Big::default()
        } else {
            scaled(&digits, exp, size)?
        }
    };
    Some(if negative { bits.add(&sign_bit(size)) } else { bits })
}

/// `digits * 10^exp`
fn scaled(digits: &Big, exp: i64, size: i32) -> Option<Big> {
    // With a small exponent the interval is one number: there is always an answer. With a big one,
    // the number can't be halfway between two floats, so more bits end up telling on which side it is.
    let mut bits = size as usize + 64;
    if exp.abs() < 4 * size as i64 {
        bits = bits.max(digits.bits() + 16 * size as usize);
    }
    loop {
        let power = Range::power_of_ten(exp.unsigned_abs(), bits);
        let number = Range::exact(digits.clone());
        if exp < 0 && power.low == power.high {
            let extra = power.low.bits() + size as usize + 64;
            let (quotient, rest) = digits.shl(extra).div_rem(&power.low);
            return round(&quotient, rest.is_zero(), -power.exp - extra as i64, size);
        }
        let value = if exp < 0 { number.div(&power, bits) } else { number.mul(&power, bits) };
        let low = round(&value.low, true, value.exp, size);
        if low == round(&value.high, true, value.exp, size) {
            return low;
        }
        bits *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic() {
        let big = |s: &str| Big::parse(s, 10).unwrap();
        let a = big("-340282366920938463463374607431768211457");
        let b = big("18446744073709551629");
        let (q, r) = a.div_rem(&b);
        assert_eq!(q.mul(&b).add(&r), a);
        assert_eq!(a.to_string(), "-340282366920938463463374607431768211457");
        assert_eq!(Big::from(-5).shr(1).to_i128(), Some(-3));
        assert_eq!(Big::from(i128::MIN).to_i128(), Some(i128::MIN));
        assert!(Big::from(i128::MIN).fits(128, true) && !a.fits(128, true) && a.fits(256, true));
        for (x, y) in [(-5i128, 3i128), (12, 10), (-7, -9), (1 << 90, -1)] {
            let (p, q) = (Big::from(x), Big::from(y));
            assert_eq!(p.bitwise(&q, |a, b| a & b).to_i128(), Some(x & y));
            assert_eq!(p.bitwise(&q, |a, b| a | b).to_i128(), Some(x | y));
            assert_eq!(p.bitwise(&q, |a, b| a ^ b).to_i128(), Some(x ^ y));
        }
    }

    #[test]
    fn floats() {
        let bits = |s: &str, size| float_bits(s, size).map(|b| b.to_string());
        let hex = |s: &str| Big::parse(s, 16).unwrap().to_string();
        assert_eq!(bits("1.0", 128), Some(hex("3fff0000000000000000000000000000")));
        assert_eq!(bits("0.1", 128), Some(hex("3ffb999999999999999999999999999a")));
        assert_eq!(bits("-2.5", 128), Some(hex("c0004000000000000000000000000000")));
        assert_eq!(bits("1e4933", 128), None);
        assert_eq!(bits("1e-5000", 128), Some("0".into()));
        assert_eq!(bits("1e20000000", 1024).is_some(), true);
        assert_eq!(bits("1e20300000", 1024), None);
        assert_eq!(bits("1e999999999999999999999", 1024), None);
    }
}
