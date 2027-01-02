# The app: how it is built, and where it stands

The app follows a clickable concept of 82 screens, approved on 24 December 2026. It lies in `concept/` of the CAD app's own repository;
the copy inside Falkonda leaves it out. This file says how the real program is made after its model. Rules of the look and the behaviour: `concept/DESIGN.md`. Its words, sizes and colours are the
measure: when the app differs from the concept, the app is wrong, unless this file says why.

## What it is

One native program in Rust, drawn by the graphics card with `wgpu`, in a window made by `winit`. No browser engine, no
ready-made interface toolkit: an own small one gives exact control over look, speed and text. The kernel sits inside.
Linux (X11 and Wayland), Windows and the Mac. What only a Mac has (menu at the top of the screen, opened files, buttons of the window) is in `crates/app/src/mac.rs`; how Falkonda is built and tried there: `ecad/docs/notes/mac.md` in falkonda/falkonda. From Linux at least `cargo check --all-targets --target aarch64-apple-darwin` and the same with `x86_64-pc-windows-msvc` before a merge. Where the C of another package stops it, `CC_x86_64_pc_windows_msvc` and `AR_…` can name a script that only makes empty files.

## The parts

| Crate | Does | Knows nothing of |
|---|---|---|
| `app-ui` | tree of elements, layout (rows, columns, scroll, layers), text shaping and glyphs, icons, hit test, focus, animation; result: a flat list of things to draw | the graphics card, CAD |
| `app-draw` | puts that list and the 3D stage on the screen with `wgpu`; can also draw into a picture without a window, for tests | what the things mean |
| `app-doc` | the document: parts, steps, parameters, selections by name; undo; reading and writing files | screen, kernel calls |
| `app-stage` | the 3D stage as data: camera, triangles, edges, colours, what is under the pointer, filling flat outlines | the graphics card |
| `app-engine` | builds a document with the kernel on worker threads, reuses what has not changed, turns solids into triangles and lines | screen |
| `app-sketch` | the sketch solver | everything else |
| `app-cog` | whether gears hold: teeth, strength, worms, materials, and the smallest set for a torque, a ratio and a life (`docs/ASSEMBLY.md`) | everything else |
| `app-gear` | reads off the shapes of two parts how one drives the other: teeth, belts, racks, threads, cams | screen, kernel, the document |
| `app-board` | reads a circuit board of KiCad: size, holes, plugs, lights, buttons, heights, the real parts, whether it carries the mains. The only crate that uses Falkonda | screen, cases |
| `app-case` | works out a case around a board: posts, openings, lid, screws, slits, a place for a fan; checks it and says what repairs it; lists what is different on a newer board | kernel, screen |
| `app-cable` | how a cable, a hose or a pipe runs between two plugs: its way, its length, its bends, at every position of the joints (`docs/ASSEMBLY.md`) | screen, the window |
| `app-solve` | strength and heat of bodies that touch, are screwed together, swing or buckle: quadratic cells on a grid that the surface cuts, so no mesh is made; checked against published answers (`tests/known.rs`, `touch.rs`, `sway.rs`) | everything else |
| `app-flow` | air and water around, through and in bodies, and the heat they carry: boxes that the surface cuts, large whirls worked out, small ones damped by the scheme; checked against published answers (`tests/known.rs`, `tests/asked.rs`) | screen, document |
| `app-lighter` | makes a part lighter: finds what carries little, draws it as outlines of lines and arcs, cuts it, and checks the result with `app-trial`; checked against published answers (`tests/books.rs`) | the window |
| `app-make` | judges whether a part can be printed, milled, bent from a sheet or moulded: reasons, repairs, colours | screen, document |
| `app-differ` | what differs between two projects or two shapes, two people's changes put together, one change taken over | screen, engine, files |
| `app-trial` | turns what a part is asked (holds, loads, heat, flow) into a sum and the sum into an answer: weakest place, how far to trust it, colours | screen, kernel |
| `app-picture` | turns bodies, surfaces, light and camera into a scene for the renderer in `renderer/` | screen, kernel |
| `app-clip` | reads films (MP4, MOV) and sounds (MP3, WAV, M4A) of others: one picture of a moment, all of the sound | everything else |
| `app-sound` | plays the sound of a video and records a microphone, on every system | everything else |
| `app-film` | the words of a script for pictures and videos, and the command that makes their files | screen |
| `app-flat` | curved faces laid flat as patterns: seams, stretch, allowance, marks, and the files (PDF, DXF, SVG) | screen, kernel, the document |
| `app-nest` | many flat parts on few sheets, the way of the cutter through them, and its files (DXF, SVG) | screen, kernel, the document |
| `app-wood` | boards, the joints between them, cabinets and boxes out of a few numbers | screen, kernel, the document |
| `app-mould` | a mould around a part: direction, line between the halves, slides, pins, sprue, vents, trays, and the proof that it opens | kernel |
| `app-paper` | from bodies to a workshop drawing: views with hidden lines, sections, sizes, tolerances, frame; PDF, DXF, SVG | screen, kernel, the document |
| `app-puck` | reads 3D mice, on every system and without a driver; asks Linux for leave | everything else |
| `app-pad` | says whether a wheel or two fingers scrolled, and hears when two fingers are spread | everything else |
| `app-build` | how an assembly goes together: the order from what is in the way of what, the drawing of each step; PDF, page for the browser, pictures of a film | screen, kernel, the document |
| `app-chain` | tolerance stack-ups: finds the chain of sizes between two faces, adds it up (worst case, statistics, joints that turn), and the cheapest way to make it fit | screen, kernel, the document |
| `app-bring` | drawings of other programs as exact lines, arcs and curves: DXF (text and binary) and SVG; traces pictures into outlines | screen, sketch, kernel |
| `app-mesh` | reads STL, OBJ, 3MF, PLY and Collada; closes gaps, finds the round faces behind triangles, and writes solids as STEP | screen, the document |
| `app-robot` | reads and writes robots of simulators: URDF (also xacro), SDF, MJCF; turns them into assemblies and back (`docs/ASSEMBLY.md`, "Robots") | screen |
| `app-exchange` | a small program of its own, `cad-exchange`: opens and writes files of Fusion 360 and SolidWorks (`docs/EXCHANGE.md`) | the window |
| `app` | the program: window, keys, mouse, views, commands; a library too, for the combined program | |

`kern-script::Kernel` with `kern-occt::Occt` is the only door to the kernel. It already names faces and edges after the step
that made them, so a selection survives a rebuild.

## Rules

1. **The window never waits.** Everything that can take more than 2 ms runs on worker threads. A newer change ends older work.
   While a number is dragged, the last finished shape stays visible and new ones appear as they are ready.
   A file with more than 3,000 faces is shown while it is read: each body gets its triangles on the core that read it (`Order::eyes`, `Glimpse`), as finely as it
   stays, and stands on the stage without being picked (`Work::glimpse`) until the whole is there. Names and colours of large files come beside it (`App::name_later`).
   Springs, sweeps and lofts get a grid of triangles (kernel patch 0042, `occt-mesh/src/grid.rs`): a spring with a wire of 1 mm takes 0.09 s in place of 2.45 s and has a ninth of
   the triangles, one of 0.01 mm 0.18 s in place of a minute. `app-engine/tests/wires.rs` holds them to the exactness asked for, without gaps.
   Everything goes to the disk beside the window (`Worker::save`), settings too: a slow disk that has 400 MB to write lets even these wait for seconds.
   What was only just opened is written once, when it is there, and what takes long to write is written less often (`Kept::touch`).
2. **State, then picture.** `view(state)` makes the tree of elements; what an element does when it is used is a small function
   that changes the state (`Act` in `kit.rs`). No element keeps CAD data. The tree is made again only when something changed; nothing is drawn while nothing changes.
3. **One truth.** The document is the list of steps with their numbers. Script, step list, numbers on the part and the
   panel on the right all show and change the same thing.
4. **An error is an answer.** It names the step, says why in plain words and offers a number that works.
5. **Every button does what it says**, or it is not there yet. What a version cannot do is left out, never faked.
6. **Tests can see.** `app --shot name.png --size 1600x940 [--dark] [--do "..."]` draws a state without a window.

## Order of work

1. Frame of the program: window, look (light and dark), bar, tabs, tool strip, step list, right side, status line.
2. Stage: camera with Fusion's mouse, shading as in the concept, edges, picking, view cube, section, shadow.
3. Document and engine: the sample part from the real kernel, every number live, undo, saving and opening, STEP in and out.
4. Tools of the part: extrude, hole, round, chamfer, shell, pattern, mirror, move, bodies; then the sketch with its solver.
5. First version to install on Linux, then on Windows.
6. Assembly, drawing, script, export. Then test, print, mill, sheet metal, gears, scan, board, picture (Cycles), server.

## State

27 December 2026: the work of 24 and 25 December (text on faces, mirrored bodies, everything by keyboard, letter size, contrast, wording) and the case around a board are one program. It is under the GPL, with one kernel and one PartScript in the whole build. The branch `language` (848198c) is in it too, by way of PartScript.

**Tabs that another program draws** (27 December). `guest.rs`: a `Maker` makes tabs for files this program does not know, a `Guest` is one of them. Falkonda (the combined program, `falkonda/falkonda`) puts circuit boards in there; this program itself has no maker, and then nothing of it shows.
- The guest gets the room below the bar, and hands, keys and time in its own pixels. It draws into a texture, which stands in the place of the 3D picture (`Behind::Ready` in `app-draw`).
- The window, its tabs and the page with all projects stay ours: Ctrl Tab, Ctrl W and Ctrl Q never reach a guest. The search in the bar is the guest's own while it is in front.
- A guest that would lose something asks inside its own room. Closing the window asks those first and closes nothing before they agreed.
- Boards stand on the page with all projects beside the parts. A `.kicad_pcb` opened from a part still gets its case there; anywhere else it opens as a board, if there is a maker.
- **The page with all projects is there at once** (28 December, `view/home.rs`). `look_at_shelf` reads the disk on a thread and waits 40 ms for it at most; the page says "Looking for your projects" until it is done. Only cards in sight ask for their picture (`Pics::missed`, then `fetch_pictures`, three at once, one board at a time), so files of a project are never opened for it. The graphics card keeps 24 of them (`app_ui::scene::ROOM`, 3 MB each). Before that all were loaded at every start: 200 projects took 1.8 s and 660 MB there, and more than 256 ended the program, as a texture has no more layers. Now 300 take 0.2 s (software drawing, 4 cores). `Maker::recent` gives back what finds the files, as it runs on that thread.
- `app` is a library with a small program (`main.rs`). `Who` is the name, the version and what the desktop knows the window by.
- **The case leads** (`app-case/src/order.rs`). "Give it another size" and the places in an opened plug (`Case::wide`, `deep`, `high`, `Own::wall`, `along`) are wishes for the board. The case itself stays around the board as it is, so nothing is shown that does not fit yet. `order` says what the board has to change, or which number would work. "Change the board" gives that to the guest (`Guest::fit`); once the board is saved and fits, the case takes it over by itself (`has_followed`). Any other change of the board is offered as before. Without a guest the list stays, for doing it by hand. Such files are version 5.
- **Other ways to begin** (`Maker::starts`) stand at the left of the page with all projects, such as the lessons for a first board. `Maker::shown` hears of the first picture, and `app::run` gives a mistake back, for a program that watches over its window itself.
- **Which half shows** (31 December, `uses.rs`, `set::Uses`): 3D parts, circuit boards or both. Everything is always installed; what is not wanted is only not shown: first page, menus, search, guide, settings. `App::has_parts`, `has_boards` and `maker()` say it, and a new place that offers one of the two asks them. `Maker::told` brings what an installer was told; `Unsaid` from there means a new version over an older one, which always had both. Without it the very first start asks, with nothing chosen beforehand. The other half comes back with the row at the left of the page with all projects, in Settings, Parts and boards, or by opening such a file. Without a `Maker` nothing of it shows. Tests: `walk_uses.rs`.
- **OpenGL** is for computers where nothing else draws. On Linux the program goes there by itself, in the same start, if Vulkan finds no card or only the processor (`Gpu::for_window`); `WGPU_BACKEND` asks for one way only. It cannot read depths, so inner corners are not darkened there (`Gpu::plain`). It works from OpenGL 3.3 on: such cards have no compute shaders and no buffers that every shader can read, so the program asks for no more than the card has, and the colours and the bending go there as a picture (`Gpu::bare`, `list.rs` in `app-draw`). A test compares both ways on any card.
- **The start on old computers** (31 December, falkonda issue 77). Only the program for flat things is made before the first picture; the 22 for 3D (`Pipe` in `stage.rs`) are made when a picture needs them first, or one by one while the mouse rests (`Draw::warm`). To be such a computer: `VK_DRIVER_FILES=/none MESA_GL_VERSION_OVERRIDE=3.3 MESA_GLSL_VERSION_OVERRIDE=330 MESA_EXTENSION_OVERRIDE="-GL_ARB_buffer_storage -GL_ARB_compute_shader -GL_ARB_shader_storage_buffer_object" MESA_SHADER_CACHE_DISABLE=true`, two cores by `taskset`, and `--times`.
- Tests: `walk_guest.rs`, with a guest that only writes down what it is told.
- New versions of the whole program (`renew.rs`, since 28 December): a `Maker` can bring a `Renewal`, which finds and installs them. This program shows a sign in the bar, "New version 0.3.0", which comes only while nobody points up there, and gives way to its icon after "Later" or in a narrow window. What hangs from it (`Sheet::Ready`) tells up to four points of what is new, those under a heading that begins with "New" or "What", and restarts. Everything is on the page Settings, New versions. `Guest::at_work` can say what a restart would end. To restart, everything closes as usual (`go_close`), and only then the other version is put in place, so a board that is not saved is asked about first. Without a `Renewal` nothing of it shows. Tests: `walk_renew.rs`.
- Usage numbers (`counts.rs`, counted and sent by `ecad-count`): off unless somebody switches them on, and the page shows the message itself. As long as `ecad_count::ADDRESS` is empty the page does not show and nothing is counted. Tests: `walk_counts.rs`. To try it with a server of your own: `FALKONDA_COUNT_TO`.

**Standard parts** (30 December, file version 21). `app-doc/src/norms.rs` holds 28 families with the sizes of their norms (`FAMILIES`, `Family::make` gives all measures of a size), `app-engine/src/run/norm.rs` builds them. Each is a step, `Does::Norm`, whose origin is where it bears: heads look up from it, shanks go down. In an assembly each size is one part of the project that is used many times, so the parts list counts it; such a part is `Work::spare` and shows in no list, and is not written when nothing uses it. `app/src/asm/fitting.rs` reads a hole: all round faces on one axis, cut into stretches from the top down (`hole`), then `fit` gives a `Plan` with screw, washer, nut or insert, or says why nothing fits. `app/src/norms.rs` is the sheet, the preview and the change of a size later, which only swaps what a component shows, so joints and undo stay as they are. Sizes were checked against the norms; where makers differ (melt-in inserts, linear bearings, slot profiles) the usual ones are taken.

**Drawings, pictures and meshes as a start** (30 December). All come through `open_path`, so also by dropping a file on the window.
- DXF and SVG: `app-bring` reads, `sketch/bring.rs` shows them over the sketch until **Put it in**. Ends that touch become one point. Tried with 2,417 files from public
  test collections: 2,303 can be used, 114 hold nothing for a sketch (texts, 3D, empty), none stops the program. DWG comes through `cad-exchange` (`docs/EXCHANGE.md`), which gives the app a DXF of it.
- Pictures: a step of its own (`Does::Image`, file version 22), drawn on the stage, never part of the solid. Two points and a distance give its size (`base.rs`). The picture is
  in the `.cad` file, made smaller to 2,600 points if it is much larger than that.
- Meshes: `app-mesh` joins corners, turns triangles, closes all gaps and makes each connected piece a solid. `find.rs` looks for balls, cylinders, cones and rings, `step.rs`
  writes them, and the kernel checks every face; what it does not take stays flat (`held`). Up to 10,000 faces with round ones, else 4,000 flat ones, made coarser in steps.
  Tried with 89 public files: `cargo run --release -p app-mesh --example meshes -- files...` prints one line for each. Two of them become solids that touch themselves at an edge,
  and the kernel complains about those.
- Corners that lie less than a millionth of a millimetre apart are one (`export::join`), in the files for printing and in "The skin has gaps" (`check.rs`). Two faces of a bent
  tube reach the same corner on different ways, and the last digits differ.
- A surface is open on purpose, so "Closed" and wall thickness are not looked at for it (`check.rs`).
- What stands on a `through` element of `app-ui` lets clicks through as well, unless it does something itself (`Ui::takes`).
- The kernel wants outlines counter-clockwise. Turned the other way an extrusion fails with "The extrusion failed" and nothing else; `KERN_DEBUG=1` says more.
- The step holds the finished solid as STEP. The triangles stay only in memory (`mesh.rs`, `Held`), so unit and kind of faces can be changed until the app closes.
- Without a window: `cad-exchange open part.stl part.cad [mm|cm|m|inch] [flat|mesh]`.
- Not there yet: free-form faces from scans, texts of drawings.
**Holes at sketch points, pipes, inches, helpers, single copies** (31 December, file version 54 where any of them is used).
- `Hole.of` names a sketch; `Hole.dots` are the points that are left out, by drawing line and which of its points. `app-engine/src/points.rs` gives the points: lone points, and the middles of whole circles. `taper` is the whole angle, `small` says that the width is that of the narrow end.
- `tables.rs` holds 28 inch screws (`INCHES`, ASME B1.1, B18.3, B18.2.2, B18.21.1) and 32 pipe threads (`PIPES`, ISO 228-1, ISO 7-1, ASME B1.20.1). `screw` and `pipe` find one by its exact name, `screw_said` and `pipe_said` as people write it. A cone of an inch screw has 82°, not 90 (`Screw::cone_deep`).
- `Axis::Step` is an axis of a step `Does::Axle`, `Spot3` a point in space held by what it lies on: a corner, a middle, a point of a sketch or `Does::Point`. `run/helper.rs` works them out into `Built.axles` and `Built.dots`; `Does::helps()` is true for a step that adds nothing to the part.
- `Pattern.skip` and `Pattern.other` name copies by their place in both directions. `Other.own` replaces single numbers of the repeated steps, and the copy is then built anew instead of moved. PartScript cannot say that yet, so the written script tells it as left out.
- In the window: `helpers.rs` (what a click means), `view/helper.rs` (cards), `helpers` in `view/stage.rs` (what is drawn). Chosen points are `Sel::Spot`.
- Fasten: a hole says its screw by name, so `Site::known` also gives inch sizes and pipes. `Family::twin` is the family that does the same in the other system. Holes of files from other programs carry no name and are guessed in metric sizes only.
- Not there yet: drilling new inch holes from Fasten, pipe fittings as standard parts, taper pins as standard parts.

**Fasten** (30 December, no new file version). `app/src/asm/fasten.rs` only looks, `app/src/fasten.rs` acts and draws. Both read holes through `fitting::Field`, which can leave components out and knows from the Hole steps what a hole was made for (`Known`).
- After every change the assembly is looked at again beside the window (`fasten_tick`, result in `Asm::fast`): `Field::empty` gives all holes with nothing in them and a plan for each, `Field::stacks` every screw with its nut, washers and insert, whether it is just what its hole asks for, and what is wrong with it.
- Screws follow a changed part without anything being kept in the file: one that was just right before (`Fast::right`) and is not after a part was built anew gets the new plan. One that somebody set to another size was not right before, so it stays and is told. After opening a file nothing is known from before, then only the check speaks.
- Holes that nobody pointed at end where 3 mm of air follow. A hole through one part only is listed but switched off. Slots and holes narrower than 2 mm in one part, such as those of circuit boards, are left out.
- Where there is no hole `Field::bores` sends lines through all parts, chooses the size by the upper plate, looks for enough material around it, and the holes become ordinary Hole steps in the parts. The screws go in when these are built. `Work::links` ties the steps of the parts to that of the assembly, so undo takes both.
- Not there yet: screws in slots, a pattern of screws that follows a pattern of holes with new places (the check tells them as empty), tightening torques.

**Faces that are deleted or replaced** (30 December, file version 19). `Erase` and `Swap` in `app-doc`, `.remove(…)` and `.replace(by,…)` in the script, `kern-occt/src/heal.rs` in the kernel.
- There is no list of cases. The faces around the gap go on as sheets, everything is cut into cells, and a smallest cut through them finds which are full. So holes, rounds, bosses and groups of them need no rules of their own.
- Every face that stays has to be seen in the end. Only a new face may swallow one, such as the wall of a step that goes level.
- A sheet ends at the edge of the room it is given, and there it can leave a cut that ends inside a face. `clean` drops those; without it the body stays open.
- When the gap cannot close and only a part of a hole or a boss was picked, the card offers to take all of its faces (`Mend::Erase`).
- A free-form face beside the gap only goes on within its own surface, an upright wall along its lines. In the console `.replace` reads planes that look along X, Y or Z.
- `Del` on a face of a file from another program starts the tool, as no step made that face.

**Faces that are offset** (31 December, file version 37). `Push` in `app-doc`, `.offset(d,…)` in the script, `kern-occt/src/grow/push.rs` in the kernel.
- Rounds beside a moved face go along and keep their radius. Where a face meets others than before, `heal.rs` cuts space anew.
- A face that runs smoothly into a wall which stays, such as the round end of a slot, only goes together with it. Faces with a free form move only where no rounds are beside them.
- Moved faces keep the names of the steps that made them. `Pull` offers the tool for faces that no number moves.

**Curves where two things meet** (31 December, file version 41). `Meet` in `app-doc` with two `Party`, `run/meet.rs` in `app-engine`, `kern_occt::meet` in the kernel. The script writes what is led along it, not the curve.
- Lines of a sketch become walls that reach as far as the other side needs (`reach`), so two sketches may be far apart. The kernel then looks for the lines in which the faces meet.
- Lines, circles and ellipses stay exact. The rest is led back onto both surfaces, within 1e-7 mm, as one smooth spline.
- Of several curves the longest is the first. Those of one length go by their place, so the choice stays the same when sizes change a little.

**Lines in space of several kinds** (31 December, file version 43 where it is used). `Stop` has a `tie` (a `Tip`, its numbers then count from there), a `leg` and a `round` of its own.
- `route` in `run/curve.rs` splits the line where straight and smooth pieces change. A smooth run gets the direction of the straight piece beside it. A closed one begins at such a place.
- `Work::stop_at` in the window: ends first, then the axes through the point before, then the skin, then level with it. A point that is pulled over a corner on its way comes back to its height (`Tool.hit`).
- A trail of a curve is drawn as it is (`curve::drawn`). `app_engine::smooth` bends a straight piece beside a round one, so it is for projected lines only.

**Bridges between curves** (31 December, file version 42). `Bridge` in `app-doc` with two `Tip`, `run/bridge.rs` in `app-engine`. No kernel is needed for it: each kind of piece gives its place, direction and bend at its end exactly, and the bridge is one spline of the fifth degree through them.
- A pull of 100 % follows an arc of a circle where one fits: within 0.05 % of its radius for a quarter, and a straight gap becomes a line.
- `Tip.last` counts the ends in the order of the piece itself (`app_engine::ends` for edges).
- The kernel does not join a helix to other pieces. With `whole` it becomes a spline that stays within 1e-6 mm.
- A bridge does not use up what it begins at (`Work::unused`), unless `whole` is on.

**Faces that are divided** (31 December, file version 39). `Score` in `app-doc`, `run/score.rs` in `app-engine`, `.score(by,faces)` in the script, `kern-occt/src/score.rs` and `stamp.rs` in the kernel.
- The new edges are marked in the kernel (`KEPT`), so that cleaning up after a cut does not join the parts again. They stay through cuts, moves, copies and scaling.
- Each part has a name of its own (`Run::apart`): the one that reaches the old border keeps the name of the face, so steps after it still find it. The others are called by a number made of that name, the lines around them and the side they lie on. It stays the same while the lines move.
- In a script the parts have no name. They are found by their place, or by `area=` where several have the same middle.
- Lines of a sketch become walls that divide. A free end goes on straight (`led_on`) only if the kernel says that it ends inside.
- `Offset face` lifts or sinks a flat part alone, with walls of its own. That needs walls beside it that stand square to it.

**Another size in each direction** (31 December, file version 38). `each`, `sx`, `sy` and `sz` of `Move` in `app-doc`, `.scale([x,y,z],at=…)` in the script, `kern-occt/src/scale.rs` in the kernel.
- The shape stays exact: circles become ellipses, a ball a rational spline. Afterwards such faces are no cylinder or ball any more, so a thread or a size of a hole has nothing to hold on to there.
- Faces keep their names. `Knows::Pressed` leads a face back to where it was before its name is looked up.
- Bodies that are scaled together have one middle, so they still fit each other.
- In a sheet that is scaled so, the new thickness is measured, and its other lengths grow as much as that.
- A scale along the axes of the part is read from SolidWorks and Fusion files too, as far as it goes from the middle.

**Surfaces** (30 December, file version 20). `Filled::Skin` on extrude, revolve, sweep and loft, `Sheet`, `Thicken` and `Sew` in `app-doc`; `kern-occt/src/skin.rs` and `grow/thick.rs` in the kernel.
- A body with `Body::sheet` is a surface. It has an area, no volume and no weight. Tools that need an inside say so and point to a thickness.
- Copies of surfaces stay side by side, they are never joined. Joining them is what Sew does; when they close, the result is solid.
- A section opens a surface and doesn't fill it (`Item::cap`), so it has no thinnest place. In an assembly nothing runs into it. Prints, tests of strength, and fresh SolidWorks and Fusion files leave it out and say so. STEP keeps it, both ways.

**A chamfer by a size and an angle** (31 December). `Chamfer { angle, turn }`, file version 36, `blend_edges` in `app-engine/src/run.rs`.
- The kernel only knows two sizes. The second one comes from the angle and from how much the faces turn at the edge (`kern_occt::show::turns`, nine places along it), so it is right on slanted and hollow edges too. Where the turn changes along the edge it is refused and two sizes are asked for.
- `turn` measures the size on the other face. A script gets the second size as a number, with a note. If the edges of one step come to different sizes, the step cannot be written as a script.
- SolidWorks and Fusion: a chamfer by distance and angle comes in as one. The files do not always say which side is meant, so both are tried against the shape in the file.

**Corners and ends in sketches** (30 December). `app-sketch/src/corner.rs`; `sketch/reach.rs` and `Round` with `flat` in `sketch/alter.rs`. No new file version.
- A chamfer keeps the sharp corner as a point, with a helper line to both ends of the cut. The sizes sit on these, and the next chamfer is kept equal to them. Beside an arc the distance is measured straight. Corners at a free curve are refused.
- Extend follows a spline the way its last polynomial runs (`Curve::beyond`), at most one and a half times its length. The old part does not move.
- Split of a line: both parts share the new point and are parallel. A length, an equal length or a middle that meant the whole line goes on meaning it.

**Lines where a sketch cuts through** (30 December, file version 30). `Cast::Cut` ties a line to a face, with which of the places where the plane cuts it, and of how many.
`ties.rs`: `Cuts` takes the half of the body above the plane and finds the face of each new edge again by its surface, and by the nearest triangle where several faces
lie on one surface. More or fewer cuts than before, and the line says that what it follows is gone. A ball and a ring of one revolve have the same face name
(no border): the count and the place tell them apart here, but not in `place.rs`.

**Patterns in sketches** (30 December, file version 29). `app-doc` `Sketch.repeats`; `app-engine/src/repeat.rs`; `sketch/many.rs` in the window.
The copies are never solved: they are stamped into the finished drawing, numbered from 2^26 on by pattern, copy and thing, so
a number stays the same when the pattern grows. `Plan.sketch` has them, `Plan.drawn` not. In the window `Session.sk` is the drawing alone and
`know.full` the one with the copies; closed shapes come from the full one. A shape that is picked is compared by what its lines are copies of, so a plate keeps all holes
when there are more. At most 2047 copies in one pattern, 31 patterns in a sketch, 20000 lines. Texts are not repeated. SolidWorks and Fusion get the copies as ordinary lines.

**Moving in sketches** (30 December). `app-sketch/src/shift.rs`; `sketch/moving.rs` in the window. No new file version.
- Points that nothing else uses keep their number, shared ones and the origin stay and get a new one beside them. Quarters are exact and swap level and upright. At other angles one line gets an angle to the X axis and the rest is square or parallel to it.
- A copy takes its sizes from the original (`leader`). What follows the part can be copied but not moved.
- The bar of a sketch drops names of tools from `NAMELESS` when there is no room, never the tools.

**Texts in sketches** (30 December, file version 27). `Lettering` in `app-doc`; `lettering.rs` in `app-engine`; `sketch/text.rs` in the window.
- A text stands on a point, or goes along a line, a circle or any curve. Each letter stands straight, square to the line at its own middle, and is as wide as on a straight line.
- The lines of letters are not in the sketch. They get numbers from 2^27 on, made of the text, the letter and the line, and only `Regions` knows them. So the solver never sees them.
- `Regions.sets` says which closed shapes are the letters of one text. `lettering::whole` is the number that stands for all of them: a step that was made of a text keeps to it, whatever it says later. Use `shape::mark` and `shape::usual_marks` to remember what was picked, not `remember` alone.
- A wall along all lines of a sketch leaves letters out, unless there is nothing else.
- Round a closed line a text stands at its top or at its bottom, where its head is up, and says how high it may be if it is too long.
- Left out: other typefaces, SolidWorks and Fusion (it goes there as one solid), rules between letters and lines.

**Strips along edges** (30 December, file version 26). `Ruled` in `app-doc`; `ruled.rs` in the kernel, `ruled(...)` in the script.
- One strip for each connected run of edges, with its corners closed. The angle counts from the face beside the edge (the side with the fewest
  faces, or the other one), or from a direction, and leans outward from there.
- `Ruled::sew` joins it with the surface under the name of that. Only where all of its edges are open: an edge with three faces is no surface.
- A click on a face of a solid takes the edges it has now. Edges that come later are not added by themselves.
- In the script a direction can be anything; typed in the console it has to be X, Y or Z.

**Patches** (30 December, file version 24). `Patch` in `app-doc`; `patch.rs` and `plate.rs` in the kernel.
- A run of open edges is closed flat where it lies in a plane, by the surface around it where it is a hole in one, and else by the spline that bends least between its edges.
- `Patch::sew` joins it with the surfaces around it under the name of the first one. A closed one becomes solid.
- One click takes the whole opening (`opening` in `tools.rs`), but only the smooth run where another surface meets it, because the opening goes on there.
- Openings that are wound too far, or where the patch would fold, are refused.

**Smooth surfaces** (31 December, file version 49). `Span`, `Net`, `Match`, `Untrim`, `Rail` in `app-doc`; `run/meshes.rs` in `app-engine`; `net.rs`, `matched.rs`, `join.rs`, `patch.rs` in the kernel; `smooth.rs`, `joins.rs` and `view/checks.rs` in the window.
- A `Rail` is a line a surface runs to: edges with a `Joint` (touch, flow, bend) and a pull, or a sketch or curve. Only the first and the last line of a family can go over into a face; the lines between them count as touch.
- The lines of a net are sorted twice: by the window into both families (a line that touches only lines of one family belongs to the other), and by `standing` in the engine along the first line that crosses them. `Did::order` tells the script and the card.
- `Loft::a` and `b` make a loft a net of one family. Solid ones get lids from a patch.
- `Patch::odd` holds the edges that go over in a way of their own, `usual()` the way of all others.
- `Split::of` cuts with a sketch straight through everything. Trim surface is a `Split` with one side.
- **The checks change nothing of the part.** Reflection lines are the shader's mode 5: the eye and the lamps are fixed to the part, so only the normal moves them. For the colours of the curvature the check makes triangles of its own, because `bows` measures at their corners, and gives the stage its own back at the end (`check_off`). Joins come from `Occt::seam`, and from `Occt::between` for open edges of two surfaces.
- Limits, measured: a patch with equal curvature over a rim with rounded corners is up to 6 % off there, and says so. Reading back a typed `blend` or `patch` takes edges, no typed paths.

**Surfaces aside, longer, and as a knife** (30 December, file version 23). `Sheet::d`, `Extend` and `Split::with` in `app-doc`; `skin.rs` (`offset`, `extend`) and `cleave.rs` in the kernel.
- `Split` with a surface or a curved face cuts solids and surfaces; the surface stays. A flat face still cuts with its whole plane. The two faces of a cut lie in the same place, so those before the surface count as copy 1 (`Run::cleave`).
- `Extend` measures straight out from the edge. Faces keep their names, so a later step finds its open edges by the place they had before it (`rim_was` in `tools.rs` says which one a click means).
- Distances of `Sheet`, `Extend` and `Plane` may be below zero in the window (`num.rs`).
- A surface that ends inside a body is refused with the place and the way out. All faces of the knife have to look to one side.

**Meshes that stay meshes** (31 December, file version 50). A body that is only triangles is an ordinary `kern_occt::Body` with one face, no edges and `body.mesh()`.
Repair, fewer triangles, smoothing, joining and measuring are the crate `kern-mesh` of PartScript; its cuts are Manifold (`manifold-rust`).
- `Does::Meshed` (`Netting` says which of the five tools), `run/meshes.rs` in `app-engine`, `app/src/nets.rs` for cards, marks and what is measured beside the window.
- A file kept as a mesh is a `Does::File` whose data begins with `steps::MESH`, then one line of `kern_mesh::pack` for each body (`File::is_net`). `mesh.rs` opens a
  file as a solid if nothing is lost by it, else as a mesh. With `cad-exchange` the word `mesh` does the same.
- Every step that needs faces or edges refuses a mesh by itself and says why (`net::plain` in `kern-occt`). A mesh with holes has no inside: `sheet` is true, and it is
  neither joined nor cut before it is repaired.
- When a solid meets a mesh, the result is a mesh. All of a mesh is one `Pick::Face`.
- The script writes such a file as `.obj`, which `load` reads back as a mesh.
- Repair was tried with 290 broken files of Thingi10K: 279 are whole after one step, 11 are closed and say what is left. The files
  are not ours to give away; the example `meshes` of `kern-mesh` prints one line for each file it is given.
- The guide is `docs/guide/meshes.md`: change it together with the buttons.
- Not there yet: colours of a mesh, painting a region of it, sculpting (not wanted).

**The tool is called Fillet** (31 December), because that is the word people know from other programs. Its id, its key, its step in the file (`round`) and
`Does::Round` keep their names. The search finds it under "round" too. A step that an older version named "Round" or "Round 2" gets its new name when the file
is opened (`Part::fillets`).

**Only the edges that were picked** (31 December, file version 45 where it is used). `Round::ends` and `Chamfer::ends`, in the script `chain=False`: the strip ends
where the picked edge ends, also if the next one goes on smoothly. The switch is only there if there are such edges (`Work::goes_on`).

**Rounds that change their radius** (30 December, file version 18). `Round::vary` has the radius at the end, those between with their places in percent, and `soft` (a monotone curve that is level at the ends, in place of straight pieces). In the script `.fillet(r,sel,to=…,ease=True)`.
- The kernel makes them by itself (`kern-occt/src/swell.rs`): exact arcs across, along the whole smooth run, without cutting. It works beside flat faces, upright walls of any form and cones; two of them cannot meet in one corner. The own way of OCCT-Rust ignores radii between the ends, without an error.
- The start is the lower end, else the left one, else the front one. `kern_occt::courses` tells the runs; arrows and labels stand on the one that was picked last (`app/src/rounds.rs`), all others have the same sizes.
- A run that comes back to its start ends with the radius it began with, so its card has no end (`app-engine/src/vary.rs` makes one law for each kind).
- When it is too wide the card says how wide the widest place can be, without a button: which number that is, the person decides.

**Smooth rounds** (27 December). The card of Fillet has the choice "Constant, Smooth, Variable" (`Round::smooth`, in the script `.fillet(r,sel,smooth=True)`). Smooth ones start without a jump in curvature; their number is how far they reach from the edge into each face, not a radius. Files with one are version 4 (3 came with pictures).
- They run along lines and arcs, on blocks, pockets, bosses and cones. They also go all around a flat face with upright free-form walls (kernel patch `0025`): the rim of a block with smooth upright edges or of an ellipse, the floor of such a pocket, the foot of such a boss. How far they reach is limited by the tightest bend of the outline. Not yet: along other free-form walls and where two pipes cross; the step then says that it does not work.
- Where three of them meet they end on one smooth piece, at square corners (kernel patch `0024`) and at any others, also with unequal sizes (`0026`). Where outside and inside edges meet in one corner there are fine lines, and the card says so.

**A case around a circuit board** (27 December). Open a `.kicad_pcb`, or "Case for a circuit board" on the home page, which is there with and without projects. From that button the case gets a project of its own; an opened or dropped file goes into the open project. The step is `Does::Case` (`app-doc/src/case.rs`); files with one are version 2, all others stay version 1.
- Case, lid and printed buttons are bodies of one step (`app-engine/src/run/case.rs`). Each piece is numbered after the hole or part it belongs to, so work on its faces survives a changed board.
- `Fit` (`app-case`) counts from the middle of the case; `Fit::off` says where the middle of the board is. A side where a part stands out over the edge gets more room, the others stay close.
- The pillars of the lid keep 0.6 mm away from its holes (`keep_clear`). One without a screw moves to the nearest free place in its corner of the board, also away from parts, and goes only if there is none. One with a screw never moves: it gets thinner, and if that is not enough the card says so.
- The app looks at the file every 2.5 seconds. A newer board waits for "Take it over"; what changes nothing about the case is only drawn. A missing or broken file does no harm: the case keeps the board it knows, and boxes stand for the parts if the models are not at hand (`app/src/cases.rs`).
- Export for a printer lays each body on its best side, next to each other.
- On a board with the mains (told by `ecad-isolation`) nothing opens above live screws, light holes begin switched off, and the first note says what is dangerous. We never say that a case is safe.
- Tried on eight boards. Never printed yet: the fits (0.4 mm around plugs, 0.2 mm at the lid, the bores for inserts) are from tables, not from a printer.
- The grips of USB-C and the round power plug come from the concept. Those of the other plugs are what cables usually have; every opening can get its own room.
- In the script a case stands as `load("….step")`: its form is finished, its numbers are changed on its card. There is no export yet that hands the script and this file on together.
- Left out on purpose: slots for air, clear rods over the lights, moving a plug on the board from here. A board that is not a rectangle gets a box around it, and the card says so.
- What the foot of the stage offers ends with its reason (`tell_until` and `tell_done` in `app.rs`): "Undo" goes with the next change of the part, "The board file changed" once the card is open. The sketch still uses plain `tell` for its "Undo".
- To look at a board without the app: `cargo run -p app-board --example facts -- board.kicad_pcb`. The script of `--do` can `copy` one file over another, `write` an export and make a case in a project of its own with `board`.

Everything of the table "In the app" works and has tests that use the program like a hand at the desk.

| Area | In the app | From the concept, not there yet |
|---|---|---|
| Part | extrude (filled or as a wall along lines, beginning anywhere), revolve, sweep, loft, project a sketch onto any face (lines, engraved, raised), rib (single or as a grid), block, cylinder, cone, ball, ring, hole (12 metric and 28 inch screws, 32 pipe threads, inserts, sunk, tapered, on a circle, at all points of a sketch), thread, round, chamfer, shell, draft, delete face, replace face, pull, pattern, mirror, move, combine, split, plane, axis, point, text on faces, several bodies | thicken, patch, sew |
| Sketch | lines, rectangles, circles, arcs, slots, ellipses, splines, conics, texts, chamfers, trim, extend, split, offset, move, copy, turn, scale, mirror, patterns, rules, sizes with sums, projecting edges, faces, other sketches and curves in space (P), regions | offsets of free curves, snapping to corners of the part while drawing |
| Numbers | parameters, sums, dragging and typing everywhere, the shape follows while typing, table of variants | |
| Script | the part as text, typed lines and questions | rules of a sketch have no words in the language, their sizes stand in a remark |
| Looking | section with hatch, sizes and thinnest wall; measuring; checks; "Watch it being built" | measuring while Alt is held |
| Pictures | real light, 16 surfaces, 5 ready looks, a face with its own surface, blur, see-through and A4 files, videos with scenes, words and parts that come apart, also from a script, on an NVIDIA card if there is one | Intel and AMD cards, more surfaces, own labels, several lamps put by hand, sound |
| Files | own `.cad`, DXF, SVG and pictures into a sketch, meshes (STL, OBJ, 3MF, PLY) as solids, STEP in and out, with sizes and tolerances (AP242), STL, 3MF, GLB, USDZ, one page for any browser (turn, cut, measure, pull apart, move, notes), pictures, Fusion 360 and SolidWorks; FreeCAD, IGES, DWG, Rhino, Parasolid and ACIS in (`docs/EXCHANGE.md`), robots as URDF, SDF and MJCF | |
| Program | home, search, all tools, keys that can be moved, light and dark, processor or graphics card, number of cores, catching of mistakes | updates, server for teams |
| Assemblies | parts, boards and sub-assemblies, rows, circles and mirrored copies, another part in place of one, eight joints, dragging, contact, overlaps, poses, pulled apart, parts list, gears, belts, racks and cams (`docs/ASSEMBLY.md`) | joints of other programs |
| Milling | 2.5 and 3 axes from one or both sides, drilling, seven machines, a simulation of the finished G-code | tapping, a fourth axis, turning, clamps of other kinds, tried on a real machine |
| Other areas | | test, print, sheet metal, gears, scan, board |

**Package:** `dist/`, made by `packaging/linux/package.sh` from the program that passed the tests. It holds both programs. It needs
glibc 2.43, so an older Linux needs a build on an older system. Before it goes to anybody else: the licence text of the
kernel and an offer of its source, safe updates (`concept/DESIGN.md`, section Updates), a name, a maintainer's address.

**Tried in the real window** (24 December, test desktop, NVIDIA and Intel; first picture 0.8 to 0.9 s after the start): home page, projects,
the sample, picking a face and typing over its number, parameters, undo, holes by click, extruding, a sketch on a side face,
typing with the part following, the film to its end, the section, the export with the desktop's own file dialog, light and dark,
moving, resizing and maximising the window. Everything newer was only used without a window (`--do`, `--shot` and the walks).

**Tried on real cards** (27 December, by script, without a window, on an RTX 3050 and an Intel UHD, 1920 × 1080): the pictures are practically the same on both. A picture of the stage takes 6.6 ms
on the NVIDIA and 15.2 ms on the Intel card. Start: 0.18 to 0.36 s, and 2 s when the NVIDIA card slept (see "Which graphics card"). No use of the processor while nothing moves.

### How the newer things work

- **File** stands at the left end of every bar and "All tools" at the right end of the tools, the same as beside a circuit board (`App::file_menu`).
- **The bar of tools** (`table::strip`, `Has` and `Work::bar_ready`): a tool stands there only while it finds something to work on. A sketch has a bar of its own.
  Project, Curve and Rib are never in the bar of the part: they are in "All tools", in the search, on their keys and beside a picked sketch. With a tool in the
  hand the bar stays as it is, so nothing moves away under the pointer. A new tool goes into `STRIP` with what it waits for, and into `ASIDE`.
  "All tools", the ring and the search show every tool in a group by what one wants to do (`GROUPS`). What can not start yet is fainter there and says what it waits for (`table::lacks`).
  Names are those CAD designers know from SolidWorks, Fusion and Onshape (Sphere, Flat pattern, Coincident, Revolute), never made-up easier ones; the everyday word goes into the words for the search and into the tip.
- **Random hands** (`walk_wild.rs`): presses, types and drags at random on every card of `walk_cards.rs` and on the pages (`PLACES`, `ONLY="at "` for these alone), and says the shortest list of steps after which something went wrong. A few run
  with the other tests. Longer: `WILD=0..500 STEPS=80 cargo test --release -p app --lib walk_wild::hunt -- --ignored`, again: `PLAY="card|step; step" ... walk_wild::again`, hurt files: `FILES=0..2000 KIND=step ... walk_wild::files`. A window that
  stands still for more than 5 s counts as wrong, the kernel at work in the background only after 120 s (`Script::held`).
  So does a change that was begun (`past.begin`) and not ended or cancelled when no hand holds anything: all that follows would become one step back with it, and collisions are looked for without end.
- **A digit typed on the stage** (`App::key`) opens the number that says most about what is picked, and the panel with it. While the materials are open it goes into their search; with other sheets over the panel it does nothing.
- **Cables and components** (`asm/cables.rs`, `fit_runs`): a run knows the components by their number in the list when it was laid. When one is taken out or comes back among them the runs go, and are laid again.
- **A view of one's own in a window that gets narrower** (`App::sized`, `Flight::wider`): it shows as much from side to side as before. Not on a page with a picture, which is framed there.
- **A step that does not fit** (`Work::stuck`): the part has no shape of now, only the last one that worked, shown pale. A page that needs the shape shows `right::broken` instead: the reason and
  a button to the step. Its `*_busy` must not wait then. Export says it too, for it saves what is shown.
- **Small windows:** when the tabs need more room the search gives up 150 px, then all tabs but the one that is on lose their cross (`view/bar.rs`, `slim`). Dots in a colour of their own have the rim `Theme::edge`, so that black shows on dark panels.
- **Flat or not** (`app-engine/src/cutout.rs`): `Care::Raised` is said in Nest when something stands on a plate, as it would be cut off; below 0.55 of thickness times area it is no plate at all.
- **What each tool makes** (`walk_heavy::each_tool`): how long it takes to make and to draw, and how many triangles it has, for every card. `ONLY="thread 2"` takes one.
- **Large parts** (`walk_heavy.rs`): 100 to 900 holes, 200 steps, 300 bodies, 200 screws, sketches of up to 400 lines (`LINES=1500` for more). It prints what building, pointing, turning, picking, pulling and saving take: `ONLY=sketch cargo test --release -p app --lib walk_heavy -- --ignored --nocapture`, with nothing beside it. 31 December, 4 cores: 900 holes 9 s and 200 boxes on a plate 13.5 s, both in the kernel; every movement of a hand below 10 ms.
- **Letters** (`app-ui/src/font.rs`, `crates/app/assets/fonts/`): Ubuntu Sans and Ubuntu Sans Mono lie in the program, so it looks the same on every
  computer. The concept uses Sofia Sans; it may take their place later.
- **Script** (`app-engine/src/script/`, `crates/app/src/script.rs`): `write` turns steps into lines with their live numbers, `read` turns a typed line
  into a step or answers a question. `pick.rs` finds words for edges and faces. Every test of `app-engine` also runs the script it gets
  and compares volume and surface of every body (`tests/common/mod.rs`; `SCRIPTS=1` prints them). A typed blind hole
  gets the tip of a drill, which the language does not have. `.offset`, `.scale` and `.section` have no step.
- **Edges of the part in a sketch** (`app-engine/src/ties.rs`, `crates/app/src/sketch/edges.rs`): a tied line is worked out anew from its edge before the
  sketch is solved. It lets go with "Let go of the original". Since file version 35 every edge, cut or line comes as one exact piece: `kern_occt::show::way`
  gives the exact form of an edge, a tilted circle is an ellipse, a spline keeps its poles. Where walls cross, the kernel has a spline through a great many
  places; that becomes one with fewer poles, at most 0.00001 mm away. The row of arcs of older files stays one and goes on following (`tests/old/arcs.cad`).
  An ellipse keeps its axes when it changes, a trimmed one the places of its ends along it. An ellipse can become a circle, but a circle no ellipse:
  then the line says that what it follows is gone.
- **Project** (`app-engine/src/run/project.rs`, Shift P): a line is found exactly, by cutting a thin wall that stands on it out of the part; only the faces that nothing
  stands before get one. A floor of an engraved or raised shape is the part itself, moved along the way of projecting, so its form is that of the face.
  It goes to the side the sketch is drawn on if the part is there. A sweep can follow projected lines. Limits: the lines do not divide a face, and with "Onto"
  a shape goes on over the edge of the chosen face. `coils.rs` draws the lines, `smooth` rounds them for the eye only.
- **Walls** (`app-sketch/src/wall.rs`): `thin` on an extrude or a revolve. The outline is exact: lines and arcs are moved, corners meet in a point up to
  ten times the thickness and are round beyond that, crossings are cut out of the arrangement. A free curve gets a spline fitted to its offset. Each
  side knows its line and its flank (`Flank`), so rounds and holes on a wall stay when the sketch changes. Inside and outside go by the way the lines run;
  where lines branch there is none, and only the middle works. Draft does not work on walls along free curves, the kernel tilts flat, round and cone faces only.
  In SolidWorks and Fusion files a wall is one exact solid.
- **Copies of free curves** (`app-sketch/src/beside.rs`, file version 33): `Entity::Beside` is no spline near the right places but the places themselves,
  `base + r * normal`. It shares the points of its original, and its distance `r` is its only unknown, so a copy costs the solver one number and is always
  exact. `follow_bases` hands on a new shape of the original (more points, another end). An end is level with the end of the original, or lies on another
  line. Where a sharp outer corner lies beyond the end, a straight line leads there. For outlines and solids `wall::along` makes a spline of the fifth
  degree of it, nowhere further off than a hundred millionth of its size. A distance at which the curve would turn back or cross itself is refused.
- **Equal curvature** (`ConKind::Curvature`, `Wish::Bend` in `app-sketch/src/wide.rs`, file version 34): direction and bend at a common end, for any two
  of which one is a free curve. A spline through points gets a handle and a third point there (`Recipe::Through { bend }`), which sets its second
  change. The end spans are then of the fourth or fifth degree, and inside the bend still goes on over every point. Where the rule is new, only the
  end of the second curve gives way (`System::bent`), so nothing else in the sketch moves. Without a common end, or with that point let go, a
  tangent is left (`part_ways`). The comb is `crates/app/src/sketch/comb.rs`; it draws only and is not kept in the file.
- **Ribs** (`app-engine/src/run/rib.rs`, `app-sketch/src/rib.rs`): the lines run on by themselves, then a slab is made that is far too large, the part is
  taken out of it, and only pieces next to the lines stay that do not reach past the part. So a rib never fills the next room behind a wall, and one
  without hold is refused. Draft makes it thicker towards the part. `rib_for` in `tools.rs` looks with rays where the part is and picks the way it grows.
  A script, a STEP, a SolidWorks and a Fusion file get its finished shape.
- **Surfaces** (`app-engine/src/run/surface.rs`, kernel `skin.rs` and `grow/thick.rs`): a body may be a sheet (`Body::sheet`): no volume, `amount` gives its area.
  Extrude, revolve, sweep and loft leave one with the result `Blend::Skin`, along the lines of the sketch (`threads`: rows of lines, where they branch it is
  refused). `Sheet` copies faces, with names of its own, or fills shapes. `Thicken` is exact: every face becomes its own offset, corners are met by cutting the
  offset faces with each other, and the rim walls stand square on the surface; where that is not possible they lean until they meet. With the result New the
  body keeps its name. `Sew` joins at common edges and makes solid what is closed. A cut and an overlap work on surfaces, joining does not, and rounds, shells and
  drafts are refused with "Give it a thickness first". Prints, trials, SolidWorks and Fusion files leave surfaces out, STEP takes them both ways.
  `Extend` and `cleave` (split with a surface) are there too. `patch` closes openings, `ruled` puts strips on edges. Limits: a way with sharp corners cannot carry a line.
- **Curves in space** (`app-engine/src/run/curve.rs`, `crates/app/src/curve.rs`, Shift W): one step that is only a way (`Way`: the path, which side is up,
  and which way is out). A helix and a spiral are exact in the kernel, also on a cone. A line through points is one cubic spline whose bend goes on over
  every point, with spans as long as the points are apart; straight ones may have round corners. Numbers are measured from the plane or face it stands on.
  A sweep follows it with a wire, a tube or a sketch. `put` moves the sketch: its zero goes to the start of the way, its x points outwards (helix)
  or lies level. `axial` (31 December, file version 44 where it is used) lets the shape stand in the plane through the axis of a helix (`curve::upright`),
  exactly as it is drawn: the kernel then carries that plane along. A cone leaves it out. The window switches it on (`Work::lay`) for a sketch that is
  drawn through the axis. Closed ways out of plane turn an outline that is not round; the kernel spreads that evenly, but only where no corner is sharp.
  SolidWorks and Fusion files get what was swept as an exact solid. Limits: no rules between points, no curve on a face or from two sketches yet.
- **Curves from a formula** (`app-engine/src/run/formula.rs`, `Bow::Formula`): the sums are texts (`Step::laws`), not numbers, because `t` in them runs and is no
  parameter; `sum_names` leaves it out, and no parameter can be renamed to `t` where a formula uses it. The line is a cubic spline over the length of the way,
  not over `t`, so a formula may be fast here and slow there. It is never more than 0.0001 mm away, measured at places in between. First places are put in
  until the way hardly turns from one to the next; where it still turns within a hundred-thousandth of the length there is a corner, found by halving, and the
  spline ends there. Jumps, a curve that runs away or one that stands still are refused with the `t` where it happens. `exp`, `ln`, `log`, `sinh`, `cosh` and
  `tanh` are there for all sums; the script language does not have them, so a sum with one of them goes there as a plain number.
- **Threads** (`app-engine/src/thread.rs`, `crates/app/src/coils.rs`): normally only drawn, as a thin line on the crest. "Cut the real thread" cuts a groove
  with the profile of ISO 68-1. The kernel can only cut a groove out of a plain shaft if it leaves the end at certain angles from the seam
  of the round face (`examples/turns.rs` measures which). So good angles come first and others follow; if none works, the step says so and offers to only draw it.
- **Section** (`cutting.rs`, `app-stage/src/slice.rs`): it opens through the middle and always takes away the half before the eye. "See the other side" takes the
  other half and goes round to it. A circuit board in its case is cut as well (`Stand::opened` in `cases.rs`): its cut faces have the colour of the thing and a line
  around them, without hatch (`Item::cap`), because hatch stands for what is made here. The skins of a board have gaps between colours, so they are cut
  together as one (`Read::loose`). Moving the cut takes about 3 ms with a full board (up to 10 ms for a level cut). `Cutting::cut` keeps 0.0002 mm
  more than is told, so that a floor exactly at that height is seen as a floor instead of flickering against the cut.
- **Variants, one part in many sizes** (`app-doc/src/part.rs` and `sizes.rs`, `app-engine/src/family.rs`, `app/src/variants.rs` and `view/variants.rs`, `sizes.rs` for `cad-app sizes`).
  A row (`Variant`) holds only what the rows differ in: numbers by name (a parameter, or a size of a sketch that has a name), steps that are off, the material. The part
  itself always is the row in use: `App::change` ends with `Part::keep_named`, so whatever is changed anywhere goes into that row, and nothing has to know about rows.
  **Rows have two numbers.** The place in the table is for the window; `no_of` gives one that stays when others move or go, and assemblies (`Comp::row`, `Setup::rows`) only keep
  that one (`row_no`, `size_no`). As long as nothing was moved or deleted both are the same, so older files mean what they meant. File version 74 is written only if a row uses something new.
  A step that stands on one that is switched off is `Waits` in the engine, and `Built::left_out` tells it from one that waits for a mistake; `failed()` counts only the second kind.
  `family` builds the first row alone, because it makes what all share, then the others on all cores, each on a thread with 64 MB as the kernel wants it. Thirty sizes of a plate with a boss
  and round corners against thirty single parts, on 4 cores: 1/11 of the time when only the boss differs, 1/3 when every number differs, because then no step can be used twice and
  only the cores are left to win with (`cargo test -p app-engine --test family -- --ignored --nocapture`).
  A change works out only the rows it is about: `Table::was` is the part of before, and if one row of it still comes to the same part, all others that say the same are right too (`good`).
  What changes outside of the part has to call `rows_forget`.
  The table makes only the rows in sight. A list on a drawing (`SIZES`) is filled while the drawing is open; masses come into it when all rows are worked out.
- **Which graphics card** (`set.rs`, `sleeper.rs`): "Automatic" takes the fast card unless it sleeps while another one is awake (Linux, NVIDIA). Waking it, or only asking
  it for its name, took 2 seconds at every start, so its driver is then hidden from the program. Programs that we open do not inherit that.
  Chosen as "The fast card" it takes over at once (`Win::woken` in `window.rs`): the driver is shown again and everything between the window and the card is made anew,
  the old surface first, because two drivers must not hold one window. If that fails, a question with "Restart now" comes at once (`card_needs_restart`), and the settings keep the button.

### What takes time

- **The guides in the window** (`manual.rs`): `F1`, the book in the bar, "Guides" on the first page and the search open them, and `F1` picks the one for
  what is being done, or for the tool in hand (`page_of`). A test holds each tool and its key against the guides `tools.md` and `sketches.md`: a new tool needs its row there. Their words are the files in `docs/guide`, so GitHub shows the same. The program around this one adds its own
  (`Maker::guides`). What stands in bold in a guide has to be the name of a button; a test looks for it in the source. What only makes sense
  on the web stands between `<!-- web -->` and `<!-- window -->`. When a button gets another name, change the guide with it.
- **The films in the guides** (`docs/guide/images/CHAPTER/NAME.mp4`, `.webp` for GitHub, `-still.webp`) are filmed by `tools/films` from the words in
  `docs/guide/scenes.txt`, with the same words as `--do` (`shot.rs`; `film`, `eye`, `go`, `tap`, `glide` are for films, `lens.rs` moves nearer). When a page changes its look, film
  its scenes again: `cd tools/films; cargo run --release -- FALKONDA CHAPTER/NAME`, with `--draft` first for a quick sheet. The guide window shows no
  pictures, so the words have to be complete without them.
- **A bar is full only when the work is finished** (`going.rs`). If nobody knows how much is left, a line moves, with what is done now and for how long. Where the share is
  known but one step may take long (building, files of other programs), the line moves in what is left.
- "Report a problem" (`tells.rs`, in the search, About, and after a fault): a page that shows word for word what goes along and opens the filled-in form on GitHub. The
  program sends nothing. The address and the taking out of private things are `ecad-tell` in `../ecad`. The picture of the window (`Want::Snap`) goes into a file, and the
  person drags it into the form. A board in a tab asks for the page with `Wish::Problem`, and says with `Wish::Fault` that something went wrong beside its window.
- `App::long("Reading …")` says something for as long as its answer is held, so a message no longer goes away before the work does, and a crash ends it too.
- A picture is not done with its last pass: the noise goes out, then the file is written. A film is put together and written. Each has its own words (`Saving::phase`).
- The line asks for 25 frames a second and leaves the rest to the work; with "Less motion" only the seconds go on.

### Pictures

The page "Picture" shows the part in real light (`crates/app/src/picture.rs`, `view/picture.rs`). Ways to it: the button beside the cube, "Go on
with", the export "A picture" and the search. What is chosen there is `Pic` in `app-doc`: it belongs to the part and is saved and undone with it.

- **The renderer** is [Falkonda-render](https://github.com/falkonda/Falkonda-render), taken in as source in `renderer/`, so that the app builds from one repository. `app-picture` turns bodies, `Pic` and the camera into its scene. It runs on its own threads.
- **The graphics card** (NVIDIA, from 2018) renders if there is one, switched under Settings, Speed. The renderer makes it ready in the background, which takes up to a
  few minutes the first time, and the processor renders until then. Then both work together, and the card also takes the noise out. It is held only while the page is open or a file is being made (`App::pic_card`), for a card that is held cannot sleep.
  More about it: `docs/CARD.md` in the renderer.
- **White paper is laid below at the end** (`app_picture::finished`), as if the see-through picture lay on a white page. A lit floor never gets that white,
  and `Floor::Shadow` with a coloured backdrop shows a bright band where the floor fades out. That is a flaw in the renderer: mending it needs the
  recorded pictures of the original Cycles made anew (`tools/studio-reference.sh` there).
- **A photo as light** (`app_picture::photo`; the light "Photo", or a photo dropped on the page): JPEG, PNG, HDR or EXR. It is made 512 x 256 and just as bright as the
  other lights, and lies packed in the project (0.3 to 0.5 MB, file version 6). One that is not twice as wide as high is half of the room, and its mirror picture the other half.
  What is white in a JPEG or PNG gets up to 8 times as bright, for a photo cuts off lamps and windows. The renderer reads it from a file in the temporary folder.
- **Brightness** is only how the picture is developed, so it changes at once.
- **The stage and the picture have one camera.** The picture lies in the middle of the stage, and the opening of the stage's camera is worked out so that both
  show the same there. So picking, the cube and turning work as everywhere. Views are kept for the picture (`Spot::h`), not for the window.
- **Changes are quick** because `Set::update` only tells the renderer what is different. Small pictures are made one after the other when the large one can be
  looked at, and not at all above 600,000 triangles.
- **Files**: 64, 256 or 1024 passes at most. Places where no noise can be seen any more get less (`app_picture::noise`): measured, a third of the time.
- **How long a file takes** (`App::pic_takes`) comes from the last passes on the screen, numbers measured on one laptop (`thought`), and how it went the last time for the same quality
  on the same kind of device (`paces` in the settings).
- **The guide** (`guide.rs`, button "How to") shows the words of `docs/guide/pictures-and-videos.md`, so they are written once. A test looks for every button
  that its steps name: change the guide together with the buttons. Its pictures are made with `--do` and the sample part.
- **While a part is turned** the renderer makes coarse pictures and takes their noise out, as fine as the machine can do about ten times in a second. How fast that is:
  `cargo run --release -p app-picture --example drag -- <mesh> <folder> 1140 641 [card]`.
- **Videos** (`Reel` in `app-doc/src/reel.rs`): either the name of a ready film, whose scenes are made anew from the part each time (`app_picture::reel::ready`), or scenes changed by hand.
  Cameras are said against the part (turned, tilted, how near), so a film still fits after the part has changed. `Plan::at` gives everything for one moment; the stage and the file use the same.
  The part that is seen whole stays whole: the camera is fitted at both ends and goes back on the way if it must (`Plan::bulge`), and keeps clear of the words.
  How bodies come apart is found by looking along each axis at who lies above whom (`apart.rs`). Words are laid over the finished pictures (`letters.rs`), with a veil only where they could not be read.
  In the window: `crates/app/src/reel.rs`, `view/reel.rs`. As soon as the part is turned by hand the stage leaves the film, and the scene can begin or end there.
- **From a script** (`crates/app-film`): the words `film`, `scene`, `look` and others are those of a host of PartScript (`World`), so the language knows nothing of the renderer.
  `cad-app film part.kern` runs a script and makes its files; `cargo run --release -p app-film --example film` is the same without the window and quick to build. The words are in
  [guide/videos-from-a-script.md](guide/videos-from-a-script.md).
  The line below the script knows them too (`Studio::over`, `App::run_line`): it opens the page for pictures and changes what is chosen there, as one step to undo.
  `said.rs` is the way back, from what is chosen to the lines; a test runs the lines again and wants the same `Pic`. Colours of single faces, a colour of one's own
  and a photo as light have no words, so the script says that in a remark.
- **A cut in a video**: `Steady` begins anew at each cut, or the scene before would shine through. A scene that goes on with the camera (`Cut::On`) is no cut.
- **The file of a video** (`app_picture::film`) is an MP4 with H.264, 24 pictures a second. The light turns with the camera, so it is the part that
  turns, and floor and shadow stand still. A part that is seen whole at the beginning stays in the frame all the way round (`picture::around`). Each picture is rendered
  like a file, with fewer passes and points (`film::size`). `render_studio::Steady` takes the flicker out between the pictures, so half the passes are enough:
  72 pictures at 640 x 360 took 335 s on four cores, before 545 s, and look the same side by side.
  A film cannot be see-through: it lies on white paper then. The file is written by us, the pictures are packed by `rusty_h264-encoder` (Rust only, no `unsafe`, BSD).
  It is a young crate, so its version is pinned, and a test plays a film back and compares it.
- **Clips, voices and sound** (`Scene::show`, `Scene::voice` in `app-doc`; file version 58): a clip lies in the project as it was, or packed anew above 1920 points or 40 MB, off the window (`clips.rs`). H.264 is read by
  `rusty_h264-decoder`, H.265 by `rust_h265`, AAC and MP3 by `rusty_aac` and `rusty_mp3`: Rust only. `app_picture::sound::track` mixes everything once, for the window and for the file, so both sound the same; music and clips step
  back while somebody speaks. While it plays, sound and pictures start together and then each follows its own clock; a scene that is chosen starts the sound anew.
  The test `a_minute_made_by_hand_is_together_at_its_end` makes a film of one minute with hands alone and measures the file: at 3.5, 40.5 and 59 s picture and tone lie 1 ms apart.
- **Recording the window** (`rec.rs`): when the window changes it is drawn once more without the bar, read back and packed on a thread, with the pointer and a ring at each click; a picture that does not change costs nothing. 1600 x 1000 takes 25 ms a picture on one core.
  On Linux the crate `pulseaudio` asks the sound server with an empty cookie if there is no file, and is refused: `app-sound` gives it the right one.
- **Bores stay bare** when a part is anodised: round hollows, seats and holes. A switch turns it off.
- Threads that are only drawn, and names on boards, are not in the picture.
- Tests use few points and passes (`App::pic_rough`, `pic_most`); `--do` takes 24 passes, and `fine 200` changes that. `photo name.png` writes a file.
- **One appearance for a face, a body and a component** (`app_doc::Wear`: a plain colour or a `Coat`): `Part.faces`, `BodyLook`, and `Comp` with its `bodies`. A face goes before its body, a body before the component (`Comp::on`, and `Asm::worn` with the assemblies inside). `crates/app/src/wear.rs` chooses it (`wear_on` is the only place that writes it) and puts it on the stage; the picture gets it as `Thing.stuff` and `Thing.skins`. File version 13, and only for files that have more than a colour on a body.
- `Coat::seen` says how a surface looks without the renderer; a test in `app-picture` holds it against the renderer's materials. On the stage each face can have its own (`Item.skins`, beside the marks in the shader).
- What is picked on the page for pictures gets the appearance in the design (`pic_design`). Only where one surface covers everything, for a body of an assembly inside another, and from a typed `look()` it is said for the picture alone (`Pic::faces`, `bodies`).
- **Material and appearance are two things.** A material (`app_doc::materials`) belongs to a body, brings numbers and a natural look (`Material.look`). An appearance lies on top, on a face, a body or a component, and changes no number. The closest one wins: face, body, component, then the look of the material. `crates/app/src/stock.rs` is the sheet of materials; it says when an appearance hides the material's look.
  - `Material::fits` lists the finishes a workshop really puts on it: they stand first in the sheet of appearances. `Material::finished` is the name for drawings and parts lists ("Aluminium 6061-T6, black anodised"). A plain colour never gets there.
  - One of the user's own has all its numbers in its id (`~name|...`), so a file needs nothing else. The list is `Settings.materials`. A change writes a new id into the open part and the list; other parts keep theirs. Files with materials that programs before version 13 don't know say 13.
  - **A part from a file is only aluminium if the file says so.** Without that it is `UNKNOWN` ("Not chosen yet"), which weighs nothing: `Part::from_file` before the first step. Every place that shows a weight asks `open_of` or `Asm::open` first and says "Mass so far", the drawing stays empty, a test of strength answers `Lack::Unmade`. What is chosen for the part goes to the bodies without one, since only those have none of their own. A colour never decides the material.
  - What a file calls a material (`app_doc::meant::Stuff`: name, density, other numbers) becomes one of these own ones with exactly these numbers. The rest comes from the one that is closest by name, else by weight, and `Material::like` names it wherever it matters (file version 40).
  - Projects from before that hold the whole STEP file, but never asked it (`File::seen`). When they open, names and colours come by themselves (`App::name_later`). Materials would change the weight, so the checks offer them ("Use the file's", `Part::passes_over`).
  - Sources of the numbers stand above `MATERIALS`. `care` puts a warning below the answer of a test (prints, brittle, fibres, rubber).
- **Which surface a body has in a picture:** that of the picture alone for the face, then for the body (`Pic::faces`, `bodies`), then its own appearance or material (`Thing::own`), then that of everything (`Pic::coat`). Only with **Replace all colours** (`Pic::keep` off) `coat` covers own ones, and the page offers to give them back. In files before version 13 nobody was asked, so `keep` is switched on when they are read. `Thing::shows` is the only place that decides. `no_ready_look_covers_what_the_design_says` and `no_ready_look_covers_a_component` go through every ready look and every style of film. A ready look sets its surface on what is picked (`Goes`), and light, ground and lens for all.
- The balls for the surfaces are a picture, `crates/app/assets/balls.png`. After a change of a surface make it anew: `cargo run --release -p app-picture --example balls`.

Not there yet: graphics cards of Intel and AMD, text or labels on a part.

### Workshop drawings

- `crates/app-paper` makes them (its README says how), `crates/app/src/paper.rs` is the page, `view/paper.rs` what one sees, `walk_paper.rs` tests it. PartScript keeps its own simple drawings; nothing of this engine goes there.
- **Sheets lie in the part** (`Part.sheets`), so undo, saving and versions come for free. In the file they are rows of text, `(drawing "...")`, from file version 9 on. A part without a sheet keeps its older number.
- **Faces are found again by their names** (`Face::number`, a hash that must never change, `numbers_of_names_stay` holds it), and by the nearest place where a name fits several.
- One job at a time runs beside the window: it takes the newest part, does what was clicked, draws, and looks for sizes that are missing. While something is pulled the search for missing ones waits.
- The first layout is no step of its own in undo.
- **A number on paper is the number of the part** where exactly one fits (`size_drive`). Several that hang on one parameter lead to that parameter. Else the size is only shown.
- **What does not fit makes the paper larger** (`Sheet::roomy`): two sizes up at most, and the window says so. A sheet is also full when a size gets hard to read.
- A click inside a hole means the hole; the same cut is never made twice.
- The paper stays white in the dark window, because it is what will be printed.
- **Drawings of assemblies** use the same page. The sheets lie in `Assembly.sheets`. `App::paper_asm` gives every body with its place, the row of its part in the parts list of the window, and a number of its own that stays the same while the component, the part, the body and its turn stay the same. Copies of a part are worked out once and put to their places.
  - `Body.whole` says whether a section leaves a body whole: `Some(true)` for names such as screw, pin, nut or shaft (`never_cut`), else its shape decides (turned, no bore along the axis, longer than 2.4 radii). `View.turned` holds the bodies somebody decided otherwise about.
  - `Sheet::propose` cuts an assembly along the line with the most holes and shafts on it. Only the overall sizes and parts that no view shows are looked for.
  - **Pulled apart**: `Body.apart` tells how far a body moves, from `Asm::plan_apart`, as in the window. `Solids` then keeps a second set of moved bodies, and a view with `View.apart` (or made from such a view) uses that one: ask `Sheet::solids_of` for the right set before looking anything up. No size goes from one part to another there. A part that nobody sees from the usual corner even then goes further out (`free.rs`).
  - `Sheet::propose_all` makes all sheets: the views, one pulled apart from 3 different parts on, and the list on sheets of its own (`Sheet.list`) from 17 rows on. `keep_lists` adds and removes such pages when the assembly changes. From 26 different parts on numbers stand only on the sheet that is pulled apart.
  - Shading leaves out triangles nobody sees before it sorts (`shade::shown`). With 2.3 million triangles that took it from 73 s to under 3 s. An assembly of more than 20 parts is also cut into coarser triangles for the drawing.
- **Tables** (`app-paper/src/tables.rs`): holes, bends, lists of the app (`Solids::with_list`, they show in the menu by themselves) and changes. All are made anew each time the sheet is drawn; only their place is kept.
- **Flat pattern**: `blank.rs` makes the thin plate from `app_engine::metal::Blank`. Borders that look the same way share one number, so a size takes the nearest one and survives a notch elsewhere. Only parts of one body; if nobody said it is sheet metal it is a guess (K 0.44) and never comes by itself.
- **Changes** are written on all sheets at once (`paper_revise`), the list stands on one.
- **Inches** and **templates** of new drawings are settings (`Set.inches`, `both`, `template`). A template lies in the drawing; the ones to choose from are files in `templates/` of the data folder (`frames.rs`). `app_bring::sheet` reads frames with their words.
- Drawings that use any of this are saved with file version 53, all others with 9 as before.
- **Views straight onto slanted faces, along several planes, cropped and broken ones** are made by `app-paper` (`views.rs`, `unfold.rs`, `region.rs`). In the window each is a `Hand`: `Straight` (one click), `Way` (places, then Enter) and `Crop` (corners, or a line with the button held, `Pull::Line`). `Page.trail` is the line so far, on the paper. Switching **Shortened** also changes the scale of the sheet (`shorten_or_not`), since a whole shaft does not fit at the scale of a broken one.
- **Rules of a company** (`company.rs`, `view/company.rs`): they lie in every sheet of the drawing. Those for new drawings are a file in `rules/` of the data folder, named by the setting `Set.rules`; while a drawing has the same ones, changing them changes the file too. `Page.breaches` comes from the same job as the missing sizes. A mend that is about the company (unit, angle, lines, general tolerance, fields) goes to all sheets, one about paper or scale to the sheet that shows. `App::coats` gives the layers to the DXF of the drawing and of the flat pattern. Nested sheets keep their own layers, which laser programs tell their steps by.
- Sheets with one of these views or with rules are version 3 of `app-paper` and 87 of the project.
- `paper name.pdf` (or `.dxf`, `.svg`, and `.csv` for the tables) in the script of `--do` writes the drawing that is open.

### Strength and heat (`trial.rs`, `view/trial.rs`)

- What is asked (`app_doc::trial::Trial`) belongs to the part or to the assembly: saved, undone, and answered again when one of them changes.
- **The bench (`stood.rs`)** is an assembly while its page is open: its bodies stand moved in `Work::shown` as if they were of one part, and every face names
  its component (`Face::comp`). So arrows, picking and colours need no second way. `Work::mounts` is the assembly only when it is not on the bench; ask it
  before you draw or pick components. While the page is open the trial lies in `part.trial`, in the file it is `Assembly.trial`.
- **What touches what** is `Ask::touching` in `app-trial`: a pair of bodies is one piece unless a screw, a joint or the user (`Trial::touches`) says otherwise, and each pair keeps why (`Why`).
- **Screws** are standard parts from Fasten. In the sum they are no solid bodies but a shank with head and thread that is tightened first; the loads come in a second step. Their thread stress is by VDI 2230.
- **A hinge without a pin** in the drawing (`app_trial::pin`) gets one of steel, glued to the first side and held by the second in all ways but the turning (`Between::Turns`). That is linear, so nothing has to be found out.
- **Contact** is Nitsche's method with an active set, friction with a secant spring. A rough answer glues what screws hold, and has no buckling. Very weak springs find out what is loose.
- **Vibration and buckling** are the lowest eigenvalues (LOBPCG), with the contacts frozen as they are under the load.
- **Repeated loads** go by Basquin's line, Goodman and the factors for size and surface in Shigley (`app-trial/src/tired.rs`).
- One load alone is worked out for the size 1 and multiplied, so another number needs no new sum.
- A rough answer comes first, then the fine one, then the other load cases. A newer question stops the older sum.
- The words (`verdict`, `rows`, `trust`, `missing`) are free functions: the page and `--test` say the same.
- Closer than one cell to a held face the stress does not count: where a hold ends, it is endless in the sum and not in reality.
- The guide is `docs/guide/strength-and-heat.md`: change it together with the buttons.
- **Make it lighter** (`crates/app-lighter`, `lighter.rs`, `view/lighter.rs`):
  - `Plan` lays boxes through the part and finds flat walls between two parallel faces. Each wall gets one picture across it (`Field`) of which columns stay, so everything found can be cut with a straight tool. Boxes are only a way to look for it: the outlines lie anywhere.
  - `Grow` takes material away (SIMP with clear edges at the end). `Multi` solves how the boxes bend, on coarser and coarser grids. Its coarsest grid may have 500 unknowns: with fewer, plates need twice the rounds.
  - `Plan::outlines` turns a picture into few sides with rounds of tidy sizes. Both sides of a part that is alike on both stay exactly alike (`alike.rs`). Beside a pocket a whole bar stays, or a film as thin as paper would be left that also makes the page need ten times the rounds.
  - `search.rs` looks on a coarse grid for how much has to stay, then works that out finely. An answer is offered only if the page Strength and heat itself says that it holds.
  - To see what it does: `LIGHTER=1` (or `2`, with pictures of what stays) and `FILE=part.cad SHARE=0.3 OUT=folder cargo test -p app-lighter --test parts a_file -- --nocapture`.
  - Not there yet: walls that are not flat or lie askew, pockets that leave a floor, shapes for casting or printing. Buckling and repeated loads are checked at each answer, but the search does not steer by them: where they decide, it keeps more material until they hold.
- Not there yet: how far something swings (needs its damping), a load that changes over time, metal that has begun to bend for good, screws whose thread is really cut into the body, trying a change beside the old answer, a report as a file.

### Air and water (`app-flow`, `app-trial/src/air.rs`, `air.rs`, `view/air.rs`)

- The tab **Air** on the page for strength and heat. `Trial.flow` holds what is asked, `app_trial::Flowed` the answer, `air::verdict` and its neighbours the words.
- `app-flow` solves the flow in time on a staggered grid whose planes lie on the flat faces of the bodies; where a face runs across a box, rays tell how much of each
  side is open. Steps are implicit (BDF2, QUICK, pressure by multigrid), so it runs on any processor and needs no graphics card.
- Fast flow whirls. Large whirls are worked out. In the wind the scheme damps the small ones; in pipes and cases the LVEL rule stands for them.
- **Traps:** fluid in a cell beside a slanting wall can run away. Two rules in `Flow::gather` stop that; `No::Unsure` is the last net. What goes straight out of a wall has half its
  speed half way, or pockets pump themselves up.
- **Heat** settles much slower than the flow. On the way to a steady answer it runs up to 20 times ahead (`HASTE`), and nothing counts as done until 95 % of the heat that is made
  is on its way out. The solver gets its guess from the multigrid, then from a sweep along the flow through the upwind form (`Tame`). A sweep through the exact sums blows up.
- Few cells are worked out on few threads (`EACH`), all inside one pool: waking a thread for each small sum took five times as long as the sums.
- An opening is found from a face: the holes in a flat face, or the hole a face lies in. What is not closed is reported where one can see out of it (`run::gap`).
- A fan gives less the more it has to push: a straight line from "nothing in its way" to "nothing gets through".
- A board stands in the case as a plate with blocks, `Warm::rays` lets warm skins radiate.
- **A case gets its ways for air by one click** (`app-case/src/airs.rs`): slits and a hole for a fan look for room between plugs, pillars and screws. `app_case::FAN` is the number of
  the hole, so the page finds it by itself.
- Not there yet: fans with a curve of their own, grilles and filters, a moving part, water with a surface, several fluids, graphics card.
- Tests: the numbers in `app-flow/tests`, whole questions in `app-trial/tests/flow.rs`, by hand in `walk_air.rs` (`SHOTS=folder` makes pictures). The step at Re 800 takes 3 minutes and is
  `--ignored`. The guide is `docs/guide/air-and-water.md`: change it together with the buttons.

### Shafts, bearings, bolted joints and springs (`app-bear`, `asm/duty.rs`, `asm/machines.rs`, `asm/machines_view.rs`; file version 76)

- `app-bear` holds only numbers and formulas: shafts as finite beams with DIN 743, rolling bearings by ISO 281 and 76, bolts by the public method of VDI 2230, springs by EN 13906 and Shigley, keys by DIN 6892. `tests/published.rs` has the published examples, each with its source and how far off it is.
- `app_doc::machine` keeps what is asked. `Assembly.duties` has one `Duty` for each: of which components, and the question. The answer is never saved, it is worked out again in `mach_tick`.
- Two new steps: `Does::Shaft(Bar)` and `Does::Spring(Coil)`, built in `app-engine/src/run/machine.rs`. A shaft is turned in one go, a spring is one wire led along one line. PartScript can't say them, so the written script holds them as STEP.
- Four more families of standard parts: angular contact, cylindrical roller, tapered roller, thrust. Their sizes and loads come from `app_bear::catalog` (NSK E1103). They stand on the closed side of their outer ring.
- `duty.rs` turns a question into words (`Told`): a name, a value, whether it is enough, why, and the formula. Each line that judges has to name its source, and a test fails if not.
- A bearing of a shaft knows the number of that duty and which seat it has (`AskBearing.shaft`, `nth`), so its load and bore follow the shaft. Shafts are worked out first.
- Changing the part of a duty also counts up `Duty.made`: so the assembly has a step of its own, and `Work::links` takes the part back with it.
- Loads from a run: `Press` of `app-board` has the push and its turn about the origin. `Machines::feel` keeps up to 800 moments, and `Asm::felt_on` gives the most at each seat. Only what touches is felt: what goes through a joint or a motor is not there yet.
- Turns of a spring that lie on each other are drawn 1.5 % of the wire apart, as solids that touch along a line are none.
- The guide is `docs/guide/machine-parts.md`.
- Not there yet: splines, more than one bolt circle, weld seams, springs of other forms, a shaft in PartScript, a spring that moves with its assembly.

### Compare versions (`app-differ`, `differ/`, `view/differ.rs`)

- `app-differ` knows neither screen nor engine. `compare` walks over what each thing says of itself when it is saved (`Save::whole`), so a new field is
  found without a line here. `merge` goes by numbers of steps, parameters and components, never by places in the text. `take` is one change of it alone.
- `shape` holds two shapes against each other. Faces on one surface that touch are one patch, so a seam or a cut by another program is no difference.
  Exact surfaces are compared as formulas, free ones by distance. What is gone and what is new is paired into words such as “⌀9 → ⌀9.5”. If all was
  moved, that is found first by a vote of the faces. If no patch differs but the volume does, that is told, too.
- A merge never loses in silence: what both changed is a `Clash`, and everything else of both is in the result. The random tests ask exactly that. What hangs on a component or joint that the other one took out (notes, stack-ups, cables, motors, weights) goes with it, and is told (`team::tell_swept`). Data of a new tool has to be told to comparing and merging: until then `app-differ/src/known.rs` stops the build, and says what to do.
- `find.rs` opens versions (files, kept ones, git) and builds both sides; `page.rs` owns the stage with a bed, as the printer does, so nothing of the part
  behind it is drawn or picked. A project is called what its file is called: `Version::like` keeps that out of the list.
- An assembly shows what stands elsewhere at both places. Only its components that differ are held against each other.
- `diff` and `merge` are commands of the program; `merge --git` enters itself in git as the driver for `*.cad`. In a script of hands: `differ [file]`.
- Tests: `app-differ/tests/changes.rs` and `shapes.rs` with random changes (`DICE`, `ROUNDS`), `walk_differ.rs` by hand. The guide is `docs/guide/compare.md`.
- Not there yet: changes of a bare shape taken over as steps, drawings on paper beside each other, three versions in one picture.


### Can it be made? (`app-make`, `make.rs`, `view/make.rs`)

- `app-make` judges a body and knows neither screen nor document. `Look` measures once what every way needs: walls, balls that fit inside, bores, inner
  fillets, threads, and what is free from which side. `mill`, `mould`, `sheet` and `print` turn it into a `Verdict` of `Point`s, each with grade, reason,
  place and, where one click can mend it, a `Fix`. `see.rs` makes the colours. The limits stand beside the code that uses them, with where they come from.
- Printing asks the real slicer of `app-print` and the printer that is set there. Sheet metal asks the unfolding of `metal.rs`.
- Walls are found with rays through the triangles, and the thinnest few are then measured on the surfaces themselves, so 0.8 mm is 0.8 mm.
- The page works in the background and looks again when the part changes. A repair is an ordinary step; if it fails or the kernel refuses it, the part is as before.
- Without a window: `app part.cad --make`, in a script of hands the word `makes`. Files of others: `cargo run --release -p app-make --example judge -- part.step`.
- A face for which the kernel gives triangles that lie over each other is left out (`torn`), because it would stop every ray. One known part has two of them.
- Colours for curvature are not here but among the looks at a surface.
- Tests: `app-make/tests/formulas.rs` against formulas, `walk_make.rs` by hand. The guide is `docs/guide/can-it-be-made.md`: change it with the buttons.

**Numbers of a section** (`cutting.rs`, `Sliced::stiff`): area, centre, moments of inertia, the main ones with their angle, and section moduli. They are exact sums over
the lines of the cut, and equal the formulas for rectangle, tube and L in the tests. **Moments of inertia** of a whole part (`inertia.rs`) come from the kernel, around the
centre of mass, with the density of the material.

### Sheet metal (`app-doc/src/metal.rs`, `app-engine/src/metal.rs`, `run/metal.rs`, `app/src/metal.rs`, `view/metal.rs`)

- The steps of the first round: `Sheet` (a rectangle, shapes, or an open line seen from the side), `Flange`, `Hem`, `Fold` (a bend along a line, or a step). All sizes are outside sizes. Thickness, radius, K factor, gap and relief stand in the `Rule` of the sheet; a flange or fold can have a radius of its own.
- `unfold` reads the finished body and not the steps, so holes, cuts and imported parts work, too. It walks from the face that stays over every bend, needs one thickness everywhere, and says what is no sheet. Allowance: `θ (r + K t)`.
- `Blank::cares` holds what a press or a laser would trip over: a radius that cracks, a hole beside a bend, a side that is too short for the die, metal that lies on itself when flat. They are rules of thumb and no promise.
- **The page** is one more item on the stage (`Work.laid`), the others are hidden. `Net` cuts the flat sheet into strips once; `body_of` only bends them, so the slider runs at full speed. Each zone is a face of its own.
- A K factor that belongs to a sheet step is changed there; for an imported part it lives as long as the page.
- The DXF has the layers `OUTSIDE`, `HOLES`, `BEND_UP`, `BEND_DOWN` in millimetres. In a script of `--do`: `flat` prints the size, the bends and what was found, `flat name.dxf` writes the file, `flat name.csv` the table.
- The guide is `docs/guide/sheet-metal.md`: change it together with the buttons.
- What holds for a sheet (`Metal`) goes along: `shift` makes its lengths larger with the body, and `metal_from` in `run.rs` gives copies and pieces that of the sheet they come from. Without it a copy would be laid flat with the usual K factor instead of its own.
- **Files of others.** Some programs write every bend as a rational spline and straight edges as splines too. `show::lies` and `edges` of PartScript see what they are. Borders with
  gaps up to 0.05 mm are closed. `cargo run --release -p app-engine --example flat -- sides part.step` tells what comes out and where every side stands, to work the length out by hand.
- **A solid becomes a sheet** (`run/convert.rs`, step `Convert`): a face that stays, and the edges or round faces that are bent. Every other edge between two kept faces is torn.
  The sheet is made from the faces' planes, inside or around them. What is a sheet already keeps its shape and only gets a rule.
- **Forms** (`run/stamp.rs`, step `Stamp`, `metal/forms.rs`): louver, bridge, emboss, bead, dimple, extruded hole. `raised` finds them again in any body by what rises out of a flat face,
  so imported ones are seen, too. In the flat sheet they are `Blank::forms`, no cuts; only a collar and a dimple have a hole that is cut before. In a DXF each kind and way has a layer.
- **Lofted bend** (`run/morph.rs`, step `Morph`): between two open lines on parallel planes, as flat pieces with bends between them, so that it can be unfolded exactly.
- **Order of the bends** (`press.rs`, page in `app/src/metal.rs`, `view/metal.rs`): bends that lie in one line and go the same way are one stroke. `order` looks for one
  from the end, taking back one bend after the other, for what is in the way of the last stroke is in the way for sure; `follow` tests a given one. A stroke is gone through with the part as
  it stands then, against the upper tool, the lower tool and the table. Upper tools are straight, gooseneck, deep gooseneck and acute, and can have windows where a side stands across.
  The plan is made in a thread; a page waits 80 ms for it first. The tools are usual ones, so the page says that the workshop decides.
- **Bend tables** (`Chart` in `app-doc/src/metal.rs`): deductions, allowances or K factors by radius and angle, between rows worked out. They belong to the part (`Part::charts`) and a copy
  to the settings (`charts`). One that fits thickness and material goes before the K factor.
- Not there yet: forms that reach into a bend, tools of one's own for the press, a bend line with a curve, louvers along a curve.

### Plastic parts (`app-doc/src/plastic.rs`, `app-engine/src/run/plastic.rs`, `app/src/plastic.rs`, `view/plastic.rs`)

- One step, `Plastic`, in six kinds: `Boss`, `Snap`, `Lip`, `Hinge`, `Vent`, `Foot`; each has a tool of its own. File version 63.
- **Nothing that follows by itself is stored.** `Plastic.sizes` holds only what somebody typed (`Own`); everything else comes from the wall, the plastic and the way (`Way`) each time
  the part is built, and lies in `Did.worked` (`Worked`: sizes, and sentences with good, note or bad). `num.rs` shows a size from there while it is not stored.
- The rules stand alone in `app-doc/src/plastic.rs`, with the formulas and where they come from: an arm that gets thinner to one half, `y = 1.09 ε l² / h`; the force with the
  stiffness at that strain (`secant`); `slope` for pushing in and out; a film, `ε = t θ / 2 L`. The tests hold them against the example of the textbook.
  Prints may be stretched half as far as moulded plastic: a rule of thumb, and the card and the guide say so.
- A hook finds the plane between the halves from any edge that runs along it, outside or inside, and stands on the other half where there is more room. Hooks and lip work in either
  order: `Run.hooks` remembers where hooks stood, and a later lip leaves room.
- The tests measure the finished bodies: nothing overlaps, and the other half touches when it is moved by more than the gap in twelve directions, and not by less.
- **Nobody can click between closed halves.** So a click goes to the rim behind it (`rim_near`), a click on a closed wall means its inside (`inside_of`), and the half that lies towards the eye
  steps back while one of these tools is open (`open_up`).
- As a script the step is written as the finished shape. PartScript has no words for these yet.
- The guide is `docs/guide/plastic-parts.md`: change it together with the buttons.
- Not there yet: hooks that are ring-shaped or work by twisting, sealing rings in the groove, hooks on free curves, hinges that are more than a film.

### Bend, twist, taper, stretch (`app-engine/src/run/flex.rs`, `app/src/flexing.rs`, crate `kern-occt` of PartScript, `flex.rs`)

- The step keeps the direction, and how far the two planes stand from the two ends of the body (`from`, `upto`). So they stay in place when the body before them gets longer. `near` of a run turns it into the numbers of the kernel.
- The kernel cuts the faces at the planes and maps every face, edge and corner. What has an exact answer gets it (planes round an axis become cylinders, cylinders a torus, a tapered cylinder a cone). The rest becomes surfaces of degree 8,
  refined until they are within 0.00000001 mm; above 0.00001 mm it is refused. `Curled.off` is the measured distance, none means exact, and the card says it.
- Whether a body runs into itself: for a bend by the angle at which the inside folds over, else by crossings of its triangles. Only triangles of different zones count, or more than a whole turn.
  The step then names the angle and offers the largest whole one below it (`Mend::Set`). That search runs only after a failure.
- Faces keep their names, with the zone they lie in, so a fillet on a bent body stays when the angle changes.
- A sheet loses its unfolding, and the step says so. Wood and profiles of a frame lose their place in the cut list.
- In a script: `bend`, `twist`, `taper`, `stretch`. Files with such a step have version 77.
- Measured against sums by hand: 23 bodies within 1e-9 of their volume, within 1e-7 after STEP out and in, largest distance from the exact form 0.000000019 mm.
- Not there yet: a bend along a curve, and numbers that differ from one end to the other.

### Frames (`app-doc/src/frames.rs`, `app-engine/src/bars.rs`, `run/frame.rs`, `cuts.rs`, `app/src/bars.rs`)

- Three steps: `Frame` (profiles along the lines of sketches, of curves in space, or along edges), `Cap`, `Gusset`. File version 57. The profiles are the families of `norms.rs`, or a sketch of one's own.
- **Lines in space** is a `Curve` with `Bow::Net`: points (`stops`) and which of them are joined (`rods`, each with a number that stays). The ready ones are in `READY`; how wide, deep and high they are become parameters.
- A bar is a body. `Built.bars` holds how each was made: its `Section`, its line, and at each end the planes or round walls it is cut by (`Trim`). The body is built from that, and so is the cut list. It is never measured from the triangles. Copies, mirrored and moved bars take it along (`Bar::moved`).
- Corners: with `Mitre` the two bars that suit best share a slanted cut and every other one ends at them. With `Butt` the upright or longest one runs through. A corner can be of its own (`Joint`), a bar too (`Unlike`). Lines in a row are one bar, if `whole` is on.
- **The cut list** (`cuts::list`): bars are alike if one can be laid onto the other, also turned over, so 45° on the left and 45° on the right are one row or two as they are at the saw. `twist` says how the second slant lies to the first. A bar that something was done to afterwards says so.
- `pack` shares the pieces out over bars as they are sold: the largest first where it leaves the least, then bar by bar, and the better of both. It is close to the best, but no proof.
- **On the drawing** alike bars have one number (`Of.part`), and the parts list gets the columns Length and Ends (`Body.cut` in `app-paper`). `cut_list` in `paper.rs` gives the same as a table of its own (`Solids::with_list`).
- In a script of `--do`: `cuts` prints the list, `cuts name.csv` writes it. As commands `--cuts` and `--cut-list name.csv`.
- **Every bar is held against its cuts** (`Bar::measures`): a solid that is not as long as they say, such as one with a scrap left behind a round bar, is made again in another way (`Run::tried`). If none fits, or a corner has no answer, `Bar::doubt` is set, the step says so at that corner, and the list marks the length with ≈.
- A round bar is cut by one round one after the other, and the volume has to shrink each time: the kernel sometimes leaves it uncut without a word (`bar_body`).
- Checked by hand calculation: a table 1200 × 800 × 750 of 40 × 40 × 3 (`tests/frames.rs`), and frames drawn by chance: bars that overlap, or a cut list that does not fit the volume of the bodies, fail.
- The guide is `docs/guide/frames.md`: change it together with the buttons.
- Not there yet: weld seams, bars bent over a corner, notches at crossings, more than one frame that share a corner with each other, prices.

### Wood (`app-wood`, `app-doc/src/wood.rs`, `app-engine/src/run/wood.rs`, `boards.rs`, `app/src/wood.rs`)

- Four steps: `Cabinet`, `Chest` (boxes and drawers), `Joinery` (joints between bodies that are there), `Banding`. File version 80. `BodyLook.grain` is the grain of a board if somebody turned it.
- `app-wood` only plans and knows no kernel: boards (`Board`), what is added to and taken from each (`Op`), what is bought (`Fit`), and notes. `join` makes one joint where a board ends at the face of another (`Meet`). `Other` tells it what else is at that place: a board behind, a second joint, boards that cross it. The engine makes the plan solid, all cuts of a board at once.
- **The numbers**: first row of holes 37 mm behind the front, 32 mm from hole to hole, 5 mm wide (System 32); hinges with a cup of 35 × 13 mm, screws 45 mm apart and 9.5 mm behind it, its plate 37 mm behind the front; ball bearing slides of 12.7 mm. `usual` in `join.rs` says what a joint takes without a number of its own, and the card shows the same.
- Between two holes of a board stay 2 mm at least. Where three boards meet, `settle` shifts dowels and screws; if there is no room one is left out, and a note says so. Too thin boards get none, with a note.
- **The list is read from the finished bodies** (`boards::read`), not from the plan, so it is right after any later change too. What a hole is for comes from the plan (`Board.marks`); a hole that no plan knows simply has no purpose. The panel lies with its more worked side up, its grain along x. Alike are boards that can be laid onto each other with the grain along (`Turn`).
- `Work::sawn` keeps the list for each state of the part. The page with the cut list, the drawing (`Tables`, `Boards`) and the files take it from there.
- **Files** (`wood::dxf`): one for each kind of board, in sizes before the band, each depth on a layer of its own; what is done to the underside in a second file, turned over its long edge.
- On sheets (`nest.rs`) a board of wood lies with its grain along x and is turned by half a turn at most, whatever the setting says.
- In a script of `--do`: `cuts` prints the list with all holes, `cuts name.csv` writes it, `cuts name.dxf` writes the files.
- Checked: thousands of cabinets by chance in which no hole may meet another or come out of a board (`app-wood/tests/holes.rs`); cabinets and boxes in all joints in which no two boards may share room, every body passes the check of the kernel, and every planned hole is found again in the solids (`app-engine/tests/wood.rs`, more with `WOOD_TRIES=300`); cabinet, drawer and laser cut box against sums by hand.
- Trap: `lies(..).rim` holds only the middle of each edge. How far a face reaches says `metal::rims`.
- The guide is `docs/guide/wood.md`: change it together with the buttons. Nobody built a piece with it yet.
- Not there yet: cam locks, slides under a drawer, doors between the sides, sliding lids, mitred corners, boards at other angles than a right one.

### Forms (`app/src/form/`, `app-engine/src/run/clay.rs`, crate `kern-form` of PartScript)

- A form is held by a cage of flat faces (`kern_form::Cage`), which is the only thing the step `Clay` keeps (file version 48). The soft surface is
  that of Catmull and Clark with edges from soft to hard. `kern_form::skin` turns it into exact spline patches: where four faces meet everything is a
  cubic B-spline without any error, around the other points a cap of degree 8 takes over, as small as 0.005 mm asks for. Written from the papers
  (Catmull and Clark 1978, DeRose 1998, Peters 2000, Loop and Schaefer 2008).
- Shaping is a mode like the sketch (`Work::form`, `Session`). Whatever asks whether something is being drawn asks `Work::drawing()`; whatever opens a page
  calls `App::leave_open()`. Only the steps before the form are built meanwhile. `Work::clay` is its mesh on the stage; after "Done" it stands there
  until the exact solid has come, so the window never waits.
- While the hand pulls, only corners near the moved points are worked out again (`View::follow`), and the mesh is one that can't be picked
  (`Mesh::bare`); `form_ready` makes a whole one when the hand or a number is let go. 2,024 faces: 4 ms for each picture, 0.1 s when the hand opens
  (Linux, 4 cores, without the graphics card).
- The surface lies inside of its cage, so points have to go farther than the hand: `share` and `needs` in `hand.rs` see to it that what is picked follows the
  hand exactly.
- With symmetry a tool changes both sides, and what was picked on one side stays picked there only (`own_side`).
- On a face a new form begins a fifth of its height deep, as something round would only touch the face and not join it.
- Escape takes a form away that was only begun; later it lets go of one thing after another and never leaves. Enter leaves.
- The tools stand in `form/tools.rs` (`FORM`), with words for the search; a test wants each of them in `docs/guide/forms.md`.
- `walk_form.rs` shapes a mouse, a handle, a controller and a helmet with clicks and drags and measures the solids. `FORM_SHOTS=folder` keeps pictures.
- A wall of a shell thicker than the smallest radius outward is not possible (`Skin::tightest`, shown at the right). A fillet on the rim of a hole through a
  form takes a few seconds.

### 3D print (`app-print`, `app/src/print.rs`, `gcode.rs`, `send.rs`, `plate.rs`, `view/print.rs`, `view/layers.rs`)

- `app-print` slices without knowing the app: triangles in, `Print` out, with layers, strands and their times, then `checks`, `gcode` and `weave` (all strands as one mesh with ranges, so a layer more is only a number more).
- How a part is printed (`app_doc::print::Print`) belongs to the part: saved and undone. Printer and filament used last are kept in the settings as well.
- **Best side:** `guess` answers at once from the shape alone, then all sides are sliced one after the other while nothing else is to do. If another one wins and nobody touched anything yet, it is laid down and said.
- `print_tick` compares what is asked (`Ask`) with what is there (`Done`). What is asked anew stops the older job. Below 250 ms slicing follows the hand.
- The page puts the scene aside (`Work::lay_bed`) and builds its own from `Stood`: whatever is in there makes a new list, the layer only moves the ranges.
- `Kept` holds the last shapes, prints and sides, so that closing and opening costs nothing.
- `send.rs` asks who answers at an address (`/server/info`, `/api/version`) and hands the file over with plain HTTP. It never starts while the printer prints. Tested against stand-ins, **not yet with a real printer**, and neither is the G-code.
- Bambu printers take jobs only from Bambu Studio: the 3MF is opened there, the G-code is only for reading.
- In a script of `--do`: `printer mk4s`, `filament petg`, `print` opens the page, `print x.gcode` or `x.3mf` writes the file, `printed` says everything as text.
- The guide is `docs/guide/printing.md`: change it together with the buttons.
- A form (`Form`) is one body or several that stay as they are in the part; `Page::more` holds those that lie by themselves. `lies` says where every one of them goes, for the slicer, the stage and the 3MF alike.
- `spools.rs` holds all around the plate that is not slicing: which bodies (`wanted`), their colours (`print_spools`: equal colours are one filament), places, heights and test prints. What a test finds is kept in the settings (`found`) by printer and filament, and comes into every print through `print_set`.
- A test print takes the place of the part: `Page::test` and its own `Form`. Everything else of the page works on it as on a part.
- File version 75 came with these settings; who uses none of them still writes 28.
- **Supports:** `tree.rs` grows trees from the tips down to the plate, `below.rs` builds pillars. `Prop::Auto` builds trees unless pillars would take clearly less. `back::air` reads the G-code again and measures what hangs in the air; the test `no_wall_hangs_in_the_air` holds it.
- Against PrusaSlicer: `cargo run --release -p app-print --example against -- FOLDER auto`. The numbers are in the note of the project.
- **Nobody has printed a file of it yet.** That stands on the page, in the G-code and in the guide. Take it out only when somebody has.
- Not there yet: a different material for each body (only colours), support from a second material, places painted with a brush, binary G-code, colours that Bambu Studio takes over by itself.

### Milling (`app-mill`, `app/src/mill.rs`, `stood.rs`, `view/mill.rs`)

- `app-mill` knows nothing of the app: triangles and a `Job` in, a `Plan` out (block, sides, steps, ways). `gcode` writes it for one of seven controls, `read` reads that text again **without knowing the writer**, and `sim` runs what it read on a block of heights: into the part, through the block at full speed, holder, jaws, table, and what is left. `check` puts it into words. Never let the simulation use the plan instead of the text: that is what makes it worth something.
- Everything counts from the lower corner of the part. The zero point is only taken off while the G-code is written, and `Report.ways` is already back.
- `film` turns the ways into time: scenes (one for each step), the block at any moment (`Roll`, rolled on or begun anew), its skin as triangles.
- `lays` compares which side looks up, by what no tool gets to. It works on the shape alone, so it is quick.
- How a part is milled (`app_doc::mill::Mill`) belongs to the part: saved (file version 47) and undone. A value below zero or empty means "as proposed". The last machine is kept in the settings.
- The page follows that for 3D printing: `mill_tick` compares `Ask` with `Done`, `Kept` holds the last ones, and saving waits until the plan is that of the settings. With a check that is `Bad` saving takes a second, quieter button.
- Saving writes all files side by side with `-setup.txt`, and tells of files of an earlier plan that still lie there.
- In a script of `--do`: `machine router`, `stuff alu`, `mill` opens the page, `mill x.nc` writes the files, `milled` says everything as text.
- **No real machine has run it.** That sentence (`NEW`) stands in the G-code, on the sheet, on the page and in the guide. Take it out only when somebody has.
- The guide is `docs/guide/milling.md`: change it together with the buttons.
- Not there yet: tapping, a fourth axis, turning, undercuts with special cutters, engraving along a line, clamps, profiles of one's own machine, probing.

### Moulds (`app-mould`, `app-engine/src/run/mould.rs`, `app-doc/src/mould.rs`, `app/src/moulds.rs`, `view/mould.rs`)

- A mould is a step (`Does::Mould`) that leaves its part alone and adds bodies. Piece 0 is the upper half, 1 the lower one, then the slides, then the trays.
  `Molded` in `Built::moulds` knows their names and how they move; the window only draws what it says.
- The halves are what is left of a block after the part was cut out of it, so nothing can be lost or there twice. `build` refuses a mould whose
  volumes differ from the block by more than a millionth.
- Everything is decided in `View`: the part seen as columns along the direction in which the mould opens. What has part above and below it is a trap.
  `slides` looks for directions from the side in which traps leave, `slide.rs` turns them into columns with a foot. `best` takes the direction with the fewest.
- The line between the halves (`line.rs`) is level if it can be. Otherwise it is a path seen from one side, between the lowest and the highest place the edge
  of the shadow allows. It bends in one direction only: an edge that goes up and down in both is refused.
- `extras.rs` adds pins, sprue and gate or funnel, vents and trays. They only ever take away what lies beside the cavity.
- `prove` pulls every piece out and looks for anything in its way, in columns and close beside every wall. It notices 0.1 mm; `pulled` does the same with the exact
  shapes, slowly, for tests. `prove` runs for every mould: the first direction in which nothing touches is taken, then a finer grid is tried, and the card says what came out.
- The depths of the vents and the shrinkage are usual numbers (`PLASTICS`). The shrinkage comes from published tables, the depths do not: nobody checked them.
- Not done: cooling, ejectors, more than one cavity, a line that bends in two directions, lifters for hooks inside.
- Without a window: `app part.step --mould folder`, in a script of `--do` `mould` or `mould folder`. Files of others: `cargo run --release -p app-mould --example mould -- part.step`.
- PartScript has no words for it: as with a case, a script takes it along as a finished shape.
- Tests: `app-mould/tests/moulds.rs`, `app-engine/tests/mould.rs`, `walk_mould.rs`. The guide is `docs/guide/moulds.md`: change it with the buttons.

### Patterns for fabric and leather (`app-flat`, `app-engine/src/skin.rs`, `app/src/cloth.rs`, `view/cloth.rs`)

- `app-flat` knows no app: a skin of triangles in, pieces that lie flat out, with seams, strain, allowance, marks, and the files (PDF, DXF, SVG). `skin` in `app-engine` makes the triangles out of faces of a body.
- **Flattening** is our own code after published methods: a start that cannot fold (Tutte), then Newton steps on the symmetric Dirichlet energy with a sparse Cholesky of our own (`sparse.rs`). All pieces are solved together, and both sides of a seam are held at the same length. What unrolls exactly (plane, cylinder, cone) comes out exact.
- **Seams** are proposed by halving and joining, and by slices like those of a beach ball; the better one wins. A stuff counts as fitting when its limit is passed on no more than 0.5 % of a piece. The largest stretch on the screen is the real peak, not that value.
- The settings (`app_doc::cloth::Cloth`) belong to the part: saved (file version 78) and undone. Seams are kept as places and planes, not as numbers of edges, so they stay when the part changes.
- Two keys decide what is worked out again: one for lying flat, one for sewing. A new allowance only sews again and shares what lies flat (`Arc<Laid>`).
- The limits of the stuffs are usual values, not measured ones. **Nothing was sewn yet**, and the page tells people to cut a trial piece.
- **Nest** takes the pieces through `nest_cloth`, with the thread along the roll.
- Without a window: `app part.cad --flatten folder`, in a script of hands the word `cloth folder`. PartScript has no words for it yet.
- Tests: `app-flat/tests` against sums by hand, `app-engine/tests/skins.rs` with the kernel, `walk_cloth.rs` by hand and with random clicks (`TURNS`, `SEED`, `SHAPE`).
- The guide is `docs/guide/patterns.md`: change it together with the buttons.

### Nesting (`app-nest`, `app-engine/src/cutout.rs`, `app/src/nest.rs`, `view/nest.rs`)

- `cutout` reads what has to be cut out of a finished body: a flat plate directly, one with sinks, pockets or slanted edges by cuts across it at every height, a bent one through `unfold`. An opening counts only where it is open all the way; the outline is the largest one. What is up to 0.5 mm deep is engraved, deeper things are named (`Care`).
- `app-nest` knows no app. `nest` lays the parts down, `wrong` checks the result from the true outlines by another way, `cut::job` makes the way of the cutter, `file` the DXF and SVG.
- **The search** is the method of sparrow (MIT, `LICENSE-sparrow`), written anew for several sheets and holes, on the collision engine jagua-rs (MPL-2.0). All sheets are cells of one world, and holes of parts are rooms in it. The last sheet is made shorter and shorter, and all parts are pushed apart again after each step. Where every angle is allowed, the first half of the time knows only quarter turns from the smallest box: there are far fewer such layouts, and usual parts lie best that way (200 parts: 67.5 % instead of 62 to 64.5 %).
- `cargo run --release -p app-nest --example strip -- folder seconds names` runs the published examples (`data/input` of sparrow). Their numbers and ours are in the note of the project. Nothing of their data is kept here.
- The order on the sheet: engraving, then holes, then outlines, each part after all that lies in its holes. The way in lies in the waste, and starts on the line only where there is no room, which is said.
- The page keeps nothing in the part. Sheets, prices, numbers of one's own and kept pieces are settings (`Cutting` in `set.rs`); which parts are left out and how many lives as long as the program runs.
- One lot (material and thickness) is worked on after the other beside the window. `nest_refresh` throws away only what no longer fits; other speeds or prices keep the places and work out only the cuts again.
- In a script of `--do`: `nest` says everything as text, `nest folder` writes the files too. `--nest folder` is the same.
- PartScript has no words for it: a layout belongs to a machine and a sheet, not to the shape.
- The guide is `docs/guide/cutting-sheets.md`: change it together with the buttons.
- Not there yet: parts moved by hand on the sheet, one cut for two edges, sheets that are no rectangles, G-code. **Nothing of it was cut on a real machine yet.**

### 3D mice, trackpads and touch (`app-puck`, `app-pad`, `app/src/fly.rs`, `fingers.rs`, `view/hands.rs`)

- **No real device was ever tried.** What three 3D mice say is known from recordings of others (`app-puck/tests/tapes`), what X11, Wayland and
  Windows say about fingers from their descriptions. The first person with one of these should go through the guide `3d-mouse-and-touch.md`.
- Everything becomes one `Fly` (turn, move, zoom). `App::fly` gives it to what is in front: part, assembly, product that runs, picture, print, milling,
  drawing, flat sheets, and as `Input::Fly` to a board. A new page with a view of its own has to take it there.
- `app-puck` listens on a thread of its own. If `spacenavd` runs it holds the device, so then it is asked instead. On Linux systemd hands 3D mice to
  whoever sits at the screen since the end of 2024; before that somebody clicks "Allow it" (`allow.rs`), which writes a udev rule.
- A cap says how far it is pushed and not how far something went, so `App::puck_tick` goes on with the time, and asks for pictures only while it is held.
  It turns around the middle of everything as long as all of it is seen, else around what stands in the middle of the picture.
- `Cam` can lean (`roll`). Every view that somebody chooses is level again (`Work::best`), so nobody gets lost.
- winit 0.30 calls two fingers a wheel. `app-pad` finds out which it was: Wayland names it, Windows too, on X11 a wheel is known by its even steps.
  Spread fingers come by `zwp_pointer_gestures_v1`, by XInput 2.4, and on Windows as a wheel with Ctrl that nobody holds.
- One finger on glass is the left button, but only once it has moved or was lifted: until then a second finger may still come, or it is held for the right button.
- Tests: `walk_hands.rs`, `app-puck/tests`, `app-pad`. In a script: `plug`, `cap`, `button`, `fingers`, `spread`, `finger` (`shot.rs`).

### Everybody can use the window (`app-ui/src/access.rs`, `app/src/reach.rs`, `walk_reach.rs`)

Everything works without a mouse, is read aloud, and is told apart without seeing all colours. The base is the crate `ecad-access` in the board app, so both apps share
it: `Thing` (what a screen reader is told), `Ask` (what it asks for), `colour` (how others see a colour, WCAG contrast), `window::Voice` (AccessKit in a window of `winit`).

- **What an element says** comes from its words, its tip and the words before it. Only where those are missing: `.named()`, `.is()`, `.holds()`, `.state()`, `.explained()`,
  `.steps()` on `El`. The fill `blue_soft` under something that can be clicked is read as "chosen" (`Look::chosen`).
- **Every test watches it.** `Desk::go` stops when after any command something has no name or can be reached only with a mouse. What is only dragged or only has
  a menu needs `.keys()`.
- **The ways:** F10 from area to area (`view/mod.rs part`, numbers in `reach.rs`), Tab inside. Beside a part Tab still hides the panels, until F10 was pressed, a screen
  reader listens, or the setting is on (`App::tab_walks`).
- **The picture:** `Front::stage_key` moves the real pointer, so each tool works with it and none knows of it. In a sketch the steps are those of the finest grid
  (`draw::fine`), and the drawing comes along at the edge. `App::places` lists what Page Down goes through. Ctrl Space holds anything that can be dragged.
- **The window stays invisible** until the adapter of AccessKit is there; it has to be made before the window shows.
- **Colours:** `colours_are_told_apart_by_all_eyes` in `theme.rs` measures them for three kinds of colour blindness (Machado 2009, distance in Oklab times 100):
  lines and signs 7, tools of a mill 10, kinds of strands 9, axes 12, a fifth of the scale of strength 11; the look with more contrast has room for 5.5 only. Before, the
  worst pairs were at 1 to 3. A new colour that means something goes into that test.
- **Size:** the smallest window is 960 × 540, which is 1920 × 1080 at 200 %. All pages and cards are walked through at that size.
- **Less motion:** `nothing_glides_when_it_should_not` opens all cards with it. Only colours still fade for a quarter of a second.
- **Tried for real** on Linux: the window under Xvfb, read through AT-SPI 2, the way Orca does. Not tried: Orca's voice itself, NVDA and Narrator on Windows, a Mac.
- **Open:** the circuit boards in a tab answer nothing yet (`Guest::things`, `Guest::asked` are empty by default); that is task 56.

### Different from the concept on purpose

- Buttons for things that do not exist yet are left out.
- The delete button of a size stands before the number. V shows and hides the rules. The panel of a finished sketch is headed "Everything is held".
- Shift S always begins a new sketch; an old one opens with a double click or Enter. A tool that is kept writes its shapes down, so later drawing changes nothing.
- A typed number shows on the part before Enter, once the fingers rest for 220 ms. Escape puts everything back.
- The base planes are at most seven tenths as large as what is there, and go away with the first step.
- Variants: the size stands as three numbers, the last variant can be deleted, the first "Add a variant" makes two rows, many parameters get a pager, the
  other sizes stand beside the part with equal gaps, values stay pale while they are worked out again.
- Hole: "Goes through", "The head lies", "It goes" instead of single nouns. The ready shapes (block, cylinder, cone, ball, ring) are a group of their own.
- The search field of the quick tools says "Tool, number or sum".
- On Wayland files cannot be dropped on the window (winit does not support it yet).

### Next

1. Read the real screens with a critical eye: use, access for everybody, wording. Repair what is found.
2. The board: a tab for it, then the case shapes the board. Ribs, removing a face, axis.
3. Assemblies: what is missing stands in `docs/ASSEMBLY.md`.
4. Safe updates.
5. Smaller things: `cargo run --release -p app-engine --example sample -- crates/app-doc/assets/upper-link.cad` writes the shapes into the sample
   (139,226.8 mm³ and 99 faces must stay); the speed table of the sketch solver on a calm computer.


Build tests with `--release`, so that the kernel need not be compiled a second time.
