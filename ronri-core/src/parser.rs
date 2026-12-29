//! The logic language, and the plain-text .ronri notation built on it.
//!
//! Logic lines are the same wherever they appear: in a LaTeX `logic` environment or in a .ronri file.
//! Parsing never stops at an error; everything that is wrong is reported.
use crate::define::{an, bind, fits, measure, replace, said, split, together, Definer, Fail, Line, VALUES};
use crate::logic::{self, atoms, expand, is_formula, Form, Names, Wrong, CONNECTIVES};
use crate::map::Map;
use crate::model::*;
use crate::parts::{absolute, Disk};
use crate::py::{self, Ex, Val};
use crate::re;
use crate::re::Re;
use crate::table::bare;
use crate::tex;
use crate::text::*;
use std::collections::HashSet;
use std::rc::Rc;

#[macro_export]
macro_rules! id {
    () => {
        r"[^\W\d](?:[\w:.\-]*\w)?"
    };
}
/// C1, fig:recall-rate, prior.A1
pub fn id() -> &'static Re {
    re!(id!())
}
pub const ATTRS: &[&str] = &["source", "cite", "answers", "under", "negates", "concede"];
/// what makes a statement true or false
pub const GROUNDS: &[&str] = &["cite", "test", "judged", "by", "on", "why", "seen"];
const WHOLE: &[&str] = &["test", "by", "on", "why"]; // one value, commas and all
const STD: &str = include_str!("std.ronri");

/// The standard argument patterns.
pub fn shelf() -> Rc<Paper> {
    thread_local! {
        static SHELF: Rc<Paper> = Rc::new(parse("/std.ronri", Some(STD), &[], &crate::parts::Real).unwrap());
    }
    SHELF.with(|s| s.clone())
}

/// Comments start with # or, in LaTeX, with %.
pub fn strip_comment(line: &str) -> String {
    if !line.contains(['#', '%']) {
        return rstrip(line).into();
    }
    rstrip(&re!(r"(?:^|\s+)(?:#|%).*$").sub(line, "")).into()
}
/// How far a line is indented, with tabs every four columns.
fn indentation(line: &str) -> usize {
    line.chars().take_while(|c| is_space(*c)).fold(0, |n, c| if c == '\t' { n + 4 - n % 4 } else { n + 1 })
}
fn first_id(text: &str) -> Vec<String> {
    let t = ch(text);
    id().all(&t, 0).iter().map(|m| m.s(0)).collect()
}

/// lambda A1: C1, C2 ->[A3] C4 when …
pub fn arrow_line() -> &'static Re {
    re!(r"^(?:lambda\s+(.+?)\s*:\s+)?(\.\.\.|.+?)\s*(?<!<)(=>|->|~>)\s*(?:\[([^\]]*)\])?\s*(.+?)(?:\s+when\s+(.+))?$")
}
/// A line with an arrow. Formulas on either side become objects of the paper.
pub fn rules_of(line: &str, no: usize, forms: &mut Map<Form>) -> Result<Option<Vec<Rule>>, Wrong> {
    let Some(m) = arrow_line().mat(line) else {
        return Ok(None);
    };
    let mut names = Names::new(forms);
    // A and B are simply two statements; every other formula is one object
    let mut objects = |text: &str| -> Result<Option<Vec<String>>, Wrong> {
        if id().full(text).is_some() && !CONNECTIVES.contains(&text) {
            return Ok(Some(vec![text.into()]));
        }
        if !is_formula(text) {
            return Ok(None);
        }
        let f = logic::read(text)?;
        Ok(Some(match &f {
            Form::Op("and", xs) => xs.iter().map(|x| names.add(forms, x)).collect(),
            _ => vec![names.add(forms, &f)],
        }))
    };
    let (hole, under) = (m.s(2) == "...", split(&m.s(4)));
    let mut left = vec![];
    if !hole {
        for x in split(&m.s(2)) {
            left.push(objects(&x)?);
        }
    }
    let right = objects(&m.s(5))?;
    let (Some(left), Some(right)) = (left.into_iter().collect::<Option<Vec<_>>>(), right) else {
        return Ok(None);
    };
    if !hole && left.is_empty() {
        return Ok(None);
    }
    let premises = once(left.into_iter().flatten().chain(under.iter().cloned()));
    let made = |target| Rule { premises: premises.clone(), target, strength: arrow(&m.s(3)), line: no, discharge: split(&m.s(1)), hole, when: m.s(6), labels: under.clone(), ..Rule::default() };
    Ok(Some(right.into_iter().map(made).collect()))
}

/// Reads logic lines into a paper, then resolves the names they use.
pub struct Reader<'d> {
    pub disk: &'d dyn Disk,
    pub path: String,
    stack: Vec<String>,
    pub p: Paper,
    calls: Vec<(usize, String, String, String)>,
    bases: Vec<(usize, String, String)>,
    /// values and their units
    said: Vec<(usize, String, String)>,
    /// definitions with an error, which is reported once
    broken: HashSet<String>,
}

/// What stays the same while the steps of a pattern are carried out.
struct Doing<'a> {
    pat: &'a Pattern,
    target: &'a str,
    no: usize,
    via: &'a str,
    needs: &'a [String],
    call: &'a str,
}

fn notes(xs: &[&str]) -> Vec<String> {
    xs.iter().filter(|x| !x.is_empty()).map(|x| x.to_string()).collect()
}

impl<'d> Reader<'d> {
    pub fn new(path: &str, text: &str, stack: &[String], disk: &'d dyn Disk) -> Reader<'d> {
        let whole = absolute(path);
        let mut stack = stack.to_vec();
        stack.push(whole.clone());
        Reader { disk, path: whole, stack, p: Paper { path: path.into(), text: text.into(), ..Paper::default() }, calls: vec![], bases: vec![], said: vec![], broken: HashSet::new() }
    }
    fn tell(&mut self, level: &'static str, code: &str, msg: String, line: usize, notes: Vec<String>) {
        self.p.diags.push(Diag { level, code: code.into(), msg, line, notes, nodes: vec![], fix: None });
    }
    pub fn error(&mut self, code: &str, msg: impl Into<String>, line: usize, more: &[&str]) {
        self.tell("error", code, msg.into(), line, notes(more));
    }
    pub fn warn(&mut self, code: &str, msg: impl Into<String>, line: usize, more: &[&str]) {
        self.tell("warning", code, msg.into(), line, notes(more));
    }

    // ---- logic lines ----
    pub fn logic(&mut self, lines: &[(usize, String)], more: &[&str]) {
        let mut i = 0;
        while i < lines.len() {
            let (no, raw) = &lines[i];
            let no = *no;
            i += 1;
            let mut line = strip_comment(strip(raw));
            if line.is_empty() {
                continue;
            }
            if re!(r"(?:def|class)\s").mat(&line).is_some() {
                while line.matches('(').count() > line.matches(')').count() && i < lines.len() {
                    line += " ";
                    line += &strip_comment(strip(&lines[i].1));
                    i += 1;
                }
                let deep = |x: &str| x.chars().take_while(|c| is_space(*c)).count();
                let (mut body, indent) = (vec![], deep(raw));
                while i < lines.len() && (strip(&lines[i].1).is_empty() || deep(&lines[i].1) > indent) {
                    let text = strip_comment(&lines[i].1);
                    if !strip(&text).is_empty() {
                        body.push((lines[i].0, indentation(&text), strip(&text).to_string()));
                    }
                    i += 1;
                }
                self.define(&line, body, no);
            } else if !self.statement(&line, no) {
                let words = ["lambda", "def", "class", "from", "assert", "code", "basis", "unit"];
                let hint = suggest(fields(&line)[0], words.iter().chain(more));
                self.error("syntax", format!("cannot read this line: {line}"), no, &[if hint.is_empty() { "expected something like  E1, E2 -> C1" } else { &hint }]);
            }
        }
    }

    fn statement(&mut self, line: &str, no: usize) -> bool {
        if let Some(m) = re!(r#"^from\s+(?:"([^"]+)"|(std))\s+import\s+(.+)$"#).mat(line) {
            self.import(m.opt(1), &split(&m.s(3)), no);
        } else if let Some(m) = re!(r"^assert\s+(.+)$").mat(line) {
            let (expr, why) = said(&m.s(1));
            self.p.asserts.push((no, expr));
            if !why.is_empty() {
                self.p.reason(no, None, why);
            }
        } else if let Some(m) = re!(concat!(r"^code\s+(", id!(), r")\s*=\s*run\s*\((.*)\)$")).mat(line) {
            self.program(&m.s(1), &m.s(2), no);
        } else if let Some(m) = re!(concat!(r"^basis\s+(", id!(), r")\s*:\s+(.+)$")).mat(line) {
            self.bases.push((no, m.s(1), m.s(2)));
        } else if re!(r"unit\s").mat(line).is_some() {
            self.unit(line, no);
        } else if let Some(m) = re!(concat!("^(", id!(), r")\s+-x\s+(", id!(), ")$")).mat(line) {
            self.p.attacks.push(Attack { src: m.s(1), dst: m.s(2), line: no });
        } else if let Some(m) = re!(concat!("^(", id!(), r")\s*=\s*(", id!(), r")\s*\((.*)\)$")).mat(line) {
            self.calls.push((no, m.s(1), m.s(2), m.s(3)));
        } else {
            let rules = rules_of(line, no, &mut self.p.formulas).and_then(|r| match r {
                Some(r) if !r.is_empty() => Ok(Some(r)),
                _ => self.declared(line, no),
            });
            match rules {
                Ok(Some(r)) => self.p.rules.extend(r),
                Ok(None) => return false,
                Err(e) => self.error("syntax", e.0, no, &[]),
            }
        }
        true
    }

    /// unit stats["speed"], stats["low"]: m/s   or a unit of the paper's own:  unit words   unit session = 45 min
    fn unit(&mut self, line: &str, no: usize) {
        if let Some(m) = measure().mat(line) {
            self.said.extend(split(&m.s(1)).into_iter().map(|x| (no, x, m.s(2))));
            return;
        }
        let own = re!(r"^unit\s+([^\W\d]\w*(?:\s*,\s*[^\W\d]\w*)*)(?:\s*=\s*(.+))?$").mat(line);
        let Some(own) = own.filter(|m| !(m.has(2) && m.s(1).contains(','))) else {
            let percent = re!(r"[:：]\s*$").is(line);
            let hint = if percent { "write a percentage as \\% or percent, since % begins a comment" } else { "examples:  unit stats[\"speed\"]: m/s    unit words    unit session = 45 min" };
            self.error("syntax", format!("cannot read this line: {line}"), no, &[hint]);
            return;
        };
        for name in split(&own.s(1)) {
            if let Err(e) = self.p.units.add(&name, &own.s(2)) {
                self.error("unit", e.msg, no, &[&e.hint]);
            }
        }
    }

    fn measure(&mut self) {
        for (no, value, unit) in std::mem::take(&mut self.said) {
            if re!(r"\$[^$]+\$").full(&value).is_some() {
                // a symbol of the formulas
                match self.p.units.read(&unit) {
                    Ok(u) => self.p.symbols.set(canon(&value[1..value.len() - 1]), u),
                    Err(e) => self.error("unit", e.msg, no, &[&e.hint]),
                }
                continue;
            }
            let found = re!(concat!("^(", id!(), r")\s*(?:\[(.*)\])?$")).mat(&bare(&value)).and_then(|m| match py::eval(&format!("[{}]", m.s(2)))? {
                Val::List(xs) => Some((m.s(1), xs.iter().map(Val::text).collect::<Vec<_>>())),
                _ => None,
            });
            let Some((name, path)) = found else {
                self.error("syntax", format!("cannot read which value this is: {value}"), no, &["example:  unit stats[\"speed\"]: m/s"]);
                continue;
            };
            let name = self.p.values_of.get(&name).cloned().unwrap_or(name);
            if !self.p.programs.has(&name) && !self.p.tables.has(&name) {
                if !self.broken.contains(partition(&name, ".").0) {
                    let hint = suggest(&name, self.p.programs.keys().chain(self.p.tables.keys()));
                    self.error("undefined", format!("{name} is not a table or a program in this paper"), no, &[&hint]);
                }
                continue;
            }
            let unit = match self.p.units.read(&unit) {
                Ok(u) => u,
                Err(e) => {
                    self.error("unit", e.msg, no, &[&e.hint]);
                    continue;
                }
            };
            let low = |xs: &[String]| xs.iter().map(|x| x.to_lowercase()).collect::<Vec<_>>();
            match self.p.measures.iter().find(|x| x.name == name && low(&x.path) == low(&path)) {
                Some(other) if !other.unit.same(&unit) => {
                    let msg = format!("{value} is said to be in {unit}, but line {} says {}", other.line, other.unit);
                    self.error("unit", msg, no, &[]);
                }
                Some(_) => {}
                None => self.p.measures.push(Measure { line: no, name, path, unit, text: value }),
            }
        }
    }

    /// code stats = run("recall.py", "--seed", 1, reads="recall.csv", makes="plot.pdf", out="results.json", timeout=60, keep=true)
    fn program(&mut self, name: &str, args: &str, no: usize) {
        const EXAMPLE: &str = "example: code stats = run(\"recall.py\", reads=\"recall.csv\")";
        const OPTIONS: &[&str] = &["reads", "makes", "out", "timeout", "keep", "strength"];
        let value = |x: &Ex| match x {
            Ex::Name(n) if n == "true" || n == "false" => Some(Val::Bool(n == "true")),
            x => py::literal(x),
        };
        let read = || {
            let Ex::Call(_, plain, more) = py::parse(&format!("run({args})")).ok()? else { return None };
            let plain = plain.iter().map(value).collect::<Option<Vec<_>>>()?;
            let more = more.iter().map(|(k, v)| Some((k.clone().unwrap_or_default(), value(v)?))).collect::<Option<Map<_>>>()?;
            Some((plain, more))
        };
        let Some((plain, more)) = read() else {
            return self.error("syntax", format!("cannot read how {name} is run"), no, &[EXAMPLE]);
        };
        let odd = more.keys().find(|k| !OPTIONS.contains(&k.as_str())).cloned().unwrap_or_default();
        let file = match plain.first() {
            Some(Val::Str(s)) if !strip(s).is_empty() && odd.is_empty() => s.clone(),
            _ => {
                let hint = suggest(&odd, OPTIONS);
                let msg = if odd.is_empty() { "run() needs the file of the program first".into() } else { format!("run() has no option \"{odd}\"") };
                return self.error("syntax", msg, no, &[if hint.is_empty() { EXAMPLE } else { &hint }]);
            }
        };
        if self.p.nodes.has(name) || self.p.programs.has(name) {
            return self.error("duplicate", format!("{name} is already defined"), no, &[]);
        }
        let many = |v: Option<&Val>| match v {
            None => vec![],
            Some(Val::List(xs) | Val::Tuple(xs)) => xs.iter().map(Val::text).collect(),
            Some(v) => vec![v.text()],
        };
        let timeout = match more.get("timeout") {
            None => 600.0,
            Some(Val::Int(i)) if *i > 0 => *i as f64,
            Some(Val::Float(f)) if *f > 0.0 => *f,
            Some(Val::Big(s)) if !s.starts_with('-') => s.parse().unwrap_or(600.0),
            _ => {
                self.error("syntax", "timeout= takes a number of seconds", no, &[]);
                600.0
            }
        };
        let said = more.get("strength").map_or("empirical".into(), Val::text);
        let strength = strength_word(&said);
        if strength.is_none() {
            self.error("syntax", format!("there is no strength \"{said}\""), no, &["use strict, empirical or conjecture"]);
        }
        let keep = match more.get("keep") {
            None | Some(Val::None | Val::Bool(false) | Val::Int(0)) => false,
            Some(Val::Str(s)) => !s.is_empty(),
            Some(Val::List(x) | Val::Tuple(x) | Val::Set(x)) => !x.is_empty(),
            Some(Val::Dict(x)) => !x.is_empty(),
            Some(Val::Float(x)) => *x != 0.0,
            Some(_) => true,
        };
        let args: Vec<String> = plain[1..].iter().map(Val::text).collect();
        let text = [&file].into_iter().chain(&args).cloned().collect::<Vec<_>>().join(" ");
        let out = more.get("out").map_or(String::new(), Val::text);
        self.p.programs.set(name, Program { id: name.into(), file, line: no, args, reads: many(more.get("reads")), makes: many(more.get("makes")), out, timeout, keep });
        self.p.nodes.set(name, Node { id: name.into(), kind: "code".into(), text, line: no, strength, env: "code".into(), ..Node::default() });
    }

    pub fn grounds(node: &mut Node, key: &str, val: &str) {
        node.attrs.set(key, if WHOLE.contains(&key) { vec![strip(val).into()] } else { split(val) });
    }

    /// C1 <=> C2, exclusive(H1, H2), one_of(...), C1 or C2: what a line of its own says to hold.
    fn declared(&mut self, line: &str, no: usize) -> Result<Option<Vec<Rule>>, Wrong> {
        let t = ch(line);
        let (body, when) = match re!(r"\s+when\s+").find(&t, 0) {
            Some(m) => (strip(&st(&t[..m.start()])).to_string(), strip(&m.rest()).to_string()),
            None => (line.to_string(), String::new()),
        };
        let same = re!(r"(<=>|<->|<~>)\s*(?:\[([^\]]*)\])?");
        let mark = same.search(&body);
        let text = same.sub(&body, " <=> ");
        if !is_formula(&text) {
            return Ok(None);
        }
        let f = logic::read(&text)?;
        let under = mark.as_ref().map_or(vec![], |m| split(&m.s(2)));
        let mut names = Names::new(&self.p.formulas);
        let parts = match f {
            Form::Op("and", xs) => xs,
            f => vec![f],
        };
        if parts.iter().any(|x| matches!(x, Form::Atom(_) | Form::Op("not" | "and", _))) {
            return Err(Wrong(format!("{body} is concluded from nothing; infer it:  E1 -> {body}")));
        }
        let strength = mark.map_or(3, |m| match m.s(1).as_str() {
            "<->" => 2,
            "<~>" => 1,
            _ => 3,
        });
        let rule = |target| Rule { premises: under.clone(), target, strength, line: no, when: when.clone(), labels: under.clone(), via: Some("declared".into()), fixed: true, ..Rule::default() };
        Ok(Some(parts.iter().map(|x| rule(names.add(&mut self.p.formulas, x))).collect()))
    }

    fn define(&mut self, head: &str, body: Vec<Line>, no: usize) {
        enum Made {
            Class(Class),
            Method(Method),
        }
        let mut d = Definer::new(&self.p);
        let made = if head.starts_with("class") { d.define_class(head, body, no).map(Made::Class) } else { d.define(head, body, no, &[]).map(Made::Method) };
        let made = match made {
            Ok(m) => m,
            Err(Fail { code, msg, line, notes }) => {
                self.error(code, msg, if line > 0 { line } else { no }, &notes.iter().map(|x| x.as_str()).collect::<Vec<_>>());
                self.broken.insert(re!(r"\w+\s+(\w+)").mat(head).map_or(String::new(), |m| m.s(1)));
                return;
            }
        };
        let name = match &made {
            Made::Class(c) => &c.name,
            Made::Method(Method::Function(f)) => &f.name,
            Made::Method(Method::Pattern(p)) => &p.name,
        }
        .clone();
        if self.p.functions.has(&name) || self.p.patterns.has(&name) || self.p.classes.has(&name) {
            return self.error("duplicate", format!("{name} is already defined"), no, &[]);
        }
        match made {
            Made::Class(c) => self.p.classes.set(name, Rc::new(c)),
            Made::Method(Method::Function(f)) => self.p.functions.set(name, f),
            Made::Method(Method::Pattern(p)) => self.p.patterns.set(name, p),
        }
    }

    fn import(&mut self, path: Option<String>, items: &[String], no: usize) {
        let said = path.clone().unwrap_or("std".into());
        let full = absolute(&joined(&folder(&self.path), &path.clone().unwrap_or_default()));
        let sub = if path.is_none() {
            shelf()
        } else {
            if let Some(k) = self.stack.iter().position(|s| *s == full) {
                let round = self.stack[k..].iter().chain([&full]).map(|s| filename(s)).collect::<Vec<_>>().join(" -> ");
                return self.error("import-cycle", "papers rely on each other in a circle", no, &[&round]);
            }
            match parse(&full, None, &self.stack, self.disk) {
                Some(p) => Rc::new(p),
                None => return self.error("import", format!("no such file: {said}"), no, &[]),
            }
        };
        if let Some(d) = sub.diags.iter().find(|d| d.code == "import-cycle") {
            let notes: Vec<&str> = d.notes.iter().map(|x| x.as_str()).collect();
            return self.error("import-cycle", format!("papers rely on each other in a circle, through {said}"), no, &notes);
        }
        let mut result: Option<crate::check::Checker> = None;
        for item in items {
            let Some(m) = re!(concat!("(", id!(), r")(?:\s+as\s+(", id!(), "))?")).full(item) else {
                self.error("syntax", format!("cannot read this import: {item}"), no, &[]);
                continue;
            };
            let name = m.s(1);
            let alias = m.opt(2).unwrap_or(name.clone());
            if let Some(x) = sub.patterns.get(&name) {
                self.p.patterns.set(&alias, x.clone());
            } else if let Some(x) = sub.functions.get(&name) {
                self.p.functions.set(&alias, x.clone());
            } else if let Some(x) = sub.classes.get(&name) {
                self.p.classes.set(&alias, x.clone());
                for b in &x.bases {
                    self.p.classes.keep(b, sub.classes.get(b).unwrap().clone()); // what it inherits from has to be known by name
                }
            } else if !sub.nodes.has(&name) {
                let hint = suggest(&name, sub.nodes.keys().chain(sub.patterns.keys()).chain(sub.functions.keys()).chain(sub.classes.keys()));
                self.error("import", format!("{said} has no {name}"), no, &[&hint]);
                continue;
            } else if self.p.nodes.has(&alias) {
                self.error("duplicate", format!("{alias} is already in use"), no, &[&format!("give it another name:  import {name} as P_{name}")]);
                continue;
            } else {
                let result = result.get_or_insert_with(|| crate::check::check(&sub, self.disk));
                if result.diags.iter().any(|d| d.level == "error") {
                    self.p.diags.push(Diag {
                        level: "error",
                        code: "import".into(),
                        msg: format!("{said} has errors, so {name} cannot be relied on"),
                        line: no,
                        notes: vec![format!("fix {said} first")],
                        nodes: vec![],
                        fix: None,
                    });
                }
                // a statement comes with how far it holds in its own paper
                let from = stem(filename(&full));
                let rename = |a: &String| match a.chars().next() {
                    Some(c @ ('¬' | '?')) => format!("{c}{from}.{}", &a[c.len_utf8()..]),
                    _ => format!("{from}.{a}"),
                };
                let own = result.grades.get(&name).cloned().unwrap_or_default();
                for a in own.iter().flat_map(|g| &g.1) {
                    self.p.extern_.set(rename(a), result.describe(a));
                }
                let grades = if own.is_empty() { vec![(1, [format!("?{alias}")].into())] } else { own.iter().map(|g| (g.0, g.1.iter().map(rename).collect())).collect() };
                let text = &sub.nodes.get(&name).unwrap().text;
                let attrs = [("source".to_string(), vec![from.to_string()])].into_iter().collect();
                self.p.nodes.set(&alias, Node { id: alias.clone(), kind: "given".into(), text: text.clone(), body: text.clone(), line: no, attrs, imported: Some(grades), ..Node::default() });
                continue;
            }
            self.p.units.adopt(&sub.units);
        }
    }

    /// Checked like a function call: arguments, count and kinds.
    fn matched(&mut self, name: &str, params: &[Param], args: &str, no: usize) -> Option<Map<String>> {
        let (mut bound, wrong) = bind(name, params, &split(args));
        let mut ok = wrong.is_empty();
        for (msg, notes) in wrong {
            self.error("type", msg, no, &notes.iter().map(|x| x.as_str()).collect::<Vec<_>>());
        }
        for q in params {
            let Some(v) = bound.get(&q.name).filter(|_| !VALUES.contains(&q.kind.as_str())) else { continue };
            let got = self.p.values_of.get(v).unwrap_or(v).clone();
            bound.set(&q.name, got.clone());
            let kind = self.p.nodes.get(&got).map(|n| n.kind.as_str());
            let of = self.p.objects.get(&got);
            let known = self.p.classes.has(&q.kind);
            if known && of.is_none() || of.is_some() && !known || (kind.is_some() || of.is_some()) && !fits(kind.unwrap_or(""), &q.kind, &self.p.classes, of) {
                let what = of.map(|o| an(o)).or(kind.map(|k| an(kind_name(k).unwrap_or(k)))).unwrap_or("not".into());
                let want = kind_name(&q.kind).map_or_else(|| an(&q.kind), String::from);
                let ask = if q.question.is_empty() { String::new() } else { format!("critical question: {}", q.question) };
                self.error("type", format!("\"{}\" of {name} must be {want}, but {got} is {what}", q.name), no, &[&ask]);
                ok = false;
            }
        }
        ok.then_some(bound)
    }

    /// exp1 = Experiment(stats, fair=A1)
    fn build(&mut self, no: usize, name: &str, kind: &str, args: &str) {
        let c = self.p.classes.get(kind).unwrap().clone();
        if self.p.nodes.has(name) || self.p.objects.has(name) {
            return self.error("duplicate", format!("{name} is already in use"), no, &[]);
        }
        let bound = self.matched(kind, &c.fields, args, no);
        self.p.mentioned.extend(first_id(args));
        let Some(bound) = bound else {
            self.broken.insert(name.into());
            return;
        };
        self.p.objects.set(name, kind.into());
        for f in &c.fields {
            self.p.values_of.set(format!("{name}.{}", f.name), bound.get(&f.name).unwrap().clone());
        }
        self.said.extend(c.units.iter().map(|(_, value, unit)| (no, replace(value, &bound), unit.clone())));
        let needs: Vec<String> = c.asserts.iter().map(|x| replace(&x.0, &bound)).collect();
        for (cond, (_, why, _)) in needs.iter().zip(&c.asserts) {
            self.p.asserts.push((no, cond.clone()));
            let why = if why.is_empty() { String::new() } else { format!(": {why}") };
            self.p.reason(no, Some(cond), format!("every {kind} has to satisfy this{why}"));
        }
        for (k, m) in c.methods.iter() {
            let full = format!("{name}.{k}");
            match m {
                Method::Function(f) => {
                    let scope: Map<String> = bound.iter().filter(|x| !f.params.iter().any(|q| q.name == *x.0)).map(|(k, v)| (k.clone(), v.clone())).collect();
                    let body = replace(&f.body, &scope);
                    self.p.functions.set(&full, Rc::new(Function { name: full.clone(), params: f.params.clone(), body, line: f.line }));
                }
                Method::Pattern(p) => {
                    let made = Pattern { name: full.clone(), params: p.params.clone(), steps: p.steps.clone(), line: p.line, needs: needs.clone(), scope: bound.clone() };
                    self.p.patterns.set(&full, Rc::new(made));
                }
            }
        }
    }

    fn poison(&mut self, target: &str, no: usize) {
        self.p.rules.push(Rule { target: target.into(), strength: 3, line: no, hole: true, silent: true, ..Rule::default() });
    }

    fn apply(&mut self, no: usize, target: &str, fname: &str, args: &str) {
        let pat = self.p.patterns.get(fname).cloned();
        let (head, _, rest) = partition(fname, ".");
        let mut bound = None;
        if let Some(pat) = &pat {
            bound = self.matched(fname, &pat.params, args, no);
        } else if !self.broken.contains(head) {
            let owner = self.p.objects.get(head).and_then(|o| self.p.classes.get(o)).cloned();
            if self.p.functions.has(fname) {
                self.error("type", format!("{fname} returns a value, so nothing can be inferred by it alone"), no, &[&format!("use it as a condition:  E -> {target} when {fname}({args})")]);
            } else if let Some(owner) = owner {
                self.error("undefined", format!("{} has no {rest}", owner.name), no, &[&suggest(rest, owner.methods.keys())]);
            } else {
                let hint = suggest(fname, self.p.patterns.keys().chain(self.p.classes.keys()));
                self.error("undefined", format!("there is no argument pattern called {fname}"), no, &[&hint, "standard ones are imported with  from std import controlled_experiment"]);
            }
        }
        let (Some(pat), Some(bound)) = (pat, bound) else {
            self.p.mentioned.extend(first_id(args));
            return self.poison(target, no);
        };
        let call = format!("{no} {target}");
        let d = Doing { pat: &pat, target, no, via: fname, needs: &[], call: &call };
        if let Err(e) = self.perform(&d, bound, &[], &[]) {
            self.error("type", format!("{fname} cannot be used here: {}", e.0), no, &[]);
            self.poison(target, no);
        }
    }

    /// The steps of a pattern, with what was passed to it, as inferences of the paper.
    fn perform(&mut self, d: &Doing, bound: Map<String>, guard: &[String], tests: &[(String, String)]) -> Result<(), Wrong> {
        let mut names = Names::new(&self.p.formulas);
        let mut scope = d.pat.scope.clone();
        for (k, v) in bound.iter() {
            scope.set(k, v.clone());
        }
        self.go(d, &mut names, &d.pat.steps.clone(), &mut scope, guard, tests)
    }

    /// The objects that a side of an arrow stands for once the parameters are filled in.
    fn put(&mut self, names: &mut Names, text: &str, scope: &Map<String>, target: &str) -> Result<Vec<String>, Wrong> {
        let text = id().subf(text, |m| {
            let said = m.s(0);
            let (head, _, rest) = partition(&said, ".");
            let got = match scope.get(head) {
                _ if said == "return" => target.to_string(),
                Some(x) if rest.is_empty() => x.clone(),
                Some(x) => format!("{x}.{rest}"),
                None => said,
            };
            let got = self.p.values_of.get(&got).cloned().unwrap_or(got);
            if id().full(&got).is_some() {
                got
            } else {
                format!("({got})")
            }
        });
        if !is_formula(&text) {
            return Ok(vec![text]);
        }
        Ok(match logic::read(&text)? {
            Form::Op("and", xs) => xs.iter().map(|x| names.add(&mut self.p.formulas, x)).collect(),
            f => vec![names.add(&mut self.p.formulas, &f)],
        })
    }

    fn go(&mut self, d: &Doing, names: &mut Names, steps: &[Step], scope: &mut Map<String>, guard: &[String], tests: &[(String, String)]) -> Result<(), Wrong> {
        let all = |xs: &[String]| if xs.is_empty() { String::new() } else { together(xs) };
        let mut tests = tests.to_vec();
        let needs: Vec<String> = d.needs.iter().chain(&d.pat.needs).cloned().collect();
        for s in steps {
            match s {
                Step::Let(name, expr, _) => {
                    let v = replace(expr, scope);
                    scope.set(name, v);
                }
                Step::Assert(expr, message, _) => tests.push((replace(expr, scope), message.clone())),
                Step::If(cases, _) => {
                    let mut before: Vec<String> = vec![];
                    for (cond, inner) in cases {
                        let cond = if cond.is_empty() { String::new() } else { replace(cond, scope) };
                        let mut case = guard.to_vec();
                        case.extend(before.iter().map(|c| format!("not ({c})")));
                        if !cond.is_empty() {
                            case.push(cond.clone());
                        }
                        self.go(d, names, inner, &mut scope.clone(), &case, &tests)?;
                        before.push(cond);
                    }
                }
                // this case leaves the matter open
                Step::Open(_) => {
                    let open = Rule { target: d.target.into(), strength: 3, line: d.no, hole: true, silent: true, via: Some("open".into()), guard: all(guard), call: d.call.into(), ..Rule::default() };
                    self.p.rules.push(open);
                }
                Step::Call(who, args, _) => {
                    let args = split(args).iter().map(|x| replace(x, scope)).collect::<Vec<_>>().join(", ");
                    let other = match who {
                        Callee::Known(p) => Some(p.clone()),
                        Callee::Named(n) => self.p.patterns.get(&replace(n, scope)).cloned(),
                    };
                    let got = other.and_then(|o| Some((self.matched(&o.name, &o.params, &args, d.no)?, o)));
                    let Some((got, other)) = got else {
                        self.poison(d.target, d.no);
                        continue;
                    };
                    let mut pat = (*other).clone();
                    if pat.scope.is_empty() {
                        pat.scope = scope.iter().filter(|x| d.pat.scope.has(x.0)).map(|(k, v)| (k.clone(), v.clone())).collect();
                    }
                    self.perform(&Doing { pat: &pat, needs: &needs, ..*d }, got, guard, &tests)?;
                }
                Step::Rule(rules, _) => {
                    for r in rules {
                        let mut conds = guard.to_vec();
                        conds.extend(tests.iter().map(|t| t.0.clone()));
                        if !r.when.is_empty() {
                            conds.push(replace(&r.when, scope));
                        }
                        let mut side = |xs: &[String]| -> Result<Vec<String>, Wrong> {
                            let mut out = vec![];
                            for x in xs {
                                out.extend(self.put(names, x, scope, d.target)?);
                            }
                            Ok(out)
                        };
                        let (labels, premises) = (side(&r.labels)?, once(side(&r.premises)?));
                        for target in side(std::slice::from_ref(&r.target))? {
                            let mut discharge = vec![];
                            for x in &r.discharge {
                                discharge.extend(self.put(names, x, scope, d.target)?);
                            }
                            self.p.rules.push(Rule {
                                premises: premises.clone(),
                                target,
                                strength: r.strength,
                                line: d.no,
                                discharge,
                                via: Some(d.via.into()),
                                labels: labels.clone(),
                                when: all(&conds),
                                guard: all(guard),
                                needs: needs.clone(),
                                why: tests.iter().filter(|t| !t.1.is_empty()).map(|t| t.1.clone()).collect::<Vec<_>>().join("; "),
                                call: d.call.into(),
                                ..Rule::default()
                            });
                        }
                    }
                }
                Step::Value(..) => {}
            }
        }
        Ok(())
    }

    // ---- names ----
    fn known(&mut self, name: &str, line: usize) -> bool {
        if self.p.nodes.has(name) {
            return true;
        }
        if let Some(f) = self.p.formulas.get(name) {
            return atoms(f).iter().fold(true, |ok, a| self.known(a, line) && ok);
        }
        if self.broken.contains(partition(name, ".").0) {
            return false;
        }
        if let Some(o) = self.p.objects.get(name) {
            let hint = format!("name one of its fields, such as {name}.{}", self.p.classes.get(o).and_then(|c| c.fields.first()).map_or("", |f| &f.name));
            let msg = format!("{name} is {}, not a statement", an(o));
            self.error("type", msg, line, &[&hint]);
            return false;
        }
        let hint = suggest(name, self.p.nodes.keys().chain(self.p.values_of.keys()));
        self.error("undefined", format!("{name} is not defined"), line, &[&hint]);
        false
    }
    fn kind(&self, name: &str) -> &str {
        self.p.nodes.get(name).map_or("formula", |n| &n.kind)
    }

    pub fn resolve(&mut self) {
        // objects first, whatever the order of the lines
        let (objects, calls): (Vec<_>, Vec<_>) = std::mem::take(&mut self.calls).into_iter().partition(|c| self.p.classes.has(&c.2));
        for (no, name, kind, args) in objects {
            self.build(no, &name, &kind, &args);
        }
        self.measure();
        self.rename();
        for (no, target, fname, args) in &calls {
            self.apply(*no, target, fname, args);
        }
        for (line, name, text) in std::mem::take(&mut self.bases) {
            if !self.known(&name, line) {
                continue;
            }
            for (key, val) in tex::options(&text) {
                match self.p.nodes.get_mut(&name) {
                    Some(n) if GROUNDS.contains(&key.as_str()) && n.kind != "question" => Self::grounds(n, &key, &val),
                    _ => self.error("syntax", format!("{key} says nothing about the truth of {name}"), line, &[&suggest(&key, GROUNDS)]),
                }
            }
        }
        let root = folder(&self.path);
        let place = |a: &str| stem(&normal(&joined(&root, a))).to_string();
        for prog in self.p.programs.values() {
            let makes: Vec<String> = prog.makes.iter().map(|m| place(m)).collect();
            for n in self.p.nodes.values().filter(|n| n.kind == "figure" && !makes.is_empty()) {
                if n.attrs.get("image").is_some_and(|x| x.iter().any(|x| makes.contains(&place(x)))) {
                    self.p.rules.push(Rule { premises: vec![prog.id.clone()], target: n.id.clone(), strength: 3, line: n.line, via: Some("makes".into()), fixed: true, ..Rule::default() });
                }
            }
        }
        for (no, expr) in self.p.asserts.clone() {
            // assert tab:x == stats says where the numbers of the table come from
            let Some(m) = re!(concat!("^(", id!(), r")\s*==\s*(", id!(), r")\s*(?:\[.*\])?$|^(", id!(), r")\s*(?:\[[^=]*\])?\s*==\s*(", id!(), ")$")).mat(&expr) else {
                continue;
            };
            let pair: Vec<String> = (1..5).filter_map(|i| m.opt(i)).collect();
            let (tab, prog) = (pair.iter().find(|x| self.p.tables.has(x)), pair.iter().find(|x| self.p.programs.has(x)));
            if let (Some(tab), Some(prog)) = (tab, prog) {
                if !self.p.matches.has(tab) {
                    self.p.matches.set(tab, expr);
                    self.p.rules.push(Rule { premises: vec![prog.clone()], target: tab.clone(), strength: 3, line: no, via: Some("matches".into()), fixed: true, ..Rule::default() });
                }
            }
        }
        let mut argued: HashSet<String> = self.p.rules.iter().map(|r| r.target.clone()).chain(calls.iter().map(|c| c.1.clone())).collect();
        let mut more = vec![];
        for n in self.p.nodes.values() {
            let guess = matches!(n.kind.as_str(), "claim" | "conclusion" | "hypothesis");
            if !guess && n.kind != "evidence" && n.kind != "equation" || n.imported.is_some() || argued.contains(&n.id) || n.attrs.get("source").is_some_and(|x| !x.is_empty()) {
                continue; // a test beside an argument is one more check, not a way around its assumptions
            }
            let fixed = |premises, strength, via: &str, when: &str| Rule { premises, target: n.id.clone(), strength, line: n.line, via: Some(via.into()), when: when.into(), fixed: true, ..Rule::default() };
            let mut tested = false;
            for expr in n.attrs.get("test").into_iter().flatten() {
                let used: Vec<String> = self.p.words(expr).into_iter().filter(|x| *x != n.id && self.p.nodes.get(x).is_some_and(|n| n.kind == "code" || n.kind == "table")).collect();
                if !used.is_empty() {
                    tested = true;
                    more.push(fixed(used, 3, "test", expr));
                }
            }
            if guess && !tested && n.attrs.get("judged").is_some_and(|x| *x == ["true"]) {
                more.push(fixed(vec![], 1, "judged", "")); // an opinion alone carries no more than a conjecture
            }
        }
        for n in self.p.nodes.values() {
            // source=fig:x says that the evidence is read off that figure
            if n.kind == "evidence" && n.imported.is_none() {
                let shows = |s: &&String| **s != n.id && self.p.nodes.get(s).is_some_and(|x| matches!(x.kind.as_str(), "figure" | "table" | "equation" | "evidence" | "code"));
                let shown: Vec<String> = n.attrs.get("source").into_iter().flatten().filter(shows).cloned().collect();
                if !shown.is_empty() {
                    let strength = n.strength.filter(|s| *s > 0).unwrap_or(2);
                    more.push(Rule { premises: shown, target: n.id.clone(), strength, line: n.line, via: Some("source".into()), fixed: true, ..Rule::default() });
                }
            }
        }
        self.p.rules.append(&mut more);
        argued.clear();
        for (name, f) in self.p.formulas.iter().map(|(k, v)| (k.clone(), v.clone())).collect::<Vec<_>>() {
            let bad = atoms(&f).into_iter().find(|a| self.p.nodes.has(a) && matches!(self.kind(a), "question" | "rebuttal" | "figure" | "table" | "code"));
            let Some(bad) = bad else { continue };
            let uses = |r: &Rule| r.target == name || r.premises.contains(&name);
            let line = self.p.rules.iter().find(|r| uses(r)).map_or(0, |r| r.line);
            let kind = self.kind(&bad).to_string();
            let hint = match kind.as_str() {
                "rebuttal" => format!("answer it with  C -x {bad}"),
                "question" => String::new(),
                _ => "write one line for each alternative".into(),
            };
            self.error("type", format!("{bad} is a {}, so it cannot stand in a formula", kind_name(&kind).unwrap()), line, &[&hint]);
            self.p.rules.retain(|r| !uses(r));
            self.p.mentioned.extend(atoms(&f));
        }
        let mut rules = vec![];
        for mut r in std::mem::take(&mut self.p.rules) {
            let ok = self.known(&r.target, r.line);
            let mut links = true;
            for x in r.premises.iter().chain(&r.discharge) {
                links &= self.known(x, r.line);
            }
            if !ok || !links {
                self.p.mentioned.extend(r.premises.iter().chain(&r.discharge).cloned());
            }
            if !ok {
                continue;
            }
            if !links {
                // reported; assume it holds so that later checks can go on
                (r.premises, r.discharge, r.hole, r.silent) = (vec![], vec![], true, true);
            }
            let kind = self.kind(&r.target).to_string();
            if matches!(kind.as_str(), "question" | "rebuttal" | "given" | "figure" | "table" | "code") && !r.fixed {
                let start = matches!(kind.as_str(), "figure" | "table" | "code");
                let hint = if start { "figures, tables and programs are where arguments start; use them on the left of an arrow" } else { "" };
                self.error("type", format!("{} is a {}, so nothing can be inferred to it", r.target, kind_name(&kind).unwrap()), r.line, &[hint]);
                continue;
            }
            let weak = |s: &Self, x: &str| matches!(s.kind(x), "question" | "rebuttal");
            if let Some(bad) = r.premises.iter().find(|x| weak(self, x)).cloned() {
                let msg = format!("{bad} is a {}, so it cannot support anything", kind_name(self.kind(&bad)).unwrap());
                self.error("type", msg, r.line, &[]);
                r.premises.retain(|x| !weak(self, x));
            }
            for x in r.labels.iter().chain(&r.discharge) {
                if self.p.nodes.get(x).is_some_and(|n| n.kind != "assume") {
                    self.error("type", format!("{x} is not an assumption, so it cannot stand in [ ] or lambda"), r.line, &[]);
                }
            }
            rules.push(r);
        }
        self.p.rules = rules;
        for a in std::mem::take(&mut self.p.attacks) {
            let (src, dst) = (self.known(&a.src, a.line), self.known(&a.dst, a.line));
            if src && dst {
                if self.kind(&a.src) == "question" || self.kind(&a.dst) == "question" {
                    self.error("type", "a question can neither attack nor be attacked", a.line, &[]);
                } else {
                    self.p.attacks.push(a);
                }
            }
        }
        let asked: Vec<(String, usize)> = self.p.nodes.values().filter(|n| n.attrs.has("answers") || n.attrs.has("negates")).map(|n| (n.id.clone(), n.line)).collect();
        for (id, line) in asked {
            for key in ["answers", "negates"] {
                let Some(xs) = self.p.nodes.get(&id).unwrap().attrs.get(key).cloned() else { continue };
                let mut good: Vec<String> = vec![];
                for x in xs {
                    if self.known(&x, line) {
                        good.push(x);
                    }
                }
                for x in good.clone() {
                    let kind = self.kind(&x);
                    if key == "answers" && kind != "question" {
                        let msg = format!("answers= takes a question, but {x} is {}", kind_name(kind).unwrap());
                        self.error("type", msg, line, &[]);
                        let k = good.iter().position(|y| *y == x).unwrap();
                        good.remove(k);
                    }
                }
                self.p.nodes.get_mut(&id).unwrap().attrs.set(key, good);
            }
        }
        let used: HashSet<&String> = self.p.rules.iter().flat_map(|r| r.premises.iter().chain([&r.target])).collect();
        self.p.formulas.retain(|k, _| used.contains(&k.to_string()));
        expand(&mut self.p);
    }

    /// exp1.fair in a line of logic is the assumption that was passed for it.
    fn rename(&mut self) {
        if self.p.values_of.is_empty() {
            return;
        }
        fn swap(f: &Form, real: &Map<String>) -> Form {
            match f {
                Form::Atom(a) => Form::Atom(real.get(a).unwrap_or(a).clone()),
                Form::Op(o, xs) => Form::Op(o, xs.iter().map(|x| swap(x, real)).collect()),
            }
        }
        let mut names = Names::new(&self.p.formulas);
        let (forms, real) = (&mut self.p.formulas, &self.p.values_of);
        let mut one = |name: &mut String| {
            *name = match forms.get(name).cloned() {
                None => real.get(name).unwrap_or(name).clone(),
                Some(f) => names.add(forms, &swap(&f, real)),
            }
        };
        for r in &mut self.p.rules {
            r.premises.iter_mut().for_each(&mut one);
            one(&mut r.target);
            r.labels.iter_mut().for_each(&mut one);
            r.discharge.iter_mut().for_each(&mut one);
        }
    }

    // ---- the .ronri notation: `claim C1: summary`, indented attributes and prose, logic lines at the margin ----
    fn plain(mut self) -> Paper {
        let text = self.p.text.clone();
        let lines: Vec<&str> = text.split('\n').collect();
        let blank = |l: &str| strip(l).is_empty() || l.starts_with(is_space);
        let (mut i, mut section, mut logic, mut open) = (0, None, vec![], 0);
        let count = |l: &str| l.matches('(').count() as i64 - l.matches(')').count() as i64;
        while i < lines.len() {
            let (raw, no) = (lines[i], i + 1);
            i += 1;
            if strip(raw).is_empty() || lstrip(raw).starts_with('#') {
                continue;
            }
            if let Some(m) = declared().mat(raw) {
                let mut body = vec![];
                while i < lines.len() && blank(lines[i]) {
                    if !lstrip(lines[i]).starts_with('#') {
                        body.push((i + 1, strip(lines[i])));
                    }
                    i += 1;
                }
                self.declare(&[m.s(1), m.s(2), m.s(3), m.s(4)], &body, no, section);
                continue;
            }
            if let Some(m) = meta().mat(rstrip(raw)) {
                let val = strip(&m.s(2)).to_string();
                if m.s(1) == "section" {
                    section = Some(self.p.outline.len());
                    self.p.outline.push(Section { level: 1, title: val, line: no, start: -1, ..Section::default() });
                } else {
                    self.p.meta.set(m.s(1), val);
                }
                continue;
            }
            if raw.starts_with(is_space) && logic.is_empty() {
                self.error("syntax", "this indented line belongs to nothing", no, &[]);
                continue;
            }
            logic.push((no, raw.to_string()));
            open += count(raw);
            if raw.starts_with("def ") || raw.starts_with("class ") {
                while i < lines.len() && (blank(lines[i]) || open > 0) {
                    logic.push((i + 1, lines[i].to_string()));
                    open += count(lines[i]);
                    i += 1;
                }
            }
        }
        self.logic(&logic, &KIND_WORDS.iter().map(|x| x.0).collect::<Vec<_>>());
        self.resolve();
        self.p
    }

    fn declare(&mut self, m: &[String; 4], body: &[(usize, &str)], no: usize, section: Option<usize>) {
        let id = m[1].clone();
        let text = strip(strip(&m[3]).trim_end_matches('。')).to_string();
        let mut node = Node { id: id.clone(), kind: kind_word(&m[0]).unwrap().into(), text, line: no, section, ..Node::default() };
        if !m[2].is_empty() {
            node.strength = strength_word(&m[2]);
            if node.strength.is_none() {
                self.error("syntax", format!("there is no strength \"{}\"", m[2]), no, &["use strict, empirical or conjecture"]);
            }
        }
        if let Some(n) = self.p.nodes.get(&id) {
            let msg = format!("{id} is already defined on line {}", n.line);
            return self.error("duplicate", msg, no, &[]);
        }
        if node.text.is_empty() {
            self.error("syntax", format!("{id} has no summary"), no, &[]);
        }
        let mut prose = vec![];
        for (line, text) in body {
            if let Some(a) = re!(r"^([a-z]+)[:：]\s*(\S.*)$").mat(text) {
                let key = a.s(1);
                if ATTRS.contains(&key.as_str()) {
                    node.attrs.keep(&key, vec![]).extend(split(&a.s(2)));
                    continue;
                }
                if key == "test" || key == "judged" {
                    Self::grounds(&mut node, &key, &a.s(2));
                    continue;
                }
                if close(&key, ATTRS, 0.7).is_some() {
                    self.warn("attribute", format!("\"{key}:\" is not an attribute, so it is read as prose"), *line, &[&suggest(&key, ATTRS)]);
                }
            }
            // a prose line that looks like an attribute starts with a backslash
            let special = text.starts_with('\\') && re!(r"^\\*(?:#|(?:answers|cite|concede|negates|source|under)[:：])").mat(text).is_some();
            prose.push(if special { &text[1..] } else { text });
        }
        node.body = strip(&prose.join("\n")).into();
        node.mentions = re!(r"@\{([\w:.\-]+)\}").all(&ch(&format!("{}{}", node.body, node.text)), 0).iter().map(|m| m.s(1)).collect();
        self.p.nodes.set(id, node);
    }
}

/// claim C1 [strict]: …
pub fn declared() -> &'static Re {
    re!(&format!(r"^({})\s+({})\s*(?:\[\s*(\w+)\s*\])?\s*[:：]\s*(.*)$", KIND_WORDS.iter().map(|x| x.0).collect::<Vec<_>>().join("|"), id!()))
}
/// title: …
pub fn meta() -> &'static Re {
    re!(r"^(title|section|bibliography)\s*[:：]\s*(.*)$")
}

/// One spelling for v_t, v_{t} and v_{\mathrm{t}}.
pub fn canon(name: &str) -> String {
    let mut t = re!(r"\s+").sub(name, "");
    if t.contains('_') {
        t = re!(r"\\(?:mathrm|text\w*|rm|mathit|operatorname)\{([^{}]*)\}").sub(&t, r"{\1}");
    }
    re!(r"_\{+([^{}]*)\}+").subf(&t, |m| if len(&m.s(1)) > 1 { format!("_{{{}}}", m.s(1)) } else { format!("_{}", m.s(1)) })
}

/// Give text to parse an unsaved buffer as if it were the content of path. None if the file cannot be read.
pub fn parse(path: &str, text: Option<&str>, stack: &[String], disk: &dyn Disk) -> Option<Paper> {
    let text = match text {
        Some(t) => t.to_string(),
        None => {
            let t = String::from_utf8(disk.read(&absolute(path))?).ok()?;
            let t = t.strip_prefix('\u{FEFF}').unwrap_or(&t).replace("\r\n", "\n").replace('\r', "\n");
            if path.ends_with(".tex") {
                crate::parts::join(path, &t, disk)
            } else {
                t
            }
        }
    };
    let r = Reader::new(path, &text, stack, disk);
    Some(if path.ends_with(".tex") { tex::TexReader::new(r).read() } else { r.plain() })
}

