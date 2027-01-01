//! Adds up the usage numbers of those who switched them on. It keeps sums for each day and nothing else: no message, no
//! address of a connection, no time of the day.

pub mod message;
#[cfg(target_arch = "wasm32")]
mod server;
