/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `integrator/path_trace.cpp`, of the reading of passes in `integrator/path_trace_tile.cpp`, and of the main loop in
//! `session/session.cpp`.
//!
//! Left out: denoiser, path guiding, several devices and tiles on the disk. What the scheduler asks for is done step by
//! step in the order of the original.

use render_kernel::globals::KernelGlobals;
use render_kernel::types::*;
use render_math::Half4;
use render_scene::pass::*;

use crate::adaptive_sampling::AdaptiveSampling;
use crate::buffers::*;
use crate::pass_accessor::*;
use crate::path_trace_work_cpu::*;
use crate::render_scheduler::*;

/// Why a picture cannot be rendered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// The scene needs something that this renderer does not have.
    Unsupported(&'static str),
    /// The kernel data and the buffer do not belong together.
    Mismatch(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderError::Unsupported(what) => write!(f, "this renderer does not support {what}"),
            RenderError::Mismatch(what) => write!(f, "scene and picture do not belong together: {what}"),
        }
    }
}

impl std::error::Error for RenderError {}

pub struct PathTrace {
    pub render_scheduler: RenderScheduler,
    path_trace_work_: PathTraceWorkCPU,

    /// Parameters of the picture at its full resolution.
    big_tile_params_: BufferParams,

    /// The resolution that the buffer is set to.
    resolution_divider: i32,
    need_reset_params: bool,
}

impl PathTrace {
    /// Lets a graphics card add the samples. If it fails once, the processor goes on; `card_error` says why.
    pub fn set_card(&mut self, card: Option<RenderSamples>) {
        self.path_trace_work_.card = card;
    }

    pub fn card_error(&self) -> Option<&str> {
        self.path_trace_work_.card_error.as_deref()
    }

    /// `threads`: 0 for as many as the computer has.
    pub fn new(render_scheduler: RenderScheduler, threads: usize) -> Self {
        PathTrace {
            render_scheduler,
            path_trace_work_: PathTraceWorkCPU::new(threads),
            big_tile_params_: BufferParams::default(),
            resolution_divider: 0,
            need_reset_params: true,
        }
    }

    /// Begins from the first sample. `params` have their passes and offsets already (`BufferParams::set_passes`).
    pub fn reset(&mut self, params: &BufferParams) {
        if self.big_tile_params_.modified(params) {
            self.need_reset_params = true;
        }
        self.big_tile_params_ = params.clone();
        self.render_scheduler.reset(params);
    }

    /// Stops `render` from another thread.
    pub fn cancel(&self) -> Cancel {
        self.path_trace_work_.cancel.clone()
    }

    /// The buffer; only the pixels of `effective_params` are in use.
    pub fn buffers(&self) -> &RenderBuffers {
        &self.path_trace_work_.buffers
    }

    /// Size and place of the picture at the resolution that was rendered last.
    pub fn effective_params(&self) -> &BufferParams {
        &self.path_trace_work_.effective_buffer_params
    }

    pub fn get_num_samples_in_buffer(&self) -> i32 {
        self.render_scheduler.get_num_rendered_samples()
    }

    /// Size that the camera must be set to (`scene->update_camera_resolution`) before this work is rendered.
    pub fn camera_resolution(&self, render_work: &RenderWork) -> (i32, i32) {
        let resolution = render_work.resolution_divider as f32;
        let params = &self.big_tile_params_;
        (
            ((params.full_width as f32 / resolution) as i32).max(1),
            ((params.full_height as f32 / resolution) as i32).max(1),
        )
    }

    /// Renders a picture that is not shown at lower resolutions first, from the first sample to its end or until it is
    /// cancelled. `update` is called when there is something new to show or, with `tile_write`, when the picture is ready.
    pub fn run(
        &mut self,
        kg: &KernelGlobals,
        mut update: impl FnMut(&PathTrace, &RenderWork),
    ) -> Result<(), RenderError> {
        self.check(kg)?;
        loop {
            let mut render_work = self.render_scheduler.get_render_work();
            let did_cancel = self.path_trace_work_.cancel.is_requested();
            if !render_work.is_any() && (!did_cancel || self.render_scheduler.is_background()) {
                return Ok(());
            }
            if did_cancel {
                self.render_scheduler.render_work_reschedule_on_cancel(&mut render_work);
                if !render_work.is_any() {
                    return Ok(());
                }
            }
            self.render(kg, render_work, &mut update);
            if did_cancel {
                return Ok(());
            }
        }
    }

    /// Whether this renderer can render the scene into this buffer.
    pub fn check(&self, kg: &KernelGlobals) -> Result<(), RenderError> {
        if let Some(what) = render_kernel::support::unsupported(kg) {
            return Err(RenderError::Unsupported(what));
        }
        if kg.data.bake.use_ != 0 {
            return Err(RenderError::Unsupported("baking"));
        }
        if kg.data.integrator.use_guiding != 0 {
            return Err(RenderError::Unsupported("path guiding"));
        }
        let mismatch = |what: String| Err(RenderError::Mismatch(what));
        let params = &self.big_tile_params_;
        let film = &kg.data.film;
        if film.pass_stride != params.pass_stride {
            return mismatch(format!(
                "a pixel has {} numbers in the scene and {} in the picture",
                film.pass_stride, params.pass_stride
            ));
        }
        if params.width <= 0 || params.height <= 0 {
            return mismatch(format!("the picture has {}x{} pixels", params.width, params.height));
        }
        if self.render_scheduler.get_adaptive_sampling().use_
            && (film.pass_adaptive_aux_buffer == PASS_UNUSED || film.pass_sample_count == PASS_UNUSED)
        {
            return mismatch("adaptive sampling needs the passes adaptive_aux_buffer and sample_count".into());
        }
        Ok(())
    }

    /// `render_pipeline`: does one step of the scheduler. The scene must have passed `check`.
    pub fn render(
        &mut self,
        kg: &KernelGlobals,
        mut render_work: RenderWork,
        update: impl FnOnce(&PathTrace, &RenderWork),
    ) {
        /* `PathTrace::render`: the buffer stays as it is. */
        if self.is_abort() {
            return;
        }

        self.render_scheduler.set_need_schedule_cryptomatte(kg.data.film.cryptomatte_passes != 0);

        self.render_scheduler.report_work_begin(&render_work);

        self.init_render_buffers(&render_work);

        /* Reset sample limit. */
        self.render_scheduler.set_limit_samples_per_update(0);

        let has_volume = kg.data.integrator.use_volumes != 0;
        if has_volume {
            let num_rendered_samples = self.render_scheduler.get_num_rendered_samples() as u32;
            let limit = render_math::next_power_of_two(num_rendered_samples) - num_rendered_samples;
            self.render_scheduler.set_limit_samples_per_update(limit as i32);
        }

        self.path_trace(kg, &render_work);
        if self.is_abort() {
            return;
        }

        self.adaptive_sample(kg, &mut render_work);
        if self.is_abort() {
            return;
        }

        if render_work.cryptomatte_postprocess {
            self.path_trace_work_.cryptomatte_postproces(kg);
        }
        if self.is_abort() {
            return;
        }

        self.denoise_volume_guiding_buffers(kg, &render_work, has_volume);
        if self.is_abort() {
            return;
        }

        if render_work.tile_write || render_work.display_update {
            let start_time = self.render_scheduler.time_dt();
            update(self, &render_work);
            let time = self.render_scheduler.time_dt() - start_time;
            if render_work.display_update {
                self.render_scheduler.report_display_update_time(&render_work, time);
            }
        }
    }

    fn is_abort(&self) -> bool {
        self.path_trace_work_.cancel.is_abort()
    }

    fn init_render_buffers(&mut self, render_work: &RenderWork) {
        if self.need_reset_params {
            self.path_trace_work_.buffers.reset(&self.big_tile_params_);
        }
        if self.need_reset_params || self.resolution_divider != render_work.resolution_divider {
            self.path_trace_work_.effective_buffer_params =
                scale_buffer_params(&self.big_tile_params_, render_work.resolution_divider as f32);
        }
        self.resolution_divider = render_work.resolution_divider;
        self.need_reset_params = false;

        /* Handle initialization scheduled by the render scheduler. */
        if render_work.init_render_buffers {
            self.path_trace_work_.buffers.zero();
        }
    }

    fn path_trace(&mut self, kg: &KernelGlobals, render_work: &RenderWork) {
        if render_work.path_trace.num_samples == 0 {
            return;
        }

        let start_time = self.render_scheduler.time_dt();

        self.path_trace_work_.render_samples(kg, render_work.path_trace);

        self.render_scheduler.report_path_trace_occupancy(render_work, 1.0);

        let time = self.render_scheduler.time_dt() - start_time;
        let is_cancelled = self.path_trace_work_.cancel.is_requested();
        self.render_scheduler.report_path_trace_time(render_work, time, is_cancelled);
    }

    fn adaptive_sample(&mut self, kg: &KernelGlobals, render_work: &mut RenderWork) {
        if !render_work.adaptive_sampling.filter {
            return;
        }

        let mut did_reschedule_on_idle = false;

        loop {
            let start_time = self.render_scheduler.time_dt();

            let num_active_pixels = self.path_trace_work_.adaptive_sampling_converge_filter_count_active(
                kg,
                render_work.adaptive_sampling.threshold,
                render_work.adaptive_sampling.reset,
            );

            let time = self.render_scheduler.time_dt() - start_time;
            let is_cancelled = self.path_trace_work_.cancel.is_requested();
            self.render_scheduler.report_adaptive_filter_time(render_work, time, is_cancelled);

            if num_active_pixels == 0 {
                if !self.render_scheduler.render_work_reschedule_on_converge(render_work) {
                    break;
                }
            } else if did_reschedule_on_idle {
                break;
            } else if num_active_pixels < 128 * 128 {
                /* NOTE: The hardcoded value of 128^2 is more of an empirical value to keep GPU busy so that
                 * there is no performance loss from the progressive noise floor feature. */
                if !self.render_scheduler.render_work_reschedule_on_idle(render_work) {
                    break;
                }
                did_reschedule_on_idle = true;
            } else {
                break;
            }
        }
    }

    fn denoise_volume_guiding_buffers(&mut self, kg: &KernelGlobals, render_work: &RenderWork, has_volume: bool) {
        if !has_volume || !render_work.volume_guiding_denoise {
            return;
        }

        let start_time = self.render_scheduler.time_dt();
        self.path_trace_work_.denoise_volume_guiding_buffers(kg);
        let time = self.render_scheduler.time_dt() - start_time;
        self.render_scheduler.report_volume_guiding_denoise_time(render_work, time);
    }

    /// `PathTraceTile::get_pass_pixels`: the pixels of a pass of the finished picture as numbers, by the name of the pass.
    /// `pixels` has room for `num_channels` numbers for each pixel of `effective_params`, the first row is at the bottom.
    pub fn get_pass_pixels(&self, pass_name: &str, num_channels: i32, pixels: &mut [f32]) -> Result<(), PassError> {
        let params = self.effective_params();
        let pass = params.find_pass_by_name(pass_name).ok_or(PassError::Missing(PASS_NONE))?;
        let accessor = self.accessor(self.noisy_if_not_denoised(pass)?)?;
        accessor.get_render_tile_pixels(self.buffers(), params, Destination::float(pixels, num_channels))
    }

    /// `copy_to_display`: the pixels of a pass for the screen, `stride` apart from row to row.
    /// `show_active_pixels` marks the pixels that adaptive sampling still works on.
    pub fn copy_to_display(
        &self,
        display_pass: PassType,
        show_active_pixels: bool,
        pixels: &mut [Half4],
        stride: usize,
    ) -> Result<(), PassError> {
        let params = self.effective_params();
        let mode = if is_volume_guiding_pass(display_pass) { PassMode::DENOISED } else { PassMode::NOISY };
        let pass = params.find_pass(display_pass, mode).or_else(|| params.find_pass(display_pass, PassMode::NOISY));
        let mut accessor = self.accessor(pass.ok_or(PassError::Missing(display_pass))?)?;
        accessor.pass_access_info.show_active_pixels = show_active_pixels;
        accessor.get_render_tile_pixels(self.buffers(), params, Destination::HalfRgba { pixels, offset: 0, stride })
    }

    /// There is no denoiser, so only the passes of volume guiding have a denoised result.
    fn noisy_if_not_denoised<'a>(&'a self, pass: &'a BufferPass) -> Result<&'a BufferPass, PassError> {
        if pass.mode == PassMode::DENOISED && !is_volume_guiding_pass(pass.type_) {
            let noisy = self.effective_params().find_pass(pass.type_, PassMode::NOISY);
            return noisy.ok_or(PassError::Missing(pass.type_));
        }
        Ok(pass)
    }

    fn accessor(&self, pass: &BufferPass) -> Result<PassAccessor, PassError> {
        let params = self.effective_params();
        let pass = params.get_actual_display_pass(Some(pass)).ok_or(PassError::Missing(pass.type_))?;
        let mut pass_access_info = PassAccessInfo::new(pass);
        pass_access_info.use_approximate_shadow_catcher = params.use_approximate_shadow_catcher;
        pass_access_info.use_approximate_shadow_catcher_background =
            params.use_approximate_shadow_catcher && !params.use_transparent_background;
        Ok(PassAccessor {
            pass_access_info,
            exposure: params.exposure,
            num_samples: self.get_num_samples_in_buffer(),
            threads: self.path_trace_work_.threads(),
        })
    }

    /// Everything that `run` needs to know besides the scene.
    pub fn setup(&mut self, params: &BufferParams, num_samples: i32, adaptive_sampling: AdaptiveSampling) {
        self.reset(params);
        self.render_scheduler.set_adaptive_sampling(adaptive_sampling);
        self.render_scheduler.set_sample_params(num_samples, None);
    }
}

pub fn scale_buffer_params(params: &BufferParams, resolution_divider: f32) -> BufferParams {
    let scale = |v: i32| (v as f32 / resolution_divider) as i32;
    let mut scaled_params = params.clone();

    scaled_params.window_x = scale(params.window_x);
    scaled_params.window_y = scale(params.window_y);
    scaled_params.window_width = scale(params.window_width).max(1);
    scaled_params.window_height = scale(params.window_height).max(1);

    /* Scaled down buffer size, but not smaller than the window that we need to write into. */
    scaled_params.width = scale(params.width).max(scaled_params.window_x + scaled_params.window_width);
    scaled_params.height = scale(params.height).max(scaled_params.window_y + scaled_params.window_height);

    scaled_params.full_x = scale(params.full_x);
    scaled_params.full_y = scale(params.full_y);
    scaled_params.full_width = scale(params.full_width).max(1);
    scaled_params.full_height = scale(params.full_height).max(1);

    scaled_params.update_offset_stride();

    scaled_params
}
