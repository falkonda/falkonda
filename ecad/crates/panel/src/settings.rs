//! The settings that belong beside a sheet, made from those of the boards on it.

use serde_json::{Value, json};

/// The class of nets that have no other.
const DEFAULT: &str = "Default";
/// Less than any class that somebody made, and more than that of the sheet.
const LAST: i32 = i32::MAX - 1;

/// What a net or a pattern of nets is called on each of these copies.
fn each(name: &str, copies: &[usize]) -> Vec<String> {
    let one = |n: &usize| match name.strip_prefix('^') {
        Some(rest) => format!("^{n}-{rest}"),
        None => format!("{n}-{name}"),
    };
    copies.iter().map(one).collect()
}

/// Gives the nets in the settings the names they have on the copies, and the classes those of `class`.
fn renamed(nets: &mut Value, copies: &[usize], class: &dyn Fn(&str) -> String) {
    if let Some(patterns) = nets.get("netclass_patterns").and_then(Value::as_array) {
        let more = patterns.iter().filter_map(|p| Some((class(p.get("netclass")?.as_str()?), p.get("pattern")?.as_str()?)));
        let more = more.flat_map(|(c, p)| each(p, copies).into_iter().map(move |p| json!({ "netclass": c, "pattern": p })));
        nets["netclass_patterns"] = more.collect();
    }
    if let Some(given) = nets.get("netclass_assignments").and_then(Value::as_object) {
        let named = |v: &Value| match v {
            Value::String(s) if !s.is_empty() => class(s).into(),
            Value::Array(all) => all.iter().map(|v| v.as_str().map_or(v.clone(), |s| class(s).into())).collect(),
            other => other.clone(),
        };
        let more = given.iter().flat_map(|(net, c)| each(net, copies).into_iter().map(move |n| (n, named(c))));
        nets["netclass_assignments"] = Value::Object(more.collect());
    }
    for c in nets.get_mut("classes").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(own) = c.get("nets").and_then(Value::as_array) {
            c["nets"] = own.iter().filter_map(Value::as_str).flat_map(|n| each(n, copies)).map(Value::from).collect();
        }
        if let Some(name) = c.get("name").and_then(Value::as_str).map(class) {
            c["name"] = name.into();
        }
    }
}

fn list<'a>(value: &'a mut Value, key: &str) -> Option<&'a mut Vec<Value>> {
    let object = value.as_object_mut()?;
    let all = object.entry(key).or_insert(Value::Null);
    if !all.is_array() {
        *all = json!([]);
    }
    all.as_array_mut()
}

/// How far apart things of a class are at least.
fn clearance(class: &Value) -> f64 {
    class["clearance"].as_f64().unwrap_or(f64::MAX)
}

/// Takes the net settings of one design into those of the sheet. Its classes get the name of the board.
fn take(ours: &mut Value, mut theirs: Value, name: &str, copies: &[usize]) {
    renamed(&mut theirs, copies, &|class| format!("{name} {class}"));
    let mut more = Vec::new();
    for class in theirs["classes"].as_array_mut().into_iter().flatten() {
        let own = class["name"].as_str().unwrap_or_default().to_owned();
        if own == format!("{name} {DEFAULT}") {
            class["priority"] = LAST.into();
            more.extend(copies.iter().map(|n| json!({ "netclass": own, "pattern": format!("{n}-*") })));
        }
        // Older settings name the nets in the class.
        for net in class["nets"].as_array().into_iter().flatten() {
            more.push(json!({ "netclass": own, "pattern": net }));
        }
        if let Some(c) = class.as_object_mut() {
            c.remove("nets");
        }
    }
    for key in ["classes", "netclass_patterns"] {
        let theirs = theirs[key].as_array().cloned().unwrap_or_default();
        if let Some(l) = list(ours, key) {
            l.extend(theirs);
        }
    }
    if let Some(l) = list(ours, "netclass_patterns") {
        l.extend(more);
    }
    if let Some(theirs) = theirs["netclass_assignments"].as_object() {
        if !ours["netclass_assignments"].is_object() {
            ours["netclass_assignments"] = json!({});
        }
        if let Some(o) = ours["netclass_assignments"].as_object_mut() {
            o.extend(theirs.clone());
        }
    }
}

/// The settings for a sheet, made from the text of those of each design, its name, and the numbers of its copies. What holds
/// for a net holds for the same net on each copy. The first design gives everything that is not about nets. If there are
/// several, their classes get the name of their board, and where the boards allow different things, the sheet allows both.
pub fn settings(designs: &[(&str, Option<&str>, Vec<usize>)]) -> Option<String> {
    let read = |text: &Option<&str>| text.and_then(|t| serde_json::from_str::<Value>(t).ok()).filter(Value::is_object);
    let mut all = read(&designs.first()?.1)?;
    if let [(_, _, copies)] = designs {
        if let Some(nets) = all.get_mut("net_settings") {
            renamed(nets, copies, &str::to_owned);
        }
        return serde_json::to_string_pretty(&all).ok();
    }
    let mut nets = all["net_settings"].clone();
    for key in ["classes", "netclass_patterns", "netclass_assignments"] {
        if let Some(n) = nets.as_object_mut() {
            n.remove(key);
        }
    }
    if !nets.is_object() {
        nets = json!({});
    }
    // Holes and pads without a net are on every board, so what holds for them is what suits all.
    let mut default: Option<Value> = None;
    for (name, text, copies) in designs {
        let Some(theirs) = read(text) else { continue };
        let own = theirs["net_settings"]["classes"].as_array().into_iter().flatten().find(|c| c["name"] == DEFAULT);
        if let Some(own) = own.filter(|o| default.as_ref().is_none_or(|d| clearance(o) < clearance(d))) {
            default = Some(own.clone());
        }
        take(&mut nets, theirs["net_settings"].clone(), name, copies);
        let limits = |v: &Value| v["board"]["design_settings"]["rules"].as_object().cloned().unwrap_or_default();
        let given = limits(&theirs);
        for (key, ours) in limits(&all).iter().filter(|(k, _)| k.starts_with("min_")) {
            let less = given.get(key).filter(|v| v.as_f64().zip(ours.as_f64()).is_some_and(|(a, b)| a < b));
            if let Some(less) = less {
                all["board"]["design_settings"]["rules"][key] = less.clone();
            }
        }
    }
    if let (Some(d), Some(l)) = (default, list(&mut nets, "classes")) {
        l.insert(0, d);
    }
    all["net_settings"] = nets;
    serde_json::to_string_pretty(&all).ok()
}
