# app-paper

From a solid to a workshop drawing: views with hidden lines, sections, details, sizes with tolerances, title block, and files as PDF, SVG and DXF. It knows nothing of the CAD kernel and draws nothing on a screen. The app gives it plain data and paints what it gives back.

## How the app uses it

```rust
use app_paper::*;
use kern_math::Vec2;

fn drawing(bodies: &[Body]) -> Result<(), Box<dyn std::error::Error>> {
    // 1. The bodies as the kernel shows them. Make this anew when the part has changed.
    let all = Solids::new(bodies);

    // 2. A whole drawing by itself …
    let whole = Sheet::propose(&all, &Wish::default());

    // … or an empty sheet that is filled by hand: a view, a section through a bore, and the size of the bore with a fit.
    let mut sheet = Sheet::new(Paper::A3, false);
    let above = sheet.add(What::From(Look::ABOVE), Vec2::new(140.0, 150.0));
    let bore = all.face_ref(0, 7).ok_or("no such face")?; // body and face by their place in the lists
    let cut = Cutting { through: vec![Pass { at: bore, until: None }], half: None };
    sheet.add(What::Section { of: above, from: Vec2::new(0.0, -1.0), cut }, Vec2::new(140.0, 60.0));
    let hole = sheet.measure(above, Measure::Hole { of: bore });
    if let Some(size) = sheet.get_mut(hole) { size.tolerance = Tolerance::Fit { code: "H7".into(), limits: false }; }
    sheet.arrange(&all, Arrange::New); // finds places for what has none

    // 3. What to paint: lines, letters and filled shapes in millimetres of the paper.
    let page = sheet.draw(&all);
    for item in &page.items { for line in item.strokes(0.02) { println!("{:?} {line:?}", item.layer); } }

    // 4. Files.
    std::fs::write("part.pdf", pdf(&[&whole.draw(&all), &page]))?;
    std::fs::write("part.svg", page.svg())?;
    std::fs::write("sheet.dxf", page.dxf())?;
    std::fs::write("laser.dxf", all.outline(0, None)?.dxf())?; // one flat face at 1:1, holes on their own layer
    std::fs::write("part.sheet", sheet.to_text())?; // back with Sheet::from_text
    Ok(())
}
```

**What each body needs** (`Body`): triangles with a normal at every corner and a face number each; per face its number in the app and what it lies on exactly (`Sits`); per edge its number, its points in order, what it is exactly (`Curve`, or `Curve::of(points)` if nobody knows), its two faces, and whether it is sharp, smooth or a seam. Bodies that stand somewhere else have a `place`. Copies of one part share the number `part`.

**Pointing at things.** `drawing.pick(point, reach)` gives the item under the pointer; its `Tag` tells what it belongs to: a line of a view with its edge or face, a size, a field of the title block, a row of the parts list. `drawing.views` has a `Shown` for every view that turns places of the paper into places of the view and back. `all.line_ref(look, of, at, reach)` makes a `Ref` from a picked line, and a `Measure` is made of one or two of them.

**Sizes that follow the part.** A `Ref` is the app's number of a body, face or edge, with the place where it was last seen. After a change: new `Solids`, then `sheet.follow(&all)`. Sizes, sections and details find their faces again and show the new values. What is gone is told in the answer and in `drawing.troubles`; the size stays on the sheet until it is taken off. `drawing.sizes` has the value of every size, to be shown in a list or changed in the part.

**Moving.** `move_view` keeps views in line. `move_size` puts a text where it is dropped and holds it there, `free_size` lets it go again. `arrange(New)` moves only sizes that cannot be read where they are (`Measured::tight`), `arrange(All)` all that nobody holds.

**What is missing.** `sheet.missing(&all)` lists what a workshop would have to ask about, each with a sentence why and, where one line can tell it, the size that would. `sheet.cure(&lack)` adds that size.

**Title block.** `sheet.title` has the fields. Empty ones for title, material and mass are filled in from the part. `sheet.cell(Cell::Mass, &all)` is what stands in a field, `sheet.cell_box(cell)` where, for a text box on top of it.

For work by hand there is `hand.rs`: `guess` and `between` turn a click into the size it asks for, `put` and `cut_at` add a view or a section
where there is room, `roomy` takes larger paper when there is none, `aim` turns a section to another side, `change` moves a sheet to other paper.

## Rules it follows

Lines after ISO 128, letters after ISO 3098, frame after ISO 5457, title block after ISO 7200, scales after ISO 5455, sizes after ISO 129, fits computed after ISO 286, general tolerances ISO 2768, surfaces ISO 21920, threads ISO 6410. First angle unless `third` is set. `Sheet::pen` is the width of visible lines; letters, arrows and distances grow with it.

## Try it

```sh
cargo test --release                       # everything, about two minutes
cargo run --release --example sheet out    # draws the test solids into the folder out
cargo run --release --example speed        # how long everything takes
```



## What it does not do

- The tables of ISO 286 were typed from memory and checked against 44 known limits and one page of a textbook, not against the standard itself.
- No DXF of it has been opened in LibreCAD, a laser cutter's program or Fusion yet. A reader written for the tests reads all of them back.
- A size can only be taken from planes, cylinders, cones, spheres, rings, straight edges and circles, not from free shapes.
- A curve without a formula is written to the DXF as arcs through its points; between two points they may be up to 0.08 mm away from a straight line.
- Welding signs, lists of revisions and sizes in inches are not there.
