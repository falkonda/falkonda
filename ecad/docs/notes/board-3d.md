# 3D board view
On falkonda main since 2026-12-25: `ecad-solid` (PR 19), `ecad-space` (PR 22), `ecad-render3d` (PR 36), shown in the app window (PR 44, `crates/app/src/space.rs`, Alt 3).

- `solid`: reads STEP (kernel OCCT-Rust, as in PartScript, git dependency, about 220 MB to download, plus an own parser and a simple mesher as fallback) and VRML 1 and 2 into coloured triangles.
- `space`: the board as a body, holes, where models stand; `Shelf` reads models in the background (on the app's shared threads, a few at a time) and keeps them on disk. Raise `VERSION` in `shelf.rs` whenever `ecad-solid` gives other triangles, or old ones stay in the cache.
- `casing` (from 2026-12-26): bodies drawn from the dimensions of the data sheet: bent leads, seam, mark of the first pin, laser printing, solder on the pads. Kinds: leads at the sides, QFN, balls, resistor, capacitor, DIP, pin header, and in `power.rs` packages with a tab (TO-252, SOT-223) and upright ones (TO-220, TO-247, TO-92). The dimensions are one line of text in the field `Body` of the footprint, and `ecad_casing::footprint` writes it when the height is known. `Marking` (or else `Value`) is printed on the part, `\n` starts a new line. Leads through the board count from the first pin, all others from the middle. Not drawn yet: diodes, coils, TO-220, SOT-223, connectors with a box, modules with pins and boards such as XIAO; those keep the plain estimate of `space/src/made.rs`.
- **Our own models** (from 2027-01-01): `crates/models/data/own.pack`, 7,845 parts drawn with every detail by scripts in falkonda/parts, folder
  `bodies` (read its README). `Finder::own` takes one for each footprint of a library by the footprint's name, unless the footprint names an
  unusual model; `Finder::look` takes ours for a path into KiCad's library too. Then files, then KiCad's pack. A material's name in the STEP file
  says whether it is metal and how rough (`solid/src/step/style.rs`). `casing/src/dress.rs` adds solder and the printed marking to any model.
  The pack keeps equal bodies once, and what repeats inside a body (openings of a socket), which took it from 30.7 to 14 MB. Large parts are cut
  into coarser triangles (`read_models` in `xtask`). Compare with KiCad's sizes: ignored test `sizes_against_kicad`.
  **For footprints with names of their own** (`space/src/fit.rs`) the letters before the part's number, the pads and what the names hint at tell which of
  ours it is: `space/data/pads.pack` (72 KB) has the pads that each model stands on. Write it again with `xtask own-pads` after every `own-models`.
  Which parts of a board get what: example `fits` of `ecad-space`. On five boards of strangers it was 386 of 413 parts (BeagleBone Black), 240 of 300,
  547 of 696, 230 of 302 and 726 of 860; most of the others are test pads, connectors and large BGAs that we have no model of. Plugs need the same body
  too, as many have the same pads. Such a part counts as an estimate, as its height is that of the usual one.
  Exports (STEP, 3D PDF) and the case use ours as well; `step/src/shell.rs` makes flat faces of their triangles and takes out those without an area.
  Heights of most connectors (JST, Molex, Samtec) are not read from data sheets yet; those of Phoenix Contact MKDS and SPT are.
- Parts without a model and without a `Body` (from 2026-12-26): `ecad_casing::recognize` (`known.rs`) finds the body by the names and by the places of the pads. It knows radio modules, pin headers and sockets, and moulded packages with a usual name (SOIC, TSSOP, QFN, LQFP and others) in sizes for which KiCad has no model. A footprint of an own library works too: a module is also found by its size alone, and if its drawing is wrong, the pads tell where it stands. A field `Height` or `Body` always counts more.
- Radio modules (`radio.rs`): own thin board, shield, printed or ceramic antenna, socket, cut contacts where the pads reach over the edge, name and QR code of the marking. No logos and no approval numbers, as those belong to others. Height and size of the Espressif modules are from its list of modules and its data sheets; its terms forbid scraping, so look things up one by one and don't fetch in bulk. Not in any source, so by rule or by eye: the size of the shield, the line of the antenna, the place of the socket on the small modules. For other makers only the size of the footprint is certain (`is_sure` is false, and the window counts them as estimates).
- Modules of Espressif use our body instead of the built-in model of KiCad, which lacks marking and antenna. A model file that the person has still comes first.
- Pads for springs or clips have no body: all pads lie on the board, `exclude_from_bom` is set, and there is no paste or the name says so (`is_bare` in `made.rs`).
- `Part::is_guess` says whether a body is an estimate; the window counts only those.
- A footprint with only pads of the kind `connect` and no paste is copper of the board itself (a plug cut out of the board, a solder bridge) and gets no body (`is_bare` in `made.rs`).
- Several boards in one picture: [products](products.md). Boards that bend: [rigid-flex](rigid-flex.md).
- `render3d`: wgpu. The board's face is put together per pixel from coverage, so it is sharp at any zoom. 24 pictures are averaged while nothing moves.
- App: `App::in_space()` says whether 3D is shown, the state is in `App.depth`. The selection is the shared `doc.selection`. A new command that only makes sense on the flat board goes into `Command::is_flat`, and then leaves 3D first. Code that flies the flat camera or draws marks must call `leave_space()` first.
- PR 61: works with OpenGL too (check with `WGPU_BACKEND=gl`). Do not use `sample_mask` in shaders, it is not valid there. If drawing fails, the app returns to the flat board with a message.

- The colour of the solder mask comes from the board's stackup (`space/src/look.rs`), green if it says nothing. A black one looked like bare copper until 2026-12-26. The named colours follow a photo of real boards, not KiCad's viewer. A new choice of layers keeps the colours and the finish.
- The dots under "Solder mask" in the 3D panel, or `ecad mask BOARD COLOR [-o FILE]`, set it (`Edit::set_mask_color` in `board/src/stackup.rs`). KiCad 11 writes that colour into the gerber job file. A list of layers that has only colours is no choice of layers (`has_chosen_stack`).

- A board that bends is folded in 3D (`App.depth.fold`), and leaving 3D flattens it first, so the flat picture fits.

- `step` (from 2026-12-28) writes the board as a STEP file (AP214), text only and without the kernel. The board is exact: circles are
  found again in its outline (`plate.rs`), as the outline comes as straight pieces. A part's own STEP file is copied record by record
  (`ecad_solid::Exact`); all others are made of flat faces from their triangles (`shell.rs`), without what is printed on them. Copper,
  print and mask are not in it.
- `u3d` (from 2026-12-31) writes the 3D PDF: `ecad pdf3d`, *Make → Save it as a 3D PDF*. Bodies as in the STEP file, but with copper
  and print on the board as colours of its triangles. Written from the standard ECMA-363, first edition. `ecad-paper` puts the model into
  the page (`turning.rs`), with a still picture (`picture.rs`, no graphics card) for all readers that show no 3D. Points are not
  compressed beyond the PDF itself: blinker 8,282 triangles 0.14 MB, a board of 79 parts 91,279 triangles 0.9 MB in 0.6 s, one of
  1,198 parts 1.19 million triangles 5.8 MB in 2.6 s.
- A flaw found by it: the kernel gives the triangles of the largest face first and does not tell which way a face looks. Until then
  hollow round faces of models were lit from the wrong side, and a face that was lost could stand for another one (`cut.rs`).

- Numbers in colours (from 2026-12-31, `render3d/src/coat.rs`): `Renderer::coat` lays a picture on each side of one or many boards by its
  place in millimetres, also on the plates of a folded one, and `Renderer::tint` gives each part a colour. `tell` in `shade.wgsl` keeps
  light and shadow so weak that a colour can still be compared with the scale. The app uses it for "Power and heat"
  (`crates/app/src/dye.rs`); it draws new pictures only for a new report, another view or another supply.

- What shines (from 2026-12-31, `render3d/src/shine.rs`): `Renderer::shine` takes lamps and the pictures of displays. The 32 brightest
  lamps light up the board and the parts around them (`lamplight` in `shade.wgsl`), without shadows and never through the board; each has
  a light around it that always looks at the eye. The app gives it what the running board shows (`crates/app/src/live/shine.rs`): a lamp
  shines at the top of its part's model, a picture lies on the highest dark flat face that covers a quarter of the part, else on 84 % of
  the part. The upper edge of a display is found as on the flat board (`edge_up` in `live/glass.rs`).

## Checks
- 3D PDF: **the 3D picture was not opened in Adobe Acrobat or any other 3D reader yet; none runs in the cloud.** Page and still picture
  were read with poppler. The model is read back in `crates/u3d/tests/read.rs` by a reader of its own, written from the standard: every
  triangle, name and colour is where it belongs. That reader also reads a U3D file of KiCad 11 (`ECAD_U3D=file cargo test -p
  ecad-u3d -- --ignored`): 1,012 triangles, as many as in the STL of KiCad, between the right edges. KiCad leaves out the normals, so
  for those only our own reader speaks.
- STEP out: read with Open CASCADE itself (`pip install cadquery-ocp`, a tool for checking only): no invalid solid on a board with 31
  parts, the volume of a test board right to 0.001 mm³. Opened in no mechanical program by hand yet.
- Mask: `cargo test --release -p ecad-render3d --test mask -- --nocapture` draws a board in seven colours and measures them.
- Lamps and displays: `--test shine` measures that they shine where they are, light up what is beside them, and are not seen from behind.
- Colours: `--test coat` measures that they lie at the right place from both sides and are within 22 of 255 of the wanted ones.
- Positions: `kicad-cli pcb export glb --subst-models`, then `cargo run --release -p ecad-space --example against_kicad -- BOARD BOARD.glb ...`. 2,275 parts on 19 demo boards the same within 0.12 mm (2026-12-25). KiCad's export puts parts on the back about 0.09 mm lower than we do; accepted.
- Bodies: `cargo run --release -p ecad-space --example bodies -- BOARD.kicad_pcb`, then `shot3d` of that board. Look at the leads from close by after each change.
- Models: `--example look` in `solid`. 903 of 907 library models without loss.
- Pictures without a window: `cargo run --release -p ecad-render3d --example shot3d -- BOARD PICTURE.png [turn= tilt= zoom= at= fast flat choose=U1]`; of the app: example `shot` with the steps `alt key 3 up models`. In the cloud this needs `apt-get install mesa-vulkan-drivers`.
- Models are found with `KICAD10_3DMODEL_DIR` (KiCad's packages3D). The test `finds_moved_and_renamed_files` fails while such a variable is set.
- Always set CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16, or tests take over 10 minutes to build.

## Not done
Backdrills and countersinks, taking the board apart by layers, models renamed in newer KiCad libraries (DSUB). Runs on a real graphics card (RTX 3050, Vulkan, Wayland).

- 3D mice and fingers (from 2027-01-01): `Event::Fly` turns, moves and zooms in one step, `Event::Look` shows one side. The program around
  the board (`crates/falkonda`) sends them; the window of the board app alone does not read a 3D mouse. `Camera::lean` turns freely and
  then also rolls, `lean_upright` keeps the ground level. Every chosen view levels again. No real 3D mouse was ever tried.
