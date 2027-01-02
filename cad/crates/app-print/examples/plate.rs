//! Writes the files of a few prints that show what the slicer can do: `plate FOLDER`. Look at them with the example `look`.
use app_print::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap_or(".".into());
    let (on, of) = (printer("mk4s"), filament("petg"));
    for k in Trial::ALL {
        let t = trial(k, on, of, &Settings::default().on(on, of));
        let p = slice(t.shape(), None, &t.set, &Watch::default()).unwrap();
        println!("{}: {}, {}, {:?}", k.name().english(), hours(p.time).english(), grams(p.grams()).english(), p.notes);
        std::fs::write(format!("{dir}/{}.gcode", k.id()), gcode(&p, on, of, k.name().english(), "the example")).unwrap();
    }
}
