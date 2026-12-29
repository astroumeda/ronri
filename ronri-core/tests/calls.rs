//! What the editor asks and gets: the same requests, answered by the Python version (tools/calls.py) and by this one.
//! RONRI_CALLS names a further file of the same form.
use ronri_core::app::{cautions, App};
use ronri_core::check::check;
use ronri_core::edit::{merge, Editor};
use ronri_core::json::Json;
use ronri_core::parser::parse;
use ronri_core::parts::{absolute, Memory};
use ronri_core::revise::Comparison;
use ronri_core::text::{folder, joined};
use ronri_core::{adopt, convert};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Which part of an answer has to be the same. An edited paper is compared by its text; opening it compares everything.
fn alike(step: &Json, got: &Json) -> Option<String> {
    let want = step.get("out");
    if *step.get("slim") == Json::Bool(true) {
        let Json::Obj(xs) = want else { return Some("no object".into()) };
        return xs.iter().find_map(|(k, x)| x.differs(got.get(k), &format!(".{k}")));
    }
    if step.get("call").str() == Some("list") {
        let names = |x: &Json| {
            let mut n: Vec<String> = x.get("files").arr().iter().map(|f| f.get("name").show()).collect();
            n.sort();
            n
        };
        return (names(want) != names(got)).then(|| format!("{:?} | {:?}", names(want), names(got)));
    }
    if let (Json::Obj(a), Json::Obj(b)) = (want.get("nodes"), got.get("nodes")) {
        if a.iter().map(|x| &x.0).ne(b.iter().map(|x| &x.0)) {
            return Some(".nodes: another order".into());
        }
    }
    want.differs(got, "")
}

fn play(c: &Json) -> Vec<(String, String)> {
    let mut app = App::new(c.get("root").str().unwrap());
    let Json::Obj(files) = c.get("files") else { return vec![] };
    for (k, v) in files {
        app.files.all.insert(format!("{}/{k}", app.root), (v.str().unwrap().as_bytes().to_vec(), 0.0));
    }
    let mut bad = vec![];
    for (i, s) in c.get("steps").arr().iter().enumerate() {
        let what = s.get("call").str().unwrap();
        app.now = s.get("now").str().unwrap().into();
        app.rand = s.get("rand").str().unwrap().into();
        app.time = i as f64;
        let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.call(what, s.get("body"))));
        let crash = s.get("crash").str().is_some();
        let d = match (&got, s.get("error").str()) {
            (Err(_), _) => Some("PANIC".into()),
            (Ok(_), _) if crash => None,
            (Ok(Ok(_)), Some(e)) => Some(format!("should fail: {e}")),
            (Ok(Err(e)), Some(w)) => (e != w).then(|| format!("error: {w} | {e}")),
            (Ok(Err(e)), None) => Some(format!("fails: {e}")),
            (Ok(Ok(got)), None) => alike(s, got),
        };
        if let Some(d) = d {
            let op = s.get("body").get("ops").arr().iter().filter_map(|o| o.get("op").str()).collect::<Vec<_>>().join("+");
            let cut = |x: &str| x.chars().take(700).collect::<String>();
            bad.push((format!("{what} {op}"), format!("step {i} {}  <- {}", cut(&d), cut(&s.get("body").get("ops").show()))));
        }
    }
    if let Json::Obj(kept) = c.get("kept") {
        let names: Vec<String> = app.files.all.keys().map(|k| k[app.root.len() + 1..].to_string()).collect();
        for (k, want) in kept {
            let Some((data, _)) = app.files.all.get(&format!("{}/{k}", app.root)) else {
                bad.push(("file".into(), format!("{k} is missing")));
                continue;
            };
            let hex = || data.iter().map(|b| format!("{b:02x}")).collect::<String>();
            let t = String::from_utf8_lossy(data);
            let same = match want {
                Json::Str(s) => *s == t || *s == hex(),
                Json::Int(n) => *n == data.len() as i64,
                want => Json::read(&t).is_some_and(|t| want.differs(&t, "").is_none()),
            };
            if !same {
                bad.push(("file".into(), format!("{k}: {} | {}", want.show().chars().take(200).collect::<String>(), t.chars().take(200).collect::<String>())));
            }
        }
        if names.len() != kept.len() {
            bad.push(("file".into(), format!("{names:?} instead of {:?}", kept.iter().map(|x| &x.0).collect::<Vec<_>>())));
        }
    }
    bad
}

fn run(file: &str) {
    let data = std::fs::read_to_string(file).unwrap();
    let lines: Vec<&str> = data.lines().collect();
    let (next, steps, bad) = (AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(BTreeMap::<String, Vec<String>>::new()));
    std::panic::set_hook(Box::new(|_| {}));
    std::thread::scope(|s| {
        for _ in 0..5 {
            let work = || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(l) = lines.get(i) else { return };
                let c = Json::read(l).unwrap();
                steps.fetch_add(c.get("steps").arr().len(), Ordering::Relaxed);
                for (kind, d) in play(&c) {
                    bad.lock().unwrap().entry(kind).or_default().push(format!("#{i} {d}"));
                }
            };
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, work).unwrap();
        }
    });
    let bad = bad.into_inner().unwrap();
    println!("{} papers, {} requests, {} answered otherwise", lines.len(), steps.into_inner(), bad.values().map(|x| x.len()).sum::<usize>());
    for (k, xs) in &bad {
        println!("== {k}: {}", xs.len());
        xs.iter().take(3).for_each(|x| println!("   {x}"));
    }
    assert!(bad.is_empty());
}

#[test]
fn requests() {
    if std::path::Path::new("golden/calls.jsonl").exists() {
        run("golden/calls.jsonl");
    }
}
#[test]
fn more() {
    if let Ok(f) = std::env::var("RONRI_CALLS") {
        run(&f);
    }
}

/// What the tests of the Python version themselves ask for, one function at a time.
fn direct(c: &Json) -> Option<String> {
    let (path, args, want) = (c.get("path").str().unwrap(), c.get("args").arr(), c.get("want"));
    let t = |k: usize| args[k].str().unwrap();
    let mut disk = Memory::default();
    if let Json::Obj(files) = c.get("files") {
        for (k, v) in files {
            let hex = |h: &str| (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect();
            disk.0.insert(joined(&folder(&absolute(path)), k), v.str().map(|s| s.as_bytes().to_vec()).or(v.get("hex").str().map(hex)).unwrap_or(vec![0xff]));
        }
    }
    let read = |path: &str, t: &str| parse(path, Some(t), &[], &disk).unwrap();
    let or = |x: Result<Json, String>| x.unwrap_or_else(|e| Json::Obj(vec![("error".into(), e.into())]));
    let list = |x: &[String]| Json::Arr(x.iter().map(|x| x.clone().into()).collect());
    let got = match c.get("what").str().unwrap() {
        "to_tex" => convert::to_tex(&read(path, t(0))).into(),
        "template" => convert::template(t(0)).into(),
        "guess" => adopt::guess(path, t(0), &disk),
        "settle" => adopt::settle(path, t(0), &args[1], &disk),
        "adopt" => or(adopt::adopt(path, t(0), &args[1], &args[2], &args[3], &disk).map(Json::from)),
        "cautions" => list(&cautions(&read(path, t(0)), &read(path, t(1)))),
        "merge" => merge(t(0), t(1), &args[2].arr().iter().filter_map(|x| x.int()).collect::<Vec<_>>()).into(),
        "apply" => {
            let mut ed = Editor::new(path, t(0), &disk);
            or(ed.apply(&args[1]).map(|r| Json::Arr(vec![r.map_or(Json::Null, |r| r.into()), ed.text().into()])))
        }
        _ => {
            let (a, b) = (read(t(0), t(1)), read(path, t(2)));
            let (a, b) = (check(&a, &disk), check(&b, &disk));
            let c = Comparison::new(&a, &b);
            Json::Arr(vec![list(&c.weaker), list(&c.unsure), list(&c.stronger), c.verdict().into()])
        }
    };
    want.differs(&got, "")
}
#[test]
fn functions() {
    let data = std::fs::read_to_string("golden/direct.jsonl").unwrap();
    let (mut n, mut bad) = (BTreeMap::<String, usize>::new(), 0);
    for (i, l) in data.lines().enumerate() {
        let c = Json::read(l).unwrap();
        let what = c.get("what").str().unwrap().to_string();
        if let Some(d) = direct(&c) {
            bad += 1;
            println!("#{i} {what} {}", d.chars().take(900).collect::<String>());
        }
        *n.entry(what).or_default() += 1;
    }
    println!("{n:?}, {bad} differ");
    assert_eq!(bad, 0);
}
