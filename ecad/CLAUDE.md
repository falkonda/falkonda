# Falkonda: start here

The app is called Falkonda where people see it (`ecad_app::NAME`); the command `ecad`, the crates, folders
and files keep their names. A native port of KiCad to Rust, with features KiCad and Altium don't have. `docs/crates.md` lists all crates
and `ecad help` all commands. The notes in `docs/notes/` hold what the code doesn't say: state, decisions, traps, and how
each part is checked. Read the note of an area before you touch it.

This folder is the part of Falkonda for circuit boards, a build of its own: run Cargo in here. [../CLAUDE.md](../CLAUDE.md) says how the
other parts join it. Until 31 December 2026 it was the repository falkonda-ecad; numbers of pull requests in the notes (`#123`, "pull request 65") are
those of that one.

The notes were written on 2026-12-25 and can lag behind the code. Look at `git log` and at the open
branches (`git branch -r`) before you start something that a note calls "next".

## Goals

- One step from a schematic to a finished board, ready for the factory.
- The best autorouter and part placement there is, without a language model and with almost no setup.
- Easy enough for a beginner, complete enough for industry. Easy never means fewer features.
- Everything works both in the window and as a command (`ecad ...`), on the same engine.
- Native and very fast. Open source only.

## Rules

- Rust for everything, scripts included.
- The parsed file is the source of truth. What we don't understand is kept and written back.
- Check every part against the real KiCad 11 (`ecad-compare`), and report numbers honestly, also bad ones.
- Merge a pull request without asking when it is complete and its tests pass. Take main in with
  `git merge`, and look at `git diff origin/main --stat` before each pull request.
- Push after each step, also unfinished work, to your own branch.
- This repository is public: no personal details in commits, pull requests or notes.
- Don't run `cargo fmt` on the whole repository: it reformats files laid out by hand. Format one crate at a
  time, only where its note says so.
- Read `crates/app/DESIGN.md` before you draw any screen.
- **When a step is done, bring the note of its area up to date in the same pull request.**

## Build and test

```sh
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16   # or builds take very long
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0                          # or target/ grows to 36 GB
cargo test -p ecad-board      # one crate at a time
cargo run --release -p ecad-app -- project.kicad_pro
```

Pictures of the window without a screen: example `shot` of `ecad-app`, needs `mesa-vulkan-drivers`.
How to get a KiCad 11 to compare with: [build-kicad-11](docs/notes/build-kicad-11.md).

## Notes

| Area | Note |
| --- | --- |
| Layout of the code, editing boards and schematics | [port-architecture](docs/notes/port-architecture.md) |
| The window | [app-window](docs/notes/app-window.md), [window-speed](docs/notes/window-speed.md), [guided-path](docs/notes/guided-path.md), [first-board](docs/notes/first-board.md), [languages](docs/notes/languages.md) |
| Schematics | [schematic-parts](docs/notes/schematic-parts.md), [neat-schematics](docs/notes/neat-schematics.md), [line-up-and-replace](docs/notes/line-up-and-replace.md), [electrical-checks](docs/notes/electrical-checks.md), [assembly-variants](docs/notes/assembly-variants.md), [supplies](docs/notes/supplies.md), [boards-from-a-list](docs/notes/boards-from-a-list.md) |
| Rules, copper fills, design checks | [design-rules](docs/notes/design-rules.md), [isolation](docs/notes/isolation.md), [supply-areas](docs/notes/supply-areas.md), [design-checks](docs/notes/design-checks.md), [repairs](docs/notes/repairs.md), [printed-names](docs/notes/printed-names.md), [strangers-boards](docs/notes/strangers-boards.md), [soldering](docs/notes/soldering.md) |
| Placing and routing | [part-placement](docs/notes/part-placement.md), [engineers-habits](docs/notes/engineers-habits.md), [board-shapes](docs/notes/board-shapes.md), [whole-boards](docs/notes/whole-boards.md), [layouts](docs/notes/layouts.md), [reuse-layouts](docs/notes/reuse-layouts.md), [fixed-places](docs/notes/fixed-places.md), [patterns](docs/notes/patterns.md), [aluminium-boards](docs/notes/aluminium-boards.md), [keep-apart](docs/notes/keep-apart.md), [processor-pins](docs/notes/processor-pins.md), [swapping](docs/notes/swapping.md), [autorouter](docs/notes/autorouter.md), [autorouter-tests](docs/notes/autorouter-tests.md), [autorouter-contest](docs/notes/autorouter-contest.md), [professional-routing](docs/notes/professional-routing.md), [learning](docs/notes/learning.md), [router](docs/notes/router.md), [length-tuning](docs/notes/length-tuning.md), [short-vias](docs/notes/short-vias.md) |
| Signals, power, EMC | [signal-guide](docs/notes/signal-guide.md), [fast-signals](docs/notes/fast-signals.md), [signal-eyes](docs/notes/signal-eyes.md), [chip-signal-models](docs/notes/chip-signal-models.md), [exact-pairs](docs/notes/exact-pairs.md), [return-currents](docs/notes/return-currents.md), [antennas](docs/notes/antennas.md), [coils](docs/notes/coils.md), [noise](docs/notes/noise.md), [conducted-emissions](docs/notes/conducted-emissions.md), [stackups](docs/notes/stackups.md) |
| Simulation | [simulation](docs/notes/simulation.md), [chip-makers-models](docs/notes/chip-makers-models.md), [board-simulation](docs/notes/board-simulation.md), [measuring](docs/notes/measuring.md), [measured](docs/notes/measured.md), [ageing](docs/notes/ageing.md), [cracks](docs/notes/cracks.md), [battery-life](docs/notes/battery-life.md), [measured-boards](docs/notes/measured-boards.md), [processors](docs/notes/processors.md), [rp2040](docs/notes/rp2040.md), [nrf52](docs/notes/nrf52.md), [esp32](docs/notes/esp32.md), [debugger](docs/notes/debugger.md), [python](docs/notes/python.md), [first-program](docs/notes/first-program.md), [wifi](docs/notes/wifi.md), [bluetooth](docs/notes/bluetooth.md), [devices](docs/notes/devices.md), [chips-by-pins](docs/notes/chips-by-pins.md), [motors](docs/notes/motors.md), [sparks-and-kicks](docs/notes/sparks-and-kicks.md), [misuse](docs/notes/misuse.md), [power-cycling](docs/notes/power-cycling.md), [sound](docs/notes/sound.md) |
| Instead of plugins | [plugins](docs/notes/plugins.md) |
| Libraries | [part-library](docs/notes/part-library.md), [team-library](docs/notes/team-library.md), [stand-ins](docs/notes/stand-ins.md), [datasheets](docs/notes/datasheets.md) |
| Files of other programs and old KiCad | [importers](docs/notes/importers.md), [allegro-format](docs/notes/allegro-format.md), [pads-format](docs/notes/pads-format.md), [diptrace-format](docs/notes/diptrace-format.md), [cadstar-format](docs/notes/cadstar-format.md), [pcad-format](docs/notes/pcad-format.md), [ltspice-format](docs/notes/ltspice-format.md), [sprint-layout-format](docs/notes/sprint-layout-format.md), [geda-format](docs/notes/geda-format.md), [easyeda-import](docs/notes/easyeda-import.md), [easyeda-pro-format](docs/notes/easyeda-pro-format.md), [gerber-files](docs/notes/gerber-files.md), [old-kicad-files](docs/notes/old-kicad-files.md) |
| Two versions of a design | [compare-and-merge](docs/notes/compare-and-merge.md) |
| Remarks and review | [remarks](docs/notes/remarks.md) |
| Several boards in one product, cables | [products](docs/notes/products.md) |
| Boards that bend | [rigid-flex](docs/notes/rigid-flex.md) |
| Factory files, PDF | [schematic-to-factory](docs/notes/schematic-to-factory.md), [panels](docs/notes/panels.md), [probes](docs/notes/probes.md), [test-frames](docs/notes/test-frames.md), [copper-balance](docs/notes/copper-balance.md), [back-drilling](docs/notes/back-drilling.md), [fabrication-output](docs/notes/fabrication-output.md), [soldering-page](docs/notes/soldering-page.md), [cost](docs/notes/cost.md) |
| Damaged files, saving without loss | [damaged-files](docs/notes/damaged-files.md) |
| New versions of the app | [renewing](docs/notes/renewing.md) |
| Feedback and reports about faults | [telling-us](docs/notes/telling-us.md) |
| Windows, Mac | [windows](docs/notes/windows.md), [mac](docs/notes/mac.md) |
| 3D, the case | [board-3d](docs/notes/board-3d.md), [real-case](docs/notes/real-case.md) |
| Scripts | [scripting](docs/notes/scripting.md) |
| README, website, user guide, downloads | [user-guide](docs/notes/user-guide.md) |
| Checks, releases and settings on GitHub | [github](docs/notes/github.md) |
| Everything used without mercy: hands at random, broken files, small windows | [hard-tests](docs/notes/hard-tests.md) |

## In work and next

What other programs have and we don't, ranked: [missing-tools](docs/notes/missing-tools.md).
What KiCad's users vote for, and what of it is there: [kicad-wishes](docs/notes/kicad-wishes.md).

| Area | Next |
| --- | --- |
| Design checks | Teardrops switched on and off by a command and in the window (in work); then refill of only some zones |
| Autorouter | Two-layer and small boards judged like an engineer does (in work), no fast tracks over gaps in the ground, memory commands from chip to chip, large boards in steps, fewer rounds on full boards, 22-layer boards, graphics card, then what professionals do and it can not yet: buses as one (in work), equal circuits alike ([list](docs/notes/professional-routing.md)) |
| Placement | Vias in pads and buried vias for very small boards, names placed alike in equal circuits, vme-wren again once the router is faster |
| Router | Whole buses at once when a big chip moves; blind and buried vias where pads are led out |
| Short vias | The autorouter uses them where they clearly help, with the normal board one click away |
| Fast signals | Results shown on the running board (next) |
| Simulation | Circuits: gates, converters and pairs in one package as usual models, plots of a board and its circuit side by side. Boards: Bluetooth of the ESP32-C6, then the other ESP32; seven-segment digits, more speed where motors are switched quickly, more analog switches, converters and LED drivers, models from chip makers; STM32F4, nRF52 (ATmega328P, STM32F103, RP2040 and ESP32-C6 run); static discharge, life of relays, fans and lamps, digital parts of SPICE |
| Importers | The rest of PADS (its own files, schematics, libraries), then others by use |
| Factory files | Saved drill charts, drill maps and stackup tables of KiCad 11 |
| Window | Where the current of a fast signal flows |
| Not started | Several people on one board (on a server people run themselves) |
| Never tried | Windows on a real PC, macOS |
