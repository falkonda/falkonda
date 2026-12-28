/* SPDX-License-Identifier: Apache-2.0 */

//! The picture beside the model: always of the newest scene, coarse at once and then better and better.
//!
//! Three threads belong to a view. One keeps the scene of Cycles and renders (with as many helpers as it was given); one
//! takes the noise out; one turns light into colours for the screen and tells the caller. The caller only ever puts a wish into a slot, so it
//! never waits for either of them.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use render_session::path_trace_work_cpu::Cancel;

use crate::clean::Cleaner;
use crate::engine::Quality;
use crate::error::{Error, Result, within};
use crate::look::{Developer, Look};
use crate::picture::{Light, Picture, check_size};
use crate::run::{Drawn, Run, Step};
use crate::scene::Scene;

/// How much work a view does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewOptions {
    /// Threads that render; 0 for all but one, so that the program itself stays quick.
    pub threads: usize,
    /// A view stops after this many.
    pub samples: u32,
    /// Places without visible noise get no more samples: 0.01 is very clean, 0.05 good for looking on. 0 for the same
    /// number of samples everywhere.
    pub noise: f64,
    /// How much of the noise that is left is taken out, 0 to 1; see [`View::set_clean`].
    pub clean: f64,
}

impl Default for ViewOptions {
    fn default() -> Self {
        ViewOptions { threads: 0, samples: 1024, noise: 0.015, clean: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// There is no scene yet.
    Empty,
    /// A new scene is being made ready; the picture is that of the one before.
    Preparing,
    Rendering,
    Paused,
    /// All light is there, the last noise is being taken out.
    Cleaning,
    /// The picture will not get better.
    Finished,
    /// This scene cannot be drawn; see [`Progress::error`]. The next one may.
    Failed,
}

/// How far a view or a final picture is.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub activity: Activity,
    /// Which scene: what [`View::show`] gave back.
    pub scene: u64,
    pub samples: u32,
    pub of: u32,
    pub elapsed: Duration,
    /// About how long it still takes, as soon as that can be said; at most this long if there is a noise threshold.
    pub left: Option<Duration>,
    pub error: Option<Error>,
}

pub(crate) const NOTHING_YET: Progress = Progress {
    activity: Activity::Empty,
    scene: 0,
    samples: 0,
    of: 0,
    elapsed: Duration::ZERO,
    left: None,
    error: None,
};

/// The time that is left, from the part that is done.
pub(crate) fn time_left(done: f64, elapsed: f64) -> Option<Duration> {
    (done > 0.0 && elapsed > 0.0).then(|| Duration::from_secs_f64(((1.0 - done).max(0.0) * elapsed / done).min(1e9)))
}

struct Wish {
    number: u64,
    scene: Scene,
    size: (u32, u32),
}

struct State {
    wish: Option<Wish>,
    last_number: u64,
    pause: bool,
    close: bool,
    /// Stops the work that is going on.
    cancel: Option<Cancel>,
    /// The scene that is drawn has given a picture. Only then a new wish stops it: at least a coarse picture comes of every
    /// scene that was begun, or nothing would move while the mouse is dragged.
    shown: bool,

    look: Look,
    light: Option<(u64, Arc<Drawn>, bool)>,
    /// The look or the light is newer than the picture.
    to_develop: bool,
    /// It is being made.
    developing: bool,
    /// How much of the noise is taken out.
    strength: f64,
    clean: Option<Clean>,
    /// Something else that the caller wants to hear of.
    to_tell: bool,
    picture: Option<Picture>,
    progress: Progress,
}

/// The newest picture without noise.
struct Clean {
    scene: u64,
    light: Arc<Drawn>,
    pixels: Arc<Vec<[f32; 4]>>,
    clear: bool,
    /// Of the finished picture, by the best networks.
    whole: bool,
}

struct Shared {
    state: Mutex<State>,
    /// For the thread that renders.
    wished: Condvar,
    /// For the threads that clean and develop.
    rendered: Condvar,
    /// The scene that is wanted, or `u64::MAX` at the end: cleaning an older one stops.
    newest: AtomicU64,
    /// For `wait`.
    told: Condvar,
}

impl Shared {
    /// Nothing that can panic is done while the lock is held.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A picture of a scene that changes. See the [crate] for an example.
///
/// All calls return at once, but for [`wait`](View::wait) and [`close`](View::close). A view that is dropped stops by
/// itself, a moment later.
pub struct View {
    shared: Arc<Shared>,
    threads: [Option<JoinHandle<()>>; 3],
}

impl View {
    /// `on_news` is called whenever there is a new picture or something else to know. It runs on a thread of the view, so
    /// it should only wake the program up, which then asks for [`picture`](View::picture) and [`progress`](View::progress).
    /// All calls of the view are allowed in it but `wait` and `close`.
    pub fn new(options: ViewOptions, on_news: impl Fn() + Send + 'static) -> Result<View> {
        within("the number of samples", options.samples.into(), 1.0, 65536.0)?;
        within("the noise threshold", options.noise, 0.0, 1.0)?;
        within("the strength of noise removal", options.clean, 0.0, 1.0)?;
        let all = std::thread::available_parallelism().map_or(2, |n| n.get());
        let threads = if options.threads == 0 { all.saturating_sub(1).max(1) } else { options.threads.min(1024) };
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                wish: None,
                last_number: 0,
                pause: false,
                close: false,
                cancel: None,
                shown: false,
                look: Look::default(),
                light: None,
                to_develop: false,
                developing: false,
                strength: options.clean,
                clean: None,
                to_tell: false,
                picture: None,
                progress: NOTHING_YET,
            }),
            wished: Condvar::new(),
            rendered: Condvar::new(),
            newest: AtomicU64::new(0),
            told: Condvar::new(),
        });
        let start = |name: &str, work: Box<dyn FnOnce() + Send>| {
            let thread = std::thread::Builder::new().name(name.into());
            thread.spawn(work).map_err(|error| Error::Internal(format!("no thread for the view: {error}")))
        };
        let (a, b, c) = (shared.clone(), shared.clone(), shared.clone());
        let mut view = View { shared, threads: [None, None, None] };
        view.threads[0] = Some(start("studio render", Box::new(move || Renderer { shared: a, options, threads }.run()))?);
        view.threads[1] = Some(start("studio develop", Box::new(move || develop(&b, threads.min(4), &on_news)))?);
        view.threads[2] = Some(start("studio clean", Box::new(move || clean(&c, threads)))?);
        Ok(view)
    }

    /// From now on this scene is drawn, in a picture of this size. What has not changed since the last call is not built
    /// again. Gives the number that [`Picture::scene`] and [`Progress::scene`] will have for it.
    pub fn show(&self, scene: &Scene, width: u32, height: u32) -> Result<u64> {
        check_size(width, height)?;
        let mut state = self.shared.lock();
        state.last_number += 1;
        let number = state.last_number;
        self.shared.newest.store(number, Ordering::Relaxed);
        state.wish = Some(Wish { number, scene: scene.clone(), size: (width, height) });
        if let Some(cancel) = state.cancel.as_ref().filter(|_| state.shown) {
            cancel.abort();
        }
        drop(state);
        self.shared.wished.notify_all();
        Ok(number)
    }

    /// Changes only how the light becomes a picture, also of one that is finished.
    pub fn set_look(&self, look: Look) -> Result<()> {
        look.check()?;
        let mut state = self.shared.lock();
        state.look = look;
        state.to_develop = true;
        drop(state);
        self.shared.rendered.notify_all();
        Ok(())
    }

    /// How much of the noise that is left is taken out, 0 to 1. 0 switches noise removal off and shows what the renderer
    /// itself made; that is always kept, so both change at once and nothing is rendered again. The first clean picture comes
    /// after a moment, and new ones as the picture gets better.
    pub fn set_clean(&self, strength: f64) -> Result<()> {
        within("the strength of noise removal", strength, 0.0, 1.0)?;
        let mut state = self.shared.lock();
        state.strength = strength;
        state.to_develop = true;
        let ready = state.clean.as_ref().is_some_and(|clean| clean.scene == state.progress.scene && clean.whole);
        if strength > 0.0 && !ready && state.progress.activity == Activity::Finished {
            state.progress.activity = Activity::Cleaning;
        }
        drop(state);
        self.shared.rendered.notify_all();
        Ok(())
    }

    /// The newest picture. It may be of an older scene for a moment, see [`Picture::scene`].
    pub fn picture(&self) -> Option<Picture> {
        self.shared.lock().picture.clone()
    }

    pub fn progress(&self) -> Progress {
        self.shared.lock().progress.clone()
    }

    /// Stops after the step it is at, and goes on from there later. The first picture of a new scene comes all the same.
    pub fn set_paused(&self, paused: bool) {
        self.shared.lock().pause = paused;
        self.shared.wished.notify_all();
    }

    /// Waits until the picture of the newest scene is finished, but not longer than `most`. For tests and programs
    /// without a window.
    pub fn wait(&self, most: Duration) -> Progress {
        let until = Instant::now() + most.min(Duration::from_secs(1 << 30));
        let mut state = self.shared.lock();
        loop {
            let ready = matches!(state.progress.activity, Activity::Finished | Activity::Failed | Activity::Empty)
                && state.progress.scene == state.last_number
                && !state.to_develop
                && !state.developing
                && !state.to_tell;
            let left = until.saturating_duration_since(Instant::now());
            if ready || left.is_zero() {
                return state.progress.clone();
            }
            state = self.shared.told.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    fn stop(&self) {
        let mut state = self.shared.lock();
        state.close = true;
        state.wish = None;
        self.shared.newest.store(u64::MAX, Ordering::Relaxed);
        if let Some(cancel) = &state.cancel {
            cancel.abort();
        }
        drop(state);
        self.shared.wished.notify_all();
        self.shared.rendered.notify_all();
    }

    /// Ends the view and waits until its threads are gone.
    pub fn close(mut self) {
        self.stop();
        for thread in &mut self.threads {
            if let Some(thread) = thread.take() {
                let _ = thread.join();
            }
        }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Renderer {
    shared: Arc<Shared>,
    options: ViewOptions,
    threads: usize,
}

enum Next {
    Wish(Wish),
    Step,
    Close,
}

/// How coarse the first picture is, so that a part can be turned: as fine as goes in the time.
#[derive(Default)]
struct Pace {
    size: (u32, u32),
    divider: i32,
}

impl Pace {
    /// Seconds for one picture.
    const TIME: f64 = 1.0 / 12.0;
    /// Nothing can be made out if the long side has fewer pixels.
    const LEAST: u32 = 160;

    fn most(&self) -> i32 {
        (self.size.0.max(self.size.1) / Self::LEAST).max(1) as i32
    }

    fn divider(&mut self, size: (u32, u32)) -> i32 {
        if self.size != size {
            self.size = size;
            self.divider = self.most();
        }
        self.divider
    }

    /// One step after each picture. Not all of the time goes with the pixels, least of all on a card, so nothing is
    /// calculated far ahead.
    fn took(&mut self, seconds: f64) {
        let d = f64::from(self.divider);
        if seconds > 1.3 * Self::TIME {
            self.divider = (self.divider + 1).min(self.most());
        } else if self.divider > 1 && seconds * (d / (d - 1.0)).powi(2) < 1.1 * Self::TIME {
            self.divider -= 1;
        }
    }
}

#[test]
fn the_first_picture_is_as_fine_as_goes_in_the_time() {
    /* So long for a full picture, and so long whatever its size. */
    let end = |full: f64, always: f64| {
        let mut pace = Pace::default();
        for _ in 0..30 {
            let d = f64::from(pace.divider((1280, 720)));
            pace.took(always + full / (d * d));
        }
        pace.divider
    };
    assert_eq!([end(0.01, 0.01), end(0.3, 0.0), end(4.0, 0.0), end(90.0, 0.0), end(0.2, 0.05)], [1, 2, 7, 8, 4]);
    let mut pace = Pace::default();
    assert_eq!((pace.divider((100, 80)), pace.divider((1920, 1080))), (1, 12));
}

/// What a panic said.
pub(crate) fn panic_text(panic: Box<dyn std::any::Any + Send>) -> String {
    let text = panic.downcast_ref::<String>().cloned();
    text.or_else(|| panic.downcast_ref::<&str>().map(|text| text.to_string())).unwrap_or_else(|| "unknown".into())
}

impl Renderer {
    fn run(self) {
        /* Everything that is built. Gone after a mistake: then it is not known what is still right in it. */
        let mut run: Option<Run> = None;
        /* The scene that is drawn, and whether there is more to do for it. */
        let mut number = 0;
        let mut working = false;
        /* Takes the noise out of the coarse pictures, before anybody sees them. */
        let mut cleaner = Cleaner::new(false, self.threads);
        let mut pace = Pace::default();
        loop {
            match self.next(run.as_mut().filter(|_| working)) {
                Next::Close => return,
                Next::Wish(wish) => {
                    number = wish.number;
                    working = self.guard(number, &mut run, |run| {
                        let run = run.get_or_insert_with(|| Run::new(true, true, self.threads));
                        let mut state = self.shared.lock();
                        state.cancel = Some(run.cancel());
                        run.clean_coarse((state.strength > 0.0).then(|| pace.divider(wish.size)));
                        drop(state);
                        let quality = Quality {
                            width: wish.size.0 as i32,
                            height: wish.size.1 as i32,
                            samples: self.options.samples as i32,
                            noise: self.options.noise as f32,
                            interactive: true,
                        };
                        run.begin(&wish.scene, quality)?;
                        Ok(true)
                    });
                }
                Next::Step => {
                    working = self.guard(number, &mut run, |run| {
                        let run = run.as_mut().expect("there is something to do");
                        let begin = Instant::now();
                        let step = run.step(false)?;
                        /* The coarse pictures and the first one at full size, before anybody sees them. Here the card is free
                         * for it; the thread that cleans the later ones often finds it at work. */
                        let mut clean = None;
                        if let Step::Did(Some(light)) = &step
                            && light.guides.is_some()
                        {
                            let state = self.shared.lock();
                            let first = !state.shown;
                            let had = state.clean.as_ref().is_some_and(|clean| clean.scene == number && !clean.light.coarse);
                            let wanted = state.strength > 0.0 && !had;
                            drop(state);
                            /* The first one is always made to its end, as it is drawn to its end. */
                            let go_on = || {
                                let newest = self.shared.newest.load(Ordering::Relaxed);
                                newest == number || first && newest != u64::MAX
                            };
                            if wanted && go_on() {
                                clean = cleaner.clean(light, &go_on)?;
                                if first {
                                    pace.took(begin.elapsed().as_secs_f64());
                                }
                            }
                        }
                        let mut state = self.shared.lock();
                        if run.cancel().is_requested() {
                            /* What there is is not whole. A wish is there, or the end. */
                            return Ok(true);
                        }
                        let (done, elapsed) = run.progress();
                        let more = !matches!(step, Step::Finished);
                        state.progress = Progress {
                            activity: if more { Activity::Rendering } else { Activity::Cleaning },
                            scene: number,
                            samples: (done * f64::from(self.options.samples)).round() as u32,
                            of: self.options.samples,
                            elapsed: Duration::from_secs_f64(elapsed),
                            left: if more { time_left(done, elapsed) } else { Some(Duration::ZERO) },
                            error: None,
                        };
                        state.to_tell |= !more;
                        if let Step::Did(Some(light)) = step {
                            let clear = run.engine().scene.background.transparent;
                            let light = Arc::new(light);
                            if let Some(pixels) = clean {
                                let (light, pixels) = (light.clone(), Arc::new(pixels));
                                state.clean = Some(Clean { scene: number, light, pixels, clear, whole: false });
                                state.to_develop = true;
                            }
                            state.light = Some((number, light, clear));
                            /* A clean picture is only followed by a cleaner one. */
                            let clean = state.clean.as_ref().is_some_and(|clean| clean.scene == number);
                            state.to_develop |= !clean || state.strength == 0.0;
                            state.shown = true;
                        }
                        drop(state);
                        self.shared.rendered.notify_all();
                        Ok(more)
                    });
                }
            }
        }
    }

    /// What to do now. Waits if there is nothing.
    fn next(&self, mut run: Option<&mut Run>) -> Next {
        let mut paused: Option<Instant> = None;
        let mut state = self.shared.lock();
        loop {
            if state.close {
                return Next::Close;
            }
            let pause = state.pause && state.shown;
            /* A scene that was begun gives a picture before the next one is taken. */
            if run.is_none() || state.shown {
                if let Some(wish) = state.wish.take() {
                    state.shown = false;
                    if let Some(cancel) = &state.cancel {
                        cancel.clear();
                    }
                    state.progress = Progress {
                        activity: Activity::Preparing,
                        scene: wish.number,
                        of: self.options.samples,
                        ..NOTHING_YET
                    };
                    return Next::Wish(wish);
                }
                if let Some(run) = &mut run
                    && !pause
                {
                    if let Some(since) = paused {
                        run.paused(since.elapsed());
                    }
                    return Next::Step;
                }
            } else {
                return Next::Step;
            }
            if run.is_some() && paused.is_none() {
                paused = Some(Instant::now());
                state.progress.activity = Activity::Paused;
                state.to_tell = true;
                self.shared.rendered.notify_all();
            }
            state = self.shared.wished.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Does something with what is built. After an error nothing of it is left, and the caller hears of it.
    fn guard(&self, number: u64, run: &mut Option<Run>, work: impl FnOnce(&mut Option<Run>) -> Result<bool>) -> bool {
        let done = catch_unwind(AssertUnwindSafe(|| work(run)));
        let error = match done {
            Ok(Ok(more)) => return more,
            Ok(Err(error)) => error,
            Err(panic) => Error::Internal(panic_text(panic)),
        };
        *run = None;
        let mut state = self.shared.lock();
        state.cancel = None;
        state.progress = Progress { activity: Activity::Failed, scene: number, error: Some(error), ..NOTHING_YET };
        state.to_tell = true;
        drop(state);
        self.shared.rendered.notify_all();
        false
    }
}

/// The second thread: light to colours, and the calls to the program.
fn develop(shared: &Shared, threads: usize, on_news: &(impl Fn() + Send)) {
    let mut developer: Option<(Look, Developer)> = None;
    loop {
        let mut state = shared.lock();
        while !state.close && !state.to_tell && !(state.to_develop && state.light.is_some()) {
            /* A look without light is nothing to wait for. */
            state.to_develop &= state.light.is_some();
            shared.told.notify_all();
            state = shared.rendered.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
        if state.close {
            drop(state);
            shared.told.notify_all();
            return;
        }
        let (look, strength) = (state.look, state.strength);
        let newest = state.light.as_ref().map(|(scene, light, clear)| (*scene, light.clone(), None, *clear));
        let clean = state.clean.as_ref().filter(|clean| strength > 0.0 && newest.as_ref().is_some_and(|n| n.0 == clean.scene));
        let clean = clean.map(|clean| (clean.scene, clean.light.clone(), Some(clean.pixels.clone()), clean.clear));
        let work = if state.to_develop { clean.or(newest) } else { None };
        state.developing = work.is_some();
        (state.to_develop, state.to_tell) = (false, false);
        drop(state);

        if let Some((scene, light, clean, clear)) = work {
            if developer.as_ref().is_none_or(|(other, _)| *other != look) {
                developer = Some((look, Developer::new(&look)));
            }
            let (_, developer) = developer.as_ref().expect("made above");
            let noisy = light.linear.clone();
            let picture = Picture {
                width: light.width,
                height: light.height,
                samples: light.samples,
                scene,
                clear,
                look,
                linear: noisy.clone(),
                noisy: noisy.clone(),
                clean: None,
                strength,
                srgb: Default::default(),
                seen: None,
            };
            let picture = picture.lit(Light { noisy, clean, strength }, developer, threads);
            let mut state = shared.lock();
            state.picture = Some(picture);
            state.developing = false;
        }
        shared.told.notify_all();
        /* A mistake in the program must not end the view. */
        let _ = catch_unwind(AssertUnwindSafe(on_news));
    }
}

/// Cleaning takes the processor away from rendering, so it rests this many times as long as it took. (Cycles instead cleans
/// at certain numbers of samples.)
const REST: u32 = 4;

/// The third thread: takes the noise out, now and then while the picture gets better, and as well as possible at the end.
fn clean(shared: &Shared, threads: usize) {
    let (mut quick, mut thorough) = (Cleaner::new(false, threads), Cleaner::new(true, threads));
    let mut rest_until = Instant::now();
    let mut state = shared.lock();
    loop {
        if state.close {
            return;
        }
        let number = state.progress.scene;
        let last = state.progress.activity == Activity::Cleaning;
        let done = state.clean.as_ref().filter(|clean| clean.scene == number && !clean.light.coarse).map(|clean| (clean.light.samples, clean.whole));
        let light = state.light.clone().filter(|(scene, light, _)| *scene == number && !light.coarse && light.guides.is_some());
        if last && (state.strength == 0.0 || done.is_some_and(|(_, whole)| whole) || light.is_none()) {
            state.progress.activity = Activity::Finished;
            state.to_tell = true;
            shared.rendered.notify_all();
            shared.told.notify_all();
            continue;
        }
        let light = light.filter(|(_, light, _)| {
            last || state.strength > 0.0
                && done.is_none_or(|(samples, _)| samples < light.samples)
        });
        let Some((_, light, clear)) = light else {
            state = shared.rendered.wait(state).unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        let rest = rest_until.saturating_duration_since(Instant::now());
        if !last && !rest.is_zero() && done.is_some() {
            state = shared.rendered.wait_timeout(state, rest).unwrap_or_else(PoisonError::into_inner).0;
            continue;
        }
        drop(state);

        let begin = Instant::now();
        let cleaner = if last { &mut thorough } else { &mut quick };
        let go_on = || shared.newest.load(Ordering::Relaxed) == number;
        let result = catch_unwind(AssertUnwindSafe(|| cleaner.clean(&light, &go_on)));
        rest_until = Instant::now() + begin.elapsed() * REST;
        let result = result.unwrap_or_else(|panic| Err(Error::Internal(panic_text(panic))));

        state = shared.lock();
        match result {
            Ok(Some(pixels)) => {
                state.clean = Some(Clean { scene: number, light, pixels: Arc::new(pixels), clear, whole: last });
                state.to_develop = true;
                shared.rendered.notify_all();
            }
            /* A newer scene is on its way, or the end. */
            Ok(None) => {
                if shared.newest.load(Ordering::Relaxed) != number && state.progress.scene == number && !state.close {
                    state = shared.rendered.wait(state).unwrap_or_else(PoisonError::into_inner);
                }
            }
            Err(error) => {
                /* The picture with noise is still right, and is shown. */
                state.strength = 0.0;
                state.progress.error = Some(error);
                state.to_develop = true;
                state.to_tell = true;
                shared.rendered.notify_all();
            }
        }
    }
}
