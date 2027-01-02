# app-joint

Components held together by joints: solved exactly and dragged in real time. A Rust library without a window. The app tells it what the
user does and shows what comes out.

Lengths are in mm, angles in degrees. It needs `kern-math`, and `ecad-say` for its sentences, and nothing else.

## What it does

- Eight kinds of joint: rigid, turning, sliding, cylinder, flat, ball, screw, and a pin in a slot. Each with flip, offset, start angle,
  limits, a rest value, a driven value, and on or off.
- Links between the numbers of joints: gears, belts, a rack, a cam whose lift is any smooth law, and planets whose carrier turns as well.
- Loops of any kind. Joints that say the same thing twice are normal and do no harm.
- Components inside components, to any depth. A sub-assembly moves as one piece, or is flexible and its own joints take part.
- Joints that cannot hold together are named, as the smallest set that does not fit, in one sentence and with how far they miss.
- What is still loose, in sentences, each with a small motion to show.
- Dragging, driving a number, motions over time, how far a number can really go, reaching for a place, and all the places a point can get to.

## How the app uses it

```rust
use app_joint::*;

fn main() -> Result<(), Refusal> {
    // A new assembly with two components, one of them on the ground.
    let mut a = Assembly::new();
    let (base, arm) = (a.part("Base"), a.part("Arm"));
    a.set_ground(base, true)?;

    // A joint holds two connectors together. A connector is a point on a component with a z axis, which the joint turns about or slides
    // along, and an x axis, where angles begin. All of it is seen from the component.
    let on_base = Connector::new(base, Vec3::new(0.0, 0.0, 50.0), Vec3::Z, Vec3::X);
    let on_arm = Connector::new(arm, Vec3::ZERO, Vec3::Z, Vec3::X);
    let added = a.add(Kind::Turning.between(on_base, on_arm).name("Shoulder").limits(-90.0, 90.0))?;
    // The arm has come to the base. The other ways to put it there are in `added.fits`, and `a.choose` takes one of them.
    let shoulder = added.id;

    // What is loose, for the status line and the list.
    assert_eq!(a.state().free, 1);
    assert_eq!(a.ways()[0].say, "The arm can turn 90° further and 90° back.");

    // Dragging, from pressing the button to letting it go. The target is the line from the eye through the mouse.
    let mut drag = Drag::new(arm, Vec3::new(100.0, 0.0, 50.0));
    let step = drag.step(&mut a, Target::Line { from: Vec3::new(70.0, 70.0, 500.0), along: -Vec3::Z });
    assert!(step.ok && step.rest);
    assert!((a.joint(shoulder).unwrap().now() - 45.0).abs() < 1e-3);
    // Too far: it stops at its limit, and `stops` says which one that is.
    let step = drag.step(&mut a, Target::Point(Vec3::new(-80.0, 60.0, 50.0)));
    assert_eq!(step.stops, [shoulder.val(0)]);

    // A number is driven to a value and stays there. What does not go is refused in words, and nothing has moved.
    a.drive(shoulder, 30.0)?;
    let no = a.drive(shoulder, 120.0).unwrap_err();
    assert_eq!(no.why, "120° is above its upper limit of 90°.");
    a.set_drive(shoulder, None)?;

    // Changing a joint does not move anything by itself. Solving does.
    a.set_limits(shoulder, Some(-10.0), Some(10.0))?;
    assert!(a.solve().ok);
    assert!(a.joint(shoulder).unwrap().now() <= 10.0);

    // Saved and loaded, to the last digit.
    let text = a.to_text();
    assert_eq!(Assembly::from_text(&text)?.to_text(), text);

    // Joints that contradict each other. `add` would refuse this one, `tie` puts it in unseen.
    let elsewhere = Connector::new(arm, Vec3::new(0.0, 0.0, 7.0), Vec3::Z, Vec3::X);
    let wrong = a.tie(Kind::Rigid.between(on_base, elsewhere).name("Glue"))?;
    let clash = a.state().clash.unwrap();
    assert_eq!(clash.joints, [shoulder, wrong]);
    println!("{}", clash.why.english());
    Ok(())
}
```

What the user does, and what the window calls for it:

| In the window | Call |
|---|---|
| Presses the mouse on a component | `Drag::new(component, point)` with the point in the world |
| Moves the mouse | `drag.step(&mut a, Target::Line { from, along })`. While `rest` is false, once more in the next frame |
| Lets go | Drop the `Drag` |
| Moves the slider of a joint | `Drag::value(joint)`, then `step` with the number |
| Types a number | `drive` holds it there, `go` leaves it as free as it was |
| Picks two faces for a joint | `guess` proposes kinds with reasons, `fits` shows where the part would go, `add` puts the joint in |
| Edits a joint | `edit`, `set_on`, `set_limits`, `set_rest`, `link`, then `solve` |
| Looks at what is loose | `state`, `ways`, and `Follow` for the small motion |
| Plays a motion | `motion` with one `Leg` after the other, then `Track::show` for each moment. `home` goes to the rest values |
| Asks how far something goes | `range` for a number, `reachable` for a point |
| Wants the gripper somewhere | `reach`. If it does not get there, the answer says by how much |
| Undo | Keep a clone of the assembly |

While the user works inside a sub-assembly, call `open` with it: its parts move by their joints, it stays where it is itself, and
everything outside waits. `open(None)` and then `solve` bring the rest after it.

## Decisions worth knowing

- Of two loose components the second one of a joint comes to the first. One on the ground never moves. Without any ground the oldest
  component stays.
- A drag looks for the place nearest to where it began, so nothing creeps. Driven numbers stay as they are.
- `tie`, `edit` and all `set_…` change without checking whether the joints still hold. `add`, `drive`, `go` and `reach` check, and refuse.
- A misfit of up to a millionth of a loop's size is forgiven, because imported parts are never better. `Solved::off` shows it.

## What it does not do

- It knows no shapes. Two components may pass through each other, and the clash it reports is one between joints.
- No weight, no forces, no friction. A motion over time is geometry.
- Past a place from which parts could go on in two ways, like a flat parallelogram, it goes straight on. Pulled far off and back again it
  can come out on the other side.
- `reach`, `reachable`, `motion` and `home` refuse as long as any joints contradict each other, even elsewhere. Drags do not.
- A number inside a loop turns at most 200 times in one call.
- A ball joint with limits, a link or a typed number is told by three angles: tilt about x, tilt about y, and twist. When the tilt about y
  comes near 90° the other two can no longer be told apart, so its limits should stay well below that. A ball without any of this turns
  every way.

## Tests

`cargo test --release`. The solver is checked against formulas worked out by hand and against a second calculation in
`tests/common/mod.rs` that shares no code with it. `cargo run --release --example speed` prints how long things take.
