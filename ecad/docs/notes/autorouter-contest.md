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
