# Fusion 360 and SolidWorks files

`crates/app-exchange` opens and writes part files of Fusion 360 (`.f3d`) and SolidWorks (`.sldprt`), and opens
assemblies (`.f3z`, `.sldasm`). It is Rust only and needs neither program, no account and no connection.

## In the app

**Open** (`Ctrl O`, a dropped file, or a file given at the start) takes `.f3d`, `.f3z`, `.sldprt` and `.sldasm` and
makes a new project out of them. The file itself is never written to. If it takes longer than a moment, a window shows
the step it is at and can stop it. Steps that did not come over as steps are listed at the end; the list
comes back with "What became of the opened file" in the search.

The shapes show first. What it makes of the solids stays in `Taken`, so the steps after it do not read them again. `glance` in `lib.rs` takes only the stored solids, each in its place, which needs a fraction of the time that
building and comparing every step does. The program writes them to `OUT.first` and says `first`; the app shows them after 0.4 s
if the steps are not there yet (`App::glance` in `foreign.rs`). When they are, `refine` puts them in the place of the shapes, part by part: tabs and view
stay, and a part shows its old shape until the new one is built. If somebody has changed or saved the project meanwhile, it asks.
A design of Fusion 360 with components in itself shows each of their solids where it stands. There is no first look if the file goes into an open assembly.

**Export** (`Ctrl E`) has Fusion 360 and SolidWorks beside the other ways. The working file stays the app's
own `.cad`: only it keeps every step.

The app does not contain this crate. It starts `cad-exchange`, a small program beside it (`src/main.rs`), and
talks to it over lines of text (`crates/app/src/foreign.rs`):

- a file that breaks the reader cannot take the window along, and stopping is ending a program;
- the app compiles without `cadmpeg`, which needs more than 5 GB of memory once. That is why
  `default-members` in `Cargo.toml` leaves this crate out: a plain `cargo build` does not touch it.

It is looked for beside the app, then in `../lib/cad-app` (where the package puts it), or where `CAD_EXCHANGE`
points. Without it the app says so, and everything else works. To try it from the sources:

```bash
cargo build --release -p app-exchange --bin cad-exchange
```

## In code

```rust
let o = app_exchange::open(&bytes, "Bracket")?;          // o.part can be edited, o.report says what became of each step
let same = app_exchange::change(&bytes, &sums)?;         // the same file with other numbers, everything else untouched
let new = app_exchange::save(&part, Kind::Fusion)?;      // a new file; new.notes says what it could not keep
```

## How a file is opened

Both programs keep the solid that every step left behind. That is what makes this exact:

1. Parameters, sums, sketches and their rules are taken over.
2. Every step is said again with the app's own steps and built with our kernel.
3. The result is held against the stored solid: volume, area, centre and outer size. Only if they agree
   does the step count as the same and stay editable. If a file is unclear (which side, which edge, which
   axis), several readings are tried, and the stored solid decides.
4. If an extrusion fits in no reading, its reach is measured on the solid (`steps/measured.rs`), and the report names it.
   It may also be a body of its own where the file says nothing about that, or a thin wall. Bodies that were moved are found
   again by their flat faces (`steps/went.rs`).
5. If nothing agrees, what the step added or took away comes over as an exact piece (`steps/piece.rs`): the solid before it and the
   one after it are cut from each other. The piece stays where it is, and the steps before it can still be edited. A piece can also split a
   body, add one or take one away. The kernel often gives up on two large solids that are nearly equal. Then only the places where their edges
   differ are compared (`steps/apart.rs`), and if that fails too, a whole block there is taken out and the one from the file put in.
6. If that fails too, the exact solid from the file takes over, and editing goes on from there. The steps before
   it stay to be looked at, switched off.

So a wrong reading cannot slip through quietly: the report says for each step whether it can be edited, came over as a piece or
as a solid, stands behind such a solid, or is missing, and whether the final solids are those of the file.

## Materials and colours

The same for every kind of file: the material keeps the name and the numbers of the file (`app_doc::meant`). Numbers that are not there come from the closest
material of the app, which is named beside it. A colour never decides what something is made of, and where the file says nothing the material stays open
(`materials::UNKNOWN`) and the app asks for it. What most bodies are made of becomes the material of the part, unless some have none.

**Fusion 360** (`look.rs`): `mass_properties` lead from a body to its `physical_materials`. Its other numbers (strength, stiffness, heat) stand in `appearances` whose names begin
with the name of its record (`PrismMaterial-018_physmat_aspects…`), in kPa and kg/m³. A body or a face gets a look of its own only if it is not that of its material.
Colours in there are light, not sRGB, whatever cadmpeg says: 0.7014 is 218. `Generic` is written for old versions, and the look that is meant stands beside it (`…_Post2015`).
A plain colour is kept exactly. Metal and clear looks become the closest `Coat`, and if that is more than a little off, or a picture is left out, the report says so.

**SolidWorks** (`look.rs`): `swXmlContents/KeyWords` names the material of every configuration, and `Contents/Config-N` has its density behind `moDensityParameter_c`. "Material
<not specified>" with 1000 kg/m³ counts as nothing, in every language: what ends in `<…>` and weighs as much as water. Files from before 2015 are packed in another way and stay without a material. Faces are painted, not bodies: the colour
that all or most of them have is that of the body, and the standard colour (202, 209, 238) counts as none. Materials of single bodies, looks in an assembly and pictures are not read.

Faces are matched in two steps (`faces.rs`): the records of the file to the solid that was made of them (`became`: surface and corners), and that solid to the part built here
(`carried`: kind, place, area, and pieces of one surface that split or grew together). Mostly the order settles it. Else what fits on one alone goes there, and what lies between two
that are certain follows in order. Where all that could be meant have the same colour, that is certain too. The first step needs the solid where the file has it (`Solid::lay`), not
where a component stands. What stays open is counted in the report; `EXCHANGE_LOUD=1` says in which body. `FACES_OF=folder cargo test -p app-exchange --lib no_face -- --nocapture`
gives every face of every file there a colour of its own and says which got lost.

A surface chosen in the app goes out as its colour (`Coat::seen`). SolidWorks files also get the colours of single faces; new Fusion files don't.

**STEP** (`app_doc::stepfile`): the kernel writes no colours, so `paint` adds them to the finished text, for bodies and for single faces, and
`solids` reads both. Solids and faces are matched by their order. Where the numbers of them differ, the colours of faces are left out, never put on
a wrong face. A body with a chosen material goes out in its colour. If every face of a foreign file has a colour, the most common one is that of the body.
Colours stand on faces, shells, solids, whole parts and single copies of a part (`CONTEXT_DEPENDENT_OVER_RIDING_STYLED_ITEM`), and the closest one wins. The material comes as a
name and a density in two properties of the product, in any unit; `DESCRIPTIVE_REPRESENTATION_ITEM` and `MATERIAL_DESIGNATION` are both read. Autodesk Inventor writes the unit of
the density with the wrong sign (g·cm³), which `per_volume` puts right, and "Generic" with 1 g/cm³ where nobody chose anything, which counts as nothing. Solids that only have a
made-up name ("Solid12") get that of their part.
Materials go into STEP files as well, by name and density.

## Assemblies

`whole.rs` reads the designs and where their copies stand, `parts.rs` makes a real [assembly](ASSEMBLY.md) of them, `joints.rs`
puts the joints in. A file with linked designs becomes a project of several parts and the assembly:

- every design is a part, with its steps if they lead to the solids of the file. If not, the part holds the exact solids, and
  what came of the steps lies beside it as "Name (steps)";
- every copy is a component in its place, a copy that holds others is a group. Hidden copies are hidden, and what is suppressed
  is left out. A mirrored or stretched copy is left out and named, because a component can only be moved.

A single `.f3d` with its components in itself and joints between them stays one part with all steps. The assembly beside it shows
the bodies of that part, so nothing is lost and a change of the part reaches the assembly. The same goes for a linked design whose
bodies were moved into components after its steps (`moved_out`).

Joints of Fusion: rigid, revolute, slider, cylindrical, planar, ball, pin in a slot, and rigid groups, with limits and rest. A
joint inside a linked design is there for each copy. The file has a frame for each side, in the coordinates of the design it
holds. The parts already stand where Fusion's joints put them, so putting a joint in moves nothing: all that the frames leave
between them and the joint does not let move goes into the second side. If both axes are not in line, if the joint would stand
outside of its own limits, or if it does not close together with the others, it is left out and named. Parts with joints come off
the ground, except the first of each piece that hangs together. Not read: joints with an axis of their own (`axes`), limits of
ball joints, and couplings of two joints. The fixtures only have rigid joints from Fusion itself; the other kinds are tested with a
file changed for that and with made-up frames.

Mates of SolidWorks (`mates.rs`): all mates between two parts together become one joint, which lets move what they leave open. Many
files name the faces only by numbers that nothing explains, so the holes and faces that lie together now are taken as the ones that
are meant. Where that is not clear, the mates are left out and named.

A `.f3z` holds all its designs. A `.sldasm` only names its part files, so they have to lie beside it. SolidWorks writes down
the full path of the other computer; the nearest folder counts first, then the same folders below that of the assembly.
A missing file is reported by its name. A part file holds the solid of the configuration it was saved in. If the assembly
wants another one, the report says so. If the last solid of a component cannot be read, the component stands in the shape of an
earlier step, and the report says that too.

A file that broke off or was changed on the way (a download, a stick) says so first, in plain words, with the technical reason behind it.
A damaged file that still opens says the same in its report, as a part of it may be missing.

## What was measured

On 31 December 2026 with `cadmpeg` 0.7.19 and kernel patches up to 0038, with files from public repositories (robots, a gripper, electronics,
and the samples of the cadmpeg project). They are not in this repository.

| | Files | Final solids all the same | Not the same | Do not open |
| --- | --- | --- | --- | --- |
| SolidWorks, parts | 412 | 412 | 0 | 0 |
| Fusion 360, designs and assemblies | 315 | 314 | 1 | 0 |
| SolidWorks, assemblies | 41 | 17 | 15 | 9 |

An assembly only counts as the same if every one of its part files is there and right. Of the 9 that do not open, 8 have
none of their part files beside them, and in one `cadmpeg` finds no components. Of the 15 that are not the same, 14 miss part files and one holds a
screw in another size than its file was saved in. The Fusion file that is not the same is a sample of `cadmpeg` with a thickened form (a T-spline).

The same solid does not mean that every step can be edited. In the 373 SolidWorks parts that are more than a mesh, 3,473 steps can be edited,
260 came as exact pieces and 79 as exact solids, and 314 stand behind such a solid, only to look at. Most of the
last are in eleven large parts of a robot arm and a gripper that run out of time. In the Fusion files it is 1,279 steps, 67 pieces, 67 solids and 61 behind them,
without the largest design: a robot with 742 solids and 44 MB, of which 95 steps can be edited. It takes about four minutes on 4 cores.
The time limits below make these counts differ a little from run to run.

`1WireRGBWController` (Fusion, 76 steps) and the parts of NIST are still the measure for hard single files. The ten SolidWorks samples in
`tests/data` were also held against the STEP files that SolidWorks itself wrote of them: all ten agree.

Run it again with `cad-exchange open part.f3d out.cad`: every step comes with what became of it, and the last line says whether the
solids are those of the file. `EXCHANGE_LOUD=1` shows the measures of every way that was tried.

## Rough files

- **Edges.** SolidWorks stores many edges only roughly. The kernel (patch 0029) gives an edge the tolerance that its curves really need.
  Two solids still count as the same if they differ by no more than their edges are rough.
- **Missing faces.** Of some rolling-ball rounds only the rule is stored. Where it is no ring and no cylinder, `mend::fill` spans such a face between its edges.
  A face with more than one border is not filled. Pulled and turned curves, coils and offsets are rules too, but exact ones: they stay as
  they are, and are only spanned if the kernel cannot use them.
- **Edges beside their faces.** Some edges are stored as a few points with straight lines between them, up to a third of a millimetre beside round faces.
  `meet.rs` finds the curve that lies on both faces and goes through the same corners; after it the edge is closer than 0.001 mm.
- **Seams.** Both formats leave out where a round face meets itself. The kernel puts seams back, but not always, and then the face is
  damaged or the volume wrong. `mend.rs`, `slit.rs` and `turn.rs` see to it before: rims that begin on different sides (a rim gets a
  corner where it needs one), caps and zones of balls, tips of cones, lens-shaped rings, coils, tubes whose spline begins on another side, closed curves that were pulled,
  bevels around a closed border, and cylinders with a hole where the seam would run. `spline.rs` lets a closed spline begin elsewhere without changing its shape.
- **Domes.** A face can close to a point on its axis: a ring whose tube is wider than the ring, or any curve that is turned around an axis it meets.
  Without a line up to that point the kernel draws the face flat across. `tip.rs` puts one in, from a corner of the border, there and back. A turned
  ellipse or spline becomes a spline surface of the same shape, because the kernel knows such points only there. A curve that lies on both sides of its axis looks outwards or inwards depending on which side is
  turned: the file's range of the curve says which.
- **Rounds as they are.** A ball that rolls around a circle leaves a ring, and one that rolls straight on leaves a cylinder. A straight line that was
  turned around an axis is a cylinder, a cone or a plane, also where the file keeps it as a spline. `mend.rs` makes them that, so that nothing is guessed.
- **Edges on faces.** An edge that only says where it runs on a face gets a curve of its own.
- **Arcs between rounds.** Where two rounds meet, SolidWorks may only say that the edge is on both. Straight across a ring or a cylinder it is an arc, and so it is across a round of which only the rule is stored:
  the ball touches a face there that is known.
- **Leftovers.** SolidWorks leaves heads of older blocks between the new ones. `unread.rs` does not let them cover a block that is in use.
- **Circles in disguise.** SolidWorks keeps where two surfaces meet as points in a row, and balls as turned arcs. Where these are circles and
  balls they become that.
- **Surfaces.** What has no volume, and what is left of a solid that cannot be closed, is shown as a last step "Surfaces", and the
  report says so.
- **Small flaws.** A solid that the kernel finds fault with is shown all the same, with a note.

## Parts of triangles

SolidWorks parts and Fusion designs may hold a mesh, such as an STL file that was brought in. `cadmpeg` does not read those of SolidWorks, `mesh.rs` does. The crate `app-mesh` makes solids of them, as it does for STL, OBJ, 3MF and PLY files. Triangles that
lie in one plane (within 0.0001 mm) become one flat face, and all together a closed solid that can be cut, joined and measured. Gaps with
up to 16 sides are closed. With more than 10,000 faces (4,000 if none is round) the mesh is made coarser in steps that go by its size, until there
are fewer or the last step is reached. The report names the gaps and the distance. Round faces come back exact where all their corners lie on a
cylinder, cone, ball or ring (see `docs/APP.md`, "Drawings, pictures and meshes"); all others stay flat. Round faces are only kept where the solid then has no more faces than with flat ones alone. The kernel looks at every face by itself, and only again when something about it changed. A flat face it does not take becomes triangles, and if a single triangle is still wrong, the round face beside it goes, as it is that one's edge that does not fit. The 39 parts of the test files that are only meshes open in 0.1 to 19 s with three at once; before, seven of them took more than 150 s.

## Splines in SolidWorks sketches

`cadmpeg` does not know the head of splines that were pulled by hand through a list of points. `unread.rs` changes one word of it
before the file is read. `change` works on the file as it is.

## Limits

- **Time.** One step has 6 seconds, a part 90, and a part of an assembly 20. The first way to read a step runs alone for a quarter of its time, then the others start beside it (`race.rs`); the first exact one stops the rest. Pieces that fail may take 12 seconds in all (`LOST`), twice that where at least 12 steps would be lost with one, and steps where no way fits 9 (`FUTILE`), after which each further one gets a quarter of its time. After that the exact solid of the file stands in.
- **Rounds.** SolidWorks and Fusion 360 may end one with the picked edge (`ends`), and may mean more edges than the file lists. `steps.rs` tries these ways (`radii`, `lone`). Chamfers along free curves stay exact pieces.
  These are seconds of a quiet computer (`pace.rs`): a small sum measures every fifth of a second how fast this one works, and the clock goes slower with it, down to a third. So a busy or old computer takes longer but keeps the same steps.
  A way of saying a step that takes longer goes on in its thread until the program ends, because the kernel cannot be stopped in the middle.
- **Memory.** Fusion keeps the solids of every step. With more than 24 MB of them only the last ones are read (`LARGE` in `lib.rs`):
  a design of 14 MB took over 13 GB before and takes 6 GB now.
- **One bad file** in an assembly is reported, and the others are shown. Missing part files are named.

## What cannot be edited after opening

The app has no such steps, so they come over as exact pieces or solids: flange and fold, thicken, a tapered coil,
boundary fill, fitted surfaces, patterns along a bent path and drafts from a parting line.
Surfaces without a volume are shown, but not as steps of their own.

Not in every case:

- **Coils** and springs become a helix and a sweep along it (`steps/winds.rs`). The section of a coil in Fusion stands in the plane through the axis (`Sweep.axial`), that of
  a sweep in SolidWorks square to the way. SolidWorks gives a helix with a hair of noise: its place and size are taken from the circle it is wound around.
- **Ribs and webs** come over if they run until they meet the part (`steps/rib.rs`). One that ends at a depth of its own is an exact piece.
- **Thin walls** are the setting of the extrusion or the turned step (`steps/thin.rs`). Two thicknesses above and below the sketch become two steps. What the setting cannot say,
  like unequal sides, is drawn as a wall in a sketch of its own. If SolidWorks does not name the thickness, each size of the step is tried.

Ellipses, parabolas, hyperbolas and splines in sketches come over exactly and can be edited.
SolidWorks keeps a whole ellipse as five points, and only these come out of the file: the ellipse is put back from them.

Not taken over at all: pictures on looks, and what "Assemblies" names.

## What a written file keeps

| | Fusion 360 | SolidWorks |
| --- | --- | --- |
| Other numbers in an opened file | yes, all else stays byte for byte | yes, all else stays |
| New file: parameters and sketches | yes | sketches on the three main planes |
| New file: steps | sketch and extrude (new body, one side) | one extrude |
| New file: a sketch with a text, an ellipse, a spline or a conic | one exact solid | one exact solid |
| New file: anything else | one exact solid | one exact solid |

Every written file is read back and compared before it is handed out. **None has been opened in Fusion 360
or SolidWorks so far**, because neither is at hand. Until somebody has tried, treat writing as unproven.

Some sizes in SolidWorks files cannot be changed in place, mostly the first one of a sketch: SolidWorks
measured it a second time, and `cadmpeg` writes only one of the two places. `change` then gives an error and
no file. In the ten samples 27 of 36 sizes can be changed. The example `sizes` tries every size of a file.

**After `change` the file has the new numbers but still the old solid**, in both formats. Fusion 360 or
SolidWorks has to rebuild the part. `open` trusts the stored solid, so it gives back the old shape. To go on
working here, keep the part in the app's own format and use `change` only to hand the file on.

SolidWorks counts its sizes anew in every step, so a name that is there twice needs its step: `D1@Sketch1`.
`app_exchange::names` lists them as `change` wants them.

## Building

The knowledge about the two formats comes from the `cadmpeg` crates, version 0.7.19, fixed on purpose.
Building `cadmpeg-ir` takes more than 5 GB of memory, once; after that it stays built. With `-j 1` it stays under 7 GB, and took two
hours on a busy computer. After a change in the app only the small crates are built again, in two minutes, if the
target folder is kept.

## Where things are

| File | What it does |
| --- | --- |
| `main.rs` | the program `cad-exchange` that the app starts |
| `lib.rs` | tells the formats apart, `open` |
| `sums.rs` | parameters and their sums |
| `sketch.rs` | sketches and their rules |
| `solid.rs`, `mend.rs` | the stored solids, and where components stand; fills faces that are missing, puts back seams that the formats leave out |
| `slit.rs`, `turn.rs`, `spline.rs` | draws a seam across a round face; turns a closed spline until it begins at the seam |
| `meet.rs`, `tip.rs` | gives edges of straight pieces the curve where both faces meet; draws a line to the point of a dome |
| `look.rs` | materials, colours and looks |
| `whole.rs` | assemblies |
| `steps.rs` | tries the steps and compares |
| `steps/places.rs`, `again.rs`, `thin.rs` | planes and axes by name; patterns and copies; thin walls |
| `steps/winds.rs`, `rib.rs` | coils and helixes; ribs and webs |
| `damage.rs` | whether a file is damaged, said in plain words when it does not open |
| `steps/measured.rs`, `went.rs` | extrusions measured on the solid; how bodies were turned and moved |
| `steps/piece.rs`, `apart.rs` | steps without a match as an exact piece; where two nearly equal solids differ |
| `mates.rs`, `joints.rs`, `parts.rs` | mates of SolidWorks, joints of Fusion, and the assembly they go into |
| `mesh.rs`, `unread.rs` | bodies of triangles as solids, from both formats; the blocks of a SolidWorks file, and splines that `cadmpeg` does not know |
| `steps/seek.rs` | finds planes and holes in the solid where a SolidWorks file does not name them |
| `write.rs` | `change`, `save` |
| `raw.rs` | the archive of a Fusion file, for changes without touching the rest |
