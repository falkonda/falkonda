/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `integrator/render_scheduler.h` and `integrator/render_scheduler.cpp`: how many samples are rendered next, and
//! what happens after them.
//!
//! Left out, because the port has no use for it: the denoiser, balancing between several devices, and pictures that are
//! rendered in big tiles which are kept on the disk.

use render_math::{ceil_to_int, is_power_of_two, max, next_power_of_two};

use crate::adaptive_sampling::AdaptiveSampling;
use crate::buffers::BufferParams;

/// `Integrator::MAX_SAMPLES`.
pub const MAX_SAMPLES: i32 = 1 << 24;

/// The part of `SessionParams` that the scheduler looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SchedulerParams {
    /// Rendering without interface: nobody looks at the picture before it is finished.
    pub headless: bool,
    /// Offline rendering: a picture is rendered to its end, not the view of a scene that changes.
    pub background: bool,
    /// Pixel size is used to force lower resolution render for final pass. Useful for retina or other
    /// types of hi-dpi displays.
    pub pixel_size: i32,
    pub use_resolution_divider: bool,
}

impl Default for SchedulerParams {
    fn default() -> Self {
        SchedulerParams { headless: false, background: false, pixel_size: 1, use_resolution_divider: true }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PathTraceSamples {
    pub start_sample: i32,
    pub num_samples: i32,
    pub sample_offset: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AdaptiveSamplingWork {
    /// Check for convergency and filter the mask.
    pub filter: bool,
    pub threshold: f32,
    /// Reset convergency flag when filtering, forcing a re-check of whether pixel did converge.
    pub reset: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderWork {
    pub resolution_divider: i32,

    /// Initialize render buffers: set all of it to zero.
    pub init_render_buffers: bool,

    /// Path tracing samples information.
    pub path_trace: PathTraceSamples,

    pub adaptive_sampling: AdaptiveSamplingWork,

    pub cryptomatte_postprocess: bool,

    /// The render result is finished: write it.
    pub tile_write: bool,

    /// Display needs to be updated for the new render.
    pub display_update: bool,

    /// Perform volume guiding buffer denoise.
    pub volume_guiding_denoise: bool,
}

impl Default for RenderWork {
    fn default() -> Self {
        RenderWork {
            resolution_divider: 1,
            init_render_buffers: false,
            path_trace: Default::default(),
            adaptive_sampling: Default::default(),
            cryptomatte_postprocess: false,
            tile_write: false,
            display_update: false,
            volume_guiding_denoise: false,
        }
    }
}

impl RenderWork {
    /// `operator bool`: whether there is anything to be done for this work.
    pub fn is_any(&self) -> bool {
        self.path_trace.num_samples != 0 || self.adaptive_sampling.filter || self.display_update || self.tile_write
    }
}

/// Helper class to keep track of task timing.
///
/// Contains two parts: wall time and average. The wall time is an actual wall time of how long it
/// took to complete all tasks of a type. Is always advanced when PathTracer reports time update.
///
/// The average time is used for scheduling purposes. It is estimated to be a time of how long it
/// takes to perform task on the final resolution.
#[derive(Clone, Copy, Debug, Default)]
struct TimeWithAverage {
    total_wall_time_: f64,

    average_time_accumulator_: f64,
    num_average_times_: i32,

    last_sample_time_: f64,
}

impl TimeWithAverage {
    fn add_wall(&mut self, time: f64) {
        self.total_wall_time_ += time;
    }

    fn add_average(&mut self, time: f64, num_measurements: i32) {
        self.average_time_accumulator_ += time;
        self.num_average_times_ += num_measurements;
        self.last_sample_time_ = time / num_measurements as f64;
    }

    fn get_wall(&self) -> f64 {
        self.total_wall_time_
    }

    fn get_average(&self) -> f64 {
        if self.num_average_times_ == 0 {
            return 0.0;
        }
        self.average_time_accumulator_ / self.num_average_times_ as f64
    }

    fn get_last_sample_time(&self) -> f64 {
        self.last_sample_time_
    }

    fn reset_average(&mut self) {
        self.average_time_accumulator_ = 0.0;
        self.num_average_times_ = 0;
    }
}

#[derive(Clone, Copy, Debug)]
struct State {
    user_is_navigating: bool,

    resolution_divider: i32,

    /// Number of rendered samples on top of the start sample.
    num_rendered_samples: i32,
    /// Total number of rendered samples since the last scheduling reset.
    total_rendered_samples: i32,

    /// Point in time the latest PathTraceDisplay work has been scheduled.
    last_display_update_time: f64,
    /// Value of -1 means display was never updated.
    last_display_update_sample: i32,

    /// Threshold for adaptive sampling which will be scheduled to work when not using progressive
    /// noise floor.
    adaptive_sampling_threshold: f32,

    tile_result_was_written: bool,
    postprocess_work_scheduled: bool,

    path_trace_finished: bool,
    time_limit_reached: bool,

    /// Time at which rendering started and finished.
    start_render_time: f64,
    end_render_time: f64,

    /// Measured occupancy of the render devices measured normalized to the number of samples.
    ///
    /// In a way it is "trailing": when scheduling new work this occupancy is measured when the
    /// previous work was rendered.
    occupancy_num_samples: i32,
    occupancy: f32,
}

impl State {
    fn new(resolution_divider: i32, user_is_navigating: bool) -> Self {
        State {
            user_is_navigating,
            resolution_divider,
            num_rendered_samples: 0,
            total_rendered_samples: 0,
            last_display_update_time: 0.0,
            last_display_update_sample: -1,
            adaptive_sampling_threshold: 0.4,
            tile_result_was_written: false,
            postprocess_work_scheduled: false,
            path_trace_finished: false,
            time_limit_reached: false,
            start_render_time: 0.0,
            end_render_time: 0.0,
            occupancy_num_samples: 0,
            occupancy: 1.0,
        }
    }
}

/// Timing of tasks which were performed at the very first render work at 100% of the
/// resolution. This timing information is used to estimate resolution divider for fats
/// navigation.
#[derive(Clone, Copy, Debug, Default)]
struct FirstRenderTime {
    path_trace_per_sample: f64,
    display_update_time: f64,
}

/// Seconds since some moment in the past; never 0.
pub type Clock = Box<dyn Fn() -> f64 + Send + Sync>;

pub struct RenderScheduler {
    /// `time_dt()`.
    clock: Clock,

    state_: State,
    first_render_time_: FirstRenderTime,

    path_trace_time_: TimeWithAverage,
    adaptive_filter_time_: TimeWithAverage,
    display_update_time_: TimeWithAverage,
    volume_guiding_denoise_time_: TimeWithAverage,

    /// Whether cryptomatte-related work will be scheduled.
    need_schedule_cryptomatte_: bool,

    /// Path tracing work will be scheduled for samples from within
    /// [sample_offset_, sample_offset_ + num_samples_ - 1] range, inclusively.
    sample_offset_: i32,
    num_samples_: i32,

    /// Limit in seconds for how long path tracing is allowed to happen.
    /// Zero means no limit is applied.
    time_limit_: f64,

    headless_: bool,
    background_: bool,
    pixel_size_: i32,

    buffer_params_: BufferParams,

    adaptive_sampling_: AdaptiveSampling,

    /// Progressively lower adaptive sampling threshold level, keeping the image at a uniform noise
    /// level.
    use_progressive_noise_floor_: bool,

    /// Default value for the resolution divider which will be used when there is no render time
    /// information available yet.
    /// It is also what defines the upper limit of the automatically calculated resolution divider.
    default_start_resolution_divider_: i32,

    /// Initial resolution divider which will be used on render scheduler reset.
    start_resolution_divider_: i32,

    /// Not in the original: the noise is taken out of the coarse pictures too, and somebody else says how coarse they are.
    clean_navigation_: Option<i32>,

    /// If the number of samples per rendering progression should be limited because of volumes, whose guiding is made
    /// smooth at powers of two.
    limit_samples_per_update_: i32,
}

impl RenderScheduler {
    pub fn new(params: SchedulerParams) -> Self {
        let start = std::time::Instant::now();
        Self::with_clock(params, Box::new(move || 1.0 + start.elapsed().as_secs_f64()))
    }

    /// With another clock, for tests.
    pub fn with_clock(params: SchedulerParams, clock: Clock) -> Self {
        RenderScheduler {
            clock,
            state_: State::new(1, false),
            first_render_time_: Default::default(),
            path_trace_time_: Default::default(),
            adaptive_filter_time_: Default::default(),
            display_update_time_: Default::default(),
            volume_guiding_denoise_time_: Default::default(),
            need_schedule_cryptomatte_: false,
            sample_offset_: 0,
            num_samples_: 0,
            time_limit_: 0.0,
            headless_: params.headless,
            background_: params.background,
            pixel_size_: params.pixel_size.max(1),
            buffer_params_: BufferParams::default(),
            adaptive_sampling_: AdaptiveSampling::default(),
            use_progressive_noise_floor_: !params.background,
            default_start_resolution_divider_: if params.use_resolution_divider {
                params.pixel_size.max(1) * 8
            } else {
                0
            },
            start_resolution_divider_: 0,
            clean_navigation_: None,
            limit_samples_per_update_: 0,
        }
    }

    pub fn time_dt(&self) -> f64 {
        (self.clock)()
    }

    /// Specify whether cryptomatte-related works are to be scheduled.
    pub fn set_need_schedule_cryptomatte(&mut self, need_schedule_cryptomatte: bool) {
        self.need_schedule_cryptomatte_ = need_schedule_cryptomatte;
    }

    pub fn is_background(&self) -> bool {
        self.background_
    }

    pub fn set_limit_samples_per_update(&mut self, limit_samples: i32) {
        if self.limit_samples_per_update_ != 0 {
            self.limit_samples_per_update_ = self.limit_samples_per_update_.min(limit_samples);
        } else {
            self.limit_samples_per_update_ = limit_samples;
        }
    }

    pub fn set_adaptive_sampling(&mut self, adaptive_sampling: AdaptiveSampling) {
        self.adaptive_sampling_ = adaptive_sampling;
    }

    pub fn get_adaptive_sampling(&self) -> &AdaptiveSampling {
        &self.adaptive_sampling_
    }

    /// Setup parameters defining the sampling range.
    ///
    /// `subset` is an offset and a length. In simple cases it is not used and the given num_samples samples is rendered.
    ///
    /// It is possible to render a subset of the overall samples. This is typically used to distribute
    /// rendering of a single frame across multiple computers. The
    /// subset offset is a 0-based sample index to start sampling from, and the length is the number
    /// of samples to render in this subset.
    ///
    /// When the subset rendering is enabled, num_samples is expected to be set to the overall number
    /// of samples to be rendered, and it is internally used to clamp the number of samples rendered
    /// by a subset.
    pub fn set_sample_params(&mut self, num_samples: i32, subset: Option<(i32, i32)>) {
        self.sample_offset_ = 0;
        self.num_samples_ = num_samples.min(MAX_SAMPLES);

        if let Some((sample_subset_offset, sample_subset_length)) = subset {
            self.sample_offset_ = sample_subset_offset;
            self.num_samples_ = (sample_subset_offset.saturating_add(sample_subset_length).min(self.num_samples_)
                - sample_subset_offset)
                .max(0);
        }
    }

    /// Number of samples to render, starting from start sample.
    pub fn get_num_samples(&self) -> i32 {
        self.num_samples_
    }

    /// For sample subset rendering, extra offset to be added to sample index
    /// for the sampling pattern to be shifted.
    pub fn get_sample_offset(&self) -> i32 {
        self.sample_offset_
    }

    /// Time limit for the path tracing tasks, in seconds.
    /// Zero disables the limit.
    pub fn set_time_limit(&mut self, time_limit: f64) {
        self.time_limit_ = time_limit;
    }

    pub fn get_time_limit(&self) -> f64 {
        self.time_limit_
    }

    /// Get sample up to which rendering has been done.
    /// This is an absolute 0-based value.
    ///
    /// For example, if start sample is 10 and 5 samples were rendered, then this call will
    /// return 14.
    ///
    /// If there were no samples rendered, then the behavior is undefined.
    fn get_rendered_sample(&self) -> i32 {
        debug_assert!(self.get_num_rendered_samples() > 0);
        self.get_num_rendered_samples() - 1
    }

    /// Get number of samples rendered within the current scheduling session.
    ///
    /// For example, if start sample is 10 and 5 samples were rendered, then this call will
    /// return 5.
    ///
    /// Note that this is based on the scheduling information. In practice this means that if someone
    /// requested for work to render the scheduler considers the work done.
    pub fn get_num_rendered_samples(&self) -> i32 {
        self.state_.num_rendered_samples
    }

    /// Get total number of samples rendered since the last scheduling reset.
    pub fn get_total_rendered_samples(&self) -> i32 {
        self.state_.total_rendered_samples
    }

    /// Reset scheduler, indicating that rendering will happen from scratch.
    /// Resets current rendered state, as well as scheduling information.
    pub fn reset(&mut self, buffer_params: &BufferParams) {
        self.buffer_params_ = buffer_params.clone();

        self.update_start_resolution_divider();

        /* In background mode never do lower resolution render preview, as it is not really supported
         * by the software. */
        self.state_ = if self.background_ || self.start_resolution_divider_ == 0 {
            State::new(1, self.state_.user_is_navigating)
        } else {
            State::new(self.start_resolution_divider_, true)
        };

        self.first_render_time_ = Default::default();

        self.path_trace_time_ = Default::default();
        self.adaptive_filter_time_ = Default::default();
        self.display_update_time_ = Default::default();
        self.volume_guiding_denoise_time_ = Default::default();
    }

    /// Reschedule adaptive sampling work when all pixels did converge.
    /// If there is nothing else to be done for the adaptive sampling (pixels did converge to the
    /// final threshold) then false is returned and the render scheduler will stop scheduling path
    /// tracing works. Otherwise will modify the work's adaptive sampling settings to continue with
    /// a lower threshold.
    pub fn render_work_reschedule_on_converge(&mut self, render_work: &mut RenderWork) -> bool {
        /* Move to the next resolution divider. Assume adaptive filtering is not needed during
         * navigation. */
        if self.state_.resolution_divider != self.pixel_size_ {
            return false;
        }

        if self.render_work_reschedule_on_idle(render_work) {
            return true;
        }

        self.state_.path_trace_finished = true;

        render_work.display_update = self.work_need_update_display();

        false
    }

    /// Reschedule adaptive sampling work when the device is mostly on idle, but not all pixels yet
    /// converged.
    /// If re-scheduling is not possible (adaptive sampling is happening with the final threshold, and
    /// the path tracer is to finish the current pixels) then false is returned.
    pub fn render_work_reschedule_on_idle(&mut self, render_work: &mut RenderWork) -> bool {
        if !self.use_progressive_noise_floor_ {
            return false;
        }

        /* Move to the next resolution divider. Assume adaptive filtering is not needed during
         * navigation. */
        if self.state_.resolution_divider != self.pixel_size_ {
            return false;
        }

        if self.adaptive_sampling_.use_ && self.state_.adaptive_sampling_threshold > self.adaptive_sampling_.threshold {
            self.state_.adaptive_sampling_threshold =
                max(self.state_.adaptive_sampling_threshold / 2.0, self.adaptive_sampling_.threshold);

            render_work.adaptive_sampling.threshold = self.state_.adaptive_sampling_threshold;
            render_work.adaptive_sampling.reset = true;

            return true;
        }

        false
    }

    /// Reschedule work when rendering has been requested to cancel.
    ///
    /// Will skip all work which is not needed anymore because no more samples will be added (for
    /// example, adaptive sampling filtering and convergence check will be skipped).
    /// Will enable all work needed to make sure all passes are communicated to the software.
    ///
    /// NOTE: Should be used before passing work to `PathTrace::render()`.
    pub fn render_work_reschedule_on_cancel(&mut self, render_work: &mut RenderWork) {
        /* Un-schedule samples: they will not be rendered and should not be counted. */
        self.state_.num_rendered_samples -= render_work.path_trace.num_samples;
        self.state_.total_rendered_samples -= render_work.path_trace.num_samples;

        let has_rendered_samples = self.get_num_rendered_samples() != 0;

        /* Reset all fields of the previous work, canceling things like adaptive sampling filtering and
         * denoising.
         * However, need to preserve write requests, since those will not be possible to recover and
         * writes are only to happen once. */
        *render_work = RenderWork { tile_write: render_work.tile_write, ..Default::default() };

        /* Do not write tile if it has zero samples in it, treat it similarly to all other tiles which
         * got canceled. */
        if !self.state_.tile_result_was_written && has_rendered_samples {
            render_work.tile_write = true;
        }

        /* Update current tile, but only if any sample was rendered.
         *
         * Note that if there are no samples in the current tile its render buffer might have pixels
         * remained from previous state. */
        if has_rendered_samples {
            render_work.display_update = true;
        }
    }

    /// Check whether all work has been scheduled and time limit was not exceeded.
    ///
    /// NOTE: Tricky bit: if the time limit was reached the done() is considered to be true, but some
    /// extra work needs to be scheduled to denoise and write final result.
    fn done(&self) -> bool {
        if self.state_.resolution_divider != self.pixel_size_ {
            return false;
        }

        if self.state_.path_trace_finished || self.state_.time_limit_reached {
            return true;
        }

        self.get_total_rendered_samples() >= self.get_num_samples()
    }

    pub fn get_render_work(&mut self) -> RenderWork {
        self.check_time_limit_reached();

        let time_now = self.time_dt();

        if self.done() {
            let mut render_work =
                RenderWork { resolution_divider: self.state_.resolution_divider, ..Default::default() };

            self.set_postprocess_render_work(&mut render_work);

            if !render_work.is_any() {
                self.state_.end_render_time = time_now;
            }

            self.update_state_for_render_work(&render_work);

            return render_work;
        }

        let mut render_work = RenderWork::default();

        if self.state_.resolution_divider != self.pixel_size_ {
            if self.state_.user_is_navigating {
                /* Don't progress the resolution divider as the user is currently navigating in the scene. */
                self.state_.user_is_navigating = false;
            } else if self.default_start_resolution_divider_ != 0 {
                /* If the resolution divider is greater than or equal to default_start_resolution_divider_,
                 * drop the resolution divider down to 4. This is so users with slow hardware and thus high
                 * resolution dividers (E.G. 16), get an update to let them know something is happening
                 * rather than having to wait for the full 1:1 render to show up. */
                self.state_.resolution_divider =
                    if self.clean_navigation_.is_some() && self.state_.resolution_divider > 2 * self.pixel_size_ {
                        /* One step between: about ten times the pixels are a long way on slow hardware. */
                        (self.state_.resolution_divider + 1) / 3
                    } else if self.state_.resolution_divider > self.default_start_resolution_divider_ {
                        4 * self.pixel_size_
                    } else {
                        1
                    };
            }

            self.state_.resolution_divider = self.state_.resolution_divider.max(self.pixel_size_);
            self.state_.num_rendered_samples = 0;
            self.state_.total_rendered_samples = 0;
            self.state_.last_display_update_sample = -1;
        }

        render_work.resolution_divider = self.state_.resolution_divider;

        render_work.path_trace.start_sample = self.get_start_sample_to_path_trace();
        render_work.path_trace.num_samples = self.get_num_samples_to_path_trace();
        render_work.path_trace.sample_offset = self.get_sample_offset();

        render_work.init_render_buffers = render_work.path_trace.start_sample == self.get_sample_offset();

        /* NOTE: Advance number of samples now, so that filter and denoising check can see that all the
         * samples are rendered. */
        self.state_.num_rendered_samples += render_work.path_trace.num_samples;
        self.state_.total_rendered_samples += render_work.path_trace.num_samples;

        render_work.adaptive_sampling.filter = self.work_need_adaptive_filter();
        render_work.adaptive_sampling.threshold = self.work_adaptive_threshold();
        render_work.adaptive_sampling.reset = false;

        /* Denoise volume guiding at power of two samples, but not needed when done. */
        render_work.volume_guiding_denoise =
            is_power_of_two(self.state_.num_rendered_samples as usize) && !self.done();

        render_work.tile_write = self.done();

        render_work.display_update = self.work_need_update_display();

        if self.done() {
            self.set_postprocess_render_work(&mut render_work);
        }

        self.update_state_for_render_work(&render_work);

        render_work
    }

    /// Update scheduling state for a newly scheduled work.
    /// Takes care of things like checking whether work was ever denoised, tile was written and states
    /// like that.
    fn update_state_for_render_work(&mut self, render_work: &RenderWork) {
        let time_now = self.time_dt();

        /* A fallback display update time, for the case there is an error of display update, or when
         * there is no display at all. */
        if render_work.display_update {
            self.state_.last_display_update_time = time_now;
            self.state_.last_display_update_sample = self.state_.num_rendered_samples;
        }

        self.state_.tile_result_was_written |= render_work.tile_write;
    }

    /// Returns true if any work was scheduled.
    fn set_postprocess_render_work(&mut self, render_work: &mut RenderWork) -> bool {
        if self.state_.postprocess_work_scheduled {
            return false;
        }
        self.state_.postprocess_work_scheduled = true;

        let mut any_scheduled = false;

        if self.need_schedule_cryptomatte_ {
            render_work.cryptomatte_postprocess = true;
            any_scheduled = true;
        }

        if !self.state_.tile_result_was_written {
            render_work.tile_write = true;
            any_scheduled = true;
        }

        if any_scheduled {
            render_work.display_update = true;
        }

        any_scheduled
    }

    /// Report that the path tracer started to work, after scene update and loading kernels.
    pub fn report_work_begin(&mut self, render_work: &RenderWork) {
        /* Start counting render time when rendering samples at their final resolution.
         *
         * NOTE: The work might have the path trace part be all zero: this happens when a post-processing
         * work is scheduled after the path tracing. Check for whether path tracing is actually happening
         * as it is expected to happen in the first work. */
        if render_work.resolution_divider == self.pixel_size_
            && render_work.path_trace.num_samples != 0
            && self.state_.start_render_time == 0.0
        {
            self.state_.start_render_time = self.time_dt();
        }
    }

    pub fn report_path_trace_time(&mut self, render_work: &RenderWork, time: f64, is_cancelled: bool) {
        self.path_trace_time_.add_wall(time);

        if is_cancelled {
            return;
        }

        let final_time_approx = approximate_final_time(render_work, time);

        if self.work_is_usable_for_first_render_estimation(render_work) {
            self.first_render_time_.path_trace_per_sample =
                final_time_approx / render_work.path_trace.num_samples as f64;
        }

        if self.work_report_reset_average(render_work) {
            self.path_trace_time_.reset_average();
        }

        self.path_trace_time_.add_average(final_time_approx, render_work.path_trace.num_samples);
    }

    pub fn report_path_trace_occupancy(&mut self, render_work: &RenderWork, occupancy: f32) {
        self.state_.occupancy_num_samples = render_work.path_trace.num_samples;
        self.state_.occupancy = occupancy;
    }

    pub fn report_adaptive_filter_time(&mut self, render_work: &RenderWork, time: f64, is_cancelled: bool) {
        self.adaptive_filter_time_.add_wall(time);

        if is_cancelled {
            return;
        }

        let final_time_approx = approximate_final_time(render_work, time);

        if self.work_report_reset_average(render_work) {
            self.adaptive_filter_time_.reset_average();
        }

        self.adaptive_filter_time_.add_average(final_time_approx, render_work.path_trace.num_samples);
    }

    pub fn report_volume_guiding_denoise_time(&mut self, render_work: &RenderWork, time: f64) {
        self.volume_guiding_denoise_time_.add_wall(time);

        let final_time_approx = approximate_final_time(render_work, time);

        if self.work_report_reset_average(render_work) {
            self.volume_guiding_denoise_time_.reset_average();
        }

        self.volume_guiding_denoise_time_.add_average(final_time_approx, render_work.path_trace.num_samples);
    }

    pub fn report_display_update_time(&mut self, render_work: &RenderWork, time: f64) {
        self.display_update_time_.add_wall(time);

        let final_time_approx = approximate_final_time(render_work, time);

        if self.work_is_usable_for_first_render_estimation(render_work) {
            self.first_render_time_.display_update_time = final_time_approx;
        }

        if self.work_report_reset_average(render_work) {
            self.display_update_time_.reset_average();
        }

        self.display_update_time_.add_average(final_time_approx, 1);

        /* Move the display update moment further in time, so that logic which checks when last update
         * did happen have more reliable point in time (without path tracing and denoising parts of the
         * render work). */
        self.state_.last_display_update_time = self.time_dt();
    }

    /// Generate full multi-line report of the rendering process, including rendering parameters,
    /// times, and so on.
    pub fn full_report(&self) -> String {
        let render_wall_time = self.state_.end_render_time - self.state_.start_render_time;
        let num_rendered_samples = self.get_total_rendered_samples();
        let yes = |b: bool| if b { "True" } else { "False" };

        let mut result = String::from("\nRender Scheduler Summary\n\n");

        let mode = if self.headless_ {
            "Headless"
        } else if self.background_ {
            "Background"
        } else {
            "Interactive"
        };
        result += &format!("Mode: {mode}\n");
        result += &format!("Resolution: {}x{}\n", self.buffer_params_.width, self.buffer_params_.height);

        result += "\nAdaptive sampling:\n";
        result += &format!("  Use: {}\n", yes(self.adaptive_sampling_.use_));
        if self.adaptive_sampling_.use_ {
            result += &format!("  Step: {}\n", self.adaptive_sampling_.adaptive_step);
            result += &format!("  Min Samples: {}\n", self.adaptive_sampling_.min_samples);
            result += &format!("  Threshold: {:.6}\n", self.adaptive_sampling_.threshold);
        }

        result += "\nTime (in seconds):\n";
        result += &format!("  {:>20} {:>20} {:>20}\n", "", "Wall", "Average");
        let mut line = |name: &str, time: &TimeWithAverage| {
            result += &format!("  {name:>20} {:>20.6} {:>20.6}\n", time.get_wall(), time.get_average());
        };
        line("Path Tracing", &self.path_trace_time_);
        if self.adaptive_sampling_.use_ {
            line("Adaptive Filter", &self.adaptive_filter_time_);
        }
        line("Display Update", &self.display_update_time_);

        let total_time = self.path_trace_time_.get_wall()
            + self.adaptive_filter_time_.get_wall()
            + self.display_update_time_.get_wall();
        result += &format!("\n  Total: {total_time:.6}\n");

        result += &format!("\nRendered {num_rendered_samples} samples in {render_wall_time:.6} seconds\n");

        /* When adaptive sampling is used the average time becomes meaningless, because different samples
         * will likely render different number of pixels. */
        if !self.adaptive_sampling_.use_ {
            result += &format!(
                "Average time per sample: {:.6} seconds\n",
                render_wall_time / num_rendered_samples as f64
            );
        }

        result
    }

    /// Heuristic which aims to give perceptually pleasant update of display interval in a way that at
    /// lower samples and near the beginning of rendering, updates happen more often, but with higher
    /// number of samples and later in the render, updates happen less often but device occupancy
    /// goes higher.
    fn guess_display_update_interval_in_seconds(&self) -> f64 {
        self.guess_display_update_interval_in_seconds_for_num_samples(self.state_.num_rendered_samples)
    }

    fn guess_display_update_interval_in_seconds_for_num_samples(&self, num_rendered_samples: i32) -> f64 {
        let mut update_interval =
            self.guess_display_update_interval_in_seconds_for_num_samples_no_limit(num_rendered_samples);

        if self.time_limit_ != 0.0 && self.state_.start_render_time != 0.0 {
            let remaining_render_time =
                (self.time_limit_ - (self.time_dt() - self.state_.start_render_time)).max(0.0);

            update_interval = update_interval.min(remaining_render_time);
        }

        update_interval
    }

    fn guess_display_update_interval_in_seconds_for_num_samples_no_limit(&self, num_rendered_samples: i32) -> f64 {
        if self.headless_ {
            /* In headless mode do rare updates, so that the device occupancy is high, but there are still
             * progress messages printed to the logs. */
            return 30.0;
        }

        if self.background_ {
            if num_rendered_samples < 32 {
                return 1.0;
            }
            return 2.0;
        }

        /* Render time and number of samples rendered are used to figure out the display update interval.
         *  Render time is used to allow for fast display updates in the first few seconds of rendering
         *  on fast devices. Number of samples rendered is used to allow for potentially quicker display
         *  updates on slow devices during the first few samples. */
        let render_time = self.path_trace_time_.get_wall();
        if render_time < 1.0 {
            return 0.1;
        }
        if render_time < 2.0 {
            return 0.25;
        }
        if render_time < 4.0 {
            return 0.5;
        }
        if render_time < 8.0 || num_rendered_samples < 32 {
            return 1.0;
        }
        2.0
    }

    /// Calculate number of samples which can be rendered within current desired update interval which
    /// is calculated by `guess_update_interval_in_seconds()`.
    fn calculate_num_samples_per_update(&self) -> i32 {
        let time_per_sample_average = self.path_trace_time_.get_average();
        /* Fall back to 1 sample if we have not recorded a time yet. */
        if time_per_sample_average == 0.0 {
            return 1;
        }

        let num_samples_in_second = (self.pixel_size_ * self.pixel_size_) as f64 / time_per_sample_average;

        let update_interval_in_seconds = self.guess_display_update_interval_in_seconds();

        /* Changed: not more than `MAX_SAMPLES`. In the original a number that is too large for an `int` gives 1. */
        ((num_samples_in_second * update_interval_in_seconds) as i32).clamp(1, MAX_SAMPLES)
    }

    /// Get start sample and the number of samples which are to be path traces in the current work.
    fn get_start_sample_to_path_trace(&self) -> i32 {
        self.sample_offset_ + self.state_.num_rendered_samples
    }

    fn get_num_samples_to_path_trace(&self) -> i32 {
        if self.state_.resolution_divider != self.pixel_size_ {
            return self.get_num_samples_during_navigation(self.state_.resolution_divider);
        }

        /* Always start full resolution render  with a single sample. Gives more instant feedback to
         * artists, and allows to gather information for a subsequent path tracing works. Do it in the
         * headless mode as well, to give some estimate of how long samples are taking. */
        if self.state_.num_rendered_samples == 0 && self.state_.last_display_update_sample == -1 {
            return 1;
        }

        let num_samples_per_update = self.calculate_num_samples_per_update();
        let path_trace_start_sample = self.get_start_sample_to_path_trace();

        /* Round number of samples to a power of two, so that division of path states into tiles goes in
         * a more integer manner.
         * This might make it so updates happens more rarely due to rounding up. In the test scenes this
         * is not huge deal because it is not seen that more than 8 samples can be rendered between
         * updates. If that becomes a problem we can add some extra rules like never allow to round up
         * more than N samples. */
        let num_samples_pot = round_num_samples_to_power_of_2(num_samples_per_update as u32) as i32;

        let max_num_samples_to_render = self.get_num_samples() - self.get_total_rendered_samples();

        let mut num_samples_to_render = num_samples_pot.min(max_num_samples_to_render);

        /* When enough statistics is available and doing an offline rendering prefer to keep device
         * occupied. */
        if self.state_.occupancy_num_samples != 0 && (self.background_ || self.headless_) {
            /* Keep occupancy at about 0.5 (this is more of an empirical figure which seems to match scenes
             * with good performance without forcing occupancy to be higher). */
            let mut num_samples_to_occupy = self.state_.occupancy_num_samples;
            let mut ratio_to_increase_occupancy = 1.0f32;
            if self.state_.occupancy > 0.0 && self.state_.occupancy < 0.5 {
                ratio_to_increase_occupancy = 0.7 / self.state_.occupancy;
                num_samples_to_occupy =
                    (self.state_.occupancy_num_samples as f32 * ratio_to_increase_occupancy).round() as i32;
            }

            /* Time limit for path tracing, which constraints the scheduler from "over-scheduling" work
             * in scenes which have very long path trace times and low occupancy. This allows faster
             * feedback of render results, and faster canceling when artists notice something is wrong.
             *
             * Additionally, when the time limit is enabled, do not render more samples than it is needed
             * to reach the time limit. */
            let mut path_tracing_time_limit = 0.0;
            if self.headless_ {
                /* In the headless (command-line) render "over-scheduling" is not as bad, as it ensures the
                 * best possible render time. */
            } else {
                /* For the first few seconds prefer quicker updates, giving it a better chance for artists
                 * to cancel render early on when they notice something is wrong. After that increase the
                 * update times a lot, giving the best possible performance on a complicated scenes like
                 * the Spring splash screen (where occupancy is just very bad). */
                if self.state_.start_render_time == 0.0 || self.time_dt() - self.state_.start_render_time < 10.0 {
                    path_tracing_time_limit = 2.0;
                } else {
                    path_tracing_time_limit = 15.0;
                }
            }
            if self.time_limit_ != 0.0 && self.state_.start_render_time != 0.0 {
                let remaining_render_time =
                    (self.time_limit_ - (self.time_dt() - self.state_.start_render_time)).max(0.0);
                if path_tracing_time_limit == 0.0 {
                    path_tracing_time_limit = remaining_render_time;
                } else {
                    path_tracing_time_limit = path_tracing_time_limit.min(remaining_render_time);
                }
            }
            if path_tracing_time_limit != 0.0 {
                /* Use the per-sample time from the previously rendered batch of samples, so that the
                 * correction is applied much quicker. Also use the predicted increase in performance from
                 * increased occupancy. */
                let predicted_render_time = num_samples_to_occupy as f64 * self.path_trace_time_.get_last_sample_time()
                    / ratio_to_increase_occupancy as f64;
                if predicted_render_time > path_tracing_time_limit {
                    num_samples_to_occupy = (num_samples_to_occupy as f64
                        * (path_tracing_time_limit / predicted_render_time))
                        .round() as i32;
                }
            }

            num_samples_to_render = num_samples_to_render.max(num_samples_to_occupy.min(max_num_samples_to_render));
        }

        if self.limit_samples_per_update_ != 0 {
            num_samples_to_render = self.limit_samples_per_update_.min(num_samples_to_render);
        }

        /* If adaptive sampling is not use, render as many samples per update as possible, keeping
         * the device fully occupied, without much overhead of display updates. */
        if !self.adaptive_sampling_.use_ {
            return num_samples_to_render;
        }

        self.adaptive_sampling_.align_samples(path_trace_start_sample - self.sample_offset_, num_samples_to_render)
    }

    /// Calculate how many samples there are to be rendered for the very first path trace after reset.
    fn get_num_samples_during_navigation(&self, resolution_divider: i32) -> i32 {
        /* Special trick for fast navigation: schedule multiple samples during fast navigation
         * (which will prefer to use lower resolution to keep up with refresh rate). This gives more
         * usable visual feedback for artists. */

        /* Schedule samples equal to the resolution divider up to a maximum of 4, limited by the maximum
         * number of samples overall.
         * The idea is to have enough information on the screen by increasing the sample count as the
         * resolution is decreased. */
        let max_navigation_samples = if self.clean_navigation_.is_some() { 1 } else { self.num_samples_.min(4) };
        /* NOTE: Changing this formula will change the formula in
         * `RenderScheduler::calculate_resolution_divider_for_time()`. */
        (resolution_divider / self.pixel_size_).max(1).min(max_navigation_samples)
    }

    /// Whether adaptive sampling convergence check and filter is to happen.
    fn work_need_adaptive_filter(&self) -> bool {
        self.adaptive_sampling_.need_filter(self.get_rendered_sample())
    }

    /// Calculate threshold for adaptive sampling.
    fn work_adaptive_threshold(&self) -> f32 {
        if !self.use_progressive_noise_floor_ {
            return self.adaptive_sampling_.threshold;
        }

        max(self.state_.adaptive_sampling_threshold, self.adaptive_sampling_.threshold)
    }

    /// Check whether current work need to update display.
    fn work_need_update_display(&self) -> bool {
        if self.headless_ {
            /* Force disable display update in headless mode. There will be nothing to display the
             * in-progress result. */
            return false;
        }

        if !self.adaptive_sampling_.use_ {
            /* When adaptive sampling is not used the work is scheduled in a way that they keep render
             * device busy for long enough, so that the display update can happen right after the
             * rendering. */
            return true;
        }

        if self.done() || self.state_.last_display_update_sample == -1 {
            /* Make sure an initial and final results of adaptive sampling is communicated ot the display.
             */
            return true;
        }

        /* When adaptive sampling is used, its possible that only handful of samples of a very simple
         * scene will be scheduled to a powerful device (in order to not "miss" any of filtering points).
         * We take care of skipping updates here based on when previous display update did happen. */
        let update_interval = self
            .guess_display_update_interval_in_seconds_for_num_samples(self.state_.last_display_update_sample);
        (self.time_dt() - self.state_.last_display_update_time) > update_interval
    }

    /// From the next `reset` on, navigation begins with this resolution divider and one sample: for somebody who takes the
    /// noise out of the coarse pictures, for whom more pixels are worth more than more samples.
    pub fn set_clean_navigation(&mut self, divider: Option<i32>) {
        self.clean_navigation_ = divider.map(|d| d.max(1) * self.pixel_size_);
    }

    /// Update start resolution divider based on the accumulated timing information, preserving nice
    /// feeling navigation feel.
    fn update_start_resolution_divider(&mut self) {
        if self.default_start_resolution_divider_ == 0 {
            return;
        }

        if let Some(divider) = self.clean_navigation_ {
            self.start_resolution_divider_ = divider;
            return;
        }

        /* Calculate the maximum resolution divider possible while keeping the long axis of the viewport
         * above our preferred minimum axis size (128). */
        let long_viewport_axis = self.buffer_params_.width.max(self.buffer_params_.height);
        let max_res_divider_for_desired_size = long_viewport_axis / 128;

        if self.start_resolution_divider_ == 0 {
            /* Resolution divider has never been calculated before: start with a high resolution divider so
             * that we have a somewhat good initial behavior, giving a chance to collect real numbers. */
            self.start_resolution_divider_ =
                self.default_start_resolution_divider_.min(max_res_divider_for_desired_size);
            return;
        }

        if self.first_render_time_.path_trace_per_sample == 0.0 {
            /* Not enough information to calculate better resolution, keep the existing one. */
            return;
        }

        let desired_update_interval_in_seconds = GUESS_VIEWPORT_NAVIGATION_UPDATE_INTERVAL_IN_SECONDS;

        let actual_time_per_update =
            self.first_render_time_.path_trace_per_sample + self.first_render_time_.display_update_time;

        /* Allow some percent of tolerance, so that if the render time is close enough to the higher
         * resolution we prefer to use it instead of going way lower resolution and time way below the
         * desired one. */
        let resolution_divider_for_update =
            self.calculate_resolution_divider_for_time(desired_update_interval_in_seconds * 1.4, actual_time_per_update);

        /* Don't let resolution drop below the desired one. It's better to be slow than provide an
         * unreadable viewport render. */
        self.start_resolution_divider_ = resolution_divider_for_update.min(max_res_divider_for_desired_size);
    }

    /// Check whether timing of the given work are usable to store timings in the `first_render_time_`
    /// for the resolution divider calculation.
    fn work_is_usable_for_first_render_estimation(&self, render_work: &RenderWork) -> bool {
        render_work.resolution_divider == self.pixel_size_ && render_work.path_trace.start_sample == self.sample_offset_
    }

    /// Check whether timing report about the given work need to reset accumulated average time.
    fn work_report_reset_average(&self, render_work: &RenderWork) -> bool {
        /* When rendering at a non-final resolution divider time average is not very useful because it
         * will either bias average down (due to lower render times on the smaller images) or will give
         * incorrect result when trying to estimate time which would have spent on the final resolution.
         *
         * So we only accumulate average for the latest resolution divider which was rendered. */
        render_work.resolution_divider != self.pixel_size_
    }

    /// Check whether render time limit has been reached (or exceeded), and if so store related
    /// information in the state so that rendering is considered finished, and is possible to report
    /// average render time information.
    fn check_time_limit_reached(&mut self) {
        if self.time_limit_ == 0.0 {
            /* No limit is enforced. */
            return;
        }

        if self.state_.start_render_time == 0.0 {
            /* Rendering did not start yet. */
            return;
        }

        let current_time = self.time_dt();

        if current_time - self.state_.start_render_time < self.time_limit_ {
            /* Time limit is not reached yet. */
            return;
        }

        self.state_.time_limit_reached = true;
        self.state_.end_render_time = current_time;
    }

    /// Calculate smallest resolution divider which will bring down actual rendering time below the
    /// desired one. This call assumes linear dependency of render time from number of pixels
    /// (quadratic dependency from the resolution divider): resolution divider of 2 brings render time
    /// down by a factor of 4.
    fn calculate_resolution_divider_for_time(&self, desired_time: f64, actual_time: f64) -> i32 {
        let ratio_between_times = actual_time / desired_time;

        /* We can pass `ratio_between_times` to `get_num_samples_during_navigation()` to get our
         * navigation samples because the equation for calculating the resolution divider is as follows:
         * `actual_time / desired_time = sqr(resolution_divider) / sample_count`.
         * While `resolution_divider` is less than or equal to 4, `resolution_divider = sample_count`
         * (This relationship is determined in `get_num_samples_during_navigation()`). With some
         * substitution we end up with `actual_time / desired_time = resolution_divider` while the
         * resolution divider is less than or equal to 4. Once the resolution divider increases above 4,
         * the relationship of `actual_time / desired_time = resolution_divider` is no longer true,
         * however the sample count retrieved from `get_num_samples_during_navigation()` is still
         * accurate if we continue using this assumption. It should be noted that the interaction between
         * `pixel_size`, sample count, and resolution divider are automatically accounted for and that's
         * why `pixel_size` isn't included in any of the equations. */
        let navigation_samples = self.get_num_samples_during_navigation(ceil_to_int(ratio_between_times as f32));

        ceil_to_int((navigation_samples as f64 * ratio_between_times).sqrt() as f32)
    }
}

/// Calculate desired update interval in seconds based on the current timings and settings.
/// Will give an interval which provides good feeling updates during viewport navigation.
///
/// For the best match with the Blender's viewport the refresh ratio should be 60fps. This will
/// avoid "jelly" effects. However, on a non-trivial scenes this can only be achieved with high
/// values of the resolution divider which does not give very pleasant updates during navigation.
/// Choose less frequent updates to allow more noise-free and higher resolution updates.
const GUESS_VIEWPORT_NAVIGATION_UPDATE_INTERVAL_IN_SECONDS: f64 = 1.0 / 30.0;

/// Knowing time which it took to complete a task at the current resolution divider approximate how
/// long it would have taken to complete it at a final resolution.
fn approximate_final_time(render_work: &RenderWork, time: f64) -> f64 {
    if render_work.resolution_divider == 1 {
        return time;
    }

    let resolution_divider = render_work.resolution_divider as f64;
    time * (resolution_divider * resolution_divider)
}

/// Round number of samples to the closest power of two.
/// Rounding might happen to higher or lower value depending on which one is closer. Such behavior
/// allows to have number of samples to be power of two without diverging from the planned number of
/// samples too much.
fn round_num_samples_to_power_of_2(num_samples: u32) -> u32 {
    if num_samples == 1 {
        return 1;
    }

    if is_power_of_two(num_samples as usize) {
        return num_samples;
    }

    let num_samples_up = next_power_of_two(num_samples);
    let num_samples_down = num_samples_up - (num_samples_up >> 1);

    let delta_up = num_samples_up - num_samples;
    let delta_down = num_samples - num_samples_down;

    if delta_up <= delta_down {
        return num_samples_up;
    }

    num_samples_down
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Times at a coarse resolution are counted for all pixels, and forgotten when the next one comes.
    #[test]
    fn averages_of_coarse_resolutions() {
        let mut scheduler = RenderScheduler::new(SchedulerParams::default());
        scheduler.set_adaptive_sampling(AdaptiveSampling { use_: true, adaptive_step: 1, min_samples: 1, threshold: 0.1 });
        let work = |resolution_divider: i32, num_samples: i32| RenderWork {
            resolution_divider,
            path_trace: PathTraceSamples { num_samples, ..Default::default() },
            ..Default::default()
        };
        scheduler.report_adaptive_filter_time(&work(4, 2), 1.0, false);
        assert_eq!(scheduler.adaptive_filter_time_.get_average(), 8.0);
        scheduler.report_adaptive_filter_time(&work(2, 2), 3.0, false);
        assert_eq!(scheduler.adaptive_filter_time_.get_average(), 6.0);
        /* The full resolution goes on with the last coarse one, as in the original. */
        scheduler.report_adaptive_filter_time(&work(1, 2), 4.0, false);
        assert_eq!(scheduler.adaptive_filter_time_.get_average(), 4.0);
        /* What was cancelled only counts for the whole. */
        scheduler.report_adaptive_filter_time(&work(1, 2), 100.0, true);
        assert_eq!(scheduler.adaptive_filter_time_.get_average(), 4.0);
        assert_eq!(scheduler.adaptive_filter_time_.get_wall(), 108.0);
    }

    /// With the noise taken out a coarse picture gets one sample, and there is one step between it and the full size.
    #[test]
    fn navigation_without_noise() {
        let dividers = |clean: Option<i32>| {
            let mut scheduler = RenderScheduler::new(SchedulerParams::default());
            scheduler.set_sample_params(16, None);
            scheduler.set_clean_navigation(clean);
            scheduler.reset(&BufferParams::whole(1280, 720));
            [(); 3].map(|_| {
                let work = scheduler.get_render_work();
                (work.resolution_divider, work.path_trace.num_samples)
            })
        };
        assert_eq!(dividers(None)[..2], [(8, 4), (1, 1)]);
        assert_eq!(dividers(Some(8)), [(8, 1), (3, 1), (1, 1)]);
        assert_eq!(dividers(Some(2))[..2], [(2, 1), (1, 1)]);
        assert_eq!(dividers(Some(1))[0], (1, 1));
    }
}
