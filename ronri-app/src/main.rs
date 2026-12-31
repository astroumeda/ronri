//! The window of Ronri. The checker, the programs, LaTeX and the files are `ronri_core::desk`; the page is the one of the Python version.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(any(target_os = "macos", feature = "selftest"))]
mod menu;
#[cfg(windows)]
mod pdf;
#[cfg(feature = "selftest")]
mod selftest;

use ronri_core::app::Store;
use ronri_core::desk::{self, Desk, Draw, Folder};
use ronri_core::json::Json;
use ronri_core::parts::Disk;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::ipc::Response;
use tauri::utils::config::BackgroundThrottlingPolicy;
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

static EXAMPLES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/examples.rs"));
#[cfg(windows)]
const DRAW: Option<Draw> = Some(pdf::pages);
#[cfg(not(windows))]
const DRAW: Option<Draw> = None;

/// What to do once the page has saved what was being typed.
#[derive(Clone)]
enum Then {
    Quit,
    Folder(String),
}
struct Ronri {
    desk: Mutex<Arc<Desk>>,
    then: Mutex<Option<Then>>,
    asked: AtomicU64,
}
fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- what is remembered: the folder, and how large the window was ----
fn settings() -> String {
    format!("{}/app.json", desk::state_folder())
}
fn remembered() -> Json {
    Folder.read(&settings()).and_then(|x| String::from_utf8(x).ok()).and_then(|x| Json::read(&x)).unwrap_or(Json::Null)
}
fn remember(key: &str, value: Json) {
    let mut all = match remembered() {
        Json::Obj(x) => x,
        _ => vec![],
    };
    all.retain(|x| x.0 != key);
    all.push((key.into(), value));
    let _ = Folder.put(&settings(), Json::Obj(all).python().into_bytes(), 0.0);
}

fn open(root: &str) -> Result<Arc<Desk>, String> {
    Desk::new(root, EXAMPLES, DRAW).map(Arc::new)
}
/// The folder of papers: the one asked for, the one chosen before, or Ronri in the home folder.
fn start() -> Result<(Arc<Desk>, Option<String>), String> {
    if let Some(x) = std::env::var_os("RONRI_HOME").filter(|x| !x.is_empty()) {
        return Ok((open(&desk::inner(Path::new(&x)))?, None));
    }
    let usual = format!("{}/Ronri", desk::home());
    let Some(chosen) = remembered().get("folder").str().map(String::from) else { return Ok((open(&usual)?, None)) };
    // a disk that is not there now: say so, and do not make an empty folder in its place
    let got = if Folder.is_folder(&chosen) { open(&chosen) } else { Err(format!("The folder {} is not there.", desk::native(&chosen).display())) };
    match got {
        Ok(x) => Ok((x, None)),
        Err(e) => Ok((open(&usual)?, Some(e))),
    }
}

// ---- requests of the page ----
#[tauri::command]
async fn call(app: AppHandle, window: WebviewWindow, state: State<'_, Ronri>, what: String, body: String) -> Result<Response, String> {
    if window.label() != "main" {
        return Err("this page asks for nothing".into());
    }
    match what.as_str() {
        "tutorial" => tutorial(&app).map(|_| Response::new("{}".to_string())).map_err(|e| e.to_string()),
        "folder" => {
            choose(&app);
            Ok(Response::new("{}".to_string()))
        }
        _ => {
            let desk = hold(&state.desk).clone();
            let got = tauri::async_runtime::spawn_blocking(move || desk.ask(&what, &body)).await;
            got.map_err(|_| "That did not work".to_string())?.map(Response::new)
        }
    }
}
/// The page has saved, or could not.
#[tauri::command]
fn finished(app: AppHandle, window: WebviewWindow, state: State<'_, Ronri>, ok: bool) {
    let then = hold(&state.then).take();
    if let Some(then) = then.filter(|_| window.label() == "main") {
        go_on(&app, then, ok);
    }
}
fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}
/// First let the page save what is being typed.
fn after_saving(app: &AppHandle, then: Then) {
    let state = app.state::<Ronri>();
    let turn = state.asked.fetch_add(1, Ordering::SeqCst) + 1;
    *hold(&state.then) = Some(then);
    let Some(w) = main_window(app) else { return app.exit(0) };
    let _ = w.eval("window.desk ? desk.finish() : window.__TAURI__.core.invoke('finished', {ok: true})");
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        let state = app.state::<Ronri>();
        let late = if state.asked.load(Ordering::SeqCst) == turn { hold(&state.then).take() } else { None };
        if let Some(then) = late {
            go_on(&app, then, false);
        }
    });
}
fn go_on(app: &AppHandle, then: Then, ok: bool) {
    match then {
        Then::Quit if ok => app.exit(0),
        Then::Quit => {
            let end = app.clone();
            let box_ = app.dialog().message("The file was also changed outside the app, or saving is taking long. If you quit now, the last changes are lost.").title("There are unsaved changes").kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::OkCancelCustom("Go Back".into(), "Quit Anyway".into()));
            over(app, box_).show(move |back| {
                if !back {
                    end.exit(0)
                }
            });
        }
        Then::Folder(_) if !ok => say(app, "The folder was not changed", "The paper that is open could not be saved. Settle that first."),
        Then::Folder(path) => match open(&path) {
            Err(e) => say(app, "The folder was not changed", &e),
            Ok(new) => {
                remember("folder", path.into());
                let old = std::mem::replace(&mut *hold(&app.state::<Ronri>().desk), new);
                std::thread::spawn(move || old.clean());
                if let Some(w) = main_window(app) {
                    let _ = w.eval("location.reload()");
                }
            }
        },
    }
}
type Message = tauri_plugin_dialog::MessageDialogBuilder<tauri::Wry>;
fn over(app: &AppHandle, m: Message) -> Message {
    match main_window(app) {
        Some(w) => m.parent(&w),
        None => m,
    }
}
fn say(app: &AppHandle, title: &str, text: &str) {
    over(app, app.dialog().message(text).title(title).kind(MessageDialogKind::Warning)).show(|_| {});
}
fn choose(app: &AppHandle) {
    let mut ask = app.dialog().file().set_title("Choose the folder that holds your papers (.tex)").set_can_create_directories(true);
    if let Some(w) = main_window(app) {
        ask = ask.set_parent(&w);
    }
    let app = app.clone();
    ask.pick_folder(move |got| {
        if let Some(path) = got.and_then(|x| x.into_path().ok()) {
            after_saving(&app, Then::Folder(desk::inner(&path)));
        }
    });
}

// ---- windows ----
/// Only its own pages may be opened: nothing here leads out of the app.
fn own(url: &tauri::Url) -> bool {
    url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost") || url.as_str() == "about:blank"
}
/// A hidden window is not put to sleep: a run that ends, and saving before the app closes, need the page.
fn window<'a>(app: &'a AppHandle, label: &str, page: &str, title: &str) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into())).title(title).incognito(true).disable_drag_drop_handler().background_throttling(BackgroundThrottlingPolicy::Disabled).on_navigation(own).on_new_window(|_, _| NewWindowResponse::Deny)
}
fn beside(app: &AppHandle, label: &str, page: &str, title: &str) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.unminimize();
        return w.set_focus();
    }
    window(app, label, page, title).inner_size(920.0, 820.0).build().map(|_| ())
}
fn tutorial(app: &AppHandle) -> tauri::Result<()> {
    beside(app, "tutorial", "tutorial/index.html", "Ronri Tutorial")
}
#[cfg(any(target_os = "macos", feature = "selftest"))]
fn licences(app: &AppHandle) -> tauri::Result<()> {
    beside(app, "licences", "licences.html", "Licences")
}
fn first(app: &AppHandle, note: Option<String>) -> tauri::Result<()> {
    let was = remembered();
    let side = |k: &str, least: i64, usual: i64| was.get("window").get(k).int().unwrap_or(usual).clamp(least, 6000) as f64;
    let w = window(app, "main", "index.html", "Ronri").inner_size(side("width", 640, 1320), side("height", 440, 860)).min_inner_size(640.0, 440.0).maximized(*was.get("window").get("full") == Json::Bool(true)).on_document_title_changed(|w, t| {
        let _ = w.set_title(&t);
    });
    w.build()?;
    if let Some(e) = note {
        say(app, "Your folder cannot be used", &format!("{e} The papers in the usual folder are shown for now. Choose another with Choose Folder…"));
    }
    Ok(())
}
fn size(app: &AppHandle) {
    let Some(w) = main_window(app) else { return };
    let (Ok(s), Ok(k), Ok(full)) = (w.inner_size(), w.scale_factor(), w.is_maximized()) else { return };
    let was = remembered();
    let s = s.to_logical::<f64>(k);
    let keep = |k: &str, now: f64| if full { was.get("window").get(k).int().unwrap_or(now as i64) } else { now.round() as i64 };
    remember("window", ronri_core::obj! {"width": keep("width", s.width), "height": keep("height", s.height), "full": full});
}

#[cfg(windows)]
const NEEDS: &str = "\nRonri needs WebView2, which is part of Windows 11 and can be installed on Windows 10.";
#[cfg(not(windows))]
const NEEDS: &str = "";
/// There is no window yet, or there cannot be one, so the reason is given in a box of the system.
fn give_up(why: &str) -> ! {
    eprintln!("Ronri could not start: {why}");
    if !cfg!(feature = "selftest") {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Ronri could not start").set_description(why).show();
    }
    std::process::exit(2)
}

fn main() {
    desk::opened_by_a_person();
    let (desk, note) = start().unwrap_or_else(|e| give_up(&e));
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    let builder = builder.manage(Ronri { desk: Mutex::new(desk), then: Mutex::default(), asked: AtomicU64::new(0) });
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::make).on_menu_event(|app, e| menu::chosen(app, e.id().as_ref()));
    #[cfg(not(feature = "selftest"))]
    let builder = builder.invoke_handler(tauri::generate_handler![call, finished]);
    #[cfg(feature = "selftest")]
    let builder = builder.invoke_handler(tauri::generate_handler![call, finished, selftest::tested]).on_page_load(selftest::loaded);
    let builder = builder.setup(move |app| {
        first(app.handle(), note).unwrap_or_else(|e| give_up(&format!("{e}{NEEDS}")));
        Ok(())
    });
    let builder = builder.on_window_event(|w, e| {
        if let (WindowEvent::CloseRequested { api, .. }, "main") = (e, w.label()) {
            api.prevent_close();
            quit(w.app_handle());
        }
    });
    let app = builder.build(tauri::generate_context!()).unwrap_or_else(|e| give_up(&e.to_string()));
    app.run(|app, e| {
        if let RunEvent::Exit = e {
            let desk = hold(&app.state::<Ronri>().desk).clone();
            desk.clean();
        }
    });
}
fn quit(app: &AppHandle) {
    size(app);
    after_saving(app, Then::Quit);
}
