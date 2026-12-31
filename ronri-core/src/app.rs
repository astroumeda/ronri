//! What the page asks for, answered from files held in memory: papers, versions, requests and proposals.
//! The program around it (a browser) keeps the files, tells the time, and brings random digits.
use crate::check::{check, Checker};
use crate::code::{sha256, states};
use crate::convert::{template, to_tex};
use crate::edit::{hunks, merge, texts, Editor};
use crate::json::Json;
use crate::map::Map;
use crate::model::*;
use crate::parser::parse;
use crate::parts::{join, segments, split, Disk};
use crate::revise::Comparison;
use crate::text::*;
use crate::truth::wording;
use crate::view::view;
use crate::{adopt, claude, code, digits, levels, re, story, tex, whatif};
use std::collections::{BTreeMap, BTreeSet, HashSet};

type Done<T> = Result<T, String>;
pub const STYLE: &[u8] = include_bytes!("ronri.sty");
/// What earlier versions put next to a paper.
const OLD_STYLES: &[&str] = &["5bfd076735aa12f12faca6b90adb8b34436a6bf601b0dd65e376b6231615fcfb", "acd7e9d5a4021d19a428bb966f48b0827dcfdde3d39769b32ba51ec5862b32ca"];
const SCRIPT: &str = r#""""Results for the paper. Whatever is printed here as JSON can be used in it by name."""
import json

result = {"difference": 6.6}
print(json.dumps(result))
"#;

/// Files by their whole path, with the time of their last change in seconds, and which were touched since the last look.
#[derive(Default)]
pub struct Files {
    pub all: BTreeMap<String, (Vec<u8>, f64)>,
    pub touched: BTreeSet<String>,
}
impl Disk for Files {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.all.get(&normal(path)).map(|x| x.0.clone())
    }
    fn is_file(&self, path: &str) -> bool {
        self.all.contains_key(&normal(path))
    }
    fn real(&self, path: &str) -> String {
        normal(path)
    }
    fn list(&self, path: &str) -> Vec<(String, bool)> {
        let at = joined(&normal(path), "");
        let mut out: Vec<(String, bool)> = vec![];
        for k in self.all.range(at.clone()..).map(|x| x.0).take_while(|k| k.starts_with(&at)) {
            let rest = &k[at.len()..];
            let one = rest.split_once('/').map_or((rest.to_string(), false), |x| (x.0.to_string(), true));
            if !out.contains(&one) {
                out.push(one);
            }
        }
        out
    }
    fn executable(&self, _: &str) -> bool {
        false
    }
}

/// A place that keeps files and can be written to.
pub trait Store: Disk {
    /// when it was last changed, in seconds
    fn time(&self, path: &str) -> f64;
    fn put(&mut self, path: &str, data: Vec<u8>, now: f64) -> Done<()>;
    fn remove(&mut self, path: &str) -> Done<()>;
}
impl Store for Files {
    fn time(&self, path: &str) -> f64 {
        self.all.get(path).map_or(0.0, |x| x.1)
    }
    fn put(&mut self, path: &str, data: Vec<u8>, now: f64) -> Done<()> {
        self.touched.insert(path.into());
        self.all.insert(path.into(), (data, now));
        Ok(())
    }
    fn remove(&mut self, path: &str) -> Done<()> {
        self.touched.insert(path.into());
        self.all.remove(path);
        Ok(())
    }
}

pub struct App<F: Store = Files> {
    pub root: String,
    pub files: F,
    /// the local time, 2026-12-29T09:30:00, and in seconds
    pub now: String,
    pub time: f64,
    /// random hexadecimal digits, new for every request
    pub rand: String,
}

pub fn digest(text: &str) -> String {
    sha256(text.as_bytes())[..16].into()
}
fn text<'a>(b: &'a Json, k: &str) -> &'a str {
    b.get(k).str().unwrap_or("")
}
pub fn base64(data: &[u8]) -> String {
    let set = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for c in data.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            out.push(if k <= c.len() { set[(v >> (18 - 6 * k)) as usize & 63] as char } else { '=' });
        }
    }
    out
}
fn unbase64(t: &str) -> Vec<u8> {
    let (mut out, mut v, mut bits) = (vec![], 0u32, 0);
    for c in t.bytes() {
        let d = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        v = v << 6 | d as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((v >> bits) as u8);
            v &= (1 << bits) - 1;
        }
    }
    out
}
fn parts_of(t: &str) -> Done<(String, Vec<(String, String)>)> {
    split(t).map_err(|(msg, line)| format!("line {line}: {msg}"))
}
pub fn join_views(mut a: Json, b: Json) -> Json {
    if let (Json::Obj(x), Json::Obj(y)) = (&mut a, b) {
        x.extend(y);
    }
    a
}

impl App {
    pub fn new(root: &str) -> App {
        App::over(root, Files::default())
    }
}
impl<F: Store> App<F> {
    pub fn over(root: &str, files: F) -> App<F> {
        App { root: normal(root), files, now: String::new(), time: 0.0, rand: String::new() }
    }
    fn put(&mut self, path: &str, data: Vec<u8>) -> Done<()> {
        self.files.put(&normal(path), data, self.time)
    }
    fn drop(&mut self, path: &str) -> Done<()> {
        let path = normal(path);
        if self.files.is_file(&path) {
            self.files.remove(&path)?;
        }
        Ok(())
    }

    // ---- the folder of papers ----
    /// A name is relative to the folder and may lie in a subfolder, but never outside or in a hidden one.
    pub fn path(&self, name: &str) -> Done<String> {
        let bad = |p: &str| p.is_empty() || p.starts_with('.') || p.contains(['\\', '\0', ':']);
        if !(name.ends_with(".tex") || name.ends_with(".ronri")) || name.split('/').any(bad) {
            return Err(format!("this file name cannot be used: {name}"));
        }
        let full = joined(&self.root, name);
        if !self.inside(&full) {
            return Err(format!("{name} is outside the folder"));
        }
        Ok(full)
    }
    /// Does it lie in the folder of papers, also when links are followed?
    pub fn inside(&self, full: &str) -> bool {
        self.files.real(full).starts_with(&joined(&self.files.real(&self.root), ""))
    }
    pub fn relative<'a>(&self, path: &'a str) -> &'a str {
        path.strip_prefix(&joined(&self.root, "")).unwrap_or(path)
    }
    pub fn side(&self, name: &str, more: &str) -> Done<String> {
        self.path(name)?;
        Ok(format!("{}/{}/{more}", joined(&self.root, ".ronri"), stem(name)))
    }
    pub fn read(&self, name: &str) -> Done<String> {
        let path = self.path(name)?;
        let data = self.files.read(&path).ok_or(format!("there is no {name}"))?;
        let t = String::from_utf8(data).map_err(|_| format!("{name} is not UTF-8. Convert it to UTF-8 first"))?;
        let t = t.strip_prefix('\u{FEFF}').unwrap_or(&t).replace("\r\n", "\n").replace('\r', "\n");
        Ok(self.whole(name, &path, t))
    }
    /// The text with the files it reads by \input in their places.
    fn whole(&self, name: &str, path: &str, t: String) -> String {
        if name.ends_with(".tex") {
            join(path, &t, &self.files)
        } else {
            t
        }
    }
    /// The text of a file, and whether its lines end as on Windows.
    fn on_disk(&self, path: &str) -> (Option<String>, bool) {
        let Some(raw) = self.files.read(path) else { return (None, false) };
        let windows = raw[..raw.len().min(100_000)].windows(2).any(|x| x == b"\r\n");
        let t = String::from_utf8_lossy(&raw).into_owned();
        (Some(t.strip_prefix('\u{FEFF}').unwrap_or(&t).replace("\r\n", "\n")), windows)
    }
    /// base is the digest of what the writer last saw. If the file has changed since, it is not overwritten.
    fn write(&mut self, name: &str, t: &str, base: Option<&str>) -> Done<String> {
        let path = self.path(name)?;
        let (main, parts) = parts_of(t)?;
        if self.files.is_file(&path) {
            match base {
                None => return Err(format!("{name} already exists")),
                Some("force") => {}
                Some(b) if digest(&self.read(name)?) != b => return Err("conflict".into()),
                _ => {}
            }
        }
        let open: HashSet<String> = if !parts.is_empty() && self.files.is_file(&path) { segments(&self.read(name)?).into_iter().map(|s| s.0).collect() } else { HashSet::new() };
        let mut todo = vec![];
        for (f, t) in parts {
            let full = self.path(self.relative(&normal(&joined(&folder(&path), &f))))?;
            if let (false, Some(was)) = (open.contains(&f), self.on_disk(&full).0) {
                if was != t && Some(was.as_str()) != t.strip_suffix('\n') {
                    return Err(format!("{f} exists already with another content, so nothing was saved. Rename that file first"));
                }
            }
            todo.push((full, false, t));
        }
        todo.push((path.clone(), true, main));
        for (full, first, t) in todo {
            let (was, windows) = self.on_disk(&full);
            let same = was.as_ref().is_some_and(|w| *w == t || !first && format!("{w}\n") == t);
            if !same {
                self.put(&full, if windows { t.replace('\n', "\r\n") } else { t }.into_bytes())?;
            }
        }
        self.style(&path)?;
        Ok(digest(&if name.ends_with(".tex") { self.read(name)? } else { t.into() }))
    }
    /// Put ronri.sty next to the paper, so that it also typesets without Ronri. A copy that somebody changed stays.
    pub fn style(&mut self, path: &str) -> Done<()> {
        let to = joined(&folder(path), "ronri.sty");
        if path.ends_with(".tex") && self.files.read(&to).is_none_or(|x| OLD_STYLES.contains(&sha256(&x).as_str())) {
            self.put(&to, STYLE.to_vec())?;
        }
        Ok(())
    }
    fn names(&self) -> Json {
        fn go(f: &dyn Disk, at: &str, depth: usize, out: &mut Vec<String>) {
            for (name, dir) in f.list(at) {
                let full = joined(at, &name);
                if name.starts_with('.') || dir && (name == "node_modules" || depth >= 3 || f.link(&full)) {
                    continue;
                }
                if dir {
                    go(f, &full, depth + 1, out);
                } else if name.ends_with(".ronri") || name.ends_with(".tex") && f.read(&full).is_some_and(|x| String::from_utf8_lossy(&x).contains("\\begin{document}")) {
                    out.push(full);
                }
            }
        }
        let mut all = vec![];
        go(&self.files, &self.root, 0, &mut all);
        all.sort_by(|a, b| self.files.time(b).total_cmp(&self.files.time(a)));
        Json::Arr(all.iter().map(|p| obj! {"name": self.relative(p), "time": self.files.time(p)}).collect())
    }

    // ---- what is kept beside a paper ----
    fn stamp(&self) -> String {
        let digits: String = self.now.chars().filter(|c| c.is_ascii_digit()).collect();
        format!("{}-{}-{}", &digits[..8.min(digits.len())], &digits[8.min(digits.len())..], &self.rand[..4.min(self.rand.len())])
    }
    fn kept(&self, folder: &str) -> Vec<Json> {
        let read = |x: &(String, bool)| self.files.read(&joined(folder, &x.0)).and_then(|d| String::from_utf8(d).ok()).and_then(|t| Json::read(&t));
        self.files.list(folder).iter().filter(|x| !x.1 && x.0.ends_with(".json")).filter_map(read).collect()
    }
    fn save_version(&mut self, name: &str, t: &str, label: &str) -> Done<()> {
        let id = self.stamp();
        let to = self.side(name, &format!("versions/{id}.json"))?;
        self.put(&to, obj! {"id": id, "time": &self.now, "label": label, "text": t}.show().into_bytes())
    }
    fn versions(&self, name: &str) -> Done<Vec<Json>> {
        Ok(self.kept(&self.side(name, "versions")?).into_iter().rev().collect())
    }
    pub fn propose(&mut self, name: &str, t: &str, summary: &str, source: &str) -> Done<()> {
        if !t.contains("\\begin{document}") || !t.contains("\\end{document}") {
            return Err("this is not a whole LaTeX paper: \\begin{document} ... \\end{document} is missing".into());
        }
        let t = self.whole(name, &self.path(name)?, t.into());
        parts_of(&t).map_err(|e| format!("{e}. The lines that begin with %%% and mark a file have to stay as they are"))?;
        let id = self.stamp();
        let item = obj! {"id": &id, "summary": summary, "source": source, "text": t, "base": digest(&self.read(name)?)};
        self.put(&self.side(name, &format!("proposals/{id}.json"))?, item.show().into_bytes())
    }
    fn proposals(&self, name: &str) -> Done<Vec<Json>> {
        Ok(self.kept(&self.side(name, "proposals")?))
    }
    /// How an ordinary paper could be marked up ("suggestion"), or a draft of its story ("story").
    pub fn suggest(&mut self, name: &str, mut got: Json, source: &str, what: &str) -> Done<()> {
        if let Json::Obj(x) = &mut got {
            x.retain(|x| x.0 != "source" && x.0 != "id");
            x.push(("source".into(), source.into()));
            x.push(("id".into(), self.rand[..8.min(self.rand.len())].into()));
        }
        self.put(&self.side(name, &format!("{what}.json"))?, got.show().into_bytes())
    }
    /// The whole path of a program that is named in a paper.
    pub fn script(&self, name: &str, file: &str) -> Done<String> {
        let full = normal(&joined(&folder(&self.path(name)?), file));
        if !self.inside(&full) || code::runner(&full).is_none() {
            return Err(format!("{file} is not a program in the folder of papers"));
        }
        Ok(full)
    }
    fn one(&self, name: &str, file: &str) -> Done<Json> {
        let data = self.files.read(&self.side(name, file)?).and_then(|d| String::from_utf8(d).ok());
        Ok(data.and_then(|t| Json::read(&t)).unwrap_or(Json::Null))
    }

    /// Something that is worked out from the paper as the page has it now.
    fn checked(&self, name: &str, source: &str, f: impl FnOnce(&Checker) -> Done<Json>) -> Done<Json> {
        let paper = parse(&self.path(name)?, Some(source), &[], &self.files).ok_or("the paper cannot be read")?;
        f(&check(&paper, &self.files))
    }

    // ---- requests ----
    /// Answers one request of the page.
    pub fn call(&mut self, what: &str, b: &Json) -> Done<Json> {
        let name = text(b, "name");
        let source = text(b, "text");
        let none = || Json::Obj(vec![]);
        let see = |app: &App<F>, t: &str| Ok(view(&app.path(name)?, t, &app.files));
        match what {
            "list" => Ok(obj! {"files": self.names(), "folder": &self.root, "examples": false}),
            "open" => {
                let t = self.read(name)?;
                Ok(join_views(obj! {"name": name, "hash": digest(&t)}, see(self, &t)?))
            }
            "new" => {
                let name = strip(name);
                let name = format!("{}.tex", name.strip_suffix(".tex").unwrap_or(name));
                let title = Some(text(b, "title")).filter(|t| !t.is_empty()).unwrap_or(stem(filename(&name))).to_string();
                self.write(&name, &template(&title), None)?;
                self.call("open", &obj! {"name": name})
            }
            "convert" => {
                let made = format!("{}.tex", name.strip_suffix(".ronri").ok_or(format!("this file name cannot be used: {name}"))?);
                let paper = parse(&self.path(name)?, None, &[], &self.files).ok_or(format!("there is no {name}"))?;
                self.write(&made, &to_tex(&paper), None)?;
                self.call("open", &obj! {"name": made})
            }
            "analyze" => see(self, source),
            "op" => {
                let mut ed = Editor::new(&self.path(name)?, source, &self.files);
                let mut focus = None;
                for op in b.get("ops").arr() {
                    focus = ed.apply(op)?.filter(|x| !x.is_empty()).or(focus);
                }
                Ok(join_views(obj! {"focus": focus}, see(self, &ed.text())?))
            }
            "save" => {
                let hash = self.write(name, source, b.get("base").str())?;
                Ok(obj! {"opened": hash != digest(source), "hash": hash})
            }
            "poll" => {
                let t = self.read(name)?;
                let paper = parse(&self.path(name)?, None, &[], &self.files).unwrap();
                let code = states(&paper, &self.files).iter().map(|(i, s)| (i.clone(), s.status.into())).collect();
                let ids: Vec<Json> = self.proposals(name)?.iter().map(|p| p.get("id").clone()).collect();
                let hint = self.one(name, "suggestion.json")?;
                Ok(obj! {"code": Json::Obj(code), "hash": digest(&t), "proposals": ids, "request": self.one(name, "request.json")?, "suggestion": text(&hint, "id"), "draft": text(&self.one(name, "story.json")?, "id")})
            }
            "add_file" => {
                let file = filename(text(b, "file")).replace(' ', "-");
                if re!(r"[\w][\w.\-]*\.(?:pdf|png|jpe?g|eps)", "i").full(&file).is_none() {
                    return Err("figures have to be PDF, PNG, JPEG or EPS files".into());
                }
                let (at, raw) = (folder(&self.path(name)?), unbase64(text(b, "data")));
                let (first, ext) = file.split_at(stem(&file).len());
                for k in 1.. {
                    let made = if k == 1 { file.clone() } else { format!("{first}-{k}{ext}") };
                    let full = joined(&at, &made);
                    match self.files.read(&full) {
                        Some(x) if x != raw => continue,
                        Some(_) => {}
                        None => self.put(&full, raw)?,
                    }
                    return Ok(obj! {"file": made});
                }
                unreachable!()
            }
            "picture" => {
                let clean = tex::mask(&ch(&self.read(name)?));
                let found = tex::image(&folder(&self.path(name)?), &clean, text(b, "image"), &self.files);
                let kind = |f: &str| match f[stem(f).len()..].to_lowercase().as_str() {
                    ".png" => Some("png"),
                    ".jpg" | ".jpeg" => Some("jpeg"),
                    _ => None,
                };
                let data = found.and_then(|f| Some((kind(&f)?, self.files.read(&f)?))).filter(|x| x.1.len() <= 12_000_000);
                Ok(obj! {"data": data.map_or(String::new(), |(k, d)| format!("data:image/{k};base64,{}", base64(&d)))})
            }
            "scripts" => {
                fn go(files: &dyn Disk, at: &str, depth: usize, out: &mut Vec<String>) {
                    let mut all = files.list(at);
                    all.sort();
                    for x in all.iter().filter(|x| !x.1 && !x.0.starts_with('.') && code::runner(&x.0).is_some()) {
                        out.push(joined(at, &x.0));
                    }
                    for x in all.iter().filter(|x| x.1 && depth < 3 && !x.0.starts_with('.') && !matches!(x.0.as_str(), "node_modules" | "venv" | "__pycache__") && !files.link(&joined(at, &x.0))) {
                        go(files, &joined(at, &x.0), depth + 1, out);
                    }
                }
                let at = folder(&self.path(name)?);
                let mut out = vec![];
                go(&self.files, &at, 0, &mut out);
                let out: Vec<String> = out.iter().take(60).map(|x| x.strip_prefix(&joined(&at, "")).unwrap_or(x).to_string()).collect();
                Ok(obj! {"files": out})
            }
            "new_script" => {
                let file = strip(text(b, "file"));
                let file = if file.len() == stem(file).len() { format!("{file}.py") } else { file.into() };
                let full = self.script(name, &file)?;
                if self.files.is_file(&full) {
                    return Err(format!("{file} already exists"));
                }
                self.put(&full, if full.ends_with(".py") { SCRIPT } else { "" }.into())?;
                Ok(obj! {"file": file})
            }
            "versions" => {
                let all: Vec<Json> = self.versions(name)?.iter().map(|v| obj! {"id": v.get("id").clone(), "time": v.get("time").clone(), "label": v.get("label").clone()}).collect();
                Ok(obj! {"versions": all, "commits": Json::Arr(vec![]), "github": obj! {"root": "", "on": false, "stale": false}})
            }
            "save_version" => {
                let label = strip(text(b, "label"));
                self.save_version(name, source, if label.is_empty() { "Unnamed version" } else { label })?;
                self.call("versions", b)
            }
            "version" => {
                let v = self.versions(name)?.into_iter().find(|v| v.get("id") == b.get("id")).ok_or("there is no such version")?;
                let was = text(&v, "text");
                Ok(join_views(obj! {"text": was, "label": v.get("label").clone()}, review(was, source, &self.path(name)?, &self.files)))
            }
            "proposals" => {
                let (now, path) = (digest(&self.read(name)?), self.path(name)?);
                let one = |p: &Json| {
                    let head = obj! {"id": p.get("id").clone(), "summary": p.get("summary").clone(), "source": p.get("source").clone(), "stale": text(p, "base") != now};
                    join_views(head, review(source, text(p, "text"), &path, &self.files))
                };
                Ok(obj! {"proposals": self.proposals(name)?.iter().map(one).collect::<Vec<_>>()})
            }
            "accept" => {
                let p = self.proposals(name)?.into_iter().find(|p| p.get("id") == b.get("id")).ok_or("that proposal is gone")?;
                self.save_version(name, source, "Before accepting a proposal (automatic)")?;
                let picks: Vec<i64> = b.get("picks").arr().iter().filter_map(|x| x.int()).collect();
                let new = merge(source, text(&p, "text"), &picks);
                self.call("reject", b)?;
                see(self, &new)
            }
            "reject" => {
                let id = text(b, "id");
                if re!(r"[0-9a-f\-]+").full(id).is_none() {
                    return Err("no such proposal".into());
                }
                self.drop(&self.side(name, &format!("proposals/{id}.json"))?)?;
                Ok(none())
            }
            "claude" => Ok(obj! {"cli": false, "connection": obj! {"path": "", "app": false, "connected": false, "broken": false}}),
            "ask" => {
                let ask = text(b, "instruction");
                if strip(ask).is_empty() {
                    return Err("write what you want Claude to do".into());
                }
                let paper = parse(&self.path(name)?, Some(source), &[], &self.files).unwrap();
                let c = check(&paper, &self.files);
                Ok(obj! {"prompt": claude::standalone(&claude::compose(&c, name, source, ask, &texts(b.get("focus"))))})
            }
            "paste" => {
                let (summary, t) = claude::read_reply(text(b, "reply"));
                self.propose(name, &t, &summary, "Pasted")?;
                Ok(none())
            }
            "withdraw" => {
                self.drop(&self.side(name, "request.json")?)?;
                Ok(none())
            }
            "adopt" => {
                let (path, got) = (self.path(name)?, self.one(name, "suggestion.json")?);
                let found = if got == Json::Null { adopt::guess(&path, source, &self.files) } else { got.clone() };
                Ok(join_views(obj! {"source": text(&got, "source"), "id": text(&got, "id")}, adopt::settle(&path, source, &found, &self.files)))
            }
            "adopt_ask" => {
                let paper = parse(&self.path(name)?, Some(source), &[], &self.files).unwrap();
                Ok(obj! {"prompt": adopt::request(name, source, &paper)})
            }
            "adopt_paste" => {
                self.suggest(name, adopt::read(text(b, "reply"))?, "a pasted reply", "suggestion")?;
                Ok(none())
            }
            "adopt_drop" => {
                self.drop(&self.side(name, "suggestion.json")?)?;
                Ok(none())
            }
            "adopt_apply" => {
                let new = adopt::adopt(&self.path(name)?, source, b.get("items"), b.get("links"), b.get("abstract"), &self.files)?;
                self.save_version(name, source, "Before marking up (automatic)")?;
                see(self, &new)
            }
            "numbers" => self.checked(name, source, |c| Ok(digits::listing(c))),
            "numbers_seen" => {
                let path = self.path(name)?;
                if let Some(x) = code::forget(&path, &self.files) {
                    self.put(&code::store(&path), x.python().into_bytes())?;
                }
                see(self, source)
            }
            "aside" => self.checked(name, source, |c| whatif::aside(c, text(b, "what"))),
            "aside_all" => self.checked(name, source, |c| Ok(obj! {"items": whatif::all_aside(c)})),
            "level" => self.checked(name, source, |c| {
                let rests = |i: &str| c.nodes.get(i).is_some_and(|n| matches!(n.kind.as_str(), "claim" | "conclusion" | "hypothesis")) && c.chosen.get(i).is_some_and(|g| g.1.iter().any(|a| !a.starts_with('?')));
                levels::chart(c, b.get("level").int().unwrap_or(0), &texts(b.get("open")), &|i| if rests(i) { 26 } else { 0 })
            }),
            "story" => {
                let got = self.one(name, "story.json")?;
                let head = obj! {"source": text(&got, "source"), "id": text(&got, "id")};
                self.checked(name, source, |c| Ok(join_views(head, if got == Json::Null { join_views(story::start(c), obj! {"lost": 0i64}) } else { story::settle(c, &got)? })))
            }
            "story_ask" => self.checked(name, source, |c| Ok(obj! {"prompt": story::standalone(&story::request(name, c)?)})),
            "story_paste" => {
                self.suggest(name, story::reply(b.get("reply"))?, "a pasted reply", "story")?;
                Ok(none())
            }
            "story_drop" => {
                self.drop(&self.side(name, "story.json")?)?;
                Ok(none())
            }
            "parts" => {
                // everything the paper needs, to take it along
                let (path, t) = (self.path(name)?, self.read(name)?);
                let (at, clean) = (folder(&path), tex::mask(&ch(&t)));
                let paper = parse(&path, Some(&t), &[], &self.files).unwrap();
                let mut want: Vec<String> = segments(&t).into_iter().map(|s| s.0).filter(|f| !f.is_empty()).collect();
                want.push("ronri.sty".into());
                let list = |x: &str| x.split(',').map(|x| strip(x).to_string()).filter(|x| !x.is_empty()).collect::<Vec<_>>();
                for m in re!(r"\\(bibliography|addbibresource|bibliographystyle|documentclass|usepackage)\s*(?:\[[^\]]*\])?\s*\{([^{}]*)\}").all(&clean, 0) {
                    let ext = match m.s(1).as_str() {
                        "bibliographystyle" => ".bst",
                        "documentclass" => ".cls",
                        "usepackage" => ".sty",
                        _ => ".bib",
                    };
                    want.extend(list(&m.s(2)).into_iter().map(|x| if x.ends_with(ext) { x } else { x + ext }));
                }
                for p in paper.programs.values() {
                    want.push(p.file.clone());
                    want.extend(p.reads.iter().chain(&p.makes).cloned());
                }
                let mut all: Vec<String> = want.iter().map(|x| normal(&joined(&at, x))).collect();
                for m in re!(r"\\includegraphics\s*(?:\[[^\]]*\])?\s*\{([^{}]*)\}").all(&clean, 0) {
                    all.extend(tex::image(&at, &clean, strip(&m.s(1)), &self.files).map(|x| normal(&x)));
                }
                all.push(joined(&at, &format!(".ronri/{}/code.json", stem(filename(&path)))));
                all.insert(0, path);
                let all = once(all.into_iter().filter(|x| self.files.is_file(x)));
                Ok(obj! {"files": all.iter().map(|x| self.relative(x).to_string()).collect::<Vec<_>>()})
            }
            "delete" => {
                // the paper and what is kept beside it; other files stay
                let (path, beside) = (self.path(name)?, self.side(name, "")?);
                fn go(files: &dyn Disk, at: &str, out: &mut Vec<String>) {
                    for (x, dir) in files.list(at) {
                        let full = joined(at, &x);
                        if dir {
                            go(files, &full, out);
                        } else {
                            out.push(full);
                        }
                    }
                }
                let mut all = vec![path];
                go(&self.files, &beside, &mut all);
                for k in all {
                    self.drop(&k)?;
                }
                Ok(none())
            }
            _ => Err("this needs the app".into()),
        }
    }
}

/// Facts a revision brings in. The checker cannot know whether they are true, so the author has to look.
pub fn cautions(was: &Paper, now: &Paper) -> Vec<String> {
    let (a, b) = (&was.nodes, &now.nodes);
    let attr = |n: Option<&Node>, k: &str| n.and_then(|n| n.attrs.get(k)).cloned();
    let some = |n: &Node, k: &str| n.attrs.get(k).is_some_and(|x| !x.is_empty());
    let known: HashSet<String> = was.programs.values().map(code::command).collect();
    let mut out: Vec<String> = now.programs.values().map(code::command).filter(|c| !known.contains(c)).map(|c| format!("it runs a program on your computer: {c}")).collect();
    for (i, n) in b.iter() {
        let had = a.get(i);
        if some(n, "judged") && ["judged", "by", "why", "on", "seen"].iter().any(|k| attr(Some(n), k) != attr(had, k)) {
            let by = if some(n, "by") { format!(" by {}", n.attrs.get("by").unwrap().join(", ")) } else { String::new() };
            out.push(format!("{i} is marked as judged {}{by}. Only that person can say so", n.attrs.get("judged").unwrap()[0]));
        } else if had.is_some_and(|h| some(n, "judged") && wording(n) != wording(h) && !some(n, "seen")) {
            out.push(format!("the wording of {i} changes, though {} judged the old one", attr(Some(n), "by").unwrap_or(vec!["somebody".into()]).join(", ")));
        }
        if !n.hidden.is_empty() && had.is_some_and(|h| h.hidden.is_empty()) {
            out.push(format!("{i} is no longer printed: {}", n.text));
        }
        if let Some(t) = attr(had, "test").filter(|t| !t.is_empty() && attr(Some(n), "test").as_ref() != Some(t)) {
            out.push(format!("the test of {i} was {} and is now {}", t[0], attr(Some(n), "test").and_then(|t| t.first().cloned()).unwrap_or("gone".into())));
        }
    }
    let files = |p: &Paper| segments(&p.text).into_iter().map(|s| s.0).filter(|f| !f.is_empty()).collect::<BTreeSet<_>>();
    out.extend(files(now).difference(&files(was)).map(|f| format!("it adds the file {f}")));
    let units = |p: &Paper| {
        let mut m: Map<(String, String)> = Map::new();
        p.measures.iter().for_each(|x| m.set(format!("{}\0{}", x.name, x.path.join("\0")), (x.text.clone(), x.unit.to_string())));
        p.symbols.iter().for_each(|(k, u)| m.set(format!("$\0{k}"), (format!("${k}$"), u.to_string())));
        m
    };
    let (said, says) = (units(was), units(now));
    for (k, v) in said.iter() {
        match says.get(k) {
            Some(x) if x.1 != v.1 => out.push(format!("{} was in {} and is now in {}", x.0, v.1, x.1)),
            None if !v.1.is_empty() => out.push(format!("{} was in {} and is now without a unit", v.0, v.1)),
            _ => {}
        }
    }
    out.extend(says.iter().filter(|x| !said.has(x.0)).map(|(_, v)| format!("{} is now said to be in {}", v.0, v.1)));
    let checks = |p: &Paper| p.asserts.iter().map(|x| x.1.clone()).chain(p.rules.iter().filter(|r| !r.when.is_empty() && r.via.as_deref() != Some("test")).map(|r| r.when.clone())).collect::<BTreeSet<_>>();
    out.extend(checks(was).difference(&checks(now)).map(|e| format!("this check is gone: {e}")));
    for (i, n) in b.iter() {
        if matches!(n.kind.as_str(), "evidence" | "given" | "figure" | "table") && a.get(i).is_none_or(|h| h.kind != n.kind) {
            out.push(format!("{i} is new {}: {}", kind_name(&n.kind).unwrap_or(""), n.text));
        }
    }
    let free = |p: &Paper, own: bool| p.free.iter().filter(|v| v.expr.is_empty() != own).map(|v| (v.text.clone(), v.expr.clone())).collect::<Vec<_>>();
    let tied = |p: &Paper| p.values.iter().map(|v| (v.text.clone(), v.expr.clone())).collect::<Vec<_>>();
    for (what, a, b) in [("not to be a result of a computation", free(was, false), free(now, false)), ("to come from ", free(was, true), free(now, true)), ("", tied(was), tied(now))] {
        let count = |xs: &[(String, String)], x: &(String, String)| xs.iter().filter(|y| *y == x).count();
        for x in once(b.iter().map(|x| format!("{}\0{}", x.0, x.1))) {
            let (n, k) = x.split_once('\0').unwrap();
            let x = (n.to_string(), k.to_string());
            if count(&b, &x) > count(&a, &x) {
                out.push(if what.is_empty() { format!("the number {n} is now tied to {k}") } else { format!("the number {n} is now said {what}{k}") });
            }
        }
    }
    out.extend(story::compared(was, now));
    let (old, new) = (tex::mask(&ch(&was.text)), tex::mask(&ch(&now.text)));
    let keys = |t: &[char]| re!(r"\\\w*cite\w*\*?(?:\[[^\]]*\])*\{([^}]*)\}").all(t, 0).iter().flat_map(|m| m.s(1).split(',').map(|k| strip(k).to_string()).collect::<Vec<_>>()).collect::<BTreeSet<_>>();
    let numbers = |t: &[char]| re!(r"(?<![\w:.\-])\d+(?:\.\d+)?").all(t, 0).iter().map(|m| m.s(0)).collect::<BTreeSet<_>>();
    for (what, a, b) in [("new citations", keys(&old), keys(&new)), ("numbers that were not in the paper", numbers(&tex::opened(was)), numbers(&tex::opened(now)))] {
        let fresh: Vec<String> = b.difference(&a).cloned().collect();
        if !fresh.is_empty() {
            out.push(format!("{what}: {}", fresh.join(", ")));
        }
    }
    out
}

/// What a revision changes, and what it does to the argument.
pub fn review(old: &str, new: &str, path: &str, disk: &dyn Disk) -> Json {
    let (was, now) = (parse(path, Some(old), &[], disk).unwrap(), parse(path, Some(new), &[], disk).unwrap());
    let (a, b) = (check(&was, disk), check(&now, disk));
    let same = |d: &Diag| (d.code.clone(), if d.nodes.is_empty() { vec![d.msg.clone(), String::new()] } else { d.nodes.clone() });
    let errors = |c: &Checker| c.diags.iter().filter(|d| d.level == "error").cloned().collect::<Vec<_>>();
    let (before, after) = (errors(&a), errors(&b));
    let seen: HashSet<_> = before.iter().map(same).collect();
    let fresh: Vec<String> = after.iter().filter(|d| !seen.contains(&same(d))).map(|d| format!("{}: {}", d.code, d.msg)).collect();
    let c = Comparison::new(&a, &b);
    let changes: Vec<Json> = hunks(old, new)
        .into_iter()
        .enumerate()
        .map(|(i, h)| {
            obj! {"i": i, "a0": h.a.0, "a1": h.a.1, "b0": h.b.0, "b1": h.b.1, "line": h.a.0 + 1, "old": h.old, "new": h.new}
        })
        .collect();
    obj! {"changes": changes, "cautions": cautions(&was, &now), "before": before.len(), "after": after.len(), "fresh": fresh,
    "weaker": c.weaker.clone(), "unsure": c.unsure.clone(), "stronger": c.stronger.clone(), "verdict": c.verdict()}
}
