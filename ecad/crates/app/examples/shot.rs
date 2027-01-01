//! Runs the app without a window and saves what it shows.
//!
//! `shot BOARD WIDTH HEIGHT SCALE STEP...` where a step is one of
//! `at X Y`, `press`, `release`, `click`, `right`, `job N`, `middle`, `wheel N`, `key NAME`, `do COMMAND`, `type TEXT`, `new FOLDER/NAME`, `drop FILE`,
//! `ctrl`, `shift`, `alt`, `up`, `wait SECONDS`, `sleep SECONDS` for work in the background, `models` until all 3D models
//! are read, `router` until the router is done, `whole` until the whole board is made, `power` until the simulation is, `plots` until those of the circuit are, `broken` until each part was broken, `misuse` until all was done wrong at the plugs, `exact` until it is known how exactly it measures, `case` until the board was looked at in its case, `shocks` until the sparks are, `cycling` until the board was switched on and off, `conducted` until the noise on the cable is, `layouts` until those to choose from are known, `layout N` to take one, `live` until the board runs, `measured` until a measurement lies over the simulation, `save FILE`, `time`, and `took` for the step before
//! it. `button NAME` clicks one by its name. `ai TOOL JSON` calls a tool as an AI program does, through the real
//! command `ecad serve` in `ECAD_COMMAND`, and `heard` waits for the answer. `strip X Y WIDTH HEIGHT N SECONDS` takes N pictures of a place while something moves, and `sheet FILE` saves
//! all strips below each other. `film FILE X Y WIDTH HEIGHT` records a place from here on until `cut`, 30 pictures for each second of the app, with the
//! pointer in them; it needs `ffmpeg`. `fast N` makes what follows N times faster. `glide X Y SECONDS` and `glide-to NAME SECONDS` lead the pointer there as a hand would, and `drag X Y SECONDS` with the button
//! held. Places are in points.

use ecad_app::app::{App, Command, Request};
use ecad_app::gpu::Stage;
use ecad_app::input::{Button, Event, Key, Mods};
use std::sync::Arc;
use std::time::Instant;

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

struct Run {
    app: App,
    stage: Stage,
    texture: wgpu::Texture,
    size: [u32; 2],
    now: f64,
    /// Milliseconds that the last event took.
    took: f64,
    /// Strips of pictures: rows of pixels, all equally long.
    strips: Vec<Vec<u8>>,
    ai: Option<Ai>,
    film: Option<Film>,
    scale: f64,
    /// Where the pointer is, in points.
    hand: [f64; 2],
    /// When its button went down last.
    pressed: f64,
}

/// A place that is recorded, in pixels.
struct Film {
    program: std::process::Child,
    place: [usize; 4],
    /// When the next picture is due.
    next: f64,
    /// How many times faster than the app it runs.
    pace: f64,
}

/// An AI program, which is another one that runs.
struct Ai {
    program: std::process::Child,
    answers: std::sync::mpsc::Receiver<String>,
}

fn main() -> Outcome<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [board, width, height, scale, steps @ ..] = args.as_slice() else {
        return Err("usage: shot BOARD WIDTH HEIGHT SCALE STEP...".into());
    };
    let (size, scale) = ([width.parse()?, height.parse()?], scale.parse::<f64>()?);
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(ecad_render::open(&adapter))?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let stage = Stage::new(device, queue, texture.format());
    let mut app = App::new(size, scale, Arc::new(|| {}));
    app.depth.folder = std::env::var_os("ECAD_MODELS").map(Into::into);
    // Where courses put their projects.
    app.home = std::env::var_os("ECAD_HOME").map(Into::into);
    app.recent = ecad_app::recent::load();
    app.store = ecad_earlier::Store::here();
    // As in the file of the preferences, such as `colors light`.
    if let Ok(text) = std::env::var("ECAD_PREFS") {
        app.set_prefs(ecad_app::prefs::Prefs::read(&text));
    }
    if let Some(folder) = std::env::var_os("ECAD_UNSAVED") {
        app.rescue = Some(ecad_app::rescue::Rescue::new(folder.as_ref())?);
    }
    // An installed version in a folder, to look at new versions: see the note 'renewing'.
    if let Some(home) = std::env::var_os("ECAD_RENEW_HOME") {
        let place = ecad_renew::Place {
            home: home.into(),
            program: "ecad-app",
            parts: &["ecad-app"],
            now: ecad_renew::Version::parse(env!("CARGO_PKG_VERSION")).ok_or("no version")?,
            way: ecad_renew::Way::Folder,
        };
        let source = ecad_renew::FALKONDA;
        app.renewal = Some(ecad_renew::Renewal::new(source, place, true, Arc::new(|| {})));
    }
    if let Some(folder) = std::env::var_os("ECAD_EARLIER") {
        app.store = Some(ecad_earlier::Store::at(folder));
    }
    // Its doors are listed in `XDG_STATE_HOME`.
    if let Some(command) = std::env::var_os("ECAD_COMMAND") {
        app.aide.folder = ecad_link::folder();
        app.aide.home = std::env::var_os("ECAD_HOME").map(Into::into);
        app.aide.server = vec![command.to_string_lossy().into_owned(), "serve".to_owned()];
    }
    // Scripts that are kept in a file.
    if let Some(file) = std::env::var_os("ECAD_SCRIPTS") {
        app.scripts.load(file.into());
    }
    let mut run = Run { app, stage, texture, size, now: 0.0, took: 0.0, strips: Vec::new(), ai: None, film: None, scale, hand: [0.0; 2], pressed: -9.0 };
    if board != "-" {
        let from = Instant::now();
        run.app.open(board.into());
        while run.app.is_loading() || run.app.is_loading_other() || run.app.is_looking_for_loose() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            run.app.update([], run.now);
        }
        println!("open   {:7.1} ms", from.elapsed().as_secs_f64() * 1e3);
    }
    run.settle(1.0);

    let mut steps = steps.iter().map(String::as_str);
    while let Some(step) = steps.next() {
        let mut next = || steps.next().ok_or("a step lacks its value");
        match step {
            "at" => {
                let (x, y): (f64, f64) = (next()?.parse()?, next()?.parse()?);
                run.point([x, y]);
            }
            "press" => run.send(Event::Press(Button::Left)),
            "release" => run.send(Event::Release(Button::Left)),
            "click" => {
                run.send(Event::Press(Button::Left));
                run.send(Event::Release(Button::Left));
            }
            "glide" => {
                let to = [next()?.parse()?, next()?.parse()?];
                run.glide(to, next()?.parse()?);
            }
            "glide-to" => {
                let name = next()?;
                let at = run.app.place_of_button(name).ok_or(format!("there is no {name}"))?;
                run.glide([at[0] / scale, at[1] / scale], next()?.parse()?);
            }
            "drag" => {
                let to = [next()?.parse()?, next()?.parse()?];
                run.send(Event::Press(Button::Left));
                run.glide(to, next()?.parse()?);
                run.send(Event::Release(Button::Left));
            }
            "film" => {
                let file = next()?;
                let mut place = [0; 4];
                for v in &mut place {
                    *v = (next()?.parse::<f64>()? * scale) as usize & !1;
                }
                run.film(file, place)?;
            }
            "cut" => run.cut()?,
            "fast" => {
                let pace = next()?.parse()?;
                run.film.as_mut().ok_or("nothing is filmed")?.pace = pace;
            }
            "right" => {
                run.send(Event::Press(Button::Right));
                run.send(Event::Release(Button::Right));
            }
            // Opens the list of a job, by its place from 0.
            "job" => {
                let i: usize = next()?.parse()?;
                run.app.open_job(ecad_app::jobs::Job::ALL.get(i).copied());
            }
            "middle" => run.send(Event::Press(Button::Middle)),
            "wheel" => run.send(Event::Wheel(next()?.parse()?)),
            "button" => {
                let name = next()?;
                run.settle(0.1);
                let at = run.app.place_of_button(name).ok_or(format!("there is no {name}"))?;
                run.point([at[0] / scale, at[1] / scale]);
                run.send(Event::Press(Button::Left));
                run.send(Event::Release(Button::Left));
                run.settle(0.1);
            }
            "ai" => {
                let (tool, arguments) = (next()?, next()?);
                run.ask(tool, serde_json::from_str(arguments)?)?;
            }
            "heard" => run.hear()?,
            "ctrl" => run.send(Event::Mods(Mods { command: true, ..Mods::default() })),
            "shift" => run.send(Event::Mods(Mods { shift: true, ..Mods::default() })),
            "up" => run.send(Event::Mods(Mods::default())),
            "alt" => run.send(Event::Mods(Mods { alt: true, ..Mods::default() })),
            "type" => run.send(Event::Text(next()?.to_owned())),
            "key" => run.send(Event::Key(key(next()?)?)),
            "keyup" => run.send(Event::KeyUp(key(next()?)?)),
            "do" => {
                let name = next()?;
                let command = Command::ALL.iter().find(|c| format!("{c:?}") == name);
                run.app.run(*command.ok_or("no such command")?);
                run.settle(0.5);
            }
            "drop" => run.send(Event::File(next()?.into())),
            "new" => run.send(Event::Create(next()?.into())),
            "sleep" => {
                std::thread::sleep(std::time::Duration::from_secs_f64(next()?.parse()?));
                run.settle(0.1);
            }
            // Until the router has answered.
            "whole" => {
                let from = Instant::now();
                while run.app.is_making_whole() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                println!("whole  {:7.1} ms", from.elapsed().as_secs_f64() * 1e3);
            }
            "router" => {
                let from = Instant::now();
                while run.app.is_routing() || run.app.is_advising() {
                    run.app.update([], run.now);
                }
                println!("router {:7.1} ms", from.elapsed().as_secs_f64() * 1e3);
            }
            // Takes a layout by its number, from 0.
            "layout" => {
                run.app.choose_layout(next()?.parse()?);
                run.settle(0.2);
            }
            // Until the layouts to choose from are known. Says when there are better ones.
            "layouts" => {
                let from = Instant::now();
                let mut old = String::new();
                while run.app.is_searching_layouts() {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    run.settle(0.05);
                    let new = run.app.layout_sizes().join(", ");
                    if new != old {
                        println!("layouts {:6.1} s: {new}", from.elapsed().as_secs_f64());
                        old = new;
                    }
                }
                run.app.layout_words().iter().for_each(|l| println!("  {l}"));
            }
            // Until the simulation of the board has answered.
            "power" => {
                run.settle(0.1);
                while run.app.power.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "plots" => {
                // The simulation of the circuit starts with the next picture.
                run.settle(0.1);
                while run.app.plots.is_busy() {
                    run.settle(0.05);
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                run.settle(0.4);
            }
            "ages" => {
                run.settle(0.1);
                while run.app.ages.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "battery" => {
                run.settle(0.1);
                while run.app.battery.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "cracks" => {
                run.settle(0.1);
                while run.app.cracks.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "cycling" => {
                run.settle(0.1);
                while run.app.cycling.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "shocks" => {
                run.settle(0.1);
                while run.app.shocks.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "conducted" => {
                run.settle(0.1);
                while run.app.conducted.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "misuse" => {
                run.settle(0.1);
                while run.app.misuse.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "exact" => {
                run.settle(0.1);
                while run.app.exact.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "broken" => {
                run.settle(0.1);
                while run.app.broken.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            // Until the board was looked at in its case.
            "case" => {
                run.settle(0.1);
                while run.app.is_busy_with_case() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.6);
            }
            // Until the board is plugged in.
            "measured" => {
                run.settle(0.1);
                while run.app.measured.is_busy() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "live" => {
                run.settle(0.1);
                while !run.app.live.is_on() && run.app.live.shown().trouble.is_none() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "models" => {
                while run.app.depth.waiting() > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    run.settle(0.02);
                }
                run.settle(0.2);
            }
            "wait" => run.settle(next()?.parse()?),
            "save" => run.save(next()?)?,
            "strip" => {
                let mut place = [0.0; 4];
                for v in &mut place {
                    *v = next()?.parse::<f64>()? * scale;
                }
                run.strip(place.map(|v| v as usize), next()?.parse()?, next()?.parse()?)?;
            }
            "sheet" => {
                let rows = std::mem::take(&mut run.strips);
                let w = rows.first().map_or(0, |r| r.len() / 4);
                if rows.iter().any(|r| r.len() != w * 4) {
                    return Err("the strips are not equally long".into());
                }
                write(next()?, [w as u32, rows.len() as u32], &rows.concat())?;
            }
            "time" => run.time(),
            "took" => run.took(),
            other => return Err(format!("unknown step '{other}'").into()),
        }
    }
    Ok(())
}

fn key(name: &str) -> Outcome<Key> {
    let mut letters = name.chars();
    Ok(match (name, letters.next(), letters.next()) {
        ("escape", ..) => Key::Escape,
        ("enter", ..) => Key::Enter,
        ("tab", ..) => Key::Tab,
        ("home", ..) => Key::Home,
        ("delete", ..) => Key::Delete,
        ("down", ..) => Key::Down,
        ("up", ..) => Key::Up,
        ("left", ..) => Key::Left,
        ("right", ..) => Key::Right,
        ("backspace", ..) => Key::Backspace,
        ("pageup", ..) => Key::PageUp,
        ("pagedown", ..) => Key::PageDown,
        ("space", ..) => Key::Space,
        (_, Some(c), None) => Key::Letter(c),
        (_, Some('f'), _) => Key::F(name[1..].parse()?),
        _ => return Err(format!("unknown key '{name}'").into()),
    })
}

impl Run {
    fn send(&mut self, e: Event) {
        if matches!(e, Event::Press(_)) {
            self.pressed = self.now;
        }
        self.now += 1.0 / 60.0;
        let from = Instant::now();
        self.app.update([e], self.now);
        self.took = from.elapsed().as_secs_f64() * 1e3;
        self.shoot();
        if let Some(file) = std::env::var_os("ECAD_CLIPBOARD") {
            self.share(file.as_ref());
        }
    }

    /// A file stands in for the clipboard.
    fn share(&mut self, file: &std::path::Path) {
        for r in std::mem::take(&mut self.app.requests) {
            match r {
                Request::Copy(text) => drop(std::fs::write(file, text)),
                Request::Paste => {
                    let text = std::fs::read_to_string(file).unwrap_or_default();
                    self.app.update([Event::Paste(text)], self.now);
                }
                _ => {}
            }
        }
    }

    fn ask(&mut self, tool: &str, arguments: serde_json::Value) -> Outcome<()> {
        use std::io::{BufRead, Write};
        let line = |method: &str, params| serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        if self.ai.is_none() {
            let command = std::env::var_os("ECAD_COMMAND").ok_or("ECAD_COMMAND says how to start `ecad`")?;
            let piped = std::process::Stdio::piped;
            let mut program = std::process::Command::new(command).arg("serve").stdin(piped()).stdout(piped()).spawn()?;
            let out = std::io::BufReader::new(program.stdout.take().ok_or("it says nothing")?);
            let (send, answers) = std::sync::mpsc::channel();
            std::thread::spawn(move || out.lines().map_while(Result::ok).all(|l| send.send(l).is_ok()));
            let hello = serde_json::json!({"clientInfo": {"name": "claude-code"}});
            writeln!(program.stdin.as_mut().ok_or("it hears nothing")?, "{}", line("initialize", hello))?;
            answers.recv()?;
            self.ai = Some(Ai { program, answers });
        }
        let ai = self.ai.as_mut().ok_or("no AI")?;
        let call = serde_json::json!({"name": tool, "arguments": arguments});
        writeln!(ai.program.stdin.as_mut().ok_or("it hears nothing")?, "{}", line("tools/call", call))?;
        std::thread::sleep(std::time::Duration::from_millis(200));
        self.settle(0.2);
        Ok(())
    }

    fn hear(&mut self) -> Outcome<()> {
        for _ in 0..5000 {
            if let Some(answer) = self.ai.as_ref().and_then(|a| a.answers.try_recv().ok()) {
                let answer: serde_json::Value = serde_json::from_str(&answer)?;
                println!("{}", answer["result"]["content"][0]["text"].as_str().unwrap_or("a picture"));
                self.settle(0.2);
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.settle(0.02);
        }
        Err("no answer came".into())
    }

    fn draw(&mut self) -> bool {
        let view = self.texture.create_view(&Default::default());
        self.app.draw(&mut self.stage, &view)
    }

    fn finish(&self) {
        let _ = self.stage.device().poll(wgpu::PollType::wait_indefinitely());
    }

    /// Lets everything that glides come to rest.
    fn settle(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0) as usize {
            self.now += 1.0 / 60.0;
            self.app.update([], self.now);
            self.shoot();
        }
    }

    /// Puts the pointer at a place, in points.
    fn point(&mut self, at: [f64; 2]) {
        self.hand = at;
        self.send(Event::Pointer(at.map(|v| v * self.scale)));
    }

    /// Leads the pointer there: slowly off, fast, slowly in.
    fn glide(&mut self, to: [f64; 2], seconds: f64) {
        let (from, n) = (self.hand, (seconds * 60.0).max(1.0) as usize);
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let t = t * t * (3.0 - 2.0 * t);
            self.point([0, 1].map(|k| from[k] + (to[k] - from[k]) * t));
        }
    }

    fn film(&mut self, file: &str, place: [usize; 4]) -> Outcome<()> {
        self.cut()?;
        let size = format!("{}x{}", place[2], place[3]);
        let mut ffmpeg = std::process::Command::new("ffmpeg");
        ffmpeg.args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", "30", "-i", "-"]);
        ffmpeg.args(["-c:v", "libx264", "-crf", "8", "-pix_fmt", "yuv444p", file]);
        let program = ffmpeg.stdin(std::process::Stdio::piped()).spawn()?;
        self.film = Some(Film { program, place, next: self.now, pace: 1.0 });
        Ok(())
    }

    fn cut(&mut self) -> Outcome<()> {
        let Some(mut film) = self.film.take() else { return Ok(()) };
        drop(film.program.stdin.take());
        if !film.program.wait()?.success() {
            return Err("the film was not written".into());
        }
        Ok(())
    }

    /// One more picture of the film, if it is time for it.
    fn shoot(&mut self) {
        use std::io::Write;
        let Some(mut film) = self.film.take_if(|f| f.next <= self.now) else { return };
        self.draw();
        let all = self.pixels().expect("the picture can be read");
        let ([x, y, w, h], wide) = (film.place, self.size[0] as usize);
        let mut part = Vec::with_capacity(w * h * 4);
        for row in y..y + h {
            part.extend_from_slice(&all[(row * wide + x) * 4..(row * wide + x + w) * 4]);
        }
        let at = [self.hand[0] * self.scale - x as f64, self.hand[1] * self.scale - y as f64];
        draw_hand(&mut part, w, at, self.scale, self.now - self.pressed);
        while film.next <= self.now {
            film.next += film.pace / 30.0;
            film.program.stdin.as_mut().expect("it reads").write_all(&part).expect("ffmpeg takes the picture");
        }
        self.film = Some(film);
    }

    /// How long the last step took, and the frame after it.
    fn took(&mut self) {
        let from = Instant::now();
        self.draw();
        let sent = from.elapsed().as_secs_f64() * 1e3;
        self.finish();
        println!("step {:7.1} ms, sending the frame {sent:7.1} ms", self.took);
    }

    /// How long frames take while the pointer moves, and while the board moves.
    fn time(&mut self) {
        let [w, h] = self.size.map(f64::from);
        for (what, zoom) in [("pointer", false), ("zoom", true)] {
            let (mut layout, mut total) = (Vec::new(), Vec::new());
            for i in 0..30 {
                let t = i as f64 / 30.0;
                let mut events = vec![Event::Pointer([w * (0.2 + 0.4 * t), h * (0.3 + 0.4 * t)])];
                if zoom {
                    events.push(Event::Wheel(0.5));
                }
                self.now += 1.0 / 60.0;
                let from = Instant::now();
                self.app.update(events, self.now);
                layout.push(from.elapsed().as_secs_f64() * 1e3);
                self.draw();
                self.finish();
                total.push(from.elapsed().as_secs_f64() * 1e3);
            }
            layout.sort_by(f64::total_cmp);
            total.sort_by(f64::total_cmp);
            println!(
                "{what:<8} layout {:6.2} ms, whole frame {:6.2} ms, slowest {:6.2} ms",
                layout[15], total[15], total[29]
            );
        }
        println!("board drawn in {:.1?}", self.stage.board_cost().unwrap_or_default());
    }

    fn save(&mut self, path: &str) -> Outcome<()> {
        while self.app.is_looking_for_loose() || self.app.guide.is_asking() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            self.app.update([], self.now);
        }
        // Some things never come to rest, such as the drawings in lessons.
        for _ in 0..240 {
            if !self.draw() {
                break;
            }
            self.finish();
            self.now += 1.0 / 60.0;
            self.app.update([], self.now);
        }
        write(path, self.size, &self.pixels()?)
    }

    /// Pictures of a place beside each other, evenly over some seconds from now.
    fn strip(&mut self, [x, y, w, h]: [usize; 4], n: usize, seconds: f64) -> Outcome<()> {
        let mut rows = vec![Vec::new(); h];
        for i in 0..n {
            if i > 0 {
                self.settle(seconds / (n - 1) as f64);
            }
            self.draw();
            let pixels = self.pixels()?;
            for (j, row) in rows.iter_mut().enumerate() {
                let from = ((y + j) * self.size[0] as usize + x) * 4;
                row.extend_from_slice(&pixels[from..from + w * 4]);
            }
        }
        self.strips.extend(rows);
        Ok(())
    }

    /// What was drawn last.
    fn pixels(&mut self) -> Outcome<Vec<u8>> {
        let [w, h] = self.size;
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.stage.device().create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: row as u64 * h as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.stage.device().create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(row),
            rows_per_image: None,
        };
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout },
            self.texture.size(),
        );
        self.stage.queue().submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.finish();
        let data = buffer.slice(..).get_mapped_range()?;
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for line in data.chunks_exact(row as usize) {
            pixels.extend_from_slice(&line[..w as usize * 4]);
        }
        Ok(pixels)
    }
}

/// The pointer as a white arrow with a dark edge, and a ring that spreads after a press.
fn draw_hand(pixels: &mut [u8], w: usize, at: [f64; 2], scale: f64, since: f64) {
    const ARROW: [[f64; 2]; 7] = [[0., 0.], [0., 17.], [4., 13.3], [6.6, 19.2], [9.3, 18.], [6.8, 12.2], [12., 11.8]];
    let inside = |p: [f64; 2]| {
        let edges = (0..7).map(|i| (ARROW[i], ARROW[(i + 1) % 7]));
        edges.filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])).count() % 2 == 1
    };
    let off = |p: [f64; 2]| {
        let far = (0..7).map(|i| {
            let (a, b) = (ARROW[i], ARROW[(i + 1) % 7]);
            let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let t = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
            (q[0] - t * d[0]).hypot(q[1] - t * d[1])
        });
        far.fold(f64::MAX, f64::min) * if inside(p) { -1.0 } else { 1.0 }
    };
    let ring = (since < 0.45).then_some((4.0 + since * 40.0, 1.0 - since / 0.45));
    let (h, reach) = ((pixels.len() / 4 / w) as i64, (24.0 * scale) as i64);
    let mut lay = |i: usize, value: f64, how: f64| {
        for v in &mut pixels[i * 4..i * 4 + 3] {
            *v = (f64::from(*v) + (value - f64::from(*v)) * how.clamp(0.0, 1.0)) as u8;
        }
    };
    for y in (at[1] as i64 - reach).max(0)..(at[1] as i64 + reach).min(h) {
        for x in (at[0] as i64 - reach).max(0)..(at[0] as i64 + reach).min(w as i64) {
            let (i, p) = (y as usize * w + x as usize, [(x as f64 + 0.5 - at[0]) / scale, (y as f64 + 0.5 - at[1]) / scale]);
            if let Some((r, how)) = ring {
                lay(i, 255.0, how * (1.5 - ((p[0].hypot(p[1]) - r).abs() * scale / 1.6)).min(0.9));
            }
            let d = off(p);
            lay(i, 20.0, (1.2 - d) * scale);
            lay(i, 255.0, -d * scale);
        }
    }
}

fn write(path: &str, [w, h]: [u32; 2], pixels: &[u8]) -> Outcome<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut png = png::Encoder::new(file, w, h);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()?.write_image_data(pixels)?;
    Ok(())
}
