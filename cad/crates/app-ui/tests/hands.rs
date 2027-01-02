//! The interface under a hand: pointer, wheel, keys and typing, without a window.
use app_ui::el::{Cursor, El, Field, Mods, Phase, Put, Raw, col, field, key, row, space, text};
use app_ui::font::{Fonts, Type};
use app_ui::geom::{Color, pt, rgb};
use app_ui::scene::{Icons, Studio};
use app_ui::ui::{Clipboard, Key, Look, Ui};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Default)]
struct Pocket(Rc<RefCell<Option<String>>>);
impl Clipboard for Pocket {
    fn get(&mut self) -> Option<String> { self.0.borrow().clone() }
    fn set(&mut self, t: String) { *self.0.borrow_mut() = Some(t); }
}

fn ui(root: El<String>) -> (Ui<String>, Pocket) {
    let c = rgb(0x202020);
    let clip = Pocket::default();
    let fonts = Fonts::new(&[], &["Noto Sans", "DejaVu Sans", "Segoe UI"], &["DejaVu Sans Mono", "Consolas"]);
    let mut u = Ui::new(Studio::new(fonts, Icons::parse("").unwrap()), Look { ink: c, new: c, gone: c, focus: c, thumb: c, chosen: rgb(1) }, Box::new(clip.clone()));
    u.size = (400.0, 300.0);
    u.show(root);
    (u, clip)
}
fn say(s: &str) -> String { s.to_string() }
/// A field that tells everything that happens to it.
fn typed(id: &str, now: &str) -> El<String> {
    let tell = |what: &'static str| -> Option<Rc<dyn Fn(String) -> String>> { Some(Rc::new(move |t: String| format!("{what} {t}"))) };
    field(Field { text: now.into(), hint: "Name".into(), ty: Type::new(15.0), color: Color::NONE, hint_color: Color::NONE, mark: Color::NONE, put: Put::Start, change: tell("change"), enter: tell("enter"), leave: tell("leave"), cancel: Some(say("cancel")) }).id(id).size(200.0, 30.0)
}
fn press(u: &mut Ui<String>, x: f32, y: f32, b: u8) -> Vec<String> { let mut v = u.moved(pt(x, y)); v.extend(u.down(b)); v.extend(u.release(b)); v }
fn write(u: &mut Ui<String>, t: &str) -> Vec<String> { let mut v = vec![]; for c in t.chars() { u.typed(&c.to_string(), &mut v); } v }
fn hit(u: &mut Ui<String>, k: Key, m: Mods) -> Vec<String> { u.mods = m; let mut v = vec![]; u.key(k, &mut v); u.mods = Mods::default(); v }
const NO: Mods = Mods { shift: false, ctrl: false, alt: false };
const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };
const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false };

#[test]
fn a_click_counts_where_it_began() {
    let (mut u, _) = ui(row().align(Put::Start).kid(row().id("a").size(100.0, 40.0).click(say("a")).menu(say("a menu")).double(say("a twice"))).kid(row().id("b").size(100.0, 40.0).click(say("b"))));
    assert_eq!(press(&mut u, 20.0, 20.0, 0), ["a"]);
    assert_eq!(press(&mut u, 21.0, 20.0, 0), ["a twice"]);
    assert_eq!(press(&mut u, 20.0, 20.0, 2), ["a menu"]);
    // pressed on one and let go on the other: nobody is meant
    u.moved(pt(150.0, 20.0));
    u.down(0);
    u.moved(pt(20.0, 20.0));
    assert!(u.release(0).is_empty());
    assert!(press(&mut u, 300.0, 200.0, 0).is_empty());
}

#[test]
fn a_menu_of_the_desktop_comes_with_the_press() {
    let (mut u, _) = ui(row().align(Put::Start).kid(row().id("bar").size(100.0, 40.0).menu_at_once(say("desktop")).click(say("bar"))));
    u.moved(pt(10.0, 10.0));
    assert_eq!(u.down(2), ["desktop"]);
    // the desktop may keep the end of it for itself, and nothing is left hanging
    assert!(!u.pressed() && u.release(2).is_empty());
    assert_eq!(press(&mut u, 10.0, 10.0, 0), ["bar"]);
}

#[test]
fn a_note_hangs_in_the_window_and_lies_above_its_panel() {
    use app_ui::el::{Side, To, col, key};
    let red = app_ui::geom::rgb(0xff0000);
    let blue = app_ui::geom::rgb(0x0000ff);
    // a small field in a panel that cuts off what is outside of it, with something below it
    let field = row().id("field").size(50.0, 25.0).kid(row().id("note").size(160.0, 30.0).fill(red).hang(To::Key(key("field")), Side::BelowEnd, 5.0).through());
    let panel = col().clip().abs(Some(300.0), Some(10.0), None, None).size(80.0, 40.0).align(Put::Start).kid(field).kid(row().id("under").size(80.0, 25.0).fill(blue));
    let (mut u, _) = ui(row().size(400.0, 300.0).kid(panel));
    let (f, n) = (u.rect(key("field")).unwrap(), u.rect(key("note")).unwrap());
    assert_eq!((n.w, n.h, n.y), (160.0, 30.0, f.bottom() + 5.0));
    assert_eq!(n.right(), f.right());
    // whatever stands below it is painted first, and nothing cuts it off
    let mut q = vec![];
    u.paint(&mut q);
    let at = |c: Color| q.iter().rposition(|q| q[8..11] == c.0[..3]).expect("not painted");
    assert!(at(red) > at(blue));
    // the second four numbers are where it may be seen
    assert!(q[at(red)][4] <= n.x && q[at(blue)][4] >= 300.0, "{:?}", &q[at(red)][4..8]);
}

#[test]
fn the_topmost_thing_gets_the_click_and_solid_ones_keep_it() {
    let below = row().id("below").cover().click(say("below"));
    let (mut u, _) = ui(row().size(400.0, 300.0).kid(below).kid(row().abs(Some(0.0), Some(0.0), None, None).size(80.0, 80.0).click(say("above")))
        .kid(row().abs(Some(100.0), Some(0.0), None, None).size(80.0, 80.0).solid()).kid(row().abs(Some(200.0), Some(0.0), None, None).size(80.0, 80.0).click(say("never")).through()));
    assert_eq!(press(&mut u, 40.0, 40.0, 0), ["above"]);
    assert!(press(&mut u, 140.0, 40.0, 0).is_empty());
    assert_eq!(press(&mut u, 240.0, 40.0, 0), ["below"]);
}

#[test]
fn coming_and_going_is_told_once() {
    let (mut u, _) = ui(col().align(Put::Start).kid(row().id("a").size(100.0, 40.0).enter(say("+a")).leave(say("-a")).kid(row().id("in").size(50.0, 40.0).enter(say("+in")).leave(say("-in")).cursor(Cursor::Hand))));
    assert_eq!(u.moved(pt(70.0, 20.0)), ["+a"]);
    assert_eq!(u.cursor(), Cursor::Arrow);
    assert_eq!(u.moved(pt(20.0, 20.0)), ["+in"]);
    assert_eq!(u.cursor(), Cursor::Hand);
    assert!(u.moved(pt(21.0, 20.0)).is_empty());
    let mut v = u.moved(pt(20.0, 200.0));
    v.sort();
    assert_eq!(v, ["-a", "-in"]);
    u.moved(pt(20.0, 20.0));
    assert_eq!(u.left().len(), 2);
}

/// A view names things by words or by the key it already made of them. Both have to mean the same thing,
/// or a field opens without getting the keyboard.
#[test]
fn a_key_is_its_own_name() {
    let k = key(("num", "big", 7u32));
    assert_eq!(key(k), k);
    assert_eq!(key(key(key("a"))), key("a"));
    assert!(key(("a", 1u64)) != key(("a", 2u64)) && key((1u64, 2u64)) != key((2u64, 1u64)) && key((1u64, 0usize)) != 1);
    let (mut u, _) = ui(row().align(Put::Start).kid(typed("other", "x").w(100.0).h(30.0)).kid(field(Field { text: "20".into(), hint: ecad_say::Said::default(), ty: Type::new(15.0), color: Color::NONE, hint_color: Color::NONE, mark: Color::NONE, put: Put::End, change: Some(Rc::new(|t| format!("now {t}"))), enter: Some(Rc::new(|t| format!("take {t}"))), leave: None, cancel: None }).id(k).w(60.0).h(30.0)));
    u.set_focus(Some(k));
    assert!(u.typing() && u.rect(k).is_some());
    assert_eq!(write(&mut u, "25"), ["now 2", "now 25"]);
    assert_eq!(hit(&mut u, Key::Enter, NO), ["take 25"]);
}

/// A menu puts a word into a field. The click on it took the keyboard away, but the word still goes where the caret was.
/// Ctrl Z in a field: words go back one after the other, a deletion as a whole, and all of it can come again.
#[test]
fn what_is_typed_goes_back_word_by_word() {
    let (mut u, _) = ui(row().align(Put::Start).kid(typed("name", "Lid").w(200.0).h(30.0)));
    u.set_focus(Some(key("name")));
    let mut out = vec![];
    let now = |u: &Ui<String>| u.text().unwrap().to_string();
    for c in "Top 5 mm".chars() { assert!(u.typed(&c.to_string(), &mut out)); }
    assert_eq!(now(&u), "Top 5 mm");
    for want in ["Top 5 ", "Top ", "Lid"] { assert!(u.retype(true, &mut out)); assert_eq!(now(&u), want); assert_eq!(out.last().unwrap(), &format!("change {want}")); }
    assert!(!u.retype(true, &mut out), "there was nothing before it");
    for want in ["Top ", "Top 5 ", "Top 5 mm"] { assert!(u.retype(false, &mut out)); assert_eq!(now(&u), want); }
    // three deletions in a row are one, and what is typed then has no way forward any more
    for _ in 0..3 { u.key(Key::Backspace, &mut out); }
    assert_eq!(now(&u), "Top 5");
    u.retype(true, &mut out);
    assert_eq!(now(&u), "Top 5 mm");
    u.typed("!", &mut out);
    assert!(!u.retype(false, &mut out));
    assert_eq!(now(&u), "Top 5 mm!");
    // something put in from a menu goes back by itself
    u.insert(key("name"), "{part}");
    u.retype(true, &mut out);
    assert_eq!(now(&u), "Top 5 mm!");
}

#[test]
fn a_word_from_a_menu_goes_where_the_caret_was() {
    let view = |t: &str| row().align(Put::Start).kid(typed("a", t).w(100.0)).kid(typed("b", "x").w(100.0)).kid(row().id("menu").size(20.0, 30.0).click(say("menu")));
    let (mut u, _) = ui(view("one two"));
    let (a, b) = (key("a"), key("b"));
    // nobody has typed there yet: at the end
    assert_eq!(u.insert(a, "!"), ["change one two!"]);
    assert_eq!(u.focused(), Some(a));
    u.show(view("one two!"));
    // where the caret is
    for _ in 0..4 { hit(&mut u, Key::Left, NO); }
    assert_eq!(u.insert(a, "and "), ["change one and two!"]);
    u.show(view("one and two!"));
    // where it was, before the click on the menu
    assert_eq!(press(&mut u, 210.0, 10.0, 0), ["leave one and two!", "menu"]);
    assert!(!u.typing());
    assert_eq!(u.insert(a, "so "), ["change one and so two!"]);
    // another field is left as it is, and its own caret does not count here
    assert_eq!(u.insert(b, "y"), ["leave one and so two!", "change xy"]);
    // what was picked is replaced
    u.set_focus(None);
    u.set_focus(Some(b));
    assert_eq!(u.insert(b, "z"), ["change z"]);
}

#[test]
fn a_drag_starts_after_a_tremble_and_ends_as_it_should() {
    let list = Rc::new(RefCell::new(vec![]));
    let l = list.clone();
    let (mut u, _) = ui(row().align(Put::Start).kid(row().id("a").size(100.0, 40.0).click(say("click")).drag(move |d| { l.borrow_mut().push((d.phase, d.by)); (d.phase == Phase::End).then(|| say("done")) })));
    u.moved(pt(20.0, 20.0));
    u.down(0);
    assert!(u.moved(pt(22.0, 20.0)).is_empty() && list.borrow().is_empty(), "a tremble is not a drag");
    u.moved(pt(40.0, 20.0));
    // it goes on outside of its box
    u.moved(pt(240.0, 90.0));
    assert_eq!(u.release(0), ["done"]);
    let v = list.borrow_mut().split_off(0);
    assert_eq!(v.iter().map(|q| q.0).collect::<Vec<_>>(), [Phase::Start, Phase::Move, Phase::Move, Phase::End]);
    assert_eq!((v[1].1, v[2].1), (pt(20.0, 0.0), pt(200.0, 70.0)));
    // Escape takes it back, and letting go afterwards does nothing
    u.moved(pt(20.0, 20.0));
    u.down(0);
    u.moved(pt(60.0, 20.0));
    assert!(hit(&mut u, Key::Escape, NO).is_empty());
    assert_eq!(list.borrow().last().unwrap().0, Phase::Stop);
    assert!(u.release(0).is_empty());
    // a press that hardly moves is still a click
    assert_eq!(press(&mut u, 20.0, 20.0, 0), ["click"]);
}

#[test]
fn a_drag_lives_on_in_the_next_view() {
    let view = |x: f32| row().size(400.0, 300.0).kid(row().id("a").abs(Some(x), Some(0.0), None, None).size(40.0, 40.0).drag(|d| Some(format!("{:?} {}", d.phase, d.at.x))));
    let (mut u, _) = ui(view(0.0));
    u.moved(pt(20.0, 20.0));
    u.down(0);
    assert_eq!(u.moved(pt(60.0, 20.0)), ["Start 60", "Move 60"]);
    u.show(view(40.0));
    assert_eq!(u.moved(pt(90.0, 20.0)), ["Move 90"]);
    // what is dragged has gone: so has the drag
    u.show(row());
    assert!(!u.pressed() && u.release(0).is_empty());
}

#[test]
fn the_stage_hears_everything() {
    let (mut u, _) = ui(row().size(200.0, 200.0).id("stage").raw(|r, _| Some(match r { Raw::Move(..) => say("move"), Raw::Leave => say("leave"), Raw::Down(d) => format!("down {}", d.button), Raw::Drag(d) => format!("drag {:?}", d.phase), Raw::Up(d) => format!("up {}", d.moved), Raw::Wheel(_, by, _) => format!("wheel {by}") })));
    assert_eq!(u.moved(pt(50.0, 50.0)), ["move"]);
    assert_eq!(u.down(1), ["down 1"]);
    assert_eq!(u.moved(pt(70.0, 50.0)), ["drag Start"]);
    assert_eq!(u.moved(pt(90.0, 50.0)), ["drag Move"]);
    assert_eq!(u.release(1), ["up true"]);
    assert_eq!(u.wheel(-30.0), ["wheel -30"]);
    assert_eq!(u.left(), ["leave"]);
}

#[test]
fn the_wheel_scrolls_what_is_under_the_pointer() {
    let (mut u, _) = ui(row().align(Put::Start).kid(col().id("list").size(100.0, 100.0).scroll().kids((0..10).map(|i| row().id(("row", i)).h(30.0).shrink(0.0).click(format!("row {i}"))))));
    u.moved(pt(20.0, 15.0));
    assert_eq!(press(&mut u, 20.0, 15.0, 0), ["row 0"]);
    u.wheel(60.0);
    assert_eq!(press(&mut u, 20.0, 15.0, 0), ["row 2"]);
    // never past the end
    u.wheel(9999.0);
    assert_eq!(press(&mut u, 20.0, 95.0, 0), ["row 9"]);
    u.reveal(key(("row", 0)));
    assert_eq!(u.rect(key(("row", 0))).unwrap().y, 0.0);
    // the thin bar can be taken by hand
    let y = u.rect(key("list")).unwrap().y;
    u.moved(pt(95.0, y + 10.0));
    u.down(0);
    u.moved(pt(95.0, y + 95.0));
    u.release(0);
    assert_eq!(press(&mut u, 20.0, 95.0, 0), ["row 9"]);
}

#[test]
fn typing_cutting_and_pasting() {
    let (mut u, clip) = ui(col().align(Put::Start).kid(typed("name", "Upper link")).kid(row().size(100.0, 40.0).click(say("beside"))));
    press(&mut u, 30.0, 15.0, 0);
    assert!(u.typing() && u.focused() == Some(key("name")));
    // the first click picks all, so typing replaces it
    assert_eq!(write(&mut u, "Arm"), ["change A", "change Ar", "change Arm"]);
    assert_eq!(write(&mut u, " two"), ["change Arm ", "change Arm t", "change Arm tw", "change Arm two"]);
    // one word back, then a letter, then away with what stands before the caret
    hit(&mut u, Key::Left, CTRL);
    write(&mut u, "x");
    assert_eq!(u.text(), Some("Arm xtwo"));
    assert_eq!(hit(&mut u, Key::Backspace, NO), ["change Arm two"]);
    hit(&mut u, Key::End, SHIFT);
    hit(&mut u, Key::Char('x'), CTRL);
    assert_eq!((u.text(), clip.0.borrow().as_deref()), (Some("Arm "), Some("two")));
    hit(&mut u, Key::Home, NO);
    hit(&mut u, Key::Char('v'), CTRL);
    assert_eq!(u.text(), Some("twoArm "));
    hit(&mut u, Key::Char('a'), CTRL);
    hit(&mut u, Key::Delete, NO);
    assert_eq!(u.text(), Some(""));
    write(&mut u, "മട്ട");
    // a letter made of several signs goes as one
    hit(&mut u, Key::Backspace, NO);
    assert!(["മ", "മട്"].contains(&u.text().unwrap()), "{:?}", u.text());
    // a click elsewhere keeps what was typed, and counts itself
    assert_eq!(press(&mut u, 30.0, 45.0, 0).len(), 2);
    assert!(!u.typing());
}

#[test]
fn enter_keeps_and_escape_drops() {
    let (mut u, _) = ui(typed("name", "10"));
    press(&mut u, 30.0, 15.0, 0);
    write(&mut u, "12");
    assert_eq!(hit(&mut u, Key::Enter, NO), ["enter 12"]);
    assert!(!u.typing());
    press(&mut u, 30.0, 15.0, 0);
    write(&mut u, "7");
    assert_eq!(hit(&mut u, Key::Escape, NO), ["cancel"]);
    assert!(!u.typing());
}

#[test]
fn everything_can_be_reached_by_key() {
    let (mut u, _) = ui(row().align(Put::Start).kid(row().id("a").size(60.0, 40.0).click(say("a"))).kid(row().id("b").size(60.0, 40.0).click(say("b"))).kid(typed("c", "")).kid(col().kid(row().id("d").size(60.0, 40.0).click(say("d")))));
    for id in ["a", "b", "c", "d", "a"] { hit(&mut u, Key::Tab, NO); assert_eq!(u.focused(), Some(key(id)), "{id}"); }
    hit(&mut u, Key::Tab, SHIFT);
    assert_eq!(u.focused(), Some(key("d")));
    assert_eq!(hit(&mut u, Key::Enter, NO), ["d"]);
    hit(&mut u, Key::Tab, NO);
    hit(&mut u, Key::Right, NO);
    assert_eq!((u.focused(), hit(&mut u, Key::Space, NO)), (Some(key("b")), vec![say("b")]));
    // Escape lets go
    hit(&mut u, Key::Escape, NO);
    assert_eq!(u.focused(), None);
}

/// What lies under an open sheet cannot be reached with the keyboard, just as it cannot be clicked.
#[test]
fn the_keyboard_stays_in_what_lies_on_top() {
    let button = |n: &'static str| row().id(n).size(30.0, 20.0).click(say(n));
    let under = || col().size(300.0, 200.0).kid(button("one")).kid(button("two"));
    let (mut u, _) = ui(under());
    hit(&mut u, Key::Tab, Mods::default());
    assert_eq!(u.focused(), Some(key("one")));
    // a cover over the whole window and a list on it
    let over = || row().cover().kid(under()).kid(row().cover().solid()).kid(col().abs(Some(50.0), Some(50.0), None, None).solid().kid(button("three")).kid(button("four")));
    u.show(over());
    let mut seen = vec![];
    for _ in 0..4 { hit(&mut u, Key::Tab, Mods::default()); seen.push(u.focused().unwrap()); }
    assert_eq!(seen, ["three", "four", "three", "four"].map(|n| key(n)));
    hit(&mut u, Key::Up, Mods::default());
    assert_eq!(u.focused(), Some(key("three")));
    hit(&mut u, Key::Up, Mods::default());
    assert_eq!(u.focused(), Some(key("three")), "the arrows left the list");
    assert_eq!(hit(&mut u, Key::Enter, Mods::default()), ["three"]);
    // a program can walk, too
    u.walk(true);
    assert_eq!(u.focused(), Some(key("four")));
    // Escape belongs to the program, which closes what is open, and then the keyboard is back where it was
    let mut out = vec![];
    assert!(!u.key(Key::Escape, &mut out) && out.is_empty());
    u.show(under());
    assert_eq!(u.focused(), Some(key("one")));
    // nothing under the cover can be pressed
    u.show(over());
    assert_eq!(u.focused(), Some(key("one")));
    assert_eq!(hit(&mut u, Key::Enter, Mods::default()), Vec::<String>::new());
}

#[test]
fn a_hint_comes_after_a_moment_and_goes_with_the_pointer() {
    let (mut u, _) = ui(row().align(Put::Start).kid(row().id("a").size(60.0, 40.0).tip("Extrude", "E", "Pulls a shape")).kid(space().size(60.0, 40.0)).kid(text("b", Type::new(15.0))));
    u.moved(pt(20.0, 20.0));
    assert!(!u.tick() && u.tip().is_none() && u.wake().is_some());
    std::thread::sleep(Duration::from_millis(520));
    assert!(u.tick());
    let (t, k) = u.tip().unwrap();
    assert_eq!((t.title.as_str(), t.key.as_str(), k), ("Extrude", "E", key("a")));
    u.moved(pt(90.0, 20.0));
    assert!(u.tip().is_none());
    // a press takes it away and it does not come back by itself
    u.moved(pt(20.0, 20.0));
    u.down(0);
    std::thread::sleep(Duration::from_millis(120));
    assert!(!u.tick() && u.tip().is_none());
}

#[test]
fn a_new_view_keeps_what_is_typed_and_scrolled() {
    let view = |n: usize| col().align(Put::Start).kid(typed("name", "one")).kid(col().id("list").size(100.0, 60.0).scroll().kids((0..n).map(|i| row().id(("row", i)).h(30.0).shrink(0.0).click(format!("row {i}")))));
    let (mut u, _) = ui(view(10));
    u.moved(pt(20.0, 50.0));
    u.wheel(90.0);
    press(&mut u, 20.0, 15.0, 0);
    write(&mut u, "two");
    u.show(view(10));
    assert_eq!(u.text(), Some("two"));
    assert_eq!(u.rect(key(("row", 3usize))).unwrap().y, 30.0);
    // fewer rows: the list does not stand past its end
    u.show(view(3));
    assert_eq!(u.rect(key(("row", 2usize))).unwrap().bottom(), 90.0);
    // the field is gone: nobody types any more
    u.show(row());
    assert!(!u.typing() && u.focused().is_none());
}

/// Words and signs on something that lets clicks through let them through as well, but not a button on it.
#[test]
fn what_stands_on_something_open_is_open_too() {
    let sign = || row().size(40.0, 40.0).kid(row().size(20.0, 20.0));
    let over = row().cover().through().kid(sign().click(say("quiet")).through()).kid(sign()).kid(sign().kid(row().size(20.0, 20.0)).click(say("button")));
    let (mut u, _) = ui(row().size(400.0, 300.0).kid(row().cover().click(say("behind"))).kid(over));
    let y = (0..300).step_by(4).map(|y| y as f32).find(|y| press(&mut u, 90.0, *y, 0) == ["button"]).unwrap() + 4.0;
    assert_eq!(press(&mut u, 90.0, y, 0).last().map(String::as_str), Some("button"));
    assert_eq!(press(&mut u, 5.0, y, 0), ["behind"]);
    assert_eq!(press(&mut u, 45.0, y, 0), ["behind"]);
}

/// What a screen reader gets to know is read off the view: words, hints, what stands in front of a field.
#[test]
fn a_view_tells_what_it_is() {
    use app_ui::el::{Is, Loud, draw};
    let knob = |on| draw(|_, _| ()).size(20.0, 10.0).state(on);
    let view = || col()
        .kid(row().id("save").click(say("save")).kid(text("Save", Type::new(15.0))).kid(text("Ctrl S", Type::new(13.0)).key_words()))
        .kid(row().id("bin").size(20.0, 20.0).click(say("bin")).tip("Delete", "Del", "For good"))
        .kid(text("Width", Type::new(15.0))).kid(typed("w", "12"))
        .kid(row().id("calm").click(say("calm")).kid(text("Less motion", Type::new(15.0))).kid(knob(true)))
        .kid(row().id("slide").size(90.0, 20.0).named("Fold").steps(|n| Some(format!("{n}"))))
        .kid(row().mute().kid(text("only an ornament", Type::new(15.0))))
        .kid(text("Saved", Type::new(15.0)).loud(Loud::Soon));
    let (mut u, _) = ui(view());
    let l = u.things();
    let of = |id: &str| l.iter().find(|t| t.id == key(id)).unwrap();
    assert_eq!((of("save").name.as_str(), of("save").key.as_str(), of("save").is), ("Save", "Ctrl S", Is::Button));
    assert_eq!((of("bin").name.as_str(), of("bin").more.as_str()), ("Delete", "For good"));
    assert_eq!((of("w").name.as_str(), of("w").typed.as_ref().unwrap().text.as_str()), ("Width", "12"));
    assert_eq!((of("calm").is, of("calm").on), (Is::Switch, Some(true)));
    assert_eq!(of("slide").is, Is::Number);
    assert!(l.iter().all(|t| t.name != "only an ornament") && l.iter().any(|t| t.name == "Saved" && t.loud.is_some()));
    // and does what is asked through one
    assert_eq!(u.press_on(key("save")), ["save"]);
    u.go_to(key("slide"));
    assert_eq!((u.focused(), hit(&mut u, Key::Right, NO), hit(&mut u, Key::Down, SHIFT)), (Some(key("slide")), vec![say("1")], vec![say("-10")]));
    let v = u.write_into(key("w"), "34");
    assert!(v.contains(&say("change 34")), "{v:?}");
}

/// F10 goes from one part of the window to the next, in their order and not in that of the painting.
#[test]
fn the_keyboard_goes_from_area_to_area() {
    let b = |id: &str| row().id(id).size(50.0, 20.0).click(say(id));
    let (mut u, _) = ui(row().kid(col().area(3, "Picture").size(100.0, 100.0).kid(row().id("stage").size(90.0, 90.0).raw(|_, _| None).keys()).kid(b("mark"))).kid(col().area(1, "Bar").kid(b("file")).kid(b("find"))));
    let mut go = |back| { u.walk_area(back); u.focused().unwrap() };
    assert_eq!([go(false), go(false), go(false), go(true)], [key("file"), key("stage"), key("file"), key("stage")]);
    assert_eq!([0; 4].map(|_| { u.walk(false); u.focused().unwrap() }), [key("mark"), key("file"), key("find"), key("stage")]);
    // a click on the picture leaves the keyboard where it was
    press(&mut u, 50.0, 60.0, 0);
    assert_eq!(u.focused(), None);
}
