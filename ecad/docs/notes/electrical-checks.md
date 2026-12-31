# Electrical checks

- Crate `ecad-erc`: `check(&design, &Settings::of(&design), Some(&libraries))`, or `ecad erc SCHEMATIC [--errors --all --json]`. Built on `ecad_schematic::Wiring`.
- 2026-12-25: on 217 of 230 sample projects the findings are exactly those of KiCad 11.
- Decisions are saved in the project so that KiCad 11 knows them too: `Settings::exclude`, `include`, `set_severity`, `set_between`, `save(&design)`.
- Compare again: `kicad-cli sch erc --format json --severity-all` for each project, then env `ECAD_ERC` (folder, files named by line number from 0) and `ECAD_SCHEMATICS`, test `kicad` in the crate; `ECAD_ERC_SHOW=all` prints each difference.
- 2026-12-31, 70 designs of other people against KiCad 11 rc1 ([strangers-boards](strangers-boards.md)): loose wire ends below a dot, nets that enter a bus without a name and 90 false `lib_symbol_mismatch` (arcs that run the other way round, half circles of old files) were wrong and are repaired. Left: 3 `isolated_pin_label` where a bus group comes through the sheet above.
- Meant to differ: numbers problems are given on the sheet they are on (KiCad lists them under the first), and a project that ignores `pin_to_pin` gets no errors of that kind either (KiCad 11 still shows errors).
- Not done: net chains, simulation models, suffixes of reused sheets, pads of pin maps.
- The window leaves out `power_pin_not_driven` where a connector or battery is on the net, also behind a fuse, coil or switch (`ecad_guide::pins_with_a_source`), and names power symbols by their supply. The command and its reports stay as KiCad's.
