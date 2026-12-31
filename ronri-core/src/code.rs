//! The standing of the programs a paper relies on, from the records beside the paper. Nothing here runs anything.
//!
//! Results are kept with a fingerprint of the script, its arguments and the files it reads, so that results of an
//! older version are never taken for current ones.
use crate::json::Json;
use crate::map::Map;
use crate::model::{Paper, Program};
use crate::parts::{absolute, Disk};
use crate::table::Grid;
use crate::text::*;

const RUNNERS: &[(&str, &str)] = &[(".jl", "julia"), (".js", "node"), (".lean", "lean"), (".m", "octave"), (".py", "python3"), (".r", "Rscript"), (".sh", "bash")];

/// fresh (results are current), failed, changed, never, missing or unknown.
#[derive(Clone, Debug)]
pub struct State {
    pub status: &'static str,
    pub values: Json,
    pub grid: Option<Grid>,
    pub note: String,
    pub record: Json,
}

pub fn sha256(data: &[u8]) -> String {
    // the constants are the first 32 bits of the fractional parts of the square and cube roots of the first primes
    fn root(p: u32, cube: bool) -> u32 {
        // the integer root of p * 2^(32k), whose low 32 bits are the digits after the point
        let (mut lo, mut hi) = (0u128, 1u128 << 36);
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            let fits = if cube { m * m * m <= (p as u128) << 96 } else { m * m <= (p as u128) << 64 };
            if fits {
                lo = m;
            } else {
                hi = m;
            }
        }
        lo as u32
    }
    static K: std::sync::OnceLock<(Vec<u32>, [u32; 8])> = std::sync::OnceLock::new();
    let (k, start) = K.get_or_init(|| {
        let primes: Vec<u32> = (2..312).filter(|n| (2..*n).all(|d| n % d != 0)).collect();
        (primes.iter().take(64).map(|&p| root(p, true)).collect(), std::array::from_fn(|i| root(primes[i], false)))
    });
    let mut h = *start;
    let mut tail = data[data.len() / 64 * 64..].to_vec();
    tail.push(0x80);
    while tail.len() % 64 != 56 {
        tail.push(0);
    }
    tail.extend((data.len() as u64 * 8).to_be_bytes());
    for block in data.chunks_exact(64).chain(tail.chunks_exact(64)) {
        let mut w = [0u32; 64];
        for (i, b) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes(b.try_into().unwrap());
        }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            let s0 = a.rotate_right(7) ^ a.rotate_right(18) ^ a >> 3;
            let s1 = b.rotate_right(17) ^ b.rotate_right(19) ^ b >> 10;
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut x] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = x.wrapping_add(s1).wrapping_add(e & f ^ !e & g).wrapping_add(k[i]).wrapping_add(w[i]);
            let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add(a & b ^ a & c ^ b & c);
            (x, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (h, v) in h.iter_mut().zip([a, b, c, d, e, f, g, x]) {
            *h = h.wrapping_add(v);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

pub fn runner(file: &str) -> Option<&'static str> {
    let ext = file[stem(file).len()..].to_lowercase();
    RUNNERS.iter().find(|r| r.0 == ext).map(|r| r.1)
}
/// How a program is described to the person who is asked to allow it.
pub fn command(p: &Program) -> String {
    let quote = |x: &str| {
        if x.chars().all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c)) {
            x.to_string()
        } else {
            format!("'{}'", x.replace('\'', "'\"'\"'"))
        }
    };
    let words = [runner(&p.file).unwrap_or(""), &p.file].into_iter().chain(p.args.iter().map(|x| x.as_str()));
    words.filter(|x| !x.is_empty()).map(quote).collect::<Vec<_>>().join(" ")
}

/// Does a name match a pattern with *, ? and [a-z]?
fn like(name: &[char], pat: &[char]) -> bool {
    match pat {
        [] => name.is_empty(),
        ['*', rest @ ..] => (0..=name.len()).any(|k| like(&name[k..], rest)),
        ['?', rest @ ..] => !name.is_empty() && like(&name[1..], rest),
        ['[', rest @ ..] => {
            let no = rest.first() == Some(&'!');
            let set = &rest[no as usize..];
            let Some(end) = set.iter().skip(1).position(|c| *c == ']').map(|k| k + 1) else {
                return name.first() == Some(&'[') && like(&name[1..], rest);
            };
            let Some(&c) = name.first() else { return false };
            let (mut hit, mut k) = (false, 0);
            while k < end {
                if k + 2 < end && set[k + 1] == '-' {
                    hit |= set[k] <= c && c <= set[k + 2];
                    k += 3;
                } else {
                    hit |= set[k] == c;
                    k += 1;
                }
            }
            hit != no && like(&name[1..], &set[end + 1..])
        }
        [c, rest @ ..] => name.first() == Some(c) && like(&name[1..], rest),
    }
}
/// The files a pattern stands for; ** goes through all folders.
fn glob(folder: &str, pattern: &str, disk: &dyn Disk) -> Vec<String> {
    fn go(at: String, parts: &[&str], disk: &dyn Disk, out: &mut Vec<String>) {
        let Some((part, rest)) = parts.split_first() else { return };
        let end = |to: String, rest: &[&str], out: &mut Vec<String>| {
            if !rest.is_empty() {
                go(to, rest, disk, out);
            } else if disk.is_file(&to) {
                out.push(to);
            }
        };
        if *part == "**" {
            if !rest.is_empty() {
                go(at.clone(), rest, disk, out);
            }
            for (name, dir) in disk.list(&at) {
                if !name.starts_with('.') {
                    if dir {
                        go(joined(&at, &name), parts, disk, out);
                    } else if rest.is_empty() {
                        out.push(joined(&at, &name));
                    }
                }
            }
        } else if part.contains(['*', '?', '[']) {
            let pat = ch(part);
            for (name, _) in disk.list(&at) {
                if (part.starts_with('.') || !name.starts_with('.')) && like(&ch(&name), &pat) {
                    end(joined(&at, &name), rest, out);
                }
            }
        } else {
            end(joined(&at, part), rest, out);
        }
    }
    let mut out = vec![];
    let (at, pattern) = match pattern.strip_prefix('/') {
        Some(p) => ("/", p),
        None => (folder, pattern),
    };
    go(at.into(), &pattern.split('/').collect::<Vec<_>>(), disk, &mut out);
    out.sort();
    out
}
/// The files the program reads, and those that are missing.
pub fn reads(p: &Program, folder: &str, disk: &dyn Disk) -> (Vec<String>, Vec<String>) {
    let (mut found, mut missing) = (vec![], vec![]);
    for x in &p.reads {
        let hit = glob(folder, x, disk);
        if hit.is_empty() {
            missing.push(x.clone());
        }
        found.extend(hit);
    }
    (found, missing)
}
fn relative(path: &str, folder: &str) -> String {
    let (p, f) = (normal(path), normal(folder));
    let (a, b): (Vec<&str>, Vec<&str>) = (p.split('/').collect(), f.split('/').filter(|x| !x.is_empty()).collect());
    let a = &a[1..];
    let k = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = vec![".."; b.len() - k];
    out.extend(&a[k..]);
    out.join("/")
}
pub fn fingerprint(p: &Program, folder: &str, found: &[String], disk: &dyn Disk) -> String {
    let digest = |f: &str| disk.digest(f);
    let mut parts = vec![p.file.clone()];
    parts.extend(p.args.iter().cloned());
    parts.extend([p.out.clone(), digest(&joined(folder, &p.file))]);
    parts.extend(found.iter().map(|f| format!("{}={}", relative(f, folder), digest(f))));
    sha256(parts.join("\0").as_bytes())[..24].into()
}

/// Where the results are kept, beside the paper.
pub fn store(path: &str) -> String {
    joined(&folder(&absolute(path)), &format!(".ronri/{}/code.json", stem(filename(path))))
}
pub fn load(path: &str, disk: &dyn Disk) -> Json {
    disk.read(&store(path)).and_then(|b| String::from_utf8(b).ok()).and_then(|s| Json::read(&s)).unwrap_or(Json::Null)
}
/// What was reported before stays beside the new results until the author has gone through the changes.
pub fn remember(old: &Json, new: Json) -> Json {
    let before = old.get("before");
    if old.get("ok").empty() && before.empty() {
        return new;
    }
    let was = if before.empty() { obj! {"values": old.get("values").clone(), "grid": old.get("grid").clone(), "time": old.get("time").clone()} } else { before.clone() };
    let same = |k: &str| crate::digits::alike(was.get(k), new.get(k));
    if !new.get("ok").empty() && same("values") && same("grid") {
        return new;
    }
    let Json::Obj(mut all) = new else { return new };
    all.push(("before".into(), was));
    Json::Obj(all)
}
/// The records without it, if any has it: the author has gone through what changed.
pub fn forget(path: &str, disk: &dyn Disk) -> Option<Json> {
    let Json::Obj(records) = load(path, disk) else { return None };
    if records.iter().all(|r| *r.1.get("before") == Json::Null) {
        return None;
    }
    let less = |r: Json| if let Json::Obj(x) = r { Json::Obj(x.into_iter().filter(|x| x.0 != "before").collect()) } else { r };
    Some(Json::Obj(records.into_iter().map(|(k, r)| (k, less(r))).collect()))
}
/// The standing of every program in the paper.
pub fn states(paper: &Paper, disk: &dyn Disk) -> Map<State> {
    let mut out = Map::new();
    if paper.programs.is_empty() {
        return out;
    }
    let dir = folder(&absolute(&paper.path));
    let records = load(&paper.path, disk);
    for p in paper.programs.values() {
        let full = joined(&dir, &p.file);
        let rec = records.get(&p.id).clone();
        let mut put = |status, note: String, record: Json| {
            let (mut values, mut grid) = (Json::Null, None);
            if status == "fresh" {
                values = record.get("values").clone();
                if let Json::Arr(rows) = record.get("grid") {
                    grid = Some(rows.iter().map(|r| r.arr().iter().map(|x| x.str().map_or_else(|| x.show(), String::from)).collect()).collect());
                }
            }
            out.set(&p.id, State { status, values, grid, note, record });
        };
        if !disk.is_file(&full) {
            put("missing", format!("there is no file {}", p.file), Json::Null);
            continue;
        }
        if runner(&p.file).is_none() && !disk.executable(&full) {
            let known: Vec<&str> = RUNNERS.iter().map(|r| r.0).collect();
            put("unknown", format!("{} is not a kind of program that can be run ({}, or an executable file)", p.file, known.join(", ")), Json::Null);
            continue;
        }
        let (found, lost) = reads(p, &dir, disk);
        if let Some(x) = lost.first() {
            put("missing", format!("{} reads {x}, which does not exist", p.id), rec);
        } else if matches!(&rec, Json::Null) || matches!(&rec, Json::Obj(x) if x.is_empty()) {
            put("never", format!("{} has not been run yet", p.id), Json::Null);
        } else if rec.get("key").str() != Some(&fingerprint(p, &dir, &found, disk)) {
            put("changed", format!("{} has not been run since its code, arguments or data changed", p.id), rec);
        } else if *rec.get("ok") != Json::Bool(true) {
            put("failed", rec.get("error").str().unwrap_or("").into(), rec);
        } else {
            put("fresh", String::new(), rec);
        }
    }
    out
}
