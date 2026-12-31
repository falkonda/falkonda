# Signal models of chip makers (IBIS)

Makers give out `.ibs` files that say how hard a pin drives, how steep it is, what it takes, and what its case adds. With one, `ecad eye`, `ecad edge` and the page "Signal integrity and EMC" go by it, and say so. Without one they go by usual values, and say that.

## How it goes together
- `ecad-ibis` knows nothing of boards. `file.rs` reads (a zip too), `buffer.rs` is a pin at work (`Buffer`), `meet.rs` puts pins on a `Network` of `ecad-wave` (`Meeting`), `spice.rs` writes a pin for ngspice.
- `ecad-channel`: `models.rs` finds which chip takes which file and which model each pin has, `choices.rs` keeps what a person chose, `pins.rs` lets two pins play (`Ends`).
- `ecad ibis BOARD` lists the chips, `ecad ibis FILE [MODEL]` shows a file. In the window: Check, "Signal integrity and EMC" (`Shift F7`), "Chips, by their makers" (`chip_models.rs`).
- Files are looked for beside the board and in the folders below it, and in `ibis` beside the folder of your own library, which counts for every board. Choices lie in `NAME.ecad_ibis` beside the board; keys of a later version stay in it.

## Choices
- **Which file fits**: by the name of the chip, else by its pins and their signals, else a list of models without pins that is made for the family. Grounds and supplies count as pins, but a file that only shares those does not fit.
- **Which model of many**: what the person said, else the only one, else the one whose strength and supply come nearest to what is usual for this signal. The list in the window shows only models for the supply of the pin.
- **Edges** follow Muranyi: two tables of an edge into two loads say how much of the upper and lower half is on at each moment. One table, or only the steepness, does with the two halves changing over together.
- Tables of currents and of edges never agree quite. A small difference bends the edge only near its rests (`AT_REST`); bending it all along put an open drain 45 % off in the middle. A large one (over `APART`) takes the rests from the edges.
- Edges that were only measured on a usual chip hold for the slow and the fast one with their own volts, longer or shorter by the steepness of each. Taking the volts too gave a slow chip of 3.0 V an end at 3.3 V.
- `Buffer::ohms` is the source without limits that sends the same edge into 50 ohms. Its curve at rest says nothing for pins that limit their current.
- Resistors to a supply are no ends to ground: `Channel::held` keeps them with their volts. Counting them to 0 V shut every address line of a DDR3.
- **AMI** (equalizers of very fast receivers) is a program of the maker, for one system each. Falkonda runs no foreign programs, so such a file is read and used without that part, and it is said.

## Checked
Files stay out of the repository. 32 public ones: Alliance Memory, Lattice, Micron, onsemi and Xilinx, and samples of Ansys and three open-source projects. `cargo run --release -p ecad-ibis --example tables FILE` plays every table of an edge into its own load and compares, in % of the swing.

| File | Edges | Mean | Worst | Within 2 % | with 5 ps allowed |
| --- | --- | --- | --- | --- | --- |
| AS29CF010.ibs | 48 | 0.05 | 0.08 | 48 | 48 |
| AS4C1M16S-xTIN_IBIS.ibs | 24 | 0.08 | 0.14 | 24 | 24 |
| AS4C32M16D3L-12BIN_Ibis_I.ibs | 48 | 2.17 | 4.21 | 26 | 48 |
| AS4C64M32MD2A-25BIN_ibis_I.ibs | 576 | 0.07 | 0.28 | 576 | 576 |
| AS4C64M4SA-6TIN_Ibis_I.ibs | 48 | 0.13 | 0.36 | 48 | 48 |
| AS4C64M4SA-7TCN_Ibis.ibs | 48 | 0.13 | 0.34 | 48 | 48 |
| AS9F18G08SA-45BAN.ibs | 24 | 1.23 | 4.70 | 18 | 18 |
| ASFC8G31MB-51BIN.ibs | 192 | 0.04 | 0.30 | 192 | 192 |
| Alliance-Memory_AS4C2M32SA-6TIN_Ibis.ibs | 24 | 0.10 | 0.26 | 24 | 24 |
| MC74VHCT540M_C450.IBS | 12 | 0.21 | 0.49 | 12 | 12 |
| ansys_ddr4.ibs | 48 | 0.08 | 0.26 | 48 | 48 |
| d24164c2.ibs | 6 | 0.92 | 1.31 | 6 | 6 |
| ecp5u.ibs | 3636 | 0.43 | 24.99 | 3536 | 3549 |
| invchain_test_0614.ibs | 12 | 0.15 | 0.23 | 12 | 12 |
| lifmd.ibs | 429 | 0.23 | 17.00 | 421 | 425 |
| machxo3d.ibs | 10092 | 1.41 | 8.83 | 8413 | 9960 |
| mc74lcx125dt_c300.ibs | 12 | 0.27 | 1.17 | 12 | 12 |
| mc74lcx139d_c300.ibs | 12 | 0.36 | 1.82 | 12 | 12 |
| mc74lcx240dw_c300.ibs | 12 | 0.27 | 1.17 | 12 | 12 |
| mc74lcx244dt_c300.ibs | 12 | 0.27 | 1.17 | 12 | 12 |
| mc74lcx374m_c300.ibs | 12 | 0.27 | 1.17 | 12 | 12 |
| mc74lcx540m_c300.ibs | 12 | 0.27 | 1.17 | 12 | 12 |
| mc74lcx573m_c300.ibs | 12 | 0.27 | 1.17 | 12 | 12 |
| mc74vhct32a.ibs | 12 | 0.18 | 0.49 | 12 | 12 |
| mc74vhct573dt_c450.ibs | 12 | 0.21 | 0.49 | 12 | 12 |
| nc7wz07p6_230.ibs | 6 | 2.08 | 5.22 | 4 | 4 |
| nc7wz241k8x_165.ibs | 96 | 0.95 | 21.39 | 88 | 88 |
| sample1.ibs | 96 | 0.59 | 1.75 | 96 | 96 |
| sample2.ibs | 42 | 1.20 | 2.09 | 39 | 40 |
| u26a_800_modified.ibs | 120 | 0.08 | 0.20 | 120 | 120 |
| v00h_it.ibs | 144 | 0.15 | 0.38 | 144 | 144 |
| zynq_ddr3_diffpin.ibs | 60 | 0.14 | 0.35 | 60 | 60 |

Of the 15,939 edges 14,111 are within 2 %, and 15,698 if 5 ps of time beside count: steep edges in tables of coarse steps are off by a lot of volts for hardly any time. 241 are left, 24 of them because the tables of the file contradict each other. The others are not explained: 132 lie in machxo3d.ibs, 87 in ecp5u.ibs.

**Against ngspice 42**, with the same pins written as SPICE:
- Lines as drawn (example `against` of `ecad-ibis`): a Zynq into a terminated receiver at most 0.76 % of the swing apart at the receiver, a DDR3 back to it 0.17 %.
- Signals of a real board, the open CIAA ACC with a Zynq and two DDR3 (example `on_board` of `ecad-channel`), lines without loss in both as ngspice has none like ours:

| Signal | Way | At most | Root mean square |
| --- | --- | --- | --- |
| DDR_DQ9 | processor to memory | 0.55 % | 0.041 % |
| DDR_DQ9 | memory to processor | 0.07 % | 0.010 % |
| DDR_DQ20 | processor to memory | 0.53 % | 0.040 % |
| DDR_DQ20 | memory to processor | 0.08 % | 0.010 % |
| DDR_DM0 | processor to memory | 0.42 % | 0.044 % |
| DDR_ODT | processor to the first of two memories | 0.27 % | 0.065 % |
| DDR_ODT | processor to the second | 0.37 % | 0.056 % |

ngspice did not come to an end within 100 s with DDR_A0. The loss that this leaves out changes 2 to 7 % on that board.

On that board (its file says no stack, so the usual one) none of the 162 ways of its fast signals is shut; those of the DDR3 go by the files of both makers. Counted to 0 V, the resistors at the ends of its address lines shut them all.

No eye of these was compared with a measured one.

## Where files come from
"Find it at its maker" opens a search on the maker's site, and the program waits for the file in the folder of downloads. It never downloads by itself: many makers forbid programs, some want a sign-in.

## Parts of type IBIS in schematics
`crates/simulate/src/pin.rs` makes a subcircuit of one pin: `DEVICE` listens, `DCDRIVER` holds a level or lets go, `RECTDRIVER` sends `n` square waves (`ton`, `toff`, `td`), `PRBSDRIVER` sends `n` bits at `f0`. The names of the fields come from the schematic that KiCad ships as an example (`demos/simulation/ibis`), not from its code. Values that it does not know are said and left out; 10 waves or bits if `n` is missing. The bits are x⁷ + x⁶ + 1 and need not be those of KiCad. Its supply comes from the file, so no net of the schematic feeds it.

That example (six parts, all four types, 2 µs) runs in 0.02 s. ngspice, given the circuit that we write (`--netlist`), is nowhere more than
1.1 mV off at 5 V. That checks the sums, not the way from the file to the circuit: KiCad itself was not asked.

## Not in it
- Differential pairs: each line of a pair is a pin of its own. What flows between the two (`[Series Pin Mapping]`) is read and not used.
- Couplings between the pins of a case, `[Composite Current]` and the noise of many pins that switch at once.
- In schematics: pairs (`Sim.Ibis.Diff`), and slow or fast chips.
