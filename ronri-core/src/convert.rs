//! From the plain .ronri notation to a LaTeX paper, and the skeleton of a new one.
use crate::model::*;
use crate::parser::{declared, meta, ATTRS};
use crate::re;
use crate::tex::env_of;
use crate::text::*;

fn japanese(t: &str) -> bool {
    re!(r"[ぁ-んァ-ヶ一-龥]").is(t)
}
/// Escape prose, leaving $...$ alone.
fn escape(text: &str) -> String {
    let prose = |t: &str| {
        let mut out = String::new();
        for c in t.chars() {
            match c {
                '\\' => out += "\\textbackslash ",
                '&' | '%' | '#' | '_' | '{' | '}' | '$' => out.extend(['\\', c]),
                '~' => out += "\\textasciitilde ",
                '^' => out += "\\textasciicircum ",
                c => out.push(c),
            }
        }
        out
    };
    let (t, mut out, mut at) = (ch(text), String::new(), 0);
    for m in re!(r"\$[^$]+\$").all(&t, 0) {
        out += &prose(&st(&t[at..m.start()]));
        out += &m.s(0);
        at = m.end();
    }
    out + &prose(&st(&t[at..]))
}
fn preamble(title: &str, ja: bool) -> String {
    let class = if ja { "{ltjsarticle}" } else { "[11pt]{article}" };
    format!("\\documentclass{class}\n\\usepackage{{amsmath,amssymb,graphicx,booktabs}}\n\\usepackage{{ronri}}\n\n\\title{{{title}}}\n\\author{{}}\n\\date{{}}\n\n\\begin{{document}}\n\\maketitle\n")
}

pub fn to_tex(p: &Paper) -> String {
    let ja = japanese(&p.text);
    let end = if ja { "。" } else { "." };
    let prose = |t: &str| {
        let (t, mut out, mut at) = (ch(t), String::new(), 0);
        for m in re!(r"@\{([\w:.\-]+)\}").all(&t, 0) {
            let id = m.s(1);
            out += &escape(&st(&t[at..m.start()]));
            out += &format!("\\states{{{id}}}{{{}}}", p.nodes.get(&id).map_or(id.clone(), |n| escape(&n.text)));
            at = m.end();
        }
        out + &escape(&st(&t[at..]))
    };
    let info = |k: &str| p.meta.get(k).cloned().unwrap_or_default();
    let mut out = vec![preamble(&escape(&info("title")), ja)];
    let ends: Vec<String> = p.nodes.values().filter(|n| n.kind == "conclusion").map(|k| format!("\\states{{{}}}{{{}{end}}}", k.id, escape(&k.text))).collect();
    if !ends.is_empty() {
        out.push("\\begin{abstract}".into());
        out.extend(ends);
        out.push("\\end{abstract}\n".into());
    }
    let mut section = None;
    for n in p.nodes.values().filter(|n| n.imported.is_none() && n.kind != "formula" && n.kind != "code") {
        if let Some(s) = n.section.filter(|_| n.section != section) {
            section = n.section;
            out.push(format!("\\section{{{}}}\n", escape(&p.outline[s].title)));
        }
        let mut opts: Vec<String> = n.strength.filter(|s| *s > 0).map(|s| format!("strength={}", strength_name(s))).into_iter().collect();
        for (k, v) in n.attrs.iter().filter(|x| ATTRS.contains(&x.0.as_str())) {
            opts.push(match &v[..] {
                _ if k == "concede" => k.clone(),
                [] => String::new(),
                [x] => format!("{k}={x}"),
                xs => format!("{k}={{{}}}", xs.join(", ")),
            });
        }
        let env = env_of(&n.kind).unwrap_or("evidence");
        let options = if opts.is_empty() { String::new() } else { format!("[{}]", opts.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")) };
        let body = if n.body.is_empty() { escape(&n.text) + end } else { prose(&n.body) };
        let cite = n.attrs.get("cite").filter(|c| !c.is_empty() && !body.contains("\\cite")).map_or(String::new(), |c| format!("~\\cite{{{}}}", c.join(", ")));
        out.push(format!("\\begin{{{env}}}{options}{{{}}}\n{body}{cite}\n\\end{{{env}}}\n", n.id));
    }
    let (mut logic, mut keep) = (vec![], false);
    for raw in p.text.split('\n') {
        let own = !strip(raw).is_empty() && !raw.starts_with(is_space);
        if raw.starts_with("def ") || raw.starts_with("class ") {
            keep = true;
        } else if own {
            keep = false;
        }
        if keep || own && !raw.starts_with('#') && declared().mat(raw).is_none() && meta().mat(rstrip(raw)).is_none() {
            logic.push(format!("  {raw}"));
        }
    }
    if !logic.is_empty() {
        out.push("\\begin{logic}".into());
        out.extend(logic);
        out.push("\\end{logic}\n".into());
    }
    let bib = info("bibliography");
    if !bib.is_empty() {
        out.push(format!("\\bibliographystyle{{plain}}\n\\bibliography{{{}}}\n", bib.strip_suffix(".bib").unwrap_or(&bib)));
    }
    out.join("\n") + "\n\\end{document}\n"
}

pub fn template(title: &str) -> String {
    preamble(&escape(title), japanese(title)) + TEMPLATE
}
const TEMPLATE: &str = r#"
\begin{abstract}
\states{K1}{State your answer to the question in one sentence.}
\end{abstract}

\section{Introduction}

\begin{question}{Q1}
What does this paper find out?
\end{question}

\section{Methods}

\begin{assumption}{A1}
Something the argument takes for granted.
\end{assumption}

\section{Results}

\begin{evidence}[source=self]{E1}
What was observed.
\end{evidence}

\begin{claim}{C1}
What the observation means.
\end{claim}

\section{Conclusion}

\begin{conclusion}[answers=Q1, under=A1]{K1}
The answer to the question.
\end{conclusion}

\begin{logic}
  E1 ->[A1] C1
  C1 -> K1
\end{logic}

\end{document}
"#;
