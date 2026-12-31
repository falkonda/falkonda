//! Puts the program into the menu of a Linux desktop, for one user and without a password. The two programs it takes the
//! place of stay installed: their entries are only hidden, and come back when this one is removed.
use app::set::Uses;
use ecad_app::install::{COMMAND, command_folder, data_folder};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Everything of this program lies in one folder below the data of programs. Settings and projects are elsewhere, where the
/// two programs from before have them, so both know the same ones.
pub(crate) const HOME: &str = "falkonda";
pub(crate) const PROGRAM: &str = "falkonda";
/// Beside the program in the download: opens Fusion 360 and SolidWorks, and the licences.
pub(crate) const BESIDE: &str = "cad-exchange";
pub(crate) const LICENCES: &str = "licences";
const ENTRY: &str = "applications/falkonda.desktop";
const FILES: [(&str, &str); 2] = [("icons/hicolor/scalable/apps/falkonda.svg", include_str!("../linux/falkonda.svg")), ("mime/packages/falkonda.xml", include_str!("../linux/falkonda.xml"))];
/// The entries of the two programs from before, and what an own one is called while it is hidden.
const BEFORE: [&str; 2] = ["applications/ecad-app.desktop", "applications/cad-app.desktop"];
const ASIDE: &str = "before-falkonda";
/// Hides an entry that belongs to the whole computer.
const HIDDEN: &str = "[Desktop Entry]\nType=Application\nName=Falkonda, one of the two programs before\nExec=true\nNoDisplay=true\nX-Falkonda=hides\n";

fn quoted(p: &Path) -> String {
    // first the rules for arguments, then those for all values
    let mut out = String::from("\"");
    for c in p.to_string_lossy().chars() { match c { '"' | '`' | '$' => out.extend(['\\', '\\', c]), '\\' => out.push_str("\\\\\\\\"), '%' => out.push_str("%%"), c => out.push(c) } }
    out + "\""
}
/// The logo is named with its whole path: by its name alone it is not found while the list of icons that a desktop keeps is older.
/// `before` says whether one of the two programs from before is there to go back to.
fn entry(program: &Path, logo: &Path, before: bool) -> String {
    let (p, logo) = (quoted(program), logo.to_string_lossy().replace('\\', "\\\\"));
    let remove = if before { "Go back to the two programs before" } else { "Remove Falkonda" };
    format!("[Desktop Entry]
Type=Application
Name=Falkonda
GenericName=Circuit boards and 3D parts
Comment=Design circuit boards, the cases around them and any other part
Exec={p} %f
Icon={logo}
Terminal=false
StartupNotify=true
StartupWMClass=falkonda
Categories=Development;Electronics;Graphics;Engineering;3DGraphics;
Keywords=Falkonda;ecad;pcb;kicad;schematic;board;circuit;electronics;CAD;3D;model;part;case;enclosure;sketch;STEP;Fusion;F3D;SolidWorks;SLDPRT;STL;3MF;print;
MimeType=application/x-kicad-project;application/x-kicad-schematic;application/x-kicad-pcb;application/x-cad-app;model/step;application/step;application/x-fusion360-design;application/x-solidworks-part;application/x-solidworks-assembly;
Actions=remove;

[Desktop Action remove]
Name={remove}
Exec={p} --remove
")
}

/// All files of the program, each written beside the old one first: that may be running, or the disk may be full, and then all
/// of them stay as they were. And the version before may be kept as another name of the same file, so it is never written over.
fn copy(files: &[(PathBuf, PathBuf)]) -> io::Result<()> {
    let new = |to: &Path| { let mut n = to.as_os_str().to_owned(); n.push(".new"); PathBuf::from(n) };
    let done = files.iter().try_for_each(|(from, to)| {
        if let Some(f) = to.parent() { std::fs::create_dir_all(f)?; }
        std::fs::copy(from, new(to)).map(|_| ())
    }).and_then(|()| files.iter().try_for_each(|(_, to)| std::fs::rename(new(to), to)));
    if done.is_err() { for (_, to) in files { let _ = std::fs::remove_file(new(to)); } }
    done
}
fn all_in(from: &Path, to: &Path) -> io::Result<Vec<(PathBuf, PathBuf)>> {
    let mut l = vec![];
    for f in std::fs::read_dir(from)? { let f = f?; let to = to.join(f.file_name()); if f.file_type()?.is_dir() { l.extend(all_in(&f.path(), &to)?); } else { l.push((f.path(), to)); } }
    Ok(l)
}
/// What went wrong with the files, in words that help.
fn why(e: &io::Error, data: &Path, size: u64) -> String {
    match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => format!("Falkonda could not be installed: the disk is full. It needs {} MB free in {}, also where an older version is replaced.", size.div_ceil(1_000_000), data.display()),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => format!("Falkonda could not be installed: nothing may be written to {}. The folder belongs to somebody else, or its disk is read-only.", data.display()),
        _ => format!("Falkonda could not be installed in {}: {e}", data.display()),
    }
}
fn size(program: &Path) -> u64 { [Some(program.to_path_buf()), program.parent().map(|p| p.join(BESIDE))].into_iter().flatten().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum() }
fn gone(p: &Path) -> io::Result<()> { match std::fs::remove_file(p) { Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e), _ => Ok(()) } }

/// Installs `program`, with what lies beside it, below `data`. The command `ecad` in `commands` leads here from then on, unless
/// something else has that name. `shared` are the folders with the menu entries of the whole computer.
fn put(program: &Path, data: &Path, commands: Option<&Path>, shared: &[PathBuf]) -> io::Result<PathBuf> {
    let home = data.join(HOME);
    let to = home.join(PROGRAM);
    std::fs::create_dir_all(&home)?;
    // a double click may start it twice: the second one waits
    let _alone = std::fs::File::open(&home).and_then(|f| f.lock().map(|()| f));
    let (there, moves) = (to.is_file(), is_from_board_app(program, data));
    // who has this program already gets its new versions from there, and this one may be an older one
    if !(there && moves) && std::fs::canonicalize(program).ok() != std::fs::canonicalize(&to).ok() {
        let from = program.parent().unwrap_or(Path::new("."));
        let mut files = vec![];
        if from.join(BESIDE).is_file() { files.push((from.join(BESIDE), home.join(BESIDE))); }
        if from.join(LICENCES).is_dir() { files.extend(all_in(&from.join(LICENCES), &home.join(LICENCES))?); }
        files.push((program.into(), to.clone()));
        copy(&files)?;
    }
    let before = BEFORE.iter().any(|b| data.join(b).is_file() || data.join(b).with_extension(ASIDE).is_file() || shared.iter().any(|s| s.join(b).is_file()));
    for (f, text) in FILES.into_iter().chain([(ENTRY, &entry(&to, &data.join(FILES[0].0), before)[..])]) {
        let f = data.join(f);
        std::fs::create_dir_all(f.parent().unwrap_or(data))?;
        std::fs::write(f, text)?;
    }
    for b in BEFORE {
        let own = data.join(b);
        if std::fs::read_to_string(&own).is_ok_and(|t| t == HIDDEN) { continue; }
        if own.is_file() { std::fs::rename(&own, own.with_extension(ASIDE))?; }
        if own.with_extension(ASIDE).is_file() || shared.iter().any(|s| s.join(b).is_file()) { std::fs::write(&own, HIDDEN)?; }
    }
    if let Some(c) = commands { lead(&c.join(COMMAND), &to, data)?; }
    if there { crate::chosen::leave(&home, Uses::Unsaid)?; }
    if moves {
        if !there { crate::chosen::leave(&home, Uses::Boards)?; }
        stand_in(&old_board(data), &to)?;
    }
    Ok(to)
}
/// The app for circuit boards alone has fetched this program as its own new version. It lies in the folder for that then.
fn is_from_board_app(program: &Path, data: &Path) -> bool {
    let next = std::fs::canonicalize(data.join("ecad/next"));
    next.is_ok_and(|n| std::fs::canonicalize(program).is_ok_and(|p| p.starts_with(n)))
}
/// The board app opens its own path again once this is done, and so may an entry somebody made. Both lead here from now on.
/// The version before stays in the folder `before` beside it, where that app has put it.
fn stand_in(old: &Path, to: &Path) -> io::Result<()> {
    let new = old.with_extension("new");
    gone(&new)?;
    #[cfg(unix)] std::os::unix::fs::symlink(to, &new)?;
    #[cfg(not(unix))] let _ = to;
    std::fs::rename(&new, old)
}
/// Whether the board app was replaced by this program, as `stand_in` does it.
fn stands_in(data: &Path) -> bool { std::fs::read_link(old_board(data)).is_ok_and(|p| p == data.join(HOME).join(PROGRAM)) }
/// The board app that this program has taken the place of, as long as it is kept.
fn replaced() -> Option<ecad_renew::Place> {
    let data = data_folder().filter(|d| stands_in(d))?;
    let now = ecad_renew::Version::parse(env!("CARGO_PKG_VERSION"))?;
    Some(ecad_renew::Place { home: data.join("ecad"), program: "ecad-app", parts: &["ecad-app"], now, way: ecad_renew::Way::Folder })
}
/// The same if this is the first start after that. If this program shows no window then, that one comes back.
pub fn just_replaced() -> Option<ecad_renew::Place> { replaced().filter(ecad_renew::Place::is_proving) }
/// Goes back to the board app, if that is what was here before. Gives its version.
pub fn back_to_board_app() -> Option<Result<ecad_renew::Version, String>> {
    let old = replaced().filter(|p| p.before().is_some())?;
    Some(old.go_back(true).map_err(|e| e.to_string()).and_then(|v| remove().map(|()| v)))
}
/// Where the board app from before is.
fn old_board(data: &Path) -> PathBuf { data.join("ecad/ecad-app") }
/// Lets the command lead to a program, if it is one of ours or not there yet.
fn lead(link: &Path, to: &Path, data: &Path) -> io::Result<()> {
    match std::fs::read_link(link) {
        Ok(p) if p == old_board(data) || p == data.join(HOME).join(PROGRAM) => std::fs::remove_file(link)?,
        Ok(_) => return Ok(()),
        // something that is no link stays
        Err(_) if std::fs::symlink_metadata(link).is_ok() => return Ok(()),
        Err(_) => {}
    }
    if let Some(d) = link.parent() { std::fs::create_dir_all(d)?; }
    #[cfg(unix)] std::os::unix::fs::symlink(to, link)?;
    #[cfg(not(unix))] let _ = to;
    Ok(())
}
/// Takes away what `put` made, and nothing else. The programs from before are as they were.
fn take(data: &Path, commands: Option<&Path>) -> io::Result<()> {
    if stands_in(data) {
        gone(&old_board(data))?;
        let kept = data.join("ecad/before/ecad-app");
        if kept.is_file() { copy(&[(kept, old_board(data))])?; }
    }
    for b in BEFORE {
        let own = data.join(b);
        // that program has installed itself again
        if own.is_file() && std::fs::read_to_string(&own).is_ok_and(|t| t != HIDDEN) { gone(&own.with_extension(ASIDE))?; }
        if std::fs::read_to_string(&own).is_ok_and(|t| t == HIDDEN) { std::fs::remove_file(&own)?; }
        if own.with_extension(ASIDE).is_file() && !own.exists() { std::fs::rename(own.with_extension(ASIDE), &own)?; }
    }
    if let Some(c) = commands {
        let link = c.join(COMMAND);
        if std::fs::read_link(&link).is_ok_and(|p| p == data.join(HOME).join(PROGRAM)) {
            std::fs::remove_file(&link)?;
            if old_board(data).is_file() { lead(&link, &old_board(data), data)?; }
        }
    }
    for f in FILES.map(|f| f.0).into_iter().chain([ENTRY]) { gone(&data.join(f))?; }
    let home = data.join(HOME);
    for f in [PROGRAM, BESIDE, crate::chosen::FILE] { gone(&home.join(f))?; }
    if home.join(LICENCES).is_dir() { std::fs::remove_dir_all(home.join(LICENCES))?; }
    ecad_renew::Place::forget(&home).map_err(io::Error::other)?;
    // only if nothing else is in it
    let _ = std::fs::remove_dir(home);
    Ok(())
}
/// Desktops keep lists of the entries. Most notice a change themselves, so these tools may be missing.
fn refresh(data: &Path) {
    for (tool, folder) in [("update-mime-database", "mime"), ("update-desktop-database", "applications")] { let _ = Command::new(tool).arg(data.join(folder)).stdout(Stdio::null()).stderr(Stdio::null()).status(); }
    // other entries name icons without a path, so that list is brought up to date too
    let icons = data.join("icons/hicolor");
    if icons.join("icon-theme.cache").is_file() {
        for tool in ["gtk-update-icon-cache", "gtk4-update-icon-cache"] { if Command::new(tool).args(["-f", "-t", "-q"]).arg(&icons).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) { break; } }
    } else if let Ok(f) = std::fs::File::open(&icons) { let _ = f.set_modified(std::time::SystemTime::now()); }
}
fn shared() -> Vec<PathBuf> { std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into()).split(':').map(PathBuf::from).collect() }

/// Under such a name a double click is enough.
pub fn is_installer(p: &Path) -> bool { cfg!(target_os = "linux") && p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("install")) }
pub fn install() -> Result<PathBuf, String> {
    if !cfg!(target_os = "linux") { return Err("only Linux has this menu".into()); }
    let data = data_folder().ok_or("there is no home folder")?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let to = put(&me, &data, command_folder().as_deref(), &shared()).map_err(|e| why(&e, &data, size(&me)))?;
    refresh(&data);
    Ok(to)
}
pub fn remove() -> Result<(), String> {
    let data = data_folder().ok_or("there is no home folder")?;
    take(&data, command_folder().as_deref()).map_err(|e| format!("Falkonda could not be removed: {e}"))?;
    refresh(&data);
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Drop for Tmp { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    fn write(p: &Path, t: &str) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, t).unwrap(); }
    fn read(p: &Path) -> String { std::fs::read_to_string(p).unwrap_or_default() }
    /// A home with the board app in it, and a computer with the CAD app.
    fn home(name: &str) -> (Tmp, PathBuf, PathBuf, PathBuf) {
        let t = Tmp(std::env::temp_dir().join(format!("falkonda-install-{name}-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&t.0);
        let (data, bin, usr) = (t.0.join("a b/share"), t.0.join("bin"), t.0.join("usr"));
        write(&data.join("ecad/ecad-app"), "old board app");
        write(&data.join(BEFORE[0]), "old entry");
        write(&usr.join(BEFORE[1]), "entry of the CAD app");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(data.join("ecad/ecad-app"), bin.join("ecad")).unwrap();
        for (f, s) in [("new/Install Falkonda", "both"), ("new/cad-exchange", "exchange"), ("new/licences/kernel/NOTICE", "notice")] { write(&t.0.join(f), s); }
        (t, data, bin, usr)
    }

    /// A double click starts it twice, and a file that cannot be written leaves the version that is there whole.
    #[test]
    fn twice_at_once_and_half_a_new_one() {
        let (t, data, bin, usr) = home("twice");
        let all = |l: &[&str]| { for (f, s) in ["new/Install Falkonda", "new/cad-exchange", "new/licences/kernel/NOTICE"].iter().zip(l) { write(&t.0.join(f), s); } };
        let put = || put(&t.0.join("new/Install Falkonda"), &data, Some(&bin), std::slice::from_ref(&usr));
        std::thread::scope(|s| { for h in (0..8).map(|_| s.spawn(put)).collect::<Vec<_>>() { h.join().unwrap().unwrap(); } });
        let now = || (read(&data.join("falkonda/falkonda")), read(&data.join("falkonda/cad-exchange")));
        assert_eq!(now(), ("both".into(), "exchange".into()));
        all(&["both 2", "exchange 2", "notice 2"]);
        // something stands where the last file is written first
        std::fs::create_dir_all(data.join("falkonda/falkonda.new")).unwrap();
        assert!(put().is_err());
        assert_eq!(now(), ("both".into(), "exchange".into()));
        assert!(!data.join("falkonda/cad-exchange.new").exists());
        std::fs::remove_dir(data.join("falkonda/falkonda.new")).unwrap();
        put().unwrap();
        assert_eq!(now(), ("both 2".into(), "exchange 2".into()));
        assert!(why(&io::ErrorKind::StorageFull.into(), &data, 543_947_536).contains("544 MB free"));
    }
    #[test]
    fn both_programs_from_before_step_back_and_return() {
        let (t, data, bin, usr) = home("back");
        let put = || put(&t.0.join("new/Install Falkonda"), &data, Some(&bin), std::slice::from_ref(&usr)).unwrap();
        let to = put();
        assert_eq!((read(&to), read(&data.join("falkonda/cad-exchange")), read(&data.join("falkonda/licences/kernel/NOTICE"))), ("both".into(), "exchange".into(), "notice".into()));
        assert!(read(&data.join(ENTRY)).contains("a b/share/falkonda/falkonda\" %f"));
        let logo = data.join(FILES[0].0);
        assert!(read(&logo).contains("<svg") && read(&data.join(ENTRY)).contains(&format!("\nIcon={}\n", logo.display())));
        assert!(BEFORE.iter().all(|b| read(&data.join(b)) == HIDDEN));
        assert_eq!(std::fs::read_link(bin.join("ecad")).unwrap(), to);
        assert_eq!(read(&data.join("ecad/ecad-app")), "old board app");
        // a second time, as for a newer one, changes nothing about that
        put();
        take(&data, Some(&bin)).unwrap();
        assert_eq!((read(&data.join(BEFORE[0])), data.join(BEFORE[1]).exists()), ("old entry".into(), false));
        assert_eq!(std::fs::read_link(bin.join("ecad")).unwrap(), data.join("ecad/ecad-app"));
        assert!(!data.join("falkonda").exists() && !data.join(ENTRY).exists());
    }
    #[test]
    fn who_never_had_them_is_not_told_to_go_back() {
        let (t, data, bin, _) = home("new");
        std::fs::remove_file(data.join(BEFORE[0])).unwrap();
        for _ in 0..2 {
            put(&t.0.join("new/Install Falkonda"), &data, Some(&bin), &[]).unwrap();
            assert!(read(&data.join(ENTRY)).contains("\nName=Remove Falkonda\n") && !data.join(BEFORE[0]).exists());
        }
    }
    #[test]
    fn what_belongs_to_somebody_else_stays() {
        let (t, data, bin, _) = home("else");
        std::fs::remove_file(bin.join("ecad")).unwrap();
        write(&bin.join("ecad"), "another program");
        put(&t.0.join("new/Install Falkonda"), &data, Some(&bin), &[]).unwrap();
        // there was no CAD app, so there is nothing to hide
        assert!(!data.join(BEFORE[1]).exists());
        write(&data.join("falkonda/mine.txt"), "mine");
        take(&data, Some(&bin)).unwrap();
        assert_eq!((read(&bin.join("ecad")), read(&data.join("falkonda/mine.txt"))), ("another program".into(), "mine".into()));
    }
    #[test]
    fn the_board_app_can_take_it_as_its_own_new_version() {
        let (t, data, bin, usr) = home("moves");
        let chosen = || crate::chosen::read(&data.join("falkonda"));
        // as `ecad-renew` lays it out
        write(&data.join("ecad/before/ecad-app"), "old board app");
        for (f, s) in [("Install Falkonda", "both"), ("cad-exchange", "exchange")] { write(&data.join("ecad/next/unpacked/falkonda-0.8.0-linux").join(f), s); }
        let come = data.join("ecad/next/unpacked/falkonda-0.8.0-linux/Install Falkonda");
        let to = put(&come, &data, Some(&bin), std::slice::from_ref(&usr)).unwrap();
        assert_eq!((read(&to), read(&data.join("falkonda/cad-exchange")), chosen()), ("both".into(), "exchange".into(), Some(Uses::Boards)));
        // that app opens its own path afterwards
        assert_eq!(std::fs::canonicalize(data.join("ecad/ecad-app")).unwrap(), std::fs::canonicalize(&to).unwrap());
        assert_eq!((read(&data.join(BEFORE[0])), std::fs::read_link(bin.join("ecad")).unwrap()), (HIDDEN.into(), to.clone()));
        // a newer one that is there already stays, and so does what it shows
        std::fs::write(&to, "newer").unwrap();
        put(&come, &data, Some(&bin), std::slice::from_ref(&usr)).unwrap();
        assert_eq!((read(&to), chosen()), ("newer".into(), Some(Uses::Unsaid)));
        // and the way back
        take(&data, Some(&bin)).unwrap();
        assert!(!data.join("ecad/ecad-app").is_symlink() && !data.join("falkonda").exists());
        assert_eq!((read(&data.join("ecad/ecad-app")), read(&data.join(BEFORE[0]))), ("old board app".into(), "old entry".into()));
        assert_eq!(std::fs::read_link(bin.join("ecad")).unwrap(), data.join("ecad/ecad-app"));
        drop(t);
    }
    #[test]
    fn a_new_version_keeps_what_shows_and_a_first_one_asks() {
        let (t, data, bin, _) = home("shows");
        let put = || put(&t.0.join("new/Install Falkonda"), &data, Some(&bin), &[]).unwrap();
        let chosen = || crate::chosen::read(&data.join("falkonda"));
        put();
        assert_eq!(chosen(), None);
        put();
        assert_eq!(chosen(), Some(Uses::Unsaid));
    }
}
