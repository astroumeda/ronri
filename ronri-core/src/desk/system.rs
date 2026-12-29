//! What differs between systems: paths, time, starting and ending other programs.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// A path as the system wants it.
pub fn native(p: &str) -> PathBuf {
    PathBuf::from(if cfg!(windows) { to_windows(p) } else { p.into() })
}
/// A path of the system as it is written inside.
pub fn inner(p: &Path) -> String {
    let p = p.to_string_lossy();
    if cfg!(windows) { from_windows(&p) } else { p.into_owned() }
}
fn to_windows(p: &str) -> String {
    let drive = p.starts_with('/') && p.as_bytes().get(2) == Some(&b':');
    match drive {
        true if p.len() == 3 => format!("{}\\", &p[1..]),
        true => p[1..].replace('/', "\\"),
        false => p.replace('/', "\\"),
    }
}
fn from_windows(p: &str) -> String {
    // the long form that Windows gives when it has followed the links
    let p = match p.strip_prefix(r"\\?\UNC\") {
        Some(x) => format!("//{x}"),
        None => p.strip_prefix(r"\\?\").unwrap_or(p).into(),
    };
    let p = p.replace('\\', "/");
    if p.as_bytes().get(1) == Some(&b':') { format!("/{p}") } else { p }
}
pub fn executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 > 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file() && p.extension().is_some_and(|x| ["exe", "bat", "cmd"].iter().any(|y| x.eq_ignore_ascii_case(y)))
    }
}
/// Why something did not work, without the number.
pub fn reason(e: &std::io::Error) -> String {
    let t = e.to_string();
    t.split(" (os error").next().unwrap_or("").into()
}
pub fn home() -> String {
    inner(Path::new(&std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or("/".into())))
}
/// Random hexadecimal digits, for names. The standard library seeds each of these states from the system.
pub fn digits(n: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    while out.len() < n {
        out += &format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish());
    }
    out.truncate(n);
    out
}
/// A new folder for temporary files that only this person can read.
pub fn scratch() -> Result<String, String> {
    let at = std::env::temp_dir().join(format!("ronri-build-{}", digits(12)));
    #[cfg_attr(windows, allow(unused_mut))]
    let mut make = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(&at).map_err(|e| format!("there is no room for temporary files: {}", reason(&e)))?;
    Ok(inner(&std::fs::canonicalize(&at).unwrap_or(at)))
}

/// The local time, as 2026-12-29T09:30:00.
pub fn now() -> String {
    #[cfg(unix)]
    {
        #[repr(C)]
        struct Tm {
            part: [i32; 9],
            // the offset and the name of the time zone; room to spare for any system
            more: [u64; 8],
        }
        extern "C" {
            fn localtime_r(at: *const i64, out: *mut Tm) -> *mut Tm;
        }
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let mut tm = Tm { part: [0; 9], more: [0; 8] };
        // SAFETY: both places are valid, and Tm is at least as large as the struct tm of the system
        unsafe { localtime_r(&at, &mut tm) };
        let [s, m, h, day, month, year, ..] = tm.part;
        let _ = tm.more;
        format!("{:04}-{:02}-{day:02}T{h:02}:{m:02}:{s:02}", year + 1900, month + 1)
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(out: *mut [u16; 8]);
        }
        let mut t = [0u16; 8];
        // SAFETY: SYSTEMTIME is eight numbers of 16 bits
        unsafe { GetLocalTime(&mut t) };
        let [year, month, _, day, h, m, s, _] = t;
        format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}")
    }
}

// ---- other programs ----
/// So that it can be ended with everything it starts, and opens no window.
pub fn apart(c: &mut Command) -> &mut Command {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(c, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(c, 0x0800_0000);
    c
}
/// Ends a program started with `apart`, and what it started. It must not have been waited for.
pub fn end(child: &mut Child) {
    #[cfg(unix)]
    {
        extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        // SAFETY: the child has not been waited for, so its number still belongs to it and its group
        unsafe { kill(-(child.id() as i32), 9) };
    }
    #[cfg(windows)]
    let _ = apart(Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()])).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = child.kill();
    let _ = child.wait();
}
/// Waits for the end. None if it took too long or `stop` says so; then it has been ended.
pub fn wait(child: &mut Child, limit: f64, stop: &dyn Fn() -> bool) -> Option<ExitStatus> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return Some(s),
            Err(_) => return None,
            Ok(None) => {}
        }
        if stop() || start.elapsed().as_secs_f64() > limit {
            end(child);
            return None;
        }
        std::thread::sleep(Duration::from_millis(if start.elapsed().as_millis() < 200 { 2 } else { 15 }));
    }
}
/// What a program prints. None if it cannot be started or takes too long.
pub fn output(c: &mut Command, limit: f64) -> Option<(ExitStatus, Vec<u8>)> {
    let mut child = apart(c).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (send, got) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut x = vec![];
        let _ = out.read_to_end(&mut x);
        send.send(x)
    });
    let status = wait(&mut child, limit, &|| false)?;
    // something it left running may hold the other end open
    Some((status, got.recv_timeout(Duration::from_secs(5)).ok()?))
}

static PATH: OnceLock<String> = OnceLock::new();
static OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Said once by an app that a person opens, before anything else here is used.
pub fn opened_by_a_person() {
    OPENED.store(true, std::sync::atomic::Ordering::SeqCst);
    std::thread::spawn(user_path);
}
/// Where programs are looked for. An app started from the Finder does not see the PATH of the person's terminal, where their
/// Python or R lives, so their shell is asked once. That can take seconds.
pub fn user_path() -> &'static str {
    PATH.get_or_init(|| {
        let here = std::env::var("PATH").unwrap_or_default();
        if !OPENED.load(std::sync::atomic::Ordering::SeqCst) || cfg!(windows) {
            return here;
        }
        let shell = std::env::var("SHELL").ok().filter(|x| !x.is_empty()).unwrap_or("/bin/zsh".into());
        let got = output(Command::new(shell).args(["-lic", "printf '\\n@@%s' \"$PATH\""]), 20.0).map(|x| String::from_utf8_lossy(&x.1).into_owned()).unwrap_or_default();
        got.rsplit_once("@@").map(|x| x.1.trim().to_string()).filter(|x| !x.is_empty()).unwrap_or(here)
    })
}
/// The full path of a program.
pub fn which(name: &str, more: &[&str]) -> Option<PathBuf> {
    let path = user_path();
    let near = std::env::split_paths(path).chain(more.iter().map(PathBuf::from)).filter(|d| d.is_absolute());
    let ends: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    let near: Vec<PathBuf> = near.collect();
    // a real program before a script that starts one: a script cannot be given text of several lines
    ends.iter().flat_map(|e| near.iter().map(move |d| d.join(format!("{name}{e}")))).find(|p| executable(p))
}

fn start(c: &mut Command) -> Result<(), String> {
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("it could not be opened: {}", reason(&e)))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
/// Opens a file in the text editor of the person, without running it.
pub fn edit(p: &Path) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        start(Command::new("/usr/bin/open").arg("-t").arg(p))
    } else if cfg!(windows) {
        start(Command::new("notepad.exe").arg(p))
    } else {
        Ok(())
    }
}
/// Shows a file in the Finder or the Explorer.
pub fn reveal(p: &Path) -> Result<(), String> {
    #[cfg(windows)]
    return start(std::os::windows::process::CommandExt::raw_arg(&mut Command::new("explorer.exe"), format!("/select,\"{}\"", p.display())));
    #[cfg(not(windows))]
    if cfg!(target_os = "macos") {
        start(Command::new("/usr/bin/open").arg("-R").arg(p))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_of_windows() {
        for (sys, own) in [(r"C:\Users\a b\Ronri\p.tex", "/C:/Users/a b/Ronri/p.tex"), (r"C:\", "/C:"), (r"\\server\share\論文\p.tex", "//server/share/論文/p.tex"), (r"sub\x.py", "sub/x.py")] {
            assert_eq!(to_windows(own), sys);
            assert_eq!(crate::text::normal(&from_windows(sys)), own);
        }
        assert_eq!(from_windows(r"\\?\C:\a\b"), "/C:/a/b");
        assert_eq!(from_windows(r"\\?\UNC\server\share\a"), "//server/share/a");
    }
}
