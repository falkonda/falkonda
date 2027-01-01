# Router

## State
- Done: single tracks and vias. Marks obstacles, walks around, shoves, tidies, drags sides, corners, arcs and vias; snapping; result as one board edit. Differential pairs, with vias.
- Several tracks are laid side by side, from pads, vias or loose ends to pads, with rows of vias (`place_bus.rs`).
- Both lines of a pair, or several tracks and vias, are dragged together (`bundle.rs`).
- In the window: single tracks (W; V via, F bend, Shift W width, M or mouse drags) and pairs (B one line or both, Alt W only pairs), with the width that `ecad-advice` finds and its tips. Dragging one of several selected tracks drags all of them, and one line of a pair brings the other (B: only one).
- Several at once in the window: G takes all beside it that go to the same part, Shift click adds or leaves out one, and W with several pads selected lays exactly those. As a command: `--together` or `--with U1.4,U1.5`.
- As a command: `ecad track BOARD J1.1 U2.5` (`crates/cli/src/track.rs`), with points and vias on the way, and `ecad drag BOARD 120.5,80 by 0,2 --with 122,80` (`drag.rs`).
- Parts that move take their tracks along, and others make way: in the window (M, R, F; T leaves the tracks) and as `ecad move BOARD U1 to 120.5,80`, see below.
- Tracks and pairs that are wider than a pad get narrower there (`neck.rs`).
- Length tuning has its own note: [length-tuning](length-tuning.md).
- All pads of a chip can be led out at once: in the window (X, or the button at a chosen chip) and as `ecad fanout BOARD U1`, see below.
- Tracks along a line that is drawn roughly: in the window (Q) and as `ecad along BOARD U1 20,8 40,8 J1`, see below.
- Round corners everywhere, also when tracks are pushed: in the window ("Corners" in the panel) and as `ecad curve BOARD` or `--curved`, see below.
- Next: vias to one layer only where pads are led out, and more speed for chips of 60 pads and more on full boards (what stays open is in the numbers below).
- Most votes in KiCad's tracker: thick tracks that enter pads smartly (#8027, done), several tracks side by side (#2186, done), dragging pairs (#2005, done), pushing while parts are placed or dragged (#5291, #4214, done), dragging several tracks (#15766, done), BGA fanout (#9568, done).
- Not done: filling areas again after a track in the window; new teardrops after a drag; tracks that get narrower in the middle, such as between two pins; vias that are pushed out of the area of their net; tuning the length of a pair's line again after a drag.

## Pairs
- The two lines are led as one wide line, by a search on a fine grid (`maze.rs`), then split (`wide.rs`). Shapes at the start and the end are "gates" (`gates.rs`). KiCad's way (`pair_tidy.rs`, `mate.rs`) is only used with `Settings::like_kicad`.
- Near narrow pads there can be too little room to come together. Then each line goes there for itself (`Wide::singly`).
- In the window both lines are laid if the nets are partners in `ecad-intent` and the other half is within 5 mm. So `BAT+` and `BAT-` are no pair by themselves, but `DP` and `DM` are (`lane.rs`: `Lines`).

## Several side by side
- `Router::alike` (`alike.rs`) finds the group: pads of the same size on the same part, no more than 3.3 pitches from one to the next, whose nets lead to the same other part. Nets on more than 4 parts are supplies and don't count.
- `BusPlacer` (`place_bus.rs`) tries, for each place of the pointer:
  1. The *ribbon*: all lines as one wide line on the grid of `maze.rs`, then split into lanes. `fan.rs` works out the ways from the ends into the lanes. Each fan has a second start a quarter of the width further on (`Exit::can_turn`), as lines on the inside of a turn turn earlier.
  2. To pads: each line straight or with one corner, if that is shorter (`straight`).
  3. `together.rs`: each line searches for itself, and places that two want get more expensive with each round (PathFinder). For ends in no order, such as connectors with several rows, and for targets that the ribbon does not fit to. It stops after 400 ms, and the result is kept until the next click.
  4. Close to the pads, where there is no room to come together: all straight on up to the pointer (`comb`).
- Vias stand in a row in one of four directions, in rings around the pointer.
- Lines keep their order, so on one layer rows in the wrong order don't arrive. Then the lines are not laid, and the foot of the window says so.
- Trap: tracks that are pushed aside must see the pads of the group. KiCad skips all of its nets in the shove, also for the others, and so pushes them onto pads of a pair (`Shove::skipped`).
- Trap: `Nm` is an `i32`. A length times 141422 is too much for it, without a word in a release build.
- Checked with `crates/route/tests/groups.rs`, which takes groups off 12 demo boards of KiCad and lays them again (its header names the settings): on boards with nothing else on them 38 of 49 groups arrive, between all other tracks 28 to 30 of 48 (the time limit makes the difference). With a row of vias exactly halfway 28 of 49 and 19 of 48. What is left: 14 to 37 lines at once, BGAs, and ends in the wrong order.
- Half of the moves take 1 to 17 ms, by the board, 9 in 10 under 134 ms, the slowest 2 s (37 lines).
- KiCad 11 checked 82 of these boards before and after: nothing new is too close or touches.

## Necks
- A neck is the narrow part from a pad to the nearest place where the track has room with its full width. It is as wide as the pad, or narrower if that does not fit, down to what the rules allow. A track with necks is up to three ordinary lines that move, click and undo as one (`Necked` wraps the placer of a track or pair and is one itself).
- There are necks where the track is wider than the shorter side of its own SMD pad, or has no room at the pad. Not at pads with holes that have room, not with `Settings::like_kicad`, and not where rules may be broken.
- The necks of a place are found once per click: straight ones exactly, others on a fine grid (`Maze::exits`). First those that need no pushing. The best one for where the mouse is gets used, and it changes only for one that is clearly better.
- The lines of a pair keep the distance of their middles in a neck, so only the gap grows. A neck at the start and one at the end must have the lines the same way round (`Neck::suits`).
- The placer can be copied, and nodes of the world are numbered upwards. So a copy together with `World::kill_since` brings back an earlier state. That is how necks are tried.
- In the window: "At pads smaller than the track" in the panel. As a command: `--one-width` turns them off.

## All the way by itself
- A track takes one corner on its way to the pointer, as in KiCad. `Router::lead_to` (`lead.rs`) finds the other ones: it searches a way on a fine grid and lays the track along its corners, around what is fixed and pushing the rest. `ecad track` uses it, and a click on a pad in the window.
- Tracks between two pads on one layer were taken off 13 demo boards of KiCad and laid again (`crates/route/tests/again.rs`): 926 of 1016 without this, 1001 with it, at most 30 ms each on average, the slowest 1.4 s. What is left is mostly between the balls of BGAs, where the way is hardly wider than the track.
- The same for 277 tracks of 9 boards, but wider than they were drawn (`ROUTE_WIDER=4`). Twice as wide, 230 fit with necks and 217 without; four times as wide, 148 and 71, in 64 ms on average, the slowest 0.7 s. The design checks (`ROUTE_CHECK=1`) found nothing too close or too narrow in any of them.
- With necks one search looks at all of them at both ends (`Necked::lead_between`), so it also chooses the best two.

## Dragging together
- KiCad's `MULTI_DRAGGER` was not taken, as it only drags straight lines side by side. `Bundle` (`bundle.rs`) tries three things for each place of the pointer, and takes the first that fits:
  1. All move by the same distance (`slide.rs`). It weighs many ways to join what moved to what stays, and keeps the lines beside each other also in the parts that lead there. Lines that leave a row of pads turn one after another.
  2. The *ribbon* (`ribbon.rs`): lines that run side by side are led as one wide line around things, and then split. So a pair bends around a pad as one. Things of a line's own net may touch only that line.
  3. If there is no ribbon, each line goes around things by itself, and around those before it.
- In shove mode the lines then go to `Shove` as heads that can't change. Vias at their fixed ends are locked. Otherwise the shove moved those vias off the lines.
- If nothing fits, it goes as near as possible: five halvings, and later moves of the pointer behind the same wall don't look again. A move takes about 80 ms at most (`PATIENCE`).
- A way only counts if what the pointer holds came nearer to the pointer (`follows`). Without that, walking around gave the old line back as the shortest way, and the numbers looked much better than they were. So measure the distance from the pointer, not what `go_to` returns.
- *Pins*: where a line passes over a pad, via or track of its net without ending there, it stays connected. From there on it can't change (`Held::pin`).
- Things that were too close before a drag may stay so, but not touch (`too_close`).
- Tracks with arcs are dragged by their corners, and rounded again after that (`bent.rs`). An arc that turns by a lot is stiff; what is on one can't be dragged together with others, and the window then moves it without the router.
- A pushed via does not leave the pad that it sits in. KiCad pushes it out if it is not in the middle of the pad.
- `crates/route/tests/drags.rs` drags random tracks of whole boards and checks the result; its header names the settings.

## Parts that move
- `Router::start_carry` takes hold of parts, `carry_to` puts them somewhere (moved, turned, on the other side), always seen from where they were at the start. So the way of the pointer does not matter, and back at the start all is as it was. `Carry` (`carry.rs`) does this:
  1. What moves is put down locked: pads, vias in and near them that nothing else needs, tracks between two moved pads.
  2. Tracks in the way are pushed aside. What can't be pushed is taken up and led anew (`mend.rs`).
  3. Tracks that end side by side at the part, three or more of one width on one layer, are laid all at once (`lead_together`, `herd.rs`): each keeps as much of its old way as it likes, and places that two want get dearer each round. So a bus stays a bus. Whoever finds no way there goes on with 4.
  4. The other tracks of the part (`Strand`) are laid, the shortest first: by bending the old one, by pushing others, or by a search with vias that may take up others, which are then led anew too. If pushing makes others longer by more than `DETOUR`, the search is tried as well and the shorter outcome wins.
  5. Each net is compared with the start, and what is not joined any more is joined (`join_lost`). Small steps are smoothed out (`smooth`). Then ends, vias and pieces that lead nowhere are cut off (`tips.rs`, `clear_rests`).
- No single track may use up the time of all others: clearing the place gets a quarter of it, each track a fifteenth.
- The router tries many ways from the same start. Each try keeps a branch of the board (`World`), so a branch shares with its parent all that did not change: a map of layers (`stack.rs`), the trees of `index.rs` in pieces. A copy of the whole cost a chip with 784 pads most of its time: 24 s until it was down, 2.4 s now.
- What has no way is named, never left out silently: `open_ends`, and `clashes` for locked tracks and those of length patterns.
- After the areas are filled anew, a pad may have lost an area that joined it. `ecad_connect::Network::lost` finds that by comparing with the board before, `rejoin` (`rejoin.rs`) lays tracks. The window does it with the filling (`filling.rs`), as a part of the same undo step.
- Things that were too close before a move may stay so, but not get closer (`World::old_gap`).
- In the window (`aside.rs`): 80 ms while the pointer moves, 1.5 s when it rests or the part is put down. If time ran out, up to 10 s more; Esc or a click takes what there is.
- Trap: some boards have the same track twice. The router knows only one of them (`World::add_first`), but `doubles` takes the other one off with it. Before that it stayed behind and shorted what came there.
- Trap: pushing can call a line done that lies on another one. `Shove::missed` looks at all changed lines and vias once more after each push.
- Trap: two vias of one net and size on the same spot don't see each other (KiCad's rule), so whatever puts one down has to ask for it.
- Holes of vias keep away from slots too, also of their own net. KiCad's router leaves slots out, its design checks don't.
- Trap: tracks of length patterns are locked for the router. They must be named as in the way, or they get shorted.
- Trap: pads of net ties are known by their place on the board, so a moved one asks with its old place (`Item::pose`).
- Trap: a search that starts at all of an old track prefers its end, as that is the nearest. The part of it that stays counts as length too (`Demand::rest`). Without that there are square corners.
- Checked with `crates/route/tests/moves.rs` (its header names the settings) on 10 demo boards, random parts by up to 2 mm where the part itself has room, 1.5 s at most (26 December 2026):

| | fine | connection open | too close | not told |
| --- | --- | --- | --- | --- |
| moved | 181 of 200 | 18 | 2 | 2 |
| and turned by 90° | 169 of 194 | 24 | 2 | 1 |
| and on the other side | 182 of 200 | 18 | 1 | 0 |

- Half of the moves take 1 to 29 ms, by the board; 9 in 10 under 10 ms to 1.5 s. What is left open is mostly dense: chips with 60 to 160 pads in full memory buses, where time runs out (100 pads: 106 open after 1.5 s, 22 after 15 s).
- KiCad 11 checked 87 of these boards: nothing new is too close or touches. It finds the same open connections, and one more between two poured areas.
- Large parts alone, on 31 December 2026 (11 demo boards, parts with 20 joined pads and more, 70 moves, 1.5 s at most), and parts of any size (330 moves). "Before" is without whole buses:

| | fine | open ends | more vias | half take |
| --- | --- | --- | --- | --- |
| large, before | 44 of 70 | 436 | 571 | 0.48 s |
| large | 49 of 70 | 268 | 347 | 0.53 s |
| any size, before | 301 of 330 | 179 | 362 | 3.9 ms |
| any size | 302 of 330 | 102 | 280 | 5.6 ms |
| vme-wren, 30 pads and more, before | 1 of 8 | 150 | -62 | 1.6 s |
| vme-wren, 30 pads and more | 3 of 8 | 94 | -34 | 1.4 s |

- KiCad 11 checked the 70 large ones before and after: no new short, no new crossing. New too close are 3, all at locked length patterns, and the app names them. Vias still come near each other's holes inside of two modules that lie on each other (CM5 board).
- A pad that no place of the search grid can be reached from gets a way straight out (`Look::with_exits`), with a neck as thin as the pad if it is narrower than the track. On tinytapeout, with all the time it wants, 6 ends stay open instead of 17.
- Large parts once more, on 31 December 2026 (8 demo boards, 39 moves of parts with 20 joined pads and more). "Before" is without these ways out:

| | fine | open ends | more vias | half take |
| --- | --- | --- | --- | --- |
| 1.5 s, before | 30 of 39 | 132 | 191 | 0.3 and 0.9 s |
| 1.5 s | 31 of 39 | 123 | 215 | 0.3 and 0.8 s |
| 6 s, before | 30 of 39 | 81 | 278 | 0.4 and 1.6 s |
| 6 s | 31 of 39 | 49 | 344 | 0.4 and 1.0 s |

  "Half take" is for the four boards with small parts and the four with large ones.
- Next here: full boards. Time is what is missing: the window gives up to 10 s more after a part was put down. Some pads are shut in by the parts around them, and there is no room for a bus that has to turn its order.

## Round corners
- All tools lay and push tracks with sharp corners of 45 degrees. Arcs are put in at the very end (`curve.rs`), when it is known what stands where. `Settings::curves` is the wish for new tracks. **What was round stays round and what was sharp stays sharp**, whatever the setting is.
- A round track that is pushed is first laid with its corners (`Bent::sharp`), then pushed and tidied up like any other, and rounded again with its old radii (`Bent::fitted_along`). KiCad's own way (`like_kicad`) is as it was.
- The radius is 2 mm or three times the width, whichever is more, and less where there is no room, down to half the width. Tracks side by side bend around one middle, so they keep their distance: the outer ones get a larger radius.
- `Router::round_off` and `square_off` do the same for tracks that are on the board. In the window: two buttons at selected tracks, `RoundOff` in the list of Route, `SquareOff` under All tools. Locked tracks and length patterns stay as they are. A quarter of a circle becomes two corners of 45 degrees.
- `Router::shown` gives the changes and the new track together. Whoever shows both has to use it: rounded one by one they would not fit.
- Trap: a line that folds back on itself, as where two tracks lie on each other, must not be rounded (`Way::of`). It left a loose end behind.
- Trap: a via at the end of a dragged line that an earlier step pushed away has to go back first (`Shove::start_over`). Otherwise the line left it. That was so with sharp corners too.
- The autorouter and "pads led out" lay sharp corners; `ecad curve` makes them round afterwards.
- Checked on 31 December 2026 with KiCad 11: 8 whole demo boards made round, 11,221 corners, 1,834 more had no room, 0.4 to 1 s each. It finds nothing new. Also nothing new on 57 boards with single tracks, groups and drawn lines laid with round corners.
- Laying with and without round corners takes the same time and gets as many tracks through (397 of 398 single ones, 18 of 28 groups).
- Pushing, 400 random drags on 10 demo boards (`tests/pushes.rs`), with sharp corners and with the same boards made round (`tests/curves.rs`):

| | half take | 9 in 10 | 99 in 100 | all | worse in the checks | tiny pieces left |
| --- | --- | --- | --- | --- | --- | --- |
| sharp, before | 0.19 ms | 3.5 ms | 34 ms | 26.7 s | 3 | 800 |
| sharp | 0.19 ms | 3.6 ms | 44 ms | 27.5 s | 3 | 563 |
| round, before | 0.26 ms | 8.4 ms | 251 ms | 85.0 s | 2 | 3753 |
| round | 0.40 ms | 5.9 ms | 96 ms | 51.2 s | 3 | 504 |

  The sharp row is slower only by StickHub, the one of these boards that has arcs already (4.0 s, now 4.9 s). The other nine take as long as before or less.
  So pushing round tracks takes 40 % less in all, but a small push takes longer than before, as round tracks are tidied up now. Of the 3 that are worse on round boards, 2 touch the edge of a board whose rule for that is 0 mm, and for the third KiCad 11 finds nothing.
- Moving parts, 200 moves at 0.5 s: 171 are fine on boards with sharp corners, 160 on the same boards made round.

## Along a drawn line
- `Router::meaning` (`sketch.rs`) tells what a line connects. From a whole part to another: all that is open between them, or if nothing is, what is joined already, to lead it anew. From a pad: only that one. Grounds and supplies are left out unless there is nothing else.
- `Router::follow_sketch` lays it. First all as one ribbon. If that does not work, the group is parted where its pads are furthest apart, down to single tracks. What is left then goes through `mend.rs`, which may change layers and take up others.
- `Settings::guide` (`guide.rs`) makes all searches keep near the line: each step costs more the further it is away, up to 10 times. A first try closes places where the way would jump from one leg of the line to another, so a line around a chip is not cut short through it, and those far away. Nothing is shortened afterwards.
- With a guide, `Maze` first works out what is left to the end from each place, costs included. So it sees at once if there is no way.
- Where the pads are on another layer than the line, vias are added near them. Where the line changes its layer, there is a row of vias.
- In the window (`crates/app/src/stroke.rs`): drawn with the button held, or click by click. It is put on the board at once, as one step. A choice in the panel undoes and lays it again, as long as nothing else was changed since. If tracks found no room, `Sketched::thinner` tries thinner widths, down to what the rules allow, and a button lays them with the widest one that lets more of them through. The command names it. Signals that need their width are never offered less. A pad counts for itself only if it is 9 points large on the screen; otherwise its part is meant.
- Checked with `crates/route/tests/sketch.rs`, which takes tracks off 14 demo boards of KiCad and draws a shaky line where one of them was: 292 of 301 are laid within 40 s each, and the design checks find nothing new. Half of the lines take 5 ms, 9 in 10 under 0.1 s, the slowest 9 s (31 tracks). What is left was mostly drawn narrower than its net class, such as at a crystal. With 5 s each and 16 boards 358 of 389 are laid, 361 with the thinner width that is offered. A bus of 31 on the Coldfire board needs more than that: 29 are laid in 8 s.
- Next here: blind and buried vias, pairs kept together inside of a larger group.

## Pads led out
- `Router::row` (`row.rs`) finds places for rows of vias. For tracks it walks the outline of all of them together, grown by the gap, so a pair gets one wall. The gap is what the rules say, and at least as wide as the track, as closer ground would change its impedance. A via without room moves along the row by up to 3/8 of a step. Vias of the net that are there already count, so doing it twice adds nothing. "A wall up to" is a twentieth of the wavelength at 144 mm/ns. Checked with KiCad 11 on two demo boards (163 and 131 vias at the edge): no clearance, hole or edge violation; it calls them dangling where the net has an area on one layer only, which we say before.
- `Router::escape` (`escape/`) leads pads of one part out: supplies with a via to the copper that fills a layer, all others with a track past the last pads. Pads with a track already, and those connected to nothing, stay as they are. It is for BGAs, but also for pads in rows and connectors.
- `lattice.rs`: lines between the pads, turned like the part, so that tracks and vias of these sizes fit. `board.rs`: sizes, distances, layers and jobs; a job is a net, or one pad of a supply. `solve.rs`: all look for a way at once and places that two want get dearer (PathFinder); then `settle` (none in the way of another), `rescue` (whoever has none takes the best and the others look again), `share` (supplies join a via of their net), `polish`. `mask.rs`: areas in front of openings of the solder mask, taken away again at the end.
- Sizes come from the project. Only where they don't fit they get smaller, down to what rules allow, and `words.rs` says so. In rows two tracks side by side have to fit between the pads (`side_by_side`).
- If pads stay open, it tries again farther out by a row of vias each time, as long as that helps. If the user gave `beyond`, it stays with that.
- Each pad that stays open is named with its net and the reason (`Why`). `ideas` really tries what may help, on a router of its own, and only what leaves fewer open is told: vias in pads, or a wish taken back.
- Vias in small pads have to be filled and capped. That is written into boards of KiCad 10 and later; for older ones it says to tell the factory.
- In the window (`crates/app/src/fanout.rs`): it runs beside the window, shows the result before it counts, rings open pads, and Enter puts it on the board.
- Trap: a pad without a net has net 0 in the router, which `is_some`. Two of them are not connected.
- Trap: tracks may end anywhere in a pad, so `has_track` looks at copper, not at joints.
- Checked with `crates/route/tests/escapes.rs` (`chips_of_real_boards` needs boards; its header names the settings), then KiCad 11 with areas filled anew, before and after:
  - vme-wren without its tracks: the FPGA with 784 balls has 622 that need a way, all come out in 3 to 4 s on 6 layers; 16 of 19 pairs stay together. Two more chips there come out whole.
  - 23 more parts on 8 demo boards without tracks (fine chips with pins at the edge, connectors with 699 and 560 pads): all whole, the largest in 10 s, the others in 4 s or less.
  - Made-up BGAs of 6 by 6 to 20 by 20 at 0.65 to 1 mm: all whole. 10 by 10 at 0.5 mm: 36 of 100, as no via fits between the balls; 84 with vias in pads.
  - KiCad finds nothing new too close, no shorts and no new openings of the mask over two nets. New are the open ends, on vme-wren 3 pairs out of their gap and 4 uncoupled for too long, and on the Jetson board one narrow place in a filled area.
  - `ecad route` goes on from the ends: StickHub 221 of 221 with 57 vias in all (82 without), the Coldfire board 529 of 529 with 514 (348 without). So on boards with two layers the autorouter alone may need fewer vias.
- Next here: blind and buried vias, several chips at once with their buses side by side.

## The tool in the window
- `crates/app/src/routing.rs` is the tool, `lane.rs` the router on its own thread, `advice.rs` asks `ecad-advice`, one job at a time. The lane keeps asks that are not answered, so nothing is lost if its thread has just ended; steps that are out of date are skipped; a frame waits up to 4 ms for the answer.
- `App::settle_track` runs before editing commands. Tests: `crates/app/tests/app/tracks.rs`.
- 10-layer Jetson board: 0.23 s to start in the background, then about 5 ms a step. Only a software renderer was tried.

## How it is checked
- `crates/route/kicad-probe.patch` makes KiCad's `qa_pns_regressions` write down every step; its header says how, also for random runs. KiCad's own order depends on free memory, so the patch also sorts by creation. `AS_KICAD=1` switches KiCad's ways on, `ROUTE_TIME=250` the time limit of the app.
- KiCad's 15 logs: all 1994 moves same. 192 random runs of single tracks: 187 same, 5 explained (KiCad gives up on clusters after 100 ms). 94 random runs of pairs: 1 of 2564 moves differs.
- `changes_are_written_back` puts results into the board, reloads, compares, and demands that nothing new is too close.
- The exact comparison needs KiCad's distance beside arcs, which is not in the repository: in `crates/shape/src/push.rs`, before "KiCad pulls the circle further in", return `Some(resized(b - a, clearance + 3))`.

## Numbers (random runs, one move)
- Single tracks: half under 0.06 ms (KiCad 0.67), 9 in 10 under 4.6 (18.5), 99 in 100 under 171 (501).
- Pairs, our way: 13 ms on average (KiCad 139), the worst 0.3 s (7.1 s). A pair is shown in 84% of the moves (KiCad 44%), and it reaches the goal in 50% (39%). 72% of the length is coupled (56%).
- Pushing and walking around stop at 250 ms (KiCad 1 s).
- Drags of pairs, 114 random ones on 5 demo boards, up to 2 mm: both lines end 0.38 mm from the pointer on average, half of the moves within 0.2 mm. KiCad's way drags only the one line, and that ends as near: 1490 of 2799 moves are within a track's width and 0.1 mm of the pointer there, 1489 here. Half of the moves take under 3 ms, 9 in 10 under 85.
- Drags of up to five tracks side by side, 150 on the same boards: 0.41 mm on average, 2098 of 3706 moves are that near; 9 in 10 take under 24 ms.
- After none of these drags was anything too close or loose. Four of them cut a connection that ran through a filled area.

## Design choices
- One `Router` belongs to one thread, borrows `Rules`, `Places` and `Board`; loading takes 2 to 20 ms, so build it anew after other edits.
- `finish` keeps the result in the router's own world, so tracks can follow one another; `Changes` hold everything since the router was made.
- One part of a cut track stays the old item (id, lock, group); the others copy its looks and join its group.
