//! The checker.
//!
//! - Derivability: least fixpoint of the rules, as in Datalog. A claim held up only by a circle is not derivable.
//! - Strength and assumptions: every claim gets a set of (strength, assumptions). In series: minimum and union.
//!   In parallel: whatever is not dominated is kept. lambda discharges an assumption; proving it removes it.
//! - Rebuttals: well-founded semantics. A reply that itself does not stand cannot defeat a rebuttal.
//! - The paper: does the abstract say what the body concludes, are things introduced before they are used,
//!   do conditions over table values hold.
use crate::code::State;
use crate::eval::{evaluate, in_text, Env};
use crate::json::Json;
use crate::logic::{atoms, key, possible, show, Form, Opposites};
use crate::map::Map;
use crate::model::*;
use crate::parts::Disk;
use crate::re::Re;
use crate::text::*;
use crate::truth::Truth;
use crate::value::{Stuck, V};
use crate::{formula, re, stats};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::rc::Rc;

pub const MAX_ROUTES: usize = 64; // how many (strength, assumptions) pairs are kept per claim

/// Wording that is only allowed at this strength or above.
pub fn tone() -> [(i64, &'static Re); 2] {
    [
        (3, re!(r"\b(?:prov(?:e|es|ed|en)|establish(?:es|ed)?|guarantees?)\b|証明した|証明された|証明できた|証明される", "i")),
        (2, re!(r"\b(?:shows?|showed|shown|demonstrates?|demonstrated|confirms?|confirmed|reveals?|revealed)\b|示した|示された|実証した|実証された|明らかにした|明らかになった", "i")),
    ]
}

/// Wording that leaves a statement open.
fn hedge() -> &'static Re {
    re!(r"[?？]|\b(?:may|might|could|possibl[ey]|possibility|potentially|perhaps|probably|likely|suggests?|hypothes[ie]s|conjectures?|towards?|speculat\w+)\b|かもしれ|可能性|仮説|予想|推測|示唆|だろう|か$", "i")
}
pub fn hedged(text: &str) -> bool {
    hedge().is(strip(text))
}
const UNCHECKED: &str = "whether the arrows are sound, whether the title and the conclusions are what the paper should say, whether anything is missing";

/// Keep only undominated pairs: at least as strong with fewer assumptions wins.
pub fn add_grade(grades: &mut Vec<Grade>, new: &Grade) -> bool {
    if grades.iter().any(|g| g.0 >= new.0 && g.1.is_subset(&new.1)) {
        return false;
    }
    grades.retain(|g| !(new.0 >= g.0 && new.1.is_subset(&g.1)));
    grades.push(new.clone());
    true
}

pub type Source = (String, Grade);
/// The rule a grade came from, if any, and the grades of its premises.
pub type Why = (Option<Rc<Rule>>, Vec<Source>);

/// What the checker finds out about a paper.
pub struct Checker<'a> {
    pub paper: &'a Paper,
    pub nodes: Map<Rc<Node>>,
    pub diags: Vec<Diag>,
    pub rules: Vec<Rc<Rule>>,
    pub grades: Map<Vec<Grade>>,
    pub why: HashMap<Source, Why>,
    /// the keys of why, in the order they came
    pub ways: Vec<Source>,
    pub chosen: Map<Grade>,
    pub cycles: Vec<Vec<String>>,
    pub open_rebuttals: BTreeSet<String>,
    pub conceded: Map<Vec<String>>,
    pub states: Map<State>,
    pub direct: Map<Truth>,
    pub truth: Map<Truth>,
    pub env: Env,
    pub vague: HashSet<String>,
    pub guessed: HashSet<(usize, String)>,
    opposites: Opposites,
    chars: Vec<char>,
    /// what derivable() gave for as many rules
    known: RefCell<Option<(usize, Rc<HashSet<String>>)>>,
    /// what is set aside, if this is the paper without it; see whatif.rs
    pub aside: Option<Gone>,
    /// how the story differs from the paper; see story.rs
    pub tale: Option<crate::story::Tale>,
    /// what the last run changed; see digits.rs
    pub changed: std::cell::OnceCell<Vec<crate::digits::Change>>,
}
/// The paper without some of its statements.
#[derive(Default)]
pub struct Gone {
    pub ids: BTreeSet<String>,
    /// statements as they are where the assumption holds
    pub supposed: HashMap<String, Truth>,
    /// the gaps that were there before
    pub holes: HashSet<String>,
}

fn attr<'a>(n: &'a Node, key: &str) -> &'a [String] {
    n.attrs.get(key).map_or(&[], |x| x)
}
fn is(n: &Node, kinds: &[&str]) -> bool {
    kinds.contains(&n.kind.as_str())
}
fn via(r: &Rule) -> &str {
    r.via.as_deref().unwrap_or("")
}

/// The beginning of a long text.
pub fn short(t: &str) -> String {
    if len(t) <= 60 {
        t.into()
    } else {
        format!("{}…", rstrip(&cut(t, 0, 59)))
    }
}

impl<'a> Checker<'a> {
    pub fn new(paper: &'a Paper, states: Map<State>) -> Checker<'a> {
        Checker {
            paper,
            nodes: paper.nodes.iter().map(|(k, n)| (k.clone(), Rc::new(n.clone()))).collect(),
            diags: paper.diags.clone(),
            rules: paper.rules.iter().map(|r| Rc::new(r.clone())).collect(),
            grades: Map::new(),
            why: HashMap::new(),
            ways: vec![],
            chosen: Map::new(),
            cycles: vec![],
            open_rebuttals: BTreeSet::new(),
            conceded: Map::new(),
            states,
            direct: Map::new(),
            truth: Map::new(),
            env: Map::new(),
            vague: HashSet::new(),
            guessed: HashSet::new(),
            opposites: Opposites::new(&paper.formulas),
            chars: ch(&paper.text),
            known: RefCell::new(None),
            aside: None,
            tale: None,
            changed: Default::default(),
        }
    }

    // ---- helpers ----
    fn tell(&mut self, level: &'static str, code: &str, msg: String, line: usize, notes: &[&str], nodes: &[&str]) {
        let all = |xs: &[&str]| xs.iter().filter(|x| !x.is_empty()).map(|x| x.to_string()).collect();
        self.diags.push(Diag { level, code: code.into(), msg, line, notes: all(notes), nodes: nodes.iter().map(|x| x.to_string()).collect(), fix: None });
    }
    pub fn error(&mut self, code: &str, msg: impl Into<String>, line: usize, notes: &[&str], nodes: &[&str]) {
        self.tell("error", code, msg.into(), line, notes, nodes);
    }
    pub fn warn(&mut self, code: &str, msg: impl Into<String>, line: usize, notes: &[&str], nodes: &[&str]) {
        self.tell("warning", code, msg.into(), line, notes, nodes);
    }
    pub fn all(&self) -> Vec<Rc<Node>> {
        self.nodes.values().cloned().collect()
    }
    fn kind(&self, id: &str) -> &str {
        self.nodes.get(id).map_or("", |n| &n.kind)
    }
    pub fn label(&self, id: &str) -> String {
        let Some(n) = self.nodes.get(id).filter(|n| n.kind != "formula") else { return id.into() };
        format!("{id} ({})", short(&n.text))
    }
    /// How many arguments lead to a statement.
    pub fn routes(&self, id: &str) -> usize {
        self.rules_to(id).filter(|r| !r.hole && r.premises.iter().all(|p| self.grades.has(p))).count()
    }
    pub fn describe(&self, a: &str) -> String {
        if let Some(x) = self.paper.extern_.get(a) {
            return x.clone();
        }
        let name = a.trim_start_matches(['¬', '?']);
        let text = self.nodes.get(name).map_or(name, |n| &n.text);
        if a.starts_with('¬') {
            format!("not: {text}")
        } else {
            text.into()
        }
    }
    pub fn rules_to<'s>(&'s self, id: &'s str) -> impl Iterator<Item = &'s Rc<Rule>> + 's {
        self.rules.iter().filter(move |r| r.target == id)
    }
    fn user_rules<'s>(&'s self, id: &'s str) -> impl Iterator<Item = &'s Rc<Rule>> + 's {
        self.rules_to(id).filter(|r| !r.made)
    }
    pub fn user_ruled(&self, id: &str) -> bool {
        self.user_rules(id).next().is_some()
    }
    fn change(&mut self, keep: impl Fn(&Rc<Rule>) -> bool) {
        self.rules.retain(keep);
        self.known.replace(None);
    }
    fn add(&mut self, r: Rule) {
        self.rules.push(Rc::new(r));
        self.known.replace(None);
    }
    /// Everything that relies on start, directly or not.
    pub fn reach(&self, start: &str) -> HashSet<String> {
        let mut next: HashMap<&str, Vec<&str>> = HashMap::new();
        for r in &self.rules {
            for p in &r.premises {
                next.entry(p).or_default().push(&r.target);
            }
        }
        let (mut seen, mut todo) = (HashSet::from([start.to_string()]), vec![start]);
        while let Some(at) = todo.pop() {
            for t in next.get(at).into_iter().flatten() {
                if seen.insert(t.to_string()) {
                    todo.push(t);
                }
            }
        }
        seen
    }
    pub fn impact(&self, id: &str) -> String {
        let reach = self.reach(id);
        let hit: Vec<&str> = self.nodes.values().filter(|n| n.kind == "conclusion" && n.id != id && reach.contains(&n.id)).map(|n| n.id.as_str()).collect();
        if hit.is_empty() {
            String::new()
        } else {
            format!("affects {}", hit.join(", "))
        }
    }

    // ---- derivability ----
    /// Can an argument start here? Evidence and equations can, unless they are themselves inferred.
    pub fn starts(&self, n: &Node) -> bool {
        if let Some(x) = self.gone(&n.id) {
            return x.is_some() && n.imported.as_ref().is_some_and(|g| !g.is_empty());
        }
        is(n, &["given", "assume", "rebuttal", "code"]) || is(n, &["evidence", "equation", "figure", "table"]) && self.rules_to(&n.id).next().is_none()
    }
    /// Something that is set aside, or that is supposed in its place.
    pub fn gone(&self, id: &str) -> Option<Option<&Truth>> {
        let g = self.aside.as_ref()?;
        match g.supposed.get(id) {
            Some(t) => Some(Some(t)),
            None => g.ids.contains(id).then_some(None),
        }
    }
    fn derive(&self, blocked: &HashSet<&str>) -> HashSet<String> {
        let ruled: HashSet<&str> = self.rules.iter().map(|r| r.target.as_str()).collect();
        let start = |n: &Node| if self.aside.is_some() && self.gone(&n.id).is_some() { self.starts(n) } else { is(n, &["given", "assume", "rebuttal", "code"]) || is(n, &["evidence", "equation", "figure", "table"]) && !ruled.contains(n.id.as_str()) };
        let mut done: HashSet<&str> = HashSet::new();
        let mut todo: Vec<&str> = vec![];
        for n in self.nodes.values() {
            if start(n) && !blocked.contains(n.id.as_str()) && done.insert(&n.id) {
                todo.push(&n.id);
            }
        }
        let mut waits: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut open: Vec<usize> = Vec::with_capacity(self.rules.len());
        for (i, r) in self.rules.iter().enumerate() {
            open.push(r.premises.len());
            for p in &r.premises {
                waits.entry(p).or_default().push(i);
            }
            if r.premises.is_empty() && !blocked.contains(r.target.as_str()) && done.insert(&r.target) {
                todo.push(&r.target);
            }
        }
        while let Some(at) = todo.pop() {
            for &i in waits.get(at).into_iter().flatten() {
                open[i] -= 1;
                let t = self.rules[i].target.as_str();
                if open[i] == 0 && !blocked.contains(t) && done.insert(t) {
                    todo.push(t);
                }
            }
        }
        done.into_iter().map(String::from).collect()
    }
    fn derivable(&self) -> Rc<HashSet<String>> {
        let mut known = self.known.borrow_mut();
        if let Some((n, x)) = known.as_ref() {
            if *n == self.rules.len() {
                return x.clone();
            }
        }
        let got = Rc::new(self.derive(&HashSet::new()));
        *known = Some((self.rules.len(), got.clone()));
        got
    }
    /// Fill a reported gap provisionally so that one cause is reported once.
    fn patch(&mut self, id: &str) {
        let line = self.nodes.get(id).map_or(0, |n| n.line);
        self.add(Rule { target: id.into(), strength: STRICT, line, hole: true, silent: true, ..Rule::default() });
    }

    /// The second time, claims are named that only a formula could have given, but did not.
    fn check_support(&mut self, late: bool) {
        if !late {
            for r in self.rules.clone() {
                if r.hole && !r.silent {
                    let (msg, impact) = (format!("the support for {} is still ...", self.label(&r.target)), self.impact(&r.target));
                    self.error("hole", msg, r.line, &[&impact], &[&r.target]);
                }
            }
        }
        for n in self.all() {
            let id = n.id.as_str();
            if !is(&n, &["claim", "conclusion"]) || self.rules_to(id).next().is_some() && !(late && !self.derivable().contains(id)) {
                continue;
            }
            if !self.direct.has(id) {
                // otherwise somebody decided it is false, or cannot tell
                let near: Vec<String> = once(n.mentions.iter().filter(|x| *x != id && self.nodes.has(x) && !matches!(self.kind(x), "question" | "rebuttal")).cloned());
                let near = near.join(", ");
                let ask = if near.is_empty() { format!("if you are still thinking, write  ... -> {id}") } else { format!("its text refers to {near}: perhaps  {near} -> {id}") };
                let only = if self.paper.formulas.values().any(|f| atoms(f).iter().any(|a| a == id)) { "if the paper only considers it, make it a hypothesis" } else { "" };
                self.error("unsupported", format!("nothing supports {}", self.label(id)), n.line, &[&self.impact(id), &ask, only], &[id]);
            }
            self.patch(id);
        }
    }

    /// Strongly connected components of the support relation, premises first (Tarjan).
    fn components(&self) -> Vec<Vec<String>> {
        let ids: Vec<&String> = self.nodes.keys().collect();
        let at: HashMap<&str, usize> = ids.iter().enumerate().map(|(i, x)| (x.as_str(), i)).collect();
        let mut next: Vec<Vec<usize>> = vec![vec![]; ids.len()];
        for r in self.rules.iter().filter(|r| !self.loose(r)) {
            for p in &r.premises {
                if let (Some(&a), Some(&b)) = (at.get(p.as_str()), at.get(r.target.as_str())) {
                    next[a].push(b);
                }
            }
        }
        const NONE: usize = usize::MAX;
        let (mut index, mut low, mut on, mut count) = (vec![NONE; ids.len()], vec![0; ids.len()], vec![false; ids.len()], 0);
        let (mut stack, mut out): (Vec<usize>, Vec<Vec<String>>) = (vec![], vec![]);
        for root in 0..ids.len() {
            if index[root] != NONE {
                continue;
            }
            let mut work = vec![(root, 0)];
            while let Some((v, k)) = work.last_mut() {
                let v = *v;
                if *k == 0 && index[v] == NONE {
                    (index[v], low[v], on[v]) = (count, count, true);
                    count += 1;
                    stack.push(v);
                }
                if let Some(&w) = next[v].get(*k) {
                    *k += 1;
                    if index[w] == NONE {
                        work.push((w, 0));
                    } else if on[w] {
                        low[v] = low[v].min(index[w]);
                    }
                    continue;
                }
                work.pop();
                if let Some((u, _)) = work.last() {
                    low[*u] = low[*u].min(low[v]);
                }
                if low[v] == index[v] {
                    let mut comp = vec![];
                    loop {
                        let w = stack.pop().unwrap();
                        on[w] = false;
                        comp.push(ids[w].clone());
                        if w == v {
                            break;
                        }
                    }
                    out.push(comp);
                }
            }
        }
        out.reverse();
        out
    }

    fn loop_path(&self, comp: &[String]) -> Vec<String> {
        let inside: HashSet<&str> = comp.iter().map(|x| x.as_str()).collect();
        let start = self.nodes.values().filter(|n| inside.contains(n.id.as_str())).min_by_key(|n| n.line).unwrap().id.as_str();
        let mut prev: HashMap<&str, &str> = HashMap::new();
        let mut todo = VecDeque::from([start]);
        while let Some(cur) = todo.pop_front() {
            for r in &self.rules {
                let t = r.target.as_str();
                if !inside.contains(t) || !r.premises.iter().any(|p| p == cur) || self.loose(r) {
                    continue;
                }
                if t == start {
                    let mut path = vec![cur.to_string()];
                    while path.last().unwrap() != start {
                        path.push(prev[path.last().unwrap().as_str()].to_string());
                    }
                    path.reverse();
                    return path;
                }
                if !prev.contains_key(t) {
                    prev.insert(t, cur);
                    todo.push_back(t);
                }
            }
        }
        vec![start.into()]
    }

    fn check_cycles(&mut self) {
        for comp in self.components() {
            if comp.len() == 1 && !self.rules_to(&comp[0]).any(|r| r.premises.contains(&comp[0])) {
                continue;
            }
            if comp.iter().all(|x| matches!(self.kind(x), "formula" | "hypothesis")) {
                continue;
            }
            let path = self.loop_path(&comp);
            let done = self.derivable();
            let stuck: Vec<&String> = comp.iter().filter(|x| !done.contains(*x)).collect();
            if stuck.is_empty() && self.rules.iter().any(|r| r.made && comp.contains(&r.target) && r.premises.iter().any(|p| comp.contains(p))) {
                continue; // equivalent statements may well follow from each other
            }
            self.cycles.push(path.clone());
            let shown = format!("{} -> {}", path.join(" -> "), path[0]);
            let line = self.rules.iter().find(|r| r.target == path[0] && r.premises.contains(path.last().unwrap())).map_or(0, |r| r.line);
            let nodes: Vec<&str> = comp.iter().map(|x| x.as_str()).collect();
            if stuck.is_empty() {
                let note = "there is outside support, so they stand, but the arrow that closes the circle adds nothing";
                self.warn("loop", format!("these claims support each other: {shown}"), line, &[note], &nodes);
            } else {
                self.error("circular", format!("the argument is circular: {shown}"), line, &["nothing outside the circle supports it", &self.impact(&path[0])], &nodes);
                stuck.into_iter().for_each(|x| self.patch(x));
            }
        }
    }

    // ---- rebuttals ----
    fn check_attacks(&mut self) {
        let Some(gone) = &self.aside else { return self.attacked() };
        // a reply that has fallen here answers nothing, so only gaps that were there before count as filled
        let some = self.rules.iter().filter(|r| !r.hole || gone.holes.contains(&r.target)).cloned().collect();
        let rules = std::mem::replace(&mut self.rules, some);
        self.known.replace(None);
        self.attacked();
        self.rules = rules;
        self.known.replace(None);
    }
    fn attacked(&mut self) {
        let mut attacks: Vec<&Attack> = vec![];
        for a in &self.paper.attacks {
            if self.direct.get(&a.src).is_some_and(|t| t.value == "false") || self.waiting(&a.src) {
                continue; // refuted by a computation or a judgement, or not decided yet
            }
            if !attr(self.nodes.get(&a.src).unwrap(), "concede").is_empty() {
                self.conceded.keep(&a.dst, vec![]).push(a.src.clone());
            } else {
                attacks.push(a);
            }
        }
        let survive = |active: &HashSet<String>| self.derive(&attacks.iter().filter(|a| active.contains(&a.src)).map(|a| a.dst.as_str()).collect());
        let mut accepted = HashSet::new();
        let possible = loop {
            let possible = survive(&accepted);
            let next = survive(&possible);
            if next == accepted {
                break possible;
            }
            accepted = next;
        };
        for a in &attacks {
            if !possible.contains(&a.src) || self.kind(&a.dst) == "rebuttal" {
                continue;
            }
            self.open_rebuttals.insert(a.src.clone());
            let replies: Vec<&str> = attacks.iter().filter(|b| b.dst == a.src).map(|b| b.src.as_str()).collect();
            let (mut code, mut note) = if !accepted.contains(&a.src) {
                ("standoff", "the rebuttal and the reply cancel each other out; neither stands".to_string())
            } else if !replies.is_empty() {
                ("open-rebuttal", format!("the reply {} does not stand itself, so it cannot defeat the rebuttal", replies.join(", ")))
            } else {
                ("open-rebuttal", format!("answer it with  C -x {0}  or accept it as a limitation with concede on {0}", a.src))
            };
            if self.kind(&a.src) != "rebuttal" {
                (code, note) = ("self-attack", "two of the paper's own claims undercut each other".into());
            }
            self.error(code, format!("{} still stands against {}", self.label(&a.src), a.dst), a.line, &[&note, &self.impact(&a.dst)], &[&a.src, &a.dst]);
        }
    }

    // ---- strength and assumptions ----
    fn put(&mut self, id: &str, mut grade: Grade, rule: Option<&Rc<Rule>>, src: &[Source]) -> bool {
        if self.aside.as_ref().is_some_and(|g| g.ids.contains(id)) {
            return false;
        }
        grade.1.extend(self.conceded.get(id).into_iter().flatten().map(|r| format!("¬{r}")));
        let cur = self.grades.keep(id, vec![]);
        if cur.len() >= MAX_ROUTES || !add_grade(cur, &grade) {
            return false;
        }
        let k = (id.to_string(), grade);
        if !self.why.contains_key(&k) {
            self.why.insert(k.clone(), (rule.cloned(), src.to_vec()));
            self.ways.push(k);
        }
        true
    }

    fn compute_grades(&mut self) {
        for n in self.all() {
            let own = |s: i64| (n.strength.filter(|x| *x > 0).unwrap_or(s), BTreeSet::new());
            if let Some(gs) = &n.imported {
                for g in gs {
                    self.put(&n.id, g.clone(), None, &[]);
                }
            } else if n.kind == "given" || n.kind == "equation" && self.starts(&n) {
                self.put(&n.id, own(STRICT), None, &[]);
            } else if is(&n, &["figure", "table", "evidence", "code"]) && self.starts(&n) {
                self.put(&n.id, own(EMPIRICAL), None, &[]);
            } else if n.kind == "assume" {
                self.put(&n.id, (STRICT, [n.id.clone()].into()), None, &[]);
            }
        }
        let rules = self.rules.clone();
        // how often the grades of a statement changed; a rule whose premises did not change gives nothing new
        let mut turns: HashMap<String, usize> = HashMap::new();
        let mut last: Vec<Option<usize>> = vec![None; rules.len()];
        let mut changed = true;
        while changed {
            changed = false;
            for (i, r) in rules.iter().enumerate() {
                let now: usize = r.premises.iter().map(|p| turns.get(p).copied().unwrap_or(0)).sum();
                if last[i] == Some(now) {
                    continue;
                }
                last[i] = Some(now);
                let hole = if r.hole { [format!("?{}", r.target)].into() } else { BTreeSet::new() };
                let mut routes: Vec<(Grade, Vec<Source>)> = vec![((r.strength, hole), vec![])];
                for p in &r.premises {
                    let (mut kept, mut next) = (vec![], vec![]);
                    for (g, src) in &routes {
                        for h in self.grades.get(p).into_iter().flatten() {
                            let new = (g.0.min(h.0), if h.1.is_empty() { g.1.clone() } else { &g.1 | &h.1 });
                            if kept.len() < MAX_ROUTES && add_grade(&mut kept, &new) {
                                let mut src = src.clone();
                                src.push((p.clone(), h.clone()));
                                next.push((new, src));
                            }
                        }
                    }
                    next.retain(|x| kept.contains(&x.0));
                    routes = next;
                }
                for ((s, mut h), src) in routes {
                    h.retain(|a| !r.discharge.contains(a));
                    if self.put(&r.target, (s, h), Some(r), &src) {
                        *turns.entry(r.target.clone()).or_default() += 1;
                        changed = true;
                    }
                }
            }
        }
        let many: Vec<String> = self.grades.iter().filter(|x| x.1.len() >= MAX_ROUTES).map(|x| x.0.clone()).collect();
        for id in many {
            self.warn("too-many-routes", format!("{id} is reached in more than {MAX_ROUTES} ways; the rest were not examined"), self.nodes.get(&id).map_or(0, |n| n.line), &[], &[]);
        }
    }

    /// Follow the support back to the arrow that keeps the claim below the wanted strength.
    pub fn weakest(&self, id: &str, want: i64) -> String {
        let best_of = |x: &str| self.grades.get(x).into_iter().flatten().map(|g| g.0).max().unwrap_or(0);
        let (mut seen, mut id) = (HashSet::new(), id.to_string());
        while seen.insert(id.clone()) {
            let mut best: Option<&Rc<Rule>> = None;
            for r in self.rules_to(&id).filter(|r| !r.made || r.premises.iter().all(|p| self.grades.has(p))) {
                if best.is_none_or(|b| r.strength > b.strength) {
                    best = Some(r);
                }
            }
            let Some(best) = best else {
                if best_of(&id) == 0 {
                    return format!("weak spot: nothing supports {} on line {}", self.label(&id), self.nodes.get(&id).map_or(0, |n| n.line));
                }
                return format!("weak spot: {} on line {} is at most {}", self.label(&id), self.nodes.get(&id).map_or(0, |n| n.line), strength_name(best_of(&id)));
            };
            if best.strength < want {
                return format!("weak spot: line {},  {} {} {id}  ({})", best.line, best.premises.join(", "), arrow_of(best.strength), strength_name(best.strength));
            }
            let Some(weak) = best.premises.iter().find(|p| best_of(p) < want) else { return String::new() };
            id = weak.clone();
        }
        String::new()
    }

    /// Is the wording stronger than the statement?
    fn check_tone(&mut self, id: &str, text: &str, line: usize, place: &str) -> bool {
        let Some(g) = self.chosen.get(id) else { return false };
        let level = self.nodes.get(id).and_then(|n| n.strength).filter(|s| *s > 0).unwrap_or(3).min(g.0);
        for (need, pattern) in tone() {
            if level < need {
                if let Some(m) = pattern.search(text) {
                    self.warn("tone", format!("{id} is {}, but {place} says \"{}\"", strength_name(level), m.s(0)), line, &[], &[id]);
                    return true;
                }
            }
        }
        false
    }

    /// conjecture, left open or excluded, if a statement is no more than that.
    pub fn mere(&self, id: &str) -> String {
        let Some(n) = self.nodes.get(id) else { return String::new() };
        let how = match self.chosen.get(id) {
            Some(g) if !self.excluded_hypothesis(n) => if n.strength.filter(|s| *s > 0).unwrap_or(3).min(g.0) == 1 { "conjecture".to_string() } else { String::new() },
            _ => self.standing(id),
        };
        if matches!(how.as_str(), "conjecture" | "left open" | "excluded") {
            how
        } else {
            String::new()
        }
    }

    /// A title that states a mere possibility has to say so. Which statement it stands for is up to the author.
    fn check_title(&mut self, id: &str, line: usize) {
        if !matches!(self.kind(id), "claim" | "conclusion" | "hypothesis") || hedged(self.paper.meta.get("title").map_or("", |x| x)) {
            return;
        }
        let how = self.mere(id);
        if !how.is_empty() {
            let note = "say so (may, suggests), make it a question, or let the title state what the paper concludes; a title that only names the topic needs no \\states";
            self.warn("title", format!("the title states {id} as a fact, but it is {how}"), line, &[note], &[id]);
        }
    }

    // ---- the result ----
    fn excluded_hypothesis(&self, n: &Node) -> bool {
        n.kind == "hypothesis" && self.truth.get(&n.id).is_some_and(|t| t.value == "false")
    }
    /// In a few words, how firmly the paper holds a statement.
    pub fn standing(&self, id: &str) -> String {
        let Some(n) = self.nodes.get(id) else { return "in a file that is not open".into() };
        if self.excluded_hypothesis(n) {
            return "excluded".into();
        }
        if is(n, &["claim", "conclusion", "hypothesis"]) {
            return self.chosen.get(id).map_or(if n.kind == "hypothesis" { "left open" } else { "no support" }.into(), crate::view::grade_text);
        }
        kind_name(&n.kind).unwrap_or("").into()
    }
    /// What the paper says, side by side, for a person to judge. Nothing in it is a verdict.
    pub fn overview(&self) -> Json {
        let p = self.paper;
        let of = |kind: &str| self.nodes.values().filter(|n| n.kind == kind).cloned().collect::<Vec<_>>();
        let ends = of("conclusion");
        let mut tied: Vec<&str> = vec![];
        for s in p.states.iter().filter(|s| s.title && (self.nodes.has(&s.id) || p.extern_.has(&s.id))) {
            if !tied.contains(&s.id.as_str()) {
                tied.push(&s.id);
            }
        }
        let answers = |q: &str| ends.iter().filter(|k| attr(k, "answers").iter().any(|x| x == q)).map(|k| k.id.clone()).collect::<Vec<String>>();
        obj! {
            "title": p.meta.get("title").cloned().unwrap_or_default(),
            "unchecked": UNCHECKED,
            "tied": Json::Arr(tied.iter().map(|i| obj! {"id": *i, "text": self.nodes.get(i).map_or(String::new(), |n| n.text.clone()), "standing": self.standing(i)}).collect()),
            "questions": Json::Arr(of("question").iter().map(|q| obj! {"id": &q.id, "text": &q.text, "ends": answers(&q.id)}).collect()),
            "ends": Json::Arr(ends.iter().map(|k| obj! {"id": &k.id, "text": &k.text, "standing": self.standing(&k.id), "judged": self.judge(k)}).collect()),
        }
    }

    fn check_strength(&mut self) {
        for n in self.all() {
            let id = n.id.as_str();
            let Some(grades) = self.grades.get(id).filter(|g| !g.is_empty() && is(&n, &["claim", "conclusion", "hypothesis"])).cloned() else { continue };
            let said: HashSet<String> = attr(&n, "under").iter().chain(&n.mentions).flat_map(|x| [x.clone(), format!("¬{x}")]).collect();
            let want = n.strength.unwrap_or(0);
            let pool: Vec<&Grade> = grades.iter().filter(|g| g.0 >= want).collect();
            let best = (if pool.is_empty() { grades.iter().collect() } else { pool.clone() })
                .into_iter()
                .min_by_key(|g| {
                    // only conclusions have to disclose; adding weak support never weakens an intermediate claim
                    let silent = if n.kind == "conclusion" { g.1.iter().filter(|a| !said.contains(*a)).count() } else { 0 };
                    (g.1.iter().filter(|a| a.starts_with('?')).count(), silent, -g.0, g.1.len(), g.1.iter().collect::<Vec<_>>())
                })
                .unwrap()
                .clone();
            self.chosen.set(id, best.clone());
            if pool.is_empty() {
                let top = grades.iter().map(|g| g.0).max().unwrap();
                self.error("overclaim", format!("{id} is declared {}, but the argument only reaches {}", strength_name(want), strength_name(top)), n.line, &[&self.weakest(id, want)], &[id]);
            }
            if n.kind == "conclusion" {
                for a in best.1.iter().filter(|a| !said.contains(*a) && !a.starts_with('?')) {
                    let name = a.trim_start_matches('¬');
                    let msg = format!("{id} depends on {a} ({}) without saying so", self.describe(a));
                    self.error("hidden-assumption", msg, n.line, &[&format!("add under={name} to {id}, or mention it in the text with \\states{{{name}}}{{...}}")], &[id]);
                }
            }
            self.check_tone(id, &n.body, n.line, "its text");
        }
    }

    // ---- formulas ----
    pub fn opposite(&self, id: &str) -> Option<String> {
        self.opposites.of(&self.paper.formulas, id).filter(|x| self.nodes.has(x))
    }
    pub fn name(&self, f: &Form) -> String {
        match f {
            Form::Atom(a) => a.clone(),
            f => {
                let k = key(f);
                self.paper.formulas.iter().find(|x| key(x.1) == k).map_or_else(|| show(f), |x| x.0.clone())
            }
        }
    }
    /// Is this an inference that an author would not count as a step of a circular argument?
    fn loose(&self, r: &Rule) -> bool {
        match via(r) {
            "exclusion" | "elimination" | "refutation" | "cases" | "part" => true, // a circle through one of these is no circular argument
            "gate" => matches!(self.paper.formulas.get(&r.target), Some(Form::Op("iff" | "one" | "most", _))),
            "equivalence" => !self.user_ruled(&r.premises[0]),
            _ => false,
        }
    }

    /// The results decide which case of a def applies. Until they are there, the first one stands in, undecided.
    fn choose_cases(&mut self) {
        let mut calls: Map<Vec<Rc<Rule>>> = Map::new();
        for r in self.rules.iter().filter(|r| !r.call.is_empty()) {
            calls.keep(&r.call, vec![]).push(r.clone());
        }
        for (call, rules) in calls.iter() {
            let cases: Vec<&Rc<Rule>> = rules.iter().filter(|r| !r.guard.is_empty()).collect();
            let (mut gone, mut waits, mut shown): (Vec<&Rc<Rule>>, _, _) = (vec![], false, String::new());
            for r in &cases {
                match evaluate(&r.guard, &self.env, self.paper) {
                    Ok(got) => {
                        if !got.value.truth() {
                            gone.push(r);
                            if shown.is_empty() {
                                shown = got.shown;
                            }
                        }
                    }
                    Err(Stuck::NotRun(_)) => waits = true,
                    Err(e) => {
                        self.stuck(&e, &format!("the choice between the cases of {}", via(r)), r.line, &[&r.guard], &[&r.target]);
                        gone = cases.clone();
                        break;
                    }
                }
            }
            if waits {
                gone = cases.iter().copied().filter(|r| r.guard != cases[0].guard).collect();
                for x in once(gone.iter().map(|r| r.target.clone())) {
                    if x != cases[0].target {
                        self.patch(&x);
                    }
                }
            }
            self.change(|r| !gone.iter().any(|g| Rc::ptr_eq(r, g)) && (waits || !(via(r) == "open" && r.call == *call)));
            if !cases.is_empty() && gone.len() == rules.len() {
                let r = cases[0];
                if !self.diags.iter().any(|d| d.line == r.line && d.code == "value") {
                    self.error("condition", format!("no case of {} applies: {shown}", via(r)), r.line, &["add an else to the def, or draw no conclusion here"], &[&r.target]);
                }
                self.patch(&r.target);
            }
        }
    }

    /// Hypotheses are decided by their tests; a test that has not been run leaves both ways open.
    fn settle(&mut self) {
        for n in self.all() {
            let id = n.id.as_str();
            let Some(got) = self.direct.get(id).filter(|_| n.kind == "hypothesis").cloned() else { continue };
            let other = self.opposite(id);
            if got.value != "true" {
                self.change(|r| !(r.target == id && matches!(via(r), "test" | "judged")));
            }
            let computed = got.basis == "computed";
            if let Some(other) = other.as_ref().filter(|_| got.value == "false") {
                let mut premises: Vec<String> = got.grounds.values().flatten().filter(|x| *x != id && self.nodes.has(x)).cloned().collect();
                premises.sort();
                let (strength, by) = if computed { (STRICT, "test") } else { (1, "judged") };
                self.add(Rule { premises, target: other.clone(), strength, line: n.line, via: Some(by.into()), fixed: true, ..Rule::default() });
                self.direct.set(other, Truth { value: "true", basis: got.basis, note: format!("{id} is false: {}", got.note), grounds: got.grounds.clone() });
            }
            if got.value == "unknown" && computed {
                self.patch(id);
                if let Some(x) = other {
                    self.patch(&x);
                }
            }
        }
    }

    fn check_declared(&mut self) {
        let forms = &self.paper.formulas;
        let said: Vec<(usize, &Form)> = self.rules.iter().filter(|r| via(r) == "declared" && r.premises.is_empty()).filter_map(|r| Some((r.line, forms.get(&r.target)?))).collect();
        let fine = |xs: &[(usize, &Form)]| possible(&xs.iter().map(|x| x.1).collect::<Vec<_>>());
        if !said.is_empty() && !fine(&said) {
            let mut core: Vec<(usize, usize, &Form)> = said.iter().enumerate().map(|(i, x)| (i, x.0, x.1)).collect();
            for i in 0..said.len() {
                let less: Vec<_> = core.iter().copied().filter(|y| y.0 != i).collect();
                if !less.is_empty() && !fine(&less.iter().map(|x| (x.1, x.2)).collect::<Vec<_>>()) {
                    core = less;
                }
            }
            let nodes: Vec<String> = core.iter().flat_map(|x| atoms(x.2)).collect();
            let lines: Vec<String> = core.iter().map(|x| x.1.to_string()).collect();
            let msg = format!("these can never hold together: {}", core.iter().map(|x| show(x.2)).collect::<Vec<_>>().join("; "));
            let note = format!("declared on line{} {}", if core.len() > 1 { "s" } else { "" }, lines.join(", "));
            self.error("inconsistent", msg, core.last().unwrap().1, &[&note], &nodes.iter().map(|x| x.as_str()).collect::<Vec<_>>());
        }
        for (at, f) in said {
            if let Form::Op("or" | "one", xs) = f {
                let msg = format!("nothing says why there is no other possibility than {}", xs.iter().map(show).collect::<Vec<_>>().join(", "));
                let names = atoms(f);
                self.warn("exhaustive", msg, at, &[&format!("let it rest on an assumption or a given:  A => {}", show(f))], &names.iter().map(|x| x.as_str()).collect::<Vec<_>>());
            }
        }
    }

    /// A formula or a hypothesis that is relied on needs support, too.
    fn check_open(&mut self, roots: bool) {
        loop {
            let done = self.derivable();
            let light = |x: &str| matches!(self.kind(x), "hypothesis" | "formula");
            // what somebody relies on: a hypothesis may rest on another one without harm
            let mut todo: VecDeque<String> = self.nodes.values().filter(|n| !done.contains(&n.id) && !is(n, &["hypothesis", "formula", "question"])).map(|n| n.id.clone()).collect();
            let mut wanted: Map<Rc<Rule>> = Map::new();
            while let Some(at) = todo.pop_front() {
                let mut rules: Vec<&Rc<Rule>> = self.user_rules(&at).collect();
                if rules.is_empty() && !roots {
                    rules = self.rules_to(&at).filter(|r| via(r) == "gate").collect();
                }
                for r in rules {
                    for p in &r.premises {
                        if !done.contains(p) && !wanted.has(p) && light(p) {
                            wanted.set(p, r.clone());
                            todo.push_back(p.clone());
                        }
                    }
                }
            }
            let first = if roots {
                wanted.keys().find(|p| self.kind(p) == "hypothesis" && !self.user_ruled(p))
            } else {
                let deeper = |p: &str| self.user_rules(p).any(|r| r.premises.iter().any(|x| wanted.has(x)));
                wanted.keys().find(|p| !deeper(p)).or(wanted.keys().next())
            };
            let Some(p) = first.cloned() else { return };
            let r = wanted.get(&p).unwrap().clone();
            let f = self.paper.formulas.get(&p);
            let node = if f.is_some() { r.target.clone() } else { p.clone() };
            let (label, impact) = (self.label(&p), self.impact(&p));
            if self.opposite(&p).is_some_and(|x| done.contains(&x)) {
                self.error("unsupported", format!("{} rests on {label}, which the paper itself excludes", r.target), r.line, &[&impact], &[&node]);
            } else {
                let mut notes = match f {
                    Some(Form::Op("not", xs)) => vec![
                        format!("that nothing supports {} is no evidence against it", show(&xs[0])),
                        format!("infer it:  E -> {p}, or exclude it by another statement, by a prediction that fails, or by its test"),
                    ],
                    None => vec!["it is only a hypothesis so far; support it, test it, or make it an assumption".into()],
                    _ => vec![],
                };
                notes.push(impact);
                self.error("unsupported", format!("{} rests on {label}, and nothing in the paper shows that", r.target), r.line, &notes.iter().map(|x| x.as_str()).collect::<Vec<_>>(), &[&node]);
            }
            self.patch(&p);
        }
    }

    fn ancestors(&self, id: &str) -> HashSet<String> {
        let mut todo: Vec<Source> = self.grades.get(id).into_iter().flatten().map(|g| (id.to_string(), g.clone())).collect();
        let mut seen: HashSet<Source> = HashSet::new();
        while let Some(at) = todo.pop() {
            if seen.insert(at.clone()) {
                todo.extend(self.why.get(&at).into_iter().flat_map(|w| w.1.iter().cloned()));
            }
        }
        seen.into_iter().map(|x| x.0).collect()
    }

    /// Two statements that exclude each other, or a statement and its opposite, must not both be shown.
    fn check_contradictions(&mut self) {
        let accepted: Vec<BTreeSet<String>> = self.chosen.iter().filter(|x| self.kind(x.0) == "conclusion").map(|x| x.1 .1.clone()).collect();
        let mut items: Vec<(String, String, usize, bool)> = self.nodes.values().flat_map(|n| attr(n, "negates").iter().map(|x| (n.id.clone(), x.clone(), n.line, false))).collect();
        for (i, f) in self.paper.formulas.iter() {
            if let Form::Op("one" | "most", xs) = f {
                if self.grades.get(i).is_some_and(|g| !g.is_empty()) && self.user_ruled(i) {
                    let line = self.nodes.get(i).unwrap().line;
                    for (k, a) in xs.iter().enumerate() {
                        items.extend(xs[k + 1..].iter().map(|b| (self.name(a), self.name(b), line, true)));
                    }
                }
            }
        }
        let mut both: Vec<_> = self.nodes.values().filter(|n| n.kind != "formula").filter_map(|n| Some((n.id.clone(), self.opposite(&n.id)?, n.line, true))).collect();
        both.sort_by_key(|x| !(self.user_ruled(&x.0) && self.user_ruled(&x.1)));
        items.extend(both);
        let mut named: HashSet<String> = HashSet::new();
        for (a, b, at, soft) in items {
            let mut clash: Option<Grade> = None;
            for g in self.grades.get(&a).into_iter().flatten() {
                for h in self.grades.get(&b).into_iter().flatten() {
                    let (s, all) = (g.0.min(h.0), &g.1 | &h.1);
                    if clash.as_ref().is_none_or(|c| s > c.0) && !all.iter().any(|x| x.starts_with('?')) && (all.is_empty() || accepted.iter().any(|g| all.is_subset(g))) {
                        clash = Some((s, all));
                    }
                }
            }
            let Some((s, real)) = clash else { continue };
            if !named.is_empty() && (!self.ancestors(&a).is_disjoint(&named) || !self.ancestors(&b).is_disjoint(&named)) {
                continue;
            }
            for i in [&a, &b] {
                named.insert(i.clone());
                named.extend(self.opposite(i));
            }
            let note = if real.is_empty() { "without any assumption".into() } else { format!("these cannot be assumed together: {}", real.into_iter().collect::<Vec<_>>().join(", ")) };
            // a conjecture may point the other way
            let level = if soft && s == 1 { "warning" } else { "error" };
            self.tell(level, "contradiction", format!("both {} and {} can be derived", self.label(&a), self.label(&b)), at, &[&note], &[&a, &b]);
        }
    }

    fn check_hypotheses(&mut self) {
        let graded = |c: &Self, x: &str| c.grades.get(x).is_some_and(|g| !g.is_empty());
        for n in self.all() {
            let id = n.id.as_str();
            if n.kind == "hypothesis"
                && !self.paper.mentioned.contains(id)
                && self.truth.get(id).is_some_and(|t| t.value == "unknown")
                && !graded(self, id)
                && !self.opposite(id).is_some_and(|x| graded(self, &x))
            {
                self.warn("open-hypothesis", format!("{} is left open: the paper neither supports nor excludes it", self.label(id)), n.line, &["test it, support it, exclude it, or say that it stays open"], &[id]);
            }
        }
    }

    /// Keep what the author wrote and what the argument uses; drop everything else that would follow.
    fn tidy(&mut self) {
        if self.paper.formulas.is_empty() {
            return;
        }
        let mut keep: HashSet<String> = self.rules.iter().filter(|r| !r.made).flat_map(|r| r.premises.iter().chain([&r.target]).cloned()).collect();
        let mut todo: Vec<Source> = vec![];
        for n in self.nodes.values().filter(|n| n.kind != "formula" || keep.contains(&n.id)) {
            match self.chosen.get(&n.id) {
                Some(g) => todo.push((n.id.clone(), g.clone())),
                None => todo.extend(self.grades.get(&n.id).into_iter().flatten().map(|g| (n.id.clone(), g.clone()))),
            }
        }
        for n in self.nodes.values().filter(|n| n.kind == "hypothesis" && self.grades.get(&n.id).is_none_or(|g| g.is_empty())) {
            // what excluded a hypothesis is worth seeing
            let Some(other) = self.opposite(&n.id) else { continue };
            let mut best: Option<&Grade> = None;
            for g in self.grades.get(&other).into_iter().flatten() {
                if best.is_none_or(|b| (g.0, b.1.len()) > (b.0, g.1.len())) {
                    best = Some(g);
                }
            }
            todo.extend(best.map(|g| (other.clone(), g.clone())));
        }
        let (mut seen, mut used): (HashSet<Source>, HashSet<*const Rule>) = (HashSet::new(), HashSet::new());
        while let Some(at) = todo.pop() {
            let Some((rule, src)) = self.why.get(&at) else { continue };
            if !seen.insert(at.clone()) {
                continue;
            }
            keep.insert(at.0);
            used.extend(rule.as_ref().map(Rc::as_ptr));
            todo.extend(src.iter().cloned());
        }
        let nodes = std::mem::take(&mut self.nodes);
        let stays = |x: &str| keep.contains(x) || nodes.get(x).is_none_or(|n| n.kind != "formula");
        self.change(|r| (!r.made || used.contains(&Rc::as_ptr(r))) && r.premises.iter().chain([&r.target]).all(|x| stays(x)));
        self.truth.retain(|k, _| stays(k));
        self.nodes = nodes.iter().filter(|x| stays(x.0)).map(|(k, n)| (k.clone(), n.clone())).collect();
    }

    // ---- the shape of the paper ----
    fn check_shape(&mut self) {
        let p = self.paper;
        let tex = p.path.ends_with(".tex");
        let all = self.all();
        let of = |k: &str| -> Vec<Rc<Node>> { all.iter().filter(|n| n.kind == k).cloned().collect() };
        let (questions, ends) = (of("question"), of("conclusion"));
        if questions.is_empty() {
            self.error("no-question", "the paper asks no question", 0, &[if tex { "\\begin{question}{Q1} ... \\end{question}" } else { "question Q1: ..." }], &[]);
        }
        if ends.is_empty() {
            self.error("no-conclusion", "the paper has no conclusion", 0, &[if tex { "\\begin{conclusion}[answers=Q1]{K1} ... \\end{conclusion}" } else { "conclusion K1: ..." }], &[]);
        }
        for k in &ends {
            if let Some(q) = questions.first().filter(|_| attr(k, "answers").is_empty()) {
                self.error("aimless", format!("{} answers no question", self.label(&k.id)), k.line, &[&format!("add answers={} to {}", q.id, k.id)], &[&k.id]);
            }
        }
        for q in &questions {
            if !ends.is_empty() && !ends.iter().any(|k| attr(k, "answers").contains(&q.id)) {
                self.error("unanswered", format!("no conclusion answers {}", self.label(&q.id)), q.line, &[], &[&q.id]);
            }
        }
        for e in of("evidence") {
            let told = ["source", "cite", "judged"].iter().any(|k| !attr(&e, k).is_empty()) || e.imported.is_some() || e.body.contains("\\cite");
            if !told && self.starts(&e) && !e.mentions.iter().any(|x| matches!(self.kind(x), "figure" | "table")) {
                self.warn("no-source", format!("{} names no source", self.label(&e.id)), e.line, &["add source=fig:... or cite=key"], &[&e.id]);
            }
        }
        if !tex {
            for n in &all {
                for x in once(n.mentions.iter().cloned()) {
                    if !self.nodes.has(&x) && !p.extern_.has(&x) {
                        self.error("undefined", format!("{} mentions {x}, which is not defined", n.id), n.line, &[], &[&n.id]);
                    }
                }
            }
        }
        for r in self.rules.clone().iter().filter(|r| !r.hole && !r.discharge.is_empty()) {
            let used: HashSet<String> = r.premises.iter().flat_map(|p| self.grades.get(p).into_iter().flatten()).flat_map(|g| g.1.iter().cloned()).collect();
            for a in r.discharge.iter().filter(|a| !used.contains(*a)) {
                self.warn("vacuous", format!("lambda {a} discharges an assumption that is not used"), r.line, &[], &[&r.target]);
            }
        }
        if ends.is_empty() {
            return;
        }
        let live = self.live(&ends);
        for n in &all {
            if live.contains(&n.id) || p.mentioned.contains(&n.id) || is(n, &["question", "equation", "formula"]) {
                continue;
            }
            // displays what a program in use computed
            let shown = self.rules_to(&n.id).any(|r| matches!(via(r), "makes" | "matches") && r.premises.iter().any(|x| live.contains(x)));
            if !shown {
                self.warn("orphan", format!("{} leads to no conclusion", self.label(&n.id)), n.line, &["connect it, or cut it"], &[&n.id]);
            }
        }
    }
    /// Everything that some conclusion has to do with.
    fn live(&self, ends: &[Rc<Node>]) -> HashSet<String> {
        let p = self.paper;
        let mut live: HashSet<String> = ends.iter().map(|k| k.id.clone()).collect();
        if !p.programs.is_empty() {
            let exprs = self.rules.iter().map(|r| &r.when).filter(|w| !w.is_empty()).chain(p.asserts.iter().map(|x| &x.1)).chain(p.values.iter().map(|v| &v.expr));
            live.extend(exprs.flat_map(|e| p.words(e)).filter(|x| p.programs.has(x)));
        }
        let tests: Vec<(&String, Vec<String>)> =
            self.nodes.values().filter(|n| !attr(n, "test").is_empty()).map(|n| (&n.id, attr(n, "test").iter().flat_map(|e| p.words(e)).filter(|x| self.nodes.has(x)).collect())).collect();
        let declared: HashSet<&str> = p.rules.iter().filter(|r| via(r) == "declared").map(|r| r.target.as_str()).collect();
        let forms: Vec<(&String, Vec<String>)> = p.formulas.iter().map(|(i, f)| (i, atoms(f))).collect();
        loop {
            let size = live.len();
            for r in &self.rules {
                if live.contains(&r.target) {
                    live.extend(r.premises.iter().chain(&r.discharge).filter(|x| !live.contains(*x)).cloned().collect::<Vec<_>>());
                }
            }
            live.extend(p.attacks.iter().filter(|a| live.contains(&a.dst)).map(|a| a.src.clone()).collect::<Vec<_>>());
            for (i, xs) in &tests {
                if live.contains(*i) {
                    live.extend(xs.iter().cloned());
                }
            }
            for r in &self.rules {
                // what a hypothesis predicts
                if self.kind(&r.target) == "hypothesis" && r.premises.iter().any(|x| live.contains(x) && self.kind(x) == "hypothesis") {
                    live.insert(r.target.clone());
                }
            }
            for (i, xs) in &forms {
                // the alternatives belong to the argument, also those that were excluded
                if live.contains(*i) || declared.contains(i.as_str()) && xs.iter().any(|x| live.contains(x)) {
                    live.extend(xs.iter().cloned());
                    if self.nodes.has(i) {
                        live.insert(i.to_string());
                    }
                }
            }
            if live.len() == size {
                return live;
            }
        }
    }

    fn check_values(&mut self) {
        let p = self.paper;
        let mut seen = HashSet::new();
        for r in self.rules.clone() {
            if !r.when.is_empty() && via(&r) != "test" && !r.made && seen.insert((r.line, r.when.clone())) {
                self.condition(&r.when, r.line, &format!("the condition for {}", r.target), &[&r.target], &r.why);
            }
        }
        for (line, expr) in &p.asserts {
            let find = |e: Option<&String>| p.reasons.iter().find(|x| x.0 .0 == *line && x.0 .1.as_ref() == e).map(|x| x.1.as_str()).filter(|x| !x.is_empty());
            let why = find(Some(expr)).or(find(None)).unwrap_or("");
            self.condition(expr, *line, "the assertion", &[], why);
        }
        let cited = if p.free.iter().any(|v| !v.expr.is_empty()) { crate::digits::cited(p) } else { HashSet::new() };
        for v in &p.free {
            for k in v.expr.split(',').map(strip).filter(|k| !k.is_empty() && !cited.contains(*k)) {
                self.warn("source", format!("{} is said to come from {k}, but the paper does not cite {k}", v.text), v.line, &[], &[]);
            }
        }
        for v in &p.values {
            let (line, expr) = (v.line, &v.expr);
            let got = evaluate(expr, &self.env, p).and_then(|got| {
                self.unitless(&got.calc, line, &[]);
                let (a, n) = ((v.end + 1).max(0) as usize, self.chars.len());
                let after = st(&self.chars[a.min(n)..(a + 199).min(n)]);
                Ok((in_text(&got.value, &v.text, &after, &p.units)?, got.shown))
            });
            match got {
                Err(Stuck::NotRun(_)) | Ok(((true, ..), _)) => {}
                Err(Stuck::Unit(e)) => self.error("unit", format!("{expr}: {}", e.msg), line, &[&e.hint], &[]),
                Err(e) => self.error("value", format!("{expr}: {}", e.msg()), line, &[], &[]),
                Ok(((_, value, behind, unit), shown)) => {
                    let msg = match &value {
                        V::Float(x) | V::Printed(x, _) => format!("the text says {}{behind}, but {expr} is {}{unit}", v.text, general(*x)),
                        x => format!("the text says {}, but {expr} is {}", v.text, x.text()),
                    };
                    self.error("value", msg, line, &[if shown == *expr { "" } else { &shown }], &[]);
                }
            }
        }
    }
    fn condition(&mut self, expr: &str, line: usize, what: &str, nodes: &[&str], why: &str) {
        match evaluate(expr, &self.env, self.paper) {
            Ok(got) => {
                self.unitless(&got.calc, line, nodes);
                if !got.value.truth() {
                    self.error("condition", format!("{what} is false: {}", got.shown), line, &[why, expr], nodes);
                }
            }
            Err(Stuck::NotRun(_)) => {}
            Err(e) => self.stuck(&e, what, line, &[expr], nodes),
        }
    }

    /// Section by section: is everything where a reader expects it, and does the abstract match the body?
    fn check_layout(&mut self) {
        let p = self.paper;
        let role = |i: Option<usize>| i.map_or("", |i| p.outline[i].role.as_str());
        let name = |i: Option<usize>| i.map_or("the text before the first section", |i| p.outline[i].title.as_str());
        let at = |r: &str| p.outline.iter().position(|s| s.role == r);
        for n in self.all() {
            if n.imported.is_some() || n.start < 0 {
                continue;
            }
            let (id, here) = (n.id.as_str(), role(n.section));
            if n.kind == "question" && !matches!(here, "introduction" | "") && at("introduction").is_some_and(|i| Some(i) < n.section) {
                self.warn("placement", format!("{id} is first asked in \"{}\", not in the introduction", name(n.section)), n.line, &[], &[id]);
            }
            if n.kind == "conclusion" && matches!(here, "introduction" | "related" | "methods") {
                self.warn("placement", format!("{id} is concluded in \"{}\"", name(n.section)), n.line, &[&format!("conclude it later, and refer to it here with \\states{{{id}}}{{...}}")], &[id]);
            }
            if is(&n, &["evidence", "figure", "table"]) && here == "conclusion" {
                self.warn("placement", format!("{id} is new {} in the conclusion", kind_name(&n.kind).unwrap()), n.line, &[], &[id]);
            }
        }
        for r in self.rules.clone() {
            let Some(t) = self.nodes.get(&r.target).cloned() else { continue };
            for x in &r.premises {
                let Some(a) = self.nodes.get(x).cloned() else { continue };
                if !p.full && (!a.hidden.is_empty() || !t.hidden.is_empty()) {
                    continue; // the reader meets at most one of them
                }
                if a.start > t.start && t.start >= 0 && !is(&a, &["figure", "table", "code"]) && !r.hole && t.kind != "equation" && !self.cycles.iter().any(|c| c.contains(x) && c.contains(&t.id)) {
                    self.warn("order", format!("{} relies on {x}, which the reader only meets later, on line {}", t.id, a.line), t.line, &[], &[&t.id, x]);
                }
            }
        }
        for s in p.states.iter().filter(|s| !s.id.is_empty()) {
            if !self.nodes.has(&s.id) && !p.extern_.has(&s.id) {
                self.error("undefined", format!("\\states refers to {}, which is not defined", s.id), s.line, &[], &[]);
                continue;
            }
            let place = if s.abstract_ { "the abstract" } else if s.title { "the title" } else { "this sentence" };
            if !self.check_tone(&s.id, &s.text, s.line, place) && s.title {
                self.check_title(&s.id, s.line);
            }
        }
        let ends: Vec<Rc<Node>> = self.all().into_iter().filter(|n| n.kind == "conclusion").collect();
        if let Some(abs) = p.abstract_ {
            for k in &ends {
                if !p.states.iter().any(|s| s.id == k.id && s.abstract_ && (p.full || !s.hidden)) {
                    self.warn("abstract", format!("the abstract does not state {}", self.label(&k.id)), abs.2, &[&format!("\\states{{{}}}{{the sentence that says it}}", k.id)], &[&k.id]);
                }
            }
            for (line, text, _, _) in &p.loose {
                self.warn("abstract", format!("this sentence of the abstract is tied to nothing: {text}"), *line, &["wrap it in \\states{C1}{...}, or in \\states{}{...} if it is only background"], &[]);
            }
        } else if let Some(k) = ends.first().filter(|_| !p.outline.is_empty()) {
            self.warn("abstract", "the paper has no abstract", k.line, &[], &[]);
        }
        if let Some(i) = at("conclusion").filter(|_| !ends.is_empty()) {
            let inside = |i: Option<usize>| matches!(role(i), "conclusion" | "discussion");
            if !ends.iter().any(|k| inside(k.section)) && !p.states.iter().any(|s| inside(s.section) && ends.iter().any(|k| k.id == s.id)) {
                self.warn("placement", format!("the section \"{}\" states no conclusion", p.outline[i].title), p.outline[i].line, &[], &[]);
            }
        }
    }

    /// What is left out of the printed paper must not leave the reader misled, or a reference pointing nowhere.
    fn check_hidden(&mut self) {
        let p = self.paper;
        if p.hides.is_empty() || p.full {
            return;
        }
        for (line, name) in &p.lost {
            let nodes = [name.as_str()];
            self.error("hidden", format!("the paper refers to {name}, which is not printed"), *line, &["show it, or hide the reference too"], if self.nodes.has(name) { &nodes } else { &[] });
        }
        let told: HashSet<&str> = p.states.iter().filter(|s| !s.hidden).map(|s| s.id.as_str()).collect();
        let unseen: Vec<Rc<Node>> = self
            .all()
            .into_iter()
            .filter(|n| !n.hidden.is_empty() && !told.contains(n.id.as_str()) && !p.hides.iter().any(|h| !h.say.is_empty() && h.start <= n.start && n.end <= h.end))
            .collect();
        let mut shown: Vec<Rc<Node>> = self.all().into_iter().filter(|n| self.chosen.has(&n.id) && n.hidden.is_empty()).collect();
        shown.sort_by_key(|n| n.kind != "conclusion");
        for n in &unseen {
            let id = n.id.as_str();
            let no = format!("¬{id}");
            if let Some(k) = shown.iter().find(|k| self.chosen.get(&k.id).is_some_and(|g| g.1.contains(id) || g.1.contains(&no))) {
                let msg = format!("{} depends on {}, which the reader never sees", k.id, self.label(id));
                self.warn("hidden", msg, n.line, &[&format!("show it, or mention it in the text with \\states{{{id}}}{{...}}")], &[id, &k.id]);
            } else if n.kind == "conclusion" {
                self.warn("hidden", format!("{} is a conclusion, but the reader never sees it", self.label(id)), n.line, &[], &[id]);
            }
        }
        for n in &shown {
            let rule = self.why.get(&(n.id.clone(), self.chosen.get(&n.id).unwrap().clone())).and_then(|w| w.0.clone());
            let steps: Vec<&str> = rule.iter().flat_map(|r| &r.premises).filter(|x| !matches!(self.kind(x), "assume" | "code")).map(|x| x.as_str()).collect();
            if !steps.is_empty() && steps.iter().all(|x| unseen.iter().any(|n| n.id == *x)) {
                let msg = format!("nothing that is printed supports {}: {} {} hidden", self.label(&n.id), steps.join(", "), if steps.len() > 1 { "are" } else { "is" });
                let mut nodes = vec![n.id.as_str()];
                nodes.extend(&steps);
                self.warn("hidden", msg, n.line, &["say that something is left out, for example with hide={The proof is in the supplement.}"], &nodes);
            }
        }
    }

    /// Do the numbers of a reported test, interval or percentage agree with each other? Is every symbol of a formula
    /// explained, and do both sides of it have the same unit?
    fn check_text(&mut self) {
        let p = self.paper;
        let breaks: Vec<usize> = self.chars.iter().enumerate().filter(|x| *x.1 == '\n').map(|x| x.0).collect();
        let line = |at: usize| breaks.partition_point(|&b| b < at) + 1;
        let clean = crate::tex::mask(&self.chars);
        for f in stats::of_paper(&clean) {
            self.warn("statistics", f.msg, line(f.start), &f.notes, &[]);
            self.diags.last_mut().unwrap().fix = f.fix.map(|(a, b, t)| (a as isize, b as isize, t));
        }
        for f in formula::of_paper(&clean, &p.units, &p.symbols) {
            let near = self.nodes.values().find(|n| n.kind == "equation" && n.start <= f.start as isize && (f.start as isize) < n.end).map(|n| n.id.clone());
            let near: Vec<&str> = near.iter().map(|x| x.as_str()).collect();
            self.warn(f.code, f.msg, line(f.start), &[&f.note], &near);
        }
    }

    /// The argument alone: what holds, how firmly, and on what.
    pub fn argue(&mut self) {
        self.look();
        self.choose_cases();
        self.settle();
        self.check_declared();
        self.check_support(false);
        self.check_open(true);
        self.check_cycles();
        self.check_open(false);
        self.check_support(true);
        self.check_attacks();
        self.compute_grades();
        self.check_strength();
        self.decide();
    }
    pub fn run(mut self) -> Self {
        self.argue();
        self.check_contradictions();
        self.check_hypotheses();
        self.check_values();
        self.tidy();
        self.check_shape();
        if self.paper.path.ends_with(".tex") {
            self.check_layout();
            crate::story::check(&mut self);
            self.check_hidden();
            self.check_text();
            crate::digits::warn(&mut self);
        }
        self.diags.sort_by_key(|d| (d.level != "error", if d.line == 0 { usize::MAX } else { d.line }));
        self
    }
}

/// Everything there is to say about a paper. The records of its programs are read from the disk.
pub fn check<'a>(paper: &'a Paper, disk: &dyn Disk) -> Checker<'a> {
    Checker::new(paper, crate::code::states(paper, disk)).run()
}
