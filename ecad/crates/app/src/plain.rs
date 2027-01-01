//! What the checks find, in words that need no other program to be understood. KiCad's own words stand below
//! them once a mistake is open, so that one can look them up.

use ecad_say::{Said, say, code};
use crate::facts::connected;
use ecad_drc::Kind as OnBoard;
use ecad_erc::Kind as OnPage;

/// What is wrong on a page.
pub(crate) fn on_page(kind: OnPage) -> Said {
    use OnPage::*;
    match kind {
        DuplicateSheetNames => say!("Two sheets have the same name"),
        EndpointOffGrid => say!("Pin or wire beside the grid"),
        PinNotConnected => say!("Pin or label is not connected"),
        PinNotDriven => say!("Input gets no signal"),
        PowerPinNotDriven => say!("Nothing says where this supply comes from"),
        DuplicatePins => say!("Two pins with one number are on different nets"),
        WiredImplicitPower => say!("Hidden supply pin is joined twice, by a wire and by its name"),
        PinToPin => say!("Two pins work against each other"),
        HierLabelMismatch => say!("Sheet and page don't have the same connections"),
        FourWayJunction => say!("Four wires meet in one point"),
        LabelMultipleWires => say!("Label lies on more than one wire"),
        NoConnectConnected => say!("Pin is marked as unused, but connected"),
        NoConnectDangling => say!("“Not used” mark without a pin"),
        LabelDangling => say!("Label is not on a wire"),
        IsolatedPinLabel => say!("Nothing else has the name of this label"),
        SimilarLabels => say!("Two names differ only in capital letters"),
        SimilarPower => say!("Two supplies differ only in capital letters"),
        SimilarLabelAndPower => say!("Label and supply differ only in capital letters"),
        SingleGlobalLabel => say!("Label for all sheets is there only once"),
        SameLocalGlobalLabel => say!("One name for this sheet and for all sheets"),
        SameLocalGlobalPower => say!("One supply name for this sheet and for all sheets"),
        DifferentUnitFootprint => say!("Halves of one part have different footprints"),
        DifferentUnitNet => say!("Halves of one part put a shared pin on different nets"),
        BusDefinitionConflict => say!("A bus has different lines on different sheets"),
        MultipleNetNames => say!("One net has several names"),
        NetNotBusMember => say!("Net doesn't belong to the bus it is drawn on"),
        BusToBusConflict => say!("Two buses are joined that have no line in common"),
        BusToNetConflict => say!("A bus is joined to a single wire"),
        GroundPinNotGround => say!("Ground pin is not on ground"),
        StackedPinName => say!("Name of a pin looks like a list of pins"),
        FieldNameWhitespace => say!("Name of a field begins or ends with a space"),
        EmptyLabelName => say!("Label without a name"),
        EmptyPowerValue => say!("Power symbol without a name"),
        DuplicateSheetSuffix => say!("Copies of a sheet give their parts the same names"),
        RefSuffixMismatch => say!("Name of a part doesn't fit its sheet"),
        PinMapBadPad => say!("Pin leads to a pad that the footprint doesn't have"),
        PinMapUnmappedPin => say!("Connected pin has no pad on the footprint"),
        PinMapDuplicatePad => say!("Two pins lead to one pad"),
        PinMapStalePin => say!("A pad is meant for a pin that is gone"),
        UnresolvedVariable => say!("Text with a variable that nobody knows"),
        UndefinedNetclass => say!("Net class doesn't exist"),
        SimulationModelIssue => say!("Model for the simulation has a fault"),
        WireDangling => say!("Wire leads nowhere"),
        LibSymbolIssues => say!("Symbol is not in the libraries"),
        LibSymbolMismatch => say!("Symbol differs from the one in the library"),
        LibPartNotReleased => say!("Part of the team library is not released"),
        FootprintLinkIssues => say!("Footprint is not in the libraries"),
        FootprintFilter => say!("Footprint is none of those that the symbol wants"),
        Unannotated => say!("Part has no number yet"),
        ExtraUnits => say!("Part has more units than its symbol"),
        MissingUnit => say!("A unit of this part is on no page"),
        MissingInputPin => say!("Inputs of this part are on no page"),
        MissingBidiPin => say!("Pins of this part are on no page"),
        MissingPowerPin => say!("Supply pins of this part are on no page"),
        UnitValueMismatch => say!("Halves of one part have different values"),
        DuplicateReference => say!("Two parts have the same name"),
        BusEntryNeeded => say!("Wire and bus need a slanted entry between them"),
        UnconnectedWireEndpoint => say!("One end of a wire hangs free"),
        VariantSymbolInvalid => say!("Symbol of a variant is not in the libraries"),
        VariantSymbolIncompatible => say!("Symbol of a variant has other pins"),
        other => Said::known(other.title()),
    }
}

/// What is wrong on a board. The checks have these words themselves, as the page for the factory and the
/// commands say them, too.
pub(crate) fn on_board(kind: OnBoard) -> Said {
    Said::known(kind.in_words())
}

/// The net that a report names with an item, as in "Track [GND] on F.Cu, length 3.2 mm".
pub(crate) fn net_in(name: &str) -> Option<Said> {
    let (_, after) = name.split_once(" [")?;
    let ends = ["] on ", "] of ", "]"];
    let (net, _) = ends.iter().find_map(|end| after.split_once(end))?;
    (net != "<no net>").then(|| connected(net))
}

/// What a report calls an item, as one would say it: "Symbol U2 Pin 5 [VIN, Power input, Line]" is
/// "U2, pin 5 VIN".
pub(crate) fn item(name: &str) -> Said {
    let quoted = |s: &str| s.trim_matches('\'').to_owned();
    if let Some(rest) = name.strip_prefix("Symbol ") {
        let Some((before, inside, _)) = brackets(rest) else { return Said::name(rest.to_owned()) };
        let mut names = inside.split(", ");
        let Some((part, pin)) = before.split_once(' ') else {
            // Nobody sees the names of power symbols.
            return Said::name(if before.starts_with('#') { inside } else { before });
        };
        // The kind and the shape of a pin follow its name, if it has one.
        let own = if inside.matches(", ").count() > 1 { names.next().unwrap_or("") } else { "" };
        if part.starts_with('#') {
            return if own.is_empty() { say!("Power symbol") } else { say!("Power symbol {own}") };
        }
        let own = if own.is_empty() || own == "~" { String::new() } else { format!(" {own}") };
        return match pin.rsplit_once(' ') {
            Some((kind, number)) if kind.starts_with(code("Hidden")) => say!("{part}, hidden pin {number}{own}"),
            Some((_, number)) => say!("{part}, pin {number}{own}"),
            None => say!("{part}, pin{own}"),
        };
    }
    let after = |start: &[&str]| start.iter().find_map(|s| name.strip_prefix(s)).map(quoted);
    if let Some(label) = after(&[code("Global Label "), code("Hierarchical Label "), "Label "]) {
        return say!("Label {label}");
    }
    if let Some(pin) = after(&[code("Hierarchical Sheet Pin ")]) {
        return say!("Sheet pin {pin}");
    }
    if let Some(sheet) = after(&[code("Hierarchical Sheet ")]) {
        return say!("Sheet {sheet}");
    }
    if let Some(rest) = name.strip_prefix("Vertical ").or(name.strip_prefix("Horizontal ")) {
        return drawn(rest);
    }
    if let Some(part) = name.strip_prefix("Footprint ").filter(|p| !p.contains(' ')) {
        return Said::name(part.to_owned());
    }
    if let Some(rest) = name.strip_prefix("Reference field of ") {
        return say!("Name of {rest}");
    }
    if let Some((what, rest)) = name.split_once(" field of ") {
        return say!("{} of {}", kind_of(what), rest.split(" (").next().unwrap_or(rest));
    }
    let pad = name.strip_prefix("PTH pad ").or(name.strip_prefix("Pad "));
    if let Some((before, net, after)) = pad.and_then(|p| brackets(&format!(" {p}"))) {
        let part = after.strip_prefix("of ").unwrap_or(&after);
        let part = part.split(" on ").next().unwrap_or(part);
        let number = before.trim();
        let net = if net == "<no net>" { say!("not connected") } else { connected(&net) };
        let pad = if number.is_empty() { say!("a pad") } else { say!("pad {number}") };
        // A net that is named after this very pad says nothing more.
        if net.english().strip_prefix(part).is_some_and(|n| n.starts_with(" pin ") && n.ends_with(&format!("({number})"))) {
            return say!("{part}, {pad}");
        }
        return say!("{part}, {pad}, {net}");
    }
    if let Some(part) = name.strip_prefix(code("NPTH pad of ")) {
        return say!("Hole of {}", in_plain_layers(part));
    }
    if let Some(words) = name.strip_prefix(code("PCB text box ")) {
        return say!("Text box {}", in_plain_layers(words));
    }
    if let Some(words) = name.strip_prefix(code("PCB text ")) {
        return say!("Text {}", in_plain_layers(words));
    }
    if let Some(part) = name.strip_prefix(code("Footprint text of ")) {
        return say!("Text of {}", in_plain_layers(part));
    }
    if let Some(rest) = name.strip_prefix("Rule Area ").or(name.strip_prefix("Rule area ")) {
        return say!("Keep-out area {}", in_plain_layers(rest));
    }
    match name {
        "PCB" => return say!("The board"),
        "Reference Image" => return say!("Picture"),
        _ => {}
    }
    drawn(name)
}

fn brackets(s: &str) -> Option<(String, String, String)> {
    let (before, after) = s.split_once(" [")?;
    let (inside, after) = after.split_once(']')?;
    Some((before.to_owned(), inside.to_owned(), after.trim_start().to_owned()))
}

/// What a report calls the kind of a thing.
fn kind_of(what: &str) -> Said {
    let (kind, rest) = what.split_once(' ').unwrap_or((what, ""));
    let kind = match (kind, rest) {
        ("Blind", "via") => return say!("Blind via"),
        ("Micro", "via") => return say!("Micro via"),
        ("Buried", "via") => return say!("Buried via"),
        ("Track", _) => say!("Track"),
        ("Via", _) => say!("Via"),
        ("Zone", _) => say!("Area"),
        ("Segment", _) => say!("Line"),
        ("Line", _) => say!("Line"),
        ("Wire", _) => say!("Wire"),
        ("Bus", _) => say!("Bus"),
        ("Arc", _) => say!("Arc"),
        ("Circle", _) => say!("Circle"),
        ("Rectangle", _) => say!("Rectangle"),
        ("Polygon", _) => say!("Polygon"),
        ("Curve", _) => say!("Curve"),
        ("Dimension", _) => say!("Dimension"),
        ("Junction", _) => say!("Junction"),
        ("Value", _) => say!("Value"),
        ("Text", _) => say!("Text"),
        _ => return Said::from(what.to_owned()),
    };
    if rest.is_empty() { kind } else { kind.then(Said::from(rest.to_owned()), " ") }
}

/// A track, a via, an area or another shape, with its net, where it is, and how long.
fn drawn(name: &str) -> Said {
    let (what, net, after) = brackets(name).unwrap_or_else(|| {
        let (what, rest) = name.split_once(' ').unwrap_or((name, ""));
        (what.to_owned(), String::new(), rest.to_owned())
    });
    let is_via = what == "Via";
    let of_net = ["Track", "Via", "Zone"].iter().any(|w| what.starts_with(w));
    let what = kind_of(&what.replace(" (arc)", ""));
    // A via goes through all layers, mostly.
    let after = if is_via { "" } else { after.split(", priority").next().unwrap_or("") };
    let after = in_plain_layers(&after.replace("length ", "").replace(" - ", " to "));
    let what = match net.as_str() {
        // Drawings have none, mostly. Of others, its end is what matters there, and which one it is.
        "<no net>" if of_net => say!("{what} without a net"),
        "" | "<no net>" => what,
        net if net.starts_with("unconnected-(") => what,
        net => what.then(connected(&net), " "),
    };
    if after.is_empty() { what } else { what.then(after, " ") }
}

/// A layer in the words of the list of layers, and a length without zeros at its end.
fn plain_layer(name: &str) -> Said {
    let inner = name.strip_prefix("In").and_then(|l| l.strip_suffix(".Cu"));
    if let Some(n) = inner.filter(|n| n.parse::<u8>().is_ok()) {
        return say!("inner {n}");
    }
    if let Some(mm) = name.strip_suffix(" mm").and_then(|n| n.parse::<f64>().ok()) {
        // Nobody looks for a track by its thousandths.
        let mm = if mm >= 0.1 { (mm * 100.0).round() / 100.0 } else { mm };
        return Said::measure(format!("{mm} mm"));
    }
    match name {
        "F.Cu" => say!("the front"),
        "B.Cu" => say!("the back"),
        "F.Silkscreen" => say!("the front print"),
        "B.Silkscreen" => say!("the back print"),
        "F.Mask" => say!("the front mask"),
        "B.Mask" => say!("the back mask"),
        "F.Paste" => say!("the front paste"),
        "B.Paste" => say!("the back paste"),
        "F.Adhesive" => say!("the front glue"),
        "B.Adhesive" => say!("the back glue"),
        "F.Courtyard" => say!("the front room"),
        "B.Courtyard" => say!("the back room"),
        "F.Fab" => say!("the front assembly"),
        "B.Fab" => say!("the back assembly"),
        "Edge.Cuts" => say!("the board edge"),
        _ => Said::name(name.to_owned()),
    }
}

/// The layer as in the list of layers: "on F.Cu, 3 mm" is "on the front, 3 mm".
fn in_plain_layers(text: &str) -> Said {
    let Some(start) = text.find("on ").filter(|i| *i == 0 || text[..*i].ends_with(' ')) else {
        return Said::name(text.to_owned());
    };
    let (before, rest) = (text[..start].trim_end(), &text[start + 3..]);
    let one = |part: &str| match part.split_once(" to ") {
        Some((from, to)) => say!("{} to {}", plain_layer(from), plain_layer(to)),
        None => part.strip_suffix(code(" more")).map_or_else(|| plain_layer(part), |n| say!("{n} more")),
    };
    let several = |part: &str| match part.split_once(" and ") {
        Some((a, b)) => say!("{} and {}", one(a), one(b)),
        None => one(part),
    };
    let on = say!("on {}", Said::join(rest.split(", ").map(several), ", "));
    match before.strip_prefix("of ") {
        _ if before.is_empty() => on,
        Some(part) => say!("of {part} {on}"),
        None => Said::name(before.to_owned()).then(on, " "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_have_names_as_one_says_them() {
        for (theirs, ours) in [
            ("Symbol U2 Pin 5 [VIN, Power input, Line]", "U2, pin 5 VIN"),
            ("Symbol U2 Pin 5 [Passive, Line]", "U2, pin 5"),
            ("Symbol #PWR122 Hidden pin 1 [VPP, Power input, Line]", "Power symbol VPP"),
            ("Symbol R1 [R]", "R1"),
            ("Global Label 'SDA'", "Label SDA"),
            ("Vertical Wire, length 2.54 mm", "Wire, 2.54 mm"),
            ("Footprint R1", "R1"),
            ("Reference field of R1", "Name of R1"),
            ("PTH pad 1 [GND] of J1", "J1, pad 1, GND"),
            ("Pad 2 [<no net>] of U1 on F.Cu", "U1, pad 2, not connected"),
            ("Track [GND] on F.Cu, length 3.2 mm", "Track GND on the front, 3.2 mm"),
            ("Track [Net-(D1-A)] on In2.Cu, length 3.2 mm", "Track D1 pin A on inner 2, 3.2 mm"),
            ("Track (arc) [GND] on B.Cu, length 3.2 mm", "Track GND on the back, 3.2 mm"),
            ("Pad 27 [Net-(IC29-GL-Pad27)] of IC29 on F.Cu", "IC29, pad 27"),
            ("Track [GND] on L2GND, length 3.2 mm", "Track GND on L2GND, 3.2 mm"),
            ("Via [GND] on F.Cu - B.Cu", "Via GND"),
            ("Zone [GND] on F.Cu, priority 0", "Area GND on the front"),
            ("Segment on F.Silkscreen", "Line on the front print"),
            ("Segment of J10 on B.Silkscreen", "Line of J10 on the back print"),
            ("Track [<no net>] on F.Cu, length 40.0000 mm", "Track without a net on the front, 40 mm"),
            ("Polygon [<no net>] of A1 on F.Cu", "Polygon of A1 on the front"),
            ("Rectangle [GND] on B.Cu", "Rectangle GND on the back"),
            ("Zone 'main' [GND] on F.Cu and In1.Cu, priority 2", "Area 'main' GND on the front and inner 1"),
            ("Rule Area on F.Cu, In1.Cu and 2 more", "Keep-out area on the front, inner 1 and 2 more"),
            ("NPTH pad of J12", "Hole of J12"),
            ("PCB text 'rev 2' on F.Mask", "Text 'rev 2' on the front mask"),
            ("Blind via [GND] on F.Cu - In1.Cu", "Blind via GND on the front to inner 1"),
        ] {
            assert_eq!(item(theirs), ours);
        }
    }

    #[test]
    fn the_net_of_an_item_is_found() {
        let net = |name| net_in(name);
        assert_eq!(net("Track [/D[0]] on F.Cu, length 3.2 mm").map(|n| n.english().to_owned()).as_deref(), Some("D[0]"));
        assert_eq!(net("Pad 2 [GND] of U1 on F.Cu").map(|n| n.english().to_owned()).as_deref(), Some("GND"));
        assert_eq!(net("Pad 2 [<no net>] of U1 on F.Cu"), None);
        assert_eq!(net("Footprint R1"), None);
    }

    #[test]
    fn no_kind_keeps_the_words_of_a_specialist() {
        let odd = ["violation", "dangling", "Hierarchical", "courtyard", "annular", "Silkscreen"];
        for title in OnBoard::ALL.iter().map(|k| on_board(*k)) {
            assert!(!odd.iter().any(|w| title.english().contains(w)), "{title:?}");
        }
        for title in OnPage::ALL.iter().map(|k| on_page(*k)) {
            assert!(!odd.iter().any(|w| title.english().contains(w)), "{title:?}");
        }
    }
}
