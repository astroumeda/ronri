//! Values of expressions, with the arithmetic, the comparisons and the error messages of Python.
use crate::big;
use crate::json::Json;
use crate::map::Map;
use crate::output::{Output, Table};
use crate::text::{general, len, quoted, repr};
use crate::units::{Problem, Unit};
use std::cmp::Ordering;
use std::rc::Rc;

/// Why an expression has no value.
#[derive(Clone, Debug)]
pub enum Stuck {
    /// Units do not fit.
    Unit(Problem),
    Value(String),
    /// The value would come from a program that has no current results.
    NotRun(String),
    /// There is a unit in it, so it is computed with units.
    Typed,
    /// What Python itself would complain about.
    Python(String),
}
impl From<Problem> for Stuck {
    fn from(p: Problem) -> Stuck {
        Stuck::Unit(p)
    }
}
impl Stuck {
    pub fn msg(&self) -> String {
        match self {
            Stuck::Unit(p) => p.msg.clone(),
            Stuck::Value(s) | Stuck::NotRun(s) => s.clone(),
            Stuck::Python(s) => format!("cannot be computed: {s}"),
            Stuck::Typed => String::new(),
        }
    }
}
pub type Res<T> = Result<T, Stuck>;
pub fn python<T>(msg: impl Into<String>) -> Res<T> {
    Err(Stuck::Python(msg.into()))
}
pub fn wrong<T>(msg: impl Into<String>) -> Res<T> {
    Err(Stuck::Value(msg.into()))
}

/// The unit of a number: one that it has, none that anybody stated, or that of its neighbour, for a number in the expression.
#[derive(Clone, Debug)]
pub enum Said {
    Bare,
    Nobody,
    Is(Rc<Unit>),
}
#[derive(Clone, Debug)]
pub struct Q {
    pub v: f64,
    pub unit: Said,
    /// decimal places it is printed with
    pub places: Option<i32>,
    /// where a value without a unit comes from
    pub source: String,
    /// its unit is the result of a multiplication or division
    pub made: bool,
}
impl Q {
    pub fn new(v: f64, unit: Said) -> Q {
        Q { v, unit, places: None, source: String::new(), made: false }
    }
    pub fn is(v: f64, unit: Unit) -> Q {
        Q::new(v, Said::Is(Rc::new(unit)))
    }
    pub fn from(mut self, source: &str) -> Q {
        self.source = source.into();
        self
    }
    pub fn known(&self) -> Option<&Rc<Unit>> {
        match &self.unit {
            Said::Is(u) => Some(u),
            _ => None,
        }
    }
    pub fn show(&self) -> Res<String> {
        if !self.v.is_finite() {
            return python(if self.v.is_nan() { "cannot convert float NaN to integer" } else { "cannot convert float infinity to integer" });
        }
        let n = if self.v == self.v.trunc() && self.v.abs() < 1e15 { format!("{}", self.v as i64) } else { general(self.v) };
        Ok(match self.known() {
            Some(u) if !u.plain() => format!("{n} {u}"),
            _ => n,
        })
    }
}

#[derive(Clone, Debug)]
pub enum V {
    Nil,
    Bool(bool),
    Int(i64),
    /// Only what does not fit into Int.
    Big(Rc<big::Big>),
    Float(f64),
    /// A number as it stands in the paper. It equals whatever rounds to it.
    Printed(f64, i32),
    Q(Rc<Q>),
    Str(String),
    List(Vec<V>),
    Dict(Rc<Map<V>>),
    Table(Rc<Table>),
    Out(Rc<Output>),
    /// Stands in for a program that has no results yet: units can be checked before anything is run.
    Dry(String),
}
use V::*;

impl From<&Json> for V {
    fn from(j: &Json) -> V {
        match j {
            Json::Null => Nil,
            Json::Bool(b) => Bool(*b),
            Json::Int(i) => Int(*i),
            Json::Big(s) => big::Big::read(s, 10).into(),
            Json::Num(x) => Float(*x),
            Json::Str(s) => Str(s.clone()),
            Json::Arr(xs) => List(xs.iter().map(V::from).collect()),
            Json::Obj(xs) => Dict(Rc::new(xs.iter().map(|(k, v)| (k.clone(), V::from(v))).collect())),
        }
    }
}
impl From<big::Big> for V {
    fn from(b: big::Big) -> V {
        b.small().map_or_else(|| Big(Rc::new(b)), Int)
    }
}
impl From<Q> for V {
    fn from(q: Q) -> V {
        V::Q(Rc::new(q))
    }
}

impl V {
    /// The number, if it is one; True counts as 1.
    pub fn num(&self) -> Option<f64> {
        match self {
            Bool(b) => Some(*b as i64 as f64),
            Int(i) => Some(*i as f64),
            Big(b) => Some(b.float()),
            Float(x) | Printed(x, _) => Some(*x),
            V::Q(q) => Some(q.v),
            _ => None,
        }
    }
    fn int(&self) -> Option<i64> {
        match self {
            Bool(b) => Some(*b as i64),
            Int(i) => Some(*i),
            _ => None,
        }
    }
    /// A whole number of any size.
    pub fn big(&self) -> Option<big::Big> {
        match self {
            Big(b) => Some((**b).clone()),
            x => x.int().map(big::Big::from),
        }
    }
    pub fn is_bool(&self) -> bool {
        matches!(self, Bool(_))
    }
    /// isinstance(x, float)
    pub fn is_float(&self) -> bool {
        matches!(self, Float(_) | Printed(..) | V::Q(_))
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Nil => "NoneType",
            Bool(_) => "bool",
            Int(_) | Big(_) => "int",
            Float(_) => "float",
            Printed(..) => "Printed",
            V::Q(_) => "Q",
            Str(_) => "str",
            List(_) => "list",
            Dict(_) => "dict",
            Table(_) => "Table",
            Out(_) => "Output",
            Dry(_) => "Dry",
        }
    }
    pub fn truth(&self) -> bool {
        match self {
            Nil => false,
            Str(s) => !s.is_empty(),
            List(x) => !x.is_empty(),
            Dict(x) => !x.is_empty(),
            Table(_) | Out(_) | Dry(_) => true,
            x => x.num() != Some(0.0),
        }
    }
    pub fn repr(&self) -> String {
        match self {
            Nil => "None".into(),
            Bool(b) => if *b { "True" } else { "False" }.into(),
            Int(i) => i.to_string(),
            Big(b) => b.to_string(),
            Float(x) | Printed(x, _) => repr(*x),
            V::Q(q) => repr(q.v),
            Str(s) => quoted(s),
            List(xs) => format!("[{}]", xs.iter().map(V::repr).collect::<Vec<_>>().join(", ")),
            Dict(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{}: {}", quoted(k), v.repr())).collect::<Vec<_>>().join(", ")),
            Table(_) => "a whole table".into(),
            Out(_) => "a whole report".into(),
            Dry(n) => n.clone(),
        }
    }
    /// str(x)
    pub fn text(&self) -> String {
        match self {
            Str(s) => s.clone(),
            V::Q(q) => q.show().unwrap_or_else(|_| repr(q.v)),
            x => x.repr(),
        }
    }
    /// As it is written into an expression in place of its name.
    pub fn show(&self) -> Res<String> {
        Ok(match self {
            V::Q(q) => q.show()?,
            Float(x) | Printed(x, _) => general(*x),
            List(xs) => format!("[{}]", xs.iter().map(V::show).collect::<Res<Vec<_>>>()?.join(", ")),
            Table(t) => t.name.clone(),
            Out(o) => o.name.clone(),
            x => x.repr(),
        })
    }
    fn items(&self) -> Res<Vec<V>> {
        match self {
            List(xs) => Ok(xs.clone()),
            Str(s) => Ok(s.chars().map(|c| Str(c.into())).collect()),
            Dict(m) => Ok(m.keys().map(|k| Str(k.clone())).collect()),
            x => python(format!("'{}' object is not iterable", x.kind())),
        }
    }
}

pub fn near(a: f64, b: f64, rel: f64, abs: f64) -> bool {
    a == b || a.is_finite() && b.is_finite() && (a - b).abs() <= (rel * a.abs().max(b.abs())).max(abs)
}
/// 10 ** -places
pub fn tenth(places: i32) -> f64 {
    10f64.powf(-places as f64)
}
/// Whole numbers are compared with others without rounding them.
fn exact_order(a: &V, b: &V) -> Option<Ordering> {
    match (a.big(), b.big()) {
        (Some(x), Some(y)) => Some(x.cmp(&y)),
        (Some(x), _) => x.against(b.num()?),
        (_, Some(y)) => y.against(a.num()?).map(Ordering::reverse),
        _ => a.num()?.partial_cmp(&b.num()?),
    }
}
fn same(a: &V, b: &V) -> bool {
    match (a, b) {
        (Nil, Nil) => true,
        (Str(x), Str(y)) => x == y,
        (List(x), List(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (Dict(x), Dict(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        (Table(x), Table(y)) => Rc::ptr_eq(x, y),
        (Out(x), Out(y)) => Rc::ptr_eq(x, y),
        (Int(x), Int(y)) => x == y,
        (Big(x), Big(y)) => x == y,
        _ => a.num().is_some() && exact_order(a, b) == Some(Ordering::Equal),
    }
}
/// Printed numbers equal whatever rounds to them.
pub fn equal(a: &V, b: &V) -> Res<bool> {
    if a.num().is_none() || b.num().is_none() || a.is_bool() || b.is_bool() {
        return Ok(same(a, b));
    }
    let (x, y) = (real(a)?, real(b)?);
    let places = [a, b].iter().filter_map(|v| if let Printed(_, p) = v { Some(*p) } else { None }).min();
    Ok(match places {
        Some(p) => (x - y).abs() <= 0.5 * tenth(p) + 1e-9,
        None => near(x, y, 1e-9, 1e-12),
    })
}
/// <, <=, >, >= as Python has them.
pub fn order(op: &str, a: &V, b: &V) -> Res<bool> {
    let by = match (a, b) {
        (Str(x), Str(y)) => Some(x.cmp(y)),
        (List(x), List(y)) => match x.iter().zip(y).find(|(x, y)| !same(x, y)) {
            Some((x, y)) => return order(op, x, y),
            None => Some(x.len().cmp(&y.len())),
        },
        (Int(x), Int(y)) => Some(x.cmp(y)),
        _ => match (a.num(), b.num()) {
            (Some(_), Some(_)) => exact_order(a, b),
            _ => return python(format!("'{op}' not supported between instances of '{}' and '{}'", a.kind(), b.kind())),
        },
    };
    Ok(by.is_some_and(|o| match op {
        "<" => o == Ordering::Less,
        "<=" => o != Ordering::Greater,
        ">" => o == Ordering::Greater,
        _ => o != Ordering::Less,
    }))
}
pub fn compare(op: &str, a: &V, b: &V) -> Res<bool> {
    match op {
        "==" => equal(a, b),
        "!=" => equal(a, b).map(|x| !x),
        _ => order(op, a, b),
    }
}

pub const LARGE: &str = "int too large to convert to float";
/// The number as a float; Python refuses where a whole number is too large for one.
fn real(x: &V) -> Res<f64> {
    match x.num() {
        Some(v) if v.is_infinite() && matches!(x, Big(_)) => python(LARGE),
        Some(v) => Ok(v),
        None => python(format!("must be real number, not {}", x.kind())),
    }
}
/// x ** y for floats.
pub fn power(x: f64, y: f64) -> Res<f64> {
    if x == 0.0 && y < 0.0 {
        return python("0.0 cannot be raised to a negative power");
    }
    if x < 0.0 && x.is_finite() && y.is_finite() && y != y.trunc() {
        return python("can't convert complex to float");
    }
    let v = x.powf(y);
    if v.is_infinite() && x.is_finite() && y.is_finite() {
        return python("(34, 'Result too large')");
    }
    Ok(v)
}
pub fn arith(op: &str, a: &V, b: &V) -> Res<V> {
    if let (Some(x), Some(y)) = (a.big(), b.big()) {
        return Ok(match (op, y.small()) {
            ("+", _) => x.add(&y).into(),
            ("-", _) => x.add(&y.negative()).into(),
            ("*", _) => x.times(&y).into(),
            ("/", Some(0)) => return python("division by zero"),
            ("/", _) => match x.over(&y) {
                v if v.is_infinite() => return python("integer division result too large for a float"),
                v => Float(v),
            },
            (_, Some(n)) if n >= 0 => x.power(n as u32).into(),
            _ => Float(power(real(a)?, real(b)?)?),
        });
    }
    if let (Some(_), Some(_)) = (a.num(), b.num()) {
        let (x, y) = (real(a)?, real(b)?);
        return Ok(Float(match op {
            "+" => x + y,
            "-" => x - y,
            "*" => x * y,
            "/" if y == 0.0 => return python("float division by zero"),
            "/" => x / y,
            _ => power(x, y)?,
        }));
    }
    let times = |s: &V, n: i64| {
        let n = n.clamp(0, 10_000) as usize;
        match s {
            Str(s) => Str(s.repeat(n)),
            List(x) => List((0..n).flat_map(|_| x.clone()).collect()),
            _ => Nil,
        }
    };
    let row = |x: &V| matches!(x, Str(_) | List(_));
    match (op, a, b) {
        ("+", Str(x), Str(y)) => Ok(Str(format!("{x}{y}"))),
        ("+", List(x), List(y)) => Ok(List(x.iter().chain(y).cloned().collect())),
        ("+", Str(_) | List(_), _) => python(format!("can only concatenate {0} (not \"{1}\") to {0}", a.kind(), b.kind())),
        ("*", _, _) if row(a) || row(b) => match (a.int(), b.int()) {
            (_, Some(n)) if row(a) => Ok(times(a, n)),
            (Some(n), _) if row(b) => Ok(times(b, n)),
            _ => python(format!("can't multiply sequence by non-int of type '{}'", if row(a) { b.kind() } else { a.kind() })),
        },
        _ => python(format!("unsupported operand type(s) for {}: '{}' and '{}'", if op == "**" { "** or pow()" } else { op }, a.kind(), b.kind())),
    }
}

/// The sum without rounding on the way (Shewchuk).
fn exact(xs: impl Iterator<Item = f64>) -> f64 {
    let mut parts: Vec<f64> = vec![];
    for mut x in xs {
        let mut keep = vec![];
        for &y in &parts {
            let (a, b) = if x.abs() < y.abs() { (y, x) } else { (x, y) };
            let hi = a + b;
            let lo = b - (hi - a);
            if lo != 0.0 {
                keep.push(lo);
            }
            x = hi;
        }
        keep.push(x);
        parts = keep;
    }
    parts.iter().rev().sum()
}
/// round(x, n) for floats, ties to even on the exact value.
pub fn rounded(x: f64, n: i64) -> f64 {
    if !x.is_finite() || n > 300 {
        return x;
    }
    if n >= 0 {
        return format!("{:.*}", n as usize, x).parse().unwrap();
    }
    if n < -308 {
        return 0.0;
    }
    let by = 10f64.powi(-n as i32);
    let y = (x / by).round();
    let y = if (x / by - y).abs() == 0.5 { 2.0 * (x / by / 2.0).round() } else { y };
    y * by
}

/// As Python sorts a short list, so that values that cannot be compared give the same message.
fn sort(xs: &mut [V]) -> Res<()> {
    if xs.iter().all(|x| x.num().is_some_and(|x| !x.is_nan())) {
        xs.sort_by(|a, b| a.num().partial_cmp(&b.num()).unwrap());
        return Ok(());
    }
    let mut done = 1;
    if xs.len() > 1 {
        let falls = order("<", &xs[1], &xs[0])?;
        done = 2;
        while done < xs.len() && order("<", &xs[done], &xs[done - 1])? == falls {
            done += 1;
        }
        if falls {
            xs[..done].reverse();
        }
    }
    for i in done..xs.len() {
        let (mut a, mut b) = (0, i);
        while a < b {
            let m = (a + b) / 2;
            if order("<", &xs[i], &xs[m])? {
                b = m;
            } else {
                a = m + 1;
            }
        }
        xs[a..=i].rotate_right(1);
    }
    Ok(())
}

/// The functions an expression may call.
pub fn call(name: &str, args: &[V]) -> Res<V> {
    let n = args.len();
    match name {
        "min" | "max" => {
            let xs = match n {
                0 => return python(format!("{name} expected at least 1 argument, got 0")),
                1 => args[0].items()?,
                _ => args.to_vec(),
            };
            let Some(mut best) = xs.first() else { return python(format!("{name}() arg is an empty sequence")) };
            for x in &xs[1..] {
                if order(if name == "min" { "<" } else { ">" }, x, best)? {
                    best = x;
                }
            }
            Ok(best.clone())
        }
        "sum" => {
            if n == 0 || n > 2 {
                return python(if n == 0 { "sum() takes at least 1 positional argument (0 given)".into() } else { format!("sum() takes at most 2 arguments ({n} given)") });
            }
            args[0].items()?.iter().try_fold(args.get(1).cloned().unwrap_or(Int(0)), |a, b| arith("+", &a, b))
        }
        "abs" | "len" | "any" | "all" if n != 1 => python(format!("{name}() takes exactly one argument ({n} given)")),
        "abs" => match &args[0] {
            x @ (Int(_) | Big(_) | Bool(_)) => Ok(x.big().unwrap().abs().into()),
            x => x.num().map_or_else(|| python(format!("bad operand type for abs(): '{}'", x.kind())), |x| Ok(Float(x.abs()))),
        },
        "len" => match &args[0] {
            Str(s) => Ok(Int(len(s) as i64)),
            List(x) => Ok(Int(x.len() as i64)),
            Dict(x) => Ok(Int(x.len() as i64)),
            x => python(format!("object of type '{}' has no len()", x.kind())),
        },
        "any" => Ok(Bool(args[0].items()?.iter().any(V::truth))),
        "all" => Ok(Bool(args[0].items()?.iter().all(V::truth))),
        "round" => {
            if n == 0 || n > 2 {
                return python(if n == 0 { "round() missing required argument 'number' (pos 1)".into() } else { format!("round() takes at most 2 arguments ({n} given)") });
            }
            let places = match args.get(1) {
                None | Some(Nil) => None,
                Some(Int(i)) => Some(*i),
                Some(Bool(b)) => Some(*b as i64),
                Some(x) => return python(format!("'{}' object cannot be interpreted as an integer", x.kind())),
            };
            match (&args[0], places) {
                (x @ (Int(_) | Big(_) | Bool(_)), p) => Ok(match (x.big().unwrap(), p) {
                    (i, Some(p)) if p < 0 => i.rounded(p.unsigned_abs().min(100_000) as u32).into(),
                    (i, _) => i.into(),
                }),
                (x, p) => match (x.num(), p) {
                    (Some(x), Some(p)) => Ok(Float(rounded(x, p))),
                    (Some(x), _) if x.is_finite() => Ok(big::Big::whole(rounded(x, 0)).into()),
                    (Some(x), _) => python(if x.is_nan() { "cannot convert float NaN to integer" } else { "cannot convert float infinity to integer" }),
                    _ => python(format!("type {} doesn't define __round__ method", x.kind())),
                },
            }
        }
        "sqrt" | "exp" if n != 1 => python(format!("math.{name}() takes exactly one argument ({n} given)")),
        "sqrt" => {
            let x = real(&args[0])?;
            if x < 0.0 {
                return python("math domain error");
            }
            Ok(Float(x.sqrt()))
        }
        "exp" => {
            let x = real(&args[0])?;
            let y = x.exp();
            if y.is_infinite() && x.is_finite() {
                return python("math range error");
            }
            Ok(Float(y))
        }
        "log" => {
            if n == 0 || n > 2 {
                return python(if n == 0 { "log expected at least 1 argument, got 0".into() } else { format!("log expected at most 2 arguments, got {n}") });
            }
            let ln = |x: &V| match if let Big(b) = x { if b.float() > 0.0 { return Ok(b.ln()) } else { -1.0 } } else { real(x)? } {
                x if x <= 0.0 => python("math domain error"),
                x => Ok(x.ln()),
            };
            let x = ln(&args[0])?;
            match args.get(1) {
                None => Ok(Float(x)),
                Some(b) => match ln(b)? {
                    0.0 => python("float division by zero"),
                    b => Ok(Float(x / b)),
                },
            }
        }
        _ => {
            let own = match name {
                "mean" => "<lambda>",
                "std" => "stdev",
                x => x,
            };
            if n == 0 {
                return python(format!("{own}() missing 1 required positional argument: '{}'", if name == "mean" { "xs" } else { "data" }));
            }
            if n > 1 && name != "std" {
                return python(format!("{own}() takes 1 positional argument but {n} were given"));
            }
            let mut xs = args[0].items()?;
            match name {
                "mean" => arith("/", &xs.iter().try_fold(Int(0), |a, b| arith("+", &a, b))?, &Int(xs.len() as i64)),
                "median" => {
                    if xs.is_empty() {
                        return python("no median for empty data");
                    }
                    sort(&mut xs)?;
                    let k = xs.len() / 2;
                    if xs.len() % 2 == 1 {
                        return Ok(xs[k].clone());
                    }
                    arith("/", &arith("+", &xs[k - 1], &xs[k])?, &Int(2))
                }
                _ => {
                    if xs.len() < 2 {
                        return python("variance requires at least two data points");
                    }
                    let (mut ns, mut kind) = (vec![], "int");
                    for x in &xs {
                        let now = x.kind();
                        kind = match (kind, now) {
                            (a, b) if a == b || matches!(b, "int" | "bool") => a,
                            ("int", b) | ("float", b @ ("Printed" | "Q")) => b,
                            (a @ ("Printed" | "Q"), "float") => a,
                            (a, b) => return python(format!("don't know how to coerce {a} and {b}")),
                        };
                        match x.num() {
                            Some(x) => ns.push(x),
                            None => return python(format!("can't convert type '{now}' to numerator/denominator")),
                        }
                    }
                    let n = ns.len() as f64;
                    let c = exact(ns.iter().copied()) / n;
                    let off = exact(ns.iter().map(|x| x - c));
                    let ss = exact(ns.iter().map(|x| (x - c) * (x - c)).chain([-off * off / n]));
                    Ok(Float((ss / (n - 1.0)).sqrt()))
                }
            }
        }
    }
}
