# Places for test probes

Crate `ecad-probes`, command `ecad probes`, page "Places for test probes" (`crates/app/src/probes.rs`). The frame itself: [test-frames](test-frames.md).

- `spots.rs` finds what a needle can touch: pads made for it, solder of pins, vias without solder mask, and for needles that fly the outer ends of pads. If nothing is there it looks for a new spot: on the net's own copper, else at the end of a short straight track, else over a new via.
- `choose.rs` gives each net one of its places so that all have room beside each other. A net without room may send its neighbours elsewhere. Then each needle gets the largest size that fits (100, 75 or 50 mil).
- `settle.rs` pours the areas around the new spots and takes back those that would leave something open.
- `add.rs` writes new spots as footprints that only the board knows (`board_only`, no parts list, no positions), named TP1 and on, and makes the list. Origin and direction are those of the other factory files.
- `Router::has_room_for_spot`, `has_room_for_line` and `has_room_for_via` (`crates/route/src/land.rs`) say by the board's rules whether something fits.
- Grounds want four needles and supplies two, as a frame feeds the board through them. These two numbers are our own choice. Needles that fly want one per net.

## Traps
- A frame must not press on the solder of a small part: the needle closes a broken joint while it measures. So with a frame, pads of such parts don't count.
- Two spots that do no harm alone can cut a poured area together. Only pouring shows it.
- A track to a new spot must not run along the net's own track. KiCad calls such a track loose.
- A new via under a spot can't be opened in the mask on its own in all versions of the file, so the spot is a pad with a usual via in it.

## Checked with KiCad 11 (2026-12-31)
Six of KiCad's own demo boards, finished ones, none of them made for such a test. Nets reached:

| Board | Frame, back | Frame, both sides | Needles that fly |
| --- | --- | --- | --- |
| complex_hierarchy | 50 of 50 | 50 | 50 |
| pic_programmer | 34 of 34 | 34 | 34 |
| interf_u | 110 of 110 | 110 | 110 |
| video | 353 of 371 | 365 | 368 |
| vme-wren | 922 of 1307 | 965 | 1082 |
| jetson-agx-thor-baseboard | 436 of 883 | 497 | 546 |

- jetson has 294 and vme-wren 194 fast lines, which get no new spot on purpose. The rest had no room.
- With the new spots on the three large boards, KiCad finds no new short, nothing new that is too close and nothing open, for the frame at the back and for needles that fly. New hints: print cut away by a spot (jetson 11 to 89), and one sliver of copper (vme-wren).
- Time in a build for development: video 3 s, jetson 26 s, vme-wren 63 s. Most of it is pouring the areas.
- After the spots are added, a second look needs none for video. For jetson it finds six more for supplies.

## Where the numbers are from
Read on 2026-12-31. Test houses differ, so all can be changed.
- "Design for Testability and the Effects on Test-Fixture Fabrication" (electronicdesign.com): spots of 0.035 inch, 0.1 inch to parts, 0.065 to 0.1 inch to the edge, tall parts are milled out.
- "Design guidelines for in-circuit testability" (smtnet.com): how close needles of 100, 75 and 50 mil may stand, 0.05 inch to parts at least, 0.125 inch to the edge, no part over 0.1 inch without milling, two holes of 3 or 4 mm without copper in opposite corners, several needles for ground and supplies.
- pcbcart.com on test points: 1.0 mm preferred, 0.9 mm accepted.
- protoexpress.com on needles that fly: 0.29 times the height of a part plus 0.7 mm to its body, spots of 20 mil recommended.
- escatec.com: 3 mm free at two edges, vias must not be covered.

## Not done
- Tracks to new spots are straight. A router that goes around things would reach more.
- What was chosen is not kept with the project.
- Boundary scan, which reaches pins under chips without needles.
- Rows for a machine such as `.d356` with needle numbers.
