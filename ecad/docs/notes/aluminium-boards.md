# Boards on aluminium

One layer of copper, about 0.1 mm of insulation, metal. Crate `ecad-metal`; `ecad aluminium`, `ecad make --layers aluminium`, and "One layer on
aluminium" where the copper layers are chosen in the window.

## In the file
- KiCad has no such boards. We write one with `F.Cu` and `B.Cu` whose list of materials says that the core is `Al` and that the back has a
  thickness of 0. `ecad_board::is_on_metal` reads that. KiCad 11 opens and checks it.
- What must not be there is held back in ways that KiCad knows as well: an area over the back without copper and vias (`AREA`), and rules
  for edges and holes in `.kicad_dru` between two marks (`rules.rs`). Rules of a person outside the marks stay. The window writes and removes them
  when it saves (`ecad_metal::keep`).
- `check` finds all of it by itself: vias, legs and plated holes, copper or parts on the back, copper too close to the bare edge (0.8 mm) or a hole
  (0.5 mm), copper under the head of a screw, holes too small (0.8 mm). Each has a test in `metal/tests/forbidden.rs`.
- The head of a screw presses on the mask, and a scratch there shorts copper to the metal. So unplated holes keep 1.7 mm (from 2.6 mm on), 1.9 mm (3.1) or
  2.4 mm (4.2): M2.5, M3 and M4 with a washer of DIN 125. The numbers stand once, in `board/src/stackup.rs` (`METAL_HOLE`, `METAL_EDGE`, `METAL_HEADS`).
- Files for the factory have no layers of the back, and say the material, thickness, insulation, W/mK and colour (job file, IPC-2581, ODB++, drawing).

## Mains
It never says that a board is safe. With mains on it, it names the thickness of the insulation, and that the 3000 V JLCPCB names is a
value of its material and no test of the finished board; and that somebody qualified has to check it.

## When one layer is not enough (`finish/src/jumpers.rs`)
- `bridge` searches ways that may hop over tracks with a resistor of 0 Ω (0603, 1206, 2512) and moves tracks that nobody locked. Four prices are
  tried at once, the best is kept. They are parts of the board alone (`board_only`), and stand in the list of parts.
- `complete`, `ecad route` and the window's Autoroute use it (`after_routes`). Two layers are named as the other way, with what is known of the price.
- With one layer `route_plans` spends more effort, as no via helps. When tracks are laid again or are missing, all areas are off meanwhile, as tracks
  would cut them into pieces.
- Four connectors with five mixed lines: all connected with 3 jumpers in 39 s. **Eight mixed lines: 2 to 3 stay open**, and it says so.

## Heat
`heat/tests/warmth.rs`: within 10 % of the published values in Cree's "Optimizing PCB thermal performance", within 3 % of an own sum for a disc. The round lamp at
3.75 W of the first version: LEDs at 88 to 89 °C on aluminium, 124 to 132 °C on two layers of FR4. Lamps of today: [patterns](patterns.md). Not measured on a real board.

## Factories, read on 2026-12-31
JLCPCB: one layer, 0.8 to 1.6 mm, 35 µm, 1 W/mK, drills from 0.65 mm, white or black. PCBWay: 1 to 3 W/mK, drills from 0.8 mm, price of two layers on asking. Copper to the
edge 0.3 mm milled and 0.5 mm scored at LeitOn; we take 0.8, as lamps that are sold do (0.8 to 1.6 mm). The others in `ecad factory` don't make them or say nothing.

## Next
- Price in "What it costs", two layers on metal as a kind of its own, copper cores.
