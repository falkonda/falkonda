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
    let cut = Cutting { through: vec![Pass { at: bore, until: None }], ..Cutting::default() };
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
    std::fs::write("laser.dxf", all.outline(0, None).map_err(String::from)?.dxf())?; // one flat face at 1:1, holes on their own layer
    std::fs::write("part.sheet", sheet.to_text())?; // back with Sheet::from_text
    Ok(())
}
```

**What each body needs** (`Body`): triangles with a normal at every corner and a face number each; per face its number in the app and what it lies on exactly (`Sits`); per edge its number, its points in order, what it is exactly (`Curve`, or `Curve::of(points)` if nobody knows), its two faces, and whether it is sharp, smooth or a seam. Bodies that stand somewhere else have a `place`. Copies of one part share the number `part`.

**Pointing at things.** `drawing.pick(point, reach)` gives the item under the pointer; its `Tag` tells what it belongs to: a line of a view with its edge or face, a size, a field of the title block, a row of the parts list. `drawing.views` has a `Shown` for every view that turns places of the paper into places of the view and back. `all.line_ref(look, of, at, reach)` makes a `Ref` from a picked line, and a `Measure` is made of one or two of them.

**Sizes that follow the part.** A `Ref` is the app's number of a body, face or edge, with the place where it was last seen. After a change: new `Solids`, then `sheet.follow(&all)`. Sizes, sections and details find their faces again and show the new values. What is gone is told in the answer and in `drawing.troubles`; the size stays on the sheet until it is taken off. `drawing.sizes` has the value of every size, to be shown in a list or changed in the part.

**Views that need more than a side** (`views.rs`). `straight_on(view, face)` looks straight at a slanted face or along a slanted hole; if the face leans in that view too, a view from the side comes first. Its direction follows the part, `View.only` leaves everything but the face out, and `set_level` turns it straight on the sheet with its sign and angle. `cut_along(view, places)` cuts along a line from place to place and turns every plane of it into one (`unfold.rs`): each plane has a look of its own, so what is in space is found with `Shown::there`, and sizes are taken in the plane that shows them. `crop` leaves only what lies inside of a line drawn by hand or a straight one (`View.crop`, told from the middle of the part). `shorten` leaves out stretches where nothing changes. Nothing can be measured to what is cut off: it is refused with a sentence, never told wrong.

**Rules of a company.** `Rules` (`rules.rs`) says which papers, scales, units, line widths, tolerances, fits and materials a company uses, which fields have to be filled in, and how the layers of a DXF are called. An empty list allows everything. They lie in the sheet (`Sheet.rules`, set with `set_rules`) and in files of their own (`Rules::to_text`, `from_text`); `Rules::of` takes them from a drawing. `sheet.breaches(&all, &hands)` names what breaks them, each with a sentence why, what it is about (`On`) and, where nobody has to decide anything, a `Fix`. `mend` does one, `mend_all` all. A tolerance and a material are never changed, because that would change the part. `drawing.coats` carries the layers into the DXF, `Outline::dxf_on` does the same for a flat face.

**Moving.** `move_view` keeps views in line. `move_size` puts a text where it is dropped and holds it there, `free_size` lets it go again. `arrange(New)` moves only sizes that cannot be read where they are (`Measured::tight`), `arrange(All)` all that nobody holds.

**What is missing.** `sheet.missing(&all)` lists what a workshop would have to ask about, each with a sentence why and, where one line can tell it, the size that would. `sheet.cure(&lack)` adds that size. `sheet.cure_all(&all, one)` also adds the view straight onto a slanted face that no view looks at (`Lack::onto`), with its sizes.

**Title block.** `sheet.title` has the fields. Empty ones for title, material and mass are filled in from the part. `sheet.cell(Cell::Mass, &all)` is what stands in a field, `sheet.cell_box(cell)` where, for a text box on top of it.

**Tables.** `hole_table(view)` names every hole a view looks into and takes away the sizes that say the same, as long as nothing is missing afterwards. `Solids::with_list(List { name, head, rows })` brings a list of the app, such as the lengths of profiles, and `own_table(name)` puts it on the sheet; its numbers are written in the units of the sheet, and it follows the part. `bend_table(view)` tells the bends of a flat view. A table finds a free place by itself; `move_table` holds it somewhere, `free_table` lets it go. `table_rows` has what stands in it.

**Sheet metal.** `Solids::with_blank(Blank)` brings the flat sheet of a bent part with its `Crease`s. `propose_all` then adds a sheet for it (not if it is only a `guess`), `put_flat` adds it to a sheet. A view with `View.flat`, and what is made from it, takes its lines and sizes from that body: `Sheet::lay` tells which one, `Sheet::solids_of` gives it.

**Changes.** `write_change` remembers what every size and table row says (`Sheet::known`). `changed` compares, so nobody has to remember what was different. Another way to write the same number is no change.

**Units.** The part is always in millimetres. `set_unit` changes only how sizes are written: `Sheet.unit`, `both`, `places`, and `Size.places` for one of them.

**Templates.** `Template` has the company, a logo, fields of one's own and `Page`s: frames for papers, with `Word`s where something is filled in. `Page::of` takes one from the lines of a file. It lies in the sheet, so a file opens the same everywhere. `like` gives a new sheet the look of another one.

For work by hand there is `hand.rs`: `guess` and `between` turn a click into the size it asks for, `put` and `cut_at` add a view or a section
where there is room, `roomy` takes larger paper when there is none, `aim` turns a section to another side, `change` moves a sheet to other paper.

## Rules it follows

Lines after ISO 128, letters after ISO 3098, frame after ISO 5457, title block after ISO 7200, scales after ISO 5455, sizes after ISO 129, fits computed after ISO 286, general tolerances ISO 2768, surfaces ISO 21920, threads ISO 6410. First angle unless `third` is set.

Views after ISO 128-3, in our words, each with a test in `tests/all/leaning.rs`:

- A view from another side than the six gets an arrow with a letter where it is taken from, and the letter above itself. If it stands turned on the sheet, a bent arrow and the angle stand beside the letter.
- What is not needed may be left out of a view; a thin line by hand or with zigzags shows where it ends, and the line is no edge of the part.
- A long part may be drawn without a piece that is the same all along. Both ends are bordered by thin lines, stand close to each other, and every size says the true length.
- A section along planes that meet at an angle is turned into one plane, in which every distance along the cut is the true one. The cutting line is thick at its ends and where it turns, thin in between, and the cut is hatched as one face.
 `Sheet::pen` is the width of visible lines; letters, arrows and distances grow with it.

## Try it

```sh
cargo test --release                       # everything, about two minutes
cargo run --release --example sheet out    # draws the test solids into the folder out
cargo run --release --example speed        # how long everything takes
```



## What it does not do

- The tables of ISO 286 were typed from memory and checked against 44 known limits and one page of a textbook, not against the standard itself.
- No DXF of it has been opened in LibreCAD, a laser cutter's program or Fusion yet. A reader written for the tests reads all of them back, and the Rust crate `dxf` 0.6 (not from us) read a sheet with all tables on 31 December 2026: R12, millimetres, every word there.
- A size can only be taken from planes, cylinders, cones, spheres, rings, straight edges and circles, not from free shapes.
- A curve without a formula is written to the DXF as arcs through its points; between two points they may be up to 0.08 mm away from a straight line.
- Welding signs are not there. A hole table knows round holes and slots, no pockets.
- How far a drawing in inches follows ASME Y14.5: decimals as it asks for (`.500`), third angle and paper A to E. Everything else stays ISO.
- The flat sheet comes from the app (`Blank`). Nothing here unfolds a body.
