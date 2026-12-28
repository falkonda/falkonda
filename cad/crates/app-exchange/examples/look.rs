//! Prints what a file holds beside its steps: definitions, occurrences, colours and materials.
use cadmpeg_ir::{Codec, DecodeOptions};
fn main() {
    for p in std::env::args().skip(1) {
        println!("=== {p}");
        let bytes = std::fs::read(&p).expect("a file");
        let (mut r, o) = (std::io::Cursor::new(&bytes), DecodeOptions::default());
        let d = if bytes.starts_with(b"PK") { cadmpeg_codec_f3d::F3dCodec.decode(&mut r, &o).map_err(|e| e.to_string()) } else { cadmpeg_codec_sldprt::SldprtCodec.decode(&mut r, &o).map_err(|e| e.to_string()) };
        let d = match d { Ok(d) => d, Err(e) => { println!("not read: {e}"); continue } };
        let ir = d.ir();
        for s in &ir.design.scopes { println!("scope {} current {:?}", s.definition, s.current.iter().map(|c| c.bodies.len()).collect::<Vec<_>>()); }
        for q in &ir.model.product_definitions { println!("definition {} kind {:?} name {:?} label {:?} storage {:?} bodies {:?} occurrences {:?} instance {}", q.id, q.kind, q.source_name, q.label, q.storage, q.bodies.iter().map(ToString::to_string).collect::<Vec<_>>(), q.occurrences.iter().map(ToString::to_string).collect::<Vec<_>>(), q.instance_bodies.len()); }
        for q in &ir.model.occurrences { println!("occurrence {} of {} name {:?} at {:?} visible {:?} suppressed {:?} overrides {}", q.id, q.prototype, q.name, q.transform, q.visible, q.suppressed, q.overrides.len()); }
        for b in ir.geometry.bodies.iter().take(12) { println!("body {} {:?} {:?} color {:?} visible {:?}", b.id, b.kind, b.name, b.color, b.visible); }
        println!("bodies {} faces {} of them coloured {}", ir.geometry.bodies.len(), ir.geometry.faces.len(), ir.geometry.faces.iter().filter(|f| f.color.is_some()).count());
        for a in ir.model.appearances.iter().take(8) { println!("appearance {}", format!("{a:?}")); }
        println!("appearances {} bindings {}", ir.model.appearances.len(), ir.model.appearance_bindings.len());
        for b in ir.model.appearance_bindings.iter().take(8) { println!("binding {}", format!("{b:?}")); }
        for l in d.report().losses.iter().take(6) { println!("loss {:?} {}", l.severity, l.message); }
    }
}
