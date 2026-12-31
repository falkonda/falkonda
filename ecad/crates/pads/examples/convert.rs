//! Turns files of PADS into ours and says what was noticed: `convert FOLDER FILE…`. With `-` as
//! the folder nothing is written.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (folder, files) = args.split_first().expect("a folder and files");
    for path in files {
        let data = std::fs::read(path).expect("the file can be read");
        let name = path.rsplit('/').next().unwrap_or(path);
        let name = name.rsplit_once('.').map_or(name, |n| n.0);
        println!("== {name}");
        let Some(out) = ecad_pads::import(name, &data) else {
            println!("   not of PADS, or damaged");
            continue;
        };
        for line in out.report.to_string().lines() {
            println!("   {line}");
        }
        if folder != "-" {
            let own = std::path::Path::new(folder).join(name);
            std::fs::create_dir_all(&own).expect("the folder can be made");
            if let Err(e) = out.write().save(&own) {
                println!("   {e}");
            }
        }
    }
}
