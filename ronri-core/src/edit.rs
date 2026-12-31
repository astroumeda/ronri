//! Edits made from the map, applied to the LaTeX source. Everything outside the touched span stays as it is.
use crate::define::{measure, split as names};
use crate::json::Json;
use crate::logic::is_formula;
use crate::model::*;
use crate::parser::{arrow_line, id as an_id, parse, strip_comment, ATTRS, GROUNDS};
use crate::parts::{Disk, BEGIN, END};
use crate::re::{Re, M};
use crate::tex::{env_of, group, mask, options, ours, refs};
use crate::text::*;
use crate::{id, re, story};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

type Done<T> = Result<T, String>;
type Options = crate::map::Map<String>;

pub fn prefix(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "question" => "Q",
        "given" => "G",
        "assume" => "A",
        "evidence" => "E",
        "claim" => "C",
        "hypothesis" => "H",
        "rebuttal" => "R",
        "conclusion" => "K",
        "figure" => "fig:",
        "table" => "tab:",
        "equation" => "eq:",
        _ => return None,
    })
}
/// The sections in which a kind of statement usually stands.
fn home(kind: &str) -> &'static [&'static str] {
    match kind {
        "question" => &["introduction"],
        "given" => &["methods", "related", "introduction"],
        "assume" => &["methods", "results"],
        "evidence" | "figure" | "table" => &["results"],
        "equation" => &["methods", "results"],
        "claim" => &["results", "discussion"],
        "hypothesis" => &["introduction", "methods"],
        "rebuttal" => &["discussion", "results"],
        _ => &["conclusion", "discussion"],
    }
}
/// re.escape
pub fn escape(s: &str) -> String {
    s.chars().flat_map(|c| if "()[]{}?*+-|^$\\.&~# \t\n\r\x0b\x0c".contains(c) { vec!['\\', c] } else { vec![c] }).collect()
}

fn snippet(kind: &str, name: &str, text: &str, file: &str, env: &str) -> String {
    match kind {
        "figure" => {
            let file = if file.is_empty() { name.rsplit(':').next().unwrap_or(name) } else { file };
            format!("\\begin{{figure}}[t]\n  \\centering\n  \\includegraphics[width=.8\\linewidth]{{{file}}}\n  \\caption{{{text}}}\n  \\label{{{name}}}\n\\end{{figure}}")
        }
        "table" => format!(
            "\\begin{{table}}[t]\n  \\centering\n  \\begin{{tabular}}{{lr}}\n    \\hline\n    Group & Value \\\\\n    \\hline\n    A & 0 \\\\\n    B & 0 \\\\\n    \\hline\n  \\end{{tabular}}\n  \\caption{{{text}}}\n  \\label{{{name}}}\n\\end{{table}}"
        ),
        "equation" => format!("\\begin{{equation}}\n  {text}\n  \\label{{{name}}}\n\\end{{equation}}"),
        _ => format!("\\begin{{{env}}}{{{name}}}\n{text}\n\\end{{{env}}}"),
    }
}

/// Options as they are written in the source. A bare % would start a comment.
pub fn written(now: &Options) -> String {
    let one = |(k, v): (&String, &String)| {
        let safe = re!(r"(?<!\\)%").sub(v, r"\\%");
        if re!(r"[,\[\]= ]").is(v) {
            format!("{k}={{{safe}}}")
        } else if v.is_empty() {
            k.clone()
        } else {
            format!("{k}={safe}")
        }
    };
    now.iter().map(one).collect::<Vec<_>>().join(", ")
}
fn dict(xs: Vec<(String, String)>) -> Options {
    xs.into_iter().collect()
}

pub fn rule_line(premises: &[String], target: &str, strength: i64, labels: &[String], discharge: &[String], when: &str) -> String {
    let plain: Vec<String> = premises.iter().filter(|p| !labels.contains(p)).cloned().collect();
    let left = if plain.is_empty() { labels.join(", ") } else { plain.join(", ") };
    let left = if left.is_empty() { "...".into() } else { left };
    let tag = if !labels.is_empty() && !plain.is_empty() { format!("[{}] ", labels.join(", ")) } else { " ".into() };
    let head = if discharge.is_empty() { String::new() } else { format!("lambda {}: ", discharge.join(", ")) };
    format!("{head}{left} {}{tag}{target}{}", arrow_of(strength), if when.is_empty() { String::new() } else { format!(" when {when}") })
}

fn find(t: &[char], what: &str, from: usize) -> Option<usize> {
    let w = ch(what);
    (from..=t.len().checked_sub(w.len())?).find(|&i| t[i..].starts_with(&w))
}
fn rfind(t: &[char], what: &str, from: usize, to: usize) -> Option<usize> {
    let w = ch(what);
    let last = to.min(t.len()).checked_sub(w.len())?;
    (from..=last).rev().find(|&i| t[i..].starts_with(&w))
}
fn index(t: &[char], what: &str, from: usize) -> Done<usize> {
    find(t, what, from).ok_or("internal error: substring not found".into())
}
fn rindex(t: &[char], what: &str, from: usize, to: usize) -> Done<usize> {
    rfind(t, what, from, to).ok_or("internal error: substring not found".into())
}
fn lines(t: &[char]) -> Vec<String> {
    t.split(|c| *c == '\n').map(st).collect()
}
/// The spaces a line begins with.
fn indent(line: &str) -> &str {
    &line[..line.len() - lstrip(line).len()]
}
/// The new statement with the indentation and the comment of the old line.
fn relined(line: &str, new: &str) -> String {
    let core = strip_comment(line);
    format!("{}{new}{}", indent(line), cut(line, len(&core), usize::MAX))
}
fn attack() -> &'static Re {
    re!(concat!("^(", id!(), r")\s+-x\s+(", id!(), ")$"))
}
fn basis() -> &'static Re {
    re!(concat!(r"^basis\s+(", id!(), r")\s*:\s+(.+)$"))
}
fn call() -> &'static Re {
    re!(concat!("^(", id!(), r")\s*=\s*(", id!(), r")\s*\((.*)\)$"))
}

fn text<'a>(op: &'a Json, key: &str) -> &'a str {
    op.get(key).str().unwrap_or("")
}
pub fn texts(x: &Json) -> Vec<String> {
    match x {
        Json::Str(s) => vec![s.clone()],
        x => x.arr().iter().filter_map(|x| x.str().map(String::from)).collect(),
    }
}
fn number(op: &Json, key: &str) -> i64 {
    op.get(key).int().unwrap_or(0)
}

pub struct Editor<'d> {
    path: String,
    pub t: Vec<char>,
    disk: &'d dyn Disk,
    paper: Option<Rc<Paper>>,
}

impl<'d> Editor<'d> {
    pub fn new(path: &str, text: &str, disk: &'d dyn Disk) -> Editor<'d> {
        Editor { path: path.into(), t: ch(text), disk, paper: None }
    }
    pub fn text(&self) -> String {
        st(&self.t)
    }
    pub fn paper(&mut self) -> Rc<Paper> {
        if self.paper.is_none() {
            self.paper = parse(&self.path, Some(&st(&self.t)), &[], self.disk).map(Rc::new);
        }
        self.paper.clone().unwrap()
    }
    fn splice(&mut self, a: usize, b: usize, new: &str) {
        let (a, b) = (a.min(self.t.len()), b.min(self.t.len()));
        self.t.splice(a..b.max(a), new.chars());
        self.paper = None;
    }
    fn node(&mut self, name: &str) -> Done<Node> {
        self.paper().nodes.get(name).filter(|n| n.start >= 0).cloned().ok_or(format!("{name} is not in this file"))
    }
    fn part(&self, a: usize, b: usize) -> String {
        st(&self.t[a.min(b).min(self.t.len())..b.min(self.t.len())])
    }

    /// Carries out one edit; gives the statement to look at afterwards.
    pub fn apply(&mut self, op: &Json) -> Done<Option<String>> {
        let list = |k: &str| texts(op.get(k));
        let some = |k: &str| if matches!(op.get(k), Json::Null) { None } else { Some(texts(op.get(k))) };
        let line = number(op, "line") as usize;
        let id = text(op, "id");
        let kept = |x: Done<String>| x.map(Some);
        let none = |x: Done<()>| x.map(|_| None);
        match text(op, "op") {
            "add_node" => kept(self.add_node(text(op, "kind"), text(op, "text"), text(op, "after"), id, text(op, "file"))),
            "set_node" => {
                let strength = if matches!(op.get("strength"), Json::Null) && matches!(op, Json::Obj(x) if x.iter().any(|x| x.0 == "strength")) { None } else { Some(number(op, "strength")) };
                kept(self.set_node(id, op.get("body").str(), strength, op.get("attrs"), text(op, "kind"), text(op, "name")))
            }
            "ground" => kept(self.ground(id, op.get("attrs"))),
            "hide" => kept(self.hide(id, *op.get("on") != Json::Bool(false), text(op, "say"))),
            "match" => {
                let (a, b) = (text(op, "table"), text(op, "program"));
                self.node(a)?;
                self.node(b)?;
                none(self.add_logic(&format!("assert {a} == {b}"), a))
            }
            "add_code" => kept(self.add_code(id, text(op, "file"), text(op, "args"), text(op, "reads"), text(op, "makes"))),
            "rename" => kept(self.rename(id, text(op, "name"))),
            "delete_node" => none(self.delete_node(id)),
            "add_rule" => {
                let strength = if number(op, "strength") == 0 { 2 } else { number(op, "strength") };
                kept(self.add_rule(&list("premises"), text(op, "target"), strength, &list("labels"), &list("discharge")))
            }
            "set_rule" => none(self.set_rule(line, some("premises"), number(op, "strength"), some("labels"), some("discharge"), op.get("when").str())),
            "add_premise" => {
                let m = arrow_line().mat(strip(&strip_comment(strip(&self.logic_line(line)?.2)))).ok_or("this inference comes from a pattern; edit the line itself")?;
                let label = *op.get("label") == Json::Bool(true);
                let (mut left, mut lab) = (left_of(&m), names(&m.s(4)));
                if label { &mut lab } else { &mut left }.push(id.into());
                none(self.set_rule(line, Some(left), 0, Some(lab), None, None))
            }
            "delete_line" => none(self.delete_line(line)),
            "add_relation" => {
                let (a, b, how) = (text(op, "a"), text(op, "b"), text(op, "how"));
                if how != "same" && how != "exclusive" {
                    return Err(format!("unknown relation: {how}"));
                }
                self.node(a)?;
                self.node(b)?;
                none(self.add_logic(&if how == "same" { format!("{a} <=> {b}") } else { format!("exclusive({a}, {b})") }, b))
            }
            "add_unit" => none(self.add_unit(text(op, "value"), text(op, "unit"), line)),
            "add_attack" => {
                let (a, b) = (text(op, "src"), text(op, "dst"));
                none(self.add_logic(&format!("{a} -x {b}"), a))
            }
            "apply_pattern" => kept(self.apply_pattern(text(op, "name"), text(op, "target"), op.get("args"), *op.get("std") == Json::Bool(true))),
            "replace" => {
                self.splice(number(op, "start").max(0) as usize, number(op, "end").max(0) as usize, text(op, "text"));
                Ok(None)
            }
            "state" => none(self.state(id, text(op, "text"), op.get("start").int().unwrap_or(-1), op.get("end").int().unwrap_or(-1))),
            "story_new" => none(self.story_new(op.get("one"), op.get("beats").arr(), op.get("asides").arr())),
            "story_set" => none(self.story_set(number(op, "n"), op.get("text").str(), some("ties"), op.get("why").str())),
            "story_add" => none(self.story_add(&list("ties"), text(op, "text"))),
            "story_drop" => none(self.story_drop(number(op, "n"))),
            "story_aside" => none(self.story_aside(text(op, "what"), text(op, "reason"))),
            "story_agree" => none(self.story_agree(text(op, "by"), text(op, "on"), text(op, "seen"), text(op, "held"))),
            x => Err(format!("unknown edit: {}", if x.is_empty() { "None" } else { x })),
        }
    }

    // ---- statements ----
    fn fresh(&mut self, kind: &str) -> String {
        let p = self.paper();
        let used: HashSet<String> = p.nodes.keys().cloned().chain(re!(r"\\label\s*\{([^}]*)\}").all(&self.t, 0).iter().map(|m| m.s(1))).collect();
        (1..).map(|k| format!("{}{k}", prefix(kind).unwrap())).find(|x| !used.contains(x)).unwrap()
    }
    fn section_end(&mut self, i: usize) -> usize {
        let p = self.paper();
        p.outline[i + 1..].iter().find(|s| s.level <= p.outline[i].level).map_or_else(|| self.tail(), |s| s.start as usize)
    }
    /// The end of the prose: before the bibliography, or before \end{document}.
    pub fn tail(&self) -> usize {
        re!(r"\\(?:bibliographystyle|bibliography|printbibliography|begin\s*\{thebibliography\}|appendix\b|end\s*\{document\})").find(&mask(&self.t), 0).map_or(self.t.len(), |m| m.start())
    }
    pub fn insert_block(&mut self, mut at: usize, block: &str) {
        // a section that ends with its file goes on inside that file
        let end = re!(&format!(r"(?:^.* {BEGIN}|^{END}).*\n(?:[ \t]*(?:%(?!%% (?:from|to) here).*)?\n)*\Z"), "m");
        while let Some(m) = end.find(&self.t[..at], 0) {
            at = m.start();
        }
        let (head, rest) = (st(&self.t[..at]), st(&self.t[at..]));
        self.t = ch(&format!("{}\n\n{block}\n\n{}", rstrip(&head), rest.trim_start_matches('\n')));
        self.paper = None;
    }

    fn add_node(&mut self, kind: &str, text: &str, after: &str, id: &str, file: &str) -> Done<String> {
        if prefix(kind).is_none() {
            return Err(format!("unknown kind: {kind}"));
        }
        let name = if id.is_empty() { self.fresh(kind) } else { id.into() };
        let p = self.paper();
        if p.nodes.has(&name) {
            return Err(format!("{name} is already in use"));
        }
        let body = match (strip(text), kind) {
            ("", "question") => "What do we want to know?".into(),
            ("", "equation") => "a = b".into(),
            ("", _) => format!("Describe {name} here."),
            (t, _) => t.to_string(),
        };
        let block = snippet(kind, &name, &body, file, &env_of(kind).map_or(String::new(), |e| p.env_for(e)));
        let near = p.nodes.get(after).filter(|n| n.start >= 0);
        let role = home(kind).iter().find(|r| p.outline.iter().any(|s| s.role == **r && s.level <= 1));
        if let Some(n) = near.filter(|n| role.is_none() || n.section.is_some_and(|s| home(kind).contains(&p.outline[s].role.as_str()))) {
            let end = "\\end{logic}";
            let at = if n.kind == "code" { index(&self.t, end, n.end as usize)? + len(end) } else { n.end as usize };
            self.splice(at, at, &format!("\n\n{block}"));
        } else if let Some(role) = role {
            let i = p.outline.iter().position(|s| s.role == **role && s.level <= 1).unwrap();
            let end = self.section_end(i);
            // keep the logic at the end of the section
            let logic = p.logic.iter().map(|l| l.0).filter(|&a| p.outline[i].start < a && a < end as isize).last();
            let stop = logic.and_then(|a| {
                let rest = self.part(a as usize, end);
                let rest = rest.split_once("\\end{logic}").map_or(rest.as_str(), |x| x.1).to_string();
                let rest = re!(r"^.*%%% (?:from|to) here: .*$", "m").sub(&rest, "");
                strip(&rest).is_empty().then(|| rfind(&self.t, "\\begin", 0, a as usize)).flatten()
            });
            self.insert_block(stop.unwrap_or(end), &block);
        } else {
            self.insert_block(self.tail(), &block);
        }
        Ok(name)
    }

    /// strength: None takes it away, Some(0) leaves it as it is
    fn set_node(&mut self, id: &str, body: Option<&str>, strength: Option<i64>, attrs: &Json, kind: &str, name: &str) -> Done<String> {
        let mut n = self.node(id)?;
        let set: Vec<(String, Vec<String>)> = if let Json::Obj(x) = attrs { x.iter().map(|(k, v)| (k.clone(), texts(v))).collect() } else { vec![] };
        let change = strength != Some(0);
        if n.kind == "code" && (body.is_some() || !set.is_empty() || strength.is_some_and(|s| s != 0) || !kind.is_empty()) {
            return Err(format!("{id} is a program; change its line in the source"));
        }
        let (i0, i1) = (n.inner.0.max(0) as usize, n.inner.1.max(0) as usize);
        if let Some(body) = body {
            if n.kind == "figure" || n.kind == "table" {
                let Some(m) = re!(r"\\caption\*?\s*(?:\[[^\]]*\])?\s*\{").find(&self.t[i0..i1], 0) else {
                    return Err(format!("{id} has no \\caption"));
                };
                let a = i0 + m.end();
                let b = if self.t[a..].starts_with(&ch(&n.body)) { a + len(&n.body) } else { index(&self.t, "}", a)? };
                self.splice(a, b, strip(body));
            } else {
                let raw = self.part(i0, i1);
                let (lead, trail) = (indent(&raw), &raw[rstrip(&raw).len()..]);
                let or = |x: &str| if x.is_empty() { "\n".to_string() } else { x.to_string() };
                self.splice(i0, i1, &format!("{}{}{}", or(lead), strip(body), or(trail)));
            }
            n = self.node(id)?;
        }
        if !set.is_empty() && ours(&n.env).is_none() && set.iter().all(|x| GROUNDS.contains(&x.0.as_str())) {
            self.ground(id, attrs)?;
            n = self.node(id)?;
        } else if !set.is_empty() || change {
            if ours(&n.env).is_none() {
                return Err(format!("{id} is a {} environment, which takes no options", n.env));
            }
            let start = n.start as usize;
            let m = re!(r"\\begin\s*\{\w+\}\s*(\[)?").at(&self.t[start..], 0).ok_or("internal error")?;
            let (open, mut a) = (m.has(1), start + m.end());
            let mut b = a;
            if open {
                let inner = n.inner.0 as usize;
                a -= 1;
                if self.t[a..inner].contains(&']') {
                    b = index(&self.t, "{", rindex(&self.t, "]", a, inner)?)?;
                } else {
                    b = a;
                }
                b = rindex(&self.t, "]", a, b)? + 1;
            }
            let mut now = if open { dict(options(&self.part(a + 1, b - 1))) } else { Options::new() };
            for (key, val) in &set {
                if !ATTRS.contains(&key.as_str()) && !GROUNDS.contains(&key.as_str()) && key != "short" && key != "hide" {
                    return Err(format!("unknown option: {key}"));
                }
                now.retain(|k, _| k != key);
                if !val.is_empty() {
                    now.set(key, if key == "concede" { String::new() } else { val.join(", ") });
                }
            }
            if change {
                now.retain(|k, _| k != "strength");
                if let Some(s) = strength {
                    now.set("strength", strength_name(s).into());
                }
            }
            let made = written(&now);
            self.splice(a, b, &if made.is_empty() { made } else { format!("[{made}]") });
        }
        if !kind.is_empty() && kind != n.kind {
            let n = self.node(id)?;
            let (Some(_), Some(env)) = (ours(&n.env), env_of(kind)) else { return Err("only statements can change their kind".into()) };
            let (start, end) = (n.start as usize, n.end as usize);
            let close = rindex(&self.t, "{", start, end)?;
            let env = format!("{{{}}}", self.paper().env_for(env));
            self.splice(close, end, &env);
            let head = index(&self.t, "{", start)?;
            let stop = index(&self.t, "}", head)? + 1;
            self.splice(head, stop, &env);
        }
        if !name.is_empty() && name != id {
            return self.rename(id, name);
        }
        Ok(id.into())
    }

    /// What makes a labelled figure, table or equation true is said in a line of logic:  basis eq:a: cite=key
    fn ground(&mut self, id: &str, attrs: &Json) -> Done<String> {
        let mut found = None;
        for &(a, b, first) in &self.paper().logic {
            for (i, x) in lines(&self.t[a as usize..b as usize]).iter().enumerate() {
                if let Some(m) = basis().mat(&strip_comment(strip(x))).filter(|m| m.s(1) == id && found.is_none()) {
                    found = Some((first + i, m.s(2)));
                }
            }
        }
        let mut now = found.as_ref().map_or(Options::new(), |f| dict(options(&f.1)));
        if let Json::Obj(xs) = attrs {
            for (key, val) in xs {
                now.retain(|k, _| k != key);
                if !val.empty() {
                    now.set(key, texts(val).join(", "));
                }
            }
        }
        let line = format!("basis {id}: {}", written(&now));
        match found {
            Some((no, _)) if now.is_empty() => self.delete_line(no)?,
            Some((no, _)) => {
                let (a, b, old) = self.logic_line(no)?;
                self.splice(a, b, &relined(&old, &line));
            }
            None if !now.is_empty() => self.add_logic(&line, id)?,
            None => {}
        }
        Ok(id.into())
    }

    /// Keep it in the source, but out of the printed paper. In its place stands `say`, if anything.
    fn hide(&mut self, id: &str, on: bool, say: &str) -> Done<String> {
        let n = self.node(id)?;
        let say = fields(say).join(" ");
        if n.kind == "code" {
            return Err(format!("{id} is a program, which is never printed"));
        }
        let (a, b) = (n.start as usize, n.end as usize);
        let body = self.part(a, b);
        let own = self.paper().hides.iter().find(|h| h.how == "block" && strip(&self.part(h.inner.0.max(0) as usize, h.inner.1.max(0) as usize)) == body).map(|h| (h.start as usize, h.end as usize));
        if !on && n.hidden != "self" {
            return Err(if n.hidden.is_empty() { format!("{id} is not hidden") } else { format!("{id} lies in a hidden passage; show the passage instead") });
        }
        if ours(&n.env).is_some() && own.is_none() {
            let hide: Vec<String> = if on { vec![say] } else { vec![] };
            return self.set_node(id, None, Some(0), &obj! {"hide": hide}, "", "");
        }
        let (a, b) = own.unwrap_or((a, b));
        let put = if on { format!("\\begin{{hidden}}{}\n{body}\n\\end{{hidden}}", if say.is_empty() { String::new() } else { format!("[{say}]") }) } else { body };
        self.splice(a, b, &put);
        Ok(id.into())
    }

    /// code id = run("file", ...) at the top of the first logic block.
    fn add_code(&mut self, id: &str, file: &str, args: &str, reads: &str, makes: &str) -> Done<String> {
        let p = self.paper();
        if an_id().full(id).is_none() || p.nodes.has(id) {
            return Err(format!("{id} cannot be used as a name here"));
        }
        let quote = |x: &str| format!("\"{}\"", x.replace('"', ""));
        let mut all = vec![quote(file)];
        all.extend(fields(args).into_iter().map(quote));
        for (key, v) in [("reads", names(reads)), ("makes", names(makes))] {
            match &v[..] {
                [] => {}
                [x] => all.push(format!("{key}={}", quote(x))),
                xs => all.push(format!("{key}=[{}]", xs.iter().map(|x| quote(x)).collect::<Vec<_>>().join(", "))),
            }
        }
        let line = format!("code {id} = run({})", all.join(", "));
        match p.logic.first() {
            Some(l) => self.splice(l.0 as usize, l.0 as usize, &format!("\n  {line}")),
            None => self.add_logic(&line, "")?,
        }
        Ok(id.into())
    }

    /// Every span in which names of objects occur.
    fn places(&mut self) -> Vec<(usize, usize)> {
        let (p, clean) = (self.paper(), mask(&self.t));
        let mut out: Vec<(usize, usize)> = p.logic.iter().map(|l| (l.0 as usize, l.1 as usize)).collect();
        out.extend(re!(r"\\(?:label|states|val)\s*\{([^}]*)\}").all(&clean, 0).iter().filter_map(|m| m.span(1)));
        out.extend(refs().all(&clean, 0).iter().filter_map(|m| m.span(1)));
        out.extend(p.nodes.values().filter(|n| ours(&n.env).is_some() && n.start >= 0).map(|n| (n.start as usize, n.inner.0 as usize)));
        if let Some(s) = &p.story {
            out.extend(s.beats.iter().map(|b| b.tied));
            out.extend(s.asides.iter().filter(|a| p.nodes.has(&a.what)).map(|a| a.name));
            out.extend(s.one.iter().flat_map(|o| story::tied().all(&self.t[o.start..o.end], 0).into_iter().filter_map(|x| x.span(1)).map(|x| (o.start + x.0, o.start + x.1))));
            out.extend(s.opts.iter().flat_map(|o| story::pieces(&self.t[o.0..o.1]).into_iter().filter(|x| x.0 == "held").map(|x| (o.0 + x.2, o.0 + x.3))));
        }
        out.sort();
        out.dedup();
        out
    }

    fn rename(&mut self, id: &str, name: &str) -> Done<String> {
        self.node(id)?;
        if an_id().full(name).is_none() {
            return Err(format!("\"{name}\" cannot be a name: use letters, digits, _ : . and -, starting with a letter"));
        }
        if self.paper().nodes.has(name) {
            return Err(format!("{name} is already in use"));
        }
        let agreed = self.paper().story.as_ref().is_some_and(|s| story::status(&self.t, s) == "agreed");
        // quoted names of rows, columns and files stay
        let word = Re::new(&format!(r#""[^"\n]*"|\$[^$\n]*\$|(?<=\d)\[[^\]\n]*\]|(?<![\w:.\-\\]){}(?!\w|[:.\-]\w)"#, escape(id)), "");
        let swap = |t: &str| word.subf(t, |m| if m.s(0) == id { name.into() } else { m.s(0) });
        // the unit in  unit s: s  is not the program s
        let line = |t: &str| match measure().mat(strip(t)) {
            Some(m) => {
                let at = t.rfind(&m.s(2)).unwrap();
                swap(&t[..at]) + &t[at..]
            }
            None if re!(r"\s*unit\s").mat(t).is_some() => t.to_string(),
            None => swap(t),
        };
        for (a, b) in self.places().into_iter().rev() {
            if b < a || b > self.t.len() {
                continue;
            }
            let part = self.part(a, b);
            let new = part.split('\n').map(line).collect::<Vec<_>>().join("\n");
            if new != part {
                self.t.splice(a..b, new.chars());
            }
        }
        self.paper = None;
        if agreed {
            // another name is no other sentence
            let seen = self.paper().story.as_ref().map_or(String::new(), |s| story::seen(&self.t, s));
            self.story_head(&[("seen", seen)])?;
        }
        Ok(name.into())
    }

    fn delete_node(&mut self, id: &str) -> Done<()> {
        self.node(id)?;
        for other in self.paper().nodes.values() {
            if ours(&other.env).is_none() || other.start < 0 {
                continue;
            }
            let hit: Vec<(String, Json)> = other
                .attrs
                .iter()
                .filter(|(k, v)| matches!(k.as_str(), "source" | "answers" | "under" | "negates") && v.iter().any(|x| x == id))
                .map(|(k, v)| (k.clone(), v.iter().filter(|x| *x != id).cloned().collect::<Vec<_>>().into()))
                .collect();
            if !hit.is_empty() {
                self.set_node(&other.id, None, Some(0), &Json::Obj(hit), "", "")?;
            }
        }
        let n = self.node(id)?;
        let (mut a, mut b) = (n.start as usize, n.end as usize);
        let next = |t: &[char], b: usize| t.get(b).copied();
        if next(&self.t, b) == Some('\n') {
            b += 1;
        }
        while a >= 2 && self.t[a - 2..a] == ['\n', '\n'] && next(&self.t, b).is_none_or(|c| c == '\n') {
            a -= 1;
        }
        self.splice(a, b, "");

        let me = escape(id);
        let whole = Re::new(&format!(r#""[^"]*"|\$[^$\n]*\$|(?<![\w:.\-])({me})(?![\w]|[:.\-]\w)"#), "");
        let about = |t: &str| whole.all(&ch(t), 0).iter().any(|m| m.has(1));
        let looked = Re::new(&format!(r"(?<![\w:.\-]){me}(?=\s*\[)"), "");
        let drop = |line: &str| -> Option<String> {
            let core = strip_comment(strip(line));
            if let Some(m) = arrow_line().mat(&core) {
                let (labels, away) = (names(&m.s(4)), names(&m.s(1)));
                if about(&m.s(5)) {
                    return None;
                }
                let all = left_of(&m);
                // a formula without one of its parts says something else
                let left: Vec<String> = all.iter().filter(|x| !(is_formula(x) && about(x))).cloned().collect();
                let used = [&left, &labels, &away].iter().any(|xs| xs.iter().any(|x| x == id));
                let asks = looked.is(&m.s(6));
                if left.len() == all.len() && !used && !asks {
                    return Some(line.into());
                }
                let keep = |xs: &[String]| xs.iter().filter(|x| *x != id).cloned().collect::<Vec<_>>();
                let when = if asks { String::new() } else { m.s(6) };
                return Some(relined(line, &rule_line(&[keep(&left), keep(&labels)].concat(), &m.s(5), arrow(&m.s(3)), &keep(&labels), &keep(&away), &when)));
            }
            let gone = |yes: bool| if yes { None } else { Some(line.to_string()) };
            if let Some(m) = attack().mat(&core) {
                return gone(m.s(1) == id || m.s(2) == id);
            }
            if let Some(m) = basis().mat(&core) {
                return gone(m.s(1) == id);
            }
            if let Some(m) = measure().mat(&core) {
                let all = names(&m.s(1));
                let left: Vec<String> = all.iter().filter(|x| !about(x)).cloned().collect();
                return match left.len() {
                    0 => None,
                    k if k == all.len() => Some(line.into()),
                    _ => Some(relined(line, &format!("unit {}: {}", left.join(", "), m.s(2)))),
                };
            }
            if is_formula(&core) && about(&core) {
                return None; // C1 <=> C2 on a line of its own
            }
            if let Some(m) = call().mat(&core) {
                return gone(m.s(1) == id || names(&m.s(3)).iter().any(|x| strip(x.rsplit('=').next().unwrap()) == id));
            }
            Some(line.into())
        };
        for &(a, b, _) in self.paper().logic.iter().rev() {
            let old = lines(&self.t[a as usize..b as usize]);
            let new: Vec<String> = old.iter().filter_map(|x| if strip_comment(strip(x)).is_empty() { Some(x.clone()) } else { drop(x) }).collect();
            if new != old {
                self.t.splice(a as usize..b as usize, new.join("\n").chars());
            }
        }
        self.paper = None;
        self.untie(id)?;
        for _ in 0..200 {
            // unwrap \states{id}{text}
            let Some(s) = self.paper().states.iter().find(|s| s.id == id).cloned() else { break };
            let (a, b) = (s.start as usize, s.end as usize);
            let shut = index(&self.t, "}", a)?;
            let open = index(&self.t, "{", shut)? + 1;
            let inside = self.part(open, b - 1);
            self.splice(a, b, &inside);
        }
        Ok(())
    }

    // ---- the story ----
    fn tale(&mut self) -> Done<Story> {
        self.paper().story.clone().ok_or("the paper has no story yet".into())
    }
    fn beat(&mut self, n: i64) -> Done<Beat> {
        let s = self.tale()?;
        (n - 1).try_into().ok().and_then(|k: usize| s.beats.get(k).cloned()).ok_or(format!("the story has no sentence {n}"))
    }
    /// Set or clear options of the story, and keep the others as they are.
    fn story_head(&mut self, new: &[(&str, String)]) -> Done<()> {
        let s = self.tale()?;
        let mut now = Options::new();
        for (key, _, a, b) in s.opts.map_or(vec![], |o| story::pieces(&self.t[o.0..o.1])) {
            now.set(key, self.part(s.opts.unwrap().0 + a, s.opts.unwrap().0 + b));
        }
        new.iter().for_each(|(k, v)| now.set(*k, v.clone()));
        let (a, b) = s.opts.map_or((s.inner.0, s.inner.0), |o| (o.0 - 1, o.1 + 1));
        self.splice(a, b, &story::head(&now));
        Ok(())
    }
    /// A statement that is gone is told by no sentence. The sentences stay.
    fn untie(&mut self, id: &str) -> Done<()> {
        let Some(s) = self.paper().story.clone() else { return Ok(()) };
        let kept = |x: &String| story::target(x).1 != id;
        for a in s.asides.iter().rev().filter(|a| a.what == id) {
            self.cut(a.start, a.end);
        }
        for k in (1..=s.beats.len() as i64).rev() {
            let b = self.beat(k)?;
            if !b.ties.iter().all(kept) {
                self.splice(b.tied.0, b.tied.1, &b.ties.iter().filter(|x| kept(x)).cloned().collect::<Vec<_>>().join(", "));
            }
        }
        let Some(one) = self.tale()?.one.filter(|o| !o.ties.iter().all(kept)) else { return Ok(()) };
        let mut raw = self.t[one.start..one.end].to_vec();
        for x in story::tied().all(&raw.clone(), 0).iter().rev() {
            let Some(end) = group(&raw, x.end(), '{', '}') else { continue };
            let left: Vec<String> = names(&x.s(1)).iter().map(|y| story::tie(y)).filter(kept).collect();
            let new = if left.is_empty() { st(&raw[x.end() + 1..end - 1]) } else { format!("\\states{{{}}}{}", left.join(", "), st(&raw[x.end()..end])) };
            raw.splice(x.start()..end, new.chars());
        }
        self.splice(one.start, one.end, &st(&raw));
        Ok(())
    }
    /// Take something out, with its line if nothing else stands on it.
    fn cut(&mut self, a: usize, b: usize) {
        let blank = |t: &[char]| t.iter().all(|c| is_space(*c));
        let i = self.t[..a].iter().rposition(|c| *c == '\n').map_or(0, |k| k + 1);
        match find(&self.t, "\n", b) {
            Some(j) if blank(&self.t[i..a]) && blank(&self.t[b..j]) => self.splice(i, j + 1, ""),
            _ => self.splice(a, b, ""),
        }
    }
    fn clean(&self, texts: &[&str]) -> Done<()> {
        if texts.iter().all(|x| story::sound(x)) {
            return Ok(());
        }
        Err("this text cannot stand in the story: its braces do not match, or it holds a command that does not belong there".into())
    }
    /// Write the story, or put another in its place. Nobody has agreed to it yet.
    fn story_new(&mut self, one: &Json, beats: &[Json], asides: &[Json]) -> Done<()> {
        self.clean(&[text(one, "text")])?;
        beats.iter().try_for_each(|b| self.clean(&[text(b, "text"), text(b, "why")]))?;
        asides.iter().try_for_each(|a| self.clean(&[text(a, "what"), text(a, "reason")]))?;
        let p = self.paper();
        let env = p.story.as_ref().map_or(if p.taken.contains("story") { "ronristory" } else { "story" }, |s| &s.env);
        let block = story::written(one, beats, asides, env);
        if let Some(s) = &p.story {
            self.splice(s.start, s.end, &block);
            return Ok(());
        }
        let clean = mask(&self.t);
        let first = re!(r"\\begin\s*\{document\}").find(&clean, 0).map_or(0, |m| m.end());
        let front = re!(r"\\begin\s*\{abstract\}|\\abstract(?![a-zA-Z])").all(&clean, 0).iter().map(|m| m.start()).find(|x| *x >= first);
        let make = re!(r"\\maketitle(?![a-zA-Z])").find(&clean, 0).map(|m| m.end()).filter(|x| *x >= first);
        self.insert_block(front.or(make).unwrap_or(first), &block);
        Ok(())
    }
    /// Change one sentence, what it is tied to, or the reason beside it. 0 is the one sentence.
    fn story_set(&mut self, n: i64, new: Option<&str>, ties: Option<Vec<String>>, why: Option<&str>) -> Done<()> {
        self.clean(&[new.unwrap_or(""), why.unwrap_or("")])?;
        if n == 0 {
            let old = self.tale()?.one;
            let was = || old.as_ref().map_or(String::new(), |o| re!(r"^\\states\s*\{[^{}]*\}\s*\{([\s\S]*)\}$").sub(strip(&self.part(o.start, o.end)), r"\1"));
            let text = new.map_or_else(was, String::from);
            let ties = ties.or(old.map(|o| o.ties)).unwrap_or_default();
            return self.story_head(&[("one", if strip(&text).is_empty() { String::new() } else { story::said(&ties, &text) })]);
        }
        let b = self.beat(n)?;
        let why = why.unwrap_or(&b.why);
        let why = if why.is_empty() { String::new() } else { format!("[why={{{}}}]", story::safe(why)) };
        let text = new.map_or_else(|| self.part(b.inner.0, b.inner.1), story::safe);
        self.splice(b.start, b.end, &format!("\\beat{why}{{{}}}{{{text}}}", ties.unwrap_or(b.ties).join(", ")));
        Ok(())
    }
    /// A row of the story: behind another, or as the first.
    fn row(&mut self, after: Option<usize>, row: &str) -> Done<()> {
        let s = self.tale()?;
        let i = after.unwrap_or(s.opts.map_or(s.inner.0, |o| o.1 + 1));
        let end = if after.is_some() || self.t.get(i) == Some(&'\n') { "" } else { "\n" };
        self.splice(i, i, &format!("\n  {row}{end}"));
        Ok(())
    }
    /// A new sentence where its statement stands in the text, compared with the others.
    fn story_add(&mut self, ties: &[String], new: &str) -> Done<()> {
        let (p, s) = (self.paper(), self.tale()?);
        let nodes: Vec<&Node> = ties.iter().filter_map(|x| p.nodes.get(story::target(x).1)).collect();
        let text = if new.is_empty() { nodes.first().map_or(String::new(), |n| story::sentence_of(&n.text, false)) } else { new.into() };
        self.clean(&[&text])?;
        let at = nodes.iter().map(|n| n.start).filter(|x| *x >= 0).min().unwrap_or(self.t.len() as isize);
        let place = |b: &Beat| b.ties.iter().map(|x| story::target(x)).filter(|x| !x.0).filter_map(|x| p.nodes.get(x.1)).map(|n| n.start).filter(|x| *x >= 0).min();
        let after = s.beats.iter().rfind(|b| place(b).is_some_and(|x| x <= at)).map(|b| b.end);
        let row = format!("\\beat{{{}}}{{{}}}", ties.join(", "), story::safe(&text));
        match s.beats.first().map(|b| b.start).or(s.asides.first().map(|a| a.start)).filter(|_| after.is_none()) {
            Some(before) => {
                self.splice(before, before, &format!("{row}\n  "));
                Ok(())
            }
            None => self.row(after, &row),
        }
    }
    fn story_drop(&mut self, n: i64) -> Done<()> {
        if n == 0 {
            return self.story_head(&[("one", String::new())]);
        }
        let b = self.beat(n)?;
        self.cut(b.start, b.end);
        Ok(())
    }
    fn story_aside(&mut self, what: &str, reason: &str) -> Done<()> {
        let s = self.tale()?;
        self.clean(&[what, reason])?;
        let row = format!("\\aside{{{what}}}{{{}}}", story::safe(reason));
        if let Some(old) = s.asides.iter().find(|a| a.what.to_lowercase() == what.to_lowercase()) {
            self.splice(old.start, old.end, &row);
            return Ok(());
        }
        self.row(s.asides.last().map(|a| a.end).or(s.beats.last().map(|b| b.end)), &row)
    }
    /// The mark of a person. Without a name it is taken away.
    fn story_agree(&mut self, by: &str, on: &str, seen: &str, held: &str) -> Done<()> {
        let by = fields(by).join(" ");
        self.clean(&[&by])?;
        if by.contains(['{', '}']) {
            return Err("a name has no braces".into());
        }
        let mark = |x: &str| if by.is_empty() { String::new() } else { x.to_string() };
        self.story_head(&[("agreed", by.clone()), ("on", mark(on)), ("seen", mark(seen)), ("held", mark(held))])
    }

    // ---- logic ----
    /// Into the first logic block after the target, or the last one, or a new one right after the target.
    pub fn add_logic(&mut self, line: &str, target: &str) -> Done<()> {
        let p = self.paper();
        let n = p.nodes.get(target);
        let Some(last) = p.logic.last() else {
            let block = format!("\\begin{{logic}}\n  {line}\n\\end{{logic}}");
            match n.filter(|n| n.start >= 0) {
                Some(n) => self.splice(n.end as usize, n.end as usize, &format!("\n\n{block}")),
                None => self.insert_block(self.tail(), &block),
            }
            return Ok(());
        };
        let &(a, b, _) = n.and_then(|n| p.logic.iter().find(|l| l.0 > n.end)).unwrap_or(last);
        let (a, b) = (a as usize, b as usize);
        let body = self.part(a, b);
        let pad = body.split('\n').rfind(|x| !strip(x).is_empty()).filter(|_| body.contains('\n')).map_or("  ", indent);
        self.splice(a, b, &format!("{}\n{pad}{line}\n", rstrip(&body)));
        Ok(())
    }
    fn logic_line(&mut self, no: usize) -> Done<(usize, usize, String)> {
        for &(a, b, first) in &self.paper().logic {
            let all = lines(&self.t[a as usize..b as usize]);
            if first <= no && no < first + all.len() {
                let at = a as usize + all[..no - first].iter().map(|x| len(x) + 1).sum::<usize>();
                let line = all[no - first].clone();
                return Ok((at, at + len(&line), line));
            }
        }
        Err("this line is not in a logic block".into())
    }

    fn add_rule(&mut self, premises: &[String], target: &str, strength: i64, labels: &[String], discharge: &[String]) -> Done<String> {
        let hole = self.paper().rules.iter().find(|r| r.target == target && r.hole && !r.silent).map(|r| r.line);
        let line = rule_line(premises, target, strength, labels, discharge, "");
        match hole.filter(|_| !premises.is_empty()) {
            Some(no) => {
                let (a, b, old) = self.logic_line(no)?;
                self.splice(a, b, &relined(&old, &line));
            }
            None => self.add_logic(&line, target)?,
        }
        Ok(target.into())
    }
    fn set_rule(&mut self, line: usize, premises: Option<Vec<String>>, strength: i64, labels: Option<Vec<String>>, discharge: Option<Vec<String>>, when: Option<&str>) -> Done<()> {
        let (a, b, old) = self.logic_line(line)?;
        let m = arrow_line().mat(&strip_comment(strip(&old))).ok_or("this inference comes from a pattern; edit the line itself")?;
        let lab = labels.unwrap_or_else(|| names(&m.s(4)));
        let mut left = premises.unwrap_or_else(|| left_of(&m));
        left.retain(|x| !lab.contains(x));
        left.extend(lab.iter().cloned());
        let away = discharge.unwrap_or_else(|| names(&m.s(1)));
        let new = rule_line(&left, &m.s(5), if strength == 0 { arrow(&m.s(3)) } else { strength }, &lab, &away, &when.map_or_else(|| m.s(6), String::from));
        self.splice(a, b, &relined(&old, &new));
        Ok(())
    }
    fn delete_line(&mut self, line: usize) -> Done<()> {
        let (a, b, _) = self.logic_line(line)?;
        self.splice(a, b + 1, "");
        Ok(())
    }

    /// unit stats["speed"]: m/s, after the programs and units above the line that needs it.
    fn add_unit(&mut self, value: &str, unit: &str, line: usize) -> Done<()> {
        self.paper().units.read(unit).map_err(|e| e.msg)?;
        let new = format!("unit {value}: {}", unit.replace('%', "\\%"));
        for &(a, b, first) in &self.paper().logic {
            let (a, b) = (a as usize, b as usize);
            let mut all = lines(&self.t[a..b]);
            if !(first <= line && line < first + all.len()) {
                continue;
            }
            let mut at = all.iter().position(|x| !strip_comment(strip(x)).is_empty()).unwrap_or(all.len() - 1);
            let pad = indent(&all[at]).to_string();
            for i in at..at.max(line - first) {
                let core = strip_comment(&all[i]);
                let said = core.strip_prefix(&pad).is_some_and(|x| re!(r"(?:code|unit)\s").mat(x).is_some());
                if said && core.matches('(').count() == core.matches(')').count() {
                    at = i + 1;
                }
            }
            all.insert(at, pad + &new);
            self.splice(a, b, &all.join("\n"));
            return Ok(());
        }
        self.add_logic(&new, "")
    }

    fn apply_pattern(&mut self, name: &str, target: &str, args: &Json, std: bool) -> Done<String> {
        let p = self.paper();
        if std && !p.patterns.has(name) {
            let mut spot = None;
            for &(a, b, no) in &p.logic {
                let all = lines(&self.t[a as usize..b as usize]);
                spot = spot.or(all.iter().position(|x| strip(&strip_comment(x)).starts_with("from std import")).map(|i| no + i));
            }
            if let Some(no) = spot {
                let (a, b, old) = self.logic_line(no)?;
                self.splice(a, b, &relined(&old, &format!("{}, {name}", strip_comment(strip(&old)))));
            } else {
                let line = format!("from std import {name}");
                match p.logic.first() {
                    Some(l) => self.splice(l.0 as usize, l.0 as usize, &format!("\n  {line}")),
                    None => self.add_logic(&line, target)?,
                }
            }
        }
        let given: Vec<String> = if let Json::Obj(xs) = args { xs.iter().filter(|x| !x.1.empty()).map(|(k, v)| format!("{k}={}", v.str().map_or_else(|| v.show(), String::from))).collect() } else { vec![] };
        self.add_logic(&format!("{target} = {name}({})", given.join(", ")), target)?;
        Ok(target.into())
    }

    // ---- abstract ----
    /// Tie the abstract to a statement: wrap an existing sentence, or add one.
    fn state(&mut self, id: &str, text: &str, start: i64, end: i64) -> Done<()> {
        let p = self.paper();
        if start >= 0 {
            let (a, b) = (start as usize, end.max(0) as usize);
            let said = self.part(a, b);
            self.splice(a, b, &format!("\\states{{{id}}}{{{said}}}"));
            return Ok(());
        }
        let own = p.nodes.get(id).map(|n| n.text.clone());
        let said = if text.is_empty() { own.ok_or(format!("internal error: '{id}'"))? } else { text.into() };
        let said = format!("\\states{{{id}}}{{{}.}}", strip(&said).trim_end_matches('.'));
        if let Some((a, b, _)) = p.abstract_ {
            let (a, b) = (a as usize, b as usize);
            let was = self.part(a, b);
            self.splice(a, b, &format!("{}\n{said}\n", rstrip(&was)));
            return Ok(());
        }
        let clean = mask(&self.t);
        let at = re!(r"\\maketitle").find(&clean, 0).or_else(|| re!(r"\\begin\s*\{document\}").find(&clean, 0)).map_or(0, |m| m.end());
        self.splice(at, at, &format!("\n\n\\begin{{abstract}}\n{said}\n\\end{{abstract}}"));
        Ok(())
    }
}
/// The premises of a line with an arrow.
fn left_of(m: &M) -> Vec<String> {
    if m.s(2) == "..." {
        vec![]
    } else {
        names(&m.s(2))
    }
}

// ---- comparing two texts ----
/// A stretch of lines that differs: where it is in the old and in the new text.
pub struct Hunk {
    pub a: (usize, usize),
    pub b: (usize, usize),
    pub old: String,
    pub new: String,
}
/// splitlines(True)
fn split_lines(t: &str) -> Vec<&str> {
    let (mut out, mut at, mut it) = (vec![], 0, t.char_indices().peekable());
    while let Some((i, c)) = it.next() {
        if !matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c'..='\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            continue;
        }
        let mut end = i + c.len_utf8();
        if c == '\r' && it.peek().is_some_and(|x| x.1 == '\n') {
            it.next();
            end += 1;
        }
        out.push(&t[at..end]);
        at = end;
    }
    if at < t.len() {
        out.push(&t[at..]);
    }
    out
}
/// The stretches two lists have in common, as difflib finds them: the longest one first, then what lies on either side.
fn common(a: &[&str], b: &[&str]) -> Vec<(usize, usize, usize)> {
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    b.iter().enumerate().for_each(|(j, x)| places.entry(x).or_default().push(j));
    let at: Vec<&[usize]> = a.iter().map(|x| places.get(x).map_or(&[][..], |v| v)).collect();
    let (mut todo, mut out) = (vec![(0, a.len(), 0, b.len())], vec![]);
    // how long the match that ends at each line of b is; two rows, cleaned after use
    let (mut row, mut next) = (vec![0usize; b.len() + 1], vec![0usize; b.len() + 1]);
    while let Some((a0, a1, b0, b1)) = todo.pop() {
        let (mut i0, mut j0, mut size) = (a0, b0, 0);
        let within = |i: usize| {
            let v = at[i];
            &v[v.partition_point(|&j| j < b0)..v.partition_point(|&j| j < b1)]
        };
        for i in a0..a1 {
            for &j in within(i) {
                let k = if j > b0 { row[j] } else { 0 } + 1;
                next[j + 1] = k;
                if k > size {
                    (i0, j0, size) = (i + 1 - k, j + 1 - k, k);
                }
            }
            if i > a0 {
                within(i - 1).iter().for_each(|&j| row[j + 1] = 0);
            }
            std::mem::swap(&mut row, &mut next);
        }
        if a1 > a0 {
            within(a1 - 1).iter().for_each(|&j| row[j + 1] = 0);
        }
        if size > 0 {
            out.push((i0, j0, size));
            todo.push((a0, i0, b0, j0));
            todo.push((i0 + size, a1, j0 + size, b1));
        }
    }
    out.sort();
    out
}
pub fn hunks(old: &str, new: &str) -> Vec<Hunk> {
    let (a, b) = (split_lines(old), split_lines(new));
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    for (x, y, n) in common(&a, &b).into_iter().chain([(a.len(), b.len(), 0)]) {
        if i < x || j < y {
            out.push(Hunk { a: (i, x), b: (j, y), old: a[i..x].concat(), new: b[j..y].concat() });
        }
        (i, j) = (x + n, y + n);
    }
    out
}
pub fn merge(old: &str, new: &str, picks: &[i64]) -> String {
    let (a, mut out, mut at) = (split_lines(old), String::new(), 0);
    for (i, h) in hunks(old, new).iter().enumerate() {
        out += &a[at..h.a.0].concat();
        out += if picks.contains(&(i as i64)) { &h.new } else { &h.old };
        at = h.a.1;
    }
    out + &a[at..].concat()
}
