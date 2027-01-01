//! Which letters the bytes of a file are. P-CAD writes those of Windows, and most of the files that
//! people have are Russian.

use ecad_import::letters::{cyrillic, is_cyrillic, latin};

/// The text of a file.
pub fn text(data: &[u8]) -> String {
    match std::str::from_utf8(data) {
        Ok(text) => text.to_owned(),
        Err(_) if is_cyrillic(data) => cyrillic(data),
        Err(_) => latin(data),
    }
}
