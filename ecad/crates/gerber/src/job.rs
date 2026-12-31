//! Reads the job file that comes with newer Gerber files: which file is which, and what the board
//! is made of.

use ecad_geom::{Nm, round};
use ecad_import::board::{Layer, StackKind, StackLayer};
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct Job {
    pub name: String,
    pub revision: String,
    /// Names of files, and what they are for.
    pub files: Vec<(String, String)>,
    pub thickness: Option<Nm>,
    pub layers: Option<u32>,
    pub(crate) stack: Vec<Value>,
}

pub fn is_one(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(&head[..head.len().min(4096)]);
    text.trim_start_matches('\u{feff}').trim_start().starts_with('{')
        && ["\"GenerationSoftware\"", "\"FilesAttributes\"", "\"GeneralSpecs\""].iter().any(|w| text.contains(w))
}

pub fn read(data: &[u8]) -> Option<Job> {
    let text = String::from_utf8_lossy(data);
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let word = |v: &Value| v.as_str().unwrap_or("").to_owned();
    let specs = &v["GeneralSpecs"];
    let files = v["FilesAttributes"].as_array().into_iter().flatten();
    Some(Job {
        name: word(&specs["ProjectId"]["Name"]),
        revision: word(&specs["ProjectId"]["Revision"]),
        files: files.map(|f| (word(&f["Path"]), word(&f["FileFunction"]))).filter(|f| !f.1.is_empty()).collect(),
        thickness: specs["BoardThickness"].as_f64().filter(|t| (0.01..100.0).contains(t)).map(|t| round(t * 1e6)),
        layers: specs["LayerNumber"].as_u64().and_then(|n| u32::try_from(n).ok()),
        stack: v["MaterialStackup"].as_array().cloned().unwrap_or_default(),
    })
}

impl Job {
    /// The sheets of the board, if they fit to its copper layers.
    pub fn stackup(&self, copper: &[Layer]) -> Vec<StackLayer> {
        let kind = |v: &Value| v["Type"].as_str().unwrap_or("").to_ascii_lowercase();
        if self.stack.iter().filter(|v| kind(v) == "copper").count() != copper.len() {
            return Vec::new();
        }
        let mut next = copper.iter();
        let mut is_back = false;
        let sheet = |v: &Value| {
            let outer = |front, back| StackKind::Outer(if is_back { back } else { front });
            let name = v["Name"].as_str().unwrap_or("");
            let kind = match kind(v).as_str() {
                "copper" => {
                    is_back = true;
                    StackKind::Copper(*next.next()?)
                }
                "dielectric" if name.to_ascii_lowercase().contains("core") => StackKind::Core,
                "dielectric" => StackKind::Prepreg,
                "soldermask" => outer(Layer::F_MASK, Layer::B_MASK),
                "solderpaste" => outer(Layer::F_PASTE, Layer::B_PASTE),
                "legend" => outer(Layer::F_SILK, Layer::B_SILK),
                _ => return None,
            };
            let number = |n: &str| v[n].as_f64().or_else(|| v[n].as_str()?.parse().ok());
            Some(StackLayer {
                kind,
                thickness: number("Thickness").filter(|t| (0.0..50.0).contains(t)).map_or(0, |t| round(t * 1e6)),
                material: v["Material"].as_str().unwrap_or("").to_owned(),
                epsilon: number("DielectricConstant"),
                loss: number("LossTangent"),
                color: v["Color"].as_str().unwrap_or("").to_owned(),
            })
        };
        self.stack.iter().filter_map(sheet).collect()
    }
}
