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

## The placement
- `layouts run LIST EFFORTS SEEDS BOARDS` (example of `ecad-arrange`) places a board many times within its edge and routes each layout. `table` and `judge` say what came out,
  `whole` makes boards as the program does it, for KiCad's check.
- **What the best of many layouts would bring.** 27 middle boards, 24 layouts each, all routed, cost as the program compares layouts (`Trial::worth`: track, 3 mm for a via, what fast signals and helpers
  at their pins count more, points), against the mean layout. The program took the best of three, 0.954.

  | Layouts searched | 3 of them routed: chosen by the estimate / by a judge | 6 routed | 12 routed | 24 routed |
  | --- | --- | --- | --- | --- |
  | 3 | 0.954 | | | |
  | 6 | 0.946 / 0.944 | 0.938 | | |
  | 12 | 0.937 / 0.934 | 0.928 / 0.926 | 0.924 | |
  | 24 | 0.928 / 0.922 | 0.916 / 0.915 | 0.911 / 0.910 | 0.908 |

  The judge is a sum of the six numbers of the estimate, learned by least squares from all other boards. It tells the order of layouts better (0.62 instead of 0.49, Spearman), but that is worth 0.6 % at most.
  Searching and routing more is worth 3 to 5 %. Hence `MORE_ROUNDS`.
- **What the search goes by.** The judge gave missing room a weight below nothing, so the weights themselves were tried: 21 middle and 12 large boards, 4 and 3 seeds, everything placed and routed again each time.

  | A millimetre without room / vias for a crossing | Middle boards: cost | vias | track | Large boards: cost | vias | track |
  | --- | --- | --- | --- | --- | --- | --- |
  | 10 / 0.35 (before) | 1.000 | 306 | 31.3 m | 1.000 | 482 | 31.5 m |
  | 0 / 0 | 0.960 | 388 | 29.6 m | | | |
  | 1.5 / 0.6 | 0.949 | 318 | 29.6 m | | | |
  | 3 / 0.35 | 0.957 | 287 | 30.4 m | 0.966 | 497 | 30.3 m |
  | **3 / 0.8 (now)** | 0.948 | 260 | 29.6 m | 0.974 | 445 | 30.4 m |
  | 5 / 0.8 | 0.965 | 275 | 30.2 m | | | |

  3 / 0.8 is taken for its vias. Weights of its own for each board, chosen by half of the runs and judged by the other half, are no better than one set for all (0.980 and 0.981 against the
  mean of all sets; large boards 0.988 and 0.985). So there is nothing for a network to say here.
- **On boards that nothing was learned from**, the same seeds with and without:
  | Boards | Runs | Cost of a layout | Cost of the best of three | Better on | Open | Vias | Track |
  | --- | --- | --- | --- | --- | --- | --- | --- |
  | 56 middle ones | 6 each | -3.7 % | -3.7 % | 43 of 54 | 17 (18) | 1,547 (1,660) | 117.3 m (121.5) |
  | 17 large ones | 3 each | -3.4 % | -3.7 % | 11 of 17 | 10 (13) | 1,895 (1,850) | 80.7 m (83.8) |

  In brackets as it was before. Two of the 56 have nothing that moves. Points went from 9.22 to 9.26 and from 9.21 to 9.25. The router needed a quarter fewer steps on the middle ones. On the large ones it needed 70 % more, all of it in one layout of one board (0609) that left 3 open.
- **Whole boards**, as the command makes them (placed within their edge, routed, finished), 54 of the 56, at most 40 s for the search, four boards at once on four busy processors:

  | | No fault in KiCad 11 | Unconnected there | Vias | Track | Points | Time for all | Copper, 45 whole ones |
  | --- | --- | --- | --- | --- | --- | --- | --- |
  | before | 48 of 54 | 3 | 472 | 18.80 m | 9.26 | 311 s | 0 |
  | learned weights | 50 | 2 | 440 | 18.19 m | 9.28 | 321 s | -2.5 % |
  | and up to 3 more rounds (`MORE_ROUNDS`) | 50 | 2 | 422 | 17.90 m | 9.31 | 863 s | -5.4 % |

  What is left are 0193, 0219, 0286 and 0325, each time the same: parts without room within the edge, whose pads lie on others (shorts and clearance: 15 findings before, 18 now),
  and one connection each on 0219 and 0286. The more rounds end by themselves on boards that take long to route (`QUICK`).

## Boards
- Public boards with a free licence, the list is in [autorouter-contest](autorouter-contest.md). They are not in this repository. Learned from every fourth of the 112 middle ones
  (0, 4, 8 and so on) and every sixth of the large ones. Tested on the others only.
