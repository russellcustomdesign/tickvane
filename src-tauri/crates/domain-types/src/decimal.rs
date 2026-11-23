//! Fixed-precision decimal: `mantissa * 10^-scale`, mantissa is i128.
//! No binary floating point anywhere. Canonical text form uses '.' and keeps the scale.

use std::cmp::Ordering;
use std::fmt;

/// Maximum digits after the decimal point.
pub const MAX_SCALE: u32 = 18;
/// Maximum significant digits (i128 holds 38 decimal digits safely).
pub const MAX_DIGITS: usize = 38;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecimalError {
    Empty,
    InvalidChar,
    TooManyDigits,
    ScaleTooLarge,
    Overflow,
    DivisionByZero,
    InvalidIncrement,
}

impl fmt::Display for DecimalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            DecimalError::Empty => "empty",
            DecimalError::InvalidChar => "invalid_char",
            DecimalError::TooManyDigits => "too_many_digits",
            DecimalError::ScaleTooLarge => "scale_too_large",
            DecimalError::Overflow => "overflow",
            DecimalError::DivisionByZero => "division_by_zero",
            DecimalError::InvalidIncrement => "invalid_increment",
        };
        f.write_str(s)
    }
}

impl std::error::Error for DecimalError {}

/// Rounding modes shared with the TypeScript mirror (same names, same results).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounding {
    /// Toward zero.
    Down,
    /// Away from zero.
    Up,
    /// Toward negative infinity.
    Floor,
    /// Toward positive infinity.
    Ceiling,
    HalfUp,
    HalfEven,
}

impl Rounding {
    pub fn parse(s: &str) -> Option<Rounding> {
        Some(match s {
            "Down" => Rounding::Down,
            "Up" => Rounding::Up,
            "Floor" => Rounding::Floor,
            "Ceiling" => Rounding::Ceiling,
            "HalfUp" => Rounding::HalfUp,
            "HalfEven" => Rounding::HalfEven,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Decimal {
    mantissa: i128,
    scale: u32,
}

fn pow10(n: u32) -> Result<i128, DecimalError> {
    10i128.checked_pow(n).ok_or(DecimalError::Overflow)
}

/// Integer division of `n` by `d` (> 0) with rounding.
fn div_round(n: i128, d: i128, mode: Rounding) -> i128 {
    let q = n / d;
    let r = n % d;
    if r == 0 {
        return q;
    }
    let neg = n < 0;
    let away = |q: i128| if neg { q - 1 } else { q + 1 };
    let twice = r.unsigned_abs() * 2;
    let du = d.unsigned_abs();
    match mode {
        Rounding::Down => q,
        Rounding::Up => away(q),
        Rounding::Floor => if neg { q - 1 } else { q },
        Rounding::Ceiling => if neg { q } else { q + 1 },
        Rounding::HalfUp => if twice >= du { away(q) } else { q },
        Rounding::HalfEven => {
            if twice > du || (twice == du && q % 2 != 0) { away(q) } else { q }
        }
    }
}

impl Decimal {
    pub const ZERO: Decimal = Decimal { mantissa: 0, scale: 0 };

    pub fn new(mantissa: i128, scale: u32) -> Result<Decimal, DecimalError> {
        if scale > MAX_SCALE {
            return Err(DecimalError::ScaleTooLarge);
        }
        Ok(Decimal { mantissa, scale })
    }

    pub fn mantissa(&self) -> i128 { self.mantissa }
    pub fn scale(&self) -> u32 { self.scale }
    pub fn is_zero(&self) -> bool { self.mantissa == 0 }
    pub fn is_negative(&self) -> bool { self.mantissa < 0 }

    /// Strict parse: optional '-', digits, optional '.' and digits. No exponent,
    /// no grouping, no '+'. Locale-aware input belongs to the localization block.
    pub fn parse(s: &str) -> Result<Decimal, DecimalError> {
        if s.is_empty() {
            return Err(DecimalError::Empty);
        }
        let (neg, body) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s),
        };
        let (int_part, frac_part) = match body.split_once('.') {
            Some((i, f)) => (i, Some(f)),
            None => (body, None),
        };
        if int_part.is_empty() {
            return Err(DecimalError::InvalidChar);
        }
        if let Some(f) = frac_part {
            if f.is_empty() {
                return Err(DecimalError::InvalidChar);
            }
        }
        let frac = frac_part.unwrap_or("");
        if !int_part.bytes().all(|b| b.is_ascii_digit()) || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return Err(DecimalError::InvalidChar);
        }
        if frac.len() as u32 > MAX_SCALE {
            return Err(DecimalError::ScaleTooLarge);
        }
        let digits = format!("{}{}", int_part.trim_start_matches('0'), frac);
        let significant = digits.trim_start_matches('0');
        if significant.len() > MAX_DIGITS {
            return Err(DecimalError::TooManyDigits);
        }
        let mut m: i128 = 0;
        for b in int_part.bytes().chain(frac.bytes()) {
            m = m.checked_mul(10).and_then(|v| v.checked_add((b - b'0') as i128)).ok_or(DecimalError::Overflow)?;
        }
        Ok(Decimal { mantissa: if neg { -m } else { m }, scale: frac.len() as u32 })
    }

    /// Value at a larger scale without rounding.
    fn upscale(&self, scale: u32) -> Result<i128, DecimalError> {
        debug_assert!(scale >= self.scale);
        self.mantissa.checked_mul(pow10(scale - self.scale)?).ok_or(DecimalError::Overflow)
    }

    pub fn add(&self, o: &Decimal) -> Result<Decimal, DecimalError> {
        let s = self.scale.max(o.scale);
        let m = self.upscale(s)?.checked_add(o.upscale(s)?).ok_or(DecimalError::Overflow)?;
        Ok(Decimal { mantissa: m, scale: s })
    }

    pub fn sub(&self, o: &Decimal) -> Result<Decimal, DecimalError> {
        let s = self.scale.max(o.scale);
        let m = self.upscale(s)?.checked_sub(o.upscale(s)?).ok_or(DecimalError::Overflow)?;
        Ok(Decimal { mantissa: m, scale: s })
    }

    /// Exact product; result scale = sum of scales (must stay <= MAX_SCALE, else rounded HalfEven).
    pub fn mul(&self, o: &Decimal) -> Result<Decimal, DecimalError> {
        let m = self.mantissa.checked_mul(o.mantissa).ok_or(DecimalError::Overflow)?;
        let s = self.scale + o.scale;
        if s <= MAX_SCALE {
            Ok(Decimal { mantissa: m, scale: s })
        } else {
            let d = pow10(s - MAX_SCALE)?;
            Ok(Decimal { mantissa: div_round(m, d, Rounding::HalfEven), scale: MAX_SCALE })
        }
    }

    /// Division rounded to `scale` digits.
    pub fn div(&self, o: &Decimal, scale: u32, mode: Rounding) -> Result<Decimal, DecimalError> {
        if o.mantissa == 0 {
            return Err(DecimalError::DivisionByZero);
        }
        if scale > MAX_SCALE {
            return Err(DecimalError::ScaleTooLarge);
        }
        // self/o = (a*10^-sa)/(b*10^-sb); want q*10^-scale  => q = a*10^(scale+sb-sa)/b
        let exp = scale as i64 + o.scale as i64 - self.scale as i64;
        let (mut n, mut d) = (self.mantissa, o.mantissa);
        if exp >= 0 {
            n = n.checked_mul(pow10(exp as u32)?).ok_or(DecimalError::Overflow)?;
        } else {
            d = d.checked_mul(pow10((-exp) as u32)?).ok_or(DecimalError::Overflow)?;
        }
        if d < 0 {
            n = -n;
            d = -d;
        }
        Ok(Decimal { mantissa: div_round(n, d, mode), scale })
    }

    /// Change scale. Increasing is exact; decreasing rounds with `mode`.
    pub fn round(&self, scale: u32, mode: Rounding) -> Result<Decimal, DecimalError> {
        if scale > MAX_SCALE {
            return Err(DecimalError::ScaleTooLarge);
        }
        if scale >= self.scale {
            return Ok(Decimal { mantissa: self.upscale(scale)?, scale });
        }
        let d = pow10(self.scale - scale)?;
        Ok(Decimal { mantissa: div_round(self.mantissa, d, mode), scale })
    }

    /// Snap to a multiple of `increment` (venue price/size increments). Result keeps the increment's scale
    /// when it is larger than the value's scale.
    pub fn quantize(&self, increment: &Decimal, mode: Rounding) -> Result<Decimal, DecimalError> {
        if increment.mantissa <= 0 {
            return Err(DecimalError::InvalidIncrement);
        }
        let s = self.scale.max(increment.scale);
        let v = self.upscale(s)?;
        let inc = increment.upscale(s)?;
        let k = div_round(v, inc, mode);
        Ok(Decimal { mantissa: k.checked_mul(inc).ok_or(DecimalError::Overflow)?, scale: s })
    }

    /// Remove trailing zeros (canonical value form, e.g. for hashing).
    pub fn normalize(&self) -> Decimal {
        let (mut m, mut s) = (self.mantissa, self.scale);
        while s > 0 && m % 10 == 0 {
            m /= 10;
            s -= 1;
        }
        Decimal { mantissa: m, scale: s }
    }

    fn cmp_value(&self, o: &Decimal) -> Ordering {
        let s = self.scale.max(o.scale);
        match (self.upscale(s), o.upscale(s)) {
            (Ok(a), Ok(b)) => a.cmp(&b),
            // Upscale overflow: compare sign, then integer parts, then fractions via normalize.
            _ => {
                let (a, b) = (self.normalize(), o.normalize());
                let ia = a.mantissa / 10i128.pow(a.scale);
                let ib = b.mantissa / 10i128.pow(b.scale);
                ia.cmp(&ib).then_with(|| a.sub(&b).map(|d| d.mantissa.cmp(&0)).unwrap_or(Ordering::Equal))
            }
        }
    }
}

impl PartialEq for Decimal {
    fn eq(&self, o: &Self) -> bool { self.cmp_value(o) == Ordering::Equal }
}
impl Eq for Decimal {}
impl PartialOrd for Decimal {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) }
}
impl Ord for Decimal {
    fn cmp(&self, o: &Self) -> Ordering { self.cmp_value(o) }
}
impl std::hash::Hash for Decimal {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        let n = self.normalize();
        n.mantissa.hash(h);
        n.scale.hash(h);
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let neg = self.mantissa < 0;
        let digits = self.mantissa.unsigned_abs().to_string();
        let s = self.scale as usize;
        let body = if s == 0 {
            digits
        } else if digits.len() > s {
            format!("{}.{}", &digits[..digits.len() - s], &digits[digits.len() - s..])
        } else {
            format!("0.{}{}", "0".repeat(s - digits.len()), digits)
        };
        if neg { write!(f, "-{}", body) } else { f.write_str(&body) }
    }
}

impl std::str::FromStr for Decimal {
    type Err = DecimalError;
    fn from_str(s: &str) -> Result<Self, Self::Err> { Decimal::parse(s) }
}

/// Typed wrappers so prices and sizes cannot be mixed by accident.
macro_rules! decimal_newtype {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub Decimal);
        impl $name {
            pub fn parse(s: &str) -> Result<Self, DecimalError> { Decimal::parse(s).map($name) }
            pub fn value(&self) -> Decimal { self.0 }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { self.0.fmt(f) }
        }
    };
}
decimal_newtype!(Price);
decimal_newtype!(Size);

/// Amount with its currency or asset code (e.g. "USD", "BTC", or a chain token address).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Money {
    pub amount: Decimal,
    pub asset: String,
}
