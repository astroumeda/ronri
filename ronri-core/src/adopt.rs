//! An existing LaTeX paper becomes one with an argument: its own sentences are marked, and none of its words change.
//!
//! A suggestion says which sentence plays which part, and what follows from what. It comes from the wording alone, or from
//! an assistant. The author picks; then the marks are put around the sentences, and the text has to be the same as before.
use crate::edit::{escape, prefix, rule_line, texts, written, Editor};
use crate::json::Json;
use crate::map::Map;
use crate::model::*;
use crate::parser::{id as an_id, parse};
use crate::parts::Disk;
use crate::re::Re;
use crate::tex::{env_of, group, mask, ours, plain, refs, sentence, OURS};
use crate::text::*;
use crate::re;
use std::collections::{HashMap, HashSet};

type Span = (usize, usize);

/// The kind an assistant means.
fn kind_of(w: &str) -> Option<&'static str> {
    if w == "assumption" {
        return Some("assume");
    }
    ["question", "given", "assume", "evidence", "claim", "hypothesis", "rebuttal", "conclusion", "figure", "table"].into_iter().find(|k| *k == w)
}
fn float(kind: &str) -> bool {
    kind == "figure" || kind == "table"
}
/// The environments of Ronri under both names, as one pattern.
fn own() -> String {
    let all: Vec<&str> = OURS.iter().map(|x| x.0).collect();
    format!("{}|ronri{}", all.join("|"), all.join("|ronri"))
}
fn line_at(t: &[char], at: usize) -> usize {
    t[..at].iter().filter(|c| **c == '\n').count() + 1
}
fn squeeze(t: &str) -> String {
    fields(t).join(" ")
}
fn text<'a>(x: &'a Json, k: &str) -> &'a str {
    x.get(k).str().unwrap_or("")
}

// ---- finding a sentence in the source ----
/// Where no statement can begin or end: formulas, floats, headings, what is marked already.
fn blocked(clean: &[char]) -> Vec<Span> {
    let whole = |m: &crate::re::M| (m.start(), m.end());
    let mut out: Vec<Span> = re!(r"\\begin\s*\{(figure|table|wrapfigure|wraptable|sidewaysfigure|sidewaystable|longtable|tabular\w?|equation|align|gather|multline|eqnarray|alignat|flalign|logic|ronristory|story|verbatim|lstlisting|minted|thebibliography|abstract|hidden|tikzpicture|algorithm|algorithmic)(\*?)\}[\s\S]*?\\end\s*\{\1\2\}|(?<!\\)\\\[[\s\S]*?(?<!\\)\\\]|(?<!\\)\$\$[\s\S]*?\$\$").all(clean, 0).iter().map(whole).collect();
    out.extend(re!(&format!(r"\\begin\s*\{{({})\}}[\s\S]*?\\end\s*\{{\1\}}", own())).all(clean, 0).iter().map(whole));
    for m in re!(r"\\(?:chapter|section|subsection|subsubsection|paragraph|subparagraph|title|author|date|thanks|footnote|caption|abstract|keywords|affiliation|address|email|institute)\*?\s*(?:\[[^\]]*\]\s*)?(?=\{)").all(clean, 0) {
        out.push((m.start(), group(clean, m.end(), '{', '}').unwrap_or(m.end())));
    }
    out.sort();
    out
}
fn body(clean: &[char]) -> Span {
    let start = re!(r"\\begin\s*\{document\}").find(clean, 0).map_or(0, |m| m.end());
    let refs = re!(r"\\(?:bibliographystyle|bibliography|printbibliography|begin\s*\{thebibliography\}|appendix\b)").find(clean, start).map_or(clean.len(), |m| m.start());
    let end = re!(r"\\end\s*\{document\}").all(clean, 0).last().map(|m| m.start()).filter(|&e| e > start).unwrap_or(clean.len());
    (start, refs.min(end))
}
/// Nothing is opened inside that is closed outside.
fn whole(part: &[char]) -> bool {
    let (mut depth, mut math, mut i) = (0, 0, 0);
    while i < part.len() {
        match part[i] {
            '\\' => i += 1,
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
        i += 1;
    }
    for (i, c) in part.iter().enumerate() {
        math += (*c == '$' && (i == 0 || part[i - 1] != '\\')) as i32;
    }
    let names = re!(r"\\(begin|end)\s*\{([^{}]*)\}").all(part, 0);
    let opened = names.iter().filter(|m| m.s(1) == "begin").count();
    depth == 0 && math % 2 == 0 && opened * 2 == names.len() && re!(r"\n[ \t]*\n|\\item\b|\\par\b").find(part, 0).is_none()
}
fn has(t: &[char], what: &str) -> bool {
    let w = ch(what);
    t.windows(w.len()).any(|x| x == w)
}

/// The place of a quoted passage. Only line breaks and spaces may differ.
fn locate(t: &[char], clean: &[char], quote: &str, inside: Option<Span>, taken: &[Span], stop: &[Span]) -> Option<Span> {
    let words = fields(quote);
    if words.is_empty() || len(quote) > 5000 {
        return None;
    }
    let (a, b) = inside.unwrap_or_else(|| body(clean));
    let stop = if inside.is_some() { &[] } else { stop };
    let pattern = Re::new(&words.iter().map(|w| escape(w)).collect::<Vec<_>>().join(r"(?:\s|(?<!\\)%[^\n]*\n)+"), "");
    let good = |&(s, e): &Span| {
        whole(&clean[s..e])
            && !stop.iter().any(|&(x, y)| x < e && s < y && !(s <= x && y <= e))
            && !taken.iter().any(|&(x, y)| x < e && s < y)
            && !strip(&st(&clean[s..e])).is_empty()
            && !has(&t[s..e], "%%% ")
    };
    pattern.all(&t[..b.max(a)], a).iter().map(|m| (m.start(), m.end())).find(good)
}

// ---- a suggestion, checked against the paper ----
/// The JSON of a pasted reply.
pub fn read(reply: &str) -> Result<Json, String> {
    let raw = match re!(r"```(?:json)?[^\n]*\n([\s\S]*?)\n```").search(reply) {
        Some(m) => m.s(1),
        None => reply.find('{').zip(reply.rfind('}')).filter(|(a, b)| a < b).map_or(String::new(), |(a, b)| reply[a..=b].into()),
    };
    let got = Json::read(&raw).ok_or("this reply holds no suggestion that can be read. It has to be the JSON that the request asks for")?;
    match got.get("items") {
        Json::Arr(_) => Ok(got),
        _ => Err("this reply holds no suggestion that can be read: \"items\" is missing".into()),
    }
}

/// What of a suggestion fits this paper, with the place of every passage. The rest is counted as lost.
pub fn settle(path: &str, source: &str, got: &Json, disk: &dyn Disk) -> Json {
    let paper = parse(path, Some(source), &[], disk).unwrap();
    let t = ch(source);
    let clean = mask(&t);
    let stop = blocked(&clean);
    let mut used: HashSet<String> = paper.nodes.keys().cloned().chain(re!(r"\\label\s*\{([^}]*)\}").all(&clean, 0).iter().map(|m| m.s(1))).collect();
    let (mut items, mut taken, mut lost, mut renamed) = (vec![], vec![], 0, HashMap::<String, String>::new());
    let all = got.get("items").arr();
    for x in all.iter().take(200) {
        let kind = kind_of(text(x, "kind"));
        let at = kind.and_then(|k| if float(k) { caption(&clean, text(x, "quote"), &taken) } else { locate(&t, &clean, text(x, "quote"), None, &taken, &stop) });
        let (Some(kind), Some(at)) = (kind, at) else {
            lost += 1;
            continue;
        };
        let start = prefix(kind).unwrap();
        let mut name = strip(text(x, "id")).to_string();
        if an_id().full(&name).is_none() || used.contains(&name) || !name.starts_with(start) {
            name = (1..).map(|k| format!("{start}{k}")).find(|n| !used.contains(n) && !all.iter().any(|y| text(y, "id") == n)).unwrap();
        }
        renamed.entry(text(x, "id").into()).or_insert(name.clone());
        used.insert(name.clone());
        taken.push(at);
        let cite: Vec<&str> = text(x, "cite").split(',').map(strip).filter(|c| re!(r"[^\s{}\\,]+").full(c).is_some()).collect();
        items.push((
            line_at(&t, at.0),
            name.clone(),
            obj! {"id": name, "kind": kind, "quote": squeeze(&st(&t[at.0..at.1])), "text": plain(&st(&clean[at.0..at.1])), "line": line_at(&t, at.0), "why": cut(text(x, "why"), 0, 200),
            "cite": if kind == "given" { cite.join(", ") } else { String::new() }, "concede": kind == "rebuttal" && *x.get("concede") == Json::Bool(true)},
        ));
    }
    items.sort_by_key(|x| x.0);
    let known: HashSet<String> = items.iter().map(|x| x.1.clone()).chain(paper.nodes.keys().cloned()).collect();
    let name = |i: &Json| i.str().map_or(String::new(), |i| renamed.get(i).cloned().unwrap_or(i.into()));
    let mut links = vec![];
    for x in got.get("links").arr() {
        let Json::Arr(from) = x.get("from") else { continue };
        let to = name(x.get("to"));
        let from = once(from.iter().map(name).filter(|i| known.contains(i)));
        let need: Vec<String> = x.get("assuming").arr().iter().map(name).filter(|i| known.contains(i) && !from.contains(i)).collect();
        if known.contains(&to) && !from.contains(&to) && !from.is_empty() && matches!(text(x, "how"), "strict" | "empirical" | "conjecture" | "attacks") {
            links.push(obj! {"from": from, "to": to, "how": text(x, "how"), "assuming": need});
        }
    }
    let mut says = vec![];
    if let Some((a, b, _)) = paper.abstract_ {
        let mut spot: Vec<Span> = paper.states.iter().map(|s| (s.start as usize, s.end as usize)).collect();
        for x in got.get("abstract").arr() {
            let Some(at) = locate(&t, &clean, text(x, "quote"), Some((a as usize, b as usize)), &spot, &[]) else { continue };
            let id = name(x.get("id"));
            if known.contains(&id) || x.get("id").empty() {
                spot.push(at);
                says.push(obj! {"id": id, "quote": squeeze(&st(&t[at.0..at.1])), "line": line_at(&t, at.0)});
            }
        }
    }
    obj! {"items": items.into_iter().map(|x| x.2).collect::<Vec<_>>(), "links": links, "abstract": says, "lost": lost as i64}
}

/// The caption of a figure or table that has no label yet.
fn caption(clean: &[char], quote: &str, taken: &[Span]) -> Option<Span> {
    unlabelled(clean).into_iter().find(|(at, said)| squeeze(quote) == squeeze(said) && !taken.contains(at)).map(|x| x.0)
}
fn unlabelled(clean: &[char]) -> Vec<(Span, String)> {
    let mut out = vec![];
    for m in re!(r"\\begin\s*\{((?:figure|table)\*?)\}[\s\S]*?\\end\s*\{\1\}").all(clean, 0) {
        let part = &clean[m.start()..m.end()];
        let Some(c) = re!(r"\\caption\s*(?:\[[^\]]*\]\s*)?(?=\{)").find(part, 0).filter(|_| !has(part, "\\label")) else { continue };
        let a = m.start() + c.end();
        if let Some(b) = group(clean, a, '{', '}') {
            out.push(((a + 1, b - 1), st(&clean[a + 1..b - 1])));
        }
    }
    out
}

// ---- marking ----
/// Is the text the same once every mark is taken away? With breaks, the paragraphs have to be the same too.
fn same_words(old: &str, new: &str, breaks: bool) -> bool {
    let bare = |t: &str| {
        let t = re!(r"\\begin\{logic\}[\s\S]*?\\end\{logic\}|\\usepackage\{ronri\}\n?|\\label\{(?:fig|tab):\d+\}").sub(t, "");
        let t = re!(&format!(r"\\begin\{{(?:{0})\}}(?:\[(?:[^\[\]{{}}]|\{{[^{{}}]*\}})*\])?\{{[^{{}}]*\}}\n?|\n?\\end\{{(?:{0})\}}", own())).sub(&t, "");
        let t = ch(&re!(r"\\states\{[^{}]*\}(?=\{)").subf(&t, |_| "\\states".into()));
        let (mut out, mut k) = (String::new(), 0);
        for m in re!(r"\\states(?=\{)").all(&t, 0) {
            if m.start() < k {
                continue;
            }
            let Some(e) = group(&t, m.end(), '{', '}') else { break };
            out.extend(&t[k..m.start()]);
            out.extend(&t[m.end() + 1..e - 1]);
            k = e;
        }
        out.extend(&t[k..]);
        if breaks {
            out = re!(r"\n[ \t]*\n\s*").sub(&re!(r"(?<!\\)%[ \t]*\n[ \t]*").sub(&out, ""), "\0");
        }
        re!(r"(?<!\\)%(?=\s|$)|\s+").sub(&out, "")
    };
    bare(old) == bare(new)
}

/// Classes and packages in wide use that define a name of Ronri, and which. (Without LaTeX their files cannot be looked at.)
const KNOWN: &str = include_str!("classes.txt");

/// Environments that the class and the packages of the paper define.
fn defined(path: &str, clean: &[char], disk: &dyn Disk) -> HashSet<String> {
    let mut files: Vec<String> = re!(r"\\documentclass\s*(?:\[[^\]]*\])?\s*\{\s*([^{},\s]+)\s*\}").all(clean, 0).iter().map(|m| format!("{}.cls", m.s(1))).collect();
    for m in re!(r"\\usepackage\s*(?:\[[^\]]*\])?\s*\{([^{}]+)\}").all(clean, 0) {
        files.extend(m.s(1).split(',').map(strip).filter(|x| *x != "ronri").map(|x| format!("{x}.sty")));
    }
    let mut out = HashSet::new();
    for f in files {
        match disk.read(&joined(&folder(path), &f)) {
            Some(data) => {
                let t = ch(&String::from_utf8_lossy(&data));
                out.extend(re!(r"\\(?:(?:sp)?newtheorem|declaretheorem|newenvironment|newproof|newdefinition|NewDocumentEnvironment)\*?\s*(?:\[[^\]]*\])?\s*\{(\w+)\}").all(&t, 0).iter().map(|m| m.s(1)));
            }
            None => out.extend(KNOWN.lines().filter_map(|l| l.split_once(": ")).filter(|x| x.0 == f).flat_map(|x| x.1.split(' ')).map(String::from)),
        }
    }
    out
}

/// Put the marks into the source.
pub fn adopt(path: &str, source: &str, items: &Json, links: &Json, says: &Json, disk: &dyn Disk) -> Result<String, String> {
    let got = settle(path, source, &obj! {"items": items.clone(), "links": links.clone(), "abstract": says.clone()}, disk);
    let (chosen, steps, told) = (got.get("items").arr(), got.get("links").arr(), got.get("abstract").arr());
    if *got.get("lost") != Json::Int(0) || chosen.len() != items.arr().len() {
        return Err("the source has changed since these passages were found. Look for them again".into());
    }
    if chosen.is_empty() && steps.is_empty() && told.is_empty() {
        return Err("nothing is selected".into());
    }
    let t = ch(source);
    let clean = mask(&t);
    let stop = blocked(&clean);
    let mut paper = parse(path, Some(source), &[], disk).unwrap();
    let names: Vec<String> = OURS.iter().map(|x| x.0.to_string()).collect();
    if !paper.nodes.values().any(|n| ours(&n.env).is_some()) {
        let there = defined(path, &clean, disk);
        if names.iter().any(|k| paper.taken.contains(k) || there.contains(k)) {
            paper.taken.extend(names); // all of them get the longer name, so that they look alike
        }
    }
    let asks = chosen.iter().find(|x| text(x, "kind") == "question").map(|x| text(x, "id").to_string());
    let asks = asks.or_else(|| paper.nodes.values().find(|n| n.kind == "question").map(|n| n.id.clone())).unwrap_or_default();
    let (mut edits, mut taken): (Vec<(usize, usize, String)>, Vec<Span>) = (vec![], vec![]);
    for x in chosen {
        let (id, kind, quote) = (text(x, "id"), text(x, "kind"), text(x, "quote"));
        let again = || "the source has changed since these passages were found. Look for them again".to_string();
        if float(kind) {
            let at = caption(&clean, quote, &taken).ok_or_else(again)?;
            taken.push(at);
            edits.push((at.1 + 1, at.1 + 1, format!("\\label{{{id}}}")));
            continue;
        }
        let (a, b) = locate(&t, &clean, quote, None, &taken, &stop).ok_or_else(again)?;
        taken.push((a, b));
        let env = paper.env_for(env_of(kind).unwrap());
        let mut opts: Map<String> = Map::new();
        if kind == "conclusion" {
            if !asks.is_empty() {
                opts.set("answers", asks.clone());
            }
            let under = once(steps.iter().filter(|l| text(l, "to") == id).flat_map(|l| texts(l.get("assuming"))));
            if !under.is_empty() {
                opts.set("under", under.join(", "));
            }
        }
        if !text(x, "cite").is_empty() {
            opts.set("cite", text(x, "cite").into());
        }
        if *x.get("concede") == Json::Bool(true) {
            opts.set("concede", String::new());
        }
        let line = t[..a].iter().rposition(|c| *c == '\n').map_or(0, |k| k + 1);
        let glue = |c: char| if is_space(c) { "\n" } else { "%\n" };
        let lead = if strip(&st(&t[line..a])).is_empty() { "" } else { glue(t[a - 1]) };
        let tail = t.get(b).filter(|c| **c != '\n').map_or("", |c| glue(*c));
        let opts = if opts.is_empty() { String::new() } else { format!("[{}]", written(&opts)) };
        edits.push((a, b, format!("{lead}\\begin{{{env}}}{opts}{{{id}}}\n{}\n\\end{{{env}}}{tail}", st(&t[a..b]))));
    }
    if let Some((x, y, _)) = paper.abstract_ {
        let mut spot: Vec<Span> = paper.states.iter().map(|s| (s.start as usize, s.end as usize)).collect();
        for s in told {
            let Some((a, b)) = locate(&t, &clean, text(s, "quote"), Some((x as usize, y as usize)), &spot, &[]) else { continue };
            spot.push((a, b));
            edits.push((a, b, format!("\\states{{{}}}{{{}}}", text(s, "id"), st(&t[a..b]))));
        }
    }
    edits.sort();
    let mut new = t;
    for (a, b, put) in edits.into_iter().rev() {
        let (mut put, mut b) = (ch(&put), b);
        if put.last() == Some(&'\n') && put.get(put.len().wrapping_sub(2)) != Some(&'%') {
            while new.get(b).is_some_and(|c| *c == ' ' || *c == '\t') {
                b += 1;
            }
            if new.get(b) == Some(&'\n') {
                put.pop(); // two line ends would begin a paragraph
            }
        }
        new.splice(a..b, put);
    }
    let clean = mask(&new);
    if let Some(head) = re!(r"\\begin\s*\{document\}").find(&clean, 0).map(|m| m.start()) {
        if re!(r"\\usepackage\s*(?:\[[^\]]*\])?\s*\{[^}]*\bronri\b").find(&clean[..head], 0).is_none() {
            let gap = if head == 0 || new[head - 1] == '\n' { "" } else { "\n" };
            new.splice(head..head, ch(&format!("{gap}\\usepackage{{ronri}}\n")));
        }
    }
    let mut new = st(&new);
    let changed = "marking these passages would change the text, so nothing was done";
    if !same_words(source, &new, true) {
        return Err(changed.into());
    }
    let lines = steps.iter().map(|x| {
        let (from, need, to) = (texts(x.get("from")), texts(x.get("assuming")), text(x, "to"));
        match strength_word(text(x, "how")) {
            None => format!("  {} -x {to}", from[0]),
            Some(s) => format!("  {}", rule_line(&[from, need.clone()].concat(), to, s, &need, &[], "")),
        }
    });
    let lines = once(lines);
    if !lines.is_empty() {
        let mut ed = Editor::new(path, &new, disk);
        ed.insert_block(ed.tail(), &format!("\\begin{{logic}}\n{}\n\\end{{logic}}", lines.join("\n")));
        new = ed.text();
    }
    if !same_words(source, &new, false) {
        return Err(changed.into());
    }
    let made = parse(path, Some(&new), &[], disk).unwrap();
    let lost: Vec<&str> = chosen.iter().map(|x| text(x, "id")).filter(|x| !made.nodes.has(x)).collect();
    if !lost.is_empty() {
        return Err(format!("{} cannot be marked where it stands. Leave it out and try again", lost.join(", ")));
    }
    Ok(new)
}

// ---- guessing from the wording ----
struct Sign {
    kind: &'static str,
    /// the parts of a paper it counts in; all if empty
    roles: &'static [&'static str],
    phrase: &'static Re,
    why: &'static str,
    most: usize,
}
fn signs() -> [Sign; 6] {
    [
        Sign { kind: "question", roles: &["introduction", "related", ""], phrase: re!(r"\?\s*$|\b(?:we|this (?:paper|study|article|work)|the present study) (?:therefore |here |thus )?(?:asks?|investigates?|examines?|tests?|stud(?:y|ies)|explores?) (?:whether|how|why|if)\b|\b(?:remains|is) (?:still )?(?:unclear|unknown|an open question) (?:whether|how|why|if)\b|(?:だろうか|であろうか|かどうかを(?:調べ|検討))", "i"), why: "it asks something", most: 2 },
        Sign { kind: "assume", roles: &[], phrase: re!(r"\b(?:we|let us) (?:therefore |also |further )?(?:assume|suppose|presume)\b|\bassuming (?:that|the|a)\b|\bunder the assumption\b|\b(?:is|are) assumed (?:to|that)\b|\bfor simplicity\b|(?:と仮定|とみなす|と仮定し)", "i"), why: "it says that something is assumed", most: 6 },
        Sign { kind: "rebuttal", roles: &[], phrase: re!(r"\blimitations?\b|\bone (?:might|may|could) (?:object|argue)\b|\balternative explanation\b|\bcannot (?:rule out|exclude|be ruled out|be excluded)\b|\bcaveats?\b|\bmay not (?:generali[sz]e|hold|extend)\b|(?:限界(?:は|が|として)|可能性を(?:排除|否定)できない)", "i"), why: "it speaks of a limitation or an objection", most: 4 },
        Sign { kind: "conclusion", roles: &["conclusion", "discussion"], phrase: re!(r"\bwe (?:therefore |thus )?conclude\b|\bin (?:conclusion|summary)\b|\btaken together\b|\b(?:these|our|the present) (?:results|findings|data|observations) (?:therefore |thus |together |strongly )?(?:suggest|show|indicate|demonstrate|support|imply|establish)\b|(?:と結論|結論として|以上(?:の結果)?から)", "i"), why: "it draws a conclusion", most: 2 },
        Sign { kind: "claim", roles: &["results", "discussion", ""], phrase: re!(r"\bsignificant(?:ly)?\b|\bwe (?:find|found|show|showed|observe|observed|demonstrate|demonstrated|prove|proved)\b|\b(?:increas|decreas|improv|reduc|outperform)\w*\b|\b(?:higher|lower|faster|slower|larger|smaller|greater|fewer|better|worse) than\b|(?:有意|示した|示された|高かった|低かった|増加した|減少した)", "i"), why: "it reports a result", most: 8 },
        Sign { kind: "given", roles: &["introduction", "related", "methods"], phrase: re!(r"\b(?:has|have) been (?:shown|reported|established|demonstrated|found)\b|\b(?:is|are) (?:well[- ])?known\b|\b(?:previous|prior|earlier) (?:work|studies|research)\b|\b(?:showed|reported|demonstrated|established|found) that\b|(?:知られている|報告されている|先行研究)", "i"), why: "it reports what is known, with a citation", most: 5 },
    ]
}
const SMALL: &str = "the a an of in on to and or is are was were be been that this these those with for by at from as it its we our not than which between under into";

/// The whole sentences of the running text.
fn sentences(t: &[char], clean: &[char]) -> Vec<Span> {
    let (a, b) = body(clean);
    let mut flat = clean.to_vec();
    for (x, y) in blocked(clean) {
        flat[x..y].iter_mut().filter(|c| **c != '\n').for_each(|c| *c = '\0');
    }
    let run = re!(r"(?:(?!\n[ \t]*\n|\\(?:item|begin|end|input|include|maketitle|tableofcontents|newpage|clearpage|label|noindent|centering)\b)[^\x00])+");
    let mut out = vec![];
    for m in run.all(&flat[..b.max(a)], a) {
        let part = &flat[m.start()..m.end()];
        let mut cuts = vec![m.start()];
        cuts.extend(sentence().all(part, 0).iter().map(|s| m.start() + s.end()));
        cuts.push(m.end());
        for w in cuts.windows(2) {
            let part = &clean[w[0]..w[1]];
            let (Some(x), Some(y)) = (part.iter().position(|c| !is_space(*c)), part.iter().rposition(|c| !is_space(*c))) else { continue };
            let (i, j) = (w[0] + x, w[0] + y + 1);
            let part = &clean[i..j];
            if part.len() > 24
                && re!(r#"[.!?。！？][}"')\]]*$"#).find(part, 0).is_some()
                && re!(r#"[A-Z\\$"`(\u3040-\u9fff]"#).at(part, 0).is_some()
                && whole(part)
                && re!(r"[A-Za-z\u3040-\u9fff]{3}").is(&plain(&st(part)))
                && !has(&t[i..j], "%%% ")
                && !lstrip(&st(&t[i..j])).starts_with('%')
            {
                out.push((i, j));
            }
        }
    }
    out
}
fn content(t: &str) -> HashSet<String> {
    let low = ch(&t.to_lowercase());
    let words = re!(r"[a-z]{3,}|[\u3040-\u9fff]{2}").all(&low, 0).iter().map(|m| m.s(0)).collect::<Vec<_>>();
    words.into_iter().filter(|w| !SMALL.split(' ').any(|x| x == w)).collect()
}
fn named(part: &[char]) -> Vec<String> {
    refs().all(part, 0).iter().flat_map(|m| m.s(1).split(',').map(|x| strip(x).to_string()).collect::<Vec<_>>()).collect()
}

/// A first suggestion from the wording alone. It finds the phrases papers use, not what they mean.
pub fn guess(path: &str, source: &str, disk: &dyn Disk) -> Json {
    let paper = parse(path, Some(source), &[], disk).unwrap();
    let t = ch(source);
    let clean = mask(&t);
    let role = |i: usize| match paper.outline.iter().rev().find(|s| s.start < i as isize) {
        Some(s) => s.role.as_str(),
        None if paper.outline.is_empty() => "",
        None => "introduction",
    };
    let found = sentences(&t, &clean);
    let signs = signs();
    let mut pool: Map<Vec<(i64, usize, usize)>> = Map::new();
    for &(a, b) in &found {
        let (here, part) = (role(a), &clean[a..b]);
        let said = plain(&st(part));
        let hit = signs.iter().find(|s| {
            (s.roles.is_empty() || s.roles.contains(&here))
                && s.phrase.is(&said)
                && !(s.kind == "given" && !has(part, "\\cite"))
                && !(s.kind == "claim" && re!(r"\\\w*cite").find(part, 0).is_some())
        });
        if let Some(s) = hit {
            let shown = named(part).iter().any(|x| paper.nodes.has(x));
            let score = -2 * shown as i64 - re!(r"\bp\s*[<=>]|[=<>]\s*\\?\d").is(&said) as i64 - (here == "conclusion") as i64;
            pool.keep(s.kind, vec![]).push((score, a, b));
        }
    }
    if !pool.has("conclusion") {
        if let Some(&(a, b)) = found.iter().find(|x| role(x.0) == "conclusion") {
            if !pool.values().flatten().any(|x| x.1 == a) {
                pool.set("conclusion", vec![(0, a, b)]);
            }
        }
    }
    let mut count: HashMap<&str, usize> = HashMap::new();
    let mut items: Vec<(usize, String, &'static str, Json)> = vec![];
    let mut add = |kind: &'static str, a: usize, b: usize, why: &str, cite: String, concede: bool| {
        let n = count.entry(kind).or_insert(0);
        *n += 1;
        while paper.nodes.has(&format!("{}{n}", prefix(kind).unwrap())) {
            *n += 1;
        }
        let id = format!("{}{n}", prefix(kind).unwrap());
        items.push((a, id.clone(), kind, obj! {"id": id, "kind": kind, "quote": st(&t[a..b]), "why": why, "cite": cite, "concede": concede}));
    };
    for s in &signs {
        let mut all = pool.get(s.kind).cloned().unwrap_or_default();
        all.sort();
        all.truncate(s.most);
        all.sort_by_key(|x| x.1);
        for (_, a, b) in all {
            let part = &clean[a..b];
            let keys = || re!(r"\\\w*cite\w*\*?(?:\[[^\]]*\])*\{([^}]*)\}").all(part, 0).iter().flat_map(|m| m.s(1).split(',').map(|k| strip(k).to_string()).collect::<Vec<_>>()).collect::<Vec<_>>();
            let cite = if s.kind == "given" { once(keys()).join(", ") } else { String::new() };
            add(s.kind, a, b, s.why, cite, s.kind == "rebuttal" && re!(r"limitation|caveat|may not|限界", "i").is(&plain(&st(part))));
        }
    }
    for ((a, b), _) in unlabelled(&clean) {
        let before = st(&clean[..a]);
        let kind = if before.rfind("\\begin{table") > before.rfind("\\begin{figure") { "table" } else { "figure" };
        add(kind, a, b, "it has no label yet, so nothing can rest on it", String::new(), false);
    }
    let mut links = vec![];
    for (_, id, kind, x) in items.iter().filter(|x| matches!(x.2, "claim" | "conclusion")) {
        let _ = kind;
        let shown = once(named(&ch(text(x, "quote")))).into_iter().filter(|y| paper.nodes.get(y).is_some_and(|n| matches!(n.kind.as_str(), "figure" | "table" | "equation" | "claim" | "given")));
        let shown: Vec<String> = shown.collect();
        if !shown.is_empty() {
            links.push(obj! {"from": shown, "to": id, "how": "empirical", "assuming": arr![]});
        }
    }
    let claims: Vec<String> = items.iter().filter(|x| x.2 == "claim").map(|x| x.1.clone()).collect();
    for k in items.iter().filter(|x| x.2 == "conclusion" && !claims.is_empty()) {
        links.push(obj! {"from": claims.clone(), "to": &k.1, "how": "empirical", "assuming": arr![]});
    }
    let about: Vec<(&String, HashSet<String>)> = items.iter().filter(|x| matches!(x.2, "question" | "claim" | "conclusion")).map(|x| (&x.1, content(&plain(text(&x.3, "quote"))))).collect();
    let mut says = vec![];
    for x in &paper.loose {
        let (a, b) = (x.2 as usize, x.3 as usize);
        let mine = content(&plain(&st(&clean[a..b])));
        let score = |c: &HashSet<String>| mine.intersection(c).count() as f64 / mine.len().min(c.len()).max(1) as f64;
        let best = about.iter().map(|(id, c)| (score(c), *id)).reduce(|x, y| if y.0 > x.0 || y.0 == x.0 && y.1 > x.1 { y } else { x });
        if let Some((_, id)) = best.filter(|x| x.0 >= 0.5) {
            says.push(obj! {"quote": st(&t[a..b]), "id": id});
        }
    }
    items.sort_by_key(|x| x.0);
    obj! {"items": items.into_iter().map(|x| x.3).collect::<Vec<_>>(), "links": links, "abstract": says}
}

/// Has nobody marked anything yet?
pub fn bare_paper(p: &Paper) -> bool {
    p.logic.is_empty() && !p.nodes.values().any(|n| ours(&n.env).is_some())
}

/// The task, and the form of the reply.
const TASK: &str = include_str!("adopt.md");

/// A request that explains itself, to be pasted into any assistant.
pub fn request(name: &str, source: &str, p: &Paper) -> String {
    let (task, how) = TASK.split_once("\n\x01").unwrap();
    format!("{task}\n{}{how}", prompt(name, source, p))
}
/// The same in three parts, for the claude command: the request, the task and the form of the reply.
pub fn asked(name: &str, source: &str, p: &Paper) -> (String, String, String) {
    let (task, how) = TASK.split_once("\n\x01").unwrap();
    (prompt(name, source, p), task.into(), how.lines().find(|l| l.starts_with('{')).unwrap_or("{}").into())
}
fn prompt(name: &str, source: &str, p: &Paper) -> String {
    let labels: Vec<String> = p.nodes.values().map(|n| format!("- {}: {}, {}", n.id, n.kind, n.text)).collect();
    let labels = if labels.is_empty() { "None.".into() } else { labels.join("\n") };
    format!("# Objects that are there already\n\n{labels}\n\n# Paper ({name})\n\n<manuscript>\n{source}</manuscript>\n")
}
