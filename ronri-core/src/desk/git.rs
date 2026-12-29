//! Earlier states of a paper from git. This only reads, and runs no hook or helper that a repository names.
use super::system::{self, native};
use super::Folder;
use crate::json::Json;
use crate::parser::parse;
use crate::parts::{join, segments, Disk};
use crate::text::*;
use crate::re;
use std::process::Command;

fn root_of(path: &str) -> Option<String> {
    let mut at = folder(&Folder.real(path));
    while !native(&joined(&at, ".git")).exists() {
        let up = folder(&at);
        if up == at || up.is_empty() {
            return None;
        }
        at = up;
    }
    Some(at)
}
fn git(root: &str, args: &[String]) -> Option<Vec<u8>> {
    let tool = system::which("git", if cfg!(windows) { &[] } else { &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] })?;
    // on a Mac without the developer tools, /usr/bin/git only opens a window that offers to install them
    if cfg!(target_os = "macos") && tool.to_str() == Some("/usr/bin/git") && !system::output(Command::new("/usr/bin/xcode-select").arg("-p"), 10.0)?.0.success() {
        return None;
    }
    let mut c = Command::new(tool);
    std::env::vars_os().map(|x| x.0).filter(|k| k.to_string_lossy().starts_with("GIT_")).for_each(|k| {
        c.env_remove(k);
    });
    c.envs([("GIT_OPTIONAL_LOCKS", "0"), ("GIT_TERMINAL_PROMPT", "0"), ("GIT_NO_LAZY_FETCH", "1"), ("LC_ALL", "C")]);
    let nothing = if cfg!(windows) { "core.hooksPath=NUL" } else { "core.hooksPath=/dev/null" };
    c.args(["-c", "core.fsmonitor=false", "-c", nothing, "-c", "core.quotePath=false", "-c", "log.showSignature=false", "--no-pager"]).args(args).current_dir(native(root));
    system::output(&mut c, 30.0).filter(|x| x.0.success()).map(|x| x.1)
}
fn inside(root: &str, path: &str) -> String {
    let full = Folder.real(path);
    full.strip_prefix(&joined(root, "")).unwrap_or(&full).into()
}
/// The commits that changed the paper or one of its files, the latest first.
pub fn commits(path: &str) -> Vec<Json> {
    let (Some(root), true) = (root_of(path), Folder.is_file(path)) else { return vec![] };
    let mut args: Vec<String> = ["log", "-40", "--no-ext-diff", "--no-textconv", "--format=%H%x00%cI%x00%an%x00%s", "--"].map(String::from).into();
    let parts = parse(path, None, &[], &Folder).map_or(vec![], |p| segments(&p.text));
    let files = std::iter::once(path.to_string()).chain(parts.into_iter().filter(|s| !s.0.is_empty()).map(|s| joined(&folder(path), &s.0)));
    args.extend(once(files).iter().map(|f| format!(":(top,literal){}", inside(&root, f))));
    let out = git(&root, &args).unwrap_or_default();
    let out = String::from_utf8_lossy(&out);
    let rows = out.split('\n').map(|l| l.split('\0').collect::<Vec<_>>()).filter(|r| r.len() == 4);
    rows.map(|r| obj! {"id": format!("git:{}", r[0]), "time": cut(r[1], 0, 19), "who": r[2], "label": r[3]}).collect()
}

/// The files as they were in a commit.
struct Then {
    root: String,
    home: String,
    sha: String,
}
impl Disk for Then {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let rel = path.strip_prefix(&joined(&self.home, ""))?;
        let at = inside(&self.root, &joined(&self.home, ""));
        let at = at.trim_end_matches('/');
        git(&self.root, &["cat-file".into(), "blob".into(), format!("{}:{}", self.sha, if at.is_empty() || self.home == self.root { rel.into() } else { format!("{at}/{rel}") })])
    }
    fn is_file(&self, path: &str) -> bool {
        self.read(path).is_some()
    }
    fn real(&self, path: &str) -> String {
        normal(path)
    }
    fn list(&self, _: &str) -> Vec<(String, bool)> {
        vec![]
    }
    fn executable(&self, _: &str) -> bool {
        false
    }
}
/// The whole paper as it was in a commit, or None if it was not there yet.
pub fn at_commit(path: &str, id: &str) -> Option<String> {
    let root = root_of(path)?;
    if re!(r"[\w./@{}~^\-]+").full(id).is_none() || id.starts_with('-') {
        return None;
    }
    let sha = git(&root, &["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{id}^{{commit}}")].map(String::from))?;
    let sha = strip(&String::from_utf8_lossy(&sha)).to_string();
    re!(r"[0-9a-f]{40,64}").full(&sha)?;
    let path = Folder.real(path);
    let then = Then { root, home: folder(&path), sha };
    let t = String::from_utf8_lossy(&then.read(&path)?).into_owned();
    Some(join(&path, &t.strip_prefix('\u{FEFF}').unwrap_or(&t).replace("\r\n", "\n"), &then))
}
