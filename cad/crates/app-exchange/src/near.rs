//! The files that an assembly names. SolidWorks writes down where they were on the computer it was saved on, so they are looked
//! for around the assembly: at the same end of the path in its folder and in those around it, then by name alone.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// How far up the folders around the assembly are looked at, and how many entries at most, so that an assembly in a folder with
/// everything in it does not keep anyone waiting.
const UP: usize = 3;
const MOST: usize = 30_000;
const DEEP: usize = 8;

pub struct Near { dir: PathBuf, around: OnceLock<HashMap<String, Vec<PathBuf>>> }

/// Windows does not tell large letters from small ones, nor do files that come from there.
fn small(s: &str) -> String { s.to_lowercase() }
fn pieces(named: &str) -> Vec<String> { named.split(['/', '\\']).filter(|p| !p.is_empty() && *p != "." && *p != "..").map(small).collect() }
fn end_of(p: &Path) -> Vec<String> { p.components().map(|c| small(&c.as_os_str().to_string_lossy())).collect() }

impl Near {
    pub fn new(assembly: &Path) -> Self {
        let dir = assembly.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        Self { dir: dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf()), around: OnceLock::new() }
    }
    /// Where a file is that the assembly names. Of several with that name the one whose folders fit best, then the nearest.
    pub fn find(&self, named: &str) -> Option<PathBuf> {
        let l = pieces(named);
        let step = |d: &Path, n: &str| std::fs::read_dir(d).ok()?.flatten().find(|e| small(&e.file_name().to_string_lossy()) == n).map(|e| e.path());
        let below = |d: &Path, n: usize| l[l.len() - n..].iter().try_fold(d.to_path_buf(), |d, p| step(&d, p)).filter(|p| p.is_file());
        // Beside the assembly: that is where nearly all are.
        if let Some(p) = (1..=l.len()).find_map(|n| below(&self.dir, n)) { return Some(p); }
        let fits = |p: &Path| end_of(p).iter().rev().zip(l.iter().rev()).take_while(|(a, b)| a == b).count();
        let far = |p: &Path| (self.dir.components().count() - p.components().zip(self.dir.components()).take_while(|(a, b)| a == b).count(), p.components().count());
        self.around.get_or_init(|| around(&self.dir)).get(l.last()?)?.iter().min_by_key(|p| (std::cmp::Reverse(fits(p)), far(p), p.to_path_buf())).cloned()
    }
    /// The folder of a file as seen from the assembly, if it is not below it.
    pub fn from_elsewhere(&self, p: &Path) -> Option<String> { (!p.starts_with(&self.dir)).then(|| p.parent().and_then(Path::file_name).map_or_else(String::new, |n| n.to_string_lossy().into_owned())) }
}

/// The parts and assemblies in the folders around `dir`, by name. It goes up only as far as there still are any, and never to
/// the folder of a person or of the whole computer.
fn around(dir: &Path) -> HashMap<String, Vec<PathBuf>> {
    let mut out: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let mut left = MOST;
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).and_then(|h| h.canonicalize().ok());
    let mut seen: Option<&Path> = None;
    for top in dir.ancestors().take(UP + 1) {
        if top.parent().is_none() || home.as_deref().is_some_and(|h| h.starts_with(top)) { break; }
        let mut open = vec![(top.to_path_buf(), 0)];
        while let Some((d, deep)) = open.pop() {
            let Ok(l) = std::fs::read_dir(&d) else { continue };
            for e in l.flatten() {
                if left == 0 { return out; }
                left -= 1;
                let (p, name) = (e.path(), small(&e.file_name().to_string_lossy()));
                // (links are not followed: they can lead round in circles)
                let Ok(t) = e.file_type() else { continue };
                if t.is_dir() { if deep < DEEP && seen != Some(&*p) && !name.starts_with('.') { open.push((p, deep + 1)); } }
                else if name.ends_with(".sldprt") || name.ends_with(".sldasm") { out.entry(name).or_default().push(p); }
            }
        }
        seen = Some(top);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_part_is_found_around_the_assembly() {
        let top = std::env::temp_dir().join(format!("falkonda-near-{}", std::process::id()));
        let put = |p: &str| { let p = top.join(p); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, "").unwrap(); };
        for p in ["work/robot/all/Robot.SLDASM", "work/robot/all/Arm.SLDPRT", "work/robot/parts/Leg.sldprt", "work/robot/parts/old/Foot.SLDPRT", "work/robot/parts/new/Foot.SLDPRT", "work/robot/all/deep/er/Hand.SLDPRT", "work/robot/parts/Arm.SLDPRT"] { put(p); }
        let n = Near::new(&top.join("work/robot/all/Robot.SLDASM"));
        let at = |s: &str| n.find(s).map(|p| p.strip_prefix(top.canonicalize().unwrap()).unwrap().to_string_lossy().replace('\\', "/"));
        assert_eq!(at("C:\\Users\\x\\Arm.sldprt").unwrap(), "work/robot/all/Arm.SLDPRT");
        assert_eq!(at("D:\\cad\\parts\\Leg.SLDPRT").unwrap(), "work/robot/parts/Leg.sldprt");
        assert_eq!(at("D:\\cad\\parts\\new\\Foot.SLDPRT").unwrap(), "work/robot/parts/new/Foot.SLDPRT");
        assert_eq!(at("Hand.SLDPRT").unwrap(), "work/robot/all/deep/er/Hand.SLDPRT");
        assert_eq!(at("Tail.SLDPRT"), None);
        assert_eq!(n.from_elsewhere(&n.find("Leg.SLDPRT").unwrap()).unwrap(), "parts");
        assert_eq!(n.from_elsewhere(&n.find("Hand.SLDPRT").unwrap()), None);
        std::fs::remove_dir_all(&top).unwrap();
    }
}
