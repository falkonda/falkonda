//! What was counted and not sent yet, in one small file that all windows share.

use crate::About;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// What could not be sent for so many days is thrown away.
const KEPT: u64 = 7;

/// What one message says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day {
    pub version: String,
    pub system: String,
    pub graphics: Option<String>,
    /// Seconds until the first picture.
    pub start: Option<f64>,
    pub tools: BTreeMap<String, u32>,
    pub faults: u32,
}

impl Day {
    pub(crate) fn about(&mut self, about: &About) {
        (self.version, self.system) = (about.version.clone(), about.system.clone());
    }

    fn value(&self) -> Value {
        json!({
            "version": self.version, "system": self.system, "graphics": self.graphics,
            "start": self.start, "tools": self.tools, "faults": self.faults,
        })
    }

    fn read(v: &Value) -> Day {
        let text = |name: &str| v[name].as_str().map(str::to_owned);
        let count = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
        let tools = v["tools"].as_object().into_iter().flatten();
        Day {
            version: text("version").unwrap_or_default(),
            system: text("system").unwrap_or_default(),
            graphics: text("graphics"),
            start: v["start"].as_f64(),
            tools: tools.map(|(name, n)| (name.clone(), count(n))).collect(),
            faults: count(&v["faults"]),
        }
    }

    /// Exactly what is sent, and nothing more.
    pub fn message(&self) -> String {
        serde_json::to_string_pretty(&self.value()).unwrap_or_default()
    }
}

/// The days since 1970, as in Greenwich.
pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs() / 86_400)
}

#[derive(Clone, Debug)]
pub struct Book {
    folder: PathBuf,
}

impl Book {
    pub fn new(folder: PathBuf) -> Book {
        Book { folder }
    }

    fn mark(&self) -> PathBuf {
        self.folder.join("on")
    }

    fn file(&self) -> PathBuf {
        self.folder.join("days.json")
    }

    /// Only if the person said so, on this computer.
    pub fn is_on(&self) -> bool {
        self.mark().is_file()
    }

    pub fn switch(&self, on: bool) -> io::Result<()> {
        if on {
            std::fs::create_dir_all(&self.folder)?;
            return ecad_save::write(self.mark(), "The person switched usage numbers on.\n");
        }
        if !self.folder.is_dir() {
            return Ok(());
        }
        let _lock = self.lock()?;
        for file in [self.mark(), self.file()] {
            gone(&file)?;
        }
        Ok(())
    }

    /// Two windows never write at the same time.
    fn lock(&self) -> io::Result<File> {
        let file = File::create(self.folder.join("lock"))?;
        file.lock()?;
        Ok(file)
    }

    fn read(&self) -> BTreeMap<u64, Day> {
        let text = std::fs::read_to_string(self.file()).unwrap_or_default();
        let all: Map<String, Value> = serde_json::from_str(&text).unwrap_or_default();
        all.iter().filter_map(|(day, v)| Some((day.parse().ok()?, Day::read(v)))).collect()
    }

    fn write(&self, days: &BTreeMap<u64, Day>) -> io::Result<()> {
        if days.is_empty() {
            return gone(&self.file());
        }
        let all: Map<String, Value> = days.iter().map(|(d, v)| (d.to_string(), v.value())).collect();
        ecad_save::write(self.file(), Value::Object(all).to_string())
    }

    fn change<T>(&self, how: impl FnOnce(&mut BTreeMap<u64, Day>) -> T) -> io::Result<Option<T>> {
        if !self.is_on() {
            return Ok(None);
        }
        let _lock = self.lock()?;
        // Another window may have switched it off meanwhile.
        if !self.is_on() {
            return Ok(None);
        }
        let mut days = self.read();
        let out = how(&mut days);
        self.write(&days)?;
        Ok(Some(out))
    }

    /// Adds to today, if it is switched on.
    pub fn add(&self, how: impl FnOnce(&mut Day)) -> io::Result<()> {
        self.add_on(now(), how)
    }

    pub(crate) fn add_on(&self, day: u64, how: impl FnOnce(&mut Day)) -> io::Result<()> {
        self.change(|days| how(days.entry(day).or_default())).map(drop)
    }

    pub fn today(&self) -> Day {
        if self.is_on() { self.read().remove(&now()).unwrap_or_default() } else { Day::default() }
    }

    /// Takes the days out that are over, so that no other window sends them too.
    pub(crate) fn take_due(&self, now: u64) -> Vec<(u64, Day)> {
        let taken = self.change(|days| {
            let rest = days.split_off(&now);
            let due = std::mem::replace(days, rest);
            due.into_iter().filter(|(day, _)| day + KEPT >= now).collect()
        });
        taken.ok().flatten().unwrap_or_default()
    }

    /// For the next time, as nobody could be reached.
    pub(crate) fn put_back(&self, day: u64, what: Day) {
        let _ = self.change(|days| days.insert(day, what));
    }
}

fn gone(file: &Path) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(name: &str) -> Book {
        let folder = std::env::temp_dir().join(format!("count-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Book::new(folder)
    }

    fn used(book: &Book, day: u64, tool: &str) {
        book.add_on(day, |d| *d.tools.entry(tool.to_owned()).or_insert(0) += 1).unwrap();
    }

    #[test]
    fn nothing_is_written_before_a_yes() {
        let b = book("quiet");
        used(&b, 10, "Fillet");
        assert!(!b.is_on() && !b.folder.exists());
        assert!(b.take_due(11).is_empty());
        b.switch(false).unwrap();
        assert!(!b.folder.exists());
    }

    #[test]
    fn a_no_deletes_what_was_counted() {
        let b = book("no");
        b.switch(true).unwrap();
        used(&b, now(), "Fillet");
        assert_eq!(b.today().tools["Fillet"], 1);
        b.switch(false).unwrap();
        assert!(!b.file().exists() && !b.is_on());
        b.switch(true).unwrap();
        assert!(b.today().tools.is_empty());
        std::fs::remove_dir_all(&b.folder).unwrap();
    }

    #[test]
    fn only_days_that_are_over_go_and_only_once() {
        let b = book("due");
        b.switch(true).unwrap();
        for day in [90, 98, 99, 99, 100] {
            used(&b, day, "Hole");
        }
        let due = b.take_due(100);
        assert_eq!(due.iter().map(|d| d.0).collect::<Vec<_>>(), [98, 99], "one of ten days ago is dropped");
        assert_eq!(due[1].1.tools["Hole"], 2);
        assert!(b.take_due(100).is_empty());
        b.put_back(99, due[1].1.clone());
        assert_eq!(b.take_due(100).len(), 1);
        assert_eq!(b.take_due(101)[0].0, 100);
        std::fs::remove_dir_all(&b.folder).unwrap();
    }

    #[test]
    fn several_windows_count_together() {
        let b = book("many");
        b.switch(true).unwrap();
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| (0..20).for_each(|_| used(&b, 5, "Pull")));
            }
        });
        assert_eq!(b.take_due(6)[0].1.tools["Pull"], 160);
        std::fs::remove_dir_all(&b.folder).unwrap();
    }

    #[test]
    fn the_message_holds_only_this() {
        let mut day = Day { graphics: Some("Intel HD 3000".into()), start: Some(4.2), faults: 1, ..Day::default() };
        day.about(&About { version: "0.9.0".into(), system: "Windows 11".into() });
        day.tools.insert("Fillet".into(), 6);
        let v: Value = serde_json::from_str(&day.message()).unwrap();
        let want = json!({"version": "0.9.0", "system": "Windows 11", "graphics": "Intel HD 3000", "start": 4.2, "tools": {"Fillet": 6}, "faults": 1});
        assert_eq!(v, want);
        assert_eq!(Day::read(&v), day);
    }
}
