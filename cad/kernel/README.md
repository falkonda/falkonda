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
| `0021`, `0025`, `0027`, `0028` | read large STEP files side by side and each shape once, name what is lost, and work the curves on free-form faces out ahead; tests for large files |
| `0022` to `0024`, `0026` | seams and rims of cones and other round faces in files of other programs |
| `0011`, `0019` | sines and cosines computed in Rust in our own changes too, so that results depend less on the computer |
| `0013` | a round or chamfer along an edge that a hole touches goes on along the edge, not round the hole |
| `0014`, `0015` | smooth rounds run along lines and arcs without cutting into the solid beside them, and do not overlap on a narrow face |
| `0016` | three smooth rounds end on one smooth piece at a square corner; smooth rounds on straight edges are built without cutting, so all edges of a block work at any size |
| `0017` | smooth rounds go all around a flat face with upright free-form walls, such as the rim of a block with smooth upright edges, an ellipse, or the foot of a boss |
| `0018` | the same at corners with any angles and with unequal sizes, as on a six-sided part; the older way, by cutting, failed there on some sizes and differed between Windows and Linux |
| `0029` | edges of rough files get the tolerance that their curves need, and a closed curve begins at its vertex: such solids were called broken before |
| `0030` | read each part of a STEP file in the units that it names: one screw in inches made a whole engine 25.4 times too large |
| `0031` | read large STEP files in a third of the time, end edges rightly where a side of a surface is a single point, and keep faces with an edge shorter than the file is exact |
| `0032` | join and cut two solids that share a round hole: its seam got one of its two curves twice, and the result was wrong or none |
| `0033` | triangles for large assemblies in two thirds of the time, the same to the last bit |
| `0034` | hand out every shape of a STEP file as soon as it is built, so that it can be shown while the rest is being read |
| `0035` | follow an edge over the seam of a wall that closes, such as one over an ellipse: the search stopped there, and the wall was off by a hair |
| `0036` | tell a face about the holes that are added to it while it is cut: two equal pieces were taken for different ones by chance, and a cut or the removal of a face failed now and then |
| `0037` | parts of a STEP file stand in their place where the relation names the assembly first, as SolidWorks can write it: they lay scattered |
| `0038` | an edge that runs a hair beside its surface takes the quick way onto it: the exact one took up to a second and came no closer |
| `0039` | work that nobody wants any more ends within milliseconds: a round that comes to nothing kept a core busy for minutes |
| `0040` | sweeps along free curves need a third of the pieces, long ones are cut and joined several times faster, and flat faces with hundreds of holes get their triangles in half the time |
| `0041` | an edge that is the border of a spline surface comes out in about 200 pieces instead of 16,384: files with such faces hung for minutes |
| `0042` | springs, sweeps, lofts and rings get a grid of triangles: about a ninth as many, and thirty times as fast. The flanks of a cut thread are measured along their turns, not from turn to turn: an eighth of the triangles and of the time |
| `0043` | a ball with nothing but holes in it is the whole ball without them: it was read with a wrong volume |
| `0044` | two bodies with thousands of edges in the same place are joined in little memory: a part joined with a turned copy of itself took 13 GB |
| `0045` | an edge that runs into the pole of a ball or the tip of a cone does not turn round it: some turned a thousand million times, and to weigh the part took all memory there is |
| `0046` | numbers without measure in a STEP file, such as a length of 1E+300, are refused and named: the search for a point on such an edge had no end |
| `0047` | a closed free curve that is turned round an axis keeps its wall in a STEP file: it is trimmed from a point to the same point, and was lost |
| `0048` | closed free curves and surfaces whose knots go on beyond their ends are read without those: a wall between two rims came inside out, and a public example weighed 2 % too much |
| `0049` | a face whose seam winds around it, such as that of a twisted ball, gets points in all of its width: its triangles lay up to 2 mm inside |
| `0050` | a line between two surfaces that become parallel towards their common border reaches it: a twisted bar joined with its mirror image came out wrong |

`setup.sh` fetches the public revision into `.kernel` (about 30 MB), applies the patches in order and
compares the result with `expected-tree`, the git tree that was tested. `[patch]` in `Cargo.toml`
makes cargo use it. Run it once after cloning, and again after a patch or the revision changed.

**Licence.** The patches change OCCT-Rust, so they have its licence: LGPL-2.1-only
([text](LICENSE-LGPL-2.1.txt)) with the Open CASCADE exception 1.0
([text](OCCT_LGPL_EXCEPTION.txt)). The revision also holds `occt-libm`, translated from glibc, under
LGPL-2.1-or-later.
