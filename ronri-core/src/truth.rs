//! Is it true, and on whose word?
//!
//! A statement can be known to be true or false in several ways, and they are never mixed up:
//!
//!     computed    a program or a table decides it:  test={stats["p"] < 0.05}
//!     literature  a source the paper cites says so:  cite=key
//!     judged      a named person decided:  judged=true, by={H. Umeda}
//!     derived     it follows, by the arrows of the paper, from statements that are true
//!     assumed, given, reported    taken for granted, stated as known, observed by the author: nothing here has checked them
//!
//! The value is true, false or unknown. If the support of a claim is false, the claim is not false but unknown.
use crate::check::Checker;
use crate::code::sha256;
use crate::eval::{evaluate, Calc, Held};
use crate::map::Map;
use crate::model::{Node, Rule};
use crate::re;
use crate::output::{head, Output, Table};
use crate::table::bare;
use crate::text::*;
use crate::value::{Stuck, V};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

const ORDER: &[(&str, &str)] = &[
    ("computed", "computed by"),
    ("literature", "cited:"),
    ("judged", "judged by a person:"),
    ("imported", "from other papers:"),
    ("assumed", "assuming"),
    ("given", "taken as given:"),
    ("reported", "on the author's word:"),
];

pub type Grounds = BTreeMap<&'static str, BTreeSet<String>>;
#[derive(Clone, Debug)]
pub struct Truth {
    /// true / false / unknown
    pub value: &'static str,
    /// computed, literature, judged, derived, assumed, given, reported, imported
    pub basis: &'static str,
    pub note: String,
    /// what it finally rests on
    pub grounds: Grounds,
}
impl Truth {
    pub fn new(value: &'static str, basis: &'static str, note: impl Into<String>) -> Truth {
        Truth { value, basis, note: note.into(), grounds: Grounds::new() }
    }
    fn on(mut self, kind: &'static str, what: &str) -> Truth {
        self.grounds.insert(kind, [what.to_string()].into());
        self
    }
}

/// What a number is tied to is no word of the text around it.
pub fn untied(t: &str) -> String {
    if !t.contains("\\val") {
        return t.into();
    }
    re!(r"\\val\s*\{[^{}]*\}\s*\{([^{}]*)\}").sub(t, r"\1")
}
fn said(n: &Node) -> &str {
    if n.body.is_empty() {
        &n.text
    } else {
        &n.body
    }
}
/// A judgement is about these words. If they change, it no longer counts.
pub fn wording(n: &Node) -> String {
    digest(&untied(said(n)))
}
fn digest(t: &str) -> String {
    sha256(fields(t).join(" ").as_bytes())[..8].into()
}
/// Older marks took the text as it is written.
fn unchanged(n: &Node, seen: &str) -> bool {
    seen == wording(n) || seen == digest(said(n))
}
fn attr<'a>(n: &'a Node, key: &str) -> &'a [String] {
    n.attrs.get(key).map_or(&[], |x| x)
}
pub fn one(n: &Node, key: &str) -> String {
    strip(&bare(&attr(n, key).join(", "))).into()
}

impl Checker<'_> {
    /// An expression without a value. Mixed units are an error of their own.
    pub fn stuck(&mut self, e: &Stuck, what: &str, line: usize, notes: &[&str], nodes: &[&str]) {
        let msg = e.msg();
        if let Stuck::Unit(p) = e {
            let mut all = vec![p.hint.as_str()];
            all.extend(notes);
            let said = if msg.contains("cannot be") { format!("{what} mixes units: {msg}") } else { format!("{what}: {msg}") };
            self.error("unit", said, line, &all, nodes);
        } else {
            self.error("value", format!("{what} cannot be evaluated: {msg}"), line, notes, nodes);
        }
    }

    /// Once a paper states units, a value without one is worth a word when it meets one that has it.
    pub fn unitless(&mut self, calc: &Option<Calc>, line: usize, nodes: &[&str]) {
        let Some(calc) = calc else { return };
        for (number, unit) in calc.guess.iter() {
            if self.guessed.insert((line, number.clone())) {
                self.warn("unit", format!("{number} is read as {number} {unit}, the unit that the calculation gives"), line, &[&format!("write the unit you mean, for example  {number}[{unit}]")], nodes);
            }
        }
        if self.paper.measures.is_empty() && self.paper.units.own.is_empty() {
            return;
        }
        for (source, unit) in calc.vague.iter() {
            if self.vague.insert(source.clone()) {
                self.warn("unit", format!("{source} has no unit, but stands next to {unit}"), line, &[&format!("say it:  unit {source}: {unit}   (or 1, if it is a plain number)")], nodes);
            }
        }
    }

    pub fn look(&mut self) {
        for (i, g) in self.paper.tables.iter() {
            let gone = self.aside.as_ref().is_some_and(|x| x.ids.contains(i));
            self.env.set(i, if gone { Held::Pending(format!("{i} is set aside")) } else { Held::Table(Rc::new(Table::new(i, g.clone()))) });
        }
        for (i, s) in self.states.iter() {
            let values = V::from(&s.values);
            self.env.set(
                i,
                if s.status != "fresh" {
                    Held::Pending(if s.status != "failed" { s.note.clone() } else { format!("{i} {}", s.note) })
                } else if let Some(g) = s.grid.as_ref().filter(|_| !values.truth()) {
                    Held::Table(Rc::new(Table::new(i, g.clone())))
                } else {
                    Held::Out(Rc::new(Output::new(i, values)))
                },
            );
        }
        self.check_units();
        for (i, s) in self.states.clone().iter() {
            let (line, ask) = (self.paper.programs.get(i).unwrap().line, self.impact(i));
            match s.status {
                "missing" => self.error("missing-file", s.note.clone(), line, &[&ask], &[i]),
                "unknown" => self.error("code", s.note.clone(), line, &[&ask], &[i]),
                "failed" => {
                    let log: Vec<&str> = s.record.get("log").str().unwrap_or("").lines().filter(|x| !strip(x).is_empty()).collect();
                    let (a, b) = (log.len().saturating_sub(4), log.len().saturating_sub(1));
                    let mut notes = log[a..b].to_vec();
                    notes.push(&ask);
                    self.error("code", format!("{i} {}", s.note), line, &notes, &[i]);
                }
                "never" | "changed" => self.warn("not-run", s.note.clone(), line, &["Run executes it; until then, what depends on it is undecided"], &[i]),
                _ => {
                    for x in s.record.get("unstable").arr() {
                        let x = V::from(x).text();
                        self.warn("unstable", format!("{i} gave another result from the same code and data: {x}"), line, &["fix its random seed, or report fewer digits"], &[i]);
                    }
                }
            }
        }
        for n in self.all() {
            if let Some(got) = self.verdict(&n) {
                self.direct.set(&n.id, got);
            }
        }
    }

    /// Do the declared units fit what the tables and programs say themselves?
    fn check_units(&mut self) {
        let plain = |x: &str| strip(&head(x)).to_lowercase();
        for m in &self.paper.measures.clone() {
            let mut labels: Vec<String> = vec![];
            let (mut told, mut table) = (None, true);
            match self.env.get(&m.name) {
                None | Some(Held::Pending(_)) => continue,
                Some(Held::Table(t)) => {
                    labels.extend(t.cells.first().into_iter().flatten().cloned());
                    labels.extend(t.cells.iter().filter_map(|r| r.first().cloned()));
                }
                Some(Held::Out(o)) => {
                    table = false;
                    let mut todo = vec![&o.values];
                    while let Some(x) = todo.pop() {
                        match x {
                            V::Dict(d) => {
                                labels.extend(d.keys().filter(|k| *k != "units").cloned());
                                todo.extend(d.iter().filter(|x| x.0 != "units").map(|x| x.1));
                            }
                            V::List(xs) => todo.extend(xs),
                            _ => {}
                        }
                    }
                    if let V::Dict(d) = &o.values {
                        told = d.get("units").cloned();
                    }
                }
            }
            let hit = |k: &str, x: &String| k.to_lowercase() == x.to_lowercase() || k.to_lowercase() == plain(x);
            if let Some(k) = m.path.iter().find(|k| !labels.iter().any(|x| hit(k, x)) && (k.is_empty() || !k.chars().all(is_digit))) {
                let msg = if table { format!("{} has no row or column \"{k}\"", m.name) } else { format!("{} did not report \"{k}\"", m.name) };
                self.error("unit", msg, m.line, &[&suggest(k, &labels)], &[&m.name]);
                continue;
            }
            let units = &self.paper.units;
            let own = m.path.iter().rev().find_map(|x| match &told {
                Some(V::Dict(d)) => match d.get(x) {
                    Some(V::Str(u)) => units.read(u).ok(),
                    _ => None,
                },
                _ => None,
            });
            let own = own.or_else(|| labels.iter().filter(|x| m.path.last().is_some_and(|k| hit(k, x))).find_map(|x| units.read_label(x)));
            if let Some(own) = own.filter(|u| !u.same(&m.unit)) {
                self.error("unit", format!("{} is said to be in {}, but {} itself says {own}", m.text, m.unit, m.name), m.line, &[], &[&m.name]);
            }
        }
    }

    /// What is known about a statement without looking at the argument.
    fn verdict(&mut self, n: &Node) -> Option<Truth> {
        if let Some(x) = self.gone(&n.id) {
            return Some(x.cloned().unwrap_or_else(|| Truth::new("unknown", "aside", format!("{} is set aside", n.id))));
        }
        let id = n.id.as_str();
        let mut test = one(n, "test");
        let matched = self.paper.matches.has(id);
        if test.is_empty() && matched {
            test = self.paper.matches.get(id).unwrap().clone();
        }
        let mut computed = None;
        if !test.is_empty() {
            let used: Vec<String> = self.paper.words(&test).into_iter().filter(|x| self.env.has(x)).collect();
            if used.is_empty() && !matched {
                self.error("value", format!("the test of {id} refers to no table and no program"), n.line, &[&test], &[id]);
                return Some(Truth::new("unknown", "computed", "its test refers to nothing"));
            }
            computed = Some(match evaluate(&test, &self.env, &self.paper) {
                Ok(got) => {
                    self.unitless(&got.calc, n.line, &[id]);
                    let note = if got.shown == "True" || got.shown == "False" { format!("{test} is {}", got.shown) } else { got.shown };
                    let mut t = Truth::new(if got.value.truth() { "true" } else { "false" }, "computed", note);
                    let (programs, others): (Vec<_>, Vec<_>) = used.into_iter().partition(|x| self.states.has(x));
                    t.grounds.insert("computed", programs.into_iter().collect());
                    t.grounds.insert("reported", others.into_iter().filter(|x| !self.paper.matches.has(x)).collect());
                    t
                }
                Err(e) => {
                    if !matches!(e, Stuck::NotRun(_)) && !matched {
                        self.stuck(&e, &format!("the test of {id}"), n.line, &[&test], &[id]);
                    }
                    Truth::new("unknown", "computed", e.msg())
                }
            });
        }
        let judged = self.judgement(n);
        if let Some(c) = computed {
            if let Some(j) = judged.filter(|j| j.value != "unknown" && c.value != "unknown" && j.value != c.value) {
                self.error("conflict", format!("{id} was {}, but the computation says {}: {}", j.note, c.value, c.note), n.line, &["the computation counts"], &[id]);
            }
            return Some(c);
        }
        if judged.is_some() {
            return judged;
        }
        let ran = |i: &str, note: String| {
            let s = self.states.get(i).unwrap();
            Some(if s.status == "fresh" { Truth::new("true", "computed", note).on("computed", i) } else { Truth::new("unknown", "computed", s.note.clone()) })
        };
        if n.kind == "code" {
            return ran(id, "it ran without an error".into());
        }
        let maker = self.paper.rules.iter().find(|r| r.target == id && r.via.as_deref() == Some("makes"));
        if let Some(m) = maker.and_then(|r| r.premises.first()) {
            return ran(m, format!("made by {m}"));
        }
        let kind = n.kind.as_str();
        if n.imported.is_some() {
            return Some(Truth::new("true", "imported", format!("from {}", one(n, "source"))).on("imported", id));
        }
        if kind == "assume" {
            return Some(Truth::new("true", "assumed", "taken for granted").on("assumed", id));
        }
        if matches!(kind, "question" | "rebuttal") || self.rules.iter().any(|r| r.target == id) {
            return None;
        }
        let cited = !attr(n, "cite").is_empty();
        if cited || matches!(kind, "given" | "evidence") && n.body.contains("\\cite") {
            return Some(Truth::new("true", "literature", if cited { format!("cited: {}", one(n, "cite")) } else { "cited in its text".into() }).on("literature", id));
        }
        match kind {
            "given" | "equation" => Some(Truth::new("true", "given", "stated as known; no source, test or judgement").on("given", id)),
            "evidence" | "figure" | "table" => Some(Truth::new("true", "reported", "the author's own observation; nothing here has checked it").on("reported", id)),
            _ => None,
        }
    }

    fn judgement(&mut self, n: &Node) -> Option<Truth> {
        let (id, said) = (n.id.as_str(), one(n, "judged").to_lowercase());
        let value = match said.as_str() {
            "" => return None,
            "true" => "true",
            "false" => "false",
            "unsure" => "unknown",
            _ => {
                self.error("syntax", format!("judged= takes true, false or unsure, not \"{said}\""), n.line, &[], &[id]);
                return None;
            }
        };
        let (who, seen) = (one(n, "by"), one(n, "seen"));
        if who.is_empty() {
            self.warn("judgement", format!("nobody is named for the judgement on {id}"), n.line, &["add by={name}"], &[id]);
        }
        if !seen.is_empty() && !unchanged(n, &seen) {
            let who = if who.is_empty() { "somebody" } else { &who };
            self.warn("judgement", format!("the wording of {id} has changed since {who} judged it, so the judgement no longer counts"), n.line, &["judge it again"], &[id]);
            return Some(Truth::new("unknown", "judged", "judged before its wording changed"));
        }
        let more = |lead: &str, x: String| if x.is_empty() { x } else { format!("{lead}{x}") };
        let note = format!("judged {said}{}{}{}", more(" by ", who), more(" on ", one(n, "on")), more(": ", one(n, "why")));
        Some(Truth::new(value, "judged", note).on("judged", id))
    }

    /// The person who judged a statement, for the reader of the result.
    pub fn judge(&self, n: &Node) -> String {
        let (said, who, seen) = (one(n, "judged").to_lowercase(), one(n, "by"), one(n, "seen"));
        let who = if who.is_empty() { "somebody".to_string() } else { who };
        match said.as_str() {
            "true" | "false" | "unsure" if !seen.is_empty() && !unchanged(n, &seen) => format!("{who}, before its wording changed"),
            "true" => who,
            "false" | "unsure" => format!("{who}, as {said}"),
            _ => "nobody".into(),
        }
    }

    // ---- through the argument ----
    /// "" if the condition of an arrow holds, otherwise why not.
    fn holds(&self, r: &Rule) -> String {
        let via = r.via.as_deref().unwrap_or("");
        if via == "test" {
            return String::new();
        }
        for need in &r.needs {
            match evaluate(need, &self.env, &self.paper) {
                Err(e) => return e.msg(),
                Ok(got) if !got.value.truth() => return format!("{} does not meet its own standard: {}", via.split('.').next().unwrap(), got.shown),
                _ => {}
            }
        }
        if r.when.is_empty() {
            return String::new();
        }
        match evaluate(&r.when, &self.env, &self.paper) {
            Err(e) => e.msg(),
            Ok(got) if !got.value.truth() => format!("its condition is false: {}", got.shown),
            _ => String::new(),
        }
    }

    pub fn decide(&mut self) {
        self.truth = self.direct.clone();
        let contested: HashMap<String, String> =
            self.paper.attacks.iter().filter(|a| self.open_rebuttals.contains(&a.src) || self.waiting(&a.src)).map(|a| (a.dst.clone(), a.src.clone())).collect();
        let fine: HashMap<*const Rule, String> = self.rules.iter().map(|r| (Rc::as_ptr(r), self.holds(r))).collect();
        // the route that the strength was taken from comes first
        let first: HashSet<*const Rule> = self.chosen.iter().filter_map(|(n, g)| self.why.get(&(n.clone(), g.clone()))?.0.as_ref().map(Rc::as_ptr)).collect();
        let mut rules: Vec<Rc<Rule>> = self.rules.iter().filter(|r| !matches!(r.via.as_deref(), Some("test" | "judged" | "makes")) && !r.hole).cloned().collect();
        rules.sort_by_key(|r| !first.contains(&Rc::as_ptr(r)));
        // a statement that is computed or judged true, and argued for as well, also rests on what its argument rests on
        let mut both: HashSet<String> = rules
            .iter()
            .filter(|r| self.direct.get(&r.target).is_some_and(|t| t.value == "true" && matches!(t.basis, "computed" | "judged")) && !self.paper.matches.has(&r.target))
            .map(|r| r.target.clone())
            .collect();
        let mut changed = true;
        while changed || !both.is_empty() {
            if !changed {
                both.clear();
            }
            changed = false;
            for r in &rules {
                let t = &r.target;
                if self.truth.has(t) && !both.contains(t) || contested.contains_key(t) || !fine[&Rc::as_ptr(r)].is_empty() {
                    continue;
                }
                if !r.premises.iter().all(|x| !both.contains(x) && !contested.contains_key(x) && self.truth.get(x).is_some_and(|t| t.value == "true")) {
                    continue;
                }
                let mut grounds = Grounds::new();
                let mut add = |more: &Grounds| {
                    for (k, v) in more {
                        grounds.entry(k).or_default().extend(v.iter().cloned());
                    }
                };
                r.premises.iter().for_each(|x| add(&self.truth.get(x).unwrap().grounds));
                let own = both.remove(t).then(|| self.direct.get(t).unwrap().clone());
                if let Some(v) = grounds.get_mut("assumed") {
                    v.retain(|a| !r.discharge.contains(a));
                }
                if let Some(own) = &own {
                    for (k, v) in &own.grounds {
                        grounds.entry(k).or_default().extend(v.iter().cloned());
                    }
                }
                grounds.retain(|_, v| !v.is_empty());
                let (basis, note) = match own {
                    Some(t) => (t.basis, t.note),
                    None if r.premises.is_empty() => ("derived", format!("declared on line {}", r.line)),
                    None => ("derived", format!("follows from {}", r.premises.join(", "))),
                };
                self.truth.set(t, Truth { value: "true", basis, note, grounds });
                changed = true;
            }
        }
        let ids: Vec<String> = self.nodes.keys().cloned().collect();
        for id in &ids {
            // what excludes a statement also says why it is false
            if self.truth.has(id) || self.nodes.get(id).unwrap().kind == "question" {
                continue;
            }
            if let Some(other) = self.opposite(id) {
                if let Some(t) = self.truth.get(&other).filter(|t| t.value == "true").cloned() {
                    self.truth.set(id, Truth { value: "false", basis: "derived", note: self.excluded(&other, &t), grounds: t.grounds });
                }
            }
        }
        for id in &ids {
            let n = self.nodes.get(id).unwrap();
            if !self.truth.has(id) && n.kind != "question" {
                let why = self.reason(n, &contested, &fine);
                self.truth.set(id, Truth::new("unknown", "", why));
            }
        }
        self.report_false();
    }

    /// Why the opposite holds, in the words of the rule that gave it.
    fn excluded(&self, other: &str, t: &Truth) -> String {
        let rule = self.grades.get(other).and_then(|g| g.first()).and_then(|g| self.why.get(&(other.to_string(), g.clone()))).and_then(|w| w.0.as_ref());
        let Some(rule) = rule.filter(|r| r.made) else { return t.note.clone() };
        match rule.via.as_deref() {
            Some("refutation") => format!("it predicts something that did not happen (line {}): {}", rule.line, rule.premises.join(", ")),
            Some("exclusion") => {
                let by: Vec<&str> = rule.premises.iter().filter(|x| self.nodes.get(x).is_some_and(|n| n.kind != "formula")).map(|x| x.as_str()).collect();
                let by = if by.is_empty() { rule.premises.join(", ") } else { by.join(" and ") };
                format!("{by} excludes it (line {})", rule.line)
            }
            _ => t.note.clone(),
        }
    }

    /// An objection whose test depends on a program that has not been run.
    pub fn waiting(&self, id: &str) -> bool {
        self.nodes.get(id).is_some_and(|n| n.kind == "rebuttal") && self.direct.get(id).is_some_and(|t| t.basis == "computed" && t.value == "unknown")
    }

    fn reason(&self, n: &Node, contested: &HashMap<String, String>, fine: &HashMap<*const Rule, String>) -> String {
        let id = &n.id;
        if n.kind == "rebuttal" {
            return if attr(n, "concede").is_empty() { "an objection; nothing decides it" } else { "accepted as a limitation" }.into();
        }
        if n.kind == "hypothesis" && !self.user_ruled(id) {
            return self.direct.get(id).map_or("left open: neither supported nor excluded".into(), |t| t.note.clone());
        }
        if let Some(a) = contested.get(id) {
            let more = if self.waiting(a) { format!(", and is undecided: {}", self.direct.get(a).unwrap().note) } else { String::new() };
            return format!("{a} stands against it{more}");
        }
        for r in self.rules.iter().filter(|r| r.target == *id && !matches!(r.via.as_deref(), Some("test" | "judged")) && !r.hole) {
            for x in &r.premises {
                if let Some(a) = contested.get(x) {
                    return format!("it rests on {x}, and {a} stands against that");
                }
                match self.truth.get(x) {
                    Some(t) if t.value == "false" => return format!("it rests on {x}, which is false"),
                    Some(t) if t.value == "unknown" && !t.basis.is_empty() => return format!("it rests on {x}, which is undecided: {}", t.note),
                    _ => {}
                }
            }
            if let Some(why) = fine.get(&Rc::as_ptr(r)).filter(|x| !x.is_empty()) {
                return why.clone();
            }
            if !r.premises.is_empty() {
                return format!("it rests on {}, not all of which are established", r.premises.join(", "));
            }
        }
        "its support is missing".into()
    }

    fn report_false(&mut self) {
        for n in self.all() {
            let id = n.id.as_str();
            let Some(t) = self.truth.get(id).filter(|t| t.value == "false" && t.basis != "derived").cloned() else { continue };
            if matches!(n.kind.as_str(), "rebuttal" | "hypothesis" | "formula") || self.paper.matches.has(id) {
                continue;
            }
            if n.kind == "assume" && !self.chosen.iter().any(|(k, g)| g.1.contains(id) && self.nodes.get(k).unwrap().kind == "conclusion") {
                continue; // only used inside an "if", which is no less true for it
            }
            let computed = t.basis == "computed";
            let msg = format!("{} is {}{}", self.label(id), if computed { "false: " } else { "" }, t.note);
            let (test, impact) = (if computed { one(&n, "test") } else { String::new() }, self.impact(id));
            self.error("false", msg, n.line, &[&test, &impact], &[id]);
        }
        let holds = |c: &Self, x: &str| c.direct.get(x).is_some_and(|t| t.value == "true");
        for n in self.all() {
            for b in attr(&n, "negates") {
                if holds(self, &n.id) && holds(self, b) {
                    self.error("conflict", format!("{} and {b} exclude each other, but both are held to be true", n.id), n.line, &[], &[&n.id, b]);
                }
            }
        }
    }

    /// In words: true, false or unknown, and on what grounds.
    pub fn rests(&self, id: &str) -> String {
        rests(&self.truth, id)
    }
}
pub fn rests(truth: &Map<Truth>, id: &str) -> String {
    let Some(t) = truth.get(id) else { return String::new() };
    if t.value != "true" {
        return format!("{}: {}", t.value, t.note);
    }
    if t.basis != "derived" {
        return format!("true: {}", t.note);
    }
    let parts = ORDER.iter().filter_map(|(k, phrase)| t.grounds.get(k).filter(|v| !v.is_empty()).map(|v| format!("{phrase} {}", v.iter().cloned().collect::<Vec<_>>().join(", "))));
    format!("true; {}", parts.collect::<Vec<_>>().join("; "))
}
