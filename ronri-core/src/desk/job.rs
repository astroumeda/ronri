//! The claude command, if the person has installed it. It gets no tools and returns only text, which becomes a proposal.
use super::system::{self, native};
use super::{hold, Done};
use crate::json::Json;
use crate::text::*;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub fn find() -> Option<PathBuf> {
    let said = std::env::var_os("RONRI_CLAUDE").map(PathBuf::from).filter(|p| system::executable(p));
    let home = system::home();
    let near = [joined(&home, ".local/bin"), joined(&home, ".claude/local")].map(|p| native(&p).to_string_lossy().into_owned());
    said.or_else(|| system::which("claude", &[&near[0], &near[1], "/opt/homebrew/bin", "/usr/local/bin"]))
}

pub struct Job {
    stop: AtomicBool,
    now: Mutex<(&'static str, String, Json)>,
    /// empty for a revision, "suggestion" for marking a paper up, or "story"
    pub what: &'static str,
}
impl Job {
    pub fn start(tool: &std::path::Path, prompt: String, system: &str, schema: &str, what: &'static str) -> Done<Arc<Job>> {
        let at = system::scratch()?; // an empty folder, so that no settings of a project apply
        let mut c = Command::new(tool);
        c.args(["-p", "--safe-mode", "--tools", "", "--no-session-persistence", "--output-format", "json", "--json-schema", schema, "--system-prompt", system]);
        std::env::vars_os().map(|x| x.0).filter(|k| ["CLAUDECODE", "CLAUDE_CODE_"].iter().any(|x| k.to_string_lossy().starts_with(x))).for_each(|k| {
            c.env_remove(k);
        });
        c.current_dir(native(&at)).env("PATH", system::user_path()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = system::apart(&mut c).spawn().map_err(|e| {
            let _ = std::fs::remove_dir_all(native(&at));
            format!("the claude command could not be started: {}", system::reason(&e))
        })?;
        let job = Arc::new(Job { stop: AtomicBool::new(false), now: Mutex::new(("running", String::new(), Json::Null)), what });
        let (mut to, out, err) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
        std::thread::spawn(move || to.write_all(prompt.as_bytes()));
        fn all(mut from: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
            std::thread::spawn(move || {
                let mut x = vec![];
                let _ = from.read_to_end(&mut x);
                String::from_utf8_lossy(&x).into_owned()
            })
        }
        let (out, err) = (all(out), all(err));
        let me = job.clone();
        std::thread::spawn(move || {
            system::wait(&mut child, f64::INFINITY, &|| me.stop.load(Ordering::SeqCst));
            let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
            let _ = std::fs::remove_dir_all(native(&at));
            *hold(&me.now) = me.read(&out, &err);
        });
        Ok(job)
    }
    fn read(&self, out: &str, err: &str) -> (&'static str, String, Json) {
        if self.stop.load(Ordering::SeqCst) {
            return ("stopped", String::new(), Json::Null);
        }
        let mut data = Json::read(strip(out)).unwrap_or(Json::Null);
        if let Json::Arr(x) = &data {
            data = x.iter().rev().find(|x| x.get("type").str() == Some("result")).cloned().unwrap_or(Json::Null);
        }
        let got = data.get("structured_output").clone();
        let fits = match self.what {
            "" => got.get("text").str().is_some(),
            what => matches!(got.get(if what == "story" { "beats" } else { "items" }), Json::Arr(_)),
        };
        if fits && data.get("is_error").empty() {
            return ("done", String::new(), got);
        }
        let why = data.get("result").str().filter(|x| !x.is_empty()).map_or_else(|| cut(err, len(err).saturating_sub(600), len(err)), String::from);
        ("failed", if why.is_empty() { "the reply was empty".into() } else { why }, Json::Null)
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
    pub fn running(&self) -> bool {
        hold(&self.now).0 == "running"
    }
    pub fn look(&self) -> (&'static str, String, Json) {
        hold(&self.now).clone()
    }
}
