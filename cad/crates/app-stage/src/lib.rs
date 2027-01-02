//! What stands on the 3D stage: shapes made of triangles, the camera, and finding what lies under the pointer.
//! Knows neither the graphics card nor the kernel.
pub mod cam;
pub mod fill;
pub mod gauge;
pub mod mesh;
pub mod near;
mod scene;
pub mod slice;
pub mod touch;

pub use cam::{Cam, DEEP, Eye, FLAT, corners};
pub use mesh::{CAP, FAR, Cut, EdgeLine, Hit, Mesh, Ray, corner};
pub use scene::{Bent, Item, Look, Mode, Paint, Picked, PickedEdge, Print, Scene, Sheet, Skins, Surface, Tris};
pub use slice::{Ring, filled};
