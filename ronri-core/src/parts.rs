//! A paper in several files, read and edited as one text.
//!
//!     \input{sections/intro} %%% from here: sections/intro.tex
//!     ...
//!     %%% to here: sections/intro.tex
//!
//! The two marks exist only while the paper is open. On disk every file stays as it is.
use crate::re;
use crate::re::{Re, M};
use crate::tex::mask;
use crate::text::*;
use std::collections::{HashMap, HashSet};

pub const BEGIN: &str = "%%% from here: ";
pub const END: &str = "%%% to here: ";
const MOST: usize = 10_000_000;

/// Where files come from: the disk, or what a browser holds in memory.
pub trait Disk {
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    fn is_file(&self, path: &str) -> bool;
    /// The path with symbolic links followed.
    fn real(&self, path: &str) -> String;
    /// What lies in a folder, and whether each of it is a folder itself.
    fn list(&self, path: &str) -> Vec<(String, bool)>;
    /// Is it a link to something elsewhere? A search through the folder of papers does not follow one, which could lead out of it.
    fn link(&self, _path: &str) -> bool {
        false
    }
    /// May the file be run as it is?
    fn executable(&self, path: &str) -> bool;
    /// The SHA-256 of a file.
    fn digest(&self, path: &str) -> String {
        crate::code::sha256(&self.read(path).unwrap_or_default())
    }
}
pub struct Real;
impl Disk for Real {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(path).ok()
    }
    fn is_file(&self, path: &str) -> bool {
        std::path::Path::new(path).is_file()
    }
    fn real(&self, path: &str) -> String {
        std::fs::canonicalize(path).map_or(path.into(), |p| p.to_string_lossy().into_owned())
    }
    fn list(&self, path: &str) -> Vec<(String, bool)> {
        std::fs::read_dir(path).into_iter().flatten().flatten().map(|x| (x.file_name().to_string_lossy().into_owned(), x.path().is_dir())).collect()
    }
    #[cfg(unix)]
    fn executable(&self, path: &str) -> bool {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 > 0)
    }
    #[cfg(not(unix))]
    fn executable(&self, path: &str) -> bool {
        path.to_lowercase().ends_with(".exe")
    }
}
/// Files by their whole path.
#[derive(Default)]
pub struct Memory(pub HashMap<String, Vec<u8>>);
impl Disk for Memory {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0.get(&normal(path)).cloned()
    }
    fn is_file(&self, path: &str) -> bool {
        self.0.contains_key(&normal(path))
    }
    fn real(&self, path: &str) -> String {
        normal(path)
    }
    fn list(&self, path: &str) -> Vec<(String, bool)> {
        let at = joined(&normal(path), "");
        let mut out: Vec<(String, bool)> = self.0.keys().filter_map(|k| k.strip_prefix(&at)).map(|k| k.split_once('/').map_or((k.into(), false), |x| (x.0.into(), true))).collect();
        out.sort();
        out.dedup();
        out
    }
    fn executable(&self, _: &str) -> bool {
        false
    }
}
pub fn absolute(path: &str) -> String {
    if path.starts_with('/') {
        return normal(path);
    }
    let here = std::env::current_dir().map_or("/".into(), |p| p.to_string_lossy().into_owned());
    normal(&joined(&here, path))
}

pub fn input() -> &'static Re {
    re!(r"\\(input|include)(?![a-zA-Z@])(?:\s*\{([^{}]*)\}|[ \t]+([\w./\-]+))")
}
fn asked(m: &M) -> String {
    m.opt(2).filter(|x| !x.is_empty()).unwrap_or_else(|| m.s(3))
}
fn from(line: &str) -> Option<M<'static>> {
    line.contains(BEGIN).then(|| re!(r"^(.*?) ?%%% from here: (\S.*)$").mat(line)).flatten()
}
fn to(line: &str) -> Option<M<'static>> {
    line.contains(END).then(|| re!(r"^\s*%%% to here: (\S.*?)\s*$").mat(line)).flatten()
}

/// The name of a file next to the paper or below it, or "" for any other.
fn tidy(name: &str) -> String {
    let rel = normal(strip(name).trim_matches('"'));
    if strip(name).is_empty() || rel.starts_with(['/', '~']) || rel.split('/').any(|x| x.starts_with('.')) || rel.contains(['\\', '\0', ':']) {
        return String::new();
    }
    rel
}

/// The file that \input{name} reads, its text, and why it cannot be opened as a part of the paper.
fn find(name: &str, path: &str, disk: &dyn Disk) -> (String, Option<String>, String) {
    let rel = tidy(name);
    if rel.is_empty() {
        return (rel, None, "it lies outside the folder of the paper".into());
    }
    let folder = folder(&absolute(path));
    let root = disk.real(&folder);
    let inside = |file: &str| {
        let full = disk.real(&joined(&folder, file));
        (full.starts_with(&format!("{}/", root.trim_end_matches('/'))) && disk.is_file(&full)).then(|| disk.read(&full)).flatten()
    };
    let tries = if rel.ends_with(".tex") { vec![rel] } else { vec![format!("{rel}.tex"), rel] };
    for file in tries {
        let Some(data) = inside(&file) else { continue };
        if !file.ends_with(".tex") {
            return (file, None, "other".into()); // a drawing or a list of macros
        }
        let long = data.len() > MOST;
        let Ok(text) = String::from_utf8(data) else {
            return (file, None, "it is not UTF-8".into());
        };
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text).replace("\r\n", "\n");
        if long {
            return (file, None, "it is too long".into());
        }
        if text.contains(BEGIN) || text.contains(END) {
            return (file, None, "it holds marks of Ronri itself".into());
        }
        let clean = mask(&ch(&text));
        let odd = re!(r"\\(endinput|documentclass|(?:begin|end)\s*\{document\})").find(&clean, 0).map(|m| m.s(0));
        return match odd {
            Some(o) => (file, None, format!("it contains {o}")),
            None => (file, Some(text), String::new()),
        };
    }
    (String::new(), None, "missing".into())
}

/// The text for LaTeX: the parts are in place already, so nothing is read again. No line moves.
pub fn printable(text: &str) -> String {
    if !text.contains(BEGIN) {
        return text.into();
    }
    let mark = |page: bool| if page { "\\clearpage" } else { "%" }.to_string();
    let mut stack: Vec<bool> = vec![];
    let line = |line: &str| {
        if let Some(m) = from(line) {
            stack.push(input().find(&mask(&ch(&m.s(1))), 0).is_some_and(|m| m.s(1) == "include"));
            mark(*stack.last().unwrap())
        } else if !stack.is_empty() && to(line).is_some() {
            mark(stack.pop().unwrap())
        } else {
            line.into()
        }
    };
    text.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

/// The line of an \input, and whether there is nothing else on it.
fn alone(clean: &[char], m: &M) -> (usize, usize, bool) {
    let a = clean[..m.start()].iter().rposition(|c| *c == '\n').map_or(0, |k| k + 1);
    let b = clean[m.end()..].iter().position(|c| *c == '\n').map_or(clean.len(), |k| m.end() + k);
    (a, b, strip(&st(&clean[a..b])) == strip(&m.s(0)))
}

/// Open every \input and \include that is not open yet.
pub fn join(path: &str, text: &str, disk: &dyn Disk) -> String {
    fn unfold(t: &str, path: &str, disk: &dyn Disk, seen: &mut HashSet<String>, size: &mut usize) -> String {
        let t = ch(t);
        let clean = mask(&t);
        let (mut out, mut at) = (String::new(), 0);
        for m in input().all(&clean, 0) {
            let (a, b, whole) = alone(&clean, &m);
            if !whole || st(&t[a..b]).contains(BEGIN) {
                continue;
            }
            let (file, Some(body), _) = find(&asked(&m), path, disk) else { continue };
            let n = len(&body);
            if seen.contains(&file) || *size + n > MOST {
                continue;
            }
            seen.insert(file.clone());
            *size += n;
            let body = unfold(&body, path, disk, seen, size);
            out.extend(&t[at..b]);
            out += &format!(" {BEGIN}{file}\n{body}{}{END}{file}", if body.is_empty() || body.ends_with('\n') { "" } else { "\n" });
            at = b;
        }
        out.extend(&t[at..]);
        out
    }
    if !text.contains("\\in") {
        return text.into();
    }
    let mut seen: HashSet<String> = segments(text).into_iter().map(|s| s.0).chain([filename(path).to_string()]).collect();
    unfold(text, path, disk, &mut seen, &mut len(text))
}

/// The main file and its parts, as they are written on disk; or what is wrong with the marks, and on which line.
pub fn split(text: &str) -> Result<(String, Vec<(String, String)>), (String, usize)> {
    if !text.contains(BEGIN) && !text.contains(END) {
        return Ok((text.into(), vec![]));
    }
    let mut parts: Vec<(String, String)> = vec![];
    let mut stack: Vec<(String, Vec<String>, usize)> = vec![(String::new(), vec![], 0)];
    for (no, line) in text.split('\n').enumerate().map(|(i, l)| (i + 1, l)) {
        if let Some(m) = from(line) {
            let file = strip(&m.s(2)).to_string();
            let Some(a) = input().find(&mask(&ch(&m.s(1))), 0).map(|a| asked(&a)) else {
                return Err((format!("the \\input that reads {file} is gone, but its text is still here"), no));
            };
            if tidy(&file).is_empty() || !file.ends_with(".tex") {
                return Err((format!("{file} cannot be a part of this paper"), no));
            }
            let name = tidy(&a);
            if file != name && file != format!("{name}.tex") {
                return Err((format!("this line now asks for {a}, but the text below it belongs to {file}"), no));
            }
            if parts.iter().any(|p| p.0 == file) || stack.iter().any(|s| s.0 == file) {
                return Err((format!("{file} is open twice"), no));
            }
            stack.last_mut().unwrap().1.push(m.s(1));
            stack.push((file, vec![], no));
        } else if let Some(e) = to(line) {
            let file = &stack.last().unwrap().0;
            if e.s(1) != *file {
                let why = if file.is_empty() { "the line that begins it is gone".into() } else { format!("the open part is {file}") };
                return Err((format!("this line ends {}, but {why}", e.s(1)), no));
            }
            let (file, lines, _) = stack.pop().unwrap();
            parts.push((file, lines.join("\n") + if lines.is_empty() { "" } else { "\n" }));
        } else {
            stack.last_mut().unwrap().1.push(line.into());
        }
    }
    if stack.len() > 1 {
        let s = stack.last().unwrap();
        return Err((format!("the line that ends {} is gone", s.0), s.2));
    }
    Ok((stack[0].1.join("\n"), parts))
}

/// Stretches of lines that come from one file: file ("" is the main one), first and last line here, first line there.
pub fn segments(text: &str) -> Vec<(String, usize, usize, usize)> {
    if !text.contains(BEGIN) {
        return vec![];
    }
    type Open = Vec<(String, usize)>;
    let mut stack: Open = vec![(String::new(), 1)];
    let (mut out, mut a, mut no) = (vec![], 1, 0);
    let close = |out: &mut Vec<_>, stack: &mut Open, a: &mut usize, last: usize| {
        if last >= *a {
            let s = stack.last_mut().unwrap();
            out.push((s.0.clone(), *a, last, s.1));
            s.1 += last + 1 - *a;
        }
        *a = last + 1;
    };
    for line in text.split('\n') {
        no += 1;
        if let Some(m) = from(line) {
            close(&mut out, &mut stack, &mut a, no);
            stack.push((strip(&m.s(2)).into(), 1));
        } else if stack.len() > 1 && to(line).is_some() {
            close(&mut out, &mut stack, &mut a, no - 1);
            let s = stack.pop().unwrap();
            out.push((s.0, no, no, s.1.saturating_sub(1).max(1))); // the mark itself counts as the end of its file
            a = no + 1;
        }
    }
    close(&mut out, &mut stack, &mut a, no);
    out
}

/// Why an \input in this text is not open: the file and the reason. Both are empty if it will be opened.
pub fn trouble(path: &str, text: &str, clean: &[char], at: usize, disk: &dyn Disk) -> (String, String) {
    let Some(m) = input().at(clean, at) else { return Default::default() };
    let (file, body, why) = find(&asked(&m), path, disk);
    if body.is_none() {
        return (file, why);
    }
    if file == filename(path) || segments(text).iter().any(|s| s.0 == file) {
        return (file, "it is read more than once".into());
    }
    if alone(clean, &m).2 {
        Default::default()
    } else {
        (file, "it shares its line with other text".into())
    }
}
