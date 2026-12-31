//! `cargo run -p xtask --features pictures -- pictures BOARDS [NAME...]`: the pictures and films of the user guide, made anew from
//! `docs/pictures/scenes.txt`, so that they still show the window as it is after a change of its look.
//!
//! `BOARDS` is a folder with the projects that the scenes name. It needs `cargo build --release -p ecad-app --example shot`
//! first, and `ffmpeg` in the PATH, and itself `--features pictures`. A scene is a line with a name in brackets, the board, the size of the window and which
//! piece of it shows, all in points, then lines with steps for the example `shot`. A line `film` among them begins a film.
//! Every picture is 1440 pixels wide, and a film is `NAME.mp4`, with `NAME-still.webp` until it plays and the moving
//! `NAME.webp` for GitHub, which plays no films. `still 7` takes the still from second 7 instead of the end. `pictures film FILE NAME` makes
//! the three files out of a film that was recorded elsewhere.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

type Outcome<T> = Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Debug, PartialEq)]
struct Scene {
    name: String,
    /// A file below the folder of boards, or `-` for the start screen.
    board: String,
    window: [u32; 2],
    /// The piece that shows: left, top, width, height.
    piece: [u32; 4],
    /// What happens before the film, or all of it for a picture.
    before: Vec<String>,
    film: Option<Vec<String>>,
    /// From which second of the film the picture is that shows until it plays, if not the last one.
    still: Option<String>,
}

/// Pixels of the window for each point, before the picture is made smaller.
const SCALE: u32 = 2;
/// The width of every picture, and the size of every film.
const WIDTH: u32 = 1440;
const FILM: [u32; 2] = [960, 600];

pub fn make(root: &Path, args: &[&str]) -> Outcome<()> {
    if let ["film", made, name] = args {
        return film(Path::new(made), &root.join("docs/pictures").join(name), None);
    }
    let [boards, names @ ..] = args else { return Err("usage: xtask pictures BOARDS [NAME...]".into()) };
    let boards = dunce::canonicalize(boards)?;
    let folder = root.join("docs/pictures");
    let all = scenes(&fs::read_to_string(folder.join("scenes.txt"))?)?;
    if let Some(name) = names.iter().find(|n| all.iter().all(|s| s.name != **n)) {
        return Err(format!("there is no scene {name}").into());
    }
    let wanted: Vec<&Scene> = all.iter().filter(|s| names.is_empty() || names.contains(&s.name.as_str())).collect();
    let (next, wrong) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    // Each one draws on several cores already.
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                while let Some(scene) = wanted.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match take(root, &boards, &folder, scene) {
                        Ok(()) => println!("{}", scene.name),
                        Err(e) => wrong.lock().expect("no thread broke").push(format!("{}: {e}", scene.name)),
                    }
                }
            });
        }
    });
    let wrong = wrong.into_inner()?;
    if wrong.is_empty() { Ok(()) } else { Err(wrong.join("\n").into()) }
}

fn scenes(text: &str) -> Outcome<Vec<Scene>> {
    let mut all: Vec<Scene> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some((name, rest)) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
            let words: Vec<&str> = rest.split_whitespace().collect();
            let [board, window, piece] = words[..] else { return Err(format!("{name}: board, window and piece").into()) };
            let window = numbers(window, 'x')?;
            let piece = numbers(piece, ',')?;
            let &[w, h] = &window[..] else { return Err(format!("{name}: a window has two sizes").into()) };
            let piece = match piece[..] {
                [x, y] => [x, y, FILM[0], FILM[1]],
                [x, y, w, h] => [x, y, w, h],
                _ => return Err(format!("{name}: a piece has two or four numbers").into()),
            };
            if piece[0] + piece[2] > w || piece[1] + piece[3] > h {
                return Err(format!("{name}: the piece is larger than the window").into());
            }
            let (name, board) = (name.to_owned(), board.to_owned());
            all.push(Scene { name, board, window: [w, h], piece, before: Vec::new(), film: None, still: None });
            continue;
        }
        let scene = all.last_mut().ok_or("a step before the first scene")?;
        if line == "film" {
            scene.film = Some(Vec::new());
        } else if let Some(second) = line.strip_prefix("still ") {
            scene.still = Some(second.to_owned());
        } else {
            scene.film.as_mut().unwrap_or(&mut scene.before).extend(steps(line));
        }
    }
    Ok(all)
}

/// The words of a line. What stands in quotes is one.
fn steps(line: &str) -> Vec<String> {
    let parts = line.split('"').enumerate();
    parts.flat_map(|(i, p)| if i % 2 == 1 { vec![p.to_owned()] } else { p.split_whitespace().map(str::to_owned).collect() }).collect()
}

fn numbers(text: &str, between: char) -> Outcome<Vec<u32>> {
    text.split(between).map(|n| n.parse().map_err(|_| format!("{n} is no number").into())).collect()
}

fn take(root: &Path, boards: &Path, folder: &Path, scene: &Scene) -> Outcome<()> {
    let room = std::env::temp_dir().join(format!("falkonda-pictures-{}-{}", std::process::id(), scene.name));
    let _ = fs::remove_dir_all(&room);
    fs::create_dir_all(&room)?;
    let made = room.join(if scene.film.is_some() { "film.mkv" } else { "picture.png" });
    // A copy, as some scenes save.
    let board = if scene.board == "-" {
        PathBuf::from("-")
    } else {
        let project = Path::new(&scene.board).components().next().ok_or("a board lies in a folder")?;
        copy(&boards.join(project), &room.join(project))?;
        room.join(&scene.board)
    };
    let [x, y, w, h] = scene.piece;
    let mut shot = Command::new(root.join("target/release/examples/shot"));
    // Nobody's own settings and projects.
    for (name, to) in [("XDG_STATE_HOME", "state"), ("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("ECAD_HOME", "home")] {
        fs::create_dir_all(room.join(to))?;
        shot.env(name, room.join(to));
    }
    // What a remark is signed with.
    let git = room.join("gitconfig");
    fs::write(&git, "[user]\n\tname = Sam\n")?;
    shot.env("GIT_CONFIG_GLOBAL", git).env_remove("GIT_AUTHOR_NAME");
    shot.current_dir(&room).arg(board).args(scene.window.map(|v| (v * SCALE).to_string())).arg(SCALE.to_string());
    shot.args(["wait", "1"]).args(&scene.before);
    if let Some(steps) = &scene.film {
        shot.arg("film").arg(&made).args([x, y, w, h].map(|v| v.to_string())).args(steps).arg("cut");
    } else {
        shot.arg("save").arg(&made);
    }
    run(&mut shot)?;

    let to = folder.join(&scene.name);
    if scene.film.is_some() {
        film(&made, &to, scene.still.as_deref())?;
    } else {
        let smaller = format!("crop={}:{}:{}:{},{}", w * SCALE, h * SCALE, x * SCALE, y * SCALE, smaller());
        ffmpeg(&[], &made, &smaller, &STILL, &to.with_extension("webp"))?;
    }
    fs::remove_dir_all(&room)?;
    Ok(())
}

const STILL: [&str; 6] = ["-frames:v", "1", "-c:v", "libwebp", "-quality", "86"];

fn smaller() -> String {
    format!("scale={WIDTH}:-2:flags=lanczos")
}

fn ffmpeg(from: &[&str], made: &Path, filter: &str, more: &[&str], to: &Path) -> Outcome<()> {
    run(Command::new("ffmpeg").args(["-y", "-loglevel", "error"]).args(from).arg("-i").arg(made).args(["-vf", filter]).args(more).arg(to))
}

/// The three files of a film, out of one that was recorded: here, or elsewhere, such as in a browser.
fn film(made: &Path, to: &Path, still: Option<&str>) -> Outcome<()> {
    let film = ["-c:v", "libx264", "-preset", "veryslow", "-crf", "24", "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-an"];
    ffmpeg(&[], made, &smaller(), &film, &to.with_extension("mp4"))?;
    // It stands at its end until it plays: that is what the page is about.
    let from = still.map_or(["-sseof", "-0.12"], |second| ["-ss", second]);
    let name = to.file_name().ok_or("a film has a name")?.to_string_lossy();
    ffmpeg(&from, made, &smaller(), &STILL, &to.with_file_name(format!("{name}-still.webp")))?;
    let frames = std::env::temp_dir().join(format!("falkonda-frames-{}-{name}", std::process::id()));
    fs::create_dir_all(&frames)?;
    ffmpeg(&[], made, "fps=12,scale=960:-2:flags=lanczos", &[], &frames.join("%05d.png"))?;
    fs::write(to.with_extension("webp"), moving(&frames)?)?;
    fs::remove_dir_all(&frames)?;
    Ok(())
}

#[cfg(feature = "pictures")]
fn moving(frames: &Path) -> Outcome<Vec<u8>> {
    crate::moving::make(frames, 1000 / 12, 1500, 68.0)
}

#[cfg(not(feature = "pictures"))]
fn moving(_: &Path) -> Outcome<Vec<u8>> {
    Err("films need `--features pictures`".into())
}

fn copy(from: &Path, to: &Path) -> Outcome<()> {
    fs::create_dir_all(to)?;
    for file in fs::read_dir(from)? {
        let file = file?;
        if file.file_type()?.is_dir() {
            copy(&file.path(), &to.join(file.file_name()))?;
        } else {
            fs::copy(file.path(), to.join(file.file_name()))?;
        }
    }
    Ok(())
}

fn run(command: &mut Command) -> Outcome<()> {
    let out = command.output().map_err(|e| format!("{}: {e}", command.get_program().to_string_lossy()))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_owned().into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_is_read() {
        let all = scenes("# words\n[a] x/x.kicad_pcb 1280x800 160,100\nbutton \"Route all\" wait 1\nfilm\nclick\nstill 0.5\n[b] - 960x600 0,0,480,300\n").unwrap();
        assert_eq!(all[0].before, ["button", "Route all", "wait", "1"]);
        assert_eq!((all[0].piece, all[0].film.as_deref()), ([160, 100, 960, 600], Some(&["click".to_owned()][..])));
        assert_eq!(all[0].still.as_deref(), Some("0.5"));
        assert_eq!((all[1].piece, &all[1].film), ([0, 0, 480, 300], &None));
        assert!(scenes("[a] - 960x600 10,0").is_err());
    }

/// The scenes that the repository has can be read, and all they make is there.
    #[test]
    fn every_scene_has_its_picture() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/pictures");
        for scene in scenes(&fs::read_to_string(folder.join("scenes.txt")).unwrap()).unwrap() {
            let ends: &[&str] = if scene.film.is_some() { &[".mp4", ".webp", "-still.webp"] } else { &[".webp"] };
            for end in ends {
                assert!(folder.join(format!("{}{end}", scene.name)).exists(), "{}{end}", scene.name);
            }
        }
    }
}
