# Supplies that design themselves

State: 31 December 2026. `ecad_blocks::ready`; window *Power supply designer* (`crates/app/src/supplies.rs`), also under *Blocks*
(`Shift B`) and among the parts (`A`); command `ecad block PAGE ready supply "12 V battery, 5 V at 3 A, quiet" [--try]`.

**How it goes**
1. `offers::read` takes the words apart: what goes in (a battery, USB, a range), what comes out, amperes, warmth of the air, and
   the wish: quiet, cool, small, cheap, or none.
2. `supply::with` works each chip of `chips.rs` out for this: coil, capacitors, divider, all in values that are sold, and
   says why each has its value. `power.rs` has losses, warmth and ripple.
3. `offers` keeps two or three that are best at something. `table` puts them side by side, for the window and the command alike.
4. `add` draws the one that is taken as a page of its own. One undo step.
5. On the board `lay.rs` places it: the chip is known by its name, and the nets of its pins say what each part is for. So a page
   that was changed or drawn by hand is laid out too. `Layouts` calls it for a sheet whose parts are all new and that has no
   finished layout (update `F8`, *Make a board*, `ecad make`).

**The chips** (`chips.rs`): AP2112K, SGM2212 (linear); AP63200, AP63203, AP63205, SGM61032A, SGM61137A, SGM61410, SGM61430 (down);
SGM61630A (down, with a diode, up to 60 V); SGM6603-ADJ, SGM66051-ADJ (up). Every figure has its page of the sheet. A chip whose
figures we don't surely know is not offered, so most makers are missing: their sites close their sheets to programs.
A new chip is one entry there; copy its efficiency curves into the test in `power.rs` and let `find_turning` find its two numbers.

**Losses** are resistance of switches and coil (warm), idle current, the diode, and turning: `V·f·(I·t + C·V)`. No sheet says `t` and
`C`; they come from two points of the maker's efficiency curves. Tried at 32 other points: 0.57 points off on average, 2.4 at
most. A fixed charge instead of `C·V` was 3.9 points off at 48 V. AP6320x has no curves that could be read, so its two numbers are
a guess, and the page says so.

**Against ten designs of the makers** (`cargo test --release -p ecad-blocks --test references -- --nocapture`), ours and theirs in brackets.
Efficiency and ripple are read from their plots by eye, to about half a point and a fifth.

| Chip | Asked for | Coil, µH | Output, µF | Divider | Efficiency, % | Ripple, mV |
| --- | --- | --- | --- | --- | --- | --- |
| SGM61137A | 12 V to 3.3 V, 3 A | 1.5 (1.5) | 44 (44) | 4.48 (4.53) | 90.6 (90.5) | 6.0 (7.0) |
| SGM61137A | 12 V to 5 V, 3 A | 2.2 (2.2) | 44 (44) | 7.31 (7.50) | 93.1 (93.0) | |
| SGM61032A | 5 V to 1.8 V, 3 A | 1.0 (1.0) | 22 (22) | 2.00 (2.00) | 87.1 (88.4) | 5.2 (4.0) |
| SGM61032A | 5 V to 3.3 V, 3 A | 1.0 (1.0) | 22 (22) | 4.50 (4.50) | 91.0 (92.5) | |
| SGM61430 | 12 V to 5 V, 3 A | 10.0 (10.0) | 94 (99) | 5.23 (5.24) | 89.6 (90.0) | 4.3 (6.5) |
| SGM61410 | 24 V to 5 V, 0.6 A | 22.0 (22.0) | 22 (22) | 5.25 (5.25) | 88.7 (88.8) | |
| SGM61410 | 18 V to 12 V, 0.6 A | 47.0 (47.0) | 44 (47) | 14.00 (14.00) | 94.0 (94.6) | |
| SGM61630A | 12 V to 5 V, 3 A | 10.0 (10.0) | 94 (94) | 5.65 (5.65) | 88.1 (88.7) | 2.8 (9.0) |
| SGM6603-ADJ | 2.4 V to 3.3 V, 0.1 A | 4.7 (4.7) | 10 (10) | 5.60 (5.60) | 92.8 (93.0) | |
| SGM66051-ADJ | 3.6 V to 5 V, 0.5 A | 2.2 (2.2) | 22 (22) | 9.10 (9.09) | 94.1 (95.5) | 13.4 (20.0) |

- Efficiency: 0.6 points off on average, 1.5 at most.
- Ripple is too low, by up to a factor of three (SGM61630A). Ours is what coil and capacitors make; a plot also has the spikes of
  switching and what the probe catches. Take it to compare two supplies, not as a promise.
- The divider, coil and capacitors are chosen by rules, the same for all chips, and not copied from these circuits.
- Nothing was built or measured by us.

**In the simulation** (`tests/laid.rs`, `all_ten_start_up`): each of the ten, laid out on a board and plugged in with its whole load,
comes up after 1.1 to 1.7 ms, goes at most 0.3 % over, and rests within 0.4 % of what was asked for. `ecad-bench` takes a regulator
as a source that starts softly, so this shows that values, wiring and limits fit. It does not show that the control loop of a
real chip is stable; that rests on staying near the coil and capacitors of its sheet.

**The layout** (`lay.rs`): what a wire costs grows with how hard it is switched. The capacitor at the switches comes first, then the coil,
the divider at its pin and away from the coil, then the rest, in 24 orders at once on a grid of 0.5 mm, then 0.1 mm. The 8 best are drawn
with copper areas, tracks and ground vias; the best of them stays. 0.1 to 3 s.
- Both ends of the capacitor in the loop lie 0.7 to 3.1 mm from the pins of the switches, copper to copper. The larger figures are chips
  with input and ground on opposite sides (AP63203, SGM66051).
- Ten whole boards made by `ecad make` from one supply each, about 10 s a board: KiCad 11 finds no fault and nothing open, only words
  over a hole in the mask on three.
- Loose ends of a layout are looked for with the copper that is filled, not with what is drawn, and a via that joins areas of two
  layers is no loose end (`ecad_repeat::loose_ends`). Before that its ground vias were lost.

**Traps**
- Its copper areas are named `power supply` (`AREA`). `ecad-finish` counts only others when it asks if a board has its ground already.
- Parts are known by the chip's value and pin numbers. A new chip needs `Pin::numbers`, or it gets no layout.
- `bench/src/{limits,regulators,switching}.txt` need a line for each new chip, or it does not start in the simulation.

**Not there:** up and down in one (3 to 4.2 V to 3.3 V is refused with that reason), more than 3 A, a linear one behind a switched one
for quiet supplies, isolated and mains supplies, a name for the coil: it says what the coil must be able to do, and counts on the
usual resistance for its size. EMC is not promised; [noise](noise.md) works out what a board does.
