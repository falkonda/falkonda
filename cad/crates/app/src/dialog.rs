//! Asks for a place on the disk. The dialog is the one of the desktop, so it knows its bookmarks and drives.
use ecad_say::{Said, say};
use crate::app::App;
use crate::files::END;
use crate::kit::act;
use std::path::{Path, PathBuf};

/// What to ask for.
struct Ask { title: Said, /** For saving: the name it begins with. */ name: Option<String>, /** What a kind of file is called, and how it ends. */ kinds: Vec<(Said, Vec<String>)>, folder: Option<PathBuf> }

fn ask(a: &mut App, q: Ask, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    if std::mem::replace(&mut a.asking, true) { return; }
    let (wants, unseen, speaks) = (q.name.clone(), a.unseen, app_ui::tongue::language());
    a.worker.later(move |_| {
        // the words of the dialog are looked up on this thread
        app_ui::tongue::speak(speaks);
        let r = if unseen { Err(say!("nobody is there to answer")) } else { system::ask(&q).map_err(Said::from) };
        move |a: &mut App| {
            a.asking = false;
            match r {
                Ok(Some(p)) => then(a, p),
                Ok(None) => {}
                // no dialog at all: saving still works, and says where to
                Err(e) => match wants {
                    Some(n) => { let p = free(&home().join(n)); then(a, p); }
                    None => a.tell(&say!("The file dialog of this desktop does not answer: {e}"), None),
                },
            }
        }
    });
}
pub fn save(a: &mut App, title: Said, name: Said, kind: (impl Into<Said>, &str), then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: title.into(), name: Some(name.into()), kinds: vec![(kind.0.into(), vec![kind.1.into()])], folder: (!folder.is_empty()).then(|| folder.into()) }, move |a, p| {
        if let Some(d) = p.parent() { a.set.folder = d.to_string_lossy().into_owned(); a.keep_settings(); }
        then(a, p);
    });
}

/// Asks for the program of a processor, first in this folder.
pub fn program(a: &mut App, chip: &str, folder: Option<PathBuf>, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    ask(a, Ask { title: say!("Program for {chip}"), name: None, kinds: vec![(say!("Programs"), ["elf", "hex", "bin", "uf2", "py"].map(String::from).to_vec())], folder }, then);
}

/// Asks for a photo.
pub fn photo(a: &mut App, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: say!("Choose a photo"), name: None, kinds: vec![(say!("Photos"), crate::files::PHOTOS.map(String::from).to_vec())], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
}

/// Asks for a drawing that goes into a sketch.
pub fn drawing(a: &mut App, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: say!("Choose a drawing"), name: None, kinds: vec![(say!("Drawings"), ["dxf", "dwg", "svg"].map(String::from).to_vec())], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
}

/// Asks for the rules of a company.
pub fn rules(a: &mut App, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: say!("Choose the rules of a company"), name: None, kinds: vec![(say!("Rules of a company"), vec!["rules".into()])], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
}

/// Asks for a picture to draw over.
pub fn base(a: &mut App, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: say!("Choose a picture"), name: None, kinds: vec![(say!("Pictures"), crate::base::ENDS.map(String::from).to_vec())], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
}

/// Asks for a bend table.
pub fn chart(a: &mut App, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: say!("Choose a bend table"), name: None, kinds: vec![(say!("Tables"), ["csv", "txt", "tsv"].map(String::from).to_vec())], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
}

/// Asks for a film or a picture that becomes a scene.
pub fn clip(a: &mut App, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: say!("Choose a video or a picture"), name: None, kinds: vec![(say!("Videos and pictures"), app_picture::clip::ENDS.map(String::from).to_vec())], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
}
const SOUNDS: [&str; 4] = ["mp3", "wav", "m4a", "aac"];
/// Asks for a recording.
pub fn voice(a: &mut App, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: say!("Choose a recording"), name: None, kinds: vec![(say!("Sound, or a video with it"), SOUNDS.iter().chain(&["mp4", "mov"]).map(|s| (*s).to_string()).collect())], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
}
/// Asks for the sign of a company.
pub fn logo(a: &mut App, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: say!("Choose the logo"), name: None, kinds: vec![(say!("Pictures and drawings"), crate::base::ENDS.iter().chain(&app_bring::Kind::ENDS).map(|e| e.to_string()).collect())], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
}

/// Asks for a table of sizes.
pub fn sizes(a: &mut App, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: say!("Choose the table"), name: None, kinds: vec![(say!("Tables"), ["csv", "tsv", "txt"].map(String::from).to_vec())], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
}

/// Asks for music.
pub fn music(a: &mut App, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
    let folder = a.set.folder.clone();
    ask(a, Ask { title: say!("Choose your music"), name: None, kinds: vec![(say!("Music"), SOUNDS.map(String::from).to_vec())], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
}

fn home() -> PathBuf {
    let h = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map_or_else(std::env::temp_dir, PathBuf::from);
    let d = h.join("Documents");
    if d.is_dir() { d } else { h }
}
/// A name nobody has taken.
fn free(p: &Path) -> PathBuf {
    let (stem, end) = (p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), p.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy())));
    (1..).map(|i| if i == 1 { p.to_path_buf() } else { p.with_file_name(format!("{stem} {i}{end}")) }).find(|p| !p.exists()).unwrap_or_else(|| p.to_path_buf())
}

impl App {
    pub fn save_as(&mut self) {
        if self.works.is_empty() { self.tell(say!("Nothing is open"), None); return; }
        let name = format!("{}.{END}", crate::files::safe(if self.file.name.is_empty() { Said::from(&self.works[0].part.name) } else { Said::from(&self.file.name) }));
        save(self, say!("Save as"), Said::from(&name), (say!("Project"), END), |a, p| a.save_to(p));
    }
    pub fn open_dialog(&mut self) {
        let guests = self.maker().map_or(vec![], |m| m.ends());
        let s = |l: &[&str]| l.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
        let folder = self.set.folder.clone();
        let boards = (!self.has_parts()).then(|| vec![(say!("Circuit boards"), guests.clone())]);
        ask(self, Ask { title: say!("Open"), name: None, kinds: boards.unwrap_or_else(|| vec![(say!("Everything it can open"), [s(&[END, "f3d", "f3z", "sldprt", "sldasm", "fcstd", "igs", "iges", "dwg", "3dm", "x_t", "x_b", "sat", "sab", "step", "stp", "p21", "dxf", "svg", "stl", "3mf", "obj", "ply", "dae", "urdf", "sdf", "xml", "png", "jpg", "jpeg", app_board::END]), guests].concat()), (say!("Projects"), s(&[END])), (say!("Circuit boards of KiCad"), s(&[app_board::END])), (say!("Fusion 360"), s(&["f3d", "f3z"])), (say!("SolidWorks"), s(&["sldprt", "sldasm"])), (Said::same("STEP"), s(&["step", "stp", "p21"])), (say!("Robots"), s(&crate::robots::ENDS[..5])), (Said::same("FreeCAD"), s(&["fcstd"])), ("IGES".into(), s(&["igs", "iges"])), (Said::same("Rhino, Parasolid, ACIS"), s(&["3dm", "x_t", "x_b", "xmt_txt", "xmt_bin", "sat", "sab"])), (say!("Meshes"), s(&app_mesh::Kind::ENDS)), (say!("Drawings"), s(&["dxf", "dwg", "svg"]))]), folder: (!folder.is_empty()).then(|| folder.into()) }, |a, p| a.open_path(p));
    }
    /// Asks for another version of what is open, or for what somebody made of it.
    pub fn ask_version(&mut self, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
        let s = |l: &[&str]| l.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
        let folder = self.file.path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)).or_else(|| (!self.set.folder.is_empty()).then(|| self.set.folder.clone().into()));
        ask(self, Ask { title: say!("Compare with"), name: None, kinds: vec![(say!("Parts and assemblies"), s(&[END, "step", "stp", "p21", "f3d", "f3z", "sldprt", "sldasm"])), (say!("Projects"), s(&[END])), ("STEP".into(), s(&["step", "stp", "p21"]))], folder }, then);
    }
    /// Asks for a circuit board and makes a case around it.
    pub fn board_dialog(&mut self) { self.ask_board(|a, p| a.bring_board(p)); }
    /// From the page with all projects, where nothing says that another one is still open.
    pub fn board_project(&mut self) { self.ask_board(|a, p| a.bring_board_to(p, true)); }
    pub fn ask_board(&mut self, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
        let folder = self.set.folder.clone();
        ask(self, Ask { title: say!("Choose a circuit board"), name: None, kinds: vec![(say!("Circuit boards of KiCad"), vec![app_board::END.into()])], folder: (!folder.is_empty()).then(|| folder.into()) }, then);
    }
    pub fn open_folder(&mut self, p: &Path) { self.show_place(p.to_path_buf(), false); }
    /// Opens a page of the web in the browser.
    pub fn open_page(&mut self, url: &str) {
        if self.unseen { return; }
        let u = url.to_string();
        self.worker.later(move |_| { let r = system::show(Path::new(&u), false); move |a: &mut App| if let Err(e) = r { a.tell(&say!("The page cannot be opened: {e}"), Some((say!("Copy its address"), act(move |a| a.clip = Some(u.clone()))))); } });
    }
    /// Opens the folder a file lies in, with the file picked.
    pub fn show_file(&mut self, p: &Path) { self.show_place(p.to_path_buf(), true); }
    fn show_place(&mut self, p: PathBuf, file: bool) {
        if self.unseen { return; }
        self.worker.later(move |_| { let r = system::show(&p, file); move |a: &mut App| if let Err(e) = r { let q = p.clone(); a.tell(&say!("The folder cannot be shown: {e}"), Some((say!("Copy its path"), act(move |a| a.clip = Some(q.to_string_lossy().into_owned()))))); } });
    }
}

/// `file:///a%20b` as a path.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn from_uri(u: &str) -> Option<PathBuf> {
    let s = u.strip_prefix("file://")?;
    let s = &s.as_bytes()[s.find('/')?..];
    let (mut out, mut i) = (vec![], 0);
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    while i < s.len() { if s[i] == b'%' && i + 2 < s.len() && let (Some(a), Some(b)) = (hex(s[i + 1]), hex(s[i + 2])) { out.push(a << 4 | b); i += 3; } else { out.push(s[i]); i += 1; } }
    #[cfg(unix)] { use std::os::unix::ffi::OsStringExt; Some(PathBuf::from(std::ffi::OsString::from_vec(out))) }
    #[cfg(not(unix))] { String::from_utf8(out).ok().map(PathBuf::from) }
}
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn to_uri(p: &Path) -> String {
    let mut s = String::from("file://");
    for b in p.to_string_lossy().bytes() { if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { s.push(b as char); } else { s.push_str(&format!("%{b:02X}")); } }
    s
}

/// The portal that every Linux desktop has, spoken to directly.
#[cfg(target_os = "linux")]
mod system {
    use super::Ask;
    use ecad_say::word;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    const WHO: &str = "org.freedesktop.portal.Desktop";
    const WHERE: &str = "/org/freedesktop/portal/desktop";

    pub fn ask(q: &Ask) -> Result<Option<PathBuf>, String> { portal(q).map_err(|e| e.to_string()) }
    fn portal(q: &Ask) -> zbus::Result<Option<PathBuf>> {
        let c = Connection::session()?;
        let token = format!("cad{}_{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        let me = c.unique_name().map_or(String::new(), |n| n.trim_start_matches(':').replace('.', "_"));
        // the answer is a signal; it has to be listened for before the question is asked
        let request = Proxy::new(&c, WHO, format!("{WHERE}/request/{me}/{token}"), "org.freedesktop.portal.Request")?;
        let mut answers = request.receive_signal("Response")?;
        // the patterns tell capitals apart, people do not
        let glob = |e: &String| format!("*.{}", e.chars().map(|c| if c.is_alphabetic() { format!("[{}{}]", c.to_lowercase(), c.to_uppercase()) } else { c.to_string() }).collect::<String>());
        let kinds: Vec<(String, Vec<(u32, String)>)> = q.kinds.iter().map(|(n, l)| (app_ui::tongue::shown(n), l.iter().map(|e| (0, glob(e))).collect())).collect();
        let mut o: HashMap<&str, Value<'_>> = HashMap::new();
        o.insert("handle_token", Value::from(token.as_str()));
        o.insert("modal", Value::from(true));
        o.insert("filters", Value::from(kinds));
        if let Some(n) = &q.name { o.insert("current_name", Value::from(n.as_str())); }
        if let Some(d) = q.folder.as_ref().filter(|d| d.is_dir()) { let mut b = d.to_string_lossy().into_owned().into_bytes(); b.push(0); o.insert("current_folder", Value::from(b)); }
        let chooser = Proxy::new(&c, WHO, WHERE, "org.freedesktop.portal.FileChooser")?;
        let _: OwnedObjectPath = chooser.call(if q.name.is_some() { "SaveFile" } else { "OpenFile" }, &("", app_ui::tongue::shown(&q.title).as_str(), o))?;
        let Some(m) = answers.next() else { return Ok(None) };
        let (code, mut data): (u32, HashMap<String, OwnedValue>) = m.body().deserialize()?;
        if code != 0 { return Ok(None); }
        let list: Vec<String> = data.remove("uris").and_then(|v| v.try_into().ok()).unwrap_or_default();
        Ok(list.first().and_then(|u| super::from_uri(u)))
    }

    pub fn show(p: &Path, file: bool) -> Result<(), String> {
        if file && picked(p).is_ok() { return Ok(()); }
        let d = if file { p.parent().unwrap_or(p) } else { p };
        let s = Command::new("xdg-open").env_remove(crate::sleeper::HIDE).arg(d).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| e.to_string())?;
        if s.success() { Ok(()) } else { Err(word!("no program for folders answers").to_string()) }
    }
    fn picked(p: &Path) -> zbus::Result<()> {
        let c = Connection::session()?;
        let f = Proxy::new(&c, "org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1")?;
        f.call("ShowItems", &(vec![super::to_uri(p)], ""))
    }
}
#[cfg(not(target_os = "linux"))]
mod system {
    use super::Ask;
    use ecad_say::Said;
    use std::path::{Path, PathBuf};
    /// The one of Windows runs on the thread that asks, that of a Mac on the one of the window. They give nothing when they are cancelled.
    #[cfg(any(windows, target_os = "macos"))]
    pub fn ask(q: &Ask) -> Result<Option<PathBuf>, String> {
        let mut d = rfd::FileDialog::new().set_title(app_ui::tongue::shown(&q.title));
        for (name, ends) in &q.kinds { d = d.add_filter(app_ui::tongue::shown(name), ends); }
        if let Some(f) = q.folder.as_ref().filter(|f| f.is_dir()) { d = d.set_directory(f); }
        Ok(match &q.name { Some(n) => d.set_file_name(n).save_file(), None => d.pick_file() })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn ask(_: &Ask) -> Result<Option<PathBuf>, Said> { Err(ecad_say::say!("it is not built yet for this system")) }
    pub fn show(p: &Path, file: bool) -> Result<(), Said> {
        // the file manager of Windows opens a folder instead of a page whose address has a "?" in it
        if cfg!(windows) && p.to_str().is_some_and(|u| u.starts_with("https://")) { return std::process::Command::new("rundll32").arg("url.dll,FileProtocolHandler").arg(p).spawn().map(|_| ()).map_err(|e| Said::name(e.to_string())); }
        let mut c = std::process::Command::new(if cfg!(windows) { "explorer" } else { "open" });
        if file && cfg!(windows) { c.arg(format!("/select,{}", p.display())); } else if file && cfg!(target_os = "macos") { c.arg("-R").arg(p); } else { c.arg(if file { p.parent().unwrap_or(p) } else { p }); }
        c.spawn().map(|_| ()).map_err(|e| Said::name(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_come_back_from_the_dialog() {
        for p in ["/home/a b/ä 100%.cad", "/x/#1?.step"] { assert_eq!(from_uri(&to_uri(Path::new(p))), Some(PathBuf::from(p))); }
        assert_eq!(from_uri("file://host/a%2"), Some(PathBuf::from("/a%2")));
        assert_eq!(from_uri("https://a/b"), None);
    }
}
