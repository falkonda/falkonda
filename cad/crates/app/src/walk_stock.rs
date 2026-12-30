//! Materials and what lies on them, from the panel to the drawing, the test and the files.
use crate::walk::Desk;
use app_doc::pic::{Coat, Skin, Tint};
use app_doc::tables::material;
use app_doc::{Side, Wear};

fn made(d: &Desk) -> &'static app_doc::tables::Material { material(&d.app().work().unwrap().part.material) }

/// Chosen by typing, with the looks that go with it, and as it should be on paper.
#[test]
fn a_material_is_found_and_its_finish_stands_on_the_drawing() {
    let mut d = Desk::block("stock", 60.0, 40.0, 10.0);
    d.go("size 1600x3000; key Esc; key A; wait 200");
    assert!(d.says("What Project 1 is made of") && d.says("Aluminium 7075-T6") && d.says("Walnut"));
    d.go("type 1.4404");
    assert!(d.says("Stainless 316L") && !d.says("Stainless 304"));
    d.go("key Enter; wait 100");
    assert_eq!(made(&d).id, "316l");
    assert!(d.app().stock.is_some() && d.says("8 g/cm³, holds 190 MPa"));
    d.go("type copper; key Enter; wait 100");
    assert_eq!(made(&d).id, "copper", "Enter takes the one that is called like that");
    d.go("click Steel S355; wait 100; click Finish or colour; wait 100");
    assert!(d.app().stock.is_none() && d.says("Finishes of Steel S355") && d.says("Only for the look"));
    // steel gets zinc, and no anodising
    d.go("click Zinc; click Done; key Esc; key A; wait 100");
    assert!(d.says("Finish: zinc-plated"), "{:?}", d.app().work().unwrap().part.bodies);
    d.go("click Done; click Drawing; wait 500");
    let words: Vec<String> = d.app().paper().unwrap().drawn.as_ref().unwrap().page.items.iter().filter_map(|i| if let app_paper::Draw::Text(t) = &i.draw { Some(t.text.clone()) } else { None }).collect();
    assert!(words.iter().any(|w| w.contains("zinc-plated")), "{words:?}");
    d.go("key Esc; wait 100");
    // on aluminium zinc is only a look: the sheet says that it hides the material, and takes it off
    d.go("key A; wait 100; click Aluminium 6061-T6; wait 100");
    assert!(d.says("Shows as zinc-plated steel"));
    d.go("click Take it off; wait 100");
    assert!(!d.says("Take it off") && d.app().work().unwrap().part.bodies.is_empty());
    // Escape lets go of the word first, then of the sheet
    d.go("key Esc; key A; wait 100; type xyz");
    assert!(d.says("Nothing in the list is called that. Take the one that is closest, then \"Make your own\"."));
    d.go("key Esc; wait 100");
    assert!(d.app().stock.is_some() && d.says("Oak"));
    d.go("key Esc; wait 100");
    assert!(d.app().stock.is_none());
}

/// A copy with other numbers: it counts for the weight at once, is in the list for the next part, and goes back with Undo.
#[test]
fn a_material_of_ones_own() {
    let mut d = Desk::block("stock-own", 100.0, 10.0, 10.0);
    d.go("size 1600x3000; key Esc; key A; wait 100; click Steel S355; click Make your own; wait 100");
    assert!(made(&d).own() && d.says("A material of your own"));
    d.go("type Tool steel; key Enter; wait 100");
    assert_eq!((made(&d).name, d.app().set.materials.len()), ("Tool steel", 1));
    d.go("click 355; type 1900; key Enter; wait 100; click 7.85; type 8; key Enter; wait 100");
    assert_eq!((made(&d).yields, made(&d).density, made(&d).name), (1900.0, 8.0, "Tool steel"));
    assert_eq!(d.app().set.materials, [made(&d).id]);
    d.go("key Ctrl Z; wait 100");
    assert_eq!((made(&d).yields, made(&d).density), (1900.0, 7.85));
    assert_eq!(d.app().set.materials, [made(&d).id]);
    d.go("key Ctrl Y; wait 100; click Back to the list; click Done; wait 100");
    assert!(d.says("80 g"), "ten cubic centimetres of it");
    // its look is its own as well, on the stage and in a picture
    d.go("key A; wait 100; click Change it; wait 100; click Looks like");
    let m = made(&d);
    d.s.f.app.stock_number("mat strength", 1800.0);
    d.go("wait 100");
    assert_eq!((made(&d).yields, made(&d).look), (1800.0, m.look));
    d.go("click Steel; wait 100; click Brass; wait 100");
    assert_eq!(made(&d).look, Wear::Coat(Skin::Brass.into()));
    let w = d.app().work().unwrap();
    assert_eq!(crate::picture::stuff(w, w.shown[0].solid.id), Wear::Coat(Skin::Brass.into()).into());
    // the file has all of it with it
    let q = app_doc::Project::read(&d.app().project().write()).unwrap();
    assert_eq!(material(&q.items[0].part().unwrap().material), made(&d));
    d.go("click Take it off your list; wait 100");
    assert!(d.app().set.materials.is_empty() && made(&d).own());
}

/// One looks through glass without giving it an appearance, and a test of it warns that it breaks.
#[test]
fn glass_is_clear_by_itself() {
    let mut d = Desk::block("stock-glass", 60.0, 40.0, 10.0);
    d.go("key Esc; key A; wait 100; type glass; key Enter; wait 100");
    assert_eq!(d.app().work().unwrap().scene.items[0].mode, app_stage::Mode::Glass);
    d.go("click Done; key A; wait 100; type s355; key Enter; wait 100");
    assert_eq!(d.app().work().unwrap().scene.items[0].mode, app_stage::Mode::Normal);
}

/// Colours of bodies and faces are in the file for others, on the right faces, and come back from there.
#[test]
fn a_step_file_has_the_colours() {
    let mut d = Desk::block("stock-step", 60.0, 40.0, 10.0);
    d.s.f.app.edit(|p| {
        use app_doc::steps::{Blend, Does, On, Outline, Simple};
        p.add(Does::Simple(Simple { on: On::Top, shape: Outline::Circle, d: 12.0.into(), h: (-30.0).into(), result: Blend::Cut, ..Default::default() }));
        p.add(Does::Simple(Simple { on: On::Top, shape: Outline::Circle, x: 80.0.into(), d: 6.0.into(), h: 20.0.into(), result: Blend::New, ..Default::default() }));
        Ok(())
    }).unwrap();
    d.go("wait 500");
    let w = d.app().work().unwrap();
    assert_eq!(w.shown.len(), 2);
    let [block, pin] = [0, 1].map(|i| w.shown[i].solid.id);
    let bore = *w.shown[0].solid.faces.iter().zip(&w.shown[0].seen.faces).find(|(_, f)| f.hollow).unwrap().0;
    let red = Wear::Paint([200, 55, 45]);
    d.s.f.app.set_material(Some(pin), "brass");
    d.s.f.app.wear_on(&crate::wear::On::Bodies(vec![block]), Some(Wear::Coat(Coat { skin: Skin::Powder, tint: Tint::Blue })));
    d.s.f.app.wear_on(&crate::wear::On::Faces(vec![bore]), Some(red));
    let p = std::env::temp_dir().join(format!("stock-{}.step", std::process::id()));
    d.go("key Esc; key Ctrl E; wait 800");
    d.s.f.app.dirty = true;
    d.go("click Another CAD program or a machine shop; wait 200").go(&format!("write {}; wait 1500", p.display()));
    let mut e = Desk::empty("stock-step-back");
    e.go(&format!("open {}; wait 2500", p.display()));
    std::fs::remove_file(&p).ok();
    let w = e.app().work().unwrap();
    assert_eq!(w.shown.len(), 2);
    let of = |i: usize| w.part.look(w.shown[i].solid.id).rgb();
    assert_eq!((of(0), of(1)), (Some(Wear::Coat(Coat { skin: Skin::Powder, tint: Tint::Blue }).rgb()), Some(material("brass").look.rgb())));
    // exactly the bore is red
    let l = crate::wear::faces_of(&w.part, &w.shown[0].solid);
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(w.shown[0].seen.faces[l[0].0 as usize].hollow && l[0].1 == red && matches!(w.shown[0].solid.faces[l[0].0 as usize].side, Side::Piece(_)));
    assert!(crate::wear::faces_of(&w.part, &w.shown[1].solid).is_empty());
}

/// The colours of faces come after everything else where a file is so large that it is shown while it is read. What was chosen in the
/// meantime stays.
#[test]
fn a_large_step_file_has_the_colours_too() {
    let mut d = Desk::block("stock-large", 60.0, 40.0, 10.0);
    d.go("wait 500");
    let top = d.app().work().unwrap().shown[0].solid.faces[0];
    let red = Wear::Paint([200, 55, 45]);
    d.s.f.app.wear_on(&crate::wear::On::Faces(vec![top]), Some(red));
    let p = std::env::temp_dir().join(format!("stock-large-{}.step", std::process::id()));
    d.go("key Esc; key Ctrl E; wait 800");
    d.s.f.app.dirty = true;
    d.go("click Another CAD program or a machine shop; wait 200").go(&format!("write {}; wait 1500", p.display()));
    // nothing but room makes it large
    let t = std::fs::read_to_string(&p).unwrap().replacen("DATA;", &format!("DATA;{}", " ".repeat(9 << 20)), 1);
    std::fs::write(&p, t).unwrap();
    let mut e = Desk::empty("stock-large-back");
    e.go(&format!("open {}; wait 3500", p.display()));
    std::fs::remove_file(&p).ok();
    let w = e.app().work().unwrap();
    let l = crate::wear::faces_of(&w.part, &w.shown[0].solid);
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(l[0].1 == red && w.scene.items[0].skins.is_some() && e.app().hues.is_empty());
    // undone and done again it still has them
    e.go("key Ctrl Z; wait 300; key Ctrl Shift Z; wait 800");
    let w = e.app().work().unwrap();
    assert_eq!(crate::wear::faces_of(&w.part, &w.shown[0].solid), l);
}
