//! A paper as plain JSON, in the form tools/dump.py gives it, to compare the two versions.
use crate::check::Checker;
use crate::json::Json;
use crate::json::Json::{Arr, Null, Obj};
use crate::logic::Form;
use crate::map::Map;
use crate::model::*;
use crate::text::{crc32, len};
use crate::truth::Truth;
use crate::units::{Dims, Unit, Units};

fn many<'a, T: 'a>(xs: impl IntoIterator<Item = &'a T>, f: impl Fn(&T) -> Json) -> Json {
    Arr(xs.into_iter().map(f).collect())
}
fn dict<V>(m: &Map<V>, f: impl Fn(&V) -> Json) -> Json {
    Arr(m.iter().map(|(k, v)| arr![k, f(v)]).collect())
}
fn words(x: &[String]) -> Json {
    x.to_vec().into()
}
fn span(x: (isize, isize)) -> Json {
    arr![x.0 as i64, x.1 as i64]
}
fn dims(d: &Dims) -> Json {
    Obj(d.iter().map(|(k, v)| (k.clone(), v.to_string().into())).collect())
}
pub fn unit(u: &Unit) -> Json {
    obj! {"unit": u.to_string(), "factor": u.factor, "zero": u.zero, "dims": dims(&u.dims)}
}
fn units(u: &Units) -> Json {
    obj! {"own": Obj(u.own.iter().map(|(k, (f, d))| (k.clone(), arr![*f, dims(d)])).collect()), "names": Obj(u.names.iter().map(|(k, v)| (k.clone(), v.into())).collect())}
}
fn form(f: &Form) -> Json {
    match f {
        Form::Atom(a) => a.into(),
        Form::Op(o, xs) => Arr([Json::from(*o)].into_iter().chain(xs.iter().map(form)).collect()),
    }
}
fn grade(g: &Grade) -> Json {
    arr![g.0, g.1.iter().cloned().collect::<Vec<_>>()]
}
fn node(n: &Node) -> Json {
    obj! {"id": &n.id, "kind": &n.kind, "text": &n.text, "line": n.line, "strength": n.strength, "attrs": dict(&n.attrs, |x| words(x)), "body": &n.body, "section": n.section,
    "imported": n.imported.as_ref().map(|g| many(g, grade)), "env": &n.env, "start": n.start as i64, "end": n.end as i64, "inner": span(n.inner), "mentions": words(&n.mentions), "hidden": &n.hidden}
}
fn rule(r: &Rule) -> Json {
    obj! {"premises": words(&r.premises), "target": &r.target, "strength": r.strength, "line": r.line, "discharge": words(&r.discharge), "via": r.via.clone(), "hole": r.hole, "silent": r.silent,
    "labels": words(&r.labels), "when": &r.when, "fixed": r.fixed, "made": r.made, "guard": &r.guard, "needs": words(&r.needs), "why": &r.why, "call": &r.call}
}
fn params(ps: &[Param]) -> Json {
    many(ps, |p| obj! {"name": &p.name, "kind": &p.kind, "question": &p.question, "default": p.default.clone(), "unit": &p.unit})
}
fn step(s: &Step) -> Json {
    match s {
        Step::Let(a, b, l) => arr!["let", a, b, *l],
        Step::Assert(a, b, l) => arr!["assert", a, b, *l],
        Step::Rule(rs, l) => arr!["rule", many(rs, rule), *l],
        Step::Call(Callee::Known(p), a, l) => arr!["call", pattern(p), a, *l],
        Step::Call(Callee::Named(p), a, l) => arr!["call", p, a, *l],
        Step::If(cases, l) => arr!["if", many(cases, |(c, xs)| arr![c, many(xs, step)]), *l],
        Step::Open(l) => arr!["open", *l],
        Step::Value(a, l) => arr!["value", a, *l],
    }
}
fn pattern(p: &Pattern) -> Json {
    obj! {"name": &p.name, "params": params(&p.params), "steps": many(p.steps.iter(), step), "line": p.line, "needs": words(&p.needs), "scope": dict(&p.scope, |x| x.into())}
}
fn function(f: &Function) -> Json {
    obj! {"name": &f.name, "params": params(&f.params), "body": &f.body, "line": f.line}
}
fn class(c: &Class) -> Json {
    let method = |m: &Method| match m {
        Method::Pattern(p) => pattern(p),
        Method::Function(f) => function(f),
    };
    obj! {"name": &c.name, "fields": params(&c.fields), "asserts": many(&c.asserts, |(a, b, l)| arr![a, b, *l]), "methods": dict(&c.methods, method), "line": c.line, "bases": words(&c.bases),
    "units": many(&c.units, |(l, a, b)| arr![*l, a, b])}
}

fn diag(d: &Diag) -> Json {
    let fix = d.fix.as_ref().map(|f| arr![f.0 as i64, f.1 as i64, &f.2]);
    obj! {"level": d.level, "code": &d.code, "msg": &d.msg, "line": d.line, "notes": words(&d.notes), "nodes": words(&d.nodes), "fix": fix}
}

fn tale(s: &Story) -> Json {
    let at = |x: (usize, usize)| arr![x.0, x.1];
    let beat = |b: &Beat| obj! {"ties": words(&b.ties), "text": &b.text, "line": b.line, "start": b.start, "end": b.end, "inner": at(b.inner), "tied": at(b.tied), "why": &b.why};
    let aside = |a: &Aside| obj! {"what": &a.what, "reason": &a.reason, "line": a.line, "start": a.start, "end": a.end, "name": at(a.name)};
    obj! {"start": s.start, "end": s.end, "line": s.line, "inner": at(s.inner), "env": &s.env, "opts": s.opts.map_or(arr![-1i64, -1i64], at), "one": s.one.as_ref().map(beat), "beats": many(&s.beats, beat), "asides": many(&s.asides, aside),
    "agreed": &s.agreed, "on": &s.on, "seen": &s.seen, "held": &s.held}
}

pub fn paper(p: &Paper) -> Json {
    let program = |g: &Program| {
        obj! {"id": &g.id, "file": &g.file, "line": g.line, "args": words(&g.args), "reads": words(&g.reads), "makes": words(&g.makes), "out": &g.out, "timeout": g.timeout, "keep": g.keep}
    };
    let section = |s: &Section| obj! {"level": s.level, "title": &s.title, "line": s.line, "start": s.start as i64, "role": &s.role, "label": &s.label, "number": &s.number};
    let state = |s: &State| {
        obj! {"id": &s.id, "text": &s.text, "line": s.line, "start": s.start as i64, "end": s.end as i64, "section": s.section, "abstract": s.abstract_, "hidden": s.hidden, "title": s.title}
    };
    let set = |x: &std::collections::BTreeSet<String>| words(&x.iter().cloned().collect::<Vec<_>>());
    let reason = |((l, c), why): &((usize, Option<String>), String)| arr![c.as_ref().map_or(Json::from(*l), |c| arr![*l, c]), why];
    obj! {
        "path": &p.path,
        "text": arr![len(&p.text), crc32(p.text.as_bytes()) as i64],
        "meta": dict(&p.meta, |x| x.into()),
        "nodes": dict(&p.nodes, node),
        "rules": many(&p.rules, rule),
        "attacks": many(&p.attacks, |a| obj! {"src": &a.src, "dst": &a.dst, "line": a.line}),
        "patterns": dict(&p.patterns, |x| pattern(x)),
        "functions": dict(&p.functions, |x| function(x)),
        "classes": dict(&p.classes, |x| class(x)),
        "objects": dict(&p.objects, |x| x.into()),
        "values_of": dict(&p.values_of, |x| x.into()),
        "formulas": dict(&p.formulas, form),
        "reasons": many(&p.reasons, reason),
        "outline": many(&p.outline, section),
        "taken": set(&p.taken),
        "states": many(&p.states, state),
        "abstract": p.abstract_.map_or(Null, |(a, b, l)| arr![a as i64, b as i64, l]),
        "loose": many(&p.loose, |(l, t, a, b)| arr![*l, t, *a as i64, *b as i64]),
        "values": many(&p.values, |v| arr![v.line, &v.expr, &v.text, v.start as i64, v.end as i64]),
        "asserts": many(&p.asserts, |(l, a)| arr![*l, a]),
        "programs": dict(&p.programs, program),
        "matches": dict(&p.matches, |x| x.into()),
        "tables": dict(&p.tables, |g| many(g, |r| words(r))),
        "logic": many(&p.logic, |(a, b, l)| arr![*a as i64, *b as i64, *l]),
        "extern": dict(&p.extern_, |x| x.into()),
        "mentioned": set(&p.mentioned),
        "hides": many(&p.hides, |h| obj! {"start": h.start as i64, "end": h.end as i64, "say": &h.say, "inner": span(h.inner), "how": h.how}),
        "lost": many(&p.lost, |(l, t)| arr![*l, t]),
        "full": p.full,
        "units": units(&p.units),
        "measures": many(&p.measures, |m| obj! {"line": m.line, "name": &m.name, "path": words(&m.path), "unit": unit(&m.unit), "text": &m.text}),
        "symbols": dict(&p.symbols, unit),
        "free": many(&p.free, |v| arr![v.line, &v.expr, &v.text, v.start as i64, v.end as i64]),
        "story": p.story.as_ref().map(tale),
        "diags": many(&p.diags, diag),
    }
}

/// An object as a list of its keys and values.
fn pairs(x: Json) -> Json {
    match x {
        Json::Obj(o) => Arr(o.into_iter().map(|(k, v)| arr![k, pairs(v)]).collect()),
        Arr(a) => Arr(a.into_iter().map(pairs).collect()),
        x => x,
    }
}
/// The result of the checker.
pub fn check(c: &Checker) -> Json {
    let truth = |ts: &Map<Truth>| {
        dict(ts, |t| {
            let grounds = Arr(t.grounds.iter().map(|(k, v)| arr![*k, v.iter().cloned().collect::<Vec<_>>()]).collect());
            arr![arr!["value", t.value], arr!["basis", t.basis], arr!["note", &t.note], arr!["grounds", grounds]]
        })
    };
    let short = |r: &Rule| arr![words(&r.premises), &r.target, r.strength, r.line, r.via.clone()];
    let source = |s: &(String, Grade)| arr![&s.0, grade(&s.1)];
    let why = |k: &(String, Grade)| {
        let (rule, src) = &c.why[k];
        arr![&k.0, grade(&k.1), rule.as_ref().map(|r| short(r)), many(src, source)]
    };
    let ids: Vec<String> = c.nodes.keys().cloned().collect();
    let (small, n) = (ids.len() <= 40, ids.len());
    let few = if small && n > 0 { crate::text::once([0, n / 2, n - 1].map(|k| ids[k].clone())) } else { vec![] };
    let said = |x: Result<Json, String>| x.unwrap_or_else(|e| e.into());
    let open: Vec<String> = ids.iter().step_by(3).cloned().chain(["§0", "§1", "§4"].map(String::from)).collect();
    let maps: Vec<Json> = (1..4).map(|k| said(crate::levels::chart(c, k, &open, &|_| 0))).collect();
    let boxes: Vec<Json> = maps.iter().filter_map(|m| if let Obj(x) = m.get("boxes") { Some(x.iter().map(|x| x.0.clone()).collect::<Vec<_>>().into()) } else { None }).collect();
    let set: Vec<String> = c.open_rebuttals.iter().cloned().collect();
    Arr(vec![
        arr!["diags", many(&c.diags, diag)],
        arr!["nodes", c.nodes.keys().cloned().collect::<Vec<_>>()],
        arr!["rules", many(&c.rules, |r| rule(r))],
        arr!["grades", dict(&c.grades, |g| many(g, grade))],
        arr!["chosen", dict(&c.chosen, grade)],
        arr!["cycles", many(&c.cycles, |x| words(x))],
        arr!["rebuttals", set],
        arr!["conceded", dict(&c.conceded, |x| words(x))],
        arr!["direct", truth(&c.direct)],
        arr!["truth", truth(&c.truth)],
        arr!["states", dict(&c.states, |s| arr![s.status, &s.note])],
        arr!["extern", dict(&c.paper.extern_, |x| x.into())],
        arr!["why", many(&c.ways, why)],
        arr!["text", c.nodes.keys().map(|i| c.rests(i)).collect::<Vec<_>>()],
        arr!["overview", pairs(c.overview())],
        arr!["story", crate::story::as_data(c, &|i| i as i64)],
        arr!["numbers", crate::digits::listing(c)],
        arr!["levels", maps],
        arr!["boxes", boxes],
        arr!["aside", few.iter().map(|x| said(crate::whatif::aside(c, x))).collect::<Vec<_>>()],
        arr!["aside_all", if small { crate::whatif::all_aside(c) } else { arr![] }],
    ])
}
