# Swapping gates and pins that do the same

Crate `ecad-swap`, command `ecad swap`, page "Swap gates and pins that do the same" (`crates/app/src/swap.rs`).

- `kinds.rs` says which chips are known and what in them is alike. Names of 74 and 4000 logic are read piece by piece (`SN74LVCH16T245` is a 245 with 16 lines). What isn't known never swaps, unless somebody says so (`--same U5:1,2,3`, or pads selected on the board).
- `find.rs` finds groups of members that can change places: gates (`Units`), lines through a chip (`Channels`), inputs of a gate, resistors in one case and their ends, pins and pairs of an FPGA within a bank. It also says what stays and why.
- `choose.rs` swaps at random and cools down, from four fixed starts, so the result is the same each time. Cost: straight lines from pad to pad, 5 mm for a crossing, and what each changed pin has to bring at least. Swaps that bring nothing go back at the end.
- `Plan::apply` tells the schematic. Gates get each other's letters, and nothing drawn moves. Everything else goes through `ecad_pins::exchange`, which changes names and wires at pins. Then all nets are compared with what they should be; if anything else changed, nothing is done. The board follows through `ecad_update`.
- Nets that have tracks stay unless asked. If they move, their tracks and vias go (`old_tracks`), grounds and nets with more than 12 pads keep theirs.
- `code.rs` writes the pins of an FPGA for its program: `.xdc` (Xilinx), `.pcf` (iCE40), `.lpf` (ECP5), into `program-pins`.

## Traps
- Two pins on one net are as good as each other. Moves have to be matched net by net, or the check says that other nets change.
- A pin with a cross has a net of its own that goes nowhere. It must not move, or free pins get invented names instead of crosses.
- A page that is used several times shows one drawing for all: there, only gates within one part swap, by their letters.
- Gates of two parts swap only on the same sheet, and the ids of their symbols go along, as the board knows its parts by them.
- The library can say that units are not alike (`ki_locked`). A dual supply such as a 74 chip with its supply on each unit needs the same supplies.
- Halves of a 16-line driver have a switch of their own each, so lines stay in their half.
- Plugs, buttons and test points never swap by themselves: what is on the other end isn't on this board.
- Memory on an FPGA stays, as its lines follow rules of their own. So do pins for clocks, references and loading.

## Checked with KiCad 11 (2026-12-31)
Six of KiCad's own demo boards, finished ones, all with `--routed-too`. Straight lines before and after:

| Board | Swaps | Length | Crossings |
| --- | --- | --- | --- |
| video | 12 | 9925 to 9919 mm | 5432 to 5386 |
| jetson-agx-thor-baseboard | 9 | 2652 to 2653 mm | 3100 to 3090 |
| vme-wren | 160 | 16701 to 16639 mm | 16214 to 14746 |

- Little is left to gain on finished boards, probably because their engineers swapped already. On the test design, which is mixed on purpose, 69 crossings become 4.
- pic_programmer, interf_u and complex_hierarchy got one swap by hand each.
- After it, KiCad finds no new short and nothing new that is too close on any of the six. What is new are open connections, whose tracks were taken away, and on vme-wren 10 loose ends of tracks instead of 1. The boards were not routed again.
- vme-wren takes 20 s in a build for development.

## Where the numbers are from
Read on 2026-12-31.
- UG475 (AMD, packages of the 7 series): pins with several jobs, such as `IO_L3P_T0_DQS_35`, can be plain signals too. The ones for clocks and loading stay anyway, as whoever uses them may need just that.
- nextpnr, `docs/constraints.md`: how `.pcf` and `.lpf` files are written.

## Not done
- FPGAs of Intel, Lattice CrossLink and others. Differential pairs that change sides.
- Gates that nobody has drawn: a free gate of a chip whose unit isn't on the page.
- Gates of two parts on different sheets. Data lines of DDR memory within a byte.
- What somebody says does the same is asked anew each time and not kept in the project.
- The autorouter doesn't swap while it routes.
