//! What a person changed on the drawings. It lies in a file of its own beside the board, `NAME.ecad_drawing`, and says
//! only what is other than the program would have made it. So all that nobody touched follows the board.

use crate::sheet::{P2, Scale};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// How the file ends.
pub const ENDING: &str = "ecad_drawing";

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Changes {
    pub sheets: Vec<SheetChange>,
    /// What a newer version wrote.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One sheet: one of those that are made by themselves, or one of the person.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SheetChange {
    /// `board`, `bends`, `front`, `back`, or `own 1` and so on.
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// `A3` and so on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    #[serde(skip_serializing_if = "is_not")]
    pub left_out: bool,
    /// Things that are there by themselves, by their names.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub items: BTreeMap<String, Own>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<Added>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

fn is_not(v: &bool) -> bool {
    !v
}

/// What is other about something that is there by itself.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<P2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<Scale>,
    #[serde(skip_serializing_if = "is_not")]
    pub hidden: bool,
    /// In place of its title, or for a size with `<>` for what was measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// How far a size may be off: more, less.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<[f64; 2]>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Something that a person put on a sheet.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Added {
    /// `size 1` and so on, once on each sheet.
    pub id: String,
    /// On the paper, in millimetres. Views have their middle there and tables their upper left corner. For sizes it
    /// is how far they stand from what they measure.
    pub at: P2,
    #[serde(flatten)]
    pub what: Thing,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "lowercase")]
pub enum Thing {
    View {
        /// `board`, `front`, `back`, `side`, `right side`, or the name of a layer.
        of: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<Scale>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// Only this part of the board, in the coordinates of its file: left, top, right, bottom.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        area: Option<[f64; 4]>,
        /// The view on which this part is marked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        marked: Option<String>,
    },
    Table {
        /// `layers`, `holes`, `screws`, `parts`, or `pins J1`.
        of: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    Size {
        how: How,
        /// The places it is about, as [`crate::Anchor`] writes them.
        of: Vec<String>,
        view: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        words: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tolerance: Option<[f64; 2]>,
    },
    Note {
        words: String,
        /// What its arrow points at, on which view.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        view: Option<String>,
        /// Of its letters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<f64>,
    },
}

/// What a size measures.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    /// Straight from one place to the other.
    Straight,
    /// Only across.
    Level,
    /// Only up and down.
    Upright,
    Diameter,
    Radius,
    /// Between two lines that meet at the second place.
    Angle,
}

impl How {
    pub const ALL: [How; 6] = [How::Straight, How::Level, How::Upright, How::Diameter, How::Radius, How::Angle];

    pub fn name(self) -> &'static str {
        match self {
            How::Straight => "straight",
            How::Level => "level",
            How::Upright => "upright",
            How::Diameter => "diameter",
            How::Radius => "radius",
            How::Angle => "angle",
        }
    }

    /// How many places it needs.
    pub fn places(self) -> usize {
        match self {
            How::Straight | How::Level | How::Upright => 2,
            How::Diameter | How::Radius => 1,
            How::Angle => 3,
        }
    }
}

impl Changes {
    /// Where they are kept for a board.
    pub fn file(board: &Path) -> PathBuf {
        board.with_extension(ENDING)
    }

    /// Those beside a board. None is not a mistake.
    pub fn beside(board: &Path) -> Result<Changes, String> {
        let file = Changes::file(board);
        match std::fs::read_to_string(&file) {
            Ok(text) => Changes::parse(&text).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Changes::default()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    pub fn parse(text: &str) -> Result<Changes, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    pub fn write(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    /// Without any change the file goes.
    pub fn save(&self, board: &Path) -> io::Result<()> {
        let file = Changes::file(board);
        if *self == Changes::default() {
            return match std::fs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        // Never leaves half a file behind.
        let part = board.with_extension(format!("{ENDING}.part"));
        std::fs::write(&part, self.write())?;
        std::fs::rename(&part, file)
    }

    pub fn sheet(&self, key: &str) -> Option<&SheetChange> {
        self.sheets.iter().find(|s| s.key == key)
    }

    pub(crate) fn sheet_mut(&mut self, key: &str) -> &mut SheetChange {
        let place = self.sheets.iter().position(|s| s.key == key).unwrap_or_else(|| {
            self.sheets.push(SheetChange { key: key.to_owned(), ..SheetChange::default() });
            self.sheets.len() - 1
        });
        &mut self.sheets[place]
    }
}

impl SheetChange {
    /// One that a person began.
    pub fn is_own(&self) -> bool {
        self.key.starts_with("own ")
    }

    pub(crate) fn own(&self, id: &str) -> Own {
        self.items.get(id).cloned().unwrap_or_default()
    }

    /// Only its name.
    pub(crate) fn is_empty(&self) -> bool {
        *self == SheetChange { key: self.key.clone(), ..SheetChange::default() }
    }
}
