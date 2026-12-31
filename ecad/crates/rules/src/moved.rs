//! The rules that boards of KiCad 5 and older hold themselves, as the settings of a project have them.

use crate::netclass::{DEFAULT, NetClass, Size};
use crate::settings::Settings;
use ecad_board::Board;
use ecad_geom::{Nm, parse_mm};
use ecad_sexpr::NodeId;
use serde_json::{Map, Value, json};

/// What is still in the setup of a board today. All else went to the project.
const STAYS: &[&str] = &[
    "stackup",
    "aux_axis_origin",
    "grid_origin",
    "visible_elements",
    "tenting",
    "covering",
    "plugging",
    "capping",
    "filling",
    "pcbplotparams",
    "filled_areas_thickness",
    "zone_defaults",
    "drill_symbol_profile",
    "last_trace_width",
    "pad_to_mask_clearance",
    "solder_mask_min_width",
    "pad_to_paste_clearance",
    "pad_to_paste_clearance_ratio",
    "allow_soldermask_bridges_in_footprints",
];

/// Whether a line of a board's setup is one that is still there today.
pub fn stays_in_board(line: &str) -> bool {
    STAYS.contains(&line)
}

/// Sizes of new things: the line in the board, and what it is called in a project.
const NEW_THINGS: &[(&str, &[&str])] = &[
    ("segment_width", &["copper_line_width"]),
    ("edge_width", &["board_outline_line_width"]),
    ("mod_edge_width", &["silk_line_width"]),
    ("pcb_text_width", &["copper_text_thickness"]),
    ("pcb_text_size", &["copper_text_size_h", "copper_text_size_v"]),
    ("mod_text_width", &["silk_text_thickness"]),
    ("mod_text_size", &["silk_text_size_h", "silk_text_size_v"]),
];

fn mm(size: Nm) -> Value {
    json!(f64::from(size) / 1e6)
}

impl Settings {
    /// Writes the rules that hold for a board into the content of its `.kicad_pro` file, where they are since
    /// KiCad 6. `self` are the settings of that board. What else the project says stays.
    pub fn move_into(&self, board: &Board, json: &mut Value) {
        if !json.is_object() {
            *json = json!({});
        }
        let s = &self.setup;
        let design = object(object(json, "board"), "design_settings");
        if !design["meta"].is_object() {
            design["meta"] = json!({ "version": 2 });
        }
        let rules = object(design, "rules");
        for (key, size) in [
            ("min_clearance", s.clearance),
            ("min_connection", s.connection_width),
            ("min_track_width", s.track_width),
            ("min_via_annular_width", s.annular_width),
            ("min_via_diameter", s.via_diameter),
            ("min_through_hole_diameter", s.hole_size),
            ("min_microvia_diameter", s.microvia_diameter),
            ("min_microvia_drill", s.microvia_drill),
            ("min_hole_to_hole", s.hole_to_hole),
            ("min_hole_clearance", s.hole_clearance),
            ("min_copper_edge_clearance", s.edge_clearance),
            ("max_error", s.max_error),
        ] {
            rules[key] = mm(size);
        }

        let doc = &board.doc;
        let sizes = |n: NodeId| -> Vec<Nm> { doc.args(n).filter_map(|a| parse_mm(&doc.text(a))).collect() };
        // The first is no size, but stands for the one of the net class.
        let mut tracks = vec![json!(0.0)];
        let mut vias = vec![json!({ "diameter": 0.0, "drill": 0.0 })];
        let mut pad = [None; 3];
        let mut given = Map::new();
        for line in doc.find(doc.root(), "setup").into_iter().flat_map(|n| doc.args(n)) {
            let head = doc.head(line).unwrap_or_default();
            match (head, &sizes(line)[..]) {
                ("user_trace_width", [width]) => tracks.push(mm(*width)),
                ("user_via", [size, hole]) => vias.push(json!({ "diameter": mm(*size), "drill": mm(*hole) })),
                ("pad_size", [width, height]) => (pad[0], pad[1]) = (Some(*width), Some(*height)),
                ("pad_drill", [hole]) => pad[2] = Some(*hole),
                (_, sizes) => {
                    let names = NEW_THINGS.iter().find(|n| n.0 == head).map_or(&[][..], |n| n.1);
                    given.extend(names.iter().zip(sizes).map(|(name, size)| ((*name).to_owned(), mm(*size))));
                }
            }
        }
        if tracks.len() > 1 {
            design["track_widths"] = tracks.into();
        }
        if vias.len() > 1 {
            design["via_dimensions"] = vias.into();
        }
        let defaults = object(design, "defaults");
        given.into_iter().for_each(|(name, size)| defaults[name] = size);
        if let [Some(width), Some(height), Some(drill)] = pad {
            defaults["pads"] = json!({ "drill": mm(drill), "height": mm(height), "width": mm(width) });
        }

        // The project may know more of a class, such as its colour.
        let nets = object(json, "net_settings");
        let known = nets["classes"].take();
        let entry = |class: &NetClass, priority: i32| {
            let old = known.as_array().into_iter().flatten().find(|c| c["name"] == class.name.as_str());
            let mut entry = old.cloned().unwrap_or_else(|| json!({ "name": class.name }));
            for size in Size::ALL {
                if let Some(v) = class.get(size) {
                    entry[size.key()] = json!(f64::from(v) / f64::from(size.unit()));
                }
            }
            entry["priority"] = priority.into();
            entry["tuning_profile"] = class.tuning_profile().unwrap_or_default().into();
            entry
        };
        let all = &self.net_classes;
        let mut classes = vec![entry(&all.default, i32::MAX)];
        classes.extend(all.classes.values().zip(0..).map(|(c, i)| entry(c, i)));
        nets["classes"] = classes.into();
        let patterns = all.patterns().filter(|(_, class)| *class != DEFAULT);
        let patterns: Vec<Value> = patterns.map(|(net, class)| json!({ "netclass": class, "pattern": net })).collect();
        nets["netclass_patterns"] = patterns.into();
        nets["meta"] = json!({ "version": 5 });
    }
}

fn object<'v>(json: &'v mut Value, key: &str) -> &'v mut Value {
    let one = &mut json[key];
    if !one.is_object() {
        *one = json!({});
    }
    one
}
