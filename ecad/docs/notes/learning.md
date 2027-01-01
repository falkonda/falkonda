# Does learning make better boards?

Measured on 2026-12-31, before anything was trained: each choice of the router and the placement was made at random many times, and the best of these runs
is the most that somebody who knows better could gain there. In short: **the router has nothing to learn** at the places below, **the placement had**: its
estimate counted missing room too much and crossings too little. Two better numbers do that, used in turns with the old ones; a trained judge adds next to nothing.

## The router
- As it found nothing, what made the choices is not in the program. It is in commit 8e25f121 (`crates/autoroute/src/hints.rs` and the example `chances`): hints for nets and places count only while all nets look for
  room, so bad ones cost copper and never a rule. `chances run LIST SITES SEEDS BOARDS` makes the choices, `table` adds up. The control is `luck`: layers dearer by up to 0.2 %, which nobody can know. A choice is only worth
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
  Searching and routing more is worth 3 to 5 %. Hence `MORE_ROUNDS`, where routing is quick (`QUICK`).
- **What the search goes by.** The judge gave missing room a weight below nothing, so the weights themselves were tried: 21 middle and 12 large boards, 4 and 3 seeds, everything placed and routed again each time.

  | A millimetre without room / vias for a crossing | Middle boards: cost | vias | track | Large boards: cost | vias | track |
  | --- | --- | --- | --- | --- | --- | --- |
  | 10 / 0.35 (before) | 1.000 | 306 | 31.3 m | 1.000 | 482 | 31.5 m |
  | 0 / 0 | 0.960 | 388 | 29.6 m | | | |
  | 1.5 / 0.6 | 0.949 | 318 | 29.6 m | | | |
  | 3 / 0.35 | 0.957 | 287 | 30.4 m | 0.966 | 497 | 30.3 m |
  | **3 / 0.8 (learned)** | 0.948 | 260 | 29.6 m | 0.974 | 445 | 30.4 m |
  | 5 / 0.8 | 0.965 | 275 | 30.2 m | | | |

  3 / 0.8 is taken for its vias. Weights of its own for each board, chosen by half of the runs and judged by the other half, are no better than one set for all (0.980 and 0.981 against the
  mean of all sets; large boards 0.988 and 0.985). So there is nothing for a network to say here.
- **On boards that nothing was learned from**, the same seeds with and without:
  | Boards | Runs | Cost of a layout | Cost of the best of three | Better on | Open | Vias | Track |
  | --- | --- | --- | --- | --- | --- | --- | --- |
  | 56 middle ones | 6 each | -3.7 % | -3.7 % | 43 of 54 | 17 (18) | 1,547 (1,660) | 117.3 m (121.5) |
  | 17 large ones | 3 each | -3.4 % | -3.7 % | 11 of 17 | 10 (13) | 1,895 (1,850) | 80.7 m (83.8) |

  In brackets as it was before. Two of the 56 have nothing that moves. Points went from 9.22 to 9.26 and from 9.21 to 9.25. The router needed a quarter fewer steps on the middle ones. On the large ones it needed 70 % more, all of it in one layout of one board (0609) that left 3 open.
- **Side by side.** The learned weights are better on most boards and worse on some, and nothing tells which beforehand. So the rounds take turns (`search_on` in `trial.rs`): learned weights, then the old ones
  (`Weights::ROOMY`) from the same start, then both again on boards that route quickly. Once the first round is complete, all that the program did before is among its tries, and the best after routing stays: by
  the program's own measure (`Trial::worth`) such a board can't get worse. On 2 middle and 2 large boards below there is 2 to 10 % more copper, as a switching net got shorter or the points rose.
  A board that stays incomplete had four rounds before too; it now has two of each, so chance decides there.
- **Whole boards**, as the command makes them (placed within their edge, routed, finished), one after the other on four processors, 1 January 2027. Nothing was learned from any of them;
  "copper" is track with 3 mm for each via, on boards that both finish:

  | | | No fault in KiCad 11 | Shorts, clearance | Vias | Track | Points | Time for all | Copper |
  | --- | --- | --- | --- | --- | --- | --- | --- | --- |
  | 54 middle ones, at most 40 s each | before | 48 | 15 | 476 | 18.78 m | 9.27 | 387 s | |
  | | in turns | 50 | 14 | 414 | 17.93 m | 9.33 | 864 s | -5.2 %, less on 36 of 45 |
  | 17 large ones, at most 300 s | before | 13 | 15 | 732 | 26.49 m | 9.28 | 583 s | |
  | | in turns | 15 | 12 | 713 | 25.56 m | 9.24 | 730 s | -3.9 %, less on 9 of 13 |
  | 20 of KiCad's demo and test boards, at most 300 s | before | 7 | 343 | 942 | 20.46 m | 9.45 | 365 s | |
  | | in turns | 9 | 341 | 843 | 19.69 m | 9.45 | 754 s | -4.9 %, less on 14 of 19, more on none |

  Unconnected in KiCad 11 are 3 connections before and 2 now, all on middle ones. So it takes 1.3 to 2.2 times as long; the window shows the first result as soon as before.
  The learned weights alone on the middle ones, one round: 50 without a fault, 440 vias, 18.19 m, -2.5 % copper, as long as before. Four rounds of them alone: 50, 422 vias, 17.90 m, -5.4 %. So turns cost next
  to nothing against those, and no board pays for the others.
  What is left on the first two kinds are parts without room within the edge, whose pads lie on others: 0193, 0219, 0286 and 0325 of the middle ones, 0449 and 0488 of the large ones. They had faults before too. On
  KiCad's boards nearly all shorts are on issue22475, the same number with both (152 in the file as KiCad ships it), and most other findings are about solder mask, print and libraries.
- **New boards without an edge**, 14 of the middle ones, at most 60 s each: there the rounds make the board smaller, and they take turns too. Before and in turns: no fault in KiCad 11 on 13 and 13, area 194.4 and 192.5 cm²
  (-1.1 % on average), copper -6.9 %, vias 140 and 147, time 308 and 268 s. What was before is not among the tries here: 5 boards are smaller (up to 11 %), 4 the same, 5 larger (up to 12 %, the smallest one of 3 cm²). By the
  program's measure, area and tracks together, it is 4.6 % better, worse on 4.

## Boards
- Public boards with a free licence, the list is in [autorouter-contest](autorouter-contest.md). They are not in this repository. Learned from every fourth of the 112 middle ones
  (0, 4, 8 and so on) and every sixth of the large ones. Tested on the others only.
