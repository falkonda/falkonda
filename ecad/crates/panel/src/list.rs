//! What is on the sheet of a board, in a small file beside it, so that the window, the command and the next day know it.

use ecad_say::{Said, say};
use crate::{Cut, Design, Panel, Wish, mixed};
use ecad_board::Board;
use serde_json::{Map, Value, json};
use std::path::{Component, Path, PathBuf};

/// What such files end in, after the name of the board.
pub const ENDING: &str = "ecad_panel";
const VERSION: u64 = 1;

/// Another board on the sheet.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Other {
    /// From the folder of the first board on, with `/` between folders.
    pub file: String,
    pub count: Option<usize>,
    pub turned: Option<bool>,
}

/// All that somebody chose for the sheet of a board.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct List {
    pub wish: Wish,
    /// The board itself.
    pub count: Option<usize>,
    pub turned: Option<bool>,
    pub others: Vec<Other>,
    /// What this version does not know.
    rest: Map<String, Value>,
}

/// `path` as seen from the folder `from`, if there is a way.
fn seen_from(from: &Path, path: &Path) -> String {
    // A folder that is there may be reached in two ways, over a link or not.
    let whole = |p: &Path| p.canonicalize().or_else(|_| std::path::absolute(p)).unwrap_or_else(|_| p.to_owned());
    let folder = if from.as_os_str().is_empty() { Path::new(".") } else { from };
    let (from, path) = (whole(folder), whole(path));
    let (a, b): (Vec<Component>, Vec<Component>) = (from.components().collect(), path.components().collect());
    let same = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    if same == 0 {
        return path.to_string_lossy().replace('\\', "/");
    }
    let up = std::iter::repeat_n("..".to_owned(), a.len() - same);
    let down = b[same..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned());
    up.chain(down).collect::<Vec<_>>().join("/")
}

impl List {
    /// The file beside a board.
    pub fn file(board: &Path) -> PathBuf {
        board.with_extension(ENDING)
    }

    /// Nothing chosen if there is no file yet.
    pub fn read(board: &Path) -> Result<List, Said> {
        let file = List::file(board);
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(List::default()),
            Err(e) => return Err(say!("{}: {e}", file.display().to_string())),
        };
        let odd = |why: Said| say!("{} can't be read: {why}", file.display().to_string());
        let all: Value = serde_json::from_str(&text).map_err(|e| odd(Said::name(e.to_string())))?;
        let Value::Object(mut all) = all else { return Err(odd(say!("it says nothing"))) };
        if all.remove(ENDING).and_then(|v| v.as_u64()).is_none_or(|v| v > VERSION) {
            return Err(odd(say!("a newer Falkonda wrote it")));
        }
        let count = |v: Option<Value>| v.and_then(|v| v.as_u64()).filter(|n| *n > 0).map(|n| n as usize);
        let flag = |v: Option<Value>| v.and_then(|v| v.as_bool());
        let cut = match all.remove("cut").as_ref().and_then(Value::as_str) {
            Some("grooves") => Some(Cut::Score),
            Some("bridges") => Some(Cut::Tabs),
            Some("lines") => Some(Cut::Uncut),
            _ => None,
        };
        let others = match all.remove("boards") {
            Some(Value::Array(boards)) => boards
                .into_iter()
                .filter_map(|b| {
                    let Value::Object(mut b) = b else { return None };
                    let file = b.remove("file")?.as_str()?.to_owned();
                    Some(Other { file, count: count(b.remove("count")), turned: flag(b.remove("turned")) })
                })
                .collect(),
            _ => Vec::new(),
        };
        Ok(List {
            wish: Wish { across: count(all.remove("across")), down: count(all.remove("down")), cut, rails: flag(all.remove("strips")) },
            count: count(all.remove("count")),
            turned: flag(all.remove("turned")),
            others,
            rest: all,
        })
    }

    /// Writes it beside the board. Without any choice there is no file.
    pub fn write(&self, board: &Path) -> std::io::Result<()> {
        let file = List::file(board);
        if *self == List::default() {
            return match std::fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let mut all = self.rest.clone();
        let set = |all: &mut Map<String, Value>, key: &str, v: Option<Value>| {
            if let Some(v) = v {
                all.insert(key.to_owned(), v);
            }
        };
        all.insert(ENDING.to_owned(), VERSION.into());
        set(&mut all, "across", self.wish.across.map(Value::from));
        set(&mut all, "down", self.wish.down.map(Value::from));
        let cut = |c| match c {
            Cut::Score => "grooves",
            Cut::Tabs => "bridges",
            Cut::Uncut => "lines",
        };
        set(&mut all, "cut", self.wish.cut.map(cut).map(Value::from));
        set(&mut all, "strips", self.wish.rails.map(Value::from));
        set(&mut all, "count", self.count.map(Value::from));
        set(&mut all, "turned", self.turned.map(Value::from));
        let mut boards = Vec::new();
        for o in &self.others {
            let mut one = Map::new();
            one.insert("file".to_owned(), json!(o.file));
            set(&mut one, "count", o.count.map(Value::from));
            set(&mut one, "turned", o.turned.map(Value::from));
            boards.push(Value::Object(one));
        }
        set(&mut all, "boards", (!boards.is_empty()).then_some(Value::Array(boards)));
        ecad_save::write(file, format!("{:#}\n", Value::Object(all)))
    }

    /// Puts another board on the sheet, unless it is there already. `board` is the one that the list is about.
    pub fn add(&mut self, board: &Path, other: &Path) -> Result<(), Said> {
        let folder = board.parent().unwrap_or(Path::new(""));
        let file = seen_from(folder, other);
        let is_same = |p: &Path| p.canonicalize().ok().zip(other.canonicalize().ok()).is_some_and(|(a, b)| a == b);
        if is_same(board) || self.others.iter().any(|o| o.file == file) {
            return Err(say!("It is on the sheet already. Change how many there are"));
        }
        self.others.push(Other { file, ..Other::default() });
        Ok(())
    }

    /// Where the other boards are.
    pub fn paths(&self, board: &Path) -> Vec<PathBuf> {
        let folder = board.parent().unwrap_or(Path::new(""));
        self.others.iter().map(|o| folder.join(&o.file)).collect()
    }

    /// Short names for the board and the others, no two alike.
    pub fn names(&self, board: &Path) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for path in std::iter::once(board.to_owned()).chain(self.paths(board)) {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let more = (2..).map(|n| format!("{stem} {n}"));
            out.extend(std::iter::once(stem.clone()).chain(more).find(|n| !out.contains(n)));
        }
        out
    }

    /// Lays all of it out. The boards are this one and then the others, in their order.
    pub fn lay(&self, boards: &[&Board], names: &[String]) -> Result<Panel, Said> {
        mixed(&self.designs(boards, names), &self.wish)
    }

    pub fn designs<'a>(&self, boards: &[&'a Board], names: &'a [String]) -> Vec<Design<'a>> {
        let own = (self.count, self.turned);
        let how = std::iter::once(own).chain(self.others.iter().map(|o| (o.count, o.turned)));
        let all = boards.iter().zip(names).zip(how);
        all.map(|((board, name), (count, turned))| Design { board, name, count, turned }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_kept_beside_the_board() {
        let folder = std::env::temp_dir().join(format!("ecad-panel-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("a")).unwrap();
        std::fs::create_dir_all(folder.join("b")).unwrap();
        let [one, two] = ["a/x.kicad_pcb", "b/x.kicad_pcb"].map(|p| folder.join(p));
        for p in [&one, &two] {
            std::fs::write(p, "").unwrap();
        }
        assert_eq!(List::read(&one).unwrap(), List::default());
        let mut list = List { count: Some(2), wish: Wish { cut: Some(Cut::Uncut), ..Wish::default() }, ..List::default() };
        list.add(&one, &two).unwrap();
        assert_eq!(list.others[0].file, "../b/x.kicad_pcb");
        assert!(list.add(&one, &two).is_err() && list.add(&one, &one).is_err());
        list.others[0].turned = Some(true);
        list.write(&one).unwrap();
        // What a newer version knows is kept.
        let text = std::fs::read_to_string(List::file(&one)).unwrap().replacen('{', "{ \"new\": 1,", 1);
        std::fs::write(List::file(&one), text).unwrap();
        let mut again = List::read(&one).unwrap();
        assert_eq!(again.rest["new"], 1);
        again.write(&one).unwrap();
        assert!(std::fs::read_to_string(List::file(&one)).unwrap().contains("\"new\""));
        again.rest.clear();
        assert_eq!(again, list);
        assert_eq!(list.names(&one), ["x", "x 2"]);
        List::default().write(&one).unwrap();
        assert!(!List::file(&one).exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
