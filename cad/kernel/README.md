# The kernel and our changes to it

All geometry comes from [OCCT-Rust](https://github.com/Thrivima-Labs/OCCT-Rust), Thrivima's port of
Open CASCADE Technology 8.0.2 to Rust. The app uses the public revision named in `Cargo.toml`
and adds the changes in `patches/`. They are meant for OCCT-Rust itself, which has many of them already
([pull request 1](https://github.com/Thrivima-Labs/OCCT-Rust/pull/1),
[pull request 3](https://github.com/Thrivima-Labs/OCCT-Rust/pull/3),
[pull request 5](https://github.com/Thrivima-Labs/OCCT-Rust/pull/5)). Once all are in, this folder goes away.

The revision is bace758 of 28 December 2026, the head of pull request 5: Thrivima's `main` of that day (9b92162) and our
repairs. On that revision [brep-conformance](https://github.com/springcraft-ai/brep-conformance) passes 5,281 of 5,281 cases, and
5,254 of 5,281 with other random numbers. It was measured without the patches below.

| Patches | What they do |
|---|---|
| `0001` | draft every wall by its own angle |
| `0002` | a circle round the axis of a cone, sphere or torus meets it without a search |
| `0003` | mark the outline of a face, not a hole in it, as its outer bound in STEP files |
| `0004`, `0005` | round solids with one face, exact rounds of whole rings |
| `0006` | rounds and chamfers at bosses and balls |
| `0007` | volumes on every processor core |
| `0008` | round and bevel solids with left-handed frames: the ends of an extruded circle, edges of mirrored bodies |
| `0009`, `0010`, `0012`, `0020` | draft and hollow such solids, keep the hollow inside them, and tell which way their flat faces look; a test that says so |
| `0011`, `0019` | sines and cosines computed in Rust in our own changes too, so that results depend less on the computer |
| `0013` | a round or chamfer along an edge that a hole touches goes on along the edge, not round the hole |
| `0014`, `0015` | smooth rounds run along lines and arcs without cutting into the solid beside them, and do not overlap on a narrow face |
| `0016` | three smooth rounds end on one smooth piece at a square corner; smooth rounds on straight edges are built without cutting, so all edges of a block work at any size |
| `0017` | smooth rounds go all around a flat face with upright free-form walls, such as the rim of a block with smooth upright edges, an ellipse, or the foot of a boss |
| `0018` | the same at corners with any angles and with unequal sizes, as on a six-sided part; the older way, by cutting, failed there on some sizes and differed between Windows and Linux |

`setup.sh` fetches the public revision into `.kernel` (about 30 MB), applies the patches in order and
compares the result with `expected-tree`, the git tree that was tested. `[patch]` in `Cargo.toml`
makes cargo use it. Run it once after cloning, and again after a patch or the revision changed.

**Licence.** The patches change OCCT-Rust, so they have its licence: LGPL-2.1-only
([text](LICENSE-LGPL-2.1.txt)) with the Open CASCADE exception 1.0
([text](OCCT_LGPL_EXCEPTION.txt)). The revision also holds `occt-libm`, translated from glibc, under
LGPL-2.1-or-later.
