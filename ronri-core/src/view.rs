//! A paper as data for the page: the map, the outline, the findings and their repairs.
use crate::check::{check, Checker};
use crate::code::command;
use crate::eval::{evaluate, in_text};
use crate::graph::{layout, Wide};
use crate::json::Json;
use crate::json::Json::{Arr, Null, Obj};
use crate::model::*;
use crate::parser::{parse, shelf};
use crate::parts::{segments, Disk};
use crate::tex::{conflict, ours};
use crate::text::*;
use crate::truth::wording;
use crate::value::V;
use crate::{adopt, re};
use std::collections::BTreeSet;
use std::rc::Rc;

fn list<'a, T: 'a>(xs: impl IntoIterator<Item = &'a T>, f: impl Fn(&T) -> Json) -> Json {
    Arr(xs.into_iter().map(f).collect())
}
pub fn words(x: &[String]) -> Json {
    x.to_vec().into()
}
fn grade_json(g: &Grade) -> Json {
    let known: Vec<String> = g.1.iter().filter(|a| !a.starts_with('?')).cloned().collect();
    obj! {"strength": g.0, "hole": known.len() < g.1.len(), "assumptions": known}
}
pub fn grade_text(g: &Grade) -> String {
    if g.1.iter().any(|a| a.starts_with('?')) {
        return "incomplete".into();
    }
    let more = if g.1.is_empty() { String::new() } else { format!(", assuming {}", g.1.iter().cloned().collect::<Vec<_>>().join(", ")) };
    strength_name(g.0).to_string() + &more
}
/// The strongest grade on the fewest assumptions; the first of several.
fn top(gs: &[Grade]) -> Option<&Grade> {
    let key = |g: &Grade| (g.0, -(g.1.len() as i64));
    gs.iter().fold(None, |best: Option<&Grade>, g| if best.is_some_and(|b| key(b) >= key(g)) { best } else { Some(g) })
}
fn best(c: &Checker, id: &str) -> Grade {
    c.chosen.get(id).or_else(|| c.grades.get(id).and_then(|g| top(g))).cloned().unwrap_or((3, BTreeSet::new()))
}

/// How a statement is argued for, as a tree.
pub fn explain(c: &Checker, id: &str) -> String {
    fn walk(c: &Checker, name: &str, g: &Grade, prefix: &str, tail: &str, out: &mut Vec<String>) {
        let n = c.nodes.get(name).unwrap();
        let own = g.1.len() == 1 && g.1.contains(name);
        let mark = if own { String::new() } else { format!(": {}", grade_text(g)) };
        out.push(format!("{prefix}{tail}{name} [{}{mark}] {}", kind_name(&n.kind).unwrap_or(""), n.text));
        let deeper = prefix.to_string()
            + match tail {
                "" => "",
                "├─ " => "│  ",
                _ => "   ",
            };
        let Some((rule, src)) = c.why.get(&(name.to_string(), g.clone())) else { return };
        let Some(r) = rule else {
            if let Some(t) = c.truth.get(name).filter(|t| !t.note.is_empty()) {
                out.push(format!("{deeper}   {}: {}", t.value, t.note));
            }
            return;
        };
        if r.hole {
            out.push(format!("{deeper}└─ ... (support still missing)"));
            return;
        }
        let mut how = format!("{} {}", arrow_of(r.strength), strength_name(r.strength));
        if let Some(v) = r.via.as_ref().filter(|v| !v.is_empty()) {
            how += &format!(", {v}");
        }
        if !r.discharge.is_empty() {
            how += &format!(", lambda discharges {}", r.discharge.join(", "));
        }
        out.push(format!("{deeper}│ {how}  (line {})", r.line));
        for (i, (p, g)) in src.iter().enumerate() {
            walk(c, p, g, &deeper, if i + 1 == src.len() { "└─ " } else { "├─ " }, out);
        }
    }
    let node = c.nodes.get(id).unwrap();
    let Some(first) = c.grades.get(id).and_then(|g| top(g)) else {
        return format!("{id} [{}] {}", kind_name(&node.kind).unwrap_or(""), node.text);
    };
    let mut out = vec![];
    walk(c, id, c.chosen.get(id).unwrap_or(first), "", "", &mut out);
    if c.truth.has(id) {
        out.push(c.rests(id));
    }
    let routes = c.routes(id);
    if routes > 1 {
        out.push(format!("\n{routes} routes lead to {id} (whether they are independent is not checked)"));
    }
    for a in c.chosen.get(id).iter().flat_map(|g| &g.1).filter(|a| !a.starts_with('?')) {
        out.push(format!("assuming {a}: {}", c.describe(a)));
    }
    out.join("\n")
}

/// What one arrow computes: strength and assumptions of the inputs, and of the output.
fn working(c: &Checker, r: &Rc<Rule>) -> Json {
    let way = c.why.get(&(r.target.clone(), best(c, &r.target)));
    let inputs: Vec<(String, Grade)> = match way {
        Some((Some(rule), src)) if Rc::ptr_eq(rule, r) => src.clone(),
        _ => r.premises.iter().map(|p| (p.clone(), best(c, p))).collect(),
    };
    let union: BTreeSet<String> = inputs.iter().flat_map(|x| x.1 .1.iter().cloned()).collect();
    let extra: BTreeSet<String> = c.conceded.get(&r.target).into_iter().flatten().map(|x| format!("¬{x}")).collect();
    let strength = inputs.iter().map(|x| x.1 .0).chain([r.strength]).min().unwrap();
    let out = (strength, union.iter().filter(|a| !r.discharge.contains(a)).chain(&extra).cloned().collect());
    let one = |(p, g): &(String, Grade)| {
        let mut x = obj! {"id": p};
        if let (Obj(a), Obj(b)) = (&mut x, grade_json(g)) {
            a.extend(b);
        }
        x
    };
    let removed: Vec<String> = r.discharge.iter().filter(|a| union.contains(*a)).cloned().collect();
    obj! {"inputs": list(&inputs, one), "out": grade_json(&out), "conceded": extra.into_iter().collect::<Vec<_>>(), "removed": removed}
}

fn patterns(p: &Paper, std: bool) -> Vec<Json> {
    let param = |q: &Param| obj! {"name": &q.name, "kind": &q.kind, "question": &q.question, "default": q.default.clone(), "unit": &q.unit};
    p.patterns.values().map(|p| obj! {"name": &p.name, "std": std, "params": list(&p.params, param)}).collect()
}

/// The printed text with the computed number, at the same precision.
fn corrected(v: &V, printed: &str) -> String {
    let m = re!(r"[-+]?(?:\d[\d,]*\.?\d*|\.\d+)(?:[eE][-+]?\d+)?").search(printed);
    let (Some(m), Some(x)) = (m, v.num().filter(|x| !v.is_bool() && x.is_finite())) else { return String::new() };
    let places = match m.s(0).split_once('.') {
        Some((_, d)) if !d.to_lowercase().contains('e') => len(d),
        _ => 0,
    };
    format!("{}{x:.places$}{}", cut(printed, 0, m.start()), m.rest())
}

/// Repairs that can be applied with one click.
fn fixes(c: &Checker, d: &Diag, text: &[char]) -> Vec<Json> {
    let p = c.paper;
    let id = d.nodes.first().map_or("", |x| x);
    let node = p.nodes.get(id);
    let fix = |label: String, ops: Vec<Json>| obj! {"label": label, "ops": ops};
    let set = |more: Vec<(&str, Json)>| {
        let mut x = vec![("op".to_string(), "set_node".into()), ("id".into(), id.into())];
        x.extend(more.into_iter().map(|(k, v)| (k.to_string(), v)));
        Obj(x)
    };
    let mine = node.is_some_and(|n| ours(&n.env).is_some() && n.start >= 0);
    let replace = |a: isize, b: isize, t: &str| obj! {"op": "replace", "start": a as i64, "end": b as i64, "text": t};
    match (d.code.as_str(), node) {
        ("unsupported", Some(n)) if n.kind == "hypothesis" => {
            return if mine { vec![fix(format!("Make {id} an Assumption"), vec![set(vec![("kind", "assume".into())])])] } else { vec![] };
        }
        ("unsupported", Some(n)) => {
            let near: Vec<String> = once(n.mentions.iter().cloned()).into_iter().filter(|x| x != id && p.nodes.get(x).is_some_and(|n| !matches!(n.kind.as_str(), "question" | "rebuttal"))).collect();
            let mut out = vec![];
            if !near.is_empty() {
                out.push(fix(format!("Infer It from {}", near.join(", ")), vec![obj! {"op": "add_rule", "premises": near, "target": id}]));
            }
            if mine && n.kind == "claim" && d.notes.iter().any(|x| x.contains("hypothesis")) {
                out.push(fix(format!("Make {id} a Hypothesis"), vec![set(vec![("kind", "hypothesis".into())])]));
            }
            out.push(fix("Mark the Support as Missing".into(), vec![obj! {"op": "add_rule", "premises": arr![], "target": id}]));
            return out;
        }
        ("hidden-assumption", Some(n)) if mine => {
            let need: BTreeSet<String> = c.chosen.get(id).iter().flat_map(|g| &g.1).filter(|a| !a.starts_with('?')).map(|a| a.trim_start_matches('¬').to_string()).collect();
            let all: BTreeSet<String> = need.iter().chain(n.attrs.get("under").into_iter().flatten()).cloned().collect();
            let label = format!("Admit {} in {id}", need.into_iter().collect::<Vec<_>>().join(", "));
            return vec![fix(label, vec![set(vec![("attrs", obj! {"under": all.into_iter().collect::<Vec<_>>()})])])];
        }
        ("overclaim", _) if mine => {
            let top = c.grades.get(id).into_iter().flatten().map(|g| g.0).max().unwrap_or(0);
            return vec![fix(format!("Declare {id} as {}", ["", "Conjecture", "Empirical", "Strict"][top.clamp(0, 3) as usize]), vec![set(vec![("strength", top.into())])])];
        }
        ("aimless", _) if mine => {
            let qs = p.nodes.values().filter(|q| q.kind == "question").take(3);
            return qs.map(|q| fix(format!("Answer {}", q.id), vec![set(vec![("attrs", obj! {"answers": arr![&q.id]})])])).collect();
        }
        ("open-rebuttal", _) if mine => return vec![fix("Accept as a Limitation".into(), vec![set(vec![("attrs", obj! {"concede": arr!["yes"]})])])],
        ("conflict", _) => {
            let line = |at: usize| text[..at].iter().filter(|c| **c == '\n').count() + 1;
            let Some(x) = conflict().all(text, 0).into_iter().find(|x| line(x.start()) == d.line) else { return vec![] };
            let side = |k: usize, or: &str| x.opt(k).filter(|s| !s.is_empty()).unwrap_or(or.into());
            let keep = |label: String, t: String| fix(label, vec![replace(x.start() as isize, x.end() as isize, &t)]);
            return vec![keep(format!("Keep {}", side(1, "the First")), x.s(2)), keep(format!("Keep {}", side(4, "the Second")), x.s(3)), keep("Keep Both".into(), x.s(2) + &x.s(3))];
        }
        _ => {}
    }
    if let Some((a, b, t)) = &d.fix {
        return vec![fix(format!("Write {t}"), vec![replace(*a, *b, t)])];
    }
    match (d.code.as_str(), node) {
        ("value", _) => {
            for v in p.values.iter().filter(|v| v.line == d.line && d.msg.contains(&v.text)) {
                let after = st(&text[(v.end as usize + 1).min(text.len())..(v.end as usize + 200).min(text.len())]);
                let Ok(got) = evaluate(&v.expr, &c.env, p).and_then(|g| in_text(&g.value, &v.text, &after, &p.units)) else { continue };
                let good = corrected(&got.1, &v.text);
                if !good.is_empty() && good != v.text {
                    return vec![fix(format!("Write {good}"), vec![replace(v.start, v.end, &good)])];
                }
            }
            vec![]
        }
        ("unit", _) => {
            let Some(m) = d.notes.iter().find_map(|x| re!(r"say it:  unit (.+): (\S.*?)   \(or 1").mat(x)) else { return vec![] };
            let say = |label: String, unit: &str| fix(label, vec![obj! {"op": "add_unit", "value": m.s(1), "unit": unit, "line": d.line}]);
            vec![say(format!("It Is in {}", m.s(2)), &m.s(2)), say("It Has No Unit".into(), "1")]
        }
        ("hidden", _) => {
            let own = d.nodes.iter().filter(|x| p.nodes.get(x).is_some_and(|n| n.hidden == "self"));
            own.map(|x| fix(format!("Show {x}"), vec![obj! {"op": "hide", "id": x, "on": false}])).collect()
        }
        ("judgement", Some(_)) if !d.notes.join(" ").contains("by=") => {
            let none = Obj(["judged", "by", "on", "why", "seen"].iter().map(|k| (k.to_string(), arr![])).collect());
            vec![fix("Clear the Judgement".into(), vec![set(vec![("attrs", none)])])]
        }
        ("abstract", Some(_)) => vec![fix(format!("State {id} in the Abstract"), vec![obj! {"op": "state", "id": id}])],
        ("abstract", None) if p.abstract_.is_none() => {
            let ends = p.nodes.values().filter(|k| k.kind == "conclusion").map(|k| obj! {"op": "state", "id": &k.id}).collect();
            vec![fix("Write an Abstract from the Conclusions".into(), ends)]
        }
        ("abstract", None) => {
            let Some(at) = p.loose.iter().find(|x| x.0 == d.line && d.msg.contains(&x.1)) else { return vec![] };
            let state = |label: String, id: &str| fix(label, vec![obj! {"op": "state", "id": id, "start": at.2 as i64, "end": at.3 as i64}]);
            let ends = p.nodes.values().filter(|k| matches!(k.kind.as_str(), "conclusion" | "claim" | "question"));
            [state("Background only".into(), "")].into_iter().chain(ends.map(|k| state(format!("It states {}", k.id), &k.id))).collect()
        }
        _ => vec![],
    }
}

/// The sources that can be cited, with their titles.
fn bib_keys(path: &str, names: &str, disk: &dyn Disk) -> Json {
    let mut out: crate::map::Map<String> = crate::map::Map::new();
    for name in names.split(',').map(strip).filter(|n| !n.is_empty()) {
        let full = joined(&folder(path), &format!("{name}{}", if name.ends_with(".bib") { "" } else { ".bib" }));
        let Some(data) = disk.read(&full) else { continue };
        let text = String::from_utf8_lossy(&data).replace("\r\n", "\n").replace('\r', "\n");
        for part in re!(r"^\s*@(?=\w+\s*\{)", "m").split(&text) {
            let part = ch(&part);
            let Some(m) = re!(r"(?!comment|string|preamble)\w+\s*\{\s*([^,\s]+)", "i").at(&part, 0) else { continue };
            let title = re!(r#"\btitle\s*=\s*[{"](.+?)[}"]\s*,?\s*$"#, "mi").find(&part, 0).map_or(String::new(), |t| t.s(1).replace(['{', '}'], ""));
            out.set(m.s(1), title);
        }
    }
    Obj(out.iter().map(|(k, v)| (k.clone(), v.into())).collect())
}

/// Every single number a program reported, with the expression that refers to it.
struct Number {
    expr: String,
    key: String,
    value: String,
    number: bool,
}
fn flat(name: &str, value: &Json, path: &[Json], out: &mut Vec<Number>) {
    let deeper = |k: Json| [path, &[k]].concat();
    let shown = match value {
        Obj(xs) => return xs.iter().for_each(|(k, v)| flat(name, v, &deeper(k.into()), out)),
        Arr(xs) if xs.len() > 12 => format!("{} values", xs.len()),
        Arr(xs) if xs.iter().any(|x| matches!(x, Obj(_) | Arr(_))) => return xs.iter().enumerate().for_each(|(i, v)| flat(name, v, &deeper((i + 1).into()), out)),
        Json::Num(x) => general(*x),
        Json::Str(s) => s.clone(),
        x => x.python(),
    };
    if path.is_empty() {
        return;
    }
    let keys: Vec<String> = path.iter().map(|k| k.str().map_or_else(|| k.show(), |k| format!("\"{k}\""))).collect();
    let key: Vec<String> = path.iter().map(|k| k.str().map_or_else(|| k.show(), String::from)).collect();
    out.push(Number { expr: format!("{name}[{}]", keys.join(", ")), key: key.join(" / "), value: shown, number: matches!(value, Json::Int(_) | Json::Big(_) | Json::Num(_)) });
}

fn program(c: &Checker, p: &Program) -> Json {
    let s = c.states.get(&p.id).unwrap();
    let mut found = vec![];
    if !s.values.empty() {
        flat(&p.id, &s.values, &[], &mut found);
    } else if let Some((head, rows)) = s.grid.as_ref().and_then(|g| g.split_first()) {
        let mut all: crate::map::Map<Json> = crate::map::Map::new();
        for r in rows.iter().filter(|r| !r.is_empty()) {
            let mut row: crate::map::Map<Json> = crate::map::Map::new();
            head.iter().skip(1).zip(&r[1..]).for_each(|(k, v)| row.set(k, v.into()));
            all.set(&r[0], Obj(row.iter().map(|(k, v)| (k.clone(), v.clone())).collect()));
        }
        flat(&p.id, &Obj(all.iter().map(|(k, v)| (k.clone(), v.clone())).collect()), &[], &mut found);
    }
    let one = |x: &Number| {
        let mut out = vec![("expr".to_string(), Json::from(&x.expr)), ("key".into(), (&x.key).into()), ("value".into(), (&x.value).into()), ("number".into(), x.number.into())];
        if x.number {
            let unit = match evaluate(&x.expr, &c.env, c.paper) {
                Ok(g) => match &g.value {
                    V::Q(q) => q.known().filter(|u| !u.atoms.is_empty()).map_or(String::new(), |u| u.to_string()),
                    _ => String::new(),
                },
                Err(_) => String::new(),
            };
            out.push(("unit".into(), unit.into()));
        }
        Obj(out)
    };
    let values = list(found.iter().filter(|x| !x.key.starts_with("units / ")).take(200), one);
    let mut out = obj! {"id": &p.id, "line": p.line, "file": &p.file, "command": command(p), "status": s.status, "note": &s.note, "values": values, "reads": words(&p.reads), "makes": words(&p.makes)};
    if let Obj(xs) = &mut out {
        for k in ["time", "seconds", "log", "program", "error"] {
            if let Obj(r) = &s.record {
                r.iter().filter(|x| x.0 == k).for_each(|x| xs.push(x.clone()));
            }
        }
    }
    out
}

pub fn view(path: &str, text: &str, disk: &dyn Disk) -> Json {
    let paper = parse(path, Some(text), &[], disk).unwrap();
    let c = check(&paper, disk);
    let (chars, wide) = (ch(text), Wide::new(text));
    let (at, line) = (|i: isize| Json::from(wide.at(i)), |l: usize| Json::from(l));
    let tokens = |id: &str| c.chosen.get(id).map(|g| g.1.iter().filter(|a| !a.starts_with('?')).cloned().collect::<Vec<_>>()).unwrap_or_default();
    let extra = |id: &str| {
        let n = c.nodes.get(id).unwrap();
        let picture = n.kind == "figure" && paper.nodes.get(id).is_some_and(|n| n.attrs.get("image").is_some_and(|x| !x.is_empty()));
        let more = matches!(n.kind.as_str(), "claim" | "conclusion") && !tokens(id).is_empty();
        let room = if more { 26 } else { 0 };
        room + if picture { 92 } else { 0 }
    };
    let map = layout(&c, extra, 25);
    let given = |n: &Node, k: &str| n.attrs.get(k).is_some_and(|x| !x.is_empty());
    let nodes = c.nodes.values().zip(&map.pos).map(|(n, &(x, y, h))| {
        let t = c.truth.get(&n.id);
        let value = t.map_or("", |t| t.value);
        let status = match n.kind.as_str() {
            "rebuttal" if given(n, "concede") => "conceded",
            "rebuttal" if c.open_rebuttals.contains(&n.id) => "open",
            "rebuttal" if value == "false" || paper.attacks.iter().any(|a| a.dst == n.id) => "refuted",
            "hypothesis" if value == "false" => "excluded",
            "hypothesis" if value == "unknown" => "undecided",
            _ => "",
        };
        let say = paper.hides.iter().find(|h| !n.hidden.is_empty() && h.start <= n.start && n.end <= h.end).map_or("", |h| &h.say);
        let truth = t.map(|t| obj! {"value": t.value, "basis": t.basis, "note": &t.note, "text": c.rests(&n.id)});
        let grade = if matches!(n.kind.as_str(), "question" | "rebuttal") { Null } else { grade_json(&best(&c, &n.id)) };
        let table = paper.tables.get(&n.id).map_or(&[][..], |t| &t[..t.len().min(9)]);
        let json = obj! {
            "id": &n.id, "kind": &n.kind, "text": &n.text, "body": &n.body, "hidden": &n.hidden, "say": say,
            "attrs": Obj(n.attrs.iter().map(|(k, v)| (k.clone(), words(v))).collect()), "declared": n.strength, "line": line(n.line), "section": n.section,
            "start": at(n.start), "end": at(n.end), "inner": arr![at(n.inner.0), at(n.inner.1)], "editable": ours(&n.env).is_some() && n.start >= 0,
            "imported": n.imported.is_some(), "x": x, "y": y, "h": h, "status": status, "routes": c.routes(&n.id),
            "grade": grade, "why": explain(&c, &n.id), "truth": truth, "wording": wording(n), "table": list(table, |r| words(r)),
            "abstract": paper.states.iter().any(|s| s.id == n.id && s.abstract_),
        };
        (n.id.clone(), json)
    });
    let nodes = Obj(nodes.collect());
    let rule = |r: &Rc<Rule>| {
        obj! {"line": r.line, "premises": words(&r.premises), "target": &r.target, "strength": r.strength, "arrow": arrow_of(r.strength), "labels": words(&r.labels), "when": &r.when,
        "discharge": words(&r.discharge), "via": r.via.clone(), "hole": r.hole, "silent": r.silent, "fixed": r.fixed, "calc": working(&c, r)}
    };
    let names: BTreeSet<String> = c.nodes.keys().flat_map(|n| tokens(n)).chain(paper.extern_.keys().cloned()).collect();
    let mut shapes = patterns(&paper, false);
    shapes.extend(patterns(&shelf(), true).into_iter().filter(|p| !paper.patterns.has(p.get("name").str().unwrap())));
    let field = |k: &str, v: &str| paper.classes.get(v).map_or(vec![], |c| c.fields.iter().map(|f| format!("{k}.{}", f.name)).collect::<Vec<_>>());
    let params = |ps: &[Param]| ps.iter().map(|q| q.name.clone()).collect::<Vec<_>>();
    let errors = c.diags.iter().filter(|d| d.level == "error").count();
    let diag = |d: &Diag| obj! {"level": d.level, "code": &d.code, "msg": &d.msg, "line": d.line, "notes": words(&d.notes), "nodes": words(&d.nodes), "fixes": fixes(&c, d, &chars)};
    obj! {
        "text": text,
        "files": list(&segments(text), |s| arr![&s.0, s.1, s.2, s.3]),
        "bare": adopt::bare_paper(&paper),
        "title": paper.meta.get("title").cloned().unwrap_or_default(),
        "overview": c.overview(),
        "nodes": nodes,
        "rules": list(&c.rules, rule),
        "outline": list(&paper.outline, |s| obj! {"level": s.level, "title": &s.title, "line": s.line, "role": &s.role, "number": &s.number}),
        "abstract": paper.abstract_.map_or(0, |a| a.2),
        "bib": bib_keys(path, paper.meta.get("bibliography").map_or("", |x| x), disk),
        "states": list(&paper.states, |s| obj! {"id": &s.id, "text": &s.text, "line": s.line, "abstract": s.abstract_, "title": s.title, "start": at(s.start), "end": at(s.end)}),
        "hides": if paper.full { arr![] } else { list(&paper.hides, |h| arr![at(h.start), at(h.end)]) },
        "loose": list(&paper.loose, |x| obj! {"line": x.0, "text": &x.1, "start": at(x.2), "end": at(x.3)}),
        "programs": list(paper.programs.values(), |p| program(&c, p)),
        "attacks": list(&paper.attacks, |a| obj! {"src": &a.src, "dst": &a.dst, "line": a.line}),
        "patterns": shapes,
        "objects": Arr(paper.objects.iter().map(|(k, v)| obj! {"name": k, "kind": v, "fields": field(k, v)}).collect()),
        "functions": Arr(paper.functions.iter().map(|(k, f)| obj! {"name": k, "params": params(&f.params)}).collect()),
        "classes": Arr(paper.classes.iter().map(|(k, x)| obj! {"name": k, "params": params(&x.fields)}).collect()),
        "meaning": Obj(names.iter().map(|a| (a.clone(), c.describe(a).into())).collect()),
        "edges": map.edges,
        "width": map.width,
        "height": map.height,
        "diags": list(&c.diags, diag),
        "errors": errors,
        "warnings": c.diags.len() - errors,
    }
}
