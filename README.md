# Falkonda

**Circuit boards and the parts around them, in one fast, native program written in Rust.** Draw a schematic, let Falkonda place and
route the board, and get a case that fits it. Change one, and the other follows. No cloud, no account.

Falkonda is two programs in one window:

- **Circuit boards:** schematic, automatic placement and routing, 3D, simulation, factory files. It opens and saves KiCad's own files.
  Everything it can do, with measured numbers: [falkonda-ecad](https://github.com/falkonda/falkonda-ecad).
- **3D parts:** sketches with rules, extrude, revolve, sweep, loft, holes, threads, rounds, shells, patterns, sections, a script for each
  part, realistic pictures, and a turning film. It opens STEP, Fusion 360 and SolidWorks files. [How it is built](cad/docs/APP.md).

> [!WARNING]
> This is an early version that is still being tested, and there is no download yet. Look through every design before you order or
> print it, and measure a part that has to fit. A board with mains voltage must be checked by someone qualified, whatever Falkonda says.

## Use it

Build it as described [below](#build-it). `ecad help` shows the commands for circuit boards.

- **A new board**: "New circuit board" on the first page. "Build your first board" there leads through one step by step.
- **Its case**: "Make a case" at the top while a board is open.
- **The case decides**: "Give it another size" in the card of the case, or a plug's place along its wall, then "Change the board".
- **The board decides**: change it and save it. The case follows.

If the graphics card makes trouble, Falkonda tries other ways to draw by itself and says what went wrong.

## What is missing

- **Windows** was hardly tried on real computers so far. **macOS** has never been tried.
- **3D parts:** assemblies, workshop drawings and strength simulation are not there yet. Some rounds fail where many edges meet, and at
  some the volume comes out slightly wrong without a warning.
- **Pictures on the graphics card** need an NVIDIA card from 2018 or later. Without one the processor does it.

## Build it

You need [Rust](https://rustup.rs) 1.100 or newer, git and bash, and on Ubuntu or Debian these packages:

```sh
sudo apt install build-essential pkg-config libasound2-dev fonts-ubuntu fonts-noto-core mesa-vulkan-drivers
```

```sh
cad/kernel/setup.sh          # once: gets the kernel
cargo run --release          # the window; the first build takes about 20 minutes on 4 cores
cargo run --release -- board.kicad_pcb
cargo test
```

`cargo xtask package` makes the download for Linux, `cargo xtask windows` the one for Windows (needs Inno Setup 6). The first needs `zig` and `cargo-zigbuild`, both more than an hour and 8 GB of memory, most of it for the
small program that opens Fusion 360 and SolidWorks.

## Where to change what

This repository joins programs that have homes of their own. [CLAUDE.md](CLAUDE.md) says what lies where, and
[CONTRIBUTING.md](CONTRIBUTING.md) how to help.

## Licence

Falkonda is free software under the [GNU GPL](LICENSE), version 3 or later. Its kernel for 3D shapes is
[OCCT-Rust](https://github.com/Thrivima-Labs/OCCT-Rust), based on Open CASCADE Technology, with our changes in `cad/kernel/patches`, under
the LGPL 2.1 with an exception. Its pictures come from a port of Blender's Cycles, under the Apache License 2.0.
[NOTICES.txt](NOTICES.txt) names everybody whose work is in it.

It is not connected with or endorsed by KiCad, Blender, Open CASCADE, Autodesk or Dassault Systèmes. These names belong to their owners, and
only say what Falkonda works with or began from.
