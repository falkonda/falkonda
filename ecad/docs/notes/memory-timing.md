# Time left over at a memory

Equal lengths are a rule of thumb: they say nothing about what a memory needs at the speed of this board. `ecad memory BOARD [NET...]`, and in the window Check, "Memory timing (DDR)" (`Alt F9`), work out for each line of a DDR3, DDR3L, DDR4 or LPDDR4 memory how many picoseconds are left over before and after the moment that it is read at. Below zero it is red. Crate `ecad-memory`.

## The sum (`budget.rs`)
It is the one that Micron shows in TN-41-13, table 6. For each line, each way and each side of the strobe or clock:

| Share | From |
| --- | --- |
| Half a bit, or half a clock for commands | speed |
| The chip that reads | its data sheet: setup and hold at its levels, or the mask of DDR4 and LPDDR4 |
| The chip that sends | its data sheet. A processor that tells nothing is taken to be as exact as the memory, for commands as in Micron's example |
| Length | how much later the line comes than its strobe or clock: all copper, holes, and the ways inside of the processor's case |
| Echoes | bits at random are sent over the line (`ecad_channel`, as in `ecad eye`), so branches, holes, resistors in the chips and IBIS files of makers count |
| Neighbours | what lines beside it, and beside its strobe, add in the worst case |
| Reference | 30 mV by TN-41-13 where resistors on the board make it, 6 mV where the memory makes it by itself, over the steepness of the edge |
| Supply | see below |

- Where the standard or the maker says that the controller looks for the best moment of each byte ("trained"), it is moved to where it suits the whole byte ("read later").
- Parity (PAR) is shown but never makes a board red: few programs switch it on. Masks are not read back from the memory.
- If a strobe comes later or earlier than the clock than the memory allows, that is a hint to switch on write levelling, not an error.

## Found by itself (`speed.rs`)
- **Speed**: the grade in the part number of the memory (Micron, Samsung, Hynix, Kingston, ISSI, Winbond and others), and the most that the processor can do. The lower one counts. `--speed`, or the buttons in the window, for those who know better.
- **Processors** that are known: AM335x, AM57x, i.MX 6Dual/6Quad, Zynq UltraScale+, ECP5. Only i.MX 6 and ECP5 publish how exact they are. Others go in as a new row of `CONTROLLERS`, with the place where the number stands.
- **Volts**: the name of the supply, else by the part number.

## Supply (`supply.rs`)
Half of the lines switch at once, and the memory takes 0.3 A more inside. That current goes through the impedance of all capacitors between supply and ground with the loops that they have on this board (`Advisor::feeds`), worst from 1 to 20 MHz, as what is faster comes out of the chip and its case. By so much less is sent. Measured on no board.

## Ways inside of the processor's case (`case.rs`)
They differ by 50 ps and more, and boards seldom tell them. `ecad memory BOARD --case TABLE`, or "Paste the maker's list" in the window, reads the maker's list (a row for each ball, with ps, mm, um or mil in the head of a column, as AMD's tools write it) and writes it to the pads as `die_length`, which KiCad uses too. Without it the panel says that they are not in the sum. Those of the memory are in its data sheet numbers already.

## Repair (`repair.rs`)
- Each line may come earlier or later by what it has to spare. That gives the lengths between which it is good, and `ecad_tune` with `Ask::Each` sets them. Lines that are good stay as they are.
- A line that is too late gets shorter. If there is no shorter way, its strobe or clock gets longer instead, and the others of the byte only as far as they then need to. At most four rounds, and the board stays as it was if that does not help.
- Whether a longer line cuts a copper area is looked at once, at the end. Only if one is cut, all is done again with that look at every step, which takes most of the time.
- Echoes and neighbours can't be repaired by length. Then it says what would help.

## The router's goal
`ecad_memory::aims` gives the lengths that `ecad_classes` writes as rules: a quarter of what both chips leave, 2 to 20 ps in a byte and 3 to 40 ps for the commands. Before, a fixed table stood there, the same for every speed. Now:

| | In a byte | Commands | Before |
| --- | --- | --- | --- |
| DDR3L-800 | 18 | 40 | 10, 20 |
| DDR3L-1066 | 10 | 40 | 10, 20 |
| DDR4-2400 | 9 | 25 | 2, 3 |

DDR5 and LPDDR5 keep the table, as no public numbers are known here.

Written as rules with `ecad signals --set --all` on the boards as their engineers drew them, all of which work, the check of the rules finds fewer lines that are wrong for no reason: 14 instead of 26 on the BeagleBone Black, and 25 instead of 45 on the BeagleBone AI. What is left are lines that have time to spare, too, as a rule of lengths has to be stricter than the sum.

## Checked
Public boards as their engineers drew them, and the same with one line made wrong (detours, then `--repair`). No number was fitted to a board.

| Board | As drawn | One line made wrong | Repaired |
| --- | --- | --- | --- |
| BeagleBone Black, DDR3L-800 | green, +20 ps at least (DDR_D8) | DDR_D1 15 mm longer: red at this line only, −31 ps | 6.1 mm shorter, +14 ps, 10 s |
| BeagleBone AI, two DDR3L-1066 | green, +9 and +7 ps | DDR1_D16 15 mm longer: this line only, −21 ps | 4.7 mm shorter, 20 s |
| vme-wren (KiCad's demo), two DDR4-2400 | green, +6 and +0 ps (ODT at IC5) | DQ14 12 mm longer: this line only, −42 ps | 7.8 mm shorter, 45 s |
| OpenRex (i.MX 6, four DDR3-1066) | **data green (+12 ps), commands red: 19 to 23 ways for each chip, −251 ps at worst** | | 1 line better, 23 stay red, with the reason |

- **OpenRex works in reality, so this red is too strict.** Its command lines have no resistors at their ends and go to four chips. Echoes take up to 315 ps and neighbours up to 302 ps. Its real stack is unknown, so KiCad's usual one was taken. Neighbours are added up as if all switched at the worst moment, which seldom happens.
- BeagleBone AI with D5 10 mm longer stays green: it had the time. A strobe alone 12 mm longer on the BeagleBone Black too.
- On vme-wren parity at IC13 is −60 ps (echoes). It does not count.
- Both BeagleBones routed anew by our autorouter, by the old table, are red. The Black: 8 of 55 ways (DDR_D1 −315 ps, a long way round); repair leaves 2 in 11 s, and says of DDR_D1 that it has to be routed again. The AI: 15 and 8 of 52 ways (−33 ps) with three lines still open; repair leaves one line at each chip red, in 64 s, as there is no room to make it longer.
- The AI showed a fault of all signal checks: a hole in the ball of a chip with no track on that layer, and a hole on a hole, counted as not connected. Its clock seemed to come 4.7 ns late. OpenRex, which comes from another program, showed a second one: tracks that overlap by 15 µm without meeting at their ends counted as cut, and three strobes were half open. Both are mended in `wiring.rs` of `ecad-advice`; both BeagleBones and vme-wren as drawn have the same numbers as before.
- If a strobe or clock does not arrive, or only one of its two lines, it is named, and nothing is told of the lines read with it (`Bus::blind`).
- Boards: BeagleBone Black and AI (beagleboard.org), OpenRex from gitlab.com/jasuramme/imx6-openrex-kicad-port at cf7d5f9a, vme-wren from KiCad's demos. None of them lies in this repository.
- To repeat it: `cargo run --release -p ecad-memory --example spoil -- BOARD NET MM OUT` makes a line longer, `--example arrive` prints when each line arrives.

## Not in it
- DDR5, LPDDR5, GDDR: nobody publishes their numbers freely. LPDDR4 is worked out, but no public board with it was found, so it was never tried on a real one.
- Nothing here was measured with an oscilloscope. It tells where to look, never that a memory will pass.
- Echoes between neighbours and the supply are not worked out together.
- Temperature and ageing of the board.
