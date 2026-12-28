//! Scripts that make pictures and films, from their words to the file.
use app_doc::pic::{Ground, Light, Skin, Tint};
use app_doc::reel::{Cut, Pace, Style};
use app_film::words::coat;
use app_film::{Making, run};
use kern_script::{Options, Runner};

const BOX: &str = "b=box(40,30,10)\nlid=box(40,30,3).at(z=10)\nscrews=[cylinder(1.5,12).at(p[0],p[1],3) for p in [[-16,-11],[16,11]]]\n";
fn ran(more: &str) -> app_film::Ran { run(&mut Runner::new(kern_occt::Occt), &format!("{BOX}{more}"), &Options::default()) }
#[track_caller]
fn good(more: &str) -> app_film::Ran { let r = ran(more); assert!(r.report.ok(), "{}", r.report); r }
#[track_caller]
fn wrong(more: &str, says: &str) { let r = ran(more); assert!(!r.report.ok() && r.jobs.is_empty()); let t = r.report.to_string(); assert!(t.contains(says), "{t}"); assert!(t.contains("line 4") || t.contains("line 5"), "{t}"); }

#[test]
fn one_line_makes_a_film() {
    let r = good("film([b,lid,screws],\"my_box.mp4\")");
    let j = &r.jobs[0];
    assert_eq!((&*j.file, &*j.name, j.bodies.len(), j.pic.reel.style), ("my_box.mp4", "My box", 4, Some(Style::Launch)));
    // it chooses its own light, as long as the script says nothing
    assert_eq!((j.pic.light, j.pic.ground), (Light::Studio, Ground::Dark));
    let (things, facts) = j.things(&r.report.given).unwrap();
    assert_eq!((things.len(), &*facts.size, facts.bodies), (4, "40 × 30 × 15 mm", 4));
    // screws are steel without being told
    assert!(matches!(things[3].stuff, app_picture::Stuff::Coat(c) if c.skin == Skin::Steel) && matches!(things[0].stuff, app_picture::Stuff::Coat(c) if c.skin == Skin::Blasted));
    let r = good("light(\"window\")\nfilm(b,\"a.mp4\")\nground(\"grey\")\nfilm(b,\"b.mp4\",style=\"short\",name=\"Box\")");
    assert_eq!((r.jobs[0].pic.light, r.jobs[0].pic.ground, r.jobs[0].pic.upright), (Light::Window, Ground::White, false));
    assert_eq!((r.jobs[1].pic.ground, r.jobs[1].pic.upright, &*r.jobs[1].name), (Ground::Grey, true, "Box"));
}

#[test]
fn scenes_follow_each_other() {
    let r = good("scene(2,view=\"near\",to=[-20,30,2],start=\"fade\")\nscene(apart=1,title=\"Four parts\")\nscene(view=\"front\",turn=360)\nanimate(lid,z=20,start=1,end=2)\nhide(screws)\nfilm([b,lid,screws],\"x.mp4\")\nfilm(b,\"y.mp4\")");
    let l = &r.jobs[0].pic.reel.scenes;
    assert_eq!(l.iter().map(|s| (s.long, s.cut, s.apart, s.pace)).collect::<Vec<_>>(), [(2.0, Cut::Fade, [0.0; 2], Pace::Soft), (3.0, Cut::On, [0.0, 1.0], Pace::Soft), (3.0, Cut::Hard, [0.0; 2], Pace::Even)]);
    // without a view it goes on from where the last one ended
    assert_eq!((l[1].from, l[1].to), (l[0].to, l[0].to));
    assert_eq!((l[2].moves[0].body.step, l[2].moves[0].by, l[2].moves[0].from, l[2].hide.len()), (2, [0.0, 0.0, 20.0], 1.0, 2));
    // the next film begins anew
    assert!(r.jobs[1].pic.reel.scenes.is_empty() && r.jobs[1].pic.reel.style == Some(Style::Launch));
    // scenes that no film shows are told
    assert!(good("scene(2)").report.to_string().contains("no film shows the last scenes"));
}

#[test]
fn surfaces_have_their_usual_names() {
    let c = |s: &str, t: Option<&str>| coat(s, t).map(|c| (c.skin, c.tint)).map_err(|e| e.0);
    assert_eq!(c("brushed aluminium", None).unwrap().0, Skin::Brushed);
    assert_eq!(c("Brushed Aluminum", None).unwrap().0, Skin::Brushed);
    assert_eq!(c("polished", None).unwrap().0, Skin::Polished);
    assert_eq!(c("black anodized", None).unwrap().0, Skin::Black);
    assert_eq!(c("glossy plastic", Some("red")), Ok((Skin::Glossy, Tint::Red)));
    assert_eq!(c("red glossy plastic", None), Ok((Skin::Glossy, Tint::Red)));
    assert!(c("steel", Some("red")).unwrap_err().contains("own colour") && c("wood", None).unwrap_err().contains("no surface"));
    // a body that was changed after it got its surface keeps it, by its name
    let r = good("look(b,\"brass\")\nb=b.at(x=5)\nfilm([b,lid],\"x.mp4\")");
    assert_eq!(r.jobs[0].pic.bodies.values().map(|c| c.skin).collect::<Vec<_>>(), [Skin::Brass]);
}

#[test]
fn mistakes_are_told_at_their_line() {
    wrong("look(b,\"wood\")", "there is no surface \"wood\"");
    wrong("film(b,\"x.avi\")", "is not a name for this file");
    wrong("film(b,\"../x.mp4\")", "is not a name for this file");
    wrong("animate(lid,z=20)", "there is no scene yet");
    wrong("scene(2)\nanimate(lid)", "it goes nowhere");
    wrong("scene(2,view=\"sideways\")", "there is no view \"sideways\"");
    wrong("light(\"box\",up=30)", "only your own light can be moved");
    wrong("film(b,\"x.mp4\")\nfilm(lid,\"x.mp4\")", "is made twice");
    let r = ran("scene(2)\nanimate(lid,z=9)\nfilm(b,\"x.mp4\")");
    assert!(r.report.to_string().contains("lid moves, but is not in the film"), "{}", r.report);
}

#[test]
fn the_files_are_made() {
    let r = good("film([b,lid],\"x.mp4\",style=\"apart\",size=[64,48])\npicture([b,lid],\"x.png\",view=\"top\",size=[64,48])");
    let wait = |m: Making| loop { if let Some(f) = m.file() { return f.unwrap(); } std::thread::sleep(std::time::Duration::from_millis(5)); };
    let film = wait(r.jobs[0].begin(&r.report.given, 3, 2).unwrap());
    assert_eq!(&film[4..12], b"ftypisom");
    let file = wait(r.jobs[1].begin(&r.report.given, 1, 4).unwrap());
    let i = png::Decoder::new(std::io::Cursor::new(file)).read_info().unwrap();
    assert_eq!((i.info().width, i.info().height), (64, 48));
}

/// Whatever the film does, the part stays in the picture where it is meant to be seen whole.
#[test]
fn a_part_that_is_seen_whole_is_seen_whole() {
    for style in Style::ALL {
        let r = good(&format!("film([b,lid,screws],\"x.mp4\",style=\"{}\")", style.called()));
        let j = &r.jobs[0];
        let (things, facts) = j.things(&r.report.given).unwrap();
        let size = j.size().0;
        let plan = app_picture::reel::Plan::new(&things, &j.pic, &facts, size);
        let (tan, aspect) = ((app_picture::opening(j.pic.lens) / 2.0).tan(), f64::from(size.0) / f64::from(size.1));
        let mut t = 0.0;
        while t < plan.long() {
            let f = plan.at(t);
            let s = &plan.scenes()[f.scene];
            if s.from.zoom <= 1.0 && s.to.zoom <= 1.0 {
                let z = (f.stand.at - f.stand.target).normalized().unwrap();
                let x = f.stand.up.cross(z);
                for (thing, (place, _)) in things.iter().zip(&f.places) {
                    for p in thing.rough.dots(200, place) {
                        let d = p - f.stand.at;
                        let far = -d.dot(z) * tan;
                        let (u, v) = (d.dot(x) / far / aspect, d.dot(f.stand.up) / far);
                        assert!(u.abs() < 1.0 && v.abs() < 1.0, "{} at {t:.1} s: {u:.2} {v:.2}", style.called());
                    }
                }
            }
            t += 0.2;
        }
    }
}
