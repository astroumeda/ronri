//! The same papers read by the Python version and by this one. The Python results lie in golden/, made by tools/record.sh.
//! RONRI_CORPUS names a further file of the same form, for papers that are not part of this folder.
use ronri_core::json::Json;
use ronri_core::parser::parse;
use ronri_core::model::Paper;
use ronri_core::parts::{absolute, Disk, Memory, Real};
use ronri_core::text::{folder, joined};
use ronri_core::units::Units;
use ronri_core::{dump, re};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// The files that belong to a recorded paper.
fn disk(c: &Json) -> Memory {
    let base = folder(&absolute(c.get("path").str().unwrap()));
    let mut disk = Memory::default();
    if let Json::Obj(files) = c.get("files") {
        for (k, v) in files {
            let hex = |h: &str| (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect();
            disk.0.insert(joined(&base, k), v.str().map(|s| s.as_bytes().to_vec()).or(v.get("hex").str().map(hex)).unwrap_or(vec![0xff]));
        }
    }
    disk
}
fn read(c: &Json, disk: &dyn Disk) -> Option<Paper> {
    parse(c.get("path").str().unwrap(), c.get("text").str(), &[], disk)
}
fn check(c: &Json) -> Option<String> {
    let got = if *c.get("files") == Json::Null { read(c, &Real) } else { read(c, &disk(c)) };
    let Some(got) = got else { return Some("cannot be read".into()) };
    c.get("want").differs(&dump::paper(&got), "")
}
fn result(c: &Json) -> Option<String> {
    let memory = disk(c);
    let disk: &dyn Disk = if *c.get("files") == Json::Null { &Real } else { &memory };
    let Some(paper) = read(c, disk) else { return Some("cannot be read".into()) };
    let got = dump::check(&ronri_core::check::check(&paper, disk));
    c.get("want").differs(&got, "")
}

fn run(file: &str, check: fn(&Json) -> Option<String>) {
    let data = std::fs::read_to_string(file).unwrap();
    let lines: Vec<&str> = data.lines().collect();
    let (next, bad) = (AtomicUsize::new(0), Mutex::new(BTreeMap::<String, Vec<(usize, String)>>::new()));
    std::thread::scope(|s| {
        for _ in 0..5 {
            std::thread::Builder::new()
                .stack_size(64 << 20)
                .spawn_scoped(s, || loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(l) = lines.get(i) else { return };
                    let c = Json::read(l).unwrap();
                    let d = std::panic::catch_unwind(|| check(&c)).unwrap_or_else(|e| Some(format!("PANIC {:?}", e.downcast_ref::<String>())));
                    if let Some(d) = d {
                        let kind = re!(r"\[\d+\]").sub(d.split(": ").next().unwrap(), "");
                        let name = c.get("path").str().unwrap().rsplit('/').next().unwrap();
                        bad.lock().unwrap().entry(kind).or_default().push((i, format!("{name} {d}")));
                    }
                })
                .unwrap();
        }
    });
    let bad = bad.into_inner().unwrap();
    let n: usize = bad.values().map(|x| x.len()).sum();
    println!("{} papers, {n} differ", lines.len());
    for (k, xs) in &bad {
        println!("== {k}: {}", xs.len());
        for (i, x) in xs.iter().take(8) {
            println!("   #{i} {x}");
        }
    }
    assert_eq!(n, 0);
}

#[test]
fn recorded() {
    run("golden/papers.jsonl", check);
}

#[test]
fn corpus() {
    if let Ok(f) = std::env::var("RONRI_CORPUS") {
        run(&f, check);
    }
}

/// What the checker says.
#[test]
fn results() {
    run("golden/checks.jsonl", result);
}

/// And in papers made by tools/fuzz.sh or taken from elsewhere.
#[test]
fn more() {
    if let Ok(f) = std::env::var("RONRI_CHECKS") {
        run(&f, result);
    }
}

#[test]
fn units() {
    let data = std::fs::read_to_string("golden/units.jsonl").unwrap();
    let (u, mut bad, mut n) = (Units::default(), 0, 0);
    let one = |x: Option<ronri_core::units::Unit>| x.map_or(Json::Null, |x| dump::unit(&x));
    for l in data.lines() {
        let c = Json::read(l).unwrap();
        let (how, arg, want) = (c.arr()[0].str().unwrap(), c.arr()[1].arr()[0].str().unwrap(), &c.arr()[2]);
        let got = match how {
            "read" => match u.read(arg) {
                Ok(x) => dump::unit(&x),
                Err(e) => Json::Obj(vec![("error".into(), e.msg.into()), ("hint".into(), e.hint.into())]),
            },
            "read_label" => one(u.read_label(arg)),
            "of_cell" => one(u.of_cell(arg)),
            _ => {
                let (x, sure) = u.in_prose(arg);
                Json::Arr(vec![one(x), sure.into()])
            }
        };
        n += 1;
        if let Some(d) = want.differs(&got, "") {
            bad += 1;
            if bad < 15 {
                println!("{how} {arg:?}: {d}");
            }
        }
    }
    println!("{n} units, {bad} differ");
    assert_eq!(bad, 0);
}
