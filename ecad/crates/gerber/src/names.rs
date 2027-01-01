//! Which layer of a board a file is, by what it says itself and by the names that programs give
//! their files.

use crate::model::Plot;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Copper(Level),
    /// The openings in the solder mask. All that has a side is `true` for the back.
    Mask(bool),
    Paste(bool),
    Silk(bool),
    Glue(bool),
    Assembly(bool),
    Outline,
    /// A numbered layer for drawings. One of them is often the outline.
    Mechanical(u32),
    /// Drawings for people, such as a table of the drills.
    Drawing,
}

/// Which copper layer it is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Front,
    /// The third one of all, say.
    Number(u32),
    /// Counted without the front, or not known from where.
    Inner(u32),
    /// Negative: it shows where there is no copper.
    Plane(u32),
    /// Inside, but nobody knows where.
    Somewhere,
    Back,
}

/// What `TF.FileFunction` says.
pub fn by_function(text: &str) -> Option<Role> {
    let all: Vec<&str> = text.split(',').map(str::trim).collect();
    let is_back = all.iter().any(|w| w.eq_ignore_ascii_case("Bot") || w.eq_ignore_ascii_case("Bottom"));
    let is_front = all.iter().any(|w| w.eq_ignore_ascii_case("Top"));
    Some(match all[0].to_ascii_lowercase().as_str() {
        "copper" if is_front => Role::Copper(Level::Front),
        "copper" if is_back => Role::Copper(Level::Back),
        "copper" => {
            let number = all.get(1)?.trim_start_matches(['L', 'l']).parse().ok();
            Role::Copper(number.map_or(Level::Somewhere, Level::Number))
        }
        "soldermask" => Role::Mask(is_back),
        "paste" | "solderpaste" => Role::Paste(is_back),
        "legend" | "silkscreen" => Role::Silk(is_back),
        "glue" => Role::Glue(is_back),
        "assemblydrawing" => Role::Assembly(is_back),
        "profile" => Role::Outline,
        "other" | "otherdrawing" | "drillmap" | "fabricationdrawing" | "vfillmap" | "drawing" | "arraydrawing" => Role::Drawing,
        _ => return None,
    })
}

/// Words in lower case, split where kinds of letters change: `B_CuTop2` is `b cu top 2`.
fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut before = ' ';
    for c in text.chars() {
        let starts = !before.is_alphanumeric()
            || before.is_numeric() != c.is_numeric()
            || before.is_lowercase() && c.is_uppercase();
        if c.is_alphanumeric() {
            if starts {
                out.push(String::new());
            }
            let last = out.last_mut().expect("the first letter starts a word");
            last.extend(c.to_lowercase());
        }
        before = c;
    }
    out
}

/// The endings that name a layer by themselves.
fn by_ending(ending: &str) -> Option<Role> {
    use Level::{Back, Front};
    let role = match ending {
        "gtl" | "cmp" | "top" | "tl" => Role::Copper(Front),
        "gbl" | "sol" | "bot" | "bl" => Role::Copper(Back),
        "gts" | "stc" | "stoptop" | "tsm" | "smt" | "ts" => Role::Mask(false),
        "gbs" | "sts" | "stopbot" | "bsm" | "smb" | "bs" => Role::Mask(true),
        "gto" | "plc" | "positop" | "tsk" | "sst" | "to" => Role::Silk(false),
        "gbo" | "pls" | "posibot" | "bsk" | "ssb" | "bo" => Role::Silk(true),
        "gtp" | "crc" | "pastetop" | "tsp" | "spt" => Role::Paste(false),
        "gbp" | "crs" | "pastebot" | "bsp" | "spb" => Role::Paste(true),
        "gko" | "gml" | "oln" | "mil" | "outline" | "bor" | "dim" | "ko" => Role::Outline,
        "ast" => Role::Assembly(false),
        "asb" => Role::Assembly(true),
        "gpt" | "gpb" | "fab" | "info" | "whl" => Role::Drawing,
        _ => {
            let split = ending.find(|c: char| c.is_ascii_digit())?;
            let (word, number) = (&ending[..split], ending[split..].parse().ok()?);
            match word {
                "g" | "in" | "gl" => Role::Copper(Level::Inner(number)),
                "l" | "ly" => Role::Copper(Level::Number(number)),
                "gp" => Role::Copper(Level::Plane(number)),
                "gm" => Role::Mechanical(number),
                "gd" | "gg" => Role::Drawing,
                _ => return None,
            }
        }
    };
    Some(role)
}

/// Whole words that say both what it is and the side.
fn by_code(word: &str) -> Option<Role> {
    Some(match word {
        "sst" | "tslk" | "topsilk" | "tss" => Role::Silk(false),
        "ssb" | "bslk" | "bottomsilk" | "bss" => Role::Silk(true),
        "smt" | "smc" | "tsm" | "topmask" => Role::Mask(false),
        "smb" | "sms" | "bsm" | "bottommask" => Role::Mask(true),
        "spt" | "spc" | "tsp" => Role::Paste(false),
        "spb" | "sps" | "bsp" => Role::Paste(true),
        "asytop" | "adt" => Role::Assembly(false),
        "asybot" | "adb" => Role::Assembly(true),
        _ => return None,
    })
}

const FRONT: &[&str] = &["top", "front", "component", "comp", "primary", "prim", "prm", "oben", "vorne", "haut", "superior"];
const BACK: &[&str] = &["bottom", "bot", "back", "secondary", "sec", "unten", "hinten", "bas", "inferior"];

/// What a name says, and the words of it that say so.
fn by_words(all: &[String]) -> Option<(Role, Vec<usize>)> {
    let find = |f: &dyn Fn(&str) -> bool| (0..all.len()).rev().find(|i| f(&all[*i]));
    let part = |parts: &'static [&'static str]| find(&move |w: &str| parts.iter().any(|p| w.contains(p)));
    let whole = |list: &'static [&'static str]| find(&move |w: &str| list.contains(&w));
    let code = (0..all.len()).rev().find_map(|i| Some((by_code(&all[i])?, vec![i])));
    // What it is.
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Paste,
        Mask,
        Silk,
        Glue,
        Assembly,
        Outline,
        Drawing,
        Copper,
    }
    let drills = || {
        part(&["drill", "drl"]).filter(|_| part(&["draw", "drwg", "map", "guide", "dwg", "legend", "table", "chart"]).is_some())
    };
    let kinds = [
        (Kind::Drawing, drills()),
        (Kind::Drawing, whole(&["fab", "readme", "notes", "info", "courtyard", "crtyd", "crtyrd", "fabrication", "dimensions"])),
        (Kind::Paste, part(&["paste", "metalmask", "cream", "stencil"]).or_else(|| {
            whole(&["metal"]).filter(|i| all.get(i + 1).is_some_and(|w| w == "mask"))
        })),
        (Kind::Mask, part(&["mask", "resist"]).or_else(|| find(&|w: &str| w.starts_with("stop")))),
        (Kind::Silk, part(&["silk", "symbol", "legend", "overlay", "bestueck", "serigraf"])),
        (Kind::Glue, part(&["adhes", "glue"])),
        (Kind::Assembly, part(&["assy", "assembl"])),
        (Kind::Outline, part(&["outl", "profile", "border", "contour", "boardedge"]).or_else(|| whole(&["edge", "edges", "dimension"]))),
        (Kind::Copper, whole(&["cu", "etch"]).or_else(|| part(&["copper", "conductive", "signal", "kupfer"])).or_else(|| {
            whole(&["layer", "lyr", "lay", "inner", "plane", "gnd", "vcc", "pwr", "power", "ground", "sig", "l", "in", "int", "group", "inr"])
        })),
    ];
    let kind = kinds.into_iter().find_map(|(k, at)| Some((k, at?)));
    if kind.is_none_or(|k| k.0 == Kind::Copper)
        && let Some(code) = code
    {
        return Some(code);
    }
    // Which side.
    let near = |i: usize, letters: &[&str]| {
        let at = [i.checked_sub(1), Some(i + 1)];
        at.into_iter().flatten().find(|i| all.get(*i).is_some_and(|w| letters.contains(&w.as_str())))
    };
    let at = kind.map(|k| k.1);
    let side_word = |sides: &'static [&'static str]| {
        whole(sides).or_else(|| find(&move |w: &str| sides.iter().any(|s| s.len() > 2 && (w.starts_with(s) || w.ends_with(s)) && !w.starts_with("stop"))))
    };
    let (front, back) = (side_word(FRONT), side_word(BACK));
    // The later one counts, as boards are called `backplane` too.
    let mut side = match (front, back) {
        (Some(f), Some(b)) => Some((b > f, f.max(b))),
        (Some(f), None) => Some((false, f)),
        (None, Some(b)) => Some((true, b)),
        (None, None) => None,
    };
    if side.is_none()
        && let Some(i) = at
    {
        side = near(i, &["f", "a"]).map(|n| (false, n)).or(near(i, &["b"]).map(|n| (true, n)));
    }
    let Some((kind, at)) = kind else {
        let (is_back, i) = side?;
        return Some((Role::Copper(if is_back { Level::Back } else { Level::Front }), vec![i]));
    };
    let mut used = vec![at];
    used.extend(side.map(|s| s.1));
    let is_back = side.is_some_and(|s| s.0);
    let role = match kind {
        Kind::Paste => Role::Paste(is_back),
        Kind::Mask => Role::Mask(is_back),
        Kind::Silk => Role::Silk(is_back),
        Kind::Glue => Role::Glue(is_back),
        Kind::Assembly => Role::Assembly(is_back),
        Kind::Outline => Role::Outline,
        Kind::Drawing => Role::Drawing,
        Kind::Copper => {
            let number = |i: usize| all.get(i).and_then(|w| w.parse::<u32>().ok()).filter(|n| *n < 100);
            // `In1.Cu` has it before, `Layer 2` behind.
            let counted = (0..all.len()).rev().filter(|i| ["l", "layer", "lyr", "lay"].contains(&all[*i].as_str()));
            let places = [Some(at + 1), at.checked_sub(1)].into_iter().flatten().chain(counted.map(|i| i + 1));
            let place = places.into_iter().find_map(|i| Some((number(i)?, i)));
            let inner = ["in", "inner", "int"];
            let is_inner = inner.contains(&all[at].as_str()) || near(at, &inner).is_some();
            let is_kicad = at >= 2 && all[at - 2] == "in";
            used.extend(place.map(|p| p.1));
            Role::Copper(match (side, place) {
                (Some((true, _)), _) => Level::Back,
                (Some((false, _)), _) => Level::Front,
                (None, Some((n, _))) if is_inner || is_kicad => Level::Inner(n),
                (None, Some((n, _))) => Level::Number(n),
                (None, None) => Level::Somewhere,
            })
        }
    };
    Some((role, used))
}

/// What the name of a file says. The rest of the name is that of the board.
pub fn by_name(file: &str) -> (Option<Role>, String) {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let ending = ending.to_lowercase();
    let plain = |text: &str| words(text).join(" ");
    if let Some(role) = by_ending(&ending) {
        return (Some(role), plain(stem));
    }
    // Files without an ending are called like one, such as `tl`.
    if ending.is_empty()
        && let Some(role) = by_ending(&stem.to_lowercase())
    {
        return (Some(role), String::new());
    }
    // `F.Cu.gbr` has a point in its name.
    let is_usual = matches!(ending.as_str(), "gbr" | "ger" | "gb" | "gbx" | "pho" | "art" | "gdo" | "fph" | "gerber" | "txt" | "drl" | "xln" | "cnc" | "drd" | "ncd" | "nc" | "exc" | "g0" | "rou" | "tap" | "fdr" | "zip");
    let all = words(if is_usual { stem } else { name });
    match by_words(&all) {
        Some((role, used)) => {
            let first = used.iter().min().copied().unwrap_or(0);
            // The name of the board stands in front, or else behind.
            let rest = if first > 0 { all[..first].join(" ") } else { String::new() };
            (Some(role), rest)
        }
        None => (None, all.join(" ")),
    }
}

/// What remarks of programs say that have no attributes.
fn by_remarks(remarks: &[String]) -> Option<Role> {
    remarks.iter().find_map(|r| {
        if let Some(n) = r.strip_prefix("Layer_Physical_Order=") {
            return Some(Role::Copper(Level::Number(n.trim().parse().ok()?)));
        }
        let own = r.strip_prefix("Layer:").or_else(|| r.strip_prefix("Layer name:"))?.trim();
        (!own.contains('/')).then(|| by_words(&words(own)))?.map(|r| r.0)
    })
}

/// Which layer it is. The rest is what the name says about the board.
pub fn role(file: &str, plot: &Plot) -> (Option<Role>, String) {
    let (named, rest) = by_name(file);
    let said = plot.function.as_deref().and_then(by_function).or_else(|| by_remarks(&plot.remarks));
    let role = match (said, named) {
        // Altium counts all layers, and its endings know which one is the front.
        (Some(Role::Copper(Level::Number(_))), Some(Role::Copper(l @ (Level::Front | Level::Back)))) => Some(Role::Copper(l)),
        (said, named) => said.or(named),
    };
    (role, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        use Level::*;
        let copper = |l| Role::Copper(l);
        let all = [
            ("board-F_Cu.gbr", copper(Front)),
            ("chibi_2024-B.Cu.gbr", copper(Back)),
            ("chibi_2024-F.SilkS.gbr", Role::Silk(false)),
            ("x-In2_Cu.gbr", copper(Inner(2))),
            ("mchck-Edge_Cuts.pho", Role::Outline),
            ("mchck-B_Mask.pho", Role::Mask(true)),
            ("A.GTL", copper(Front)),
            ("LimeSDR-QPCIe_1v2.G12", copper(Inner(12))),
            ("LimeSDR-QPCIe_1v2.GP1", copper(Plane(1))),
            ("LimeSDR-QPCIe_1v2.GM15", Role::Mechanical(15)),
            ("arduino-uno.sol", copper(Back)),
            ("arduino-uno.stc", Role::Mask(false)),
            ("80101_0125_F200_L07.gdo", copper(Number(7))),
            ("80101_0125_F200_L12_Bottom.gdo", copper(Back)),
            ("80101_0125_F200_SolderPasteBottom.gdo", Role::Paste(true)),
            ("80101_0125_F200_SoldermaskTop.gdo", Role::Mask(false)),
            ("80101_0125_F200_DrillDrawingThrough.gdo", Role::Drawing),
            ("EtchLayerTop.gdo", copper(Front)),
            ("BoardOutlline.gdo", Role::Outline),
            ("Conductive-1.fph", copper(Number(1))),
            ("MetalMask-A.fph", Role::Paste(false)),
            ("Resist-B.fph", Role::Mask(true)),
            ("Symbol-A.fph", Role::Silk(false)),
            ("l2_gnd.art", copper(Number(2))),
            ("l1_primary.art", copper(Front)),
            ("mask_sec.art", Role::Mask(true)),
            ("paste_prm.art", Role::Paste(false)),
            ("MinnowMax_lyr10_GAF.art", copper(Number(10))),
            ("MinnowMax_sms_GAF.art", Role::Mask(true)),
            ("MinnowMax_tslk_GAF.art", Role::Silk(false)),
            ("LAYER_2.art", copper(Number(2))),
            ("PWR.art", copper(Somewhere)),
            ("BOTTOM.art", copper(Back)),
            ("Solder_Mask_Top.art", Role::Mask(false)),
            ("silk_screen_bottom.art", Role::Silk(true)),
            ("SST.pho", Role::Silk(false)),
            ("SMB.pho", Role::Mask(true)),
            ("Layer3.pho", copper(Number(3))),
            ("tl", copper(Front)),
            ("IRNASIoTbank1.2.StopTop", Role::Mask(false)),
            ("IRNASIoTbank1.2.Bot", copper(Back)),
            ("copper_inner_l2.gbr", copper(Inner(2))),
            ("copper_bottom_l4.gbr", copper(Back)),
            ("soldermask_bottom.gbr", Role::Mask(true)),
            ("solderpaste_top.gbr", Role::Paste(false)),
            ("profile.gbr", Role::Outline),
            ("controller.topsilk.gbr", Role::Silk(false)),
            ("controller.bottommask.gbr", Role::Mask(true)),
            ("controller.group3.gbr", copper(Number(3))),
            ("controller.fab.gbr", Role::Drawing),
            ("mainboard_TopMask.gbr", Role::Mask(false)),
            ("mainboard_BoardOutline.gbr", Role::Outline),
            ("driver-Edge_Cuts", Role::Outline),
            ("driver-B_Cu", copper(Back)),
            ("Gerber_BottomSolderMaskLayer.GBS", Role::Mask(true)),
        ];
        let mut wrong = Vec::new();
        for (name, role) in all {
            let found = by_name(name).0;
            if found != Some(role) {
                wrong.push(format!("{name}: {found:?}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        for name in ["Drill.drl", "readable.gbr"] {
            assert_eq!(by_name(name).0, None, "{name}");
        }
        assert_eq!(by_name("mainboard_TopMask.gbr").1, "mainboard");
        assert_eq!(by_name("panel.drl").1, "panel");
        assert_eq!(by_function("Copper,L3,Inr,Plane"), Some(copper(Number(3))));
    }
}
