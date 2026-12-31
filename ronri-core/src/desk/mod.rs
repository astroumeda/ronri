//! The app on a computer: papers in a real folder, programs that run, LaTeX, git, and the claude command.
//! What only needs the text of the papers is answered by `app.rs`, the same as in a browser.
//!
//! Inside, every path is written with `/` and begins with one, on Windows too: `/C:/Users/…`. `native` is what the system wants.
mod git;
mod job;
mod run;
mod system;
mod typeset;

use crate::app::{base64, join_views, App, Store};
use crate::check::check;
use crate::code::command;
use crate::json::Json;
use crate::parser::parse;
use crate::parts::Disk;
use crate::text::*;
use crate::view::view;
use crate::{adopt, claude, code, story, tex};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
pub use system::{home, inner, native, opened_by_a_person};
pub use run::state_folder;

type Done<T> = Result<T, String>;
/// Draws the pages of a PDF from the first to the last wanted to stem-1.png, stem-2.png, … and says how large they are, in points.
pub type Draw = fn(pdf: &str, stem: &str, scale: f64, first: usize, last: usize) -> Done<Vec<(f64, f64)>>;
/// Formulas can be nested as deeply as the text has room; more than this is no formula.
const DEEP: usize = 4000;

fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn seconds(t: SystemTime) -> f64 {
    t.duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// The files of the computer.
#[derive(Clone, Copy, Default)]
pub struct Folder;
impl Disk for Folder {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(native(path)).ok()
    }
    fn is_file(&self, path: &str) -> bool {
        native(path).is_file()
    }
    /// Links are followed as far as the path exists.
    fn real(&self, path: &str) -> String {
        let path = normal(path);
        let (mut at, mut rest) = (path.as_str(), String::new());
        loop {
            if let Ok(p) = std::fs::canonicalize(native(at)) {
                let p = inner(&p);
                return if rest.is_empty() { p } else { joined(&p, &rest) };
            }
            let up = at.rfind('/').unwrap_or(0);
            if up == 0 {
                return path;
            }
            rest = if rest.is_empty() { at[up + 1..].into() } else { format!("{}/{rest}", &at[up + 1..]) };
            at = &path[..up];
        }
    }
    fn list(&self, path: &str) -> Vec<(String, bool)> {
        std::fs::read_dir(native(path)).into_iter().flatten().flatten().map(|x| (x.file_name().to_string_lossy().into_owned(), x.path().is_dir())).collect()
    }
    fn link(&self, path: &str) -> bool {
        std::fs::symlink_metadata(native(path)).is_ok_and(|x| x.is_symlink())
    }
    fn executable(&self, path: &str) -> bool {
        system::executable(&native(path))
    }
    /// Data can be large, so a file is read again only when it has changed.
    fn digest(&self, path: &str) -> String {
        static SEEN: OnceLock<Mutex<HashMap<String, (SystemTime, u64, String)>>> = OnceLock::new();
        let Ok(now) = std::fs::metadata(native(path)) else { return code::sha256(b"") };
        let (time, size) = (now.modified().unwrap_or(UNIX_EPOCH), now.len());
        let seen = SEEN.get_or_init(Default::default);
        if let Some(x) = hold(seen).get(path).filter(|x| x.0 == time && x.1 == size) {
            return x.2.clone();
        }
        let got = code::sha256(&self.read(path).unwrap_or_default());
        hold(seen).insert(path.into(), (time, size, got.clone()));
        got
    }
}
impl Folder {
    pub fn is_folder(&self, path: &str) -> bool {
        native(path).is_dir()
    }
}
impl Store for Folder {
    fn time(&self, path: &str) -> f64 {
        std::fs::metadata(native(path)).and_then(|m| m.modified()).map_or(0.0, seconds)
    }
    /// All or nothing: a file is never left half written.
    fn put(&mut self, path: &str, data: Vec<u8>, _: f64) -> Done<()> {
        let (to, tmp) = (native(path), native(&format!("{path}.{}.tmp", system::digits(8))));
        let go = || {
            std::fs::create_dir_all(native(&folder(path)))?;
            std::fs::write(&tmp, &data)?;
            std::fs::rename(&tmp, &to)
        };
        go().map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{} could not be written: {}", filename(path), system::reason(&e))
        })
    }
    fn remove(&mut self, path: &str) -> Done<()> {
        std::fs::remove_file(native(path)).map_err(|e| format!("{} could not be removed: {}", filename(path), system::reason(&e)))
    }
}

pub struct Desk {
    pub root: String,
    examples: &'static [(&'static str, &'static [u8])],
    draw: Draw,
    /// a folder of its own for what LaTeX writes, for each paper
    builds: Mutex<HashMap<String, String>>,
    /// did the last run also typeset what is hidden?
    full: Mutex<HashMap<String, bool>>,
    sessions: Mutex<HashMap<String, Arc<run::Session>>>,
    jobs: Mutex<HashMap<String, Arc<job::Job>>>,
    /// one change of the folder at a time
    turn: Mutex<()>,
    latex: Mutex<()>,
}

fn text<'a>(b: &'a Json, k: &str) -> &'a str {
    b.get(k).str().unwrap_or("")
}
fn number(b: &Json, k: &str) -> f64 {
    match b.get(k) {
        Json::Num(x) => *x,
        x => x.int().unwrap_or(0) as f64,
    }
}
fn is(b: &Json, k: &str) -> bool {
    *b.get(k) == Json::Bool(true)
}
fn none() -> Json {
    Json::Obj(vec![])
}
fn swap(a: &mut Json, k: &str, v: Json) {
    if let Json::Obj(x) = a {
        x.retain(|x| x.0 != k);
        x.push((k.into(), v));
    }
}
/// How deeply brackets, and signs in front of each other, are nested.
fn depth(b: &Json) -> usize {
    match b {
        Json::Str(s) => {
            let (mut now, mut most, mut run) = (0usize, 0, 0);
            for w in s.split_inclusive(|c: char| c.is_whitespace() || "([{)]}-+!~".contains(c)) {
                let c = w.chars().last().unwrap_or(' ');
                match c {
                    '(' | '[' | '{' => now += 1,
                    ')' | ']' | '}' => now = now.saturating_sub(1),
                    _ => {}
                }
                run = if w.starts_with("not") || w.len() == 1 && "-+!~".contains(c) { run + 1 } else if w.len() == 1 { run } else { 0 };
                most = most.max(now + run);
            }
            most
        }
        Json::Arr(x) => x.iter().map(depth).max().unwrap_or(0),
        Json::Obj(x) => x.iter().map(|x| depth(&x.1)).max().unwrap_or(0),
        _ => 0,
    }
}

impl Desk {
    pub fn new(root: &str, examples: &'static [(&'static str, &'static [u8])], draw: Option<Draw>) -> Done<Desk> {
        let root = normal(root);
        std::fs::create_dir_all(native(&root)).map_err(|e| format!("the folder {root} cannot be used: {}", system::reason(&e)))?;
        Ok(Desk {
            root,
            examples,
            draw: draw.unwrap_or(typeset::pages),
            builds: Mutex::default(),
            full: Mutex::default(),
            sessions: Mutex::default(),
            jobs: Mutex::default(),
            turn: Mutex::default(),
            latex: Mutex::default(),
        })
    }
    fn app(&self) -> App<Folder> {
        let mut app = App::over(&self.root, Folder);
        app.now = system::now();
        app.time = seconds(SystemTime::now());
        app.rand = system::digits(16);
        app
    }
    fn build(&self, name: &str) -> Done<String> {
        let mut all = hold(&self.builds);
        if let Some(x) = all.get(name) {
            return Ok(x.clone());
        }
        let made = system::scratch()?;
        all.insert(name.into(), made.clone());
        Ok(made)
    }
    /// Before the app ends: nothing it started goes on, and nothing temporary is left.
    pub fn clean(&self) {
        let running: Vec<_> = hold(&self.sessions).values().cloned().collect();
        running.iter().for_each(|s| s.stop());
        hold(&self.jobs).values().for_each(|j| j.stop());
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until && (!hold(&self.sessions).is_empty() || hold(&self.jobs).values().any(|j| j.running())) {
            std::thread::sleep(Duration::from_millis(10));
        }
        for x in hold(&self.builds).drain() {
            let _ = std::fs::remove_dir_all(native(&x.1));
        }
    }

    /// Answers one request of the page. It may take long, so it does not belong on the thread of the window.
    pub fn call(self: &Arc<Self>, what: &str, b: &Json) -> Done<Json> {
        if depth(b) > DEEP {
            return Err("something here is nested thousands of levels deep, which cannot be read".into());
        }
        // a formula may be nested deeply, which takes more stack than a thread usually has
        let (desk, what, b) = (self.clone(), what.to_string(), b.clone());
        let work = std::thread::Builder::new().stack_size(512 << 20).spawn(move || desk.answer(&what, &b).map(|x| x.python()));
        let got = work.map_err(|e| system::reason(&e))?.join().map_err(|_| "internal error. What was saved is safe: undo the last step and go on".to_string())?;
        got.map(|x| Json::read(&x).unwrap_or(Json::Null))
    }
    /// The same, with JSON in and out.
    pub fn ask(self: &Arc<Self>, what: &str, body: &str) -> Done<String> {
        self.call(what, &Json::read(body).unwrap_or(Json::Null)).map(|x| x.show())
    }

    fn answer(&self, what: &str, b: &Json) -> Done<Json> {
        let (name, source) = (text(b, "name"), text(b, "text"));
        match what {
            "list" => {
                let mut got = self.app().call(what, b)?;
                let more = self.examples.iter().any(|x| x.0.ends_with(".tex") && !Folder.is_file(&joined(&self.root, x.0)));
                swap(&mut got, "examples", more.into());
                swap(&mut got, "folder", native(&self.root).to_string_lossy().into_owned().into());
                Ok(got)
            }
            "examples" => {
                let (_turn, mut app) = (hold(&self.turn), self.app());
                for (f, data) in self.examples {
                    let to = joined(&self.root, f);
                    if !Folder.is_file(&to) {
                        Folder.put(&to, data.to_vec(), 0.0)?;
                        app.style(&to)?;
                    }
                }
                Ok(none())
            }
            "run" => self.run(name, source, b),
            "progress" => {
                let s = hold(&self.sessions).get(name).cloned();
                if let Some(s) = s.as_ref().filter(|_| is(b, "stop")) {
                    s.stop();
                }
                let (now, since) = s.map_or((String::new(), 0), |s| s.at());
                Ok(obj! {"running": now, "seconds": since})
            }
            "open_script" => {
                // in the person's text editor; never by double click, which might run it
                let full = self.app().script(name, text(b, "file"))?;
                if Folder.is_file(&full) {
                    system::edit(&native(&full))?;
                }
                Ok(none())
            }
            "picture" => self.picture(name, b),
            "page" => {
                let (build, page) = (self.build(name)?, number(b, "page") as i64);
                let mut file = joined(&build, &format!("page-{page}.png"));
                // one with more dots, for a page that is shown enlarged
                if let k @ (4 | 6) = number(b, "sharp") as i64 {
                    let stem = joined(&build, &format!("page-x{k}"));
                    let sharp = format!("{stem}-{page}.png");
                    let _latex = hold(&self.latex);
                    if page > 0 && Folder.is_file(&file) && !Folder.is_file(&sharp) {
                        (self.draw)(&joined(&build, "paper.pdf"), &stem, k as f64, page as usize, page as usize)?;
                    }
                    file = sharp;
                }
                let data = Folder.read(&file).ok_or("that page is not there any more. Run the paper again")?;
                Ok(obj! {"data": format!("data:image/png;base64,{}", base64(&data))})
            }
            "to_page" => Ok(obj! {"boxes": typeset::to_page(&self.build(name)?, number(b, "line") as i64)}),
            "to_line" => Ok(obj! {"line": typeset::to_line(&self.build(name)?, number(b, "page") as i64, number(b, "x"), number(b, "y"))}),
            "save_pdf" => {
                let data = Folder.read(&joined(&self.build(name)?, "paper.pdf")).ok_or("run the paper first")?;
                let end = if hold(&self.full).get(name) == Some(&true) { "-full.pdf" } else { ".pdf" };
                let _turn = hold(&self.turn);
                self.deliver(name, end, data)
            }
            "reveal" => {
                let (app, file) = (self.app(), normal(&joined(&self.root, text(b, "file"))));
                if app.inside(&file) && Folder.is_file(&file) {
                    system::reveal(&native(&file))?;
                }
                Ok(none())
            }
            "versions" | "save_version" => {
                let (_turn, mut app) = (hold(&self.turn), self.app());
                let mut got = app.call(what, b)?;
                swap(&mut got, "commits", git::commits(&app.path(name)?).into());
                Ok(got)
            }
            "version" if text(b, "id").starts_with("git:") => {
                let (path, id) = (self.app().path(name)?, text(b, "id"));
                let was = git::at_commit(&path, &id[4..]).ok_or("there is no such version")?;
                let label = git::commits(&path).iter().find(|c| text(c, "id") == id).map_or(cut(id, 4, 12), |c| text(c, "label").into());
                let head = obj! {"text": &was, "label": label};
                Ok(join_views(head, crate::app::review(&was, source, &path, &Folder)))
            }
            "claude" => Ok(obj! {"cli": job::find().is_some(), "connection": Json::Null}),
            "ask" | "adopt_ask" | "story_ask" if text(b, "how") == "cli" => {
                let tool = job::find().ok_or("the claude command was not found")?;
                let path = self.app().path(name)?;
                let kind = match what {
                    "adopt_ask" => "suggestion",
                    "story_ask" => "story",
                    _ => "",
                };
                let paper = parse(&path, Some(source), &[], &Folder).ok_or("the paper cannot be read")?;
                let (prompt, system, schema) = if kind == "suggestion" {
                    adopt::asked(name, source, &paper)
                } else if kind == "story" {
                    (story::request(name, &check(&paper, &Folder))?, story::TASK.to_string(), story::SCHEMA.to_string())
                } else {
                    let ask = text(b, "instruction");
                    if strip(ask).is_empty() {
                        return Err("write what you want Claude to do".into());
                    }
                    let c = check(&paper, &Folder);
                    (claude::compose(&c, name, source, ask, &crate::edit::texts(b.get("focus"))), claude::GUIDE.to_string(), claude::SCHEMA.to_string())
                };
                let id = system::digits(16);
                hold(&self.jobs).insert(id.clone(), job::Job::start(&tool, prompt, &system, &schema, kind)?);
                Ok(obj! {"job": id})
            }
            "job" => {
                let id = text(b, "id");
                let job = hold(&self.jobs).get(id).cloned().ok_or("there is no such request")?;
                if is(b, "stop") {
                    job.stop();
                }
                let (state, error, reply) = job.look();
                if state == "running" {
                    return Ok(obj! {"state": state, "error": error});
                }
                hold(&self.jobs).remove(id);
                if state == "done" {
                    let (_turn, mut app) = (hold(&self.turn), self.app());
                    if !job.what.is_empty() {
                        app.suggest(name, reply, "Claude", job.what)?;
                    } else {
                        app.propose(name, text(&reply, "text"), text(&reply, "summary"), "Claude")?;
                    }
                }
                Ok(obj! {"state": state, "error": error})
            }
            // in a real folder, papers are deleted and taken along with the tools of the system
            "delete" | "parts" => Err("this is only for the version in a browser".into()),
            _ => {
                let _turn = hold(&self.turn);
                self.app().call(what, b)
            }
        }
    }

    /// Run the programs, check the paper against what they report, then typeset it.
    fn run(&self, name: &str, source: &str, b: &Json) -> Done<Json> {
        let (path, started, full) = (self.app().path(name)?, Instant::now(), is(b, "full"));
        let paper = parse(&path, Some(source), &[], &Folder).ok_or("the paper cannot be read")?;
        let programs = !paper.programs.is_empty();
        if programs && text(b, "programs") != "skip" {
            if text(b, "programs") == "allow" {
                let yes: Vec<String> = b.get("commands").arr().iter().filter_map(|x| x.str()).filter(|x| paper.programs.values().any(|p| command(p) == *x)).map(String::from).collect();
                run::approve(&paper, &yes)?;
            }
            let ask: Vec<Json> = run::unapproved(&paper).iter().map(|p| obj! {"id": &p.id, "command": command(p), "file": &p.file}).collect();
            if !ask.is_empty() {
                return Ok(obj! {"stage": "permission", "programs": ask});
            }
            let session = Arc::new(run::Session::default());
            {
                let mut all = hold(&self.sessions);
                if all.contains_key(name) {
                    return Err("the programs of this paper are still running".into());
                }
                all.insert(name.into(), session.clone());
            }
            let got = self.build(name).and_then(|at| session.run(&paper, &at));
            hold(&self.sessions).remove(name);
            got?;
            if session.stopped() {
                return Ok(obj! {"stage": "stopped", "ok": false, "view": view(&path, source, &Folder)});
            }
        }
        let paper = parse(&path, Some(source), &[], &Folder).ok_or("the paper cannot be read")?;
        let c = check(&paper, &Folder);
        let errors = c.diags.iter().filter(|d| d.level == "error" && !(full && d.code == "hidden")).count(); // everything is printed then
        let fresh = if programs { obj! {"view": view(&path, source, &Folder)} } else { none() };
        if errors > 0 && !is(b, "draft") {
            return Ok(join_views(fresh, obj! {"stage": "logic", "ok": false, "errors": errors}));
        }
        let _latex = hold(&self.latex);
        let build = self.build(name)?;
        let (pdf, diags) = typeset::compile(&path, source, &build, full)?;
        hold(&self.full).insert(name.into(), full);
        for (f, _) in Folder.list(&build) {
            if f.starts_with("page-") {
                let _ = std::fs::remove_file(native(&joined(&build, &f)));
            }
        }
        let sizes = match &pdf {
            Some(pdf) => (self.draw)(pdf, &joined(&build, "page"), 2.0, 1, 80)?,
            None => vec![],
        };
        let ok = pdf.is_some() && !diags.iter().any(|d| text(d, "level") == "error");
        let sizes: Vec<Json> = sizes.iter().map(|s| Json::Arr(vec![s.0.into(), s.1.into()])).collect();
        let took = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        Ok(join_views(fresh, obj! {"stage": "typeset", "ok": ok, "pages": sizes, "full": full || paper.full, "logic": errors, "seconds": took, "diags": diags}))
    }

    /// The picture of a figure, for the map. Of a PDF, its first page.
    fn picture(&self, name: &str, b: &Json) -> Done<Json> {
        let app = self.app();
        let clean = tex::mask(&ch(&app.read(name)?));
        let found = tex::image(&folder(&app.path(name)?), &clean, text(b, "image"), &Folder);
        let Some(full) = found.filter(|f| f.to_lowercase().ends_with(".pdf")) else { return self.app().call("picture", b) };
        if std::fs::metadata(native(&full)).map_or(0, |m| m.len()) > 12_000_000 {
            return Ok(obj! {"data": ""});
        }
        let stem = joined(&self.build(name)?, &format!("picture-{}", &code::sha256(format!("{full}{}", Folder.time(&full)).as_bytes())[..16]));
        let file = format!("{stem}-1.png");
        if !Folder.is_file(&file) {
            (self.draw)(&full, &stem, 1.5, 1, 1)?;
        }
        Ok(obj! {"data": Folder.read(&file).map_or(String::new(), |d| format!("data:image/png;base64,{}", base64(&d)))})
    }

    /// Write a file next to the paper. One that somebody else made or changed is never overwritten.
    fn deliver(&self, name: &str, end: &str, data: Vec<u8>) -> Done<Json> {
        let app = self.app();
        let (side, base) = (app.side(name, "exports.json")?, stem(&app.path(name)?).to_string());
        let mut ours = Folder.read(&side).and_then(|x| String::from_utf8(x).ok()).and_then(|x| Json::read(&x)).filter(|x| matches!(x, Json::Obj(_))).unwrap_or(none());
        for k in 1.. {
            let path = if k == 1 { format!("{base}{end}") } else { format!("{base} {k}{end}") };
            let was = Folder.read(&path);
            if was.is_none() && native(&path).exists() || was.is_some_and(|x| ours.get(filename(&path)).str() != Some(&code::sha256(&x))) {
                continue;
            }
            let sum = code::sha256(&data);
            Folder.put(&path, data, 0.0)?;
            swap(&mut ours, filename(&path), sum.into());
            Folder.put(&side, ours.python().into_bytes(), 0.0)?;
            return Ok(obj! {"file": app.relative(&path)});
        }
        unreachable!()
    }
}
