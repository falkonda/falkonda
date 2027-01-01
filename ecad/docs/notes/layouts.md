# Several finished boards of one schematic

- State 2026-12-26. `ecad layouts SCHEMATIC [--to FOLDER] [--round] [--keep packages|one-side|tracks|layers|pads|through-vias|all] [--seconds N]`, engine `ecad_finish::layouts`. In the window: Alt F8.
- Every board is placed, routed, filled and checked to the end before it gets a name, so "smallest", "cheapest" and "coolest" are measured, not estimated. Each lies in its own folder with its own project file, as the design rules are read from beside the board.
- `made` is called with each board as soon as it is done, so a window can show them one by one. `Facts` has size, area, layers, vias, tracks, warmth, open connections, faults and tips; `Layout::why` what sets a board apart, `extras` what about it costs more, `Built::swaps` the packages that were changed.

## In the window (`compare.rs`)
- Alt F8, "Smaller or cheaper" on the finished board, or "Show smaller boards" where "Why?" on the board's edge says how large it is and what its parts need.
- The boards stand at one scale beside the present one, which is `Ask::begin`: it is not made again, and its page and settings go to the others. The smallest is picked until somebody picks. Six ticks are `Allowed`; what is ticked off hides its boards at once, more ticks search again. Boards are searched in a temporary folder of ours that is removed afterwards.
- Taking one is one change: `Board::in_place_of`, packages in the schematic (`Along`), and the rules. One undo takes all three back. Taking a second board first undoes the first.
- Rules: a board with fine tracks needs other settings in its project. `Board::beside` holds them until it is saved, then `keep_sizes` (`fine.rs`) writes only the sizes of the usual class and the limits into the project; `ecad_classes::keep` writes the classes of fast signals. The board that was replaced gets its own in `beside` too, so undo and save brings them back.
- The panel says what the present board has and the other one lacks, such as drawings that somebody made.
- Checked with KiCad 11: taken and saved, the lamp (8.5 × 6 mm) and ecc83 (55.5 × 25.5 mm) have no errors.

## Parts without a library
- `ecad_update::lend` lets the footprints of a board stand in for libraries that are not there (`Board::as_library`, `Libraries::spare`): for `layouts` from the present board, for `ecad make` and `ecad layouts` from the board beside the schematic, and for an update from the board itself. It is always said (`NoteKind::FromBoard`). A footprint that was scaled cannot be had.
- What still has no footprint is told before the boards are made, on each of them (`Built::missing`), and `ecad layouts` ends with a failure.

## Steps to a smaller board
- In this order: closer parts, smaller packages for resistors and capacitors, parts on both sides, tracks of 0.12 mm with vias of 0.45/0.2, two layers more, vias in pads, vias that end inside the board. A person says what may be given up (`Allowed`).
- A step is kept if it saves at least 4 % of the area (`WORTH`), everything is connected, and no more rules are broken than on the usual board. Otherwise it is left out and the next step starts from the last good one.
- **Vias in pads** (2026-12-31): the router gets the wish `ROUTE_VIAS_IN_PADS` in the board's own project, and the placement keeps no room for a via beside a pad. The factory has to fill and cap them, which `extras` says. Taking such a board in the window takes the wish along (`keep_sizes`).
- **Vias that end inside** (2026-12-31): at least four layers, with thin sheets outside (`for_lasers`), so that the router may use laser vias where usual ones do not do. All small boards before this step are made with `ROUTE_SHORT_VIAS = no`, but only while they are searched, so they are what every factory makes. A wish against either kind in the project leaves its step out.
- These two come last, so the best board with usual vias is always made first, and it is named beside them (`Aim::Plain`, "smallest with usual vias").
- Packages (`smaller.rs`): only resistors that take less than 30 mW, and capacitors up to 1 µF, as larger ones lose too much of their capacitance in small packages.
- `ecad_arrange::smallest` tries three proportions at once, halves the way between "fits" and "does not", and routes only what can beat the last board (`below`). Such a size is tried from three seeds (`CHANCES`) before a step is given up. What stops sidloc-rffe one size smaller are always its radio lines (`RFIO`, `ANT`, `TX_RF_IN`), 1 to 3 of them; more time for the router doesn't help, it had tried everything.
- Not given up: supply, cooling and free space of antennas are judged as on any board. Tips about signals are counted and reported if there are more of them.
- Costs (`making.rs`) are the prices of one maker, read on 26 December 2026: they only serve to compare boards.

## Shapes
- `Options::form` round: the board is a circle, sockets stand at the curve with both ends of their front inside. A shape that somebody drew always stays.
- `ecad_arrange::fit(board, roles, options, ..)` says whether the parts have room on a drawn board, and if not, how much longer and wider it has to be, or that both sides do it. `ecad make` says so instead of leaving parts beside the board without a word.
- Names without a free place first get smaller letters (0.8 mm, or what the board allows), then they are hidden.

## Numbers
First table: 26 December 2026. Second: 31 December, with the newer router and a usual board that is smaller itself. KiCad 11 found no errors and nothing open on the first but for the usual bmps.

| Board | Usual | Smallest | Saved | How |
| --- | --- | --- | --- | --- |
| ecc83 | 48 × 36 mm | 55.5 × 25.5 mm | 18 % | closer |
| ecc83, round | 50 mm | 46 mm | 15 % | closer |
| high-current-power | 36 × 26 mm | 24.5 × 17.5 mm | 54 % | closer, both sides, fine tracks |
| high-current-power, round | 38 mm | 26.5 mm | 51 % | closer, both sides, 4 layers instead of 2 |
| complex_hierarchy | 78 × 56 mm | 60 × 60 mm | 18 % | closer |
| StickHub (stopped after 9 minutes) | 38 × 28 mm | 30.5 × 30.5 mm | 13 % | closer |
| bmps | 44 × 32 mm | 29.5 × 21 mm | 56 % | fine tracks |
| sidloc-rffe, 4 layers | 36 × 26 mm | 35.5 × 16 mm | 39 % | both sides, fine tracks |

- sidloc-rffe also comes with 2 layers on 40 × 28 mm, cheapest to make, but with 7 more tips about signals and supplies, and as a cool one of 42 × 30 mm (36 instead of 41 °C above the air at the warmest part).

| Board, 31 December 2026 | Usual | Smallest | Saved | How | KiCad 11, errors and open, usual / smallest |
| --- | --- | --- | --- | --- | --- |
| ecc83 | 51 × 36 mm | 48.5 × 34.5 mm | 9 % | closer | 0, 0 / 0, 0 |
| bmps | 33 × 24 mm | 30 × 21.5 mm | 19 % | fine tracks | 0, 0 / 0, 0 |
| high-current-power, 1 January | 35 × 25 mm | 23.5 × 23.5 mm | 37 % | closer, smaller packages, both sides, 4 layers | 0, 0 / 0, 0 |
| sidloc-rffe, 4 layers | 37 × 26 mm | 40 × 18.5 mm | 23 % | fine tracks | 0, 0 / 0, 0 |
| sidloc-rffe, before `CHANCES` | 37 × 26 mm | 33 × 23.5 mm | 19 % | vias that end inside | 0, 0 / 0, 0 |

- **Laser vias and vias in pads win nothing on these four** once a size is tried three times: the best board with usual vias is as small or smaller. What holds the size are the parts themselves and the radio lines, not the vias. Both steps stay for boards with fine balls; the board with usual vias always stands beside them.
- `CHANCES` 3 instead of 1, high-current-power on 31 December: 27 × 19.5 mm instead of 27.5 × 20 (main of that day: 28 × 20). Time is about the same, 8 to 13 minutes on two cores.
- **Why high-current-power was smaller on 26 December (24.5 × 17.5 mm):** its 9-pin socket, a converter chip and the large regulator stood on the back. Since 28 December `front_only` keeps parts with wires, sockets, heavy parts and all of a converter's loop on the front, as people do who have boards soldered. Checked with the same schematic on 1 January 2027: the last version before that rule makes 23.5 × 17 mm, the first one with it 23.5 × 23.5 mm, today's 23.5 × 23.5 mm, and today's without the rule 22 × 19 mm. So nothing else got worse.

- The usual board of bmps had 2 connections open, a tighter one of the same parts has none: the router's luck still decides there.
- A smaller step whose sides round up to the old size is tried again smaller (`rounded` in `smallest`).
- It takes 1 to 9 minutes on 4 cores, nearly all of it in the router.

## Next
- In the window: round and other shapes among the boards.
- The smallest ring or L (`ecad-outline` has those shapes; `ecad make --shape` places in them), sockets at any angle on round boards, smaller packages of chips.
