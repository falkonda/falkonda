# One part library for a team

State: 31 December 2026. `crates/team` (`ecad-team`), `ecad parts team`, window `team.rs` and `team_page.rs`.

**How it works**
- The place is a folder that all can open, or a git address. There is no server and no account. In it lie
  `NAME.kicad_symdir/` with a file for each symbol, `NAME.pretty/` with the footprints and their 3D bodies in them, and
  `falkonda/`: `library.json`, `changes/YYYY-MM/HASH.json` (one page for all that somebody did at once, never changed again)
  and `versions/` (each form of a part once, packed, by its hash).
- Each computer has a whole copy in `teams/NAME` of the folder of the own parts. Designs read only this copy, so a place
  that is away holds nothing up. What was done meanwhile waits in `here.json` (`unsent`) and goes out later.
- KiCad 11 opens the copy and the place. What is saved there with KiCad becomes a change of whoever syncs next.
- The changes of a part are a graph (`after`). If it has several ends, `join.rs` puts them together three-way with
  `ecad_merge::part`: pins by number and unit, pads by number and place. It comes out the same on each computer, so
  nobody has to be first. Where two changed the same thing the later one stays, the other is kept as a clash until
  somebody says which is right (`settle`).
- An approval is for one form of a part. Any change takes it away, and the list says "Changed since approved".
- "Newer" (`newer.rs`): a part of a design that equals an older form in the history is `Newer` and can be taken in with one
  click. One that never was in the library is `Changed`: only shown, and taken in when somebody asks for that part.
  A pin at another place or a missing pad is `care`, and never goes with one click.
- `Edit::renew_footprint` keeps what the board says about a part: fields and how they look, own texts, own clearances,
  "not put on". With the older form at hand it knows which of these came from the library.
- The window looks once a minute, git each fifth time, always in a thread of its own (`Crew`).

**Traps**
- Times are whole seconds, and a change is always at least one second later than what it follows, or the order in the
  list would not be the order of the work. Clocks that go wrong by minutes only decide who wins a clash, nothing is lost.
- `ecad_merge::told` leaves out what only a newer file format says (`show_name no`, `~` for nothing, where `hide` stands).
- A taken-in footprint first lost its order number and showed hidden names again. Unit tests did not see that, KiCad's
  check of a real board did.

**Checked**
- 60 random stories of 4 people in a folder: 2,208 changes, 1,014 times two or more put together, none lost, and all copies
  equal at the end (`ECAD_SEEDS=60 cargo test -p ecad-team --test crowd`, 7 s; 6 stories without it). Through git: 25 changes
  by 3 people, 8 times put together. Four at the very same moment: nothing lost.
- 5,000 parts of KiCad (99 MB with all bodies and forms): joining 0.3 s with 1,500 parts, all 3,500 more arrive in 0.9 s, a
  look without news takes 0.1 to 0.3 s. Giving 3,500 parts at once takes 25 s.
- KiCad 11.0.0-rc1 reads the copy (`sym export svg`, `sym upgrade`, `fp export svg`, `fp upgrade`).
- RoyalBlue54L-Feather of KiCad's demos, with 25 of its 27 kinds of footprints and all but its Nordic symbols from a shared library
  (KiCad's own of today, the board has those of KiCad 9): after taking in all, KiCad finds one courtyard more that
  overlaps, as those courtyards are larger, and nothing else on the board. In the schematic 2 loose wire ends and one renamed
  pin, all three told before.

**Limits**
- Each form with its 3D body is kept for ever. A library with many large bodies grows.
- A part that is deleted by hand in the place comes back; "Take it out" is the way.
- A library in one file (`.kicad_sym`) lying in the place is told and not taken in: it would need splitting.
- Texts and own clearances of footprints are not compared, so a change of only these is not told on a board.
- If KiCad had a part open before a sync wrote a newer one, what it saves counts as made from the newer one.
- Going back with plain git in the repository is undone by the next sync; "Take this again" is the way.
- Shared drives of cloud services were not tried, only folders and git.
- On Windows, 0.8.0 could not open any shared library (0.8.1 can): a file that is only open for writing at its end can not be locked there. Pull requests
  run no tests on Windows, so look at the job on main after a merge.
