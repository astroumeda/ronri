//! Tables and results of programs, as an expression looks into them.
use crate::map::Map;
use crate::re;
use crate::re::M;
use crate::table::Grid;
use crate::text::*;
use crate::units::{Unit, Units};
use crate::value::{equal, wrong, Res, Said, Stuck, Q, V};
use std::rc::Rc;

/// The unit that the paper declares for a value.
pub type Declared<'a> = &'a dyn Fn(&str, &[String]) -> Option<Unit>;

fn figures(cell: &str) -> Option<M<'static>> {
    re!(r"[-+]?(?:\d[\d,]*\.?\d*|\.\d+)(?:[eE][-+]?\d+)?").search(cell)
}
fn places(digits: &str) -> i32 {
    match digits.split_once('.') {
        Some((_, d)) if !digits.contains(['e', 'E']) => len(d) as i32,
        _ => 0,
    }
}
/// The first number of a cell, or its text.
pub fn number(cell: &str) -> V {
    match figures(&cell.replace('−', "-")) {
        None => V::Str(cell.into()),
        Some(m) => {
            let t = m.s(0);
            V::Printed(western(&t.replace(',', "")), places(&t))
        }
    }
}
/// float(text), whose digits may be those of any script.
pub fn western(t: &str) -> f64 {
    let t: String = if t.is_ascii() { t.into() } else { nfkc(t) };
    t.trim_start_matches('+').parse().unwrap_or(f64::NAN)
}
/// The printed number, its decimal places and what follows it.
pub fn printed(cell: &str) -> Option<(String, i32, String)> {
    figures(cell).map(|m| (m.s(0), places(&m.s(0)), m.rest()))
}
/// "Time (ms)" without its unit.
pub fn head(x: &str) -> String {
    re!(r"\s*[(\[].*$").sub(x, "")
}

/// What was read: a row, or any, and a column; or the way into a report.
pub type Log = Rc<std::cell::RefCell<Vec<Vec<Option<String>>>>>;

#[derive(Debug)]
pub struct Table {
    pub name: String,
    pub cells: Grid,
    pub log: Option<Log>,
}
impl Table {
    pub fn new(name: &str, cells: Grid) -> Table {
        Table { name: name.into(), cells, log: None }
    }
    fn note(&self, row: Option<usize>, c: usize) {
        if let Some(log) = &self.log {
            log.borrow_mut().push(vec![row.map(|r| self.cell(r, 0).into()), Some(self.cell(0, c).into())]);
        }
    }
    fn cell(&self, r: usize, c: usize) -> &str {
        self.cells[r].get(c).map_or("", |x| x)
    }
    fn find(&self, key: &V, options: &[&str], what: &str) -> Res<usize> {
        if let Some(k) = key.num() {
            return if 1.0 <= k && k < options.len() as f64 { Ok(k as usize) } else { wrong(format!("{} has no {what} {}", self.name, k.trunc())) };
        }
        let key = key.text();
        let (want, low): (_, Vec<String>) = (key.to_lowercase(), options.iter().map(|o| o.to_lowercase()).collect());
        if let Some(k) = low.iter().position(|o| *o == want) {
            return Ok(k);
        }
        let hits: Vec<usize> = (0..low.len()).filter(|&i| low[i].starts_with(&want)).collect();
        if hits.len() == 1 {
            return Ok(hits[0]);
        }
        let known: Vec<&str> = options.iter().copied().filter(|o| !o.is_empty()).collect();
        wrong(format!("{} has no {what} \"{key}\" ({what}s: {})", self.name, known.join(", ")))
    }
    fn row(&self, key: &V) -> Res<usize> {
        self.find(key, &self.cells.iter().map(|r| r[0].as_str()).collect::<Vec<_>>(), "row")
    }
    fn column(&self, key: &V) -> Res<usize> {
        self.find(key, &self.cells[0].iter().map(|x| x.as_str()).collect::<Vec<_>>(), "column")
    }
    /// One key is a column, two are a cell.
    pub fn get(&self, key: &[V]) -> Res<V> {
        if self.cells.is_empty() {
            return wrong(format!("{} has no tabular to read", self.name));
        }
        if key.len() == 2 {
            let (r, c) = (self.row(&key[0])?, self.column(&key[1])?);
            self.note(Some(r), c);
            return Ok(number(self.cell(r, c)));
        }
        let c = self.column(&key[0])?;
        self.note(None, c);
        Ok(V::List(self.cells[1..].iter().filter(|r| c < r.len()).map(|r| number(&r[c])).collect()))
    }
    /// The unit of a cell: as declared, or from the head of its column, its row, or the cell itself.
    fn unit(&self, r: usize, c: usize, units: &Units, said: Declared) -> Option<Unit> {
        if let Some(u) = said(&self.name, &[self.cell(r, 0).into(), self.cell(0, c).into()]) {
            return Some(u);
        }
        let (up, side) = (units.read_label(self.cell(0, c)), units.read_label(self.cell(r, 0)));
        if let (Some(a), Some(b)) = (&up, &side) {
            return if a.same(b) { up } else { None };
        }
        up.or(side).or_else(|| units.of_cell(&printed(self.cell(r, c))?.2))
    }
    /// As get(), with units.
    pub fn measured(&self, key: &[V], units: &Units, said: Declared) -> Res<V> {
        let plain = self.get(key)?;
        let c = self.column(key.last().unwrap())?;
        let dress = |x: V, r: usize| match x {
            V::Printed(v, p) => Q { places: Some(p), ..Q::new(v, self.unit(r, c, units, said).map_or(Said::Nobody, |u| Said::Is(Rc::new(u)))) }.into(),
            x => x,
        };
        Ok(match plain {
            V::List(xs) if key.len() == 1 => {
                let rows = (1..self.cells.len()).filter(|&i| c < self.cells[i].len());
                V::List(xs.into_iter().zip(rows).map(|(x, r)| dress(x, r)).collect())
            }
            x => dress(x, self.row(&key[0])?),
        })
    }
}

/// What a program reported. Names are looked up as printed, then without regard to case; lists count from 1.
#[derive(Debug)]
pub struct Output {
    pub name: String,
    pub values: V,
    root: Option<Rc<Output>>,
    path: Vec<V>,
    pub log: Option<Log>,
}
impl Output {
    pub fn new(name: &str, values: V) -> Output {
        Output { name: name.into(), values, root: None, path: vec![], log: None }
    }
    pub fn logged(name: &str, values: V, log: Log) -> Output {
        Output { log: Some(log), ..Output::new(name, values) }
    }
    fn root(&self) -> &Output {
        self.root.as_deref().unwrap_or(self)
    }
    /// As declared; or as the program says it, under "units" or in the name: {"speed (m/s)": 7}.
    fn unit(&self, path: &[V], units: &Units, said: Declared) -> Res<Option<Unit>> {
        let root = self.root();
        if let Some(u) = said(&root.name, &path.iter().map(V::text).collect::<Vec<_>>()) {
            return Ok(Some(u));
        }
        let names = || path.iter().rev().filter_map(|x| if let V::Str(s) = x { Some(s) } else { None });
        if let V::Dict(m) = &root.values {
            if let Some(V::Dict(told)) = m.get("units") {
                for x in names() {
                    if let Some(V::Str(u)) = told.get(x) {
                        return Ok(Some(units.read(u)?));
                    }
                }
            }
        }
        Ok(names().find_map(|x| units.read_label(x)))
    }
    pub fn measured(self: &Rc<Self>, key: &[V], units: &Units, said: Declared) -> Res<V> {
        let (out, path) = self.find(key)?;
        let unit = self.unit(&path, units, said)?.map_or(Said::Nobody, |u| Said::Is(Rc::new(u)));
        fn dress(x: V, unit: &Said) -> V {
            match x {
                V::List(xs) => V::List(xs.into_iter().map(|x| dress(x, unit)).collect()),
                V::Int(_) | V::Big(_) | V::Float(_) => Q::new(x.num().unwrap(), unit.clone()).into(),
                x => x,
            }
        }
        Ok(if matches!(out, V::Out(_)) { out } else { dress(out, &unit) })
    }
    pub fn get(self: &Rc<Self>, key: &[V]) -> Res<V> {
        Ok(self.find(key)?.0)
    }
    fn find(self: &Rc<Self>, key: &[V]) -> Res<(V, Vec<V>)> {
        let (mut at, mut real) = (self.values.clone(), self.path.clone());
        for k in key {
            if let (V::List(xs), Some(i)) = (&at, k.num()) {
                if 1.0 <= i && i <= xs.len() as f64 {
                    real.push(V::Int(i as i64));
                    at = xs[i as usize - 1].clone();
                    continue;
                }
            }
            if let (V::List(xs), V::Str(k)) = (&at, k) {
                let rows: Option<Vec<&Rc<Map<V>>>> = xs.iter().map(|x| if let V::Dict(m) = x { Some(m) } else { None }).collect();
                if let Some(rows) = rows.filter(|r| !r.is_empty()) {
                    let made: Map<V> = if rows.iter().all(|r| r.has(k)) {
                        [(k.clone(), V::List(rows.iter().map(|r| r.get(k).unwrap().clone()).collect()))].into_iter().collect()
                    } else {
                        rows.iter().map(|r| (r.values().next().map_or(String::new(), V::text), V::Dict((*r).clone()))).collect()
                    };
                    at = V::Dict(Rc::new(made));
                }
            }
            let none = Rc::new(Map::new());
            let names = if let V::Dict(m) = &at { m } else { &none };
            let want = k.text();
            let low = want.to_lowercase();
            let mut hit = names.keys().find(|x| **x == want).or_else(|| names.keys().rev().find(|x| x.to_lowercase() == low)).cloned();
            if hit.is_none() && names.has("") {
                hit = Some(String::new());
            }
            if hit.is_none() {
                // "speed" for "speed (m/s)"
                let same: Vec<&String> = names.keys().filter(|x| head(x).to_lowercase() == low).collect();
                if same.len() == 1 {
                    hit = Some(same[0].clone());
                }
            }
            let Some(hit) = hit else {
                let list: Vec<&str> = names.keys().take(12).map(|x| x.as_str()).collect();
                let more = if list.is_empty() { String::new() } else { format!(" (it reported {})", list.join(", ")) };
                return wrong(format!("{} did not report \"{want}\"{more}", self.name));
            };
            let next = names.get(&hit).unwrap().clone();
            at = next;
            real.push(V::Str(hit));
        }
        let more = match &at {
            V::Dict(_) => true,
            V::List(xs) => xs.iter().any(|x| matches!(x, V::Dict(_))),
            _ => false,
        };
        if more {
            let name = format!("{}[{}]", self.name, key.iter().map(V::repr).collect::<Vec<_>>().join(", "));
            at = V::Out(Rc::new(Output { name, values: at, root: Some(self.root.clone().unwrap_or(self.clone())), path: real.clone(), log: None }));
        } else if let Some(log) = &self.root().log {
            log.borrow_mut().push(real.iter().map(|x| Some(x.text())).collect());
        }
        Ok((at, real))
    }
}

pub fn convert(x: f64, a: &Unit, b: &Unit) -> f64 {
    if a.same(b) {
        x
    } else if a.zero != 0.0 || b.zero != 0.0 {
        (x * a.factor + a.zero) / b.factor - b.zero / b.factor
    } else {
        x * (a.factor / b.factor)
    }
}

/// Every number of the table that differs from the program's, at the precision it is printed with.
pub fn mismatches(table: &Table, other: &V, units: &Units, said: Declared) -> Res<Vec<String>> {
    let (get, measured, name): (Box<dyn Fn(&[V]) -> Res<V>>, Box<dyn Fn(&[V]) -> Res<V>>, &str) = match other {
        V::Table(t) => (Box::new(|k| t.get(k)), Box::new(|k| t.measured(k, units, said)), &t.name),
        V::Out(o) => (Box::new(|k| o.get(k)), Box::new(|k| o.measured(k, units, said)), &o.name),
        _ => return Ok(vec![]),
    };
    let mut out = vec![];
    if table.cells.is_empty() || table.cells[0].is_empty() {
        return wrong(format!("{} has no tabular to read", table.name));
    }
    let top = &table.cells[0];
    let text = |x: &str| V::Str(x.into());
    for (r, row) in table.cells.iter().enumerate().skip(1) {
        for (c, cell) in row.iter().enumerate().skip(1) {
            let got = number(cell);
            if !matches!(got, V::Printed(..)) || c >= top.len() {
                continue;
            }
            let (mut want, mut key) = (V::Nil, vec![]);
            // "Reaction time (ms)" may be reported as "Reaction time"
            for (a, b) in [(&row[0], &top[c]), (&top[c], &row[0])] {
                for k in [vec![text(a), text(b)], vec![text(&head(a)), text(&head(b))]] {
                    if matches!(want, V::Nil) {
                        match get(&k) {
                            Ok(v) => (want, key) = (v, k),
                            Err(e @ Stuck::Python(_)) => return Err(e),
                            Err(_) => {}
                        }
                    }
                }
            }
            if let V::Str(s) = &want {
                want = number(s);
            }
            if matches!(want, V::Nil) && top.len() == 2 {
                let k = vec![text(&row[0])];
                if let Ok(v) = get(&k) {
                    (want, key) = (v, k);
                }
            }
            let Some(mut value) = want.num() else {
                return wrong(format!("{name} did not report a number for {}, {}", row[0], top[c]));
            };
            let mut tail = String::new();
            if let Some(mine) = table.unit(r, c, units, said) {
                if let V::Q(q) = measured(&key)? {
                    if let Some(theirs) = q.known() {
                        if !mine.like(theirs) {
                            return Err(Stuck::Unit(crate::units::Problem { msg: format!("{}, {}: the table is in {mine}, but {name} reports {theirs}", row[0], top[c]), hint: String::new() }));
                        }
                        if !mine.same(theirs) {
                            value = convert(value, theirs, &mine);
                            want = V::Float(value);
                            tail = format!(" {mine}");
                        }
                    }
                }
            }
            if !equal(&got, &want)? {
                out.push(format!("{}, {}: the table says {cell}, {name} says {}{tail}", row[0], top[c], general(value)));
            }
        }
    }
    Ok(out)
}
