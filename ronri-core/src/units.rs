//! Units of measurement, as a type system for the numbers of a paper.
//!
//!     unit stats["speed"]: m/s                  what a program reports; a table says it in its header, "Time (ms)"
//!     unit words                                a unit of the paper's own
//!     unit session = 45 min
//!     tab:runs["A", "Distance"] > 5[km]         a number with its unit
use crate::map::Map;
use crate::names::{ALIAS, MACRO, MACRO_PREFIX, PREFIX, SYMBOLS, UNSURE};
use crate::re;
use crate::re::Re;
use crate::text::*;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::OnceLock;

/// Quantities of different kinds were mixed, or a unit cannot be read.
#[derive(Clone, Debug)]
pub struct Problem {
    pub msg: String,
    pub hint: String,
}
fn bad<T>(msg: impl Into<String>, hint: impl Into<String>) -> Result<T, Problem> {
    Err(Problem { msg: msg.into(), hint: hint.into() })
}

/// A fraction in lowest terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frac {
    pub n: i64,
    pub d: i64,
}
impl Frac {
    pub const ZERO: Frac = Frac { n: 0, d: 1 };
    pub const ONE: Frac = Frac { n: 1, d: 1 };
    pub fn new(n: i128, d: i128) -> Frac {
        let (mut a, mut b) = (n.unsigned_abs(), d.unsigned_abs());
        while b > 0 {
            (a, b) = (b, a % b);
        }
        let g = a.max(1) as i128 * if d < 0 { -1 } else { 1 };
        Frac { n: (n / g) as i64, d: (d / g) as i64 }
    }
    pub fn int(n: i64) -> Frac {
        Frac { n, d: 1 }
    }
    pub fn plus(self, o: Frac) -> Frac {
        Frac::new(self.n as i128 * o.d as i128 + o.n as i128 * self.d as i128, self.d as i128 * o.d as i128)
    }
    pub fn times(self, o: Frac) -> Frac {
        Frac::new(self.n as i128 * o.n as i128, self.d as i128 * o.d as i128)
    }
    pub fn neg(self) -> Frac {
        Frac { n: -self.n, d: self.d }
    }
    pub fn f(self) -> f64 {
        self.n as f64 / self.d as f64
    }
    /// The nearest fraction whose denominator is at most `most`, as Python's limit_denominator has it.
    pub fn near(x: f64, most: i128) -> Frac {
        let (neg, x) = (x < 0.0, x.abs());
        if !x.is_finite() || x > 1e15 {
            return Frac::ZERO;
        }
        // x as an exact fraction
        let (mut n, mut d) = (x, 1i128);
        while n.fract() != 0.0 && d < 1 << 60 {
            n *= 2.0;
            d *= 2;
        }
        let (n0, d0) = (n as i128, d);
        let (mut p0, mut q0, mut p1, mut q1, mut n, mut d) = (0i128, 1i128, 1i128, 0i128, n0, d0);
        if Frac::gcd(n0, d0) > 0 && d0 / Frac::gcd(n0, d0) <= most {
            let f = Frac::new(n0, d0);
            return if neg { f.neg() } else { f };
        }
        loop {
            let a = n / d;
            let q2 = q0 + a * q1;
            if q2 > most {
                break;
            }
            (p0, q0, p1, q1) = (p1, q1, p0 + a * p1, q2);
            (n, d) = (d, n - a * d);
        }
        let k = (most - q0) / q1;
        let (a, b) = ((p0 + k * p1, q0 + k * q1), (p1, q1));
        let off = |f: (i128, i128)| (f.0 as f64 / f.1 as f64 - x).abs();
        let f = if off(b) <= off(a) { Frac::new(b.0, b.1) } else { Frac::new(a.0, a.1) };
        if neg {
            f.neg()
        } else {
            f
        }
    }
    fn gcd(mut a: i128, mut b: i128) -> i128 {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a.abs()
    }
    /// 3, -1, 1/2 or 0.5
    pub fn read(s: &str) -> Option<Frac> {
        if let Some((a, b)) = s.split_once('/') {
            let (a, b): (i64, i64) = (a.parse().ok()?, b.parse().ok()?);
            return (b != 0).then(|| Frac::new(a as i128, b as i128));
        }
        let (whole, part) = s.split_once('.').unwrap_or((s, ""));
        if part.len() > 15 {
            return None;
        }
        let n: i64 = format!("{whole}{part}").parse().ok()?;
        Some(Frac::new(n as i128, 10i128.pow(part.len() as u32)))
    }
}
impl fmt::Display for Frac {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.d == 1 {
            write!(f, "{}", self.n)
        } else {
            write!(f, "{}/{}", self.n, self.d)
        }
    }
}

impl Ord for Frac {
    fn cmp(&self, o: &Frac) -> std::cmp::Ordering {
        (self.n as i128 * o.d as i128).cmp(&(o.n as i128 * self.d as i128))
    }
}
impl PartialOrd for Frac {
    fn partial_cmp(&self, o: &Frac) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}

pub type Dims = BTreeMap<String, Frac>;
const KELVIN: &str = "K";

fn table(t: &'static [(&'static str, &'static str)], cell: &'static OnceLock<HashMap<&'static str, &'static str>>, k: &str) -> Option<&'static str> {
    cell.get_or_init(|| t.iter().copied().collect()).get(k).copied()
}
fn alias(k: &str) -> Option<&'static str> {
    static T: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    table(ALIAS, &T, k)
}
fn symbol(k: &str) -> Option<(f64, Dims, &'static str)> {
    static T: OnceLock<HashMap<&str, usize>> = OnceLock::new();
    let i = *T.get_or_init(|| SYMBOLS.iter().enumerate().map(|(i, s)| (s.0, i)).collect()).get(k)?;
    let s = &SYMBOLS[i];
    Some((s.1, s.2.iter().map(|&(a, b)| (a.to_string(), Frac::int(b))).collect(), s.3))
}
fn unsure(k: &str) -> Option<&'static Re> {
    static T: OnceLock<HashMap<&str, Re>> = OnceLock::new();
    T.get_or_init(|| UNSURE.iter().map(|&(k, p)| (k, Re::new(p, "i"))).collect()).get(k)
}
fn zero(k: &str) -> f64 {
    match k {
        "°C" => 273.15,
        "°F" => 459.67 * 5.0 / 9.0,
        _ => 0.0,
    }
}
fn superscript(c: char) -> char {
    match c {
        '⁻' => '-',
        '⁺' => '+',
        _ => "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|x| x == c).map_or(c, |k| (b'0' + k as u8) as char),
    }
}

macro_rules! cjk {
    () => {
        r"[\u3040-\u30ff\u4e00-\u9fff々]"
    };
}
macro_rules! word {
    () => {
        r"(?:°[CF]?|%|‰|[A-Za-zμΩÅ]+)(?:\^\(?[-+]?\d+(?:/\d+)?\)?|-?\d+(?![\w.]))?"
    };
}

/// LaTeX and typography taken out: \si{\metre\per\second}, m\,s$^{-1}$, ms⁻¹, ℃.
pub fn clean(text: &str) -> String {
    let mut t = text.replace("\\%", "%").replace(['−', '–'], "-").replace("**", "^");
    if t.contains('\\') {
        t = re!(r"\^?\s*\{?\s*\\(?:circ|textdegree|degree)\b\s*\}?|\^\\circ").sub(&t, "°");
        if !re!(r"\\micro\s*\\").is(&t) {
            t = re!(r"\$?\\(?:upmu|mu|textmu|micro)\b\$?\s*(?=[A-Za-z]*)").sub(&t, "μ");
        }
        t = re!(r"\\Omega\b").sub(&t, "Ω");
        t = re!(r"\\AA\b").sub(&t, "Å");
        let names = |xs: &[(&str, &str)]| xs.iter().map(|x| x.0).collect::<Vec<_>>().join("|");
        if re!(&format!(r"\\(?:{}|{})\b", names(MACRO), names(MACRO_PREFIX))).is(&t) {
            t = re!(r"\\per\b").sub(&t, "/");
            t = re!(r"(\\\w+)\s*\\squared\b").sub(&t, r"\1^2");
            t = re!(r"(\\\w+)\s*\\cubed\b").sub(&t, r"\1^3");
            t = re!(r"\\square\s*((?:\\\w+)?\s*\\\w+)").sub(&t, r"\1^2");
            t = re!(r"\\cubic\s*((?:\\\w+)?\s*\\\w+)").sub(&t, r"\1^3");
            t = re!(&format!(r"(?:\\({})\s*)?\\({})\b", names(MACRO_PREFIX), names(MACRO))).subf(&t, |m| {
                let of = |xs: &[(&str, &'static str)], k: &str| xs.iter().find(|x| x.0 == k).map_or("", |x| x.1);
                format!(" {}{}", of(MACRO_PREFIX, &m.s(1)), of(MACRO, &m.s(2)))
            });
            t = re!(r"(/\s*\w+(?:\^\d)?)\s+(?=/)").sub(&t, r"\1");
        }
    }
    t = re!(r"\\(?:cdot|times|ast)\b|[·⋅×]").sub(&t, "*");
    if t.contains('\\') {
        t = re!(r"\\(?:textsuperscript|sp)\b").sub(&t, "^");
        t = re!(r"\\(?:mathrm|text\w*|mathit|rm|operatorname|si|unit|ensuremath)\b").sub(&t, "");
    }
    t = re!(r"\\[,;:!> ]|~").sub(&t, " ").replace('$', "");
    t = re!(r"\^\s*\{\s*([^{}]*?)\s*\}").sub(&t, r"^\1").replace(['{', '}'], "");
    t = re!(r"[⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺]+").subf(&t, |m| "^".chars().chain(m.s(0).chars().map(superscript)).collect());
    t = re!(r"\bper\b").sub(&t, "/");
    nfkc(&t).replace('µ', "μ").replace('\u{2126}', "Ω")
}

/// A product of powers of symbols, kept as it was written: km/h stays km/h.
#[derive(Clone, Debug)]
pub struct Unit {
    pub atoms: Map<Frac>,
    pub factor: f64,
    pub zero: f64,
    pub dims: Dims,
}

impl Unit {
    pub fn new(atoms: Map<Frac>, units: &Units) -> Unit {
        let mut atoms: Map<Frac> = atoms.iter().filter(|x| x.1.n != 0).map(|(k, v)| (k.clone(), *v)).collect();
        let z = match atoms.iter().next() {
            Some((k, p)) if atoms.len() == 1 && *p == Frac::ONE => zero(k),
            _ => 0.0,
        };
        if z == 0.0 && atoms.keys().any(|k| zero(k) != 0.0) {
            // per degree: a difference
            let mut scale: Map<Frac> = atoms.iter().filter(|x| zero(x.0) == 0.0).map(|(k, v)| (k.clone(), *v)).collect();
            for (k, to) in [("°C", KELVIN), ("°F", "°R")] {
                if let Some(p) = atoms.get(k) {
                    scale.set(to, *p);
                }
            }
            atoms = scale;
        }
        let (mut factor, mut dims) = (1.0, Dims::new());
        for (k, p) in atoms.iter() {
            let (f, d) = units.known(k).unwrap_or((1.0, Dims::new()));
            factor *= f.powf(p.f());
            for (a, b) in d {
                let v = dims.get(&a).copied().unwrap_or(Frac::ZERO).plus(b.times(*p));
                dims.insert(a, v);
            }
        }
        dims.retain(|_, v| v.n != 0);
        Unit { atoms, factor, zero: z, dims }
    }
    pub fn like(&self, o: &Unit) -> bool {
        self.dims == o.dims
    }
    pub fn same(&self, o: &Unit) -> bool {
        self.like(o) && (self.factor / o.factor - 1.0).abs() < 1e-9 && (self.zero - o.zero).abs() < 1e-9
    }
    /// What a difference of two such values is in: kelvins for degrees Celsius.
    pub fn difference(&self, units: &Units) -> Unit {
        if self.zero == 0.0 {
            return self.clone();
        }
        let k = if self.atoms.has("°C") { KELVIN } else { "°R" };
        Unit::new([(k.to_string(), Frac::ONE)].into_iter().collect(), units)
    }
    /// A plain number.
    pub fn none() -> Unit {
        Unit { atoms: Map::new(), factor: 1.0, zero: 0.0, dims: Dims::new() }
    }
    pub fn plain(&self) -> bool {
        self.atoms.is_empty()
    }
    /// The product (or quotient) and a factor: km/m is 1000, % of something is a hundredth.
    pub fn times(&self, other: &Unit, sign: i64, units: &Units) -> (Unit, f64) {
        let known = |k: &str| units.known(k).unwrap_or((1.0, Dims::new()));
        let (mut atoms, mut by): (Map<Frac>, f64) = (Map::new(), 1.0);
        for (u, s) in [(self, 1), (other, sign)] {
            for (k, p) in u.atoms.iter() {
                let ((f, d), p) = (known(k), p.times(Frac::int(s)));
                if d.is_empty() {
                    by *= f.powf(p.f());
                    continue;
                }
                let like = atoms.keys().find(|x| known(x).1 == d).cloned();
                if let Some(m) = like.as_ref().filter(|m| *m != k) {
                    by *= (f / known(m).0).powf(p.f());
                }
                let at = like.unwrap_or(k.clone());
                let had = atoms.get(&at).copied().unwrap_or(Frac::ZERO);
                atoms.set(at, had.plus(p));
            }
        }
        let out = Unit::new(atoms, units);
        if out.dims.is_empty() {
            (Unit::none(), by * out.factor) // N/(kg m/s^2) is a plain number
        } else {
            (out, by)
        }
    }
    pub fn power(&self, p: Frac, units: &Units) -> (Unit, f64) {
        let (kept, rest): (Vec<_>, Vec<_>) = self.atoms.iter().map(|(k, v)| (k.clone(), *v)).partition(|x| units.known(&x.0).is_some_and(|u| !u.1.is_empty()));
        let by = Unit::new(rest.into_iter().collect(), units).factor.powf(p.f());
        (Unit::new(kept.into_iter().map(|(k, v)| (k, v.times(p))).collect(), units), by)
    }
}
impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let power = |k: &str, p: Frac| match (p.n, p.d) {
            (1, 1) => k.to_string(),
            (_, 1) => format!("{k}^{p}"),
            _ => format!("{k}^({p})"),
        };
        let up: Vec<_> = self.atoms.iter().filter(|x| x.1.n > 0).map(|(k, p)| power(k, *p)).collect();
        let down: Vec<_> = self.atoms.iter().filter(|x| x.1.n < 0).map(|(k, p)| power(k, p.neg())).collect();
        f.write_str(&if up.is_empty() { "1".to_string() } else { up.join(" ") })?;
        match down.len() {
            0 => Ok(()),
            1 => write!(f, "/{}", down[0]),
            _ => write!(f, "/({})", down.join(" ")),
        }
    }
}

/// The units a paper can use: the usual ones and its own.
#[derive(Clone, Debug, Default)]
pub struct Units {
    pub own: Map<(f64, Dims)>,
    pub names: Map<String>,
}

/// A piece of a unit: 1 number, 2 name, 3 power, 4 sign; its text; whether it follows without a space.
type Tok = (usize, String, bool);
struct Tokens<'a> {
    t: Vec<Tok>,
    at: usize,
    text: &'a str,
}
const EXAMPLE: &str = "examples: m/s, kg m^2, J/(kg K), \\%, or 1 for a number without a unit";

impl Units {
    pub fn look(&self, name: &str) -> Result<(f64, Dims), Problem> {
        self.known(name).ok_or_else(|| {
            let hit = if len(name) > 3 {
                let all = SYMBOLS.iter().map(|x| x.0).chain(ALIAS.iter().map(|x| x.0)).chain(self.own.keys().map(|x| x.as_str())).chain(self.names.keys().map(|x| x.as_str()));
                close(name, all, 0.75)
            } else {
                None
            };
            let more = hit.map_or(String::new(), |h| format!("  (did you mean {h}?)"));
            Problem { msg: format!("there is no unit \"{name}\""), hint: format!("a unit of your own is introduced with  unit {name}{more}") }
        })
    }
    pub fn known(&self, name: &str) -> Option<(f64, Dims)> {
        if let Some(x) = self.own.get(name) {
            return Some(x.clone());
        }
        if name == "°R" {
            return Some((5.0 / 9.0, symbol(KELVIN)?.1));
        }
        if let Some((f, d, _)) = symbol(name) {
            return Some((f, d));
        }
        let first = name.chars().next()?;
        if let Some(p) = PREFIX.iter().find(|x| x.0.starts_with(first)) {
            if let Some((f, d, with)) = symbol(&name[first.len_utf8()..]) {
                if with.contains(first) {
                    return Some((p.1 * f, d));
                }
            }
        }
        if re!(r"10\^[-+]?\d+|\d+(?:\.\d+)?(?:e[-+]?\d+)?").full(name).is_some() {
            let v = match name.strip_prefix("10^") {
                Some(p) => 10f64.powf(p.parse().ok()?),
                None => name.parse().ok()?,
            };
            return Some((v, Dims::new()));
        }
        None
    }
    pub fn canon(&self, name: &str) -> String {
        if self.own.has(name) || !self.names.has(name) && self.known(name).is_some() {
            return name.into();
        }
        self.names.get(name).cloned().or_else(|| alias(name).map(String::from)).unwrap_or(name.into())
    }
    /// unit words  or  unit session = 45 min
    pub fn add(&mut self, name: &str, meaning: &str) -> Result<(), Problem> {
        if re!(concat!(r"[A-Za-zμΩÅ]+|", cjk!(), "+")).full(name).is_none() {
            return bad(format!("{name} cannot be the name of a unit"), "use letters only");
        }
        let canon = self.canon(name);
        if self.known(&canon).is_some() {
            let more = if self.own.has(name) || self.names.has(name) { String::new() } else { format!(" ({canon})") };
            return bad(format!("{name} is already a unit{more}"), "give it another name");
        }
        if meaning.is_empty() {
            self.own.set(name, (1.0, [(name.to_string(), Frac::ONE)].into()));
        } else {
            let u = self.read(meaning)?;
            if u.zero != 0.0 {
                return bad(format!("{name} cannot be based on {u}"), "use K");
            }
            self.own.set(name, (u.factor, u.dims));
        }
        if name.is_ascii() {
            let other = if name.ends_with('s') && name.len() > 2 { name[..name.len() - 1].to_string() } else { format!("{name}s") };
            if self.known(&self.canon(&other)).is_none() {
                self.names.set(other, name.to_string());
            }
        }
        Ok(())
    }
    /// The units of an imported file.
    pub fn adopt(&mut self, other: &Units) {
        for (k, v) in other.own.iter() {
            self.own.keep(k, v.clone());
        }
        for (k, v) in other.names.iter() {
            self.names.keep(k, v.clone());
        }
    }

    pub fn read(&self, text: &str) -> Result<Unit, Problem> {
        let cleaned = clean(text);
        let t = ch(strip(&cleaned));
        let text = strip(text);
        if t.is_empty() {
            return bad("the unit is missing", EXAMPLE);
        }
        let token = re!(concat!(
            r"\s*(?:(10\^[-+]?\d+|\d+(?:\.\d+)?(?:e[-+]?\d+)?)|(°[CF]?|%|‰|\?|[A-Za-zμΩÅ]+|",
            cjk!(),
            r"+)|(\^\s*\(?\s*[-+]?\d+(?:\s*/\s*\d+|\.\d+)?\s*\)?)|([-*/()]))"
        ));
        let (mut toks, mut i) = (vec![], 0);
        while i < t.len() {
            let Some(m) = token.at(&t, i) else {
                return bad(format!("\"{text}\" is not a unit"), EXAMPLE);
            };
            let k = m.last();
            toks.push((k, m.s(k), i > 0 && !is_space(t[i])));
            i = m.end();
        }
        let mut s = Tokens { t: toks, at: 0, text };
        let mut atoms = Map::new();
        self.product(&mut s, &mut atoms, Frac::ONE)?;
        if s.at < s.t.len() {
            return bad(format!("\"{text}\" is not a unit"), EXAMPLE);
        }
        Ok(Unit::new(atoms, self))
    }

    fn product(&self, s: &mut Tokens, atoms: &mut Map<Frac>, sign: Frac) -> Result<(), Problem> {
        const PARENS: &str = "write  J/(kg K)  with parentheses";
        let not = |s: &Tokens| format!("\"{}\" is not a unit", s.text);
        let two = |s: &Tokens| format!("\"{}\" can be read in two ways", s.text);
        let (mut way, mut divided, mut first) = (sign, false, true);
        while s.at < s.t.len() {
            let (mut kind, mut tok, _) = s.t[s.at].clone();
            if tok == ")" {
                return Ok(());
            }
            if tok == "/" || tok == "*" {
                if first || s.at + 1 == s.t.len() || tok == "*" && divided {
                    return if divided { bad(two(s), PARENS) } else { bad(not(s), "") };
                }
                way = if tok == "/" { sign.neg() } else { sign };
                divided |= tok == "/";
                s.at += 1;
                (kind, tok, _) = s.t[s.at].clone();
            } else if divided && !first {
                return bad(two(s), PARENS);
            }
            s.at += 1;
            let mut inner: Map<Frac> = Map::new();
            if tok == "(" {
                self.product(s, &mut inner, Frac::ONE)?;
                if s.t.get(s.at).is_none_or(|x| x.1 != ")") {
                    return bad(format!("a bracket is not closed in \"{}\"", s.text), "");
                }
                s.at += 1;
            } else if kind == 1 {
                if tok != "1" {
                    inner.set(tok, Frac::ONE);
                }
            } else if kind == 2 {
                let name = self.canon(&tok);
                self.look(&name)?;
                inner.set(name, Frac::ONE);
            } else {
                return bad(not(s), "");
            }
            let mut p = Frac::ONE;
            let digits = |k: usize| s.t.get(k).filter(|x| x.0 == 1 && x.1.chars().all(is_digit)).and_then(|x| Frac::read(&x.1));
            match s.t.get(s.at) {
                Some((3, x, _)) => {
                    p = Frac::read(&re!(r"[\^\s()+]").sub(x, "")).ok_or(Problem { msg: not(s), hint: String::new() })?;
                    s.at += 1;
                }
                Some((_, x, true)) if kind == 2 => {
                    // m2, s-1
                    if let Some(d) = digits(s.at) {
                        p = d;
                        s.at += 1;
                    } else if x == "-" {
                        if let Some(d) = digits(s.at + 1) {
                            p = d.neg();
                            s.at += 2;
                        }
                    }
                }
                _ => {}
            }
            for (k, v) in inner.iter() {
                let had = atoms.get(k).copied().unwrap_or(Frac::ZERO);
                atoms.set(k, had.plus(v.times(p).times(way)));
            }
            first = false;
        }
        if first {
            return bad(not(s), "");
        }
        Ok(())
    }

    /// The unit in the head of a column: "Time (ms)", "Speed [m/s]", "Time / s", "Accuracy (mean, %)".
    pub fn read_label(&self, label: &str) -> Option<Unit> {
        let label = if label.contains(['(', '[']) { nfkc(label) } else { nfkc(&label.chars().map(superscript).collect::<String>()) };
        let (said, named, sure) = match re!(r"\(((?:[^()]|\([^()]*\))*)\)\s*$|\[([^\[\]]*)\]\s*$").search(&label) {
            Some(m) => (m.opt(1).unwrap_or_else(|| m.s(2)), cut(&label, 0, m.start()), true),
            None => {
                let m = re!(r"^(.*?)(?:\s+/\s*|,\s*)([^,]+)$").search(&label)?;
                (m.s(2), m.s(1), false)
            }
        };
        let said = strip(&said);
        if re!(r"[\d.,\s=<>]*").full(said).is_some() {
            return None;
        }
        let found: Vec<Unit> = match self.fits(said, &named, sure) {
            Some(u) => vec![u],
            None => re!(r"\s*[,;±]\s*").split(said).iter().filter_map(|x| self.fits(x, &named, sure)).collect(),
        };
        if found.len() != 1 {
            return None;
        }
        let change = re!(r"Δ|δ|chang|differ|\brise|\bdrop|increase|decrease|\bs\.?d\b|\bs\.?e\b|std|deviation|error|差|変化|上昇|低下|偏差|誤差", "i");
        Some(if change.is(&named) { found[0].difference(self) } else { found[0].clone() })
    }

    fn fits(&self, said: &str, named: &str, sure: bool) -> Option<Unit> {
        let u = self.read(&re!(r"^in\s+").sub(said, "")).ok()?;
        if u.atoms.keys().all(|k| k.starts_with(is_digit) && !k.starts_with("10^")) {
            return None;
        }
        if u.atoms.len() == 1 {
            let (k, p) = u.atoms.iter().next().unwrap();
            if self.own.has(k) {
                return sure.then_some(u);
            }
            if *p == Frac::ONE && (unsure(k).is_some_and(|r| !r.is(named)) || (k == "g" || k == "h") && re!(r"effect|hedges|cohen|効果量", "i").is(named)) {
                return None;
            }
            if !sure && !k.starts_with('%') && u.dims.len() == 1 {
                let (d, n) = u.dims.iter().next().unwrap();
                let kind = match d.as_str() {
                    "s" => unsure("d"),
                    "m" => unsure("pc"),
                    "kg" => unsure("t"),
                    _ => None,
                };
                if *n == Frac::ONE && kind.is_some_and(|r| !r.is(named)) {
                    return None;
                }
            }
        }
        Some(u)
    }

    /// What follows the number in a cell. Single letters there mark groups as often as units.
    pub fn of_cell(&self, rest: &str) -> Option<Unit> {
        if rest.is_empty() || re!(r"[A-Za-z]|[\d\s.,()±*-]*").full(strip(rest)).is_some() {
            return None;
        }
        self.read(rest).ok().filter(|u| !u.atoms.is_empty() && !u.atoms.keys().any(|k| k.starts_with(is_digit)))
    }

    /// The unit that follows a printed number, and whether it is certainly meant as one.
    pub fn in_prose(&self, text: &str) -> (Option<Unit>, bool) {
        let text = cut(text, 0, 120);
        let lead = re!(r"(?:\\[,;:!> ]|~|\s|\$)*").mat(&text).unwrap();
        if let Some(m) = re!(r"\\(?:si|unit)\s*\{((?:[^{}]|\{[^{}]*\})*)\}").mat(&lead.rest()) {
            return (self.read(&m.s(1)).ok(), true);
        }
        if lead.s(0).contains("\n\n") || re!(r"\s*[-.,;:)!?]").mat(&text).is_some() {
            return (None, false);
        }
        let t = clean(&re!(r"\\(?:val|states|cite\w*|ref|begin|end|item|par)\b|\n\s*\n").split(&text)[0]);
        let mut own: Vec<&str> = vec![];
        for x in self.own.keys().chain(self.names.keys()).map(|x| x.as_str()).chain(ALIAS.iter().map(|x| x.0)) {
            if re!(concat!(cjk!(), "+")).full(x).is_some() {
                own.push(x);
            }
        }
        own.sort_by_key(|x| std::cmp::Reverse(len(x)));
        let left = lstrip(&t);
        if let Some(x) = own.iter().find(|x| left.strip_prefix(**x).is_some_and(|r| re!(r"の\d").mat(r).is_none())) {
            return (self.read(x).ok(), true);
        }
        let t = ch(&t);
        let Some(m) = re!(concat!(r"\s*(", word!(), ")")).at(&t, 0) else {
            return (None, false);
        };
        let (mut best, mut end) = (m.s(1), m.end());
        loop {
            let rest = &t[end..];
            let m = re!(concat!(r"\s*([*/])\s*(\((?:[^()]*)\)|", word!(), ")"))
                .at(rest, 0)
                .or_else(|| re!(concat!(r"()((?:\s+", word!(), r")*?\s+(?:°[CF]?|[A-Za-zμΩÅ]+)(?:\^\(?[-+]?\d+\)?|-\d+))")).at(rest, 0));
            let Some(m) = m else { break };
            let (op, more) = (m.s(1), m.s(2));
            if self.read(&format!("{best}{op}{more}")).is_err() {
                if op == "/" {
                    return (None, false); // "s per word": a rate in something unknown
                }
                break;
            }
            best = format!("{best}{}{more}", if op.is_empty() { " " } else { &op });
            end += m.end();
        }
        let u = self.read(&best).ok();
        if u.is_none() || ["in", "us", "pm", "as", "am", "a", "at", "PM", "AM"].contains(&best.as_str()) {
            return (None, false);
        }
        (u, !(len(&best) == 1 && !"smgh%°".contains(&best) || unsure(&best).is_some() && best != "min"))
    }
}

/// 5[m/s] is short for to(5, "m/s").
pub fn spell(expr: &str) -> String {
    let expr = expr.replace("[\\%]", "[%]");
    if !expr.contains('[') {
        return expr;
    }
    re!(r##"("[^"]*"|'[^']*')|(?<![\w.\])])(\d+(?:\.\d+)?(?:[eE][-+]?\d+)?|\.\d+)\[\s*([^\[\]"']*[^\d\s\[\]"'][^\[\]"']*|1)\s*\]"##)
        .subf(&expr, |m| if m.has(1) { m.s(0) } else { format!("to({}, \"{}\")", m.s(2), strip(&m.s(3))) })
}
