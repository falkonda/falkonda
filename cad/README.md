# Falkonda CAD

One native program for modelling, simulation, realistic pictures and mesh work, in Rust, for
Windows and Linux first. Its measure is Fusion 360: what Fusion can do is the minimum.

The command and the package are called `cad-app`; that name stands in one place, `[workspace.metadata.app]`
in `Cargo.toml`. The user interface was designed as a clickable concept first (`concept/`); the
program is built from it now. What it can do so far, and what comes next, is in
[docs/APP.md](docs/APP.md). For everybody who uses it: [strength and heat](docs/guide/strength-and-heat.md), [air and water](docs/guide/air-and-water.md), [shafts, bearings, bolts and springs that hold](docs/guide/machine-parts.md), [sheet metal](docs/guide/sheet-metal.md), [plastic parts that snap together](docs/guide/plastic-parts.md), [meshes](docs/guide/meshes.md), [robots for simulators](docs/guide/robots.md), [frames and cut lists](docs/guide/frames.md), [furniture and boxes of wood](docs/guide/wood.md), [files of other programs](docs/guide/files.md), [3D printing](docs/guide/printing.md), [milling](docs/guide/milling.md), [can it be made?](docs/guide/can-it-be-made.md), [compare two versions](docs/guide/compare.md), [parts out of sheets](docs/guide/cutting-sheets.md), [patterns for fabric and leather](docs/guide/patterns.md), [moulds](docs/guide/moulds.md), [3D mice, trackpads and touch screens](docs/guide/3d-mouse-and-touch.md), [assemblies](docs/guide/assemblies.md), [gears](docs/guide/gears.md) and [how they go together](docs/guide/assemblies.md#how-it-goes-together), [does it still fit?](docs/guide/assemblies.md#does-it-still-fit-when-every-part-is-a-bit-off), [a page for somebody without the program](docs/guide/showing.md), [pictures and product videos](docs/guide/pictures-and-videos.md), also [from a script](docs/guide/videos-from-a-script.md). The scripting language has a command-line program of its own, `kern`.

## Build and test

Needed: Rust (tested with 1.100.1), git and bash. Works the same on Windows and Linux;
on Windows run the commands in Git Bash.

GitHub builds and tests every change of the code on both systems (`.github/workflows/test.yml`). This
uses up the monthly allowance of the account, so push seldom rather than after every commit. They run on `main`; for
a branch, start them by hand under Actions. The first build after a change of the kernel or the packages takes about
30 minutes on Linux and 35 to 50 on Windows. It is kept, so later runs are much shorter.

```bash
./kernel/setup.sh
```
```bash
cargo test --locked
```
```bash
cargo build --release --locked -p app
```

The program with the window is then `target/release/app`. `./packaging/linux/package.sh` makes a
package of it that can be installed on Ubuntu and Debian; it lies in `dist/` afterwards.

**The first command is needed once in every new clone.** The program needs fixes in the
kernel that are not public yet, so without it `cargo build` stops with "patch
location … does not contain packages matching `occt-…`". The script fetches the public kernel from GitHub and adds the changes kept in
`kernel/patches`. See [kernel/README.md](kernel/README.md).

It also puts `../ecad` beside this folder: the circuit boards of Falkonda, which this program reads. They are worked on in the public
[falkonda/falkonda](https://github.com/falkonda/falkonda), folder `ecad/`, and there this program lies beside them as `cad/`.

To keep build output on another disk, write `target-dir` under `[build]` in
`.cargo/config.toml`; git ignores that file.

## What is where

| Folder | |
|---|---|
| `crates/app-board`, `crates/app-case` | a circuit board of KiCad and the case around it |
| `crates/app` | the program: window, panels, tools, files |
| `crates/app-ui`, `app-draw`, `app-stage` | the interface, drawing on the graphics card, the 3D stage |
| `crates/app-paper` | workshop drawings: views, sizes, tolerances, PDF and DXF |
| `crates/app-joint` | assemblies: joints, the solver, movement ([docs/ASSEMBLY.md](docs/ASSEMBLY.md)) |
| `crates/app-doc`, `app-engine`, `app-sketch` | what a project holds, how its steps become a body, the sketch solver |
| `packaging/` | what makes a package to install |
| `kernel/` | changes to the kernel that are not public yet, and the script that applies them |
| `renderer/` | the renderer for realistic pictures, taken in as it is from its own repository |
| `concept/` | the approved design as a clickable page; `concept/DESIGN.md` holds its rules |
| `docs/` | [the program](docs/APP.md), [decisions](docs/DECISIONS.md), [licences](docs/LICENCES.md) |
| `tools/` | `regress` compares two builds of `kern` with 251 stored scripts |

## The kernel

All geometry comes from [OCCT-Rust](https://github.com/Thrivima-Labs/OCCT-Rust), Thrivima's port
of Open CASCADE 8.0.2 to Rust. It is a separate library that anybody can use, and this app
uses it like any other program would, pinned to one revision in `Cargo.toml`. Nothing of the
app goes into the kernel; improvements to the kernel go to Thrivima as pull requests.

## The language

Scripts, and what connects them to the kernel, come from [PartScript](https://github.com/falkonda/PartScript), pinned to one commit in
`Cargo.toml`. Until December 2026 this repository had a copy of it in `crates/kern-*`. **Change it over there**, then set the new commit in
`Cargo.toml` (three lines) and run `cargo update -p kern-script`. PartScript is public: nothing of this app goes into it.

Both pin the same revision of the kernel with the same patches. A patch that `kern-occt` needs goes into both: copy `kernel/patches`,
`kernel/expected-tree` and `kernel/setup.sh` together.

## The renderer

Realistic pictures come from [Falkonda-render](https://github.com/falkonda/Falkonda-render), a port of Blender's Cycles to Rust in a
repository of its own. Its source lies in `renderer/`, so that the app builds from one repository. **Change nothing in
there**: change it over there, then take it in with `renderer/update.sh`. The page "Picture" is described in [docs/APP.md](docs/APP.md), "Pictures".

## Licence

The app is free software under the GNU General Public License, version 3 or any later version:
[LICENSE](LICENSE). The crates `kern-*`, which come from PartScript, are under the Apache License 2.0.
The kernel has its own licence. What all of them ask of a copy that is passed on: [docs/LICENCES.md](docs/LICENCES.md).
