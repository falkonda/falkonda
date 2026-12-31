# Does learning make better boards?

Measured on 2026-12-31, before anything was trained: each choice of the router and the placement was made at random many times, and the best of these runs
is the most that somebody who knows better could gain there. In short: **the router has nothing to learn** at the places below, **the placement had**: its
estimate counted missing room too much and crossings too little. Two better numbers do that, a trained judge adds next to nothing.

## The router
- `src/hints.rs` holds what somebody knows about nets and places. It counts only while all nets look for room (`forget_hints`), so bad hints cost copper and never a rule.
  Nothing sets it but the example `chances`.
- `chances run LIST SITES SEEDS BOARDS` makes the choices, `table` adds up. The control is `luck`: layers dearer by up to 0.2 %, which nobody can know. A choice is only worth
  learning if its best run beats the best of as many runs with luck.
ROUTER

## The placement
- `layouts run LIST EFFORTS SEEDS BOARDS` (example of `ecad-arrange`) places a board many times within its edge and routes each layout. `table` and `judge` say what came out,
  `whole` makes boards as the program does it, for KiCad's check.
PLACEMENT

## Boards
- Public boards with a free licence, the list is in [autorouter-contest](autorouter-contest.md). They are not in this repository. Learned from every fourth of the 112 middle ones
  (0, 4, 8 and so on) and every sixth of the large ones. Tested on the others only.
