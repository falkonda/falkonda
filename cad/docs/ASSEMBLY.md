# Assemblies

Parts, sub-assemblies and circuit boards, held together by joints. For whoever uses it: [guide/assemblies.md](guide/assemblies.md). This page is for whoever changes it.

## Where what is

| | |
|---|---|
| `crates/app-joint` | the engine: components, places, joints, the solver, dragging, movement. Knows no shape and no screen |
| `crates/app-doc/src/assembly.rs` | what the file holds of an assembly: which part each component shows, colours, poses, what may overlap |
| `crates/app-doc/src/circuit.rs`, `app-engine/src/run/circuit.rs` | a circuit board as a part: its true outline and holes, a box for each part on it |
| `crates/app-doc/src/stepfile.rs` | names and colours of the solids in a STEP file, in the order in which the kernel reads them |
| `crates/app-stage/src/touch.rs` | whether two bodies run into each other, how deep, and how near they are |
| `crates/app-film/src/joints.rs`, `save.rs`, `same.rs` | the same from a PartScript: `join`, `drive`, `couple`, `clearance`, `assembly`; which bodies are the same shape |
| `crates/app-picture/src/motion.rs` | joints that move in a video |
| `crates/app/src/asm/` | the window. `mod.rs` holds [`Asm`], `act.rs` what the mouse does, `joining.rs` a new joint, `check.rs` the checks, `bodies.rs` bodies become parts, `apart.rs` pulls apart, `list.rs` the parts list |

## Decisions

- **A component shows a part of the project, it never holds a copy.** Change the part and it changes everywhere. A tab with an assembly is a `Work` with an empty part and `asm`.
- **A joint sits on two places**, each a frame on a named face. When the part changes, the place is found again by the name of the face; when the face is gone, the joint stays where it was and says so.
- **The kind of a joint is guessed** from the two places (a hole and a shaft of the same width turn), and the reason is shown. All eight kinds can be chosen by hand.
- **Something always stands on the ground**, the first part unless told otherwise. Otherwise a drag moves everything and nothing is learned.
- **A drag keeps every joint exactly closed**, also in closed chains, and picks the nearest place that is possible. Ends of joints, and with "Stop at contact" other parts, hold it back; the tag at the pointer says which.
- **Overlaps are judged on the true surfaces**, not on triangles: a shaft of 8 in a hole of 8 touches, and is no fault. Free-form faces are judged by how far their triangles really bulge.
- **Four or more equal bodies become a group** that is folded and moves as one piece: 84 magnets are one line. The parts list still counts them.
- **A click takes what the list shows**, and the list goes there: a closed group first, then with every further click one level deeper, down to the part. A closed group over something picked is marked too.
- **A click in the list finds the part** (`crates/app/src/sight.rs`, also for the bodies of one part): the view goes there without turning, everything else fades if it covers the part, and `Esc` leads back. Nothing is opened or changed by it, and the view stays where it is if the part is seen well already.
- **A board goes into the case that was made around it** by itself, and follows its file. A box stands for each electronic part in checks; what is drawn is the real board.
- File version 8. A project without an assembly keeps its older number.

## A whole product runs

`app-joint/src/ride.rs` (joints as a mechanism with masses) → `app-run` (motion with friction, ends and weight, and the trait `Power` for whatever turns the shafts) → `app-doc/src/runs.rs` (what the file keeps: which motor moves which joint, which joint presses what, the programs, where down is) → `app-board/src/live.rs`, `product.rs`, `runner.rs` (the real board of the ECAD as `Power`, and a thread that takes orders and gives pictures) → `app/src/asm/running.rs` (the page and `cad-app run`).

- **Board and mechanics go in steps of 1 ms**, shorter when something is fast. The shaft of a motor carries the mass that it feels from the whole mechanism, so a motor and its arm are one motion and not two that chase each other.
- **What is simulated is never kept.** While it runs, saving writes how the joints stood before, and Stop puts them back there.
- Tests: `app-run` against formulas (pendulum, energy, gears, ends); `app-board/tests/product.rs` and `app/src/walk_run.rs` with the board, the program and the arm of `docs/examples/barrier`.
- Gaps: parts don't push each other, only joints, weight and the hand act; more than 24 loose joints stay still; the mass of a servo's own gears is left out; ball joints can't be led; only the first board of an assembly runs.

## Measured

The actuator of 120 Nm (260 parts, 31 different ones): opened as an assembly in 9.7 s. The check found 1.36 mm of overlap between two printed parts, balls that stood 0.28 mm in their races, and bolts that were too long; `overlap` of PartScript confirmed each.

## Not there yet

- Mates of SolidWorks files, and joints of Fusion 360 that tie two others together, such as gears.
- Gears and belts that turn each other.
- Screws, slots and circles of holes as places that a joint knows by themselves.
