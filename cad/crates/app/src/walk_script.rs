//! The part as a script, at the desk: its lines, a number slid in them, and lines typed below that become steps.
use crate::num::{N, place};
use crate::script::Answer;
use crate::walk::Desk;
use crate::work::Sel;
use app_doc::At;
use app_ui::el::key;

impl Desk {
    /// The text of the script as it stands there.
    fn script(&self) -> String { self.app().work().unwrap().code.text.as_ref().map_or(String::new(), |s| s.text()) }
    /// Types a line below the script and gives what it came to.
    pub fn line(&mut self, l: &str) -> Answer {
        assert_eq!(self.s.f.ui.focused(), Some(key("cmd")), "the line has lost the keyboard before {l}");
        self.go(&format!("type {l}; key Enter"));
        self.app().work().unwrap().code.told.last().unwrap().is.clone()
    }
    /// Clicks into the line.
    pub fn into_line(&mut self) -> &mut Self { let m = self.s.f.ui.rect(key("cmd")).expect("the line is there").mid(); self.go(&format!("click {} {}", m.x, m.y)) }
    #[track_caller]
    fn good(&mut self, l: &str, says: &str) -> &mut Self { let a = self.line(l); assert_eq!(a, Answer::Good(says.to_string().into()), "{l}"); self }
    #[track_caller]
    fn bad(&mut self, l: &str, says: &str) -> &mut Self { match self.line(l) { Answer::Bad(e) => assert!(e.contains(says), "{l}: {e:?}"), a => panic!("{l}: {a:?}") } self }
}

#[test]
fn a_part_made_of_typed_lines() {
    let mut d = Desk::empty("typed");
    d.go("key Ctrl K; type script; key Enter");
    assert!(d.app().script && d.says("Script"), "the search does not find it");
    d.into_line();
    d.good("b=box(60,40,10)", "New body, b");
    d.holds(24000.0);
    assert!(d.script().contains("b=box(60,40,10)"), "{}", d.script());
    d.good("b.fillet(5,Z)", "4 edges rounded").good("b+=cylinder(d=20,h=8).at(0,0,10)", "Added").good("b.hole(6,at=[0,0],name=\"bore\")", "1 hole").good("wall=3", "New: wall is 3");
    assert_eq!(d.steps(), ["Box", "Fillet", "Cylinder", "Bore"]);
    // the step it made is picked, and its line shines
    assert!(matches!(d.app().work().unwrap().sel[0].what, Sel::Step(_)));
    // questions change nothing
    d.good("b.size", "[60, 40, 18]").good("b.edges(\"bore\",top).count", "1").good("wall*2+1", "7");
    d.good("b.edges(\"bore\")", "2 edges: 2 circle r 3");
    assert_eq!(d.app().work().unwrap().sel.len(), 2, "the edges are picked");
    d.good("dist(b,b)", "0");
    assert_eq!(d.steps().len(), 4);

    // a mistake says what is wrong, and the line comes back to be put right
    let v = d.volume();
    d.bad("b.fillet(40,\"bore\",top)", "does not fit");
    assert_eq!((d.volume(), d.app().typed.now.as_str()), (v, "b.fillet(40,\"bore\",top)"));
    // it is picked as a whole, so the next letter replaces it
    d.good("b.chamfer(1,\"bore\",top)", "1 edge chamfered");
    d.go("key Up; key Up");
    assert_eq!(d.app().typed.now, "b.fillet(40,\"bore\",top)");
    d.go("key Down; key Down");
    assert_eq!(d.app().typed.now, "");
    // one step back takes the line away again
    d.go("key Esc; key Esc; key Ctrl Z");
    assert_eq!(d.steps().len(), 4);
}

/// The example in the empty line can be typed as it stands, whatever the part looks like.
#[test]
fn the_example_works() {
    let mut d = Desk::new("example");
    d.go("sample; wait 1500");
    d.s.f.app.show_script(true);
    d.go("wait 500").into_line();
    let like = |d: &Desk| d.app().work().unwrap().code.like.clone();
    let (first, v) = (like(&d), d.volume());
    assert!(first.starts_with("b.hole(3,at=[") && d.says(&format!("Type a line, like {first}")), "{first}");
    d.good(&first, "1 hole");
    assert!(d.volume() < v - 10.0);
    // a small part has no room for the hole, a ball has not even an edge
    for (part, like_this, says) in [("b=box(4,4,20)", "b.fillet(0.5,top)", "4 edges rounded"), ("b=sphere(d=10)", "b.size", "[10, 10, 10]")] {
        let mut d = Desk::empty("small");
        d.s.f.app.show_script(true);
        d.go("wait 300").into_line();
        assert_eq!(like(&d), "b=box(40,30,10)");
        assert!(matches!(d.line(part), Answer::Good(_)));
        d.go("wait 500");
        assert_eq!(like(&d), like_this);
        d.good(like_this, says);
    }
}

#[test]
fn a_line_is_finished_for_you() {
    let mut d = Desk::new("finish");
    d.go("sample; wait 1500");
    d.s.f.app.show_script(true);
    d.go("wait 500").into_line().go("type b.fi");
    let next = |d: &Desk| d.app().line_next().iter().map(|n| n.word.clone()).collect::<Vec<_>>();
    assert_eq!(next(&d), ["b.fillet("]);
    d.go("key Tab; type 1");
    assert_eq!(d.app().typed.now, "b.fillet(1");
    assert!(d.says("radius, which edges"));
    // the names of the steps are proposed as well
    d.go("type ,\"elb");
    assert_eq!(next(&d), ["\"elbow bearing seat\""]);
    d.go("key Tab; type ,bo");
    assert_eq!(next(&d), ["bottom", "\"bolt circle\"", "\"chamfer bores\""]);
    d.go("key Tab");
    assert_eq!(d.app().typed.now, "b.fillet(1,\"elbow bearing seat\",bottom");
    // Escape empties the line, and then leaves it
    d.go("key Esc");
    assert_eq!((d.app().typed.now.as_str(), d.s.f.ui.typing()), ("", true));
    d.go("key Esc");
    assert!(!d.s.f.ui.typing());
}

#[test]
fn the_numbers_in_the_script_are_those_of_the_part() {
    let mut d = Desk::new("slide");
    d.go("sample; wait 1500");
    let v = d.volume();
    d.go("click script; wait 1500");
    assert!(d.app().script);
    let s = d.script();
    for l in ["reach=150", "b=outline.extrude(thick)", "b.hole(30,at=[0,0],cbore=[35,10]"] { assert!(s.contains(l), "{l} is missing in\n{s}"); }
    // slide the thickness at the top: the part follows, and so does every line that uses it
    let k = place("code", &N::Doc(At::Param("thick".into())));
    let m = d.s.f.ui.rect(k).expect("the number is there").mid();
    d.go(&format!("drag {} {} 39 0; wait 1500", m.x, m.y));
    assert_eq!(d.param("thick"), 23.0);
    assert!(d.volume() > v * 1.05 && d.script().contains("thick=23"), "{}", d.script());
    // a click on a line picks its step, a double click opens it
    let i = d.app().work().unwrap().code.text.as_ref().unwrap().lines.iter().position(|l| l.text().starts_with("b.hole(18")).unwrap();
    let r = d.s.f.ui.rect(key(("ln", i))).unwrap();
    d.go(&format!("click {} {}", r.x + 12.0, r.mid().y));
    assert_eq!(d.app().work().unwrap().step_picked().map(|id| d.app().work().unwrap().part.step(id).unwrap().name.clone()).as_deref(), Some("Elbow bearing seat"));
    d.go(&format!("double {} {}", r.x + 12.0, r.mid().y));
    assert!(d.app().tool().is_some_and(|t| t.id == "hole" && t.edit));
    d.go("key Esc; key Esc");
    // a lot of points is folded until it is wanted
    let (i, l) = d.app().work().unwrap().code.text.as_ref().unwrap().lines.iter().enumerate().find_map(|(i, l)| l.bits.iter().position(|b| matches!(b, app_engine::script::Bit::Long(_))).map(|k| (i, k))).expect("something long");
    assert!(!d.says("34.32152817"));
    let m = d.s.f.ui.rect(key(("fold", i, l))).expect("it is folded").mid();
    d.go(&format!("click {} {}", m.x, m.y));
    assert!(d.app().work().unwrap().code.wide.contains(&(i, l)));
    // the script of this part makes it again, so nothing is said after the copy
    let r = d.s.f.ui.rect(key(("ln", 2usize))).unwrap();
    d.go(&format!("right {} {}; click Copy the whole script; wait 100", r.x + 12.0, r.mid().y));
    d.s.rest().unwrap();
    assert!(d.app().clip.is_some() || d.told().contains("copied"), "{}", d.told());
    assert!(!d.says("STEP file instead"));
    d.go("click script");
    assert!(!d.app().script && d.says("Parameters"));
}

/// The page for pictures stands there as a script too, and the lines typed below it change it.
#[test]
fn a_video_made_of_typed_lines() {
    use app_doc::pic::{Ground, Light, Skin};
    use app_doc::reel::Style;
    let mut d = Desk::new("film-lines");
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (3, true);
    d.go("sample; wait 1500");
    d.s.f.app.show_script(true);
    d.go("wait 500").into_line();
    // typed below the part, it leads to the page where it belongs
    d.good("film(style=\"launch\")", "The video is set. Save video makes the file");
    let pic = |d: &Desk| d.app().work().unwrap().part.pic.clone();
    let lines = |d: &Desk| d.app().film_lines().iter().map(|l| l.text.clone()).collect::<Vec<_>>();
    assert!(d.app().page().is_some() && d.says("Video as a script"));
    assert_eq!((pic(&d).reel.style, pic(&d).light, pic(&d).ground), (Some(Style::Launch), Light::Studio, Ground::Dark));
    d.go("wait 300");
    assert!(lines(&d).last().unwrap().ends_with("style=\"launch\")"), "{:?}", lines(&d));
    d.good("look(b,\"brass\")", "b: brass").good("light(\"evening\")", "The light is set");
    assert_eq!((pic(&d).bodies.values().next().unwrap().skin, pic(&d).light), (Skin::Brass, Light::Evening));
    // a scene more, behind those of the ready video, which are now its own
    let n = d.app().page().unwrap().reel.plan.as_ref().unwrap().scenes().len();
    d.good("scene(2,view=\"top\",title=\"From above\")", &format!("Scene {} is there", n + 1));
    assert_eq!((pic(&d).reel.style, pic(&d).reel.scenes.len(), d.app().page().unwrap().scene()), (None, n + 1, Some(n)));
    assert!(lines(&d).contains(&"scene(2,view=\"top\",title=\"From above\")".to_string()), "{:?}", lines(&d));
    // a mistake changes nothing, and says what would be right
    let was = pic(&d);
    d.bad("look(b,\"marble\")", "blasted aluminium").bad("animate(lid,z=3)", "lid");
    assert_eq!(pic(&d), was);
    d.good("picture(view=\"low\")", "The picture is set. Save picture makes the file");
    d.go("wait 1500");
    assert!(pic(&d).film == 0 && lines(&d).last().unwrap().contains("view=\"low\""), "{:?}", lines(&d));
    // one step back, and the button leads to the ready looks
    d.go("key Esc; key Ctrl Z");
    assert_eq!((pic(&d).film, pic(&d).reel), (was.film, was.reel));
    // the words stand there for whoever does not know them
    d.go("click ground");
    assert_eq!(d.app().typed.now, "ground(");
    d.go("key Esc; key Esc");
    d.go("click Script");
    assert!(d.says("Ready looks"));
}

/// Which part moves, and when, is chosen and pulled along on the page.
#[test]
fn parts_move_on_a_timeline() {
    let mut d = Desk::empty("timeline");
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (2, true);
    d.go("key Ctrl K; type script; key Enter");
    d.into_line();
    d.line("b=box(60,40,10)");
    d.line("lid=box(60,40,4).at(0,0,7)");
    assert_eq!(d.app().work().unwrap().shown.len(), 2);
    d.s.f.app.open_picture();
    d.go("wait 100; click Video; wait 100; click One turn; wait 100; click Add a movement; wait 50");
    assert!(d.says("Which part moves?"));
    let lid = d.app().reel_bodies()[1].clone();
    d.go(&format!("click {}; wait 100", lid.1));
    let moved = |d: &Desk| d.app().work().unwrap().part.pic.reel.scenes[0].moves.clone();
    let m = moved(&d)[0];
    // it lies on top, so it goes up
    assert!(m.body == lid.0 && m.by[2] > 1.0 && m.by[0] == 0.0 && m.by[1] == 0.0, "{m:?}");
    let long = d.app().reel_now().unwrap().long();
    assert_eq!((m.from, m.to), (0.0, long));
    // the frame shows where it ends
    assert!(d.app().page().unwrap().parted());
    d.go("click And back again; wait 100");
    let l = moved(&d);
    assert_eq!((l.len(), l[0].to, l[1].from, l[1].by[2]), (2, long / 2.0, long / 2.0, -m.by[2]));
    // pulled in the strip: later, and then no further than the scene is long
    let a = &mut d.s.f.app;
    a.reel_pull((0, 0), crate::reel::Grip::From, app_ui::el::Phase::Start, 0.0);
    a.reel_pull((0, 0), crate::reel::Grip::From, app_ui::el::Phase::Move, 1.04);
    a.reel_pull((0, 0), crate::reel::Grip::From, app_ui::el::Phase::End, 1.04);
    assert_eq!((moved(&d)[0].from, moved(&d)[0].to), (1.0, long / 2.0));
    let a = &mut d.s.f.app;
    a.reel_pull((0, 1), crate::reel::Grip::All, app_ui::el::Phase::Start, 0.0);
    a.reel_pull((0, 1), crate::reel::Grip::All, app_ui::el::Phase::Move, 99.0);
    a.reel_pull((0, 1), crate::reel::Grip::All, app_ui::el::Phase::Stop, 99.0);
    assert_eq!(moved(&d)[1], l[1], "Escape puts it back");
    d.go("wait 50; click Delete it; wait 50");
    assert_eq!(moved(&d).len(), 1);
    d.go("key Ctrl Z; wait 50");
    assert_eq!(moved(&d).len(), 2);
}
