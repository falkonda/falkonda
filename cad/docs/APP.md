# The app: how it is built, and where it stands

The app follows a clickable concept of 82 screens, approved on 24 December 2026. It lies in `concept/` of the CAD app's own repository;
the copy inside Falkonda leaves it out. This file says how the real program is made after its model. Rules of the look and the behaviour: `concept/DESIGN.md`. Its words, sizes and colours are the
measure: when the app differs from the concept, the app is wrong, unless this file says why.

## What it is

One native program in Rust, drawn by the graphics card with `wgpu`, in a window made by `winit`. No browser engine, no
ready-made interface toolkit: an own small one gives exact control over look, speed and text. The kernel sits inside.
Linux (X11 and Wayland) and Windows first; nothing may shut out the Mac.

## The parts

| Crate | Does | Knows nothing of |
|---|---|---|
| `app-ui` | tree of elements, layout (rows, columns, scroll, layers), text shaping and glyphs, icons, hit test, focus, animation; result: a flat list of things to draw | the graphics card, CAD |
| `app-draw` | puts that list and the 3D stage on the screen with `wgpu`; can also draw into a picture without a window, for tests | what the things mean |
| `app-doc` | the document: parts, steps, parameters, selections by name; undo; reading and writing files | screen, kernel calls |
| `app-stage` | the 3D stage as data: camera, triangles, edges, colours, what is under the pointer, filling flat outlines | the graphics card |
| `app-engine` | builds a document with the kernel on worker threads, reuses what has not changed, turns solids into triangles and lines | screen |
| `app-sketch` | the sketch solver | everything else |
| `app-board` | reads a circuit board of KiCad: size, holes, plugs, lights, buttons, heights, the real parts, whether it carries the mains. The only crate that uses Falkonda | screen, cases |
| `app-case` | works out a case around a board: posts, openings, lid, screws; checks it and says what repairs it; lists what is different on a newer board | kernel, screen |
| `app-solve` | strength and heat of bodies: quadratic cells on a grid that the surface cuts, so no mesh is made; checked against published answers (`tests/known.rs`) | everything else |
| `app-trial` | turns what a part is asked (holds, loads, heat) into a sum and the sum into an answer: weakest place, how far to trust it, colours | screen, kernel |
| `app-picture` | turns bodies, surfaces, light and camera into a scene for the renderer in `renderer/` | screen, kernel |
| `app-film` | the words of a script for pictures and videos, and the command that makes their files | screen |
| `app-paper` | from bodies to a workshop drawing: views with hidden lines, sections, sizes, tolerances, frame; PDF, DXF, SVG | screen, kernel, the document |
| `app-exchange` | a small program of its own, `cad-exchange`: opens and writes files of Fusion 360 and SolidWorks (`docs/EXCHANGE.md`) | the window |
| `app` | the program: window, keys, mouse, views, commands; a library too, for the combined program | |

`kern-script::Kernel` with `kern-occt::Occt` is the only door to the kernel. It already names faces and edges after the step
that made them, so a selection survives a rebuild.

## Rules

1. **The window never waits.** Everything that can take more than 2 ms runs on worker threads. A newer change ends older work.
   While a number is dragged, the last finished shape stays visible and new ones appear as they are ready.
   A file with more than 3,000 faces is shown while it is read: each body gets its triangles on the core that read it (`Order::eyes`, `Glimpse`), as finely as it
   stays, and stands on the stage without being picked (`Work::glimpse`) until the whole is there. Names and colours of large files come beside it (`App::name_later`).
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
- **OpenGL** (`WGPU_BACKEND=gl`) is for computers where nothing else draws. It cannot read depths, so inner corners are not darkened there (`Gpu::plain`).
- Tests: `walk_guest.rs`, with a guest that only writes down what it is told.
- New versions of the whole program (`renew.rs`, since 28 December): a `Maker` can bring a `Renewal`, which finds and installs them. This program shows a sign in the bar, "New version 0.3.0", which comes only while nobody points up there, and gives way to its icon after "Later" or in a narrow window. What hangs from it (`Sheet::Ready`) tells up to four points of what is new, those under a heading that begins with "New" or "What", and restarts. Everything is on the page Settings, New versions. `Guest::at_work` can say what a restart would end. To restart, everything closes as usual (`go_close`), and only then the other version is put in place, so a board that is not saved is asked about first. Without a `Renewal` nothing of it shows. Tests: `walk_renew.rs`.

**Standard parts** (30 December, file version 21). `app-doc/src/norms.rs` holds 28 families with the sizes of their norms (`FAMILIES`, `Family::make` gives all measures of a size), `app-engine/src/run/norm.rs` builds them. Each is a step, `Does::Norm`, whose origin is where it bears: heads look up from it, shanks go down. In an assembly each size is one part of the project that is used many times, so the parts list counts it; such a part is `Work::spare` and shows in no list, and is not written when nothing uses it. `app/src/asm/fitting.rs` reads a hole: all round faces on one axis, cut into stretches from the top down (`hole`), then `fit` gives a `Plan` with screw, washer, nut or insert, or says why nothing fits. `app/src/norms.rs` is the sheet, the preview and the change of a size later, which only swaps what a component shows, so joints and undo stay as they are. Sizes were checked against the norms; where makers differ (melt-in inserts, linear bearings, slot profiles) the usual ones are taken.

**Smooth rounds** (27 December). The card of Round has the choice "Round, Smooth" (`Round::smooth`, in the script `.fillet(r,sel,smooth=True)`). Smooth ones start without a jump in curvature; their number is how far they reach from the edge into each face, not a radius. Files with one are version 4 (3 came with pictures).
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
| Part | extrude, revolve, sweep, loft, project a sketch onto any face (lines, engraved, raised), block, cylinder, cone, ball, ring, hole (12 screws, inserts, sunk, on a circle), thread, round, chamfer, shell, draft, pull, pattern, mirror, move, combine, split, plane, text on faces, several bodies | rib, remove a face, axis, thicken, patch, sew |
| Sketch | lines, rectangles, circles, arcs, slots, ellipses, splines, conics, trim, offset, mirror, rules, sizes with sums, projecting edges, faces and other sketches (P), regions | offsets of free curves, text, snapping to corners of the part while drawing |
| Numbers | parameters, sums, dragging and typing everywhere, the shape follows while typing, table of variants | |
| Script | the part as text, typed lines and questions | rules of a sketch have no words in the language, their sizes stand in a remark |
| Looking | section with hatch, sizes and thinnest wall; measuring; checks; "Watch it being built" | measuring while Alt is held |
| Pictures | real light, 16 surfaces, 5 ready looks, a face with its own surface, blur, see-through and A4 files, videos with scenes, words and parts that come apart, also from a script, on an NVIDIA card if there is one | Intel and AMD cards, more surfaces, own labels, several lamps put by hand, sound |
| Files | own `.cad`, STEP in and out, STL, 3MF, pictures, Fusion 360 and SolidWorks (`docs/EXCHANGE.md`) | |
| Program | home, search, all tools, keys that can be moved, light and dark, processor or graphics card, number of cores, catching of mistakes | updates, server for teams |
| Assemblies | parts, boards and sub-assemblies, eight joints, dragging, contact, overlaps, poses, pulled apart, parts list (`docs/ASSEMBLY.md`) | gears that turn each other, joints of other programs |
| Other areas | | test, print, mill, sheet metal, gears, scan, board |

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

- **Letters** (`app-ui/src/font.rs`, `crates/app/assets/fonts/`): Ubuntu Sans and Ubuntu Sans Mono lie in the program, so it looks the same on every
  computer. The concept uses Sofia Sans; it may take their place later.
- **Script** (`app-engine/src/script/`, `crates/app/src/script.rs`): `write` turns steps into lines with their live numbers, `read` turns a typed line
  into a step or answers a question. `pick.rs` finds words for edges and faces. Every test of `app-engine` also runs the script it gets
  and compares volume and surface of every body (`tests/common/mod.rs`; `SCRIPTS=1` prints them). A typed blind hole
  gets the tip of a drill, which the language does not have. `.offset`, `.scale` and `.section` have no step.
- **Edges of the part in a sketch** (`app-engine/src/ties.rs`, `crates/app/src/sketch/edges.rs`): a tied line is worked out anew from its edge before the
  sketch is solved. It lets go with "Let go of the original".
- **Project** (`app-engine/src/run/project.rs`, Shift P): a line is found exactly, by cutting a thin wall that stands on it out of the part; only the faces that nothing
  stands before get one. A floor of an engraved or raised shape is the part itself, moved along the way of projecting, so its form is that of the face.
  It goes to the side the sketch is drawn on if the part is there. A sweep can follow projected lines. Limits: the lines do not divide a face, and with "Onto"
  a shape goes on over the edge of the chosen face. `coils.rs` draws the lines, `smooth` rounds them for the eye only.
- **Curves in space** (`app-engine/src/run/curve.rs`, `crates/app/src/curve.rs`, Shift W): one step that is only a way (`Way`: the path, which side is up,
  and which way is out). A helix and a spiral are exact in the kernel, also on a cone. A line through points is one cubic spline whose bend goes on over
  every point, with spans as long as the points are apart; straight ones may have round corners. Numbers are measured from the plane or face it stands on.
  A sweep follows it with a wire, a tube or a sketch. `put` moves the sketch: its zero goes to the start of the way, its x points outwards (helix)
  or lies level. Closed ways out of plane turn an outline that is not round; the kernel spreads that evenly, but only where no corner is sharp.
  SolidWorks and Fusion files get what was swept as an exact solid. Limits: no rules between points, no curve along a formula, on a face or
  from two sketches yet.
- **Threads** (`app-engine/src/thread.rs`, `crates/app/src/coils.rs`): normally only drawn, as a thin line on the crest. "Cut the real thread" cuts a groove
  with the profile of ISO 68-1. The kernel can only cut a groove out of a plain shaft if it leaves the end at certain angles from the seam
  of the round face (`examples/turns.rs` measures which). So good angles come first and others follow; if none works, the step says so and offers to only draw it.
- **Section** (`cutting.rs`, `app-stage/src/slice.rs`): it opens through the middle and always takes away the half before the eye. "See the other side" takes the
  other half and goes round to it. A circuit board in its case is cut as well (`Stand::opened` in `cases.rs`): its cut faces have the colour of the thing and a line
  around them, without hatch (`Item::cap`), because hatch stands for what is made here. The skins of a board have gaps between colours, so they are cut
  together as one (`Read::loose`). Moving the cut takes about 3 ms with a full board (up to 10 ms for a level cut). `Cutting::cut` keeps 0.0002 mm
  more than is told, so that a floor exactly at that height is seen as a floor instead of flickering against the cut.
- **Variants** (`variants.rs`).
- **Which graphics card** (`set.rs`, `sleeper.rs`): "Automatic" takes the fast card unless it sleeps while another one is awake (Linux, NVIDIA). Waking it, or only asking
  it for its name, took 2 seconds at every start, so its driver is then hidden from the program. Programs that we open do not inherit that.

### What takes time

- **The guides in the window** (`manual.rs`): `F1`, the book in the bar, "Guides" on the first page and the search open them, and `F1` picks the one for A test holds each tool and its key against the guides `tools.md` and `sketches.md`: a new tool needs its row there.
  what is being done. Their words are the files in `docs/guide`, so GitHub shows the same. The program around this one adds its own
  (`Maker::guides`). What stands in bold in a guide has to be the name of a button; a test looks for it in the source. What only makes sense
  on the web stands between `<!-- web -->` and `<!-- window -->`. When a button gets another name, change the guide with it.
- **A bar is full only when the work is finished** (`going.rs`). If nobody knows how much is left, a line moves, with what is done now and for how long. Where the share is
  known but one step may take long (building, files of other programs), the line moves in what is left.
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
- **Bores stay bare** when a part is anodised: round hollows, seats and holes. A switch turns it off.
- Threads that are only drawn, and names on boards, are not in the picture.
- Tests use few points and passes (`App::pic_rough`, `pic_most`); `--do` takes 24 passes, and `fine 200` changes that. `photo name.png` writes a file.
- **One appearance for a face, a body and a component** (`app_doc::Wear`: a plain colour or a `Coat`): `Part.faces`, `BodyLook`, and `Comp` with its `bodies`. A face goes before its body, a body before the component (`Comp::on`, and `Asm::worn` with the assemblies inside). `crates/app/src/wear.rs` chooses it (`wear_on` is the only place that writes it) and puts it on the stage; the picture gets it as `Thing.stuff` and `Thing.skins`. File version 13, and only for files that have more than a colour on a body.
- `Coat::seen` says how a surface looks without the renderer; a test in `app-picture` holds it against the renderer's materials. On the stage each face can have its own (`Item.skins`, beside the marks in the shader).
- What is picked on the page for pictures gets the appearance in the design (`pic_design`). Only where one surface covers everything, for a body of an assembly inside another, and from a typed `look()` it is said for the picture alone (`Pic::faces`, `bodies`).
- **Material and appearance are two things.** A material (`app_doc::materials`) belongs to a body, brings numbers and a natural look (`Material.look`). An appearance lies on top, on a face, a body or a component, and changes no number. The closest one wins: face, body, component, then the look of the material. `crates/app/src/stock.rs` is the sheet of materials; it says when an appearance hides the material's look.
  - `Material::fits` lists the finishes a workshop really puts on it: they stand first in the sheet of appearances. `Material::finished` is the name for drawings and parts lists ("Aluminium 6061-T6, black anodised"). A plain colour never gets there.
  - One of the user's own has all its numbers in its id (`~name|...`), so a file needs nothing else. The list is `Settings.materials`. A change writes a new id into the open part and the list; other parts keep theirs. Files with materials that programs before version 13 don't know say 13.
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
  - **Pulled apart**: `Body.apart` tells how far a body moves, from `Asm::plan_apart`, as in the window. `Solids` then keeps a second set of moved bodies, and a view with `View.apart` (or made from such a view) uses that one: ask `Sheet::solids_of` for the right set before looking anything up. No size goes from one part to another there.
  - `Sheet::propose_all` makes all sheets: the views, one pulled apart from 3 different parts on, and the list on sheets of its own (`Sheet.list`) from 17 rows on. `keep_lists` adds and removes such pages when the assembly changes. From 26 different parts on numbers stand only on the sheet that is pulled apart.
  - Shading leaves out triangles nobody sees before it sorts (`shade::shown`). With 2.3 million triangles that took it from 73 s to under 3 s. An assembly of more than 20 parts is also cut into coarser triangles for the drawing.
- `paper name.pdf` (or `.dxf`, `.svg`) in the script of `--do` writes the drawing that is open.

### Strength and heat (`trial.rs`, `view/trial.rs`)

- What is asked (`app_doc::trial::Trial`) belongs to the part: saved, undone, and answered again when the part changes.
- One load alone is worked out for the size 1 and multiplied, so another number needs no new sum.
- A rough answer comes first, then the fine one, then the other load cases. A newer question stops the older sum.
- The words (`verdict`, `rows`, `trust`, `missing`) are free functions: the page and `--test` say the same.
- Closer than one cell to a held face the stress does not count: where a hold ends, it is endless in the sum and not in reality.
- The guide is `docs/guide/strength-and-heat.md`: change it together with the buttons.
- Not there yet: buckling, vibration, wear, sliding contact, trying a change beside the old answer, a report as a file.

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
