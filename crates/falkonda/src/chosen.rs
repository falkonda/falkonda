//! What somebody chose while installing: 3D parts, circuit boards or both. The installer leaves it beside the program in one
//! word, and the first window after that reads it and takes it away. From then on the settings know it.
//!
//! Everything is installed whatever was chosen, so nothing else hangs on it.
use app::set::Uses;
use std::io;
use std::path::Path;

pub const FILE: &str = "chosen";
/// `Unsaid` stands for a new version over an older one, which always had both. Nobody is asked then.
/// The setup of Windows writes the same words.
const WORDS: [(Uses, &str); 4] = [(Uses::Parts, "parts"), (Uses::Boards, "boards"), (Uses::Both, "both"), (Uses::Unsaid, "before")];

/// Leaves it for the first window. What waits there already was chosen by somebody, so an update never replaces it.
pub fn leave(home: &Path, uses: Uses) -> io::Result<()> {
    let to = home.join(FILE);
    if uses == Uses::Unsaid && to.exists() { return Ok(()); }
    std::fs::write(to, WORDS.iter().find(|w| w.0 == uses).map_or("", |w| w.1))
}
/// Reads it, once.
pub fn read(home: &Path) -> Option<Uses> {
    let file = home.join(FILE);
    let said = std::fs::read_to_string(&file).ok()?;
    // else it would count at every start, whatever the settings say by then
    std::fs::remove_file(&file).ok()?;
    WORDS.iter().find(|w| w.1 == said.trim().trim_start_matches('\u{feff}')).map(|w| w.0)
}

/// The setup of Windows was fetched into `next` by the app for circuit boards alone, and could not take itself away while it
/// ran. Without `about.json` nobody knows it any more, and it is large. It may still be about to end.
pub fn tidy(home: &Path) {
    let next = home.join("next");
    if !next.is_dir() || next.join("about.json").exists() { return; }
    std::thread::spawn(move || {
        for _ in 0..60 {
            if std::fs::remove_dir_all(&next).is_ok() { return; }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_read_once_and_an_update_does_not_replace_it() {
        let home = std::env::temp_dir().join(format!("falkonda-chosen-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(read(&home), None);
        leave(&home, Uses::Boards).unwrap();
        leave(&home, Uses::Unsaid).unwrap();
        assert_eq!((read(&home), read(&home)), (Some(Uses::Boards), None));
        leave(&home, Uses::Unsaid).unwrap();
        assert_eq!(read(&home), Some(Uses::Unsaid));
        std::fs::write(home.join(FILE), "something else").unwrap();
        assert_eq!((read(&home), home.join(FILE).exists()), (None, false));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn the_setup_that_brought_it_goes_and_a_version_that_waits_stays() {
        let home = std::env::temp_dir().join(format!("falkonda-tidy-{}", std::process::id()));
        let next = home.join("next");
        std::fs::create_dir_all(&next).unwrap();
        std::fs::write(next.join("about.json"), "").unwrap();
        tidy(&home);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(next.exists());
        std::fs::remove_file(next.join("about.json")).unwrap();
        tidy(&home);
        assert!((0..100).any(|_| { std::thread::sleep(std::time::Duration::from_millis(20)); !next.exists() }));
        std::fs::remove_dir_all(home).unwrap();
    }
}
