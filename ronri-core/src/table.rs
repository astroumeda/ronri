//! Tables as data: a tabular read into cells, and the names an expression refers to.
use crate::re;
use crate::re::M;
use crate::text::*;
use crate::units::{clean, spell};

pub type Grid = Vec<Vec<String>>;
pub const FUNCS: &[&str] = &["min", "max", "sum", "abs", "len", "round", "any", "all", "sqrt", "log", "exp", "median", "std", "mean", "to"];

pub fn plain_cell(cell: &str) -> String {
    let mut c = cell.to_string();
    if c.contains('\\') {
        // units before anything else: \mu, ^\circ and siunitx would be lost
        c = re!(r"\\(?:si|unit)\s*\{((?:[^{}]|\{[^{}]*\})*)\}").subf(&c, |m| strip(&clean(&m.s(1))).to_string());
        c = re!(r"\$?\s*(?:\^\s*\{?\s*\\circ\s*\}?|\\textdegree\b|\\degree\b)\s*\$?\s*").sub(&c, "°");
        c = re!(r"\$?\\(?:mu|upmu|textmu)\b\s*\$?\s*").sub(&c, "μ");
        c = re!(r"\$?\\Omega\b\s*\$?").sub(&c, "Ω");
        c = re!(r"\$?\\Delta\b\s*\$?\s*").sub(&c, "Δ");
        c = re!(r"\\(?:multicolumn|multirow)\s*\{[^{}]*\}\s*\{[^{}]*\}").sub(&c, "");
        c = re!(r"\\(?:text\w+|emph|mathbf|mathrm|num|makecell)\s*(?=\{)").sub(&c, "");
        c = c.replace("\\%", "%").replace("\\&", "&").replace("\\_", "_");
    }
    c = c.replace('~', " ");
    c = re!(r"\\(?:pm|times|,|;|!| )").subf(&c, |m| match m.s(0).as_str() {
        "\\pm" => "±".into(),
        "\\times" => "×".into(),
        _ => " ".into(),
    });
    fields(&re!(r"\\[a-zA-Z]+\*?|[{}$]").sub(&c, "")).join(" ")
}

/// Cells of the first tabular in the text.
pub fn grid(body: &[char]) -> Grid {
    let Some(m) = re!(r"\\begin\{(tabular[xy]?\*?|tabulary|longtable)\}").find(body, 0) else {
        return vec![];
    };
    let end = ch(&format!("\\end{{{}}}", m.s(1)));
    let from = m.end();
    let stop = body[from..].windows(end.len()).position(|w| w == end).map_or(body.len(), |k| from + k);
    let (inner, mut i) = (&body[from..stop], 0);
    while i < inner.len() && matches!(inner[i], ' ' | '\n' | '\t' | '[' | '{') {
        // skip the width and column arguments
        if matches!(inner[i], '[' | '{') {
            let (open, shut, mut depth) = (inner[i], if inner[i] == '[' { ']' } else { '}' }, 0);
            while i < inner.len() {
                depth += (inner[i] == open) as i32 - (inner[i] == shut) as i32;
                if depth == 0 {
                    break;
                }
                i += 1;
            }
        }
        i += 1;
    }
    let mut rows = vec![];
    for row in re!(r"\\\\(?:\s*\[[^\]]*\])?|\\tabularnewline").split(&st(&inner[i.min(inner.len())..])) {
        let row = re!(r"\\(?:hline|toprule|midrule|bottomrule|(?:cline|cmidrule)(?:\([^)]*\))?\s*\{[^}]*\})(?:\[[^\]]*\])?").sub(&row, "");
        let cells: Vec<String> = re!(r"(?<!\\)&").split(&row).iter().map(|c| plain_cell(c)).collect();
        if cells.iter().any(|c| !c.is_empty()) {
            rows.push(cells);
        }
    }
    rows
}

/// In LaTeX a percent sign has to be written \%, also inside a quoted name.
pub fn bare(expr: &str) -> String {
    re!(r"\\([%#&_$])").sub(expr, r"\1")
}

/// Names an expression may refer to.
pub fn words(expr: &str) -> Vec<String> {
    let t = ch(&spell(expr));
    let found = re!(r##""[^"]*"|'[^']*'|(?<![\w.])([^\W\d](?:[\w:.\-]*\w)?)(\s*\[)?"##).all(&t, 0);
    once(found.iter().filter(|m| m.has(1) && !called(&t, m) && !["and", "or", "not", "if", "else", "for", "in", "True", "False"].contains(&m.s(1).as_str())).map(|m| m.s(1)))
}

/// Does an opening parenthesis come next?
pub fn opens(t: &[char], from: usize) -> bool {
    t[from..].iter().find(|c| !is_space(**c)) == Some(&'(')
}
/// Is this the name of a built-in function, and not of something in the paper that happens to be called the same?
pub fn called(expr: &[char], m: &M) -> bool {
    FUNCS.contains(&m.s(1).as_str()) && opens(expr, m.end())
}
