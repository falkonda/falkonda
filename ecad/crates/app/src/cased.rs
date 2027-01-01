//! The case around all boards of a product: read from its STEP file, looked at in the background, and drawn around the
//! boards in 3D. What a person says about it is kept beside the product. The page tells the rest: `product/fits.rs`.

use crate::app::Wake;
use crate::encased::{GLASS, Read, color, time_of};
use crate::in_case::{InCase, Shown, Tools};
use crate::theme;
use crate::ui::{Area, Ui, id};
use ecad_board::Board;
use ecad_enclosure::{About, Case, Fitted, Level, Packed, Setup, Shared, Works};
use ecad_intent::Intent;
use ecad_product::{Product, Whole};
use ecad_render3d::glam::Vec3;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_solid::Solid;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

/// Seconds after which one looks whether another program has written the file again.
const AGAIN: f64 = 1.0;
/// Cables on their way through the case are drawn as one, in the grey of a jacket.
const JACKET: [f32; 3] = [0.09, 0.09, 0.1];

/// The boards in their case, as they were looked at last.
pub(crate) struct Cased {
    pub(crate) packed: Packed,
    /// The pieces of the case, to be drawn around the boards.
    pub(crate) glass: Solid,
}

impl Cased {
    /// The cables on their way through the case, and as they would hang where there is no way.
    pub(crate) fn cables(&self, whole: &Whole) -> Vec<ecad_solid::Piece> {
        let mut all = Vec::new();
        for (link, own) in ecad_together::cables(whole, &self.packed.stood).into_iter().zip(self.links(whole)) {
            match self.packed.runs.iter().find(|r| r.link == own) {
                Some(run) => all.push(ecad_together::tube(&rounded(&run.way), run.thick as f32 / 2.0, JACKET)),
                None => all.extend(link.1.pieces),
            }
        }
        all
    }

    /// The links that are drawn, in the order of `ecad_together::cables`.
    fn links<'a>(&'a self, whole: &'a Whole) -> impl Iterator<Item = usize> + 'a {
        let links = whole.product.links.iter().zip(&self.packed.stood.mouths).enumerate();
        links.filter(|(_, (l, m))| l.cable().is_some() && m.is_some()).map(|l| l.0)
    }
}

/// Wires don't bend at corners.
fn rounded(way: &[[f64; 3]]) -> Vec<[f32; 3]> {
    let mut all: Vec<Vec3> = way.iter().map(|p| Vec3::from_array(p.map(|v| v as f32))).collect();
    for _ in 0..3 {
        let mut next = vec![all[0]];
        for w in all.windows(2) {
            next.extend([w[0].lerp(w[1], 0.25), w[0].lerp(w[1], 0.75)]);
        }
        next.extend(all.last());
        all = next;
    }
    all.dedup_by(|a, b| a.distance(*b) < 1e-3);
    all.into_iter().map(|p| p.to_array()).collect()
}

enum News {
    Look(Arc<Read>, Arc<Cased>),
    Warm(Box<Result<Shared, String>>),
    Trouble(String),
}

#[derive(Default)]
pub(crate) struct Around {
    /// The product whose file was looked for.
    asked: Option<PathBuf>,
    pub(crate) setup: Option<Setup>,
    read: Option<Arc<Read>>,
    seen: Option<Arc<Cased>>,
    pub(crate) warm: Option<Result<Shared, String>>,
    pub(crate) trouble: Option<String>,
    /// What `seen` is about, with what is said to be fine.
    about: Weak<Shown>,
    fine: Vec<String>,
    running: Option<Receiver<News>>,
    looked: f64,
    /// A finding, by its number.
    pub(crate) picked: Option<usize>,
    /// The cases that single boards of the product have, and which boards were asked.
    pub(crate) offers: Vec<PathBuf>,
    offered: Option<Vec<PathBuf>>,
}

struct Job {
    shown: Arc<Shown>,
    product: Product,
    file: PathBuf,
    setup: Setup,
    read: Option<Arc<Read>>,
}

impl Job {
    fn work(self, send: &dyn Fn(News) -> bool) -> Result<(), String> {
        let file = self.setup.case_path(&self.file);
        let time = time_of(&file);
        let read = match self.read.filter(|r| r.file == file && r.time == time) {
            Some(r) => r,
            None => Arc::new(Read { case: Case::open(&file)?, file, time }),
        };
        let shown = &self.shown;
        let whole = Whole::new(&self.product, shown.members.clone());
        let bodies: Vec<_> = shown.bodies.iter().map(|b| b.as_ref().ok().cloned()).collect();
        let mut known: Vec<Option<(Board, Roles)>> = Vec::new();
        for (used, body) in self.product.boards.iter().zip(&bodies) {
            let Some(body) = body else {
                known.push(None);
                continue;
            };
            // Copper areas carry most of the warmth.
            let board = ecad_bench::filled(Board::clone(&body.board))?;
            let path = Product::project_of(&self.file, used).with_extension("kicad_pcb");
            let design = ecad_bench::drawn_beside(&board, &path);
            let roles = Roles::with_pins(&board, &Drawn::default(), &ecad_bench::all_pins(&board, design.as_ref()));
            known.push(Some((board, roles)));
        }
        let fitted: Vec<Option<Fitted>> = bodies.iter().zip(&known).map(|(b, k)| (b.as_ref().zip(k.as_ref())).map(|(b, (board, roles))| Fitted::new(board, roles, &b.space, &b.shelf))).collect();
        let packed = Packed::new(read.case.clone(), &whole, &bodies, &fitted, &self.setup)?;
        let own = packed.own();
        let mut glass = Solid::default();
        for (_, p) in packed.case.pieces.iter().enumerate().filter(|(i, _)| !own.contains(i)) {
            glass.pieces.extend(p.solid.pieces.iter().cloned().map(|mut p| {
                p.material.opacity = p.material.opacity.min(GLASS);
                p
            }));
        }
        let cased = Arc::new(Cased { packed, glass });
        if !send(News::Look(read, cased.clone())) {
            return Ok(());
        }
        let intents: Vec<Option<Intent>> = known.iter().map(|k| k.as_ref().map(|(b, r)| Intent::of(b, r, &Rules::load(b, &NoShapes)))).collect();
        let is_in = cased.packed.boards.iter().map(Option::is_some);
        let works: Vec<Option<Works>> = fitted
            .iter()
            .zip(&intents)
            .zip(is_in)
            .map(|((f, i), is_in)| f.as_ref().zip(i.as_ref()).filter(|_| is_in).map(|(fitted, intent)| Works { fitted, intent, settings: Default::default() }))
            .collect();
        send(News::Warm(Box::new(Shared::new(&cased.packed, &whole, &works, &self.setup))));
        Ok(())
    }
}

impl Around {
    /// Whether a case was chosen, also while it is read.
    pub(crate) fn has_case(&self) -> bool {
        self.setup.as_ref().is_some_and(|s| !s.file.is_empty())
    }

    /// The name of the file of the case.
    pub(crate) fn name(&self) -> &str {
        self.setup.as_ref().map_or("", |s| s.file.rsplit('/').next().unwrap_or(&s.file))
    }

    pub(crate) fn seen(&self) -> Option<&Arc<Cased>> {
        self.seen.as_ref().filter(|_| self.has_case())
    }

    /// Still finding out where the boards are.
    pub(crate) fn is_looking(&self) -> bool {
        self.running.is_some() && self.warm.is_none()
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    /// A case was chosen, and nothing is known about it yet.
    pub(crate) fn is_to_come(&self) -> bool {
        self.has_case() && self.seen.is_none() && self.trouble.is_none()
    }

    /// What is known is about another state of the boards than this one.
    pub(crate) fn is_behind(&self, shown: Option<&Arc<Shown>>) -> bool {
        self.trouble.is_none() && shown.is_some_and(|s| !std::ptr::eq(self.about.as_ptr(), Arc::as_ptr(s)))
    }

    /// Goes by other words about the case, and keeps them beside the product. An error if that didn't work.
    pub(crate) fn say(&mut self, file: &Path, setup: Option<Setup>) -> Result<(), String> {
        let is_other = setup.as_ref().map(|s| &s.file) != self.setup.as_ref().map(|s| &s.file);
        if is_other {
            (self.seen, self.picked) = (None, None);
        }
        let kept = match &setup {
            Some(s) => s.save(file),
            None => match std::fs::remove_file(Setup::path(file)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            },
        };
        // What is still worked out is about the words from before.
        (self.setup, self.about, self.trouble, self.running) = (setup, Weak::new(), None, None);
        self.asked = Some(file.to_owned());
        kept.map_err(|e| format!("What you said about the case could not be kept: {e}"))
    }

    /// A board that was checked in its case before brings that case along.
    fn look_for_offers(&mut self, product: &Product, file: &Path) {
        if self.has_case() {
            return;
        }
        let boards: Vec<PathBuf> = product.boards.iter().map(|b| Product::project_of(file, b)).collect();
        if self.offered.as_ref() == Some(&boards) {
            return;
        }
        self.offers.clear();
        for board in &boards {
            let Some(Ok(setup)) = Setup::load(board) else { continue };
            let case = setup.case_path(board);
            if !setup.file.is_empty() && case.is_file() && !self.offers.contains(&case) {
                self.offers.push(case);
            }
        }
        self.offered = Some(boards);
    }

    /// Lets go of what is about other boards or connections than these.
    pub(crate) fn fits_to(&mut self, shown: &Shown) {
        let is_same = |c: &Arc<Cased>| c.packed.boards.len() == shown.bodies.len() && c.packed.stood.mouths.len() == shown.product.links.len();
        self.seen.take_if(|c| !is_same(c));
        self.picked = self.picked.filter(|_| self.seen.is_some());
    }

    /// Follows the boards and the file of the case in the background.
    pub(crate) fn follow(&mut self, shown: Option<&Arc<Shown>>, product: &Product, file: &Path, now: f64, wake: &Wake) -> bool {
        let mut is_new = false;
        while let Some(news) = self.running.as_ref().map(Receiver::try_recv) {
            match news {
                Ok(News::Look(read, seen)) => {
                    // The same finding stays open, also if the list has another order now.
                    let title = |c: &Cased, i: usize| c.packed.findings.get(i).map(|f| (f.board, f.finding.about, f.finding.footprint));
                    let before = self.picked.and_then(|i| title(self.seen.as_ref()?, i));
                    self.picked = before.and_then(|b| (0..seen.packed.findings.len()).find(|i| title(&seen, *i) == Some(b)));
                    (self.read, self.seen, is_new) = (Some(read), Some(seen), true);
                }
                Ok(News::Warm(warm)) => self.warm = Some(*warm),
                Ok(News::Trouble(why)) => (self.trouble, self.seen, is_new) = (Some(why), None, true),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.running = None,
            }
        }
        if self.asked.as_deref() != Some(file) {
            self.asked = Some(file.to_owned());
            match Setup::load(file) {
                Some(Ok(setup)) => (self.setup, self.about) = (Some(setup), Weak::new()),
                Some(Err(why)) => self.trouble = Some(why),
                None => {}
            }
        }
        self.look_for_offers(product, file);
        // Another program has saved the case again.
        if now - self.looked > AGAIN && self.running.is_none() {
            self.looked = now;
            if self.read.as_ref().is_some_and(|r| time_of(&r.file).is_some_and(|t| Some(t) != r.time)) {
                (self.about, self.trouble) = (Weak::new(), None);
            }
        }
        let (Some(shown), Some(setup), None) = (shown, self.setup.clone().filter(|s| !s.file.is_empty()), &self.running) else { return is_new };
        if std::ptr::eq(self.about.as_ptr(), Arc::as_ptr(shown)) && self.fine == product.accepted {
            return is_new;
        }
        (self.about, self.fine) = (Arc::downgrade(shown), product.accepted.clone());
        (self.warm, self.trouble) = (None, None);
        let mut own = shown.product.clone();
        own.accepted.clone_from(&product.accepted);
        let job = Job { shown: shown.clone(), product: own, file: file.to_owned(), setup, read: self.read.clone() };
        let (send, running) = channel();
        self.running = Some(running);
        let wake = wake.clone();
        // Not in the pool, where it would wait for its own work.
        std::thread::spawn(move || {
            let tell = |news| {
                let is_heard = send.send(news).is_ok();
                wake();
                is_heard
            };
            if let Err(why) = job.work(&tell) {
                tell(News::Trouble(why));
            }
            drop(send);
            wake();
        });
        is_new
    }
}

impl InCase {
    /// Follows the case around the boards. Tells whether it is another one now.
    pub(crate) fn follow_case(&mut self, product: &Product, file: &Path, now: f64, tools: &Tools) -> bool {
        self.around.follow(self.shown.as_ref().filter(|_| !self.is_busy()), product, file, now, &tools.wake)
    }

    /// The marks at the places that do not fit. Gives the one that was clicked.
    pub(crate) fn marks(&self, ui: &mut Ui, area: Area) -> Option<usize> {
        let cased = self.around.seen()?;
        let mut chosen = None;
        ui.clipped(area, |ui| {
            for (i, f) in cased.packed.findings.iter().enumerate() {
                let (f, is_picked) = (&f.finding, self.around.picked == Some(i));
                if (f.level < Level::Doubt && !is_picked) || f.about == About::Place {
                    continue;
                }
                let Some([x, y]) = self.seen_at(Vec3::from_array(f.at.map(|v| v as f32))).filter(|p| area.has(*p)) else { continue };
                let r = ui.sense(id(("mark in case", i)), Area::new(x - 10.0, y - 10.0, 20.0, 20.0));
                let size = if is_picked || r.hovered { 22.0 } else { 16.0 };
                let ring = |s: f32| Area::new(x - s / 2.0, y - s / 2.0, s, s);
                ui.frame(ring(size + 2.0), size / 2.0 + 1.0, theme::Color::CLEAR, theme::GROUND);
                ui.frame(ring(size), size / 2.0, color(f.level).fade(0.25), color(f.level));
                if r.clicked {
                    chosen = Some(i);
                }
            }
        });
        chosen
    }
}
