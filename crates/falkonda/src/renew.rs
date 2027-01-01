//! New versions of this program: where they come from, where it is installed, and what the CAD app shows of them. The
//! work is done by `ecad-renew` of the board app.
//!
//! It asks without showing who it is, as anybody may once the releases are public. Only where GitHub refuses that, the sign-in of
//! its own program `gh` is used. It is then asked for each time, kept nowhere, and given to nobody but GitHub.
use app::renew::{Renewal, Step, Tidings};
use ecad_app::install::data_folder;
use ecad_renew as engine;
use ecad_renew::{GITHUB, Place, Release, Source, Version, Way, plain};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

pub const PAGE: &str = "https://github.com/falkonda/falkonda/releases/latest";
pub const FROM: Source = Source { server: GITHUB, repository: "falkonda/falkonda", file: if cfg!(windows) { ("Falkonda-Setup", ".exe") } else { ("falkonda-linux", ".tar.xz") }, key: Some(key), signers: ecad_renew::signed::SIGNERS };
/// What of its folder makes up a version. All of it changes together.
const PARTS: [&str; 3] = [crate::install::PROGRAM, crate::install::BESIDE, crate::install::LICENCES];

/// The sign-in of this computer.
fn key() -> Option<String> {
    let given = ["GH_TOKEN", "GITHUB_TOKEN"].into_iter().filter_map(|n| std::env::var(n).ok()).find(|v| !v.is_empty());
    given.or_else(|| {
        let ask = |p: &Path| Command::new(p).args(["auth", "token", "--hostname", "github.com"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok().filter(|o| o.status.success());
        // a program started from a menu may not know the folders of a terminal
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let all = [PathBuf::from("gh"), home.join(".local/bin/gh"), "/home/linuxbrew/.linuxbrew/bin/gh".into(), "/snap/bin/gh".into(), "/usr/local/bin/gh".into()];
        let said = String::from_utf8(all.iter().find_map(|p| ask(p))?.stdout).ok()?;
        Some(said.trim().to_string()).filter(|s| !s.is_empty())
    })
}

/// Where this program is installed, if this process is the installed one.
pub fn installed() -> Option<Place> {
    let now = Version::parse(env!("CARGO_PKG_VERSION"))?;
    if cfg!(windows) {
        let own = std::env::current_exe().ok()?;
        // the command is one folder further down
        let home = own.ancestors().skip(1).take(2).find(|f| f.join("unins000.exe").is_file())?.to_owned();
        return Some(Place { home, program: "Falkonda.exe", parts: &["Falkonda.exe", "cad-exchange.exe", "bin/ecad.exe"], now, way: Way::Setup });
    }
    if !cfg!(target_os = "linux") { return None; }
    let place = Place { home: data_folder()?.join(crate::install::HOME), program: crate::install::PROGRAM, parts: &PARTS, now, way: Way::Folder };
    place.is_here().then_some(place)
}
/// `ecad upgrade`, for all of this program.
pub fn command(options: &[&str]) -> Result<(), String> {
    let place = installed();
    // what was here before may have been the app for circuit boards alone
    if options == ["--back"] && place.as_ref().is_some_and(|p| p.before().is_none()) && let Some(done) = crate::install::back_to_board_app() {
        println!("this is Falkonda {} again", done?);
        return Ok(());
    }
    ecad_cli::upgrade::upgrade(options, env!("CARGO_PKG_VERSION"), &FROM, place, PAGE).map_err(|e| e.to_string())
}

/// What the engine says where GitHub knows of no version.
const NONE: &str = "There is no version";

pub struct Renews {
    it: engine::Renewal,
    /// What the disk said at this step.
    known: Option<(engine::Step, Tidings)>,
    /// The other version opens at the end, with this file.
    open: Option<Option<PathBuf>>,
}
impl Renews {
    pub fn begin(alone: bool, ring: Arc<dyn Fn() + Send + Sync>) -> Option<Self> { Some(Self::at(FROM, installed()?, alone, ring)) }
    fn at(from: Source, place: Place, alone: bool, ring: Arc<dyn Fn() + Send + Sync>) -> Self { Self { it: engine::Renewal::new(from, place, alone, ring), known: None, open: None } }
}
fn notes(r: &Release) -> (String, Vec<String>) { (r.version.to_string(), plain(&r.notes)) }

impl Renewal for Renews {
    fn tidings(&mut self) -> Tidings {
        let step = self.it.step();
        if let Some((s, t)) = &self.known && *s == step { return t.clone(); }
        let new = match &step { engine::Step::Found(r) | engine::Step::Coming(r, _) | engine::Step::Ready(r) => Some(r.clone()), _ => None };
        let v = || new.as_ref().map_or(String::new(), |r| r.version.to_string());
        let shown = match &step {
            engine::Step::Quiet => Step::Quiet, engine::Step::Looking => Step::Looking, engine::Step::Newest => Step::Newest,
            engine::Step::Found(_) => Step::Found(v()), engine::Step::Coming(_, s) => Step::Coming(v(), *s), engine::Step::Ready(_) => Step::Ready(v()),
            // a version for testers is ahead of the first one that is out: nothing is wrong then
            engine::Step::Failed { why, .. } if why.starts_with(NONE) => Step::Newest,
            engine::Step::Failed { why, .. } => Step::Failed(why.clone()),
        };
        let place = &self.it.place;
        let t = Tidings { step: shown, size: new.as_ref().map_or(0, |r| (r.bytes / 1_000_000).max(1)), looked: self.it.looked(), before: place.before().map(|v| v.to_string()), left: self.it.left().map(|v| v.to_string()), notes: new.or_else(|| place.news()).as_ref().map(notes) };
        self.known = Some((step, t.clone()));
        t
    }
    fn look(&mut self) { self.it.look(); }
    fn fetch(&mut self) { self.it.fetch(); }
    fn alone(&mut self, on: bool) { self.it.looks_alone(on); }
    fn install(&mut self, back: bool, open: Option<&Path>) -> Result<(), ecad_say::Said> {
        if back { self.it.place.go_back(true) } else { self.it.install(open) }.map_err(|e| ecad_say::Said::known(e.to_string()))?;
        // the installer of Windows opens the new version itself, and cannot replace a program that runs
        if back || self.it.place.way == Way::Folder { self.open = Some(open.map(Path::to_path_buf)); }
        Ok(())
    }
    fn end(&mut self) {
        let Some(file) = self.open.take() else { return };
        let file: Vec<_> = file.iter().map(|f| f.as_os_str()).collect();
        if let Err(e) = self.it.place.open(&file) { ecad_app::start::report(&format!("The other version could not be opened: {e}")); }
    }
    fn shown(&mut self) { self.it.shown(); }
    fn greeting(&mut self) -> Option<String> { self.it.greeting() }
    fn page(&self) -> &'static str { PAGE }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn what_the_window_shows_is_what_there_is() {
        let home = std::env::temp_dir().join(format!("falkonda-renew-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("before")).unwrap();
        for (f, t) in [("falkonda", "now"), ("before/falkonda", "before"), ("before/version", "0.1.0")] { std::fs::write(home.join(f), t).unwrap(); }
        let place = Place { home: home.clone(), program: "falkonda", parts: &PARTS, now: Version::parse("0.2.0").unwrap(), way: Way::Folder };
        let mut r = Renews::at(FROM, place, false, Arc::new(|| {}));
        let t = r.tidings();
        assert_eq!((t.step, t.before, t.looked, t.notes), (Step::Quiet, Some("0.1.0".into()), None, None));
        // there is nothing to install, and nothing opens then
        assert!(r.install(false, None).is_err() && r.open.is_none());
        std::fs::remove_dir_all(home).unwrap();
    }
}
