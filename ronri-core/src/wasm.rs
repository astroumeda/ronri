//! The way in for a page: bytes go in and out through the memory of the module. web/core.js is the other side.
use crate::app::App;
use crate::json::Json;
use std::cell::RefCell;

thread_local! {
    static APP: RefCell<App> = RefCell::new(App::new("/papers"));
    /// the last answer, kept until the next one
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Room for something the page wants to hand over. The function it is given to takes it back.
#[no_mangle]
pub extern "C" fn room(len: usize) -> *mut u8 {
    Box::leak(vec![0u8; len].into_boxed_slice()).as_mut_ptr()
}
/// # Safety
/// `at` has to come from `room(len)`.
unsafe fn taken(at: *mut u8, len: usize) -> Vec<u8> {
    Vec::from_raw_parts(at, len, len)
}
fn answer(x: Vec<u8>) -> *const u8 {
    OUT.with(|o| {
        *o.borrow_mut() = x;
        o.borrow().as_ptr()
    })
}
#[no_mangle]
pub extern "C" fn length() -> usize {
    OUT.with(|o| o.borrow().len())
}

/// Puts a file into the folder.
/// # Safety
/// Both places have to come from `room`.
#[no_mangle]
pub unsafe extern "C" fn put(name: *mut u8, n: usize, data: *mut u8, m: usize, time: f64) {
    let (name, data) = (String::from_utf8_lossy(&taken(name, n)).into_owned(), taken(data, m));
    APP.with(|a| {
        let mut a = a.borrow_mut();
        let path = format!("{}/{name}", a.root);
        a.files.all.insert(path, (data, time));
    });
}
/// The content of a file, or nothing.
/// # Safety
/// The place has to come from `room`.
#[no_mangle]
pub unsafe extern "C" fn get(name: *mut u8, n: usize) -> *const u8 {
    let name = String::from_utf8_lossy(&taken(name, n)).into_owned();
    answer(APP.with(|a| {
        let a = a.borrow();
        a.files.all.get(&format!("{}/{name}", a.root)).map_or(vec![], |x| x.0.clone())
    }))
}
/// Answers a request: {call, body, now, time, rand} gives {out or error, changed: [[name, still there]]}.
/// # Safety
/// The place has to come from `room`.
#[no_mangle]
pub unsafe extern "C" fn call(at: *mut u8, n: usize) -> *const u8 {
    let ask = String::from_utf8_lossy(&taken(at, n)).into_owned();
    let ask = Json::read(&ask).unwrap_or(Json::Null);
    answer(APP.with(|a| {
        let mut a = a.borrow_mut();
        a.now = ask.get("now").str().unwrap_or("").into();
        a.rand = ask.get("rand").str().unwrap_or("").into();
        a.time = match ask.get("time") {
            Json::Num(x) => *x,
            x => x.int().unwrap_or(0) as f64,
        };
        let got = a.call(ask.get("call").str().unwrap_or(""), ask.get("body"));
        let touched = std::mem::take(&mut a.files.touched);
        let changed: Vec<Json> = touched.iter().map(|p| Json::Arr(vec![p[a.root.len() + 1..].into(), a.files.all.contains_key(p).into()])).collect();
        match got {
            Ok(out) => obj! {"out": out, "changed": changed},
            Err(e) => obj! {"error": e, "changed": changed},
        }
        .show()
        .into_bytes()
    }))
}
