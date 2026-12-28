/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/ies.cpp`: reads files that say how much light a lamp sends in which direction.

use crate::math_base::{M_PI_F, cosf, fabsf, sinf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IesType {
    A,
    B,
    C,
}

#[derive(Clone, Debug, Default)]
pub struct IesFile {
    /* The brightness distribution is stored in spherical coordinates.
     * The horizontal angles correspond to theta in the regular notation
     * and always span the full range from 0° to 360°.
     * The vertical angles correspond to phi and always start at 0°. */
    v_angles: Vec<f32>,
    h_angles: Vec<f32>,
    /* The actual values are stored here, with every entry storing the values
     * of one horizontal segment. */
    intensity: Vec<Vec<f32>>,
}

impl IesFile {
    /// False if the text is not a usable IES file.
    pub fn load(&mut self, ies: &[u8]) -> bool {
        self.clear();
        let ok = match self.parse(ies) {
            Some(ty) => self.process(ty),
            None => false,
        };
        if !ok {
            self.clear();
        }
        ok
    }

    pub fn clear(&mut self) {
        self.intensity.clear();
        self.v_angles.clear();
        self.h_angles.clear();
    }

    /// Integrate total radiant flux across the sphere
    pub fn integrate(&self) -> f32 {
        let (v_angles, h_angles, intensity) = (&self.v_angles, &self.h_angles, &self.intensity);
        if v_angles.len() < 2 || h_angles.len() < 2 {
            return 0.0;
        }

        let mut total_flux = 0.0;
        for h in 0..h_angles.len() - 1 {
            let d_phi = h_angles[h + 1] - h_angles[h];
            for v in 0..v_angles.len() - 1 {
                let v0 = v_angles[v];
                let v1 = v_angles[v + 1];
                let dv = v1 - v0;
                if dv <= 0.0 {
                    continue;
                }
                let i00 = intensity[h][v];
                let i01 = intensity[h][v + 1];
                let i10 = intensity[h + 1][v];
                let i11 = intensity[h + 1][v + 1];
                let i_top = 0.5 * (i00 + i10);
                let i_bot = 0.5 * (i01 + i11);

                /* Analytical integral of bilinear I(v) * sin(v) dv over [v0, v1] */
                let term1 = i_top * (cosf(v0) - cosf(v1));
                let term2 = ((i_bot - i_top) / dv) * (sinf(v1) - sinf(v0) - dv * cosf(v1));
                total_flux += d_phi * (term1 + term2);
            }
        }

        total_flux
    }

    pub fn packed_size(&self) -> usize {
        if !self.v_angles.is_empty() && !self.h_angles.is_empty() {
            return 2 + self.h_angles.len() + self.v_angles.len() + self.h_angles.len() * self.v_angles.len();
        }
        0
    }

    /// `data` must have room for `packed_size()` values.
    pub fn pack(&self, data: &mut [f32]) {
        if self.packed_size() == 0 {
            return;
        }
        data[0] = f32::from_bits(self.h_angles.len() as u32);
        data[1] = f32::from_bits(self.v_angles.len() as u32);
        let mut at = 2;
        for part in [&self.h_angles, &self.v_angles].into_iter().chain(&self.intensity) {
            data[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
    }

    fn parse(&mut self, ies: &[u8]) -> Option<IesType> {
        if ies.is_empty() {
            return None;
        }

        let mut parser = IesTextParser::new(ies);
        if parser.eof() {
            return None;
        }

        /* Handle the tilt data block. */
        if parser.rest().starts_with(b"\nTILT=INCLUDE") {
            parser.skip(13);
            parser.get_double(); /* Lamp to Luminaire geometry */
            let num_tilt = parser.get_long() as i32; /* Amount of tilt angles and factors */
            /* Skip over angles and factors. */
            for _ in 0..2i32.wrapping_mul(num_tilt) {
                parser.get_double();
                if parser.error {
                    return None;
                }
            }
        } else {
            /* Skip to next line. */
            parser.skip(1);
            parser.find(b"\n");
        }

        if parser.eof() {
            return None;
        }
        parser.skip(1);

        parser.get_long(); /* Number of lamps */
        parser.get_double(); /* Lumens per lamp */
        let mut factor = parser.get_double(); /* Candela multiplier */
        let v_angles_num = parser.get_long() as i32; /* Number of vertical angles */
        let h_angles_num = parser.get_long() as i32; /* Number of horizontal angles */
        let ty = match parser.get_long() as i32 {
            /* Photometric type */
            1 => IesType::C,
            2 => IesType::B,
            3 => IesType::A,
            _ => return None,
        };

        parser.get_long(); /* Unit of the geometry data */
        parser.get_double(); /* Width */
        parser.get_double(); /* Length */
        parser.get_double(); /* Height */
        factor *= parser.get_double(); /* Ballast factor */
        factor *= parser.get_double(); /* Ballast-Lamp Photometric factor */
        parser.get_double(); /* Input Watts */

        /* Intensity values in IES files are specified in candela (lumen/sr), a photometric quantity.
         * Cycles expects radiometric quantities, though, which requires a conversion.
         * However, the Luminous efficacy (ratio of lumens per Watt) depends on the spectral distribution
         * of the light source since lumens take human perception into account.
         * Since this spectral distribution is not known from the IES file, a typical one must be
         * assumed. The D65 standard illuminant has a Luminous efficacy of 177.83, which is used here to
         * convert to Watt/sr. A more advanced approach would be to add a Blackbody Temperature input to
         * the node and numerically integrate the Luminous efficacy from the resulting spectral
         * distribution. Also, the Watt/sr value must be multiplied by 4*pi to get the Watt value that
         * Cycles expects for lamp strength. Therefore, the conversion here uses 4*pi/177.83 as a Candela
         * to Watt factor.
         */
        factor *= 0.0706650768394;

        /* The original does not check the counts: it runs out of memory on negative ones. Here such a file is refused.
         * Reading stops at the first missing number, so a wrong large count costs nothing. */
        if v_angles_num < 0 || h_angles_num < 0 {
            return None;
        }

        for _ in 0..v_angles_num {
            self.v_angles.push(parser.get_double() as f32);
            if parser.error {
                return None;
            }
        }

        for _ in 0..h_angles_num {
            self.h_angles.push(parser.get_double() as f32);
            if parser.error {
                return None;
            }
        }

        for _ in 0..h_angles_num {
            let mut row = Vec::with_capacity(self.v_angles.len());
            for _ in 0..v_angles_num {
                row.push((factor * parser.get_double()) as f32);
                if parser.error {
                    return None;
                }
            }
            self.intensity.push(row);
        }

        if parser.error { None } else { Some(ty) }
    }

    /* Processing functions to turn file contents into the format that Cycles expects.
     * Handles type conversion (the output format is based on Type C), symmetry/mirroring,
     * value shifting etc.
     * Note that this code is much more forgiving than the spec. For example, in type A and B,
     * the range of vertical angles officially must be either exactly 0°-90° or -90°-90°.
     * However, in practice, IES files are all over the place. Therefore, the handling is as
     * flexible as possible, and tries to turn any input into something useful. */

    fn process_type_b(&mut self) {
        /* According to the standard, Type B defines a different coordinate system where the polar axis
         * is horizontal, not vertical.
         * To avoid over complicating the conversion logic, we just transpose the angles and use the
         * regular Type A/C coordinate system. Users can just rotate the light to get the "proper"
         * orientation. */
        self.intensity =
            (0..self.v_angles.len()).map(|i| self.intensity.iter().map(|row| row[i]).collect()).collect();
        core::mem::swap(&mut self.h_angles, &mut self.v_angles);

        if angle_close(self.h_angles[0], 0.0) {
            /* File angles cover 0°-90°. Mirror that to -90°-90°, and shift to 0°-180° to match Cycles. */
            let hnum = self.h_angles.len();
            let mut new_h_angles = Vec::with_capacity(2 * hnum - 1);
            let mut new_intensity = Vec::with_capacity(2 * hnum - 1);
            for i in (1..hnum).rev() {
                new_h_angles.push(90.0 - self.h_angles[i]);
                new_intensity.push(self.intensity[i].clone());
            }
            for i in 0..hnum {
                new_h_angles.push(90.0 + self.h_angles[i]);
                new_intensity.push(self.intensity[i].clone());
            }
            self.h_angles = new_h_angles;
            self.intensity = new_intensity;
        } else {
            /* File angles cover -90°-90°. Shift to 0°-180° to match Cycles. */
            for a in &mut self.h_angles {
                *a += 90.0;
            }
        }

        if angle_close(self.v_angles[0], 0.0) {
            /* File angles cover 0°-90°. Mirror that to -90°-90°, and shift to 0°-180° to match Cycles. */
            let vnum = self.v_angles.len();
            let mut new_v_angles = Vec::with_capacity(2 * vnum - 1);
            for i in (1..vnum).rev() {
                new_v_angles.push(90.0 - self.v_angles[i]);
            }
            for i in 0..vnum {
                new_v_angles.push(90.0 + self.v_angles[i]);
            }
            for row in &mut self.intensity {
                let mut new_intensity = Vec::with_capacity(2 * vnum - 1);
                for j in (1..vnum).rev() {
                    new_intensity.push(row[j]);
                }
                new_intensity.extend_from_slice(row);
                *row = new_intensity;
            }
            self.v_angles = new_v_angles;
        } else {
            /* File angles cover -90°-90°. Shift to 0°-180° to match Cycles. */
            for a in &mut self.v_angles {
                *a += 90.0;
            }
        }
    }

    fn process_type_a(&mut self) {
        /* Convert vertical angles - just a simple offset. */
        for a in &mut self.v_angles {
            *a += 90.0;
        }

        let mut new_h_angles = Vec::with_capacity(2 * self.h_angles.len());
        let mut new_intensity = Vec::with_capacity(2 * self.h_angles.len());

        /* Type A goes from -90° to 90°, which is mapped to 270° to 90° respectively in Type C. */
        for i in (0..self.h_angles.len()).rev() {
            new_h_angles.push(180.0 - self.h_angles[i]);
            new_intensity.push(self.intensity[i].clone());
        }

        /* If the file angles start at 0°, we need to mirror around that.
         * Since the negative input range (which we generate here) maps to 180° to 270°,
         * it comes after the original entries in the output. */
        if angle_close(self.h_angles[0], 0.0) {
            for i in 1..self.h_angles.len() {
                new_h_angles.push(180.0 + self.h_angles[i]);
                new_intensity.push(self.intensity[i].clone());
            }
        }

        self.h_angles = new_h_angles;
        self.intensity = new_intensity;
    }

    fn process_type_c(&mut self) {
        if angle_close(self.h_angles[0], 90.0) {
            /* Some files are stored from 90° to 270°, so rotate them to the regular 0°-180° range. */
            for a in &mut self.h_angles {
                *a -= 90.0;
            }
        }

        if self.h_angles.len() == 1 {
            self.h_angles[0] = 0.0;
            self.h_angles.push(360.0);
            self.intensity.push(self.intensity[0].clone());
        }

        if angle_close(self.h_angles[self.h_angles.len() - 1], 90.0) {
            /* Only one quadrant is defined, so we need to mirror twice (from one to two, then to four).
             * Since the two->four mirroring step might also be required if we get an input of two
             * quadrants, we only do the first mirror here and later do the second mirror in either case.
             */
            self.mirror(180.0);
        }

        if angle_close(self.h_angles[self.h_angles.len() - 1], 180.0) {
            /* Mirror half to the full range. */
            self.mirror(360.0);
        }

        /* Some files skip the 360° entry (contrary to standard) because it's supposed to be identical to
         * the 0° entry. If the file has a discernible order in its spacing, just fix this. */
        let hnum = self.h_angles.len();
        if angle_close(self.h_angles[0], 0.0) && !angle_close(self.h_angles[hnum - 1], 360.0) {
            let last_step = self.h_angles[hnum - 1] - self.h_angles[hnum - 2];
            let first_step = self.h_angles[1] - self.h_angles[0];
            let gap_step = 360.0 - self.h_angles[hnum - 1];
            if angle_close(last_step, gap_step) || angle_close(first_step, gap_step) {
                self.h_angles.push(360.0);
                self.intensity.push(self.intensity[0].clone());
            }
        }
    }

    /// Appends the horizontal angles once more, turned round at the last one.
    fn mirror(&mut self, end: f32) {
        for i in (0..self.h_angles.len() - 1).rev() {
            self.h_angles.push(end - self.h_angles[i]);
            self.intensity.push(self.intensity[i].clone());
        }
    }

    fn process(&mut self, ty: IesType) -> bool {
        if self.h_angles.is_empty() || self.v_angles.is_empty() {
            return false;
        }

        match ty {
            IesType::A => self.process_type_a(),
            IesType::B => self.process_type_b(),
            IesType::C => self.process_type_c(),
        }

        /* Convert from deg to rad. */
        for a in self.v_angles.iter_mut().chain(&mut self.h_angles) {
            *a *= M_PI_F / 180.0;
        }

        true
    }
}

fn angle_close(a: f32, b: f32) -> bool {
    fabsf(a - b) < 1e-4
}

/// Reads numbers one after the other, with C's `strtod` and `strtol`.
struct IesTextParser {
    text: Vec<u8>,
    /// Where to read next; `None` stands for the original's null pointer.
    data: Option<usize>,
    error: bool,
}

impl IesTextParser {
    fn new(ies: &[u8]) -> Self {
        /* A C string ends at the first zero byte. */
        let end = ies.iter().position(|&b| b == 0).unwrap_or(ies.len());
        let text = ies[..end].iter().map(|&b| if b == b',' { b' ' } else { b }).collect();
        let mut parser = IesTextParser { text, data: Some(0), error: false };
        parser.find(b"\nTILT=");
        parser
    }

    fn rest(&self) -> &[u8] {
        self.data.map_or(&[], |at| &self.text[at..])
    }

    /// `strstr`: goes to where `what` begins.
    fn find(&mut self, what: &[u8]) {
        let at = self.rest().windows(what.len()).position(|w| w == what);
        self.data = match (self.data, at) {
            (Some(data), Some(at)) => Some(data + at),
            _ => None,
        };
    }

    fn skip(&mut self, n: usize) {
        self.data = self.data.map(|at| at + n);
    }

    fn eof(&self) -> bool {
        self.rest().is_empty()
    }

    /// Takes what `read` found: the value and how many bytes it used.
    fn get<T: Default>(&mut self, read: fn(&[u8]) -> Option<(T, usize)>) -> T {
        match read(self.rest()) {
            Some((val, used)) => {
                self.skip(used);
                val
            }
            None => {
                self.data = None;
                self.error = true;
                T::default()
            }
        }
    }

    fn get_double(&mut self) -> f64 {
        self.get(strtod)
    }

    fn get_long(&mut self) -> i64 {
        self.get(strtol)
    }
}

/// Leading white space and sign: where the number begins, and if it is negative.
fn number_start(s: &[u8]) -> (usize, bool) {
    let mut at = s.iter().take_while(|b| matches!(b, b' ' | b'\t'..=b'\r')).count();
    let negative = s.get(at) == Some(&b'-');
    if negative || s.get(at) == Some(&b'+') {
        at += 1;
    }
    (at, negative)
}

fn count_digits(s: &[u8]) -> usize {
    s.iter().take_while(|b| b.is_ascii_digit()).count()
}

/// C's `strtol(s, &end, 10)`: value and bytes used, or `None` if there is no number.
fn strtol(s: &[u8]) -> Option<(i64, usize)> {
    let (start, negative) = number_start(s);
    let n = count_digits(&s[start..]);
    if n == 0 {
        return None;
    }
    let mut val = 0i64;
    for &b in &s[start..start + n] {
        let d = (b - b'0') as i64;
        val = val.saturating_mul(10);
        val = if negative { val.saturating_sub(d) } else { val.saturating_add(d) };
    }
    Some((val, start + n))
}

/// C's `strtod(s, &end)`: value and bytes used, or `None` if there is no number.
fn strtod(s: &[u8]) -> Option<(f64, usize)> {
    let (start, negative) = number_start(s);
    let r = &s[start..];
    let sign = |v: f64| if negative { -v } else { v };

    let word = |w: &str| r.len() >= w.len() && r[..w.len()].eq_ignore_ascii_case(w.as_bytes());
    for (w, v) in [("infinity", f64::INFINITY), ("inf", f64::INFINITY), ("nan", f64::NAN)] {
        if word(w) {
            return Some((sign(v), start + w.len()));
        }
    }
    if word("0x")
        && let Some((v, n)) = hex_float(&r[2..])
    {
        return Some((sign(v), start + 2 + n));
    }

    let whole = count_digits(r);
    let mut n = whole;
    let mut fraction = 0;
    if r.get(n) == Some(&b'.') {
        fraction = count_digits(&r[n + 1..]);
        if whole + fraction > 0 {
            n += 1 + fraction;
        }
    }
    if whole + fraction == 0 {
        return None;
    }
    n += exponent_len(&r[n..], b'e');
    /* Only ASCII characters of a number are left, and Rust rounds correctly as glibc does. */
    let v: f64 = core::str::from_utf8(&r[..n]).ok()?.parse().ok()?;
    Some((sign(v), start + n))
}

/// Length of `e+12` and the like; 0 if there are no digits after the letter.
fn exponent_len(s: &[u8], letter: u8) -> usize {
    if s.first().map(u8::to_ascii_lowercase) != Some(letter) {
        return 0;
    }
    let sign = matches!(s.get(1), Some(b'+' | b'-')) as usize;
    match count_digits(&s[1 + sign..]) {
        0 => 0,
        n => 1 + sign + n,
    }
}

/// What follows `0x`: value and bytes used.
fn hex_float(s: &[u8]) -> Option<(f64, usize)> {
    let (mut mantissa, mut exp, mut n, mut digits, mut point) = (0u64, 0i64, 0, 0, false);
    for &b in s {
        if b == b'.' && !point {
            point = true;
        } else if let Some(d) = (b as char).to_digit(16) {
            digits += 1;
            if mantissa < 1 << 58 {
                mantissa = mantissa << 4 | d as u64;
                exp -= 4 * point as i64;
            } else {
                /* Too far right to count, except for rounding. */
                mantissa |= (d != 0) as u64;
                exp += 4 * !point as i64;
            }
        } else {
            break;
        }
        n += 1;
    }
    if digits == 0 {
        return None;
    }
    let len = exponent_len(&s[n..], b'p');
    if len > 0 {
        exp = exp.saturating_add(strtol(&s[n + 1..])?.0);
    }
    /* In two steps, so that the power of two itself does not run out of range. */
    let e = exp.clamp(-2200, 2200) as i32;
    let v = mantissa as f64 * 2f64.powi(e / 2) * 2f64.powi(e - e / 2);
    Some((v, n + len))
}
