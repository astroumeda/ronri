//! The story: one sentence, then five to seven that tell the paper in their order. It stands in the source and is not printed.
//!
//!     \begin{story}[one={\states{K1}{Sleep loss lowers recall}}]
//!       \beat{Q1}{Does a night without sleep matter for memory?}
//!       \beat[why={The answer comes before the limits.}]{K1}{Sleep loss impairs consolidation.}
//!       \aside{Methods}{Only how it was done.}
//!     \end{story}
//!
//! What can be compared is what the sentences are tied to, their order, and how strongly they are worded. Whether it is a
//! good story, and whether a sentence means what its statement says, is for a person: agreed= is that person's mark, and
//! seen= says which sentences it was given to. Without it, or after a change, the story is a draft.
use crate::check::{hedged, short, tone, Checker};
use crate::code::sha256;
use crate::define::split as names;
use crate::json::Json;
use crate::map::Map;
use crate::model::*;
use crate::re;
use crate::tex::{mask, ours_story, plain, TexReader};
use crate::text::*;
use crate::truth::{untied, wording};
use std::collections::{BTreeSet, HashSet};

pub const KEYS: &[&str] = &["one", "agreed", "on", "seen", "held"];
const UNCHECKED: &str = "whether it is a good story, and whether its sentences mean what the statements say";

pub fn placeless(kind: &str) -> bool {
    matches!(kind, "figure" | "table" | "code") // they float, or stand where the logic does
}
fn end(kind: &str) -> bool {
    matches!(kind, "question" | "conclusion")
}
/// \states{K1} before what it says
pub fn tied() -> &'static re::Re {
    re!(r"\\states\s*\{([^{}]*)\}\s*(?=\{)")
}
fn words_of(t: &str) -> String {
    fields(t).join(" ")
}

// ---- reading it ----
/// key=value pairs with the place of every value.
pub fn pieces(t: &[char]) -> Vec<(String, String, usize, usize)> {
    let (mut out, mut depth, mut start) = (vec![], 0, 0);
    for i in 0..=t.len() {
        let c = t.get(i).copied().unwrap_or(',');
        depth += matches!(c, '{' | '[') as i32 - matches!(c, '}' | ']') as i32;
        if c != ',' || depth != 0 {
            continue;
        }
        let part = &t[start..i];
        if part.iter().any(|c| !is_space(*c)) {
            let eq = part.iter().position(|c| *c == '=');
            let val = &part[eq.map_or(part.len(), |k| k + 1)..];
            let lead = val.iter().take_while(|c| is_space(**c)).count();
            let tail = val[lead..].iter().rev().take_while(|c| is_space(**c)).count();
            let (mut a, mut b) = (i - val.len() + lead, i - tail);
            if b - a > 1 && t[a] == '{' && t[b - 1] == '}' {
                (a, b) = (a + 1, b - 1);
            }
            out.push((strip(&st(&part[..eq.unwrap_or(part.len())])).to_string(), st(&t[a..b]), a, b));
        }
        start = i + 1;
    }
    out
}

/// not H2, however it is written.
pub fn tie(x: &str) -> String {
    let x = words_of(x);
    match re!(r"(?:not\s+|¬\s*)(\S+)$").mat(&x) {
        Some(m) => format!("not {}", m.s(1)),
        None => x,
    }
}
pub fn target(x: &str) -> (bool, &str) {
    x.strip_prefix("not ").map_or((false, x), |i| (true, i))
}

/// The story is masked in the reader, so that nothing else takes it for the text.
pub fn read(r: &mut TexReader) {
    let found: Vec<(usize, usize, String)> = re!(r"\\begin\{(ronristory|story)\}").all(&r.m[..r.stop], 0).iter().map(|x| (x.start(), x.end(), x.s(1))).collect();
    for (start, from, env) in found {
        let close = ch(&format!("\\end{{{env}}}"));
        let Some(end) = r.m[from..].windows(close.len()).position(|w| w == close).map(|k| from + k) else { continue };
        if !ours_story(&r.t, &env, &r.t[from..end]) {
            continue;
        }
        let line = r.at(start);
        if start < r.head {
            r.r.error("latex", "the story has to stand after \\begin{document}", line, &[]);
        } else if let Some(s) = &r.r.p.story {
            let msg = format!("the paper has a story already, on line {}", s.line);
            r.r.error("duplicate", msg, line, &[]);
        } else {
            let masked = r.m[from..end].to_vec();
            let open = mask(&r.t[from..end]);
            r.m[from..end].copy_from_slice(&open);
            let s = told(r, Story { start, end: end + close.len(), line, inner: (from, end), env, ..Story::default() });
            r.r.p.story = Some(s);
            r.m[from..end].copy_from_slice(&masked);
        }
    }
}

fn told(r: &mut TexReader, mut s: Story) -> Story {
    let (mut i, end) = s.inner;
    let span = |x: Option<(isize, isize)>| x.map(|(a, b)| (a as usize, b as usize));
    if let Some((a, b)) = span(r.arg(i, '[', ']')).filter(|o| o.1 < end) {
        s.opts = Some((a, b));
        i = b + 1;
        for (key, val, c, d) in pieces(&r.m[a..b]) {
            match key.as_str() {
                "one" => {
                    let ties = tied().all(&ch(&val), 0).iter().flat_map(|z| names(&z.s(1))).map(|y| tie(&y)).collect();
                    s.one = Some(Beat { ties, text: plain(&val), line: r.at(a + c), start: a + c, end: a + d, inner: (a + c, a + d), tied: (a + c, a + c), why: String::new() });
                }
                "agreed" => s.agreed = words_of(&val),
                "on" => s.on = words_of(&val),
                "seen" => s.seen = words_of(&val),
                "held" => s.held = words_of(&val),
                _ => {
                    let line = r.at(a + c);
                    r.r.error("syntax", format!("story has no option \"{key}\""), line, &[&suggest(&key, KEYS)]);
                }
            }
        }
    }
    loop {
        let x = re!(r"\\(beat|aside)(?![a-zA-Z])\s*").find(&r.m[..end], i).map(|x| (x.start(), x.end(), x.s(1)));
        let rest = st(&r.m[i..x.as_ref().map_or(end, |x| x.0)]);
        if !strip(&rest).is_empty() {
            let line = r.at(i + r.m[i..end].iter().take_while(|c| is_space(**c)).count());
            r.r.error("latex", format!("only \\beat and \\aside belong in a story, not \"{}\"", short(strip(&rest))), line, &[]);
        }
        let Some((start, from, what)) = x else { break };
        i = from;
        let line = r.at(start);
        let opts = span(r.arg(i, '[', ']'));
        let one = span(r.arg(opts.map_or(i, |o| o.1 + 1), '{', '}'));
        let two = one.and_then(|o| span(r.arg(o.1 + 1, '{', '}')));
        let (Some((a, b)), Some((c, d))) = (one, two.filter(|x| x.1 < end)) else {
            let how = if what == "beat" { "\\beat takes two arguments: \\beat{C1}{a sentence}" } else { "\\aside takes two arguments: \\aside{Methods}{the reason}" };
            r.r.error("latex", how, line, &[]);
            continue;
        };
        i = d + 1;
        let text = plain(&st(&r.m[c..d]));
        if what == "aside" {
            s.asides.push(Aside { what: words_of(&st(&r.t[a..b])), reason: text, line, start, end: i, name: (a, b) });
            continue;
        }
        let mut beat = Beat { ties: names(&st(&r.m[a..b])).iter().map(|y| tie(y)).collect(), text, line, start, end: i, inner: (c, d), tied: (a, b), why: String::new() };
        for (key, val, ..) in opts.map_or(vec![], |o| pieces(&r.m[o.0..o.1])) {
            if key == "why" {
                beat.why = plain(&val);
            } else {
                r.r.error("syntax", format!("\\beat has no option \"{key}\""), line, &[&suggest(&key, ["why"])]);
            }
        }
        if beat.text.is_empty() {
            r.r.error("latex", "this sentence of the story is empty", line, &[]);
        }
        s.beats.push(beat);
    }
    for (a, b) in s.all().map(|b| b.inner).collect::<Vec<_>>() {
        let found: Vec<(usize, usize)> = re!(r"\\val\s*(?=\{)").all(&r.m[..b], a).iter().map(|x| (x.start(), x.end())).collect();
        found.into_iter().for_each(|x| r.value(x.0, x.1));
    }
    s
}

// ---- the mark of agreement ----
fn stamp(t: &str) -> String {
    sha256(words_of(t).as_bytes())[..6].into()
}
/// What a number is tied to is no word of the sentence.
fn sentence_stamp(t: &[char], b: &Beat) -> String {
    stamp(&format!("{}|{}|{}", b.ties.join(", "), untied(&st(&t[b.inner.0..b.inner.1])), b.why))
}
/// One mark for the one sentence, one for each of the others, one for what is set aside.
pub fn seen(t: &[char], s: &Story) -> String {
    let mut out = vec![s.one.as_ref().map_or("-".into(), |b| sentence_stamp(t, b))];
    out.extend(s.beats.iter().map(|b| sentence_stamp(t, b)));
    out.push(if s.asides.is_empty() { "-".into() } else { stamp(&s.asides.iter().map(|a| format!("{}|{}", a.what, a.reason)).collect::<Vec<_>>().join("|")) });
    out.join(" ")
}
/// How a statement stands now: strength, truth, and its wording.
fn stands(c: &Checker, x: &str) -> (String, String, String) {
    let i = target(x).1;
    let strength = c.chosen.get(i).map_or("-".into(), |g| if g.1.iter().any(|a| a.starts_with('?')) { "0".into() } else { g.0.to_string() });
    (strength, c.truth.get(i).map_or("-".into(), |t| t.value[..1].into()), c.nodes.get(i).map_or("-".into(), |n| wording(n)[..6].into()))
}
fn held(c: &Checker, s: &Story) -> String {
    let ties = once(s.all().flat_map(|b| b.ties.iter().cloned()).filter(|x| c.nodes.has(target(x).1)));
    let one = |x: &String| {
        let ((neg, i), (a, b, w)) = (target(x), stands(c, x));
        format!("{}{i}/{a}{b}/{w}", if neg { "!" } else { "" })
    };
    ties.iter().map(one).collect::<Vec<_>>().join(" ")
}
fn then(s: &Story) -> Map<(String, String)> {
    let mut out = Map::new();
    for x in fields(&s.held) {
        if let Some(m) = re!(r"(!?)(.+)/([-0-3])([-tfu])/(\S+)").full(x) {
            out.set(format!("{}{}", if m.s(1).is_empty() { "" } else { "not " }, m.s(2)), (m.s(3), m.s(5)));
        }
    }
    out
}
/// What changed since a person agreed, in words, and where. Empty if nothing did.
fn moved(t: &[char], s: &Story) -> (String, usize) {
    let now = seen(t, s);
    let (now, was) = (fields(&now), fields(&s.seen));
    if now == was {
        return (String::new(), 0);
    }
    if was.len() < 2 {
        return ("all of it".into(), s.line);
    }
    let (a, b) = (&now[1..now.len() - 1], &was[1..was.len() - 1]);
    let fresh: Vec<usize> = (0..a.len()).filter(|k| !b.contains(&a[*k])).collect();
    let mut parts = vec![];
    if now[0] != was[0] {
        parts.push("the one sentence".to_string());
    }
    if !fresh.is_empty() {
        parts.push(format!("sentence{} {}", if fresh.len() > 1 { "s" } else { "" }, fresh.iter().map(|k| (k + 1).to_string()).collect::<Vec<_>>().join(", ")));
    } else if now.len() < was.len() {
        parts.push("a sentence was taken out".into());
    } else if a != b {
        parts.push("the order".into());
    }
    if now.last() != was.last() {
        parts.push("what is set aside".into());
    }
    (parts.join(", "), fresh.first().map_or(s.line, |k| s.beats[*k].line))
}
/// draft, changed (somebody agreed to an earlier wording) or agreed.
pub fn status(t: &[char], s: &Story) -> &'static str {
    if s.agreed.is_empty() || s.seen.is_empty() {
        "draft"
    } else if !moved(t, s).0.is_empty() {
        "changed"
    } else {
        "agreed"
    }
}

// ---- comparing it with the paper ----
/// What was found, sentence by sentence. Number 0 is the one sentence.
#[derive(Default)]
pub struct Tale {
    marks: Vec<Vec<String>>,
    notes: Vec<Vec<String>>,
    /// belongs to no sentence
    whole: Vec<String>,
    /// differences for which a reason is given: what, reason, line
    settled: Vec<(String, String, usize)>,
    lines: Vec<usize>,
}
impl Tale {
    fn warn(&mut self, c: &mut Checker, k: usize, msg: String, notes: &[&str], nodes: &[&str]) {
        self.marks[k].push(msg.clone());
        c.warn("story", msg, self.lines[k], notes, nodes);
    }
    fn whole(&mut self, c: &mut Checker, msg: String, notes: &[&str], nodes: &[&str], line: usize) {
        self.whole.push(msg.clone());
        let line = if line > 0 { line } else { *self.lines.last().unwrap() };
        c.warn("story", msg, line, notes, nodes);
    }
}
fn called(k: usize) -> String {
    if k > 0 {
        format!("sentence {k} of the story")
    } else {
        "the one sentence of the story".into()
    }
}

/// What is undecided only because a program has not run, or did not run through. That has been said already.
fn idle(c: &Checker) -> HashSet<String> {
    let p = c.paper;
    let late: BTreeSet<String> = c.states.iter().filter(|x| x.1.status != "fresh").map(|x| x.0.clone()).collect();
    let mut out = HashSet::new();
    if late.is_empty() {
        return out;
    }
    let pends = |e: &str| !e.is_empty() && p.words(e).iter().any(|x| late.contains(x));
    let mut todo = late.clone();
    todo.extend(c.nodes.values().filter(|n| p.matches.get(&n.id).is_some_and(|e| pends(e)) || n.attrs.get("test").into_iter().flatten().any(|e| pends(e))).map(|n| n.id.clone()));
    todo.extend(c.rules.iter().filter(|r| pends(&r.when) || r.needs.iter().any(|e| pends(e))).map(|r| r.target.clone()));
    while let Some(i) = todo.pop_first() {
        if out.contains(&i) {
            continue;
        }
        if c.nodes.has(&i) {
            out.extend(c.reach(&i));
        }
        out.insert(i);
        todo.extend(p.attacks.iter().filter(|a| out.contains(&a.src) && !out.contains(&a.dst)).map(|a| a.dst.clone()));
    }
    out
}

/// The longest part of the story that is in the order of the text. What has a reason is left out first.
fn kept(places: &[(usize, isize, bool)]) -> HashSet<usize> {
    let mut best: Vec<(i64, Option<usize>)> = vec![];
    let top = |best: &[(i64, Option<usize>)], among: &mut dyn Iterator<Item = usize>| {
        let mut top: Option<usize> = None;
        for i in among {
            if top.is_none_or(|t| best[i].0 > best[t].0) {
                top = Some(i);
            }
        }
        top
    };
    for (j, x) in places.iter().enumerate() {
        let before = top(&best, &mut (0..j).filter(|i| places[*i].1 <= x.1));
        best.push((before.map_or(0, |b| best[b].0) + if x.2 { 1 } else { 1000 }, before));
    }
    let (mut k, mut out) = (top(&best, &mut (0..best.len())), HashSet::new());
    while let Some(i) = k {
        out.insert(places[i].0);
        k = best[i].1;
    }
    out
}

fn aside_section() -> &'static re::Re {
    re!(r"acknowledg|reference|bibliograph|availab|contribution|conflict|competing|interest|funding|supplement|謝辞|参考文献|引用文献|利益相反|補足", "i")
}
fn posed() -> &'static re::Re {
    re!(r"\b(?:whether|explanations?|alternatives?|candidates?|propos\w+|suppos\w+|expect\w*|predict\w*|ask\w*|test\w*|examin\w+|compar\w+)\b|どちら|検討|比較|検証|仮に", "i")
}

pub fn check(c: &mut Checker) {
    let p = c.paper;
    let Some(s) = &p.story else { return };
    let t = ch(&p.text);
    let n = s.beats.len();
    let first = s.one.as_ref().map_or(s.line, |o| t[..o.start].iter().filter(|c| **c == '\n').count() + 1);
    // the line of the block itself comes last
    let lines = [first].into_iter().chain(s.beats.iter().map(|b| b.line)).chain([s.line]).collect();
    let mut tale = Tale { marks: vec![vec![]; n + 1], notes: vec![vec![]; n + 1], lines, ..Tale::default() };
    let beats: Vec<Option<&Beat>> = [s.one.as_ref()].into_iter().chain(s.beats.iter().map(Some)).collect();
    let mut ties: Vec<Vec<(&str, bool, &str)>> = vec![];
    for (k, b) in beats.iter().enumerate() {
        ties.push(vec![]);
        for x in b.iter().flat_map(|b| &b.ties) {
            let (neg, i) = target(x);
            if c.nodes.has(i) {
                ties[k].push((x, neg, i));
            } else if !p.extern_.has(i) {
                let hint = suggest(i, c.nodes.keys());
                c.error("undefined", format!("{} is tied to {i}, which is not defined", called(k)), tale.lines[k], &[&hint], &[]);
            }
        }
    }
    // 1. tied to nothing
    for (k, b) in s.beats.iter().enumerate().map(|x| (x.0 + 1, x.1)) {
        if b.ties.is_empty() && !b.why.is_empty() {
            tale.settled.push((format!("sentence {k} is tied to nothing"), b.why.clone(), b.line));
        } else if b.ties.is_empty() {
            let note = "say what it tells, as in \\beat{C1}{...}, or why it needs no tie: \\beat[why={...}]{}{...}";
            tale.warn(c, k, format!("{} is tied to nothing: {}", called(k), short(&b.text)), &[note], &[]);
        }
    }
    // 2. a question or a conclusion that is left out; 3. a section that nothing in the story belongs to
    let told: HashSet<&str> = ties[1..].iter().flatten().map(|x| x.2).collect();
    let mut used: HashSet<String> = HashSet::new();
    let left_out = |c: &mut Checker, tale: &mut Tale, keys: &[&str], what: String, name: &str, line: usize, nodes: &[&str]| {
        let find = |x: &str| s.asides.iter().rfind(|a| a.what.to_lowercase() == x.to_lowercase());
        match keys.iter().find_map(|x| find(x)) {
            Some(a) if !a.reason.is_empty() => tale.settled.push((what, a.reason.clone(), a.line)),
            Some(a) => tale.whole(c, format!("{name} is set aside without a reason"), &[&format!("write it down:  \\aside{{{}}}{{the reason}}", a.what)], nodes, a.line),
            None => {
                let note = format!("tie a sentence to it{}, or say why not:  \\aside{{{}}}{{the reason}}", if nodes.is_empty() { "s statements" } else { "" }, keys[0]);
                tale.whole(c, what, &[&note], nodes, line);
            }
        }
    };
    for n in c.all().iter().filter(|n| end(&n.kind) && n.imported.is_none()) {
        used.insert(n.id.to_lowercase());
        if !told.contains(n.id.as_str()) {
            let what = format!("the story leaves out {}", c.label(&n.id));
            left_out(c, &mut tale, &[&n.id], what, &n.id, n.line, &[&n.id]);
        }
    }
    let mut spots: Vec<isize> = told.iter().map(|i| c.nodes.get(i).unwrap().start).filter(|x| *x >= 0).collect();
    spots.extend(p.states.iter().filter(|x| told.contains(x.id.as_str()) && !x.abstract_ && !x.title && !x.hidden).map(|x| x.start));
    for (k, sec) in p.outline.iter().enumerate() {
        used.extend([sec.title.to_lowercase(), sec.label.to_lowercase()]);
        let after = p.outline[k + 1..].iter().find(|x| x.level <= 1);
        if sec.level > 1 || sec.level == 0 && after.is_some_and(|a| a.level == 1) || aside_section().is(&sec.title) {
            continue;
        }
        let stop = after.map_or(t.len() as isize, |a| a.start);
        if !spots.iter().any(|i| sec.start <= *i && *i < stop) {
            let keys: Vec<&str> = [sec.title.as_str(), &sec.label].into_iter().enumerate().filter(|x| x.0 == 0 || !x.1.is_empty()).map(|x| x.1).collect();
            let what = format!("no sentence of the story belongs to the section \"{}\"", sec.title);
            left_out(c, &mut tale, &keys, what, &format!("the section \"{}\"", sec.title), sec.line, &[]);
        }
    }
    for a in s.asides.iter().filter(|a| !used.contains(&a.what.to_lowercase())) {
        let known: Vec<String> = c.nodes.values().filter(|n| end(&n.kind)).map(|n| n.id.clone()).chain(p.outline.iter().map(|x| x.title.clone())).collect();
        let msg = if a.what.is_empty() { "\\aside does not say what is set aside".into() } else { format!("\\aside names \"{}\", which is no section, question or conclusion of the paper", a.what) };
        c.error("undefined", msg, a.line, &[&suggest(&a.what, &known)], &[]);
    }
    // 4. the order
    let mut places: Vec<(usize, isize, &str)> = vec![];
    for (k, xs) in ties.iter().enumerate().skip(1) {
        let at = xs.iter().filter(|x| !x.1).map(|x| (c.nodes.get(x.2).unwrap(), x.2)).filter(|(n, _)| n.start >= 0 && !placeless(&n.kind)).map(|(n, i)| (n.start, i)).min();
        places.extend(at.map(|(at, i)| (k, at, i)));
    }
    let why = |k: usize| beats[k].map_or("", |b| &b.why);
    let fine = kept(&places.iter().map(|x| (x.0, x.1, !why(x.0).is_empty())).collect::<Vec<_>>());
    for (j, &(k, at, i)) in places.iter().enumerate() {
        if fine.contains(&k) {
            continue;
        }
        let other = places[..j].iter().rev().find(|x| fine.contains(&x.0) && x.1 > at);
        let late = other.is_some();
        let Some(other) = other.or_else(|| places[j + 1..].iter().find(|x| fine.contains(&x.0) && x.1 < at)) else { continue };
        let line = |i: &str| c.nodes.get(i).unwrap().line;
        let (a, b) = if late { ("after", "before") } else { ("before", "after") };
        let msg = format!("{} comes {a} sentence {}, but in the text {i} (line {}) comes {b} {} (line {})", called(k), other.0, line(i), other.2, line(other.2));
        if why(k).is_empty() {
            let note = format!("change one of the two orders, or say why they differ:  \\beat[why={{...}}]{{{}}}{{...}}", beats[k].unwrap().ties.join(", "));
            tale.warn(c, k, msg, &[&note], &[i, other.2]);
        } else {
            tale.settled.push((msg, why(k).into(), tale.lines[k]));
        }
    }
    // 5. the wording; 6. what became of the statements
    let (was, waits) = (then(s), idle(c));
    let who = if s.agreed.is_empty() { "somebody" } else { &s.agreed };
    for (k, b) in beats.iter().enumerate() {
        let Some(b) = b else { continue };
        let strengths = ties[k].iter().filter(|x| !x.1).filter_map(|x| Some((c.nodes.get(x.2)?.strength.filter(|s| *s > 0).unwrap_or(3).min(c.chosen.get(x.2)?.0), x.2))).min();
        let loud = strengths.and_then(|(least, i)| tone().iter().find_map(|(need, pattern)| pattern.search(&b.text).filter(|_| least < *need).map(|m| (m.s(0), least, i))));
        if let Some((word, least, i)) = &loud {
            tale.warn(c, k, format!("{} says \"{word}\", but {i} is {}", called(k), strength_name(*least)), &[], &[i]);
        }
        for &(x, neg, i) in &ties[k] {
            let n = c.nodes.get(i).unwrap().clone();
            let t = c.truth.get(i).map(|t| (t.value, t.note.clone()));
            let value = t.as_ref().map_or("", |t| t.0);
            if neg {
                if value != "false" && (!waits.contains(i) || value == "true") {
                    let how = if value == "true" { "true" } else { "not excluded" };
                    tale.warn(c, k, format!("{} says that {i} does not hold, but {i} is {how}", called(k)), &[], &[i]);
                }
                continue;
            }
            if n.kind == "hypothesis" || matches!(n.kind.as_str(), "claim" | "conclusion") && loud.is_none() {
                let how = c.mere(i);
                if !how.is_empty() && !(waits.contains(i) && how != "conjecture") && !hedged(&b.text) && !(n.kind == "hypothesis" && posed().is(&b.text)) {
                    let more = if how == "excluded" { format!("; if the sentence says that it is excluded, tie it to  not {i}") } else { String::new() };
                    tale.warn(c, k, format!("{} states {i} as a fact, but it is {how}", called(k)), &[&format!("say so (may, suggests), or ask it{more}")], &[i]);
                    continue;
                }
            }
            let Some((value, note)) = t.filter(|_| !matches!(n.kind.as_str(), "question" | "rebuttal" | "hypothesis")) else { continue };
            if value == "false" {
                tale.warn(c, k, format!("{} tells {i}, which is false: {note}", called(k)), &[], &[i]);
            } else if value == "unknown" {
                if !waits.contains(i) {
                    tale.warn(c, k, format!("{} tells {i}, which is undecided: {note}", called(k)), &[], &[i]);
                }
            } else if let (Some(a), Some(g)) = (was.get(x).and_then(|w| w.0.parse::<i64>().ok()), c.chosen.get(i).map(|g| g.0)) {
                if g < a {
                    let msg = format!("{} tells {i}, which was {} when {who} agreed to the story and is now {}", called(k), strength_name(a), strength_name(g));
                    tale.warn(c, k, msg, &[], &[i]);
                }
            }
        }
        for &(x, _, i) in &ties[k] {
            if was.get(x).is_some_and(|w| w.1 != wording(c.nodes.get(i).unwrap())[..6]) {
                tale.notes[k].push(format!("the wording of {i} has changed since {who} agreed"));
            }
        }
    }
    // the mark
    if !s.agreed.is_empty() && s.seen.is_empty() {
        let msg = format!("{} is named as having agreed to the story, but nothing says to which wording, so it counts as a draft", s.agreed);
        tale.whole(c, msg, &["agree to it in the app, which writes the mark"], &[], s.line);
    } else if !s.agreed.is_empty() {
        let (what, line) = moved(&t, s);
        if !what.is_empty() {
            tale.whole(c, format!("the story has changed since {} agreed to it ({what}), so that no longer counts", s.agreed), &["read it again, and agree again"], &[], line);
        }
    }
    c.tale = Some(tale);
}

/// The story for the page and for the commands.
pub fn as_data(c: &Checker, u16: &dyn Fn(isize) -> i64) -> Json {
    let (Some(s), Some(tale)) = (&c.paper.story, &c.tale) else { return Json::Null };
    let t = ch(&c.paper.text);
    let beat = |k: usize, b: &Beat| {
        let ties: Vec<Json> = b
            .ties
            .iter()
            .map(|x| {
                let (neg, i) = target(x);
                let n = c.nodes.get(i);
                obj! {"tie": x, "id": i, "neg": neg, "known": n.is_some(), "text": n.map_or("", |n| &n.text), "standing": c.standing(i)}
            })
            .collect();
        obj! {"n": k, "text": &b.text, "raw": st(&t[b.inner.0..b.inner.1]), "why": &b.why, "line": b.line, "start": u16(b.start as isize), "end": u16(b.end as isize), "problems": tale.marks[k].clone(), "notes": tale.notes[k].clone(), "ties": ties}
    };
    obj! {
        "line": s.line, "start": u16(s.start as isize), "end": u16(s.end as isize), "one": s.one.as_ref().map(|b| beat(0, b)), "beats": s.beats.iter().enumerate().map(|(k, b)| beat(k + 1, b)).collect::<Vec<_>>(),
        "asides": s.asides.iter().map(|a| obj! {"what": &a.what, "reason": &a.reason, "line": a.line}).collect::<Vec<_>>(), "status": status(&t, s), "agreed": &s.agreed, "on": &s.on,
        "seen": seen(&t, s), "held": held(c, s), "problems": tale.whole.clone(), "settled": tale.settled.iter().map(|x| obj! {"what": &x.0, "reason": &x.1, "line": x.2}).collect::<Vec<_>>(), "unchecked": UNCHECKED,
    }
}

// ---- writing it ----
/// A sentence that can stand in the source: on one line, with every special character of LaTeX escaped.
pub fn safe(text: &str) -> String {
    let t = ch(&words_of(text));
    let fix = |x: &[char]| re!(r"(?<!\\)([%#&])").sub(&st(x), r"\\\1");
    let (mut out, mut k) = (String::new(), 0);
    for m in re!(r"(?<!\\)(\$[^$]*\$)").all(&t, 0) {
        out += &fix(&t[k..m.start()]);
        out += &m.s(1);
        k = m.end();
    }
    out + &fix(&t[k..])
}
/// Can this stand between braces, and is it nothing but a sentence?
pub fn sound(text: &str) -> bool {
    let (t, mut depth) = (ch(text), 0);
    for m in re!(r"\\[\s\S]|[{}]").all(&t, 0) {
        depth += (m.s(0) == "{") as i32 - (m.s(0) == "}") as i32;
        if depth < 0 {
            return false;
        }
    }
    depth == 0 && !re!(r"\\(?:begin|end|beat|aside|input|include|section|write|def|newcommand)(?![a-zA-Z])").is(text) && !re!(r"(?<!\\)(?:\\\\)*\\$").is(text)
}
pub fn head(now: &Map<String>) -> String {
    let mut parts: Vec<String> = KEYS.iter().filter_map(|k| now.get(k).filter(|v| !v.is_empty()).map(|v| format!("{k}={{{v}}}"))).collect();
    if parts.is_empty() {
        return String::new();
    }
    let mut out = vec![];
    if now.get("one").is_some_and(|x| !x.is_empty()) {
        out.push(parts.remove(0));
    }
    if !parts.is_empty() {
        out.push(parts.join(", "));
    }
    format!("[{}]", out.join(",\n  "))
}
fn str_of<'a>(b: &'a Json, k: &str) -> &'a str {
    b.get(k).str().unwrap_or("")
}
fn ties_of(b: &Json) -> Vec<String> {
    b.get("ties").arr().iter().filter_map(|x| x.str()).map(String::from).collect()
}
/// The one sentence as it stands in the options.
pub fn said(ties: &[String], text: &str) -> String {
    if ties.is_empty() {
        safe(text)
    } else {
        format!("\\states{{{}}}{{{}}}", ties.join(", "), safe(text))
    }
}
/// The whole block. A text that cannot stand in it is an error of the caller.
pub fn written(one: &Json, beats: &[Json], asides: &[Json], env: &str) -> String {
    let mut now = Map::new();
    if !str_of(one, "text").is_empty() {
        now.set("one", said(&ties_of(one), str_of(one, "text")));
    }
    let mut out = vec![format!("\\begin{{{env}}}{}", head(&now))];
    for b in beats {
        let why = if str_of(b, "why").is_empty() { String::new() } else { format!("[why={{{}}}]", safe(str_of(b, "why"))) };
        out.push(format!("  \\beat{why}{{{}}}{{{}}}", ties_of(b).join(", "), safe(str_of(b, "text"))));
    }
    out.extend(asides.iter().map(|a| format!("  \\aside{{{}}}{{{}}}", str_of(a, "what"), safe(str_of(a, "reason")))));
    out.push(format!("\\end{{{env}}}"));
    out.join("\n")
}
/// The text of a statement as a sentence.
pub fn sentence_of(text: &str, japanese: bool) -> String {
    let stop = match text.chars().last() {
        Some('?' | '？') | None => "",
        _ if japanese && re!("[ぁ-んァ-ヶ一-龠]").is(text) => "。",
        _ => ".",
    };
    format!("{}{stop}", text.trim_end_matches(['.', '。']))
}
/// A first draft without anybody's help: the questions, what the conclusions rest on directly, and the conclusions, in the words of the paper.
pub fn start(c: &Checker) -> Json {
    let ends: HashSet<&str> = c.nodes.values().filter(|n| n.kind == "conclusion" && n.imported.is_none()).map(|n| n.id.as_str()).collect();
    let near: HashSet<&str> = c.rules.iter().filter(|r| ends.contains(r.target.as_str()) && !r.hole).flat_map(|r| &r.premises).filter(|x| c.nodes.get(x).is_some_and(|n| matches!(n.kind.as_str(), "claim" | "hypothesis"))).map(|x| x.as_str()).collect();
    let pick = c.nodes.values().filter(|n| n.start >= 0 && (end(&n.kind) || near.contains(n.id.as_str())) && !n.text.is_empty());
    let beats: Vec<Json> = pick.map(|n| obj! {"ties": vec![n.id.clone()], "text": sentence_of(&n.text, true)}).collect();
    obj! {"one": Json::Null, "beats": beats, "asides": Vec::<Json>::new()}
}

// ---- a draft from an assistant ----
pub const SCHEMA: &str = r#"{"type": "object", "additionalProperties": false, "required": ["one", "beats", "asides"], "properties": {"one": {"type": "object", "additionalProperties": false, "required": ["text", "ties"], "description": "The whole paper in one sentence", "properties": {"text": {"type": "string"}, "ties": {"type": "array", "items": {"type": "string"}, "description": "Usually the conclusion it states"}}}, "beats": {"type": "array", "description": "Five to seven sentences, in the order in which the story is told", "items": {"type": "object", "additionalProperties": false, "required": ["text", "ties"], "properties": {"text": {"type": "string", "description": "One sentence, as LaTeX"}, "ties": {"type": "array", "items": {"type": "string"}, "description": "Names of the statements it tells, such as C1; not H2 for a hypothesis that the paper excludes"}}}}, "asides": {"type": "array", "description": "Sections, questions or conclusions that the story can do without", "items": {"type": "object", "additionalProperties": false, "required": ["what", "reason"], "properties": {"what": {"type": "string", "description": "The title of the section as it is written, or the name of the statement"}, "reason": {"type": "string"}}}}}}"#;
pub const TASK: &str = r#"You read a LaTeX paper whose statements have names, and tell its story: one sentence for the whole, then five to seven that a reader could remember. You change nothing in the paper. What you write is a draft; only the author can agree to it.

- Tell what the paper says, not what it could say. Bring in no fact, number or comparison that is not in it. Write in the language of the paper.
- Every sentence tells one or more statements of the list and names them in `ties`. If a sentence has no statement behind it, leave `ties` empty; the author has to see the gap. Do not tie it to something that says another thing.
- No sentence is stronger than the weakest statement it is tied to: no "proves" or "shows" for a conjecture, no fact for a hypothesis that is left open.
- Every question and every conclusion belongs in the story. If one does not, put it into `asides` with the reason.
- Follow the order of the text where you can. Do not bend the story to hide that the order, a gap or a contradiction is awkward: Ronri shows it to the author.
- Sections that only serve the others, such as methods or an appendix, go into `asides` with a short reason. Do not put a section there only because no sentence fits it.
"#;
const HOW: &str = r#"
# How to reply

Reply with one JSON object in a single code block that starts with ```json, and nothing else. Its schema:

"#;

pub fn request(name: &str, c: &Checker) -> Result<String, String> {
    if !c.nodes.values().any(|n| matches!(n.kind.as_str(), "claim" | "conclusion")) {
        return Err("the paper has no statements yet that a story could be tied to. Mark it up first".into());
    }
    let rows: Vec<String> = c.nodes.values().filter(|n| n.kind != "formula").map(|n| format!("- {}: {}, {}. {}", n.id, kind_name(&n.kind).unwrap_or(""), c.standing(&n.id), n.text)).collect();
    let sections: Vec<String> = c.paper.outline.iter().filter(|x| x.level <= 1).map(|x| format!("- {}", x.title)).collect();
    let sections = if sections.is_empty() { "None.".into() } else { sections.join("\n") };
    Ok(format!("# Statements\n\n{}\n\n# Sections\n\n{sections}\n\n# Paper ({name})\n\n<manuscript>\n{}</manuscript>\n", rows.join("\n"), c.paper.text))
}
pub fn standalone(prompt: &str) -> String {
    format!("{TASK}\n{prompt}{HOW}{SHOWN}\n")
}
/// The schema as a person reads it.
const SHOWN: &str = r#"{
 "type": "object",
 "additionalProperties": false,
 "required": [
  "one",
  "beats",
  "asides"
 ],
 "properties": {
  "one": {
   "type": "object",
   "additionalProperties": false,
   "required": [
    "text",
    "ties"
   ],
   "description": "The whole paper in one sentence",
   "properties": {
    "text": {
     "type": "string"
    },
    "ties": {
     "type": "array",
     "items": {
      "type": "string"
     },
     "description": "Usually the conclusion it states"
    }
   }
  },
  "beats": {
   "type": "array",
   "description": "Five to seven sentences, in the order in which the story is told",
   "items": {
    "type": "object",
    "additionalProperties": false,
    "required": [
     "text",
     "ties"
    ],
    "properties": {
     "text": {
      "type": "string",
      "description": "One sentence, as LaTeX"
     },
     "ties": {
      "type": "array",
      "items": {
       "type": "string"
      },
      "description": "Names of the statements it tells, such as C1; not H2 for a hypothesis that the paper excludes"
     }
    }
   }
  },
  "asides": {
   "type": "array",
   "description": "Sections, questions or conclusions that the story can do without",
   "items": {
    "type": "object",
    "additionalProperties": false,
    "required": [
     "what",
     "reason"
    ],
    "properties": {
     "what": {
      "type": "string",
      "description": "The title of the section as it is written, or the name of the statement"
     },
     "reason": {
      "type": "string"
     }
    }
   }
  }
 }
}"#;

/// The JSON of a reply, as an object or as pasted text.
pub fn reply(got: &Json) -> Result<Json, String> {
    let mut data = got.clone();
    if let Json::Str(t) = got {
        let raw = match re!(r"```(?:json)?[^\n]*\n([\s\S]*?)\n```").search(t) {
            Some(m) => m.s(1),
            None => match (t.find('{'), t.rfind('}')) {
                (Some(a), Some(b)) if a <= b => t[a..=b].into(),
                _ => String::new(),
            },
        };
        data = Json::read(&raw).ok_or("this reply holds no story that can be read. It has to be the JSON that the request asks for")?;
    }
    if !matches!(data.get("beats"), Json::Arr(_)) {
        return Err("this reply holds no story that can be read: \"beats\" is missing".into());
    }
    Ok(data)
}
/// What of a draft fits this paper. Ties to statements that do not exist are taken out and counted.
pub fn settle(c: &Checker, got: &Json) -> Result<Json, String> {
    let mut lost = 0usize;
    let mut one = |b: &Json| {
        let text = words_of(str_of(b, "text"));
        if text.is_empty() || !sound(&text) {
            lost += !b.empty() as usize;
            return Json::Null;
        }
        let ties = once(b.get("ties").arr().iter().filter_map(|x| x.str()).map(tie));
        let good: Vec<String> = ties.iter().filter(|x| c.nodes.has(target(x).1)).cloned().collect();
        lost += ties.len() - good.len();
        obj! {"text": text, "ties": good}
    };
    let first = one(got.get("one"));
    let beats: Vec<Json> = got.get("beats").arr().iter().map(&mut one).filter(|x| *x != Json::Null).collect();
    let mut known: HashSet<String> = c.nodes.values().filter(|n| end(&n.kind)).map(|n| n.id.to_lowercase()).collect();
    known.extend(c.paper.outline.iter().flat_map(|x| [x.title.to_lowercase(), x.label.to_lowercase()]).filter(|x| !x.is_empty()));
    let mut asides = vec![];
    for a in got.get("asides").arr() {
        let (what, why) = (words_of(str_of(a, "what")), words_of(str_of(a, "reason")));
        if !what.is_empty() && known.contains(&what.to_lowercase()) && sound(&why) {
            asides.push(obj! {"what": what, "reason": why});
        } else {
            lost += 1;
        }
    }
    if beats.is_empty() {
        return Err("this reply holds no sentence that could stand in a story".into());
    }
    Ok(obj! {"one": first, "beats": beats, "asides": asides, "lost": lost})
}

// ---- what a revision does to it ----
/// Told to the author, whether the summary of the revision says it or not.
pub fn compared(old: &Paper, new: &Paper) -> Vec<String> {
    let (a, b) = match (&old.story, &new.story) {
        (None, None) => return vec![],
        (_, None) => return vec!["the story is taken out".into()],
        (None, Some(b)) => {
            let mut out = vec![format!("it adds a story of {} sentence{}. It is a draft until you agree to it", b.beats.len(), if b.beats.len() == 1 { "" } else { "s" })];
            if !b.agreed.is_empty() {
                out.push(format!("the story is marked as agreed by {}. Only that person can say so", b.agreed));
            }
            return out;
        }
        (Some(a), Some(b)) => (a, b),
    };
    let (told, tnew) = (ch(&old.text), ch(&new.text));
    let key = |t: &[char], x: &Beat| words_of(&untied(&st(&t[x.inner.0..x.inner.1])));
    let ties = |x: &Beat| if x.ties.is_empty() { "nothing".to_string() } else { x.ties.join(", ") };
    let mut out = vec![];
    if a.one.as_ref().map(|x| key(&told, x)) != b.one.as_ref().map(|x| key(&tnew, x)) {
        let text = |s: &Story| s.one.as_ref().map_or(String::new(), |x| x.text.clone());
        out.push(format!("the one sentence of the story was \"{}\" and is now \"{}\"", text(a), text(b)));
    } else if let (Some(x), Some(y)) = (&a.one, &b.one) {
        if x.ties != y.ties {
            out.push(format!("the one sentence of the story was tied to {} and is now tied to {}", ties(x), ties(y)));
        }
    }
    let all = |t: &[char], s: &'_ Story| s.beats.iter().map(|x| (key(t, x), x.clone())).fold(Map::new(), |mut m, (k, x)| {
        m.set(k, x);
        m
    });
    let (was, now): (Map<Beat>, Map<Beat>) = (all(&told, a), all(&tnew, b));
    out.extend(was.iter().filter(|x| !now.has(x.0)).map(|x| format!("the story no longer says: {}", x.1.text)));
    out.extend(now.iter().filter(|x| !was.has(x.0)).map(|x| format!("the story now says: {} (tied to {})", x.1.text, ties(x.1))));
    let both: Vec<(&Beat, &Beat)> = was.iter().filter_map(|x| Some((x.1, now.get(x.0)?))).collect();
    out.extend(both.iter().filter(|x| x.0.ties != x.1.ties).map(|(x, y)| format!("\"{}\" in the story was tied to {} and is now tied to {}", short(&y.text), ties(x), ties(y))));
    out.extend(both.iter().filter(|x| !x.1.why.is_empty() && x.0.why != x.1.why).map(|(_, y)| format!("\"{}\" in the story is now excused: {}", short(&y.text), y.why)));
    if was.keys().filter(|k| now.has(k)).ne(now.keys().filter(|k| was.has(k))) {
        out.push("the sentences of the story are in another order".into());
    }
    for x in b.asides.iter().filter(|x| !a.asides.iter().any(|y| y.what == x.what && y.reason == x.reason)) {
        out.push(format!("the story now sets aside {}{}", x.what, if x.reason.is_empty() { String::new() } else { format!(": {}", x.reason) }));
    }
    if !b.agreed.is_empty() && (&b.agreed, &b.on, &b.seen, &b.held) != (&a.agreed, &a.on, &a.seen, &a.held) {
        out.push(format!("the story is marked as agreed by {}. Only that person can say so", b.agreed));
    }
    out
}
