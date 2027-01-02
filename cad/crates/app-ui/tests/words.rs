//! Every word the window says goes through `say!`, so that it can be said in another language. What only the program reads stands in
//! `languages/plain.txt`, by the file it is in.
use ecad_say::source;
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

/// Crates that are not wrapped yet. Nothing is added here, only taken away.
const LATER: [&str; 2] = ["app-build", "app-page"];

#[test]
fn no_word_is_forgotten() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let list = std::fs::read_to_string(root.join("languages/plain.txt")).unwrap();
    let mut plain: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for l in list.lines().filter(|l| !l.starts_with('#')) { if let Some((f, s)) = l.split_once(": ") { plain.entry(f).or_default().insert(s); } }
    let mut lost = vec![];
    let mut crates: Vec<_> = std::fs::read_dir(root.join("crates")).unwrap().flatten().map(|e| e.path()).filter(|p| !LATER.iter().any(|l| p.ends_with(l))).collect();
    crates.sort();
    for path in crates.iter().flat_map(|c| source::files(&c.join("src"))) {
        let file = path.file_name().unwrap().to_string_lossy();
        // tests and the commands for checking, which are English
        if file.starts_with("walk") || ["shot.rs", "bench.rs", "lens.rs", "pace.rs", "main.rs", "tests.rs"].contains(&&*file) { continue; }
        let name = path.strip_prefix(root.join("crates")).unwrap().to_string_lossy().replace('\\', "/");
        for f in source::look(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}")).forgotten {
            let text = f.text.escape_debug().to_string();
            if !plain.get(&*name).is_some_and(|l| l.contains(&*text)) { lost.push(format!("{name}: {text}")); }
        }
    }
    if let Ok(to) = std::env::var("WORDS_TO") { std::fs::write(to, lost.join("\n") + "\n").unwrap(); }
    assert!(lost.is_empty(), "{} texts are English in every language. Put say! around what a person reads, and the others into languages/plain.txt:\n{}", lost.len(), lost.join("\n"));
}

/// What the program beside the app can say stands in a list, by which the window finds it again in its own language.
#[test]
fn what_the_other_program_says_is_known() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut all = BTreeSet::new();
    for path in source::files(&root.join("app-exchange/src")) { for t in source::look(&std::fs::read_to_string(&path).unwrap()).unwrap().told { assert!(t.sense.is_empty() && !t.key.contains('\n'), "{}", t.key); all.insert(t.key); } }
    let all = all.into_iter().collect::<Vec<_>>().join("\n") + "\n";
    if let Ok(to) = std::env::var("TOLD_TO") { std::fs::write(to, &all).unwrap(); }
    assert!(all == std::fs::read_to_string(root.join("app/src/told.txt")).unwrap(), "crates/app/src/told.txt is old: TOLD_TO=$PWD/crates/app/src/told.txt cargo test -p app-ui --test words writes it");
}
