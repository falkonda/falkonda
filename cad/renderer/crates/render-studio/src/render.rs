/* SPDX-License-Identifier: Apache-2.0 */

//! Final pictures.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use render_session::path_trace_work_cpu::Cancel;

use crate::clean::Cleaner;
use crate::engine::{Engine, Quality};
use crate::error::{Error, Result, within};
use crate::look::{Developer, Look};
use crate::picture::{Light, Picture, check_size, save};
use crate::plan::Plan;
use crate::run::{Drawn, Run, Step};
use crate::scene::Scene;
use crate::steady::Seen;
use crate::view::{Activity, NOTHING_YET, Progress, panic_text, time_left};

/// What a final picture should be like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    /// Paths of light for each pixel; with a noise threshold, how many at most.
    pub samples: u32,
    /// Places without visible noise get no more samples: 0.01 is very clean, 0.05 a draft. 0 for the same number of samples
    /// everywhere.
    pub noise: f64,
    /// How much of the noise that is left is taken out at the end, 0 to 1; [`Picture::with_clean`] changes it afterwards. At
    /// 0 it is not even prepared.
    pub clean: f64,
    /// Take the noise out as quickly as in a view, and a little less well. For small pictures that somebody waits for.
    pub quick: bool,
    /// One picture of a film: it can be given to [`Steady`](crate::Steady), and what is done to take the noise out is done a bit
    /// quicker. Without `clean` only the first.
    pub film: bool,
    pub look: Look,
    /// 0 for all.
    pub threads: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { width: 1920, height: 1080, samples: 2048, noise: 0.01, clean: 1.0, quick: false, film: false, look: Look::default(), threads: 0 }
    }
}

impl Settings {
    fn check(&self) -> Result<Quality> {
        check_size(self.width, self.height)?;
        within("the number of samples", self.samples.into(), 1.0, 1_000_000.0)?;
        within("the noise threshold", self.noise, 0.0, 1.0)?;
        within("the strength of noise removal", self.clean, 0.0, 1.0)?;
        within("the number of threads", self.threads as f64, 0.0, 1024.0)?;
        self.look.check()?;
        Ok(Quality {
            width: self.width as i32,
            height: self.height as i32,
            samples: self.samples as i32,
            noise: self.noise as f32,
            interactive: false,
        })
    }
}

const GO_ON: u8 = 0;
const STOP: u8 = 1;
const CANCEL: u8 = 2;

struct State {
    progress: Progress,
    light: Option<Arc<Drawn>>,
    cancel: Option<Cancel>,
    result: Option<Result<Picture>>,
}

struct Shared {
    state: Mutex<State>,
    done: Condvar,
    order: AtomicU8,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What is left of the last picture. With it the next one of nearly the same scene is ready to begin at once, as in a film.
/// It changes nothing in the pictures.
#[derive(Clone, Default)]
pub struct Bench(Arc<Mutex<Option<Tools>>>);

struct Tools {
    run: Run,
    /// Thorough and quick. Nothing is in them before they are needed.
    cleaners: [Cleaner; 2],
    /// What they were made for.
    clean: bool,
    film: bool,
    threads: usize,
}

impl Bench {
    /// Like [`render_with`]. Two pictures at the same time are possible, but only one of them finds something here.
    pub fn render(&self, scene: &Scene, settings: &Settings, on_news: impl Fn() + Send + 'static) -> Result<Render> {
        begin(scene, settings, self.clone(), on_news)
    }

    fn lock(&self) -> MutexGuard<'_, Option<Tools>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A final picture that is being made. If it is dropped, the work ends.
pub struct Render {
    shared: Arc<Shared>,
    settings: Settings,
    clear: bool,
    thread: Option<JoinHandle<()>>,
}

/// Makes a final picture on threads of its own and returns at once. The same scene and settings always give the same
/// picture, whatever was drawn before.
pub fn render(scene: &Scene, settings: &Settings) -> Result<Render> {
    render_with(scene, settings, || ())
}

/// The same, and `on_news` is called about once in a second or two, when there is something new to show, and at the end. It
/// runs on the thread of the picture, so it should only wake the program up.
pub fn render_with(scene: &Scene, settings: &Settings, on_news: impl Fn() + Send + 'static) -> Result<Render> {
    begin(scene, settings, Bench::default(), on_news)
}

fn begin(scene: &Scene, settings: &Settings, bench: Bench, on_news: impl Fn() + Send + 'static) -> Result<Render> {
    let quality = settings.check()?;
    let progress = Progress { activity: Activity::Preparing, of: settings.samples, ..NOTHING_YET };
    let shared = Arc::new(Shared {
        state: Mutex::new(State { progress, light: None, cancel: None, result: None }),
        done: Condvar::new(),
        order: AtomicU8::new(GO_ON),
    });
    let clear = scene.surroundings().backdrop == crate::Backdrop::Clear;
    let (mine, scene, look, threads) = (shared.clone(), scene.clone(), settings.look, settings.threads);
    let (strength, quick, film) = (settings.clean, settings.quick, settings.film);
    let work = move || {
        let work = || work(&mine, &bench, &scene, quality, look, strength, quick, film, threads, &on_news);
        let result = catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|panic| Err(Error::Internal(panic_text(panic))));
        let mut state = mine.lock();
        state.cancel = None;
        match &result {
            Ok(_) => {
                state.progress.activity = Activity::Finished;
                state.progress.left = Some(Duration::ZERO);
            }
            Err(error) => {
                state.progress.activity = Activity::Failed;
                state.progress.left = None;
                state.progress.error = Some(error.clone());
            }
        }
        state.result = Some(result);
        drop(state);
        mine.done.notify_all();
        let _ = catch_unwind(AssertUnwindSafe(&on_news));
    };
    let thread = std::thread::Builder::new().name("studio picture".into()).spawn(work);
    let thread = thread.map_err(|error| Error::Internal(format!("no thread for the picture: {error}")))?;
    Ok(Render { shared, settings: *settings, clear, thread: Some(thread) })
}

fn develop(
    light: &Drawn,
    clean: Option<Arc<Vec<[f32; 4]>>>,
    strength: f64,
    look: Look,
    clear: bool,
    threads: usize,
) -> Picture {
    let picture = Picture {
        width: light.width,
        height: light.height,
        samples: light.samples,
        scene: 0,
        clear,
        look,
        linear: light.linear.clone(),
        noisy: light.linear.clone(),
        clean: None,
        strength,
        srgb: Default::default(),
        seen: None,
    };
    picture.lit(Light { noisy: light.linear.clone(), clean, strength }, &Developer::new(&look), threads)
}

#[allow(clippy::too_many_arguments)]
fn work(
    shared: &Shared,
    bench: &Bench,
    scene: &Scene,
    quality: Quality,
    look: Look,
    strength: f64,
    quick: bool,
    film: bool,
    threads: usize,
    on_news: &(impl Fn() + Send),
) -> Result<Picture> {
    let left = bench.lock().take().filter(|left| (left.clean, left.film) == (strength > 0.0, film) && left.threads == threads);
    let Tools { mut run, mut cleaners, .. } = left.unwrap_or_else(|| Tools {
        run: if film { Run::film(strength > 0.0, threads) } else { Run::new(false, strength > 0.0, threads) },
        cleaners: [if film { Cleaner::film(threads) } else { Cleaner::new(true, threads) }, Cleaner::new(false, threads)],
        clean: strength > 0.0,
        film,
        threads,
    });
    {
        /* Whoever gives an order after this finds the work; whoever gave one before is asked for below. */
        let mut state = shared.lock();
        state.cancel = Some(run.cancel());
        if shared.order.load(Ordering::SeqCst) == CANCEL {
            return Err(Error::Cancelled);
        }
    }
    run.begin(scene, quality)?;
    let clear = run.engine().scene.background.transparent;
    let mut last: Option<Arc<Drawn>> = None;
    loop {
        let order = shared.order.load(Ordering::SeqCst);
        if order == CANCEL {
            return Err(Error::Cancelled);
        }
        let step = run.step(order == STOP)?;
        if shared.order.load(Ordering::SeqCst) == CANCEL {
            return Err(Error::Cancelled);
        }
        let more = matches!(step, Step::Did(_)) && order != STOP;
        let (done, elapsed) = run.progress();
        if let Step::Did(Some(light)) = step {
            last = Some(Arc::new(light));
        }
        let mut state = shared.lock();
        state.progress = Progress {
            activity: Activity::Rendering,
            scene: 0,
            samples: (done * f64::from(quality.samples)).round() as u32,
            of: quality.samples as u32,
            elapsed: Duration::from_secs_f64(elapsed),
            left: if more { time_left(done, elapsed) } else { Some(Duration::ZERO) },
            error: None,
        };
        state.light = last.clone();
        drop(state);
        if !more {
            break;
        }
        on_news();
    }
    let light = last.ok_or(Error::Cancelled)?;
    let threads = if threads == 0 { std::thread::available_parallelism().map_or(1, |n| n.get()) } else { threads };
    let mut clean = None;
    if strength > 0.0 {
        shared.lock().progress.activity = Activity::Cleaning;
        on_news();
        let go_on = || shared.order.load(Ordering::Relaxed) != CANCEL;
        clean = Some(Arc::new(cleaners[quick as usize].clean(&light, &go_on)?.ok_or(Error::Cancelled)?));
    }
    let seen = light.places.as_ref().zip(run.engine().camera());
    let seen = seen.map(|(places, camera)| Arc::new(Seen { places: places.clone(), camera }));
    /* Only after a picture that went well: a run that was cancelled or failed is of no more use. */
    *bench.lock() = Some(Tools { run, cleaners, clean: strength > 0.0, film, threads });
    Ok(Picture { seen, ..develop(&light, clean, strength, look, clear, threads) })
}

impl Render {
    pub fn progress(&self) -> Progress {
        self.shared.lock().progress.clone()
    }

    /// What there is so far, for a preview. This turns light into colours, so it takes a few hundredths of a second for a
    /// large picture.
    pub fn picture(&self) -> Option<Picture> {
        let state = self.shared.lock();
        if let Some(result) = &state.result {
            return result.as_ref().ok().cloned();
        }
        let light = state.light.clone()?;
        drop(state);
        Some(develop(&light, None, 0.0, self.settings.look, self.clear, 4))
    }

    /// Good enough: what there is becomes the picture. The samples that are being drawn are finished first, a second or two
    /// of work, because a picture that was cut off would be clean in one part and rough in the other.
    pub fn stop(&self) {
        let _ = self.shared.order.compare_exchange(GO_ON, STOP, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// Ends at once, without a picture.
    pub fn cancel(&self) {
        self.shared.order.store(CANCEL, Ordering::SeqCst);
        if let Some(cancel) = &self.shared.lock().cancel {
            cancel.abort();
        }
    }

    pub fn is_finished(&self) -> bool {
        self.shared.lock().result.is_some()
    }

    /// Waits for the finished picture.
    pub fn wait(mut self) -> Result<Picture> {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let result = self.shared.lock().result.take();
        result.unwrap_or_else(|| Err(Error::Internal("the picture was given up".into())))
    }
}

impl Drop for Render {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Writes what a final picture would be made of as a scene for the original Cycles (its XML format, with the additions
/// of `docs/SCENES.md`). Rendered with the same number of samples it gives the same picture there.
pub fn write_cycles_xml(scene: &Scene, settings: &Settings, file: impl AsRef<Path>) -> Result<()> {
    let quality = settings.check()?;
    if scene.bodies().any(|(_, body)| body.visible && !body.labels.is_empty()) {
        return Err(Error::Unsupported("labels, whose pictures are not files".into()));
    }
    let mut engine = Engine::new(false, false);
    engine.apply(Plan::new(scene, quality.width, quality.height)?, quality);
    let file = file.as_ref();
    let folder = file.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
    save(file, crate::export::xml(&engine.scene, folder).as_bytes())
}
