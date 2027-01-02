//! Runs the program without a window: clicks and keys from a line of text, pictures into files. It uses the same code
//! as the window, so this is how everything that shows is checked.
use crate::front::{Front, png};
use crate::work::Sel;
use app_draw::{Draw, Gpu, Power, Size};
use app_ui::el::{Kind, Mods};
use app_ui::geom::{Pt, Rect, pt};
use app_ui::ui::{Clipboard, Key};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Keeps what is copied to itself.
#[derive(Default)]
pub struct Pocket(Option<String>);
impl Clipboard for Pocket { fn get(&mut self) -> Option<String> { self.0.clone() } fn set(&mut self, t: String) { self.0 = Some(t); } }

pub struct Script {
    /// What was seen from beat to beat while it waited: the camera, and whether something wanted to move on.
    #[cfg(test)]
    pub beats: Vec<(Option<app_stage::cam::Cam>, bool)>,
    pub f: Front, /** The longest the window stood still while it waited for something, and how long it waited in all, in seconds. */ pub held: [f64; 2], /** Lines of a table about what runs, if somebody wants them. */ pub table: Option<Vec<String>>, draw: Option<Draw>, pub size: Size, scale: f64, power: Power, film: Option<std::process::Child>, lens: Option<crate::lens::Lens> }

/// "Ctrl Shift Z" as a key and what is held down with it.
pub fn key_of(s: &str) -> Option<(Key, Mods, String)> {
    let mut m = Mods::default();
    let mut r = s.trim();
    loop { if let Some(q) = r.strip_prefix("Ctrl ") { (m.ctrl, r) = (true, q); } else if let Some(q) = r.strip_prefix("Shift ") { (m.shift, r) = (true, q); } else if let Some(q) = r.strip_prefix("Alt ") { (m.alt, r) = (true, q); } else { break; } }
    let k = match r { "Enter" => Key::Enter, "Esc" => Key::Escape, "Tab" => Key::Tab, "Left" => Key::Left, "Right" => Key::Right, "Up" => Key::Up, "Down" => Key::Down, "Home" => Key::Home, "End" => Key::End, "Del" => Key::Delete, "Backspace" => Key::Backspace, "Space" => Key::Space, "PageUp" => Key::PageUp, "PageDown" => Key::PageDown, _ => Key::Char(r.chars().next()?.to_ascii_lowercase()) };
    let t = match k { Key::Char(c) => if m.shift { c.to_uppercase().collect() } else { c.to_string() }, Key::Space => " ".into(), _ => String::new() };
    Some((k, m, if m.ctrl { String::new() } else { t }))
}

/// So often a script looks at a product that runs, in its seconds.
const LOOK: f64 = 0.01;
impl Script {
    pub fn new(app: Front, size: Size, scale: f64, power: Power) -> Self { let mut s = Self { f: app, held: [0.0; 2], table: None, draw: None, size, scale, power, film: None, lens: None, #[cfg(test)] beats: vec![] }; s.f.app.pic_most = 24; s.f.app.unseen = true; s.f.resize(size, scale); s }

    /// Waits until everything that was begun is finished, and lets all movements run to their end.
    pub fn rest(&mut self) -> Result<(), String> { let from = Instant::now(); let r = self.waits(); self.held[1] += from.elapsed().as_secs_f64(); r }
    fn waits(&mut self) -> Result<(), String> {
        if self.film.is_some() { return self.settle(); }
        let from = Instant::now();
        let (mut still, mut swung, mut moves) = (0, 0, false);
        // what the clock went on while there was nothing to do but wait for work
        let mut idle = 0.0;
        while still < 3 {
            let was = self.f.now();
            // long, because a computer that is busy with other things can take its time
            if from.elapsed() > Duration::from_secs(600) {
                let (a, tool) = (&self.f.app, self.f.app.work().and_then(|w| w.tool.as_ref()).is_some());
                return Err(format!("it never comes to rest: builds {}, step {}, other work {}, picture {}, boards {}, guests {}, table {}, moves {moves}, a tool is open {tool}", a.worker.building(), a.worker.at(), a.worker.busy(), a.pic_busy(), a.reads_boards(), a.guests_busy(), a.table_wake().is_some()));
            }
            self.f.ahead += 40.0;
            let beat = Instant::now();
            moves = self.f.tick();
            self.held[0] = self.held[0].max(beat.elapsed().as_secs_f64());
            #[cfg(test)]
            self.beats.push((self.f.app.work().map(|w| w.scene.cam), moves && !self.f.app.worker.busy()));
            // what can move in a sketch goes to and fro for as long as it is pointed at
            // so does what swings by itself
            if moves && self.f.app.test().is_some_and(|p| p.swing) && !self.f.app.trial_busy() { swung += 1; moves = swung < 20; }
            if moves && self.f.app.session().is_some_and(|s| s.ways.shown().is_some()) { swung += 1; moves = swung < 20; }
            if self.f.app.worker.busy() || self.f.app.pic_busy() || self.f.app.paper_busy() || self.f.app.trial_busy() || self.f.app.make_busy() || self.f.app.cloth_busy() || self.f.app.inertia_busy() || self.f.app.print_busy() || self.f.app.mill_busy() || self.f.app.nest_busy() || self.f.app.differ_busy() || self.f.app.reads_boards() || self.f.app.guests_busy() || moves || self.f.app.table_busy() || self.f.app.table_wake().is_some() { still = 0; if let Some(o) = self.f.app.worker.wait(if moves { 0 } else { 20 }) { self.f.app.got(o); }
                // Slow work on a busy computer takes no message away: after a second the clock nearly stands. What waits for a time still gets there.
                if !moves && self.f.app.table_wake().is_none() { let gone = self.f.now() - was; idle += gone; if idle > 1000.0 { self.f.ahead -= (gone - 1.0).max(0.0); } }
            } else { still += 1; }
        }
        Ok(())
    }

    /// Where a thing with these words is, the smallest first. `n` picks one of several.
    pub fn place(&self, words: &str, n: usize) -> Option<Rect> { self.places(words, |_| true, n) }
    /// The same for a hand, which cannot reach what lies behind something else.
    pub fn reach(&self, words: &str, n: usize) -> Option<Rect> { self.places(words, |i| self.f.ui.in_front(i), n).or_else(|| self.place(words, n)) }
    fn places(&self, words: &str, well: impl Fn(usize) -> bool, n: usize) -> Option<Rect> {
        let t = &self.f.ui.tree;
        let mut l: Vec<Rect> = t.n.iter().enumerate().filter(|(i, e)| !e.r.meet(e.seen).is_empty() && e.s.alpha > 0.0 && well(*i)).map(|e| e.1).filter(|e| match &e.kind { Kind::Text(q) => [|s: &app_ui::el::Span| s.english.clone(), |s: &app_ui::el::Span| s.text.clone()].iter().any(|f| q.spans.iter().map(f).collect::<String>() == words), Kind::Icon { name, .. } => *name == words, Kind::Field(q) => q.text == words || q.hint == words, _ => false }).map(|e| e.r).collect();
        if n >= l.len() { return None; }
        Some(l.swap_remove(n))
    }
    /// The words that cannot be read whole: shortened with dots, or half behind an edge. In what can be scrolled the first and the last
    /// line may well be half hidden.
    pub fn cut(&self) -> Vec<String> {
        let low = self.size.h as f32 / self.scale as f32;
        self.f.ui.tree.n.iter().filter(|e| !e.r.meet(e.seen).is_empty()).filter_map(|e| {
            let Kind::Text(q) = &e.kind else { return None };
            let mut up = e.up;
            let mut more = false;
            while let Some(p) = self.f.ui.tree.n.get(up) { more |= p.s.scroll && p.inside > p.r.h + 0.5; up = p.up; }
            let over = e.seen.x - e.r.x > 1.0 || e.r.right() - e.seen.right() > 1.0 || !more && (e.seen.y - e.r.y > 1.0 || e.r.bottom() > low + 1.0 || e.r.bottom() - e.seen.bottom() > 1.0);
            (over || e.set.as_ref().is_some_and(|s| s.cut)).then(|| q.spans.iter().map(|s| s.text.as_str()).collect())
        }).collect()
    }
    /// Scrolls to words that are there but out of sight, as somebody does who looks for them.
    fn bring(&mut self, w: &[&str]) {
        let s = w.join(" ");
        if self.reach(&s, 0).is_some() { return; }
        let t = &self.f.ui.tree;
        let Some(i) = (0..t.n.len()).find(|i| t.n[*i].s.alpha > 0.0 && matches!(&t.n[*i].kind, Kind::Text(q) if q.spans.iter().map(|s| s.text.as_str()).collect::<String>() == s)) else { return };
        self.f.ui.reveal_at(i);
        self.f.view();
    }
    pub fn spot(&self, w: &[&str]) -> Result<Pt, String> {
        if let [x, y, ..] = w && let (Ok(x), Ok(y)) = (x.parse(), y.parse()) { return Ok(pt(x, y)); }
        let s = w.join(" ");
        // "@30,20" is a place of the drawing, "@30,20,5" one of the part, both in mm
        if let Some(v) = s.strip_prefix('@') {
            let v = v.split(',').map(|x| x.trim().parse::<f64>().map_err(|_| format!("no place \"{s}\""))).collect::<Result<Vec<_>, _>>()?;
            return match v[..] {
                [x, y] => self.f.app.flat().map(|f| f.px(app_doc::app_sketch::Point2::new(x, y))).ok_or_else(|| "no sketch is open".into()),
                [x, y, z] => self.f.app.work().map(|w| w.seen_at(kern_math::Vec3::new(x, y, z))).ok_or_else(|| "no part is open".into()),
                _ => Err(format!("\"{s}\" wants two or three numbers")),
            };
        }
        let (words, n) = s.rsplit_once('#').and_then(|(a, b)| Some((a, b.parse().ok()?))).unwrap_or((&s, 0));
        self.reach(words.trim(), n).map(|r| r.mid()).ok_or_else(|| format!("nothing says \"{s}\""))
    }
    fn click(&mut self, p: Pt, button: u8, twice: bool) { self.f.moved(p); let _ = self.f.tick(); let was = self.f.ui.twice; for i in 0..1 + twice as u32 { self.f.ui.twice = std::time::Duration::from_secs(60) * i; self.f.down(button); self.f.release(button); let _ = self.f.tick(); } self.f.ui.twice = was; }

    /// Everything that was begun is finished, and no time goes by for it.
    fn settle(&mut self) -> Result<(), String> {
        let mut still = 0;
        while still < 3 {
            self.f.tick();
            let a = &self.f.app;
            if a.worker.busy() || a.pic_busy() || a.paper_busy() || a.trial_busy() || a.print_busy() || a.reads_boards() || a.guests_busy() { still = 0; if let Some(o) = self.f.app.worker.wait(20) { self.f.app.got(o); } } else { still += 1; }
        }
        Ok(())
    }
    /// One picture of the film, and a thirtieth of a second later.
    fn frame(&mut self) -> Result<(), String> {
        use std::io::Write;
        // while something moves by itself, the search for parts that meet waits until it stands
        if self.f.app.asm().is_some_and(|a| a.play.is_some()) { self.f.tick(); } else { self.settle()?; }
        // what runs goes on by the clock of the film, however long a picture takes
        if self.f.app.asm().is_some_and(crate::asm::Asm::runs) { self.run_on(1.0 / 30.0)?; }
        while self.f.waits() { self.settle()?; }
        let size = self.size;
        let d = card(&mut self.draw, self.power)?;
        let mut px = self.f.picture(d, size)?;
        if let Some(l) = &self.lens { px = l.take(&px, size.w as usize, size.h as usize, self.scale, self.f.now(), self.f.app.pointer); }
        self.film.as_mut().and_then(|f| f.stdin.as_mut()).ok_or("nothing is filmed")?.write_all(&px).map_err(|e| e.to_string())?;
        self.f.frozen = self.f.frozen.map(|t| t + 1000.0 / 30.0);
        self.f.tick();
        Ok(())
    }
    /// Pictures for so long; `f` gets how far it is, 0 to 1, gently.
    fn film(&mut self, ms: f64, soft: bool, mut f: impl FnMut(&mut Self, f64)) -> Result<(), String> {
        let n = (ms * 0.03).round().max(1.0) as usize;
        for i in 1..=n { let k = i as f64 / n as f64; let k = if soft { k * k * (3.0 - 2.0 * k) } else { k }; f(self, k); self.frame()?; }
        Ok(())
    }

    /// One command.
    pub fn run(&mut self, line: &str) -> Result<(), String> {
        let mut w: Vec<&str> = line.split_whitespace().collect();
        if w.is_empty() { return Ok(()); }
        let what = w.remove(0);
        let mut m = Mods::default();
        while let Some(l) = w.last() { match *l { "+shift" => m.shift = true, "+ctrl" => m.ctrl = true, "+alt" => m.alt = true, _ => break } w.pop(); }
        self.f.mods(m);
        match what {
            "click" => { self.bring(&w); let p = self.spot(&w)?; self.click(p, 0, false); }
            "double" => { self.bring(&w); let p = self.spot(&w)?; self.click(p, 0, true); }
            "right" => { self.bring(&w); let p = self.spot(&w)?; self.click(p, 2, false); }
            "move" => { self.bring(&w); let p = self.spot(&w)?; self.f.moved(p); }
            "down" => self.f.down(0), "up" => self.f.release(0),
            "drag" | "pull" | "turn" => {
                let v: Vec<f32> = w.iter().filter_map(|x| x.parse().ok()).collect();
                let [x, y, dx, dy] = v[..] else { return Err("drag wants x y and how far".into()) };
                let b = if what == "turn" { 1 } else { 0 };
                self.f.moved(pt(x, y));
                self.f.down(b);
                for i in 1..=12 { self.f.moved(pt(x + dx * i as f32 / 12.0, y + dy * i as f32 / 12.0)); self.f.ahead += 16.0; let _ = self.f.tick(); }
                // "pull" keeps holding on
                if what != "pull" { self.f.release(b); }
            }
            "wheel" => self.f.wheel(w.first().and_then(|x| x.parse().ok()).ok_or("wheel wants a number")?),
            // two fingers on a trackpad: how far they go, or how far they spread. And a finger on the glass: its number, down, move or up, and where
            "fingers" => { let v: Vec<f64> = w.iter().filter_map(|x| x.parse().ok()).collect(); let [x, y] = v[..] else { return Err("fingers wants how far they go, right and down".into()) }; self.f.fingers(x, y); }
            "spread" => self.f.spread(w.first().and_then(|x| x.parse().ok()).ok_or("spread wants how many times larger")?),
            "finger" => { let (id, how) = (w.first().and_then(|x| x.parse().ok()).ok_or("finger wants a number, down, move or up, and a place")?, w.get(1).copied().unwrap_or("")); let t = match how { "down" => crate::fingers::Tip::Down, "move" => crate::fingers::Tip::Move, "up" => crate::fingers::Tip::Up, _ => return Err("a finger goes down, move or up".into()) }; let p = self.spot(&w[2..])?; self.f.touch(id, t, p); }
            // the cap of a 3D mouse, held for some time: pushed right, up, nearer, and turned about these three, each from -1 to 1. And one of its buttons
            "cap" => { let v: Vec<f64> = w.iter().filter_map(|x| x.parse().ok()).collect(); let [a, b, c, d, e, f, ms] = v[..] else { return Err("cap wants six numbers from -1 to 1 and ms".into()) }; self.f.app.puck_says(app_puck::Event::Motion(app_puck::Axes([a, b, c, d, e, f]))); for _ in 0..(ms / 16.0).ceil() as u32 { self.f.ahead += 16.0; self.f.tick(); } self.f.app.puck_says(app_puck::Event::Motion(Default::default())); self.f.tick(); }
            "button" => { let n = w.first().and_then(|x| x.parse().ok()).ok_or("button wants a number")?; for pressed in [true, false] { self.f.app.puck_says(app_puck::Event::Button { number: n, pressed }); } self.f.tick(); }
            "plug" => { let m = match w.first() { Some(&"pro") => ("SpaceMouse Pro", app_puck::Layout::Pro), Some(&"out") => { self.f.app.puck_says(app_puck::Event::Gone); return Ok(()); } _ => ("SpaceNavigator", app_puck::Layout::TwoButton) }; self.f.app.puck_says(app_puck::Event::Here(m.0.into(), m.1)); }
            // these go the way of the window, past the fields
            "key" if self.f.reach(&w.join(" ")) => {}
            "key" if matches!(w.last(), Some(&("F1" | "F2" | "F6"))) => self.f.plain(&w.join(" ")),
            "key" => { let (k, m, t) = key_of(&w.join(" ")).ok_or("no such key")?; self.f.mods(m); self.f.key(Some(k), Some(&t).filter(|t| !t.is_empty()).map(|t| t.as_str())); self.f.mods(Mods::default()); }
            "type" => { let t = line.trim_start().strip_prefix("type").unwrap_or("").trim(); for c in t.chars() { let mut b = [0; 4]; let k = if c == ' ' { Key::Space } else { Key::Char(c.to_ascii_lowercase()) }; self.f.key(Some(k), Some(c.encode_utf8(&mut b))); let _ = self.f.tick(); } }
            "wait" => { self.f.ahead += w.first().and_then(|x| x.parse().ok()).unwrap_or(500.0); }
            "step" | "face" | "body" => { let n = w.join(" "); let s = self.f.app.work().and_then(|q| q.part.steps.iter().find(|s| s.name == n).map(|s| s.id)).ok_or_else(|| format!("no step {n}"))?; self.f.app.pick(Sel::Step(s), false); }
            "clipboard" => { let f = w.join(" "); self.f.ui.copy(std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?); }
            "copy" => { self.rest()?; let [a, b] = w[..] else { return Err("copy wants two files".into()) }; std::fs::copy(a, b).map_err(|e| format!("{b}: {e}"))?; }
            "tool" => { let id = w.join(" "); let t = crate::table::TOOLS.iter().find(|t| t.id == id).ok_or_else(|| format!("no tool {id}"))?; self.f.app.start(t.id); self.f.app.dirty = true; }
            // a line of PartScript, which becomes steps
            "code" => { self.rest()?; self.f.app.run_line(&w.join(" ")); self.rest()?; self.f.app.focus = None; if let Some(crate::script::Answer::Bad(e)) = self.f.app.work().and_then(|w| w.code.told.last()).map(|t| &t.is) { return Err(e.clone().into()); } }
            "write" => { self.rest()?; self.f.app.write_export(PathBuf::from(w.join(" "))); }
            "photo" => { self.rest()?; self.f.app.pic_write(PathBuf::from(w.join(" "))); }
            "paper" => { self.rest()?; self.f.app.paper_write(PathBuf::from(w.join(" "))); }
            "fine" => self.f.app.pic_most = w.first().and_then(|x| x.parse().ok()).ok_or("fine wants a number")?,
            "open" => { self.rest()?; let p = PathBuf::from(w.join(" ")); self.f.app.open_path(std::path::absolute(&p).unwrap_or(p)); }
            "opens" => { self.rest()?; self.opens(PathBuf::from(w.join(" ")), None)?; }
            // a picture every second while it is being opened: along FOLDER FILE
            "along" => { self.rest()?; let Some((to, p)) = w.split_first() else { return Err("along wants a folder and a file".into()) }; self.opens(PathBuf::from(p.join(" ")), Some(std::path::Path::new(to)))?; }
            "board" => { self.rest()?; self.f.app.bring_board_to(PathBuf::from(w.join(" ")), true); }
            "sample" => self.f.app.open_sample(),
            "home" => self.f.app.go(None),
            "first" => self.f.app.begin(),
            "dark" => { self.f.app.set.shade = crate::set::Shade::Dark; self.f.app.shade(); }
            "light" => { self.f.app.set.shade = crate::set::Shade::Light; self.f.app.shade(); }
            "size" => { let s = size_of(w.first().unwrap_or(&"")).ok_or("size wants 1600x940")?; self.size = s; self.f.resize(s, self.scale); }
            "rec" => {
                self.rest()?;
                let to = w.join(" ");
                let c = std::process::Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-r", "30", "-s", &self.lens.as_ref().map_or(format!("{}x{}", self.size.w, self.size.h), |l| format!("{}x{}", l.out.0, l.out.1)), "-i", "-", "-vf", "scale=out_color_matrix=bt709:out_range=tv", "-c:v", "libx264", "-preset", "medium", "-crf", "11", "-pix_fmt", "yuv420p", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart", &to]).stdin(std::process::Stdio::piped()).spawn().map_err(|e| e.to_string())?;
                self.f.frozen = Some(self.f.now());
                self.film = Some(c);
            }
            "stop" => { let mut c = self.film.take().ok_or("nothing is filmed")?; drop(c.stdin.take()); c.wait().map_err(|e| e.to_string())?; let t = self.f.now(); self.f.frozen = None; self.f.ahead += t - self.f.now(); }
            "hold" => { let ms = w.first().and_then(|x| x.parse().ok()).ok_or("hold wants ms")?; self.film(ms, false, |_, _| {})?; }
            "joint" => { let [n, by, ms] = w[..] else { return Err("joint wants a name, how far and ms".into()) }; let (by, ms): (f64, f64) = (by.parse().map_err(|_| "by")?, ms.parse().map_err(|_| "ms")?); self.f.app.film_joint(n, by, ms / 1e3)?; self.film(ms, false, |_, _| {})?; }
            "layers" => { let v: Vec<f64> = w.iter().filter_map(|x| x.parse().ok()).collect(); let [a, b, ms] = v[..] else { return Err("layers wants from, to, ms".into()) }; let n = self.f.app.prints().map_or(0, |p| p.layers()) as f64; self.film(ms, true, |s, k| { let at = (a + (b - a) * k) * (n - 1.0); s.f.app.print_go(at, 1.0); })?; }
            // holds on to a place and takes it along: x y dx dy ms, or @from @to ms
            "glide" => {
                let (p, q, ms) = if w.first().is_some_and(|a| a.starts_with('@')) {
                    let [a, b, ms] = w[..] else { return Err("glide wants @from @to ms".into()) };
                    (self.spot(&[a])?, self.spot(&[b])?, ms.parse().map_err(|_| "ms")?)
                } else {
                    let v: Vec<f32> = w.iter().filter_map(|x| x.parse().ok()).collect();
                    let [x, y, dx, dy, ms] = v[..] else { return Err("glide wants x y, how far, ms".into()) };
                    (pt(x, y), pt(x + dx, y + dy), f64::from(ms))
                };
                self.f.moved(p); self.f.down(0); if let Some(l) = &mut self.lens { l.held = true; }
                self.film(ms, true, |s, k| s.f.moved(pt(p.x + (q.x - p.x) * k as f32, p.y + (q.y - p.y) * k as f32)))?;
                self.f.release(0); if let Some(l) = &mut self.lens { l.held = false; }
            }
            // the pointer goes there, seen by what lights up
            "slip" => { let v: Vec<f32> = w.iter().filter_map(|x| x.parse().ok()).collect(); let [x, y, ms] = v[..] else { return Err("slip wants x y ms".into()) }; let p = self.f.app.pointer; self.film(f64::from(ms), true, |s, k| s.f.moved(pt(p.x + (x - p.x) * k as f32, p.y + (y - p.y) * k as f32)))?; }
            // the film is this large, with a pointer and a camera
            "lens" => { let s = size_of(w.first().unwrap_or(&"")).ok_or("lens wants 1440x900")?; self.lens = Some(crate::lens::Lens::new((s.w as usize, s.h as usize), f64::from(self.size.w) / self.scale, f64::from(self.size.h) / self.scale)); }
            // the camera begins to go there while the rest goes on: x y nearer ms
            "eye" => { let Some((at, [near, ms])) = w.split_at_checked(w.len().saturating_sub(2)) else { return Err("eye wants a place, nearer, ms".into()) }; let p = self.spot(at)?; let (x, y) = (f64::from(p.x), f64::from(p.y)); let (near, ms): (f64, f64) = (near.parse().map_err(|_| "nearer")?, ms.parse().map_err(|_| "ms")?); let now = self.f.now(); self.lens.as_mut().ok_or("no lens")?.look(crate::lens::Eye { x, y, near }, now, ms); }
            // the hand goes there, and with "tap" it clicks
            "go" | "tap" => {
                let to = self.spot(&w)?;
                let p = self.f.app.pointer;
                let ms = (260.0 + f64::from((to.x - p.x).hypot(to.y - p.y)) * 0.95).min(900.0);
                let bow = ((to.x - p.x) * 0.06, (to.y - p.y) * 0.06);
                self.film(ms, true, |s, k| { let b = (k * (1.0 - k) * 4.0) as f32; let k = k as f32; s.f.moved(pt(p.x + (to.x - p.x) * k - bow.1 * b, p.y + (to.y - p.y) * k + bow.0 * b)); })?;
                if what == "tap" {
                    self.film(130.0, false, |_, _| {})?;
                    let now = self.f.now();
                    if let Some(l) = &mut self.lens { l.clicks.push((to, now)); }
                    self.film(70.0, false, |_, _| {})?;
                    self.click(to, 0, false);
                    self.film(160.0, false, |_, _| {})?;
                }
            }
            // letters at the speed of a hand
            "write_in" => { for c in w.join(" ").chars() { let mut b = [0; 4]; self.f.key(Some(if c == ' ' { Key::Space } else { Key::Char(c.to_ascii_lowercase()) }), Some(c.encode_utf8(&mut b))); self.film(90.0, false, |_, _| {})?; } }
            "words" => { self.rest()?; for e in &self.f.ui.tree.n { if let Kind::Text(q) = &e.kind && !e.r.meet(e.seen).is_empty() { println!("{:5.0} {:5.0} {:5.0} {:4.0}  {}", e.r.x, e.r.y, e.r.w, e.r.h, q.spans.iter().map(|s| s.text.as_str()).collect::<String>()); } } }
            "cut" => { self.rest()?; for w in self.cut() { println!("cut off: {w}"); } }
            "flat" => { self.rest()?; if self.f.app.laid().is_none() { self.f.app.open_flat(None); self.rest()?; } if let Some(p) = Some(w.join(" ")).filter(|p| !p.is_empty()) { self.f.app.flat_write(PathBuf::from(p)); } println!("{}", crate::metal::report(&self.f.app)?); }
            // with an earlier version, or with a file
            "differ" => { self.rest()?; if self.f.app.differs().is_none() { self.f.app.open_differ(); } self.rest()?; if let Some(p) = Some(w.join(" ")).filter(|p| !p.is_empty()) { self.f.app.differ_with(crate::differ::page::Other::File(PathBuf::from(p))); self.rest()?; } }
            // "mould" tells of the moulds in the part, or makes one; "mould folder" writes every piece
            "mould" => { self.rest()?; if self.f.app.work().ok_or("no part is open")?.moulds().next().is_none() { self.f.app.start_mould(Default::default()); self.rest()?; } print!("{}", crate::moulds::report(self.f.app.work().ok_or("no part is open")?, w.first().map(|_| PathBuf::from(w.join(" "))).as_deref())?); }
            "nest" => { self.rest()?; if self.f.app.nests().is_none() { self.f.app.open_nest(); } self.rest()?; let to = Some(w.join(" ")).filter(|p| !p.is_empty()).map(PathBuf::from); print!("{}", crate::nest::report(&self.f.app, to.as_deref())?); }
            "print" => { self.rest()?; if self.f.app.prints().is_none() { self.f.app.open_print(); self.rest()?; } if let Some(p) = Some(w.join(" ")).filter(|p| !p.is_empty()) { let p = PathBuf::from(p); let steps = p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("3mf")); crate::print::report(&self.f.app)?; let make = self.f.app.print_bytes(steps).ok_or("nothing is sliced")?; app_doc::file::replace(&p, &make()).map_err(|e| format!("{}: {}", p.display(), e.english()))?; } }
            // every file beside this one, the setup sheet too
            "mill" => { self.rest()?; if self.f.app.mills().is_none() { self.f.app.open_mill(); self.rest()?; } if let Some(p) = Some(w.join(" ")).filter(|p| !p.is_empty()) { crate::mill::report(&self.f.app)?; let l = self.f.app.mill_files(&PathBuf::from(p)); if l.is_empty() { return Err("there is nothing to mill".into()); } for (p, t) in l { app_doc::file::replace(&p, t.as_bytes()).map_err(|e| format!("{}: {}", p.display(), e.english()))?; println!("{}", p.display()); } } }
            "machine" => { self.rest()?; let id = w.join(" "); let m = app_mill::machines().find(|m| m.id == id).ok_or_else(|| format!("no machine {id}. There are: {}", app_mill::machines().map(|m| m.id).collect::<Vec<_>>().join(", ")))?; self.f.app.mill_put(|q| q.machine = m.id.into()); }
            "stuff" => { self.rest()?; let id = w.join(" "); let m = app_mill::STUFFS.iter().find(|m| m.id == id).ok_or_else(|| format!("no material {id}. There are: {}", app_mill::STUFFS.map(|m| m.id).join(", ")))?; self.f.app.mill_put(|q| q.stuff = m.id.into()); }
            "milled" => { self.rest()?; println!("{}", crate::mill::report(&self.f.app)?); }
            "printer" => { self.rest()?; let id = w.join(" "); let p = app_print::PRINTERS.iter().find(|p| p.id == id).ok_or_else(|| format!("no printer {id}. There are: {}", app_print::PRINTERS.map(|p| p.id).join(", ")))?; self.f.app.print_put(|q| q.printer = p.id.into()); }
            "filament" => { self.rest()?; let id = w.join(" "); let p = app_print::FILAMENTS.iter().find(|p| p.id == id).ok_or_else(|| format!("no filament {id}. There are: {}", app_print::FILAMENTS.map(|p| p.id).join(", ")))?; self.f.app.print_put(|q| q.filament = p.id.into()); }
            "cuts" => { self.rest()?; if let Some(p) = Some(w.join(" ")).filter(|p| !p.is_empty()) { self.f.app.write_cuts(&PathBuf::from(&p)).map_err(|e| format!("{p}: {}", e.english()))?; } println!("{}", crate::bars::report(&self.f.app)?); }
            "printed" => { self.rest()?; println!("{}", crate::print::report(&self.f.app)?); }
            // the product runs: "run 2.5" for so many seconds of its own time, "press SW1", "ran" tells how it is
            "run" => { self.rest()?; self.run_on(w.first().map_or(Ok(1.0), |x| x.parse()).map_err(|_| "run wants seconds")?)?; }
            "press" => { let id = w.join(" "); if !self.f.app.asm().is_some_and(crate::asm::Asm::runs) { self.run_on(0.0)?; } self.f.app.run_tell(app_board::runner::Order::Tap(id)); }
            "ran" => println!("{}", self.f.app.run_told().ok_or("nothing runs")?),
            "stands" => { self.rest()?; println!("{}", self.f.app.trial_report()?); }
            "cloth" => { self.rest()?; if self.f.app.cloths().is_none() { self.f.app.open_cloth(); } self.rest()?; let to = Some(w.join(" ")).filter(|p| !p.is_empty()).map(PathBuf::from); print!("{}", crate::cloth::report(&self.f.app, to.as_deref())?); }
            "makes" => { self.rest()?; println!("{}", crate::make::report(&self.f.app)?); }
            // looks for lighter shapes with what the part is asked, and takes the lightest: "lighter" or "lighter 3" for three times over
            "lighter" => {
                self.rest()?;
                if let Some(v) = w.first() { let v = v.parse().map_err(|_| "lighter wants a number")?; self.f.app.alter(|p| p.trial.want = v); }
                let open = self.f.app.test().is_some();
                self.f.app.open_lighter();
                self.f.app.light_begin();
                // on a slow computer it may take longer than anything else does
                while let Err(e) = self.rest() { if self.f.app.light().is_none_or(|l| l.going().is_none()) { return Err(e); } }
                let now = self.f.app.light().and_then(|l| l.at(&self.f.app.work()?.part));
                println!("{}", crate::lighter::report(self.f.app.test().ok_or("no part is open")?, now));
                if !open { self.f.app.close_trial(); }
            }
            "save" => { self.rest()?; self.f.app.save_to(PathBuf::from(w.join(" "))); }
            "say" => println!("{}", self.f.app.say.as_ref().map_or("nothing is said", |s| s.text.english())),
            "portrait" => { self.rest()?; let d = card(&mut self.draw, self.power)?; self.f.portrait(d); }
            "shot" => { self.rest()?; self.shot(&PathBuf::from(w.join(" ")))?; }
            "time" => { self.rest()?; self.times()?; }
            _ => return Err(format!("no command \"{what}\"")),
        }
        self.f.mods(Mods::default());
        self.rest()?;
        let mut again = false;
        for q in self.f.wants() {
            match q {
                crate::app::Want::Picture(p) => { let d = card(&mut self.draw, self.power)?; let (s, px) = self.f.stage_picture(d)?; std::fs::write(&p, png(&px, s.w, s.h).ok_or("no picture")?).map_err(|e| e.to_string())?; self.f.app.exported(&p, Ok(())); }
                crate::app::Want::Snap(p) => { let r = self.shot(&p); self.f.app.snapped(&p, r.map_err(ecad_say::Said::from)); }
                crate::app::Want::Again => again = true,
                _ => {}
            }
        }
        if again { self.f.resize(self.size, self.scale); self.f.app.dirty = true; self.rest()?; }
        Ok(())
    }
    /// Lets the product go on for so many seconds of its own time, and starts it if it stands.
    pub fn run_on(&mut self, seconds: f64) -> Result<(), String> {
        if !self.f.app.asm().is_some_and(crate::asm::Asm::runs) {
            if self.f.app.asm().is_none_or(|a| a.run.is_none()) { self.f.app.open_run(); self.rest()?; }
            self.f.app.run_start();
        }
        // not by the clock on the wall: the same script gives the same every time
        self.f.app.run_tell(app_board::runner::Order::Pause(true));
        let from = Instant::now();
        let (mut till, mut next) = (None, 0.0);
        loop {
            let Some((t, seen)) = self.f.app.run_time() else { return Err(self.f.app.run_why().into()) };
            let end = *till.get_or_insert(if seen { t } else { 0.0 } + seconds);
            if seen && t >= end - 1e-9 { return Ok(()); }
            if seen && t >= next - 1e-9 { next = (t + LOOK).min(end); self.f.app.run_tell(app_board::runner::Order::Step(next - t)); }
            if from.elapsed() > Duration::from_secs(600) { return Err(format!("it takes too long: {t:.2} s in ten minutes")); }
            if let Some(o) = self.f.app.worker.wait(4) { self.f.app.got(o); }
            self.f.ahead += 4.0;
            let _ = self.f.tick();
            if let Some(t) = &mut self.table && let Some((head, l)) = self.f.app.run_row() { if t.is_empty() { t.push(head); } if t.last() != Some(&l) { t.push(l); } }
        }
    }
    /// The stage alone, from a place of one's own.
    #[cfg(test)]
    pub fn stage_for(&mut self, w: u32, h: u32, from: impl FnOnce(&crate::work::Work) -> app_stage::Cam) -> Result<Vec<u8>, String> {
        let d = card(&mut self.draw, self.power)?;
        let q = self.f.app.work_mut().ok_or("nothing is open")?;
        q.scene.cam = from(q);
        q.scene.scale = 1.0;
        Ok(crate::front::flat(&mut self.f.ui.studio, d, &q.scene, Size { w, h })?)
    }
    pub fn shot(&mut self, to: &std::path::Path) -> Result<(), String> {
        let size = self.size;
        let name = crate::window::card_name(card(&mut self.draw, self.power)?);
        if self.f.app.card != name { self.f.app.card = name; self.f.app.dirty = true; self.rest()?; }
        while self.f.waits() { self.rest()?; }
        let d = card(&mut self.draw, self.power)?;
        let px = self.f.picture(d, size)?;
        std::fs::write(to, png(&px, size.w, size.h).ok_or("no picture")?).map_err(|e| format!("{}: {e}", to.display()))
    }
    /// How long a frame takes: the view, its quads, and with the 3D picture made anew.
    /// Opens a file and says when there is something to see, when all of it is done, and how long the window stood still at most.
    fn opens(&mut self, p: PathBuf, along: Option<&std::path::Path>) -> Result<(), String> {
        let (from, had) = (Instant::now(), self.f.app.works.len());
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
        let (mut part, mut first, mut shape, mut worst, mut still) = (None, None, None, (0.0, 0.0), 0);
        let mut pictures = 0;
        self.f.app.open_path(std::path::absolute(&p).unwrap_or(p));
        worst = if ms(from) > worst.0 { (ms(from), 0.0) } else { worst };
        while still < 3 {
            if from.elapsed() > Duration::from_secs(600) { return Err("it is never done".into()); }
            let (got, t) = (self.f.app.worker.wait(5), Instant::now());
            if let Some(o) = got { self.f.app.got(o); }
            self.f.ahead += 5.0;
            let moves = self.f.tick();
            self.f.view();
            if ms(t) > worst.0 { worst = (ms(t), ms(from)); }
            if self.f.app.works.len() > had && let Some(w) = self.f.app.work() {
                let seen = if let Some(a) = &w.asm { !a.pieces.is_empty() } else { !w.shown.is_empty() };
                if part.is_none() && (seen || w.early.as_ref().is_some_and(|e| !e.items.is_empty())) { part = Some(ms(from)); }
                if seen && first.is_none() { first = Some(ms(from)); }
                if seen && !self.f.app.worker.building() && shape.is_none() { shape = Some(ms(from)); }
            }
            if let Some(to) = along && ms(from) > 1e3 * f64::from(pictures + 1) {
                let (size, d) = (self.size, card(&mut self.draw, self.power)?);
                let px = self.f.picture(d, size)?;
                std::fs::write(to.join(format!("{pictures:02}.png")), png(&px, size.w, size.h).ok_or("no picture")?).map_err(|e| format!("{}: {e}", to.display()))?;
                pictures += 1;
            }
            if self.f.app.worker.works() || self.f.app.coming.is_some() || moves { still = 0; } else { still += 1; }
        }
        let done = ms(from);
        let say = |t: Option<f64>| t.map_or("never".into(), |t| format!("{:.1} s", t / 1e3));
        println!("first part {}, all shapes {}, fine {}, all done {:.1} s (with every step, where a file has them); the window stood still for {:.0} ms at most, {:.1} s after the start", say(part), say(first), say(shape), done / 1e3, worst.0, worst.1 / 1e3);
        Ok(())
    }

    fn times(&mut self) -> Result<(), String> {
        let size = self.size;
        let d = card(&mut self.draw, self.power)?;
        let mid = |mut v: Vec<f64>| { v.sort_by(f64::total_cmp); v[v.len() / 2] };
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
        self.f.picture(d, size)?;
        let view = mid((0..60).map(|_| { let t = Instant::now(); self.f.view(); ms(t) }).collect());
        let flat = mid((0..30).map(|_| { let t = Instant::now(); let _ = self.f.picture(d, size); ms(t) }).collect());
        let full = mid((0..30).map(|_| { if let Some(w) = self.f.app.work_mut() { w.moved = true; } let t = Instant::now(); let _ = self.f.picture(d, size); ms(t) }).collect());
        println!("on {}: view {view:.2} ms, frame with reading back {flat:.2} ms, with the 3D picture {full:.2} ms", d.gpu.card.name);
        Ok(())
    }
}
fn card(d: &mut Option<Draw>, p: Power) -> Result<&mut Draw, String> {
    if d.is_none() { *d = Some(Draw::new(Gpu::alone(p)?, wgpu::TextureFormat::Rgba8Unorm)); }
    d.as_mut().ok_or_else(|| "no graphics card".into())
}
pub fn size_of(s: &str) -> Option<Size> { let (w, h) = s.split_once('x')?; Some(Size { w: w.parse().ok()?, h: h.parse().ok()? }) }

/// Everything in one go, for the command line.
pub fn play(app: Front, size: Size, scale: f64, power: Power, script: &str) -> Result<(), String> {
    let mut s = Script::new(app, size, scale, power);
    s.rest()?;
    for l in script.split([';', '\n']) { s.run(l.trim()).map_err(|e| format!("{}: {e}", l.trim()))?; }
    s.f.app.save_all();
    Ok(())
}

