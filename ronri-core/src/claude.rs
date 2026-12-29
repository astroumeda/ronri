//! Asking an assistant. What comes back is always a proposal; the paper itself is never changed from here.
use crate::check::Checker;
use crate::code::command;
use crate::json::Json;
use crate::re;
use crate::text::*;

/// The form of a reply of the claude command.
pub const SCHEMA: &str = r#"{"type": "object", "additionalProperties": false, "required": ["summary", "text"], "properties": {"summary": {"type": "string", "description": "What was changed and why, and anything the author has to verify"}, "text": {"type": "string", "description": "The whole revised LaTeX source"}}}"#;
pub const GUIDE: &str = include_str!("guide.md");

/// The findings as text, for people and for an assistant.
pub fn report(c: &Checker) -> String {
    if c.diags.is_empty() {
        return "No problems found.".into();
    }
    let errors = c.diags.iter().filter(|d| d.level == "error").count();
    let mut out = vec![format!("{errors} errors, {} warnings", c.diags.len() - errors)];
    for d in &c.diags {
        let line = if d.line > 0 { format!("line {}: ", d.line) } else { String::new() };
        out.push(format!("- {}[{}] {line}{}{}", d.level, d.code, d.msg, d.notes.iter().map(|n| format!(" ({n})")).collect::<String>()));
    }
    out.join("\n")
}
/// What is true and on what grounds, and what the programs reported at their last run.
fn standing(c: &Checker) -> String {
    let mut out: Vec<String> = c.nodes.keys().filter(|i| c.truth.has(i)).map(|i| format!("- {i}: {}", c.rests(i))).collect();
    for (i, p) in c.paper.programs.iter() {
        let Some(s) = c.states.get(i) else { continue };
        out.push(if s.status != "fresh" {
            format!("- {i} (`{}`): {}", command(p), s.note)
        } else {
            let grid = || s.grid.as_ref().map_or(Json::Null, |g| Json::Arr(g.iter().map(|r| r.clone().into()).collect()));
            let got = if s.values.empty() { grid() } else { s.values.clone() };
            format!("- {i} ran `{}` and reported: {}", command(p), cut(&got.python(), 0, 3000))
        });
    }
    if out.is_empty() {
        "Nothing yet.".into()
    } else {
        out.join("\n")
    }
}
pub fn compose(c: &Checker, name: &str, text: &str, instruction: &str, focus: &[String]) -> String {
    let target = if focus.is_empty() { String::new() } else { format!("\nAbout: {}", focus.join(", ")) };
    format!(
        "# Request\n\n{instruction}{target}\n\n# Findings of the checker\n\n{}\n\n# What holds, and on what grounds\n\n{}\n\n# Paper ({name})\n\n<manuscript>\n{text}</manuscript>\n",
        report(c),
        standing(c)
    )
}
/// A request that explains itself, to be pasted into any assistant.
pub fn standalone(prompt: &str) -> String {
    format!("{GUIDE}\n{prompt}\n# How to reply\n\nFirst say briefly what you changed and why. Then give the whole revised source in a single code block that starts with ```latex.\n")
}
/// The explanation and the source from a pasted reply.
pub fn read_reply(reply: &str) -> (String, String) {
    let t = ch(&format!("{reply}\n"));
    let mut best: Option<(usize, usize, String)> = None;
    for m in re!(r"^```[^\n]*\n(.*?)^```", "sm").all(&t, 0) {
        if best.as_ref().is_none_or(|b| len(&m.s(1)) > len(&b.2)) {
            best = Some((m.start(), m.end(), m.s(1)));
        }
    }
    let Some((a, b, text)) = best else { return ("Pasted text".into(), format!("{}\n", strip(reply))) };
    let said = st(&t[..a]) + &cut(reply, b, usize::MAX);
    (if strip(&said).is_empty() { "Pasted text".into() } else { strip(&said).into() }, text)
}
