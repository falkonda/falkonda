# Hard tests

Everything there is, used without mercy: by hands at random, with broken files, in windows of all sizes. Goes on in rounds,
each harder than the last. What breaks is mended at its cause, with a test that failed before.

## How to do it again
- **Hands at random:** `cargo run --release -p ecad-app --example hands -- --minutes 60 --at-once 3 --out FOLDER BOARD...` clicks,
  types, drags, undoes and runs commands in the real app without a window, in copies of the projects. Each step depends on the
  seed and its number alone, so `hands --one BOARD SEED STEPS --only 3,17,40` repeats it, and the shortest way to each fault is
  found by leaving steps out. `ECAD_HANDS_OFTEN=Pattern,SelectAll` tries these commands far more often: for what is new. It looks for crashes, hangs over a minute, windows that Escape doesn't close, work in the
  background that ended badly, a design in memory that differs from what its file would give, an undo that doesn't lead back
  byte by byte, and files that are not what was open. Boards of strangers: `ecad-compare --fetch`
  ([strangers-boards](strangers-boards.md)).
- `hands --untried FOLDER` lists the commands and named buttons that no row has pressed yet.
- `ECAD_HANDS_OFTEN=Cost,Outside` tries what is new far more often, in every other row. `Outside` is another program that writes the open file.
- **What only happens under load:** run one row 40 times with more at once than the computer has cores (`xargs -P7`). Two of the worst faults of round 2 came only then.
- **Commands with absurd files:** `cargo test -p ecad-cli --test hard` runs every command with files that are empty, cut in half,
  of another kind, without anything, of sizes beyond all numbers or not there. `ECAD_HARD=1` adds many odd words (45,000 runs,
  2 minutes), `ECAD_HARD=drc` does so for one command.
- **Large boards:** `hands --huge 10000 FILE` writes a board with 10,000 parts and 200,000 tracks. `cargo test -p ecad-cli --test large` holds that four times the parts take less than eight times as long.
- **A long day:** `hands --long 100 BOARD...` opens all boards at once, changes each 100 times, takes everything back and does it again, and prints memory and times.
- **Looks:** the example `shot` with `do COMMAND` for each page, at 720 × 480 (the smallest window), 2560 × 1440 at 200 %, dark and light.
- **The real window:** Xvfb, openbox, xdotool, libxkbcommon-x11-0. A disk that is full or can only be read: a small `tmpfs`, as root
  gets around the rights of files.

## What was wrong and is mended
| Fault | Since |
| --- | --- |
| A change to a sheet that is not shown (such as "Keep it here" on the board) counted as saved, but was in no file | round 1 |
| All commands emptied the board before they wrote it: on a full disk it was gone. The files for the factory could be half old and half new | round 1 |
| An edit that changed nothing counted as a step, so "saved" and "not saved" were wrong after an undo | round 1 |
| Escape threw a drawn symbol away | round 1 |
| Boards over 2.1 m across, or a part dragged metres away: wrong numbers or a crash in 60 places | round 1 |
| A value of 5,000 letters stopped the app | round 1 |
| A file of 2 MB with 200,000 brackets in each other took all memory | round 1 |
| Small windows: tools of "Drawings" lay over the facts, texts below the bar of a list, signs out of their frame | round 1 |
| A file that another program destroyed while it was open: the window said "saved", though only the window still had the design | round 1 |
| `drc`, `advice`, `names`, `judge`, `live`, `shocks`, `simulate`, `first`, `ages`, `broken`, `probes` and `balance` looked at all parts for each part: 5 times the parts took 13 to 25 times as long | round 1 |
| "Close without saving" did nothing in the window "Draw a symbol" once something was pressed | round 1 |
| 45 commands said "no such file" without saying which | round 2 |
| Memory grew with each change: every copy of a board held all undo steps, old boards waited in line for the checks, and what was free was never given back. Ten boards after 1,000 changes took 4.7 GB | round 2 |
| Print beside a part that is moved was weighed against drawings with nothing in them, with a wrong number | round 2 |
| A line drawn from the middle of a track ended the router: what it started from was cut by the first track laid | round 2 |
| Ctrl S, a click on "Why", a print and all else that is small stood in line behind a search for layouts, for over 20 s, also behind one that was given up. Long searches have threads of their own now (`Compute::for_long`), and the bar says when saving waits for copper | round 2 |
| Another program changed the file while parts were placed: it was shown only after that, and nobody was told | round 2 |
| The cost check said "1896 gaps of 0 mm" can't be made, about solder bridges, whose copper touches | round 2 |
| A design with schematic and board stood twice under "Go on with" | round 2 |

## Rounds
| Round | Tried | Found and mended | Faster |
| --- | --- | --- | --- |
| 1, 31 December | 159 window commands, all `ecad` commands (9,118 runs with broken files), 64 pages in 3 sizes, a full disk, about 30,000 random steps on 9 small boards, 10,000 parts | 14 kinds: 4 that could lose work, 80 places with an overflow, 12 commands that got slower and slower with more parts, the rest looks and words | On 10,000 parts, seconds before and after (dev build): `advice` 13.3 → 0.7, `names` 13.1 → 0.4, `drc` 15.6 → 3.0, `judge` 16.3 → 3.0, `live` 14.8 → 1.5, `shocks` 12.6 → 0.8, `simulate` 14.5 → 2.8, `first` 18.4 → 3.2, `ages` 16.7 → 2.7, `broken` 16.5 → 2.7, `balance` 9.5 → 3.8, `probes` over 40 → 2.5. Left: `repair` 33 (2.4 GB of memory), `solder` 24 |
| LED boards, 1 January | `Pattern`, `Problem`, one layer on aluminium; `ecad pattern` and `ecad aluminium` with 2 × 20 kinds of words on every broken file; six lamps, about 120,000 random steps, the last 62,400 without a fault | Mended: in the smallest window the layers lay over the aluminium settings beside a tool. Left: with another program writing the same file, the window can say saved without showing its change (seed 198 on a lamp), and once it was not saved after Ctrl S (seed 78, not again) | |
| Board from a list, 1 January | `Listed` in every other row for eight minutes, on three boards (dev build) | Nothing new. Found again: with another program writing the same file, the window can say saved without showing its change (seed 92) | |
| Battery life and what a board takes asleep, 1 January | `ecad battery` and `ecad simulate` with 2 × 20 kinds of words on every broken file; `Battery`, `Simulate`, `Shocks`, `Conducted` often, 8,400 random steps on six boards | Mended: the list of `ecad battery` was written over the old one. Left: once more a board was not saved after Ctrl S (seed 17 on `blinker`), in eight further runs of the same steps not again, so it depends on time | |
| Solder joints, 1 January | `Cracks`, `ecad cracks` with 28 absurd numbers on two boards and every broken file, 4,000 parts, about 21,000 random steps | Mended: `1e6` °C was read as 1, `--use x` found a place, a fall from 0 m said that no joint is known, and an outline that none of its drawings lies on stopped the app (older, in `ecad-outline`) | |
| Battery life, standing still, debuggers, 1 January | `Battery`, `Live` with stops and next lines; `ecad battery` and `ecad live` with 13 kinds of words on every broken file, `stop` with 16 absurd wishes on a board that runs a program; about 50,000 random steps on three boards with an STM32F103 and an ESP32-C6; both pages in the smallest and a large window | Mended: line 0 of a file was taken as a wish; waiting for an edge of a wire with a pull-up hung. Left: after "Place and route in one go" a change sometimes stays unsaved for 20 s after Ctrl S, without the running board too (seed 6 on the board with the STM32F103). Once, taking all back did not give the schematic from before (seed 219 there, not again in three tries) | |
| Coil designer, 1 January | `Coils`, `ecad coil`: 913 runs with absurd words and broken boards, 128,000 random steps on three small boards | Mended: each designer that was closed went on looking for coils, and saving waited behind them for over 20 s; an overflow where a board is as wide as a file can say; the footprint file was written unsafely. Left: a team folder typed without a path is made in the folder the program runs in | The page opens at once for a coil that is there, before up to 1.8 s |
| Used the wrong way, 1 January | `Misuse`; `ecad misuse` with many odd words on every broken file, and on 1,000 and 4,000 parts (0.22 and 0.91 s); the smallest window and 2560 × 1440; about 80,000 random steps on seven public boards, the last 60,000 after the mend | Mended: while a changed board was worked out again, the list from before picked parts that were gone, and the app stopped. Left, not of this tool: on a board with an old symbol without its value (BreadboardPIC), the symbols in memory differ from the file's from the start; once the vias did after "Place and route" (mag-encoder2, seed 1317) | |
| Measuring, 1 January | `Exact` and `ecad exact`: 9,000 random steps on a small board of our own and six of strangers, tried far more often than the rest; all broken files with odd words; 348 runs with absurd warmth, years, samples and sensors; the page in the smallest window | A mistyped sensor such as `ntc 10k nan` was read as a usual one without a word; "at NaN" was taken as a number; a resistor at a plug got worse by setting it right | |
| All that is new together, 1 January | The 15 new window commands in every other row, 20,000 random steps on four small boards (dev build); 13 commands with 2 × 20 kinds of words on every broken file | Mended: `ecad track-ends` stopped on a track millions of millimetres away. Left: 3 of 100 rows were not saved 20 s after Ctrl S, all with `Battery`, whose search holds the threads that saving needs | |

## All there is
Tests compare these lists with the code (`tests/app/hands.rs`, `crates/cli/tests/hard.rs`): what is new has to be tried, and then stands here.

### In the window
`New` `Open` `Window` `Start` `Search` `Save` `Undo` `Redo` `Move` `Turn` `TurnBack` `Swap` `MirrorDown` `Width` `Replace` `Table` `Alike` `Repeat` `LineLeft` `LineMiddle` `LineRight` `LineTop` `LineCentre` `LineBottom` `SpreadAcross` `SpreadDown` `Follow` `Duplicate` `Copy` `Cut` `Paste` `Delete` `Lock` `Keep` `Repair` `Pointer` `Part` `AddParts` `Packs` `Team` `NewerParts` `Give` `DrawSymbol` `DrawFootprint` `Buy` `Bring` `Print` `Names` `ForCase` `Turning` `MakePart` `Power` `Supplies` `Model` `Wire` `Bus` `Label` `Unused` `Text` `Track` `Pair` `Stroke` `Lengths` `Fanout` `Rows` `RoundOff` `SquareOff` `Outline` `Flex` `Zone` `Line` `Arc` `Rectangle` `Circle` `Polygon` `BoardText` `Measure` `Note` `KeepOut` `Fit` `ZoomToSelection` `Closer` `Further` `Fields` `Edit` `Value` `Footprint` `Flip` `SelectAll` `SelectNet` `Signal` `OpenSheet` `SheetAbove` `NextSheet` `PreviousSheet` `Front` `Back` `Copper` `OnFront` `OnBack` `Default` `Space` `Units` `Switch` `Number` `Check` `Simulate` `Live` `Plots` `FirstOn` `Remarks` `Review` `Encase` `Broken` `Ages` `Cracks` `Battery` `Analyzer` `Signals` `Returns` `Pairs` `Shocks` `Battery` `Conducted` `Usual` `Tidy` `Around` `Feed` `Blocks` `Variants` `Update` `Whole` `Compare` `Arrange` `Route` `Wanted` `Rules` `Fill` `FillSome` `Teardrops` `Make` `Many` `Soldering` `Drawings` `Product` `Pins` `SwapGates` `Probes` `Balance` `Backdrill` `Pattern` `Problem` `Listed` `NextLoose` `Loose` `Panels` `What` `Guide` `Script` `Aide` `Reload` `Look` `Colors` `Preferences` `About` `Newer` `Earlier` `Differs` `Loops` `KeepDrawings` `Slot` `Model3d` `NumberPages` `ToGrid` `PushAside` `DefinePair` `NetTie` `SquareEnds` `TurnView` `Catch` `Keys` `Cost` `Measured` `Coils` `Misuse` `Exact`

### Commands
`advice` `ages` `along` `aluminium` `around` `arrange` `backdrill` `balance` `battery` `block` `body` `broken` `build` `bus` `case` `coil` `conducted` `convert` `cost` `cracks` `curve` `diff` `distances` `drag` `draw` `drawing` `drc` `earlier` `edge` `erc` `exact` `eye` `fab` `factory` `fanout` `feed` `fill` `first` `fix` `flex` `heights` `ibis` `impedance` `import` `info` `intent` `ipc2581` `join` `judge` `keep-out` `layers` `layouts` `line-up` `live` `make` `mask` `measure` `measured` `merge` `mistakes` `misuse` `model` `move` `names` `netlist` `new` `noise` `notices` `number` `odb` `pair` `pairs` `panel` `parts` `pattern` `pdf3d` `pins` `place` `print` `probes` `product` `push-aside` `quality` `remarks` `repair` `repeat` `replace` `returns` `review` `roles` `roundtrip` `route` `rules` `script` `serve` `shape` `sheets` `shocks` `show` `signals` `simulate` `skill` `slot` `solder` `speed` `step` `supply` `swap` `table` `teardrops` `tidy` `tie` `trace` `track` `track-ends` `tune` `update` `upgrade` `variants` `vias` `vna` `why` `widths`
