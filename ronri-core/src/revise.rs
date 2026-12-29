//! Does a revision keep the argument? What could be argued before should still be argued, at least as strongly and
//! on no further assumptions. What does not carry over is reported here; the checker alone would not mention it.
//!
//! Statements are matched by their wording, then by their name. Whether a changed wording still means the same is not known.
use crate::check::{short, Checker, MAX_ROUTES};
use crate::map::Map;
use crate::model::*;
use crate::re;
use crate::text::fields;
use std::collections::{BTreeSet, HashMap, HashSet};

fn words(n: &Node) -> String {
    fields(if n.body.is_empty() { &n.text } else { &n.body }).join(" ")
}

/// Old name -> new name. No two statements are sent to the same one.
fn pairs(old: &Checker, new: &Checker) -> Map<String> {
    let mut out: Map<String> = Map::new();
    for (i, n) in old.nodes.iter() {
        if new.nodes.get(i).is_some_and(|m| words(m) == words(n)) {
            out.set(i, i.clone());
        }
    }
    let key = |n: &Node| (n.kind.clone(), words(n));
    let count = |c: &Checker| c.nodes.values().fold(HashMap::new(), |mut m, n| {
        *m.entry(key(n)).or_insert(0) += 1;
        m
    });
    let (was, now) = (count(old), count(new));
    let found: HashMap<_, String> = new.nodes.iter().filter(|x| !out.has(x.0)).map(|(i, n)| (key(n), i.clone())).collect();
    for (i, n) in old.nodes.iter() {
        let k = key(n);
        if let (false, Some(x)) = (out.has(i) || k.1.is_empty(), found.get(&k)) {
            if was[&k] == 1 && now[&k] == 1 {
                out.set(i, x.clone()); // renamed
            }
        }
    }
    let taken: HashSet<String> = out.values().cloned().collect();
    for i in old.nodes.keys() {
        if !out.has(i) && new.nodes.has(i) && !taken.contains(i) {
            out.set(i, i.clone());
        }
    }
    out
}

/// The ways a statement can be argued for without a gap.
fn full(c: &Checker, id: &str) -> Vec<Grade> {
    c.grades.get(id).into_iter().flatten().filter(|g| !g.1.iter().any(|a| a.starts_with('?'))).cloned().collect()
}
/// Where in the argument for a statement something is first taken for granted.
fn entry(c: &Checker, id: &str, a: &str) -> String {
    let Some(g) = c.chosen.get(id) else { return String::new() };
    let (mut todo, mut seen) = (std::collections::VecDeque::from([(id.to_string(), g.clone())]), HashSet::new());
    while let Some(at) = todo.pop_front() {
        let Some((rule, src)) = c.why.get(&at) else { continue };
        if !seen.insert(at.clone()) {
            continue;
        }
        if let Some(r) = a.strip_prefix('¬').filter(|r| c.conceded.get(&at.0).is_some_and(|x| x.iter().any(|y| y == r))) {
            return format!("{r} is conceded against {}", at.0);
        }
        if let Some(r) = rule.as_ref().filter(|r| r.premises.iter().any(|p| p == a)) {
            return format!("line {},  {} {} {}", r.line, r.premises.join(", "), arrow_of(r.strength), r.target);
        }
        todo.extend(src.iter().filter(|x| x.1 .1.contains(a)).cloned());
    }
    String::new()
}
fn because(text: &str) -> String {
    let t = re!(r"  \((\w+)\)$").sub(&text.replace("weak spot: ", ""), "");
    if t.is_empty() {
        t
    } else {
        format!(" ({})", re!(r"\s+").sub(&t, " "))
    }
}
fn list(x: &BTreeSet<String>) -> String {
    x.iter().cloned().collect::<Vec<_>>().join(", ")
}
fn tell(c: &Checker, a: &str) -> String {
    match a.strip_prefix('¬').and_then(|r| c.nodes.get(r)) {
        Some(n) => format!("the limitation {} ({})", n.id, short(&n.text)),
        None => format!("{a} ({})", c.describe(a)),
    }
}

pub struct Comparison<'a> {
    old: &'a Checker<'a>,
    new: &'a Checker<'a>,
    to: Map<String>,
    pub weaker: Vec<String>,
    pub stronger: Vec<String>,
    /// may be weaker; only the author, or the next run, can tell
    pub unsure: Vec<String>,
    /// conclusions that stand as they did, or better
    kept: usize,
}

impl<'a> Comparison<'a> {
    pub fn new(old: &'a Checker<'a>, new: &'a Checker<'a>) -> Comparison<'a> {
        let mut c = Comparison { old, new, to: pairs(old, new), weaker: vec![], stronger: vec![], unsure: vec![], kept: 0 };
        let mut reported: HashSet<String> = HashSet::new();
        for n in old.nodes.values().filter(|n| n.kind == "conclusion") {
            let bad = c.lost(n);
            if !bad.is_empty() {
                c.weaker.push(bad);
                reported.insert(n.id.clone());
            } else if !full(old, &n.id).is_empty() {
                let doubt = c.doubtful(n);
                if doubt.is_empty() {
                    c.kept += 1;
                } else {
                    c.unsure.push(doubt);
                }
            }
            let better = c.gained(n);
            if !better.is_empty() {
                c.stronger.push(better);
            }
        }
        for n in old.nodes.values().filter(|n| n.kind == "claim") {
            // a claim that weakens a conclusion has been named there
            if c.to.has(&n.id) && old.reach(&n.id).is_disjoint(&reported) {
                let bad = c.lost(n);
                if !bad.is_empty() {
                    c.weaker.push(bad);
                }
            }
        }
        c
    }

    // ---- names ----
    fn token(&self, a: &str) -> String {
        let name = a.strip_prefix(['¬', '?']).unwrap_or(a);
        let mark = &a[..a.len() - name.len()];
        match self.to.get(name) {
            Some(x) => format!("{mark}{x}"),
            None if self.old.paper.extern_.has(name) => a.into(),
            None => format!("{mark}\0{name}"),
        }
    }
    /// Old assumptions under their new names. Admitting a rebuttal that stood unanswered is no loss.
    fn carried(&self, h: &BTreeSet<String>) -> BTreeSet<String> {
        h.iter().map(|a| self.token(a)).chain(self.old.open_rebuttals.iter().map(|r| self.token(&format!("¬{r}")))).collect()
    }
    fn name(&self, n: &Node) -> String {
        match self.to.get(&n.id).filter(|x| **x != n.id) {
            None => self.old.label(&n.id),
            Some(now) => format!("{}, now called {now},", self.old.label(&n.id)),
        }
    }

    // ---- what does not carry over ----
    fn lost(&self, n: &Node) -> String {
        let (old, new) = (self.old, self.new);
        let ways = full(old, &n.id);
        let routes: Vec<Grade> = ways.iter().map(|(s, h)| (*s, self.carried(h))).collect();
        if routes.is_empty() {
            return String::new(); // there was no complete argument that could have been lost
        }
        let name = self.name(n);
        let Some(i) = self.to.get(&n.id) else { return if n.kind == "conclusion" { format!("{name} is gone") } else { String::new() } };
        let there = new.nodes.get(i).unwrap();
        if n.kind == "conclusion" && there.kind != n.kind {
            return format!("{name} is no longer a conclusion but {}", kind_name(&there.kind).unwrap_or(""));
        }
        let now = full(new, i);
        let all = new.grades.get(i).map_or(&[][..], |g| g);
        if now.is_empty() {
            let gaps: BTreeSet<String> = all.iter().flat_map(|g| &g.1).filter_map(|a| a.strip_prefix('?')).map(String::from).collect();
            return format!("{name} has lost its support{}", if gaps.is_empty() { String::new() } else { format!(": nothing complete leads to {}", list(&gaps)) });
        }
        let gone: Vec<&Grade> = routes.iter().filter(|g| !now.iter().any(|(s, h)| *s >= g.0 && h.is_subset(&g.1))).collect();
        let doubt = if !gone.is_empty() && all.len() >= MAX_ROUTES { " (not every route could be examined)" } else { "" };
        let Some(first) = old.chosen.get(&n.id) else { return String::new() };
        let was = (first.0, self.carried(&first.1));
        if let Some((s, h)) = new.chosen.get(i).filter(|g| gone.contains(&&was) && now.contains(g)) {
            let mut parts = vec![];
            if *s < was.0 {
                parts.push(format!("is now {}, no longer {}{}", strength_name(*s), strength_name(was.0), because(&new.weakest(i, was.0))));
            }
            for a in h.difference(&was.1) {
                parts.push(format!("now also {} {}{}", if a.starts_with('¬') { "admits" } else { "assumes" }, tell(new, a), because(&entry(new, i, a))));
            }
            if !parts.is_empty() {
                return format!("{name} {}{doubt}", parts.join("; it "));
            }
        }
        if !gone.is_empty() {
            let key = |g: &Grade| (g.0, -(g.1.len() as i64));
            let (s, h) = gone.iter().fold(gone[0], |b, g| if key(g) > key(b) { g } else { b });
            let own: HashSet<String> = ways.iter().flat_map(|g| &g.1).map(|x| self.token(x)).collect();
            let mut real: Vec<String> = h.iter().filter(|a| own.contains(*a)).map(|a| a.replace('\0', "")).collect();
            real.sort();
            let on = if real.is_empty() { "without any assumption".into() } else { format!("assuming only {}", real.join(", ")) };
            return format!("{name} has lost a way to reach it: {}, {on}{doubt}", strength_name(*s));
        }
        let before: HashSet<String> = self.facing(old, &n.id).iter().filter_map(|r| self.to.get(r).cloned()).collect();
        let facing: Vec<String> = self.facing(new, i).into_iter().filter(|r| !before.contains(r)).map(|r| new.label(&r)).collect();
        if !facing.is_empty() {
            return format!("{name} now faces {} without an answer", facing.join(", "));
        }
        if let (Some(a), Some(b)) = (old.truth.get(&n.id), new.truth.get(i)) {
            if a.value == "true" && b.value != "true" && !new.states.values().any(|s| s.status != "fresh") {
                return format!("{name} was established and is now {}: {}", if b.value == "false" { "false" } else { "undecided" }, b.note);
            }
        }
        String::new()
    }

    /// Unanswered rebuttals of a statement, or of anything it relies on.
    fn facing(&self, c: &Checker, id: &str) -> BTreeSet<String> {
        c.paper.attacks.iter().filter(|a| c.open_rebuttals.contains(&a.src) && c.reach(&a.dst).contains(id)).map(|a| a.src.clone()).collect()
    }

    fn doubtful(&self, n: &Node) -> String {
        let (i, name, new) = (self.to.get(&n.id).unwrap(), self.name(n), self.new);
        let changed = |a: &&String| {
            let b = a.trim_start_matches('¬');
            let from = self.to.iter().find(|x| x.1 == b).map(|x| x.0);
            from.is_some_and(|x| words(self.old.nodes.get(x).unwrap()) != words(new.nodes.get(b).unwrap()))
        };
        let reworded: Vec<String> = new.chosen.get(i).into_iter().flat_map(|g| &g.1).filter(changed).cloned().collect();
        if !reworded.is_empty() {
            return format!("{name} relies on {}, whose wording has changed. Check that it does not ask for more than before", reworded.join(", "));
        }
        match (self.old.truth.get(&n.id), new.truth.get(i)) {
            (Some(a), Some(b)) if a.value == "true" && b.value == "unknown" => format!("{name} was established and is undecided until the programs have run: {}", b.note),
            _ => String::new(),
        }
    }

    // ---- what is better than before ----
    fn gained(&self, n: &Node) -> String {
        let new = self.new;
        let Some(i) = self.to.get(&n.id) else { return String::new() };
        let Some((s, h)) = new.chosen.get(i).filter(|g| full(new, i).contains(g)) else { return String::new() };
        let Some(first) = self.old.chosen.get(&n.id).filter(|g| full(self.old, &n.id).contains(g)) else {
            return format!("{} now has complete support: {}{}", self.name(n), strength_name(*s), if h.is_empty() { String::new() } else { format!(", assuming {}", list(h)) });
        };
        let mut parts = vec![];
        if *s > first.0 {
            parts.push(format!("is now {}, no longer {}", strength_name(*s), strength_name(first.0)));
        }
        for a in &first.1 {
            let limit = a.strip_prefix('¬');
            if h.contains(&self.token(a)) || limit.is_some_and(|r| self.to.get(r).is_some_and(|x| new.open_rebuttals.contains(x))) {
                continue;
            }
            let kind = self.to.get(a.trim_start_matches('¬')).and_then(|x| new.nodes.get(x)).filter(|t| limit.is_none() && t.kind != "assume");
            let now = kind.map_or(String::new(), |t| format!(", which is now {}", kind_name(&t.kind).unwrap_or("")));
            parts.push(format!("no longer {} {}{now}", if limit.is_some() { "has to admit" } else { "assumes" }, tell(self.old, a)));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!("{} {}", self.name(n), parts.join("; it "))
        }
    }

    /// Said when nothing got weaker. Empty if there was nothing to keep.
    pub fn verdict(&self) -> &'static str {
        match self.kept {
            _ if !self.weaker.is_empty() || !self.unsure.is_empty() => "",
            0 => "",
            1 => "The conclusion stands as strongly as before, on no new assumptions",
            _ => "All conclusions stand as strongly as before, on no new assumptions",
        }
    }
}
