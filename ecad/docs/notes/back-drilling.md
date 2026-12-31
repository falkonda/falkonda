# Holes drilled back

Crate `ecad-backdrill`, command `ecad backdrill`, page "Holes drilled back" (`crates/app/src/backdrill.rs`).

## How it goes
`plan` looks at plated through vias of fast signals (or of named nets), in this order:
1. Which layers something is joined on. What lies beyond the first and the last one is an end that nothing needs.
2. Whether it is too long: 0.3 inches at 1 Gbit/s, half of that at twice the speed (Bogatin). The speeds are those of `Traffic`. A board
   does not tell how fast a serial line runs, so a person can set it for each kind.
3. How far the drill may go: to the next layer that is at least `spare` away from the one that stays.
4. Whether the wider drill has room on all layers it goes through. Poured areas make room by themselves, tracks, pads and vias don't.
5. Both lines of a pair are drilled at the same place, or neither is.
6. Whether the signal gets better by it: the eye is worked out with and without the ends (`Eyes::alone`, without neighbours, which is much
   quicker). Less than 3 % of the full height is not worth it. `--all` leaves this out.

- `put` writes `backdrill` from the back and `tertiary_drill` from the front, as KiCad 10 does, and raises older files to
  version 20260206. A plan is always made as if no hole were drilled yet, and replaces what was there.
- Rules, fills, checks, Gerber, drill files, IPC-2581 and ODB++ knew such holes before.
- `ecad eye` leaves out what was drilled away (`Advisor::wiring`).

## Traps
- One line of a pair drilled without the other makes the signal **worse** (430 to 417 mV on jetson's DisplayPort at 10 Gbit/s). That is
  why step 5 is there.
- `Outlines::has_copper` is only for pads and vias; for tracks it says no.
- `Edit::raise` takes the fill of areas away in files that don't say `filled_areas_thickness no`. Without planes the eye is
  meaningless until they are poured again.

## Checked (2026-12-31)
| Board | At 5 Gbit/s | At 25 Gbit/s |
| --- | --- | --- |
| jetson-agx-thor-baseboard | nothing to drill | 58 holes; 119 have no room, 19 because of their pair, 20 would gain nothing |
| vme-wren | nothing to drill | 6 holes; 17 have no room, 3 because of their pair, 2 would gain nothing |

- Most real boards need none: at the usual speeds not one of the three demo boards with fast signals does.
- KiCad 11 finds nothing new on both boards drilled for 25 Gbit/s (vme-wren has fewer thin necks, as its areas were poured again).
  Its own seven drill files have the same holes as ours.
- The eye of the drilled boards (`cargo run -p ecad-backdrill --example gain BOARD GBIT`), each way of each signal counted by itself:
  jetson at 16 Gbit/s: 5 of 5 better, by 24 to 50 mV. At 25 Gbit/s: 36 of 38 better, 1 worse, 13 mV in the middle, 141 mV at most.
  vme-wren at 16 and 25 Gbit/s: 3 of 3 better, by 3 to 34 mV, which does not open them.
- Many of these eyes stay shut with it, as these boards were not made for 25 Gbit/s. No drilled hole was measured.
- Time in a build for development: jetson 48 s at 25 Gbit/s, vme-wren 15 s.

## Where the numbers are from
Read on 2026-12-31. Board houses differ, so all can be changed.
- signalintegrityjournal.com, article 2962 (Bogatin): the longest end that does no harm.
- protoexpress.com, back drilling: drill 8 to 10 mil wider than the hole, copper 10 mil away, 10 mil of the end may stay.
- jlcpcb.com, back drilled vias: 0.1 to 0.25 mm wider, less than 0.15 mm stays, the depth is right within 0.1 mm, 5 to 10 % dearer.
- Our own choice: 0.2 mm wider, 0.2 mm to copper (more if the board's own rule for holes asks for it), 0.15 mm left before the layer that stays.

## Not done
- Pads of plugs that are pressed in or soldered through the board are left out: they need a part of the hole for the pin.
- Nothing is moved to make room. The router does not know yet that a via will be drilled back.
- Blind vias as the other way to the same end are not compared by price.
- Speeds that were set are not kept with the project.
