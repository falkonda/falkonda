//! Where a design finds its symbols and the pages below it.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// How deep and how many files are looked at.
const DEEPEST: usize = 5;
const MOST: usize = 30_000;

/// What the files beside a design say: `gafrc` and the like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    /// Folders with symbols. The later ones go first.
    pub symbols: Vec<PathBuf>,
    pub pages: Vec<PathBuf>,
    /// Whether pages below keep their names for themselves. `None` if nothing is said.
    pub own_names: Option<bool>,
    pub own_references: Option<bool>,
}

pub struct Places {
    /// Where the design is.
    pub folder: Option<PathBuf>,
    pub said: Said,
    beside: OnceCell<HashMap<String, PathBuf>>,
    installed: OnceCell<HashMap<String, PathBuf>>,
}

/// The words of a file in Scheme, as far as they matter: each form with its first text.
fn forms(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let mut quoted = false;
        let end = line.char_indices().find(|(_, c)| {
            quoted ^= *c == '"';
            *c == ';' && !quoted
        });
        let line = &line[..end.map_or(line.len(), |e| e.0)];
        for form in line.split('(').skip(1) {
            let word = form.split(|c: char| c.is_whitespace() || c == ')' || c == '"').next().unwrap_or_default();
            out.push((word.to_owned(), form.split('"').nth(1).unwrap_or_default().to_owned()));
        }
    }
    out
}

fn home() -> Option<PathBuf> {
    ["HOME", "USERPROFILE"].iter().find_map(env::var_os).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// A path as these files write it.
fn place(folder: &Path, path: &str) -> PathBuf {
    let mut path = path.to_owned();
    for (from, to) in [("${HOME}", home()), ("$HOME", home()), ("~", home())] {
        if let (Some(to), true) = (to, path.starts_with(from)) {
            path = format!("{}{}", to.display(), &path[from.len()..]);
        }
    }
    folder.join(path)
}

impl Said {
    fn read(&mut self, folder: &Path) {
        for name in ["gafrc", "gschemrc", "gnetlistrc"] {
            let Ok(data) = fs::read(folder.join(name)) else { continue };
            for (word, what) in forms(&crate::letters(&data)) {
                let is_on = !matches!(what.as_str(), "disabled" | "no" | "false");
                match word.as_str() {
                    "component-library" | "component-library-search" if !what.is_empty() => self.symbols.push(place(folder, &what)),
                    "source-library" | "source-library-search" if !what.is_empty() => self.pages.push(place(folder, &what)),
                    "hierarchy-netname-mangle" => self.own_names = Some(is_on),
                    "hierarchy-uref-mangle" => self.own_references = Some(is_on),
                    _ => {}
                }
            }
        }
        for name in ["lepton.conf", "geda.conf"] {
            let Ok(data) = fs::read(folder.join(name)) else { continue };
            for line in crate::letters(&data).lines() {
                let Some((word, what)) = line.split_once('=') else { continue };
                match word.trim() {
                    "mangle-netname-attribute" => self.own_names = Some(what.trim() != "false"),
                    "mangle-refdes-attribute" => self.own_references = Some(what.trim() != "false"),
                    _ => {}
                }
            }
        }
    }
}

/// All symbols below a folder. What is there already stays.
fn look(folder: &Path, depth: usize, left: &mut usize, out: &mut HashMap<String, PathBuf>) {
    let all = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok);
    let mut all: Vec<PathBuf> = all.map(|f| f.path()).collect();
    all.sort();
    let mut below = Vec::new();
    for p in all {
        if *left == 0 {
            return;
        }
        *left -= 1;
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if let Some(name) = name.strip_suffix(".sym") {
            out.entry(name.to_owned()).or_insert(p);
        } else if depth > 0 && !name.starts_with('.') && !name.contains('.') && p.is_dir() {
            below.push(p);
        }
    }
    below.iter().for_each(|p| look(p, depth - 1, left, out));
}

/// The folders in which gEDA, its descendants and their users keep symbols.
fn installed() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(own) = env::var_os("GEDADATA") {
        out.push(PathBuf::from(own).join("sym"));
    }
    if let Some(home) = home() {
        out.extend([".gEDA/sym", ".gEDA/symbols", ".local/share/lepton-eda/sym", "gaf/gschem-sym", "gaf/symbols", "geda/symbols"].map(|p| home.join(p)));
    }
    for base in ["/usr/share", "/usr/local/share", "/opt/homebrew/share", "/opt/local/share", "/usr/local/geda/share", "C:/gEDA/share"] {
        out.extend(["lepton-eda/sym", "gEDA/sym", "geda/sym"].map(|p| Path::new(base).join(p)));
    }
    out
}

impl Places {
    pub fn new(folder: Option<&Path>) -> Places {
        let mut said = Said::default();
        if let Some(home) = home() {
            said.read(&home.join(".gEDA"));
            said.read(&home.join(".config/lepton-eda"));
        }
        folder.into_iter().for_each(|f| said.read(f));
        Places { folder: folder.map(Path::to_owned), said, beside: OnceCell::new(), installed: OnceCell::new() }
    }

    fn beside(&self) -> &HashMap<String, PathBuf> {
        self.beside.get_or_init(|| {
            let mut out = HashMap::new();
            let mut left = MOST;
            for p in self.said.symbols.iter().rev() {
                look(p, DEEPEST, &mut left, &mut out);
            }
            if let Some(folder) = &self.folder {
                look(folder, DEEPEST, &mut left, &mut out);
                // Schematics can have a folder of their own beside that of the symbols.
                let above = dunce::canonicalize(folder).ok().and_then(|f| f.parent().map(Path::to_owned));
                let is_all = |p: &Path| p.parent().is_none() || Some(p) == home().as_deref() || p == env::temp_dir();
                if let Some(above) = above.filter(|p| !is_all(p)) {
                    look(&above, 2, &mut left.min(3_000), &mut out);
                }
            }
            out
        })
    }

    /// The symbol with this name, and whether it came with the design.
    pub fn symbol(&self, name: &str) -> Option<(Vec<u8>, bool)> {
        if let Some(data) = self.beside().get(name).and_then(|p| fs::read(p).ok()) {
            return Some((data, true));
        }
        let all = self.installed.get_or_init(|| {
            let mut out = HashMap::new();
            installed().iter().for_each(|p| look(p, DEEPEST, &mut MOST.clone(), &mut out));
            out
        });
        Some((fs::read(all.get(name)?).ok()?, false))
    }

    /// A page by its name.
    pub fn page(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(self.page_file(name)?).ok()
    }

    pub fn page_file(&self, name: &str) -> Option<PathBuf> {
        let own = self.folder.as_ref()?;
        // Below the folder of the design, or where its files say, and nowhere else.
        let name = Path::new(name).file_name().filter(|_| name.contains("..") || Path::new(name).is_absolute()).map_or(Path::new(name), Path::new);
        let folders = self.said.pages.iter().rev().chain([own]);
        folders.flat_map(|f| [f.join(name), f.join(name.file_name().unwrap_or_default())]).find(|p| p.is_file())
    }
}

/// The pages that belong together: what the file of `gsch2pcb` for this design says, or those in a
/// row such as `amp_1.sch` and `amp_2.sch`. The given one is among them.
pub fn pages(folder: &Path, own: &str) -> Option<(Vec<String>, bool)> {
    let all = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok);
    let mut names: Vec<String> = all.filter_map(|f| f.file_name().into_string().ok()).collect();
    names.sort();
    for name in &names {
        let is_project = !name.contains('.') || [".prj", ".project", ".gsch2pcb", ".g2p"].iter().any(|e| name.ends_with(e));
        let path = folder.join(name);
        if !is_project || !fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() < 100_000) {
            continue;
        }
        let text = fs::read(path).map(|d| crate::letters(&d)).unwrap_or_default();
        let said = text.lines().filter_map(|l| l.trim().strip_prefix("schematics")).filter(|l| l.starts_with([' ', '\t']));
        let files: Vec<String> = said.flat_map(|l| l.split_whitespace().map(|f| f.trim_start_matches("./").to_owned())).collect();
        if files.len() > 1 && files.iter().any(|f| f == own) {
            return Some((files, true));
        }
    }
    let row = |name: &str| {
        let stem = name.strip_suffix(".sch")?;
        let start = stem.trim_end_matches(|c: char| c.is_ascii_digit());
        let number: u32 = stem[start.len()..].parse().ok()?;
        Some((start.to_owned(), number))
    };
    let (start, _) = row(own)?;
    let mut found: Vec<(u32, String)> = names.iter().filter_map(|n| row(n).filter(|r| r.0 == start).map(|r| (r.1, n.clone()))).collect();
    found.sort();
    (found.len() > 1).then(|| (found.into_iter().map(|f| f.1).collect(), false))
}
