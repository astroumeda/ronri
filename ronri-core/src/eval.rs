//! Expressions over tables and results of programs.
//!
//!     tab:means["Control", "Recall"] - tab:means["Deprived", "Recall"] > 5
//!     mean(tab:means["Recall"]) >= 10
//!     stats["p"] < 0.05
//!     tab:means == stats["means"]              every number of the table, as printed
//!     to(tab:means["Control", "Time"], "s")    units are taken along; see units.rs
use crate::big::Big;
use crate::map::Map;
use crate::model::Paper;
use crate::output::{convert, mismatches, number, printed, Output, Table};
use crate::py::{placed, Ex, Val};
use crate::re;
use crate::table::{bare, called, plain_cell, FUNCS};
use crate::text::*;
use crate::units::{spell, Frac, Problem, Unit, Units};
use crate::value::{self, arith, call, compare, equal, near, power, python, rounded, tenth, wrong, Res, Said, Stuck, Q, V};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// What stands behind a name of the paper.
#[derive(Clone, Debug)]
pub enum Held {
    Table(Rc<Table>),
    Out(Rc<Output>),
    /// Why a program has no current results.
    Pending(String),
}
pub type Env = Map<Held>;

fn problem<T>(msg: String, hint: &str) -> Res<T> {
    Err(Stuck::Unit(Problem { msg, hint: hint.into() }))
}

/// Arithmetic with units, and what it noticed on the way.
#[derive(Clone, Debug, Default)]
pub struct Calc {
    /// values without a unit that met one with a unit
    pub vague: Map<String>,
    /// numbers read in a unit that stands nowhere
    pub guess: Map<String>,
}
impl Calc {
    /// Both in the same unit, or an error. A table cell keeps its unit, since it is rounded there.
    fn meet(&mut self, a: &Q, b: &Q, what: &str, ta: &str, tb: &str) -> Res<(Q, Q, Said)> {
        if let (Some(ua), Some(ub)) = (a.known(), b.known()) {
            if !ua.like(ub) {
                return problem(
                    if !ua.plain() && !ub.plain() {
                        format!("{ta} is in {ua} and {tb} in {ub}, so they cannot be {what}")
                    } else {
                        let (x, u, y) = if ua.plain() { (tb, ub, ta) } else { (ta, ua, tb) };
                        format!("{x} is in {u}, but {y} has no unit, so they cannot be {what}")
                    },
                    "",
                );
            }
            if b.places.is_some() && a.places.is_none() {
                return Ok((Q::new(convert(a.v, ua, ub), b.unit.clone()), b.clone(), b.unit.clone()));
            }
            let places = if ua.same(ub) { b.places } else { None };
            return Ok((a.clone(), Q { places, ..Q::new(convert(b.v, ub, ua), a.unit.clone()) }, a.unit.clone()));
        }
        for (x, other) in [(a, b), (b, a)] {
            if let (Said::Nobody, Some(u)) = (&x.unit, other.known()) {
                if !u.plain() && !x.source.is_empty() {
                    self.vague.keep(&x.source, u.to_string());
                }
            }
        }
        let unit = match (&a.unit, &b.unit) {
            (Said::Is(_), _) => a.unit.clone(),
            (_, Said::Is(_)) => b.unit.clone(),
            (Said::Bare, Said::Bare) => Said::Bare,
            _ => Said::Nobody,
        };
        Ok((a.clone(), b.clone(), unit))
    }
    fn add(&mut self, a: &Q, b: &Q, sign: f64, ta: &str, tb: &str, units: &Units) -> Res<Q> {
        if let (Some(ua), Some(ub)) = (a.known(), b.known()) {
            if ua.like(ub) && (ua.zero != 0.0 || ub.zero != 0.0) {
                if ua.zero != 0.0 && ub.zero != 0.0 {
                    if sign > 0.0 {
                        return problem(format!("{ta} and {tb} are temperatures in {ua}, which cannot be added"), "add a difference, in K, or take the mean");
                    }
                    return Ok(Q::is((a.v * ua.factor + ua.zero - b.v * ub.factor - ub.zero) / ua.factor, ua.difference(units)));
                }
                if ua.zero != 0.0 {
                    return Ok(Q::new(a.v + sign * b.v * ub.factor / ua.factor, a.unit.clone()));
                }
                if sign > 0.0 {
                    return Ok(Q::new(b.v + a.v * ua.factor / ub.factor, b.unit.clone()));
                }
            }
        }
        let (x, y, unit) = self.meet(a, b, if sign > 0.0 { "added" } else { "subtracted" }, ta, tb)?;
        Ok(Q::new(x.v + sign * y.v, unit).from(if a.source.is_empty() { &b.source } else { &a.source }))
    }
    fn ratio(x: &Q, t: &str) -> Res<()> {
        match x.known() {
            Some(u) if u.zero != 0.0 => problem(
                format!("{t} is in {u}, a scale whose zero is arbitrary, so it cannot be multiplied or divided"),
                &format!("convert it:  to({t}, \"K\")   or, if it is a difference, give it in K"),
            ),
            _ => Ok(()),
        }
    }
    fn multiply(a: &Q, b: &Q, sign: i64, ta: &str, tb: &str, units: &Units) -> Res<Q> {
        if sign < 0 && b.v == 0.0 {
            return python("float division by zero");
        }
        let value = if sign > 0 { a.v * b.v } else { a.v / b.v };
        Calc::ratio(a, ta)?;
        Calc::ratio(b, tb)?;
        let (unit, by) = match (&a.unit, &b.unit) {
            (Said::Nobody, _) => return Ok(Q::new(value, Said::Nobody).from(&a.source)),
            (_, Said::Nobody) => return Ok(Q::new(value, Said::Nobody).from(&b.source)),
            (_, Said::Bare) => return Ok(Q::new(value, a.unit.clone())),
            (Said::Bare, _) if sign > 0 => return Ok(Q::new(value, b.unit.clone())),
            (Said::Bare, Said::Is(ub)) => ub.power(Frac::int(-1), units),
            (Said::Is(ua), Said::Is(ub)) => ua.times(ub, sign, units),
        };
        let made = !unit.plain();
        Ok(Q { made, ..Q::is(value * by, unit) })
    }
    fn power(a: &Q, b: &Q, ta: &str, tb: &str, units: &Units) -> Res<Q> {
        let b = &Calc::pure(b, tb, "an exponent")?;
        if let Some(ua) = a.known() {
            Calc::ratio(a, ta)?;
            if !b.v.is_finite() {
                return python(if b.v.is_nan() { "cannot convert NaN to integer ratio" } else { "cannot convert Infinity to integer ratio" });
            }
            let p = Frac::near(b.v, 12);
            if !ua.dims.is_empty() && (p.f() - b.v).abs() > 1e-9 {
                return problem(format!("{ta} is in {ua}, which cannot be raised to the power {}", general(b.v)), "");
            }
            let (unit, by) = if ua.dims.is_empty() { (Unit::none(), power(ua.factor, b.v)?) } else { ua.power(p, units) };
            return Ok(Q::is(power(a.v, b.v)? * by, unit));
        }
        let nobody = matches!(a.unit, Said::Nobody) || matches!(b.unit, Said::Nobody);
        Ok(Q::new(power(a.v, b.v)?, if nobody { Said::Nobody } else { Said::Bare }).from(if a.source.is_empty() { &b.source } else { &a.source }))
    }
    fn pure(x: &Q, t: &str, what: &str) -> Res<Q> {
        match x.known() {
            None => Ok(x.clone()),
            Some(u) if !u.dims.is_empty() => {
                problem(format!("{t} is in {u}, but {what} has to be a number without a unit"), "the units in it have to cancel; divide it by a quantity of the same kind")
            }
            Some(u) => Ok(Q::is(x.v * u.factor, Unit::none())),
        }
    }
    fn together(&mut self, xs: &[Q], what: &str) -> Res<Vec<Q>> {
        let Some(first) = xs.iter().find(|x| x.known().is_some()) else {
            let unit = if xs.iter().any(|x| matches!(x.unit, Said::Nobody)) { Said::Nobody } else { Said::Bare };
            return Ok(xs.iter().map(|x| Q::new(x.v, unit.clone()).from(&x.source)).collect());
        };
        let to = first.known().unwrap();
        xs.iter()
            .map(|x| {
                let v = match x.known() {
                    Some(u) if x.places.is_some() && u.like(to) => convert(x.v, u, to),
                    _ => self.meet(first, x, what, "one value", "another")?.1.v,
                };
                Ok(Q::new(v, first.unit.clone()))
            })
            .collect()
    }
    fn to(x: &Q, unit: &Rc<Unit>, t: &str) -> Res<Q> {
        let Some(u) = x.known() else { return Ok(Q::new(x.v, Said::Is(unit.clone()))) };
        if !u.like(unit) {
            let not = if unit.plain() { "a number without a unit".to_string() } else { format!("a quantity in {unit}") };
            return problem(format!("{t} is in {u}, which is not {not}"), "");
        }
        Ok(Q::new(convert(x.v, u, unit), Said::Is(unit.clone())))
    }
}
fn lift(x: &V) -> Res<Q> {
    match x {
        V::Q(q) => Ok((**q).clone()),
        x => match x.num() {
            Some(v) if v.is_infinite() && x.kind() == "int" => python(value::LARGE),
            Some(v) => Ok(Q::new(v, Said::Bare)),
            None => python(match x {
                V::Str(s) => format!("could not convert string to float: {}", quoted(s)),
                x => format!("float() argument must be a string or a number, not '{}'", x.kind()),
            }),
        },
    }
}

/// A value, the expression with every table access replaced by its number, and what the units were taken for.
pub struct Got {
    pub value: V,
    pub shown: String,
    pub calc: Option<Calc>,
}

/// If there are units, the value is a Q, which knows its own. What rests on a program that has not been run gives
/// NotRun, but not before its units have been looked at.
pub fn evaluate(expr: &str, env: &Env, paper: &Paper) -> Res<Got> {
    let expr = paper.plain(&spell(&bare(expr))).or_else(|e| wrong(e.msg))?;
    let run = |typed, dry| Run::new(&expr, env, paper, typed, dry).and_then(Run::value);
    let out = match run(false, false) {
        Err(Stuck::Typed) => run(true, false),
        Err(e @ Stuck::NotRun(_)) => match run(true, true) {
            // the stand-ins have no real values, so nothing but the units means anything
            Err(u @ Stuck::Unit(_)) => Err(u),
            _ => Err(e),
        },
        x => x,
    };
    out.map_err(|e| if let Stuck::Python(_) = e { Stuck::Value(e.msg()) } else { e })
}

struct Run<'a> {
    env: &'a Env,
    paper: &'a Paper,
    typed: bool,
    dry: bool,
    calc: Calc,
    code: Vec<char>,
    /// what the names T0_, T1_ … stand for
    back: Vec<String>,
    seen: BTreeMap<(usize, Reverse<usize>), String>,
    differ: Vec<String>,
    local: HashMap<String, V>,
}

impl<'a> Run<'a> {
    fn new(expr: &str, env: &'a Env, paper: &'a Paper, typed: bool, dry: bool) -> Res<Run<'a>> {
        let t = ch(expr);
        let (mut back, mut code, mut k): (Vec<String>, String, usize) = (vec![], String::new(), 0);
        for m in re!(r##""[^"]*"|'[^']*'|(?<![\w.])([^\W\d](?:[\w:.\-]*\w)?)(\s*\[)?"##).all(&t, 0) {
            let name = m.s(1);
            code.extend(&t[k..m.start()]);
            k = m.end();
            if !m.has(1) || called(&t, &m) || ["and", "or", "not", "if", "else", "for", "in"].contains(&name.as_str()) || !env.has(&name) && m.s(2).is_empty() {
                code += &m.s(0);
                continue;
            }
            let i = back.iter().position(|x| *x == name).unwrap_or_else(|| {
                back.push(name);
                back.len() - 1
            });
            code += &format!("T{i}_{}", m.s(2));
        }
        code.extend(&t[k..]);
        let code = ch(strip(&code.replace('\n', " ")));
        Ok(Run { env, paper, typed, dry, calc: Calc::default(), code, back, seen: BTreeMap::new(), differ: vec![], local: HashMap::new() })
    }
    fn named(&self, text: &str) -> String {
        let t = re!(r"\bT\d+_").subf(text, |m| {
            let s = m.s(0);
            s[1..s.len() - 1].parse::<usize>().ok().and_then(|i| self.back.get(i)).cloned().unwrap_or(s)
        });
        re!(r#"\bto\((\d[\d.eE+-]*), "([^"]*)"\)"#).sub(&t, r"\1[\2]")
    }
    /// The words of an expression, for a message.
    fn words(&self, n: &Ex) -> String {
        let Ex::At(a, b, _) = n else { return String::new() };
        let t = self.named(&st(&self.code[*a..*b]));
        if len(&t) <= 60 {
            t
        } else {
            cut(&t, 0, 57) + "..."
        }
    }
    fn note(&mut self, n: &Ex, text: String) {
        if let Ex::At(a, b, _) = n {
            self.seen.insert((*a, Reverse(*b)), text);
        }
    }
    fn name(&self, n: &str) -> Option<String> {
        self.back.get(n.strip_prefix('T')?.strip_suffix('_')?.parse::<usize>().ok()?).cloned()
    }
    fn source(&self, name: &str) -> Res<V> {
        match self.env.get(name) {
            None => wrong(format!("{name} is not a table or a program in this paper")),
            Some(Held::Pending(_)) if self.dry => Ok(V::Dry(name.into())),
            Some(Held::Pending(note)) => Err(Stuck::NotRun(note.clone())),
            Some(Held::Table(t)) => Ok(V::Table(t.clone())),
            Some(Held::Out(o)) => Ok(V::Out(o.clone())),
        }
    }

    fn value(mut self) -> Res<Got> {
        let Ok(tree) = placed(&st(&self.code)) else { return wrong("this is not a valid expression") };
        let mut value = self.go(&tree)?;
        let calc = self.typed.then(|| std::mem::take(&mut self.calc));
        if !self.differ.is_empty() {
            let more = if self.differ.len() > 4 { format!("; and {} more", self.differ.len() - 4) } else { String::new() };
            let shown = self.differ.iter().take(4).cloned().collect::<Vec<_>>().join("; ") + &more;
            return Ok(Got { value: V::Bool(false), shown, calc });
        }
        if let V::Out(o) = &value {
            value = V::Bool(!o.name.contains('[') || o.values.truth()); // a bare program: it ran without an error
        }
        if let V::Q(q) = &value {
            if matches!(q.unit, Said::Bare) {
                value = V::Float(q.v);
            }
        }
        let (mut shown, mut end) = (String::new(), 0);
        for ((a, Reverse(b)), text) in &self.seen {
            if *a >= end {
                shown.extend(&self.code[end..*a]);
                shown += text;
                end = *b;
            }
        }
        shown.extend(&self.code[end..]);
        Ok(Got { value, shown: self.named(&shown), calc })
    }

    fn compare(&mut self, op: &str, a: &V, b: &V, na: &Ex, nb: &Ex) -> Res<bool> {
        if !self.typed || a.num().is_none() || b.num().is_none() || a.is_bool() || b.is_bool() {
            return compare(op, a, b);
        }
        let (x, y) = (lift(a)?, lift(b)?);
        for (v, other, n) in [(&x, &y, na), (&y, &x, nb)] {
            let inner = if let Ex::Unary(_, x) = n.bare() { x.bare() } else { n.bare() };
            if let (Said::Bare, Some(u), Ex::Val(_)) = (&v.unit, other.known(), inner) {
                if !u.plain() && v.v != 0.0 {
                    self.note(n, Q::new(v.v, other.unit.clone()).show()?);
                    if other.made {
                        let words = self.words(n);
                        self.calc.guess.set(words, u.to_string());
                    }
                }
            }
        }
        let (ta, tb) = (self.words(na), self.words(nb));
        let (x, y, _) = self.calc.meet(&x, &y, "compared", &ta, &tb)?;
        if op == "==" || op == "!=" {
            let same = match x.places.into_iter().chain(y.places).min() {
                Some(p) => equal(&V::Printed(x.v, p), &V::Float(y.v))?,
                None => near(x.v, y.v, 1e-9, 1e-12),
            };
            return Ok(same == (op == "=="));
        }
        if !near(x.v, y.v, 1e-12, 0.0) {
            return compare(op, &V::Float(x.v), &V::Float(y.v));
        }
        Ok(op == "<=" || op == ">=") // 0.3 s and 300 ms are the same
    }

    fn call(&mut self, name: &str, args: &[V], n: &[Ex]) -> Res<V> {
        let units = &self.paper.units;
        let many: Vec<V> = args.iter().flat_map(|a| if let V::List(x) = a { x.clone() } else { vec![a.clone()] }).collect();
        fn unit(v: &V) -> bool {
            match v {
                V::List(x) => x.iter().any(unit),
                V::Q(q) => q.known().is_some(),
                _ => false,
            }
        }
        if name == "len" && many.iter().any(unit) {
            return Ok(Q::is(call("len", args)?.num().unwrap(), Unit::none()).into());
        }
        if matches!(name, "len" | "any" | "all") || many.iter().any(|x| matches!(x, V::Str(_))) {
            return call(name, args);
        }
        let first = match args.first() {
            Some(V::List(_)) | None => None,
            Some(x) => Some(lift(x)?),
        };
        let t = n.first().map_or(String::new(), |x| self.words(x));
        if matches!(name, "abs" | "round" | "sqrt" | "log" | "exp") {
            let Some(first) = first else {
                return call(name, args); // these take one number, not a column
            };
            let keep = |v: f64| Ok(Q::new(v, first.unit.clone()).from(&first.source).into());
            return match name {
                "abs" => keep(first.v.abs()),
                "round" => {
                    let places = match args.get(1) {
                        None => 0,
                        Some(x) => lift(x)?.v as i64,
                    };
                    keep(rounded(first.v, places))
                }
                "sqrt" => Ok(Calc::power(&first, &Q::new(0.5, Said::Bare), &t, "1/2", units)?.into()),
                _ => {
                    let mut all = vec![];
                    for x in &args[1..] {
                        all.push(V::Float(lift(x)?.v));
                    }
                    let x = Calc::pure(&first, &t, &format!("the argument of {name}"))?;
                    all.insert(0, V::Float(x.v));
                    Ok(Q::new(call(name, &all)?.num().unwrap_or(0.0), x.unit.clone()).from(&x.source).into()) // known to have no unit, if x is
                }
            };
        }
        let lifted = many.iter().map(lift).collect::<Res<Vec<_>>>()?;
        let xs = self.calc.together(&lifted, "put together")?;
        let (unit, source) = xs.first().map_or((Said::Bare, String::new()), |x| (x.unit.clone(), x.source.clone()));
        let known = if let Said::Is(u) = &unit { Some(u.clone()) } else { None };
        if let Some(u) = known.as_ref().filter(|u| name == "sum" && u.zero != 0.0) {
            return problem(format!("{t} are temperatures in {u}, which cannot be added"), "take the mean");
        }
        let value = call(name, &[V::List(xs.iter().map(|x| V::Float(x.v)).collect())])?.num().unwrap_or(0.0);
        let unit = match known {
            Some(u) if name == "std" => Said::Is(Rc::new(u.difference(units))),
            _ => unit,
        };
        Ok(Q::new(value, unit).from(&source).into())
    }

    fn go(&mut self, n: &Ex) -> Res<V> {
        match n.bare() {
            Ex::Name(id) => {
                if let Some(v) = self.local.get(id) {
                    return Ok(v.clone());
                }
                if id == "true" || id == "false" {
                    return Ok(V::Bool(id == "true"));
                }
                if let Some(name) = self.name(id) {
                    self.note(n, name.clone());
                    return self.source(&name);
                }
            }
            Ex::Tuple(xs) | Ex::List(xs) => return Ok(V::List(xs.iter().map(|x| self.go(x)).collect::<Res<_>>()?)),
            Ex::If(yes, test, no) => {
                if self.dry {
                    self.go(test)?;
                    self.go(no)?;
                    return self.go(yes);
                }
                return if self.go(test)?.truth() { self.go(yes) } else { self.go(no) };
            }
            Ex::Comp('(' | '[', x, _, loops) if loops.len() == 1 && matches!(loops[0].0.bare(), Ex::Name(_)) => {
                let (Ex::Name(id), from, ifs) = (loops[0].0.bare(), &loops[0].1, &loops[0].2) else { unreachable!() };
                let V::List(items) = self.go(from)? else {
                    return wrong("for ... in needs a list, such as (\"a\", \"b\") or a column of a table");
                };
                let mut out = vec![];
                'next: for v in items {
                    self.local.insert(id.clone(), v);
                    for c in ifs {
                        if !self.go(c)?.truth() {
                            continue 'next;
                        }
                    }
                    out.push(self.go(x)?);
                }
                self.local.remove(id);
                return Ok(V::List(out));
            }
            Ex::Val(v) => match v {
                Val::Bool(b) => return Ok(V::Bool(*b)),
                Val::Int(i) => return Ok(V::Int(*i)),
                Val::Float(x) => return Ok(V::Float(*x)),
                Val::Big(s) => return Ok(Big::read(s, 10).into()),
                Val::Str(s) => return Ok(V::Str(s.clone())),
                _ => {}
            },
            Ex::Index(of, key) => {
                let name = if let Ex::Name(id) = of.bare() { self.name(id) } else { None };
                if let Some(name) = name {
                    return self.index(n, &name, key);
                }
            }
            Ex::Unary(op @ ("-" | "+" | "not"), x) => {
                let v = self.go(x)?;
                return Ok(match (*op, &v) {
                    ("not", v) => V::Bool(!v.truth()),
                    ("-", V::Q(q)) => Q::new(-q.v, q.unit.clone()).from(&q.source).into(),
                    ("-", V::Bool(b)) => V::Int(-(*b as i64)),
                    ("-", V::Int(_) | V::Big(_)) => v.big().unwrap().negative().into(),
                    ("-", V::Float(x) | V::Printed(x, _)) => V::Float(-x),
                    ("-", v) => return python(format!("bad operand type for unary -: '{}'", v.kind())),
                    _ => v,
                });
            }
            Ex::Binary(op @ ("+" | "-" | "*" | "/" | "**"), l, r) => {
                let (a, b) = (self.go(l)?, self.go(r)?);
                if *op == "**" {
                    match b.num() {
                        None => return python(format!("bad operand type for abs(): '{}'", b.kind())),
                        Some(x) if x.abs() > 100.0 => return wrong("exponent is too large"),
                        _ => {}
                    }
                }
                if !self.typed || a.num().is_none() || b.num().is_none() {
                    return arith(op, &a, &b);
                }
                let (ta, tb, a, b, units) = (self.words(l), self.words(r), lift(&a)?, lift(&b)?, &self.paper.units);
                return Ok(match *op {
                    "+" => self.calc.add(&a, &b, 1.0, &ta, &tb, units)?,
                    "-" => self.calc.add(&a, &b, -1.0, &ta, &tb, units)?,
                    "*" => Calc::multiply(&a, &b, 1, &ta, &tb, units)?,
                    "/" => Calc::multiply(&a, &b, -1, &ta, &tb, units)?,
                    _ => Calc::power(&a, &b, &ta, &tb, units)?,
                }
                .into());
            }
            Ex::Bool(op, xs) => {
                let vals = xs.iter().map(|x| Ok(self.go(x)?.truth())).collect::<Res<Vec<_>>>()?;
                return Ok(V::Bool(if *op == "and" { vals.iter().all(|x| *x) } else { vals.iter().any(|x| *x) }));
            }
            Ex::Compare(first, rest) if rest.iter().all(|x| matches!(x.0, "<" | "<=" | ">" | ">=" | "==" | "!=")) => {
                let parts: Vec<&Ex> = [&**first].into_iter().chain(rest.iter().map(|x| &x.1)).collect();
                let vals = parts.iter().map(|x| self.go(x)).collect::<Res<Vec<_>>>()?;
                if vals.iter().any(|v| matches!(v, V::Table(_) | V::Out(_))) {
                    let (table, other) = match &vals[..] {
                        [V::Table(a), b @ (V::Table(_) | V::Out(_))] if rest[0].0 == "==" => (a, b),
                        [a @ V::Out(_), V::Table(b)] if rest[0].0 == "==" => (b, a),
                        _ => return wrong("a whole table can only be compared with == to the results of a program; otherwise name a cell"),
                    };
                    let paper = self.paper;
                    self.differ.extend(mismatches(table, other, &paper.units, &|n, p| paper.unit_said(n, p))?);
                    return Ok(V::Bool(self.differ.is_empty()));
                }
                let mut all = true;
                for (i, (op, _)) in rest.iter().enumerate() {
                    all &= self.compare(op, &vals[i], &vals[i + 1], parts[i], parts[i + 1])?;
                    if !all && !self.typed {
                        break;
                    }
                }
                return Ok(V::Bool(all));
            }
            Ex::Call(f, args, named) if named.is_empty() => {
                if let Ex::Name(f) = f.bare() {
                    if f == "to" {
                        return self.to(n, args);
                    }
                    if FUNCS.contains(&f.as_str()) {
                        let vals = args.iter().map(|x| self.go(x)).collect::<Res<Vec<_>>>()?;
                        return if self.typed { self.call(f, &vals, args) } else { call(f, &vals) };
                    }
                }
            }
            _ => {}
        }
        let mut all = FUNCS.to_vec();
        all.sort();
        wrong(format!("only table cells, results of programs, numbers, + - * / **, comparisons, and/or/not, x if a else b, and {} can be used", all.join(", ")))
    }

    fn to(&mut self, n: &Ex, args: &[Ex]) -> Res<V> {
        let [x, unit] = args else { return wrong("to() takes a value and a unit in quotes, for example  to(stats[\"time\"], \"min\")") };
        let Ex::Val(Val::Str(unit)) = unit.bare() else { return wrong("to() takes a value and a unit in quotes, for example  to(stats[\"time\"], \"min\")") };
        if !self.typed {
            return Err(Stuck::Typed);
        }
        let unit = Rc::new(self.paper.units.read(unit)?);
        let (v, t) = (self.go(x)?, self.words(x));
        let one = |v: &V| Ok(V::from(Calc::to(&lift(v)?, &unit, &t)?));
        let out = if let V::List(xs) = &v { V::List(xs.iter().map(one).collect::<Res<_>>()?) } else { one(&v)? };
        if self.local.is_empty() {
            self.note(n, out.show()?);
        }
        Ok(out)
    }

    fn index(&mut self, n: &Ex, name: &str, key: &Ex) -> Res<V> {
        let got = self.source(name)?;
        let several = matches!(key.bare(), Ex::Tuple(_));
        let key = match self.go(key)? {
            V::List(xs) if several => xs,
            x => vec![x],
        };
        if several && key.len() != 2 && matches!(got, V::Table(_)) {
            return wrong("write a cell as table[\"row\", \"column\"]");
        }
        let (paper, units) = (self.paper, &self.paper.units);
        let said = |n: &str, p: &[String]| paper.unit_said(n, p);
        let measured = match &got {
            V::Table(t) => t.measured(&key, units, &said)?,
            V::Out(o) => o.measured(&key, units, &said)?,
            _ => {
                let path: Vec<String> = key.iter().map(V::text).collect();
                let unit = said(name, &path).or_else(|| path.iter().rev().find_map(|x| units.read_label(x)));
                Q::new(1.0, unit.map_or(Said::Nobody, |u| Said::Is(Rc::new(u)))).into()
            }
        };
        // values without a unit remember where they come from
        let words = self.words(n);
        let mut known = false;
        let mut sign = |x: V| match x {
            V::Q(q) if matches!(q.unit, Said::Nobody) => V::from((*q).clone().from(&words)),
            x => x,
        };
        fn unit(v: &V) -> bool {
            match v {
                V::List(x) => x.iter().any(unit),
                V::Q(q) => q.known().is_some(),
                _ => false,
            }
        }
        known |= unit(&measured);
        let mut out = match measured {
            V::List(xs) => V::List(xs.into_iter().map(&mut sign).collect()),
            x => sign(x),
        };
        if !self.typed {
            if known {
                return Err(Stuck::Typed);
            }
            out = match &got {
                V::Table(t) => t.get(&key)?,
                V::Out(o) => o.get(&key)?,
                _ => out,
            };
        }
        if self.local.is_empty() {
            self.note(n, out.show()?);
        }
        Ok(out)
    }
}

/// Is the number printed in the prose the computed one, at the precision it is printed with?
pub fn agrees(value: &V, text: &str) -> bool {
    let cell = plain_cell(text);
    let (Some(v), V::Printed(got, _), Some((_, places, _))) = (value.num().filter(|_| !value.is_bool()), number(&cell), printed(&cell)) else { return false };
    (v - got).abs() <= 0.5 * tenth(places) + 1e-9
}

/// Does the printed number, with the unit that follows it, say what was computed?
///
/// Also returns the value in the unit of the text, and that unit to put behind the printed number and the value.
pub fn in_text(value: &V, text: &str, after: &str, units: &Units) -> Res<(bool, V, String, String)> {
    let m = printed(&plain_cell(text));
    let rest = m.as_ref().map_or(String::new(), |m| m.2.clone());
    let inside = !strip(&rest).is_empty();
    let (said, sure) = units.in_prose(if inside { &rest } else { after });
    let unit = if let V::Q(q) = value { q.known().cloned() } else { None };
    let v = value.num().unwrap_or(0.0);
    let (Some(said), Some(unit), Some(m)) = (&said, &unit, &m) else {
        let tail = match &unit {
            Some(u) if !u.plain() && said.is_none() => format!(" {u}"),
            _ => String::new(),
        };
        return Ok((agrees(value, text), if unit.is_some() { V::Float(v) } else { value.clone() }, String::new(), tail));
    };
    if !said.like(unit) {
        if sure {
            return problem(format!("the text says {} {said}, but this is {}", m.0, if unit.plain() { "a number without a unit".to_string() } else { format!("in {unit}") }), "");
        }
        return Ok((agrees(value, text), V::Float(v), String::new(), if unit.plain() { String::new() } else { format!(" {unit}") }));
    }
    let mut ways = vec![convert(v, unit, said)];
    if (unit.zero != 0.0) != (said.zero != 0.0) {
        ways.push(v * unit.factor / said.factor); // a difference of temperatures, printed in degrees
    }
    if unit.plain() && said.atoms.has("%") {
        ways.push(v); // 100 * a / b
    }
    let there = number(&m.0).num().unwrap_or(0.0);
    let best = ways.iter().copied().fold(ways[0], |a, b| if (b - there).abs() < (a - there).abs() { b } else { a });
    Ok((agrees(&V::Float(best), text), V::Float(best), if inside { String::new() } else { format!(" {said}") }, format!(" {said}")))
}
