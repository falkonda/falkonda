fn main() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let is_arm = std::env::var("TARGET").unwrap().starts_with("thumb");
    println!("cargo:rustc-link-arg=-T{dir}/{}", if is_arm { "stm32f103.x" } else { "esp32c3.x" });
    println!("cargo:rustc-link-arg=--nmagic");
    println!("cargo:rerun-if-changed=stm32f103.x");
    println!("cargo:rerun-if-changed=esp32c3.x");
}
