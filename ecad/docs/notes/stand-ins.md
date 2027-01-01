# Another part in the place of one that can't be had

State: 1 January 2027. `crates/instead` finds on paper, `crates/trade` judges on the board and puts it in.
`ecad parts instead`, window `stand_in.rs` and `buy.rs` (*Other parts that fit*).

**On paper (`instead`)**
- `Shelf::find` compares function and figures by the words of the library's description, and `facts.txt` where both parts
  are in it. Three ways, in this order: the same pins and land (`Way::Same`), the same land with other pins (`Pins`),
  another package (`Package`). Pins find each other by what they mean (`legs.rs`): `VIN`, `VI` and `IN` are one.
- A pin that the circuit has nothing for (`VCC` of a converter, `COMP`) refuses the part. One that may stay open or go to
  ground or the input is connected so, and that is said.
- An unknown voltage or memory size finds nothing (`Unknown::NoFigure`). Order numbers are cut to the library's name only if
  what follows has no digits: digits can be a voltage.
- `data/makers.txt` is what makers name themselves, with the source: 291 rows of SGMicro's cross reference, read from its
  public page one number at a time (its robots.txt allows it), and the older list. No other maker's list may be read by
  programs, see `datasheets.md`. `data/compares.txt` holds reference voltages that `facts.txt` lacks.
- A drawing whose pins lie on each other with different jobs is refused: a wire would join them.
- Reading a drawing out of the pack unpacks the whole piece. So `may_do_the_same` refuses first what no pin could change.

**On this board (`trade`)**
- `Given::of` powers the board up (`ecad_bench`) and takes what each pin of the old part gets: normal use, all at their most,
  batteries full and empty. `judge` holds that against what the new one needs and bears. `Bad` refuses it, `Look` asks a
  person to look, `Fine` tells what differs and why it does not matter.
- Two resistors set the voltage: the one to ground gets a new value if the new part compares with another voltage
  (`Change`). Where nobody tells what it compares with, the part is refused, as the board could get any voltage. What the old
  one compares with also follows from its resistors and the voltage of the net.
- Then the board is powered up once more with the new part (`harm.rs`): each supply within 5 %, no part with more than it
  bears. A part that the simulation has no model for is only compared by its figures, and the list says so.
- `take` changes the schematic (`Edit::exchange_pins` keeps the drawing with its wires and gives it new pins if the places
  differ), the board, the tracks, the copper fills, and runs DRC, ERC and the simulation again. A larger package is
  turned and shifted to where its tracks get shortest, and small parts with two pads make room. No room: refused.
- Without a board all lies on a plain one, so a schematic alone is enough to judge.
- A list of a shop (`--prices`, or those the window has read) adds stock and price, always with the name of the shop.

**How it is checked**
- `crates/trade/tests/pairs.rs`: 68 pairs that SGMicro names (TI, onsemi, Analog Devices, Diodes and others), each on a small board of its
  own with what its data sheet wants around it. 67 are taken, and the new board is powered up from nothing and has its voltage within 4 %.
  One is refused: `SGM61232` needs parts at `COMP` that the circuit of a `TPS5431` lacks. Seven traps (too much supply, too much
  current, too little above the output, another voltage) are refused for the right reason. All that is offered on five boards
  (119 parts) keeps the supply within 5 %.
- On paper, all 267 pairs of the list with `cargo run -p ecad-instead --example makers`: 69 found, 90 refused (65 because no library has
  the new part), and for 108 no library has the old one.

**Traps**
- A script of `ecad-script` has a thread of its own that waits for rayon. Inside `par_iter` all stands still.
- SGMicro names `SGM2209` for `MIC5205`. It makes negative voltages, so it is refused.
- `facts.txt` has `iout` of `SGM2240` as 2 mA, which is the least it needs. `bench` and `instead` now look at the currents beside it.

**Not done**
- Logic, amplifiers, references and sensors are compared by pins and words only. Nothing tells the speed or noise that a
  circuit needs.
- Gain of optocouplers, speed grades and temperature ranges are not compared.
- Resistors, capacitors and connectors are not in the search ("any of the same value and size").
