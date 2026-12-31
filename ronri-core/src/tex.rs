//! Reading a LaTeX paper as a program.
//!
//! The .tex file is the only source. Every object keeps its exact span in the file, so the argument map
//! and the paper are two views of the same text:
//!
//!     \begin{claim}[options]{C1} ... \end{claim}      a statement
//!     \label{fig:x} in a figure, table or equation   an object that can stand in logic
//!     \label{thm:x} in a theorem, lemma, definition  a claim or a given
//!     \begin{logic} fig:x ->[A1] C1 \end{logic}       the inferences
use crate::define::split;
use crate::id;
use crate::map::Map;
use crate::model::*;
use crate::parser::{id, Reader, ATTRS, GROUNDS};
use crate::parts;
use crate::re;
use crate::re::Re;
use crate::table::grid;
use crate::text::*;
use std::collections::HashMap;

/// The environments of ronri; each also exists as ronri…, a name that no class or preamble has taken.
pub const OURS: &[(&str, &str)] = &[
    ("question", "question"),
    ("given", "given"),
    ("assumption", "assume"),
    ("evidence", "evidence"),
    ("claim", "claim"),
    ("hypothesis", "hypothesis"),
    ("rebuttal", "rebuttal"),
    ("conclusion", "conclusion"),
];
pub fn ours(env: &str) -> Option<&'static str> {
    let e = env.strip_prefix("ronri").unwrap_or(env);
    OURS.iter().find(|x| x.0 == e).map(|x| x.1)
}
/// The environment for a kind of statement.
pub fn env_of(kind: &str) -> Option<&'static str> {
    OURS.iter().find(|x| x.1 == kind).map(|x| x.0)
}
fn float(env: &str) -> Option<&'static str> {
    Some(match env {
        "figure" | "wrapfigure" | "sidewaysfigure" | "subfigure" => "figure",
        "table" | "wraptable" | "sidewaystable" | "subtable" | "longtable" => "table",
        _ => return None,
    })
}
fn equation(env: &str) -> bool {
    matches!(env, "equation" | "align" | "gather" | "multline" | "eqnarray" | "alignat" | "flalign")
}
const THEOREMS: &[(&str, &str)] = &[
    ("theorem", "claim"),
    ("lemma", "claim"),
    ("proposition", "claim"),
    ("corollary", "claim"),
    ("claim", "claim"),
    ("conjecture", "claim"),
    ("fact", "given"),
    ("definition", "given"),
    ("axiom", "given"),
    ("assumption", "assume"),
    ("hypothesis", "hypothesis"),
    ("postulate", "assume"),
];
fn theorem(word: &str) -> Option<&'static str> {
    THEOREMS.iter().find(|x| x.0 == word).map(|x| x.1)
}
const LEVELS: &[&str] = &["chapter", "section", "subsection", "subsubsection", "paragraph"];

pub fn refs() -> &'static Re {
    re!(r"\\(?:[cC]|auto|name|eq|page|sub|v|V)?ref\*?\s*\{([^}]*)\}")
}
pub fn sentence() -> &'static Re {
    re!(r#"(?<=[.!?])(?<![A-Z]\.)(?<!\be\.g\.)(?<!\bi\.e\.)(?<!\bFig\.)(?<!\bEq\.)(?<!\bal\.)(?<!\bvs\.)(?<!\bcf\.)(?<!\bSec\.)(?<!\bNo\.)[}"')\]]*\s+(?=[A-Z0-9\\$"(])|(?<=[。！？])[}」』）]*\s*"#)
}

/// What git leaves of a merge it could not make.
pub fn conflict() -> &'static Re {
    re!(r"^<{7}(?: (.*))?\n([\s\S]*?)(?:^\|{7}[^\n]*\n[\s\S]*?)?^={7}\n([\s\S]*?)^>{7}(?: (.*))?(?:\n|\Z)", "m")
}

/// A class or a preamble may have a story of its own, which is a part of the text.
pub fn ours_story(text: &[char], env: &str, inner: &[char]) -> bool {
    env != "story"
        || (inner.iter().all(|c| is_space(*c)) || re!(r"\\(?:beat|aside)(?![a-zA-Z])|\A\s*\[\s*(?:one|agreed)\s*=").find(inner, 0).is_some())
            && re!(r"\\(?:(?:sp)?newtheorem|declaretheorem|newenvironment|NewDocumentEnvironment)\*?\s*(?:\[[^\]]*\])?\s*\{story\}").find(text, 0).is_none()
}

/// The masked text with the sentences of the story in it.
pub fn opened(p: &Paper) -> Vec<char> {
    let t = ch(&p.text);
    let mut m = mask(&t);
    for b in p.story.iter().flat_map(|s| s.all()) {
        m[b.inner.0..b.inner.1].copy_from_slice(&mask(&t[b.inner.0..b.inner.1]));
    }
    m
}

/// The same length, with comments, verbatim material and logic blanked out.
pub fn mask(text: &[char]) -> Vec<char> {
    fn hide(text: &[char], from: usize, to: usize, out: &mut [char]) {
        let skip = re!(r"\\begin\{(verbatim\*?|Verbatim|lstlisting|minted|comment|logic|ronristory|story)\}([\s\S]*?)\\end\{\1\}|\\verb\*?([^\sa-zA-Z*])[^\n]*?\3|\\[\s\S]|%[^\n]*");
        let part = &text[from..to];
        for m in skip.all(part, 0) {
            let blank = if m.has(1) {
                let (a, b) = m.span(2).unwrap();
                if m.s(1) == "story" && !ours_story(text, "story", &part[a..b]) {
                    hide(text, from + a, from + b, out);
                    continue;
                }
                Some((a, b))
            } else if m.has(3) || part[m.start()] == '%' {
                m.span(0)
            } else {
                None
            };
            if let Some((a, b)) = blank {
                out[from + a..from + b].iter_mut().filter(|c| **c != '\n').for_each(|c| *c = ' ');
            }
        }
    }
    let mut out = text.to_vec();
    hide(text, 0, text.len(), &mut out);
    out
}

/// The file that \includegraphics{name} will find.
pub fn image(base: &str, clean: &[char], name: &str, disk: &dyn parts::Disk) -> Option<String> {
    let more = re!(r"\\graphicspath\s*\{((?:\s*\{[^{}]*\})+)\s*\}").find(clean, 0).map_or(String::new(), |m| m.s(1));
    let mut folders = vec![String::new()];
    folders.extend(re!(r"\{([^{}]*)\}").all(&ch(&more), 0).iter().map(|m| m.s(1)));
    folders.iter().find_map(|f| ["", ".pdf", ".png", ".jpg", ".jpeg", ".eps"].iter().map(|ext| joined(&joined(base, f), &format!("{name}{ext}"))).find(|x| disk.is_file(x)))
}

/// Position after the bracket that closes the one at i.
pub fn group(t: &[char], i: usize, open: char, shut: char) -> Option<usize> {
    let (mut depth, mut k) = (0, i);
    while k < t.len() {
        let c = t[k];
        if c == '\\' {
            k += 2;
            continue;
        }
        if open == '[' && c == '{' {
            k = group(t, k, '{', '}')?;
            continue;
        }
        depth += (c == open) as i32 - (c == shut) as i32;
        k += 1;
        if depth == 0 {
            return Some(k);
        }
    }
    None
}

/// Readable text: commands gone, their content and the mathematics kept.
pub fn plain(t: &str) -> String {
    let mut t = t.to_string();
    if t.contains('\\') {
        t = re!(r"\\(?:label|cite\w*|index|vspace|hspace|footnote|includegraphics)\*?(?:\[[^\]]*\])*\s*\{[^{}]*\}").sub(&t, "");
        t = refs().sub(&t, r"\1");
        t = re!(r"\\(?:begin|end)\s*\{hidden\}(?:\[[^\]]*\])?|\\hide\s*(?:\[[^\]]*\])?(?=\s*\{)").sub(&t, " ");
        for _ in 0..4 {
            let before = t.clone();
            t = re!(r"\\(?:states|val)\s*\{[^{}]*\}\s*\{((?:[^{}]|\{[^{}]*\})*)\}").sub(&t, r"\1");
            t = re!(r"\\(?:emph|text\w*|uline|underline|mbox)\s*\{([^{}]*)\}").sub(&t, r"\1");
            if t == before {
                break;
            }
        }
    }
    let c = ch(&t);
    let prose = |x: &[char]| {
        let x = re!(r"\\([%&#_$])").sub(&st(x), r"\1").replace('~', " ").replace("``", "“").replace("''", "”").replace("---", "—").replace("--", "–");
        re!(r"\\[a-zA-Z]+\*?|\\\\|[{}]").sub(&x, " ")
    };
    let (mut out, mut k) = (String::new(), 0);
    for m in re!(r"(\$[^$]*\$)").all(&c, 0) {
        out += &prose(&c[k..m.start()]);
        out += &m.s(0);
        k = m.end();
    }
    out += &prose(&c[k..]);
    strip(&re!(r"\s+([.,;:])").sub(&fields(&out).join(" "), r"\1")).into()
}

fn first(t: &str) -> String {
    let t = ch(strip(t));
    let end = sentence().find(&t, 0).map_or(t.len(), |m| m.start());
    strip(strip(&st(&t[..end])).trim_end_matches(['.', '。'])).into()
}

/// key=value pairs, split at the commas outside braces.
pub fn options(t: &str) -> Vec<(String, String)> {
    let (mut out, mut depth, mut cur) = (vec![], 0, String::new());
    for c in t.chars().chain([',']) {
        depth += matches!(c, '{' | '[') as i32 - matches!(c, '}' | ']') as i32;
        if c != ',' || depth != 0 {
            cur.push(c);
            continue;
        }
        if !strip(&cur).is_empty() {
            let (key, _, val) = partition(&cur, "=");
            let val = strip(val);
            let bare = val.strip_prefix('{').and_then(|v| v.strip_suffix('}')).unwrap_or(if val == "{" { "" } else { val });
            out.push((strip(key).to_string(), bare.to_string()));
        }
        cur.clear();
    }
    out
}

type Span = (isize, isize);
const NONE: Span = (-1, -1);

/// An environment that is being read.
#[derive(Clone, Default)]
struct Env {
    env: String,
    base: String,
    start: usize,
    body: usize,
    id: String,
    section: Option<usize>,
    labels: Vec<(String, usize)>,
    opts: Option<Span>,
    kind: String,
    declared: Option<i64>,
    say: String,
    title: String,
    inner_end: usize,
    end: usize,
}

pub struct TexReader<'d> {
    pub r: Reader<'d>,
    pub t: Vec<char>,
    pub m: Vec<char>,
    lines: Vec<usize>,
    pub head: usize,
    pub stop: usize,
    theorem: HashMap<String, (&'static str, String)>,
}

impl<'d> TexReader<'d> {
    pub fn new(r: Reader<'d>) -> TexReader<'d> {
        let t = ch(&r.p.text);
        let m = mask(&t);
        let lines = [0].into_iter().chain(t.iter().enumerate().filter(|x| *x.1 == '\n').map(|x| x.0 + 1)).collect();
        TexReader { r, t, m, lines, head: 0, stop: 0, theorem: HashMap::new() }
    }

    pub fn read(mut self) -> Paper {
        let begin = re!(r"\\begin\s*\{document\}").find(&self.m, 0).map(|m| (m.start(), m.end()));
        let stop = re!(r"\\end\s*\{document\}").all(&self.m, 0).last().map(|m| m.start()); // an earlier one is behind a condition
        self.head = begin.map_or(0, |b| b.1);
        self.stop = stop.unwrap_or(self.t.len());
        let head = self.m[..self.head].to_vec();
        self.theorem = THEOREMS.iter().map(|x| (x.0.to_string(), (x.1, x.0.to_string()))).collect();
        for x in re!(r"\\(?:newtheorem|declaretheorem)\*?\s*(?:\[[^\]]*\])?\s*\{(\w+)\}\s*(?:\[\w+\])?\s*(?:\{([^}]*)\})?").all(&head, 0) {
            let said = x.opt(2).filter(|s| !s.is_empty()).unwrap_or_else(|| x.s(1));
            let word = strip(&said).to_lowercase();
            if let Some(kind) = theorem(&word) {
                self.theorem.insert(x.s(1), (kind, word));
            }
        }
        let own = re!(r"\\(?:(?:sp)?newtheorem|declaretheorem|newenvironment|newproof|newdefinition|NewDocumentEnvironment)\*?\s*(?:\[[^\]]*\])?\s*\{(\w+)\}");
        self.r.p.taken = own.all(&head, 0).iter().map(|x| x.s(1)).collect();
        if let Some((start, _)) = begin {
            let loads = re!(r"\\(?:usepackage|RequirePackage)\s*(?:\[[^\]]*\])?\s*\{[^}]*\bronri\b");
            let uses = re!(r"\\begin\s*\{(?:logic|question|evidence|rebuttal|conclusion)\}|\\states\s*\{");
            if loads.find(&head, 0).is_none() && uses.find(&self.m, 0).is_some() {
                self.r.error("latex", "the preamble does not load ronri", self.at(start), &["add  \\usepackage{ronri}"]);
            }
        }
        // what git leaves of a merge it could not make
        for x in conflict().all(&self.t, 0) {
            let side = |k: usize, or: &str| x.opt(k).filter(|s| !s.is_empty()).unwrap_or(or.into());
            let msg = format!("two versions of this passage were left by git: {} and {}", side(1, "one side"), side(4, "the other"));
            self.r.error("conflict", msg, self.at(x.start()), &["keep one of them, or write a third, and take the marks away"]);
        }
        if let Err((msg, line)) = parts::split(&self.r.p.text) {
            self.r.error("parts", msg, line, &["undo the change, or restore the two lines that mark this file"]);
        }
        self.scan();
        crate::story::read(&mut self);
        self.logic_blocks();
        self.r.resolve();
        self.r.p.nodes.sort_by_key(|n| (n.start < 0, n.start));
        self.r.p
    }

    pub fn at(&self, i: usize) -> usize {
        self.lines.partition_point(|&x| x <= i)
    }
    fn cut(t: &[char], (a, b): Span) -> String {
        if a < 0 || b < a {
            String::new()
        } else {
            st(&t[a as usize..b as usize])
        }
    }

    /// Span of the content of the bracket group that starts at or right after i.
    pub fn arg(&self, i: usize, open: char, shut: char) -> Option<Span> {
        let i = i + self.m[i.min(self.m.len())..].iter().take_while(|c| matches!(c, ' ' | '\t' | '\n')).count();
        if self.m.get(i) != Some(&open) {
            return None;
        }
        group(&self.m, i, open, shut).map(|k| (i as isize + 1, k as isize - 1))
    }
    fn braces(&self, i: usize) -> Option<Span> {
        self.arg(i, '{', '}')
    }
    /// An optional argument in [ ] and the one in { } that follows it.
    fn both(&self, i: usize) -> (Option<Span>, Option<Span>) {
        let opts = self.arg(i, '[', ']');
        (opts, self.braces(opts.map_or(i, |o| o.1 as usize + 1)))
    }

    // ---- structure ----
    /// \states at i, whose arguments begin at k.
    fn state(&mut self, i: usize, k: usize, section: Option<usize>, abstract_: bool) {
        let line = self.at(i);
        let a = self.braces(k);
        let (Some(a), Some(b)) = (a, a.and_then(|a| self.braces(a.1 as usize + 1))) else {
            return self.r.error("latex", "\\states takes two arguments: \\states{C1}{text}", line, &[]);
        };
        let (id, text) = (strip(&Self::cut(&self.t, a)).to_string(), plain(&Self::cut(&self.m, b)));
        self.r.p.states.push(State { id, text, line, start: i as isize, end: b.1 + 1, section, abstract_, hidden: false, title: false });
    }

    /// \val at i, whose arguments begin at k.
    pub fn value(&mut self, i: usize, k: usize) {
        let line = self.at(i);
        let a = self.braces(k);
        let (Some(a), Some(b)) = (a, a.and_then(|a| self.braces(a.1 as usize + 1))) else {
            return self.r.error("latex", "\\val takes two arguments: \\val{expression}{number}", line, &[]);
        };
        let (expr, text) = (strip(&Self::cut(&self.t, a)).to_string(), strip(&Self::cut(&self.t, b)).to_string());
        let source = re!(r"cite\s*=(?!=)\s*(.*)", "s").full(&expr).map(|m| strip(&m.s(1)).to_string());
        let to = if source.is_some() || expr.is_empty() { &mut self.r.p.free } else { &mut self.r.p.values };
        to.push(Value { line, expr: source.unwrap_or(expr), text, start: b.0, end: b.1 });
    }

    fn scan(&mut self) {
        let step = re!(concat!(
            r"\\(begin|end)\s*\{([^{}]*)\}|\\(chapter|section|subsection|subsubsection|paragraph)(\*?)(?![a-zA-Z])|\\(label|states|val|title|abstract)\s*(?=\{)|\\(appendix)\b",
            r"|\\(input|include|subfile|(?:sub)?import)(?![a-zA-Z@])(?:\s*\{([^}]*)\}|[ \t]+([\w./\-]+))|\\(hide)(?![a-zA-Z])\s*(?=[\[{])"
        ));
        let roles = [
            ("introduction", re!(r"introduction|motivation|序論|はじめに|緒言", "i")),
            ("related", re!(r"related|previous work|background|先行研究|背景", "i")),
            ("methods", re!(r"method|material|approach|procedure|experimental (?:setup|design)|方法|手法", "i")),
            ("results", re!(r"result|experiment|evaluation|finding|結果|実験", "i")),
            ("discussion", re!(r"discussion|limitation|考察|議論", "i")),
            ("conclusion", re!(r"conclusion|concluding|summary|結論|まとめ|おわりに", "i")),
        ];
        let mut stack: Vec<Env> = vec![];
        let mut labels: Map<(usize, usize)> = Map::new(); // line and position
        let (mut counters, mut appendix, mut included, mut top) = ([0usize; 5], false, false, "");
        self.r.p.full = re!(r"\\usepackage\s*\[([^\]]*)\]\s*\{ronri\}").all(&self.m[..self.head], 0).iter().any(|x| split(&x.s(1)).iter().any(|o| o == "full"));
        let mut whole = NONE;
        if let Some(end) = re!(r"\\title\s*(?:\[[^\]]*\])?\s*(?=\{)").find(&self.m, 0).map(|m| m.end()) {
            let s = self.braces(end).unwrap_or(NONE);
            self.r.p.meta.set("title", plain(&Self::cut(&self.m, s)));
            self.r.p.meta.set("title_span", format!("{},{}", s.0, s.1));
            whole = s;
            if s.0 < self.head as isize {
                // usually it stands in the preamble, where nothing else is read
                let inner = Self::cut(&self.m, s).chars().collect::<Vec<_>>();
                for x in re!(r"\\states\s*(?=\{)").all(&inner, 0) {
                    let at = s.0.max(0) as usize;
                    self.state(at + x.start(), at + x.end(), None, false);
                }
            }
        }
        if let Some(b) = re!(r"\\(?:bibliography|addbibresource)\s*\{([^}]*)\}").find(&self.m, 0).map(|m| m.s(1)) {
            self.r.p.meta.set("bibliography", b);
        }
        let m = self.m.clone();
        let upto = &m[..self.stop.max(self.head)];
        let upto = if self.stop < self.head { &m[..0] } else { upto };
        let steps = if upto.is_empty() { vec![] } else { step.all(upto, self.head) };
        for x in steps {
            let (i, line, here) = (x.start(), self.at(x.start()), self.r.p.outline.len().checked_sub(1));
            if x.has(1) {
                let env = strip(&x.s(2)).to_string();
                if x.s(1) == "begin" {
                    let mut e = Env { base: env.trim_end_matches('*').into(), env, start: i, body: x.end(), section: here, ..Env::default() };
                    self.open(&mut e);
                    stack.push(e);
                    continue;
                }
                let Some(k) = stack.iter().rposition(|e| e.env == env) else {
                    self.r.error("latex", format!("\\end{{{env}}} has no \\begin"), line, &[]);
                    continue;
                };
                for lost in &stack[k + 1..] {
                    self.r.error("latex", format!("\\begin{{{}}} is not closed before \\end{{{env}}}", lost.env), self.at(lost.start), &[]);
                }
                stack.truncate(k + 1);
                let mut e = stack.pop().unwrap();
                (e.inner_end, e.end) = (i, x.end());
                self.close(e);
            } else if x.has(3) {
                let Some((a, b)) = self.both(x.end()).1 else { continue };
                let level = LEVELS.iter().position(|l| *l == x.s(3)).unwrap();
                let star = !x.s(4).is_empty();
                if !star && level < 4 {
                    counters[level] += 1;
                    counters[level + 1..].fill(0);
                }
                let mut num: Vec<String> = counters.iter().take(level + 1).skip((counters[0] == 0) as usize).map(|c| c.to_string()).collect();
                if appendix {
                    if let Some(n) = num.first_mut() {
                        if let Some(l) = n.parse::<u8>().ok().filter(|k| (1..27).contains(k)) {
                            *n = ((64 + l) as char).to_string();
                        }
                    }
                }
                let title = plain(&Self::cut(&m, (a, b)));
                let role = roles.iter().find(|r| r.1.is(&title)).map_or("", |r| r.0);
                if level <= 1 {
                    top = if appendix { "" } else { role };
                }
                let after = &m[(b as usize + 1).min(m.len())..(b as usize + 200).min(m.len())];
                let label = re!(r"\s*\\label\s*\{([^}]*)\}").at(after, 0).map_or(String::new(), |l| l.s(1));
                let number = if star || level > 3 { String::new() } else { num.join(".") };
                self.r.p.outline.push(Section { level, title, line, start: i as isize, role: if role.is_empty() { top } else { role }.into(), label, number });
            } else if x.has(5) {
                let what = x.s(5);
                let one = self.braces(x.end());
                match what.as_str() {
                    "label" => {
                        let name = strip(&Self::cut(&self.t, one.unwrap_or(NONE))).to_string();
                        if let Some((l, _)) = labels.get(&name) {
                            self.r.error("duplicate", format!("the label {name} is already used on line {l}"), line, &[]);
                        }
                        labels.keep(&name, (line, i));
                        if let Some(e) = stack.iter_mut().rev().find(|e| !e.kind.is_empty() || equation(&e.base)) {
                            if e.labels.is_empty() || equation(&e.base) {
                                e.labels.push((name, i));
                            }
                        }
                    }
                    "states" => self.state(i, x.end(), here, stack.iter().any(|e| e.env == "abstract")),
                    "val" => self.value(i, x.end()),
                    "abstract" => {
                        let (a, b) = one.unwrap_or(NONE);
                        self.r.p.abstract_ = Some((a, b, line));
                    }
                    _ => {}
                }
            } else if x.has(6) {
                (appendix, counters) = (true, [0; 5]);
            } else if x.has(10) {
                let (opts, body) = self.both(x.end());
                let Some(inner) = body else {
                    self.r.error("latex", "\\hide takes an argument: \\hide{text}", line, &[]);
                    continue;
                };
                self.r.p.hides.push(Hidden { start: i as isize, end: inner.1 + 1, say: opts.map_or(String::new(), |o| plain(&Self::cut(&m, o))), inner, how: "word" });
            } else if x.has(7) {
                let name = x.opt(8).filter(|s| !s.is_empty()).unwrap_or_else(|| x.s(9));
                included |= self.unopened(&x.s(7), &name, i);
            }
        }
        for lost in &stack {
            self.r.error("latex", format!("\\begin{{{}}} is never closed", lost.env), self.at(lost.start), &[]);
        }
        let hides = self.r.p.hides.clone();
        let veil = |i: isize| hides.iter().any(|h| h.start <= i && i < h.end);
        let title = whole;
        let whole = self.r.p.abstract_;
        for s in &mut self.r.p.states {
            s.hidden = veil(s.start);
            s.title = title.0 <= s.start && s.start < title.1;
            s.abstract_ |= whole.is_some_and(|a| a.0 <= s.start && s.start < a.1);
        }
        for n in self.r.p.nodes.values_mut() {
            let around: Vec<&Hidden> = hides.iter().filter(|h| h.start <= n.start && n.end <= h.end).collect();
            if !around.is_empty() {
                let own = |h: &&Hidden| h.how == "option" && h.start == n.start || h.how == "block" && strip(&Self::cut(&self.t, h.inner)) == Self::cut(&self.t, (n.start, n.end));
                n.hidden = if around.iter().any(own) { "self" } else { "inside" }.into();
            }
        }
        if let Some((a, b, _)) = whole {
            if a >= 0 {
                self.sentences(a as usize, b as usize);
            }
        }
        if included || upto.is_empty() {
            return;
        }
        for x in refs().all(upto, self.head) {
            let line = self.at(x.start());
            for name in split(&x.s(1)) {
                match labels.get(&name) {
                    None => self.r.error("undefined", format!("there is no \\label{{{name}}} to refer to"), line, &[&suggest(&name, labels.keys())]),
                    Some((_, spot)) if veil(*spot as isize) && !veil(x.start() as isize) => self.r.p.lost.push((line, name)),
                    _ => {}
                }
            }
        }
    }

    /// An \input whose text is not here. Is anything missing because of it?
    fn unopened(&mut self, how: &str, name: &str, i: usize) -> bool {
        let line = self.at(i);
        let end = self.lines.get(line).map_or(self.t.len(), |x| x - 1);
        if st(&self.t[self.lines[line - 1]..end]).contains(parts::BEGIN) {
            return false;
        }
        let why = if how == "input" || how == "include" {
            parts::trouble(&self.r.path, &self.r.p.text, &self.m, i, self.r.disk).1
        } else {
            format!("\\{how} is not supported; use \\input")
        };
        if why == "missing" {
            self.r.warn("input", format!("there is no file {name} next to the paper"), line, &[]);
        } else if !why.is_empty() && why != "other" {
            self.r.warn("input", format!("\\{how}{{{name}}} is typeset but not checked"), line, &[&why]);
        }
        !why.is_empty()
    }

    /// What is this environment, and does it carry its own name?
    fn open(&mut self, e: &mut Env) {
        let k = e.body;
        if e.env == "hidden" {
            if let Some(o) = self.arg(k, '[', ']').filter(|_| self.m.get(k) == Some(&'[')) {
                e.say = plain(&Self::cut(&self.m, o));
                e.body = o.1 as usize + 1;
            }
            return;
        }
        if let Some(kind) = ours(&e.env).filter(|_| !self.r.p.taken.contains(&e.env)) {
            let (opts, name) = self.both(k);
            if let Some(a) = name {
                (e.kind, e.id, e.opts, e.body) = (kind.into(), strip(&Self::cut(&self.t, a)).into(), opts, a.1 as usize + 1);
                return;
            }
            if theorem(&e.env).is_none() || e.env == "claim" {
                let letter: String = e.env.chars().take(1).flat_map(char::to_uppercase).collect();
                self.r.error("latex", format!("\\begin{{{0}}} needs a name: \\begin{{{0}}}{{{letter}1}}", e.env), self.at(e.start), &[]);
                return;
            }
        }
        if let Some(kind) = float(&e.base) {
            e.kind = kind.into();
        } else if let Some((kind, word)) = self.theorem.get(&e.env) {
            e.kind = kind.to_string();
            e.declared = (*kind == "claim").then_some(if word == "conjecture" { 1 } else { 3 });
            if let Some(o) = self.arg(k, '[', ']') {
                (e.title, e.body) = (Self::cut(&self.m, o), o.1 as usize + 1);
            }
        }
    }

    fn close(&mut self, e: Env) {
        let (a, b) = (e.body, e.inner_end.max(e.body));
        let inner = (e.body as isize, e.inner_end as isize);
        if e.env == "hidden" {
            self.r.p.hides.push(Hidden { start: e.start as isize, end: e.end as isize, say: e.say, inner, how: "block" });
            return;
        }
        if e.env == "abstract" {
            self.r.p.abstract_ = Some((inner.0, inner.1, self.at(e.start)));
            return;
        }
        let (raw, clean) = (st(&self.t[a..b]), self.m[a..b].to_vec());
        if equation(&e.base) {
            let mut rows = vec![0];
            if e.base != "equation" && e.base != "multline" {
                rows.extend(re!(r"\\\\").all(&clean, 0).iter().map(|x| x.end()));
            }
            rows.push(clean.len());
            for (name, i) in &e.labels {
                let last = rows.len() - 2;
                let k = (0..last).find(|&k| rows[k] + a <= *i && *i < rows[k + 1] + a).unwrap_or(last);
                let row = re!(r"\\label\s*\{[^}]*\}|\\(?:nonumber|notag)|\\\\$|(?<!\\)&").sub(&st(&clean[rows[k]..rows[k + 1]]), "");
                let text = format!("${}$", fields(&row).join(" ").trim_end_matches(['.', ',', ';', ' ']));
                self.add(&e, name, "equation", text, &raw);
            }
            return;
        }
        let name = if e.id.is_empty() { e.labels.first().map_or(String::new(), |l| l.0.clone()) } else { e.id.clone() };
        if e.kind.is_empty() || name.is_empty() {
            return;
        }
        let mut body = raw;
        let text = if float(&e.base).is_some() {
            let cap = re!(r"\\caption\*?\s*").find(&clean, 0).and_then(|c| self.both(a + c.end()).1);
            body = cap.map_or(String::new(), |c| Self::cut(&self.t, c));
            cap.map_or(name.clone(), |c| first(&plain(&Self::cut(&self.m, c))))
        } else {
            let text = first(&plain(&st(&clean)));
            if e.title.is_empty() {
                text
            } else {
                format!("{}: {text}", plain(&e.title))
            }
        };
        if !self.add(&e, &name, &e.kind, text, &body) {
            return;
        }
        let line = self.at(e.start);
        self.node(&name).strength = e.declared;
        if let Some(x) = re!(r"\\includegraphics\*?\s*(?:\[[^\]]*\])?\s*\{([^}]*)\}").find(&clean, 0) {
            let file = strip(&x.s(1)).to_string();
            self.node(&name).attrs.set("image", vec![file.clone()]);
            if !self.image(&file) {
                self.r.error("missing-file", format!("there is no image file {file}"), self.at(a + x.start()), &[]);
            }
        }
        if e.kind == "table" {
            self.r.p.tables.set(&name, grid(&clean));
        }
        if let Some(o) = e.opts {
            self.read_options(&name, &Self::cut(&self.t, o));
        }
        if self.node(&name).text.is_empty() {
            self.r.error("latex", format!("{name} is empty"), line, &[]);
        }
    }
    fn node(&mut self, name: &str) -> &mut Node {
        self.r.p.nodes.get_mut(name).unwrap()
    }

    /// Is there a file that \includegraphics{name} will find?
    fn image(&self, name: &str) -> bool {
        image(&folder(&self.r.path), &self.m, name, self.r.disk).is_some() || name.starts_with("example-image")
    }

    fn add(&mut self, e: &Env, name: &str, kind: &str, text: String, raw: &str) -> bool {
        let line = self.at(e.start);
        if id().full(name).is_none() {
            self.r.warn("syntax", format!("\"{name}\" cannot be used in logic"), line, &["names consist of letters, digits, _ : . and -, and start with a letter"]);
            return false;
        }
        if let Some(n) = self.r.p.nodes.get(name) {
            if !e.id.is_empty() {
                let msg = format!("{name} is already defined on line {}", n.line);
                self.r.error("duplicate", msg, line, &[]);
            }
            return false;
        }
        let t = ch(raw);
        let mut found: Vec<String> = refs().all(&t, 0).iter().flat_map(|m| split(&m.s(1))).collect();
        found.extend(re!(r"\\states\s*\{([^}]+)\}").all(&t, 0).iter().map(|m| m.s(1)));
        for m in re!(r"\\val\s*\{([^}]*)\}").all(&t, 0) {
            found.extend(re!(concat!("(", id!(), r")\s*\[")).all(&ch(&m.s(1)), 0).iter().map(|x| x.s(1)));
        }
        let mentions = once(found).into_iter().filter(|x| x != name).collect();
        let node = Node {
            id: name.into(),
            kind: kind.into(),
            text,
            line,
            body: strip(raw).into(),
            section: e.section,
            env: e.env.clone(),
            start: e.start as isize,
            end: e.end as isize,
            inner: (e.body as isize, e.inner_end as isize),
            mentions,
            ..Node::default()
        };
        self.r.p.nodes.set(name, node);
        true
    }

    fn read_options(&mut self, name: &str, text: &str) {
        for (key, val) in options(text) {
            let no = matches!(val.to_lowercase().as_str(), "no" | "false");
            let n = self.r.p.nodes.get_mut(name).unwrap();
            let line = n.line;
            match key.as_str() {
                "strength" => {
                    n.strength = strength_word(&val);
                    if n.strength.is_none() {
                        self.r.error("syntax", format!("there is no strength \"{val}\""), line, &["use strict, empirical or conjecture"]);
                    }
                }
                "short" => {
                    let said = plain(&val);
                    if !said.is_empty() {
                        n.text = said;
                    }
                    n.attrs.set("short", vec![val]);
                }
                "concede" if no => {}
                "concede" => n.attrs.set("concede", vec!["yes".into()]),
                "hide" if no => {}
                "hide" => {
                    let h = Hidden { start: n.start, end: n.end, say: plain(&val), inner: n.inner, how: "option" };
                    n.attrs.set("hide", vec![val]);
                    self.r.p.hides.push(h);
                }
                k if GROUNDS.contains(&k) && k != "cite" => Reader::grounds(n, k, &val),
                k if ATTRS.contains(&k) => n.attrs.set(k, split(&val)),
                _ => {
                    let msg = format!("{} has no option \"{key}\"", n.env);
                    let hint = suggest(&key, ATTRS.iter().chain(GROUNDS).chain(&["strength", "short", "hide"]));
                    self.r.error("syntax", msg, line, &[&hint]);
                }
            }
        }
    }

    fn sentences(&mut self, a: usize, b: usize) {
        let mut cuts = vec![a];
        cuts.extend(sentence().all(&self.m[a..b], 0).iter().map(|x| a + x.end()));
        cuts.push(b);
        for w in cuts.windows(2) {
            let (i, j) = (w[0], w[1]);
            let part = &self.m[i..j];
            let text = plain(&st(part));
            if !text.contains(is_word) || self.r.p.states.iter().any(|s| s.start < j as isize && s.end > i as isize) {
                continue;
            }
            let k = i + part.iter().take_while(|c| is_space(**c)).count();
            let end = j - part.iter().rev().take_while(|c| is_space(**c)).count();
            let said = if len(&text) < 80 { text } else { cut(&text, 0, 79) + "…" };
            self.r.p.loose.push((self.at(k), said, k as isize, end as isize));
        }
    }

    // ---- logic ----
    fn logic_blocks(&mut self) {
        let mut lines = vec![];
        let close = ch("\\end{logic}");
        for x in re!(r"\\begin\{logic\}").all(&self.m[..self.stop], 0) {
            let Some(end) = self.m[x.end()..].windows(close.len()).position(|w| w == close).map(|k| x.end() + k) else { continue };
            if x.start() < self.head {
                continue;
            }
            let no = self.at(x.end());
            self.r.p.logic.push((x.end() as isize, end as isize, no));
            lines.extend(st(&self.t[x.end()..end]).split('\n').enumerate().map(|(k, y)| (no + k, y.to_string())));
        }
        let own: Vec<String> = OURS.iter().map(|x| x.0.to_string()).chain(OURS.iter().map(|x| format!("ronri{}", x.0))).collect();
        self.r.logic(&lines, &own.iter().map(|x| x.as_str()).collect::<Vec<_>>());
        let outline: Vec<isize> = self.r.p.outline.iter().map(|s| s.start).collect();
        for n in self.r.p.nodes.values_mut().filter(|n| n.kind == "code") {
            // a program is written on one line of a logic block
            let a = self.lines[n.line - 1];
            let b = self.lines.get(n.line).map_or(self.t.len(), |x| x - 1);
            let word = self.t[a..b].windows(4).position(|w| w == ['c', 'o', 'd', 'e']).unwrap_or(0);
            (n.start, n.end) = (a as isize, b as isize);
            n.inner = ((a + word + 5) as isize, n.end);
            n.section = outline.iter().rposition(|s| *s < n.start);
        }
    }
}
