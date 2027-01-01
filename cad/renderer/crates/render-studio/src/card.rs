/* SPDX-License-Identifier: Apache-2.0 */

//! Rendering on a graphics card, see docs/CARD.md. `RENDER_CARD=kernel.ptx` takes another program than the one that is built
//! in.

use std::cell::Cell;
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use render_cuda::{Band, Card, Job, Networks, PROGRAM, Scene};
use render_denoise::cpu::Eight;
use render_denoise::engine::{Engine, Trouble};
use render_denoise::weights::Weights;
use render_kernel::svm::svm::card_cannot;
use render_scene::util::image_io::inflate_zlib;
use render_session::path_trace_work_cpu::RenderSamples;

use crate::view::panic_text;

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn built_in() -> Result<String, String> {
    /* A gzip file without a name inside: ten bytes, the packed data, the check sum and the size. */
    let (rest, size) = PROGRAM.split_last_chunk::<4>().unwrap();
    let mut zlib = vec![0x78, 0x9c];
    zlib.extend(&rest[10..rest.len() - 4]);
    let program = inflate_zlib(&zlib, u32::from_le_bytes(*size) as usize).map_err(|error| error.to_string())?;
    String::from_utf8(program).map_err(|error| error.to_string())
}

/// Where the driver's translation of the program stays: a folder of this user for things that can be made again.
fn keep() -> Option<PathBuf> {
    let folder = |name| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let cache = if cfg!(windows) {
        folder("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|home| home.join("Library/Caches"))
    } else {
        folder("XDG_CACHE_HOME").or_else(|| Some(folder("HOME")?.join(".cache")))
    };
    Some(cache?.join("falkonda-render"))
}

#[test]
fn the_built_in_program_is_whole() {
    let program = built_in().unwrap();
    assert!(program.starts_with(".version") && program.ends_with("}\n"));
    for name in ["globals_size", "prepare", "render", "convolve_step"] {
        assert!(program.contains(&format!(".visible .entry {name}(")), "{name}");
    }
}

/// What is known about the graphics card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardState {
    /// Nobody has looked yet, or it is switched off.
    Off,
    /// It is being made ready, which takes about half a minute the first time. Until then the processor does the work.
    Preparing,
    /// It renders. The name of the card.
    Ready(String),
    /// There is none that can do it.
    Missing,
    /// Something went wrong, and the processor does the work until the program starts anew.
    Failed(String),
}

static STATE: Mutex<CardState> = Mutex::new(CardState::Off);
static WANTED: AtomicBool = AtomicBool::new(false);
/// The card with the last scene. It stays while the program runs, for it takes a while to get it ready.
static READY: Mutex<Option<Held>> = Mutex::new(None);
/// Whether the card took the noise out the last time, or why not.
static CLEANED: Mutex<Option<Result<(), String>>> = Mutex::new(None);

struct Held {
    scene: Scene,
    /// `None` after they failed once.
    networks: Option<Networks>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether pictures are to be rendered on the graphics card, if there is one that can do it. It comes in as soon as it is
/// ready, also into a picture that is being rendered. Such pictures are not equal bit for bit to those of the processor.
///
/// Say `false` when no pictures are needed any more: a card that is held cannot sleep, and needs power.
pub fn use_card(yes: bool) {
    WANTED.store(yes, Relaxed);
    if yes {
        if *lock(&STATE) == CardState::Off {
            prepare();
        }
    } else if let Ok(mut ready) = READY.try_lock() {
        /* Else a picture is on the card just now, and lets go of it itself. */
        let_go(&mut ready);
    }
}

fn let_go(ready: &mut Option<Held>) {
    if ready.take().is_some() {
        *lock(&STATE) = CardState::Off;
    }
}

pub fn card_state() -> CardState {
    if WANTED.load(Relaxed) { lock(&STATE).clone() } else { CardState::Off }
}

fn prepare() {
    *lock(&STATE) = CardState::Preparing;
    let work = || {
        let open = || -> Result<Option<Card>, String> {
            let program = match std::env::var_os("RENDER_CARD") {
                Some(path) => read(Path::new(&path))?,
                None => built_in()?,
            };
            Card::open(&program, keep().as_deref()).transpose()
        };
        /* Nobody may wait for ever for a card whose thread is gone. */
        let opened = catch_unwind(open).unwrap_or_else(|panic| Err(panic_text(panic)));
        let state = match opened {
            Ok(Some(card)) => {
                let name = card.name.clone();
                let mut ready = lock(&READY);
                let card = Arc::new(card);
                *ready = Some(Held { scene: Scene::new(card.clone()), networks: Some(Networks::new(card)) });
                *lock(&STATE) = CardState::Ready(name);
                if !WANTED.load(Relaxed) {
                    let_go(&mut ready);
                }
                return;
            }
            Ok(None) => CardState::Missing,
            Err(error) => CardState::Failed(error),
        };
        *lock(&STATE) = state;
    };
    if let Err(error) = std::thread::Builder::new().name("graphics card".into()).spawn(work) {
        *lock(&STATE) = CardState::Failed(error.to_string());
    }
}

/// Whether the card took the noise out of the last picture, or why not. `None`: it was not asked.
pub fn card_cleaned() -> Option<Result<(), String>> {
    lock(&CLEANED).clone()
}

/// Takes the noise out on the card.
pub(crate) struct Cleaning;

impl Engine for Cleaning {
    fn run(
        &self,
        weights: Weights,
        size: (usize, usize),
        input: &[Eight],
        result: &mut [Eight],
        done: &(dyn Fn(f64) -> bool + Sync),
    ) -> Result<(), Trouble> {
        let mut work = || {
            let failed = |why: &str| Err(Trouble::Failed(why.into()));
            if !WANTED.load(Relaxed) {
                return failed("switched off");
            }
            /* The processor can do it while a picture is on the card. */
            let Ok(mut ready) = READY.try_lock() else { return failed("busy") };
            let Some(held) = &mut *ready else { return failed("not ready") };
            let Some(networks) = &mut held.networks else { return failed("failed before") };
            let end = networks.run(weights, size, input, result, done);
            if matches!(end, Err(Trouble::Failed(_))) {
                held.networks = None;
            }
            if !WANTED.load(Relaxed) {
                let_go(&mut ready);
            }
            end
        };
        let end = work();
        match &end {
            Ok(()) => *lock(&CLEANED) = Some(Ok(())),
            Err(Trouble::Failed(error)) => *lock(&CLEANED) = Some(Err(error.clone())),
            Err(Trouble::Cancelled) => {}
        }
        end
    }
}

#[test]
fn it_is_known_when_the_processor_took_the_noise_out() {
    *lock(&CLEANED) = Some(Ok(()));
    let end = Cleaning.run(Weights::AlbLarge, (16, 16), &[], &mut [], &|_| true);
    assert_eq!(end, Err(Trouble::Failed("switched off".into())));
    assert_eq!(card_cleaned(), Some(Err("switched off".into())));
}

pub(crate) fn samples() -> RenderSamples {
    /// About as many pixels as a large card does at once.
    const MOST: usize = 1 << 16;
    const FEWEST: usize = 1 << 14;
    /* What the card does of everything. A guess at first, then measured. */
    let mut share_before = 0.75;

    Box::new(move |kg, params, samples, pixels, cancel| {
        if !WANTED.load(Relaxed) {
            return Ok(());
        }
        /* Another picture may be on the card just now. */
        let Ok(mut ready) = READY.try_lock() else { return Ok(()) };
        if ready.is_none() || card_cannot(kg).is_some() {
            return Ok(());
        }
        let mut held = ready.take().unwrap();
        let scene = &mut held.scene;
        let mut run = || {
            let begin = Instant::now();
            scene.update(kg)?;
            let width = params.width as usize;
            let range = samples.start_sample as u32..(samples.start_sample + samples.num_samples) as u32;
            let share = Cell::new(share_before);
            let next = |has| {
                let (first, buffer) = pixels.next_rows(width, share.get(), has, FEWEST, MOST)?;
                let job = Job {
                    width: params.width as u32,
                    height: (buffer.len() / params.pass_stride as usize / width) as u32,
                    full_x: params.full_x,
                    full_y: params.full_y + (first / width) as i32,
                    offset: params.offset - first as i32,
                    stride: params.stride,
                    pass_stride: params.pass_stride as u32,
                    sample_offset: samples.sample_offset as u32,
                };
                Some(Band { first, job, buffer })
            };
            let mut all = 0;
            let done = |count| {
                all += count;
                /* The processor has done `others` in the same time. */
                let others = pixels.given_from_start();
                let measured = all as f64 / (all + others) as f64;
                if begin.elapsed().as_secs_f64() > 0.02 {
                    share.set((0.5 * (share.get() + measured)).clamp(0.1, 0.98));
                }
            };
            let result = scene.render(range, next, done, || !cancel.is_requested());
            share_before = share.get();
            if let Err((error, bands)) = result {
                for band in bands {
                    pixels.give_back(band.first, band.buffer);
                }
                return Err(error);
            }
            Ok(())
        };
        let done = run();
        match &done {
            Ok(()) => {
                *ready = Some(held);
                if !WANTED.load(Relaxed) {
                    let_go(&mut ready);
                }
            }
            Err(error) => *lock(&STATE) = CardState::Failed(error.clone()),
        }
        done
    })
}
