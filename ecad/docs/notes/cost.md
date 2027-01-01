# What makes a board dear

State: 1 January 2027, comes with the version after 0.8.0. `crates/thrift` (`ecad-thrift`), `ecad cost BOARD`, *Make → Cost check*
(`Command::Cost`, `crates/app/src/cost.rs`).

**How it works**
- `look.rs` finds: small holes, vias that end inside, a board a little over the cheap size, parts on the back, the same value written
  in two ways, resistors that could share a value, one value in several packages, thin tracks and gaps, more layers than needed,
  parts with legs, a panel with much waste. Steps are "usual", "one step up" and "special", from `ecad_finish::Factory::steps`.
- `values.rs` decides which resistors may change: only those that hold a pin of a chip high or low, and those in line with a light
  (up to 1.5 times as large, never much smaller). Names of pins and nets that set or measure something are left alone, and so are
  parts with a tolerance below 1 %. Capacitors are only joined if they are the same written differently.
- `prove.rs` makes the change on a copy, runs all checks (`ecad_mend::Mender`) and the simulation with the tolerance of all parts
  (`ecad_bench::Report`), and keeps it only if no finding, note, spread or strain is new or worse. Holes change all or not at all,
  as the price goes by the smallest; it names those without room.
- `price.rs`: amounts are only shown where a factory has them on a public page, with page and day. People's own count more and are kept in
  the file `ecad/prices` of the settings. Nothing is fetched.

**Read for it**
- JLCPCB, 31 December 2026: `jlcpcb.com/help/article/pcb-assembly-price` (amounts, changed there on 22 October 2026) and its page on what
  is charged extra (holes from 0.3 mm are free, special price up to 102 × 102 mm).
- PCBWay and AISLER publish no fixed amounts for single things, only what is dearer, so their hints say "costs extra". Eurocircuits is
  not among our factories: its tables could not be read.

**Checked** with 32 boards of strangers from GitHub:
- Looking takes 11 to 800 ms. 31 of them get hints (1 to 7), one gets an honest "nothing". The commonest are parts with
  legs (26 boards), parts on both sides (16), values written in two ways and layers that may not be needed (9 each).
- All changes at once (`--change all`) changed 10 boards, in 3 to 70 s. Our checks find nothing new on any. KiCad 11's own check finds
  on all 10 exactly as many things of each kind as before (0 to 692), and no connection more that is open. All 10 were simulated before
  and after.
- On 3 boards a change was tried and refused: 41 of 126 holes without room, 14 of 14, and a sheet that is used several times.

**Traps**
- The zones flow anew with each change. That alone can change findings and currents, so the board to compare with has them filled anew
  too. Before that, seven harmless changes were refused on one board ("190 A of 1 A").
- `-o` writes only the board. The schematic is changed by `--write` alone.
- A track without a pad takes the net of what it touches, here as in KiCad. So it can't be used to show a short in a test.

**Missing**
- Surface finish, thickness, colour and weight of the copper are not in the board's price here.
- "Fewer layers could do" goes by `ecad_stackup::offer`. Nobody has routed the board with them, and the hint says so.
- The price of the parts themselves. The value that stays may belong to a dearer part: on one board six resistors of 470 Ω became a 550 Ω one
  with an order number of a thin film part. Parts with a tolerance below 1 % in their fields are never taken.
- Whether a part is in the factory's own stock, which saves the price for loading it at some.
- Moving parts to the front and choosing one package for a value stay work by hand.
