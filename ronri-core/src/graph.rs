//! The argument map: support on top, conclusions at the bottom.
use crate::check::Checker;
use crate::json::Json;
use crate::logic::Form;
use crate::model::{Node, Rule};
use crate::text::ch;
use crate::re;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const W: f64 = 208.0;
const GAPX: f64 = 28.0;
const GAPY: f64 = 74.0;
pub const LINE: i64 = 19;

type Point = (f64, f64);

pub struct Layout {
    /// middle, top and height of every box, in the order of the nodes
    pub pos: Vec<(f64, f64, f64)>,
    pub edges: Vec<Json>,
    pub width: f64,
    pub height: f64,
}

/// How much room a text takes; characters of East Asian scripts count twice.
pub fn room(t: &str) -> i64 {
    let t = re!(r"\\[a-zA-Z]+").sub(&re!(r"[${}]").sub(t, ""), "x");
    t.chars().map(|c| if c as u32 > 0x2E80 { 2 } else { 1 }).sum()
}
fn curve(pts: &[Point]) -> String {
    let mut d = format!("M{:.1},{:.1}", pts[0].0, pts[0].1);
    for w in pts.windows(2) {
        let ((x1, y1), (x2, y2)) = (w[0], w[1]);
        let m = (y1 + y2) / 2.0;
        d += &format!(" C{x1:.1},{m:.1} {x2:.1},{m:.1} {x2:.1},{y2:.1}");
    }
    d
}

/// What is drawn: the whole map, or one with stand-ins for what it hides.
pub struct View {
    pub nodes: Vec<Rc<Node>>,
    pub rules: Vec<Rc<Rule>>,
    /// from, to, line
    pub attacks: Vec<(String, String, usize)>,
    pub cycles: Vec<Vec<String>>,
}
impl View {
    pub fn whole(c: &Checker) -> View {
        let attacks = c.paper.attacks.iter().map(|a| (a.src.clone(), a.dst.clone(), a.line)).collect();
        View { nodes: c.nodes.values().cloned().collect(), rules: c.rules.clone(), attacks, cycles: c.cycles.clone() }
    }
}

pub fn layout(c: &Checker, view: &View, extra: impl Fn(&str) -> i64, per_line: i64) -> Layout {
    let names: Vec<&str> = view.nodes.iter().map(|x| x.id.as_str()).collect();
    let index: HashMap<&str, usize> = names.iter().enumerate().map(|(i, n)| (*n, i)).collect();
    let n = names.len();
    // upper, lower, kind
    let mut links: Vec<(usize, usize, &'static str)> = vec![];
    let mut link = |a: &str, b: &str, kind| {
        if let (Some(&a), Some(&b)) = (index.get(a), index.get(b)) {
            links.push((a, b, kind));
        }
    };
    for r in &view.rules {
        r.premises.iter().for_each(|p| link(p, &r.target, "support"));
    }
    view.attacks.iter().for_each(|a| link(&a.1, &a.0, "attack")); // a rebuttal sits below what it attacks
    let lines: HashMap<(usize, usize), usize> = view.attacks.iter().filter_map(|a| Some(((*index.get(a.1.as_str())?, *index.get(a.0.as_str())?), a.2))).collect();
    let joined: HashSet<(usize, usize)> = links.iter().flat_map(|l| [(l.0, l.1), (l.1, l.0)]).collect();
    for (name, f) in c.paper.formulas.iter() {
        // a formula hangs together with the statements it is about
        let (Some(&me), Form::Op(op, parts)) = (index.get(name.as_str()), f) else { continue };
        for part in parts.iter().map(|x| c.name(x)) {
            let Some(&p) = index.get(part.as_str()) else { continue };
            if joined.contains(&(p, me)) {
                continue;
            }
            let free = *op == "not"
                || c.opposite(&part).filter(|o| index.contains_key(o.as_str())).is_none_or(|o| {
                    !joined.contains(&(index[o.as_str()], me)) && !view.rules.iter().any(|r| r.premises.contains(name) && r.premises.contains(&o))
                });
            if free {
                links.push((p, me, "member"));
            }
        }
    }
    for k in &view.nodes {
        for q in k.attrs.get("answers").into_iter().flatten() {
            if let (Some(&a), Some(&b)) = (index.get(k.id.as_str()), index.get(q.as_str())) {
                links.push((a, b, "answers"));
            }
        }
    }

    // levels, leaving out the edges that close a circle
    let mut down: Vec<Vec<usize>> = vec![vec![]; n];
    links.iter().for_each(|l| down[l.0].push(l.1));
    let (mut state, mut back, mut post) = (vec![0u8; n], HashSet::new(), vec![]);
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        state[root] = 1;
        let mut work = vec![(root, 0)];
        while let Some((v, at)) = work.last_mut() {
            let v = *v;
            match down[v].get(*at) {
                Some(&w) => {
                    *at += 1;
                    if state[w] == 1 {
                        back.insert((v, w));
                    } else if state[w] == 0 {
                        state[w] = 1;
                        work.push((w, 0));
                    }
                }
                None => {
                    state[v] = 2;
                    post.push(v);
                    work.pop();
                }
            }
        }
    }
    let mut seen = HashSet::new();
    let dag: Vec<(usize, usize)> = links.iter().map(|l| (l.0, l.1)).filter(|e| !back.contains(e) && seen.insert(*e)).collect();
    let (mut out, mut fed) = (vec![vec![]; n], vec![false; n]);
    for &(a, b) in &dag {
        out[a].push(b);
        fed[b] = true;
    }
    let mut level = vec![0i64; n];
    for &v in post.iter().rev() {
        for &b in &out[v] {
            level[b] = level[b].max(level[v] + 1);
        }
    }
    for &v in &post {
        // pull support down to just above where it is used
        if let (Some(low), false) = (out[v].iter().map(|&b| level[b]).min(), fed[v]) {
            level[v] = low - 1;
        }
    }

    // edges that span levels get waypoints so that they do not cross boxes
    let mut layers: Vec<Vec<usize>> = vec![vec![]; level.iter().max().copied().unwrap_or(0) as usize + 1];
    let mut linked = vec![false; n];
    for l in &links {
        linked[l.0] = true;
        linked[l.1] = true;
    }
    (0..n).filter(|&i| linked[i]).for_each(|i| layers[level[i] as usize].push(i));
    let loose: Vec<usize> = (0..n).filter(|&i| !linked[i]).collect(); // unconnected boxes go below the map
    let mut chains: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut near: Vec<Vec<usize>> = vec![vec![]; n];
    let mut on: Vec<i64> = level.clone();
    for &(a, b) in &dag {
        let mut chain = vec![a];
        for lv in level[a] + 1..level[b] {
            let d = near.len();
            near.push(vec![]);
            on.push(lv);
            layers[lv as usize].push(d);
            chain.push(d);
        }
        chain.push(b);
        for w in chain.windows(2) {
            near[w[0]].push(w[1]);
            near[w[1]].push(w[0]);
        }
        chains.insert((a, b), chain);
    }
    let width = |i: usize| if i < n { W } else { 24.0 };
    let mut place = vec![0usize; near.len()];
    layers.iter().for_each(|l| l.iter().enumerate().for_each(|(i, &x)| place[x] = i));
    for sweep in 0..24 {
        let order: Vec<usize> = if sweep % 2 == 0 { (0..layers.len()).collect() } else { (0..layers.len()).rev().collect() };
        for lv in order {
            let from = lv as i64 + if sweep % 2 == 0 { -1 } else { 1 };
            let many = layers.get(from as usize).filter(|_| from >= 0).map_or(0, |l| l.len()).max(1) as f64;
            let size = layers[lv].len().max(1) as f64;
            let mut key: Vec<(f64, usize)> = layers[lv]
                .iter()
                .map(|&x| {
                    let (mut sum, mut k) = (0.0, 0);
                    for &m in near[x].iter().filter(|&&m| on[m] == from) {
                        sum += place[m] as f64 / many;
                        k += 1;
                    }
                    (if k > 0 { sum / k as f64 } else { place[x] as f64 / size }, x)
                })
                .collect();
            key.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            layers[lv] = key.into_iter().map(|k| k.1).collect();
            layers[lv].iter().enumerate().for_each(|(i, &x)| place[x] = i);
        }
    }
    let mut x = vec![0.0f64; near.len()];
    for layer in &layers {
        let total: f64 = layer.iter().map(|&i| width(i) + GAPX).sum();
        let mut cur = -total / 2.0;
        for &i in layer {
            x[i] = cur + width(i) / 2.0;
            cur += width(i) + GAPX;
        }
    }
    for sweep in 0..30 {
        for k in 0..layers.len() {
            let layer = &layers[if sweep % 2 == 1 { k } else { layers.len() - 1 - k }];
            let want: Vec<f64> = layer.iter().map(|&i| if near[i].is_empty() { x[i] } else { near[i].iter().fold(0.0, |s, &m| s + x[m]) / near[i].len() as f64 }).collect();
            let (mut left, mut right) = (vec![0.0f64; layer.len()], vec![0.0f64; layer.len()]);
            for i in 0..layer.len() {
                left[i] = if i == 0 { want[i] } else { want[i].max(left[i - 1] + (width(layer[i - 1]) + width(layer[i])) / 2.0 + GAPX) };
            }
            for i in (0..layer.len()).rev() {
                right[i] = if i + 1 == layer.len() { want[i] } else { want[i].min(right[i + 1] - (width(layer[i + 1]) + width(layer[i])) / 2.0 - GAPX) };
            }
            for (i, &m) in layer.iter().enumerate() {
                x[m] = (left[i] + right[i]) / 2.0;
            }
        }
    }
    let shift = layers.iter().flatten().map(|&i| x[i] - width(i) / 2.0).reduce(f64::min).unwrap_or(0.0) - 40.0;
    let tall_of = |i: usize| {
        let node = &view.nodes[i];
        if node.kind == "formula" {
            return 32.0;
        }
        let rows = (room(&node.text) + per_line - 1).div_euclid(per_line) + node.text.contains('$') as i64;
        (46 + LINE * rows.min(4) + extra(names[i])) as f64
    };
    let mut pos = vec![(0.0, 0.0, 0.0); near.len()];
    let mut y = 40.0;
    for layer in &layers {
        let tall = layer.iter().filter(|&&i| i < n).map(|&i| tall_of(i)).reduce(f64::max).unwrap_or(40.0);
        for &i in layer {
            pos[i] = (x[i] - shift, y, if i < n { tall_of(i) } else { tall });
        }
        y += tall + GAPY;
    }
    for row in loose.chunks(4) {
        for (j, &i) in row.iter().enumerate() {
            pos[i] = (40.0 + W / 2.0 + j as f64 * (W + GAPX), y, tall_of(i));
        }
        y += row.iter().map(|&i| tall_of(i)).reduce(f64::max).unwrap() + GAPX;
    }
    let right_edge = (0..pos.len()).map(|i| pos[i].0 + width(i) / 2.0).reduce(f64::max).unwrap_or(0.0) + 40.0;

    // from the bottom of a to the top of b, or to the joint
    let track = |a: usize, b: usize, end: Point| {
        let chain = &chains[&(a, b)];
        let mut pts = vec![(pos[a].0, pos[a].1 + pos[a].2)];
        for &d in &chain[1..chain.len() - 1] {
            pts.push((pos[d].0, pos[d].1));
            pts.push((pos[d].0, pos[d].1 + pos[d].2));
        }
        pts.push(end);
        pts
    };
    // an edge that closes a circle goes back around the right side
    let around = |a: usize, b: usize| {
        let ((ax, ay, ah), (bx, by, bh)) = (pos[a], pos[b]);
        let (x1, x2) = (ax + W / 2.0, bx + W / 2.0);
        let (out, m1, m2) = (x1.max(x2) + 46.0, ay + ah / 2.0, by + bh / 2.0);
        format!("M{x1:.1},{m1:.1} C{out:.1},{m1:.1} {out:.1},{m2:.1} {x2:.1},{m2:.1}")
    };
    let loops: HashSet<(&str, &str)> = view.cycles.iter().flat_map(|path| (0..path.len()).map(move |i| (path[i].as_str(), path[(i + 1) % path.len()].as_str()))).collect();
    let mut edges = vec![];
    let mut into: Vec<(usize, Vec<(usize, &Rc<Rule>)>)> = vec![];
    let mut which: HashMap<usize, usize> = HashMap::new();
    for (k, r) in view.rules.iter().enumerate().filter(|x| !x.1.premises.is_empty()) {
        let Some(&t) = index.get(r.target.as_str()) else { continue };
        let at = *which.entry(t).or_insert_with(|| {
            into.push((t, vec![]));
            into.len() - 1
        });
        let first = into[at].1.iter().find(|x| x.1 == r).map_or(k, |x| x.0); // equal rules share the number of the first
        into[at].1.push((first, r));
    }
    for (t, rules) in &into {
        let named = rules.iter().filter(|(_, r)| r.via.as_deref().is_some_and(|v| !matches!(v, "" | "declared" | "gate" | "part")) || !r.when.is_empty() || !r.discharge.is_empty()).count() > 1;
        let step = if named { 96f64.min(190.0 / (rules.len() - 1) as f64) } else { 34.0 }; // room for their labels
        for (i, (rid, r)) in rules.iter().enumerate() {
            let spread = (i as f64 - (rules.len() - 1) as f64 / 2.0) * step;
            let ps: Vec<(usize, &str)> = r.premises.iter().filter_map(|p| Some((*index.get(p.as_str())?, p.as_str()))).collect();
            let forward: Vec<&str> = ps.iter().filter(|p| !back.contains(&(p.0, *t))).map(|p| p.1).collect();
            let joint = forward.len() > 1;
            let (jx, jy) = (pos[*t].0 + spread, pos[*t].1 - 24.0);
            let kind = crate::model::strength_name(r.strength);
            for (p, name) in ps {
                let bad = loops.contains(&(name, r.target.as_str()));
                let (d, arrow) = if back.contains(&(p, *t)) {
                    (around(p, *t), true)
                } else {
                    (curve(&track(p, *t, if joint { (jx, jy) } else { (jx, pos[*t].1) })), !joint)
                };
                edges.push(obj! {"a": name, "b": &r.target, "d": d, "cls": kind, "bad": bad, "arrow": arrow, "rule": *rid});
            }
            if joint {
                let d = format!("M{jx:.1},{jy:.1} L{jx:.1},{:.1}", pos[*t].1);
                edges.push(obj! {"a": "", "b": &r.target, "all": forward, "d": d, "cls": kind, "bad": false, "arrow": true, "dot": arr![jx, jy], "rule": *rid});
            }
        }
    }
    for &(a, b, kind) in links.iter().filter(|l| l.2 != "support") {
        let attack = kind == "attack";
        let d = if back.contains(&(a, b)) {
            around(a, b)
        } else {
            let mut pts = track(a, b, (pos[b].0, pos[b].1));
            if attack {
                let last = pts.len() - 1;
                pts[0].0 += 44.0; // keep clear of the support arrows
                pts[last].0 += 44.0;
                pts.reverse();
            }
            curve(&pts)
        };
        let (src, dst) = if attack { (names[b], names[a]) } else { (names[a], names[b]) };
        edges.push(obj! {"a": src, "b": dst, "d": d, "cls": kind, "bad": attack && c.open_rebuttals.contains(src), "arrow": kind != "member", "line": lines.get(&(a, b)).copied()});
    }
    pos.truncate(n);
    Layout { pos, edges, width: right_edge, height: y }
}

/// The number of characters above 0xFFFF before a position: a page counts in UTF-16.
pub struct Wide(Vec<usize>);
impl Wide {
    pub fn new(text: &str) -> Wide {
        Wide(if text.is_ascii() { vec![] } else { ch(text).iter().enumerate().filter(|x| *x.1 as u32 > 0xFFFF).map(|x| x.0).collect() })
    }
    pub fn at(&self, i: isize) -> i64 {
        i as i64 + self.0.partition_point(|&k| (k as isize) < i) as i64
    }
    /// The other way: a position in characters.
    pub fn back(&self, i: i64) -> i64 {
        i - self.0.iter().enumerate().take_while(|(k, &w)| (w + k) as i64 + 1 < i).count() as i64
    }
}
