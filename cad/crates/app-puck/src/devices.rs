//! The 3D mice that are known: USB vendor and product IDs, how each sends its axes, and the
//! names of its buttons.

/// 3Dconnexion's vendor ID from when the company was part of Logitech.
pub const VID_LOGITECH: u16 = 0x046d;
/// 3Dconnexion's own vendor ID.
pub const VID_3DCONNEXION: u16 = 0x256f;

/// How a device sends its six axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Report 1 carries translation (3 × i16), report 2 rotation (3 × i16).
    Separate,
    /// Report 1 carries all six axes (6 × i16).
    Combined,
    /// Nobody knows: all six in report 1 if they fit in there, until a report 2 comes.
    Unknown,
}

/// Which button layout a device has, for button names and default actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Two side buttons, Left and Right.
    TwoButton,
    /// SpaceMouse Pro and Pro Wireless (and the Universal Receiver, which they use).
    Pro,
    /// SpaceMouse Enterprise: the Pro's buttons and more.
    Enterprise,
    SpacePilotPro,
    SpaceExplorer,
    /// Buttons without known names: they are `Button 1`, `Button 2` and so on.
    Unnamed,
    /// A device read through spacenavd, which does not say which model it is. Buttons are
    /// unnamed; buttons 1 and 2 (Left and Right, or Menu and Fit, on most models) keep their
    /// usual defaults.
    Spacenavd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    pub vid: u16,
    pub pid: u16,
    pub name: &'static str,
    pub format: Format,
    pub layout: Layout,
}

const fn m(vid: u16, pid: u16, name: &'static str, format: Format, layout: Layout) -> Model {
    Model { vid, pid, name, format, layout }
}

use Format::{Combined, Separate, Unknown};
use Layout::*;

/// Every six-axis device with a sourced product ID.
pub const MODELS: &[Model] = &[
    m(VID_LOGITECH, 0xc603, "SpaceMouse Plus XT", Separate, Unnamed),
    m(VID_LOGITECH, 0xc605, "CadMan", Separate, Unnamed),
    m(VID_LOGITECH, 0xc606, "SpaceMouse Classic", Separate, Unnamed),
    m(VID_LOGITECH, 0xc621, "Spaceball 5000", Separate, Unnamed),
    m(VID_LOGITECH, 0xc623, "SpaceTraveler", Separate, Unnamed),
    m(VID_LOGITECH, 0xc625, "SpacePilot", Separate, Unnamed),
    m(VID_LOGITECH, 0xc626, "SpaceNavigator", Separate, TwoButton),
    m(VID_LOGITECH, 0xc627, "SpaceExplorer", Separate, SpaceExplorer),
    m(VID_LOGITECH, 0xc628, "SpaceNavigator for Notebooks", Separate, TwoButton),
    m(VID_LOGITECH, 0xc629, "SpacePilot Pro", Separate, SpacePilotPro),
    m(VID_LOGITECH, 0xc62b, "SpaceMouse Pro", Separate, Pro),
    m(VID_3DCONNEXION, 0xc62e, "SpaceMouse Wireless", Combined, TwoButton),
    m(VID_3DCONNEXION, 0xc62f, "SpaceMouse Wireless", Combined, TwoButton),
    m(VID_3DCONNEXION, 0xc631, "SpaceMouse Pro Wireless", Combined, Pro),
    m(VID_3DCONNEXION, 0xc632, "SpaceMouse Pro Wireless", Combined, Pro),
    m(VID_3DCONNEXION, 0xc633, "SpaceMouse Enterprise", Combined, Enterprise),
    m(VID_3DCONNEXION, 0xc635, "SpaceMouse Compact", Separate, TwoButton),
    m(VID_3DCONNEXION, 0xc636, "SpaceMouse Module", Combined, Unnamed),
    m(VID_3DCONNEXION, 0xc638, "SpaceMouse Pro Wireless", Combined, Pro),
    m(VID_3DCONNEXION, 0xc63a, "SpaceMouse Wireless", Combined, TwoButton),
    m(VID_3DCONNEXION, 0xc641, "SpaceMouse", Separate, Unnamed),
    m(VID_3DCONNEXION, 0xc652, "3Dconnexion Universal Receiver", Combined, Pro),
];

/// 3Dconnexion devices that are not six-axis controllers: CadMouse models, keyboards and
/// numpads. They share the vendor ID, so they are excluded by product ID.
pub const NOT_3D_MICE: &[u16] =
    &[0xc62c, 0xc650, 0xc651, 0xc654, 0xc655, 0xc656, 0xc657, 0xc658, 0xc664, 0xc665, 0xc668];

/// What a device is taken for, or `None` if it is not a 3D mouse. One by 3Dconnexion that is in neither table is newer than they are.
pub fn lookup(vid: u16, pid: u16) -> Option<Model> {
    if let Some(m) = MODELS.iter().find(|m| m.vid == vid && m.pid == pid) {
        return Some(*m);
    }
    (vid == VID_3DCONNEXION && !NOT_3D_MICE.contains(&pid)).then(|| m(vid, pid, "3Dconnexion 3D mouse", Unknown, Unnamed))
}

/// The one to read, if this interface of a device has the axes. `says` is whether it calls itself a controller with several
/// axes: with that, one somebody built by hand counts as well. A receiver has other interfaces, such as that of a CadMouse.
pub fn with_axes(vid: u16, pid: u16, says: bool) -> Option<Model> {
    match lookup(vid, pid) {
        Some(m) => (says || vid == VID_LOGITECH).then_some(m),
        None => (says && !(vid == VID_3DCONNEXION && NOT_3D_MICE.contains(&pid))).then(|| m(vid, pid, "3D mouse", Unknown, Unnamed)),
    }
}

/// Button labels, as (button number, label).
type Labels = &'static [(u16, &'static str)];

/// Named buttons, by button number (bit index in report 3, plus one; the same number report
/// 0x1C sends).
const TWO_BUTTON: Labels = &[(1, "Left"), (2, "Right")];
const PRO: Labels = &[
    (1, "Menu"),
    (2, "Fit"),
    (3, "T"),
    (5, "R"),
    (6, "F"),
    (9, "Roll"),
    (13, "1"),
    (14, "2"),
    (15, "3"),
    (16, "4"),
    (23, "Esc"),
    (24, "Alt"),
    (25, "Shift"),
    (26, "Ctrl"),
    (27, "Lock"),
];
const ENTERPRISE_EXTRA: Labels = &[
    (11, "ISO"),
    (17, "5"),
    (18, "6"),
    (19, "7"),
    (20, "8"),
    (21, "9"),
    (22, "10"),
    (36, "Enter"),
    (37, "Delete"),
    (77, "11"),
    (78, "12"),
    (103, "V1"),
    (104, "V2"),
    (105, "V3"),
    (175, "Tab"),
    (176, "Space"),
];
// The number keys 1 to 5 are left unnamed: the sources disagree on their bits.
const SPACEPILOT_PRO: Labels = &[
    (1, "Menu"),
    (2, "Fit"),
    (3, "T"),
    (5, "R"),
    (6, "F"),
    (9, "Roll"),
    (11, "ISO"),
    (23, "Esc"),
    (24, "Alt"),
    (25, "Shift"),
    (26, "Ctrl"),
    (27, "Lock"),
    (28, "Pan/Zoom"),
    (29, "Dominant"),
    (30, "Plus"),
    (31, "Minus"),
];
const SPACE_EXPLORER: Labels = &[
    (1, "1"),
    (2, "2"),
    (3, "T"),
    (4, "L"),
    (5, "R"),
    (6, "F"),
    (7, "Esc"),
    (8, "Alt"),
    (9, "Shift"),
    (10, "Ctrl"),
    (11, "Fit"),
    (12, "Menu"),
    (13, "Plus"),
    (14, "Minus"),
    (15, "2D"),
];

impl Layout {
    fn named(self) -> (Labels, Labels) {
        match self {
            TwoButton => (TWO_BUTTON, &[]),
            Pro => (PRO, &[]),
            Enterprise => (PRO, ENTERPRISE_EXTRA),
            SpacePilotPro => (SPACEPILOT_PRO, &[]),
            SpaceExplorer => (SPACE_EXPLORER, &[]),
            Unnamed | Spacenavd => (&[], &[]),
        }
    }

    /// What is printed on a button, if something is.
    pub fn button_name(self, number: u16) -> Option<&'static str> {
        let (a, b) = self.named();
        a.iter().chain(b).find(|(n, _)| *n == number).map(|(_, label)| *label)
    }
}

/// What a button does as long as nobody chose something else, in the words of `app/src/fly.rs`. The left one (or Menu) opens the search and the
/// right one (or Fit) shows everything, as the driver of the maker does it; the others are what is written on them.
pub fn usual(layout: Layout, number: u16) -> &'static str {
    match (layout, number, layout.button_name(number).unwrap_or("")) {
        (Spacenavd | Unnamed, 1, _) | (_, _, "Left" | "Menu") => "find",
        (Spacenavd | Unnamed, 2, _) | (_, _, "Right" | "Fit") => "fit",
        (_, _, "T") => "top",
        (_, _, "F") => "front",
        (SpaceExplorer, _, "L") => "left",
        (_, _, "R") => "right",
        (_, _, "ISO") => "corner",
        (_, _, "Esc") => "esc",
        (_, _, "Lock") => "turns",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_finds_models_and_skips_other_3dconnexion_devices() {
        let compact = lookup(0x256f, 0xc635).map(|m| (m.name, m.format, m.layout));
        assert_eq!(compact, Some(("SpaceMouse Compact", Format::Separate, Layout::TwoButton)));
        assert_eq!(lookup(0x046d, 0xc626).map(|m| m.name), Some("SpaceNavigator"));
        // A CadMouse is not a 3D mouse, and neither is one by Logitech.
        assert_eq!((lookup(0x256f, 0xc650), lookup(0x046d, 0xc077)), (None, None));
        // A model newer than this table is read all the same.
        assert_eq!(lookup(0x256f, 0xc6ff).map(|m| (m.format, m.layout)), Some((Format::Unknown, Layout::Unnamed)));
        for (i, a) in MODELS.iter().enumerate() {
            assert!(MODELS[i + 1..].iter().all(|b| (a.vid, a.pid) != (b.vid, b.pid)), "{a:?}");
            assert!(!(a.vid == VID_3DCONNEXION && NOT_3D_MICE.contains(&a.pid)), "{a:?}");
        }
    }

    #[test]
    fn buttons_do_what_is_written_on_them() {
        assert_eq!([usual(TwoButton, 1), usual(TwoButton, 2), usual(Pro, 1), usual(Pro, 2), usual(Pro, 3), usual(Enterprise, 11)], ["find", "fit", "find", "fit", "top", "corner"]);
        assert_eq!([usual(SpaceExplorer, 11), usual(SpaceExplorer, 4), usual(Unnamed, 1), usual(Spacenavd, 2), usual(Spacenavd, 3)], ["fit", "left", "find", "fit", ""]);
    }
}
