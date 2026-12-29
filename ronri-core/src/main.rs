//! ronri-core parse FILE            what is read from a paper, as JSON
//! ronri-core check FILE            what the checker says about it
//! ronri-core check --json FILE     the same with everything it found out, as JSON
//! ronri-core serve FOLDER          answers {"id", "call", "body"}, one on each line, as the editor asks them
//! ronri-core time FILE [ROUNDS]    how long reading and checking take, in milliseconds
use ronri_core::{check::check, dump, model::Paper, parser::parse, parts::Real};
use std::time::Instant;

fn read(f: &str) -> Paper {
    parse(f, None, &[], &Real).unwrap_or_else(|| {
        eprintln!("cannot read {f}");
        std::process::exit(2)
    })
}
fn serve(root: &str) {
    use ronri_core::{desk, json::Json, obj};
    let root = desk::inner(&std::fs::canonicalize(root).unwrap_or(root.into()));
    let desk = std::sync::Arc::new(desk::Desk::new(&root, &[], None).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    }));
    let mut all = vec![];
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let desk = desk.clone();
        all.push(std::thread::spawn(move || {
            let ask = Json::read(&line).unwrap_or(Json::Null);
            let id = ask.get("id").clone();
            let out = match desk.call(ask.get("call").str().unwrap_or(""), ask.get("body")) {
                Ok(x) => obj! {"id": id, "out": x},
                Err(e) => obj! {"id": id, "error": e},
            };
            println!("{}", out.python());
        }));
    }
    desk.clean();
    all.into_iter().for_each(|t| drop(t.join()));
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(|x| x.as_str()).collect::<Vec<_>>()[..] {
        ["parse", f] => println!("{}", dump::paper(&read(f)).show()),
        ["check", "--json", f] => println!("{}", dump::check(&check(&read(f), &Real)).show()),
        ["check", f] => {
            let p = read(f);
            let c = check(&p, &Real);
            for d in &c.diags {
                println!("{}:{}: {}[{}]: {}", f, d.line, d.level, d.code, d.msg);
                d.notes.iter().for_each(|n| println!("    {n}"));
            }
            let errors = c.diags.iter().filter(|d| d.level == "error").count();
            println!("{errors} errors, {} warnings", c.diags.len() - errors);
            std::process::exit((errors > 0) as i32);
        }
        ["serve", root] => serve(root),
        ["time", f, ref more @ ..] => {
            let n: usize = more.first().and_then(|x| x.parse().ok()).unwrap_or(20);
            let (mut a, mut b) = (vec![], vec![]);
            for _ in 0..n.max(1) {
                let t = Instant::now();
                let p = read(f);
                a.push(t.elapsed().as_secs_f64() * 1000.0);
                let t = Instant::now();
                std::hint::black_box(check(&p, &Real));
                b.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            a.sort_by(f64::total_cmp);
            b.sort_by(f64::total_cmp);
            println!("read {:.3}  check {:.3}", a[a.len() / 2], b[b.len() / 2]);
        }
        _ => eprintln!("ronri-core parse FILE | check [--json] FILE | time FILE [ROUNDS]"),
    }
}
