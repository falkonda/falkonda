# A board in its real case

Crate `ecad-enclosure`, command `ecad case`, page "Check in its case" (`crates/app/src/encased.rs`, `Shift F5`).
`ecad simulate`, `ecad broken` and `ecad ages` take the case with `--case`; in the window "Power and heat" goes by it by itself, and what ages with it.

The case is a STEP file from any program. What a person says about it is in `BOARD.ecad_case` beside the board (`setup.rs`,
JSON; what a version doesn't know stays in it).

## How it goes
- `case.rs` reads each body by itself (`ecad_solid::read_apart`), with its name and its material if the file has them.
- `seat.rs` finds the board: drawn into the case, else screw holes over posts, else the same zero point, else the middle, which it calls a guess.
- `want.rs` says for each plug, button, lamp, screen and sound hole what it needs: the shape of its mouth from its own model, and by its kind how thick the grip of a cable is. `meet.rs` sends rays through that shape and measures the room around it.
- `clash.rs` finds parts that are in the case, `risks.rs` fingers that reach the mains (test finger of IEC 61032: 12 mm wide, 80 mm long) and antennas in metal.
- If all openings are off the same way, the board lies elsewhere. Then one line says so, with a button that moves it.
- `grid.rs` and `inside.rs` cut case and air into lumps for the warmth, `ecad_heat::shell` does the sums, `warm.rs` runs the board in the open and in the case.

## Warmth
Four ways out of a part: standing air to a near wall, glow to the walls, air that moves inside, and screws and pads. Walls
lead warmth along themselves and give it away outside, or not where they stand on a table. Openings let air through by
its own lift, or a fan pushes it. The air inside is one place with one temperature. It is not in the web of the
solver, as one place that touches everything makes it slow: `warmth.rs` solves once without it and once for it alone.

## How far off it is
| Compared with | Result |
| --- | --- |
| A flat closed case, board of 150 × 150 mm with 3 mm of air on each side, 5 W, by hand | 36.7 instead of 36.3 °C: +2.5 % of the rise |
| Two such boards over each other, only the lower one makes 5 W, by hand | 34.8 and 28.4 instead of 35.1 and 29.0 °C: −2 and −7 % of the rise |
| nVent Hoffman's curve for closed cases, painted steel, 2, 6, 10 and 14 W per square foot | +17, −2, +1, +5 % |
| The same, plastic | +22, +2, +5, +9 % |
| The same, bare stainless steel | +5, −3, −2, −1 % |
| Openings for 10 W and 30 K after M. Ishizuka's measurements | 608 instead of 643 mm² on each side: −5 % |

- The maker calls its curves an approximation and wants 25 % on top for safety. These are cases of 12 × 8 × 6 inches; one of 24 × 16 × 8 is 0 to 22 % too warm here.
- **No small case with a real board was measured.** All of this is about the air inside. A single part can be further off, as its own model and the copper count too.
- Sources: nVent Spec-00488 "Heat dissipation in electrical enclosures"; M. Ishizuka, electronics-cooling.com 1997/09; P. Teertstra, M. Yovanovich and J. Culham 2006 for standing and moving air together. Touch limits: IEC 62368-1, class 1.

## Several boards in one case
`ecad case PRODUCT.ecad_product`, and "In 3D" on the page of the product (`cased.rs`, `product/fits.rs`, `in_case.rs`). What is said is in
`PRODUCT.ecad_product.ecad_case`, with the names of the boards; renaming a board renames it there.
- `several.rs` finds the places. Boards in each other are a group and have one place together. What each board alone would like is tried for its whole
  group, and then the best way is taken in which all groups have room and cables reach. `packed.rs` holds the result with all findings, the worst first.
- What boards do to each other: parts in the way (`ecad-together`), a board in front of a lamp or an opening, posts that end below a board, a plug
  outside that another board blocks.
- `cable.rs` looks for the shortest way of the cable through the air of the case, with its thickness, and only inside. Free space before a plug is
  measured against how hard the cable may bend: three times its thickness, one wire twice (NASA workmanship standards, book 12). Too short is wrong,
  under 5 % spare is a doubt. The window makes it longer with one click.
- `shared.rs`: each board is worked out by itself, with the others in the case as plates and boxes that make their heat, and again until it
  stays (four rounds at most). Pins between boards carry warmth as brass. `Feed` is the current that a board gives another through a plug: a load on one, a
  supply on the other. Unlike for one board it tells which board gets warmer than it stands (`hot`).
- A product of one board gives the same as the board alone. A test holds both against each other to the last digit.
- Usual values, not measured: how high plugs hold boards apart without 3D models, how far the housing of a cable's plug sticks out, half of the
  brass in a pin counts. Cables carry no warmth. What is said in "Power and heat" about one board (other supplies, more load) does not count on the page of the product.

## Openings
`tests/openings.rs`: a device with 7 openings for plugs, a button, a lamp and a screen, each moved by 0.5 mm to all four sides, cut
with 0.3, 0.5, 0.75 and 1 mm of room: 112 of 112 are found, and none of those that stay is blamed. The device was made for this test, so real cases may show more. `tests/risks.rs`: ribs and lids that are 0.5 mm in the way, fingers, antennas.

Three cases that the CAD app makes for a board by itself (its own test board, and two boards of the simulation without screw
holes), read back as STEP: the place is right in all three, no opening is blamed wrongly. One fault was found and it was real: the CAD app cut the
opening of a round power plug around the middle of the socket's front, 0.6 mm above the axis of the plug, so that thick plugs stopped 2.6 and 2.4 mm early.
With the CAD app mended (31 December 2026) new cases for both boards let the plug in, with 0.2 mm of room.
A real board of 0.43 W in such a case of 51 × 39 × 24 mm gets 15 K warmer than in the open. Nobody measured that.

## Traps
- Whoever makes a body for warmth in `ecad-bench` puts it into the case with `in_case`, also a rough one: `ecad broken --case` once took its quick
  sums in the open air, and said 57 °C for a chip that has 68 °C in its case when all is well.
- A board in a case is always worked out anew, nothing of it goes into the memory of earlier runs.
- Rays count how often they go in and out of each body. Two bodies with the same number look like one with holes.
- Glow between lumps must go in the same few directions everywhere, or neighbours see different things and the solver gets very slow.
- Shiny metal gives a part less help than plastic: it hardly glows. Painted metal is the best case.
- A flat place is no rest for a board just because it looks up: sills of openings do too, and posts that go on into the board.
- An opening that is large on purpose is no mistake: only plugs that can't go in, hidden lamps and rubbing buttons are.

## Not done
- A board that bends is looked at flat, and the list says so.
- Seals, light guides, cables that are not between two boards of the product, and how the lid is put on.
- Sun on the case, wind from outside that goes through the openings.
- The openings can't be moved from here. The case comes from its own program, and the page reads it again when it is saved.
