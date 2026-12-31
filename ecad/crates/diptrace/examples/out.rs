//! Writes projects from files: OUT FILE...
fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap();
    for f in args {
        let name = std::path::Path::new(&f).file_stem().unwrap().to_string_lossy().replace(' ', "_");
        let data = std::fs::read(&f).unwrap();
        let Some(i) = ecad_diptrace::import(&name, &data) else { println!("NO {f}"); continue };
        println!("== {name}");
        for n in &i.report.notes { println!("  {n:?}"); }
        let dir = format!("{out}/{name}");
        std::fs::create_dir_all(&dir).unwrap();
        for (path, text) in i.write().files {
            let p = format!("{dir}/{}", path.display());
            std::fs::create_dir_all(std::path::Path::new(&p).parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
    }
}
