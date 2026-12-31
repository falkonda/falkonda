# The autorouter against others, on public boards

How well ours does beside other routers on the boards of PCBWorld ([paper](https://arxiv.org/abs/2607.05915), version 4;
[code](https://github.com/LGAI-Research/PCBWorld), `30e94e84`), a public test for routers that learn. NUMBERS

## Which boards, and why not all
- The boards come from [PCBench](https://github.com/PCBench/PCBench) (`dec3be75`), which took them from public projects. PCBWorld says that each one
  keeps the licence of its project. So the licence of PCBench (MIT) or of the code (BSD-3-Clause) does not settle it.
- We take a board only if its project names a licence that allows any use: in the data of PCBench, or in the project itself (looked up for all of the
  small ones and the 20 others that the paper names). Left out: no licence, or not for commercial use.
  Of the 99 small boards 55 stay, of 286 middle ones 112, of 292 large ones 107. [The list](autorouter-contest-boards.tsv) names each with its licence and place.
- No board of others lies in this repository. The trained routers of PCBWorld are not for commercial use: we don't take them, only their published numbers.
- So a share of our 55 can't be put beside the paper's share of 99 directly. Freerouting 2.1.0 is the bridge: it is in both.

## How it is done
- The authors' own steps make the boards (`tools/datagen/pcbench_prep`: `convert_v9.py`, `drc_fix_v9.py`, `make_guide.py`, then `make_dsn_orp_v3.py` of their
  engine), with KiCad 9.0.9 (they: 9.0.8). All 274 boards passed, as in the paper. Three of the large ones have no `.dsn`, KiCad can't write it.
- `contest` (example of `ecad-autoroute`) runs one router after the other: `ecad route BOARD --supply-areas no`, so tracks and vias only as the others make
  them, and Freerouting 2.1.0 (that of the paper, 10 passes as there) and 2.6.0 (the newest, up to 100 passes). Same cores, same time limit, times with the start of the program.
- KiCad 11 judges all alike: *clean* means nothing open and no fault of the kind "error", with the project's own rules. The boards as people laid them are all clean.
- Ours runs once, as it always gives the same. Freerouting does not, so it gets five tries, and the best one counts, as in the paper.
- Freerouting sends usage data unless told not to. The variables for that: `FREEROUTING__USAGE_AND_DIAGNOSTIC_DATA__DISABLE_ANALYTICS=true`, `FREEROUTING__PROFILE__ALLOW_TELEMETRY=false`.

## The judge for currents and signals (`ecad quality`)
A router can keep every rule and still lay a bad board, so all are measured with the same command, `ecad-quality`, also the boards as people laid them. Areas are filled anew first.

| What | Counts as a fault | The limit comes from |
| --- | --- | --- |
| Supply tracks | more than 20 °C warmer than the board with the current that `ecad-advice` works out | Usual tables, which say 10 to 20 °C |
| Volts lost on the way | more than 5 % | Our opinion |
| Way back of fast signals | more than 10 % thrown back at a gap or a change of planes, 5 % for clocks | Calculated (`noise.rs`) |
| Lengths | outside of what the rules of the board allow | Rules of the board |
| Capacitors | the loop from pin to capacitor and ground has more than 9 nH (5 nH if it switches), and at least 1.5 times what the nearest capacitor could have | Calculated |
| Weak signals beside clocks and switched tracks | more than 50 mV | Our opinion |
| Fast pairs | less than 60 % of the way side by side (up to 0.3 mm apart), from 5 mm of length on | Our opinion |

Only counted: vias in fast signals, how much of each group of lines (four or more between the same two parts) has another one within 0.6 mm, and the way from pins to
capacitors along the copper (`ecad-ways`).
- Our router plans supplies with the same estimate of currents as the judge, so there it has an advantage. The `.dsn` file that others get says nothing of currents or pairs.
- What a router left open has no track to be judged. So look at the open ones first.
- `ecad route` tells such faults by itself once all is joined, and so does the window.

## Boards with fast signals
22 boards, all with `Quality` at work and laid once by each: 19 of KiCad's own repository (CM5 Minima, StickHub, RoyalBlue54L-Feather, One Air Max, video, kit-dev-coldfire and the like), CutiePi V2.3 (modified BSD), BeagleBone Black
(CC BY-SA 3.0) and BeagleBone AI (CC BY 4.0), the last two imported from Allegro. Freerouting 2.6.0 had 10 minutes and one core for each and used them up on the large ones; ours took 1 to 12 minutes on two cores.
On a 23rd, the Jetson Thor baseboard of Antmicro, Freerouting had nothing to show after 11 minutes. One of the 22 is complete with Freerouting, 21 with ours.

| | Engineers | Ours | Freerouting |
| --- | --- | --- | --- |
| Open, of 7,606 | 130 | 6 | 1,355 |
| Supplies too warm, of 28 to 31 | 0 | 0 | 7 |
| Supplies that lose more than 5 % | 0 | 0 | 2 |
| Lengths wrong, of 238 | 11 | 3 | 30 (of the 113 that it joined) |
| Loops through capacitors spoiled by tracks, of 211 | 4 | 3 | 6 |
| Groups side by side | 63 % | 66 % | 31 % |
| Pairs side by side | 88 % | **85 %** | 9 % |
| Fast pairs apart | 11 | **16** | 42 |
| Fast signals with a bad way back, of 537 | 28 | **35** | 23 (of 278) |
| Vias in fast signals | 899 | **1,196** | 301 (of 278 signals) |
| Vias without those of the ground | 7,378 | 5,548 | 2,914 |
| Weak signals disturbed | 1 | 0 | 0 |

- Bold is where ours is worse than the engineers. Nearly all of it comes from the two BeagleBones: 285 beside 218 vias in fast signals on the Black, 660 beside 382 on the AI, whose memory chips we join on more layers. Without the two, ours has 251 beside 299.
- The engineers' open ones: 110 on issue24951, a board sent in half finished with a report of a fault, 15 on BeagleBone AI (partly from the import), and 5 more.
- Our open ones are all on issue21482, whose rules ask for 20 and 40 mm along the surface, more than its own pads have. Freerouting joins four of them all the same: KiCad tells only one place for two nets, and that one is told already because of the pads.
- One board, one run: a difference of a few signals says nothing.
