<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/engine.webp">
    <img src="docs/pictures/engine-turning.webp" width="100%" alt="A radial engine with seven finned cylinders runs: its crank turns, and in two cylinders that are cut open the pistons go up and down">
  </picture>
</p>

<h1 align="center">Falkonda</h1>

<p align="center">
  <b>Circuit boards and 3D parts in one fast, native program written in Rust.</b><br>
  Draw a schematic, and Falkonda places and routes the board. Draw a part, see whether it holds, let it move, print it or show it in a picture.<br>
  Free and open source. No cloud, no account.
</p>

<p align="center">
  <a href="https://github.com/falkonda/falkonda/releases/latest/download/falkonda-linux.tar.xz"><img src="docs/pictures/get-linux.svg" height="56" alt="Download for Linux, early test version"></a>
  <a href="https://github.com/falkonda/falkonda/releases/latest/download/Falkonda-Setup.exe"><img src="docs/pictures/get-windows.svg" height="56" alt="Download for Windows, early test version"></a>
  <a href="docs/guide/README.md"><img src="docs/pictures/read-guide.svg" height="56" alt="Read the guide: from an empty page to a board"></a>
</p>

<p align="center"><sub>
  The engine has 85 parts and was drawn for this page, in <a href="https://github.com/falkonda/PartScript/blob/main/examples/radial-engine.kern">a script</a>.
  Falkonda made the film. Nobody has built the engine.
</sub></p>

> [!WARNING]
> This is an early test version. Look through every design before you order or print it, and measure a part that has to fit. A board
> with mains voltage must be checked by someone qualified, whatever Falkonda says.

## Circuit boards

![CERN's VME-WREN board in Falkonda's 3D view: a green board full of chips, with long white connectors along its edge](docs/pictures/cern-board-3d.webp)

<p align="center"><i>A board of CERN with 1,508 parts on 12 layers of copper, opened from its KiCad file.</i></p>

![The same board from above, close: hundreds of red and blue tracks run from a large chip to its memory](docs/pictures/cern-board-tracks.webp)

<p align="center"><i>The same board, close to its processor and memory.</i></p>

- **From the schematic to the board:** Falkonda places the parts and lays the tracks by itself, or you do it by hand.
- **It opens and saves KiCad's own files**, and reads those of Altium, Eagle, OrCAD, Allegro, PADS, EasyEDA, DipTrace and CADSTAR, with the next version also P-CAD and LTspice.
- **It checks** the rules of the board, its supply, fast signals and heat, and says how to repair what is wrong.
- **It makes the files for the factory**, also for boards that bend and for several boards in one product.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/schematic-to-board-still.webp">
    <img src="docs/pictures/schematic-to-board.webp" width="100%" alt="A film of Falkonda's window: the schematic of a weather station, its parts find their places, the board gets smaller, tracks appear, the board stands there in 3D, and then its display counts the seconds">
  </picture>
</p>

<p align="center"><i>From the schematic to the board: parts placed, tracks laid, shown in 3D, switched on. The waiting is cut out.</i></p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/station-runs.webp">
    <img src="docs/pictures/station-running.webp" width="100%" alt="The weather station running in Falkonda: the clock on its display counts, a blue lamp blinks, and sliders set what the sensors feel">
  </picture>
</p>

<p align="center"><i>The board runs its real program before it is built. The sliders are the weather.</i></p>

[Everything it can do, with measured numbers](ecad/README.md).

## 3D parts

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/sketch-to-part-still.webp">
    <img src="docs/pictures/sketch-to-part.webp" width="100%" alt="A film of Falkonda's window: a slot and two circles are drawn, pulled up into a solid, and its edges get round">
  </picture>
</p>

<p align="center"><i>Draw a shape, pull it up, round its edges.</i></p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/engine-in-falkonda.webp">
    <img src="docs/pictures/engine-in-window.webp" width="100%" alt="The engine turning in Falkonda's window, with the list of its parts on the left and its mass and size on the right">
  </picture>
</p>

<p align="center"><i>The engine from the top of this page in the window, turning. Falkonda looks whether parts run into each other.</i></p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/simulate-still.webp">
    <img src="docs/pictures/simulate.webp" width="100%" alt="A red and white barrier beside its circuit board in Falkonda. A click on Run, a click on the button of the board, and the arm swings up, waits and comes down again, while the speed and the current of the motor are drawn beside it">
  </picture>
</p>

<p align="center"><i>The whole product runs before it exists: the program on the board turns the motor, and the motor lifts the arm with its true weight.</i></p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/milling-still.webp">
    <img src="docs/pictures/milling.webp" width="100%" alt="An aluminium part is milled from both sides in Falkonda's simulation: the tool clears the block, layer by layer, until the part is left">
  </picture>
</p>

<p align="center"><i>Falkonda proposes the tools and steps for a mill and writes the G-code. No real machine has run it yet.</i></p>

| | |
| --- | --- |
| <picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/strength-still.webp"><img src="docs/pictures/strength.webp" alt="A force pulls on an arm. It bends, and colours from blue to red show where the load is high"></picture> | <picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/printing-still.webp"><img src="docs/pictures/printing.webp" alt="The arm grows on the plate of a 3D printer, layer by layer"></picture> |
| **Does it hold?** Strength and heat, before it is made | **Print it.** The slicer is built in |
| <picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/sheet-metal-still.webp"><img src="docs/pictures/sheet-metal.webp" alt="A tray of sheet metal folds flat and up again"></picture> | <picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/pictures/picture-still.webp"><img src="docs/pictures/picture.webp" alt="The arm in blue anodised aluminium turns on a dark ground, as in a photo"></picture> |
| **Bend it** from sheet metal, and save the flat shape for the laser | **Show it.** Realistic pictures and product videos |

<p align="center"><i>The arm bends 1,000 times less than the first of these shows. Nobody has printed or folded these parts.</i></p>

- **Draw it:** sketches with rules, extrude, revolve, sweep, loft, holes, threads, fillets, shells and patterns, or a [script](cad/docs/guide/partscript.md).
- **Put it together:** joints that move, screws that fit their holes, a parts list and workshop drawings.
- **Run the whole product:** the real program on its board turns the motors, and the parts move, push each other and fall. [How](cad/docs/guide/assemblies.md)
- **Mill it:** Falkonda proposes tools and steps, writes the G-code, and shows in a simulation what would go wrong. [How](cad/docs/guide/milling.md)
- **Bring what you have:** STEP, Fusion 360, SolidWorks, DXF, SVG and STL files.

[How it is built](cad/docs/APP.md)

## One changes, the other follows

![The case that Falkonda made around a weather station: its lid lifted, holes for the screws, the plug, the lights and a button](docs/pictures/board-and-case.webp)

<p align="center"><i>Click "Make a case" on a board. The plug, the button, the lights and the screws have their openings already.</i></p>

## Get it

| | Download | Then |
| --- | --- | --- |
| **Windows** 10 or 11 | [**Falkonda-Setup.exe**](https://github.com/falkonda/falkonda/releases/latest/download/Falkonda-Setup.exe) | Start it. It needs no administrator. |
| **Linux**, 64 bit, from 2018 on | [**falkonda-linux.tar.xz**](https://github.com/falkonda/falkonda/releases/latest/download/falkonda-linux.tar.xz) | Unpack it and double-click "Install Falkonda" in it. It needs no password. |

**Windows shows a blue warning**, "Windows protected your PC", because the file is not signed yet. Click "More info", then "Run anyway".
To be sure that a file is the one built here, compare it with `SHA256SUMS` on the [release](https://github.com/falkonda/falkonda/releases/latest),
or ask GitHub: `gh attestation verify Falkonda-Setup.exe -R falkonda/falkonda`.

**New versions come by themselves.** Falkonda looks for one every few hours, tells you what is new, and puts it in when you say so. If the new one does
not start, the old one comes back. You can switch that off under Settings.

## First steps

- **A new board**: "New circuit board" on the first page. "Build your first board" there leads through one step by step.
- **Its case**: "Make a case" at the top while a board is open.
- **The case decides**: "Give it another size" in the card of the case, or a plug's place along its wall, then "Change the board".
- **The board decides**: change it and save it. The case says so and shows what is different, and follows when you click "Take it over".
- **A picture or a turning video** of a part: the page "Picture". [How to](cad/docs/guide/pictures-and-videos.md).
- **In a terminal**: `ecad help` shows the commands for circuit boards.
- **Everything else**: [all guides](docs/guide/README.md). In Falkonda, press <kbd>F1</kbd>.

If the graphics card makes trouble, Falkonda tries other ways to draw by itself and says what went wrong.

## What is missing

- **Windows** was hardly tried on real computers so far. On a **Mac** nobody has tried it yet: it only runs on GitHub's test machines, and [you have to build it yourself](docs/guide/install.md#mac).
- **3D parts:** strength and heat are an estimate for single parts, not for assemblies. Some rounds fail where many edges meet;
  Falkonda says so then. A ball cut by a rod that just touches its pole can come out empty or whole without a warning.
- **3D printing, milling, sheet metal and boards that bend** were checked by calculation and tests only. Nothing was made from them yet, and no real
  machine has run the G-code.
- **Pictures on the graphics card** need an NVIDIA card from 2018 or later. Without one the processor does it.

## Something is wrong?

[Tell us](https://github.com/falkonda/falkonda/issues/new/choose) what you did, what you expected and what happened, and whether you use Windows or
Linux. Things that were hard to find count too. Everybody can read it, so only attach designs that may be seen.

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

`cargo xtask package` makes the download for Linux, `cargo xtask windows` the one for Windows (needs Inno Setup 6), `cargo xtask mac` the one for a Mac (on a Mac). The first needs `zig` and `cargo-zigbuild`, both more than an hour and 8 GB of memory, most of it for the
small program that opens Fusion 360 and SolidWorks.

## Where to change what

The source of everything is here: circuit boards in `ecad/`, 3D parts in `cad/`, and what joins them in `crates/`. [CLAUDE.md](CLAUDE.md) says what lies where, and
[CONTRIBUTING.md](CONTRIBUTING.md) how to help.

## Licence

Falkonda is free software under the [GNU GPL](LICENSE), version 3 or later. Its kernel for 3D shapes is
[OCCT-Rust](https://github.com/Thrivima-Labs/OCCT-Rust), based on Open CASCADE Technology, with our changes in `cad/kernel/patches`, under
the LGPL 2.1 with an exception. Its pictures come from a port of Blender's Cycles, under the Apache License 2.0.
[NOTICES.txt](NOTICES.txt) names everybody whose work is in it.

The board in the pictures is [VME-WREN](https://gitlab.com/kicad/code/kicad/-/tree/master/demos/vme-wren) by CERN, from KiCad's
demos, under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). So are the two pictures of it.

It is not connected with or endorsed by KiCad, Blender, Open CASCADE, Autodesk or Dassault Systèmes. These names belong to their owners, and
only say what Falkonda works with or began from.
