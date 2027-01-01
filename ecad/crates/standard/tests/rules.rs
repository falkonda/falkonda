//! What every one of these footprints has to keep, whoever else has it.

use ecad_draft::FootprintDraft;
use ecad_sexpr::Doc;
use std::collections::HashSet;

#[test]
fn every_footprint_is_whole() {
    for library in ecad_standard::libraries() {
        let mut names = HashSet::new();
        for (name, text) in &library.footprints {
            let id = format!("{}:{name}", library.name);
            assert!(names.insert(name.to_lowercase()), "{id} is there twice");
            let draft = FootprintDraft::read(text).unwrap_or_else(|e| panic!("{id}: {e:?}"));
            // At the top, and as the value that is drawn.
            let named = text.matches(&format!("\"{name}\"")).count();
            assert!(named >= 2, "{id} has another name in it");
            // Pads of a net tie touch, that is what it is for.
            let found: Vec<_> = draft.mistakes().into_iter().filter(|m| m.is_bad).collect();
            assert!(found.is_empty() || library.name == "NetTie", "{id}: {found:?}");
            assert!(!draft.pads().is_empty(), "{id} has no pads");
        }
    }
}

/// Between holes, and from a hole to the edge of its copper, factories want 0.2 mm or more.
#[test]
fn vias_have_room() {
    let holes = ecad_standard::libraries().into_iter().find(|l| l.name == "MountingHole").unwrap();
    let mut count = 0;
    for (name, text) in holes.footprints.iter().filter(|f| f.0.ends_with("_Via")) {
        let draft = FootprintDraft::read(text).unwrap();
        let pads = draft.pads();
        let mm = |v: i32| v as f64 / 1e6;
        let main = pads.iter().max_by_key(|p| p.size.x).unwrap();
        for via in pads.iter().filter(|p| p.node != main.node) {
            count += 1;
            // Of a slot, the middle of its nearer end.
            let more = mm(main.hole.unwrap().x - main.hole.unwrap().y).max(0.0) / 2.0;
            let x = (mm(via.at.x).abs() - more).max(0.0);
            let far = x.hypot(mm(via.at.y));
            let drill = mm(via.hole.unwrap().x);
            assert!(
                far - drill / 2.0 - mm(main.hole.unwrap().y) / 2.0 > 0.24,
                "{name}: beside the hole"
            );
            assert!(mm(main.size.y) / 2.0 - far - drill / 2.0 > 0.24, "{name}: at the edge");
        }
        for (i, a) in pads.iter().enumerate().filter(|(_, p)| p.node != main.node) {
            for b in pads[i + 1..].iter().filter(|p| p.node != main.node) {
                let apart = mm(a.at.x - b.at.x).hypot(mm(a.at.y - b.at.y));
                assert!(apart - mm(a.hole.unwrap().x) > 0.24, "{name}: vias too near");
            }
        }
    }
    assert!(count > 300);
}

/// The program has them as a file, which must not be older than this crate.
#[test]
fn the_pack_is_up_to_date() {
    let pack = ecad_library::pack::built_in();
    for library in ecad_standard::libraries() {
        let packed = pack.footprints.iter().find(|l| l.name == library.name).unwrap();
        let texts = pack.texts(packed).unwrap();
        for (name, text) in &library.footprints {
            let i = packed
                .parts
                .iter()
                .position(|p| p.name == *name)
                .unwrap_or_else(|| panic!("{name}"));
            let [now, there] = [text, &texts[i]].map(|t| Doc::parse(t.clone()).unwrap());
            assert!(
                now.same_tokens(&there),
                "{name} is old: cargo run --features pack -p xtask -- standard"
            );
        }
    }
}

/// A footprint that names a 3D file would have no body if the program lacked that one.
#[test]
fn every_named_body_is_there() {
    let models: HashSet<&str> = ecad_models::built_in().names().collect();
    let (mut count, mut missing) = (0, Vec::new());
    let libraries = ecad_standard::libraries();
    let all = libraries.iter().flat_map(|l| l.footprints.iter().map(move |f| (l.name, f)));
    for (library, (name, text)) in all {
        let Some((_, model)) = text.split_once("${KICAD10_3DMODEL_DIR}/") else {
            if models.contains(format!("{library}.3dshapes/{name}").as_str()) {
                missing.push(format!("{name} could name its own"));
            }
            continue;
        };
        let (model, _) = model.split_once(".step").unwrap();
        if !models.contains(model) {
            missing.push(format!("{name}: {model}"));
        }
        count += 1;
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
    assert!(count >= 240);
}
