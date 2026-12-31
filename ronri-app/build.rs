//! Puts the page together from the files of the Python version, which stays the only place where it is edited.
use std::{env, fs, path::Path};

fn main() {
    let py = Path::new("../ronri");
    let page = Path::new("page");
    println!("cargo:rerun-if-changed=src/desk.js");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo:rerun-if-changed=licences.txt");
    for x in ["ronri/web", "ronri/tutorial", "examples"] {
        println!("cargo:rerun-if-changed={}", py.join(x).display());
    }
    let _ = fs::remove_dir_all(page);
    fs::create_dir_all(page.join("tutorial")).unwrap();
    for x in ["app.js", "editor.js", "style.css"] {
        fs::copy(py.join("ronri/web").join(x), page.join(x)).unwrap();
    }
    fs::copy("src/desk.js", page.join("desk.js")).unwrap();
    for x in fs::read_dir(py.join("ronri/tutorial")).unwrap().flatten() {
        fs::copy(x.path(), page.join("tutorial").join(x.file_name())).unwrap();
    }
    let index = fs::read_to_string(py.join("ronri/web/index.html")).unwrap();
    let first = "<script src=\"/editor.js\">";
    assert!(index.contains(first));
    fs::write(page.join("index.html"), index.replace(first, &format!("<script src=\"/desk.js\"></script>\n{first}"))).unwrap();

    // the licences of what the app is made of, which the tutorial leads to: Windows has no menu for it
    let page_of = |x: &str| x.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let text = fs::read_to_string("licences.txt").unwrap();
    let head = "<!DOCTYPE html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<title>Licences</title>\n<style>:root{color-scheme:light dark}pre{font:12px/1.5 ui-monospace,Consolas,monospace;white-space:pre-wrap;max-width:84ch;margin:24px auto;padding:0 20px}</style>\n";
    fs::write(page.join("licences.html"), format!("{head}<pre>{}</pre>\n</html>\n", page_of(&text))).unwrap();
    let tutorial = fs::read_to_string(page.join("tutorial/index.html")).unwrap();
    assert_eq!(tutorial.matches("</footer>").count(), 1);
    fs::write(page.join("tutorial/index.html"), tutorial.replace("</footer>", " This app also contains the work of others: <a href=\"../licences.html\">Licences</a>.</footer>")).unwrap();

    // the same examples as in the Python version
    let mut all: Vec<_> = fs::read_dir(py.join("examples")).unwrap().flatten().map(|x| x.path()).collect();
    all.retain(|p| p.extension().is_some_and(|x| ["tex", "bib", "pdf", "png", "py", "csv"].iter().any(|y| x == *y)));
    all.sort();
    let rows: Vec<String> = all.iter().map(|p| format!("({:?}, include_bytes!({:?}))", p.file_name().unwrap(), fs::canonicalize(p).unwrap())).collect();
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("examples.rs"), format!("&[{}]", rows.join(", "))).unwrap();
    tauri_build::build();
}
