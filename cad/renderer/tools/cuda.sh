#!/usr/bin/env bash
# Builds the kernel for graphics cards of NVIDIA, from the same source as the one for the processor, and puts it packed into
# crates/render-cuda/program. A test there fails when the source has changed since.
# Needs once:
#   rustup toolchain install nightly --profile minimal -c rust-src -c llvm-bitcode-linker -c llvm-tools
set -euo pipefail
cd "$(dirname "$0")/.."
out="$PWD/target/cuda"
# sm_75: every card since 2018 (GTX 16, RTX 20) and later.
( cd crates/render-cuda-kernel && RUSTFLAGS="-Ctarget-cpu=${CPU:-sm_75}" CARGO_TARGET_DIR="$out" \
    cargo +nightly build --release --target nvptx64-nvidia-cuda -Zbuild-std=core )
# Again from the optimized bitcode, for rustc cannot hand on these options: a multiplication and an addition in one step, and
# divisions that may be off by the last bit. The original compiles its kernel for cards like that, too.
bitcode=$(ls -t "$out"/nvptx64-nvidia-cuda/release/build/render-cuda-kernel/*/out/render_cuda_kernel.optimized.o | head -1)
llc=$(find "$(rustc +nightly --print sysroot)" -name llc | head -1)
"$llc" -O3 -mcpu="${CPU:-sm_75}" -mattr=+ptx70 --nvptx-fma-level=2 --fp-contract=fast --nvptx-prec-divf32=1 "$bitcode" -o "$out/long.ptx"
cargo run -q --release -p render-cuda --example shorten -- "$out/long.ptx" "$out/kernel.ptx"
mkdir -p crates/render-cuda/program
gzip -9n < "$out/kernel.ptx" > crates/render-cuda/program/kernel.ptx.gz
STAMP_CARD_PROGRAM=1 cargo test -q --release -p render-cuda --test program > /dev/null
ls -l "$out/kernel.ptx" crates/render-cuda/program/kernel.ptx.gz
