//! The formulas of the text: is every symbol explained, and do both sides have the same unit?
//!
//!     unit $v$: m/s          in a logic block says what a symbol is measured in
//!     unit $k$, $b$: kg/s
//!
//! LaTeX says how a formula looks, not what it means, so reading one is partly guessing. Where a reading is ambiguous, as in
//! a/bc or x(t + s), every reading is tried and one that fits is enough. A formula that cannot be read is left alone.
use crate::map::Map;
use crate::parser::canon;
use crate::re;
use crate::re::Re;
use crate::tex::group;
use crate::text::*;
use crate::units::{Dims, Frac, Unit, Units};
use std::collections::{BTreeSet, HashSet};
use std::sync::OnceLock;

const GREEK: &str = " alpha beta gamma delta epsilon varepsilon zeta eta theta vartheta iota kappa lambda mu nu xi rho varrho sigma varsigma tau upsilon phi varphi chi psi omega Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega ell hbar imath jmath Re Im wp ";
const FN: &str = " sin cos tan cot sec csc sinh cosh tanh coth arcsin arccos arctan exp log ln lg erf erfc sgn sign sinc ";
const SAME: &str = " min max inf sup lim liminf limsup argmin argmax Re Im ";
const ACCENT: &str = " hat bar vec tilde overline widehat widetilde mathbf boldsymbol bm mathcal mathbb mathit mathsf mathfrak mathscr check breve underline acute grave ";
const ROMAN: &str = " mathrm text textrm textnormal rm operatorname mbox textit ";
const EQUAL: &str = " = \\approx \\simeq \\equiv \\cong \\le \\leq \\leqslant \\ge \\geq \\geqslant < > \\lt \\gt \\ll \\gg \\ne \\neq \\lesssim \\gtrsim \\coloneqq \\triangleq \\doteq ";
const LOOSE: &str = " \\propto \\sim \\to \\rightarrow \\Rightarrow \\Leftrightarrow \\iff \\implies \\in \\notin \\mapsto \\subset \\subseteq \\longrightarrow \\leftarrow \\leftrightarrow : \\mid \\perp \\parallel \\forall \\exists \\land \\lor ";
const SPACE: &str = " \\, \\; \\: \\! \\> ~ \\displaystyle \\textstyle \\nonumber \\notag \\limits \\nolimits \\hfill \\big \\Big \\bigg \\Bigg \\bigl \\bigr \\Bigl \\Bigr \\biggl \\biggr \\left \\right \\middle \\mathstrut \\allowdisplaybreaks ";
const OPEN: &[(&str, &str)] = &[
    ("(", ")"),
    ("[", "]"),
    ("\\{", "\\}"),
    ("\\lbrace", "\\rbrace"),
    ("\\langle", "\\rangle"),
    ("\\lfloor", "\\rfloor"),
    ("\\lceil", "\\rceil"),
    ("\\lvert", "\\rvert"),
    ("\\lVert", "\\rVert"),
];
const PLUS: &str = " + - − \\pm \\mp ";
const TIMES: &str = " \\cdot \\times * \\ast ";
const CONSTANT: &[&str] = &["\\pi", "\\infty", "e", "i", "\\hbar", "k_B", "k_{B}", "\\mathrm{e}", "\\mathrm{i}", "\\emptyset"];
const DEEP: usize = 150;

/// Is the word in a list of words between spaces?
fn among(list: &str, x: &str) -> bool {
    !x.is_empty() && !x.contains(' ') && list.match_indices(x).any(|(i, _)| list.as_bytes()[i - 1] == b' ' && list.as_bytes()[i + x.len()] == b' ')
}
fn opens(t: &str) -> bool {
    OPEN.iter().any(|x| x.0 == t)
}
fn shuts(t: &str) -> bool {
    t == "}" || OPEN.iter().any(|x| x.1 == t)
}
fn named(list: &str, t: &str) -> bool {
    t.strip_prefix('\\').is_some_and(|w| among(list, w))
}
fn roman(t: &str) -> bool {
    named(ROMAN, t)
}
/// One letter, of any script.
fn letter(t: &str) -> bool {
    let mut cs = t.chars();
    matches!((cs.next(), cs.next()), (Some(c), None) if is_word(c) && !is_digit(c) && c != '_')
}

/// An exact number. What does not fit is held to be some large number.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rat {
    n: i128,
    d: i128,
}
impl Rat {
    fn new(n: i128, d: i128) -> Rat {
        let (mut a, mut b) = (n.unsigned_abs(), d.unsigned_abs());
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let g = (a.max(1) as i128) * d.signum();
        Rat { n: n / g, d: d / g }
    }
    fn read(t: &str) -> Rat {
        let t = nfkc(t);
        let (a, b) = t.split_once('.').unwrap_or((&t, ""));
        let big = Rat { n: i64::MAX as i128, d: 1 };
        if a.len() + b.len() > 30 {
            return big;
        }
        format!("0{a}{b}").parse().map_or(big, |n| Rat::new(n, 10i128.pow(b.len() as u32)))
    }
    fn over(self, o: Rat) -> Option<Rat> {
        if o.n == 0 {
            return None;
        }
        let big = Rat { n: i64::MAX as i128, d: 1 };
        Some(match (self.n.checked_mul(o.d), self.d.checked_mul(o.n)) {
            (Some(n), Some(d)) => Rat::new(n, d),
            _ => big,
        })
    }
    fn neg(self) -> Rat {
        Rat { n: -self.n, d: self.d }
    }
    fn power(self, k: i128) -> Rat {
        let one = Rat { n: 1, d: 1 };
        let base = if k < 0 { one.over(self).unwrap_or(one) } else { self };
        let inverse = |r: Rat| Rat { n: r.d * r.n.signum(), d: r.n.abs() };
        (0..k.abs()).fold(one, |a, _| a.over(inverse(base)).unwrap_or(a))
    }
    fn frac(self) -> Option<Frac> {
        Some(Frac::new(i64::try_from(self.n).ok()? as i128, i64::try_from(self.d).ok()? as i128))
    }
}

/// Why a formula cannot be read.
struct Unread(String);
type Res<T> = Result<T, Unread>;
fn unread<T>(t: &str, or: &str) -> Res<T> {
    Err(Unread(if t.is_empty() { or.into() } else { t.into() }))
}
struct Clash {
    msg: String,
    at: usize,
}

#[derive(Clone, Debug)]
struct T {
    text: String,
    at: usize,
    end: usize,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Num,
    Sym,
    Unit,
    Mul,
    /// true for a/bc, which can be read in two ways
    Div(bool),
    Add,
    Pow,
    Fn,
    Same,
    /// how often it is derived with respect to time
    Dot(i64),
    D,
    Any,
    Call,
}
/// A part of a formula.
#[derive(Clone, Debug)]
struct X {
    kind: Kind,
    at: usize,
    end: usize,
    name: String,
    kids: Vec<X>,
    value: Option<Rat>,
}
fn x(kind: Kind, at: usize, end: usize, kids: Vec<X>) -> X {
    X { kind, at, end, name: String::new(), kids, value: None }
}
impl X {
    fn name(mut self, name: impl Into<String>) -> X {
        self.name = name.into();
        self
    }
    fn value(mut self, v: Option<Rat>) -> X {
        self.value = v;
        self
    }
    /// This part and all the parts in it, the outer ones first.
    fn walk<'a>(&'a self, out: &mut Vec<&'a X>) {
        out.push(self);
        self.kids.iter().for_each(|k| k.walk(out));
    }
    fn symbols(&self) -> Vec<&X> {
        let mut all = vec![];
        self.walk(&mut all);
        all.retain(|y| y.kind == Kind::Sym);
        all
    }
    fn number(&self) -> Option<Rat> {
        match self.kind {
            Kind::Num => self.value,
            Kind::Div(false) => self.kids[0].number()?.over(self.kids[1].number()?),
            Kind::Same => self.kids[0].number(),
            Kind::Mul if self.kids.len() == 1 => self.kids[0].number().map(Rat::neg),
            _ => None,
        }
    }
}
/// a = b < c is [("", a), ("=", b), ("<", c)].
type Chain = Vec<(String, Option<X>)>;

fn find(text: &[char], c: char, from: usize, end: usize) -> Option<usize> {
    (from..end.min(text.len())).find(|&i| text[i] == c)
}
fn tokens(text: &[char], start: usize, end: usize) -> Res<Vec<T>> {
    let (mut out, mut k) = (vec![], start);
    let shut = |at: Option<usize>| at.and_then(|a| group(text, a, '{', '}')).ok_or(Unread("an open brace".into()));
    while k < end {
        let within = &text[..end];
        let m = re!(r"\\[a-zA-Z]+\*?|\\\\(?:\s*\[[^\]]*\])?|\\[\s\S]|\d+(?:\.\d+)?|\.\d+|\s+|[\s\S]").at(within, k).unwrap();
        let t = m.s(0);
        k = m.end();
        match t.as_str() {
            "\\label" | "\\tag" | "\\tag*" | "\\ref" | "\\eqref" | "\\cite" | "\\vspace" | "\\hspace" | "\\phantom" | "\\hphantom" | "\\color" => {
                if let Some(at) = find(text, '{', k, end) {
                    k = shut(Some(at))?;
                }
            }
            "\\val" => {
                let b = find(text, '{', shut(find(text, '{', k, text.len()))?, text.len());
                k = shut(b)?;
                out.extend(tokens(text, b.unwrap() + 1, k - 1)?);
            }
            "\\begin" | "\\end" => match re!(r"\s*\{(aligned|split|gathered|alignedat)\}(?:\s*\{\d+\})?").at(within, k) {
                Some(m) => k = m.end(),
                None => {
                    let name = re!(r"\s*\{?\w*\}?").at(within, k).map_or(String::new(), |m| m.s(0));
                    return unread(name.trim_matches([' ', '{', '}']), "this");
                }
            },
            _ if t.starts_with("\\\\") => out.push(T { text: "\\\\".into(), at: m.start(), end: k }),
            _ if t.chars().all(is_space) || t == "\\ " || among(SPACE, &t) => {}
            _ => out.push(T { text: t, at: m.start(), end: k }),
        }
    }
    Ok(out)
}

/// Lines of an align, with the ones that only go on joined to the line before.
fn rows(ts: Vec<T>) -> Vec<Vec<T>> {
    let (mut out, mut marks): (Vec<Vec<T>>, usize) = (vec![vec![]], 0);
    for t in ts {
        let row = out.last_mut().unwrap();
        if t.text == "\\\\" {
            out.push(vec![]);
            marks = 0;
        } else if t.text == "&" {
            // every second one begins another formula, except in  a &=& b
            marks += 1;
            if marks % 2 == 0 && row.last().is_some_and(|l| !among(EQUAL, &l.text) && !among(LOOSE, &l.text) && l.text != ",") {
                row.push(T { text: ",".into(), ..t });
            }
        } else {
            row.push(t);
        }
    }
    let mut joined: Vec<Vec<T>> = vec![];
    for row in out {
        let Some(first) = row.first() else { continue };
        if let Some(last) = joined.last_mut() {
            let depth: i64 = last.iter().map(|t| (opens(&t.text) || t.text == "{") as i64 - shuts(&t.text) as i64).sum();
            let (a, b) = (&first.text, &last.last().unwrap().text);
            if among(PLUS, a) || among(TIMES, a) || a == "/" || among(PLUS, b) || among(TIMES, b) || among(EQUAL, b) || depth > 0 {
                last.extend(row);
                continue;
            }
        }
        joined.push(row);
    }
    joined
}

struct Reader<'a> {
    source: &'a [char],
    ts: Vec<T>,
    i: usize,
    known: &'a HashSet<String>,
    bound: HashSet<String>,
    deep: usize,
}
impl Reader<'_> {
    fn peek(&self) -> &str {
        self.ts.get(self.i).map_or("", |t| &t.text)
    }
    fn on(&self, xs: &[&str]) -> bool {
        xs.contains(&self.peek())
    }
    fn take(&mut self) -> Res<T> {
        let Some(t) = self.ts.get(self.i) else { return unread("", "the end of the formula") };
        self.i += 1;
        Ok(t.clone())
    }
    fn last(&self) -> usize {
        self.ts[self.i - 1].end
    }

    // ---- statements ----
    fn chains(&mut self) -> Res<Vec<Chain>> {
        let (mut out, mut op): (Vec<Chain>, String) = (vec![vec![]], String::new());
        while self.i < self.ts.len() {
            let stop = self.on(&[",", ";", ".", "\\quad", "\\qquad"]);
            if stop || roman(self.peek()) && self.prose()? {
                if stop {
                    self.take()?;
                }
                if !out.last().unwrap().is_empty() {
                    out.push(vec![]);
                }
                op.clear();
            } else if self.on(&[":"]) && self.ts.get(self.i + 1).is_some_and(|t| t.text == "=") {
                self.take()?;
            } else if among(EQUAL, self.peek()) || among(LOOSE, self.peek()) {
                op = self.take()?.text;
                let c = out.last_mut().unwrap();
                if c.is_empty() {
                    c.push((String::new(), None));
                }
            } else {
                let x = self.sum()?;
                out.last_mut().unwrap().push((op, Some(x)));
                op = "?".into(); // two expressions with nothing between them cannot happen: sum() reads on until it meets an operator
            }
        }
        out.retain(|c| !c.is_empty());
        Ok(out)
    }
    /// \text{ for } between two statements; skipped if it is one.
    fn prose(&mut self) -> Res<bool> {
        let k = self.i + 1;
        if self.ts.get(k).is_none_or(|t| t.text != "{") {
            return Ok(false);
        }
        let word = self.word(k)?;
        let bare = strip(&word).to_lowercase();
        let joins = matches!(bare.as_str(), "for" | "if" | "where" | "with" | "and" | "or" | "otherwise" | "when" | "as" | "so that" | "such that");
        if self.on(&["\\text", "\\textrm", "\\mbox", "\\textnormal"]) && (word != strip(&word) || joins) {
            self.i = self.closing(k)? + 1;
            return Ok(true);
        }
        Ok(false)
    }
    fn closing(&self, k: usize) -> Res<usize> {
        let mut depth = 0;
        for (j, t) in self.ts.iter().enumerate().skip(k) {
            depth += (t.text == "{") as i64 - (t.text == "}") as i64;
            if depth == 0 {
                return Ok(j);
            }
        }
        unread("", "an open brace")
    }
    fn word(&self, k: usize) -> Res<String> {
        let (a, b) = (self.ts.get(k).map_or(0, |t| t.end), self.ts[self.closing(k)?].at);
        Ok(if a < b { st(&self.source[a..b]) } else { String::new() })
    }
    /// The word in the braces that come next.
    fn inside(&self) -> String {
        if self.peek() == "{" {
            self.word(self.i).map_or(String::new(), |w| strip(&w).into())
        } else {
            String::new()
        }
    }

    // ---- expressions ----
    fn sum(&mut self) -> Res<X> {
        self.deep += 1;
        if self.deep > DEEP {
            return unread("", "a formula nested this deeply");
        }
        let (a, mut kids, mut lone) = (self.i, vec![], true);
        if among(PLUS, self.peek()) {
            lone = self.take()?.text == "+";
        }
        loop {
            kids.push(self.product()?);
            if !among(PLUS, self.peek()) {
                break;
            }
            self.take()?;
        }
        self.deep -= 1;
        if kids.len() == 1 && lone {
            return Ok(kids.pop().unwrap());
        }
        let (at, end) = (self.ts[a].at, self.last());
        if kids.len() == 1 {
            let v = kids[0].value.map(Rat::neg);
            return Ok(x(Kind::Mul, at, end, kids).value(v));
        }
        Ok(x(Kind::Add, at, end, kids))
    }
    fn starts(&mut self) -> Res<bool> {
        let t = self.peek();
        if t.is_empty()
            || [PLUS, TIMES, EQUAL, LOOSE].iter().any(|l| among(l, t))
            || shuts(t)
            || matches!(t, "," | ";" | "." | "/" | "|" | "\\|" | "!" | "'" | "^" | "_" | "\\quad" | "\\qquad" | "\\over" | "\\div")
        {
            return Ok(false);
        }
        if !roman(t) {
            return Ok(true);
        }
        let i = self.i;
        let prose = self.prose()?;
        self.i = i;
        Ok(!prose)
    }
    fn product(&mut self) -> Res<X> {
        let a = self.i;
        let (mut out, mut slash) = (self.factor()?, false);
        loop {
            let at = self.ts[a].at;
            if among(TIMES, self.peek()) {
                self.take()?;
                let y = self.factor()?;
                (out, slash) = (x(Kind::Mul, at, self.last(), vec![out, y]), false);
            } else if self.on(&["/", "\\div"]) {
                self.take()?;
                let y = self.factor()?;
                slash = y.kind != Kind::Num;
                let v = out.value.zip(y.value).and_then(|(a, b)| a.over(b));
                out = x(Kind::Div(false), at, self.last(), vec![out, y]).value(v);
            } else if self.starts()? {
                let y = self.factor()?;
                let end = self.last();
                if slash && matches!(out.kind, Kind::Div(_)) {
                    // a/bc: (a/b)c or a/(bc)
                    let b = out.kids.pop().unwrap();
                    let from = b.at;
                    out.kids.push(x(Kind::Mul, from, end, vec![b, y]));
                    out = x(Kind::Div(true), at, end, out.kids);
                } else {
                    out = x(Kind::Mul, at, end, vec![out, y]);
                }
            } else {
                return Ok(out);
            }
        }
    }
    /// {...}, or the next token.
    fn argument(&mut self) -> Res<X> {
        if self.on(&["{"]) {
            self.take()?;
            if self.on(&["}"]) {
                self.take()?;
                return Ok(x(Kind::Any, self.last(), self.last(), vec![]));
            }
            let y = self.sum()?;
            if !self.on(&["}"]) {
                return unread(self.peek(), "an open brace");
            }
            self.take()?;
            return Ok(y);
        }
        if len(self.peek()) > 1 && self.peek().chars().all(is_digit) {
            // x^12 is x^1 2, as LaTeX sees it
            let k = self.ts[self.i].clone();
            let each = k.text.chars().enumerate().map(|(j, c)| T { text: c.into(), at: k.at + j, end: k.at + j + 1 });
            self.ts.splice(self.i..self.i + 1, each.collect::<Vec<_>>());
        }
        self.atom()
    }
    /// The tokens of an index, as a name.
    fn script(&mut self) -> Res<String> {
        if !self.on(&["{"]) {
            let t = self.take()?.text;
            if roman(&t) || t.chars().skip(1).next().is_some() && among(ACCENT, &cut(&t, 1, usize::MAX)) {
                return self.script();
            }
            return Ok(t);
        }
        let k = self.closing(self.i)?;
        let got = self.ts[self.i + 1..k].iter().map(|t| t.text.as_str()).filter(|t| !roman(t) && !matches!(*t, "{" | "}")).collect();
        self.i = k + 1;
        Ok(got)
    }
    fn factor(&mut self) -> Res<X> {
        let a = self.i;
        let mut y = self.atom()?;
        while self.on(&["^", "_", "'", "!"]) {
            let t = self.take()?.text;
            let sym = y.kind == Kind::Sym;
            let named = |y: X, end: usize, name: String| x(Kind::Sym, y.at, end, vec![]).name(name);
            if t == "'" || t == "!" {
                if sym && t == "'" {
                    let name = format!("{}'", y.name);
                    y = named(y, self.last(), name);
                }
                continue;
            }
            if t == "_" {
                let sub = self.script()?;
                if sym {
                    let name = if len(&sub) > 1 { format!("{}_{{{sub}}}", y.name) } else { format!("{}_{sub}", y.name) };
                    y = named(y, self.last(), name);
                }
                continue;
            }
            let inner = if self.on(&["{"]) { strip(&self.word(self.i)?).to_string() } else { self.peek().to_string() };
            let mark = matches!(inner.as_str(), "*" | "\\ast" | "\\dagger" | "\\prime" | "+" | "-" | "\\top" | "\\mathsf{T}" | "\\mathrm{T}" | "\\intercal" | "\\circ" | "\\star" | "\\pm");
            if mark || re!(r"\([^()]*\)").full(&inner).is_some() {
                self.script()?;
                if inner == "\\circ" {
                    y = x(Kind::Mul, y.at, self.last(), vec![y]);
                } else if sym {
                    let name = format!("{}^{inner}", y.name);
                    y = named(y, self.last(), name);
                }
                continue;
            }
            let p = self.argument()?;
            let v = y.value.filter(|v| v.n != 0).zip(p.value.filter(|p| p.d == 1 && p.n.abs() < 9)).map(|(v, p)| v.power(p.n));
            y = x(Kind::Pow, self.ts[a].at, self.last(), vec![y, p]).value(v);
        }
        if y.kind == Kind::Sym && self.on(&["("]) {
            let (i, deep, at) = (self.i, self.deep, y.at);
            return match self.arguments() {
                Ok(args) => Ok(x(Kind::Call, at, self.last(), [y].into_iter().chain(args).collect())),
                Err(_) => {
                    // P(A | B): what is inside does not matter for the unit
                    (self.i, self.deep) = (i, deep);
                    let mut depth = 0;
                    loop {
                        let t = self.take()?.text;
                        depth += (t == "(") as i64 - (t == ")") as i64;
                        if depth == 0 {
                            let any = x(Kind::Any, at, at, vec![]);
                            return Ok(x(Kind::Call, at, self.last(), vec![y, any.clone(), any]));
                        }
                    }
                }
            };
        }
        Ok(y)
    }
    fn arguments(&mut self) -> Res<Vec<X>> {
        self.take()?;
        let mut args = vec![self.sum()?];
        while self.on(&[",", ";"]) {
            self.take()?;
            args.push(self.sum()?);
        }
        if !self.on(&[")"]) {
            return unread(self.peek(), "");
        }
        self.take()?;
        Ok(args)
    }
    fn atom(&mut self) -> Res<X> {
        let t = self.take()?;
        let (s, at) = (t.text.as_str(), t.at);
        let command = s.strip_prefix('\\').unwrap_or("");
        if s.starts_with(|c| is_digit(c) || c == '.') {
            if s == "." {
                return unread(s, "");
            }
            let num = x(Kind::Num, at, self.last(), vec![]).value(Some(Rat::read(s)));
            if roman(self.peek()) && self.ts.get(self.i + 1).is_some_and(|t| t.text == "{") {
                // 9.8\,\mathrm{m/s^2}
                let name = self.word(self.i + 1)?;
                static PLAIN: OnceLock<Units> = OnceLock::new();
                if PLAIN.get_or_init(Units::default).read(&name).is_ok_and(|u| !u.plain()) {
                    self.i = self.closing(self.i + 1)? + 1;
                    return Ok(x(Kind::Unit, at, self.last(), vec![]).name(name));
                }
            }
            return Ok(num);
        }
        if matches!(s, "\\SI" | "\\qty" | "\\unit" | "\\si") {
            if matches!(s, "\\SI" | "\\qty") {
                self.i = self.closing(self.i)? + 1;
            }
            let name = self.word(self.i)?;
            self.i = self.closing(self.i)? + 1;
            return Ok(x(Kind::Unit, at, self.last(), vec![]).name(name));
        }
        if s == "{" {
            self.i -= 1;
            return self.argument();
        }
        if opens(s) || matches!(s, "|" | "\\|" | "\\Vert" | "\\vert") {
            let close = OPEN.iter().find(|x| x.0 == s).map_or(s, |x| x.1);
            let mut y = self.sum()?;
            while self.on(&[",", ";"]) {
                self.take()?;
                self.sum()?;
                y = x(Kind::Any, at, self.last(), vec![]);
            }
            if self.peek() != close && !(matches!(s, "(" | "[") && self.on(&[")", "]"])) {
                return unread(self.peek(), s);
            }
            self.take()?;
            return Ok(x(Kind::Same, at, self.last(), vec![y]));
        }
        if matches!(s, "\\frac" | "\\dfrac" | "\\tfrac" | "\\cfrac") {
            let (a, b) = (self.over()?, self.over()?);
            let v = a.value.zip(b.value).and_then(|(a, b)| a.over(b));
            return Ok(x(Kind::Div(false), at, self.last(), vec![a, b]).value(v));
        }
        if s == "\\sqrt" {
            let mut n = Rat { n: 2, d: 1 };
            if self.on(&["["]) {
                self.take()?;
                let k = self.sum()?;
                n = match k.value {
                    Some(v) if self.take()?.text == "]" && v.n != 0 => v,
                    _ => return unread("", "this root"),
                };
            }
            let y = self.argument()?;
            let root = x(Kind::Num, at, at, vec![]).value(Rat { n: 1, d: 1 }.over(n));
            return Ok(x(Kind::Pow, at, self.last(), vec![y, root]));
        }
        if among(FN, command) || matches!(s, "\\operatorname" | "\\mathrm") && among(FN, &self.inside()) {
            let name = if among(FN, command) { command.to_string() } else { self.script()? };
            while self.on(&["^", "_"]) {
                self.take()?;
                self.argument()?;
            }
            let y = self.operand()?;
            return Ok(x(Kind::Fn, at, self.last(), vec![y]).name(name));
        }
        if among(SAME, command) && !matches!(command, "Re" | "Im") {
            if self.on(&["_"]) {
                self.take()?;
                self.binding()?;
            }
            let y = self.operand()?;
            return Ok(x(Kind::Same, at, self.last(), vec![y]));
        }
        if matches!(s, "\\sum" | "\\int" | "\\iint" | "\\iiint" | "\\oint" | "\\prod") {
            while self.on(&["_", "^"]) {
                if self.take()?.text == "_" && matches!(s, "\\sum" | "\\prod") {
                    self.binding()?;
                } else {
                    self.argument()?;
                }
            }
            return Ok(if s == "\\prod" { x(Kind::Any, at, self.last(), vec![]) } else { x(Kind::Num, at, self.last(), vec![]).name(s) });
        }
        if matches!(s, "\\dot" | "\\ddot") {
            let y = self.argument()?;
            return Ok(x(Kind::Dot(if s == "\\dot" { 1 } else { 2 }), at, self.last(), vec![y]));
        }
        if among(ACCENT, command) {
            let y = self.argument()?;
            return Ok(if y.kind == Kind::Sym { x(Kind::Sym, at, self.last(), vec![]).name(format!("{s}{{{}}}", y.name)) } else { x(Kind::Same, at, self.last(), vec![y]) });
        }
        let upright = s == "\\mathrm" && self.inside() == "d";
        if s == "\\partial" || upright || s == "d" && !self.known.contains("d") && (self.on(&["^"]) || self.letter()) {
            if upright {
                self.script()?;
            }
            return self.differential(at);
        }
        if matches!(s, "\\Delta" | "\\delta") && !self.known.contains(s) && self.letter() {
            let y = self.factor()?;
            return Ok(x(Kind::Same, at, self.last(), vec![y]));
        }
        let end = self.last();
        if matches!(s, "\\infty" | "\\nabla" | "\\dots" | "\\ldots" | "\\cdots" | "\\vdots") {
            return Ok(x(Kind::Any, at, end, vec![]));
        }
        if s == "\\pi" {
            return Ok(x(Kind::Num, at, end, vec![]).name(s));
        }
        if roman(s) {
            let name = self.script()?;
            return Ok(x(Kind::Sym, at, self.last(), vec![]).name(format!("\\mathrm{{{name}}}")));
        }
        if s == "\\%" {
            return Ok(x(Kind::Num, at, end, vec![]).value(Some(Rat { n: 1, d: 100 })));
        }
        if among(GREEK, command) || letter(s) {
            return Ok(x(Kind::Sym, at, end, vec![]).name(s));
        }
        unread(s, "")
    }
    fn letter(&self) -> bool {
        let t = self.peek();
        letter(t) || named(GREEK, t) || named(ACCENT, t)
    }
    /// The numerator or denominator of a fraction. A lone d is the operator of a derivative.
    fn over(&mut self) -> Res<X> {
        if self.on(&["{"]) {
            let k = self.closing(self.i)?;
            if !self.known.contains("d") && re!(r"\s*(?:d|\\partial|\\mathrm\s*\{d\})\s*(?:\^\s*(?:\w|\{\w+\}))?\s*").full(&self.word(self.i)?).is_some() {
                let a = self.ts[self.i].at;
                self.i = k + 1;
                return Ok(x(Kind::Num, a, self.last(), vec![]).name("\\partial"));
            }
        }
        self.argument()
    }
    fn differential(&mut self, at: usize) -> Res<X> {
        if self.on(&["^"]) {
            self.take()?;
            self.argument()?;
        }
        if !self.letter() {
            return Ok(x(Kind::Num, at, self.last(), vec![]).name("\\partial"));
        }
        let y = self.factor()?;
        Ok(x(Kind::D, at, self.last(), vec![y]))
    }
    /// The index under a sum belongs to the sum.
    fn binding(&mut self) -> Res<()> {
        let inside = if self.on(&["{"]) {
            let k = self.closing(self.i)?;
            let ts = self.ts[self.i + 1..k].to_vec();
            self.i = k + 1;
            ts
        } else {
            vec![self.take()?]
        };
        self.bound.extend(inside.into_iter().map(|t| t.text).filter(|t| letter(t) || among(GREEK, &cut(t, 1, usize::MAX))));
        Ok(())
    }
    /// What a function is applied to: a bracket, or everything up to the next sign.
    fn operand(&mut self) -> Res<X> {
        if opens(self.peek()) || self.on(&["{"]) {
            return self.factor();
        }
        let a = self.i;
        if !self.starts()? {
            return unread(self.peek(), "a function of nothing");
        }
        let mut y = self.factor()?;
        while self.starts()? {
            let w = cut(self.peek(), 1, usize::MAX);
            if among(FN, &w) || among(SAME, &w) || opens(self.peek()) {
                break;
            }
            let z = self.factor()?;
            y = x(Kind::Mul, self.ts[a].at, self.last(), vec![y, z]);
        }
        Ok(y)
    }
}

// ---- symbols ----
/// Names whose unit this symbol shares if it has none of its own: x_i and \hat{x} are measured like x.
fn base(name: &str) -> Vec<String> {
    let (mut out, mut now) = (vec![name.to_string()], name.to_string());
    loop {
        let bare = re!(r"(.+?)(?:'|\^(?:\*|\\ast|\\prime|\+|-|\\star|\\dagger|\\top|\([^()]*\)))").full(&now).or_else(|| re!(r"\\(?:hat|bar|vec|tilde|overline|widehat|widetilde|mathbf|boldsymbol|bm)\{(.+)\}").full(&now));
        now = if let Some(m) = bare {
            m.s(1)
        } else {
            let Some(s) = re!(r"(.+)_(?:\{([^{}]*)\}|(.))").full(&now) else { return out };
            let index = s.opt(2).filter(|x| !x.is_empty()).unwrap_or_else(|| s.s(3));
            if re!(r"\d+|[ijklmnt]|max|min|\d*[ijklmnt](?:[+\-,]\d+)?").full(&index).is_none() {
                return out;
            }
            s.s(1)
        };
        out.push(now.clone());
    }
}

// ---- units ----
/// Every unit a reading allows; None is unknown.
type Kinds = Option<BTreeSet<Dims>>;
fn plain() -> Kinds {
    Some([Dims::new()].into())
}
fn is_plain(a: &BTreeSet<Dims>) -> bool {
    a.contains(&Dims::new())
}
fn times(a: &Kinds, b: &Kinds, sign: i64) -> Kinds {
    let mut out = BTreeSet::new();
    for p in a.as_ref()? {
        for q in b.as_ref()? {
            let mut d = p.clone();
            for (k, v) in q {
                let e = d.entry(k.clone()).or_insert(Frac::ZERO);
                *e = e.plus(v.times(Frac::int(sign)));
            }
            d.retain(|_, v| *v != Frac::ZERO);
            out.insert(d);
        }
    }
    Some(out.into_iter().take(16).collect())
}
fn both(a: &BTreeSet<Dims>, b: &BTreeSet<Dims>) -> BTreeSet<Dims> {
    a.intersection(b).cloned().collect()
}

struct Measurer<'a> {
    source: &'a [char],
    units: &'a Units,
    declared: &'a Map<Unit>,
}
impl Measurer<'_> {
    fn tell(&self, a: &BTreeSet<Dims>) -> String {
        let d = a.iter().min_by_key(|p| (p.len(), *p)).unwrap();
        if d.is_empty() {
            return "a plain number".into();
        }
        format!("in {}", Unit::new(d.iter().map(|(k, v)| (k.clone(), *v)).collect(), self.units))
    }
    fn text(&self, y: &X) -> String {
        let t = fields(&st(&self.source[y.at..y.end])).join(" ");
        if len(&t) < 60 {
            format!("${t}$")
        } else {
            format!("${}$…", cut(&t, 0, 56))
        }
    }
    fn of(&self, y: &X) -> Result<Kinds, Clash> {
        match y.kind {
            Kind::Num => return Ok(plain()),
            Kind::Any => return Ok(None),
            Kind::Sym => {
                let u = base(&canon(&y.name)).into_iter().find_map(|b| self.declared.get(&b));
                return Ok(match u {
                    Some(u) => Some([u.dims.clone()].into()),
                    None if matches!(y.name.as_str(), "e" | "i" | "\\mathrm{e}" | "\\mathrm{i}") => plain(),
                    None => None,
                });
            }
            Kind::Unit => return Ok(self.units.read(&y.name).ok().map(|u| [u.dims].into())),
            _ => {}
        }
        let mut got = vec![];
        for k in &y.kids {
            got.push(self.of(k)?);
        }
        Ok(match y.kind {
            Kind::Mul => got.iter().fold(plain(), |a, g| times(&a, g, 1)),
            Kind::Div(open) => {
                let mut out = times(&got[0], &got[1], -1);
                if open && y.kids[1].kind == Kind::Mul {
                    let (b, c) = (self.of(&y.kids[1].kids[0])?, self.of(&y.kids[1].kids[1])?);
                    let more = times(&times(&got[0], &b, -1), &c, 1);
                    out = out.zip(more).map(|(a, b)| &a | &b);
                }
                out
            }
            Kind::Same | Kind::D => got.swap_remove(0),
            Kind::Dot(n) => times(&got[0], &Some([Dims::from([("s".to_string(), Frac::int(n))])].into()), -1),
            Kind::Fn => {
                if let Some(g) = got[0].as_ref().filter(|g| !is_plain(g)) {
                    return Err(Clash { msg: format!("$\\{}$ needs a plain number, but {} is {}", y.name, self.text(&y.kids[0]), self.tell(g)), at: y.at });
                }
                plain()
            }
            Kind::Pow => {
                let p = &y.kids[1];
                if let Some(g) = got[1].as_ref().filter(|g| !is_plain(g)) {
                    return Err(Clash { msg: format!("the exponent {} is {}; it has to be a plain number", self.text(p), self.tell(g)), at: p.at });
                }
                let raise = |n: Frac| {
                    let up = |d: &Dims| d.iter().map(|(k, v)| (k.clone(), v.times(n))).filter(|x| x.1 != Frac::ZERO).collect();
                    got[0].as_ref().map(|a| a.iter().map(up).collect())
                };
                match p.number().and_then(Rat::frac) {
                    Some(n) => raise(n),
                    None if got[0] == plain() => plain(),
                    None => None,
                }
            }
            Kind::Call => {
                // v(t) is a speed; m(g + a) is a product
                let f = got[0].clone();
                if got.len() > 2 || f.is_none() || matches!(y.kids[1].kind, Kind::Sym | Kind::Num) {
                    return Ok(f);
                }
                times(&f, &got[1], 1).zip(f).map(|(a, b)| &a | &b)
            }
            Kind::Add => {
                let mut out: Option<(BTreeSet<Dims>, &X)> = None;
                for (k, g) in y.kids.iter().zip(got) {
                    let Some(g) = g.filter(|_| !(k.kind == Kind::Num && k.value.is_some_and(|v| v.n == 0))) else { continue };
                    out = Some(match out {
                        None => (g, k),
                        Some((a, first)) => {
                            let all = both(&a, &g);
                            if all.is_empty() {
                                return Err(Clash { msg: format!("{} is {} and {} is {}, so they cannot be added", self.text(first), self.tell(&a), self.text(k), self.tell(&g)), at: k.at });
                            }
                            (all, first)
                        }
                    });
                }
                out.map(|x| x.0)
            }
            _ => None,
        })
    }
    /// a = b = c: neighbours have to agree.
    fn chain(&self, c: &Chain) -> Result<(), Clash> {
        let mut left: Option<(BTreeSet<Dims>, &X)> = None;
        for (op, y) in c {
            let mut g = None;
            if let Some(y) = y {
                g = self.of(y)?.filter(|_| !(y.kind == Kind::Num && y.value.is_some_and(|v| v.n == 0))).map(|g| (g, y));
            }
            let equal = among(EQUAL, op);
            if let (true, Some((a, x)), Some((b, y))) = (equal, &left, &g) {
                if both(a, b).is_empty() {
                    return Err(Clash { msg: format!("{} is {}, but {} is {}", self.text(x), self.tell(a), self.text(y), self.tell(b)), at: y.at });
                }
            }
            if among(LOOSE, op) {
                left = None;
            }
            if let Some((g, y)) = g {
                left = Some(match left {
                    Some((a, _)) if equal => (both(&a, &g), y),
                    _ => (g, y),
                });
            }
        }
        Ok(())
    }
}

// ---- the paper ----
struct Formula {
    start: usize,
    end: usize,
    /// on a line of its own
    shown: bool,
    /// or why it cannot be read
    chains: Result<Vec<Chain>, String>,
    bound: HashSet<String>,
}

fn display() -> &'static Re {
    static R: OnceLock<Re> = OnceLock::new();
    R.get_or_init(|| {
        let env = r"\\begin\s*\{(align|alignat|eqnarray|equation|flalign|gather|multline)(\*?)\}(?:\s*\{\d+\})?([\s\S]*?)\\end\s*\{\1\2\}";
        Re::new(&format!(r"{env}|(?<!\\)\\\[([\s\S]*?)(?<!\\)\\\]|(?<!\\)\$\$([\s\S]*?)\$\$"), "")
    })
}
fn spans(clean: &[char]) -> Vec<(usize, usize, bool)> {
    let a = re!(r"\\begin\s*\{document\}").find(clean, 0).map_or(0, |m| m.end());
    let b = re!(r"\\end\s*\{document\}").all(clean, 0).last().map_or(clean.len(), |m| m.start());
    if a > b {
        return vec![];
    }
    let (mut out, mut rest) = (vec![], clean[..b].to_vec());
    for m in display().all(&clean[..b], a) {
        let (s, e) = [3, 4, 5].iter().find_map(|k| m.span(*k)).unwrap();
        out.push((s, e, true));
        rest[m.start()..m.end()].iter_mut().filter(|c| **c != '\n').for_each(|c| *c = ' ');
    }
    for m in re!(r"(?<![\\$])\$((?:[^$\\]|\\[\s\S])+?)\$|(?<!\\)\\\(([\s\S]*?)(?<!\\)\\\)").all(&rest, a) {
        let (s, e) = m.span(1).or(m.span(2)).unwrap();
        out.push((s, e, false));
    }
    out.sort();
    out
}
fn read(clean: &[char], a: usize, b: usize, known: &HashSet<String>, bound: &mut HashSet<String>) -> Res<Vec<Chain>> {
    let mut chains: Vec<Chain> = vec![];
    for ts in rows(tokens(clean, a, b)?) {
        let mut r = Reader { source: clean, ts, i: 0, known, bound: HashSet::new(), deep: 0 };
        let mut got = r.chains()?;
        bound.extend(r.bound);
        if let (Some(last), Some(first)) = (chains.last_mut(), got.first()) {
            if first[0].0.is_empty() && first[0].1.is_none() {
                last.extend(got.remove(0).into_iter().skip(1)); // &= c goes on from the line above
            }
        }
        chains.extend(got);
    }
    Ok(chains)
}
/// The symbols a formula in the running text speaks about: the first one of $v$, $f(x)$, $x, y > 0$ and $0 < a < 1$.
fn introduced(f: &Formula, clean: &[char]) -> Vec<String> {
    let Ok(chains) = &f.chains else {
        let m = re!(r"\s*(?:\\\w+\s*\{)?\s*(\\[a-zA-Z]+|[^\W\d_])(\s*_\s*(?:\{[^{}]*\}|\w))?").at(&clean[f.start..f.end], 0);
        return m.map_or(vec![], |m| vec![canon(&(m.s(1) + &m.s(2))), canon(&m.s(1))]);
    };
    let mut out = vec![];
    for c in chains {
        let Some((x, got)) = c.iter().filter_map(|y| y.1.as_ref()).map(|x| (x, x.symbols())).find(|x| !x.1.is_empty()) else { continue };
        let all = matches!(x.kind, Kind::Call | Kind::D);
        out.extend(got.iter().take(if all { got.len() } else { 1 }).map(|s| canon(&s.name)));
    }
    out
}
/// Symbols of the displayed formulas that the text never speaks about, each at its first use.
fn unexplained(fs: &[Formula], clean: &[char], declared: &Map<Unit>) -> Vec<(usize, Vec<String>)> {
    let mut said: HashSet<String> = declared.keys().cloned().chain(CONSTANT.iter().map(|c| canon(c))).collect();
    for f in fs {
        if !f.shown {
            said.extend(introduced(f, clean));
            continue;
        }
        for c in f.chains.iter().flatten() {
            // v = ... defines v, f(x) = ... defines f
            if let [(_, Some(x)), (op, _), ..] = &c[..] {
                let x = if matches!(x.kind, Kind::Call | Kind::Same | Kind::Dot(_) | Kind::Pow) { &x.kids[0] } else { x };
                if among(EQUAL, op) && x.kind == Kind::Sym {
                    said.insert(canon(&x.name));
                }
            }
        }
    }
    let mut roots: HashSet<String> = said.iter().filter_map(|s| base(s).pop()).collect();
    roots.extend(said);
    let mut out = vec![];
    for f in fs.iter().filter(|f| f.shown) {
        let Ok(chains) = &f.chains else { continue };
        let mut all: Vec<&X> = vec![];
        chains.iter().flatten().filter_map(|y| y.1.as_ref()).for_each(|x| x.walk(&mut all));
        let mut free: HashSet<String> = HashSet::new();
        if all.iter().any(|y| y.kind == Kind::Num && y.name.contains("int")) {
            free.extend(all.iter().filter(|y| y.kind == Kind::D && y.kids[0].kind == Kind::Sym).map(|y| canon(&y.kids[0].name)));
        }
        let mut lost: Vec<String> = vec![];
        for s in all.iter().filter(|y| y.kind == Kind::Sym) {
            let name = canon(&s.name);
            if f.bound.contains(&name) || free.contains(&name) || lost.contains(&name) || name.starts_with("\\mathrm{") && !name.contains('_') && len(&name) > 10 {
                continue;
            }
            if !base(&name).iter().any(|b| roots.contains(b)) && !roots.contains(&re!(r"_(?:\{[^{}]*\}|.)$").sub(&name, "")) {
                lost.push(name);
            }
        }
        if !lost.is_empty() {
            roots.extend(lost.iter().cloned());
            out.push((f.start, lost));
        }
    }
    out
}

pub struct Finding {
    pub code: &'static str,
    pub start: usize,
    pub msg: String,
    pub note: String,
}
/// t(38) = 2.1 and p < .05 are results of a test, even where t is a time and p a pressure.
fn reported(c: &Chain) -> bool {
    let [(_, Some(x)), (_, Some(y))] = &c[..] else { return false };
    let Some(v) = y.number() else { return false };
    match x.kind {
        Kind::Call => x.kids[0].kind == Kind::Sym && matches!(x.kids[0].name.as_str(), "t" | "F" | "r" | "z" | "\\chi") && x.kids[1..].iter().all(|k| k.number().is_some()),
        Kind::Sym => matches!(x.name.as_str(), "p" | "P") && 0 <= v.n && v.n <= v.d,
        _ => false,
    }
}
/// Does the name of a symbol stand in the text, and not as a part of a longer one?
fn stands(text: &[char], name: &str) -> bool {
    let k = ch(name);
    text.windows(k.len()).enumerate().any(|(i, w)| {
        w == k && !(i > 0 && (text[i - 1].is_ascii_alphabetic() || text[i - 1] == '\\')) && !text.get(i + k.len()).is_some_and(|c| c.is_ascii_alphabetic())
    })
}

/// What is wrong in a text whose comments are masked.
pub fn of_paper(clean: &[char], units: &Units, declared: &Map<Unit>) -> Vec<Finding> {
    let mut known: HashSet<String> = declared.keys().cloned().collect();
    known.extend(re!(r"(?<![\\$])\$\s*(d|\\delta|\\Delta)\s*\$").all(clean, 0).iter().map(|m| canon(&m.s(1))));
    let mut fs = vec![];
    for (start, end, shown) in spans(clean) {
        let mut bound = HashSet::new();
        let chains = read(clean, start, end, &known, &mut bound).map_err(|e| e.0);
        fs.push(Formula { start, end, shown, chains, bound });
    }
    let mut out = vec![];
    for (start, lost) in unexplained(&fs, clean, declared) {
        let mut names: Vec<String> = lost.iter().take(6).map(|x| format!("${x}$")).collect();
        if lost.len() > 6 {
            names.push(format!("{} more symbols", lost.len() - 6));
        }
        let first = names[0].clone();
        let last = names.pop().unwrap();
        let who = if names.is_empty() { format!("{last} is") } else { format!("{} and {last} are", names.join(", ")) };
        out.push(Finding { code: "symbol", start, msg: format!("{who} never explained in the text"), note: format!("say what it means near the formula, as in \"where {first} is …\"") });
    }
    if declared.is_empty() {
        return out;
    }
    let m = Measurer { source: clean, units, declared };
    for f in &fs {
        match &f.chains {
            Err(why) => {
                if f.shown && declared.keys().any(|k| stands(&clean[f.start..f.end], k)) {
                    out.push(Finding { code: "math", start: f.start, msg: "the units of this formula were not checked".into(), note: format!("it cannot be read here: {why}") });
                }
            }
            Ok(chains) => {
                for c in chains.iter().filter(|c| f.shown || !reported(c)) {
                    if let Err(e) = m.chain(c) {
                        out.push(Finding { code: "unit", start: e.at, msg: e.msg, note: "units of symbols are declared with  unit $v$: m/s".into() });
                        break;
                    }
                }
            }
        }
    }
    out
}
