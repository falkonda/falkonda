// Made from KiCad's source and changed, 2026. Copyright The KiCad Developers, GPL-3.0-or-later; see NOTICES.txt.
use ecad_say::{Said, say};
use ecad_sexpr::NodeId;
use std::fmt;

/// What an update did, or would do.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub changes: Vec<Change>,
    /// What needs a look, and what could not be done.
    pub notes: Vec<Note>,
    /// The new footprints, for placing them.
    pub added: Vec<NodeId>,
}

impl Report {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Change {
    /// Index into the list of components. `None` for tracks and for parts not in the schematic.
    pub component: Option<usize>,
    /// The footprint, track, via, drawing or zone. `None` if it is not on the board yet.
    pub node: Option<NodeId>,
    pub reference: String,
    pub what: What,
}

#[derive(Clone, PartialEq, Debug)]
pub enum What {
    Added {
        footprint: String,
    },
    Replaced {
        from: String,
        to: String,
    },
    Removed,
    /// It was there for a variant that no longer wants it.
    RemovedVariant {
        footprint: String,
    },
    /// The board lists a variant, or lists it with another description.
    Variant {
        name: String,
    },
    VariantGone {
        name: String,
    },
    /// The same as [`What::Attribute`], in one variant.
    VariantAttribute {
        variant: String,
        name: &'static str,
        on: bool,
    },
    /// Nothing about the part is different in this variant any more.
    VariantSame {
        variant: String,
    },
    /// The text of a field in one variant.
    VariantField {
        variant: String,
        name: String,
        to: String,
    },
    Reference {
        from: String,
    },
    Value {
        from: String,
        to: String,
    },
    /// Which symbol the footprint belongs to. Empty if it now belongs to none.
    Link {
        to: String,
    },
    /// `None` where the field is not there.
    Field {
        name: String,
        from: Option<String>,
        to: Option<String>,
    },
    Sheet {
        from: String,
        to: String,
    },
    SheetFile {
        to: String,
    },
    Filters {
        to: String,
    },
    Attribute {
        name: &'static str,
        on: bool,
    },
    /// Which pads are joined inside the part.
    Jumpers,
    Units,
    Classes {
        from: Vec<String>,
        to: Vec<String>,
    },
    /// Empty names are for no net.
    Net {
        pad: String,
        from: String,
        to: String,
    },
    /// A track, via, drawing or zone follows the pads that it is connected to.
    Rewired {
        item: &'static str,
        from: String,
        to: String,
    },
}

impl Change {
    pub fn said(&self) -> Said {
        self.said_of(name(&self.reference))
    }

    /// The same for the parts `r`, of which all this is true.
    pub fn said_of(&self, r: Said) -> Said {
        match &self.what {
            What::Added { footprint } => say!("Add {r} ({footprint})", footprint = name(footprint)),
            What::Replaced { from, to } => say!("Change the footprint of {r} from {from} to {to}", from = name(from), to = name(to)),
            What::Removed => say!("Remove {r}, which is not in the schematic"),
            What::RemovedVariant { footprint } => say!("Remove {r} ({footprint}), which no variant uses", footprint = name(footprint)),
            What::Variant { name: variant } => say!("Note the variant {variant}", variant = name(variant)),
            What::VariantGone { name: variant } => say!("Forget the variant {variant}", variant = name(variant)),
            What::VariantAttribute { variant, name: mark, on: true } => say!("In {variant}, {r} is marked: {mark}", variant = name(variant), mark = Said::known(*mark)),
            What::VariantAttribute { variant, name: mark, .. } => say!("In {variant}, {r} is not marked: {mark}", variant = name(variant), mark = Said::known(*mark)),
            What::VariantSame { variant } => say!("In {variant}, {r} is as usual", variant = name(variant)),
            What::VariantField { variant, name: field, to } => {
                say!("In {variant}, the field {field} of {r} is '{to}'", variant = name(variant), field = name(field), to = name(to))
            }
            What::Reference { from } => say!("Rename {from} to {r}", from = name(from)),
            What::Value { from, to } => say!("Change the value of {r} from '{from}' to '{to}'", from = name(from), to = name(to)),
            What::Link { to } if to.is_empty() => say!("Unlink {r} from its old symbol"),
            What::Link { .. } => say!("Link {r} to its symbol"),
            What::Field { name: field, from: None, to } => {
                say!("Add the field {field} to {r}: '{to}'", field = name(field), to = name(to.as_deref().unwrap_or("")))
            }
            What::Field { name: field, to: None, .. } => say!("Remove the field {field} from {r}", field = name(field)),
            What::Field { name: field, from: Some(from), to: Some(to) } => {
                say!("Change the field {field} of {r} from '{from}' to '{to}'", field = name(field), from = name(from), to = name(to))
            }
            What::Sheet { to, .. } => say!("Move {r} to the sheet {to}", to = name(to)),
            What::SheetFile { to } => say!("Note that {r} is in the file {to}", to = name(to)),
            What::Filters { .. } => say!("Update which footprints fit {r}"),
            What::Attribute { name: mark, on: true } => say!("Mark {r} as {mark}", mark = Said::known(*mark)),
            What::Attribute { name: mark, on: false } => say!("{r} is no longer {mark}", mark = Said::known(*mark)),
            What::Jumpers => say!("Update which pads of {r} are joined inside"),
            What::Units => say!("Update the units of {r}"),
            What::Classes { to, .. } if to.is_empty() => say!("{r} is no longer in a component class"),
            What::Classes { to, .. } => say!("Put {r} into the component class {to}", to = name(&to.join(", "))),
            What::Net { pad, from, to } if to.is_empty() => say!("Disconnect {r} pad {pad} from {from}", pad = name(pad), from = net(from)),
            What::Net { pad, from, to } if from.is_empty() => say!("Connect {r} pad {pad} to {to}", pad = name(pad), to = net(to)),
            What::Net { pad, from, to } => say!("Reconnect {r} pad {pad} from {from} to {to}", pad = name(pad), from = net(from), to = net(to)),
            What::Rewired { item, from, to } => say!("Reconnect a {item} from {from} to {to}", item = Said::known(*item), from = net(from), to = net(to)),
        }
    }
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.said().english())
    }
}

/// What a person called something, which no language changes.
fn name(text: &str) -> Said {
    Said::name(text.to_owned())
}

fn net(text: &str) -> Said {
    Said::name(ecad_sexpr::markup::unescape(text))
}

#[derive(Clone, PartialEq, Debug)]
pub struct Note {
    pub component: Option<usize>,
    pub node: Option<NodeId>,
    pub reference: String,
    pub kind: NoteKind,
}

#[derive(Clone, PartialEq, Debug)]
pub enum NoteKind {
    NoFootprint,
    FootprintNotFound {
        footprint: String,
        why: Said,
    },
    /// No library has the footprint, but this board does.
    FromBoard {
        footprint: String,
        board: String,
    },
    /// The footprint would have to change or go, but is locked.
    Locked,
    /// The schematic names a footprint without its library.
    NoLibrary {
        footprint: String,
    },
    PadWithoutPin {
        pad: String,
    },
    PinWithoutPad {
        pin: String,
        footprint: String,
    },
    PinWithoutNumber,
    /// The board file is too old to hold variants.
    NoVariants,
    /// A track, via or zone is on a net that the schematic does not have.
    UnknownNet {
        item: &'static str,
        net: String,
    },
}

impl NoteKind {
    /// Whether something the schematic asks for is missing on the board.
    pub fn is_error(&self) -> bool {
        use NoteKind::*;
        matches!(
            self,
            NoFootprint | FootprintNotFound { .. } | PinWithoutPad { .. } | PinWithoutNumber
        )
    }
}

impl Note {
    pub fn said(&self) -> Said {
        self.said_of(name(&self.reference))
    }

    /// The same for the parts `r`, of which all this is true.
    pub fn said_of(&self, r: Said) -> Said {
        match &self.kind {
            NoteKind::NoFootprint => say!("{r} has no footprint"),
            NoteKind::FootprintNotFound { footprint, why } => say!("The footprint {footprint} of {r} cannot be used: {why}", footprint = name(footprint), why = why.clone()),
            NoteKind::FromBoard { footprint, board } => {
                say!("No library has the footprint {footprint} of {r}, so it is copied from {board}", footprint = name(footprint), board = name(board))
            }
            NoteKind::Locked => say!("{r} is locked and stays as it is"),
            NoteKind::NoLibrary { footprint } => say!("The footprint {footprint} of {r} does not say which library it is from", footprint = name(footprint)),
            NoteKind::PadWithoutPin { pad } => say!("The symbol of {r} has no pin for pad {pad}", pad = name(pad)),
            NoteKind::PinWithoutPad { pin, footprint } => say!("The footprint {footprint} of {r} has no pad for pin {pin}", footprint = name(footprint), pin = name(pin)),
            NoteKind::PinWithoutNumber => say!("The symbol of {r} has pins without a number"),
            NoteKind::NoVariants => say!(
                "The variants stay in the schematic: the board file is from before KiCad 8 and \
                 cannot hold them until it is saved once by a newer version"
            ),
            NoteKind::UnknownNet { item, net: on } => say!("A {item} is on the net {net}, which the schematic does not have", item = Said::known(*item), net = net(on)),
        }
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.said().english())
    }
}
