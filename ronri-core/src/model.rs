//! Parts of the language. Statements are nodes; an inference is an arrow from several premises to one target.
use crate::logic::Form;
use crate::map::Map;
use crate::table::Grid;
use crate::units::{Unit, Units};
use std::collections::BTreeSet;
use std::rc::Rc;

pub const STRICT: i64 = 3;
pub const EMPIRICAL: i64 = 2;
pub const CONJECTURE: i64 = 1;

pub fn strength_word(w: &str) -> Option<i64> {
    Some(match w {
        "strict" | "厳密" => STRICT,
        "empirical" | "実証" => EMPIRICAL,
        "conjecture" | "予想" => CONJECTURE,
        _ => return None,
    })
}
pub fn arrow(a: &str) -> i64 {
    match a {
        "=>" => STRICT,
        "->" => EMPIRICAL,
        _ => CONJECTURE,
    }
}

pub fn strength_name(s: i64) -> &'static str {
    ["", "conjecture", "empirical", "strict"][s.clamp(0, 3) as usize]
}
pub fn arrow_of(s: i64) -> &'static str {
    ["", "~>", "->", "=>"][s.clamp(0, 3) as usize]
}

/// What a kind is called in a message.
pub fn kind_name(k: &str) -> Option<&'static str> {
    Some(match k {
        "question" => "question",
        "given" => "given",
        "assume" => "assumption",
        "evidence" => "evidence",
        "claim" => "claim",
        "hypothesis" => "hypothesis",
        "rebuttal" => "rebuttal",
        "conclusion" => "conclusion",
        "figure" => "figure",
        "table" => "table",
        "equation" => "equation",
        "code" => "program",
        "formula" => "formula",
        _ => return None,
    })
}
/// The words that declare a statement, and the kind each stands for.
pub const KIND_WORDS: &[(&str, &str)] = &[
    ("question", "question"),
    ("given", "given"),
    ("assume", "assume"),
    ("evidence", "evidence"),
    ("claim", "claim"),
    ("hypothesis", "hypothesis"),
    ("rebuttal", "rebuttal"),
    ("conclusion", "conclusion"),
    ("figure", "figure"),
    ("table", "table"),
    ("equation", "equation"),
    ("code", "code"),
    ("assumption", "assume"),
    ("program", "code"),
    ("仮説", "hypothesis"),
    ("問い", "question"),
    ("前提", "given"),
    ("仮定", "assume"),
    ("証拠", "evidence"),
    ("主張", "claim"),
    ("反論", "rebuttal"),
    ("結論", "conclusion"),
];
pub fn kind_word(w: &str) -> Option<&'static str> {
    KIND_WORDS.iter().find(|x| x.0 == w).map(|x| x.1)
}
/// A figure can be passed wherever evidence is expected.
pub fn is_a(kind: &str) -> Option<&'static str> {
    match kind {
        "figure" | "table" | "code" => Some("evidence"),
        "equation" => Some("given"),
        _ => None,
    }
}

/// Members of an assumption set: "A1" is the assumption itself, "¬R1" a conceded rebuttal, "?C1" an open hole.
pub type Grade = (i64, BTreeSet<String>);

#[derive(Clone, Debug)]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub line: usize,
    pub strength: Option<i64>,
    pub attrs: Map<Vec<String>>,
    pub body: String,
    /// index into Paper.outline
    pub section: Option<usize>,
    /// grades brought in from another paper
    pub imported: Option<Vec<Grade>>,
    /// the LaTeX environment it is written in
    pub env: String,
    /// span of the whole environment in the source
    pub start: isize,
    pub end: isize,
    /// span of the prose inside it
    pub inner: (isize, isize),
    pub mentions: Vec<String>,
    /// not printed: "self" if it is hidden by itself, "inside" if it lies in a hidden passage
    pub hidden: String,
}
impl Default for Node {
    fn default() -> Node {
        Node {
            id: String::new(),
            kind: String::new(),
            text: String::new(),
            line: 0,
            strength: None,
            attrs: Map::new(),
            body: String::new(),
            section: None,
            imported: None,
            env: String::new(),
            start: -1,
            end: -1,
            inner: (-1, -1),
            mentions: vec![],
            hidden: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rule {
    pub premises: Vec<String>,
    pub target: String,
    pub strength: i64,
    pub line: usize,
    /// assumptions removed by lambda
    pub discharge: Vec<String>,
    /// the argument pattern it came from
    pub via: Option<String>,
    /// ... -> C1
    pub hole: bool,
    /// already reported; stands in so that later checks can go on
    pub silent: bool,
    /// assumptions written in [ ]
    pub labels: Vec<String>,
    /// condition over table values
    pub when: String,
    /// comes from an option such as source= or test=, not from a logic line
    pub fixed: bool,
    /// follows from the meaning of a formula
    pub made: bool,
    /// the case of a def it belongs to; dropped if that case does not apply
    pub guard: String,
    /// what the object it was called on has to satisfy
    pub needs: Vec<String>,
    /// the question behind its condition
    pub why: String,
    /// the line of logic it came from
    pub call: String,
}

#[derive(Clone, Debug)]
pub struct Attack {
    pub src: String,
    pub dst: String,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub kind: String,
    pub question: String,
    pub default: Option<String>,
    /// speed: number[m/s]
    pub unit: String,
}

#[derive(Clone, Debug)]
pub enum Callee {
    Known(Rc<Pattern>),
    /// a method of an object that is passed later
    Named(String),
}
#[derive(Clone, Debug)]
pub enum Step {
    Let(String, String, usize),
    Assert(String, String, usize),
    Rule(Vec<Rule>, usize),
    Call(Callee, String, usize),
    If(Vec<(String, Vec<Step>)>, usize),
    Open(usize),
    Value(String, usize),
}

#[derive(Clone, Debug)]
pub struct Pattern {
    pub name: String,
    pub params: Vec<Param>,
    pub steps: Rc<Vec<Step>>,
    pub line: usize,
    /// what its object has to satisfy
    pub needs: Vec<String>,
    /// the fields of its object
    pub scope: Map<String>,
}

/// def with a value: its result is an expression over its parameters.
#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub params: Vec<Param>,
    pub body: String,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub enum Method {
    Pattern(Rc<Pattern>),
    Function(Rc<Function>),
}

#[derive(Clone, Debug)]
pub struct Class {
    pub name: String,
    pub fields: Vec<Param>,
    /// condition, message, line
    pub asserts: Vec<(String, String, usize)>,
    pub methods: Map<Method>,
    pub line: usize,
    pub bases: Vec<String>,
    /// line, value, unit
    pub units: Vec<(usize, String, String)>,
}

/// code stats = run("recall.py", ...): a program whose results the paper relies on.
#[derive(Clone, Debug)]
pub struct Program {
    pub id: String,
    pub file: String,
    pub line: usize,
    pub args: Vec<String>,
    /// files whose change makes the results stale
    pub reads: Vec<String>,
    /// files it writes, such as a figure of the paper
    pub makes: Vec<String>,
    /// a JSON or CSV file with the results, instead of what it prints
    pub out: String,
    pub timeout: f64,
    /// do not run again while code and data are unchanged
    pub keep: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Section {
    pub level: usize,
    pub title: String,
    pub line: usize,
    pub start: isize,
    pub role: String,
    pub label: String,
    pub number: String,
}

/// \states{id}{text}: a stretch of prose that expresses a node somewhere else in the paper.
#[derive(Clone, Debug)]
pub struct State {
    pub id: String,
    pub text: String,
    pub line: usize,
    pub start: isize,
    pub end: isize,
    pub section: Option<usize>,
    pub abstract_: bool,
    pub hidden: bool,
    pub title: bool,
}

/// A stretch of the source that is kept but not printed.
#[derive(Clone, Debug)]
pub struct Hidden {
    pub start: isize,
    pub end: isize,
    /// printed in its place
    pub say: String,
    pub inner: (isize, isize),
    /// option, block or word
    pub how: &'static str,
}

#[derive(Clone, Debug)]
pub struct Diag {
    /// error / warning
    pub level: &'static str,
    pub code: String,
    pub msg: String,
    pub line: usize,
    pub notes: Vec<String>,
    pub nodes: Vec<String>,
    /// a span of the source and what should stand there
    pub fix: Option<(isize, isize, String)>,
}

/// unit stats["speed"]: m/s
#[derive(Clone, Debug)]
pub struct Measure {
    pub line: usize,
    pub name: String,
    pub path: Vec<String>,
    pub unit: Unit,
    pub text: String,
}

/// A sentence of the story, and the statements it tells.
#[derive(Clone, Debug, Default)]
pub struct Beat {
    /// C1, or  not H2  for a hypothesis that is excluded
    pub ties: Vec<String>,
    pub text: String,
    pub line: usize,
    pub start: usize,
    pub end: usize,
    /// span of the sentence
    pub inner: (usize, usize),
    /// span of the names
    pub tied: (usize, usize),
    /// why it is out of order, or tied to nothing
    pub why: String,
}
/// A section, a question or a conclusion that the story can do without.
#[derive(Clone, Debug)]
pub struct Aside {
    pub what: String,
    pub reason: String,
    pub line: usize,
    pub start: usize,
    pub end: usize,
    /// span of what
    pub name: (usize, usize),
}
#[derive(Clone, Debug, Default)]
pub struct Story {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    /// everything between begin and end
    pub inner: (usize, usize),
    pub env: String,
    pub opts: Option<(usize, usize)>,
    /// the whole paper in one sentence
    pub one: Option<Beat>,
    pub beats: Vec<Beat>,
    pub asides: Vec<Aside>,
    /// the person who agreed, when, to which sentences, and how the statements stood then
    pub agreed: String,
    pub on: String,
    pub seen: String,
    pub held: String,
}
impl Story {
    /// The one sentence, and the others.
    pub fn all(&self) -> impl Iterator<Item = &Beat> {
        self.one.iter().chain(&self.beats)
    }
}

/// \val: what is printed where
#[derive(Clone, Debug)]
pub struct Value {
    pub line: usize,
    pub expr: String,
    pub text: String,
    pub start: isize,
    pub end: isize,
}

#[derive(Clone, Debug, Default)]
pub struct Paper {
    pub path: String,
    pub text: String,
    pub meta: Map<String>,
    pub nodes: Map<Node>,
    pub rules: Vec<Rule>,
    pub attacks: Vec<Attack>,
    pub patterns: Map<Rc<Pattern>>,
    pub functions: Map<Rc<Function>>,
    pub classes: Map<Rc<Class>>,
    /// name -> class
    pub objects: Map<String>,
    /// exp1.data -> stats
    pub values_of: Map<String>,
    pub formulas: Map<Form>,
    /// an assertion, by its line and for one of a class also its condition -> its message
    pub reasons: Vec<((usize, Option<String>), String)>,
    pub outline: Vec<Section>,
    /// environments that the preamble defines itself
    pub taken: BTreeSet<String>,
    pub states: Vec<State>,
    /// start, end, line
    pub abstract_: Option<(isize, isize, usize)>,
    /// sentences of the abstract tied to nothing: line, text, span
    pub loose: Vec<(usize, String, isize, isize)>,
    pub values: Vec<Value>,
    /// \val{}{24}, \val{cite=key}{12}: with the key, or nothing, as the expression
    pub free: Vec<Value>,
    pub asserts: Vec<(usize, String)>,
    pub programs: Map<Program>,
    /// table -> the assertion that compares it with a program
    pub matches: Map<String>,
    pub tables: Map<Grid>,
    /// logic blocks: start, end of the content, first line
    pub logic: Vec<(isize, isize, usize)>,
    /// wording of imported assumptions
    pub extern_: Map<String>,
    /// names on lines that already have an error
    pub mentioned: BTreeSet<String>,
    pub hides: Vec<Hidden>,
    pub story: Option<Story>,
    /// references of the printed text to something hidden: line, label
    pub lost: Vec<(usize, String)>,
    /// the source itself asks for the hidden parts to be printed
    pub full: bool,
    pub units: Units,
    pub measures: Vec<Measure>,
    /// of the formulas in the text: unit $v$: m/s
    pub symbols: Map<Unit>,
    pub diags: Vec<Diag>,
}

impl Paper {
    pub fn reason(&mut self, line: usize, expr: Option<&str>, why: String) {
        let k = (line, expr.map(String::from));
        match self.reasons.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1 = why,
            None => self.reasons.push((k, why)),
        }
    }
    /// claim, or ronriclaim where the paper has its own claim.
    pub fn env_for(&self, name: &str) -> String {
        if self.taken.contains(name) || self.nodes.values().any(|n| n.env.starts_with("ronri")) {
            format!("ronri{name}")
        } else {
            name.into()
        }
    }
    /// An expression with every def and every field of an object replaced by its content.
    pub fn plain(&self, expr: &str) -> Result<String, crate::define::Fail> {
        if self.functions.is_empty() && self.values_of.is_empty() {
            return Ok(expr.into());
        }
        crate::define::unfold(expr, &self.functions, &self.values_of, crate::define::long())
    }
    /// The unit declared for a value. A declaration holds for everything with these names on its way; the longest one counts.
    pub fn unit_said(&self, name: &str, path: &[String]) -> Option<Unit> {
        let mut best: Option<&Measure> = None;
        let mut way: Option<Vec<[String; 2]>> = None;
        for m in self.measures.iter().filter(|m| m.name == name) {
            if best.is_some_and(|b| m.path.len() < b.path.len()) {
                continue;
            }
            let way = way.get_or_insert_with(|| {
                path.iter()
                    .map(|x| {
                        let plain = crate::text::strip(&crate::re!(r"\s*[(\[（].*$").sub(x, "")).to_lowercase();
                        [x.to_lowercase(), if plain.is_empty() { x.to_lowercase() } else { plain }]
                    })
                    .collect()
            });
            let mut rest = way.iter();
            if m.path.iter().all(|k| rest.any(|w| w.contains(&k.to_lowercase()))) {
                best = Some(m);
            }
        }
        best.map(|m| m.unit.clone())
    }
    /// The names an expression refers to, with every def and every field of an object replaced by its content.
    pub fn words(&self, expr: &str) -> Vec<String> {
        use crate::{define, table::words};
        if self.functions.is_empty() && self.values_of.is_empty() {
            return words(expr);
        }
        match define::unfold(expr, &self.functions, &self.values_of, define::long()) {
            Ok(x) => words(&x),
            Err(_) => words(expr),
        }
    }
}
