//! The numbers of the text that no result stands behind, and what became of the others when the programs ran again.
//!
//!     \val{stats["p"]}{0.01}      computed: compared with the program or the table
//!     \val{}{24}                  not computed: a definition, a setting of the experiment
//!     \val{cite=rasch2013}{12}    taken from the literature
//!
//! That a result has the same value as a number may be a coincidence, so nothing is ever tied from here.
//! Numbers in words (forty), in pictures and in macros of the paper are not found.
use crate::check::Checker;
use crate::eval::{agrees, evaluate, in_text, Env, Held};
use crate::graph::Wide;
use crate::json::Json;
use crate::map::Map;
use crate::model::{Paper, Value};
use crate::output::{number, Log, Output, Table};
use crate::re;
use crate::re::{Re, M};
use crate::stats::bare;
use crate::table::Grid;
use crate::tex::{group, mask, opened};
use crate::text::*;
use crate::value::{Said, V};
use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;

macro_rules! arg {
    () => {
        r"\{(?:[^{}]|\{[^{}]*\})*\}"
    };
}
macro_rules! opt {
    () => {
        r"\[(?:[^\[\]{}]|\{(?:[^{}]|\{[^{}]*\})*\}|\[[^\]]*\])*\]"
    };
}
/// What only looks like a number of the text.
fn structure() -> [&'static Re; 6] {
    [
        re!(r"\\begin\s*\{(tabular[xy]?|tabulary|longtable|equation|align|alignat|flalign|gather|multline|eqnarray|displaymath|thebibliography|tikzpicture|algorithm|algorithmic)(\*?)\}[\s\S]*?\\end\s*\{\1\2\}"),
        re!(r"(?<!\\)\\\[[\s\S]*?(?<!\\)\\\]|(?<!\\)\$\$[\s\S]*?\$\$"),
        re!(concat!(r"\\begin\s*\{[^{}]*\}(?:", opt!(), ")?(?:", arg!(), r")*|\\end\s*\{[^{}]*\}")),
        re!(concat!(
            r"\\(?:setlength|addtolength|setcounter|addtocounter|fontsize|rule|newcommand|renewcommand|providecommand|definecolor|textcolor|parbox|multicolumn)\*?\s*(?:",
            opt!(),
            ")*(?:",
            arg!(),
            ")?(?:",
            opt!(),
            ")*(?:",
            arg!(),
            ")?"
        )),
        re!(concat!(
            r"\\(?:label|[a-zA-Z]*ref|[a-zA-Z]*cite[a-zA-Z]*|includegraphics|input|include|bibliography|bibliographystyle|usepackage|[hv]space|color|url|href|path|pagestyle|thispagestyle|states|date|raisebox)\*?\s*(?:",
            opt!(),
            r")*(?:\s*",
            arg!(),
            ")?"
        )),
        re!(concat!(r"\\[a-zA-Z]+\*?", opt!(), r"|\\\\\s*\[[^\]]*\]")),
    ]
}
fn cite() -> &'static Re {
    re!(r"\\[a-zA-Z]*cite[a-zA-Z]*\*?(?:\[[^\]]*\])*\s*\{([^}]*)\}")
}
fn keys_of(m: &M) -> Vec<String> {
    m.s(1).split(',').map(|x| strip(x).to_string()).collect()
}
/// Every source that a text cites.
pub fn sources(t: &str) -> Vec<String> {
    cite().all(&ch(t), 0).iter().flat_map(keys_of).collect()
}
const WHERE: &[(&str, &str)] =
    &[("title", "the title"), ("abstract", "the abstract"), ("conclusion", "the conclusion"), ("story", "the story"), ("caption", "a caption"), ("text", "the text")];
const MOST: usize = 600; // how many results are looked at for one of the same value

#[derive(Clone, Debug, Default)]
pub struct Loose {
    start: usize,
    end: usize,
    text: String,
    line: usize,
    /// an index of WHERE
    place: usize,
    before: String,
    after: String,
    cites: Vec<String>,
    tens: Option<i32>,
}
/// What the last run of a program changed.
pub struct Change {
    id: String,
    since: String,
    time: String,
    pub items: Vec<Item>,
}
pub struct Item {
    expr: String,
    old: String,
    new: Option<String>,
    places: Vec<Json>,
    loose: Vec<Loose>,
}

// ---- the text ----
fn blank(m: &mut [char]) {
    m.iter_mut().filter(|c| **c != '\n').for_each(|c| *c = ' ');
}
/// The text of the same length without what is no prose; and the same without the numbers that are tied.
fn blanked(p: &Paper, whole: &[char]) -> (Vec<char>, Vec<char>) {
    let mut m = whole.to_vec();
    let cover = |m: &mut Vec<char>, r: &Re| {
        let found: Vec<(usize, usize)> = r.all(m, 0).iter().map(|x| (x.start(), x.end())).collect();
        found.into_iter().for_each(|(a, b)| blank(&mut m[a..b]));
    };
    if !p.full {
        p.hides.iter().for_each(|h| blank(&mut m[h.start as usize..h.end as usize]));
    }
    structure().into_iter().for_each(|x| cover(&mut m, x));
    let mut rest = m.clone();
    cover(&mut rest, re!(r"\\val\s*\{[^{}]*\}"));
    p.values.iter().chain(&p.free).for_each(|v| blank(&mut rest[v.start as usize..v.end as usize]));
    (m, rest)
}

/// Every number of the text that is tied to nothing and is not the number of a section, a figure or a year.
fn scan(p: &Paper) -> Vec<Loose> {
    if !p.path.ends_with(".tex") {
        return vec![];
    }
    let whole = opened(p);
    let (soft, m) = blanked(p, &whole);
    let begin = re!(r"\\begin\s*\{document\}").find(&whole, 0).map_or(0, |x| x.end());
    let stop = re!(r"\\end\s*\{document\}").find(&whole, 0).map_or(m.len(), |x| x.start());
    let mut spans = vec![(begin, stop)];
    let title = p.meta.get("title_span").and_then(|x| x.split_once(',')).and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)));
    if let Some(t) = title.filter(|t| t.0 < begin) {
        spans.insert(0, t);
    }
    let maths: Vec<(usize, usize)> = re!(r"(?<!\\)\$((?:[^$\\\n]|\\.|\n(?!\s*\n))+)\$|\\\(((?:[^\\\n]|\\[^)\n]|\n(?!\s*\n))+)\\\)").all(&m, 0).iter().filter_map(|x| x.span(1).or(x.span(2))).collect();
    let captions: Vec<(usize, usize)> =
        re!(r"\\caption(?:of\s*\{[^}]*\})?\*?\s*(?:\[[^\]]*\])?\s*(?=\{)").all(&whole, 0).iter().map(|x| (x.end(), group(&whole, x.end(), '{', '}').unwrap_or(x.end()))).collect();
    let tale: Vec<(usize, usize)> = p.story.iter().flat_map(|s| s.all()).map(|b| b.inner).collect();
    let breaks: Vec<usize> = whole.iter().enumerate().filter(|x| *x.1 == '\n').map(|x| x.0).collect();
    let inside = |i: usize, s: &(usize, usize)| s.0 <= i && i < s.1;
    let number = re!(r"(?<![\w.\\])(?<![A-Za-z]-)(?:[0-9]{1,3}(?:,[0-9]{3})+(?![0-9])|[0-9]+)(?:\.[0-9]+)?|(?<![\w.\\])\.[0-9]+");
    let mut out: Vec<Loose> = vec![];
    for (lo, hi) in spans {
        let mut done = lo;
        for x in number.all(&m[..hi.max(lo)], lo) {
            let (mut i, mut j) = (x.start(), x.end());
            if i < done {
                continue;
            }
            let mut tens = None;
            let k = maths.partition_point(|s| s.0 <= i);
            if let Some(&(a, b)) = k.checked_sub(1).map(|k| &maths[k]).filter(|s| i < s.1) {
                let t = re!(r"\s*\\(?:times|cdot)\s*10\s*\^\s*(?:\{\s*([-−]?[0-9]+)\s*\}|([0-9]))").at(&m[..b], j);
                let end = t.as_ref().map_or(j, |t| t.end());
                tens = t.and_then(|t| t.opt(1).filter(|x| !x.is_empty()).unwrap_or_else(|| t.s(2)).replace('−', "-").parse().ok());
                let plain = re!(r"\\[,;:! %]").sub(&st(&m[a..i]), " ");
                let relation = re!(r"(?:^|[=<>≤≥≈~]|\\(?:leq?|geq?|leqslant|geqslant|approx|sim|simeq|lt|gt|pm))[\s{+\-−]*$");
                let goes_on = re!(r"\s*(?:[A-Za-z_/(]|\^(?!\s*\{?\s*\\circ)|\\(?!times|cdot|pm|[%,;:! )]|mathrm|text|si|unit|mbox|ldots|dots|quad|qquad|leq?\b|geq?\b|approx|sim|lt|gt|right|circ))");
                if !relation.is(&plain) && re!(r"[A-Za-z^_/]").is(&plain) || goes_on.at(&m[..b], end).is_some() || re!(r"[\^_/]\s*\{?\s*[-−]?\s*$").is(&plain) {
                    done = j;
                    continue;
                }
                j = end;
            } else {
                let before = st(&m[lo.max(i.saturating_sub(60))..i]).replace('\n', " ");
                let rest = st(&m[j..(j + 40).min(m.len())]);
                let text = x.s(0);
                let digits = text.chars().all(|c| c.is_ascii_digit());
                let pointer = re!(r"(?:\b(?:Figures?|Figs?\.?|Tables?|Tabs?\.?|Sections?|Secs?\.?|Eqs?\.?|Equations?|Chapters?|Chap\.|Appendix|Appendices|Theorems?|Lemmas?|Corollary|Propositions?|Definitions?|Algorithms?|Steps?|Phases?|Versions?|Experiments?|Study|Studies|Panels?|Pages?|pp?\.|Refs?\.?|Nos?\.|Vol\.|version)|図|表|式|第|付録|手順)[\s~]*\(?(?:[0-9]+[a-z]?\)?(?:\s*(?:,|and|or|to|-+|–|、|と)\s*)+\(?)*$", "i");
                if pointer.is(&before) || re!(r"(?:st|nd|rd|th|D)\b|\s*(?:章|節|年|月|日)").mat(&rest).is_some() || digits && text.len() < 3 && before.ends_with('(') && rest.starts_with(')') {
                    continue;
                }
                let year = re!(r"(?:\b(?:in|since|until|before|after|from|during|between|by|of|early|late|mid|January|February|March|April|May|June|July|August|September|October|November|December|spring|summer|autumn|fall|winter)|\()[\s~]*(?:(?:19|20)[0-9][0-9]\s*(?:and|to|-+|–)\s*)?$", "i");
                if digits && text.len() == 4 && (text.starts_with("19") || text.starts_with("20")) && year.is(&before) && re!(r"[\s~]+(?!(?:was|is|has|this|its|as|across|various)\b)[a-z]+s\b").mat(&rest).is_none() {
                    continue;
                }
            }
            if i > lo && "-−".contains(m[i - 1]) && (i - 1 == lo || " \n\t($[=<>~{,".contains(m[i - 2])) {
                i -= 1;
            }
            done = j;
            let sec = p.outline.iter().rposition(|s| s.start <= i as isize);
            let place = if title.is_some_and(|t| inside(i, &t)) {
                "title"
            } else if tale.iter().any(|b| inside(i, b)) {
                "story"
            } else if p.abstract_.is_some_and(|a| a.0 <= i as isize && (i as isize) < a.1) {
                "abstract"
            } else if captions.iter().any(|c| inside(i, c)) {
                "caption"
            } else if sec.is_some_and(|s| p.outline[s].role == "conclusion") {
                "conclusion"
            } else {
                "text"
            };
            let place = WHERE.iter().position(|w| w.0 == place).unwrap();
            out.push(Loose { start: i, end: j, text: fields(&st(&m[i..j])).join(" "), line: breaks.partition_point(|b| *b < i) + 1, place, tens, ..Loose::default() });
        }
    }
    around(p, &soft, &whole, &mut out);
    out.sort_by_key(|n| (n.place, n.start));
    out
}

/// Every source the paper names.
pub fn cited(p: &Paper) -> HashSet<String> {
    let mut out: HashSet<String> = cite().all(&mask(&ch(&p.text)), 0).iter().flat_map(keys_of).collect();
    out.extend(p.nodes.values().flat_map(|n| n.attrs.get("cite").into_iter().flatten().cloned()));
    out
}

/// The words next to each number, and the sources that its sentence cites.
fn around(p: &Paper, soft: &[char], clean: &[char], out: &mut [Loose]) {
    if out.is_empty() {
        return;
    }
    let mut cuts = BTreeSet::from([0, clean.len()]);
    cuts.extend(p.story.iter().flat_map(|s| s.all()).flat_map(|b| [b.inner.0, b.inner.1]));
    cuts.extend(re!(r"\n\s*\n|(?<=[.。?!])\s+(?=[A-Z\\])|(?<=。)").all(clean, 0).iter().map(|x| x.end()));
    let heading = re!(concat!(r"\\(?:part|chapter|(?:sub)*section|(?:sub)?paragraph)\*?\s*(?:", opt!(), r")?\s*", arg!(), r"|\\(?:begin|end)\s*\{[^{}]*\}"));
    cuts.extend(heading.all(clean, 0).iter().flat_map(|x| [x.start(), x.end()]));
    let cuts: Vec<usize> = cuts.into_iter().collect();
    for n in out {
        let k = cuts.partition_point(|c| *c <= n.start);
        let (a, b) = (cuts[k - 1], cuts[k]);
        let (text, at) = bare(soft, a, b);
        let (i, j) = (at.partition_point(|x| *x < n.start), at.partition_point(|x| *x < n.end));
        let one = |x: &[char]| ch(&fields(&st(x)).join(" "));
        let (left, right) = (one(&text[..i]), one(&text[j.min(text.len())..]));
        n.before = if left.len() <= 44 { st(&left) } else { format!("…{}", partition(&st(&left[left.len() - 44..]), " ").2) };
        n.after = if right.len() <= 36 { st(&right) } else { format!("{}…", st(&right[..36]).rsplit_once(' ').map_or("", |x| x.0)) };
        let mut keys: Vec<String> = cite().all(&clean[..b], a).iter().flat_map(keys_of).collect();
        keys.extend(p.nodes.values().filter(|g| g.start >= 0 && g.start <= n.start as isize && (n.start as isize) < g.end).flat_map(|g| g.attrs.get("cite").into_iter().flatten().cloned()));
        n.cites = once(keys.into_iter().filter(|x| !x.is_empty()));
    }
}

// ---- results ----
pub type Way = Vec<Json>;
/// Every single value a program reported. A long list, and one of plain values, counts as one.
pub fn leaves(value: &Json) -> Vec<(Way, &Json)> {
    fn go<'a>(value: &'a Json, path: &Way, out: &mut Vec<(Way, &'a Json)>) {
        let deeper = |k: Json| [path.as_slice(), &[k]].concat();
        match value {
            Json::Obj(xs) => xs.iter().for_each(|(k, v)| go(v, &deeper(k.into()), out)),
            Json::Arr(xs) if xs.len() <= 12 && xs.iter().any(|x| matches!(x, Json::Obj(_) | Json::Arr(_))) => xs.iter().enumerate().for_each(|(k, v)| go(v, &deeper((k + 1).into()), out)),
            v if !path.is_empty() => out.push((path.clone(), v)),
            _ => {}
        }
    }
    let mut out = vec![];
    go(value, &vec![], &mut out);
    out
}
pub fn word(k: &Json) -> String {
    k.str().map_or_else(|| k.show(), String::from)
}
pub fn refer(name: &str, path: &[Json]) -> String {
    let keys: Vec<String> = path.iter().map(|k| k.str().map_or_else(|| k.show(), |k| format!("\"{k}\""))).collect();
    format!("{name}[{}]", keys.join(", "))
}
pub fn show(value: &Json) -> String {
    match value {
        Json::Arr(xs) if xs.len() > 12 => format!("{} values", xs.len()),
        Json::Num(x) => general(*x),
        Json::Str(s) => s.clone(),
        x => x.python(),
    }
}
pub fn as_dict(grid: Option<&Grid>) -> Json {
    let Some((head, rows)) = grid.and_then(|g| g.split_first()) else { return Json::Obj(vec![]) };
    let mut all: Map<Json> = Map::new();
    for r in rows.iter().filter(|r| !r.is_empty()) {
        let mut row: Map<Json> = Map::new();
        head.iter().skip(1).zip(&r[1..]).for_each(|(k, v)| row.set(k, v.into()));
        all.set(&r[0], Json::Obj(row.iter().map(|(k, v)| (k.clone(), v.clone())).collect()));
    }
    Json::Obj(all.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}
fn reported(values: &Json, grid: Option<&Grid>) -> Vec<(Way, Json)> {
    let table = as_dict(grid);
    leaves(if values.empty() { &table } else { values }).into_iter().filter(|x| x.0[0].str() != Some("units")).map(|(k, v)| (k, v.clone())).collect()
}
pub fn is_number(x: &Json) -> bool {
    matches!(x, Json::Int(_) | Json::Big(_) | Json::Num(_))
}
fn counts(v: &V) -> bool {
    v.num().is_some() && !v.is_bool()
}

/// Is this number of the text what that value looks like in print?
fn fits(p: &Paper, chars: &[char], n: &Loose, value: &V) -> bool {
    let text = n.text.replace('−', "-");
    let v = value.num().unwrap_or(f64::NAN);
    let digits: String = text.chars().filter(|c| is_digit(*c)).collect();
    if n.tens.is_none() && digits.trim_start_matches('0').len() < 2 && Some(v) != text.replace([',', ' '], "").parse().ok() {
        return false; // too many things round to one digit
    }
    let rest = st(&chars[n.end.min(chars.len())..(n.end + 200).min(chars.len())]);
    if let Some(tens) = n.tens {
        let Some(m) = re!(r"-?\s?[0-9.,]+").mat(&text) else { return false };
        let shown = m.s(0);
        let x = re!(r"[\s,]").sub(&shown, "").parse::<f64>().unwrap_or(f64::NAN) * 10f64.powf(tens as f64);
        let places = shown.split_once('.').map_or(0, |x| len(x.1)) as i32;
        return (v - x).abs() <= 0.5 * 10f64.powf((tens - places) as f64) * (1.0 + 1e-9);
    }
    match in_text(value, &text, &rest, &p.units) {
        Err(_) => return false,
        Ok((true, ..)) => return true,
        _ => {}
    }
    let atoms = if let V::Q(q) = value { matches!(&q.unit, Said::Is(u) if !u.atoms.is_empty()) } else { false };
    re!(r"(?:\\[,;! ]|\s|~|\})*\\?[%％]").mat(&rest).is_some() && !atoms && agrees(&V::Float(v * 100.0), &text)
}

/// What a number could be tied to: the results of the programs, then the cells of the tables.
fn results(c: &Checker) -> Vec<(String, V)> {
    let mut exprs = vec![];
    for (i, s) in c.states.iter().filter(|x| x.1.status == "fresh") {
        let cells = s.grid.is_some() && s.values.empty();
        exprs.extend(reported(&s.values, s.grid.as_ref()).iter().filter(|x| is_number(&x.1) || cells).map(|x| refer(i, &x.0)));
    }
    for (name, grid) in c.paper.tables.iter() {
        let Some((top, rows)) = grid.split_first() else { continue };
        for row in rows.iter().filter(|r| r.first().is_some_and(|x| !x.is_empty())) {
            let cells = top.iter().skip(1).zip(&row[1..]).filter(|(head, cell)| !head.is_empty() && matches!(number(cell), V::Printed(..)));
            exprs.extend(cells.map(|(head, _)| refer(name, &[(&row[0]).into(), head.into()])));
        }
    }
    let odd = |e: &str| e.matches('"').count() > 2 * e.matches("\", \"").count() + 2;
    exprs.truncate(MOST);
    exprs.into_iter().filter(|e| !odd(e)).filter_map(|e| evaluate(&e, &c.env, c.paper).ok().map(|g| (e, g.value))).filter(|x| counts(&x.1)).collect()
}
fn plain_number(v: &V) -> String {
    match v.num() {
        Some(x) if v.is_float() => general(x),
        _ => v.text(),
    }
}

/// All of it, for a person to go through.
pub fn listing(c: &Checker) -> Json {
    let (p, known, chars) = (c.paper, results(c), ch(&c.paper.text));
    let wide = Wide::new(&p.text);
    let u16 = |i: usize| wide.at(i as isize);
    let mut rows: Vec<Json> = vec![];
    for n in scan(p) {
        let hits: Vec<&(String, V)> = known.iter().filter(|x| fits(p, &chars, &n, &x.1)).collect();
        let few: Vec<Json> = hits.iter().take(5).map(|x| obj! {"expr": &x.0, "value": plain_number(&x.1)}).collect();
        rows.push(obj! {"start": u16(n.start), "end": u16(n.end), "text": n.text, "line": n.line, "where": WHERE[n.place].0, "before": n.before, "after": n.after, "cites": n.cites, "hits": few, "more": hits.len().saturating_sub(5)});
    }
    let printed = |g: &Grid| g.iter().skip(1).flat_map(|r| r.iter().skip(1)).any(|x| matches!(number(x), V::Printed(..)));
    let tables: Vec<Json> = p.tables.iter().filter(|(i, g)| p.nodes.has(i) && !p.matches.has(i) && printed(g)).map(|(i, _)| obj! {"id": i, "line": p.nodes.get(i).unwrap().line}).collect();
    let item = |x: &Item| {
        let loose: Vec<Json> = x.loose.iter().map(|n| obj! {"line": n.line, "text": &n.text, "where": WHERE[n.place].0, "start": u16(n.start), "end": u16(n.end), "before": &n.before, "after": &n.after}).collect();
        obj! {"expr": &x.expr, "old": &x.old, "new": x.new.clone(), "places": x.places.clone(), "loose": loose}
    };
    let changes: Vec<Json> = changed(c).iter().map(|x| obj! {"id": &x.id, "since": &x.since, "time": &x.time, "items": x.items.iter().map(item).collect::<Vec<_>>()}).collect();
    obj! {"numbers": rows, "tables": tables, "tied": p.values.len(), "free": p.free.len(), "programs": p.programs.len(), "changes": changes}
}

// ---- what a new run changed ----
/// Every place that a result decides or that prints it: what it is, its line, the expression, the printed number.
fn uses(p: &Paper) -> Vec<(String, usize, &str, Option<&Value>)> {
    let mut out: Vec<(String, usize, &str, Option<&Value>)> = p.values.iter().map(|v| ("text".into(), v.line, v.expr.as_str(), Some(v))).collect();
    out.extend(p.nodes.values().flat_map(|n| n.attrs.get("test").into_iter().flatten().map(move |e| (format!("the test of {}", n.id), n.line, e.as_str(), None))));
    for (line, e) in &p.asserts {
        let whole = p.matches.iter().filter(|x| x.1 == e).last();
        out.push((whole.map_or("an assertion".into(), |x| format!("the numbers of {}", x.0)), *line, e, None));
    }
    let mut seen = HashSet::new();
    for r in p.rules.iter().filter(|r| !r.made) {
        for e in [if r.via.as_deref() == Some("test") { "" } else { &r.when }, &r.guard] {
            if !e.is_empty() && seen.insert((r.line, e)) {
                out.push((format!("the condition for {}", r.target), r.line, e, None));
            }
        }
    }
    out
}
fn said(v: Option<&V>) -> String {
    match v {
        Some(V::Bool(b)) => b.to_string(),
        Some(v) if counts(v) => plain_number(v),
        _ => String::new(),
    }
}
/// The same result? 7 and 7.0 are.
pub fn alike(a: &Json, b: &Json) -> bool {
    let num = |x: &Json| V::from(x).num().filter(|_| is_number(x));
    match (a, b) {
        (Json::Arr(x), Json::Arr(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| alike(x, y)),
        (Json::Obj(x), Json::Obj(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.iter().any(|z| z.0 == *k && alike(v, &z.1))),
        _ if is_number(a) && is_number(b) => num(a) == num(b),
        _ => a == b,
    }
}
/// A table of the record of a program.
fn grid_of(x: &Json) -> Option<Grid> {
    let Json::Arr(rows) = x else { return None };
    Some(rows.iter().map(|r| r.arr().iter().map(word).collect()).collect())
}
fn held(i: &str, values: &Json, grid: Option<Grid>) -> Held {
    match grid.filter(|g| !g.is_empty() && values.empty()) {
        Some(g) => Held::Table(Rc::new(Table::new(i, g))),
        None => Held::Out(Rc::new(Output::new(i, V::from(values)))),
    }
}
/// Does reading one thing depend on the other? None stands for any row.
fn touches(read: &[Option<String>], path: &[Json]) -> bool {
    read.iter().zip(path).all(|(a, b)| a.as_ref().is_none_or(|a| *a == word(b)))
}

/// Program by program: what it reported before, what it reports now, and where the paper uses it.
fn changes(c: &Checker) -> Vec<Change> {
    let (p, mut out) = (c.paper, vec![]);
    let todo: Vec<_> = c.states.iter().filter(|x| x.1.status == "fresh" && matches!(x.1.record.get("before"), Json::Obj(_))).collect();
    if todo.is_empty() {
        return out;
    }
    let (loose, known, places, chars) = (scan(p), results(c), uses(p), ch(&p.text));
    for (i, s) in todo {
        let was = s.record.get("before");
        let (values, grid) = (was.get("values"), grid_of(was.get("grid")));
        let cells = grid.as_ref().is_some_and(|g| !g.is_empty()) && values.empty();
        let (old, new) = (reported(values, grid.as_ref()), reported(&s.values, s.grid.as_ref()));
        let now = |path: &Way| new.iter().rfind(|x| x.0 == *path).map(|x| &x.1);
        let nan = |x: &Json| matches!(x, Json::Num(x) if x.is_nan());
        let same = |a: &Json, b: &Json| alike(a, b) || nan(a) && nan(b);
        let mut env: Env = c.env.clone();
        env.set(i, held(i, values, grid));
        let mut near: Vec<(Log, Json)> = vec![];
        for (what, line, expr, printed) in places.iter().filter(|x| p.words(x.2).contains(i)) {
            let log = Log::default();
            let mut seen = vec![];
            for e in [&env, &c.env] {
                let mut mine = e.clone();
                let logged = match e.get(i) {
                    Some(Held::Table(t)) => Held::Table(Rc::new(Table { log: Some(log.clone()), ..Table::new(i, t.cells.clone()) })),
                    Some(Held::Out(o)) => Held::Out(Rc::new(Output::logged(i, o.values.clone(), log.clone()))),
                    _ => continue,
                };
                mine.set(i, logged);
                seen.push(evaluate(expr, &mine, p).ok().map(|g| g.value));
            }
            let after = |v: &Value| st(&chars[(v.end as usize + 1).min(chars.len())..(v.end as usize + 200).min(chars.len())]);
            let fine = match (printed, &seen[1]) {
                (Some(v), Some(x)) => in_text(x, &v.text, &after(v), &p.units).is_ok_and(|r| r.0),
                (None, Some(V::Bool(true))) => true,
                _ => false,
            };
            near.push((log, obj! {"what": what, "line": *line, "text": printed.map_or("", |v| &v.text), "was": said(seen[0].as_ref()), "now": said(seen[1].as_ref()), "fine": fine}));
        }
        let mut items = vec![];
        for (path, v) in old.iter().filter(|(path, v)| !now(path).is_some_and(|x| same(v, x))) {
            let expr = refer(i, path);
            let before = if is_number(v) || cells { evaluate(&expr, &env, p).ok().map(|g| g.value).filter(counts) } else { None };
            let left = before.map_or(vec![], |b| loose.iter().filter(|n| fits(p, &chars, n, &b) && !known.iter().any(|x| fits(p, &chars, n, &x.1))).cloned().collect());
            let places = near.iter().filter(|x| x.0.borrow().iter().any(|r| touches(r, path))).map(|x| x.1.clone()).collect();
            items.push(Item { expr, old: show(v), new: now(path).map(show), places, loose: left });
        }
        let text = |x: &Json| x.str().unwrap_or("").to_string();
        out.push(Change { id: i.clone(), since: text(was.get("time")), time: text(s.record.get("time")), items });
    }
    out
}
pub fn changed<'c>(c: &'c Checker) -> &'c [Change] {
    c.changed.get_or_init(|| changes(c))
}

/// After a new run, a number that is tied to nothing and still says what a program said before.
pub fn warn(c: &mut Checker) {
    let (mut told, mut all) = (HashSet::new(), vec![]);
    for x in changed(c).iter().flat_map(|c| &c.items) {
        for n in x.loose.iter().filter(|n| told.insert(n.start)) {
            let good = x.new.as_ref().and_then(|_| evaluate(&x.expr, &c.env, c.paper).ok()).map_or(String::new(), |g| crate::view::corrected(&g.value, &n.text));
            let now = x.new.as_deref().filter(|x| !x.is_empty()).unwrap_or("gone");
            let msg = format!("{} in {} is tied to nothing, and it is what {} was before the last run; now it is {now}", n.text, WHERE[n.place].1, x.expr);
            let note = format!("if it is that result, tie it; if it only happens to be the same, write  \\val{{}}{{{}}}", n.text);
            let fix = (!good.is_empty()).then(|| (n.start as isize, n.end as isize, format!("\\val{{{}}}{{{good}}}", re!(r"([%#&])").sub(&x.expr, r"\\\1"))));
            all.push((msg, n.line, note, fix));
        }
    }
    for (msg, line, note, fix) in all {
        c.warn("stale-number", msg, line, &[&note], &[]);
        c.diags.last_mut().unwrap().fix = fix;
    }
}
