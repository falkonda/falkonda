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

## Copper for the heat (`finish/src/spread.rs`)
- LEDs give their heat to their two pads. So the nets of the strings share the front: each spot belongs to the net whose pad or track
  is nearest. The areas are called `Spreads heat` (`ecad_autoroute::HEAT_AREA`).
- They follow the tracks. `Lifted::off` takes them off before a router begins and `after_routes` makes them anew. Trap: with them there, the router
  leans on them, lays 187 mm instead of 380 mm of track, and five connections are open once they are made anew.

## Checked, 2026-12-31
| Board, one layer on aluminium | LEDs | From one to the next | KiCad 11 |
| --- | --- | --- | --- |
| Round, 60 mm, three drivers | 18 in 3 strings, rings 12 and 6 | 12.25 to 12.68 mm | no fault but missing libraries |
| Strip | 18 in 3 strings, one row | 10.18 mm | the same |
| Square panel | 16 in 4 strings, grid | 25.00 mm | the same |

From schematic to factory files, no LED moved by hand, no string crosses another. The wall is even from 10, 9 and 21 mm on.

## Weak
- The number of LEDs comes from the schematic. "12 become 16" needs 16 in the schematic; strings don't grow there by themselves yet.
- Buttons of a keyboard get a grid, not the shifted rows and wide keys of a real one.
