/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `integrator/adaptive_sampling.h` and `integrator/adaptive_sampling.cpp`.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AdaptiveSampling {
    pub use_: bool,
    /// A power of two.
    pub adaptive_step: i32,
    pub min_samples: i32,
    pub threshold: f32,
}

impl AdaptiveSampling {
    /// Align number of samples so that they align with the adaptive filtering.
    ///
    /// Returns the new value for the `num_samples` so that after rendering so many samples on top
    /// of `start_sample` filtering is required.
    ///
    /// The alignment happens in a way that allows to render as many samples as possible without
    /// missing any filtering point. This means that the result is "clamped" by the nearest sample
    /// at which filtering is needed. This is part of mechanism which ensures that all devices will
    /// perform same exact filtering and adaptive sampling, regardless of their performance.
    ///
    /// `start_sample` is the 0-based index of sample.
    pub fn align_samples(&self, start_sample: i32, num_samples: i32) -> i32 {
        if !self.use_ {
            return num_samples;
        }

        /*
         * The naive implementation goes as following:
         *
         *   int count = 1;
         *   while (!need_filter(start_sample + count - 1) && count < num_samples) {
         *     ++count;
         *   }
         *   return count;
         */

        /* 0-based sample index at which first filtering will happen. */
        let first_filter_sample = (self.min_samples + 1) | (self.adaptive_step - 1);

        /* Allow as many samples as possible until the first filter sample. */
        if start_sample + num_samples <= first_filter_sample {
            return num_samples;
        }

        let next_filter_sample = first_filter_sample.max(start_sample | (self.adaptive_step - 1));

        let num_samples_until_filter = next_filter_sample - start_sample + 1;

        num_samples_until_filter.min(num_samples)
    }

    /// Check whether adaptive sampling filter should happen at this sample.
    /// Returns false if the adaptive sampling is not use.
    ///
    /// `sample` is the 0-based index of sample.
    pub fn need_filter(&self, sample: i32) -> bool {
        if !self.use_ {
            return false;
        }

        if sample <= self.min_samples {
            return false;
        }

        (sample & (self.adaptive_step - 1)) == (self.adaptive_step - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The simple loop that the original's comment gives says the same.
    #[test]
    fn align_samples_is_the_loop() {
        for (min_samples, adaptive_step) in [(4, 16), (32, 16), (15, 16), (14, 4), (100, 1)] {
            let a = AdaptiveSampling { use_: true, adaptive_step, min_samples, threshold: 0.1 };
            for start in 0..200 {
                for num_samples in 1..70 {
                    let mut count = 1;
                    while !a.need_filter(start + count - 1) && count < num_samples {
                        count += 1;
                    }
                    assert_eq!(a.align_samples(start, num_samples), count, "{a:?} {start} {num_samples}");
                }
            }
        }
        let off = AdaptiveSampling::default();
        assert_eq!((off.align_samples(3, 50), off.need_filter(15)), (50, false));
    }
}
