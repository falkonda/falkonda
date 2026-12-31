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
}
