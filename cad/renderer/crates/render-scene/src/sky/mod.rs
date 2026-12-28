//! Sky models (`third_party/sky`): the colours of a clear sky and of the sun in it.

pub mod sky_hosek;
mod sky_hosek_data;
mod sky_math;
pub mod sky_multiple_scattering;
pub mod sky_single_scattering;

pub use sky_hosek::*;
pub use sky_multiple_scattering::*;
pub use sky_single_scattering::*;
