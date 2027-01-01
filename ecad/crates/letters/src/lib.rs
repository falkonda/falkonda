//! Letters that the fonts of the window lack, and that not every computer has. Each language has files of its own, in two
//! weights. They hold all signs of its usual character set and all that its translation uses; rarer ones come from the computer.
//!
//! The same character looks different in China and in Japan, so the language of the window comes first ([`families`]).
//!
//! How they are made: `cargo run --release -p ecad-letters --features tool -- zh WHOLE.ttf crates/letters/fonts/NotoSansSC-Regular.ttf
//! languages/zh-Hans.txt`, once for each weight, `ja` for Japanese. The whole fonts are those of Google Fonts, Noto Sans SC and
//! Noto Sans JP, 400 and 500.

/// Simplified Chinese: the 6,763 characters of GB 2312.
pub const CHINESE: [&[u8]; 2] =
    [include_bytes!("../fonts/NotoSansSC-Regular.ttf"), include_bytes!("../fonts/NotoSansSC-Medium.ttf")];

/// Japanese: both kana and the 2,965 usual characters of JIS X 0208.
pub const JAPANESE: [&[u8]; 2] =
    [include_bytes!("../fonts/NotoSansJP-Regular.ttf"), include_bytes!("../fonts/NotoSansJP-Medium.ttf")];

/// Names of the fonts for characters of both, the best for this language first.
pub fn families(language: &str) -> [&'static str; 2] {
    if language.starts_with("ja") { ["Noto Sans JP", "Noto Sans SC"] } else { ["Noto Sans SC", "Noto Sans JP"] }
}
