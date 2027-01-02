//! Xacro: a robot written with parameters and pieces that repeat, from which a URDF is made. Most robots of ROS come like that.
use ecad_say::{Said, say};
use std::any::Any;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use xacro_rs::XacroProcessor;
use xacro_rs::extensions::ExtensionHandler;

/// Finds the package that a file asks for in the folders above it, by its folder or by the name in its `package.xml`. The computer
/// needs no ROS for that.
struct Find { file: RefCell<PathBuf>, first: PathBuf }
impl ExtensionHandler for Find {
    fn resolve(&self, word: &str, raw: &str) -> Result<Option<String>, Box<dyn std::error::Error>> {
        let name = raw.trim();
        match word {
            "find" => {}
            "env" => return std::env::var(name).map(Some).map_err(|_| say!("it asks for {name} of the computer, and that is not set").english().into()),
            "optenv" => { let (k, or) = name.split_once(char::is_whitespace).unwrap_or((name, "")); return Ok(Some(std::env::var(k).unwrap_or_else(|_| or.trim().into()))); }
            _ => return Ok(None),
        }
        let near = self.file.borrow().clone();
        match [&near, &self.first].into_iter().find_map(|f| package(name, f)) { Some(p) => Ok(Some(p.to_string_lossy().into_owned())), None => Err(say!("the folder {name} is not there. Get it too, and put it beside the one of this robot").english().into()) }
    }
    fn on_file_change(&self, f: Option<&Path>) { if let Some(f) = f { *self.file.borrow_mut() = f.to_path_buf(); } }
    fn as_any(&self) -> &dyn Any { self }
}
fn is(dir: &Path, name: &str) -> bool {
    dir.is_dir() && (dir.file_name().is_some_and(|n| n == name) || std::fs::read_to_string(dir.join("package.xml")).ok().and_then(|t| Some(t.split_once("<name>")?.1.split_once("</name>")?.0.trim() == name)).unwrap_or(false))
}
fn package(name: &str, near: &Path) -> Option<PathBuf> {
    if name.is_empty() || name.contains(['/', '\\']) || name == ".." { return None; }
    let near = std::path::absolute(near).ok()?;
    let mut roots: Vec<PathBuf> = near.ancestors().skip(1).map(Path::to_path_buf).collect();
    if let Some(d) = roots.iter().find(|d| is(d, name)) { return Some(d.clone()); }
    if let Some(p) = roots.iter().map(|r| r.join(name)).find(|p| p.is_dir()) { return Some(p); }
    for v in ["ROS_PACKAGE_PATH", "AMENT_PREFIX_PATH"] { if let Some(p) = std::env::var_os(v) { roots.extend(std::env::split_paths(&p).flat_map(|p| [p.join("share"), p])); } }
    // a folder that was called otherwise when it was fetched. Only near, as looking everywhere takes long
    roots.iter().map(|r| r.join(name)).find(|p| p.is_dir()).or_else(|| roots.iter().take(4).filter_map(|r| std::fs::read_dir(r).ok()).flat_map(|l| l.flatten().take(500).map(|e| e.path())).find(|p| is(p, name)))
}

/// Makes the URDF, as a text.
pub fn cook(path: &Path) -> Result<String, Said> {
    let find = Find { file: RefCell::new(path.to_path_buf()), first: path.to_path_buf() };
    let p = XacroProcessor::builder().clear_extensions().with_extension(Box::new(find)).with_compat_all().with_ros_yaml_units().build();
    p.run(path).map_err(|e| {
        let t = e.to_string();
        match t.lines().find(|l| !l.trim().is_empty()) { Some(l) => say!("its recipe (xacro) does not work out: {}", l.trim()), None => say!("its recipe (xacro) does not work out") }
    })
}
