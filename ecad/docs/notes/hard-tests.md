# Hard tests

Everything there is, used without mercy: by hands at random, with broken files, in windows of all sizes. Goes on in rounds,
each harder than the last. What breaks is mended at its cause, with a test that failed before.

## How to do it again
- **Hands at random:** `cargo run --release -p ecad-app --example hands -- --minutes 60 --at-once 3 --out FOLDER BOARD...` clicks,
  types, drags, undoes and runs commands in the real app without a window, in copies of the projects. Each step depends on the
  seed and its number alone, so `hands --one BOARD SEED STEPS --only 3,17,40` repeats it, and the shortest way to each fault is
  found by leaving steps out. It looks for crashes, hangs over a minute, windows that Escape doesn't close, work in the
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
- **Window against command:** `tests/app/same.rs` does the same job both ways and compares the files: fill, teardrops, names, balance, tidy, number. `ECAD_SAME=FILE,FILE` does it with other designs.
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
| A command typed wrongly, or with a word too few, printed all 850 lines of help. Now it says which command was meant and what that one takes; `ecad help fill` and `ecad fill --help` do too | round 2 |
| On a full disk or one that can only be read, changes could not be saved anywhere: there was no "Save as". Now there is, in the window and as `ecad copy`, with all sheets, libraries and models of the project | round 2 |

## Rounds
| Round | Tried | Found and mended | Faster |
| --- | --- | --- | --- |
| 1, 31 December | 159 window commands, all `ecad` commands (9,118 runs with broken files), 64 pages in 3 sizes, a full disk, about 30,000 random steps on 9 small boards, 10,000 parts | 14 kinds: 4 that could lose work, 80 places with an overflow, 12 commands that got slower and slower with more parts, the rest looks and words | On 10,000 parts, seconds before and after (dev build): `advice` 13.3 → 0.7, `names` 13.1 → 0.4, `drc` 15.6 → 3.0, `judge` 16.3 → 3.0, `live` 14.8 → 1.5, `shocks` 12.6 → 0.8, `simulate` 14.5 → 2.8, `first` 18.4 → 3.2, `ages` 16.7 → 2.7, `broken` 16.5 → 2.7, `balance` 9.5 → 3.8, `probes` over 40 → 2.5. Left: `repair` 33 (2.4 GB of memory), `solder` 24 |
| 2, 1 January | 13 new commands and 4 new pages; another program that writes the open file; rows under load, where waits change places; ten boards with 1,000 changes each; a full disk and one that can only be read, in the real window; the window against the command; "Save as" on 41 projects of strangers | 12 kinds: a small job that stood behind a search for 20 s (Ctrl S looked lost), a crash of the router, another program's change that nobody was told of, no way to save from a full disk, memory that only grew; the rest words | Memory of ten boards after 1,000 changes 4,684 → 2,296 MB, of one 1,008 → 241 MB. Times as at the end of round 1; worst are `repair` 28 s (2.4 GB) and `solder` 24 s with 10,000 parts |

## All there is
Tests compare these lists with the code (`tests/app/hands.rs`, `crates/cli/tests/hard.rs`): what is new has to be tried, and then stands here.

### In the window
`New` `Open` `Window` `Start` `Search` `Save` `SaveAs` `Undo` `Redo` `Move` `Turn` `TurnBack` `Swap` `MirrorDown` `Width` `Replace` `Table` `Alike` `Repeat` `LineLeft` `LineMiddle` `LineRight` `LineTop` `LineCentre` `LineBottom` `SpreadAcross` `SpreadDown` `Follow` `Duplicate` `Copy` `Cut` `Paste` `Delete` `Lock` `Keep` `Repair` `Pointer` `Part` `AddParts` `Packs` `Team` `NewerParts` `Give` `DrawSymbol` `DrawFootprint` `Buy` `Bring` `Print` `Names` `ForCase` `Turning` `MakePart` `Power` `Supplies` `Model` `Wire` `Bus` `Label` `Unused` `Text` `Track` `Pair` `Stroke` `Lengths` `Fanout` `Rows` `RoundOff` `SquareOff` `Outline` `Flex` `Zone` `Line` `Arc` `Rectangle` `Circle` `Polygon` `BoardText` `Measure` `Note` `KeepOut` `Fit` `ZoomToSelection` `Closer` `Further` `Fields` `Edit` `Value` `Footprint` `Flip` `SelectAll` `SelectNet` `Signal` `OpenSheet` `SheetAbove` `NextSheet` `PreviousSheet` `Front` `Back` `Copper` `OnFront` `OnBack` `Default` `Space` `Units` `Switch` `Number` `Check` `Simulate` `Live` `Plots` `FirstOn` `Remarks` `Review` `Encase` `Broken` `Loops` `Battery` `Ages` `Analyzer` `Signals` `Returns` `Pairs` `Shocks` `Conducted` `Usual` `Tidy` `Around` `Feed` `Blocks` `Variants` `Update` `Whole` `Compare` `Arrange` `Route` `Wanted` `Rules` `Fill` `FillSome` `Teardrops` `Make` `Many` `Soldering` `Drawings` `Product` `Pins` `SwapGates` `Probes` `Balance` `Backdrill` `NextLoose` `Loose` `Panels` `What` `Guide` `Script` `Aide` `Reload` `Look` `Colors` `Preferences` `About` `Newer` `Earlier` `Differs` `KeepDrawings` `Slot` `Model3d` `NumberPages` `ToGrid` `PushAside` `DefinePair` `NetTie` `SquareEnds` `TurnView` `Catch` `Keys` `Cost` `Measured` `Problem`

### Commands
`advice` `ages` `along` `around` `arrange` `backdrill` `balance` `battery` `block` `body` `broken` `build` `bus` `case` `conducted` `convert` `copy` `cost` `curve` `diff` `distances` `drag` `draw` `drawing` `drc` `earlier` `edge` `erc` `eye` `fab` `factory` `fanout` `feed` `fill` `first` `fix` `flex` `heights` `ibis` `impedance` `import` `info` `intent` `ipc2581` `join` `judge` `keep-out` `layers` `layouts` `line-up` `live` `make` `mask` `measure` `measured` `merge` `mistakes` `model` `move` `names` `netlist` `new` `noise` `notices` `number` `odb` `pair` `pairs` `panel` `parts` `pdf3d` `pins` `place` `print` `probes` `product` `push-aside` `quality` `remarks` `repair` `repeat` `replace` `returns` `review` `roles` `roundtrip` `route` `rules` `script` `serve` `shape` `sheets` `shocks` `show` `signals` `simulate` `skill` `slot` `solder` `speed` `step` `supply` `swap` `table` `teardrops` `tidy` `tie` `trace` `track` `track-ends` `tune` `update` `upgrade` `variants` `vias` `vna` `why` `widths`
