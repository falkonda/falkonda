# Assemblies

Parts, sub-assemblies and circuit boards, held together by joints. For whoever uses it: [guide/assemblies.md](guide/assemblies.md). This page is for whoever changes it.

## Where what is

| | |
|---|---|
| `crates/app-joint` | the engine: components, places, joints, the solver, dragging, movement. Knows no shape and no screen |
| `crates/app-gear` | reads off two shapes how they drive each other: teeth, diameters, the pitch of a rack, the lead of a thread, the lift of a cam |
| `crates/app-doc/src/assembly.rs` | what the file holds of an assembly: which part each component shows, colours, poses, what may overlap |
| `crates/app-doc/src/setup.rs` | variants, and an assembly inside another one that stands in a position of its own |
| `crates/app-stage/src/near.rs` | which of thousands of boxes touch, without asking each about each |
| `crates/app-doc/src/circuit.rs`, `app-engine/src/run/circuit.rs` | a circuit board as a part: its true outline and holes, a box for each part on it |
| `crates/app-doc/src/stepfile.rs` | names and colours of the solids in a STEP file, in the order in which the kernel reads them |
| `crates/app-stage/src/touch.rs` | whether two bodies run into each other, how deep, and how near they are |
| `crates/app-film/src/joints.rs`, `save.rs`, `same.rs` | the same from a PartScript: `join`, `drive`, `couple`, `clearance`, `assembly`; which bodies are the same shape |
| `crates/app-picture/src/motion.rs` | joints that move in a video |
| `crates/app/src/asm/` | the window. `mod.rs` holds [`Asm`], `act.rs` what the mouse does, `joining.rs` a new joint, `linking.rs` motion links, `check.rs` the checks, `bodies.rs` bodies become parts, `apart.rs` pulls apart, `list.rs` the parts list, `many.rs` rows, circles, holes and mirrors, `mirror.rs` whether a part is its own mirror image, `swap.rs` another part in place of one, `howto*.rs` the assembly instructions |
| `crates/app-build` | how it goes together: order, drawings, PDF, page for the browser, pictures of the film |
| `crates/app-chain` | tolerance stack-ups: the chain between two faces, how far the gap may go, how many do not fit, the cheapest way out |
| `crates/app-doc/src/many.rs` | what the file holds of a pattern (`Many`), and the copies and joints that come of it |

## Decisions

- **A component shows a part of the project, it never holds a copy.** Change the part and it changes everywhere. A tab with an assembly is a `Work` with an empty part and `asm`.
- **A joint sits on two places**, each a frame on a named face. When the part changes, the place is found again by the name of the face; when the face is gone, the joint stays where it was and says so.
- **The kind of a joint is guessed** from the two places (a hole and a shaft of the same width turn), and the reason is shown. All eight kinds can be chosen by hand.
- **Something always stands on the ground**, the first part unless told otherwise. Otherwise a drag moves everything and nothing is learned.
- **A drag keeps every joint exactly closed**, also in closed chains, and picks the nearest place that is possible. Ends of joints, and with "Stop at contact" other parts, hold it back; the tag at the pointer says which.
- **What runs into each other is orange** (`Asm::orange`), unless `Settings::clash` says no. Nobody chose yet: orange up to 20 pieces (`check::MANY`), above that only the two that are picked, because an imported engine was orange all over. The dots in the list at the left go with the colour, the lines under Checks don't. "All of them are meant to" puts all pairs into `Assembly::meant`, and those don't stop at contact either.
- **Overlaps are judged on the true surfaces**, not on triangles: a shaft of 8 in a hole of 8 touches, and is no fault. Free-form faces are judged by how far their triangles really bulge.
- **Four or more equal bodies become a group** that is folded and moves as one piece: 84 magnets are one line. The parts list still counts them.
- **A click takes what the list shows**, and the list goes there: a closed group first, then with every further click one level deeper, down to the part. A closed group over something picked is marked too.
- **A click in the list finds the part** (`crates/app/src/sight.rs`, also for the bodies of one part): the view goes there without turning, everything else fades if it covers the part, and `Esc` leads back. Nothing is opened or changed by it, and the view stays where it is if the part is seen well already.
- **A board goes into the case that was made around it** by itself, and follows its file. A box stands for each electronic part in checks; what is drawn is the real board.
- **A part can take edges and faces of its neighbours** ("Edit in place", `crates/app/src/within.rs`). Each part it takes from is a step at its beginning (`app-doc/src/beside.rs`, file version 59): which part, in which assembly, beside which component, and where it stood, seen from here. That step makes no body (`app-engine/src/run/beside.rs`); the other part is built by the same engine, and its faces get names that begin with the number of the step, so everything that takes a face or an edge works as before. The number is worked out from what it means, so nothing ever has to be renamed.
- **The place is the one from when something was taken.** Otherwise opening a hinge would bend the lid. The window says when the parts stand elsewhere now, and a click takes the new place.
- **Two parts never wait for each other.** `beside::rests_on` looks through all parts between them, and the click is refused with the reason. In a damaged file such a part is left out.
- **Nothing breaks when the other part goes.** Lines stay, and faces something stood on become planes in the same place (`free_of`).
- **A double click in the list opens nothing**, a click there only finds. The way into a part is the button "Edit in place", `Enter`, or two clicks on the stage.
- **Copies are true components** (`Many`, file version 60). Each has its own number, kept by its place in the pattern, so another number of copies leaves the others and whatever is joined to them alone. The joints that hold the original are made again at each copy; a copy without a joint to hold it is held to its original. Copies are not listed one by one at the left, but the parts list, the checks, the drawing and the simulation see them.
- **Links are copied with their joints** (`bring_joints`): three planets go with one sun and one carrier. If the original drives something outside, its copies follow that instead. A follower that is copied around a cam gets the law turned by its angle, so that it is lifted later. Copies are never counted anew; they take the numbers of their original.
- **Holes tell the pattern**: a pattern along holes keeps the name of the step that made them. One hole more in the part is one copy more.
- **Mirrored**: a part that is its own mirror image is used again, turned over. Only what truly has a left and a right gets a mirrored shape (`Comp::flip`, the part flipped at its own x), listed as a part of its own.
- **Another part in place of one** keeps the component and its number. Each place that a joint holds is looked for on the new part by kind, size, direction and end, all together, so that the part does not turn over. What finds nothing is switched off and said, never deleted.
- File version 8. A project without an assembly keeps its older number.

## A whole product runs

`app-joint/src/ride.rs` (joints as a mechanism with masses) → `app-run` (motion with friction, ends and weight, and the trait `Power` for whatever turns the shafts) → `app-doc/src/runs.rs` (what the file keeps: which motor moves which joint, which joint presses what, the programs, where down is) → `app-board/src/live.rs`, `product.rs`, `runner.rs` (the real board of the ECAD as `Power`, and a thread that takes orders and gives pictures) → `app/src/asm/running.rs` (the page and `cad-app run`).

- **Board and mechanics go in steps of 1 ms**, shorter when something is fast. The shaft of a motor carries the mass that it feels from the whole mechanism, so a motor and its arm are one motion and not two that chase each other.
- **What is simulated is never kept.** While it runs, saving writes how the joints stood before, and Stop puts them back there.
- Tests: `app-run` against formulas (pendulum, energy, gears, ends); `app-board/tests/product.rs` and `app/src/walk_run.rs` with the board, the program and the arm of `docs/examples/barrier`.
- **Contacts** (31 December, file version 51: `Runs::touch`, `loose`, `grip`, `bounce`, `floor`). `app-run/src/near.rs` finds where two surfaces of triangles are near each other, before they touch; `touch.rs` works out what each contact does. Joints stay as exact as they are without it: a contact is only added to them.
  - A step ends with speeds at which nothing comes further than to where it touches. What sticks does not creep, what slides is not lifted by it. Each connected set is solved for itself: a warm start, then Gauss-Seidel, then Newton with all of them at once, then ADMM (Carpentier and others, 2024) for what is badly shaped, such as heavy on light.
  - A motor feels a wall through the mass that `Machine::bears` tells it: a shaft that cannot get on seems very heavy. So the board brakes, takes its current and says that it is stuck, as in life.
  - Bodies that a joint or gears tie, and that touch right there at the start, are left out (`Told::through`). So are pairs that stand in each other; those without a joint between them are said (`Told::clash`).
  - The engine "Motion" (a copy of the Rust port of MuJoCo) is not behind this page: it holds joints with springs, and here they are exact. Only the search for contacts is the same in both.
  - Tests: `app-run/tests/touch.rs` against formulas (slope, bounce, tower, spin, 1000 to 1, motor against a wall, gripper, a full box), `app-board/tests/product.rs` with the barrier, `walk_run.rs` by clicks.
  - A box with 36 tumbling parts goes at about 0.4 of its true speed; single things go in real time.
- Without a circuit board `Making::board` is None, and only weight, contacts and the hand act.
- Gaps: one friction for all parts, not one for each material; no motor without a board; more than 24 loose joints stay still; the mass of a servo's own gears is left out; ball joints can't be led; only the first board of an assembly runs.

## Robots

`crates/app-robot` reads URDF, xacro, SDF and MJCF into one model (`Robot`: links, joints, motors, loops, stances; metres and radians), and writes it. `asm/into.rs` makes a project of it, `asm/out.rs` a robot of an
assembly. The window part is `crates/app/src/robots.rs`, with the command `cad-app robot`; a script says `robot([...],"arm.urdf")`. The guide is `docs/guide/robots.md`.

- **What joints alone don't say is in `app-doc/src/robot.rs`** (`Assembly::robot`, file version 61): mass and inertia of the file (`Heft`, wins over the material), shapes for contact, force, speed, damping, motors. It is kept
  through every change, and goes out as it came. `Asm::mass` and `Asm::weights` go by it, so Simulate does too.
- **What cannot move against each other is one link.** The joints between those become a tree (the shortest from the ground); the ones left over close loops. A link of a file stays one of its own (`Limb::own`), so nothing melts together on the way.
- Cylindrical, slot and planar joints become two or three simple ones with a link of 0.1 g between. SDF and MJCF keep ball joints, URDF does not.
- **Shapes for contact**: box, cylinder, ball or capsule where one fits within a hair (`fit.rs`), else a hull with at most 128 corners.
- **Motors**: those of the board (`runs.leads`) if there are some, else one in each joint, critically damped at 6 Hz for what hangs on it, at least.
- A robot goes into a folder with its own name (`pack::beside`), because `package://` and Gazebo look for it by that. A folder with anything else in it is never touched.
- The world: a link called `world` that weighs something is `world_link` in all three, since simulators mean the ground by it.
- **Gears, belts and racks** (`app-gear`) go out as a joint that follows another. One that follows several, such as a planet on its carrier, is a `Tie`: MJCF holds it with a tendon, in URDF and SDF it turns by itself, with a note. Cams are left out. A coupling along a curve (a knee) comes in as the nearest straight line over the way its leader goes, and the note says how far that is off.
- Limits of a finger that would hold the one it follows almost still are left out, with a note: public files have such mistakes, and simulators overlook them.
- **Checks.** `tools/robots` (its own workspace, needs libmujoco) holds what `examples/poses.rs` wrote against MuJoCo, and `robots stand file.xml` lets one stand on its motors; `examples/through.rs` goes file, assembly, saved project, robot; `examples/tour.rs` through all three formats; `examples/same.rs` compares two files; `examples/broken.rs` damages files.
- Not there: sensors and plugins (`<gazebo>`), textures, tendons and muscles of MuJoCo (said in the notes), soft bodies, several robots in one world, painted faces.

## Cables, hoses and pipes

`app-doc/src/cables.rs` (what somebody asked for, file version 56) → `crates/app-cable` (how it runs) → `app/src/asm/cables.rs` (stage and hand), `cabling.rs` (panels), `flat.rs` (drawing, tables and `cad-app cable`), `solid.rs` (true bodies for STEP), `looms.rs` (the cables of the board app, read by `app-board/src/harness.rs`).

- **The file holds only the wish**: points, thickness, smallest bend, air, a length if one was given. The way is worked out anew each time, beside the window (`plan.rs`), and only for cables whose surroundings changed.
- **What bends is an elastic rod of fixed length** (`chain.rs`: points at equal distances, Newton steps with a band matrix, augmented Lagrange for length, ends and what it touches). `seek.rs` finds a first way around everything with A*, `lay.rs` pulls it short, or lets it hang with the length it got. In the short mode the pull along a piece has the part that comes from the bends getting tighter as pieces get shorter; without that S-bends stop too tight.
- **A pipe is straight pieces along the edges of the case** (`pipe.rs`), and straight across where the ends are nearer than two bends.
- **It is tried at every position of the joints that move it** (`travel.rs`): each joint from end to end in up to 22 steps, up to three together, at most 220. The length is the shortest that reaches at all of them. A joint without ends goes until parts touch. The shape on the stage starts from the nearest position that was tried, about 1 ms each.
- **What stands still is laid first** and is in the way of what comes later: pipes, then hoses, then cables. Two that both move do not see each other.
- **A point on a face remembers that face** (`Grip`), and a plug of a board its name (`looms::PLUG`), so both are found again when the part or the board changes.
- **A plug says where its cable goes in** (`Mouth` of `app-board`), so any click on it is right.
- Bends nobody typed are a rule of thumb: 4 times the thickness for a cable at rest, 8 times moving, a hose 5 and 8, a pipe 2, an elbow 1.5; loose wires that move 10 times the thickest wire. The panel says that the data sheet knows better.
- **Where the usual bend has no room**, the widest that has is looked for (down to 3 times the thickness, a hose 4) and `Run::usual` says what it should be. Before that a cable in a flat case ran around the house: 448 mm instead of 94.
- **Where no way leads through** (`seek.rs`): the search also looks from the other end, since a shut case is small inside and endless outside. One failure ends it, as another direction or bend would not help. If only one position has no way, such as a lid that shuts on the cable, that position is named.
- **What branches off** in a cable of the board app gets a fixed place on the first component (`Run::rests`): one that nothing comes near at any position, near the wanted length. In truth it hangs freely there.
- **Wires do not turn in their plugs**: `Run::strands` spreads the twist that the lid makes along the whole length.
- **In a film a cable is many short round pieces** (`beads.rs`), because the renderer moves bodies that keep their shape. In drawings and STEP it is one body.
- **In PartScript** (`app-film/src/cables.rs`) `cable` is a check like `clearance`. It is in the project of `assembly`, not in films of the script itself.
- **The search has a purse** (`WORTH` in `lay.rs`, counted in work and not in seconds, so that every computer finds the same). A try ends as soon as it is worse than the best one. Without both a branch in the air with no room took minutes.
- **Between two plugs the wires come from the boards** (`harness::pins`, `cables::wired`): same net to same net, else pin to pin.

## One part drives another

`Link` in `app-joint` ties the numbers of two joints. `How` says what it stands for: gears, a belt, a rack, a cam or only a ratio. The window calls it a motion link (Fusion 360: Motion Link; SolidWorks: gear, cam, rack and pinion mates).

- **The numbers come from the shapes, not from the user.** `app_gear::offers` cuts both parts across the axis, finds how often their outline repeats, and gives a list of what they could be, the best first, each with its reason. `sure` is false where the shapes don't say it; `warn` where they never fit together.
- **The movement of both against what carries them counts**, so planets on a carrier need no kind of their own: `Assembly::pairs` finds the joints, and `Link::with` holds the further terms.
- **A cam is a law** (`law.rs`): 720 lifts over one turn with a smooth curve through them. It is a row of its own among the loops, because no fixed ratio stands for it.
- **`Assembly::drives`** (file version 52) keeps which two parts were clicked, and whether somebody typed the numbers (`own`). When a part changes, everything that is not `own` is read again (`App::link_again`), with the way round that was chosen.
- **The second one moves up to half a tooth** when it is linked (`Offer::fit`), so that teeth stand in gaps. In a script nothing moves: every body stands where it was built.
- Two parts that a link ties do not stop each other with "Stop at contact", and do not push each other in Simulate (`Ride::tied`).
- Measured (`app-gear/tests/shapes.rs`): teeth of linked gears reach at most 0.012 mm into each other over a whole turn; the lift of a cam is within 0.00001 mm of the formula. In Simulate a rack that falls with its pinion goes 35.90 mm in 0.1 s, the formula says 35.94 mm with the wheel taken as a plain ring.
- Tests by hand: `app/src/walk_linking.rs`; engine: `app-joint/tests/cams.rs`; scripts: `app-film/tests/joints.rs`.
- Gaps: helical gears on crossed axes other than a worm are taken by their teeth and may need **The other way round**. A pulley with a rim is measured at the rim: type the diameter where the belt runs. The numbers of a link are not parameters of a part.

## Gears that carry their load

`crates/app-cog` works out the strength and proposes sets; it knows no document and no kernel. `app-doc/src/gears.rs` is one gear as a step of a part, `sets.rs` a whole set in an assembly (`Assembly::gears`, file version 71), `app-engine/src/run/gear.rs` makes the solids, `app/src/asm/gearing.rs` is the sheet. The guide is `docs/guide/gears.md`: change it together with the buttons.

- **Pairs, rings and planets go by ISO 6336, edition 2006**, as far as it stands in public texts (ISO 9083:2001, IACS UR M56) and in printed examples: method B, with the real shape of the root. Newer editions (2019) judge bending of slanted teeth and pitting a little differently. **Worms go the way of DIN 3996 and ISO/TR 14521**: contact lines after Hertz, worked out line by line, with no constant that was fitted.
- **Checked against 14 published examples** (`app-cog/tests/published.rs`). Forces, stresses and safeties come within 5 %. Beyond that, each with its reason in the test: shape factors of two examples that leave out a term (up to 8 %), stresses of four speeds of a gearbox where the factors for load were not printed (root up to 15 %, flank up to 10 %), play where the maker counts a tolerance of the axes (5 to 6 %).
- **Plastics are rough**, and the sheet says so: one strength at room temperature for each, made smaller with the cycles. A print is not a moulded gear.
- **A ring counts its teeth below zero** in `app-cog`, as DIN 3960 does, so that one formula holds for both. `Gear` counts them as people do.
- **A set is its numbers** (`GearSet`): what was asked, and what came of it. `GearSet::plan` says which parts, joints and links that makes and where each stands; `Assembly::lay_gears` puts them in or brings those that are there to new numbers. Components, joints and links keep their numbers, so everything that hangs on them stays. When one part of a set is deleted, the rest stays as ordinary parts (`sweep_gears`).
- **A gear somebody has worked on keeps what was added** when the set changes, and both are one step back. Otherwise parts are shared: the same gear is there once.
- **The worm wheel is cut by the true shape of its worm**, section by section, a little out past its edge before the blank cuts it, so that no surface ends in a point. It takes 6 to 8 s without optimising, far less in a release.
- Half of the play lies on each side: measured on the solids over a whole round, the flanks of seven sets stay half the play times the cosine apart, never less (`app-engine/tests/sets.rs`), also while Simulate turns them (`app/src/walk_gears.rs`).
- **Two versions** (`app-differ/src/gears.rs`): a set is compared, brought back and merged as a whole, as one of its numbers is worth nothing without the others. Where two people changed it, one of them wins, that is said, and `Project::follow_gears` brings its parts and axes to the numbers that won.
- `plan::Set::pulls` gives the forces on shafts and pins, for whoever works out bearings.
- Not there: bevel and hypoid gears, racks, chains of several steps at once, tip relief, scuffing and micropitting (ISO 6336-20 to 22), loads that change over the life, how warm it gets. Nothing was cut or printed yet.

## Does it still fit

Tolerance stack-ups: `crates/app-chain` is the calculation, `app/src/asm/stack*.rs` the window and the command `cad-app stack product.cad --csv folder`, `app-doc/src/stack.rs` what is kept (file version 69).

- **The chain** (`find.rs`) is the shortest way over faces that touch, joints, and sizes within a part, along the line between the two faces. A pin in a hole is a place with play.
- **Joints that turn** (`turn.rs`): every size that holds a joint is moved a little, the assembly is solved again, and the slope comes from that. Ends of the gap are then worked out exactly, and 12,000 are tried by chance, if it bends by more than 0.2 %.
- **Statistics** (`sum.rs`, `law.rs`): the curves of all sizes are folded into each other. No guess that the sum is a bell, except where joints bend.
- **Make it fit** (`mend.rs`) looks for the cheapest set of tighter tolerances. What a tolerance costs is a model after Armillotta (2020), not prices of a workshop.
- **Where a tolerance is from** (`stack_tol.rs`), in this order: typed, drawing, norm of a bought part (ISO 492, 8734, 7089, 6885, DIN 471, threads 6g, h13/h14, js15), seat or fit guessed from what sits in it, 3D print, ISO 2768.
- A script says it with `stackup(a,at,b,end,min=,max=,out=)`; its faces are told by a place on them (`Face::at`, step 0) as nobody knows their names before the part is built.
- Checked against published examples (`app-chain/tests/published.rs`, `turning.rs`), to their last digit: CASIM (a row with play, a lever), a gearbox shaft at three rules, a housing at 1.5 times RSS, bearings on a shaft,
  blocks of a course, the one-way clutch (4.0838 to 5.4405), a slider-crank at its furthest (215.1642861 to 218.053365). By hand in the window: `app/src/walk_stack.rs`.
- Not reached: the statistical ends of two of these papers, as they are no sum of squares (clutch 4.3585 to 5.2625, here 4.3611 to 5.2600; slider-crank ±1.170 by chance, here ±0.993).
- Gaps: no angles, no form and position tolerances, rollers that touch a round face only along a line are not found, no joints inside of a nested assembly, a typed tolerance does not go onto the drawing.

## How it goes together

Assembly instructions: `crates/app-build` finds the order and draws the pages, `app/src/asm/howto*.rs` is the window and the command `cad-app howto product.cad --pdf a.pdf --html a.html --film a.mp4`,
`app-doc/src/howto.rs` keeps what somebody changed (file version 62; an order that nobody touched is not kept, it is found again).

- **It is taken apart, and that turned round** (`plan.rs`). What nothing holds back goes first, and its screws before it. They are one step together, as are equal parts. A part may leave along 6 main ways, the axes of its
  own holes and faces, and two of them one after the other. Screws, nuts and rings go along their own line only.
- **In the way or not is judged twice.** First with triangles along the way (`block.rs`, at few places close to where the parts touch), then the order that came out once more and closer (`World::sure`). What the second look finds goes back to the first.
- **Touching is allowed**: as deep as the parts already stand in each other, and a quarter more for what is pressed in. Threads by what the screw is.
- **What never comes free** is said, not hidden: those parts come as one "ready made" piece and the page tells why (`World::stuck`, `World::put_together`, `Kind::ready`). It is no proof that there is no way, only that none was found going straight.
- **Screws are known by shape, then by name** (`howto_parts.rs`): a hexagon or a socket gives the size of the key.
- Tests read the pages as somebody else would: `app/src/walk_howto.rs` takes only the words and numbers of the printed pages, brings each part in from where the page says, looks with the true surfaces whether it runs into something, counts
  that each part came once, and then clicks through the window in that order.

Five public assemblies go through that test. The barrier is in `docs/examples`. The others are not in this repository; `HOWTO_FILES=folder cargo test -p app --lib walk_howto` takes them from a folder, without it those five tests pass without looking:

| File | Where from | Parts | Steps | The whole command |
|---|---|---|---|---|
| `docs/examples/barrier/barrier.cad` | here | 3 | 3 | 0.1 s |
| `as1.stp` | CAx-IF, library of STEP files | 18 | 3 | 2.1 s |
| `timing_assembly_tensioner.cad` | NIST, belt drive of the assembly task boards, public domain | 9 | 8 | 1.3 s |
| `taskboard_5_assembly.cad` | NIST, task board 5 | 57 | 9 | 8.8 s |
| `Task_Board_belt_drive_Assembled.cad` | NIST, the whole belt drive | 70 | 37 | 29.5 s |

`sprocket_slide_tensioner.cad`, also of that belt drive, is a sixth (3 parts, 2 steps, 2.6 s). The SolidWorks files of NIST were opened with `cad-exchange` and saved. Times on 4 cores, opening the file included, files not written.

- Gaps: cables are only named in the last step; nothing is tilted or turned on its way; no check whether a hand or a tool has room; a belt is bent in thought only as far as "pressed in" allows; the note is the only place for a torque.

## Variants, and positions of nested assemblies

File version 67. `app-doc/src/setup.rs`, in the window `asm/setups.rs`, tests `walk_setups.rs`.

- **The components always say how it is now** (`Comp::out`, `row`, `setup`). A variant (`Setup`) remembers that, and `keep_setup` after every change writes it into the one in use, like the table of variants of a part. Components that come later are in all variants.
- **Copies of a pattern go with their original**: leaving it out leaves them out too (`with_copies`), and copies that come later are in every variant as the original is there. One copy alone can be left out as well.
- **Left out is not hidden.** What is left out is not in `all_in`, so it has no pieces: nothing builds, weighs, draws, counts or exports it. `Assembly::without` gives the assembly without it and its joints, for the checks, for what nothing holds, for Simulate and for cables. Dragging by hand still uses all joints.
- **A nested assembly** names a variant (`Comp::setup`) and where its joints stand (`Comp::stands`, all of them as numbers, not the name of a pose). `Assembly::as_in` makes the assembly that component shows, `App::nested` keeps it. Joints that follow others by a gear, or are held, are left out of it.
- **A joint on something inside a nested assembly** knows the way down to the part (`Grip::inner`), so it comes along when that moves. Joints from before file version 67 don't know it and stay where they were.
- Gaps: a nested assembly moves by its panel, not by pulling at it on the stage. Cables that end on a part inside a nested assembly stay where they were when it moves. A variant holds no joint positions of its own: that is what poses are for.

## Thousands of parts

Nothing may look at all parts for each part, and nothing may be worked out anew in a picture in which it did not change.

- **Who holds what**: `app_joint::Tree`, made once for each state (`rev`). `Asm::kept` holds it with the sums of mass, size and what nothing holds. While a hand pulls, masses wait until it lets go.
- **The list** (`left.rs`, `Sight`) makes only the rows in sight from 300 rows on.
- **Shapes** (`act.rs`, `Shapes`) are ordered once, whatever is hidden last, and are put in as often as leaves the window free in between.
- **Drawing** (`app-draw/src/stage.rs`): equal shapes are one call with many places. What an item looks like is only sent to the card when it changed. Old cards without storage buffers draw one after the other.
- **Simpler shapes** (`app_engine::simpler`, `Mesh::far`) for parts less than 64 and 16 points wide in the picture, made beside the window when there are more than a million triangles. Equal ones share them. Faces and edges keep their numbers, so colours and picking stay right; picking always uses the true shape.
- Measure it: `walk_large::measure` and the test `thousands_of_parts` of `app-draw`, both say how in their files.

## Measured

Made-up assemblies of 10,000 parts, 60 different ones, on 4 cores without a graphics card, in ms. Each movement counts from the hand until the picture is ordered:

| | one long list, before | now | groups of 100, before | now | 200 times an assembly of 50, before | now |
|---|---|---|---|---|---|---|
| all parts show | 17,930 | 476 | 5,107 | 614 | 2,524 | 360 |
| everything checked too | 28,867 | 4,063 | 15,201 | 3,074 | 12,427 | 3,372 |
| the view turns | 971 | 5 | 187 | 7 | 31 | 5 |
| the pointer moves | 1,009 | 9 | 199 | 14 | 41 | 8 |
| a part is clicked | 2,454 | 48 | 511 | 72 | 126 | 39 |
| a part is pulled | | | 206 | 13 | | |

With all 10,000 in view it is 9.2 million triangles, and 1.3 million once the simpler shapes are there. To order one picture took 26 ms, now 7. Without a graphics card that could be tried, 60 pictures a second on a usual card is worked out, not seen.

The actuator of 120 Nm (260 parts, 31 different ones): opened as an assembly in 9.7 s. The check found 1.36 mm of overlap between two printed parts, balls that stood 0.28 mm in their races, and bolts that were too long; `overlap` of PartScript confirmed each.

A block 1000 times (40 × 25), in the test build without optimisation: made in 23 ms, another distance 33 ms, one picture 28 ms, one left out 19 ms (`walk_copies.rs`).

A cable of three wires between two boards in a case with a lid (test `from_plug_to_plug_and_the_lid_opens`): 100 mm, and the line on the stage is 100.00 mm at 0, 7, 33.3, 61, 84 and 110°, its tightest bend R 14.2 of 14 allowed, 1.0 mm of air. Laid in 0.2 s. Twelve cables through one hinge: 1.6 s, then 0.24 ms for each picture. No way at all: 2 s until it says so. 49 random cases (`tests/lid.rs`): 47 good, 2 with the fault named, none wrong.

## Not there yet

- A script has no words for a part that takes from another one: each part is a script of its own, and its lines are written as they are now, with a note.
- A part that was made in place is not joined to anything by itself.
- Fillets, holes and patterns take nothing from a neighbour, only sketches, planes, the ground a shape stands on and "Up to a face".
- Two cables that both move do not see each other. They can run through each other in between.
- Weight does nothing: a long loose cable does not sag.
- No data sheets of cables: bends are rules of thumb until somebody types them.
- Cables are not copied by a pattern or a mirror. They do go along to a part that is put in place of another one (`swap.rs`, `hang`).
- Patterns along a curve, patterns that change their size from copy to copy. A PartScript needs no words for them: a loop with `join` makes a row or a circle there.
- Mates of SolidWorks files, and joints of Fusion 360 that tie two others together, such as gears.
- Links over a joint that turns every way, such as bevel gears of a differential in a ball. A belt around more than two wheels: link them one after the other. A Geneva drive, where parts let go of each other: that is what contacts in Simulate are for.
- Slots as places that a joint knows by itself.
