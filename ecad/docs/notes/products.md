# Several boards in one product

Crate `ecad-product`, command `ecad product`, page `crates/app/src/product.rs` (`Command::Product`).

## How it works
- `NAME.ecad_product` is JSON (`file.rs`): boards by relative path, links by `Board.J3`, a cable or none, own pins, and what
  was said to be fine (`Finding::key`). Unknown keys stay. Boards are never changed.
- `Member` is what counts of a board. The schematic decides the nets, as it is ahead while one works; the board gives the
  places of the pads, what a part is, and the amperes. Either alone is enough.
- **Nets that end on their own board count here**: `Roles` drops them, so `Member` takes nets from the pads themselves.
- `meet.rs`: which pins touch is decided by where the pads are, seen in a mirror, not by numbers. KiCad draws a socket with pin 2
  on the other side of pin 1 than a header, so header and socket fit, and two headers swap their rows. Parts with pins
  through the board may also be meant for its other side (`Fit::Behind`): only a note.
- `whole.rs` makes one net of all that is joined. `judge.rs` looks at the wires, then at these nets, grounds and cables.
- Findings say only what the files show. TX on TX counts as wrong only if pins that send meet; bare names alone are a doubt.
  `GPS_TX` on `GPS_TX` is right. SDI and SDO are left out, as they are named from either side.
- `wires::by_name` crosses the wires of a cable by names; it is the repair of most findings at cables.
- `suggest.rs`: sure only with four pins that agree, a signal among them, and no other plug near as good. The window joins
  sure pairs when a board was added, never when a file is opened.
- `suggest.rs` also tries a cable that crosses its wires, by names, where straight ones don't meet their like. Such a pair is only
  offered, never joined without a question.

## In 3D
Crate `ecad-together`, page `crates/app/src/in_case.rs`, words `together`, `step`, `gap` and `put` of the command.
- `Body` is a board with the shapes of its parts. **Making one waits for the shared threads, so never call it on one of them.**
- `plug.rs`: a plug opens at `Mouth`: where, which way, its pins in its own plane, how deep. `stand.rs` lays the pins of one onto the
  mirrored pins of the other, face to face. The distance is header base plus socket, or the taller of the two for small plugs that
  vanish in each other. `Link::gap_mm` says it exactly, and `Joint::is_guess` tells that a plug had no model.
- Boards in each other are a group and move as one. `Used::spot` holds one board, and its group comes along. All others are laid beside
  what they have a cable to. When the window moves one, it writes a spot for every group, or the others would be laid anew.
- `clash.rs` compares triangles of parts of different boards, not of plugs that sit in each other. The findings `beside`, `height` and
  `clash` join those of `judge` on the page.
- `ecad_render3d::Renderer` has members, each with its own board, parts and place. Its calls for one board are for member 0. The last
  one holds the cables. `set_loose`, `set_place` and the like begin the picture anew: call them only when something has changed.
- The picture lies under the interface as `Frame::inset`.
- With a case the same picture shows it as one more member, and the places come from `ecad-enclosure` instead: see [real-case](real-case.md).

## Cables that branch
- `bundle.rs`: a bundle is a tree of ways between plugs and knots (`A`, `B`). A cable is in it if both its plugs are leaves of it. **The
  ways are the truth**: `Product::settle` writes `length_mm` of the links by them, so checks, 3D and lists need to know nothing of bundles.
  It runs after every change and when a file is read, and drops what no cable needs any more.
- Cables that share a plug are always in one bundle; `settle` makes one where there is none. `join` throws out what was at a plug,
  `branch` leaves it.
- `Bundle::take` leads one cable after the other through the tree, the longest first: a new plug gets a tail that keeps the length exactly, and
  branches closer than 20 mm become one. A length changes only where both plugs are in the tree already.
- `branch.rs`: which pins a second cable takes. A pin that others use only where the nets are the same; one that led nowhere goes over.
- `cables.rs`: a `Harness` is what is made in one piece. Strands that share a pin become one wire to a splice at the knot where they part,
  thick enough for the sum. `judge` tells if the contact is too weak for all of them.
- `color.rs` has the letters of IEC 60757. Green with yellow is only for nets called PE or EARTH. The 3D picture has the same colours.
- `plan.rs` draws it with the paper of `ecad-drawing`. `Plan` is only where plugs and knots are, without sizes, so the window draws the same.
- Thickness: insulated wire is taken as copper times 1.12 plus 0.8 mm, a bundle as 1.2 times the root of the sum of squares. Both are usual
  values, not read in data sheets, and the drawing says so.

## For a workshop
`workshop::files` makes all of it, for the command `ecad harness`, `make`, and the window.
- `warm.rs`: how much a wire carries. IEWC's table for one wire in air of 30 °C, scaled by the root of the allowed rise, times the factors
  of NEC 2020 310.15(C)(1) for wires in a bundle, and never more than the old limit of about 10 A/mm². Only wires with current count as
  a crowd. Default 50 °C around and 70 °C in the copper (`warmth` in the file). NASA's curves could not be fetched, so nothing goes by them.
- A harness needs no boards: `loose.rs` makes one of plugs, wires and lengths, for `table.rs` and `wireviz.rs`. An `End` without a board is
  written as its plug alone. Where several wires go to one plug, the ways part shortly before it, and no length changes. A ring is
  possible in such files but not in a tree: its wires get a remark.
- `wireviz.rs` was written from the format's description (`docs/syntax.md`), as its program is GPL-3.0 only. None of its examples may be
  copied here. Twists have no word there, so they stand in `notes` as `twisted: 1+2`. Our names have dots, so we write another `template_separator`.
- `face.rs`: places of a plug from the pads, mirrored to what one sees from the wires. Without a footprint only the order is known, and the drawing says so.
- `lay.rs`: the longest way runs straight, or to and fro if it is longer than the board; branches go where there is room. `crossed`
  counts those that found none. Ways keep their length exactly, also in bends.
- `trial.rs`: first each contact from the first of its group, then each group against all later ones.
- `Product::take` puts read cables in the place of what was at the same plugs. Wires of one link have one size, so the thickest counts.
- Twisted wires are cut longer: one turn in 20 mm, by the helix. In a bought cable with a skin they are not.
- A braid goes to the first pin with ground at its end. If there is none, `judge` says it (`bare-shield`).

## A new board from a plug
Crate `ecad-mate`, word `begin`, and `new_board` on the page.
- `plug.rs` finds the counterpart in the libraries, those of the other project too. `page.rs` draws the schematic, `board.rs` lays the
  plugs. Everything is worked out before the first file is written.
- **Both boards have the same coordinates**, as if one looked through them from above, so plugs lie pad on pad and edge and holes are copied.
- All plugs look at one side of the other board, the one with most pins. A single row of pins that is drawn on the other side fits
  all the same, and is only told (`soldered-behind` in `stand.rs`). Real boards do that: RoyalBlue54L has J1 on the back and J2 on the front.
- Where the plugs lie nearer to the edge than a new project allows, the new one gets that smaller gap in its rules.
- Supplies have global names and one sign with a power flag each, so the electrical check has no errors. That each other net has one pin only
  is still said, until something is joined to it.

## Numbers that are not proven
`family.rs`: housings, contacts and wire ranges of JST PH, XH, SH, ZH, VH and Molex PicoBlade were read in the makers'
catalogues (2026-12-30), and 2 A for PH. The other amperes, all of GH, Micro-Fit, Mini-Fit and the board-to-board plugs are from
common knowledge and only find what is clearly too thin.

JST JWPF (sealed) was read in the maker's data sheet (2027-01-01). Seals are only known where somebody types them.

## How it is checked
`crates/product/tests/boards.rs` has one mistake each and some boards with none. The command and the window have a test
from two boards to the files, and to 3D.
`crates/mate/tests/begin.rs` begins boards at headers and at a cable, and nothing may be wrong between the two. A new board for J1 and J2 of
RoyalBlue54L has no error in either check.
`crates/together/tests/boards.rs` has headers, sockets and parts at known places; `cargo run --release -p ecad-render3d --example
together3d` draws a product without the window. `cargo run -p ecad-product --example plugs PROJECT...` shows what plugs are taken for.
Tried with KiCad's demos: the four-pin I2C plugs of RoyalBlue54L and CM5 Minima have another order, which is found.
No public product with several finished KiCad boards was at hand, so false alarms on real pairs are not counted yet.

Harnesses (2027-01-01): `crates/product/tests/harness.rs` reads ten made after public examples. Wires, nets and metres of each are
written in the test by hand. `HARNESS_TO=folder cargo test -p ecad-product --test harness all_files` writes all their files, to look at them.
- WireViz 0.4.1 reads our files of all ten and finds the same wires.
- Of the 22 files that come with WireViz we read 19. In the other three (ex08, ex11, ex12) no wire has a plug at both ends. **Open ends are not known yet**:
  name the end, as `F: {style: simple}`, and it is a plug of one place.
- The lines of 100 mm on the pages, measured in the printed PDF at 254 dpi: 100.1 mm on A4 and 100.2 mm on A3, with the pen. No printer was at hand.
- 6,000 damaged tables and WireViz files break nothing (`damaged_files_break_nothing`). Before, a shield at a splice that is none was a
  crash, and a branch of 190 m took forever: over 60 m there is no board in 1:1, and it is said.
- Nobody has built one of these harnesses yet.

## Next
Wires with an open end, bundles that branch in 3D (each cable still hangs by itself there), seals and blanks of more plugs, plugs in their real outline on the
board to lay cables on, the simulation of all boards at once.
