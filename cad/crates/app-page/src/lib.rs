//! One file that shows parts and assemblies in any browser, on a phone too, without network.
//!
//! [`pack`] is what such a page holds of a design, written small. `run` is the program inside of the page: this same crate, built for
//! WebAssembly, draws the stage of the window and answers to fingers and mouse. [`html`] puts both into one file.
pub mod pack;
#[cfg(not(target_arch = "wasm32"))]
pub mod html;
#[cfg(not(target_arch = "wasm32"))]
pub mod poster;
#[cfg(not(target_arch = "wasm32"))]
pub mod sample;
#[cfg(target_arch = "wasm32")]
mod run;
