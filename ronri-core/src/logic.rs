//! Statements joined by and, or, not, xor, nor, nand and <=>.
//!
//!     E1, C1 or C2 -> K            a formula can stand wherever a statement can
//!     P1 => not H1                 and can be concluded
//!     C1 <=> C2                    on a line of its own it is declared to hold
//!     exclusive(H1, H2, H3)        at most one of them holds
//!     one_of(H1, H2, H3)           exactly one of them holds
//!
//! A formula is an object of the paper like any other: it has a strength and carries assumptions. What follows from it is
//! spelled out as ordinary inferences (`expand`), so that the checker needs to know nothing about connectives:
//!
//!     gate           C1 gives  C1 or C2
//!     elimination    C1 or C2, and not C1, give  C2
//!     exclusion      exclusive(C1, C2) and C1 give  not C2
//!     equivalence    C1 <=> C2 and C1 give  C2
//!     refutation     H, A => P  and not P give  not H, as far as A holds (only for strict arrows)
//!     cases          C1 or C2, where K follows from either, gives  K
use crate::define::together;
use crate::map::Map;
use crate::model::{Node, Paper, Rule, STRICT};
use crate::re;
use crate::text::*;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    Atom(String),
    /// not, and, or, iff, one, most
    Op(&'static str, Vec<Form>),
}
use Form::{Atom, Op};

/// Why a formula cannot be read.
#[derive(Clone, Debug)]
pub struct Wrong(pub String);

pub const CONNECTIVES: &[&str] = &["and", "or", "not", "xor", "nor", "nand", "iff"];
const MANY: usize = 24; // ways to reach a statement from one case

/// The opposite, with not only in front of single statements (De Morgan).
pub fn neg(f: &Form) -> Result<Form, Wrong> {
    let Op(op, parts) = f else {
        return Ok(Op("not", vec![f.clone()]));
    };
    match *op {
        "not" => Ok(parts[0].clone()),
        "and" | "or" => Ok(join(if *op == "and" { "or" } else { "and" }, parts.iter().map(neg).collect::<Result<_, _>>()?)),
        "iff" => Ok(Op("one", parts.clone())),
        "one" if parts.len() == 2 => Ok(Op("iff", parts.clone())),
        _ if parts.len() == 2 => Ok(join("and", parts.clone())),
        _ => Err(Wrong(format!("the opposite of {} has no simple form; write out what you mean with and, or, not", show(f)))),
    }
}

pub fn join(op: &'static str, parts: Vec<Form>) -> Form {
    let (mut out, mut seen) = (vec![], HashSet::new());
    for x in parts {
        let inner = match x {
            Op(o, xs) if o == op => xs,
            x => vec![x],
        };
        for y in inner {
            if seen.insert(key(&y)) {
                out.push(y);
            }
        }
    }
    if out.len() == 1 {
        out.pop().unwrap()
    } else {
        Op(op, out)
    }
}

/// The same for formulas that differ only in order.
pub fn key(f: &Form) -> String {
    match f {
        Atom(a) => a.clone(),
        Op(op, xs) => {
            let mut ks: Vec<String> = xs.iter().map(key).collect();
            ks.sort();
            format!("{op}({})", ks.join(","))
        }
    }
}

pub fn show(f: &Form) -> String {
    let Op(op, parts) = f else {
        let Atom(a) = f else { unreachable!() };
        return a.clone();
    };
    let inside = |x: &Form| match x {
        Op(o, xs) if !(*o == "not" || (*o == "one" || *o == "most") && xs.len() > 2) => format!("({})", show(x)),
        _ => show(x),
    };
    let all = |sep: &str| parts.iter().map(inside).collect::<Vec<_>>().join(sep);
    match *op {
        "not" => format!("not {}", inside(&parts[0])),
        "one" if parts.len() <= 2 => all(" xor "),
        "one" | "most" => format!("{}({})", if *op == "most" { "exclusive" } else { "one_of" }, parts.iter().map(show).collect::<Vec<_>>().join(", ")),
        "and" => all(" and "),
        "or" => all(" or "),
        _ => all(" <=> "),
    }
}

pub fn atoms(f: &Form) -> Vec<String> {
    match f {
        Atom(a) => vec![a.clone()],
        Op(_, xs) => once(xs.iter().flat_map(atoms)),
    }
}

struct Read {
    t: Vec<String>,
    i: usize,
}
impl Read {
    fn take(&mut self) -> String {
        self.i += 1;
        self.t[self.i - 1].clone()
    }
    fn need(&mut self, want: &str) -> Result<(), Wrong> {
        let got = self.take();
        if got == want {
            return Ok(());
        }
        Err(Wrong(format!("\"{want}\" is missing{}", if got.is_empty() { String::new() } else { format!(" before \"{got}\"") })))
    }
    fn level(&mut self, k: usize) -> Result<Form, Wrong> {
        const LEVELS: &[&[&str]] = &[&["<=>", "iff"], &["xor"], &["or", "nor"], &["and", "nand"]]; // loosest first
        if k == LEVELS.len() {
            return self.single();
        }
        let (mut parts, mut ops) = (vec![self.level(k + 1)?], vec![]);
        while LEVELS[k].contains(&self.t[self.i].as_str()) {
            ops.push(self.take());
            parts.push(self.level(k + 1)?);
        }
        let Some(op) = ops.first() else {
            return Ok(parts.pop().unwrap());
        };
        if let Some(other) = ops.iter().find(|o| *o != op) {
            return Err(Wrong(format!("{op} and {other} are mixed here; add parentheses")));
        }
        match op.as_str() {
            "xor" if parts.len() > 2 => Err(Wrong(format!("a chain of xor is true for any odd number; for exactly one write one_of({})", parts.iter().map(show).collect::<Vec<_>>().join(", ")))),
            "xor" => distinct("one", parts),
            "nand" if parts.len() > 2 => Err(Wrong("nand joins two statements; add parentheses".into())),
            "and" => Ok(join("and", parts)),
            "or" => Ok(join("or", parts)),
            "nand" => neg(&join("and", parts)),
            "nor" => neg(&join("or", parts)),
            _ => pairs(parts),
        }
    }
    fn single(&mut self) -> Result<Form, Wrong> {
        let t = self.take();
        if t == "not" {
            return neg(&self.single()?);
        }
        if t == "(" {
            let f = self.level(0)?;
            self.need(")")?;
            return Ok(f);
        }
        let call = match t.as_str() {
            "one_of" => "one",
            "exclusive" => "most",
            "equivalent" => "iff",
            _ => "",
        };
        if !call.is_empty() && self.t[self.i] == "(" {
            self.i += 1;
            let mut parts = vec![self.level(0)?];
            while self.t[self.i] == "," {
                self.i += 1;
                parts.push(self.level(0)?);
            }
            self.need(")")?;
            return if call == "iff" { pairs(parts) } else { distinct(call, parts) };
        }
        if CONNECTIVES.contains(&t.as_str()) || !t.starts_with(|c| is_word(c) && !is_digit(c)) {
            return Err(Wrong(if t.is_empty() { "a statement is missing at the end".into() } else { format!("a statement is missing before \"{t}\"") }));
        }
        Ok(Atom(t))
    }
}
fn distinct(op: &'static str, parts: Vec<Form>) -> Result<Form, Wrong> {
    if parts.iter().map(key).collect::<HashSet<_>>().len() < parts.len() {
        return Err(Wrong("the same statement stands here twice".into()));
    }
    if parts.len() < 2 {
        return Err(Wrong("this needs at least two statements".into()));
    }
    Ok(Op(op, parts))
}
fn pairs(parts: Vec<Form>) -> Result<Form, Wrong> {
    distinct("iff", parts.clone())?;
    Ok(join("and", parts.windows(2).map(|w| Op("iff", w.to_vec())).collect()))
}

pub fn read(text: &str) -> Result<Form, Wrong> {
    let t = ch(rstrip(text));
    let (mut tokens, mut at) = (vec![], 0);
    while at < t.len() {
        let Some(m) = re!(r"\s*(<=>|[(),]|[^\W\d](?:[\w:.\-]*\w)?)").at(&t, at) else {
            return Err(Wrong(format!("cannot read \"{}\"", strip(&st(&t[at..])))));
        };
        tokens.push(m.s(1));
        at = m.end();
    }
    tokens.push(String::new());
    let mut r = Read { t: tokens, i: 0 };
    let f = r.level(0)?;
    if !r.t[r.i].is_empty() {
        return Err(Wrong(format!("\"{}\" is unexpected here", r.t[r.i])));
    }
    Ok(f)
}

pub fn is_formula(text: &str) -> bool {
    re!(r"<=>|(?<![\w:.\-])(?:and|or|not|xor|nor|nand|iff)(?![\w:.\-])|(?<![\w:.\-])(?:one_of|exclusive|equivalent)\s*\(|^\(").is(text)
}

/// In words, for explanations.
fn meaning(f: &Form, short: &dyn Fn(&str) -> String) -> String {
    let Op(op, parts) = f else { return String::new() };
    if let ("not", Atom(a)) = (*op, &parts[0]) {
        return format!("not: {}", short(a));
    }
    let each = parts.iter().map(show).collect::<Vec<_>>().join(", ");
    let denied: Vec<String> = parts.iter().filter_map(|x| if let Op("not", y) = x { Some(show(&y[0])) } else { None }).collect();
    match *op {
        "and" if denied.len() == parts.len() => format!("none of {} holds", denied.join(", ")),
        "and" => format!("{each} all hold"),
        "or" => format!("at least one of {each} holds"),
        "one" => format!("exactly one of {each} holds"),
        "most" => format!("at most one of {each} holds"),
        "iff" => format!("{each} hold together or not at all"),
        _ => format!("not: {each}"),
    }
}

/// Does it hold, if these atoms do?
fn value(f: &Form, v: &HashMap<&str, bool>) -> bool {
    let Op(op, xs) = f else {
        let Atom(a) = f else { unreachable!() };
        return v[a.as_str()];
    };
    let mut xs = xs.iter().map(|x| value(x, v));
    match *op {
        "not" => !xs.next().unwrap(),
        "and" => xs.all(|x| x),
        "or" => xs.any(|x| x),
        "iff" => xs.next() == xs.next(),
        "one" => xs.filter(|x| *x).count() == 1,
        _ => xs.filter(|x| *x).count() <= 1,
    }
}
/// Can they all hold at once? Decided by trying, one connected group at a time; groups too large to try count as possible.
pub fn possible(forms: &[&Form]) -> bool {
    let mut todo: Vec<(&Form, BTreeSet<String>)> = forms.iter().map(|f| (*f, atoms(f).into_iter().collect())).collect();
    while !todo.is_empty() {
        let (f, mut names) = todo.remove(0);
        let mut group = vec![f];
        while let Some(k) = todo.iter().position(|x| !x.1.is_disjoint(&names)) {
            let (f, more) = todo.remove(k);
            group.push(f);
            names.extend(more);
        }
        let holds = |bits: u32| {
            let v = names.iter().enumerate().map(|(i, x)| (x.as_str(), bits >> i & 1 > 0)).collect();
            group.iter().all(|f| value(f, &v))
        };
        if names.len() <= 14 && !(0..1 << names.len()).any(holds) {
            return false;
        }
    }
    true
}

// ---- what follows from the formulas of a paper ----
/// The names of the formulas. Formulas that differ only in order are one object.
pub struct Names(HashMap<String, String>);

impl Names {
    pub fn new(forms: &Map<Form>) -> Names {
        Names(forms.iter().map(|(i, f)| (key(f), i.clone())).collect())
    }
    pub fn add(&mut self, forms: &mut Map<Form>, f: &Form) -> String {
        if let Atom(a) = f {
            return a.clone();
        }
        self.0
            .entry(key(f))
            .or_insert_with(|| {
                forms.set(show(f), f.clone());
                show(f)
            })
            .clone()
    }
}
/// The formulas and everything inside them that is a formula too.
fn parts<'a>(forms: impl Iterator<Item = &'a Form>) -> Vec<Form> {
    let (mut todo, mut seen, mut out): (VecDeque<&Form>, _, _) = (forms.collect(), HashSet::new(), vec![]);
    while let Some(f) = todo.pop_front() {
        if let Op(_, xs) = f {
            if seen.insert(key(f)) {
                out.push(f.clone());
                todo.extend(xs);
            }
        }
    }
    out
}

/// The names of the opposites, as far as the paper has any use for them.
pub struct Opposites(HashMap<String, String>);
impl Opposites {
    pub fn new(forms: &Map<Form>) -> Opposites {
        let mut m = HashMap::new();
        for (i, f) in forms.iter() {
            m.entry(key(f)).or_insert_with(|| i.clone());
        }
        Opposites(m)
    }
    pub fn of(&self, forms: &Map<Form>, name: &str) -> Option<String> {
        let own = Atom(name.into());
        match neg(forms.get(name).unwrap_or(&own)).ok()? {
            Atom(a) => Some(a),
            g => self.0.get(&key(&g)).cloned(),
        }
    }
}

/// Adds an object for every formula, for its parts and for their opposites, and the inferences that hold by their meaning.
pub fn expand(paper: &mut Paper) {
    let none = vec![];
    let excluded: Vec<(String, String, usize)> =
        paper.nodes.values().flat_map(|n| n.attrs.get("negates").unwrap_or(&none).iter().filter(|x| paper.nodes.has(x)).map(|x| (n.id.clone(), x.clone(), n.line))).collect();
    let guesses: Vec<String> = paper.nodes.values().filter(|n| n.kind == "hypothesis").map(|n| n.id.clone()).collect();
    if paper.formulas.is_empty() && guesses.is_empty() {
        return;
    }
    let mut names = Names::new(&paper.formulas);
    let mut first: HashMap<String, usize> = HashMap::new();
    for r in &paper.rules {
        for x in r.premises.iter().chain([&r.target]) {
            if paper.formulas.has(x) {
                first.entry(x.clone()).or_insert(r.line);
            }
        }
    }
    let forms = &mut paper.formulas;
    for f in parts(forms.values()) {
        names.add(forms, &f);
        if let Op(_, xs) = &f {
            for x in xs {
                names.add(forms, x);
            }
        }
    }
    for name in forms.keys().cloned().chain(guesses).collect::<Vec<_>>() {
        let own = Atom(name.clone());
        if let Ok(g) = neg(forms.get(&name).unwrap_or(&own)) {
            for x in parts([&g].into_iter()) {
                names.add(forms, &x);
            }
        }
    }
    let forms = &paper.formulas;
    let within: HashMap<&String, HashSet<String>> = forms.iter().map(|(k, f)| (k, atoms(f).into_iter().collect())).collect();
    let line = |name: &str| -> usize {
        match first.get(name) {
            Some(&l) if l > 0 => l,
            _ => forms.keys().find(|k| first.contains_key(*k) && within.get(&name.to_string()).is_some_and(|a| !a.is_disjoint(&within[k]))).map_or(0, |k| first[k]),
        }
    };
    let opposites = Opposites::new(forms);
    let no = |i: &str| opposites.of(forms, i);
    let mut new: Vec<Rule> = vec![];
    let mut follow = |premises: Vec<Option<String>>, target: Option<String>, via: &str, at: usize, strength: i64, when: String| {
        let (Some(target), Some(premises)) = (target, premises.into_iter().collect::<Option<Vec<_>>>()) else {
            return;
        };
        if !premises.contains(&target) {
            new.push(Rule { premises: once(premises), target, strength, line: at, via: Some(via.into()), when, fixed: true, made: true, ..Rule::default() });
        }
    };
    let plain = String::new;
    for (name, f) in forms.iter() {
        let Op(op, xs) = f else { continue };
        let (op, at, me) = (*op, line(name), Some(name.clone()));
        let ps: Vec<Option<String>> = xs.iter().map(|x| Some(names.find(x))).collect();
        let ns: Vec<Option<String>> = ps.iter().map(|p| no(p.as_ref().unwrap())).collect();
        let rest = |xs: &[Option<String>], i: usize| xs.iter().enumerate().filter(|x| x.0 != i).map(|x| x.1.clone()).collect::<Vec<_>>();
        let with = |a: &Option<String>, mut xs: Vec<Option<String>>| {
            xs.insert(0, a.clone());
            xs
        };
        if op == "and" {
            follow(ps.clone(), me.clone(), "gate", at, STRICT, plain());
            for p in &ps {
                follow(vec![me.clone()], p.clone(), "part", at, STRICT, plain());
            }
        }
        for (i, p) in ps.iter().enumerate() {
            if op == "or" {
                follow(vec![p.clone()], me.clone(), "gate", at, STRICT, plain());
            }
            if op == "or" || op == "one" {
                follow(with(&me, rest(&ns, i)), p.clone(), "elimination", at, STRICT, plain());
            }
            if op == "one" {
                follow(with(p, rest(&ns, i)), me.clone(), "gate", at, STRICT, plain());
            }
            if op == "most" {
                follow(rest(&ns, i), me.clone(), "gate", at, STRICT, plain());
            }
            if op == "one" || op == "most" {
                for other in rest(&ns, i) {
                    follow(vec![me.clone(), p.clone()], other, "exclusion", at, STRICT, plain());
                }
            }
        }
        if op == "iff" {
            let (a, b, na, nb) = (&ps[0], &ps[1], &ns[0], &ns[1]);
            follow(vec![a.clone(), b.clone()], me.clone(), "gate", at, STRICT, plain());
            follow(vec![na.clone(), nb.clone()], me.clone(), "gate", at, STRICT, plain());
            for (x, y) in [(a, b), (b, a), (na, nb), (nb, na)] {
                follow(vec![me.clone(), x.clone()], y.clone(), "equivalence", at, STRICT, plain());
            }
        }
    }
    for (a, b, at) in excluded {
        follow(vec![Some(a.clone())], no(&b), "exclusion", at, STRICT, plain());
        follow(vec![Some(b)], no(&a), "exclusion", at, STRICT, plain());
    }
    for r in paper.rules.iter().filter(|r| !r.hole && r.strength == STRICT && r.discharge.is_empty() && !r.fixed) {
        for (i, p) in r.premises.iter().enumerate() {
            if forms.has(p) || paper.nodes.get(p).is_some_and(|n| matches!(n.kind.as_str(), "hypothesis" | "claim" | "conclusion" | "assume")) {
                let mut ps = vec![no(&r.target)];
                ps.extend(r.premises.iter().enumerate().filter(|x| x.0 != i).map(|x| Some(x.1.clone())));
                follow(ps, no(p), "refutation", r.line, STRICT, r.when.clone());
            }
        }
    }
    let gates: Vec<Rule> = new.iter().filter(|r| r.via.as_deref() == Some("gate")).cloned().collect();
    let all: Vec<&Rule> = paper.rules.iter().filter(|r| !r.hole).chain(&gates).collect();
    let mut cases: Vec<Rule> = vec![];
    for (name, f) in forms.iter() {
        let Op("or" | "one", xs) = f else { continue };
        let ways: Vec<Map<Vec<Way>>> = xs.iter().map(|x| reached(&names.find(x), &all)).collect();
        for target in ways[0].keys() {
            if forms.has(target) || !ways.iter().all(|w| w.has(target)) || xs.contains(&Atom(target.clone())) {
                continue;
            }
            let lists: Vec<&[Way]> = ways.iter().map(|w| w.get(target).unwrap().as_slice()).collect();
            mixes(&lists, MANY, |mix| {
                let sides: BTreeSet<&String> = mix.iter().flat_map(|m| &m.1).collect();
                if sides.contains(name) || sides.contains(target) {
                    return;
                }
                let whens: BTreeSet<String> = mix.iter().flat_map(|m| m.2.iter().cloned()).collect();
                let whens: Vec<String> = whens.into_iter().collect();
                let mut premises = vec![name.clone()];
                premises.extend(sides.into_iter().cloned());
                let when = if whens.is_empty() { plain() } else { together(&whens) };
                let strength = mix.iter().map(|m| m.0).min().unwrap();
                cases.push(Rule { premises, target: target.clone(), strength, line: line(name), via: Some("cases".into()), when, fixed: true, made: true, ..Rule::default() });
            });
        }
    }
    let texts: Vec<(String, String, usize)> = {
        let short = |i: &str| paper.nodes.get(i).map_or(i.to_string(), |n| n.text.clone());
        forms.iter().map(|(name, f)| (name.clone(), meaning(f, &short), line(name))).collect()
    };
    for (name, text, line) in texts {
        paper.nodes.set(name.clone(), Node { id: name, kind: "formula".into(), text, line, ..Node::default() });
    }
    paper.rules.extend(new);
    paper.rules.extend(cases);
}

impl Names {
    fn find(&self, f: &Form) -> String {
        match f {
            Atom(a) => a.clone(),
            _ => self.0[&key(f)].clone(),
        }
    }
}

/// Strength, what else is needed, conditions.
pub type Way = (i64, BTreeSet<String>, BTreeSet<String>);

/// Every choice of one entry from each list, the last list turning fastest, but no more than `most`.
fn mixes<T>(lists: &[&[T]], most: usize, mut f: impl FnMut(&[&T])) {
    if lists.iter().any(|l| l.is_empty()) {
        return;
    }
    let mut at = vec![0; lists.len()];
    for _ in 0..most {
        f(&lists.iter().zip(&at).map(|(l, &i)| &l[i]).collect::<Vec<_>>());
        let Some(k) = (0..lists.len()).rev().find(|&k| at[k] + 1 < lists[k].len()) else {
            return;
        };
        at[k] += 1;
        at[k + 1..].fill(0);
    }
}

/// What follows if start holds, and what else each way there needs.
pub fn reached(start: &str, rules: &[&Rule]) -> Map<Vec<Way>> {
    let mut ways: Map<Vec<Way>> = Map::new();
    ways.set(start, vec![(STRICT, BTreeSet::new(), BTreeSet::new())]);
    let mut changed = true;
    while changed {
        changed = false;
        for r in rules {
            if !r.discharge.is_empty() || r.target == start || !r.premises.iter().any(|p| ways.has(p)) {
                continue;
            }
            let lists: Vec<Vec<Way>> = r
                .premises
                .iter()
                .map(|p| {
                    let mut l = vec![(STRICT, BTreeSet::from([p.clone()]), BTreeSet::new())];
                    l.extend(ways.get(p).into_iter().flatten().cloned());
                    l
                })
                .collect();
            mixes(&lists.iter().map(|l| l.as_slice()).collect::<Vec<_>>(), 256, |mix| {
                let sides: BTreeSet<String> = mix.iter().flat_map(|m| m.1.iter().cloned()).collect();
                if r.premises.iter().all(|p| sides.contains(p)) || sides.contains(&r.target) {
                    return; // start is not used
                }
                let mut whens: BTreeSet<String> = mix.iter().flat_map(|m| m.2.iter().cloned()).collect();
                if !r.when.is_empty() {
                    whens.insert(r.when.clone());
                }
                let way = (mix.iter().map(|m| m.0).min().unwrap_or(r.strength).min(r.strength), sides, whens);
                let have = ways.keep(&r.target, vec![]);
                if have.len() < MANY && !have.iter().any(|w| w.0 >= way.0 && w.1.is_subset(&way.1)) {
                    have.retain(|w| !(way.0 >= w.0 && way.1.is_subset(&w.1)));
                    have.push(way);
                    changed = true;
                }
            });
        }
    }
    ways.retain(|k, v| k != start && !v.is_empty());
    ways
}
