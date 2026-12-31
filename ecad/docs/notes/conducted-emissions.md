# Noise on the supply cable, and the EMI filter against it

`crates/bench/src/conducted/`, command `ecad conducted`, window `crates/app/src/conducted.rs` ("Conducted emissions", Alt F10, in the
list of *Simulate*). What is said comes from `words.rs`, for both. **An estimate, never a pass**, and each output says so. Keep that.

## How it works

- `sender.rs`: what a switching converter pulls out of its supply, as a sum of tones up to 30 MHz. One that steps down takes the
  current of its coil in blocks, one that steps up only its ripple. Also what jumps at its coil, for the way through the air.
- `board.rs`: the board as it is seen from its plug. Copper, capacitors (with what the voltage leaves of them), coils and beads are the
  same `Web` that the noise on the supplies uses. It is solved once between the plug and all converters (`Ports`); filter, cable
  and the box of the test house (a LISN) are formulas on top, so thousands of filters cost next to nothing.
- What goes out in one wire and back in the other, and what goes the same way in both through the air into the table, are
  added up. The box has 50 µH for homes and offices (CISPR 32), 5 µH for cars (CISPR 25).
- `limits.rs`: the limits for the mean detector, as a steady tone is the same for all detectors and the mean has the lowest limit.
- `filter.rs`: all filters of parts that are sold, the smallest first: a choke in both wires, a capacitor, a coil, and something that
  calms the two (a can, or ceramic with a resistor). The first that is 6 dB below the limit and keeps the supply still wins.
- Drawing: `ecad_helper::before` gives the pins of the plug a net of their own (`+12V_IN`) and draws the filter in a free place of
  its page. `carry_out` looks afterwards whether anything else has changed its connections, and stops if so. `ecad_finish::add_emi_filter`
  joins the two, for the command and the window.

## Why no filter makes the supply swing

A converter takes more current when its voltage falls, which is a resistance below zero. A filter that has more ohms than that at some
frequency swings with it for ever (Middlebrook). A filter is only offered if the feed has at most half the ohms that all converters
together stand for at their lowest voltage, up to half of the switching frequency:

- with no cable, one of 2 m and a long one (5 µH),
- with capacitors new, and with 65 % left; cans warm, cold (4 times the ohms) and at 40 % of their ohms,
- with a coil that has as few ohms as good ones have (20 mΩ and 3 mΩ for each µH), not the usual ones of its size. The board
  takes the same number, so what was promised holds when the filter is there. Before that a filter was offered that the finished board
  then warned of.

The test `what_swings_is_never_offered` runs offered filters step by step in time on three cables, with a converter that takes the same
power at any voltage: a push dies away. With a filter that isn't offered it grows.

## Checked against published measurements

Error without the sign, mean and worst, in dB. Nothing was fitted to one of them. The test `measured.rs` prints each line.

| Who measured | What | Mean | Worst |
| --- | --- | --- | --- |
| Riener and others, Electronics 2022, 11, 4217, fig. 25 | Half bridge of GaN, 200 kHz, 10 V | 2.8 | 6.5 |
| | The same, 60 V | 2.6 | 9.0 |
| Johannesson and Fransson, Chalmers 2008, fig. 6.8 and F.1 | 60 to 12 V, with a filter | 8.5 | 11.9 |
| Yoppy and others, BRIN 2023, fig. 4, 10 and 11 | 7.4 to 12 V, can | 2.9 | 9.7 |
| | solid can | 8.5 | 16.0 |
| | larger can | **10.9** | **23.8** |
| | 8 to 5 V, can | 5.0 | 10.3 |
| | solid can | 5.3 | 12.0 |
| | larger can | 9.0 | 17.1 |

- The third has long wires at its capacitors, which it doesn't tell. With 6 nH more there it is 2.5, 4.9 and 5.4 dB, and 5.1, 8.0 and
  3.1 dB (worst 13.5). That is a guess afterwards, so the table above counts.
- Left out: Grobler and Gitau (Pretoria). The voltage at the input isn't told, and the levels don't fit the power that is. The first try was
  9.3 dB off in the mean, 17.6 at worst.
- **Never measured by us**, and no board from this program was in a laboratory.

## Rules of thumb in it

- `BESIDE`, 1 nH: a part of the loop at the converter reaches the loop of the cable. Without it the best capacitors look far too good.
- Behind a filter that is on the board only what gets around it counts: all of it up to 3 mm, then less by the third power of the way. This
  gives the distance that is told ("at least 9 mm away from U1"). Two small loops of 10 mm² give 0.02 nH at 8 mm by the formula, this one
  0.05, so it warns a little early.
- 10 ns for edges, 30 % ripple and a coil of 4 mm in modules, 88 % of the power gets through a converter.

## Not in it

- Edges that ring, transformers and mains inputs, drivers for motors and lights, heat sinks, shields.
- What an adapter does: a device with one is measured at the wall.
- Chokes in both wires: their footprint is left open, as makers number the pins in different ways.
- **Our own placement doesn't know the distance yet.** On a board of 1 cm² it puts the filter right beside the converter, and the tool
  then says that the field goes past it. Next: a wish "far from U1" for the parts of the filter in `ecad make`.

## Good to know

- Boards whose tracks aren't laid yet are named, not judged: without copper nothing joins plug and converter.
- 38 real boards ran without a fault, the largest in 1.1 s.
- `Input::net` is the net that the converters hang on. Behind a filter the plug has another, `on_plug` in `board.rs`.
- `Device:Filter_EMI_CommonMode` is made from another symbol and can't be placed by the helper, so `Device:Filter_EMI_LL` is used.
