//! What the browser does for the program: `page.js` holds the other side of each of these. This is the only place with code that the
//! compiler cannot check. Things of the browser are known by a number here; 0 is none.
#![allow(unsafe_code)]

pub type H = u32;

mod raw {
    use super::H;
    #[link(wasm_import_module = "js")]
    unsafe extern "C" {
        pub safe fn next();
        pub fn sorry(p: *const u8, n: usize);
        pub fn find(p: *const u8, n: usize) -> H;
        pub fn make(p: *const u8, n: usize, up: H, cp: *const u8, cn: usize) -> H;
        pub fn text(h: H, p: *const u8, n: usize);
        pub safe fn wipe(h: H);
        pub safe fn drop(h: H);
        pub fn say(h: H, kp: *const u8, kn: usize, p: *const u8, n: usize);
        pub safe fn show(h: H, on: bool);
        pub safe fn put(h: H, x: f64, y: f64);
        pub safe fn hue(h: H, c: u32);
        pub safe fn deep(h: H, n: u32);
        pub safe fn span(h: H, lo: f64, hi: f64, step: f64, v: f64);
        pub safe fn on(h: H, kind: u32, code: u32);
        pub safe fn reveal(h: H);
        pub fn program(v: *const u8, vn: usize, f: *const u8, fl: usize) -> H;
        pub fn place(g: H, p: *const u8, n: usize) -> H;
        #[link_name = "use"]
        pub safe fn take(g: H);
        pub fn uniform4(l: H, p: *const f32, n: usize);
        pub safe fn uniform1i(l: H, v: i32);
        pub safe fn buffer() -> H;
        pub safe fn bind(k: u32, b: H);
        pub fn fill(k: u32, p: *const u8, n: usize, how: u32);
        pub safe fn array() -> H;
        pub safe fn hold(a: H);
        pub safe fn point(i: u32, n: u32, k: u32, norm: bool, step: u32, at: u32, each: u32);
        pub safe fn texture(inner: u32, w: u32, h: u32, format: u32, kind: u32, soft: bool) -> H;
        pub fn paint(t: H, w: u32, h: u32, p: *const f32);
        pub safe fn look(unit: u32, t: H);
        pub safe fn store(n: u32, inner: u32, w: u32, h: u32) -> H;
        #[link_name = "frame"]
        pub safe fn sheet() -> H;
        pub safe fn into(f: H);
        pub safe fn hang(at: u32, t: H);
        pub safe fn hang_store(at: u32, r: H);
        pub safe fn blit(from: H, to: H, a: u32, b: u32, c: u32, d: u32, soft: bool);
        pub safe fn free(k: u32, h: H);
        pub safe fn turn_on(k: u32);
        pub safe fn turn_off(k: u32);
        pub safe fn depth(k: u32, write: bool);
        pub safe fn blend(a: u32, b: u32);
        pub safe fn cull(k: u32);
        pub safe fn push(a: f32, b: f32);
        pub safe fn view(a: u32, b: u32);
        pub safe fn clear(r: f32, g: f32, b: f32, a: f32, k: u32);
        pub safe fn strip(k: u32, n: u32, many: u32);
        pub safe fn draw(k: u32, n: u32, kind: u32, at: u32, many: u32);
        pub safe fn canvas(a: u32, b: u32);
        pub safe fn lost() -> bool;
        pub safe fn dark() -> bool;
        pub safe fn slow() -> bool;
        pub safe fn high(h: H) -> f64;
    }
}
pub use raw::{array, bind, blend, blit, buffer, canvas, clear, cull, dark, deep, depth, draw, drop, free, hang, hang_store, high, hold, hue, into, look, lost, next, on, point, push, put, reveal, sheet, show, slow, span, store, strip, take, texture, turn_off, turn_on, uniform1i, view, wipe};

// Each of these hands over a slice that lives until the call is over, which is all the other side looks at.
pub fn sorry(s: &str) { unsafe { raw::sorry(s.as_ptr(), s.len()) } }
pub fn find(id: &str) -> H { unsafe { raw::find(id.as_ptr(), id.len()) } }
pub fn make(tag: &str, up: H, class: &str) -> H { unsafe { raw::make(tag.as_ptr(), tag.len(), up, class.as_ptr(), class.len()) } }
pub fn text(h: H, s: &str) { unsafe { raw::text(h, s.as_ptr(), s.len()) } }
pub fn say(h: H, k: &str, s: &str) { unsafe { raw::say(h, k.as_ptr(), k.len(), s.as_ptr(), s.len()) } }
pub fn program(v: &str, f: &str) -> H { unsafe { raw::program(v.as_ptr(), v.len(), f.as_ptr(), f.len()) } }
pub fn place(g: H, n: &str) -> H { unsafe { raw::place(g, n.as_ptr(), n.len()) } }
pub fn uniform4(l: H, v: &[[f32; 4]]) { unsafe { raw::uniform4(l, v.as_ptr().cast(), v.len()) } }
/// Numbers that lie in memory as the card takes them.
pub trait Plain: Copy {}
impl Plain for u32 {}
impl Plain for [f32; 4] {}
impl Plain for [u32; 4] {}
impl Plain for [u32; 5] {}
impl Plain for [f32; 6] {}
impl Plain for [[f32; 4]; 4] {}
pub fn fill<T: Plain>(k: u32, v: &[T], how: u32) { unsafe { raw::fill(k, v.as_ptr().cast(), size_of_val(v), how) } }
pub fn paint(t: H, w: u32, h: u32, v: &[[f32; 4]]) { if v.len() >= (w * h) as usize { unsafe { raw::paint(t, w, h, v.as_ptr().cast()) } } }

// ---- what the browser calls ----

use super::{with, App};

/// Room for bytes that come from the other side. Whoever asks gives them to one of the functions below, which takes the room back.
#[unsafe(no_mangle)]
extern "C" fn room(n: usize) -> *mut u8 { let mut v = vec![0u8; n].into_boxed_slice(); let p = v.as_mut_ptr(); std::mem::forget(v); p }
fn taken(p: *mut u8, n: usize) -> Box<[u8]> { unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, n)) } }

#[unsafe(no_mangle)]
extern "C" fn start(p: *mut u8, n: usize, coarse: bool, calm: bool) -> bool {
    let b = taken(p, n);
    super::begin(&b, coarse, calm)
}
#[unsafe(no_mangle)]
extern "C" fn resize(w: f64, h: f64, dpr: f64) { with(|a| a.resize(w, h, dpr)); }
#[unsafe(no_mangle)]
extern "C" fn frame(t: f64) { with(|a| a.frame(t)); }
#[unsafe(no_mangle)]
extern "C" fn again() { with(App::again); }
#[unsafe(no_mangle)]
extern "C" fn act(code: u32, v: f64) { with(|a| a.act(code, v)); }
#[unsafe(no_mangle)]
extern "C" fn hand(kind: u32, id: i32, x: f64, y: f64, buttons: u32, mods: u32, touch: bool, t: f64) { with(|a| a.hand(kind, id, x, y, buttons, mods, touch, t)); }
#[unsafe(no_mangle)]
extern "C" fn wheel(x: f64, y: f64, by: f64, pinch: bool) { with(|a| a.wheel(x, y, by, pinch)); }
#[unsafe(no_mangle)]
extern "C" fn key(p: *mut u8, n: usize, stage: bool, slider: bool) -> bool { let b = taken(p, n); let mut r = false; with(|a| r = a.key(&String::from_utf8_lossy(&b), stage, slider)); r }
#[unsafe(no_mangle)]
extern "C" fn seek(p: *mut u8, n: usize) { let b = taken(p, n); with(|a| a.seek(&String::from_utf8_lossy(&b))); }
