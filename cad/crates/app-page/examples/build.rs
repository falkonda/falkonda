//! Builds the program of the page for the browser and lays it beside this crate: `cargo run -p app-page --example build`.
//! Needs the target once: `rustup target add wasm32-unknown-unknown`.
use std::path::Path;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = here.join("../../target/page");
    let mut c = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    c.current_dir(here).args(["rustc", "--locked", "--release", "--lib", "--crate-type", "cdylib", "--target", "wasm32-unknown-unknown", "--target-dir"]).arg(&out);
    for (k, v) in [("OPT_LEVEL", "s"), ("LTO", "fat"), ("CODEGEN_UNITS", "1"), ("PANIC", "abort"), ("STRIP", "true"), ("DEBUG", "0")] { c.env(format!("CARGO_PROFILE_RELEASE_{k}"), v); }
    // folders of whoever builds it do not belong into a file that is passed on
    let home = std::env::var("CARGO_HOME").or_else(|_| std::env::var("HOME").map(|h| h + "/.cargo")).unwrap_or_default();
    let root = here.join("../..").canonicalize().map(|p| p.display().to_string()).unwrap_or_default();
    c.env("RUSTFLAGS", format!("--remap-path-prefix={home}=/c --remap-path-prefix={root}=/f"));
    if !c.status().is_ok_and(|s| s.success()) { eprintln!("It did not build."); return ExitCode::FAILURE; }
    let Ok(b) = std::fs::read(out.join("wasm32-unknown-unknown/release/app_page.wasm")) else { eprintln!("Nothing was built."); return ExitCode::FAILURE };
    let z = miniz_oxide::deflate::compress_to_vec_zlib(&b, 10);
    let stamp = app_page::html::stamp(&here.join("..")).unwrap_or_default();
    if std::fs::write(here.join("page.bin"), &z).and_then(|()| std::fs::write(here.join("page.stamp"), stamp + "\n")).is_err() { eprintln!("It could not be written."); return ExitCode::FAILURE; }
    println!("The program: {} bytes, {} packed.", b.len(), z.len());
    ExitCode::SUCCESS
}
