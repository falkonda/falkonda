# What KiCad's users vote for

The 80 open wishes with the most votes in KiCad's list on GitLab, looked up on 31 December 2026, and what this app has of
them. **Have**: it was there. **New**: built for this list, comes after 0.8.1. **Half**: a part of it, the
rest is said. **No**: missing. Issue N is at `https://gitlab.com/kicad/code/kicad/-/issues/N`.

**30 were there, 24 are new, 10 are half there, 16 are missing.** One of the missing belongs to the reader of Gerber files (10599).

| Votes | Issue | Wish | State | Where, or what is missing |
| ---: | ---: | --- | --- | --- |
| 96 | 8398 | Field solver for power and signals | Have | F10, Shift F7, F12, `ecad simulate`, `impedance`, `vna`, `returns`, `noise` |
| 62 | 8027 | Thick tracks slim down into a pad | Have | Route track (W), `ecad track`; `--one-width` leaves it off |
| 60 | 2186 | Several tracks side by side | Have | Route track with several pads selected, Sketch route (Q), `ecad track --together` |
| 56 | 2355 | Several projects in one window | Have | Tabs of the app; the program for boards alone has New window (Ctrl Shift N) |
| 41 | 11934 | Order of filled shapes in a layer | No | KiCad sorts the items of a symbol when it reads one, so no order that is written lasts |
| 41 | 2250 | Tracks that end square | New | Square track ends, `ecad track-ends` |
| 36 | 15272 | A project of several boards | Have | Multi-board assembly, `ecad product` |
| 34 | 6917 | Footprint libraries in one packed file | Half | Packs of parts with their 3D files (Part libraries, `ecad parts`), in a format of our own |
| 34 | 5340 | Only look, change nothing | Have | Read-only (Ctrl L) |
| 32 | 17200 | Align footprints to the grid | New | Align to grid, `ecad line-up BOARD grid` |
| 28 | 2265 | Net ties for any number of nets | New | Net tie, `ecad tie` |
| 26 | 11426 | Own place and look for a pin's name | No | KiCad's file has one distance for all pin names of a symbol, and none for a single one |
| 26 | 3823 | Rigid and flexible boards | Have | Rigid-flex, `ecad flex` |
| 26 | 2403 | Other styles of numbers | New | Annotate (Shift N): R001, R201, R2.1; `ecad number --digits 3`, `--dotted` |
| 26 | 2276 | Drawings for production | Have | Fabrication drawings, `ecad drawing` |
| 25 | 15836 | Short names of buses with an ending | New | Bus labels such as `L[0..3]{+ -}`, `ecad bus NAME` |
| 25 | 11158 | Impedance for each layer | Have | Design rules (Shift I), `ecad impedance` |
| 25 | 5291 | Parts make way for a part | New | Push aside, a tick in Snap and grid, `ecad push-aside` |
| 24 | 22842 | See what differs between variants | Have | Assembly variants (Shift V) lists it, `ecad variants` |
| 24 | 12929 | A 3D model without a footprint | New | Insert 3D model, `ecad body` |
| 24 | 4581 | Pairs named in the schematic | New | Define differential pair, `ecad pair`: gives any two nets the names of a pair |
| 23 | 2031 | Keys one after the other | New | Keyboard shortcuts: up to three in a row, for every tool |
| 22 | 11672 | Turned view | New | Rotate view (Alt R) |
| 20 | 17815 | Scales of plots, from and to | New | *Scale* above each plot, *Powers of ten along the axis* beside it |
| 20 | 15766 | Drag several tracks | Have | Select them and pull |
| 20 | 5644 | Snapping switched on screen | New | Snap and grid, at the foot of the window |
| 20 | 4214 | Tracks make way when a part is dragged | Have | Move (M): tracks follow and are laid anew where they would touch |
| 19 | 16834 | No connection by accident when moving | New | Snap and grid in the schematic, *Moving never joins two nets*. Else each one is told at once |
| 19 | 6512 | Fields at another place for each unit | No | |
| 18 | 13673 | Easy branches of buses | Half | Bus (B) begins on a bus and joins it; the label is written by hand |
| 18 | 6329 | Simulate one sheet alone | No | |
| 18 | 4122 | Shapes become keepouts | New | Keepout from drawings, `ecad keep-out --from` |
| 17 | 15900 | Plots that follow each change | Have | SPICE simulation (Shift F11) |
| 17 | 15589 | Colours of nets by pattern | New | Design rules, Net classes, *Colour*; `ecad rules BOARD Motor.nets=MOT_* Motor.color=#ff8800`. Wires in the schematic and lines of missing connections have it, laid tracks don't |
| 17 | 9568 | Fanout of ball grids | Have | Fanout (X), `ecad fanout` |
| 16 | 7390 | Search for every command | Have | Ctrl K |
| 16 | 5151 | Rename a net everywhere | Have | Find and replace (Ctrl H), `ecad replace` |
| 15 | 22918 | Comments in a design | Have | Comments (Shift F9), `ecad remarks` |
| 15 | 19115 | Choose the usual via | Have | Design rules (Shift I), also for each net class, `ecad rules` |
| 15 | 3850 | Easier names of bus labels | New | As 15836 |
| 14 | 23040 | Variants when files are made | Have | Each variant gets its own lists by itself; `--variant NAME` for one |
| 14 | 15464 | Thin lines of missing wires in the schematic | New | Shown for what is selected; Ratsnest (`K`) shows those of all signals. Not across sheets |
| 14 | 13013 | A tool for slots | New | Slot, `ecad slot` |
| 14 | 2425 | An uneven number of copper layers | No | KiCad's file knows only even numbers |
| 13 | 21067 | A table of derived symbols | No | |
| 13 | 18379 | Harnesses between sheets | Half | Buses with groups of names, and cables between boards; no harness as such |
| 13 | 15391 | Parts in a tree | Half | Found by what they do, and the usual ones as a list |
| 13 | 14487 | Tracks along circles | Half | Tracks with round corners; no polar grid |
| 13 | 12079 | Numbers that end in a letter, as R1A | Half | Kept and shown; a new number doesn't go on after them |
| 13 | 10512 | Bold and lists in texts | No | |
| 13 | 8118 | The board outline as one thing | Have | Board outline (O), `ecad shape` |
| 13 | 7272 | Choose what an update changes | Half | What it would do is shown before; single lines can't be left out |
| 12 | 16005 | Sheet numbers | New | Drag in the list of sheets, Renumber sheets, `ecad sheets` |
| 12 | 12955 | Dark as the system is | New | Colours, "as the system is" |
| 12 | 3837 | Keys for scripts | New | Keyboard shortcuts, Key for a script |
| 11 | 22849 | Files of each variant in one go | Have | As 23040 |
| 11 | 16922 | A useful menu at a mistake | Have | The list of mistakes (F7) has show, mend and "is fine" at each |
| 11 | 15255 | More columns in the positions | New | Ticks on the page Fabrication files, `ecad fab --columns` |
| 11 | 9914 | Corner modes for pairs | Half | F turns the corner to the other side; round or not is chosen for all in Preferences |
| 11 | 7597 | Own usual sizes in the schematic | No | |
| 11 | 5179 | Buttons of the mouse as keys | New | Keyboard shortcuts: wheel and the two at the thumb |
| 11 | 5010 | Swap pins and gates | Have | Pin and gate swap, `ecad swap` |
| 10 | 23554 | Pull a round corner larger | No | Its radius is set in Preferences or with `ecad curve` |
| 10 | 20661 | Via in pad | Half | Chosen by the fanout where needed; no filling as an own property |
| 10 | 14321 | Say when a pattern is a regular expression | Have | `/…/` or `^…$` is one, all else has `*` and `?` |
| 10 | 13268 | Take over views of layers | No | |
| 10 | 12408 | No need for VRML | Have | STEP everywhere |
| 10 | 9360 | Other functions in the table of pins | No | |
| 10 | 8023 | Areas with a limit of height | Have | `ecad heights`, Board outline |
| 10 | 7329 | Tracks in one line become one | Half | Where the router lays them anew |
| 10 | 7232 | More than 32 copper layers | No | KiCad's file ends at 32 |
| 10 | 6769 | Align in the schematic | Have | Align left and the others, also there |
| 10 | 4814 | Highlight several nets | Have | Shift and a click on each, then Select net (N) |
| 9 | 24373 | The variant in names of files | Have | By itself |
| 9 | 21406 | Repeated sheets with own values | No | |
| 9 | 19065 | Colours in STEP | Have | `ecad step` |
| 9 | 10599 | Gerber files with own colours | No | |
| 9 | 9602 | Pins of a sheet into the sheet | No | |
| 9 | 6143 | Another order of sheets | New | As 16005 |
| 9 | 3690 | A turning picture of the board | No | A 3D PDF that turns: Export 3D PDF |

## Traps

- Slots without metal are pads of a footprint "Slot…" without a library name; with one, KiCad looks for the library and complains.
- A track of KiCad always ends round. A square end is a track that stops half its width earlier, and a plate on the same net
  (`ecad_draft::ends`). Whoever moves tracks has to take the plate along.
- `Model_<name>` (`ecad_space::loose`): a footprint only for the board, its file inside. The hidden field "Model box" keeps its size.
- A net tie is a real part with `(net_tie_pad_groups …)`. KiCad's check knows them by that, not by the name.
- Own keys (`own_keys.rs`): they come before those of the app, also where they only begin a row. What a key loses is said on
  the page (`loses`). `Command::keys` and the `match` in `App::key` have to agree, or it says something wrong.
- The app for 3D parts passes on three buttons of the mouse only (`window.rs` there); the two at the thumb need a change there.
- Numbers go on in the style that most names of the design have (`Design::number_rules`), so there is nothing to set.
- `ecad_even::push`: parts go only as far as needed and only where they fit; what finds no place stays, and is said.
- Columns of the positions stand in the project file under `ecad.position_columns`; KiCad leaves them alone.

## Checked

KiCad 11 on a board with slots, square ends, keepouts and two models without a part: 0 findings, and its STEP export has both
models at the right height. A board with a net tie between two nets: no short; without its `net_tie_pad_groups` KiCad finds one. Tests: `crates/app/tests/app/` (`tie`, `model3d`, `push`, `own_keys`, `number`, `schematic`, `make`) and
those of the crates `helper`, `space`, `project`, `schematic`, `even`, `fab`.
