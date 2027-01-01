//! The page for pictures, at the desk: from the part to a file, and back.
use crate::walk::Desk;
use crate::work::Sel;
use app_doc::pic::{Ground, Light, Pic, Size, Skin};
use app_doc::reel::{Cut, Style};

impl Desk {
    pub fn at_page(name: &str) -> Self {
        let mut d = Self::new(name);
        (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (3, true);
        d.go("sample; wait 100; click Picture; wait 100");
        assert!(d.app().page().is_some(), "{}", d.told());
        d
    }
    #[track_caller]
    fn pic(&self) -> &Pic { &self.app().work().unwrap().part.pic }
    /// Red, green, blue and alpha at a place of the picture, counted from 0 to 1.
    fn color(&self, x: f32, y: f32) -> [u8; 4] { let p = self.app().page().unwrap().photo.as_ref().unwrap(); let i = ((y * p.h as f32) as usize * p.w as usize + (x * p.w as f32) as usize) * 4; p.px[i..i + 4].try_into().unwrap() }
    pub fn file(&self) -> std::path::PathBuf { std::env::temp_dir().join(format!("cad-picture-{}-{:p}.png", std::process::id(), self)) }
}

#[test]
fn a_part_becomes_a_picture() {
    let mut d = Desk::at_page("picture");
    // it lies on white paper, and nothing had to be set
    assert_eq!(d.pic(), &Pic::default());
    for (x, y) in [(0.02, 0.03), (0.98, 0.03), (0.5, 0.05)] { assert!(d.color(x, y)[0] > 244, "{:?} at {x} {y} is not white", d.color(x, y)); }
    assert!(d.color(0.45, 0.5)[0] < 230);
    // the frame has the shape of the file, and the part stands in it
    let f = d.app().pic_frame().unwrap();
    assert!((f.w / f.h - 16.0 / 9.0).abs() < 0.01);
    for (x, y, z) in [(-36.0, 0.0, 0.0), (174.0, 0.0, 0.0), (0.0, 36.0, 20.0)] { assert!(f.has(d.on(x, y, z)), "{x} {y} {z}: {:?} {f:?}", d.on(x, y, z)); }
    // also when it gets another shape
    for (size, upright) in [(Size::A4, true), (Size::Square, false), (Size::Screen, false)] {
        d.s.f.app.pic_set(|p| (p.size, p.upright) = (size, upright));
        d.go("wait 50");
        let f = d.app().pic_frame().unwrap();
        for (x, y, z) in [(-36.0, 0.0, 0.0), (174.0, 0.0, 0.0)] { assert!(f.has(d.on(x, y, z)), "{size:?} {x}: {:?} {f:?}", d.on(x, y, z)); }
    }
    d.go("key Ctrl Z; key Ctrl Z; key Ctrl Z; wait 50");
    assert_eq!(d.pic(), &Pic::default());
    // one click, and one step back
    d.go("click Online shop; click Catalogue; wait 500");
    assert_eq!(d.pic().coat.map(|c| c.skin), Some(Skin::Blue));
    let c = d.color(0.45, 0.55);
    assert!(c[2] > c[0].saturating_add(30), "{c:?} is not blue");
    d.go("key Ctrl Z; wait 100");
    assert_eq!(d.pic().coat, None);
    // the small pictures are all there: the open category, and then one of each category
    let all = app_picture::looks::Look::all().count();
    let shown = |d: &Desk| -> Vec<usize> { (0..all + 4).map(|i| if i < all { i } else { crate::picture::VIEW_CELLS + i - all }).filter(|i| d.app().pic_cell(*i).is_some()).collect() };
    d.s.f.app.pic_rough = false;
    d.go("wait 100");
    let l = shown(&d);
    assert_eq!(l.len(), app_picture::looks::KINDS[0].looks.len() + 4);
    assert!(l.iter().all(|i| d.app().page().unwrap().has(*i)));
    d.go("click All categories; wait 100");
    let l = shown(&d);
    assert_eq!(l.len(), app_picture::looks::KINDS.len() + 4);
    assert!(l.iter().all(|i| d.app().page().unwrap().has(*i)));
    // one that is being made makes room when the part is turned, and comes again
    d.s.f.app.pic_set(|p| p.coat = Some(Skin::Blue.into()));
    let from = std::time::Instant::now();
    while d.app().page().unwrap().makes().is_none() { assert!(from.elapsed().as_secs() < 300); d.s.f.ahead += 40.0; let _ = d.s.f.tick(); if let Some(o) = d.s.f.app.worker.wait(5) { d.s.f.app.got(o); } }
    let one = d.app().page().unwrap().makes().unwrap();
    d.s.f.app.pic_look(1.0, 0.5, true);
    let _ = d.s.f.tick();
    while d.app().page().unwrap().makes() == Some(one) { assert!(from.elapsed().as_secs() < 300); if let Some(o) = d.s.f.app.worker.wait(5) { d.s.f.app.got(o); } }
    d.go("wait 100");
    assert!(l.iter().all(|i| d.app().pic_fresh(*i)));
    assert_eq!(d.s.cut(), Vec::<String>::new());
}

/// Whoever knows nothing of lamps says what the part is, and takes one of the looks for it.
#[test]
fn a_ready_look_is_found_by_its_kind() {
    use app_picture::looks::{KINDS, Look};
    let mut d = Desk::at_page("picture-looks");
    d.go("size 1500x2600; wait 50");
    d.s.f.app.pic_rough = true;
    for k in &KINDS { assert!(d.says(k.name), "{}", k.name); }
    let before = d.app().work().unwrap().flight_end();
    // every look of every category can be reached, none is cut off, and it is marked when it is chosen
    for k in &KINDS {
        d.go(&format!("click {}; wait 20", k.name));
        for l in k.looks { assert!(d.says(l.name), "{} in {}", l.name, k.name); }
        assert_eq!(d.s.cut(), Vec::<String>::new());
        d.go("click All categories; wait 20");
    }
    d.go("click Electronics; click Neon; wait 100");
    let on = |d: &Desk| Look::all().filter(|l| l.2.of(d.pic()).is_some()).map(|l| l.2.name).collect::<Vec<_>>();
    assert_eq!(on(&d), ["Neon"]);
    assert_eq!((d.pic().light, d.pic().ground, d.pic().lamp_count()), (Light::Own, Ground::Color, 3));
    // the view and the surface stay
    assert!(d.pic().coat.is_none() && d.app().work().unwrap().flight_end().yaw == before.yaw);
    // the colours can be changed by hand after it, and it is not the ready look any more
    d.go("click A little; wait 20");
    assert_eq!((d.pic().shine, on(&d).len()), (Some(60.0), 0));
    // a video keeps the light that was chosen
    d.go("key Ctrl Z; click Video; wait 50; click Catalogue film; wait 50");
    assert_eq!(on(&d), ["Neon"]);
    // the search knows them by what they are good for, too, from the part itself
    d.go("click Picture; click Back to the part; wait 50; key Ctrl K; type perfume; wait 50");
    assert!(d.says("Ready look: Champagne"));
    d.go("key Enter; wait 100");
    assert!(d.app().page().is_some());
    let name = on(&d);
    assert!(name.len() == 1 && name != ["Neon"] && d.says("All categories"), "{name:?}");
    assert_eq!(d.s.cut(), Vec::<String>::new());
}

#[test]
fn a_face_gets_its_own_surface() {
    let mut d = Desk::at_page("picture-face");
    let p = d.on(150.0, 17.0, 20.0);
    d.go(&format!("click {} {}; wait 100", p.x, p.y));
    assert!(matches!(d.app().work().unwrap().one().map(|o| &o.what), Some(Sel::Face(_))), "nothing is picked");
    d.go("click Orange; wait 100");
    // the face itself has it, not only this picture
    let own = |d: &Desk| d.app().work().unwrap().part.faces.len();
    assert_eq!((own(&d), d.pic().faces.len(), d.pic().coat), (1, 0, None));
    assert!(d.says("Has a surface of its own") && d.app().page().unwrap().things.iter().any(|t| t.skins.len() == 1));
    d.go("click Like its body");
    assert_eq!(own(&d), 0);
    d.go("click Done; wait 100");
    assert!(d.app().work().unwrap().sel.is_empty() && d.app().page().is_some());
}

impl Desk {
    /// What every body and every face of its own looks like in the picture that shows now.
    pub fn looks_like(&self) -> Vec<(app_picture::Stuff, Vec<(u32, app_picture::Stuff)>)> { let p = self.app().pic().unwrap(); self.app().page().unwrap().things.iter().map(|t| t.shows(p)).collect() }
    /// Every ready look, with nothing picked, and every ready film: nothing in the design changes its appearance. Gives back how many looks have a surface.
    pub fn no_look_covers(&mut self) -> usize {
        let was = self.looks_like();
        let mut n = 0;
        for (i, (_, _, l)) in app_picture::looks::Look::all().enumerate() {
            self.s.f.app.pic_ready(i);
            n += usize::from(l.coat.is_some());
            assert_eq!(self.looks_like(), was, "{}", l.name);
        }
        self.s.f.app.reel_kind(true);
        for s in [app_doc::reel::Style::Launch, app_doc::reel::Style::Catalogue, app_doc::reel::Style::Apart, app_doc::reel::Style::Turntable, app_doc::reel::Style::Short] {
            self.s.f.app.reel_style(s);
            assert_eq!(self.looks_like(), was, "{s:?}");
        }
        self.s.f.app.reel_kind(false);
        n
    }
}

/// What was set while the part was made is what the picture shows, whatever ready look or film is chosen.
#[test]
fn no_ready_look_covers_what_the_design_says() {
    use app_doc::Wear;
    let mut d = Desk::at_page("picture-covers");
    d.go("size 1600x3000; wait 100");
    let body = d.app().work().unwrap().shown[0].solid.id;
    // the material alone
    d.s.f.app.set_material(&[], "steel");
    d.go("wait 100");
    assert_eq!(d.no_look_covers(), 5);
    // red, and one face of it brass: also in the points that the renderer makes
    let p = d.on(150.0, 17.0, 20.0);
    d.s.f.app.wear_on(&crate::wear::On::Bodies(vec![body]), Some(Wear::Paint([192, 24, 24])));
    d.go(&format!("click {} {}; wait 100; click Brass; click Done; wait 100", p.x, p.y));
    assert_eq!(d.looks_like()[0].1.len(), 1);
    d.no_look_covers();
    // some looks come close: all of it again
    d.s.f.app.pic_look(-46f64.to_radians(), 24f64.to_radians(), true);
    d.go("click Online shop; click Catalogue; wait 500");
    let of = |f: fn(&[u8]) -> bool| { let p = d.app().page().unwrap().photo.as_ref().unwrap(); p.px.chunks(4).filter(|c| f(c)).count() * 100 / (p.w * p.h) as usize };
    let (red, blue) = (of(|c| c[0] > c[2].saturating_add(40)), of(|c| c[2] > c[0].saturating_add(40)));
    assert!(red > 5 && blue == 0, "{red} % red, {blue} % blue");
    // a surface chosen for all of it here is that of the design as well, and it can be taken off again
    d.go("click Copper; wait 100");
    let look = |d: &Desk| d.app().work().unwrap().part.look(body).wear();
    assert_eq!(look(&d), Some(Wear::Coat(Skin::Copper.into())));
    d.no_look_covers();
    d.go("wait 100; click As the part is; wait 100");
    assert_eq!((look(&d), d.pic().coat), (None, None));
}

/// One appearance for a face and its body, chosen while the part is made: the stage shows it, and so does the picture.
#[test]
fn a_face_looks_the_same_everywhere() {
    use app_doc::{Wear, pic::Skin};
    let mut d = Desk::new("wear-face");
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (3, true);
    d.go("sample; wait 100; size 1600x1900");
    let p = d.on(150.0, 17.0, 20.0);
    let part = |d: &Desk| d.app().work().unwrap().part.clone();
    let skins = |d: &Desk| d.app().work().unwrap().scene.items.iter().filter_map(|i| i.skins.as_ref()).map(|s| s.of.iter().flatten().count()).sum::<usize>();
    let before = part(&d);
    d.go(&format!("click {} {}; wait 200", p.x, p.y));
    assert!(d.says("Like its body") && skins(&d) == 0, "{:?}", d.told());
    d.go("click Like its body; wait 200; click Brass; wait 200");
    assert_eq!(part(&d).faces.values().copied().collect::<Vec<_>>(), [Wear::Coat(Skin::Brass.into())]);
    assert_eq!((skins(&d), d.s.cut()), (1, vec![]));
    // it is one step
    d.go("key Ctrl Z; wait 200");
    assert!(part(&d) == before && skins(&d) == 0);
    d.go("key Ctrl Y; wait 200; key Esc; wait 100");
    assert!(d.app().wearing.is_none() && !d.app().work().unwrap().sel.is_empty() && skins(&d) == 1);
    // the body, by the search, with nothing picked: the face stays as it is, and can be told to follow
    d.go("key Esc; wait 100");
    d.s.f.app.open_wear();
    d.go("wait 200; click Copper; wait 200");
    assert!(d.says("1 face has its own") && part(&d).bodies.values().any(|l| l.coat == Some(Skin::Copper.into())), "{:?}", d.told());
    d.go("click Done; click Picture; wait 200");
    let t = d.app().page().unwrap().things.iter().find(|t| !t.skins.is_empty()).unwrap().clone();
    assert_eq!((t.stuff, t.skins[0].1), (app_picture::Stuff::Coat(Skin::Copper.into()), Wear::Coat(Skin::Brass.into())));
    d.go("click Back to the part; wait 200");
    d.s.f.app.open_wear();
    d.go("wait 200; click Clear; wait 200");
    assert!(part(&d).faces.is_empty() && skins(&d) == 0);
    let kept = d.app().project();
    assert_eq!(app_doc::Project::read(&kept.write()).unwrap(), kept);
}

#[test]
fn the_lamp_and_the_sharp_place_go_where_one_clicks() {
    let mut d = Desk::at_page("picture-lamp");
    let top = d.on(150.0, 17.0, 20.0);
    d.go(&format!("click Place the shine; click {} {}; wait 100", top.x, top.y));
    let p = d.pic().clone();
    // the top reflects what is on the other side, as high as the camera looks down
    assert!(p.light == Light::Own && (15.0..45.0).contains(&p.up) && (90.0..150.0).contains(&p.turn), "{} {}", p.turn, p.up);
    assert!(d.app().page().unwrap().hand.is_none());
    d.go(&format!("key B; click {} {}; wait 100", top.x, top.y));
    let s = d.pic().sharp.unwrap();
    assert!((s[2] - 20.0).abs() < 0.01 && (s[0] - 150.0).abs() < 1.0 && d.pic().deep > 0.0, "{s:?}");
    d.go("key Ctrl Z; key Ctrl Z");
    assert_eq!(d.pic(), &Pic::default());
}

#[test]
fn a_logo_is_put_where_one_clicks() {
    let mut d = Desk::at_page("picture-logo");
    // so high that nothing has to be scrolled
    d.go("size 1600x3000; wait 50");
    let file = std::env::temp_dir().join(format!("walk-logo-{}.png", std::process::id()));
    let mut e = png::Encoder::new(std::fs::File::create(&file).unwrap(), 40, 20);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&[20, 40, 160].repeat(800)).unwrap();
    d.s.f.app.pic_label_new(file.clone());
    d.go("wait 100");
    assert_eq!(d.pic().labels.len(), 1, "{:?}", d.told());
    assert!(d.says("Click the part now"));
    let top = d.on(150.0, 17.0, 20.0);
    d.go(&format!("click {} {}; wait 100", top.x, top.y));
    let l = d.pic().labels[0].clone();
    let at = l.at.unwrap();
    assert!((at[0] - 150.0).abs() < 1.0 && (at[2] - 20.0).abs() < 0.01 && l.front == [0.0, 0.0, 1.0] && l.turn % 90.0 == 0.0, "{l:?}");
    assert!(d.app().page().unwrap().hand.is_none() && d.app().page().unwrap().why.is_none());
    d.go("click Metal foil; wait 50");
    assert_eq!(d.pic().labels[0].ink, app_doc::pic::Ink::Foil);
    d.go("click Delete this logo; wait 50");
    assert!(d.pic().labels.is_empty());
    std::fs::remove_file(file).unwrap();
}

#[test]
fn music_goes_under_a_video() {
    let mut d = Desk::at_page("picture-music");
    d.go("size 1600x3000; wait 50");
    let file = std::env::temp_dir().join(format!("walk-song-{}.mp3", std::process::id()));
    let mut f = vec![0u8; 417];
    f[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x04]);
    std::fs::write(&file, f.repeat(230)).unwrap();
    // a picture has no sound
    assert!(!d.says("Add your music"));
    d.s.f.app.open_path(file.clone());
    d.go("wait 100");
    assert!(d.pic().music.is_none());
    d.go("click Video; wait 100");
    assert!(d.says("Add your music"));
    d.s.f.app.open_path(file.clone());
    d.go("wait 100");
    assert_eq!(d.pic().music.as_ref().map(|m| m.ms), Some(6008), "{:?}", d.told());
    assert!(d.says("0:06") && d.says("Loudness") && d.pic().newest());
    d.go("click Take the music out; wait 50");
    assert!(d.pic().music.is_none() && d.says("Add your music"));
    std::fs::remove_file(file).unwrap();
}

#[test]
fn lamps_are_placed_by_hand() {
    let mut d = Desk::at_page("picture-lamps");
    d.go("click Own; click Three; wait 100");
    assert_eq!((d.pic().setup(), d.pic().lamp_count()), (Some(1), 3));
    d.go("click Lamp 2; wait 100");
    let top = d.on(150.0, 17.0, 20.0);
    let was = d.pic().clone();
    d.go(&format!("click Place the shine; click {} {}; wait 100", top.x, top.y));
    let p = d.pic().clone();
    assert!(p.lamp(1) != was.lamp(1) && (p.lamp(0), p.lamp(2)) == (was.lamp(0), was.lamp(2)), "only the chosen lamp moves");
    d.go("click Upright; click Add a lamp; wait 100");
    assert_eq!((d.pic().lamp_count(), d.pic().lamp(1).tall, d.app().pic_lamp()), (4, 4.8, 3));
    d.go("click Delete this lamp; wait 100; key Ctrl Z; key Ctrl Z; wait 100");
    assert_eq!((d.pic().lamp_count(), d.app().pic_lamp()), (3, 2));
    d.go("click One; wait 100");
    assert!(!d.says("Delete this lamp") && d.says("Add a lamp"));
    assert_eq!(*d.pic(), Pic { light: Light::Own, ..Pic::default() });
}

#[test]
fn views_are_kept_and_the_way_back_leads_to_the_part() {
    let mut d = Desk::new("picture-views");
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (2, true);
    d.go("size 1500x1300; sample; wait 500");
    let was = d.app().work().unwrap().scene.cam;
    d.go("click Picture; click From above; wait 600; click Keep this view; wait 100");
    assert_eq!(d.pic().kept.len(), 1);
    assert!((d.pic().kept[0].pitch - std::f64::consts::FRAC_PI_2).abs() < 0.01);
    let f = d.app().pic_frame().unwrap().mid();
    d.go(&format!("move {} {}; drag {} {} 60 -90; wheel 100; wait 500", f.x, f.y, f.x, f.y));
    let turned = d.app().work().unwrap().scene.cam;
    assert!(turned.pitch < 1.5, "{}", turned.pitch);
    d.go("click Kept 1; wait 600");
    assert!((d.app().work().unwrap().scene.cam.pitch - std::f64::consts::FRAC_PI_2).abs() < 0.01);
    d.go(&format!("drag {} {} 60 -90; wait 300; key Esc; wait 100", f.x, f.y));
    let now = d.app().work().unwrap().scene.cam;
    assert!(d.app().page().is_none() && now.yaw == was.yaw && now.h == was.h && now.fov == was.fov);
    // turned by hand it comes back like that, although this is nothing to undo
    let kept = d.pic().view.expect("the view is gone");
    d.go("click Picture; wait 100");
    let c = d.app().work().unwrap().scene.cam;
    assert!((c.yaw - kept.yaw).abs() < 1e-3 && (c.pitch - kept.pitch).abs() < 1e-3);
    // a tool leads back to the part as well
    d.go("click Back to the part; key E");
    assert!(d.app().page().is_none());
}

#[test]
fn a_file_has_the_size_that_was_chosen() {
    let mut d = Desk::at_page("picture-file");
    let to = d.file();
    let read = |to: &std::path::Path| { let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(to).unwrap())).read_info().unwrap(); let mut px = vec![0; r.output_buffer_size().unwrap()]; let i = r.next_frame(&mut px).unwrap(); (i.width, i.height, i.color_type, px) };
    d.s.f.app.pic_set(|p| (p.size, p.w, p.h, p.samples) = (Size::Own, 160, 120, 4));
    d.go(&format!("photo {}; wait 10", to.display()));
    let (w, h, kind, px) = read(&to);
    assert_eq!((w, h, kind), (160, 120, png::ColorType::Rgb));
    assert!(px[0] > 235);
    // without anything behind it one can see through the file, but not through the part
    d.s.f.app.pic_set(|p| p.clear = true);
    d.go(&format!("photo {}; wait 10", to.display()));
    let (_, _, kind, px) = read(&to);
    assert_eq!(kind, png::ColorType::Rgba);
    assert!(px[3] < 20);
    assert!(px.chunks_exact(4).filter(|q| q[3] == 255).count() > 1500);
    // stopped, nothing is written
    let _ = std::fs::remove_file(&to);
    d.s.f.app.pic_most = 1024;
    d.s.f.app.pic_set(|p| (p.w, p.h, p.samples, p.ground) = (3000, 3000, 1024, Ground::Grey));
    d.s.f.app.pic_write(to.clone());
    d.s.f.app.pic_stop_saving();
    d.s.f.app.pic_most = 1;
    d.s.f.app.close_picture();
    d.s.rest().unwrap();
    assert!(!to.exists() && d.app().saving.is_none());
}

#[test]
fn numbers_are_typed_and_wrong_ones_cannot_be() {
    let mut d = Desk::at_page("picture-numbers");
    let p = d.s.place("100", 0).unwrap().mid();
    d.go(&format!("click {} {}; key Ctrl A; type 200; key Enter; wait 50", p.x, p.y));
    assert_eq!(d.pic().power, 200.0, "{}", d.told());
    d.go("key Ctrl Z; wait 50");
    assert_eq!(d.pic().power, 100.0);
    // paper stays white in any light
    assert!(d.color(0.02, 0.03)[0] > 244);
}

#[test]
fn a_photo_lights_the_part() {
    let mut d = Desk::at_page("picture-photo");
    // a green room with a bright window
    let from = std::env::temp_dir().join(format!("room{}.png", std::process::id()));
    let px: Vec<u8> = (0..64 * 48).flat_map(|i| if i % 64 < 12 { [235, 255, 235, 255] } else { [20, 120, 20, 255] }).collect();
    std::fs::write(&from, crate::front::png(&px, 64, 48).unwrap()).unwrap();
    d.go(&format!("open {}; wait 100", from.display()));
    assert!(d.pic().light == Light::Photo && d.pic().photo.is_some(), "{}", d.told());
    let c = d.color(0.45, 0.55);
    assert!(c[1] > c[0].saturating_add(8), "{c:?} is not in green light");
    assert!(d.says("Choose another"));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // it is in the project, so the file is not needed any more
    std::fs::remove_file(&from).unwrap();
    let (kept, mut p) = (d.pic().clone(), app_doc::Project::new("p"));
    p.add(app_doc::What::Part(d.app().work().unwrap().part.clone()));
    let text = p.write();
    assert!(text.starts_with("(cad-project 6 "));
    assert_eq!(app_doc::Project::read(&text).unwrap().items[0].part().unwrap().pic, kept);
    // another light, and back without asking
    d.go("click Box; wait 50");
    assert_eq!(d.pic().light, Light::Box);
    d.go("click Photo; wait 50");
    assert_eq!(d.pic().light, Light::Photo);
    // what is no photo changes nothing
    std::fs::write(&from, b"not a photo").unwrap();
    d.go(&format!("open {}; wait 100", from.display()));
    let _ = std::fs::remove_file(&from);
    assert!(d.told().contains("cannot be used") && *d.pic() == kept, "{}", d.told());
}

#[test]
fn a_part_turns_in_a_film() {
    let mut d = Desk::at_page("picture-film");
    let to = d.file().with_extension("mp4");
    d.s.f.app.pic_set(|p| (p.samples, p.ground) = (64, Ground::Grey));
    d.go("click Video; click One turn; wait 100");
    assert_eq!((d.pic().film, d.pic().reel.style), (6, Some(Style::Turntable)));
    assert!(d.says("Save video"));
    d.go(&format!("photo {}; wait 10", to.display()));
    let file = std::fs::read(&to).unwrap();
    assert_eq!(&file[4..12], b"ftypisom");
    assert!(d.app().saving.is_none());
    // how long it took is known the next time, and the better the more there were
    let (pic, begun) = (d.pic().clone(), std::time::Instant::now() - std::time::Duration::from_secs(30));
    let pace = |d: &Desk| d.app().set.paces.iter().find(|k| k.0 == "processor film 64").map(|k| k.1);
    d.s.f.app.pic_took(&pic, begun, None);
    assert_eq!(pace(&d), None);
    d.s.f.app.pic_took(&pic, begun, Some(10.0));
    assert!((pace(&d).unwrap() - 3.0).abs() < 0.2);
    d.s.f.app.pic_took(&pic, begun, Some(60.0));
    assert!((pace(&d).unwrap() - 2.12).abs() < 0.2);
    // stopped, nothing is written
    let _ = std::fs::remove_file(&to);
    d.s.f.app.pic_most = 100;
    d.s.f.app.pic_write(to.clone());
    d.s.f.app.pic_stop_saving();
    d.s.f.app.pic_most = 1;
    d.s.rest().unwrap();
    assert!(!to.exists() && d.app().saving.is_none());
    d.s.f.app.pic_set(|p| p.film = 0);
    d.go("wait 50");
    assert!(d.says("Save picture"));
}

#[test]
fn a_video_is_there_with_one_click_and_can_be_changed() {
    let mut d = Desk::at_page("picture-video");
    d.go("click Video; wait 100");
    // the light comes with it, as nobody had chosen one
    assert_eq!((d.pic().reel.style, d.pic().light, d.pic().ground), (Some(Style::Launch), Light::Studio, Ground::Dark));
    let scenes = |d: &Desk| d.app().page().unwrap().reel.plan.as_ref().unwrap().scenes().to_vec();
    assert_eq!(scenes(&d).len(), 4);
    // it shows the part, not the black of the beginning, and begins at the beginning when it is played
    let at = |d: &Desk| d.app().page().unwrap().reel.at;
    assert!(at(&d) > 3.0 && d.says("Save video") && d.says("Scene 3 of 4"), "{}", d.told());
    let f = d.app().pic_frame().unwrap();
    for (x, y, z) in [(-36.0, 0.0, 0.0), (174.0, 0.0, 0.0)] { assert!(f.has(d.on(x, y, z)), "{x}: {:?} {f:?}", d.on(x, y, z)); }
    d.s.f.app.reel_play();
    assert!(at(&d) == 0.0 && d.app().page().unwrap().plays());
    for _ in 0..12 { d.s.f.ahead += 50.0; let _ = d.s.f.tick(); }
    assert!((0.3..0.9).contains(&at(&d)), "{}", at(&d));
    d.s.f.app.reel_play();
    // words and seconds make it one's own, with one step back for each
    d.go("click Near; wait 50");
    assert!(d.says("Scene 1 of 4"));
    d.s.f.app.reel_set(|s| s.title = "Hello".into());
    d.go("wait 50");
    assert_eq!((d.pic().reel.style, &*d.pic().reel.scenes[0].title, d.pic().reel.scenes.len()), (None, "Hello", 4));
    d.go("key Ctrl Z; wait 50");
    assert_eq!((d.pic().reel.style, d.pic().reel.scenes.len()), (Some(Style::Launch), 0));
    // turned by hand the picture is one's own, and the scene can begin there
    let m = f.mid();
    d.go(&format!("drag {} {} 80 30; wait 100", m.x, m.y));
    assert!(!d.app().page().unwrap().reel.on && d.says("Back to the video"));
    let yaw = d.app().work().unwrap().scene.cam.yaw.to_degrees();
    d.go("click Begin here; wait 100");
    let s = &scenes(&d)[0];
    assert!((s.from.turn - yaw).abs() < 0.1 && s.from.look.is_some() && d.app().page().unwrap().reel.on, "{s:?} {yaw}");
    let now = d.app().work().unwrap().scene.cam.yaw.to_degrees();
    assert!((now - yaw).abs() < 0.2, "{now} is not {yaw}");
    // another scene behind it goes on from there
    d.go("click Add a scene; wait 100");
    assert!(d.says("Scene 2 of 5") && scenes(&d)[1].cut == Cut::On && scenes(&d)[1].from == scenes(&d)[0].to);
    d.s.f.app.reel_drop();
    d.go("wait 50");
    assert_eq!(scenes(&d).len(), 4);
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // it is saved with the project
    let (kept, mut p) = (d.pic().clone(), app_doc::Project::new("p"));
    p.add(app_doc::What::Part(d.app().work().unwrap().part.clone()));
    let text = p.write();
    assert!(text.starts_with("(cad-project 7 "));
    assert_eq!(app_doc::Project::read(&text).unwrap().items[0].part().unwrap().pic, kept);
    // back to a picture nothing is lost
    d.go("click Picture; wait 50");
    assert!(d.pic().film == 0 && d.pic().reel == kept.reel && d.app().page().unwrap().reel.plan.is_none());
}

/// Every button that the guide names is there under that name, in one of the two states of the page.
#[test]
fn the_guide_names_what_is_there() {
    let mut d = Desk::at_page("picture-guide");
    assert!(!d.says("Product video"));
    // so high that nothing has to be scrolled
    d.s.f.app.pic_rough = true;
    d.go("size 1600x4000; wait 100");
    let names = crate::guide::names();
    assert!(names.len() > 15, "{names:?}");
    let mut seen: Vec<&str> = names.iter().copied().filter(|n| d.says(n)).collect();
    d.go("click Electronics; wait 50");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    // what only lamps of one's own have
    d.go("click Own; click Three; wait 100; click Lamp 2; wait 100");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    // and a logo
    let l = app_doc::pic::Label { art: std::sync::Arc::new(app_doc::pic::Art { name: "a".into(), w: 1, h: 1, px: String::new() }), ..Default::default() };
    d.s.f.app.pic_set(|p| p.labels.push(l));
    d.s.f.app.pic_label_open(Some(0));
    d.go("wait 50");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    d.s.f.app.pic_label_drop();
    d.go("click Video; wait 100");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    // with music
    d.s.f.app.pic_set(|p| p.music = Some(Default::default()));
    d.go("wait 50");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    d.go("click Take the music out; wait 50");
    // and only a part that moves
    d.go("click Add a movement; wait 50");
    let body = d.app().reel_bodies()[0].0;
    d.s.f.app.reel_part_new(body);
    d.go("wait 100");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    // a clip of one's own, a voice longer than its scene, and words
    d.s.f.app.clip_add(crate::walk_clips::flashes("guide.mp4", 2.0, &[1.0]), None);
    d.go("wait 200; click Title; type Made; wait 50");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    d.s.f.app.voice_made(48000, (0..48000 * 9).map(|i| (i as f32 * 0.05).sin() * 0.5).collect(), 0);
    d.go("wait 100");
    let at = d.app().page().unwrap().reel.plan.as_ref().unwrap().begins(0);
    d.s.f.app.reel_to(at + 0.1);
    d.go("wait 100");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    d.s.f.app.voice_speak();
    d.s.f.tick();
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    d.go("click Throw it away; wait 50; click Record; wait 50");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    d.go("click Start recording; wait 300");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    d.s.f.app.rec_seen(1600, 4000, [90, 90, 90, 255].repeat(1600 * 4000));
    d.go("wait 200; click Stop recording; wait 200");
    seen.extend(names.iter().copied().filter(|n| d.says(n)));
    d.s.f.app.rec_forget();
    // the page is called like the button before it
    let missing: Vec<_> = names.iter().filter(|n| !seen.contains(n)).collect();
    assert!(missing.is_empty(), "{missing:?}");

    // it opens at what is chosen, and closes with the same button
    d.go("click How to; wait 100");
    assert!(d.app().page().unwrap().guide == Some(1) && d.says("Good to know"));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("click How to; wait 100");
    assert_eq!(d.app().page().unwrap().guide, None);
    // and is found from anywhere, by what somebody wants
    d.go("key Esc; wait 100");
    assert!(d.app().page().is_none());
    d.go("key Ctrl K; type product video; key Enter; wait 100");
    assert_eq!(d.app().page().unwrap().guide, Some(1));
    d.go("click Clips, voice; wait 100");
    assert!(d.app().page().unwrap().guide == Some(2) && d.says("Good to know"));
    assert_eq!(d.s.cut(), Vec::<String>::new());
}
