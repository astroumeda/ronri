//! Only in a build for tests: runs the script named in RONRI_TEST in the page, and writes what it reports, and pictures of the window.
use tauri::webview::{PageLoadEvent, PageLoadPayload};
use tauri::{AppHandle, Manager, Webview, Wry};

pub fn loaded(w: &Webview<Wry>, p: &PageLoadPayload<'_>) {
    if let (PageLoadEvent::Finished, "main", Some(at)) = (p.event(), w.label(), std::env::var_os("RONRI_TEST")) {
        let _ = w.eval(std::fs::read_to_string(at).unwrap());
    }
}
/// what: "say" adds a line to RONRI_TEST_OUT, "picture" writes one of the window named, "menu" chooses an item, "windows" lists them.
#[tauri::command]
pub async fn tested(app: AppHandle, what: String, arg: String) -> Result<String, String> {
    let out = std::env::var("RONRI_TEST_OUT").map_err(|e| e.to_string())?;
    match what.as_str() {
        "say" => {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&out).map_err(|e| e.to_string())?;
            writeln!(f, "{arg}").map_err(|e| e.to_string())?;
        }
        "menu" => super::menu::chosen(&app, &arg),
        "hide" => drop(super::main_window(&app).map(|w| w.hide())),
        "quit" => {
            // what a person does with the menu while the window is out of sight
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(arg.parse().unwrap_or(1)));
                super::menu::chosen(&app, "quit");
            });
        }
        #[cfg(target_os = "macos")]
        "sizes" => {
            let (w, (send, got)) = (super::main_window(&app).ok_or("no window")?, std::sync::mpsc::channel());
            let more = format!("outer {:?} inner {:?}", w.outer_size(), w.inner_size());
            w.with_webview(move |w| unsafe {
                let view = &*(w.inner() as *const objc2_web_kit::WKWebView);
                let (f, win) = (view.frame(), view.window());
                let _ = send.send(format!("view {f:?} safe {:?} window {:?} layout {:?} mask {:?}", view.safeAreaInsets(), win.as_ref().map(|w| w.frame()), win.as_ref().map(|w| w.contentLayoutRect()), win.as_ref().map(|w| w.styleMask())));
            })
            .map_err(|e| e.to_string())?;
            return Ok(format!("{more} {}", got.recv().unwrap_or_default()));
        }
        // the last link of a page
        "link" => drop(app.get_webview_window(&arg).map(|w| w.eval("[...document.querySelectorAll('a[href]')].pop().click()"))),
        "close" => drop(super::main_window(&app).map(|w| w.close())),
        "folder" => super::after_saving(&app, super::Then::Folder(ronri_core::desk::inner(std::path::Path::new(&arg)))),
        "windows" => return Ok(app.webview_windows().values().map(|w| format!("{}|{}|{}", w.label(), w.title().unwrap_or_default(), w.url().map_or(String::new(), |u| u.to_string()))).collect::<Vec<_>>().join("\n")),
        // on Windows a picture of the whole screen, which shows the window as a person sees it
        #[cfg(windows)]
        "picture" => {
            let (label, name) = arg.split_once(' ').ok_or("which?")?;
            let _ = app.get_webview_window(label).ok_or("no such window")?.set_focus();
            let script = format!("Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $p = New-Object System.Drawing.Bitmap $b.Width,$b.Height; [System.Drawing.Graphics]::FromImage($p).CopyFromScreen(0, 0, 0, 0, $p.Size); $p.Save('{out}-{name}.png')");
            let done = tauri::async_runtime::spawn_blocking(move || {
                std::thread::sleep(std::time::Duration::from_millis(400));
                let mut c = std::process::Command::new("powershell.exe");
                std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
                c.args(["-NoProfile", "-Command", &script]).status().is_ok_and(|s| s.success())
            });
            return Ok(done.await.unwrap_or(false).to_string());
        }
        #[cfg(target_os = "macos")]
        "picture" => {
            let (label, name) = arg.split_once(' ').ok_or("which?")?;
            let (w, to) = (app.get_webview_window(label).ok_or("no such window")?, format!("{out}-{name}.png"));
            let (send, got) = std::sync::mpsc::channel::<bool>();
            w.with_webview(move |w| unsafe {
                let view = &*(w.inner() as *const objc2_web_kit::WKWebView);
                let done = block2::RcBlock::new(move |image: *mut objc2_app_kit::NSImage, _: *mut objc2_foundation::NSError| {
                    let data = image.as_ref().and_then(|i| i.TIFFRepresentation()).and_then(|t| objc2_app_kit::NSBitmapImageRep::imageRepWithData(&t));
                    let png = data.and_then(|d| d.representationUsingType_properties(objc2_app_kit::NSBitmapImageFileType::PNG, &objc2_foundation::NSDictionary::new()));
                    let _ = send.send(png.is_some_and(|p| std::fs::write(&to, p.to_vec()).is_ok()));
                });
                view.takeSnapshotWithConfiguration_completionHandler(None, &done);
            })
            .map_err(|e| e.to_string())?;
            let ok = tauri::async_runtime::spawn_blocking(move || got.recv_timeout(std::time::Duration::from_secs(10)).unwrap_or(false)).await;
            return Ok(ok.unwrap_or(false).to_string());
        }
        _ => return Err("unknown".into()),
    }
    Ok(String::new())
}
