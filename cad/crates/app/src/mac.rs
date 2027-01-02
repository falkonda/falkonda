//! What only a Mac has: the menu at the top of the screen, files that are opened with the program while it runs, the three buttons
//! of the window, and what was chosen in the system's settings.
#![allow(unsafe_code)]
use app_ui::tongue::shown;
use ecad_say::{Said, say};
use crate::desktop::Asks;
use crate::window::News;
use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem, NSView, NSWindowButton, NSWorkspace};
use objc2_foundation::{NSArray, NSPoint, NSString, NSURL, NSUserDefaults, ns_string};
use std::path::PathBuf;
use std::sync::OnceLock;
use winit::event_loop::EventLoopProxy;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

static MAIL: OnceLock<EventLoopProxy<News>> = OnceLock::new();
fn tell(n: News) { if let Some(m) = MAIL.get() { let _ = m.send_event(n); } }

/// Hears what the system says to the program itself. winit has the place for that and passes none of it on, so its class learns
/// it here. It has to be called when the event loop is made and before it runs: files that start the program come at once.
pub fn attend(mail: EventLoopProxy<News>) {
    let _ = MAIL.set(mail);
    let Some(c) = AnyClass::get(c"WinitApplicationDelegate") else { return };
    let c = std::ptr::from_ref(c).cast_mut();
    // SAFETY: each function has the arguments that its selector is called with, and the types say the same.
    unsafe {
        class_addMethod(c, sel!(application:openURLs:), std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, &NSArray<NSURL>), Imp>(opened), c"v@:@@".as_ptr());
        class_addMethod(c, sel!(applicationShouldTerminate:), std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize, Imp>(quits), c"Q@:@".as_ptr());
        class_addMethod(c, sel!(applicationSupportsSecureRestorableState:), std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> objc2::runtime::Bool, Imp>(safely), c"B@:@".as_ptr());
        for (s, _) in edits().into_iter().chain([(sel!(falkondaPress:), "")]) {
            class_addMethod(c, s, std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, &NSMenuItem), Imp>(chosen), c"v@:@".as_ptr());
        }
    }
}
extern "C-unwind" fn opened(_: &AnyObject, _: Sel, _: &AnyObject, l: &NSArray<NSURL>) {
    for p in l.iter().filter(|u| u.isFileURL()).filter_map(|u| u.path()) { tell(News::Open(PathBuf::from(p.to_string()))); }
}
/// The program ends by itself once everybody was asked who would lose something.
extern "C-unwind" fn quits(_: &AnyObject, _: Sel, _: &AnyObject) -> usize { tell(News::Quit); 0 }
extern "C-unwind" fn safely(_: &AnyObject, _: Sel, _: &AnyObject) -> objc2::runtime::Bool { objc2::runtime::Bool::YES }
extern "C-unwind" fn chosen(_: &AnyObject, s: Sel, m: &NSMenuItem) {
    let key = edits().into_iter().find(|e| e.0 == s).map(|e| e.1.to_string());
    let key = key.or_else(|| m.representedObject()?.downcast::<NSString>().ok().map(|k| k.to_string()));
    if let Some(k) = key { tell(News::Press(k)); }
}
/// These have names of the system, so that they work in its file dialog as well. In our window nothing knows them, and they arrive here.
fn edits() -> [(Sel, &'static str); 6] { [(sel!(undo:), "Ctrl Z"), (sel!(redo:), "Ctrl Shift Z"), (sel!(cut:), "Ctrl X"), (sel!(copy:), "Ctrl C"), (sel!(paste:), "Ctrl V"), (sel!(selectAll:), "Ctrl A")] }

/// What a line of the menu does.
enum Does { /** The same as this key in the window. */ Press(&'static str), /** Something that the system does, with this key. */ System(Sel, &'static str), /** One of `edits`. */ Edit(usize), Line }

/// The menu at the top of the screen. Whatever stands in it can be done in the window too.
pub fn menu() {
    use Does::{Edit, Line, Press, System};
    let Some(m) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(m);
    let me = crate::who().name;
    let (about, hide, quit) = (say!("About {me}"), say!("Hide {me}"), say!("Quit {me}"));
    let bar = NSMenu::new(m);
    let all: [(Said, &[(Said, Does)]); 6] = [
        (Said::same(me), &[(about, System(sel!(orderFrontStandardAboutPanel:), "")), (Said::same(""), Line), (say!("Settings…"), Press("Ctrl ,")), (Said::same(""), Line), (hide, System(sel!(hide:), "Ctrl H")), (say!("Hide Others"), System(sel!(hideOtherApplications:), "Ctrl Alt H")), (say!("Show All"), System(sel!(unhideAllApplications:), "")), (Said::same(""), Line), (quit, System(sel!(terminate:), "Ctrl Q"))]),
        (say!("File"), &[(say!("New"), Press("Ctrl N")), (say!("Open…"), Press("Ctrl O")), (Said::same(""), Line), (say!("Save"), Press("Ctrl S")), (say!("Save As…"), Press("Ctrl Shift S")), (say!("Export…"), Press("Ctrl E")), (Said::same(""), Line), (say!("Close Tab"), Press("Ctrl W"))]),
        (say!("Edit"), &[(say!("Undo"), Edit(0)), (say!("Redo"), Edit(1)), (Said::same(""), Line), (say!("Cut"), Edit(2)), (say!("Copy"), Edit(3)), (say!("Paste"), Edit(4)), (say!("Select All"), Edit(5)), (Said::same(""), Line), (say!("Find or Do Anything"), Press("Ctrl K"))]),
        (say!("View"), &[(say!("Enter Full Screen"), System(sel!(toggleFullScreen:), "Control Ctrl F"))]),
        (say!("Window"), &[(say!("Minimize"), System(sel!(performMiniaturize:), "Ctrl M")), (say!("Zoom"), System(sel!(performZoom:), ""))]),
        (say!("Help"), &[(say!("Guides"), Press("F1"))]),
    ];
    for (name, lines) in all {
        let sub = NSMenu::initWithTitle(NSMenu::alloc(m), &NSString::from_str(&shown(&name)));
        for (name, does) in lines {
            let line: Retained<NSMenuItem> = match does {
                Line => NSMenuItem::separatorItem(m),
                Press(k) => {
                    let i = item(m, name, sel!(falkondaPress:), k);
                    // SAFETY: `chosen` looks what it is.
                    unsafe { i.setRepresentedObject(Some(&NSString::from_str(k))); }
                    i
                }
                System(s, k) => item(m, name, *s, k),
                Edit(n) => { let (s, k) = edits()[*n]; item(m, name, s, k) }
            };
            sub.addItem(&line);
        }
        let top = NSMenuItem::new(m);
        top.setSubmenu(Some(&sub));
        bar.addItem(&top);
        match name.english() { "Window" => app.setWindowsMenu(Some(&sub)), "Help" => app.setHelpMenu(Some(&sub)), _ => {} }
    }
    app.setMainMenu(Some(&bar));
}
fn item(m: MainThreadMarker, name: &Said, does: Sel, key: &str) -> Retained<NSMenuItem> {
    let (mut held, mut key) = (NSEventModifierFlags::empty(), key);
    for (word, flag) in [("Control ", NSEventModifierFlags::Control), ("Ctrl ", NSEventModifierFlags::Command), ("Alt ", NSEventModifierFlags::Option), ("Shift ", NSEventModifierFlags::Shift)] {
        if let Some(k) = key.strip_prefix(word) { (held, key) = (held | flag, k); }
    }
    // F1 is the first of the letters that Apple gives to its keys
    let sign = if key == "F1" { "\u{F704}".to_string() } else { key.to_lowercase() };
    // SAFETY: who hears the selector takes one argument, the line of the menu.
    let i = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(m), &NSString::from_str(&shown(name)), Some(does), &NSString::from_str(&sign)) };
    i.setKeyEquivalentModifierMask(held);
    i
}

/// Puts the three buttons of the window into the middle of a bar this high.
pub fn lights(w: &Window, high: f64) {
    let Ok(RawWindowHandle::AppKit(h)) = w.window_handle().map(|h| h.as_raw()) else { return };
    if MainThreadMarker::new().is_none() { return; }
    // SAFETY: winit gives the view of a window that lives as long as `w`, and this is the thread it belongs to.
    let view = unsafe { h.ns_view.cast::<NSView>().as_ref() };
    let Some(win) = view.window() else { return };
    let all = [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton].map(|b| win.standardWindowButton(b));
    // the bar of the system around them only shows what lies within it
    // SAFETY: both are asked for on the thread they belong to and not kept.
    let Some(around) = all[0].as_ref().and_then(|b| unsafe { b.superview()?.superview() }) else { return };
    // the system puts them back at its next look, as after a new title. So that has to come first
    around.layoutSubtreeIfNeeded();
    let top = (high - all[0].as_ref().map_or(0.0, |b| b.frame().size.height)) / 2.0;
    if around.frame().size.height == high && all[0].as_ref().is_some_and(|b| b.frame().origin == NSPoint::new(14.0, top)) { return; }
    let mut f = around.frame();
    (f.origin.y, f.size.height) = (win.frame().size.height - high, high);
    around.setFrame(f);
    for (i, b) in all.iter().flatten().enumerate() { b.setFrameOrigin(NSPoint::new(14.0 + 20.0 * i as f64, top)); }
}

/// What was chosen in the system's settings.
pub fn asks() -> Asks {
    let look = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleInterfaceStyle"));
    let s = NSWorkspace::sharedWorkspace();
    Asks { dark: look.is_some_and(|l| l.to_string() == "Dark"), calm: s.accessibilityDisplayShouldReduceMotion(), clear: s.accessibilityDisplayShouldIncreaseContrast(), text: 1.0 }
}
