/* SPDX-License-Identifier: Apache-2.0 */

//! One picture after the other, step by step, on the thread of the caller. The view and the final picture both use it.

use std::sync::Arc;
use std::time::Instant;

use render_kernel::types::PASS_COMBINED;
use render_scene::pass::PassMode;
use render_scene::scene::pass::PASS_MODE_DENOISED;
use render_session::buffers::{BufferParams, BufferPass};
use render_session::path_trace::PathTrace;
use render_session::path_trace_work_cpu::Cancel;
use render_session::render_scheduler::{RenderScheduler, SchedulerParams};

use crate::engine::{ALBEDO, Engine, NORMAL, PLACES, Quality};
use crate::error::{Error, Result};
use crate::plan::Plan;
use crate::scene::Scene;

pub(crate) struct Run {
    engine: Engine,
    path_trace: PathTrace,
    quality: Quality,
    /// When the first sample at full size began, less the pauses.
    began: Option<Instant>,
    guides: bool,
    places: bool,
    /// How coarse the first picture is, if somebody takes the noise out of it.
    clean_coarse: Option<i32>,
}

/// Drawn of a picture that is not finished yet, or is.
pub(crate) struct Drawn {
    pub width: usize,
    pub height: usize,
    pub samples: u32,
    pub linear: Arc<Vec<[f32; 4]>>,
    /// Smaller than it was asked for, to have something at once.
    pub coarse: bool,
    /// Only for somebody who takes the noise out.
    pub guides: Option<Guides>,
    /// Only for a film.
    pub places: Option<Vec<[f32; 3]>>,
}

/// Of the surface that each pixel shows, three numbers each. They have noise too.
pub(crate) struct Guides {
    pub albedo: Vec<f32>,
    pub normal: Vec<f32>,
}

pub(crate) enum Step {
    /// Something was done, and there may be a new picture.
    Did(Option<Drawn>),
    Finished,
}

impl Run {
    /// `guides`: also what noise removal needs. It changes nothing in the picture itself.
    pub fn new(interactive: bool, guides: bool, threads: usize) -> Self {
        let params = SchedulerParams { background: !interactive, ..Default::default() };
        let mut path_trace = PathTrace::new(RenderScheduler::new(params), threads);
        path_trace.set_card(Some(crate::card::samples()));
        Run {
            engine: Engine::new(interactive, guides),
            path_trace,
            quality: Quality { width: 1, height: 1, samples: 1, noise: 0.0, interactive },
            began: None,
            guides,
            places: false,
            clean_coarse: None,
        }
    }

    /// One that also tells where the points of the parts are that one sees. It changes nothing in the pictures.
    pub fn film(guides: bool, threads: usize) -> Self {
        let mut run = Run::new(false, guides, threads);
        run.engine.add_places();
        run.places = true;
        run
    }

    /// From the next `begin` on, the first picture has one pixel for so many in each direction, one sample, and guides: for
    /// somebody who takes the noise out of it.
    pub fn clean_coarse(&mut self, divider: Option<i32>) {
        self.clean_coarse = divider.filter(|_| self.guides);
        self.path_trace.render_scheduler.set_clean_navigation(self.clean_coarse);
    }

    pub fn cancel(&self) -> Cancel {
        self.path_trace.cancel()
    }

    /// Everything until the first ray can be sent. After an error only a new `Run` is of use.
    pub fn begin(&mut self, scene: &Scene, quality: Quality) -> Result<()> {
        self.quality = quality;
        self.began = None;
        self.engine.update(Plan::new(scene, quality.width, quality.height)?, quality)?;

        let scene = &mut self.engine.scene;
        let mut params = BufferParams::whole(quality.width, quality.height);
        params.set_passes(scene.passes.iter().map(|pass| BufferPass {
            type_: pass.r#type,
            mode: if pass.mode == PASS_MODE_DENOISED { PassMode::DENOISED } else { PassMode::NOISY },
            name: pass.name.to_string(),
            include_albedo: pass.include_albedo,
            lightgroup: pass.lightgroup.to_string(),
            ..Default::default()
        }));
        params.exposure = scene.film.exposure;
        params.use_approximate_shadow_catcher = scene.film.use_approximate_shadow_catcher;
        params.use_transparent_background = scene.background.transparent;

        let adaptive = scene.integrator.get_adaptive_sampling();
        let adaptive = render_session::adaptive_sampling::AdaptiveSampling {
            use_: adaptive.use_,
            adaptive_step: adaptive.adaptive_step,
            min_samples: adaptive.min_samples,
            threshold: adaptive.threshold,
        };
        self.path_trace.setup(&params, quality.samples, adaptive);

        let scene = &self.engine.scene;
        let images = scene.dscene.image_bytes();
        let kg = scene.dscene.kernel_globals(&images);
        self.path_trace.check(&kg).map_err(|error| Error::Unsupported(error.to_string()))
    }

    /// `finish`: this is the last step, there will be no other.
    pub fn step(&mut self, finish: bool) -> Result<Step> {
        let mut work = self.path_trace.render_scheduler.get_render_work();
        if finish {
            self.path_trace.render_scheduler.render_work_reschedule_on_cancel(&mut work);
        }
        if !work.is_any() {
            return Ok(Step::Finished);
        }
        if work.resolution_divider == 1 && self.began.is_none() {
            self.began = Some(Instant::now());
        }
        let (width, height) = self.path_trace.camera_resolution(&work);
        let scene = &mut self.engine.scene;
        scene.update_camera_resolution(width, height).map_err(|error| Error::Unsupported(error.to_string()))?;
        let images = scene.dscene.image_bytes();
        let kg = scene.dscene.kernel_globals(&images);
        let mut light = None;
        let coarse = work.resolution_divider != 1;
        let guides = self.guides && (!coarse || self.clean_coarse.is_some());
        let places = self.places;
        self.path_trace.render(&kg, work, |path_trace, _| light = Some(read(path_trace, coarse, guides, places)));
        Ok(Step::Did(light.transpose()?))
    }

    /// How much is done, from 0 to 1, and for how long it has been going on. By the number of samples, so with a noise
    /// threshold there is less to do than it says.
    pub fn progress(&self) -> (f64, f64) {
        let Some(began) = self.began else { return (0.0, 0.0) };
        let samples = self.path_trace.get_num_samples_in_buffer();
        (f64::from(samples) / f64::from(self.quality.samples.max(1)), began.elapsed().as_secs_f64())
    }

    /// Time that does not count.
    pub fn paused(&mut self, time: std::time::Duration) {
        self.began = self.began.map(|began| began + time);
    }

    /// The numbers of all passes, as the original writes them: sums over all samples, the first row at the bottom.
    #[cfg(test)]
    pub fn buffer(&self) -> (usize, &[f32]) {
        let params = self.path_trace.effective_params();
        (params.pass_stride as usize, &self.path_trace.buffers().buffer)
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }
}

fn read(path_trace: &PathTrace, coarse: bool, guides: bool, places: bool) -> Result<Drawn> {
    let params = path_trace.effective_params();
    let (width, height) = (params.width as usize, params.height as usize);
    let pass = |name: &str, channels: usize| -> Result<Vec<f32>> {
        let mut data = vec![0.0f32; width * height * channels];
        path_trace
            .get_pass_pixels(name, channels as i32, &mut data)
            .map_err(|error| Error::Internal(error.to_string()))?;
        /* The first row is at the bottom. */
        let row = width * channels;
        for y in 0..height / 2 {
            let (above, below) = data.split_at_mut((height - 1 - y) * row);
            above[y * row..][..row].swap_with_slice(&mut below[..row]);
        }
        Ok(data)
    };
    debug_assert!(params.find_pass_by_name("combined").is_some_and(|pass| pass.type_ == PASS_COMBINED));
    let linear = pass("combined", 4)?.as_chunks::<4>().0.to_vec();
    let guides = if guides { Some(Guides { albedo: pass(ALBEDO, 3)?, normal: pass(NORMAL, 3)? }) } else { None };
    let places = if places { Some(pass(PLACES, 3)?.as_chunks::<3>().0.to_vec()) } else { None };
    let samples = path_trace.get_num_samples_in_buffer().max(0) as u32;
    Ok(Drawn { width, height, samples, linear: Arc::new(linear), coarse, guides, places })
}
