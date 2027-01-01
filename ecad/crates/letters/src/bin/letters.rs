//! Cuts the letters of one language out of a whole font: `letters zh WHOLE.ttf CUT.ttf [TRANSLATION]`.

use allsorts::binary::read::ReadScope;
use allsorts::font::MatchingPresentation;
use allsorts::font_data::FontData;
use allsorts::subset::{CmapTarget, SubsetProfile, subset};
use allsorts::Font;
use encoding_rs::{EUC_JP, GBK};
use std::collections::BTreeSet;
use std::error::Error;
use std::fs::{read, read_to_string, write};

fn main() -> Result<(), Box<dyn Error>> {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let [language, whole, cut, translation @ ..] = all.as_slice() else {
        return Err("letters zh|ja WHOLE.ttf CUT.ttf [TRANSLATION]".into());
    };
    // Both sets are tables of 94 cells a row: signs at first, then the characters. Those of Japan are the usual half.
    let (code, last) = if language == "zh" { (GBK, 87) } else { (EUC_JP, 47) };
    let mut wanted: BTreeSet<char> = (' '..='~').chain('\u{3000}'..='\u{30FF}').chain('\u{FF00}'..='\u{FFEF}').collect();
    for (row, cell) in (1..=9).chain(16..=last).flat_map(|row: u8| (1..=94).map(move |cell: u8| (row, cell))) {
        let pair = [row + 0xA0, cell + 0xA0];
        let (text, is_bad) = code.decode_without_bom_handling(&pair);
        wanted.extend(text.chars().filter(|_| !is_bad));
    }
    for file in translation {
        wanted.extend(read_to_string(file)?.chars().filter(|c| !c.is_control()));
    }

    let data = read(whole)?;
    let file = ReadScope::new(&data).read::<FontData<'_>>()?;
    let mut font = Font::new(file.table_provider(0)?)?;
    let (mut glyphs, mut lacks) = (BTreeSet::from([0]), String::new());
    for c in &wanted {
        match font.lookup_glyph_index(*c, MatchingPresentation::NotRequired, None) {
            (0, _) => lacks.push(*c),
            (glyph, _) => _ = glyphs.insert(glyph),
        }
    }
    let glyphs: Vec<u16> = glyphs.into_iter().collect();
    let made = subset(&file.table_provider(0)?, &glyphs, &SubsetProfile::Minimal, CmapTarget::Unicode)?;
    write(cut, &made)?;
    println!("{} letters, {} KB, not in the font: {lacks}", glyphs.len() - 1, made.len() / 1000);
    Ok(())
}
