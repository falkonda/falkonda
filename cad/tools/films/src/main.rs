//! The films of the guides, taken anew by one command: `films PROGRAM [--draft] [--jobs 2] [NAME...]`.
//!
//! `docs/guide/scenes.txt` says what happens in each, with the words of `--do` (`cad-app --help`). PROGRAM is Falkonda or `cad-app`
//! alone. A film becomes three files in `docs/guide/images`: `NAME.mp4` for the website, `NAME.webp` for GitHub, which plays no films,
//! and `NAME-still.webp`, its first picture. With `--draft` it is small and quick, and what comes out is one sheet with nine pictures of it
//! in `target/films`, to look at before the long run. Needs `ffmpeg`.
mod moving;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, exit};

type Any<T> = Result<T, String>;

struct Scene { name: String, lines: Vec<String> }

/// `[name]` begins a film, `(name)` a piece that `use name` puts in. `#` begins a remark.
fn read(text: &str) -> Any<Vec<Scene>> {
    let (mut scenes, mut pieces, mut now): (Vec<Scene>, HashMap<String, Vec<String>>, Option<String>) = (vec![], HashMap::new(), None);
    for (n, l) in text.lines().enumerate() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') { continue; }
        if let Some(s) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) { scenes.push(Scene { name: s.into(), lines: vec![] }); now = None; continue; }
        if let Some(s) = l.strip_prefix('(').and_then(|l| l.strip_suffix(')')) { pieces.insert(s.into(), vec![]); now = Some(s.into()); continue; }
        let mut out = vec![];
        for l in l.split(';').map(str::trim).filter(|l| !l.is_empty()) {
            match l.strip_prefix("use ") { Some(p) => out.extend(pieces.get(p).ok_or_else(|| format!("line {}: no piece ({p})", n + 1))?.iter().cloned()), None => out.push(l.to_string()) }
        }
        match &now { Some(p) => pieces.get_mut(p).unwrap().extend(out), None => scenes.last_mut().ok_or_else(|| format!("line {}: before any name", n + 1))?.lines.extend(out) }
    }
    Ok(scenes)
}

fn ffmpeg(args: &[&str]) -> Any<()> {
    let o = Command::new("ffmpeg").args(["-v", "error", "-y"]).args(args).output().map_err(|e| format!("ffmpeg: {e}"))?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}
fn text(p: &Path) -> String { p.display().to_string() }

struct Run { program: PathBuf, guide: PathBuf, work: PathBuf, draft: bool }

impl Run {
    fn film(&self, s: &Scene) -> Any<String> {
        let flat = s.name.replace('/', "-");
        let room = self.work.join(&flat);
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(&room).map_err(|e| e.to_string())?;
        let raw = room.join("raw.mp4");
        // The window is 1200 x 750 of its own units and always larger than the film, so that what the camera goes near to stays sharp.
        let (size, scale) = if self.draft { ("1440x900", "1.2") } else { ("2880x1800", "2.4") };
        let mut script: Vec<String> = vec![];
        for l in &s.lines {
            match l.split_once(' ').unwrap_or((l, "")) {
                ("film", "") => script.extend(["lens 1440x900".into(), format!("rec {}", text(&raw))]),
                // the program saves as it goes, so it gets a copy
                ("file", f) => {
                    let from = self.guide.join("scenes").join(f);
                    let to = room.join(from.file_name().ok_or("file wants a name")?);
                    std::fs::copy(&from, &to).map_err(|e| format!("{}: {e}", text(&from)))?;
                    script.extend([format!("open {}", text(&to)), "wait 900".into()]);
                }
                // what the next file wants to find in its folder, such as the board of an assembly
                ("beside", f) => {
                    let from = self.guide.join("scenes").join(f);
                    std::fs::copy(&from, room.join(from.file_name().ok_or("beside wants a name")?)).map_err(|e| format!("{}: {e}", text(&from)))?;
                }
                ("shot", f) => script.push(format!("shot {}", text(&self.work.join(f)))),
                _ => script.push(l.clone()),
            }
        }
        script.push("stop".into());
        let mut c = Command::new(&self.program);
        for (k, v) in [("CAD_HOME", "h"), ("XDG_STATE_HOME", "s"), ("XDG_DATA_HOME", "d"), ("XDG_CONFIG_HOME", "c"), ("XDG_CACHE_HOME", "k")] {
            std::fs::create_dir_all(room.join(v)).map_err(|e| e.to_string())?;
            c.env(k, room.join(v));
        }
        let o = c.args(["--dark", "--size", size, "--scale", scale, "--do", &script.join(";")]).current_dir(&room).output().map_err(|e| format!("{}: {e}", text(&self.program)))?;
        let said = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        if !o.status.success() { return Err(said.trim().to_string()); }
        let long = seconds(&raw)?;
        let words = said.lines().filter(|l| !l.is_empty()).map(|l| format!("\n    {l}")).collect::<String>();
        if self.draft {
            let sheet = self.work.join(format!("{flat}.png"));
            ffmpeg(&["-i", &text(&raw), "-vf", &format!("fps={:.4},scale=640:-1,tile=3x3:padding=6:color=0x888888", 9.0 / long), "-frames:v", "1", &text(&sheet)])?;
            return Ok(format!("{long:.1} s, {}{words}", text(&sheet)));
        }
        let to = self.guide.join("images").join(&s.name);
        std::fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        let to = text(&to);
        // no larger than half a megabyte if that still looks clean
        for fine in ["24", "26", "28"] {
            ffmpeg(&["-i", &text(&raw), "-c:v", "libx264", "-preset", "slow", "-crf", fine, "-pix_fmt", "yuv420p", "-tune", "animation", "-movflags", "+faststart", "-an", &format!("{to}.mp4")])?;
            if weight(&format!("{to}.mp4")) < 500 { break; }
        }
        let frames = room.join("frames");
        std::fs::create_dir_all(&frames).map_err(|e| e.to_string())?;
        ffmpeg(&["-i", &text(&raw), "-vf", "fps=12,scale=960:-2:flags=lanczos", &text(&frames.join("%05d.png"))])?;
        ffmpeg(&["-i", &text(&raw), "-frames:v", "1", "-c:v", "libwebp", "-quality", "82", &format!("{to}-still.webp")])?;
        let mut files: Vec<PathBuf> = std::fs::read_dir(&frames).map_err(|e| e.to_string())?.filter_map(|f| Some(f.ok()?.path())).collect();
        files.sort();
        let shots = files.par_iter().map(|f| image::open(f).map(|i| i.to_rgb8()).map_err(|e| e.to_string())).collect::<Any<Vec<_>>>()?;
        std::fs::write(format!("{to}.webp"), moving::webp(&shots, 83, 55.0)).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir_all(&frames);
        Ok(format!("{long:.1} s, film {} kB, for GitHub {} kB{words}", weight(&format!("{to}.mp4")), weight(&format!("{to}.webp"))))
    }
}
fn weight(p: &str) -> u64 { std::fs::metadata(p).map_or(0, |m| m.len() / 1000) }
fn seconds(p: &Path) -> Any<f64> {
    let o = Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", &text(p)]).output().map_err(|e| format!("ffprobe: {e}"))?;
    String::from_utf8_lossy(&o.stdout).trim().parse().map_err(|_| "nothing was filmed: is there a line \"film\"?".into())
}

fn main() {
    let (mut draft, mut jobs, mut rest) = (false, 2, vec![]);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() { match a.as_str() { "--draft" => draft = true, "--jobs" => jobs = args.next().and_then(|n| n.parse().ok()).unwrap_or(2), _ => rest.push(a) } }
    if rest.is_empty() { eprintln!("films PROGRAM [--draft] [--jobs 2] [NAME...]"); exit(2); }
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let program = std::path::absolute(rest.remove(0)).unwrap();
    let run = Run { program, guide: here.join("../../docs/guide").canonicalize().unwrap(), work: here.join("target/films"), draft };
    std::fs::create_dir_all(&run.work).unwrap();
    let all = match std::fs::read_to_string(run.guide.join("scenes.txt")).map_err(|e| e.to_string()).and_then(|t| read(&t)) { Ok(s) => s, Err(e) => { eprintln!("scenes.txt: {e}"); exit(1) } };
    // a name, or how a name begins: "sketches/" takes all of them
    let these: Vec<Scene> = all.into_iter().filter(|s| rest.is_empty() || rest.iter().any(|r| *r == s.name || r.ends_with('/') && s.name.starts_with(r.as_str()))).collect();
    if these.is_empty() { eprintln!("no such film"); exit(1); }
    let bad = rayon::ThreadPoolBuilder::new().num_threads(jobs).build().unwrap().install(|| these.par_iter().with_max_len(1).filter(|s| match run.film(s) {
        Ok(w) => { println!("{}: {w}", s.name); false }
        Err(e) => { println!("{} FAILED: {e}", s.name); true }
    }).count());
    if bad > 0 { println!("{bad} of {} failed", these.len()); exit(1); }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pieces_go_where_they_are_used() {
        let s = super::read("# words\n(part)\nfile a.cad\n\n[x/one]\nuse part; film\ntap Hole; hold 200\n[two]\nfilm\n").unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].name.as_str(), s[0].lines.join("|")), ("x/one", "file a.cad|film|tap Hole|hold 200".to_string()));
        assert!(super::read("[a]\nuse nothing").is_err() && super::read("tap Hole").is_err());
    }
}
