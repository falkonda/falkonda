//! The colours of a STEP file.

use super::file::{File, Value};
use crate::Material;
use std::collections::HashMap;

/// Materials by the solid, shell or face that has them.
pub fn materials(file: &File) -> HashMap<u64, Material> {
    let mut known: HashMap<u64, Option<Material>> = HashMap::new();
    let mut out = HashMap::new();
    for (_, e) in file.find(|n| n == "STYLED_ITEM" || n == "OVER_RIDING_STYLED_ITEM") {
        let styles_and_item = match e.get("STYLED_ITEM") {
            // The name is in another part of a complex record.
            Some([styles, item]) => Some((styles, item)),
            Some([_, styles, item, ..]) => Some((styles, item)),
            _ => match e.values() {
                [_, styles, item, ..] => Some((styles, item)),
                _ => None,
            },
        };
        let Some((styles, Some(item))) = styles_and_item.map(|(s, i)| (s, i.id())) else {
            continue;
        };
        let mut found = styles.ids().filter_map(|s| {
            *known.entry(s).or_insert_with(|| {
                let mut look = Look::default();
                walk(file, s, &mut look, 0);
                look.color.map(|c| {
                    let m = Material::of(c, 1.0 - look.transparency);
                    look.finish.map_or(m, |(metal, roughness)| Material { metal, roughness, ..m })
                })
            })
        });
        if let Some(m) = found.next() {
            out.insert(item, m);
        }
    }
    out
}

#[derive(Default)]
struct Look {
    color: Option<[f32; 3]>,
    /// Metal or not, and roughness, if the file says so: only our own part models do.
    finish: Option<(bool, f32)>,
    transparency: f32,
}

/// Our own part models have it in the name of the colour: `tin, metal, roughness 0.42`.
fn finish(name: &str) -> Option<(bool, f32)> {
    let (rest, roughness) = name.rsplit_once(", roughness ")?;
    let (_, kind) = rest.rsplit_once(", ")?;
    let roughness = roughness.parse().ok().filter(|r| (0.0..=1.0).contains(r))?;
    Some((kind == "metal", roughness))
}

fn walk(file: &File, id: u64, look: &mut Look, depth: u32) {
    let Some(e) = file.entity(id).filter(|_| depth < 12) else { return };
    let Some(name) = e.names().next() else { return };
    let v = e.values();
    match name {
        "COLOUR_RGB" => {
            let part = |i: usize| v.get(i).and_then(Value::number).unwrap_or(0.0) as f32;
            if look.color.is_none() && let Some(Value::Text(name)) = v.first() {
                look.finish = finish(name);
            }
            look.color.get_or_insert([part(1), part(2), part(3)]);
        }
        "DRAUGHTING_PRE_DEFINED_COLOUR" | "PRE_DEFINED_COLOUR" => {
            let Some(Value::Text(name)) = v.first() else { return };
            let color = match *name {
                "red" => [1.0, 0.0, 0.0],
                "green" => [0.0, 1.0, 0.0],
                "blue" => [0.0, 0.0, 1.0],
                "yellow" => [1.0, 1.0, 0.0],
                "magenta" => [1.0, 0.0, 1.0],
                "cyan" => [0.0, 1.0, 1.0],
                "black" => [0.0; 3],
                "white" => [1.0; 3],
                _ => return,
            };
            look.color.get_or_insert(color);
        }
        "SURFACE_STYLE_TRANSPARENT" => {
            look.transparency = v.first().and_then(Value::number).unwrap_or(0.0) as f32;
        }
        // Lines and edges are not drawn.
        "CURVE_STYLE" | "POINT_STYLE" | "SURFACE_STYLE_BOUNDARY" => {}
        _ => {
            // The fill counts before what else is said about a surface.
            let direct = v.iter().filter_map(Value::id);
            let listed = v.iter().flat_map(Value::ids);
            for id in direct.chain(listed) {
                walk(file, id, look, depth + 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::finish;

    #[test]
    fn names_of_colours_can_say_what_it_is() {
        assert_eq!(finish("tin, metal, roughness 0.42"), Some((true, 0.42)));
        assert_eq!(finish("epoxy, plain, roughness 0.55"), Some((false, 0.55)));
        assert_eq!(finish("tin, metal, roughness 7"), None);
        assert_eq!(finish("light grey"), None);
    }
}
