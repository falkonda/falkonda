//! The names that are printed beside parts.

use super::Converter;
use crate::binary::board::Part;
use ecad_geom::Angle;
use ecad_import::board::Footprint;

impl Converter<'_> {
    pub fn marks(&mut self, _f: &mut Footprint, _p: &Part, _size: (i64, i64), _angle: Angle) {}
}
