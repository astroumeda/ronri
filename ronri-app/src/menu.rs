//! The menus of a Mac. Most only call act() in the page, which knows what to do.
#[cfg(target_os = "macos")]
use tauri::menu::{Menu, MenuItem, MenuItemBuilder, SubmenuBuilder};
use tauri::AppHandle;
#[cfg(target_os = "macos")]
use tauri::Wry;

#[cfg(target_os = "macos")]
const VIEWS: [(&str, &str); 7] = [("map", "Map"), ("pdf", "PDF"), ("code", "Programs"), ("numbers", "Numbers"), ("check", "Problems"), ("claude", "Claude"), ("versions", "Versions")];

#[cfg(target_os = "macos")]
pub fn make(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item = |id: &str, name: &str, key: &str| -> tauri::Result<MenuItem<Wry>> {
        let x = MenuItemBuilder::with_id(id, name);
        if key.is_empty() { x } else { x.accelerator(key) }.build(app)
    };
    let ronri = SubmenuBuilder::new(app, "Ronri").about(None).separator().services().separator().hide().hide_others().show_all().separator().item(&item("quit", "Quit Ronri", "Cmd+Q")?).build()?;
    let file = SubmenuBuilder::new(app, "File").item(&item("new", "New Paper…", "Cmd+N")?).item(&item("home", "Show All Papers", "Cmd+Shift+O")?).separator().item(&item("folder", "Change Folder…", "Cmd+O")?).item(&item("show", "Show in Finder", "")?).separator().close_window().item(&item("save", "Save", "Cmd+S")?).item(&item("pdf", "Save PDF", "")?).build()?;
    let edit = SubmenuBuilder::new(app, "Edit").item(&item("undo", "Undo", "Cmd+Z")?).item(&item("redo", "Redo", "Cmd+Shift+Z")?).separator().cut().copy().paste().select_all().build()?;
    let mut view = SubmenuBuilder::new(app, "View");
    for (k, (id, name)) in VIEWS.iter().enumerate() {
        view = view.item(&item(&format!("view:{id}"), name, &format!("Cmd+{}", k + 1))?);
    }
    let view = view.separator().item(&item("in", "Zoom In", "Cmd+Plus")?).item(&item("out", "Zoom Out", "Cmd+-")?).item(&item("fit", "Zoom to Fit", "Cmd+0")?).separator().item(&item("across", "Switch Between Map and PDF", "Cmd+J")?).item(&item("related", "Only Related Paths, or Everything", "")?).item(&item("legend", "Show Legend", "")?).separator().fullscreen().build()?;
    let paper = SubmenuBuilder::new(app, "Paper").item(&item("run", "Run", "Cmd+R")?).item(&item("stop", "Stop", "Cmd+.")?).separator().item(&item("full", "Show Hidden Parts in PDF", "")?).item(&item("draft", "Typeset Despite Errors", "")?).separator().item(&item("hide", "Hide in Paper, or Show Again", "Cmd+Shift+H")?).build()?;
    let window = SubmenuBuilder::new(app, "Window").minimize().maximize().separator().bring_all_to_front().build()?;
    let help = SubmenuBuilder::new(app, "Help").item(&item("tutorial", "Ronri Tutorial", "")?).item(&item("licences", "Licences", "")?).build()?;
    window.set_as_windows_menu_for_nsapp()?;
    help.set_as_help_menu_for_nsapp()?;
    Menu::with_items(app, &[&ronri, &file, &edit, &view, &paper, &window, &help])
}

pub fn chosen(app: &AppHandle, id: &str) {
    match id {
        "quit" => super::quit(app),
        "folder" => super::choose(app),
        "show" => {
            let root = super::hold(&tauri::Manager::state::<super::Ronri>(app).desk).root.clone();
            let (tool, root) = if cfg!(windows) { ("explorer.exe", ronri_core::desk::native(&root)) } else { ("/usr/bin/open", root.into()) };
            let _ = std::process::Command::new(tool).arg(root).spawn();
        }
        "tutorial" => drop(super::tutorial(app)),
        "licences" => drop(super::licences(app)),
        _ => {
            // the names above, and nothing that a person typed
            let (what, arg) = id.split_once(':').unwrap_or((id, ""));
            if let Some(w) = super::main_window(app) {
                let _ = w.eval(format!("window.act && act({what:?}, {arg:?} || undefined)"));
            }
        }
    }
}
