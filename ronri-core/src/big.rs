//! Whole numbers of any size, as Python has them. Only what an expression in a paper can ask for.
use std::cmp::Ordering;

/// Sign and magnitude, the lowest digits first and no zeros at the end.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Big {
    minus: bool,
    d: Vec<u32>,
}

fn trim(d: &mut Vec<u32>) {
    while d.last() == Some(&0) {
        d.pop();
    }
}
fn size(a: &[u32], b: &[u32]) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev()))
}
fn plus(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (mut out, mut carry) = (vec![], 0u64);
    for i in 0..a.len().max(b.len()) {
        carry += *a.get(i).unwrap_or(&0) as u64 + *b.get(i).unwrap_or(&0) as u64;
        out.push(carry as u32);
        carry >>= 32;
    }
    out.push(carry as u32);
    trim(&mut out);
    out
}
/// a - b, where a is not the smaller one
fn minus(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (mut out, mut lent) = (vec![], 0i64);
    for (i, x) in a.iter().enumerate() {
        let v = *x as i64 - *b.get(i).unwrap_or(&0) as i64 - lent;
        lent = (v < 0) as i64;
        out.push(v as u32);
    }
    trim(&mut out);
    out
}
fn shift(a: &[u32], by: usize) -> Vec<u32> {
    let (words, bits) = (by / 32, by % 32);
    let mut out = vec![0; words];
    let mut carry = 0u64;
    for x in a {
        carry |= (*x as u64) << bits;
        out.push(carry as u32);
        carry >>= 32;
    }
    out.push(carry as u32);
    trim(&mut out);
    out
}
fn bits(a: &[u32]) -> usize {
    a.last().map_or(0, |x| a.len() * 32 - x.leading_zeros() as usize)
}
/// Quotient and rest of the magnitudes, one bit after the other.
fn divide(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let (mut q, mut rest) = (vec![0; a.len()], vec![]);
    for i in (0..bits(a)).rev() {
        rest = shift(&rest, 1);
        if a[i / 32] >> (i % 32) & 1 == 1 {
            rest = plus(&rest, &[1]);
        }
        if size(&rest, b) != Ordering::Less {
            rest = minus(&rest, b);
            q[i / 32] |= 1 << (i % 32);
        }
    }
    trim(&mut q);
    (q, rest)
}
/// x * 2 ** e
fn scale(x: f64, e: i64) -> f64 {
    let half = (e / 2) as i32;
    x * 2f64.powi(half) * 2f64.powi(e as i32 - half)
}

impl From<i64> for Big {
    fn from(i: i64) -> Big {
        let (m, mut d) = (i.unsigned_abs(), vec![]);
        d.extend([m as u32, (m >> 32) as u32]);
        trim(&mut d);
        Big { minus: i < 0, d }
    }
}

impl Big {
    /// Digits, with a sign in front if there is one.
    pub fn read(s: &str, base: u32) -> Big {
        let (sign, s) = s.strip_prefix('-').map_or((false, s), |s| (true, s));
        let mut d: Vec<u32> = vec![];
        for c in s.chars().filter_map(|c| c.to_digit(base)) {
            let mut carry = c as u64;
            for x in d.iter_mut() {
                carry += *x as u64 * base as u64;
                *x = carry as u32;
                carry >>= 32;
            }
            if carry > 0 {
                d.push(carry as u32);
            }
        }
        Big { minus: sign && !d.is_empty(), d }
    }
    /// The whole part of a finite float.
    pub fn whole(x: f64) -> Big {
        let (raw, m) = (x.abs().to_bits(), x.abs().to_bits() & ((1 << 52) - 1));
        let e = (raw >> 52) as i64 - 1075;
        if e <= 0 {
            return (x.trunc() as i64).into();
        }
        let m = Big::from((m | 1 << 52) as i64);
        Big { minus: x < 0.0, d: shift(&m.d, e as usize) }
    }
    pub fn small(&self) -> Option<i64> {
        if self.d.len() > 2 {
            return None;
        }
        let m = self.d.iter().rev().fold(0i128, |a, x| a << 32 | *x as i128);
        i64::try_from(if self.minus { -m } else { m }).ok()
    }
    /// The nearest float; infinite where Python says that there is none.
    pub fn float(&self) -> f64 {
        self.over(&1.into())
    }
    pub fn negative(&self) -> Big {
        Big { minus: !self.minus && !self.d.is_empty(), d: self.d.clone() }
    }
    pub fn abs(&self) -> Big {
        Big { minus: false, d: self.d.clone() }
    }
    pub fn add(&self, o: &Big) -> Big {
        if self.minus == o.minus {
            return Big { minus: self.minus, d: plus(&self.d, &o.d) };
        }
        match size(&self.d, &o.d) {
            Ordering::Equal => Big::default(),
            Ordering::Greater => Big { minus: self.minus, d: minus(&self.d, &o.d) },
            Ordering::Less => Big { minus: o.minus, d: minus(&o.d, &self.d) },
        }
    }
    pub fn times(&self, o: &Big) -> Big {
        let mut d = vec![0u32; self.d.len() + o.d.len()];
        for (i, x) in self.d.iter().enumerate() {
            let mut carry = 0u64;
            for (j, y) in o.d.iter().enumerate() {
                carry += *x as u64 * *y as u64 + d[i + j] as u64;
                d[i + j] = carry as u32;
                carry >>= 32;
            }
            d[i + o.d.len()] = carry as u32;
        }
        trim(&mut d);
        Big { minus: self.minus != o.minus && !d.is_empty(), d }
    }
    pub fn power(&self, mut n: u32) -> Big {
        let (mut out, mut x) = (Big::from(1), self.clone());
        while n > 0 {
            if n & 1 == 1 {
                out = out.times(&x);
            }
            n >>= 1;
            if n > 0 {
                x = x.times(&x);
            }
        }
        out
    }
    /// The float nearest to self / o, where o is not 0. Of two that are equally near, the even one.
    pub fn over(&self, o: &Big) -> f64 {
        if self.d.is_empty() {
            return 0.0;
        }
        // 64 bits of the quotient, the last of them saying whether anything follows
        let by = 64 - (bits(&self.d) as i64 - bits(&o.d) as i64);
        let (q, rest) = if by >= 0 { divide(&shift(&self.d, by as usize), &o.d) } else { divide(&self.d, &shift(&o.d, -by as usize)) };
        let mut m = q.iter().rev().fold(0u128, |a, x| a << 32 | *x as u128);
        m |= !rest.is_empty() as u128;
        let e = 64 - m.leading_zeros() as i64 + 64;
        let lost = (-1074 - (e - 53 - by)).clamp(0, 100); // below the smallest normal float there are fewer digits
        if lost > 0 {
            let cut = (lost + e - 53) as u32;
            let (keep, rest) = if cut >= 128 { (0, 1) } else { (m >> cut, m & ((1 << cut) - 1)) };
            let half = if cut >= 128 { 2 } else { 1u128 << (cut - 1) };
            let up = rest > half || rest == half && keep & 1 == 1;
            let x = f64::from_bits((keep + up as u128) as u64);
            return if self.minus != o.minus { -x } else { x };
        }
        let x = if e - by > 1025 { f64::INFINITY } else { scale(m as f64, -by) };
        if self.minus != o.minus { -x } else { x }
    }
    /// round(x, -places), a tie going to the even neighbour.
    pub fn rounded(&self, places: u32) -> Big {
        let by = Big::from(10).power(places);
        let (mut q, rest) = divide(&self.d, &by.d);
        let up = match size(&shift(&rest, 1), &by.d) {
            Ordering::Equal => q.first().is_some_and(|x| x & 1 == 1),
            o => o == Ordering::Greater,
        };
        if up {
            q = plus(&q, &[1]);
        }
        let out = Big { minus: false, d: q }.times(&by);
        if self.minus { out.negative() } else { out }
    }
    /// The logarithm, also of what is too large for a float.
    pub fn ln(&self) -> f64 {
        let x = self.float();
        if x.is_finite() {
            return x.ln();
        }
        let e = bits(&self.d);
        self.over(&Big { minus: false, d: shift(&[1], e) }).ln() + std::f64::consts::LN_2 * e as f64
    }
    /// As compared with a float, without rounding.
    pub fn against(&self, x: f64) -> Option<Ordering> {
        if x.is_nan() {
            return None;
        }
        if x.is_infinite() {
            return Some(if x > 0.0 { Ordering::Less } else { Ordering::Greater });
        }
        Some(self.cmp(&Big::whole(x)).then_with(|| 0.0.partial_cmp(&x.fract()).unwrap()))
    }
}
impl Ord for Big {
    fn cmp(&self, o: &Big) -> Ordering {
        match (self.minus, o.minus) {
            (false, false) => size(&self.d, &o.d),
            (true, true) => size(&o.d, &self.d),
            (a, _) => if a { Ordering::Less } else { Ordering::Greater },
        }
    }
}
impl PartialOrd for Big {
    fn partial_cmp(&self, o: &Big) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl std::fmt::Display for Big {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (mut d, mut out) = (self.d.clone(), vec![]);
        while !d.is_empty() {
            let mut rest = 0u64;
            for x in d.iter_mut().rev() {
                rest = rest << 32 | *x as u64;
                *x = (rest / 1_000_000_000) as u32;
                rest %= 1_000_000_000;
            }
            trim(&mut d);
            out.push(rest);
        }
        let first = out.pop().unwrap_or(0);
        let more: String = out.iter().rev().map(|x| format!("{x:09}")).collect();
        write!(f, "{}{first}{more}", if self.minus { "-" } else { "" })
    }
}
