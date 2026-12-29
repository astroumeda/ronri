//! LaTeX: typesetting a paper, bringing every complaint back to a line of the source, and showing the pages.
use super::system::{self, native};
use super::{Done, Folder};
use crate::app::Store;
use crate::json::Json;
use crate::parts::{absolute, printable, Disk};
use crate::text::*;
use crate::re;
use std::process::Command;

const PAGES_JS: &str = include_str!("pages.js");

fn find_tex(name: &str) -> Option<std::path::PathBuf> {
    system::which(name, if cfg!(windows) { &[] } else { &["/Library/TeX/texbin"] })
}
/// A path for TeX, where a backslash begins a command: with / on Windows too.
fn show(p: &str) -> String {
    let p = native(p).to_string_lossy().into_owned();
    if cfg!(windows) { p.replace('\\', "/") } else { p }
}
/// What the programs of MiKTeX call the same options, by its manual. LuaTeX does not know the last one.
fn options(miktex: bool, name: &str) -> &'static [&'static str] {
    match miktex {
        true => &["--disable-write18", "--interaction=nonstopmode", "--c-style-errors", "--synctex=1", "--max-print-line=10000"][..if name == "lualatex" { 4 } else { 5 }],
        false => &["-no-shell-escape", "-interaction=nonstopmode", "-file-line-error", "-synctex=1"],
    }
}
fn engine_for(t: &str) -> String {
    let said = re!(r"^%\s*!TEX\s+(?:TS-)?program\s*=\s*(\w+)", "mi").search(t).map(|m| m.s(1).to_lowercase());
    let other = || if re!(r"luatexja|ltj[a-z]*article|fontspec|unicode-math|\\directlua|[ぁ-んァ-ヶ一-龥가-힣]").is(t) { "lualatex" } else { "pdflatex" }.to_string();
    said.filter(|x| matches!(x.as_str(), "pdflatex" | "lualatex" | "xelatex")).unwrap_or_else(other)
}
fn diag(level: &str, code: &str, msg: String, line: usize, notes: Vec<String>) -> Json {
    obj! {"level": level, "code": code, "msg": msg, "line": line, "notes": notes, "nodes": Json::Arr(vec![]), "fixes": Json::Arr(vec![])}
}

/// Typeset text as if it were the content of path. Gives the PDF, if there is one, and what LaTeX complained about.
pub fn compile(path: &str, text: &str, build: &str, full: bool) -> Done<(Option<String>, Vec<Json>)> {
    let name = engine_for(text);
    let engine = find_tex(&name).ok_or(format!("{name} was not found. Install a TeX distribution such as {}", if cfg!(target_os = "macos") { "MacTeX" } else if cfg!(windows) { "MiKTeX or TeX Live" } else { "TeX Live" }))?;
    let (folder, pdf) = (folder(&absolute(path)), joined(build, "paper.pdf"));
    let mut disk = Folder;
    // on the first line, so that no line number changes
    let source = format!("{}{}", if full { "\\PassOptionsToPackage{full}{ronri}" } else { "" }, printable(text));
    disk.put(&joined(build, "paper.tex"), source.into_bytes(), 0.0)?;
    let style = joined(build, "style");
    disk.put(&joined(&style, "ronri.sty"), crate::app::STYLE.to_vec(), 0.0)?;
    if Folder.is_file(&pdf) {
        disk.remove(&pdf)?;
    }
    let step = |tool: &std::path::Path, args: &[String], at: &str| -> Done<String> {
        let mut c = Command::new(tool);
        let by = if cfg!(windows) { ";" } else { ":" };
        c.args(args).current_dir(native(at)).env("max_print_line", "10000"); // keep each message on one line
        c.env("PATH", format!("{}{by}{}", system::user_path(), tool.parent().map_or("".into(), |p| p.to_string_lossy())));
        for k in ["TEXINPUTS", "BIBINPUTS", "BSTINPUTS"] {
            let had = std::env::var(k).unwrap_or_default();
            c.env(k, [".", &show(&folder), &show(&style), &had, ""].join(by));
        }
        let (_, out) = system::output(&mut c, 180.0).ok_or(format!("{} did not finish within three minutes, or could not be started", tool.file_stem().unwrap_or_default().to_string_lossy()))?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    };
    let aux = || ["aux", "toc", "out", "bbl"].iter().flat_map(|x| Folder.read(&joined(build, &format!("paper.{x}"))).unwrap_or_default()).collect::<Vec<u8>>();
    let mut diags = vec![];
    let miktex = cfg!(windows) && engine.to_string_lossy().to_lowercase().contains("miktex");
    let args: Vec<String> = options(miktex, &name).iter().map(|x| x.to_string()).chain([format!("{}-output-directory={}", if miktex { "-" } else { "" }, show(build)), show(&joined(build, "paper.tex"))]).collect();
    for turn in 0..4 {
        let before = aux();
        step(&engine, &args, &folder)?;
        let after = aux();
        if turn == 0 {
            let tool = if Folder.is_file(&joined(build, "paper.bcf")) {
                find_tex("biber")
            } else if String::from_utf8_lossy(&after).contains("\\bibdata") {
                find_tex("bibtex")
            } else {
                None
            };
            if let Some(tool) = tool {
                for line in super::run::lines(&step(&tool, &["paper".into()], build)?) {
                    if re!(r"(?:WARN - |ERROR - |Warning--|I couldn't open|I didn't find)(.*)").mat(&line).is_some() {
                        let level = if line.contains("couldn't") || line.starts_with("ERROR") { "error" } else { "warning" };
                        diags.push(diag(level, "bibliography", line.replace("Warning--", "").replace("WARN - ", "").replace("ERROR - ", ""), place(text, &line), vec![]));
                    }
                }
                if aux() != before {
                    continue;
                }
            }
        }
        if aux() == before {
            break;
        }
    }
    let log = Folder.read(&joined(build, "paper.log")).map_or(String::new(), |x| String::from_utf8_lossy(&x).into_owned());
    let mut all = read_log(&if miktex && name == "lualatex" { uncut(&log) } else { log }, text);
    all.extend(diags);
    Ok((Folder.is_file(&pdf).then_some(pdf), all))
}

/// The line that mentions the name quoted in a message.
fn place(text: &str, message: &str) -> usize {
    let m = ch(message);
    let keys = re!("[`\"“']([^'\"”]+)['\"”]").all(&m, 0).into_iter().chain(re!(r#"entry for "?([\w:.\-]+)"#).all(&m, 0)).map(|m| m.s(1)).collect::<Vec<_>>();
    for key in keys {
        for (a, _) in text.match_indices('{') {
            let Some(b) = text[a..].find('}') else { break };
            if text[a..a + b].contains(&key) {
                return text[..a].matches('\n').count() + 1;
            }
        }
    }
    0
}
/// The LuaTeX of MiKTeX cannot be told to keep a message on one line. It cuts at 79 bytes, or up to two beside that around a letter
/// of several bytes. A line that only happens to be that long gains the next one, which hides nothing: a message is found inside a line.
fn uncut(log: &str) -> String {
    let mut out = String::with_capacity(log.len());
    for line in log.replace("\r\n", "\n").split('\n') {
        out.push_str(line);
        if !(77..=80).contains(&line.len()) {
            out.push('\n');
        }
    }
    out
}
fn read_log(log: &str, text: &str) -> Vec<Json> {
    let log = log.replace("\r\n", "\n");
    let all: Vec<&str> = log.split(['\n', '\r']).collect();
    let mut out: Vec<Json> = vec![];
    let mut add = |level: &str, code: &str, msg: String, line: usize, notes: Vec<String>| {
        if !out.iter().any(|d| d.get("code").str() == Some(code) && d.get("msg").str() == Some(&msg) && d.get("line").int() == Some(line as i64)) {
            out.push(diag(level, code, msg, line, notes));
        }
        level == "error"
    };
    let number = |t: String| t.parse().unwrap_or(0);
    let mut failed = false;
    for (i, x) in all.iter().enumerate() {
        if let Some(m) = re!(r"(.*?paper\.tex):(\d+): (.*)").mat(x).or_else(|| re!(r"()()! (.*)").mat(x)).filter(|m| !m.s(3).starts_with(" ==>")) {
            let msg = re!(r"^LaTeX Error: ").sub(&m.s(3), "").trim_end_matches('.').to_string();
            if failed && re!(r"Emergency stop|\s*==>").mat(&msg).is_some() {
                continue;
            }
            let hint = all[i + 1..].iter().take(11).find(|y| re!(r"l\.\d+ ").mat(y).is_some()).copied().unwrap_or("");
            let at = if m.s(2).is_empty() { re!(r"l\.(\d+)").mat(hint).map_or(0, |m| number(m.s(1))) } else { number(m.s(2)) };
            let tail = strip(&re!(r"^l\.\d+ ").sub(hint, "")).to_string();
            let notes = if tail.is_empty() { vec![] } else { vec![format!("at: {}", cut(&tail, len(&tail).saturating_sub(90), len(&tail)))] };
            let at = if at > 0 { at } else { place(text, &msg) };
            failed |= add("error", "latex", msg, at, notes);
        } else if let Some(m) = re!(r"(?:LaTeX|Package \w+) Warning: ((?:Reference|Citation) .*?) (?:on page \d+ )?undefined(?: on input line (\d+))?").mat(x) {
            let at = if m.has(2) { number(m.s(2)) } else { place(text, x) };
            add("warning", "latex", format!("{} is undefined", m.s(1)), at, vec![]);
        } else if let Some(m) = re!(r"Overfull \\hbox \(([\d.]+)pt too wide\).*? at lines (\d+)").mat(x) {
            let wide: f64 = m.s(1).parse().unwrap_or(0.0);
            if wide > 10.0 {
                add("warning", "overfull", format!("a line sticks out of the margin by {wide:.0}pt"), number(m.s(2)), vec![]);
            }
        }
    }
    out
}

/// Draws the pages with what the system has: PDFKit on a Mac, else Ghostscript.
pub fn pages(pdf: &str, stem: &str, scale: f64, first: usize, last: usize) -> Done<Vec<(f64, f64)>> {
    let number = |x: &Json| match x {
        Json::Num(x) => *x,
        x => x.int().unwrap_or(0) as f64,
    };
    if cfg!(target_os = "macos") {
        let mut c = Command::new("/usr/bin/osascript");
        c.args(["-l", "JavaScript", "-e", PAGES_JS, pdf, stem, &repr(scale), &first.to_string(), &last.to_string()]);
        let got = system::output(&mut c, 120.0).and_then(|x| Json::read(strip(&String::from_utf8_lossy(&x.1))));
        return match got {
            Some(Json::Arr(x)) => Ok(x.iter().map(|s| (number(&s.arr()[0]), number(&s.arr()[1]))).collect()),
            _ => Err("the PDF could not be drawn".into()),
        };
    }
    let gs = ["gs", "gswin64c", "mgs"].iter().find_map(|x| system::which(x, &[])).ok_or("showing pages needs Ghostscript")?;
    let mut c = Command::new(gs);
    c.args(["-q", "-dSAFER", "-dBATCH", "-dNOPAUSE", "-sDEVICE=png16m", &format!("-dFirstPage={first}"), &format!("-dLastPage={last}"), &format!("-r{}", 72.0 * scale), "-dTextAlphaBits=4", "-dGraphicsAlphaBits=4", &format!("-sOutputFile={}-{}.png", show(stem), if first == last { first.to_string() } else { "%d".into() }), &show(pdf)]);
    system::output(&mut c, 180.0).ok_or("the PDF could not be drawn")?;
    let mut out = vec![];
    while let Some(x) = (first + out.len() <= last).then(|| Folder.read(&format!("{stem}-{}.png", first + out.len()))).flatten().filter(|x| x.len() > 24) {
        let side = |k: usize| u32::from_be_bytes(x[k..k + 4].try_into().unwrap()) as f64 / scale;
        out.push((side(16), side(20)));
    }
    Ok(out)
}

fn synctex(args: &[String], build: &str) -> Vec<Vec<(String, String)>> {
    let Some(tool) = find_tex("synctex") else { return vec![] };
    let got = system::output(Command::new(tool).args(args).current_dir(native(build)), 20.0).map_or(String::new(), |x| String::from_utf8_lossy(&x.1).into_owned());
    let mut out: Vec<Vec<(String, String)>> = vec![];
    for line in super::run::lines(&got) {
        let (k, _, v) = partition(&line, ":");
        if k == "Output" {
            out.push(vec![]);
        } else if let Some(x) = out.last_mut() {
            x.push((k.into(), v.into()));
        }
    }
    out
}
fn val(x: &[(String, String)], k: &str) -> Option<String> {
    x.iter().rev().find(|x| x.0 == k).map(|x| x.1.clone())
}
/// Where a line of the source stands on the pages.
pub fn to_page(build: &str, line: i64) -> Vec<Json> {
    let at = show(&joined(build, "paper.tex"));
    let got = synctex(&["view".into(), "-i".into(), format!("{line}:0:{at}"), "-o".into(), "paper.pdf".into()], build);
    let f = |r: &[(String, String)], k: &str| val(r, k).and_then(|x| strip(&x).parse::<f64>().ok()).unwrap_or(0.0);
    got.iter().filter(|r| val(r, "H").is_some()).map(|r| obj! {"page": f(r, "Page") as i64, "x": f(r, "h"), "y": f(r, "v") - f(r, "H"), "w": f(r, "W"), "h": f(r, "H")}).collect()
}
/// The line of the source behind a place on a page.
pub fn to_line(build: &str, page: i64, x: f64, y: f64) -> i64 {
    let got = synctex(&["edit".into(), "-o".into(), format!("{page}:{}:{}:paper.pdf", repr(x), repr(y))], build);
    got.iter().find(|r| val(r, "Input").is_some_and(|x| x.ends_with("paper.tex"))).and_then(|r| val(r, "Line")).and_then(|x| strip(&x).parse().ok()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn messages_cut_by_luatex() {
        // as LuaTeX wrote them, in folders with long names
        for log in [
            "\n/private/tmp/a-folder-1/s/743843512400/scratchpad/lualine/論文 の とても \nながい なまえの ふぉるだに ある にほんごの ろんぶん で\nす よ/paper.tex:3: Undefined control sequence.\nl.3 Here \\undefinedhere\n                        it is.\n",
            "\r\n/private/tmp/a-folder-1/s/743843512400/scratchpad/lualine/aé論 b 文書 long n\r\name long name long name long name long name x/paper.tex:3: Undefined control seq\r\nuence.\r\nl.3 Here \\undefinedhere\r\n",
        ] {
            let got = super::read_log(&super::uncut(log), "");
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].get("msg").str(), Some("Undefined control sequence"));
            assert_eq!(got[0].get("line").int(), Some(3));
            assert_eq!(got[0].get("notes").arr()[0].str(), Some("at: Here \\undefinedhere"));
        }
    }
}
