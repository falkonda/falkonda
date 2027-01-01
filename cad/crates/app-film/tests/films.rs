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
    assert_eq!((c("zinc-plated steel", None).unwrap().0, c("titanium", None).unwrap().0, c("clear", None).unwrap().0), (Skin::Zinc, Skin::Titanium, Skin::Clear));
    assert_eq!((c("carbon", None).map(|c| c.0), c("black leather", None), c("fabric", None)), (Ok(Skin::Carbon), Ok((Skin::Leather, Tint::Black)), Ok((Skin::Fabric, Tint::Grey))));
    assert_eq!((c("red paint", None), c("powder coat", Some("green"))), (Ok((Skin::Paint, Tint::Red)), Ok((Skin::Powder, Tint::Green))));
    // every surface is known by the name that the window writes
    for s in Skin::ALL { assert_eq!(c(s.says(), None).unwrap().0, s); }
    assert!(c("steel", Some("red")).unwrap_err().contains("own colour") && c("marble", None).unwrap_err().contains("no surface"));
    // a body that was changed after it got its surface keeps it, by its name
    let r = good("look(b,\"brass\")\nb=b.at(x=5)\nfilm([b,lid],\"x.mp4\")");
    assert_eq!(r.jobs[0].pic.bodies.values().map(|c| c.skin).collect::<Vec<_>>(), [Skin::Brass]);
}

#[test]
fn mistakes_are_told_at_their_line() {
    wrong("look(b,\"marble\")", "there is no surface \"marble\"");
    wrong("film(b,\"x.avi\")", "is not a name for this file");
    wrong("film(b,\"../x.mp4\")", "is not a name for this file");
    wrong("animate(lid,z=20)", "there is no scene yet");
    wrong("scene(2)\nanimate(lid)", "it goes nowhere");
    wrong("scene(2,view=\"sideways\")", "there is no view \"sideways\"");
    wrong("light(\"box\",up=30)", "only your own light can be moved");
    wrong("light(\"studio\")\nlamp(30,25)", "only beside your own light");
    wrong("light(\"own\")\nlamp(30,95)", "up=95 is not possible");
    let r = ran(&format!("light(\"own\"){}", "\nlamp(30,25)".repeat(8)));
    assert!(!r.report.ok() && r.report.to_string().contains("there are 8 lamps already"), "{}", r.report);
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

fn all_of(r: &app_film::Ran) -> Vec<(String, Vec<app_doc::Body>)> { r.jobs[0].bodies.iter().enumerate().map(|(i, g)| (g.name.as_ref().unwrap().to_string(), vec![app_doc::Body { step: i as u32 + 1, piece: 0 }])).collect() }

/// What the window writes down of a film is the same film when it is run.
#[test]
fn a_film_can_be_said_again() {
    for more in [
        "look([b,lid],\"black anodised\")\nlook(lid,\"glossy plastic\",\"red\")\nlight(\"own\",turn=20,up=30,wide=2,warm=4000,power=80)\nground(\"grey\")\nlens(85,deep=12.5)\nscene(2.5,view=\"near\",to=[-20,30,2],start=\"fade\")\nscene(apart=1,title=\"Two parts\",say=\"and more\")\nscene(4,view=\"front\",turn=360,start=\"mix\")\nanimate(lid,z=20,start=1,end=2)\nanimate(b,deg=90,axis=X,at=[1,2,3])\nhide(b)\nscene(view=[10,20,3,1,2,3],blur=[0,0.4],apart=[0.5,1],start=\"on\",even=True)\nfilm([b,lid],\"part.mp4\",size=\"phone\",quality=\"best\")",
        "light(\"edges\",power=90)\nlamp(100,12,power=40,wide=0.5,warm=3000,tall=0.2)\nfilm([b,lid],\"part.mp4\")", "light(\"own\",tall=3,fill=0)\nfilm([b,lid],\"part.mp4\")",
        "ready_look(\"rose\")\nfilm([b,lid],\"part.mp4\")", "ready_look(\"Neon\",turn=20)\nfilm([b,lid],\"part.mp4\")", "ready_look(\"Champagne\")\nlens(100,deep=30)\nfilm([b,lid],\"part.mp4\")",
        "light(\"own\",color=\"cyan\")\nlamp(100,12,color=\"#12ab9f\")\nground(\"sand\",shine=70)\nfilm([b,lid],\"part.mp4\")", "ground(\"#c25a31\")\nfilm([b,lid],\"part.mp4\")",
        "film([b,lid],\"part.mp4\",style=\"catalogue\",size=[800,600])", "film(b,\"part.mp4\",size=\"square\",quality=\"draft\")",
    ] {
        let r = good(more);
        let (pic, holds) = (&r.jobs[0].pic, all_of(&r));
        let shown: Vec<_> = holds.iter().map(|h| h.1[0]).collect();
        let l = app_film::said(pic, &pic.reel.scenes, None, &holds, &shown, "part", &|_| (Some(Skin::Blasted.into()), false));
        let text = l.iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
        assert_eq!(&good(&text).jobs[0].pic, pic, "{text}");
    }
    let r = good("picture([b,lid],\"part.png\",view=\"low\")");
    let holds = all_of(&r);
    let l = app_film::said(&r.jobs[0].pic, &[], r.jobs[0].view, &holds, &[holds[0].1[0], holds[1].1[0]], "part", &|_| (Some(Skin::Blasted.into()), false));
    assert_eq!(l.iter().map(|l| &*l.text).collect::<Vec<_>>(), ["light(\"box\")", "ground(\"white\")", "picture([b,lid],\"part.png\",view=\"low\")"]);
}

/// A logo beside the script is on the part, and lies on what one sees from its side.
#[test]
fn a_logo_is_put_on_a_part() {
    let d = std::env::temp_dir().join(format!("film-logo-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, 20, 10);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&[200, 10, 10].repeat(200)).unwrap();
    std::fs::write(d.join("logo.png"), out).unwrap();
    let run = |s: &str| app_film::run_beside(&mut Runner::new(kern_occt::Occt), &format!("{BOX}{s}"), &Options::default(), Some(&d));
    let r = run("label(b,\"logo.png\",\"front\",wide=12,turn=90,finish=\"foil\")\nlabel([b,lid],\"logo.png\")\nfilm([b,lid],\"x.mp4\",size=[64,48])");
    assert!(r.report.ok(), "{}", r.report);
    let pic = &r.jobs[0].pic;
    assert_eq!(pic.labels.iter().map(|l| (l.body.step, l.front, l.wide)).collect::<Vec<_>>(), [(1, [0.0, -1.0, 0.0], 12.0), (1, [0.0, 0.0, 1.0], 0.0), (2, [0.0, 0.0, 1.0], 0.0)]);
    // what the window writes down of it is the same again
    let holds = all_of(&r);
    let shown: Vec<_> = holds.iter().map(|h| h.1[0]).collect();
    let text = app_film::said(pic, &pic.reel.scenes, None, &holds, &shown, "x", &|_| (None, false)).iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
    assert_eq!(run(&text).jobs[0].pic.labels, pic.labels, "{text}");
    let mut n = 0;
    r.jobs[0].moments(&r.report.given, &[1.0], (64, 48), 1, |_, _| n += 1).unwrap();
    assert_eq!(n, 1);
    for (l, says) in [("label(b,\"other.png\")", "there is no other.png"), ("label(b,\"../logo.png\")", "is not a name of a picture"), ("label(b,\"logo.png\",\"inside\")", "there is no side")] { let t = run(l).report.to_string(); assert!(t.contains(says), "{t}"); }
    std::fs::remove_dir_all(d).unwrap();
}

/// Music beside the script is under the film, and stays there when its lines are written anew.
#[test]
fn music_is_put_under_a_film() {
    let d = std::env::temp_dir().join(format!("film-music-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    // a second of silence
    let mut f = vec![0u8; 417];
    f[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x04]);
    std::fs::write(d.join("song.mp3"), f.repeat(39)).unwrap();
    std::fs::write(d.join("song.wav"), b"RIFF1234WAVE").unwrap();
    let run = |s: &str| app_film::run_beside(&mut Runner::new(kern_occt::Occt), &format!("{BOX}{s}"), &Options::default(), Some(&d));
    let r = run("music(\"song.mp3\",loud=60)\nfilm([b,lid],\"x.mp4\",style=\"catalogue\")");
    assert!(r.report.ok(), "{}", r.report);
    let pic = &r.jobs[0].pic;
    let m = pic.music.as_ref().unwrap();
    assert_eq!((m.name.as_str(), m.ms, pic.loud), ("song.mp3", 1019, 60.0));
    let holds = all_of(&r);
    let shown: Vec<_> = holds.iter().map(|h| h.1[0]).collect();
    let text = app_film::said(pic, &pic.reel.scenes, None, &holds, &shown, "x", &|_| (None, false)).iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
    assert!(text.contains("music(\"song.mp3\",loud=60)"), "{text}");
    for (l, says) in [("music(\"no.mp3\")", "there is no no.mp3"), ("music(\"song.wav\")", "cannot be used"), ("music(\"../song.mp3\")", "is not a name of a file"), ("music(\"song.mp3\",loud=200)", "loud")] { let t = run(l).report.to_string(); assert!(t.contains(says), "{t}"); }
    std::fs::remove_dir_all(d).unwrap();
}

/// What is lifted leaves the floor, and the floor is under what one sees.
#[test]
fn the_floor_stays_when_a_part_is_lifted() {
    let floors = |s: &str| {
        let r = good(s);
        let (things, facts) = r.jobs[0].things(&r.report.given).unwrap();
        let plan = app_picture::reel::Plan::new(&things, &r.jobs[0].pic, &facts, (640, 360));
        [0.0, 1.9].map(|t| plan.at(t).floor.unwrap())
    };
    assert_eq!(floors("scene(2)\nanimate([b,lid],z=30)\nfilm([b,lid],\"x.mp4\")"), [0.0, 0.0]);
    assert_eq!(floors("scene(2)\nhide(b)\nfilm([b,lid],\"x.mp4\")"), [10.0, 10.0]);
}

/// The same words change a part that is open in the window.
#[test]
fn words_change_an_open_part() {
    use app_doc::pic::Pic;
    let holds = [("b", 1), ("lid", 4)].map(|(n, s)| (n.to_string(), vec![app_doc::Body { step: s, piece: 0 }]));
    let shown = [holds[0].1[0], holds[1].1[0]];
    let say = |pic: &Pic, line: &str| {
        let mut s = app_film::Studio::over(pic, &pic.reel.scenes);
        let r = Runner::new(kern_occt::Occt).run_in(&mut s, &format!("{BOX}{line}"), &Options::default());
        if !r.ok() { return Err(r.errors[0].msg.clone()); }
        s.change(&holds, &shown).map_err(|e| e.0.into())
    };
    let a = say(&Pic::default(), "look(lid,\"brass\")").unwrap();
    assert_eq!((a.pic.bodies.get(&shown[1]).map(|c| c.skin), a.pic.film, a.scene, a.say.english()), (Some(Skin::Brass), 0, false, "lid: brass"));
    let b = say(&a.pic, "scene(2,view=\"low\")").unwrap();
    let c = say(&b.pic, "scene(3,apart=1)").unwrap();
    let d = say(&c.pic, "animate(lid,z=20)").unwrap();
    assert_eq!((d.pic.reel.scenes.len(), d.pic.reel.scenes[1].moves[0].body, d.pic.film, d.say.english()), (2, shown[1], 6, "It moves in scene 2"));
    assert_eq!((c.pic.reel.scenes[1].cut, c.pic.reel.scenes[1].from), (Cut::On, b.pic.reel.scenes[0].to));
    // bodies and a file may be said, but need not be
    assert_eq!(say(&d.pic, "film([b,lid],\"x.mp4\")").unwrap().pic.reel, d.pic.reel);
    assert_eq!(say(&d.pic, "film(style=\"catalogue\")").unwrap().pic.reel.style, Some(Style::Catalogue));
    let p = say(&d.pic, "picture(view=\"low\")").unwrap();
    assert_eq!((p.pic.film, p.eye.map(|e| e.tilt)), (0, Some(7.0)));
    assert!(say(&d.pic, "film(b)").unwrap_err().contains("every body"));
    assert!(say(&d.pic, "look(screws,\"brass\")").unwrap_err().contains("not a body"));
    assert!(say(&d.pic, "look(b,\"marble\")").unwrap_err().contains("no surface"));
}

/// Clips, voices and moving words are said and said again, and end in the file.
#[test]
fn clips_and_voices_are_said() {
    use app_doc::reel::{Come, Place};
    let d = std::env::temp_dir().join(format!("film-clips-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let mut f = app_picture::film::Film::packed(160, 90, 24, 30).unwrap();
    for i in 0..72u8 { f.add(&[i * 2, 90, 90, 255].repeat(160 * 90)).unwrap(); }
    std::fs::write(d.join("tour.mp4"), f.file().unwrap()).unwrap();
    // four seconds of a tone
    let n = 4 * 16000 * 2u32;
    let mut b = [&b"RIFF"[..], &(36 + n).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &16000u32.to_le_bytes(), &32000u32.to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &n.to_le_bytes()].concat();
    b.extend((0..n / 2).map(|i| ((f64::from(i) * 0.1).sin() * 9000.0) as i16).flat_map(i16::to_le_bytes));
    std::fs::write(d.join("words.wav"), b).unwrap();
    let run = |s: &str| app_film::run_beside(&mut Runner::new(kern_occt::Occt), &format!("{BOX}{s}"), &Options::default(), Some(&d));
    let r = run("scene(view=\"low\",title=\"Hello\",come=\"type\",place=\"middle\")\nvoice(\"words.wav\",start=0.5)\nclip(\"tour.mp4\",at=1,speed=2,whole=True,start=\"mix\",say=\"Made here\",come=\"words\",place=\"subtitle\")\nscene(2)\nclip(\"tour.mp4\",long=1,near=[1,1.2],loud=50)\nfilm([b,lid],\"x.mp4\",quality=\"draft\")");
    assert!(r.report.ok(), "{}", r.report);
    let pic = &r.jobs[0].pic;
    let l = &pic.reel.scenes;
    // the first scene waits for the voice, the clip is one second of two at twice the speed
    assert_eq!((l.len(), l[0].long, l[0].come, l[0].place, l[1].long, l[1].come, l[1].place, l[1].cut), (4, 5.1, Come::Type, Place::Middle, 1.0, Come::Each, Place::Under, Cut::Mix));
    assert_eq!((pic.reel.clips.len(), pic.reel.voices.len(), l[0].voice.as_ref().map(|v| v.at)), (1, 1, Some(0.5)));
    // written anew the lines make the same film
    let holds = all_of(&r);
    let shown: Vec<_> = holds.iter().map(|h| h.1[0]).collect();
    let text = app_film::said(pic, l, None, &holds, &shown, "x", &|_| (None, false)).iter().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n");
    assert!(text.contains("voice(\"words.wav\",start=0.5)") && text.contains("clip(\"tour.mp4\",long=1,at=1,speed=2,whole=True,start=\"mix\",say=\"Made here\",come=\"words\",place=\"subtitle\")"), "{text}");
    let again = run(&text);
    assert!(again.report.ok(), "{}\n{text}", again.report);
    assert_eq!(again.jobs[0].pic.reel, pic.reel, "{text}");
    for (l, says) in [("clip(\"no.mp4\")", "there is no no.mp4"), ("clip(\"words.wav\")", "cannot be used"), ("clip(\"tour.mp4\",at=9)", "at=9 is not possible"), ("clip(\"tour.mp4\",start=\"on\")", "cannot go on"), ("voice(\"words.wav\")", "there is no scene yet"), ("scene(2,come=\"jump\")", "there is no way for words \"jump\""), ("scene(2)\nvoice(\"../x.wav\")", "is not a name of a file")] { let t = run(l).report.to_string(); assert!(t.contains(says), "{t}"); }
    std::fs::remove_dir_all(d).unwrap();
}
