//! Starts the window and watches over it. A driver of a graphics card can end the whole program,
//! so on Linux and Windows the window runs in a process of its own. If it never shows a picture,
//! other ways to draw are tried, and if none works the user is told why.

use ecad_say::{Language, Said, code, say, word};
use crate::recent::own_file;
use crate::window;
use ecad_tell::Letter;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{IsTerminal, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

/// Tells the process of the window which file it makes once there is a picture.
const SHOWN: &str = "ECAD_SHOWN";
/// Asks for the graphics card that needs less power.
const SMALL_CARD: &str = "ECAD_SMALL_CARD";

/// Opens the window and stays until it is closed.
pub fn run(file: Option<PathBuf>, looks_only: bool) -> Result<(), window::Error> {
    let look = looks_only.then(|| OsString::from("--look"));
    let args: Vec<OsString> = look.into_iter().chain(file.clone().map(PathBuf::into)).collect();
    let end = watch(&args).unwrap_or_else(|| window::run(file, looks_only));
    crate::newer::settle(ecad_renew::installed().as_ref(), end, &args)
}

/// Starts this program again with these arguments and watches over it, for any program with this
/// app inside. `None` if the window is to be opened by the caller itself, which then calls
/// [`shown`] at its first picture and asks [`wants_small_card`] before it picks a card.
pub fn watch(args: &[OsString]) -> Option<Result<(), window::Error>> {
    // In a terminal one sees for oneself what is wrong.
    let watch = cfg!(any(target_os = "linux", windows))
        && !is_watched()
        && !std::io::stderr().is_terminal();
    let folder = own_file("start", "XDG_STATE_HOME", ".local/state")
        .filter(|f| watch && std::fs::create_dir_all(f).is_ok())?;
    Some(watched(&folder, args))
}

/// Another process watches over this one, and tells the user what goes wrong.
pub fn is_watched() -> bool {
    std::env::var_os(SHOWN).is_some()
}

pub fn wants_small_card() -> bool {
    std::env::var_os(SMALL_CARD).is_some()
}

/// Called by the window when its first picture is on screen.
pub fn shown() {
    if let Some(file) = std::env::var_os(SHOWN) {
        let _ = File::create(file);
    }
}

/// Written down for the case that something goes wrong later.
pub(crate) fn note(text: &str) {
    if is_watched() {
        eprintln!("{text}");
    }
}

/// Where this program is. If a new version has taken its place, that one.
fn own_program() -> std::io::Result<PathBuf> {
    let own = std::env::current_exe()?;
    let name = own.to_string_lossy();
    Ok(match name.strip_suffix(" (deleted)") {
        Some(path) if !own.exists() => path.into(),
        _ => own,
    })
}

/// Another window is not part of this one: it is watched by itself.
pub(crate) fn another() -> std::io::Result<Command> {
    let mut call = Command::new(own_program()?);
    call.env_remove(SHOWN);
    Ok(call)
}

struct Way {
    name: &'static str,
    set: Option<&'static str>,
    value: &'static str,
    without: &'static [&'static str],
}

fn ways() -> Vec<Way> {
    let has = |name| std::env::var_os(name).is_some_and(|v: std::ffi::OsString| !v.is_empty());
    let way = |name, set, value| Way { name, set, value, without: &[] };
    let mut all = vec![
        way(code("The usual way"), None, ""),
        way(code("The graphics card that needs less power"), Some(SMALL_CARD), "1"),
    ];
    if has("DISPLAY") && (has("WAYLAND_DISPLAY") || has("WAYLAND_SOCKET")) {
        let without = &["WAYLAND_DISPLAY", "WAYLAND_SOCKET"];
        all.push(Way { name: code("X11 instead of Wayland"), set: None, value: "", without });
    }
    if cfg!(windows) {
        all.push(way(code("DirectX instead of Vulkan"), Some("WGPU_BACKEND"), "dx12"));
    }
    all.push(way(code("OpenGL instead of Vulkan"), Some("WGPU_BACKEND"), "gl"));
    all
}

fn watched(folder: &Path, args: &[OsString]) -> Result<(), window::Error> {
    let id = std::process::id();
    let (log, seen) = (folder.join(format!("{id}.log")), folder.join(format!("{id}.shown")));
    let mut tried = String::new();
    let mut result = Ok(());
    for way in ways() {
        let _ = std::fs::remove_file(&seen);
        let mut call = Command::new(own_program()?);
        call.args(args).env(SHOWN, &seen).stderr(File::create(&log)?);
        call.envs(way.set.map(|name| (name, way.value)));
        for name in way.without {
            call.env_remove(name);
        }
        #[cfg(windows)]
        crate::windows::let_come_forward();
        let end = call.status()?;
        if end.success() {
            result = Ok(());
            break;
        }
        let said = std::fs::read(&log).unwrap_or_default();
        let said = last_lines(&String::from_utf8_lossy(&said));
        let _ = write!(tried, "\n{}: {}\n{said}\n", way.name, ending(end));
        if seen.exists() {
            result = Err(word!("Falkonda had to close because of a mistake in it or in the graphics driver. Work that was not saved is offered at the next start.").into());
            break;
        }
        result = Err(word!("Falkonda cannot open its window on this computer.").into());
    }
    let _ = std::fs::remove_file(&log);
    let _ = std::fs::remove_file(&seen);
    result.map_err(|e: window::Error| format!("{e}\n{tried}").into())
}

fn ending(end: ExitStatus) -> String {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&end) {
        return ecad_say::plain!("ended by the system (signal {signal})");
    }
    match end.code() {
        Some(101) => code("stopped by a mistake").to_owned(),
        // Windows gives the reason as a number, such as 0xC0000005 for wrong use of memory.
        Some(code) if cfg!(windows) && code < 0 => ecad_say::plain!("ended by the system ({code:#X})"),
        _ => code("did not work").to_owned(),
    }
}

/// The end of what was said, as that is where the reason is.
fn last_lines(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(12)..].join("\n")
}

/// Writes down what went wrong, to pass it on. Gives the file if it could be made.
pub(crate) fn keep(problem: &str) -> Option<PathBuf> {
    let file = own_file("problem.txt", "XDG_STATE_HOME", ".local/state");
    let text = format!("{}\n\n{}", problem.trim_end(), computer());
    file.filter(|f| {
        f.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok())
            && std::fs::write(f, &text).is_ok()
    })
}

/// The form on GitHub for what went wrong, filled in, and what of it is shown before.
fn letter(problem: &str) -> Letter {
    let mut letter = blank_letter();
    letter.report = Some(ecad_tell::clean(&ecad_tell::shorter(problem)));
    letter
}

/// The form without a story yet.
pub fn blank_letter() -> Letter {
    let computer = computer();
    let (version, system) = computer.split_once('\n').unwrap_or((&computer, ""));
    let version = version.trim_start_matches("Version: ");
    Letter {
        version: format!("{} {version}", crate::NAME),
        system: ecad_tell::clean(system.trim()),
        ..Letter::default()
    }
}

/// Shows what went wrong to someone who has no terminal, keeps it in a file, and asks whether it
/// is to be reported. Only a yes opens the form, and only the person sends it from there.
pub fn report(problem: &str) {
    // Nobody may be listening any more, which must not stop the rest.
    let _ = writeln!(std::io::stderr(), "error: {problem}");
    // The process of the window leaves it to the one that watches.
    if is_watched() || std::io::stderr().is_terminal() {
        return;
    }
    let kept = keep(problem);
    let letter = letter(problem);
    let language = crate::tongue::chosen();
    let mut text = asks(problem, &letter, &language);
    if let Some(f) = &kept {
        let _ = write!(text, "\n\n{}", say!("All of it is on this computer in {}", f.display().to_string()).shown(&language));
    }
    match ask(&text, &language) {
        Some(true) => {
            if let Err(e) = crate::desk::show(Path::new(&letter.link())) {
                let _ = writeln!(std::io::stderr(), "error: {e}");
            }
        }
        Some(false) => {}
        // No program for questions at all.
        None => {
            if let Some(file) = kept {
                let _ = Command::new("xdg-open").arg(file).status();
            }
        }
    }
}

/// What happened, and word for word what a report would say.
fn asks(problem: &str, letter: &Letter, language: &Language) -> String {
    let first = problem.lines().next().unwrap_or_default();
    let asks = say!("Would you like to report it, so that it gets repaired? A form on GitHub opens in the browser with the text below. Nothing is sent before you press the button there, and everybody can read it then.");
    let first = Said::known(first.to_owned());
    let mut text = format!("{}\n\n{}\n", first.shown(language), asks.shown(language));
    for (name, value) in letter.along() {
        let name = match name {
            "Version" => say!("Version"),
            "Computer" => say!("Computer"),
            "Report" => say!("Report"),
            other => Said::known(other),
        };
        let name = name.shown(language);
        let _ = match value.contains('\n') {
            true => write!(text, "\n\n{name}:\n{value}"),
            false => write!(text, "\n{name}: {value}"),
        };
    }
    text
}

/// Yes, no, or no way to ask.
fn ask(text: &str, language: &Language) -> Option<bool> {
    let (yes, no) = (say!("Report it").shown(language).into_owned(), say!("Close").shown(language).into_owned());
    if cfg!(any(windows, target_os = "macos")) {
        let dialog = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error);
        let dialog = dialog.set_title(crate::NAME).set_description(text);
        let said = dialog.set_buttons(rfd::MessageButtons::YesNo).show();
        return Some(said == rfd::MessageDialogResult::Yes);
    }
    let zenity = [
        "--question", "--no-markup", "--width=640", "--title=Falkonda",
        &format!("--ok-label={yes}"), &format!("--cancel-label={no}"), "--text",
    ];
    let kdialog =
        ["--title", crate::NAME, "--yes-label", &yes, "--no-label", &no, "--warningyesno"];
    let mut dialogs = [("zenity", &zenity[..]), ("kdialog", &kdialog[..])];
    if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE")) {
        dialogs.reverse();
    }
    dialogs
        .iter()
        .filter_map(|(program, args)| Command::new(program).args(*args).arg(text).status().ok())
        // Any other number means that it could not ask.
        .find_map(|end| end.code().filter(|c| *c < 2).map(|c| c == 0))
}

/// What one has to know about a computer to find the reason.
#[cfg(windows)]
fn computer() -> String {
    format!("Version: {}\nSystem: {}\n", crate::version(), crate::windows::version())
}

/// What one has to know about a computer to find the reason.
#[cfg(target_os = "macos")]
fn computer() -> String {
    let ask = |program: &str, words: &[&str]| {
        let said = Command::new(program).args(words).output();
        said.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default()
    };
    let system = ask("sw_vers", &["-productVersion"]);
    let chip = ask("sysctl", &["-n", "machdep.cpu.brand_string"]);
    format!("Version: {}\nSystem: macOS {system}\nComputer: {chip}\n", crate::version())
}

/// What one has to know about a computer to find the reason.
#[cfg(not(any(windows, target_os = "macos")))]
fn computer() -> String {
    let read = |f: &str| std::fs::read_to_string(f).unwrap_or_default();
    let system = read("/etc/os-release");
    let system = system.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("Linux");
    let var = |name| std::env::var(name).unwrap_or_else(|_| "unknown".to_owned());
    let mut out = format!(
        "Version: {}\nSystem: {}\nDesktop: {}, {}\n",
        crate::version(),
        system.trim_matches('"'),
        var("XDG_CURRENT_DESKTOP"),
        var("XDG_SESSION_TYPE"),
    );
    for card in std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
        let device = card.path().join("device");
        let name = card.file_name().to_string_lossy().into_owned();
        if name.starts_with("card") && !name.contains('-') {
            let driver = std::fs::read_link(device.join("driver")).unwrap_or_default();
            let driver = driver.file_name().unwrap_or_default().to_string_lossy();
            let _ = writeln!(out, "Graphics card: driver {driver}");
        }
    }
    if let Some(line) = read("/proc/driver/nvidia/version").lines().next() {
        let _ = writeln!(out, "{line}");
    }
    out
}
