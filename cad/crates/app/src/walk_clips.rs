//! Films and voices of somebody in a video, at the desk: dropped, changed, spoken, saved, and measured in the file.
use crate::walk::Desk;
use app_clip::{Movie, Pcm, Reader};
use app_doc::pic::Size;
use app_doc::reel::{Come, Cut, Place};
use app_picture::film::Film;
use app_picture::sound;
use std::path::PathBuf;
use std::sync::Arc;

/// A tone for each of these times, for a fifth of a second.
fn tones(long: f64, pitch: f64, at: &[f64]) -> Pcm {
    let rate = 48000u32;
    let both = (0..(long * f64::from(rate)) as usize).map(|i| { let t = i as f64 / f64::from(rate); let on = at.iter().any(|a| (*a..a + 0.2).contains(&t)); [if on { (t * pitch * std::f64::consts::TAU).sin() as f32 * 0.6 } else { 0.0 }; 2] }).collect();
    Pcm { rate, both }
}
fn file(name: &str, b: &[u8]) -> PathBuf { let d = std::env::temp_dir().join(format!("walk-clips-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let f = d.join(name); std::fs::write(&f, b).unwrap(); f }
/// A dark film of 30 pictures a second. At these times it is white for a fifth of a second, and a tone is heard.
pub(crate) fn flashes(name: &str, long: f64, at: &[f64]) -> PathBuf {
    let mut f = Film::packed(320, 180, 30, 28).unwrap();
    for i in 0..(long * 30.0) as usize { let t = i as f64 / 30.0 + 1e-6; let v = if at.iter().any(|a| (*a..a + 0.2).contains(&t)) { 240 } else { 40 }; f.add(&[v, v, v, 255].repeat(320 * 180)).unwrap(); }
    let s = sound::kept(tones(long, 1000.0, at), "tone").unwrap();
    file(name, &f.with(Some(&sound::track(&s, 100.0, long).unwrap())).unwrap())
}
fn wav(name: &str, p: &Pcm) -> PathBuf {
    let n = p.both.len() as u32 * 4;
    let mut b = [&b"RIFF"[..], &(36 + n).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &2u16.to_le_bytes(), &p.rate.to_le_bytes(), &(p.rate * 4).to_le_bytes(), &4u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &n.to_le_bytes()].concat();
    b.extend(p.both.iter().flatten().flat_map(|v| ((v * 32767.0) as i16).to_le_bytes()));
    file(name, &b)
}
/// A picture of one colour.
fn still(name: &str, rgb: [u8; 3]) -> PathBuf { file(name, &crate::view::home::png(&[rgb[0], rgb[1], rgb[2], 255].repeat(64 * 36), 64, 36).unwrap()) }

impl Desk {
    /// The page of a video with a film of somebody in it.
    pub(crate) fn at_video(name: &str) -> Self { let mut d = Self::at_page(name); d.go("click Video; wait 100"); d.drops(flashes("clip.mp4", 2.0, &[1.0])); d }
    fn drops(&mut self, f: PathBuf) -> &mut Self { self.s.f.dropped(f); self.go("wait 200") }
    fn scenes(&self) -> Vec<app_doc::reel::Scene> { self.app().page().unwrap().reel.plan.as_ref().unwrap().scenes().to_vec() }
    /// Writes a number beside these words, as a hand does.
    #[track_caller]
    fn writes(&mut self, name: &str, v: &str) -> &mut Self {
        let r = self.s.place(name, 0).unwrap_or_else(|| panic!("nothing says {name}"));
                let r = self.s.f.ui.tree.n.iter().filter(|e| matches!(e.kind, app_ui::el::Kind::Field(_) | app_ui::el::Kind::Text(_)) && (e.r.mid().y - r.mid().y).abs() < 8.0 && e.r.x > r.right()).map(|e| e.r.mid()).next().unwrap_or_else(|| panic!("no number beside {name}"));
        self.go(&format!("click {} {}; key Ctrl A; type {v}; key Enter; wait 100", r.x, r.y))
    }
    fn stage(&self) -> [u8; 4] { let p = self.app().page().unwrap().photo.as_ref().unwrap(); let i = ((p.h / 4) as usize * p.w as usize + (p.w / 2) as usize) * 4; p.px[i..i + 4].try_into().unwrap() }
}

#[test]
fn clips_stand_between_the_scenes() {
    let mut d = Desk::at_page("clips");
    d.go("size 1700x2000; click Video; wait 100");
    assert!(d.says("Add a clip") && d.scenes().len() == 4);
    let at = d.app().page().unwrap().scene().unwrap();
    d.drops(flashes("clip.mp4", 5.0, &[1.0, 4.0]));
    // a scene as long as the film, after the one that showed
    let l = d.scenes();
    assert!(l.len() == 5 && l[at + 1].show.as_ref().is_some_and(|s| s.clip == "clip.mp4") && (l[at + 1].long - 5.0).abs() < 0.05, "{} {:?}", d.told(), l[at + 1]);
    assert!(d.says(&format!("Scene {} of 5", at + 2)) && d.says("Another") && d.says("Its sound") && d.says("clip.mp4"));
    // it shows on the stage where the film stands
    let begins = d.app().page().unwrap().reel.plan.as_ref().unwrap().begins(at + 1);
    let mut seen = |t: f64| { d.s.f.app.reel_to(begins + t); d.go("wait 100"); d.stage() };
    let (dark, white) = (seen(0.6), seen(1.1));
    assert!(dark[0] < 60 && white[0] > 200, "{dark:?} {white:?}");
    // cut at its beginning, faster, all of it, nearer
    d.writes("Begins at", "1");
    assert!((d.scenes()[at + 1].show.as_ref().unwrap().from - 1.0).abs() < 1e-9, "{:?}", d.scenes()[at + 1].show);
    assert!(d.says("The video ends before the scene. Its last picture stays."));
    d.go("click Show it to its end: 4 s; wait 50");
    assert!((d.scenes()[at + 1].long - 4.0).abs() < 0.04);
    d.go("click Twice; wait 50");
    assert!((d.scenes()[at + 1].long - 2.0).abs() < 0.04 && !d.says("Its sound"), "{:?}", d.scenes()[at + 1]);
    d.go("click All of it; click Goes nearer; wait 50");
    let q = d.scenes()[at + 1].show.clone().unwrap();
    assert!(q.whole && q.near[1] > q.near[0]);
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // a picture too, and then it is kept only as long as a scene shows it
    d.s.f.app.clip_add(still("red.png", [200, 20, 20]), None); d.go("wait 100");
    assert_eq!((d.scenes().len(), d.app().work().unwrap().part.pic.reel.clips.len()), (6, 2));
    assert!(d.stage()[0] > 150 && d.stage()[1] < 60, "{:?}", d.stage());
    d.s.f.app.reel_drop();
    d.go("wait 50");
    assert_eq!((d.scenes().len(), d.app().work().unwrap().part.pic.reel.clips.len()), (5, 1));
    d.go("key Ctrl Z; wait 50");
    assert_eq!(d.app().work().unwrap().part.pic.reel.clips.len(), 2);
    // what cannot be read says so and changes nothing
    d.drops(file("broken.mp4", b"\0\0\0\x18ftypisom nothing"));
    assert!(d.told().starts_with("broken.mp4 cannot be used: "), "{}", d.told());
    assert_eq!(d.scenes().len(), 6);
}

#[test]
fn a_voice_is_spoken_and_words_move() {
    let mut d = Desk::at_page("voices");
    d.go("size 1700x2000; click Video; click One turn; wait 100");
    let n = d.scenes().len();
    assert!(d.says("Speak it") && d.says("Take a file"));
    // the film runs along while somebody speaks
    d.s.f.app.voice_speak();
    let _ = d.s.f.tick();
    assert!(d.says("Throw it away"), "{}", d.told());
    let at = |d: &Desk| d.app().page().unwrap().reel.at;
    let was = at(&d);
    for _ in 0..10 { d.s.f.ahead += 50.0; let _ = d.s.f.tick(); }
    assert!(d.app().page().unwrap().plays() && at(&d) > was, "{} {was}", at(&d));
    d.go("click Throw it away; wait 50");
    assert!(!d.app().page().unwrap().plays() && d.says("Speak it"));
    // nothing of the strip gets lost in a small window
    for size in ["960x540", "1280x760"] {
        d.go(&format!("size {size}; wait 50"));
        // with little room the first two are signs
        for n in if size == "960x540" { &["Add a scene"][..] } else { &["Add a clip", "Record", "Add a scene"] } { let r = d.s.place(n, 0).unwrap_or_else(|| panic!("{size}: no {n}")); let v = d.s.f.ui.tree.n.iter().filter(|e| matches!(e.kind, app_ui::el::Kind::Text(_))).map(|e| e.r).filter(|q| (q.mid().y - r.mid().y).abs() < 6.0 && q.x < r.x).map(|q| q.right()).fold(0.0, f32::max); assert!(v <= r.x, "{size}: {n} lies on another word"); }
        assert_eq!(d.s.cut(), Vec::<String>::new(), "{size}");
        d.s.f.app.voice_speak();
        let _ = d.s.f.tick();
        assert!(d.says("Throw it away") && d.says("Done") && d.s.cut().is_empty(), "{size} {:?}", d.s.cut());
        d.go("click Throw it away; wait 50");
    }
    d.go("size 1700x2000; wait 50");
    // half a second of silence, then words: the silence becomes the time after which it begins
    let p = tones(9.0, 300.0, &[0.5, 1.0, 1.5, 2.0, 8.0]);
    d.s.f.app.voice_made(p.rate, p.both.iter().map(|v| v[0]).collect(), 0);
    d.go("wait 100");
    let v = d.scenes()[0].voice.clone().unwrap();
    assert!((0.3..0.5).contains(&v.at) && v.sound == "Voice 1", "{v:?} {}", d.told());
    assert!(d.says("It is longer than the scene and goes on over the next one."));
    d.go("click Make the scene as long as the voice; wait 50");
    assert!((8.5..9.5).contains(&d.scenes()[0].long), "{}", d.scenes()[0].long);
    // silence is no voice
    d.s.f.app.voice_made(48000, vec![0.0; 48000], 0);
    assert!(d.told().starts_with("Nothing was heard."), "{}", d.told());
    // pulled along in the strip
    let r = d.s.place("Voice 1", 1).or_else(|| d.s.place("Voice 1", 0)).unwrap().mid();
    let was = d.scenes()[0].voice.as_ref().unwrap().at;
    d.go(&format!("drag {} {} 90 0; wait 50", r.x, r.y));
    assert!(d.scenes()[0].voice.as_ref().unwrap().at > was + 0.2, "{:?} {r:?}", d.scenes()[0].voice);
    // words: typed, how they come and where they stand
    d.go("click Title; type Made to last; wait 50; click By word; click Subtitle; wait 50");
    let s = &d.scenes()[0];
    assert_eq!((&*s.title, s.come, s.place), ("Made to last", Come::Each, Place::Under));
    d.go("click Take the voice out; wait 50");
    assert!(d.scenes()[0].voice.is_none() && d.app().work().unwrap().part.pic.reel.voices.is_empty() && d.scenes().len() == n);
    assert_eq!(d.s.cut(), Vec::<String>::new());
}

/// A film of one minute made with hands alone: two films, a picture, the part, a voice and words. In the file the picture and the sound of the last
/// film come at the same time, to one picture.
#[test]
fn a_minute_made_by_hand_is_together_at_its_end() {
    let mut d = Desk::at_page("minute");
    d.go("size 1700x2000; click Video; click One turn; wait 100");
    // only the times count, and a small picture gives those on a busy computer too
    d.s.f.app.pic_set(|p| (p.size, p.w, p.h, p.samples) = (Size::Own, 160, 120, 4));
    d.go("wait 50");
    d.writes("Takes", "0.5");
    d.go("click Title; type Falkonda; wait 50; click Slide; wait 50");
    d.drops(flashes("first.mp4", 41.0, &[3.0, 40.0]));
    d.go("click Title; type It holds; wait 50; click Typed; click Above; wait 50");
    d.s.f.app.clip_add(still("green.png", [20, 160, 40]), None);
    d.go("wait 100");
    d.writes("Takes", "6.5");
    d.drops(flashes("last.mp4", 12.0, &[11.0]));
    d.go("click Melts; click A line below it; type falkonda.com; wait 50");
    d.s.f.app.voice_file(wav("voice.wav", &tones(3.0, 300.0, &[0.0, 1.0, 2.0]))); d.go("wait 100");
    d.writes("Begins after", "5");
    let l = d.scenes();
    assert_eq!((l.len(), l[3].cut, l[3].voice.as_ref().map(|v| v.at)), (4, Cut::Mix, Some(5.0)), "{}", d.told());
    let plan = d.app().page().unwrap().reel.plan.clone().unwrap();
    assert!((59.0..61.0).contains(&plan.long()), "{}", plan.long());
    let begins: Vec<f64> = (0..4).map(|i| plan.begins(i)).collect();
    d.s.f.app.pic_most = 2000;
    let to = file("minute.mp4", b"");
    d.go(&format!("photo {}; wait 10", to.display()));
    let b = Arc::new(std::fs::read(&to).unwrap());
    let m = Movie::read(&b).unwrap();
    assert!((m.long - plan.long()).abs() < 0.05, "{} {}", m.long, plan.long());
    let mut r = Reader::new(b.clone(), &m).unwrap();
    // where a picture gets bright, in what the film shows
    let mut bright = |a: f64, b: f64| { let (i, k) = (r.index(a), r.index(b)); (i..=k).find(|i| { let p = r.picture(*i).unwrap(); let q = (p.h / 4 * p.w + p.w / 2) * 4; p.px[q] > 180 && p.px[q + 1] > 180 }).map(|i| r.time(i)) };
    let p = Pcm::of_film(&b, &m).unwrap().unwrap();
    // where a tone of this pitch begins
    let heard = |pitch: f64, a: f64, b: f64| { let k = f64::from(p.rate); let w = (k * 0.005) as usize; let loud = |i: usize| { let (mut s, mut c) = (0.0, 0.0); for j in i..(i + w * 2).min(p.both.len()) { let x = j as f64 / k * pitch * std::f64::consts::TAU; s += x.sin() * f64::from(p.both[j][0]); c += x.cos() * f64::from(p.both[j][0]); } s.hypot(c) / w as f64 }; let l: Vec<f64> = ((a * k) as usize..(b * k) as usize).step_by(w / 5).map(loud).collect(); let top = l.iter().copied().fold(0.0, f64::max); l.iter().position(|v| *v > top * 0.5).map(|i| a + (i * (w / 5) + w) as f64 / k) };
    let one = 1.0 / 24.0;
    for (what, t) in [("begin", begins[1] + 3.0), ("middle", begins[1] + 40.0), ("end", begins[3] + 11.0)] {
        let (seen, tone) = (bright(t - 0.7, t + 0.7).unwrap_or_else(|| panic!("no flash at the {what}")), heard(1000.0, t - 0.5, t + 0.5).unwrap());
        println!("{what}: should be {t:.3} s, seen {seen:.3} s, heard {tone:.3} s, apart {:.1} ms", (seen - tone) * 1000.0);
        assert!((seen - t).abs() <= one + 1e-3 && (tone - t).abs() <= one && (seen - tone).abs() <= one + 1e-3, "{what}: {t} seen {seen} heard {tone}");
    }
    let v = heard(300.0, begins[3] + 4.0, begins[3] + 5.6).unwrap();
    println!("voice: should be {:.3} s, heard {v:.3} s; the film is {:.3} s, the sound {:.3} s", begins[3] + 5.0, m.long, p.secs());
    assert!((v - begins[3] - 5.0).abs() < one, "{v} {}", begins[3] + 5.0);
}

/// The window is recorded while somebody works: how long, what it shows, the pointer with a click, and then it is a scene of the video.
#[test]
fn the_window_is_recorded() {
    let mut d = Desk::new("record");
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (3, true);
    d.go("size 1200x800; sample; wait 100");
    d.s.f.app.find_here();
    d.go("wait 50; type screen recording; wait 50; key Enter; wait 50");
    assert!(d.says("Record this window") && d.says("With my voice"), "{}", d.told());
    d.go("click Start recording");
    assert!(d.app().rec_runs() && d.says("Stop recording"));
    let grey = |v: u8| [v, v, v, 255].repeat(1200 * 800);
    // the pointer goes over a light window, clicks, and then the window is dark
    d.s.f.moved(app_ui::geom::pt(300.0, 400.0));
    d.s.f.app.rec_seen(1200, 800, grey(200));
    let on = |d: &mut Desk, ms: f64| for _ in 0..(ms / 20.0) as usize { d.s.f.ahead += 20.0; let _ = d.s.f.tick(); d.app().rec_keeps_up(); };
    on(&mut d, 1000.0);
    // a busy computer is late, so the film is asked about the time at which it happened
    let first = d.app().rec_long();
    d.s.f.moved(app_ui::geom::pt(620.0, 420.0));
    d.s.f.down(1);
    let _ = d.s.f.tick();
    let click = d.app().rec_long();
    d.s.f.release(1);
    on(&mut d, 1000.0);
    let dark = d.app().rec_long();
    d.s.f.app.rec_seen(1200, 800, grey(60));
    on(&mut d, 2000.0);
    let long = d.app().rec_long();
    d.go("click Stop recording; wait 100");
    assert!(d.says("Put it in the video") && d.says("Save it"), "{}", d.told());
    let to = file("recording.mp4", b"");
    let Some(crate::rec::Rec::Done { film, .. }) = &d.app().rec else { panic!("{}", d.told()) };
    std::fs::write(&to, &**film).unwrap();
    let b = film.clone();
    let m = Movie::read(&b).unwrap();
    println!("recorded {long:.2} s, the film {:.2} s, {} pictures, {} KB", m.long, m.seen.pieces.len(), b.len() / 1024);
    assert!((m.long - long).abs() < 0.12 && m.size() == (1200, 800), "{} {long}", m.long);
    let mut r = Reader::new(b, &m).unwrap();
    let mut at = |t: f64, x: usize, y: usize| { let p = r.at(t).unwrap(); let i = (y * p.w + x) * 4; [p.px[i], p.px[i + 1], p.px[i + 2]] };
    let (still, off) = (at(first * 0.6, 303, 408), at(first * 0.6, 700, 100));
    assert!(still[0] < 60 && off[0].abs_diff(200) < 5, "the arrow: {still:?}, the window: {off:?}");
    let (ring, later) = (at(click + 0.2, 604, 420), at(dark - 0.08, 604, 420));
    assert!(ring[0] > ring[2].saturating_add(60) && later[0].abs_diff(later[2]) < 12, "the click: {ring:?}, later {later:?}");
    assert!(at(long - 0.5, 700, 100)[0].abs_diff(60) < 6);
    // it opens the video of the part and becomes a scene there
    d.go("click Put it in the video; wait 200");
    let s = d.scenes();
    assert!(d.app().rec.is_none() && s.iter().any(|s| s.show.as_ref().is_some_and(|q| q.clip == "Recording 1") && (s.long - m.long).abs() < 0.1), "{} {}", d.told(), s.len());
}

/// A click lasts a third of a second. Where packing the pictures takes longer than that, it was not told and is missing in the film.
#[test]
fn a_click_on_a_busy_computer_is_recorded() {
    let mut d = Desk::new("busy");
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (3, true);
    d.go("size 1200x800; sample; wait 100");
    d.s.f.app.find_here();
    d.go("wait 50; type screen recording; wait 50; key Enter; wait 50; click Start recording");
    d.s.f.frozen = Some(d.s.f.now());
    let t = d.app().rec_long();
    d.s.f.moved(app_ui::geom::pt(620.0, 420.0));
    // thirty pictures at once, and nobody waits for them
    for i in 0..30u8 { d.s.f.app.rec_seen(1200, 800, [150 + i, 200, 200, 255].repeat(1200 * 800)); }
    let on = |d: &mut Desk, n: usize| for _ in 0..n { *d.s.f.frozen.as_mut().unwrap() += 20.0; let _ = d.s.f.tick(); };
    d.s.f.down(1);
    on(&mut d, 1);
    d.s.f.release(1);
    on(&mut d, 30);
    d.app().rec_keeps_up();
    d.s.f.ahead += 700.0;
    d.s.f.frozen = None;
    d.go("click Stop recording; wait 100");
    let Some(crate::rec::Rec::Done { film, .. }) = &d.app().rec else { panic!("{}", d.told()) };
    let b = film.clone();
    let mut r = Reader::new(b.clone(), &Movie::read(&b).unwrap()).unwrap();
    let mut at = |t: f64| { let p = r.at(t).unwrap(); let i = (420 * p.w + 604) * 4; [p.px[i], p.px[i + 1], p.px[i + 2]] };
    let (ring, later) = (at(t + 0.2), at(t + 0.55));
    assert!(i32::from(ring[0]) > i32::from(ring[2]) + 60 && later[0].abs_diff(later[2]) < 40, "the click: {ring:?}, later {later:?}");
}

/// Whatever stands in the strip, in a small window too it stays below the picture.
#[test]
fn the_strip_has_room() {
    let mut d = Desk::at_video("strip");
    let inside = |d: &Desk, what: &str| {
        let r = d.app().stage();
        let n = &d.s.f.ui.tree.n;
        let row: Vec<_> = n.iter().filter(|e| e.on.click.is_some() && e.r.x >= r.x - 1.0 && e.r.x < r.right() && (r.bottom()..r.bottom() + 36.0).contains(&e.r.mid().y)).collect();
        assert!(row.len() >= 2 && row.iter().all(|e| e.r.right() <= r.right() + 0.5), "{what}: {:?} of {r:?}", row.iter().map(|e| e.r).collect::<Vec<_>>());
    };
    for size in ["960x600", "1100x700", "1280x760", "1600x940"] {
        d.go(&format!("size {size}; wait 50"));
        inside(&d, size);
        d.s.f.app.voice_speak();
        let _ = d.s.f.tick();
        d.s.f.view();
        inside(&d, &format!("{size}, speaking"));
        d.go("click Throw it away; wait 50");
        let m = d.app().stage().mid();
        d.go(&format!("drag {} {} 40 20; wait 50", m.x, m.y));
        assert!(d.says("Back to the video"), "{size}");
        inside(&d, &format!("{size}, own view"));
        d.go("click Back to the video; wait 50");
    }
}
