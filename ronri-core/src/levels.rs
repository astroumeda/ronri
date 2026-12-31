//! The argument map at four levels: one sentence, the story, the claims, everything.
//!
//! What a level hides is merged, never dropped: an arrow through hidden boxes has the strength and the assumptions
//! that the full calculation gives, and trouble in a hidden box is shown on the box or the arrow that contains it.
use crate::check::{add_grade, Checker};
use crate::graph::{layout, room, View, LINE};
use crate::json::Json;
use crate::logic::Form;
use crate::map::Map;
use crate::model::*;
use crate::story::target as tied_to;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

const WIDE: f64 = 360.0;
const SLIM: f64 = 208.0;
const GAP: f64 = 46.0;
const STEP: f64 = 60.0;
const MANY: usize = 400;
const APART: usize = 6;

fn show(kind: &str) -> bool {
    matches!(kind, "claim" | "hypothesis" | "rebuttal" | "conclusion" | "question" | "formula")
}
type Set = HashSet<String>;
/// Visible premises, each with the assumptions that are discharged on the way.
type Way = Vec<(String, Vec<String>)>;
/// The ways to one statement, in the order they were found.
#[derive(Default)]
pub struct Ways {
    at: HashMap<Way, usize>,
    all: Vec<(Way, Vec<Grade>)>,
}
impl Ways {
    fn put(&mut self, way: &Way, new: &Grade) -> bool {
        let k = *self.at.entry(way.clone()).or_insert_with(|| {
            self.all.push((way.clone(), vec![]));
            self.all.len() - 1
        });
        add_grade(&mut self.all[k].1, new)
    }
}

/// What a statement holds by itself, as in the full calculation.
fn beginning(c: &Checker, n: &Node) -> Vec<Grade> {
    let none = BTreeSet::new;
    match n.kind.as_str() {
        _ if n.imported.is_some() => n.imported.clone().unwrap(),
        "given" => vec![(n.strength.filter(|s| *s > 0).unwrap_or(STRICT), none())],
        "equation" if c.starts(n) => vec![(n.strength.filter(|s| *s > 0).unwrap_or(STRICT), none())],
        "figure" | "table" | "evidence" | "code" if c.starts(n) => vec![(n.strength.filter(|s| *s > 0).unwrap_or(EMPIRICAL), none())],
        "assume" => vec![(STRICT, BTreeSet::from([n.id.clone()]))],
        _ => vec![],
    }
}
fn limits(c: &Checker) -> HashMap<String, BTreeSet<String>> {
    c.conceded.iter().map(|(i, xs)| (i.clone(), xs.iter().map(|x| format!("¬{x}")).collect())).collect()
}
fn with(h: &BTreeSet<String>, more: Option<&BTreeSet<String>>) -> BTreeSet<String> {
    more.map_or_else(|| h.clone(), |m| h | m)
}

/// For every statement the ways it follows from visible ones: strength and assumptions of all that is hidden on the way.
///
/// A hidden statement that nothing supports carries the mark !id, so that the way is drawn but never counted.
/// None if there are too many ways to tell apart.
pub fn fold(c: &Checker, visible: &Set) -> Option<HashMap<String, Ways>> {
    let limits = limits(c);
    let mut ways: HashMap<String, Ways> = c.nodes.keys().map(|i| (i.clone(), Ways::default())).collect();
    let put = |ways: &mut HashMap<String, Ways>, i: &str, way: &Way, s: i64, h: &BTreeSet<String>| ways.get_mut(i).is_some_and(|w| w.put(way, &(s, with(h, limits.get(i)))));
    let settle = |ways: &mut HashMap<String, Ways>| {
        let mut changed = true;
        while changed {
            changed = false;
            for r in &c.rules {
                let mut sofar: Vec<(Way, i64, BTreeSet<String>)> = vec![(vec![], r.strength, if r.hole { BTreeSet::from([format!("?{}", r.target)]) } else { BTreeSet::new() })];
                for p in &r.premises {
                    let more: Vec<(Way, i64, BTreeSet<String>)> = if visible.contains(p) {
                        vec![(vec![(p.clone(), vec![])], STRICT, BTreeSet::new())]
                    } else {
                        ways.get(p).iter().flat_map(|w| &w.all).flat_map(|(w, gs)| gs.iter().map(move |g| (w.clone(), g.0, g.1.clone()))).collect()
                    };
                    if sofar.len() * more.len() > MANY * 10 {
                        return false;
                    }
                    let (mut next, mut seen) = (vec![], HashSet::new());
                    for (w, s, h) in &sofar {
                        for (w2, s2, h2) in &more {
                            let mut both: Way = w.iter().chain(w2).cloned().collect();
                            both.sort();
                            both.dedup();
                            let new = (both, *s.min(s2), h | h2);
                            if seen.insert(new.clone()) {
                                next.push(new);
                            }
                        }
                    }
                    sofar = next;
                    if sofar.len() > MANY {
                        return false;
                    }
                }
                let off: BTreeSet<&String> = r.discharge.iter().collect();
                for (w, s, h) in &sofar {
                    let mut w: Way = w.iter().map(|(x, d)| (x.clone(), d.iter().chain(off.iter().copied()).cloned().collect::<BTreeSet<_>>().into_iter().collect())).collect();
                    w.sort();
                    w.dedup();
                    changed |= put(ways, &r.target, &w, *s, &h.iter().filter(|a| !off.contains(a)).cloned().collect());
                }
            }
            if ways.values().any(|w| w.all.len() > MANY) {
                return false;
            }
        }
        true
    };
    for n in c.nodes.values() {
        for (s, h) in beginning(c, n) {
            put(&mut ways, &n.id, &vec![], s, &h);
        }
    }
    if !settle(&mut ways) {
        return None;
    }
    let ruled: HashSet<&String> = c.rules.iter().map(|r| &r.target).collect();
    for last in [false, true] {
        // first what has no support at all, then what only supports itself
        let dead: Vec<&String> = c.nodes.keys().filter(|i| !visible.contains(*i) && ways[*i].all.is_empty() && (last || !ruled.contains(i))).collect();
        for i in &dead {
            put(&mut ways, i, &vec![], STRICT, &BTreeSet::from([format!("!{i}")]));
        }
        if !dead.is_empty() && !settle(&mut ways) {
            return None;
        }
    }
    Some(ways)
}

/// The statements that must not look fine from above.
fn trouble(c: &Checker) -> HashMap<String, Json> {
    let mut out: HashMap<String, Json> = HashMap::new();
    for d in c.diags.iter().filter(|d| d.level == "error") {
        for i in d.nodes.iter().filter(|i| c.nodes.has(i)) {
            out.entry(i.clone()).or_insert_with(|| obj! {"id": i, "what": "error", "text": &d.msg});
        }
    }
    for n in c.nodes.values() {
        let (id, value) = (&n.id, c.truth.get(&n.id).map_or("", |t| t.value));
        let open = matches!(n.kind.as_str(), "rebuttal" | "question" | "formula");
        let found = if c.open_rebuttals.contains(id) {
            ("rebuttal", format!("{id} is not answered"))
        } else if value == "false" && !open && n.kind != "hypothesis" {
            ("false", format!("{id} is false"))
        } else if value == "unknown" && !open {
            ("undecided", format!("{id} is undecided"))
        } else {
            continue;
        };
        out.entry(id.clone()).or_insert_with(|| obj! {"id": id, "what": found.0, "text": found.1});
    }
    out
}

/// One arrow for all that lies between visible statements.
struct Arrow {
    premises: Vec<String>,
    target: String,
    strength: i64,
    hole: bool,
    broken: bool,
    together: bool,
    assumptions: Vec<String>,
    discharge: Vec<String>,
    rule: Option<usize>,
    through: Vec<String>,
    with: Vec<String>,
    marks: Vec<Json>,
}
impl Arrow {
    fn bad(&self) -> bool {
        self.marks.iter().any(|x| x.get("what").str() == Some("error"))
    }
    fn json(&self) -> Json {
        obj! {"premises": self.premises.clone(), "target": &self.target, "strength": self.strength, "hole": self.hole, "broken": self.broken, "together": self.together, "assumptions": self.assumptions.clone(),
        "discharge": self.discharge.clone(), "rule": self.rule, "through": self.through.clone(), "with": self.with.clone(), "marks": self.marks.clone()}
    }
}
/// An arrow between boxes that stand one below the other.
struct Link {
    from: Vec<String>,
    to: String,
    cls: &'static str,
    strength: i64,
    bad: bool,
    broken: Option<bool>,
    more: (&'static str, usize),
}
impl Link {
    /// What tells the page which arrow this is.
    fn add(&self, mut e: Json) -> Json {
        if let Json::Obj(x) = &mut e {
            if self.cls != "answers" {
                x.push((self.more.0.into(), self.more.1.into()));
            }
            if let Some(b) = self.broken {
                x.push(("broken".into(), b.into()));
            }
        }
        e
    }
}
#[derive(Clone)]
struct Spot {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    open: bool,
}
type Links = HashMap<String, Vec<String>>;
type Passed = HashMap<String, Set>;

struct Chart<'c, 'p> {
    c: &'c Checker<'p>,
    level: i64,
    opened: &'c [String],
    room: &'c dyn Fn(&str) -> i64,
    order: HashMap<String, usize>,
    trouble: HashMap<String, Json>,
    /// by inference
    rests: Links,
    /// and by attacks, answers and formulas
    behind: Links,
    ahead: Links,
    ties: Vec<Vec<String>>,
    visible: Set,
    base: Set,
}
/// The boxes, in order, with what stands where; and the arrows.
struct Drawn {
    boxes: Map<Json>,
    edges: Vec<Json>,
    width: f64,
    height: f64,
}
/// The boxes of the two upper levels while they are put in their places.
#[derive(Default)]
struct Placed {
    boxes: Map<Json>,
    spots: HashMap<String, Spot>,
    held: Vec<(String, String)>,
    right: f64,
}

impl<'c, 'p> Chart<'c, 'p> {
    fn new(c: &'c Checker<'p>, level: i64, opened: &'c [String], room: &'c dyn Fn(&str) -> i64) -> Self {
        let empty = || -> Links { c.nodes.keys().map(|i| (i.clone(), vec![])).collect() };
        let (mut rests, mut ahead) = (empty(), empty());
        for r in &c.rules {
            if let Some(x) = rests.get_mut(&r.target) {
                x.extend(r.premises.iter().cloned());
            }
        }
        let mut behind = rests.clone();
        for a in c.paper.attacks.iter().filter(|a| c.nodes.has(&a.src) && c.nodes.has(&a.dst)) {
            behind.get_mut(&a.dst).unwrap().push(a.src.clone());
        }
        for k in c.nodes.values() {
            for q in k.attrs.get("answers").into_iter().flatten() {
                if let Some(x) = behind.get_mut(q) {
                    x.push(k.id.clone());
                }
            }
        }
        for (name, f) in c.paper.formulas.iter().filter(|x| c.nodes.has(x.0)) {
            if let Form::Op(_, parts) = f {
                behind.get_mut(name).unwrap().extend(parts.iter().map(|p| c.name(p)).filter(|p| c.nodes.has(p)));
            }
        }
        for i in c.nodes.keys() {
            for x in &behind[i] {
                if let Some(y) = ahead.get_mut(x) {
                    y.push(i.clone());
                }
            }
        }
        let mut out = Chart { c, level, opened, room, order: c.nodes.keys().enumerate().map(|(k, i)| (i.clone(), k)).collect(), trouble: trouble(c), rests, behind, ahead, ties: vec![], visible: Set::new(), base: Set::new() };
        out.ties = c.paper.story.iter().flat_map(|s| &s.beats).map(|b| out.tied(b)).collect();
        let pick = |f: &dyn Fn(&Node) -> bool| -> Set { c.nodes.values().filter(|n| f(n)).map(|n| n.id.clone()).collect() };
        out.visible = match level {
            1 => pick(&|n| matches!(n.kind.as_str(), "question" | "conclusion")),
            2 => &pick(&|n| n.kind == "conclusion") | &out.ties.iter().flatten().cloned().collect(),
            _ => pick(&|n| level > 3 || show(&n.kind)),
        };
        out.base = out.visible.clone();
        if level == 3 {
            for i in c.nodes.keys().filter(|i| opened.contains(i) && out.base.contains(*i)) {
                let more = out.walk(i, &out.behind, &out.base);
                out.visible.extend(more);
            }
        }
        out
    }
    fn tied(&self, b: &Beat) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for x in &b.ties {
            let (neg, i) = tied_to(x);
            let name = if neg { self.c.name(&Form::Op("not", vec![Form::Atom(i.into())])) } else { i.to_string() };
            let i = if self.c.nodes.has(&name) { name } else { i.to_string() };
            if self.c.nodes.has(&i) && !out.contains(&i) {
                out.push(i);
            }
        }
        out
    }
    /// Everything that leads to i without passing one of these.
    fn walk(&self, i: &str, links: &Links, stop: &Set) -> Set {
        let (mut seen, mut todo) = (Set::new(), vec![i.to_string()]);
        while let Some(at) = todo.pop() {
            for x in links.get(&at).into_iter().flatten() {
                if x != i && !stop.contains(x) && !seen.contains(x) {
                    seen.insert(x.clone());
                    todo.push(x.clone());
                }
            }
        }
        seen
    }
    fn inside(&self, i: &str) -> Set {
        self.walk(i, &self.behind, &self.visible)
    }
    fn sorted<'a>(&self, ids: impl IntoIterator<Item = &'a String>) -> Vec<String> {
        let mut out: Vec<String> = ids.into_iter().cloned().collect();
        out.sort_by_key(|i| self.order.get(i).copied().unwrap_or(usize::MAX));
        out.dedup();
        out
    }
    fn marks<'a>(&self, ids: impl IntoIterator<Item = &'a String>) -> Vec<Json> {
        self.sorted(ids).iter().filter_map(|i| self.trouble.get(i).cloned()).collect()
    }
    /// The visible statements that one of these relies on directly.
    fn front<'a>(&'a self, links: &'a Links, from: &'a Set, i: &'a String) -> HashSet<&'a String> {
        from.iter().chain([i]).flat_map(|h| links.get(h).into_iter().flatten()).filter(|x| self.visible.contains(*x)).collect()
    }

    // ---- arrows ----
    /// One arrow for every set of visible premises, with what the full calculation gives for all that it hides.
    fn merged(&self) -> Vec<Arrow> {
        let (c, ways, mut out) = (self.c, fold(self.c, &self.visible), vec![]);
        let mut plain: HashMap<(BTreeSet<&String>, &String), Vec<usize>> = HashMap::new();
        for (k, r) in c.rules.iter().enumerate().filter(|x| x.1.premises.iter().all(|p| self.visible.contains(p))) {
            plain.entry((r.premises.iter().collect(), &r.target)).or_default().push(k);
        }
        for y in &self.sorted(&self.visible) {
            let hidden = self.walk(y, &self.rests, &self.visible);
            let mut front = self.front(&self.rests, &hidden, y);
            front.remove(y);
            if front.is_empty() {
                continue;
            }
            let mut found: Vec<Arrow> = vec![];
            for (way, grades) in ways.iter().flat_map(|w| &w[y].all) {
                let ids = self.sorted(way.iter().map(|x| &x.0));
                if ids.is_empty() || ids.contains(y) {
                    continue;
                }
                for (s, h) in grades {
                    let discharge: BTreeSet<&String> = way.iter().flat_map(|x| &x.1).collect();
                    let new = Arrow {
                        premises: ids.clone(),
                        target: y.clone(),
                        strength: *s,
                        hole: h.iter().any(|a| a.starts_with('?')),
                        broken: h.iter().any(|a| a.starts_with('!')),
                        together: false,
                        assumptions: h.iter().filter(|a| !a.starts_with(['?', '!'])).cloned().collect(),
                        discharge: discharge.into_iter().cloned().collect(),
                        rule: None,
                        through: vec![],
                        with: vec![],
                        marks: vec![],
                    };
                    let rank = |m: &Arrow| (m.broken, m.hole, -m.strength, m.assumptions.len());
                    match found.iter_mut().find(|m| m.premises == ids) {
                        None => found.push(new),
                        Some(old) if rank(&new) < rank(old) => *old = new,
                        _ => {}
                    }
                }
            }
            if ways.is_none() || found.len() > APART {
                let grade = c.chosen.get(y);
                let least = || c.rules.iter().filter(|r| r.target == *y).map(|r| r.strength).min().unwrap_or(1);
                found = vec![Arrow {
                    premises: self.sorted(front.iter().copied()),
                    target: y.clone(),
                    strength: grade.map_or_else(least, |g| g.0),
                    hole: false,
                    broken: grade.is_none(),
                    together: true,
                    assumptions: vec![],
                    discharge: vec![],
                    rule: None,
                    through: vec![],
                    with: vec![],
                    marks: vec![],
                }];
            }
            for mut m in found {
                if !m.together {
                    m.rule = plain.get(&(m.premises.iter().collect(), y)).into_iter().flatten().copied().find(|k| c.rules[*k].strength == m.strength);
                }
                if m.rule.is_none() {
                    let on = |h: &&String| self.rests[*h].iter().chain(self.walk(h, &self.rests, &self.visible).iter().flat_map(|g| &self.rests[g])).any(|x| m.premises.contains(x));
                    let (passed, rest): (Vec<&String>, Vec<&String>) = hidden.iter().partition(on);
                    (m.through, m.with) = (self.sorted(passed), self.sorted(rest));
                }
                m.marks = self.marks(&m.through);
                out.push(m);
            }
        }
        out
    }
    fn attacks(&self) -> Vec<(String, String, usize)> {
        let mut out: Vec<(String, String, usize)> = vec![];
        for a in self.c.paper.attacks.iter().filter(|a| self.c.nodes.has(&a.src) && self.c.nodes.has(&a.dst)) {
            let up = if self.visible.contains(&a.src) { vec![a.src.clone()] } else { self.reached(&a.src, &self.rests) };
            let down = if self.visible.contains(&a.dst) { vec![a.dst.clone()] } else { self.reached(&a.dst, &self.ahead) };
            for s in &up {
                for d in down.iter().filter(|d| *d != s) {
                    if !out.iter().any(|x| x.0 == *s && x.1 == *d) {
                        out.push((s.clone(), d.clone(), a.line));
                    }
                }
            }
        }
        out
    }
    /// The visible statements that something hidden leads to first.
    fn reached(&self, i: &String, links: &Links) -> Vec<String> {
        self.sorted(self.front(links, &self.walk(i, links, &self.visible), i))
    }

    // ---- the whole ----
    fn draw(&self) -> Json {
        let arrows = self.merged();
        let mut passed = Passed::new();
        arrows.iter().for_each(|m| passed.entry(m.target.clone()).or_default().extend(m.through.iter().cloned()));
        let got = if self.level == 3 { self.claims(&arrows, &passed) } else { self.column(&arrows, &passed) };
        let known: Set = self.visible.iter().flat_map(|i| self.inside(i)).collect();
        let mut home = vec![];
        for i in self.c.nodes.keys() {
            let boxes: Vec<String> = if got.boxes.has(i) {
                vec![i.clone()]
            } else if self.visible.contains(i) {
                self.boxes_of(i)
            } else {
                let on = Some(self.reached(i, &self.ahead)).filter(|x| !x.is_empty()).unwrap_or_else(|| self.reached(i, &self.behind));
                on.iter().flat_map(|x| self.boxes_of(x)).collect()
            };
            home.push((i.clone(), crate::text::once(boxes.into_iter().filter(|b| got.boxes.has(b))).into()));
        }
        let marks = self.marks(self.c.nodes.keys().filter(|i| !self.visible.contains(*i) && !known.contains(*i)));
        let boxes = Json::Obj(got.boxes.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        obj! {"boxes": boxes, "edges": got.edges, "width": got.width, "height": got.height, "level": self.level, "merged": arrows.iter().map(|m| m.json()).collect::<Vec<_>>(),
        "home": Json::Obj(home), "marks": marks, "together": arrows.iter().any(|m| m.together)}
    }
    fn boxes_of(&self, i: &String) -> Vec<String> {
        let told: Vec<String> = if self.level != 2 { vec![] } else { self.ties.iter().enumerate().filter(|x| x.1.contains(i)).map(|x| format!("§{}", x.0 + 1)).collect() };
        if told.is_empty() {
            vec![i.clone()]
        } else {
            told
        }
    }
    fn height(&self, text: &str, per_line: i64, more: i64) -> f64 {
        let rows = (room(text) + per_line - 1).div_euclid(per_line) + text.contains('$') as i64;
        (46 + LINE * rows.clamp(1, 4) + more) as f64
    }
    /// What is hidden behind a box and on none of its arrows.
    fn own(&self, i: &str, passed: &Passed) -> Set {
        let all = self.inside(i);
        passed.get(i).map_or(all.clone(), |p| &all - p)
    }
    fn is_open(&self, i: &String) -> bool {
        self.opened.contains(i)
    }

    fn claims(&self, arrows: &[Arrow], passed: &Passed) -> Drawn {
        let c = self.c;
        // the line keeps equal arrows apart
        let stand_in = |(k, m): (usize, &Arrow)| {
            let own = m.rule.map(|r| &c.rules[r]);
            Rc::new(Rule { premises: m.premises.clone(), target: m.target.clone(), strength: m.strength, discharge: m.discharge.clone(), when: own.map_or(String::new(), |r| r.when.clone()), via: own.and_then(|r| r.via.clone()), line: k, ..Rule::default() })
        };
        let view = View {
            nodes: c.nodes.values().filter(|n| self.visible.contains(&n.id)).cloned().collect(),
            rules: arrows.iter().enumerate().map(stand_in).collect(),
            attacks: self.attacks(),
            cycles: c.cycles.iter().filter(|x| x.iter().all(|i| self.visible.contains(i))).cloned().collect(),
        };
        let map = layout(c, &view, self.room, 25);
        let mut boxes = Map::new();
        for (n, (x, y, h)) in view.nodes.iter().zip(&map.pos) {
            let holds = if self.base.contains(&n.id) { self.walk(&n.id, &self.behind, &self.base).len() } else { 0 };
            boxes.set(&n.id, obj! {"id": &n.id, "kind": &n.kind, "x": *x, "y": *y, "w": SLIM, "h": *h, "holds": holds, "open": holds > 0 && self.is_open(&n.id), "marks": self.marks(&self.own(&n.id, passed))});
        }
        // an arrow that hides nothing is the inference itself
        let told = |e: Json| {
            let Some(m) = e.get("rule").int().map(|k| (k, &arrows[k as usize])) else { return e };
            let Json::Obj(mut x) = e else { return e };
            x.retain(|x| x.0 != "rule");
            x.push(m.1.rule.map_or(("merged".into(), m.0.into()), |r| ("rule".into(), r.into())));
            x.push(("broken".into(), m.1.broken.into()));
            if m.1.bad() {
                x.iter_mut().filter(|x| x.0 == "bad").for_each(|x| x.1 = true.into());
            }
            Json::Obj(x)
        };
        Drawn { boxes, edges: map.edges.into_iter().map(told).collect(), width: map.width, height: map.height }
    }

    // ---- the two upper levels: one below the other, in order ----
    /// What is inside a box, one level down.
    fn parts(&self, b: &String, top: bool) -> Vec<String> {
        if let Some(k) = b.strip_prefix('§') {
            return k.parse::<usize>().ok().filter(|k| *k > 0).map_or(vec![], |k| self.ties[k - 1].clone());
        }
        if top && self.level == 1 && !self.ties.is_empty() {
            let mut below = self.walk(b, &self.rests, &Set::new());
            below.insert(b.clone());
            return self.ties.iter().enumerate().filter(|x| x.1.iter().any(|i| below.contains(i))).map(|x| format!("§{}", x.0 + 1)).collect();
        }
        if self.c.nodes.get(b).unwrap().kind == "question" {
            return vec![];
        }
        let shown = self.shown();
        let inner = self.walk(b, &self.behind, &shown);
        let front: Set = if top { inner.iter().chain([b]).flat_map(|h| &self.rests[h]).filter(|x| shown.contains(*x) && *x != b).cloned().collect() } else { Set::new() };
        self.sorted(if front.is_empty() { &inner } else { &front })
    }
    fn shown(&self) -> Set {
        self.c.nodes.values().filter(|n| show(&n.kind)).map(|n| n.id.clone()).collect()
    }
    /// A box with its width and height.
    fn a_box(&self, i: &String, top: bool, passed: &Passed) -> (Vec<(String, Json)>, f64, f64) {
        let (w, per_line) = if top { (WIDE, 45) } else { (SLIM, 25) };
        let done = |x: Json, w: f64, h: f64| {
            let Json::Obj(mut x) = x else { unreachable!() };
            x.push(("w".into(), w.into()));
            x.push(("h".into(), h.into()));
            (x, w, h)
        };
        let Some(k) = i.strip_prefix('§') else {
            let n = self.c.nodes.get(i).unwrap();
            let h = if n.kind == "formula" { 32.0 } else { self.height(&n.text, per_line, (self.room)(i)) };
            let marks = if top { self.marks(&self.own(i, passed)) } else { self.marks(&self.walk(i, &self.behind, &self.shown())) };
            return done(obj! {"id": i, "kind": &n.kind, "marks": marks, "outside": top && self.level == 2}, w, h);
        };
        let tale = self.c.paper.story.as_ref();
        let number = k.parse::<usize>().unwrap_or(0);
        let beat = if k == "t" { None } else { tale.and_then(|s| if number > 0 { s.beats.get(number - 1) } else { s.one.as_ref() }) };
        let Some(beat) = beat else {
            let title = self.c.paper.meta.get("title").map_or("", |x| x);
            return done(obj! {"id": i, "kind": "title", "text": title, "marks": Vec::<Json>::new(), "outside": false}, WIDE, self.height(title, 45, 0));
        };
        let ties = self.tied(beat);
        let grades: Vec<&Grade> = ties.iter().filter_map(|x| self.c.chosen.get(x)).collect();
        let mut own: Set = ties.iter().cloned().collect();
        if number > 0 && self.level == 2 {
            ties.iter().for_each(|x| own.extend(self.own(x, passed)));
        }
        let (mut grade, mut more) = (Json::Null, 0);
        let count = ties.iter().filter(|x| !matches!(self.c.nodes.get(x).unwrap().kind.as_str(), "question" | "rebuttal")).count();
        if !grades.is_empty() && grades.len() == count {
            let both: BTreeSet<&String> = grades.iter().flat_map(|g| &g.1).collect();
            let assumptions: Vec<String> = both.iter().filter(|a| !a.starts_with('?')).map(|a| a.to_string()).collect();
            more = if assumptions.is_empty() { 0 } else { 26 };
            grade = obj! {"strength": grades.iter().map(|g| g.0).min().unwrap(), "hole": both.iter().any(|a| a.starts_with('?')), "assumptions": assumptions};
        }
        done(obj! {"id": i, "kind": "beat", "number": number, "text": &beat.text, "line": beat.line, "ties": ties, "grade": grade, "marks": self.marks(&own), "outside": false}, w, self.height(&beat.text, per_line, more))
    }
    #[allow(clippy::too_many_arguments)]
    fn place(&self, i: &String, x: f64, y: f64, above: &[String], row: &[String], passed: &Passed, out: &mut Placed) -> f64 {
        let top = above.is_empty();
        let (mut b, w, h) = self.a_box(i, top, passed);
        let mut parts = self.parts(i, top);
        parts.retain(|p| !above.contains(p));
        let open = !parts.is_empty() && self.is_open(i);
        b.extend([("x".into(), (x + w / 2.0).into()), ("y".into(), y.into()), ("holds".into(), parts.len().into()), ("open".into(), open.into())]);
        out.boxes.set(i, Json::Obj(b));
        out.spots.insert(i.clone(), Spot { x: x + w / 2.0, y, w, h, open });
        out.right = out.right.max(x + w);
        let mut down = y;
        if open {
            let above = [above, std::slice::from_ref(i)].concat();
            for p in parts {
                let fresh = !out.boxes.has(&p) && !row.contains(&p);
                out.held.push((p.clone(), i.clone()));
                if fresh {
                    down = self.place(&p, x + w + STEP, down, &above, row, passed, out) + 16.0;
                }
            }
        }
        (y + h).max(down - 16.0)
    }

    fn column(&self, arrows: &[Arrow], passed: &Passed) -> Drawn {
        let (c, of) = (self.c, |kind: &'static str| self.c.nodes.values().filter(move |n| n.kind == kind));
        let mut row: Vec<String> = vec![];
        if self.level == 1 {
            if c.paper.meta.get("title").is_some_and(|x| !x.is_empty()) {
                row.push("§t".into());
            }
            if c.paper.story.as_ref().is_some_and(|s| s.one.is_some()) {
                row.push("§0".into());
            }
            for q in of("question") {
                row.push(q.id.clone());
                let mine: Vec<String> = of("conclusion").filter(|k| k.attrs.get("answers").is_some_and(|a| a.contains(&q.id)) && !row.contains(&k.id)).map(|k| k.id.clone()).collect();
                row.extend(mine);
            }
            let rest: Vec<String> = of("conclusion").filter(|k| !row.contains(&k.id)).map(|k| k.id.clone()).collect();
            row.extend(rest);
        } else {
            row.extend((1..=self.ties.len()).map(|k| format!("§{k}")));
            row.extend(of("conclusion").filter(|n| !self.ties.iter().any(|t| t.contains(&n.id))).map(|n| n.id.clone()));
        }
        let links = self.between(arrows, &row);
        let at: HashMap<&str, i64> = row.iter().enumerate().map(|(k, b)| (b.as_str(), k as i64)).collect();
        let far = links.iter().flat_map(|l| l.from.iter().map(|a| (at[a.as_str()] - at[l.to.as_str()]).abs())).max().unwrap_or(1).max(1);
        let left = (40 + 26 + 15 * far.min(8) + if links.iter().any(|l| l.from.len() > 1) { 24 } else { 0 }) as f64;
        let mut out = Placed::default();
        let mut y = 40.0;
        for i in &row {
            y = self.place(i, left, y, &[], &row, passed, &mut out) + GAP;
        }
        let spot = |i: &str| &out.spots[i];
        let mut edges = vec![];
        for (p, i) in &out.held {
            let (a, b) = (spot(p), spot(i));
            let (x1, y1, x2, y2) = (a.x - a.w / 2.0, a.y + (a.h / 2.0).min(24.0), b.x + b.w / 2.0, b.y + (b.h / 2.0).min(24.0));
            let m = (x1 + x2) / 2.0;
            edges.push(obj! {"a": p, "b": i, "d": format!("M{x1:.1},{y1:.1} C{m:.1},{y1:.1} {m:.1},{y2:.1} {x2:.1},{y2:.1}"), "cls": "member", "bad": false, "arrow": false});
        }
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for l in &links {
            let (j, b) = (l.to.as_str(), spot(&l.to));
            let k = seen.entry(j).or_default();
            *k += 1;
            let into = links.iter().filter(|x| x.to == l.to).count();
            let high = b.y + b.h * *k as f64 / (into + 1) as f64;
            let joint = l.from.len() > 1;
            let end = if joint { left - 24.0 } else { left };
            for i in &l.from {
                let (a, gap) = (spot(i), at[j] - at[i.as_str()]);
                let d = if gap.abs() == 1 && !joint && !a.open && !b.open {
                    let x = a.x + if matches!(l.cls, "attack" | "answers") { 60.0 } else { 0.0 };
                    let (y1, y2) = if gap > 0 { (a.y + a.h, b.y) } else { (a.y, b.y + b.h) };
                    format!("M{x:.1},{y1:.1} L{x:.1},{y2:.1}")
                } else {
                    let (y1, out) = (a.y + a.h * if gap > 0 { 0.7 } else { 0.3 }, left - 26.0 - 15.0 * gap.abs().min(8) as f64 - if joint { 24.0 } else { 0.0 });
                    format!("M{left:.1},{y1:.1} C{out:.1},{y1:.1} {out:.1},{high:.1} {end:.1},{high:.1}")
                };
                edges.push(l.add(obj! {"a": i, "b": j, "d": d, "cls": l.cls, "bad": l.bad, "arrow": !joint}));
            }
            if joint {
                edges.push(l.add(obj! {"a": "", "b": j, "all": l.from.clone(), "d": format!("M{end:.1},{high:.1} L{left:.1},{high:.1}"), "cls": l.cls, "bad": l.bad, "arrow": true, "dot": arr![end, high]}));
            }
        }
        Drawn { boxes: out.boxes, edges, width: out.right + 40.0, height: y - GAP + 40.0 }
    }

    /// The arrows of the statements, drawn between the boxes that tell them.
    fn between(&self, arrows: &[Arrow], row: &[String]) -> Vec<Link> {
        let at: HashMap<&str, usize> = row.iter().enumerate().map(|(k, b)| (b.as_str(), k)).collect();
        let place = |b: &String| at.get(b.as_str()).copied();
        // the box that told i last before j
        let near = |i: &String, j: &String| {
            let have: Vec<String> = self.boxes_of(i).into_iter().filter(|b| place(b).is_some()).collect();
            if have.contains(j) {
                return None;
            }
            let here = place(j);
            let before = have.iter().filter(|b| place(b) < here).max_by_key(|b| place(b)).cloned();
            before.or_else(|| have.iter().min_by_key(|b| place(b)).cloned())
        };
        let mut out: Vec<Link> = vec![];
        for (k, m) in arrows.iter().enumerate() {
            for j in self.boxes_of(&m.target).into_iter().filter(|j| place(j).is_some()) {
                let mut src: Vec<String> = m.premises.iter().filter_map(|p| near(p, &j)).collect();
                src.sort_by_key(place);
                src.dedup();
                if src.is_empty() {
                    continue;
                }
                let more = m.rule.filter(|_| self.level != 2).map_or(("merged", k), |r| ("rule", r));
                let new = Link { from: src, to: j, cls: strength_name(m.strength), strength: m.strength, bad: m.bad(), broken: Some(m.broken), more };
                match out.iter_mut().find(|o| o.from == new.from && o.to == new.to) {
                    None => out.push(new),
                    Some(old) if (new.broken, -new.strength) < (old.broken, -old.strength) => *old = new,
                    _ => {}
                }
            }
        }
        for (s, d, line) in self.attacks() {
            for j in self.boxes_of(&d).into_iter().filter(|j| place(j).is_some()) {
                if let Some(i) = near(&s, &j) {
                    out.push(Link { from: vec![i], to: j, cls: "attack", strength: 0, bad: self.c.open_rebuttals.contains(&s), broken: None, more: ("line", line) });
                }
            }
        }
        for k in self.c.nodes.values().filter(|n| n.kind == "conclusion") {
            for q in k.attrs.get("answers").into_iter().flatten().filter(|q| self.visible.contains(*q)) {
                for j in self.boxes_of(q).into_iter().filter(|j| place(j).is_some()) {
                    let Some(i) = near(&k.id, &j) else { continue };
                    if !out.iter().any(|o| o.cls == "answers" && o.from == [i.clone()] && o.to == j) {
                        out.push(Link { from: vec![i], to: j, cls: "answers", strength: 0, bad: false, broken: None, more: ("", 0) });
                    }
                }
            }
        }
        out
    }
}

/// The map at one level: 1 one sentence, 2 the story, 3 the claims. The fourth is the whole map.
pub fn chart(c: &Checker, level: i64, opened: &[String], room: &dyn Fn(&str) -> i64) -> Result<Json, String> {
    if !(1..=3).contains(&level) {
        return Err("there is no such level".into());
    }
    if level == 2 && !c.paper.story.as_ref().is_some_and(|s| !s.beats.is_empty()) {
        return Err("this paper has no story yet".into());
    }
    Ok(Chart::new(c, level, opened, room).draw())
}
