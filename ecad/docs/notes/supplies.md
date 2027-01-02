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

**The chips** (`chips.rs`): AP2112K, SGM2212 (linear); AP63200, AP63203, AP63205, SGM61032A, SGM61137A, SGM61410, SGM61430, SGM61060, SGM61162 (down, the last two
up to 6 A); SGM62112-ADJ (up and down in one);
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
- This table is from before the spikes were in the ripple; the newer figures are below.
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

**Does it stay calm** (`control.rs`, `calm.rs`): the loop is Ridley's model of peak current mode, with the parts at COMP or the ones
inside of the chip. The ramp of the chip is taken as three quarters of its usual peak current in one period; no sheet says it.
A ceramic capacitor counts with what is left of it at its voltage and for waves of a few millivolts (0.68 of that), 4 mΩ and 0.5 nH.
A chosen supply is tried cold, hot and old, at each end of its input and at three loads: 45° must stay, 55° is aimed at. A jump of
half the current is worked out on the same model. Three kinds of chips: `Loop::Open` (parts at COMP or sheet with all figures),
`Loop::Crossing` (the sheet gives where it crosses, no margin), `Loop::Silent`. The last two say on the page that the margin is not known.

Against measured loops (test in `control.rs`), as crossing and margin:

| Loop | Crossing | Margin |
| --- | --- | --- |
| SGM61060, sheet | +17 % | +2° |
| SGM61184, sheet | 0 % | +1° |
| SGM61184 with 180 pF more, sheet | 0 % | +1° |
| Richtek AN028 | −24 % | +8° |
| Würth, circuit A | +10 % | +9° |
| Würth, circuit B | +16 % | +10° |
| Würth, circuits B and C | +38 % | +11° |

15 % and 6° off on average, and the margin always too good, by 11° at most. So 45° here is about 35° at worst on the bench. Left out:
SGM64200, its plot has a resonance that the listed capacitors can not make.

**Supplies that stand in a schematic** (`found.rs`, command `ecad supply`, window *Loop stability*, `crates/app/src/steady.rs`): a chip
with a coil at SW and pins VIN, GND and FB, its divider, capacitors and parts at COMP are found by nets and pin names, so also in
schematics that others drew. Chips of `chips.rs` and four more in the table `KNOWN` are known; for others a person types five
figures. If one could swing, `changes` has the parts at COMP that calm it, one undo step puts them in. A chip whose loop is
silent has its coil and capacitors compared with its sheet instead. Only parts that stand there get other values;
none is added.

**Ripple** (test in `power.rs`), the makers' plots and here, in mV:

| Chip | Plot | Here | Off by |
| --- | --- | --- | --- |
| SGM61137A | 7.6 | 6.9 | −9 % |
| SGM61032A | 5.8 | 6.2 | +7 % |
| SGM61430 | 6.2 | 7.8 | +26 % |
| SGM61630A | 11.6 | 4.7 | −59 % |
| SGM61060 at 3 V | 3.9 | 2.6 | −34 % |
| SGM61060 at 6 V | 4.5 | 3.9 | −14 % |
| SGM61162 | 27.2 | 28.4 | +4 % |
| SGM62112 from 4.2 V | 4.5 | 2.5 | −45 % |
| SGM62112 from 2.4 V | 25.2 | 19.3 | −24 % |
| SGM66051 | 31.5 | 28.7 | −9 % |
| SGM6603, two loads | 14.0, 14.2 | 14.6, 16.1 | +4 %, +13 % |

The spikes of the edges are in it: the step of the current through the capacitors' inductance, 70 ns long as a scope with 20 MHz sees it.
Nine of twelve are within 30 %; `Chip::plot` holds the reason for the other three, and the page of such a supply tells it.

**A linear one behind a switched one** (`pair.rs`): only for `quiet`. The SGM2212 gets as much voltage more as it needs, its output is
bounded by its capacitor against its resistance, as its sheet stops at 100 kHz. 24 V to 5 V at 0.5 A: 9.8 mV become 1.1, efficiency
81 %. A page with two known chips gets no layout of its own yet; its parts are placed like others.

**The new kinds in KiCad 11:** a whole board by `ecad make` from each of SGM61060, SGM61162, SGM62112 and AP63200 with SGM2212: no fault,
nothing open; the last has one loose track end. All three new chips start up in the simulation (`tests/laid.rs`). Our electrical check finds
no mistake in the pages (`crates/cli/tests/supply.rs`); KiCad's own check of schematics was not run.

**Limits:** SGM61162 gives 6 A by its sheet, but in air of 40 °C it gets too hot above about 4.3 A at 3.3 V, and is then refused with
that figure. SGM61060 is the only one with 6 A whose loop we know. The simulation still takes a regulator as a source.

**Not there:** isolated and mains supplies, a name for the coil: it says what the coil must be able to do, and counts on the
usual resistance for its size. Fixed on-time and voltage mode are not in the loop's model. EMC is not promised;
[conducted emissions](conducted-emissions.md) and [noise](noise.md) work out what a board does.
