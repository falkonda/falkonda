//! What a person has set up once: looks, steering, speed. Kept in one small text file.
use ecad_say::{Said, say};
use app_draw::Power;
use app_doc::tree::{Node, Save, word};
use app_doc::{choice, record};
use std::path::{Path, PathBuf};

choice! { #[derive(Copy, Eq)] pub enum Shade { /** As the computer is set. */ Auto = "auto", Light = "light", Dark = "dark" } }
// which half of the program shows, see `uses.rs`
choice! { #[derive(Copy, Eq)] pub enum Uses { /** Nobody was asked yet, so all of it does. */ Unsaid = "unsaid", Both = "both", Parts = "parts", Boards = "boards" } }
// whether parts that run into each other are orange in the view
choice! { #[derive(Copy, Eq, Default)] pub enum Clash { #[default] /** Unless so many do that nothing else could be seen. */ Auto = "auto", On = "on", Off = "off" } }
choice! { #[derive(Copy, Eq)] pub enum Steer { Fusion = "fusion", Own = "own", SolidWorks = "solidworks", Onshape = "onshape", FreeCad = "freecad", Blender = "blender" } }
choice! { #[derive(Copy, Eq)] pub enum Card { /** The faster one, unless it sleeps: waking it takes two seconds. Written as "fast", which is what everybody had before there was a choice of three. */ Auto = "fast", /** Always the faster one. */ Fast = "always-fast", /** The one that uses less power. */ Thrifty = "thrifty" } }

record! {
    pub struct Settings {
        pub shade: Shade = Shade::Auto,
        pub uses: Uses = Uses::Unsaid,
        pub steer: Steer = Steer::Fusion,
        pub clash: Clash = Clash::Auto,
        pub card: Card = Card::Auto,
        /// How many threads build parts. 0 means all.
        pub cores: u32 = 0,
        /// Realistic pictures are rendered on the graphics card, if there is one that can.
        pub shiny: bool = true,
        /// How large everything is, on top of what the screen asks for.
        pub scale: f64 = 1.0,
        /// The window fills the screen: at the very first start, and later if it did when it was closed.
        pub full: bool = true,
        /// Tools that were moved to another key, in the order it was done: the name of the tool and the key.
        pub keys: Vec<(String, String)> = vec![],
        pub hints: bool = true,
        pub calm: bool = false,
        /// The Tab key goes through the whole window instead of hiding the panels beside a part.
        pub walk: bool = false,
        /// Videos play without their sound on the page.
        pub film_quiet: bool = false,
        /// New versions of the program are looked for and fetched by itself, if it can do that.
        pub renew: bool = true,
        /// Darker words and lines that stand out.
        pub clear: bool = false,
        /// What the last export was: for whom, how fine, and whether it was laid on its best side. And the folder used last.
        pub export: String = "print".to_string(),
        /// The kind of file a robot was last written as.
        pub robot: String = "urdf".to_string(),
        pub fine: u32 = 1,
        pub lay: bool = true,
        /// Whether a page for the browser has the exact shape, and names.
        pub page_exact: bool = true, pub page_names: bool = true, pub page_notes: bool = true,
        pub folder: String = String::new(),
        /// What new drawings begin with: who draws, and third angle as in America.
        pub drawn_by: String = String::new(),
        pub third: bool = false,
        /// And whether their sizes are in inches, and whether the other unit stands behind them.
        pub inches: bool = false,
        pub both: bool = false,
        /// The template of a company for new drawings, by its name in the folder. Empty for none.
        pub template: String = String::new(),
        /// The rules of a company for new drawings, by their name in the folder. Empty for none.
        pub rules: String = String::new(),
        /// Materials of one's own, each with all its numbers.
        pub materials: Vec<String> = vec![],
        /// Bend tables of the workshop, each as the text of its file.
        pub charts: Vec<String> = vec![],
        /// Pictures and films: how much longer they took the last time than was thought, for each kind.
        pub paces: Vec<(String, f64)> = vec![],
        /// The printer and the filament used last, what a kilogram of each costs by money and filament, and the money itself, as INR.
        pub printer: String = String::new(),
        pub filament: String = String::new(),
        /// The machine that milled last.
        pub mill: String = String::new(),
        pub prices: Vec<(String, f64)> = vec![],
        pub money: String = String::new(),
        /// What small prints have found: printer, filament and what it is, and the number.
        pub found: Vec<(String, f64)> = vec![],
        /// Where printers were reached: which one, and its address with its key after a space.
        pub links: Vec<(String, String)> = vec![],
        /// Files opened lately, the newest first.
        pub recent: Vec<String> = vec![],
        /// How flat parts are cut out of sheets.
        pub cut: Cutting = Cutting::default(),
        /// How 3D mice, trackpads and touch screens steer.
        pub hands: crate::fly::Steering = crate::fly::Steering::default(),
    }
}
record! {
    /// What was chosen on the page that lays parts onto sheets.
    pub struct Cutting {
        pub process: String = "laser".to_string(),
        /// The sheets that are bought.
        pub w: f64 = 2000.0,
        pub h: f64 = 1000.0,
        /// How parts may be turned: in any way, in quarters, by half a turn, not at all.
        pub turn: u32 = 0,
        /// Small parts lie in the holes of others, and parts may be turned over.
        pub inside: bool = true,
        pub over: bool = false,
        /// What is engraved: the names, and the lines for the press.
        pub names: bool = false,
        pub bends: bool = false,
        /// What is left is cut off straight; holes that are too narrow get a cross for the drill.
        pub trim: bool = true,
        pub centre: bool = true,
        /// Bridges at no part, at small ones, at all.
        pub bridges: u32 = 1,
        /// So long it looks for better places at first, s.
        pub secs: f64 = 10.0,
        /// Numbers of one's own: the process, the kind of material, how thick, and which number.
        pub own: Vec<(String, f64)> = vec![],
        /// What a sheet costs, and an hour of the machine, both by money.
        pub sheets: Vec<(String, f64)> = vec![],
        pub hours: Vec<(String, f64)> = vec![],
        /// Pieces that were kept: material and thickness, and the size.
        pub rests: Vec<(String, String)> = vec![],
        /// The files: for a machine that follows the lines as they are, and SVG instead of DXF.
        pub machine: bool = false,
        pub svg: bool = false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn { Orbit, Pan, Zoom, Ring }

impl Card {
    pub fn power(self) -> Power { if self == Card::Thrifty { Power::Thrifty } else { Power::Fast } }
}

impl Steer {
    pub const ALL: [Steer; 6] = [Steer::Fusion, Steer::SolidWorks, Steer::Onshape, Steer::Blender, Steer::FreeCad, Steer::Own];
    pub fn name(self) -> Said { match self { Steer::Own => say!("This app"), Steer::SolidWorks => say!("SolidWorks"), Steer::Fusion => say!("Fusion"), Steer::Onshape => say!("Onshape"), Steer::FreeCad => say!("FreeCAD"), Steer::Blender => say!("Blender") } }
    /// Buttons for turning and for moving, in words.
    pub fn says(self) -> (Said, Said) {
        match self {
            Steer::Own => (say!("Left or middle"), say!("Right")), Steer::SolidWorks => (say!("Middle"), say!("Ctrl + middle")), Steer::Fusion => (say!("Shift + middle"), say!("Middle")),
            Steer::Onshape => (say!("Right"), say!("Middle")), Steer::FreeCad => (say!("Shift + right"), say!("Middle")), Steer::Blender => (say!("Middle"), say!("Shift + middle")),
        }
    }
    /// The wheel turns the other way round.
    pub fn flips(self) -> bool { self == Steer::SolidWorks }
    /// What a button does: 0 left, 1 middle, 2 right.
    pub fn does(self, button: u8, shift: bool, ctrl: bool) -> Turn {
        use Turn::*;
        match (self, button, shift, ctrl) {
            (_, 0, ..) => Orbit,
            (Steer::Own, 1, true, _) => Pan, (Steer::Own, 1, ..) => Orbit, (Steer::Own, ..) => Pan,
            (Steer::SolidWorks, 1, true, _) => Zoom, (Steer::SolidWorks, 1, _, true) => Pan, (Steer::SolidWorks, 1, ..) => Orbit, (Steer::SolidWorks, ..) => Pan,
            (Steer::Fusion, 1, true, _) => Orbit, (Steer::Fusion, 1, ..) => Pan, (Steer::Fusion, ..) => Ring,
            (Steer::Onshape, 1, ..) => Pan, (Steer::Onshape, _, _, true) => Pan, (Steer::Onshape, ..) => Orbit,
            (Steer::FreeCad, 1, ..) => Pan, (Steer::FreeCad, _, true, _) => Orbit, (Steer::FreeCad, ..) => Pan,
            (Steer::Blender, 1, true, _) => Pan, (Steer::Blender, 1, _, true) => Zoom, (Steer::Blender, 1, ..) => Orbit, (Steer::Blender, ..) => Pan,
        }
    }
}

/// Where the program keeps its own things: settings, and what belongs to no file yet.
#[derive(Clone)]
pub struct Homes { pub config: PathBuf, pub data: PathBuf }
impl Homes {
    pub fn find() -> Self {
        let name = env!("CARGO_PKG_NAME");
        // tests and pictures use a folder of their own
        if let Ok(d) = std::env::var("CAD_HOME") { return Self { config: Path::new(&d).join("config"), data: Path::new(&d).join("data") }; }
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let folder = if name == "app" { "cad-app" } else { name };
        if cfg!(windows) {
            let base = var("APPDATA").unwrap_or_else(std::env::temp_dir);
            return Self { config: base.join(folder), data: var("LOCALAPPDATA").unwrap_or(base).join(folder) };
        }
        let home = var("HOME").unwrap_or_else(std::env::temp_dir);
        if cfg!(target_os = "macos") {
            let base = home.join("Library/Application Support").join(folder);
            return Self { data: base.join("data"), config: base };
        }
        Self { config: var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")).join(folder), data: var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")).join(folder) }
    }
}

impl Settings {
    /// Nothing was ever set up here.
    pub fn none(h: &Homes) -> bool { !h.config.join("settings").exists() }
    pub fn find(h: &Homes) -> Self { std::fs::read_to_string(h.config.join("settings")).ok().and_then(|t| Self::from_text(&t)).unwrap_or_default() }
    /// What this version does not know is left out, the rest still counts.
    pub fn from_text(t: &str) -> Option<Self> {
        let (_, mut n) = Node::read(t).ok()?.into_iter().next()?;
        // up to 0.6.0 this choice was written as two words. No setting was found again then, for no name had its value any more
        if let Node::List(l) = &mut n && let Some(i) = l.windows(3).position(|w| *w == ["card", "always", "fast"].map(word)) { l.splice(i + 1..i + 3, [word("always-fast")]); }
        let good = n.pairs().ok()?.into_iter().map(|(k, v)| [word(k), v.clone()]).filter(|p| Self::load(&Node::List(p.to_vec())).is_ok()).flatten().collect();
        let mut s = Self::load(&Node::List(good)).ok()?;
        // with a size of nothing the window is empty, and nobody finds the way back
        if !(0.5..=4.0).contains(&s.scale) { s.scale = 1.0; }
        Some(s)
    }
    pub fn to_text(&self) -> String { let mut s = String::new(); self.save().write(&mut s); s.push('\n'); s }
    pub fn keep(&self, h: &Homes) -> Result<(), Said> { std::fs::create_dir_all(&h.config).map_err(|e| e.to_string())?; app_doc::file::replace(&h.config.join("settings"), self.to_text().as_bytes())?;
        // the keys of printers are nobody else's business
        #[cfg(unix)]
        if !self.links.is_empty() { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(h.config.join("settings"), std::fs::Permissions::from_mode(0o600)).ok(); }
        Ok(())
    
}
    pub fn opened(&mut self, p: &str) { self.recent.retain(|r| r != p); self.recent.insert(0, p.into()); self.recent.truncate(20); }
    pub fn threads(&self) -> usize { let all = std::thread::available_parallelism().map_or(4, |n| n.get()); if self.cores == 0 { all } else { (self.cores as usize).min(all) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_come_back() {
        let mut s = Settings { shade: Shade::Dark, steer: Steer::Blender, clash: Clash::Off, cores: 3, scale: 1.25, keys: vec![("Look at it".into(), "Shift K".into()), ("Hole".into(), "B".into())], ..Settings::default() };
        s.opened("/a b/c.cad");
        s.opened("/d.cad");
        s.opened("/a b/c.cad");
        assert_eq!(s.recent, ["/a b/c.cad", "/d.cad"]);
        assert_eq!(Settings::from_text(&s.to_text()), Some(s));
        assert_eq!(Settings::from_text("(nonsense"), None);
        for bad in ["0", "-3", "nan", "1e9", "1e-9"] { assert_eq!(Settings::from_text(&format!("(shade dark scale {bad})")).map(|s| (s.shade, s.scale)), Some((Shade::Dark, 1.0))); }
        let s = Settings::from_text("(steer blender cores much warp 9 shade dark)").unwrap();
        assert_eq!((s.steer, s.shade, s.cores), (Steer::Blender, Shade::Dark, 0));
        for card in [Card::Auto, Card::Fast, Card::Thrifty] {
            let s = Settings { card, shade: Shade::Dark, cores: 3, ..Settings::default() };
            assert_eq!(Settings::from_text(&s.to_text()), Some(s));
        }
        // as 0.6.0 wrote it
        let s = Settings::from_text("(shade dark card always fast cores 3 recent (\"/a.cad\"))").unwrap();
        assert_eq!((s.shade, s.card, s.cores, &s.recent[..]), (Shade::Dark, Card::Fast, 3, &["/a.cad".to_string()][..]));
    }
    #[test]
    fn every_button_moves_the_view() {
        for s in Steer::ALL {
            let all: Vec<Turn> = (0..3).flat_map(|b| [(false, false), (true, false), (false, true)].map(|(sh, c)| s.does(b, sh, c))).collect();
            assert!(all.contains(&Turn::Orbit) && all.contains(&Turn::Pan), "{:?}", s.name());
        }
        assert_eq!((Steer::Fusion.does(1, false, false), Steer::Fusion.does(1, true, false), Steer::Fusion.does(2, false, false)), (Turn::Pan, Turn::Orbit, Turn::Ring));
    }
}
