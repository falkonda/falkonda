# Panels

Several boards on one sheet, copies of one or different ones. Crate `ecad-panel`, command `ecad panel`, page "Several boards on one sheet"
(`crates/app/src/many.rs`), files through `ecad_finish::panel_files`.

- The sheet is a board of its own (`NAME-panel.kicad_pcb`), so Gerbers, drill files, lists, IPC-2581, ODB++ and drawings come from the same code as for a single board. The first copy stays where the board is.
- Each copy has its own nets (`2-GND`) and part names (`2-R7`), because the electrical test, IPC-2581 and the list of places need them apart. The print stays `R7`: the reference is hidden, and a plain text stands in its place. Patterns of net classes are written once for each copy (`settings`).
- The first of these that fits is taken: as many boards as fit on 100 mm (at most 50), or else the smallest sheet up to 250 mm that holds two. More only if a person says so.
- Grooves are chosen only for plain rectangles with nothing over the edge, copper at least 0.4 mm from it, and at least 0.6 mm thick, on sheets of 70 to 475 mm.
- Bridges are 5 mm wide with five holes of 0.6 mm, about every 55 mm. They keep 1 mm from parts. The holes reach 0.3 mm into the board if copper allows it, and otherwise lie further out, which leaves more to file.
- Grooves lie on `Cmts.User` in a group named `V-CUT`, as a line inside the outline would make it unusable. `for_the_mill` moves them to `Edge.Cuts` for the Gerber files only, where JLCPCB wants them.

## Different boards
- `mixed` in `ecad-panel`; a single board without a number of its own still goes the old way in rows (`panel`). What is on a sheet is kept in `NAME.ecad_panel` (`List`), which window and command both read. The command takes it only if it gets no options.
- Packing (`pack.rs`): each board is a box with half of the gap around it. They are laid one after the other as low as they go, in four orders, in up to a few hundred widths of the sheet, free or all one way. The smallest sheet wins; up to 100 mm all sizes count the same.
- Bridges: the mill goes 2 mm around each board, and all that is wider than 3 mm stays as a web. A board hangs on the web, or on its neighbour if that is nearer. If a board finds no two places, everything is packed again with a web around each board (`is_loose`).
- Grooves only if a packing is found in which no line from edge to edge goes through a board.
- The sheet takes layers and settings from the board with the most copper layers. All classes get the name of their board (`sensor Wide`), its default class holds for `3-*`, and of the smallest sizes allowed the smaller one counts. The sheet's own default class is the one with the smallest clearance, as pads and holes without a net go by it.
- A turned board is turned by a quarter to the left around the zero of its file, before it is moved.

## Where the numbers are from
Read on 2026-12-28, and about different designs on 2026-12-31.
- jlcpcb.com/help/article/different-design-in-your-pcb-files: boards that differ and can be separated by grooves, milling or holes count as several designs and cost more; all in one outline without any cut count as one.
- jlcpcb.com/help/article/pcb-panelization: 70 to 475 mm with grooves, grooves from edge to edge, extra cost under 15 mm, not with the economic assembly.
- jlcpcb.com/blog/v-cut-panelization-standards: 0.4 mm to copper, 0.6 mm thick, marks 3.85 mm from the edge, "V-CUT" on the layer of the outline.
- jlcpcb.com/blog/mouse-bite-panelization-guide: holes of 0.6 mm, 5 to 8 of them, 0.35 to 0.4 mm between them, a set every 50 to 60 mm, gaps of 1.6 or 2 mm.
- jlcpcb.com/help/article/how-do-i-order-a-panel: strips of 5 mm. jlcpcb.com/help/article/PCB-Assembly-FAQs: 250 mm for assembly.
- pcbway.com/pcb_prototype/Panel_Requirements_for_Assembly.html: three marks of 1 mm, four holes. The size of the holes (2 mm) is our own choice; no page says it in words.

## Checked
KiCad 11.0.0-rc1 opens the panels and its check finds nothing on them that it doesn't find on the single board: 30 and 4
times the course board (grooves and bridges), and three times a board with many flaws of its own. Our own check finds nothing new on the panels of the course boards. Looked at in the window on five boards, among them one
with a plug over its edge and one with copper up to its edge.

Different boards, three to four KiCad examples on each of four sheets, two of them with boards of 2 and 8 layers and of different file versions, most turned: KiCad 11
finds 0 shorts, and as many places with too little clearance as on the single boards together (0, 0, 13 and 26). New are only marks and holes without a room of their own
(20 to 26, KiCad's `missing_courtyard`) and up to 5 printed names at an edge. Before that it found 48 and 197 shorts: KiCad takes the angle of a pad from the `at` of its footprint,
which has to stand before the pads, and areas of newer files need `filled_areas_thickness no` in an older one (`Edit::paste`).

## Not done
- No factory has seen one.
- Boards turned by half a turn or put into each other's notches, grooves and bridges mixed, boards moved on the sheet by hand.
- Rules of one's own (`.kicad_dru`) are not taken along to the sheet, also not for copies of one board.
- IPC-2581, ODB++ and the drawing don't name the grooves. The edge of a round board becomes short lines, at most 0.002 mm off.
- Whether a factory wants the lists of the whole sheet or of one board is not said on their pages; ours are for the sheet.
