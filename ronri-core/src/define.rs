//! def and class: arguments and calculations that can be used again.
//!
//!     def significant(data, key, alpha=0.05):              a value, for conditions and \val
//!         return data["p", key] < alpha
//!
//!     def difference(data: program, key, fair: assumption "Were the groups alike?") -> claim:
//!         assert data["n"] >= 20, "Is the sample large enough?"
//!         if significant(data, key):                       the result decides what follows
//!             data ->[fair] return
//!         else:
//!             data -> not return
//!
//! A def sees its parameters and nothing else, and has to stand above its first use, so it cannot call itself.
//! Everything is replaced by its content when it is used: what the checker sees are ordinary inferences and expressions.
use crate::logic::{self, Form, Wrong};
use crate::map::Map;
use crate::model::*;
use crate::parser::rules_of;
use crate::py;
use crate::re;
use crate::re::Re;
use crate::table::{opens, FUNCS};
use crate::text::*;
use crate::units::{spell, Problem};
use std::collections::BTreeSet;
use std::rc::Rc;

/// Names inside a def.
fn name() -> &'static Re {
    re!(r#""[^"]*"|'[^']*'|(?<![\w.:])([^\W\d]\w*(?:\.\w+)*)"#)
}
/// Names in the paper, which may contain : . and -
pub fn long() -> &'static Re {
    re!(r#""[^"]*"|'[^']*'|(?<![\w.])([^\W\d](?:[\w:.\-]*\w)?)"#)
}
/// unit stats["speed"]: m/s
pub fn measure() -> &'static Re {
    re!(r"^unit\s+(\S(?:.*\S)?)\s*[:：]\s*(\S.*)$")
}
pub const VALUES: &[&str] = &["value", "number", "text"];
const SYNTAX: &[&str] = &["and", "or", "not", "if", "else", "for", "in", "True", "False", "true", "false"];

/// What is wrong with a def: code, message, line, notes.
#[derive(Clone, Debug)]
pub struct Fail {
    pub code: &'static str,
    pub msg: String,
    pub line: usize,
    pub notes: Vec<String>,
}
impl From<Wrong> for Fail {
    fn from(w: Wrong) -> Fail {
        Fail { code: "syntax", msg: w.0, line: 0, notes: vec![] }
    }
}
fn fail<T>(code: &'static str, msg: impl Into<String>, line: usize, note: impl Into<String>) -> Result<T, Fail> {
    Err(Fail { code, msg: msg.into(), line, notes: vec![note.into()] })
}

/// Split at commas that stand outside of brackets and quotes.
pub fn split(text: &str) -> Vec<String> {
    split_at(text, &[',', '、'])
}
fn split_at(text: &str, at: &[char]) -> Vec<String> {
    let (mut out, mut depth, mut quote, mut before) = (vec![String::new()], 0, None, ' ');
    for c in text.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' && !is_alnum(before) {
            quote = Some(c);
        } else if "([{".contains(c) {
            depth += 1;
        } else if ")]}".contains(c) {
            depth -= 1;
        } else if at.contains(&c) && depth <= 0 {
            out.push(String::new());
            before = c;
            continue;
        }
        before = c;
        out.last_mut().unwrap().push(c);
    }
    out.iter().map(|x| strip(x).to_string()).filter(|x| !x.is_empty()).collect()
}

/// Position of the bracket that closes the one at i.
pub fn closing(t: &[char], i: usize) -> Option<usize> {
    let (mut depth, mut quote) = (0, None);
    for (k, &c) in t.iter().enumerate().skip(i) {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if "([{".contains(c) => depth += 1,
            None if ")]}".contains(c) => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            None => {}
        }
    }
    None
}

pub fn wrap(value: &str) -> String {
    let whole = re!(r#"^(?:[^\W\d](?:[\w:.\-]*\w)?(?:\[[^\[\]()]*\])?|"[^"]*"|'[^']*'|\d+(?:\.\d+)?|to\([^()]*\))$"#);
    if whole.mat(value).is_some() {
        value.into()
    } else {
        format!("({value})")
    }
}

/// All of them, with no more parentheses than needed.
pub fn together(conditions: &[String]) -> String {
    if conditions.len() == 1 {
        return conditions[0].clone();
    }
    let loose = |c: &str| re!(r"\b(?:or|if|not|for)\b").is(&re!(r#""[^"]*"|'[^']*'"#).sub(c, ""));
    conditions.iter().map(|c| if loose(c) { wrap(c) } else { c.clone() }).collect::<Vec<_>>().join(" and ")
}

pub fn an(word: &str) -> String {
    let vowel = word.chars().next().is_none_or(|c| "aeiou".contains(lower1(c)));
    format!("{}{word}", if vowel { "an " } else { "a " })
}

/// Does = follow, as in f(name=...)?
fn assigned(t: &[char], from: usize) -> bool {
    let k = t[from..].iter().position(|c| !is_space(*c)).map_or(t.len(), |k| from + k);
    t.get(k) == Some(&'=') && t.get(k + 1) != Some(&'=')
}

/// Parameters replaced by what was passed for them. The name in f(name=...) stays.
pub fn replace(expr: &str, scope: &Map<String>) -> String {
    let t = ch(expr);
    name().subf(expr, |m| {
        let said = m.s(1);
        let (head, _, rest) = partition(&said, ".");
        match scope.get(head) {
            Some(to) if !rest.is_empty() => format!("{}.{rest}", wrap(to)),
            Some(to) if !assigned(&t, m.end()) => wrap(to),
            _ => m.s(0),
        }
    })
}

/// Every call of a def, and every field of an object, replaced by its content.
pub fn unfold(expr: &str, functions: &Map<Rc<Function>>, values: &Map<String>, pattern: &Re) -> Result<String, Fail> {
    let t = ch(expr);
    let (mut out, mut i) = (String::new(), 0);
    loop {
        let next = pattern.all(&t, i).into_iter().find(|m| m.has(1) && (values.has(&m.s(1)) || functions.has(&m.s(1)) && opens(&t, m.end())));
        let Some(m) = next else {
            out.extend(&t[i..]);
            return Ok(out);
        };
        out.extend(&t[i..m.start()]);
        if let Some(v) = values.get(&m.s(1)) {
            out += &wrap(v);
            i = m.end();
            continue;
        }
        let a = m.end() + t[m.end()..].iter().position(|&c| c == '(').unwrap();
        let Some(b) = closing(&t, a) else {
            return Err(Fail { code: "syntax", msg: format!("a bracket of {}( is not closed", m.s(1)), line: 0, notes: vec![] });
        };
        let f = functions.get(&m.s(1)).unwrap();
        let args = split(&st(&t[a + 1..b])).iter().map(|x| unfold(x, functions, values, pattern)).collect::<Result<Vec<_>, _>>()?;
        let (bound, wrong) = bind(&f.name, &f.params, &args);
        if let Some((msg, notes)) = wrong.into_iter().next() {
            return Err(Fail { code: "type", msg, line: 0, notes });
        }
        let body = replace(&f.body, &bound);
        let alone = strip(&out).is_empty() && t[b + 1..].iter().all(|c| is_space(*c));
        out += &if alone { body } else { wrap(&body) };
        i = b + 1;
    }
}

pub type Complaints = Vec<(String, Vec<String>)>;

/// Arguments by parameter, and everything that is wrong with them.
pub fn bind(name: &str, params: &[Param], args: &[String]) -> (Map<String>, Complaints) {
    let (mut bound, mut wrong): (Map<String>, Complaints) = (Map::new(), vec![]);
    let mut free: Vec<&str> = params.iter().map(|q| q.name.as_str()).collect();
    for arg in args {
        let (key, val) = if let Some(m) = re!(r"([^\W\d]\w*)\s*=(?!=)\s*(.*)$", "s").mat(arg) {
            let key = m.s(1);
            if !params.iter().any(|q| q.name == key) {
                wrong.push((format!("{name} has no parameter \"{key}\""), vec![suggest(&key, params.iter().map(|q| &q.name))]));
                continue;
            }
            (key, strip(&m.s(2)).to_string())
        } else if let Some(k) = free.first() {
            (k.to_string(), arg.clone())
        } else {
            wrong.push((format!("too many arguments for {name}: {arg}"), vec![]));
            continue;
        };
        if bound.has(&key) {
            wrong.push((format!("{name} got \"{key}\" twice"), vec![]));
            continue;
        }
        free.retain(|x| *x != key);
        bound.set(key, val);
    }
    for q in params {
        let ask = if q.question.is_empty() { vec![] } else { vec![format!("critical question: {}", q.question)] };
        match (bound.get(&q.name), &q.default) {
            (None, None) => {
                wrong.push((format!("{name} needs \"{}\" ({})", q.name, kind_name(&q.kind).unwrap_or(&q.kind)), ask));
                continue;
            }
            (None, Some(d)) => bound.set(&q.name, d.clone()),
            (Some(v), _) if q.kind == "number" || q.kind == "text" => {
                let odd = match py::eval(v) {
                    None | Some(py::Val::None) => false,
                    Some(got) => matches!(got, py::Val::Str(_)) != (q.kind == "text"),
                };
                if odd {
                    wrong.push((format!("\"{}\" of {name} must be a {}, but {v} was given", q.name, q.kind), ask));
                }
            }
            _ => {}
        }
        if !q.unit.is_empty() {
            let v = format!("to({}, \"{}\")", bound.get(&q.name).unwrap(), q.unit);
            bound.set(&q.name, v);
        }
    }
    (bound, wrong)
}

/// Line number, indentation, text.
pub type Line = (usize, usize, String);

/// Reads one def or class.
pub struct Definer<'a> {
    p: &'a Paper,
    functions: Map<Rc<Function>>,
    patterns: Map<Rc<Pattern>>,
    /// the formulas inside a def, which are not objects of the paper
    scratch: Map<Form>,
    name: String,
    kinds: Map<String>,
}

fn has(steps: &[Step], what: &str) -> bool {
    steps.iter().any(|s| match s {
        Step::If(cases, _) => what == "if" || cases.iter().any(|c| has(&c.1, what)),
        Step::Let(..) => what == "let",
        Step::Assert(..) => what == "assert",
        Step::Rule(..) => what == "rule",
        Step::Call(..) => what == "call",
        Step::Open(_) => what == "open",
        Step::Value(..) => what == "value",
    })
}
/// assert condition, "message"
pub fn said(text: &str) -> (String, String) {
    let parts = split_at(text, &[',']);
    if parts.len() > 1 && re!(r#""[^"]*""#).full(parts.last().unwrap()).is_some() {
        let last = parts.last().unwrap();
        let head = rstrip(&text[..text.rfind(last.as_str()).unwrap()]).trim_end_matches(',');
        return (rstrip(head).into(), last[1..last.len() - 1].into());
    }
    (text.into(), String::new())
}
/// Can a statement of this kind, or an object of this class, be passed where `want` is asked for?
pub fn fits(kind: &str, want: &str, classes: &Map<Rc<Class>>, of: Option<&String>) -> bool {
    if classes.has(want) {
        return of.is_some_and(|o| o == want || classes.get(o).is_some_and(|c| c.bases.iter().any(|b| b == want)));
    }
    want == "any" || want == kind || is_a(kind) == Some(want)
}
fn or(a: String, b: &str) -> String {
    if a.is_empty() {
        b.into()
    } else {
        a
    }
}

impl<'a> Definer<'a> {
    pub fn new(p: &'a Paper) -> Definer<'a> {
        Definer { p, functions: p.functions.clone(), patterns: p.patterns.clone(), scratch: Map::new(), name: String::new(), kinds: Map::new() }
    }

    // ---- the head ----
    fn params(&self, text: &str, line: usize) -> Result<Vec<Param>, Fail> {
        let mut out: Vec<Param> = vec![];
        for part in split(text) {
            let Some(m) = re!(r#"^([^\W\d]\w*)\s*(?:[:：]\s*(\w+)\s*(?:\[([^\[\]]*)\])?)?\s*(?:"([^"]*)")?\s*(?:=\s*(.+?))?\s*(?:"([^"]*)")?$"#).mat(&part) else {
                return fail("syntax", format!("cannot read the parameter {part}"), line, "example: fair: assumption \"Were the groups alike?\"");
            };
            let kind = or(m.s(2), "value");
            if kind_word(&kind).is_none() && !VALUES.contains(&kind.as_str()) && kind != "any" && !self.p.classes.has(&kind) {
                let all = KIND_WORDS.iter().map(|x| x.0).chain(VALUES.iter().copied()).chain(self.p.classes.keys().map(|x| x.as_str())).chain(["any"]);
                return fail("type", format!("there is no kind called \"{kind}\""), line, suggest(&kind, all));
            }
            let name = m.s(1);
            if out.iter().any(|q| q.name == name) {
                return Err(Fail { code: "duplicate", msg: format!("{name} is a parameter twice"), line, notes: vec![] });
            }
            if let Some(unit) = m.opt(3) {
                if kind != "number" && kind != "value" {
                    return Err(Fail { code: "type", msg: format!("only a number has a unit, and {name} is {}", an(&kind)), line, notes: vec![] });
                }
                self.unit(&unit, line)?;
            }
            out.push(Param { name, kind: kind_word(&kind).unwrap_or(&kind).into(), question: or(m.s(4), &m.s(6)), default: m.opt(5).map(|x| spell(&x)), unit: m.s(3) });
        }
        Ok(out)
    }
    fn unit(&self, text: &str, line: usize) -> Result<(), Fail> {
        match self.p.units.read(text) {
            Ok(_) => Ok(()),
            Err(Problem { msg, hint }) => fail("unit", msg, line, hint),
        }
    }

    pub fn define(&mut self, head: &str, body: Vec<Line>, line: usize, fields: &[Param]) -> Result<Method, Fail> {
        let t = ch(head);
        let m = re!(r"^def\s+([^\W\d]\w*)\s*\(").mat(head);
        let end = m.as_ref().and_then(|m| closing(&t, m.end() - 1));
        let rest = end.and_then(|e| re!(r"\s*(?:->\s*\w+\s*)?[:：]\s*(.*)$", "s").mat(&st(&t[e + 1..])));
        let (Some(m), Some(end), Some(rest)) = (m, end, rest) else {
            return fail("syntax", "this def is not well formed", line, "example: def name(data: evidence, fair: assumption) -> claim:");
        };
        let name = m.s(1);
        let mut lines = if rest.s(1).is_empty() { vec![] } else { vec![(line, 0, rest.s(1))] };
        lines.extend(body);
        if FUNCS.contains(&name.as_str()) {
            return Err(Fail { code: "duplicate", msg: format!("{name} is built in"), line, notes: vec![] });
        }
        let params = self.params(&st(&t[m.end()..end]), line)?;
        if let Some(q) = params.iter().find(|q| q.name == "return" || fields.iter().any(|f| f.name == q.name)) {
            return Err(Fail { code: "duplicate", msg: format!("{} is already a field here", q.name), line, notes: vec![] });
        }
        self.name = name.clone();
        self.kinds = fields.iter().chain(&params).map(|q| (q.name.clone(), q.kind.clone())).collect();
        for q in &params {
            if let Some(d) = &q.default {
                self.names(d, &Map::new(), line)?;
            }
        }
        let steps = if lines.is_empty() { vec![] } else { self.block(&lines, &mut self.kinds.clone())? };
        if steps.is_empty() {
            return Err(Fail { code: "syntax", msg: format!("{name} has no body"), line, notes: vec![] });
        }
        if has(&steps, "value") {
            if ["open", "rule", "call", "assert"].iter().any(|k| has(&steps, k)) {
                return fail("syntax", format!("{name} returns a value, so it cannot also draw inferences"), line, "make two defs, and use the value as a condition");
            }
            let body = self.compile(&steps.iter().collect::<Vec<_>>(), &Map::new(), line)?;
            return Ok(Method::Function(Rc::new(Function { name, params, body, line })));
        }
        if !has(&steps, "rule") && !has(&steps, "call") {
            return fail("syntax", format!("{name} never says what it returns"), line, "end it with  return data[\"p\"] < 0.05  or with  data -> return");
        }
        Ok(Method::Pattern(Rc::new(Pattern { name, params, steps: Rc::new(steps), line, needs: vec![], scope: Map::new() })))
    }

    // ---- the body ----
    /// Checks the names in an expression and puts in the content of other defs.
    fn names(&self, expr: &str, scope: &Map<String>, line: usize) -> Result<String, Fail> {
        let mut expr = spell(expr);
        let t = ch(&expr);
        let bound: BTreeSet<String> = re!(r"\bfor\s+([^\W\d]\w*)\s+in\b").all(&t, 0).iter().map(|m| m.s(1)).collect();
        for m in name().all(&t, 0) {
            let said = m.s(1);
            if said.is_empty() || SYNTAX.contains(&said.as_str()) || bound.contains(&said) || assigned(&t, m.end()) {
                continue;
            }
            let called = opens(&t, m.end());
            let (head, _, rest) = partition(&said, ".");
            let class = if rest.is_empty() { None } else { scope.get(head).and_then(|k| self.p.classes.get(k)) };
            if let Some(c) = class {
                let all = || c.fields.iter().map(|f| &f.name).chain(c.methods.keys());
                if !all().any(|x| x == rest) {
                    return fail("undefined", format!("{} has no {rest}", c.name), line, suggest(rest, all()));
                }
            } else if called && !self.functions.has(&said) && !FUNCS.contains(&said.as_str()) {
                let all = self.functions.keys().map(|x| x.as_str()).chain(FUNCS.iter().copied());
                return fail("undefined", format!("there is no function called {said} above this line"), line, suggest(&said, all));
            } else if !called && !scope.has(&said) {
                return fail("undefined", format!("{said} is not a parameter of {}", self.name), line, or(suggest(&said, scope.keys()), "a def sees only its parameters; pass it in"));
            }
        }
        for v in &bound {
            expr = replace(&expr, &[(v.clone(), format!("{v}_{}", self.name))].into_iter().collect());
        }
        let expr = unfold(&expr, &self.functions, &Map::new(), name()).map_err(|e| Fail { line, ..e })?;
        let flat = name().subf(&expr, |m| if m.has(1) { m.s(0).replace('.', "_") } else { m.s(0) });
        if py::parse(strip(&flat)).is_err() {
            return Err(Fail { code: "syntax", msg: format!("this is not a valid expression: {expr}"), line, notes: vec![] });
        }
        Ok(expr)
    }

    fn block(&mut self, lines: &[Line], scope: &mut Map<String>) -> Result<Vec<Step>, Fail> {
        let mut steps: Vec<Step> = vec![];
        let (mut i, base) = (0, lines.first().map_or(0, |l| l.1));
        while i < lines.len() {
            let (no, indent, text) = &lines[i];
            let no = *no;
            i += 1;
            if *indent > base && !steps.is_empty() {
                return Err(Fail { code: "syntax", msg: format!("this line is indented without a reason: {text}"), line: no, notes: vec![] });
            }
            let Some(m) = re!(r"^(if|elif|else)\b\s*(.*)$").mat(text) else {
                let s = self.step(text, scope, no)?;
                steps.push(s);
                continue;
            };
            let (word, t) = (m.s(1), ch(&m.s(2)));
            let cut = (0..t.len()).find(|&k| (t[k] == ':' || t[k] == '：') && t.get(k + 1).is_none_or(|c| is_space(*c)) && t[..k].iter().filter(|c| **c == '"').count() % 2 == 0);
            let cond = cut.map(|k| strip(&st(&t[..k])).to_string());
            let (Some(cut), Some(cond)) = (cut, cond.filter(|c| (word == "else") == c.is_empty())) else {
                return fail("syntax", format!("this {word} is not well formed"), no, "example:  if data[\"p\"] < 0.05:");
            };
            let after = strip(&st(&t[cut + 1..])).to_string();
            let mut inner: Vec<Line> = if after.is_empty() { vec![] } else { vec![(no, 0, after)] };
            while i < lines.len() && lines[i].1 > *indent {
                inner.push(lines[i].clone());
                i += 1;
            }
            if inner.is_empty() {
                return Err(Fail { code: "syntax", msg: format!("nothing follows this {word}"), line: no, notes: vec![] });
            }
            let cond = if word == "else" { String::new() } else { self.names(&cond, scope, no)? };
            let case = (cond, self.block(&inner, &mut scope.clone())?);
            match steps.last_mut() {
                _ if word == "if" => steps.push(Step::If(vec![case], no)),
                Some(Step::If(cases, _)) if !cases.last().unwrap().0.is_empty() => cases.push(case),
                _ => return Err(Fail { code: "syntax", msg: format!("this {word} belongs to no if"), line: no, notes: vec![] }),
            }
        }
        Ok(steps)
    }

    fn step(&mut self, text: &str, scope: &mut Map<String>, no: usize) -> Result<Step, Fail> {
        if let Some(m) = re!(r"^assert\s+(.+)$").mat(text) {
            let (cond, message) = said(&m.s(1));
            return Ok(Step::Assert(self.names(&cond, scope, no)?, message, no));
        }
        if let Some(m) = re!(r"^return\s*=\s*([^\W\d]\w*(?:\.\w+)?)\s*\((.*)\)$").mat(text) {
            let who = m.s(1);
            let (head, _, rest) = partition(&who, ".");
            let other = self.patterns.get(&who).cloned();
            if other.is_none() {
                let class = scope.get(head).and_then(|k| self.p.classes.get(k));
                if !class.is_some_and(|c| matches!(c.methods.get(rest), Some(Method::Pattern(_)))) {
                    return fail("undefined", format!("there is no argument pattern called {who} above this line"), no, suggest(&who, self.patterns.keys()));
                }
            }
            for x in split(&m.s(2)) {
                self.names(&re!(r"^[^\W\d]\w*\s*=(?!=)").sub(&x, ""), scope, no)?;
            }
            return Ok(Step::Call(other.map_or(Callee::Named(who), Callee::Known), m.s(2), no));
        }
        if text == "pass" {
            return Ok(Step::Open(no));
        }
        if let Some(m) = re!(r"^return\s+(?![=\-~]>)(.+)$").mat(text) {
            return Ok(Step::Value(self.names(&m.s(1), scope, no)?, no));
        }
        if let Some(m) = re!(r"^([^\W\d]\w*)\s*=(?![=>])\s*(.+)$").mat(text) {
            let name = m.s(1);
            if self.kinds.has(&name) || SYNTAX.contains(&name.as_str()) || name == "return" {
                return Err(Fail { code: "duplicate", msg: format!("{name} is already a parameter here"), line: no, notes: vec![] });
            }
            let expr = self.names(&m.s(2), scope, no)?;
            scope.set(&name, "value".into());
            return Ok(Step::Let(name, expr, no));
        }
        let atoms = |text: &str| -> Result<Vec<String>, Wrong> { Ok(if logic::is_formula(text) { logic::atoms(&logic::read(text)?) } else { vec![text.to_string()] }) };
        let mut found = rules_of(text, no, &mut self.scratch)?.unwrap_or_default();
        let mut ok = !found.is_empty();
        for r in &found {
            ok = ok && atoms(&r.target)?.iter().all(|x| x == "return");
        }
        if !ok {
            return Err(Fail { code: "syntax", msg: "a def may only contain lines of the form  premises -> return".into(), line: no, notes: vec!["or  x = ...,  assert ...,  if ...:,  return ...".into()] });
        }
        for r in &mut found {
            let mut used = vec![];
            for y in r.premises.iter().chain(&r.discharge) {
                used.extend(atoms(y)?);
            }
            for x in used {
                let (head, _, rest) = partition(&x, ".");
                let mut kind = scope.get(head).cloned();
                if let Some(c) = kind.as_ref().filter(|_| !rest.is_empty()).and_then(|k| self.p.classes.get(k)) {
                    match c.fields.iter().find(|f| f.name == rest) {
                        Some(f) => kind = Some(f.kind.clone()),
                        None => return fail("undefined", format!("{} has no {rest}", scope.get(head).unwrap()), no, suggest(rest, c.fields.iter().map(|f| &f.name))),
                    }
                }
                let Some(kind) = kind else {
                    return fail("undefined", format!("{x} is not a parameter of {}", self.name), no, suggest(&x, scope.keys()));
                };
                let value = VALUES.contains(&kind.as_str());
                if value || self.p.classes.has(&kind) {
                    let what = if value { "value" } else { &kind };
                    let note = if value { format!("declare it as a statement, for example  {x}: evidence") } else { "name one of its fields".into() };
                    return fail("type", format!("{x} is a {what}, so it cannot support anything"), no, note);
                }
            }
            if !r.when.is_empty() {
                r.when = self.names(&r.when, scope, no)?;
            }
        }
        Ok(Step::Rule(found, no))
    }

    /// The body of a def with a value, as one expression.
    fn compile(&self, steps: &[&Step], scope: &Map<String>, line: usize) -> Result<String, Fail> {
        let mut scope = scope.clone();
        for (k, s) in steps.iter().enumerate() {
            match s {
                Step::Let(name, expr, _) => {
                    let v = replace(expr, &scope);
                    scope.set(name, v);
                }
                Step::Value(expr, _) => return Ok(replace(expr, &scope)),
                Step::If(cases, _) => {
                    let rest = &steps[k + 1..];
                    let mut out = if cases.last().unwrap().0.is_empty() { String::new() } else { self.compile(rest, &scope, line)? };
                    for (cond, inner) in cases.iter().rev() {
                        let all: Vec<&Step> = inner.iter().chain(rest.iter().copied()).collect();
                        let value = self.compile(&all, &scope, line)?;
                        out = if cond.is_empty() { value } else { format!("({value}) if ({}) else ({out})", replace(cond, &scope)) };
                    }
                    return Ok(out);
                }
                _ => {}
            }
        }
        Err(Fail { code: "syntax", msg: format!("{} does not return a value in every case", self.name), line, notes: vec![] })
    }

    // ---- class ----
    fn learn(&mut self, name: &str, m: &Method) {
        match m {
            Method::Function(f) => self.functions.set(name, f.clone()),
            Method::Pattern(p) => self.patterns.set(name, p.clone()),
        }
    }
    pub fn define_class(&mut self, head: &str, body: Vec<Line>, line: usize) -> Result<Class, Fail> {
        let Some(m) = re!(r"^class\s+([^\W\d]\w*)\s*(?:\(\s*(\w*)\s*\))?\s*[:：]$").mat(head) else {
            return fail("syntax", "this class is not well formed", line, "example:  class Experiment:  or  class Trial(Experiment):");
        };
        let (name, from) = (m.s(1), m.s(2));
        let base = self.p.classes.get(&from).cloned();
        if !from.is_empty() && base.is_none() {
            return fail("undefined", format!("there is no class called {from} above this line"), line, suggest(&from, self.p.classes.keys()));
        }
        if kind_word(&name).is_some() || VALUES.contains(&name.as_str()) || name == "any" {
            return Err(Fail { code: "duplicate", msg: format!("{name} is already a kind"), line, notes: vec![] });
        }
        let mut c = match &base {
            Some(b) => Class { bases: [from].into_iter().chain(b.bases.iter().cloned()).collect(), ..(**b).clone() },
            None => Class { name: String::new(), fields: vec![], asserts: vec![], methods: Map::new(), line, bases: vec![], units: vec![] },
        };
        (c.name, c.line) = (name.clone(), line);
        if body.is_empty() {
            return Err(Fail { code: "syntax", msg: format!("{name} has no body"), line, notes: vec![] });
        }
        let (mut i, indent) = (0, body[0].1);
        let mut blocks: Vec<(usize, String, Vec<Line>)> = vec![];
        while i < body.len() {
            let (no, _, text) = body[i].clone();
            i += 1;
            let mut inner = vec![];
            while i < body.len() && body[i].1 > indent {
                inner.push(body[i].clone());
                i += 1;
            }
            blocks.push((no, text, inner));
        }
        for (no, text, inner) in &blocks {
            if ["def ", "assert ", "unit "].iter().any(|w| text.starts_with(w)) || text == "pass" {
                continue;
            }
            let mut q = self.params(text, *no)?;
            if !inner.is_empty() || q.len() != 1 {
                return fail("syntax", format!("a class may only contain fields, assert, unit and def, not: {text}"), *no, "example:  fair: assumption \"Were the groups alike?\"");
            }
            c.fields.retain(|f| f.name != q[0].name);
            c.fields.append(&mut q);
        }
        let kinds: Map<String> = c.fields.iter().map(|f| (f.name.clone(), f.kind.clone())).collect();
        self.name = name.clone();
        self.kinds = kinds.clone();
        for (k, v) in c.methods.iter() {
            self.learn(k, v); // what the methods of the base are called with is known already
        }
        for (no, text, inner) in blocks {
            if let Some(rest) = text.strip_prefix("assert ") {
                self.name = name.clone();
                let (cond, message) = said(rest);
                c.asserts.push((self.names(&cond, &kinds, no)?, message, no));
            } else if text.starts_with("unit ") {
                let Some(m) = measure().mat(&text) else {
                    return fail("syntax", format!("cannot read this line: {text}"), no, "example:  unit data[\"speed\"]: m/s");
                };
                self.unit(&m.s(2), no)?;
                for x in split(&m.s(1)) {
                    c.units.push((no, self.names(&x, &kinds, no)?, m.s(2)));
                }
            } else if text.starts_with("def ") {
                let fields = c.fields.clone();
                let made = self.define(&text, inner, no, &fields)?;
                let called = match &made {
                    Method::Function(f) => f.name.clone(),
                    Method::Pattern(p) => p.name.clone(),
                };
                self.learn(&called, &made);
                c.methods.set(called, made);
            }
        }
        Ok(c)
    }
}
