//! What if this did not hold?
//!
//! Something the paper starts from is set aside, and the argument is worked out again without it. The text stays as it is.
//! Set aside means undecided, not false: what is shown is what the paper could still say if nobody knew.
//! A statement of the form "if A1, then ..." (lambda A1) does not need A1, so it is worked out in the world where A1 holds.
use crate::check::{Checker, Gone};
use crate::digits::sources;
use crate::json::Json;
use crate::map::Map;
use crate::model::*;
use crate::text::*;
use crate::truth::{Grounds, Truth};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

type Ids = BTreeSet<String>;
fn root(kind: &str) -> bool {
    matches!(kind, "assume" | "given" | "evidence" | "equation" | "figure" | "table" | "code")
}

/// What came of the argument.
struct World {
    gone: Ids,
    grades: Map<Vec<Grade>>,
    chosen: Map<Grade>,
    truth: Map<Truth>,
    open: BTreeSet<String>,
    waits: HashSet<String>,
    standing: HashMap<String, String>,
}
impl World {
    fn of(c: &Checker, gone: &Ids) -> World {
        World {
            gone: gone.clone(),
            grades: c.grades.clone(),
            chosen: c.chosen.clone(),
            truth: c.truth.clone(),
            open: c.open_rebuttals.clone(),
            waits: c.nodes.keys().filter(|i| c.waiting(i)).cloned().collect(),
            standing: c.nodes.values().filter(|n| n.kind == "conclusion").map(|n| (n.id.clone(), c.standing(&n.id))).collect(),
        }
    }
    /// How firmly a statement is held up; 0 if it is not.
    fn strength(&self, id: &str) -> i64 {
        let all = match self.chosen.get(id) {
            Some(g) => std::slice::from_ref(g),
            None => self.grades.get(id).map_or(&[][..], |x| x),
        };
        let best = all.iter().filter(|g| !g.1.iter().any(|a| a.starts_with('?'))).map(|g| g.0).max();
        best.filter(|_| self.truth.get(id).is_some_and(|t| t.value == "true")).unwrap_or(0)
    }
    fn value(&self, id: &str) -> &str {
        self.truth.get(id).map_or("", |t| t.value)
    }
}
type Known = HashMap<Ids, Rc<World>>;

fn world(base: &Checker, gone: &Ids, known: &mut Known) -> Rc<World> {
    if let Some(w) = known.get(gone) {
        return w.clone();
    }
    let got = if gone.is_empty() { World::of(base, gone) } else { without(base, gone, known) };
    let got = Rc::new(got);
    known.insert(gone.clone(), got.clone());
    got
}
fn without(base: &Checker, gone: &Ids, known: &mut Known) -> World {
    let mut states = base.states.clone();
    for i in gone.iter().filter(|i| base.states.has(i)) {
        states.set(i, crate::code::State { status: "never", values: Json::Null, grid: None, note: format!("{i} is set aside"), record: Json::Null });
    }
    let mut c = Checker::new(base.paper, states);
    let mut aside = Gone { ids: gone.clone(), holes: base.rules.iter().filter(|r| r.hole).map(|r| r.target.clone()).collect(), ..Gone::default() };
    let mut rules = vec![];
    for r in c.rules.iter().filter(|r| !gone.contains(&r.target)) {
        if !r.discharge.iter().any(|a| gone.contains(a)) {
            rules.push(r.clone());
            continue;
        }
        let other = world(base, &gone.iter().filter(|x| !r.discharge.contains(x)).cloned().collect(), known);
        let held: Vec<&str> = gone.difference(&other.gone).map(|x| x.as_str()).collect();
        let mut premises = vec![];
        for p in &r.premises {
            // a statement as it is where the assumption holds
            let name = format!("{p} if {}", held.join(", "));
            if let Some(n) = c.nodes.get(p).filter(|_| !c.nodes.has(&name)) {
                let node = Node { id: name.clone(), kind: "given".into(), body: String::new(), attrs: Map::new(), mentions: vec![], imported: Some(other.grades.get(p).cloned().unwrap_or_default()), ..(**n).clone() };
                c.nodes.set(&name, Rc::new(node));
                let t = other.truth.get(p).cloned();
                let t = t.map_or(Truth { value: "unknown", basis: "derived", note: String::new(), grounds: Grounds::new() }, |t| Truth { basis: if t.basis.is_empty() { "derived" } else { t.basis }, ..t });
                aside.supposed.insert(name.clone(), t);
            }
            premises.push(name);
        }
        rules.push(Rc::new(Rule { premises, ..(**r).clone() }));
    }
    c.rules = rules;
    c.aside = Some(aside);
    c.argue();
    World::of(&c, gone)
}

/// The sources, and the statements that start from each.
fn leans(c: &Checker) -> Map<Vec<String>> {
    let mut out: Map<Vec<String>> = Map::new();
    for n in c.nodes.values().filter(|n| root(&n.kind) && !c.user_ruled(&n.id)) {
        let keys = n.attrs.get("cite").into_iter().flatten().cloned().chain(sources(&n.body));
        for k in once(keys.filter(|k| !k.is_empty())) {
            out.keep(k, vec![]).push(n.id.clone());
        }
    }
    out
}

/// The shortest way from what is set aside to a conclusion, by what changes in between.
fn way(c: &Checker, gone: &Ids, end: &str, moved: &Map<&'static str>) -> Vec<String> {
    let p = c.paper;
    let mut todo: Vec<String> = c.nodes.keys().filter(|i| gone.contains(*i)).cloned().collect();
    let mut came: HashMap<String, Option<String>> = todo.iter().map(|i| (i.clone(), None)).collect();
    let mut k = 0;
    while let Some(at) = todo.get(k).cloned() {
        k += 1;
        let named = |e: &str| !e.is_empty() && p.words(e).contains(&at);
        let mut steps: Vec<&str> = c.rules.iter().filter(|r| r.premises.contains(&at) || named(&r.when)).map(|r| r.target.as_str()).collect();
        steps.extend(p.attacks.iter().filter(|a| a.src == at).map(|a| a.dst.as_str()));
        steps.extend(c.nodes.values().filter(|n| n.attrs.get("test").into_iter().flatten().any(|e| named(e)) || p.matches.get(&n.id).is_some_and(|e| named(e))).map(|n| n.id.as_str()));
        for x in steps {
            if !came.contains_key(x) && (moved.has(x) || x == end) {
                came.insert(x.into(), Some(at.clone()));
                todo.push(x.into());
            }
        }
    }
    let (mut out, mut at) = (vec![], end.to_string());
    while let Some(Some(x)) = came.get(&at) {
        at = x.clone();
        out.push(at.clone());
    }
    out.reverse();
    out
}

struct End {
    id: String,
    text: String,
    change: &'static str,
    before: String,
    after: String,
    more: Vec<String>,
    way: Vec<String>,
}
/// What becomes of the paper without these statements.
fn compare(c: &Checker, gone: &Ids, known: &mut Known) -> (Map<&'static str>, Vec<End>) {
    let (base, then) = (world(c, &Ids::new(), known), world(c, gone, known));
    let mut nodes: Map<&'static str> = c.nodes.keys().filter(|i| gone.contains(*i)).map(|i| (i.clone(), "aside")).collect();
    for n in c.nodes.values().filter(|n| !gone.contains(&n.id) && n.kind != "question") {
        let id = n.id.as_str();
        if n.kind == "rebuttal" {
            if then.open.contains(id) && !base.open.contains(id) || then.waits.contains(id) && !base.waits.contains(id) {
                nodes.set(id, "stands");
            }
            continue;
        }
        let (a, b) = (base.strength(id), then.strength(id));
        if b < a {
            nodes.set(id, if b > 0 { "weaker" } else { "undecided" });
        } else if base.value(id) == "false" && then.value(id) != "false" {
            nodes.set(id, "undecided");
        }
    }
    let mut ends = vec![];
    for k in c.nodes.values().filter(|n| n.kind == "conclusion") {
        let id = k.id.as_str();
        let (a, b) = (base.strength(id), then.strength(id));
        let more: Vec<String> = match (then.chosen.get(id), base.chosen.get(id)) {
            (Some(x), Some(y)) if a > 0 && b > 0 => x.1.difference(&y.1).cloned().collect(),
            _ => vec![],
        };
        let change = match () {
            _ if a == 0 => "open",
            _ if b == 0 => "undecided",
            _ if b < a => "weaker",
            _ if !more.is_empty() => "assumes",
            _ => "same",
        };
        ends.push(End {
            id: id.into(),
            text: k.text.clone(),
            change,
            before: base.standing[id].clone(),
            after: if b > 0 { then.standing[id].clone() } else { "undecided".into() },
            more: if change == "assumes" { more } else { vec![] },
            way: if matches!(change, "undecided" | "weaker") { way(c, gone, id, &nodes) } else { vec![] },
        });
    }
    (nodes, ends)
}

/// One statement, or every statement that starts from one source, is set aside.
pub fn aside(c: &Checker, what: &str) -> Result<Json, String> {
    let (keys, mut also) = (leans(c), vec![]);
    let own = c.nodes.get(what).is_some_and(|n| root(&n.kind) || matches!(n.kind.as_str(), "claim" | "hypothesis"));
    let ids = if own { vec![what.to_string()] } else { keys.get(what).cloned().ok_or(format!("{what} is nothing that can be set aside: it is no statement that the argument starts from and no source"))? };
    if !own {
        for i in &ids {
            let others: Vec<String> = keys.iter().filter(|(k, v)| *k != what && v.contains(i)).map(|x| x.0.clone()).collect();
            if !others.is_empty() {
                also.push((i.clone(), others.into()));
            }
        }
    }
    let (nodes, ends) = compare(c, &ids.iter().cloned().collect(), &mut Known::new());
    let ends: Vec<Json> = ends.into_iter().map(|e| obj! {"id": e.id, "text": e.text, "change": e.change, "before": e.before, "after": e.after, "more": e.more, "way": e.way}).collect();
    Ok(obj! {"what": what, "source": !own, "ids": ids, "also": Json::Obj(also), "nodes": Json::Obj(nodes.iter().map(|(k, v)| (k.clone(), (*v).into())).collect()), "ends": ends})
}

/// Everything the argument starts from, one by one. First what nothing has checked and a conclusion falls without.
pub fn all_aside(c: &Checker) -> Json {
    let mut known = Known::new();
    let mut out: Vec<(Json, bool, Vec<String>)> = vec![];
    for n in c.nodes.values().filter(|n| root(&n.kind) && !c.user_ruled(&n.id)) {
        let (basis, note) = c.truth.get(&n.id).map_or(("", ""), |t| (t.basis, &t.note));
        let checked = !matches!(basis, "assumed" | "given" | "reported");
        out.push((obj! {"what": &n.id, "source": false, "kind": kind_name(&n.kind).unwrap_or(""), "text": &n.text, "ids": vec![n.id.clone()], "checked": checked, "basis": note}, checked, vec![n.id.clone()]));
    }
    for (k, ids) in leans(c).iter() {
        out.push((obj! {"what": k, "source": true, "kind": "source", "text": "", "ids": ids.clone(), "checked": true, "basis": "cited"}, true, ids.clone()));
    }
    let mut items = vec![];
    for (mut x, checked, ids) in out {
        let ends: Vec<End> = compare(c, &ids.into_iter().collect(), &mut known).1.into_iter().filter(|e| !matches!(e.change, "same" | "open")).collect();
        let rank = ends.iter().map(|e| ["undecided", "weaker", "assumes"].iter().position(|r| *r == e.change).unwrap()).min().unwrap_or(3);
        let key = (rank, checked, std::cmp::Reverse(ends.len()));
        if let Json::Obj(x) = &mut x {
            let ends: Vec<Json> = ends.into_iter().map(|e| obj! {"id": e.id, "change": e.change, "before": e.before, "after": e.after, "more": e.more, "way": e.way}).collect();
            x.push(("ends".into(), ends.into()));
        }
        items.push((key, x));
    }
    items.sort_by_key(|x| x.0);
    Json::Arr(items.into_iter().map(|x| x.1).collect())
}
