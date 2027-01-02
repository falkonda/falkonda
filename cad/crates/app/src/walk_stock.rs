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
    d.s.f.app.set_material(&[pin], "brass");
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

/// Two bodies as another program writes them: the first is of a steel with a weight of its own, nobody said anything about the second.
fn from_elsewhere(name: &str) -> String {
    let mut d = Desk::block(name, 60.0, 40.0, 10.0);
    d.s.f.app.edit(|p| {
        use app_doc::steps::{Blend, Does, On, Outline, Simple};
        p.add(Does::Simple(Simple { on: On::Top, shape: Outline::Circle, x: 80.0.into(), d: 6.0.into(), h: 20.0.into(), result: Blend::New, ..Default::default() }));
        Ok(())
    }).unwrap();
    d.go("wait 500");
    let [block, pin] = [0, 1].map(|i| d.app().work().unwrap().shown[i].solid.id);
    d.s.f.app.alter(|p| for (b, n) in [(block, "Plate"), (pin, "Pin")] { let mut l = p.look(b); l.name = n.into(); p.set_look(b, l); });
    d.s.f.app.wear_on(&crate::wear::On::Bodies(vec![block]), Some(Wear::Paint([200, 55, 45])));
    let p = std::env::temp_dir().join(format!("{name}-{}.step", std::process::id()));
    d.go("key Esc; key Ctrl E; wait 800");
    d.s.f.app.dirty = true;
    d.go("click Another CAD program or a machine shop; wait 200").go(&format!("write {}; wait 1500", p.display()));
    let t = std::fs::read_to_string(&p).unwrap();
    std::fs::remove_file(&p).ok();
    // the design whose product is called Plate
    let id = |l: &str| l.split('=').next().unwrap().trim().to_string();
    let find = |what: &str, uses: Option<&str>| t.lines().find(|l| l.split('=').nth(1).is_some_and(|r| r.trim().starts_with(what)) && uses.is_none_or(|u| l.contains(u))).map(id).unwrap();
    let product = find("PRODUCT(", Some("Plate"));
    let formed = t.lines().find(|l| l.contains("PRODUCT_DEFINITION_FORMATION") && l.contains(&format!("{product})"))).map(id).unwrap();
    let design = find("PRODUCT_DEFINITION(", Some(&format!("{formed},")));
    let more = format!("#90001=PROPERTY_DEFINITION('material property','material name',{design});\n#90002=PROPERTY_DEFINITION_REPRESENTATION(#90001,#90003);\n#90003=REPRESENTATION('material name',(#90004),#90020);\n#90004=DESCRIPTIVE_REPRESENTATION_ITEM('SAE 1020','SAE 1020');\n\
        #90005=PROPERTY_DEFINITION('material property','density of part',{design});\n#90006=PROPERTY_DEFINITION_REPRESENTATION(#90005,#90007);\n#90007=REPRESENTATION('density of part',(#90008),#90020);\n#90008=MEASURE_REPRESENTATION_ITEM('density measure',POSITIVE_RATIO_MEASURE(7840.),#90010);\n\
        #90010=DERIVED_UNIT((#90011,#90012));\n#90011=DERIVED_UNIT_ELEMENT(#90013,1.);\n#90012=DERIVED_UNIT_ELEMENT(#90014,-3.);\n#90013=(MASS_UNIT()NAMED_UNIT(*)SI_UNIT(.KILO.,.GRAM.));\n#90014=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));\n#90020=REPRESENTATION_CONTEXT('','');\n");
    let end = t.rfind("ENDSEC;").unwrap();
    format!("{}{more}{}", &t[..end], &t[end..])
}
fn kinds(d: &Desk) -> Vec<&'static str> { let w = d.app().work().unwrap(); w.shown.iter().map(|s| material(w.part.material_of(s.solid.id)).name).collect() }

/// The name and the weight of a material come out of the file. What it does not say is asked for and not made up.
#[test]
fn a_step_file_has_the_materials() {
    let t = from_elsewhere("stock-made");
    let p = std::env::temp_dir().join(format!("stock-made-in-{}.step", std::process::id()));
    std::fs::write(&p, t).unwrap();
    let mut e = Desk::empty("stock-made-back");
    e.go(&format!("size 1600x3000; open {}; wait 2500; key Esc", p.display()));
    std::fs::remove_file(&p).ok();
    assert_eq!(kinds(&e), ["SAE 1020", "Not chosen yet"]);
    // 24 cubic centimetres of the steel, and a pin nobody knows
    assert!(e.says("Mass so far") && e.says("188 g") && e.says("1 body has no material") && !e.says("Centre of mass") && e.says("Several"));
    // nobody can say whether that holds
    e.go("click Strength and heat; wait 800");
    assert!(e.says("Pin has no material yet"), "{:?}", e.app().test().map(|p| p.questions()[0].names.clone()));
    e.go("key Esc; key Esc; wait 200");
    // what is chosen now goes to the one without
    e.go("click Choose; wait 200");
    assert!(e.says("Goes to the 1 body without one. The others keep theirs") && !e.says("Make your own"));
    e.go("type brass; key Enter; wait 200; click Done; wait 200");
    assert_eq!(kinds(&e), ["SAE 1020", material("brass").name]);
    assert!(e.says("Centre of mass") && !e.says("Mass so far") && !e.says("1 body has no material"));
    // several at once
    let l: Vec<_> = e.app().work().unwrap().shown.iter().map(|s| s.solid.id).collect();
    for (i, b) in l.iter().enumerate() { e.s.f.app.pick(crate::work::Sel::Body(*b), i > 0); }
    e.go("wait 100; key A; wait 200");
    assert!(e.says("What these 2 bodies are made of") && e.says("Name and weight are those of the file. What it does not say counts like Steel S235"));
    e.go("type pom; key Enter; wait 200");
    assert_eq!(kinds(&e), [material("pom").name; 2]);
    // and all of that is in the file of the project
    e.go("key Ctrl Z; wait 200; key Ctrl Z; wait 200");
    let q = app_doc::Project::read(&e.app().project().write()).unwrap();
    assert_eq!(q.items[0].part().unwrap(), &e.app().work().unwrap().part);
    assert_eq!(kinds(&e), ["SAE 1020", "Not chosen yet"]);
}

/// A project from before files were asked for that gets the names and colours by itself. Its weight only changes when somebody wants it to.
#[test]
fn an_old_project_gets_what_its_file_says() {
    let t = from_elsewhere("stock-old");
    let mut q = app_doc::Project::new("Old");
    let mut part = app_doc::Part::new("Old");
    let step = part.add(app_doc::Does::File(app_doc::steps::File { name: "Engine.STP".into(), data: std::sync::Arc::new(t), seen: false }));
    let id = q.add(app_doc::file::What::Part(part));
    let p = std::env::temp_dir().join(format!("stock-old-{}.cad", std::process::id()));
    std::fs::write(&p, q.write()).unwrap();
    let mut e = Desk::empty("stock-old-back");
    e.go(&format!("size 1600x3000; open {}; wait 2500; key Esc", p.display()));
    assert_eq!(e.app().works[0].id, id);
    let w = e.app().work().unwrap();
    let plate = app_doc::Body { step, piece: 0 };
    assert_eq!((w.body_name(plate), w.part.look(plate).rgb()), ("Plate".into(), Some([200, 55, 45])));
    assert_eq!(kinds(&e), [material("").name; 2]);
    assert!(e.says("The file says what it is made of, but it counts as Aluminium 6061-T6"));
    e.go("click Use the file's; wait 300");
    assert_eq!(kinds(&e), ["SAE 1020", "Not chosen yet"]);
    assert!(e.says("188 g") && !e.says("Use the file's"));
    e.go("key Ctrl Z; wait 300");
    assert!(e.says("Use the file's") && kinds(&e) == [material("").name; 2]);
    // somebody who takes the colour off does not get it back the next time
    e.go("key Ctrl Y; wait 300");
    let l: Vec<_> = e.app().work().unwrap().shown.iter().map(|s| s.solid.id).collect();
    e.s.f.app.wear_on(&crate::wear::On::Bodies(l), None);
    e.go("key Ctrl S; wait 1500");
    let q = app_doc::Project::read(&std::fs::read_to_string(&p).unwrap()).unwrap();
    std::fs::remove_file(&p).ok();
    e.s.f.app.take_project(q, None);
    e.go("wait 2000");
    let w = e.app().work().unwrap();
    assert_eq!((w.part.look(plate).rgb(), w.body_name(plate)), (None, "Plate".into()));
}

/// With something else clicked meanwhile a typed digit still looks for a material, and changes no number that the sheet covers.
#[test]
fn digits_look_for_a_material() {
    let mut d = Desk::block("stock-digits", 60.0, 40.0, 10.0);
    d.go("key Esc; key A; wait 200; click Box; wait 200; type 304; wait 800");
    assert!(d.app().typing.is_none() && !d.app().work().unwrap().past.is_open());
    assert!(d.says("Stainless 304") && !d.says("Stainless 316L"));
    // with the panel on the right shut the field shows all the same
    d.go("key Esc; key Esc; click Box; key Tab; type 12 mm; wait 800");
    assert!(d.app().right && d.app().typing.is_some(), "{}", d.told());
    // a tool that is opened meanwhile keeps what the part shows, as one step back
    d.s.f.app.start("measure");
    d.go("wait 100");
    assert!(d.app().typing.is_none() && !d.app().work().unwrap().past.is_open());
}
