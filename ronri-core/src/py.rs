//! Expressions in the notation of Python, which is what conditions, \val and the options of run() are written in.
use crate::text::{is_alpha, is_word, nfkc, quoted, repr};

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    None,
    Bool(bool),
    Int(i64),
    /// An integer too large for the others, as it is printed.
    Big(String),
    Float(f64),
    Str(String),
    List(Vec<Val>),
    Tuple(Vec<Val>),
    Set(Vec<Val>),
    Dict(Vec<(Val, Val)>),
    /// Bytes, complex numbers and the like, which nothing here can use.
    Other(String),
}

impl Val {
    /// str(x)
    pub fn text(&self) -> String {
        match self {
            Val::Str(s) => s.clone(),
            _ => self.repr(),
        }
    }
    pub fn repr(&self) -> String {
        let all = |xs: &[Val]| xs.iter().map(Val::repr).collect::<Vec<_>>().join(", ");
        match self {
            Val::None => "None".into(),
            Val::Bool(b) => if *b { "True" } else { "False" }.into(),
            Val::Int(i) => i.to_string(),
            Val::Big(s) | Val::Other(s) => s.clone(),
            Val::Float(x) => repr(*x),
            Val::Str(s) => quoted(s),
            Val::List(xs) => format!("[{}]", all(xs)),
            Val::Tuple(xs) if xs.len() == 1 => format!("({},)", xs[0].repr()),
            Val::Tuple(xs) => format!("({})", all(xs)),
            Val::Set(xs) if xs.is_empty() => "set()".into(),
            Val::Set(xs) => format!("{{{}}}", all(xs)),
            Val::Dict(xs) => format!("{{{}}}", xs.iter().map(|(k, v)| format!("{}: {}", k.repr(), v.repr())).collect::<Vec<_>>().join(", ")),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ex {
    Val(Val),
    /// A string with values in it, which is not looked into.
    Format,
    Name(String),
    Tuple(Vec<Ex>),
    List(Vec<Ex>),
    Set(Vec<Ex>),
    Dict(Vec<(Option<Ex>, Ex)>),
    Attr(Box<Ex>, String),
    Index(Box<Ex>, Box<Ex>),
    Slice(Vec<Option<Ex>>),
    Call(Box<Ex>, Vec<Ex>, Vec<(Option<String>, Ex)>),
    Unary(&'static str, Box<Ex>),
    Binary(&'static str, Box<Ex>, Box<Ex>),
    Bool(&'static str, Vec<Ex>),
    Compare(Box<Ex>, Vec<(&'static str, Ex)>),
    /// value, condition, otherwise
    If(Box<Ex>, Box<Ex>, Box<Ex>),
    Lambda(Vec<String>, Box<Ex>),
    /// what opens it ( [ { :, the element, the value of a dict, and for each loop: target, source, conditions
    Comp(char, Box<Ex>, Option<Box<Ex>>, Vec<(Ex, Ex, Vec<Ex>)>),
    Star(Box<Ex>),
    Walrus(String, Box<Ex>),
    /// Where an expression stands in its text, if that was asked for.
    At(usize, usize, Box<Ex>),
}
impl Ex {
    /// The expression without its place.
    pub fn bare(&self) -> &Ex {
        match self {
            Ex::At(_, _, x) => x.bare(),
            x => x,
        }
    }
}

/// The text is not a valid expression.
#[derive(Debug)]
pub struct Syntax;
type Res<T> = Result<T, Syntax>;

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Name(String),
    Key(&'static str),
    Op(&'static str),
    Num(Val),
    Str(String),
    Bytes,
    Format,
    End,
}

const KEYS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
];
const OPS: &[&str] = &[
    "...", "**=", "//=", "<<=", ">>=", "**", "//", "<<", ">>", "<=", ">=", "==", "!=", "->", ":=", "+=", "-=", "*=", "/=", "%=", "@=", "&=", "|=", "^=", "+", "-", "*", "/", "%", "@", "&", "|", "^", "~", "<", ">", "(", ")",
    "[", "]", "{", "}", ",", ":", ".", ";", "=",
];

fn number(t: &[char], i: &mut usize) -> Res<Val> {
    let at = |k: usize| t.get(k).copied().unwrap_or(' ');
    // digits with single underscores between them
    let digits = |k: &mut usize, ok: &dyn Fn(char) -> bool| -> Res<String> {
        let mut s = String::new();
        while ok(at(*k)) || at(*k) == '_' && !s.is_empty() && ok(at(*k + 1)) {
            if at(*k) != '_' {
                s.push(at(*k));
            }
            *k += 1;
        }
        if at(*k) == '_' {
            Err(Syntax)
        } else {
            Ok(s)
        }
    };
    let mut k = *i;
    let base = match (at(k), at(k + 1).to_ascii_lowercase()) {
        ('0', 'x') => 16,
        ('0', 'o') => 8,
        ('0', 'b') => 2,
        _ => 10,
    };
    if base != 10 {
        k += 2;
        if at(k) == '_' {
            k += 1;
        }
        let s = digits(&mut k, &|c| c.is_digit(base))?;
        if s.is_empty() || at(k).is_ascii_digit() {
            return Err(Syntax);
        }
        *i = k;
        return Ok(i64::from_str_radix(&s, base).map_or_else(|_| Val::Big(crate::big::Big::read(&s, base).to_string()), Val::Int));
    }
    let ten = |c: char| c.is_ascii_digit();
    let whole = digits(&mut k, &ten)?;
    let (mut s, mut float) = (whole.clone(), false);
    if at(k) == '.' {
        float = true;
        k += 1;
        s += ".";
        s += &digits(&mut k, &ten)?;
    }
    let sign = matches!(at(k + 1), '+' | '-') as usize;
    if matches!(at(k), 'e' | 'E') && at(k + 1 + sign).is_ascii_digit() {
        float = true;
        s += "e";
        if sign > 0 {
            s.push(at(k + 1));
        }
        k += 1 + sign;
        s += &digits(&mut k, &ten)?;
    }
    if matches!(at(k), 'j' | 'J') {
        *i = k + 1;
        return Ok(Val::Other(s + "j"));
    }
    *i = k;
    if float {
        let s = if s.starts_with('.') { format!("0{s}") } else { s };
        return s.replace(".e", ".0e").parse().map(Val::Float).map_err(|_| Syntax);
    }
    if whole.len() > 1 && whole.starts_with('0') && whole.chars().any(|c| c != '0') {
        return Err(Syntax);
    }
    Ok(whole.parse().map_or(Val::Big(whole), Val::Int))
}

fn string(t: &[char], i: &mut usize, raw: bool, bytes: bool) -> Res<String> {
    let q = t[*i];
    let long = t.get(*i + 1) == Some(&q) && t.get(*i + 2) == Some(&q);
    let mut k = *i + if long { 3 } else { 1 };
    let mut out = String::new();
    loop {
        let c = *t.get(k).ok_or(Syntax)?;
        if c == q && (!long || t.get(k + 1) == Some(&q) && t.get(k + 2) == Some(&q)) {
            *i = k + if long { 3 } else { 1 };
            return Ok(out);
        }
        if c == '\n' && !long || bytes && !c.is_ascii() {
            return Err(Syntax);
        }
        k += 1;
        if c != '\\' {
            out.push(c);
            continue;
        }
        let e = *t.get(k).ok_or(Syntax)?;
        k += 1;
        if raw {
            out.extend(['\\', e]);
            continue;
        }
        match e {
            '\n' => {}
            '\\' | '\'' | '"' => out.push(e),
            'a' => out.push('\x07'),
            'b' => out.push('\x08'),
            'f' => out.push('\x0c'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'v' => out.push('\x0b'),
            '0'..='7' => {
                let mut v = e as u32 - 48;
                for _ in 0..2 {
                    if let Some(d) = t.get(k).and_then(|c| c.to_digit(8)) {
                        v = v * 8 + d;
                        k += 1;
                    }
                }
                out.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
            }
            'x' | 'u' | 'U' if e == 'x' || !bytes => {
                let n = if e == 'x' { 2 } else if e == 'u' { 4 } else { 8 };
                let hex: String = t.get(k..k + n).ok_or(Syntax)?.iter().collect();
                if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err(Syntax);
                }
                let v = u32::from_str_radix(&hex, 16).map_err(|_| Syntax)?;
                if v > 0x10FFFF {
                    return Err(Syntax);
                }
                out.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
                k += n;
            }
            'N' if !bytes => return Err(Syntax),
            _ => out.extend(['\\', e]),
        }
    }
}

fn tokens(s: &str) -> Res<(Vec<Tok>, Vec<(usize, usize)>)> {
    let t: Vec<char> = s.chars().collect();
    let (mut out, mut i, mut open): (Vec<Tok>, usize, Vec<char>) = (vec![], 0, vec![]);
    let (mut at, mut from) = (vec![], 0);
    while i < t.len() {
        if at.len() < out.len() {
            at.push((from, i));
        }
        from = i;
        let c = t[i];
        if matches!(c, ' ' | '\t' | '\x0c') || c == '\n' && !open.is_empty() {
            i += 1;
        } else if c == '\n' {
            if !out.is_empty() && t[i..].iter().any(|c| !matches!(c, ' ' | '\t' | '\n' | '\x0c')) {
                return Err(Syntax);
            }
            i += 1;
        } else if c == '#' {
            while i < t.len() && t[i] != '\n' {
                i += 1;
            }
        } else if c == '\\' {
            if t.get(i + 1) != Some(&'\n') || i + 2 >= t.len() {
                return Err(Syntax);
            }
            i += 2;
        } else if c.is_ascii_digit() || c == '.' && t.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
            out.push(Tok::Num(number(&t, &mut i)?));
        } else if c == '"' || c == '\'' {
            out.push(Tok::Str(string(&t, &mut i, false, false)?));
        } else if c == '_' || is_alpha(c) {
            let a = i;
            while i < t.len() && is_word(t[i]) {
                i += 1;
            }
            let w: String = t[a..i].iter().collect();
            let low = w.to_ascii_lowercase();
            if matches!(t.get(i), Some('"' | '\'')) && matches!(low.as_str(), "r" | "b" | "u" | "f" | "br" | "rb" | "fr" | "rf") {
                let s = string(&t, &mut i, low.contains('r'), low.contains('b'))?;
                out.push(if low.contains('b') {
                    Tok::Bytes
                } else if low.contains('f') {
                    Tok::Format
                } else {
                    Tok::Str(s)
                });
                continue;
            }
            out.push(match KEYS.iter().find(|k| **k == w) {
                Some(k) => Tok::Key(k),
                None => Tok::Name(nfkc(&w)),
            });
        } else {
            let o = OPS.iter().find(|o| t[i..].iter().take(o.len()).copied().eq(o.chars())).ok_or(Syntax)?;
            match *o {
                "(" | "[" | "{" => open.push(c),
                ")" | "]" | "}" => {
                    if open.pop() != Some(if c == ')' { '(' } else if c == ']' { '[' } else { '{' }) {
                        return Err(Syntax);
                    }
                }
                _ => {}
            }
            out.push(Tok::Op(o));
            i += o.len();
        }
    }
    if at.len() < out.len() {
        at.push((from, i));
    }
    out.push(Tok::End);
    at.push((i, i));
    Ok((out, at))
}

struct P {
    t: Vec<Tok>,
    at: Vec<(usize, usize)>,
    /// Are the places of the expressions wanted?
    mark: bool,
    i: usize,
    deep: usize,
}

impl P {
    /// What was read since token a.
    fn from(&self, a: usize, x: Ex) -> Ex {
        if self.mark {
            Ex::At(self.at[a].0, self.at[self.i - 1].1, Box::new(x))
        } else {
            x
        }
    }
    fn is(&self, o: &str) -> bool {
        match &self.t[self.i] {
            Tok::Op(x) | Tok::Key(x) => *x == o,
            _ => false,
        }
    }
    fn eat(&mut self, o: &str) -> bool {
        let y = self.is(o);
        self.i += y as usize;
        y
    }
    fn need(&mut self, o: &str) -> Res<()> {
        if self.eat(o) {
            Ok(())
        } else {
            Err(Syntax)
        }
    }
    fn one_of(&mut self, os: &[&'static str]) -> Option<&'static str> {
        os.iter().find(|o| self.eat(o)).copied()
    }
    fn name(&mut self) -> Res<String> {
        if let Tok::Name(n) = &self.t[self.i] {
            self.i += 1;
            return Ok(n.clone());
        }
        Err(Syntax)
    }

    /// expression (, expression)* [,]
    fn many(&mut self) -> Res<Ex> {
        let a = self.i;
        let x = self.expr()?;
        if !self.is(",") {
            return Ok(x);
        }
        let mut xs = vec![x];
        while self.eat(",") {
            if matches!(self.t[self.i], Tok::End) {
                break;
            }
            xs.push(self.expr()?);
        }
        Ok(self.from(a, Ex::Tuple(xs)))
    }
    fn named(&mut self) -> Res<Ex> {
        if let (Tok::Name(n), Tok::Op(":=")) = (&self.t[self.i], &self.t[(self.i + 1).min(self.t.len() - 1)]) {
            let n = n.clone();
            self.i += 2;
            return Ok(Ex::Walrus(n, Box::new(self.expr()?)));
        }
        self.expr()
    }
    fn starred(&mut self) -> Res<Ex> {
        if self.eat("*") {
            return Ok(Ex::Star(Box::new(self.left(0)?)));
        }
        self.named()
    }
    fn expr(&mut self) -> Res<Ex> {
        let a = self.i;
        self.deep += 1;
        if self.deep > 100 {
            return Err(Syntax);
        }
        let x = if self.eat("lambda") {
            let mut names = vec![];
            while !self.eat(":") {
                let _ = self.one_of(&["**", "*", "/"]);
                if let Ok(n) = self.name() {
                    names.push(n);
                    if self.eat("=") {
                        self.expr()?;
                    }
                }
                if !self.eat(",") && !self.is(":") {
                    return Err(Syntax);
                }
            }
            let x = Ex::Lambda(names, Box::new(self.expr()?));
            self.from(a, x)
        } else {
            let x = self.or()?;
            if self.eat("if") {
                let c = self.or()?;
                self.need("else")?;
                let x = Ex::If(Box::new(x), Box::new(c), Box::new(self.expr()?));
                self.from(a, x)
            } else {
                x
            }
        };
        self.deep -= 1;
        Ok(x)
    }
    fn or(&mut self) -> Res<Ex> {
        let a = self.i;
        let mut xs = vec![self.and()?];
        while self.eat("or") {
            xs.push(self.and()?);
        }
        Ok(if xs.len() == 1 { xs.pop().unwrap() } else { self.from(a, Ex::Bool("or", xs)) })
    }
    fn and(&mut self) -> Res<Ex> {
        let a = self.i;
        let mut xs = vec![self.not()?];
        while self.eat("and") {
            xs.push(self.not()?);
        }
        Ok(if xs.len() == 1 { xs.pop().unwrap() } else { self.from(a, Ex::Bool("and", xs)) })
    }
    fn not(&mut self) -> Res<Ex> {
        let at = self.i;
        if self.eat("not") {
            self.deep += 1;
            if self.deep > 100 {
                return Err(Syntax);
            }
            let x = self.not()?;
            self.deep -= 1;
            return Ok(self.from(at, Ex::Unary("not", Box::new(x))));
        }
        let a = self.left(0)?;
        let mut rest = vec![];
        loop {
            let op = if let Some(o) = self.one_of(&["==", "!=", "<=", "<", ">=", ">", "in"]) {
                o
            } else if self.is("not") && self.t[self.i + 1] == Tok::Key("in") {
                self.i += 2;
                "not in"
            } else if self.eat("is") {
                if self.eat("not") {
                    "is not"
                } else {
                    "is"
                }
            } else {
                break;
            };
            rest.push((op, self.left(0)?));
        }
        Ok(if rest.is_empty() { a } else { self.from(at, Ex::Compare(Box::new(a), rest)) })
    }
    /// The operators that group to the left, loosest first.
    fn left(&mut self, k: usize) -> Res<Ex> {
        const LEVELS: &[&[&str]] = &[&["|"], &["^"], &["&"], &["<<", ">>"], &["+", "-"], &["*", "//", "/", "%", "@"]];
        if k == LEVELS.len() {
            return self.factor();
        }
        let at = self.i;
        let mut a = self.left(k + 1)?;
        while let Some(o) = self.one_of(LEVELS[k]) {
            a = Ex::Binary(o, Box::new(a), Box::new(self.left(k + 1)?));
            a = self.from(at, a);
        }
        Ok(a)
    }
    fn factor(&mut self) -> Res<Ex> {
        let at = self.i;
        if let Some(o) = self.one_of(&["+", "-", "~"]) {
            self.deep += 1;
            if self.deep > 100 {
                return Err(Syntax);
            }
            let x = self.factor()?;
            self.deep -= 1;
            return Ok(self.from(at, Ex::Unary(o, Box::new(x))));
        }
        let a = self.primary()?;
        if self.eat("**") {
            let x = Ex::Binary("**", Box::new(a), Box::new(self.factor()?));
            return Ok(self.from(at, x));
        }
        Ok(a)
    }
    fn primary(&mut self) -> Res<Ex> {
        let at = self.i;
        let mut a = self.atom()?;
        loop {
            if self.eat(".") {
                a = Ex::Attr(Box::new(a), self.name()?);
            } else if self.eat("[") {
                let mut xs = vec![self.slice()?];
                let mut many = false;
                while self.eat(",") {
                    many = true;
                    if self.is("]") {
                        break;
                    }
                    xs.push(self.slice()?);
                }
                self.need("]")?;
                a = Ex::Index(Box::new(a), Box::new(if many { Ex::Tuple(xs) } else { xs.pop().unwrap() }));
            } else if self.eat("(") {
                a = self.call(a)?;
            } else {
                return Ok(a);
            }
            a = self.from(at, a);
        }
    }
    fn slice(&mut self) -> Res<Ex> {
        let mut parts = vec![];
        let first = if self.is(":") { None } else { Some(self.named()?) };
        if !self.is(":") {
            return first.ok_or(Syntax);
        }
        parts.push(first);
        while parts.len() < 3 && self.eat(":") {
            let end = self.is(":") || self.is("]") || self.is(",");
            parts.push(if end { None } else { Some(self.expr()?) });
        }
        Ok(Ex::Slice(parts))
    }
    fn call(&mut self, f: Ex) -> Res<Ex> {
        let at = self.i - 1;
        let (mut args, mut named): (Vec<Ex>, Vec<(Option<String>, Ex)>) = (vec![], vec![]);
        while !self.eat(")") {
            if self.eat("**") {
                named.push((None, self.expr()?));
            } else if self.eat("*") {
                if named.iter().any(|x| x.0.is_none()) {
                    return Err(Syntax);
                }
                args.push(Ex::Star(Box::new(self.expr()?)));
            } else if matches!((&self.t[self.i], &self.t[self.i + 1]), (Tok::Name(_), Tok::Op("="))) {
                let n = self.name()?;
                self.i += 1;
                named.push((Some(n), self.expr()?));
            } else {
                if !named.is_empty() {
                    return Err(Syntax);
                }
                let x = self.named()?;
                if self.is("for") || self.is("async") {
                    let x = self.loops('(', x, None)?;
                    // a generator without brackets has to stand alone
                    if !args.is_empty() {
                        return Err(Syntax);
                    }
                    self.need(")")?;
                    let x = self.from(at, x);
                    return Ok(Ex::Call(Box::new(f), vec![x], named));
                }
                args.push(x);
            }
            if !self.eat(",") && !self.is(")") {
                return Err(Syntax);
            }
        }
        Ok(Ex::Call(Box::new(f), args, named))
    }
    fn loops(&mut self, open: char, x: Ex, v: Option<Ex>) -> Res<Ex> {
        if matches!(x.bare(), Ex::Star(_)) {
            return Err(Syntax);
        }
        let mut out = vec![];
        loop {
            self.eat("async");
            if !self.eat("for") {
                break;
            }
            let mut to = vec![self.target()?];
            let mut many = false;
            while self.eat(",") {
                many = true;
                if self.is("in") {
                    break;
                }
                to.push(self.target()?);
            }
            self.need("in")?;
            let from = self.or()?;
            let mut ifs = vec![];
            while self.eat("if") {
                ifs.push(self.or()?);
            }
            out.push((if many { Ex::Tuple(to) } else { to.pop().unwrap() }, from, ifs));
        }
        if out.is_empty() {
            return Err(Syntax);
        }
        Ok(Ex::Comp(open, Box::new(x), v.map(Box::new), out))
    }
    fn target(&mut self) -> Res<Ex> {
        fn ok(x: &Ex) -> bool {
            match x.bare() {
                Ex::Name(_) | Ex::Attr(..) | Ex::Index(..) => true,
                Ex::Tuple(xs) | Ex::List(xs) => xs.iter().all(ok),
                Ex::Star(x) => ok(x),
                _ => false,
            }
        }
        let star = self.eat("*");
        let x = self.primary()?;
        if !ok(&x) {
            return Err(Syntax);
        }
        Ok(if star { Ex::Star(Box::new(x)) } else { x })
    }
    fn atom(&mut self) -> Res<Ex> {
        let at = self.i;
        let x = self.inside()?;
        Ok(if matches!(x, Ex::At(..)) { x } else { self.from(at, x) })
    }
    fn inside(&mut self) -> Res<Ex> {
        let t = self.t[self.i].clone();
        self.i += 1;
        Ok(match t {
            Tok::Name(n) => Ex::Name(n),
            Tok::Num(v) => Ex::Val(v),
            Tok::Key("True") => Ex::Val(Val::Bool(true)),
            Tok::Key("False") => Ex::Val(Val::Bool(false)),
            Tok::Key("None") => Ex::Val(Val::None),
            Tok::Op("...") => Ex::Val(Val::Other("Ellipsis".into())),
            Tok::Str(_) | Tok::Bytes | Tok::Format => {
                self.i -= 1;
                let (mut s, mut bytes, mut text, mut format) = (String::new(), false, false, false);
                loop {
                    match &self.t[self.i] {
                        Tok::Str(x) => {
                            text = true;
                            s += x;
                        }
                        Tok::Bytes => bytes = true,
                        Tok::Format => {
                            text = true;
                            format = true;
                        }
                        _ => break,
                    }
                    self.i += 1;
                }
                if bytes && text {
                    return Err(Syntax);
                }
                if bytes {
                    Ex::Val(Val::Other("b''".into()))
                } else if format {
                    Ex::Format
                } else {
                    Ex::Val(Val::Str(s))
                }
            }
            Tok::Op("(") => {
                if self.eat(")") {
                    return Ok(Ex::Tuple(vec![]));
                }
                let x = self.starred()?;
                if self.is("for") || self.is("async") {
                    let x = self.loops('(', x, None)?;
                    self.need(")")?;
                    return Ok(x);
                }
                if self.eat(")") {
                    return if matches!(x.bare(), Ex::Star(_)) { Err(Syntax) } else { Ok(x) };
                }
                Ex::Tuple(self.items(x, ")")?)
            }
            Tok::Op("[") => {
                if self.eat("]") {
                    return Ok(Ex::List(vec![]));
                }
                let x = self.starred()?;
                if self.is("for") || self.is("async") {
                    let x = self.loops('[', x, None)?;
                    self.need("]")?;
                    return Ok(x);
                }
                Ex::List(self.items(x, "]")?)
            }
            Tok::Op("{") => {
                if self.eat("}") {
                    return Ok(Ex::Dict(vec![]));
                }
                if !self.is("**") {
                    let x = self.starred()?;
                    if !self.is(":") {
                        if self.is("for") || self.is("async") {
                            let x = self.loops('{', x, None)?;
                            self.need("}")?;
                            return Ok(x);
                        }
                        return Ok(Ex::Set(self.items(x, "}")?));
                    }
                    if matches!(x.bare(), Ex::Star(_) | Ex::Walrus(..)) {
                        return Err(Syntax);
                    }
                    self.i += 1;
                    let v = self.expr()?;
                    if self.is("for") || self.is("async") {
                        let x = self.loops(':', x, Some(v))?;
                        self.need("}")?;
                        return Ok(x);
                    }
                    return self.pairs(vec![(Some(x), v)]);
                }
                self.pairs(vec![])?
            }
            _ => return Err(Syntax),
        })
    }
    fn items(&mut self, x: Ex, close: &str) -> Res<Vec<Ex>> {
        let mut xs = vec![x];
        while !self.eat(close) {
            self.need(",")?;
            if self.eat(close) {
                break;
            }
            xs.push(self.starred()?);
        }
        Ok(xs)
    }
    fn pairs(&mut self, mut xs: Vec<(Option<Ex>, Ex)>) -> Res<Ex> {
        while !self.eat("}") {
            if !xs.is_empty() {
                self.need(",")?;
                if self.eat("}") {
                    break;
                }
            }
            if self.eat("**") {
                xs.push((None, self.left(0)?));
            } else {
                let k = self.expr()?;
                self.need(":")?;
                xs.push((Some(k), self.expr()?));
            }
        }
        Ok(Ex::Dict(xs))
    }
}

/// ast.parse(s, mode="eval")
pub fn parse(s: &str) -> Res<Ex> {
    read(s, false)
}
/// The same, with the place of every expression, in characters.
pub fn placed(s: &str) -> Res<Ex> {
    read(s, true)
}
fn read(s: &str, mark: bool) -> Res<Ex> {
    if s.starts_with([' ', '\t']) {
        return Err(Syntax);
    }
    let (t, at) = tokens(s)?;
    let mut p = P { t, at, mark, i: 0, deep: 0 };
    let x = p.many()?;
    if p.t[p.i] == Tok::End {
        Ok(x)
    } else {
        Err(Syntax)
    }
}

/// The value of an expression without names in it, as ast.literal_eval has it.
pub fn literal(x: &Ex) -> Option<Val> {
    let all = |xs: &[Ex]| xs.iter().map(literal).collect::<Option<Vec<_>>>();
    Some(match x.bare() {
        Ex::Val(v) => v.clone(),
        Ex::Tuple(xs) => Val::Tuple(all(xs)?),
        Ex::List(xs) => Val::List(all(xs)?),
        Ex::Set(xs) => Val::Set(all(xs)?),
        Ex::Dict(xs) => Val::Dict(xs.iter().map(|(k, v)| Some((literal(k.as_ref()?)?, literal(v)?))).collect::<Option<_>>()?),
        Ex::Call(f, a, k) if a.is_empty() && k.is_empty() && **f == Ex::Name("set".into()) => Val::Set(vec![]),
        Ex::Unary(o, x) if matches!(*o, "+" | "-") => match (literal(x)?, *o) {
            (v @ (Val::Int(_) | Val::Big(_) | Val::Float(_)), "+") => v,
            (Val::Int(i), _) => Val::Int(-i),
            (Val::Float(f), _) => Val::Float(-f),
            (Val::Big(s), _) => Val::Big(s.strip_prefix('-').map_or(format!("-{s}"), String::from)),
            (Val::Other(s), _) if s.ends_with('j') => Val::Other(format!("{o}{s}")),
            _ => return None,
        },
        Ex::Binary(o, a, b) if matches!(*o, "+" | "-") => match (literal(a)?, literal(b)?) {
            (Val::Int(_) | Val::Big(_) | Val::Float(_), Val::Other(s)) if s.ends_with('j') => Val::Other(s),
            _ => return None,
        },
        _ => return None,
    })
}
/// ast.literal_eval(s)
pub fn eval(s: &str) -> Option<Val> {
    literal(&parse(s.trim_start_matches([' ', '\t'])).ok()?)
}
