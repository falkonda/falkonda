# Does learning make better boards?

Measured on 2026-12-31, before anything was trained: each choice of the router and the placement was made at random many times, and the best of these runs
is the most that somebody who knows better could gain there. In short: **the router has nothing to learn** at the places below, **the placement had**: its
estimate counted missing room too much and crossings too little. Two better numbers do that, a trained judge adds next to nothing.

## The router
- `src/hints.rs` holds what somebody knows about nets and places. It counts only while all nets look for room (`forget_hints`), so bad hints cost copper and never a rule.
  Nothing sets it but the example `chances`.
- `chances run LIST SITES SEEDS BOARDS` makes the choices, `table` adds up. The control is `luck`: layers dearer by up to 0.2 %, which nobody can know. A choice is only worth
  learning if its best run beats the best of as many runs with luck.
- 28 of the middle boards, 12 runs each, one core, against the router as it is (0 open, 100 vias, 10.3 m of track). Copper is track times the price of its layer and 12 mm for each via.

  | Choice | Best of 12: copper | vias | track | Mean: copper | steps |
  | --- | --- | --- | --- | --- | --- |
  | luck (control) | -2.4 % | 89 | -1.4 % | +0.2 % | +7 % |
  | which net first (`turn`) | -2.2 % | 96 | -2.0 % | +0.2 % | +8 % |
  | which one gives way (`yields`) | -1.8 % | 94 | -1.3 % | +1.3 % | -5 % |
  | what a via costs each net (`via`) | -1.8 % | 93 | -1.1 % | +0.8 % | +2 % |
  | what a via costs all nets (`price`) | -1.6 % | 95 | -1.3 % | +0.5 % | +4 % |
  | which layer for a net (`layer`) | -2.3 % | 92 | -1.6 % | +1.0 % | +21 % |
  | places left to others (`places`) | -3.0 % | 80 | -1.0 % | +1.0 % | +77 % |
  | all at once | -2.6 % | 84 | -1.0 % | +2.8 % | +94 % |

  So no choice beats luck by more than 0.6 %. For which net room is made first (`rescue`) never matters, as nothing is left open there.
CLIMB

## The placement
- `layouts run LIST EFFORTS SEEDS BOARDS` (example of `ecad-arrange`) places a board many times within its edge and routes each layout. `table` and `judge` say what came out,
  `whole` makes boards as the program does it, for KiCad's check.
PLACEMENT

## Boards
- Public boards with a free licence, the list is in [autorouter-contest](autorouter-contest.md). They are not in this repository. Learned from every fourth of the 112 middle ones
  (0, 4, 8 and so on) and every sixth of the large ones. Tested on the others only.
