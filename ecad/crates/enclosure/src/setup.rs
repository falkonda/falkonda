//! What a person said about a case, in a file beside the board: `BOARD.ecad_case`. It is JSON, like the project files
//! beside it. What this version does not know in it stays there.

use crate::fitted::Seat;
use crate::inside::Use;
use crate::tree::{P, cross, dot, length, unit};
use ecad_bench::Settings;
use ecad_board::Board;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// What such files end in.
pub const ENDING: &str = "ecad_case";
/// The key that tells what the file is, with the number of its form.
const MARK: &str = "ecad_case";
const VERSION: u64 = 1;

#[derive(Clone, PartialEq, Debug)]
pub struct Setup {
    /// The STEP file of the case, from the folder of the board on, with `/` between folders.
    pub file: String,
    /// Where the board is, if somebody has said so. Else a place is looked for.
    pub seat: Option<Seat>,
    /// What pieces are made of: a word of their name, or nothing for all, and the material.
    pub made_of: Vec<(String, String)>,
    pub up: P,
    pub on_table: bool,
    /// Cubic metres an hour.
    pub fan: f64,
    pub screws: bool,
    /// Parts with a pad to the case.
    pub pads: Vec<String>,
    /// How many watts of heat parts make, where that is not what the simulation finds.
    pub heat: Vec<(String, f64)>,
    /// Of a product: where boards are, by their names. Boards that are plugged to one of them go with it.
    pub boards: Vec<(String, Seat)>,
    /// Boards of a product that are not in this case.
    pub outside: Vec<String>,
    rest: Map<String, Value>,
}

impl Default for Setup {
    fn default() -> Setup {
        let u = Use::default();
        Setup { file: String::new(), seat: None, made_of: Vec::new(), up: u.up, on_table: u.on_table, fan: u.fan, screws: u.screws, pads: Vec::new(), heat: Vec::new(), boards: Vec::new(), outside: Vec::new(), rest: Map::new() }
    }
}

fn point(v: &Value) -> Option<P> {
    let all: Vec<f64> = v.as_array()?.iter().filter_map(Value::as_f64).filter(|v| v.is_finite()).collect();
    all.try_into().ok()
}

/// Axes in a file may be a little off. Ones that aren't axes are none.
fn seat_of(v: &Value) -> Option<Seat> {
    let (x, z, origin) = (point(v.get("x")?)?, point(v.get("z")?)?, point(v.get("at")?)?);
    if length(x) < 1e-6 || length(z) < 1e-6 {
        return None;
    }
    let (x, z) = (unit(x), unit(z));
    let y = unit(cross(z, x));
    (dot(x, z).abs() < 0.01).then(|| Seat { axes: [cross(y, z), y, z], origin })
}

impl Setup {
    /// Beside the board, or beside the file of a product. A product often has the name of its first board.
    pub fn path(board: &Path) -> PathBuf {
        if ecad_product::is_product(board) {
            return board.with_extension(format!("{}.{ENDING}", ecad_product::ENDING));
        }
        board.with_extension(ENDING)
    }

    /// `None` if there is no such file.
    pub fn load(board: &Path) -> Option<Result<Setup, String>> {
        let path = Setup::path(board);
        let text = match std::fs::read_to_string(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => return Some(Err(format!("{}: {e}", path.display()))),
            Ok(t) => t,
        };
        Some(Setup::parse(&text).map_err(|e| format!("{}: {e}", path.display())))
    }

    pub fn parse(text: &str) -> Result<Setup, String> {
        let Value::Object(mut all) = serde_json::from_str(text).map_err(|e| e.to_string())? else { return Err("this is no file of a case".to_owned()) };
        match all.remove(MARK).and_then(|v| v.as_u64()) {
            None => return Err("this is no file of a case".to_owned()),
            Some(v) if v > VERSION => return Err("a newer Falkonda wrote this file".to_owned()),
            Some(_) => {}
        }
        let mut out = Setup::default();
        // What can't be read stays as it was.
        let mut take = |key: &str, set: &mut dyn FnMut(&Value) -> Option<()>| {
            if all.get(key).and_then(&mut *set).is_some() {
                all.remove(key);
            }
        };
        take("case", &mut |v| Some(out.file = v.as_str()?.to_owned()));
        take("board", &mut |v| Some(out.seat = Some(seat_of(v)?)));
        take("up", &mut |v| Some(out.up = point(v).filter(|p| length(*p) > 0.1)?));
        take("on_table", &mut |v| Some(out.on_table = v.as_bool()?));
        take("fan", &mut |v| Some(out.fan = v.as_f64().filter(|f| *f >= 0.0)?));
        take("screws", &mut |v| Some(out.screws = v.as_bool()?));
        take("pads", &mut |v| Some(out.pads = v.as_array()?.iter().filter_map(|p| Some(p.as_str()?.to_owned())).collect()));
        take("heat", &mut |v| Some(out.heat = v.as_object()?.iter().filter_map(|(k, w)| Some((k.clone(), w.as_f64().filter(|w| *w >= 0.0)?))).collect()));
        take("made_of", &mut |v| Some(out.made_of = v.as_object()?.iter().filter_map(|(k, m)| Some((k.clone(), m.as_str()?.to_owned()))).collect()));
        take("boards", &mut |v| Some(out.boards = v.as_object()?.iter().map(|(k, s)| Some((k.clone(), seat_of(s)?))).collect::<Option<_>>()?));
        take("outside", &mut |v| Some(out.outside = v.as_array()?.iter().filter_map(|p| Some(p.as_str()?.to_owned())).collect()));
        out.rest = all;
        Ok(out)
    }

    pub fn write(&self) -> String {
        let mut all = Map::new();
        let usual = Setup::default();
        all.insert(MARK.to_owned(), json!(VERSION));
        all.insert("case".to_owned(), json!(self.file));
        let seat = |s: &Seat| {
            // Hundredths of a micrometre are enough for anybody.
            let short = |p: P| p.map(|v| (v * 1e5).round() / 1e5 + 0.0);
            json!({ "at": short(s.origin), "x": short(s.axes[0]), "z": short(s.axes[2]) })
        };
        if let Some(s) = &self.seat {
            all.insert("board".to_owned(), seat(s));
        }
        let mut put = |key: &str, is_said: bool, v: Value| {
            if is_said {
                all.insert(key.to_owned(), v);
            }
        };
        put("made_of", !self.made_of.is_empty(), Value::Object(self.made_of.iter().map(|(k, m)| (k.clone(), json!(m))).collect()));
        put("up", self.up != usual.up, json!(self.up));
        put("on_table", self.on_table != usual.on_table, json!(self.on_table));
        put("fan", self.fan != usual.fan, json!(self.fan));
        put("screws", self.screws != usual.screws, json!(self.screws));
        put("pads", !self.pads.is_empty(), json!(self.pads));
        put("heat", !self.heat.is_empty(), Value::Object(self.heat.iter().map(|(k, w)| (k.clone(), json!(w))).collect()));
        put("boards", !self.boards.is_empty(), Value::Object(self.boards.iter().map(|(k, s)| (k.clone(), seat(s))).collect()));
        put("outside", !self.outside.is_empty(), json!(self.outside));
        for (k, v) in &self.rest {
            all.entry(k.clone()).or_insert_with(|| v.clone());
        }
        let mut text = serde_json::to_string_pretty(&Value::Object(all)).unwrap_or_default();
        text.push('\n');
        text
    }

    /// A board of the product has another name now.
    pub fn rename(&mut self, old: &str, new: &str) {
        let own = |name: &mut String| {
            if let Some(part) = name.strip_prefix(old).and_then(|n| n.strip_prefix('.')) {
                *name = format!("{new}.{part}");
            }
        };
        self.pads.iter_mut().chain(self.heat.iter_mut().map(|h| &mut h.0)).for_each(own);
        self.boards.iter_mut().map(|b| &mut b.0).chain(&mut self.outside).filter(|n| *n == old).for_each(|n| new.clone_into(n));
    }

    /// Writes it beside the board, all or nothing.
    pub fn save(&self, board: &Path) -> Result<(), String> {
        let path = Setup::path(board);
        let new = path.with_extension(format!("{ENDING}.new"));
        let said = |e: std::io::Error| format!("{}: {e}", path.display());
        std::fs::write(&new, self.write()).map_err(said)?;
        std::fs::rename(&new, &path).map_err(said)
    }

    /// The file of the case, for a board in this place.
    pub fn case_path(&self, board: &Path) -> PathBuf {
        board.parent().unwrap_or(Path::new("")).join(&self.file)
    }

    /// Takes another STEP file. What was said about the place of the board in the old one doesn't hold for it.
    pub fn choose(&mut self, board: &Path, case: &Path) {
        let file = name_from(board, case);
        if file != self.file {
            (self.file, self.seat) = (file, None);
            self.boards.clear();
            self.made_of.retain(|m| m.0.is_empty());
        }
    }

    /// Puts the heat that was said for parts into how the board is used. What is there already counts more.
    pub fn heats(&self, board: &Board, settings: &mut Settings) {
        for (name, watts) in &self.heat {
            let part = board.footprints.iter().position(|f| f.reference() == name).map(|i| i as u32);
            if let Some(part) = part.filter(|p| settings.heat.iter().all(|h| h.0 != *p)) {
                settings.heat.push((part, *watts));
            }
        }
    }

    /// The same with the board somewhere else, or with a place that is looked for.
    pub fn with_seat(&self, seat: Option<Seat>) -> Setup {
        Setup { seat, ..self.clone() }
    }

    /// Says what the pieces with a word in their name are made of, or all others with an empty word.
    pub fn say_made_of(&mut self, piece: &str, material: &str) {
        self.made_of.retain(|m| m.0 != piece);
        if !material.is_empty() {
            self.made_of.push((piece.to_owned(), material.to_owned()));
        }
    }
}

/// A path as it is written into a file beside the board: from there, if both are in one folder or below it.
fn name_from(board: &Path, case: &Path) -> String {
    let full = |p: &Path| std::fs::canonicalize(p).or_else(|_| std::path::absolute(p)).unwrap_or_else(|_| p.to_owned());
    let folder = board.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let (folder, case) = (full(folder), full(case));
    let mut up = String::new();
    let mut from = Some(folder.as_path());
    // Up to two folders higher, as projects often have one for the board and one for the case.
    for _ in 0..3 {
        let Some(f) = from.filter(|f| f.parent().is_some()) else { break };
        if let Ok(rest) = case.strip_prefix(f) {
            let parts: Vec<_> = rest.components().map(|c| c.as_os_str().to_string_lossy()).collect();
            return up + &parts.join("/");
        }
        up += "../";
        from = f.parent();
    }
    case.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_was_said() {
        let mut s = Setup::parse(r#"{"ecad_case": 1, "case": "../case/box.step", "fan": 12.5, "later": {"a": [1]}, "pads": ["U1"], "heat": {"U1": 2.5}}"#).unwrap();
        assert_eq!(s.heat, [("U1".to_owned(), 2.5)]);
        assert_eq!((s.file.as_str(), s.fan, s.pads.len(), s.on_table), ("../case/box.step", 12.5, 1, true));
        s.seat = Some(Seat { axes: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], origin: [1.25, -3.0, 0.1] });
        s.say_made_of("", "plastic");
        s.say_made_of("lid", "bare aluminium");
        let again = Setup::parse(&s.write()).unwrap();
        assert_eq!(again, s);
        assert!(s.write().contains("\"later\""));
        assert!(Setup::parse("{\"ecad_case\": 9}").is_err() && Setup::parse("[]").is_err() && Setup::parse("{}").is_err());
        // Axes that are none are not taken, and not lost either.
        let bad = Setup::parse(r#"{"ecad_case": 1, "case": "a", "board": {"at": [0,0,0], "x": [1,0,0], "z": [1,0,0]}}"#).unwrap();
        assert!(bad.seat.is_none() && bad.write().contains("\"board\""));
    }
}
