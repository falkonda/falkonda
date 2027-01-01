# Patterns: equal parts spread evenly

Crate `ecad-pattern` (sums alone, no board search), `arrange/src/pattern.rs` (new boards), `arrange/src/spreading.rs` (a board that is
there), `ecad pattern`, tool `Pattern` in the window (`app/src/pattern.rs`).

## How it works
- `groups` finds what belongs together: equal parts with the same words in the field `Pattern` (of the symbol or the footprint), else the
  LEDs of a board that looks like a lamp: at least 6 equal ones that are 35 % of its parts or more. `free` in the field switches that off.
- `strings.rs` follows each string from + to the next LED, so places are given in that order and each LED is turned along its string.
- `spots.rs` works the places out: rings (the counts too, if nobody says them), grid, staggered grid, row, along the edge, or `even`, where each
  part has the same share of a board of any shape. It tries sizes and starts and takes the one with the most equal way to the
  next and without crossings.
- Nothing is learned. The places are exact, come at once and can be explained, so training had nothing to gain here.
- `Even` says the shortest and longest way to the next and the crossings of strings; `Beam` sums up the light on a wall (cosine to a power
  that fits the angle of the LED, 120° if unknown) and says from which distance single lights can't be seen (less than 10 % darker between them).
- On a new board the parts of a pattern are placed first and fixed; the search places the rest around them. On a board that is
  there, `spread_anew` moves them at once and `make_way` finds new places for parts that are in the way.
- `F8` with new parts like those of a pattern opens the tool with all of them (`joins`), one Enter puts them there. `ecad update --write` names the command.
- Words: `ring`, `rings 12 6`, `grid 6 x 3`, `staggered grid`, `row`, `along the edge 4`, `even`, `free`, with `pitch`, `across`, `starts`,
  `turned`, `upright`. If the counts don't fit the number of parts, the kind stays and the counts are made for the real number.

## How professional LED boards look, and what we took from them
Eleven boards of Texas Instruments and others were looked at (2026-12-31). The first version looked weird beside them: 45° tracks between
rings, drivers in the corners, jagged copper. What they have in common, and we have now:
- **Each string has a part of the board of its own:** a sector over all rings of a round lamp, whole rows of a panel. `spots.rs` prefers rings that
  divide into equal sectors, even if the lights are a little less even then.
- **Copper is cut by few straight lines and true arcs**, and covers all of the front.
- **Plug and drivers stand together:** in the middle of a round lamp, in a lane beside the rows of a panel, where the strings end. Supply goes around
  the lights, never between them. What drives a string stands in the same place in each of them.
- Copper stays 0.8 mm from the edge and clear of the heads of screws (see aluminium-boards).

## Places and tracks of a lamp (crate `ecad-lamp`)
- `plan.rs`: places for all other parts. One string is looked at, the others are copies, turned or moved along with it. In rows a copy moves on if a
  screw or the plug is in its way, the nearest to the plug first. Strings that don't lie alike get their places one by one. The best places are tried with real ways, and
  the shortest ways with nothing open win. More than 40 other parts, or parts that hang on no string in a clear way: left to the usual search.
- `maze.rs`: ways along circles and spokes, or rows and columns (`grid.rs`), with a price for bends and for places between the lights. From light to
  light first. It works on one layer; a net without a way is left to the router.
- `lay.rs`: writes them as arcs and lines. Used by `ecad make`, `ecad route`, `ecad pattern --route` and the window's Autoroute, only if a board has no tracks yet.
- `bands.rs`: who owns which copper between rings and rows.
- `with_drivers` (`arrange/src/spreading.rs`): a pattern that is changed on a board that is there takes its drivers along. Plugs stay unless they are in the way,
  and locked parts always stay.

## Copper for the heat (`finish/src/spread.rs`)
- LEDs give their heat to their two pads. So the nets of the strings share the front, cut halfway between two lights, as `bands.rs` says. Around the drivers the
  tracks are made wide instead (0.9 or 0.6 mm to each side), which gives straight borders. What is left there is ground.
  The areas are called `Spreads heat` (`ecad_autoroute::HEAT_AREA`).
- They follow the tracks. `Lifted::off` takes them off before a router begins and `after_routes` makes them anew. Trap: with them there, the router
  leans on them, lays 187 mm instead of 380 mm of track, and five connections are open once they are made anew.

## Checked, 2027-01-01
One layer on aluminium, from the schematic to the factory files by `ecad make`, nothing moved by hand. Heat is calculated, in still air of 25 °C.

| Board | LEDs | From one to the next | Even wall from | LEDs | Drivers | Time |
| --- | --- | --- | --- | --- | --- | --- |
| Round, 60 mm | 21 in 3 strings | 10.07 to 11.93 mm | 10 mm | 87 °C | 121 °C | 10 s |
| Panel, 100 x 100 mm | 28 in 4 strings | 13.19 mm | 11 mm | 59 °C | 94 °C | 3 s |
| Strip, 200 x 12 mm | 21 in 3 strings | 8.57 mm | 8 mm | 89 °C | 123 °C | 2 s |

And only for places and copper: round with 12 in one string (50 mm), 4 x 3 (45 mm) and 5 x 6 (80 mm), panels of 5 x 6 (120 mm), 2 x 8 over two rows
each (80 x 60 mm) and 9 x 9 (100 mm), 2 to 20 s each. KiCad 11.0.0 rc1, areas filled anew: nothing open, nothing different from the
schematic, and no fault but `lib_footprint_mismatch` on all nine. Tests: `cli/tests/lights.rs`. No board was built or measured.

## Weak
- Strings of different lengths, two kinds of LEDs in one lamp, boards with a hole in the middle and boards with two layers were hardly tried.
- Many drivers in a small round lamp leave slim copper between them.
- The number of LEDs comes from the schematic. "12 become 16" needs 16 in the schematic; strings don't grow there by themselves yet.
- Buttons of a keyboard get a grid, not the shifted rows and wide keys of a real one.
