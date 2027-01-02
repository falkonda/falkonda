# How fast the window is

Goal: opening, moving, live checks, fills, 3D and undo without a wait that one feels, also with 5,000 parts and more. Since 2026-12-31.

- `ecad speed BOARD [--json] [--no-card] [--only look,small,large,fill,space]` (`crates/app/src/speed.rs`) uses the real `App` as a person does, 1920 × 1080, and prints for each step the time until the answer is there, the longest time that the window stood still, and the usual time for a picture. Over 100 ms is called a wait. `small` is a part with two pads in the middle, `large` the one with the most pads.
- `--no-card` leaves out sending the pictures. Use it where the graphics card is a program (llvmpipe), as that one takes the processor away from everything else. No real card was measured yet.
- `crates/app/tests/speed.rs` fails when a step takes twice as long as usual on a made board with 5,000 parts. Times count as multiples of a known piece of work, so that slow computers pass too, and the best of six tries counts. After a change that is meant to cost time: `SPEED_TELL=1 cargo test -p ecad-app --test speed -- --nocapture` prints the new table for `USUAL`. Only on Linux.
- Trap: what comes a moment after the checks (the next steps) has to be waited for in a step of `speed.rs`. Until 2 January it only counted when it came in time, so the same step took 250 or 510 ms by chance.

## Numbers

31 December 2026, 4 cores, no graphics card (`--no-card`), one after the other on the same computer. Each cell: before, now. The longest time that the window stood still, in ms:

| | x68k-ioboard | vme-wren | carrier | jetson | macbeth |
| --- | --- | --- | --- | --- | --- |
| parts, tracks, copper layers | 2,525, 417, 2 | 1,508, 26,650, 12 | 882, 16,736, 16 | 1,125, 22,151, 10 | 1,566, 10,834, 12 |
| open | 6, 6 | 8, 8 | 7, 7 | 8, 7 | 7, 7 |
| connections and checks after that | 2, 2 | 33, 13 | 18, 14 | 34, 6 | 43, 27 |
| zoom and shift | 4, 1 | 22, 3 | 5, 2 | 21, 6 | 20, 11 |
| point | 4, 0 | 15, 2 | 6, 2 | 18, 5 | 20, 10 |
| small part: move with live checks | | 51, 9 | 23, 9 | 177, 61 | 67, 34 |
| put it down | | 205, 19 | 113, 12 | 565, 32 | 226, 31 |
| undo | | 193, 17 | 201, 18 | 354, 30 | 485, 31 |
| largest part: move with live checks | 16, 8 | 48, 20 | 26, 22 | 189, 68 | 73, 31 |
| put it down | 19, 18 | 202, 40 | 120, 25 | 518, 30 | 197, 34 |
| undo | 14, 10 | 260, 22 | 200, 18 | 341, 34 | 483, 33 |
| fill all areas | 13, 8 | 941, 10 | 755, 7 | 522, 14 | 1700, 23 |
| show in 3D | 10, 7 | 193, 11 | 156, 7 | 103, 7 | 79, 13 |
| models after that | 2, 0 | 27, 15 | 13, 11 | 18, 7 | 18, 10 |
| turn in 3D | 3, 0 | 27, 21 | 9, 5 | 18, 11 | 19, 20 |

And until the answer was there, in seconds. "Never" is over 60 s:

| | x68k-ioboard | vme-wren | carrier | jetson | macbeth |
| --- | --- | --- | --- | --- | --- |
| open | 0.06, 0.06 | 0.56, 0.59 | 0.34, 0.37 | 0.67, 0.79 | 1.10, 0.87 |
| connections and checks after that | 0.14, 0.14 | 13, 14 | 12, 14 | 12, 11 | 20, 20 |
| small part: move with live checks | | 0.31, 0.08 | 0.02, 0.02 | 0.71, 0.66 | 0.53, 0.61 |
| put it down | | 0.26, 0.12 | 0.14, 0.06 | 0.62, 0.36 | 0.29, 0.17 |
| undo | | 0.19, 0.14 | 0.20, 0.18 | 0.35, 0.38 | 0.48, 0.20 |
| largest part: move with live checks | never, 1.80 | never, 4.30 | never, 2.20 | never, 1.90 | never, 2.70 |
| put it down | 4.50, 1.50 | 24, 2.40 | 14, 12 | 12, 1.90 | 13, 12 |
| undo | 0.02, 0.02 | 0.26, 0.17 | 0.20, 0.17 | 0.34, 0.38 | 0.48, 0.22 |
| fill all areas | 0.16, 0.16 | 7.40, 7.50 | 6.90, 6.90 | 4.70, 4.60 | 14, 14 |
| show in 3D | 0.02, 0.02 | 0.19, 0.06 | 0.16, 0.16 | 0.10, 0.08 | 0.08, 0.05 |
| models after that | 0.02, 0.02 | 0.13, 0.16 | 0.05, 0.05 | 0.02, 0.02 | 0.09, 0.10 |

## How it stays fluid

- **Large boards are changed beside the window** (`coming.rs`, from 20,000 drawn items). Putting down, undo and redo: a copy of the board, the change, the picture and the index are made on a thread of their own and taken over in one go. Whatever somebody does in between waits for it first (`App::settle_change`, called by `run` and `take`), except for moving the pointer, wheel and letting go. New input that changes something must go through one of the two.
- That thread is not one of the pool: the checks may keep all of that busy.
- Fills, checks and the board in 3D come from the background with their picture ready. The flat board stays until there is something to see in 3D. Large old results are dropped on a thread too (`let_go`): freeing them took up to 60 ms.
- **Copies are cheap.** `ecad_sexpr::Doc` shares its text and nodes in pieces, `Document` holds scene and index in `Arc`, and the router keeps its branches as a `Stack` that shares what did not change ([router](router.md)).
- `Compute::watched` gives its threads a lower priority, so that the window always gets its turn. Only on Linux; on Windows and macOS they have the same priority as the window.
- Live checks of large chips never came to an end, because the answer waited for the last of three rounds, which was given up when it took too long. Now the last round that is done counts.
- Trap: work for each picture, or for the whole board when something is picked up. On jetson, looking for what each of 33 sizes lies on took 170 ms until it stopped making lists of all drawings. Libraries and models are read in the background too (`space.rs`, `shelf.rs`).

## Left

- The first checks of a board take 11 to 100 s in the background. Most of it is the oven ([soldering](soldering.md)); the mistakes are only shown when both are done.
- Putting down chips with over 200 pads on full boards takes the 10 s that the router is given (carrier, macbeth). The window goes on meanwhile.
- Boards with over 5,000 parts: two x68k-ioboard on a panel (`ecad panel`, 5,072 parts) hold the window 27 ms at most. Four macbeth (6,264 parts, a file of 246 MB) hold it 85 ms at most and open in 3.5 s, but checks and fills take over a minute there.
- Opening is 0.04 s slower than before, as the text and nodes are kept so that copies can share them.
- Boards under 20,000 items are changed at once, in under 30 ms.
