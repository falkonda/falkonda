# Copper spread evenly

Crate `ecad-balance`, command `ecad balance`, page "Copper spread evenly" (`crates/app/src/balance.rs`).

- `raster.rs` draws each layer as black and white points of 0.1 mm (coarser above 25 million points). Shares and distances
  take milliseconds in it.
- `lib.rs` (`look`): the share of each layer, and for each square millimetre the share of the 11 mm around it. A layer needs
  more if it has less than 30 %, 20 points less than the one opposite the middle, or 15 % of the board with hardly any.
- `room.rs`: what stays free. Fast lines, pairs, radio and crystals three times their width and at least 0.5 mm, on their layer and the
  ones above and below. Antennas and coils 10 mm, camera marks 2 mm, areas where copper is forbidden, holes without copper, and
  isolated circuits by their creepage.
- `dots.rs`: which places get dots, how far apart (as far as the goal allows, squares if round ones are not enough), and how
  they are written:
  - File of KiCad 11 (version 20260616 and later): copper areas of its own kind (`mode thieving`), named "Even copper", below all
    other areas in priority. If one of the others has priority 0, all others are raised by one. They need pouring.
  - Older files: one footprint `EvenCopper` for each layer with drawn dots, only on the board.
- Doing it again replaces the earlier dots. A plan is always made for the board without them.

## Traps
- A via or pad whose copper is taken off on an inner layer still has a hole there. The router may also give the copper back
  when a track comes. So dots keep away from its whole ring (`Pictures::taken`).
- A dot in a free tile reaches into the next one, so also single dots keep away from what must stay free.
- `track::save` pours only boards that had poured areas. On a board without any, the new areas would stay empty.

## Checked with KiCad 11 (2026-12-31)
Six of KiCad's own demo boards, as drawn dots. No new short, nothing too close, nothing open on any of them. Share of the layers that got some:

| Board | Before and after, % |
| --- | --- |
| complex_hierarchy | front 8 to 34 |
| pic_programmer | front 9 to 36 |
| interf_u | front 17 to 33 |
| video | front 18 to 26, back 23 to 28 |
| vme-wren | outer 22 to 31 and 15 to 27, inner 9 to 23, 10 to 24, 16 to 28, 29 to 41 |
| jetson-agx-thor-baseboard | inner 27 to 32 and 12 to 19, back 23 to 28 |

- The goal is 40 %. Crowded boards don't reach it: there is no room between the tracks, and room for a dot of 1 mm is rare.
- As areas, on the same boards saved by KiCad 11 (without pic_programmer): no new finding either, and up to seven points more, as KiCad's
  areas also keep dots that are cut at their edge. Poured again by KiCad itself: the same on video, complex_hierarchy and
  interf_u, one point less on jetson, three to five less on vme-wren. Why was not looked for.
- The shares of the outer layers of four boards, with and without dots, differ by one point at most from KiCad's own board statistics.
- Time in a build for development: 0.1 s to 7 s (vme-wren).

## Where the numbers are from
Read on 2026-12-31. Board houses differ, so all can be changed.
- jlcpcb.com, "copper thieving" and "copper balancing": 40 to 60 % is best, less than 30 % needs dots, more than 70 % should
  be less. Dots of 20 to 40 mil, 0.5 mm from fast lines or three times their width, opposite layers within 15 to 20 %. Thickness differs by 20 to 30 %
  without dots and by less than 10 % with them.
- eurocircuits.com: a plating index below 0.4 is a problem, opposite layers alike, bending of 0.75 % at most with parts on the surface.
- protoexpress.com: squares outside, round ones inside, 100 mil from tooling holes and camera marks.
- Our own choice: the 11 mm that count as surroundings, when a layer is called bare, dots of 1 mm, 10 mm around antennas.

## Not done
- How thick the copper gets and how far a board bends is not calculated.
- Layers with too much copper are only named. A hatched area would help there.
- The rim of a panel gets no dots of its own.
- What was chosen is not kept with the project.
