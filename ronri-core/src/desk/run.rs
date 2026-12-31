//! Running the programs a paper relies on. Nothing runs without permission, which counts for one paper and exact commands.
use super::system::{self, native};
use super::{hold, Done, Folder};
use crate::app::Store;
use crate::code::{command, fingerprint, load, reads, runner, states, store};
use crate::json::Json;
use crate::model::{Paper, Program};
use crate::parts::{absolute, Disk};
use crate::text::*;
use crate::re;
use std::io::{Read, Seek, SeekFrom};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// bytes of output that are read
const KEEP: u64 = 4_000_000;

// ---- permission ----
/// What this person allowed is kept outside the folder of papers, so that a folder from somebody else cannot bring its own permission.
pub fn state_folder() -> String {
    if let Some(x) = std::env::var_os("RONRI_STATE").filter(|x| !x.is_empty()) {
        return system::inner(std::path::Path::new(&x));
    }
    let base = |k: &str| std::env::var_os(k).map(|x| system::inner(std::path::Path::new(&x)));
    if cfg!(windows) {
        joined(&base("APPDATA").unwrap_or(joined(&system::home(), "AppData/Roaming")), "Ronri")
    } else if cfg!(target_os = "macos") {
        joined(&system::home(), "Library/Application Support/Ronri")
    } else {
        joined(&system::home(), ".config/ronri")
    }
}
fn permissions() -> String {
    joined(&state_folder(), "allowed-programs.json")
}
fn allowed() -> Vec<(String, Json)> {
    let got = Folder.read(&permissions()).and_then(|x| String::from_utf8(x).ok()).and_then(|x| Json::read(&x));
    match got {
        Some(Json::Obj(x)) => x,
        _ => vec![],
    }
}
pub fn unapproved(paper: &Paper) -> Vec<&Program> {
    let key = Folder.real(&absolute(&paper.path));
    let all = allowed();
    let ok: Vec<&str> = all.iter().filter(|x| x.0 == key).flat_map(|x| x.1.arr()).filter_map(|x| x.str()).collect();
    paper.programs.values().filter(|p| !ok.contains(&command(p).as_str())).collect()
}
/// Allow exactly these commands, for this paper only.
pub fn approve(paper: &Paper, commands: &[String]) -> Done<()> {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = hold(&TURN);
    let (key, mut all) = (Folder.real(&absolute(&paper.path)), allowed());
    let mut now: Vec<String> = all.iter().filter(|x| x.0 == key).flat_map(|x| x.1.arr()).filter_map(|x| x.str().map(String::from)).chain(commands.iter().cloned()).collect();
    now.sort();
    now.dedup();
    match all.iter_mut().find(|x| x.0 == key) {
        Some(x) => x.1 = now.into(),
        None => all.push((key, now.into())),
    }
    Folder.put(&permissions(), Json::Obj(all).python().into_bytes(), 0.0)
}

// ---- what a program reports ----
fn plain_value(t: &str) -> Json {
    let t = strip(t).trim_matches(['"', '\'']);
    let low = t.to_lowercase();
    if low == "true" || low == "false" {
        return Json::Bool(low == "true");
    }
    // as Python reads numbers: 1_000 and 1e5 are some, and so are inf and nan
    let bare = strip(&t.replace(',', "")).to_string();
    let bare = if re!(r"[^_]+(?:_[^_]+)*").full(&bare).is_some() && !re!(r"_\D|\D_").is(&bare) { bare.replace('_', "") } else { bare };
    let got = if re!(r"[.eEn]").is(t) {
        Some(&bare).filter(|x| re!(r"[+\-]?(?:(?:\d+\.?\d*|\.\d+)(?:e[+\-]?\d+)?|inf|infinity|nan)", "i").full(x).is_some()).and_then(|x| x.parse().ok()).map(Json::Num)
    } else if re!(r"[+\-]?\d+").full(&bare).is_some() {
        let digits = bare.trim_start_matches('+');
        digits.parse().ok().map(Json::Int).or_else(|| {
            let (sign, d) = digits.strip_prefix('-').map_or(("", digits), |d| ("-", d));
            Some(Json::Big(format!("{sign}{}", d.trim_start_matches('0'))))
        })
    } else {
        None
    };
    got.unwrap_or_else(|| t.into())
}
pub fn lines(t: &str) -> Vec<String> {
    let t = t.replace("\r\n", "\n");
    let mut all: Vec<String> = t.split(['\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}']).map(String::from).collect();
    if all.last().is_some_and(|x| x.is_empty()) {
        all.pop();
    }
    all
}
/// JSON if there is any; otherwise every line of the form  name = value  or  name: value.
pub fn read_output(t: &str) -> Json {
    let all = lines(t);
    for part in std::iter::once(t).chain(all.iter().rev().map(|x| x.as_str())) {
        if lstrip(part).starts_with('{') {
            if let Some(got @ Json::Obj(_)) = Json::read(part) {
                return got;
            }
        }
    }
    let mut out: Vec<(String, Json)> = vec![];
    for line in &all {
        if let Some(m) = re!(r"\s*([^\W\d][\w .%()/\-]*?)\s*[=:]\s*(\S.*)$").mat(line) {
            let (k, v) = (m.s(1), plain_value(&m.s(2)));
            match out.iter_mut().find(|x| x.0 == k) {
                Some(x) => x.1 = v,
                None => out.push((k, v)),
            }
        }
    }
    Json::Obj(out)
}
/// The rows of a CSV file, without empty ones.
fn rows(t: &str, by: char) -> Vec<Vec<String>> {
    let (mut out, mut row, mut cell): (Vec<Vec<String>>, Vec<String>, String) = (vec![], vec![], String::new());
    let (mut quoted, mut any, mut c) = (false, false, t.chars().peekable());
    while let Some(x) = c.next() {
        match x {
            '"' if quoted && c.peek() == Some(&'"') => {
                c.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            _ if quoted => cell.push(x),
            '"' if cell.is_empty() => (quoted, any) = (true, true),
            '\n' | '\r' => {
                if x == '\r' && c.peek() == Some(&'\n') {
                    c.next();
                }
                if any {
                    row.push(std::mem::take(&mut cell));
                    out.push(std::mem::take(&mut row));
                }
                any = false;
            }
            _ if x == by => {
                row.push(std::mem::take(&mut cell));
                any = true;
            }
            _ => {
                cell.push(x);
                any = true;
            }
        }
    }
    if any {
        row.push(cell);
        out.push(row);
    }
    out
}
/// The file named in out=: JSON gives values, CSV gives a table.
fn read_file(path: &str) -> Result<(Json, Json), String> {
    let raw = std::fs::read(native(path)).map_err(|e| system::reason(&e))?;
    let t = String::from_utf8(raw).map_err(|_| "it is not UTF-8".to_string())?;
    let t = t.strip_prefix('\u{FEFF}').unwrap_or(&t);
    let low = path.to_lowercase();
    if low.ends_with(".csv") || low.ends_with(".tsv") {
        let by = if low.ends_with(".tsv") { '\t' } else { ',' };
        return Ok((Json::Null, Json::Arr(rows(t, by).into_iter().map(|r| r.into()).collect())));
    }
    Ok((Json::read(t).unwrap_or_else(|| read_output(t)), Json::Null))
}
/// Python's str() of a value.
fn said(x: &Json, inside: bool) -> String {
    match x {
        Json::Null => "None".into(),
        Json::Bool(b) => if *b { "True" } else { "False" }.into(),
        Json::Str(s) if inside => quoted(s),
        Json::Str(s) => s.clone(),
        Json::Arr(x) => format!("[{}]", x.iter().map(|x| said(x, true)).collect::<Vec<_>>().join(", ")),
        Json::Obj(x) => format!("{{{}}}", x.iter().map(|(k, x)| format!("{}: {}", quoted(k), said(x, true))).collect::<Vec<_>>().join(", ")),
        x => x.show(),
    }
}
fn differences(a: &Json, b: &Json, at: &str, out: &mut Vec<String>) {
    if let (Json::Obj(x), Json::Obj(y)) = (a, b) {
        for (k, v) in x {
            if let Some(w) = y.iter().find(|y| y.0 == *k) {
                differences(v, &w.1, &format!("{at}{k} "), out);
            }
        }
        return;
    }
    let nan = |x: &Json| matches!(x, Json::Num(x) if x.is_nan());
    let long = matches!(a, Json::Arr(_)) && len(&said(a, false)) > 200;
    if a.differs(b, "").is_some() && !(nan(a) && nan(b)) && !long {
        out.push(strip(&format!("{at}{}, before {}", said(b, false), said(a, false))).into());
    }
}

// ---- running ----
fn call(p: &Program, folder: &str) -> Done<Vec<std::ffi::OsString>> {
    let full = joined(folder, &p.file);
    let args = p.args.iter().map(|x| x.into());
    let Some(tool) = runner(&p.file) else { return Ok(std::iter::once(native(&full).into()).chain(args).collect()) };
    let rest = std::iter::once(native(&p.file).into()).chain(args);
    let mut found = None;
    if tool == "python3" {
        // a virtual environment next to the script or the paper comes first
        let at = crate::text::folder(&normal(&full));
        for d in [at.clone(), crate::text::folder(&at), folder.to_string()] {
            for v in [".venv", "venv"] {
                let p = native(&joined(&joined(&d, v), if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" }));
                found = found.or(Some(p).filter(|p| system::executable(p)));
            }
        }
    }
    // on Windows, python3 may be a stub that only opens the store
    let names: &[&str] = if cfg!(windows) && tool == "python3" { &["py", "python", "python3"] } else { &[tool] };
    let found = found.or_else(|| names.iter().find_map(|n| system::which(n, &[]))).ok_or(format!("{tool} was not found, so {} cannot be run", p.file))?;
    Ok(std::iter::once(found.into()).chain(rest).collect())
}

/// One pass over the programs of a paper. It can be stopped from another thread.
#[derive(Default)]
pub struct Session {
    stop: AtomicBool,
    now: Mutex<Option<(String, Instant)>>,
}
impl Session {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
    /// The program that runs now, and for how many seconds.
    pub fn at(&self) -> (String, i64) {
        hold(&self.now).as_ref().map_or((String::new(), 0), |x| (x.0.clone(), x.1.elapsed().as_secs_f64().round() as i64))
    }

    fn one(&self, p: &Program, folder: &str, before: &Json, scratch: &str) -> Json {
        let (started, clock) = (Instant::now(), std::time::SystemTime::now());
        let key = fingerprint(p, folder, &reads(p, folder, &Folder).0, &Folder);
        let mut rec: Vec<(String, Json)> = vec![("command".into(), command(p).into()), ("time".into(), system::now().replace('T', " ").into())];
        let mut log = String::new();
        let got = self.launch(p, folder, scratch, &mut rec, &mut log).and_then(|t| {
            for f in p.makes.iter().chain(Some(&p.out).filter(|x| !x.is_empty())) {
                let full = joined(folder, f);
                if !Folder.is_file(&full) {
                    return Err(format!("did not write {f}"));
                }
                if Folder.time(&full) < super::seconds(clock) - 2.0 {
                    return Err(format!("left {f} as it was, so that file does not come from this run"));
                }
            }
            let (mut values, mut grid) = (read_output(&t), Json::Null);
            if !p.out.is_empty() {
                let (more, cells) = read_file(&joined(folder, &p.out)).map_err(|e| format!("{} cannot be read: {e}", p.out))?;
                grid = cells;
                if more != Json::Null {
                    values = more;
                }
            }
            if len(&values.python()) > 1_000_000 || grid.arr().iter().map(|r| r.arr().len()).sum::<usize>() > 50_000 {
                return Err("reported too much; print only the results the paper uses".into());
            }
            Ok((values, grid))
        });
        let stopped = self.stopped();
        let error = if stopped { "stopped".into() } else { got.as_ref().err().cloned().unwrap_or_default() };
        let mut set = |k: &str, v: Json| rec.push((k.into(), v));
        set("ok", (error.is_empty() && got.is_ok()).into());
        set("error", error.into());
        set("log", log.into());
        set("key", if stopped { "" } else { &key }.into());
        set("seconds", ((started.elapsed().as_secs_f64() * 100.0).round() / 100.0).into());
        if let (false, Ok((values, grid))) = (stopped, got) {
            let mut moved = vec![];
            if *before.get("ok") == Json::Bool(true) && before.get("key").str() == Some(&key) {
                differences(before.get("values"), &values, "", &mut moved);
            }
            moved.truncate(5);
            set("values", values);
            set("grid", grid);
            set("unstable", moved.into());
        }
        Json::Obj(rec)
    }
    /// Runs one program and gives what it printed.
    fn launch(&self, p: &Program, folder: &str, scratch: &str, rec: &mut Vec<(String, Json)>, log: &mut String) -> Done<String> {
        let call = call(p, folder)?;
        rec.push(("program".into(), system::inner(std::path::Path::new(&call[0])).into()));
        // files and not pipes, so that a program which leaves something running does not hold this one up
        let file = |k: &str| {
            let at = native(&joined(scratch, &format!("{k}-{}", system::digits(8))));
            let f = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&at).map_err(|e| format!("could not be started: {}", system::reason(&e)))?;
            Ok::<_, String>((f, at))
        };
        let ((mut out, a), (mut err, b)) = (file("out")?, file("err")?);
        let mut c = Command::new(&call[0]);
        c.args(&call[1..]).current_dir(native(folder)).env("PATH", system::user_path()).env("PYTHONIOENCODING", "utf-8");
        std::env::vars_os().map(|x| x.0).filter(|k| k.to_string_lossy().starts_with("RONRI_")).for_each(|k| {
            c.env_remove(k);
        });
        if std::env::var_os("MPLBACKEND").is_none() {
            c.env("MPLBACKEND", "Agg"); // no windows
        }
        let go = || Ok(system::apart(&mut c).stdin(Stdio::null()).stdout(out.try_clone()?).stderr(err.try_clone()?).spawn()?);
        let done = match { go }() {
            _ if self.stopped() => None,
            Err::<_, std::io::Error>(e) => {
                [&a, &b].iter().for_each(|x| drop(std::fs::remove_file(x)));
                return Err(format!("could not be started: {}", system::reason(&e)));
            }
            Ok(mut child) => system::wait(&mut child, p.timeout, &|| self.stopped()),
        };
        let tail = |f: &mut std::fs::File, most: u64| {
            let mut got = vec![];
            let size = f.seek(SeekFrom::End(0)).unwrap_or(0);
            let _ = f.seek(SeekFrom::Start(size.saturating_sub(most)));
            let _ = f.take(most).read_to_end(&mut got);
            String::from_utf8_lossy(&got).into_owned()
        };
        let (text, complaint) = (tail(&mut out, KEEP), tail(&mut err, 6000));
        drop((out, err));
        [&a, &b].iter().for_each(|x| drop(std::fs::remove_file(x)));
        let shown = if strip(&complaint).is_empty() { strip(&text) } else { strip(&complaint) };
        *log = cut(shown, len(shown).saturating_sub(3000), len(shown));
        let Some(status) = done else { return Err(format!("did not finish within {} seconds (set timeout= to allow more)", general(p.timeout))) };
        if status.success() {
            return Ok(text);
        }
        #[cfg(unix)]
        let code = status.code().or(std::os::unix::process::ExitStatusExt::signal(&status).map(|x| -x)).unwrap_or(-1);
        #[cfg(not(unix))]
        let code = status.code().unwrap_or(-1);
        let last = lines(strip(&complaint)).into_iter().rev().find(|x| !strip(x).is_empty()).map_or(String::new(), |x| format!(": {}", cut(strip(&x), 0, 200)));
        Err(format!("ended with an error ({code}){last}"))
    }

    /// Run the programs in the order in which the paper names them.
    pub fn run(&self, paper: &Paper, scratch: &str) -> Done<()> {
        let folder = folder(&absolute(&paper.path));
        let mut records = match load(&paper.path, &Folder) {
            Json::Obj(x) => x,
            _ => vec![],
        };
        let mut go = || {
            for p in paper.programs.values() {
                let status = states(paper, &Folder).get(&p.id).map_or("missing", |s| s.status);
                if self.stopped() {
                    break;
                }
                if matches!(status, "missing" | "unknown") || status == "fresh" && p.keep {
                    continue;
                }
                *hold(&self.now) = Some((p.id.clone(), Instant::now()));
                let before = records.iter().find(|x| x.0 == p.id).map_or(Json::Null, |x| x.1.clone());
                let got = self.one(p, &folder, &before, scratch);
                if self.stopped() {
                    break;
                }
                let got = crate::code::remember(&before, got);
                match records.iter_mut().find(|x| x.0 == p.id) {
                    Some(x) => x.1 = got,
                    None => records.push((p.id.clone(), got)),
                }
                let all = records.iter().filter(|x| paper.programs.has(&x.0)).cloned().collect();
                Folder.put(&store(&paper.path), Json::Obj(all).python().into_bytes(), 0.0)?;
            }
            Ok(())
        };
        let got = go();
        *hold(&self.now) = None;
        got
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn values() {
        let show = |t: &str| plain_value(t).python();
        for (a, b) in [("6.6", "6.6"), ("1,234", "1234"), ("1e5", "100000.0"), ("'x'", "\"x\""), ("True", "true"), ("nan", "NaN"), ("-inf", "-Infinity"), ("1_000", "1000"), ("12 m", "\"12 m\""), ("+3", "3"), ("007", "7")] {
            assert_eq!(show(a), b, "{a}");
        }
        assert_eq!(rows("a,\"b, \"\"c\"\"\"\r\n\n1,\n", ','), [["a", "b, \"c\""], ["1", ""]]);
    }
}
