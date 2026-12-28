# Going on with the language

The language lives in [PartScript](https://github.com/falkonda/PartScript) since 27 December 2026; work on it there. The files that these
notes name (`tools/trial`, `crates/kern-*`) are there. The notes below are older and not all points are still open.

What works and how well: [PartScript's measurements](https://github.com/falkonda/PartScript/blob/main/docs/LANGUAGE-MEASURED.md). How the language is used: [its reference](https://github.com/falkonda/PartScript/blob/main/docs/LANGUAGE.md).

## State

The fourth round is commit 87e2c9e. The small model tried all six groups with it on 24 December:
224 of 234 attempts were right, and 37 of 39 in `hard`, which was new. c06d6f0 adds a warning about the
one cause that lay in a habit and not in the drawing itself: tiny steps such as `.at(z=-0.01)`.
Open:

1. The attempts that are still wrong are slips in the model's own geometry, such as a flange that
   points the wrong way. The answer only has numbers, so the model does not notice. An idea is to
   let it see the part: a small picture in the answer. Every trial with the model uses up tokens of the
   account that it runs with.
2. Asking whether a part is valid takes too long if one face has many holes. The chat for the kernel
   has cured that in the port, on the branch `quick-check-with-many-holes` (f797fc7 and 24c7572). Both
   commits fit on top of the 17 patches of the app. Measured with the language on a busy computer, cut
   and check together: 1.4 s before and 0.5 s after for 400 holes, 13.4 and 1.7 s for 1,600, 52.3 and
   3.1 s for 2,500. The app gets it with its next kernel, or as two more patches.
3. All groups are used up, so the next honest score needs a new one.

The first round is commit 58a5169, the second 18805dc, the third 1e0875d:

- Loose pieces are only reported if no later line joins them or cuts with them.
- The last line of a script may be a bare value (`b&c`), which is shown.
- The next script can use the variables of the last one (`talk.rs`, `Runner::go_on`, `kern serve`).
- `axis=` for `cylinder`, `cone` and `torus`, `hull(...)`, and `arc([end])`, which goes on smoothly.
- Numbers that somebody rounded by hand are named (`rounded.rs`), and so are sizes that are almost
  round. Faces that miss each other by a hair are joined where that is possible, and the answer or
  the error says by how much they miss (`miss.rs` in `kern-occt`).
- 26 new parts (`fresh.txt` and `next.txt` in `tools/trial`), and own scripts for 39 parts
  (`tools/trial/own`, test `parts.rs`). The fourth round adds 13 of both (`hard.txt`).

## How to improve it

1. Write a group of parts that no model has seen yet, like `tools/trial/next.txt`: what the part is,
   in plain words, and its volume and sizes, worked out by hand.
2. Write a script of your own for each into `tools/trial/own` and name the file in
   `crates/kern-occt/tests/all/parts.rs`. That test shows whether the formulas are right.
3. Let a small model write them ([PartScript's measurements](https://github.com/falkonda/PartScript/blob/main/docs/LANGUAGE-MEASURED.md), last section). It uses tokens of the
   account that `claude` is signed in to. If a limit is reached, the tool says so and measures
   nothing.
4. Look at every part that was wrong or needed a second script. The cause is mostly in the language,
   an error message or the guide, and then it can be cured there.
5. The first score of a group is the honest one. Once its results changed anything, it only shows
   that nothing got worse.

Used up in this sense: `develop.txt`, `final.txt`, `unseen.txt`, `fresh.txt`, `next.txt` and
`hard.txt`.

## Ideas

- `kern check` finds mistakes without running, but does not name rounded numbers.
- `hull` of bodies.

## Open in the kernel

- The port's draft knows only some shapes and refuses a simple tube. `tilt.rs` in `kern-occt` takes
  its place here.
- Rounds and chamfers are slow. They take nine tenths of the time of larger parts.
- Where faces nearly coincide, joining them can still fail (a bent pipe that misses its flange by 0.02 mm).
  `boolean.rs` explains that, and refuses a result in which a part got lost.

All tests: `cargo test --workspace --locked`.

## In this folder

- `same.sh OLD NEW` runs the 251 stored scripts, most of them written by a model, with two builds
  of `kern` and compares the results.
- `times.mjs OLD NEW` times the twelve comparison parts with two builds.
