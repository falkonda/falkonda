# Boards that bend

Crate `ecad-flex`, command `ecad flex`, page `crates/app/src/bends.rs` (`Command::Flex`). Began on 2026-12-30.

## How it is kept
- KiCad has no such thing, so all of it is **rule areas with names**: `Flex 1`, `Bend 1: 90° down, radius 2 mm, moves`,
  `Stiffener 1: FR4 0.4 mm`. KiCad 11 keeps names and corners, and its DRC, our router, fills and placement respect the areas by
  themselves. `names.rs` reads and writes the names. A name that is nearly one (`Flex connector`) means nothing.
- An area forbids tracks and copper on the layers that end there. `settle` makes `Flex 1 edge: no vias` and `no copper` around where it
  goes over into the rigid part, and gives bends their width. **Whoever changes a board has to call it**; `change.rs` of the
  app does (`take_along`). `is_unsettled` tells quickly.
- A board whose insulation is all film (`Polyimide` and the like in its stackup) is flexible all over and needs no area.

## Hatched copper and tracks in a bend
- Hatched copper is a wish that stands in the name (`Bend 1: 90° up, hatched copper`, `Flex 1: hatched copper`). `settle` (`hatch.rs`) derives
  a zone from each zone that is there: `Bend 1 copper: hatched`, same net, one priority higher, lines of 0.25 mm, gaps of 0.85 mm, 45° to
  the bend, 1.5 mm beyond its strip. Lines and gaps that somebody changed are kept. An empty name of a zone means it is not ours.
- `lay_tracks` (`tracks.rs`): cuts what crosses a bend out, gives each track a lane (`lanes.rs`: least movement, with distances kept, of all
  layers at once so that none lies above another), leads it there with turns at one angle that keep their distance, and rounds the
  corners as arcs. `ecad_drc::Live` checks every step against what stays; what has no room stays as it was and is told with what is in its way.
- `lay_new` does it after the autorouter, in a bend where only new tracks lie badly. Called in `route.rs`, `build.rs` and `auto.rs`.
- Not moved: locked tracks, tracks in a group, tracks with a via or a branch in the bend. Lengths that were tuned change a little, by
  what the round corners save.
- A part soldered onto the inner layers of the film (a socket for its end) is allowed there and wants a stiffener.
- Film thicker than 0.15 mm in the list of materials is told, with a button that puts usual film there: boards drawn before their
  factory was chosen have made-up numbers, and then the least radius is far too large.

## How it is folded
- `fold.rs`: the board without the strips of its bends falls into pieces. The largest rigid one is held. `Strip::curl` bends around a
  cylinder; the middle of the film keeps its length. `Fold::stuck` are bends that don't go across, or rings that don't close.
- `ecad_space::Folded` makes plates of it: pieces, slats of 10° for the picture (their normals make them look round), stiffeners. Only
  places change while it folds. `Renderer` gets the plates as members 1 and up, all parts stay with member 0.
- `ecad_step`: bends are true cylinders if their strip is a plain rectangle, or else slats. Options `fold`.
- `ecad_space::touching`: parts against what does not hang on the same piece, by triangles, seen from one of the two so that boxes are
  tight. `Thing` and `clash` are also used for several boards (`ecad-together`). Bends that move are looked at at 25, 50 and 75 %, too.

## Where the numbers are from
- Radius, times the thickness (`limits.rs`): 10 for one or two layers, 20 for more, 6 and 12 as the least; 100 to 150 when it moves:
  jlcpcb.com/blog/flex-pcb-bend-radius after IPC-2223, pcbway.com/fpc-rigid-flex-pcb.html, Epec. Holes 1.5 mm from a bend, stiffeners
  0.5 mm: the same page of JLCPCB.
- Holes 1.27 mm and outer copper 0.64 mm from where the film begins: Epec, and Cadence's list after IPC-2223E.
- Film: copper, cover film, stiffeners and limits: jlcpcb.com/capabilities/flex-pcb-capabilities. PCBWay's and OSH Park's
  limits: pcbway.com/fpc-rigid-flex-pcb.html, docs.oshpark.com/services/flex. All read on 2026-12-30. AISLER's pages say nothing about film.
- Film without glue: Dk 3.4, loss 0.002, as DuPont says of Pyralux AP (dupont.com/products/pyralux-ap.html). Those of the film with
  glue (bondply, coverlay: 3.4 and 0.02) are from memory; JLCPCB says 3.0 to 4.0 for glue.

- Hatched copper, tracks beside each other and round: Cadence's Rigid-Flex Checklist after IPC-2223E (lines of 0.25 mm or more, openings of
  1.27 mm or less, 45° to the bend), jlcpcb.com/blog/multilayer-flexible-pcb, Altium's page on flexible boards. Read on 2026-12-31.

## Factory files
- What `check` calls an error is asked about before the files are made (`About::Bends` in `crates/finish/src/doubts.rs`).
- Gerber: `crates/fab/src/gerber/flex.rs`. The function of these files is `Other,…`, as Gerber knows no names for them.
- Drawing: `crates/drawing/src/bends.rs`, a sheet of its own.
- ODB++: film has `FORM=FLEX`. Version 8.1 also knows areas, bends and stiffeners as kinds of layers, but that part of its
  description could not be read, so they are not written. For a rigid-flex board send IPC-2581 or the Gerber files.
- IPC-2581: `crates/exchange/src/zones.rs`. Each area with other layers gets a `Stackup` and a `StackupZone` of its own, with cover films
  (film and glue apart, open where the mask is open), stiffeners and a `BendArea` for each bend. Built like the consortium's own rigid-flex
  files (test cases 11 and 12 of ipc2581.com) and checked with the published schema. No other program has read one yet.

## Not proven, and missing
- No factory has made a board from these files yet. All boards of the tests are made up.
- Tried by hand on 2026-12-31: Purism's breakout board of the Librem 5 (source.puri.sm/Librem5/hw/ext-con-breakout-board, four layers, the film
  inside). One area and `fix` give film, a stiffener and hatched copper; KiCad 11 finds what it found before.
  Its neck is full of tracks on both layers, so they can not lie beside each other in a bend, which is told and nothing is moved.
- Coverlay is not drawn. Factories make it from the flexible area.
- Tracks through a flexible part between its bends keep their way; only their corners become round.
- Thickness of glue under stiffeners is not counted.

## How it is checked
`cargo test -p ecad-flex`; its `tracks.rs` lays random boards (`ECAD_TRIES=300`: 269 laid whole, 31 told, each for a via in the bend, no new
fault in any; `ECAD_KEEP=FOLDER` keeps them for KiCad 11, which found nothing new on 11); `crates/cli/tests/flex.rs` goes from a rigid board to a routed neck and has KiCad's kind of checks on it.
`crates/space/src/touch.rs`, `folded.rs`, `crates/step/tests/board.rs` (volume and size of the folded film),
`crates/fab/tests/flex.rs`, `crates/drawing/tests/drawings.rs`, `crates/app/tests/app/bends.rs`.
`cargo run -p ecad-render3d --example shot3d` draws a folded board without the window.
