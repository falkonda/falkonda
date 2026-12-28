//! Which sizes of a file can be changed in place: sizes FILE...  Every one becomes 12.5, by itself.
use std::collections::BTreeMap;
fn main() {
    let (mut all, mut good) = (0, 0);
    for f in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&f) else { println!("{f}: cannot be read"); continue };
        let l = match app_exchange::names(&b) { Ok(l) => l, Err(e) => { println!("{f}: {e}"); continue } };
        println!("{f}: {} sizes", l.len());
        for n in l {
            all += 1;
            match app_exchange::change(&b, &BTreeMap::from([(n.clone(), "12.5".to_string())])) { Ok(_) => good += 1, Err(e) => println!("   {n}: {}", e.to_string().chars().take(260).collect::<String>()) }
        }
    }
    println!("{good} of {all} sizes can be changed");
}
