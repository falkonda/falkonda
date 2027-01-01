//! Line icons on a 24 by 24 grid.

use zeno::{Cap, Fill, Join, Mask, Stroke, Style, Transform};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    After,
    Arc,
    Before,
    Below,
    Bus,
    Circle,
    Line,
    Outline,
    Polygon,
    Rectangle,
    Rounded,
    Ring,
    Ell,
    Zone,
    KeepOut,
    Slot,
    KeepDrawings,
    Model3d,
    Logo,
    BoxedLabel,
    Barcode,
    NumberPages,
    PushAside,
    Array,
    KeyLayout,
    NetTie,
    DefinePair,
    LabelPins,
    SquareEnds,
    BareTracks,
    RouterOut,
    RouterBack,
    TurnView,
    Magnet,
    Keyboard,
    Measure,
    Note,
    Check,
    Update,
    Label,
    Pin,
    Lengths,
    Fanout,
    Rows,
    Stroke,
    Pointer,
    Text,
    Track,
    Unused,
    Wire,
    Close,
    Sound,
    /// An AI program.
    Star,
    Silent,
    Copy,
    Cube,
    Delete,
    Eye,
    EyeOff,
    File,
    Fit,
    Flip,
    Folder,
    Lock,
    /// The logo without its stone. `Ui::mark` draws both.
    Mark,
    Stone,
    Move,
    /// A new version of the app.
    Newer,
    /// Something to be told to those who make the app.
    Letter,
    Panels,
    Part,
    Plug,
    Power,
    Redo,
    Save,
    Search,
    Turn,
    LineLeft,
    LineMiddle,
    LineRight,
    LineTop,
    LineCentre,
    LineBottom,
    SpreadAcross,
    SpreadDown,
    ToGrid,
    Undo,
    What,
    // One for each command, see `tools.rs`.
    NewFile,
    Ticks,
    Windows,
    Home,
    History,
    Reload,
    FolderIn,
    Flag,
    Script,
    Sliders,
    Palette,
    Ruler,
    Info,
    Pencil,
    Ohm,
    Width,
    Pads,
    TurnBack,
    OtherSide,
    Cut,
    Paste,
    Duplicate,
    Follow,
    Replace,
    Table,
    SelectAll,
    Net,
    Alike,
    Beside,
    Hash,
    Tidy,
    Usual,
    Names,
    Chip,
    Cross,
    Arrange,
    Whole,
    Compare,
    Flex,
    Around,
    /// A coil, for supplies.
    Coil,
    /// A coil made of tracks.
    Spiral,
    Block,
    Repeat,
    /// Equal parts in a ring.
    Pattern,
    Shelf,
    Team,
    NewerPart,
    FromSheet,
    DrawSymbol,
    DrawPads,
    AddParts,
    Give,
    Variants,
    Route,
    Pair,
    Wishes,
    Rules,
    RoundOff,
    SquareOff,
    Fill,
    FillSome,
    Teardrop,
    NextLoose,
    Loose,
    Mistake,
    Repair,
    Returns,
    Pairs,
    Radio,
    Encase,
    Product,
    Remark,
    Review,
    Differs,
    SwitchOn,
    Plots,
    Measured,
    Heat,
    Spark,
    Quiet,
    Swing,
    Wrong,
    Broken,
    Hourglass,
    Battery,
    Crack,
    Cycling,
    Scales,
    Analyzer,
    ZoomTo,
    Closer,
    Further,
    Front,
    Back,
    AllCopper,
    OnFront,
    OnBack,
    Switch,
    OpenSheet,
    SheetAbove,
    NextSheet,
    PreviousSheet,
    Signal,
    Factory,
    Buy,
    Soldering,
    Drawing,
    Print,
    Panel,
    Probes,
    Balance,
    Backdrill,
    Coins,
    StepFile,
    Turning,
    Code,
    Gltf,
    BoardView,
    Etch,
    Mill,
    Photo,
    Pinout,
    Stencil,
    Share,
    Meter,
    Tools,
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Icon::Ticks => "M4 6 L5.8 8 L9 4.2 M4 12 L5.8 14 L9 10.2 M4 18 L5.8 20 L9 16.2 M12.5 6.5 L20 6.5 M12.5 12.5 L20 12.5 M12.5 18.5 L20 18.5",
            Icon::NewFile => "M6 3.5 L13 3.5 L18.5 9 L18.5 20.5 L6 20.5 Z M12.2 11 L12.2 17 M9.2 14 L15.2 14",
            Icon::Windows => "M4 4 L16 4 L16 14 L4 14 Z M8 14 L8 20 L20 20 L20 9 L16 9",
            Icon::Home => "M4 11.5 L12 4.5 L20 11.5 M6.5 9.5 L6.5 19.5 L17.5 19.5 L17.5 9.5",
            Icon::History => "M4.5 12 C4.5 7.5 8 4.5 12 4.5 C16.4 4.5 19.5 7.9 19.5 12 C19.5 16.4 16.4 19.5 12 19.5 C9 19.5 6.7 18 5.5 15.8 M2.6 9.6 L4.5 12.3 L7.3 10.2 M12 8 L12 12.3 L15 14",
            Icon::Reload => "M19 8 C17.6 5.8 15 4.5 12 4.5 C7.8 4.5 4.5 7.8 4.5 12 C4.5 16.2 7.8 19.5 12 19.5 C15.3 19.5 18 17.5 19 14.6 M19.5 4 L19.5 8.5 L15 8.5",
            Icon::FolderIn => "M3.5 6 L9 6 L11 8.5 L20.5 8.5 L20.5 19 L3.5 19 Z M12 10.8 L12 16 M9.6 13.7 L12 16.1 L14.4 13.7",
            Icon::Flag => "M5.5 20.5 L5.5 4 L18 4 L15 8 L18 12 L5.5 12",
            Icon::Script => "M8 7 L3.5 12 L8 17 M16 7 L20.5 12 L16 17 M13.5 5 L10.5 19",
            Icon::Sliders => "M4 7 L12 7 M16 7 L20 7 M14 5 L14 9 M4 12 L6 12 M10 12 L20 12 M8 10 L8 14 M4 17 L13 17 M17 17 L20 17 M15 15 L15 19",
            Icon::Palette => "M12 20 C7.6 20 4 16.4 4 12 C4 7.6 7.6 4 12 4 C16.4 4 20 7.3 20 11 C20 13.5 18 15 15.8 15 C13 15 13 16.5 13.7 17.5 C14.4 18.7 13.6 20 12 20 Z M8 12 L8 12.1 M10 8.3 L10 8.4 M14.5 8.3 L14.5 8.4",
            Icon::Ruler => "M3 15 L15 3 L21 9 L9 21 Z M7 11 L9 13 M10 8 L13 11 M13 5 L15 7",
            Icon::Info => "M20 12 C20 16.4 16.4 20 12 20 C7.6 20 4 16.4 4 12 C4 7.6 7.6 4 12 4 C16.4 4 20 7.6 20 12 Z M12 11 L12 16.3 M12 7.8 L12 7.9",
            Icon::Pencil => "M4.5 19.5 L5.5 15 L16 4.5 L19.5 8 L9 18.5 Z M13.5 7 L17 10.5",
            Icon::Ohm => "M6 19.5 L10 19.5 L10 17.5 C7 16.5 5.5 14 5.5 11 C5.5 7.3 8.3 4.5 12 4.5 C15.7 4.5 18.5 7.3 18.5 11 C18.5 14 17 16.5 14 17.5 L14 19.5 L18 19.5",
            Icon::Width => "M4 8 L20 8 M4 16 L20 16 M12 2.8 L12 7.8 M12 16.2 L12 21.2 M10 5.8 L12 7.8 L14 5.8 M10 18.2 L12 16.2 L14 18.2",
            Icon::Pads => "M4 5 L9 5 L9 9 L4 9 Z M4 15 L9 15 L9 19 L4 19 Z M15 5 L20 5 L20 9 L15 9 Z M15 15 L20 15 L20 19 L15 19 Z",
            Icon::TurnBack => "M19.5 4.5 L19.5 9.5 L14.5 9.5 M19.2 9.3 C18 6.4 15.2 4.5 12 4.5 C7.9 4.5 4.5 7.9 4.5 12 C4.5 16.1 7.9 19.5 12 19.5 C15.2 19.5 17.9 17.6 19 14.8",
            Icon::OtherSide => "M4 8.5 L20 8.5 M4 12.5 L20 12.5 M7 8.5 L7 5 L12 5 L12 8.5 M12 16 L12 16.1 M14 12.5 L14 19 M11.5 16.8 L14 19.3 L16.5 16.8",
            Icon::Cut => "M9.1 17.4 C9.1 18.9 8 20 6.5 20 C4.9 20 3.8 18.9 3.8 17.4 C3.8 15.9 4.9 14.8 6.5 14.8 C8 14.8 9.1 15.9 9.1 17.4 Z M20.2 17.4 C20.2 18.9 19.1 20 17.5 20 C16 20 14.9 18.9 14.9 17.4 C14.9 15.9 16 14.8 17.5 14.8 C19.1 14.8 20.2 15.9 20.2 17.4 Z M8.3 15.5 L16.5 4 M15.7 15.5 L7.5 4",
            Icon::Paste => "M8 5 L5.5 5 L5.5 20 L18.5 20 L18.5 5 L16 5 M8.5 3.5 L15.5 3.5 L15.5 7 L8.5 7 Z",
            Icon::Duplicate => "M4 4 L15 4 L15 15 L4 15 Z M9 20 L20 20 L20 9 M9.5 7 L9.5 12 M7 9.5 L12 9.5",
            Icon::Follow => "M4 18 L9 18 L14 10.5 M14 5 L20 5 L20 11 L14 11 Z",
            Icon::Replace => "M4 8 L17 8 M14 5 L17 8 L14 11 M20 16 L7 16 M10 13 L7 16 L10 19",
            Icon::Table => "M4 5 L20 5 L20 19 L4 19 Z M4 9.7 L20 9.7 M4 14.3 L20 14.3 M10 5 L10 19",
            Icon::SelectAll => "M4 8 L4 4 L8 4 M16 4 L20 4 L20 8 M20 16 L20 20 L16 20 M8 20 L4 20 L4 16 M9 9 L15 9 L15 15 L9 15 Z",
            Icon::Net => "M3.5 15.5 L8.5 15.5 L8.5 20.5 L3.5 20.5 Z M15.5 3.5 L20.5 3.5 L20.5 8.5 L15.5 8.5 Z M8.5 18 L18 18 L18 8.5",
            Icon::Alike => "M4 4 L10 4 L10 10 L4 10 Z M14 4 L20 4 L20 10 L14 10 Z M4 14 L10 14 L10 20 L4 20 Z M14 17 L16 19.5 L20.5 14.5",
            Icon::Beside => "M4 6 L11 6 L11 18 L4 18 Z M14.5 9 L20.5 9 M14.5 13 L18.5 13",
            Icon::Hash => "M9 4 L7 20 M17 4 L15 20 M4.5 9 L20 9 M4 15 L19.5 15",
            Icon::Tidy => "M4 5 L10 5 L10 10 L4 10 Z M14 5 L20 5 L20 10 L14 10 Z M4 14 L10 14 L10 19 L4 19 Z M14 14 L20 14 L20 19 L14 19 Z",
            Icon::Usual => "M4 4.5 L8.5 4.5 L8.5 8.5 L4 8.5 Z M4 15.5 L8.5 15.5 L8.5 19.5 L4 19.5 Z M12 12.5 L15 16 L20.5 8.5",
            Icon::Names => "M3.5 17 L7.8 6 L12 17 M5 13.3 L10.6 13.3 M15 9.2 L17.5 7 L17.5 17 M15 17 L20 17",
            Icon::Chip => "M7 7 L17 7 L17 17 L7 17 Z M10 3.5 L10 7 M14 3.5 L14 7 M10 17 L10 20.5 M14 17 L14 20.5 M3.5 10 L7 10 M3.5 14 L7 14 M17 10 L20.5 10 M17 14 L20.5 14",
            Icon::Cross => "M4 7 L8 7 L16 17 L20 17 M4 17 L8 17 L16 7 L20 7 M17.5 4.5 L20 7 L17.5 9.5 M17.5 14.5 L20 17 L17.5 19.5",
            Icon::Arrange => "M4 4 L11 4 L11 9 L4 9 Z M14 4 L20 4 L20 12 L14 12 Z M4 12 L9 12 L9 20 L4 20 Z M12.5 15.5 L20 15.5 L20 20 L12.5 20 Z",
            Icon::Whole => "M4 4 L10 4 L10 9 L4 9 Z M14 15 L20 15 L20 20 L14 20 Z M7 9 L7 17.5 L14 17.5 M14 6.5 L16 8.5 L20 4.5",
            Icon::Compare => "M4 5 L11 5 L11 19 L4 19 Z M14.5 10 L20 10 L20 19 L14.5 19 Z",
            Icon::Flex => "M3.5 9 L9 9 C13 9 11 17 15 17 L20.5 17 M3.5 6 L3.5 12 M20.5 14 L20.5 20",
            Icon::Around => "M9 9 L15 9 L15 15 L9 15 Z M12 9 L12 6.5 M10 6.5 L14 6.5 M10 4 L14 4 M15 12 L17.5 12 M17.5 10 L20.5 10 L20.5 14 L17.5 14 Z M12 15 L12 17.5 M10 17.5 L14 17.5 M10 20 L14 20 M9 12 L4 12",
            Icon::Block => "M4 6 L20 6 L20 18 L4 18 Z M7.5 10 L11 10 L11 14 L7.5 14 Z M11 12 L20 12 M4 12 L7.5 12",
            Icon::Pattern => "M12 6.4 A1.9 1.9 0 1 0 12 2.6 A1.9 1.9 0 1 0 12 6.4 M19.5 13.9 A1.9 1.9 0 1 0 19.5 10.1 A1.9 1.9 0 1 0 19.5 13.9 M12 21.4 A1.9 1.9 0 1 0 12 17.6 A1.9 1.9 0 1 0 12 21.4 M4.5 13.9 A1.9 1.9 0 1 0 4.5 10.1 A1.9 1.9 0 1 0 4.5 13.9 M15 5.2 A7.5 7.5 0 0 1 18.8 9 M18.8 15 A7.5 7.5 0 0 1 15 18.8 M9 18.8 A7.5 7.5 0 0 1 5.2 15 M5.2 9 A7.5 7.5 0 0 1 9 5.2",
            Icon::Repeat => "M4 4 L10 4 L10 10 L4 10 Z M14 14 L20 14 L20 20 L14 20 Z M13.5 7 L17 7 L17 11 M14.8 9 L17 11.2 L19.2 9 M4 14 L10 14 L10 20 L4 20 Z",
            Icon::Shelf => "M4 4 L4 20 M20 4 L20 20 M4 11.5 L20 11.5 M4 19 L20 19 M7.5 6.5 L7.5 11.5 M11 6.5 L11 11.5 M14 7 L16.5 11.5 M8 14.5 L15 14.5 L15 19",
            Icon::Team => "M6.5 5 L10.5 5 L10.5 9 L6.5 9 Z M3.5 19 L3.5 14 L5.5 12 L11.5 12 L13.5 14 L13.5 19 M14 5 L17.5 5 L17.5 9 L14 9 M16 12 L18.5 12 L20.5 14 L20.5 19",
            Icon::NewerPart => "M10 8 L5 8 L5 19 L16 19 L16 14 M5 11.5 L2.5 11.5 M5 15.5 L2.5 15.5 M16 16.5 L18.5 16.5 M20 4 L11.5 12.5 M11.5 8 L11.5 12.5 L16 12.5",
            Icon::FromSheet => "M10 20.5 L5 20.5 L5 3.5 L12 3.5 L16.5 8 L16.5 11 M8 8 L11.5 8 M8 11.5 L12 11.5 M13 14.5 L19 14.5 L19 20.5 L13 20.5 Z M10.8 17.5 L13 17.5 M19 17.5 L21.2 17.5",
            Icon::DrawSymbol => "M4 4.5 L4 16.5 L14 10.5 Z M13 20 L13.7 17.3 L18.5 12.5 L20.5 14.5 L15.7 19.3 Z",
            Icon::DrawPads => "M4 4 L8.5 4 L8.5 8 L4 8 Z M4 13.5 L8.5 13.5 L8.5 17.5 L4 17.5 Z M13.5 4 L18 4 L18 8 L13.5 8 Z M12.5 20 L13.2 17.3 L18 12.5 L20 14.5 L15.2 19.3 Z",
            Icon::AddParts => "M6 4 L18 4 M12 7 L12 17 M8 13.5 L12 17.3 L16 13.5 M5 20.5 L19 20.5",
            Icon::Give => "M12 14 L12 4 M8 7.5 L12 3.7 L16 7.5 M4 13 L4 20 L20 20 L20 13",
            Icon::Variants => "M12 4 L20 8 L12 12 L4 8 Z M4 12 L12 16 L20 12 M4 16 L12 20 L20 16",
            Icon::Route => "M4 5 L9 5 L14 10 L20 10 M4 10.5 L7 10.5 L13 16.5 L20 16.5 M4 19.5 L10 19.5 M14 4.5 L20 4.5",
            Icon::Pair => "M4 10 L9 10 L14 5 L20 5 M4 15.5 L11.3 15.5 L16.3 10.5 L20 10.5",
            Icon::Wishes => "M4 6 L6 8 L9.5 4.5 M13 6.5 L20 6.5 M4 12.5 L6 14.5 L9.5 11 M13 13 L20 13 M4.5 19 L9 19 M13 19 L20 19",
            Icon::Rules => "M4 4 L20 4 L20 9 L4 9 Z M8 4 L8 6.5 M12 4 L12 6.5 M16 4 L16 6.5 M4 14 L20 14 M4 19.5 L20 19.5",
            Icon::RoundOff => "M4 20 L4 13 C4 8 8 4 13 4 L20 4 M12 20 L12 15 C12 13.3 13.3 12 15 12 L20 12",
            Icon::SquareOff => "M4 20 L4 4 L20 4 M12 20 L12 12 L20 12",
            Icon::Fill => "M12 3.8 C15.5 8 17.8 11 17.8 14.2 C17.8 17.5 15.3 20 12 20 C8.7 20 6.2 17.5 6.2 14.2 C6.2 11 8.5 8 12 3.8 Z",
            Icon::FillSome => "M4 8 L4 4 L8 4 M16 4 L20 4 L20 8 M20 16 L20 20 L16 20 M8 20 L4 20 L4 16 M12 7 C14 9.5 15.3 11 15.3 13 C15.3 15 13.8 16.4 12 16.4 C10.2 16.4 8.7 15 8.7 13 C8.7 11 10 9.5 12 7 Z",
            Icon::Teardrop => "M15 6.8 C17.9 6.8 20.2 9.1 20.2 12 C20.2 14.9 17.9 17.2 15 17.2 C12.5 17.2 10 13.2 3.5 12 C10 10.8 12.5 6.8 15 6.8 Z",
            Icon::NextLoose => "M3.5 12 L5 12 M8.5 12 L10.5 12 M14 12 L20 12 M16.5 8.5 L20 12 L16.5 15.5",
            Icon::Loose => "M8 16 L10 14 M13.5 10.5 L16 8 M3.5 17 L7 17 L7 20.5 L3.5 20.5 Z M17 3.5 L20.5 3.5 L20.5 7 L17 7 Z",
            Icon::Mistake => "M12 4 L20.5 19.5 L3.5 19.5 Z M12 10 L12 14 M12 16.7 L12 16.8",
            Icon::Repair => "M20 7.5 C20 10.5 17 12.6 14.2 11.6 L7.5 18.3 C6.7 19.4 5.3 19.4 4.6 18.6 C3.9 17.9 4 16.6 4.9 15.9 L11.8 9.3 C10.9 6.5 13 3.8 16 4 L13.8 6.4 L14.6 9 L17.3 9.8 Z",
            Icon::Returns => "M5 7 L16 7 C18.5 7 20 8.8 20 11.5 C20 14.2 18.5 16 16 16 L6 16 M9 13 L6 16 L9 19",
            Icon::Pairs => "M4 9 L8.5 9 L10.5 5.5 L12.5 9 L20 9 M4 15 L20 15 M4 19 L4 19.1 M20 19 L20 19.1",
            Icon::Radio => "M12 20.5 L12 12 M8.5 9.5 C10.3 7.7 13.7 7.7 15.5 9.5 M5.5 6.5 C9 3.2 15 3.2 18.5 6.5",
            Icon::Encase => "M3.5 8 L12 4 L20.5 8 M5 11.5 L19 11.5 L19 19.5 L5 19.5 Z M8.5 15.5 L15.5 15.5",
            Icon::Product => "M3.5 5 L10 5 L10 11 L3.5 11 Z M14 13 L20.5 13 L20.5 19 L14 19 Z M10 8 L17 8 L17 13",
            Icon::Remark => "M4 5 L20 5 L20 16 L12 16 L8 20 L8 16 L4 16 Z",
            Icon::Review => "M6 4 L18 4 L18 20 L6 20 Z M8.5 9 L9.7 10.2 L11.5 8.2 M13.8 9.2 L15.5 9.2 M8.5 14.5 L9.7 15.7 L11.5 13.7 M13.8 14.7 L15.5 14.7",
            Icon::Differs => "M4 5 L10 5 L10 19 L4 19 Z M14 5 L20 5 L20 19 L14 19 Z M6 12 L8 12 M16 12 L18 12 M17 11 L17 13",
            Icon::SwitchOn => "M12 3.5 L12 11 M7.5 6.5 C5.5 7.9 4.5 10 4.5 12.2 C4.5 16.3 7.8 19.6 12 19.6 C16.2 19.6 19.5 16.3 19.5 12.2 C19.5 10 18.5 7.9 16.5 6.5",
            Icon::Plots => "M4 4 L4 20 L20 20 M6.5 15 C8.5 6 10.5 6 12.5 11 C14.5 16.5 16.5 16.5 19 7",
            Icon::Measured => "M3.5 5 L20.5 5 L20.5 19 L3.5 19 Z M6 14.5 L9 14.5 L9 9 L13 9 L13 14.5 L16 14.5 L18 10.5 M6 16.5 C10.5 16.5 9.5 11 11.5 11 C13.5 11 13 16.5 18 16.5",
            Icon::Heat => "M10 5.5 C10 3.2 14 3.2 14 5.5 L14 13.5 C17.3 15.6 15.8 20.3 12 20.3 C8.2 20.3 6.7 15.6 10 13.5 Z M12 9 L12 16.5",
            Icon::Spark => "M13 3.5 L5.5 13.5 L11.5 13.5 L10.5 20.5 L18.5 10 L12.5 10 Z",
            Icon::Quiet => "M3 12 L4.5 6 L6.5 18 L8.5 6 L10 12 M12.5 4 L12.5 20 M15 12 L21 12",
            Icon::Swing => "M3 12 L6 12 C7.5 2 9 2 10.5 12 C11.7 19 12.8 19 14 12 C14.8 8 15.7 8 16.5 12 C17 14 17.6 14 18 12 L21 12",
            Icon::Wrong => "M8 3 L8 8 M16 3 L16 8 M5 8 L19 8 L19 12 L15 16 L9 16 L5 12 Z M12 16 L12 21 M3 21 L21 3",
            Icon::Broken => "M3.5 7 L10 7 L8 12 L10 17 L3.5 17 Z M14 7 L20.5 7 L20.5 17 L14 17 L12 12 Z",
            Icon::Hourglass => "M6 4 L18 4 M6 20 L18 20 M7.5 4 C7.5 9 16.5 15 16.5 20 M16.5 4 C16.5 9 7.5 15 7.5 20",
            Icon::Cycling => "M3 18 L6 18 L6 7 L11 7 L11 18 L14.5 18 L14.5 7 L21 7",
            Icon::Battery => "M4 8 L17.5 8 L17.5 16 L4 16 Z M20 10.5 L20 13.5 M7 11 L7 13 M10 11 L10 13",
            Icon::Crack => "M3 18 L21 18 M7 18 L7 15 M17 18 L17 15 M5 6 L19 6 L19 15 L5 15 Z M13 6 L10.5 9.5 L13.5 11.5 L11 15",
            Icon::Scales => "M3.5 15 C3.5 9.5 7.5 6 12 6 C16.5 6 20.5 9.5 20.5 15 Z M12 15 L16 9.5 M6.5 11 L8 12 M12 6 L12 8 M3.5 19 L20.5 19",
            Icon::Analyzer => "M20 12 C20 16.4 16.4 20 12 20 C7.6 20 4 16.4 4 12 C4 7.6 7.6 4 12 4 C16.4 4 20 7.6 20 12 Z M4 12 L20 12 M20 12 C20 14.8 17.8 17 15 17 C12.2 17 10 14.8 10 12 C10 9.2 12.2 7 15 7 C17.8 7 20 9.2 20 12 Z",
            Icon::ZoomTo => "M4 8 L4 4 L8 4 M16 4 L20 4 L20 8 M20 16 L20 20 L16 20 M8 20 L4 20 L4 16 M12 8.5 L12 15.5 M8.5 12 L15.5 12",
            Icon::Closer => "M16.5 10.5 C16.5 13.8 13.8 16.5 10.5 16.5 C7.2 16.5 4.5 13.8 4.5 10.5 C4.5 7.2 7.2 4.5 10.5 4.5 C13.8 4.5 16.5 7.2 16.5 10.5 Z M15 15 L20 20 M10.5 8 L10.5 13 M8 10.5 L13 10.5",
            Icon::Further => "M16.5 10.5 C16.5 13.8 13.8 16.5 10.5 16.5 C7.2 16.5 4.5 13.8 4.5 10.5 C4.5 7.2 7.2 4.5 10.5 4.5 C13.8 4.5 16.5 7.2 16.5 10.5 Z M15 15 L20 20 M8 10.5 L13 10.5",
            Icon::Front => "M12 4.5 L20 9 L12 13.5 L4 9 Z M4 15 L12 19.5 L20 15",
            Icon::Back => "M4 9 L12 4.5 L20 9 M12 10.5 L20 15 L12 19.5 L4 15 Z",
            Icon::AllCopper => "M12 3.5 L20 8 L12 12.5 L4 8 Z M12 11.5 L20 16 L12 20.5 L4 16 Z",
            Icon::OnFront => "M12 10.5 L20 15 L12 19.5 L4 15 Z M12 7.5 L12 2.8 M9.5 5.2 L12 2.8 L14.5 5.2",
            Icon::OnBack => "M12 4.5 L20 9 L12 13.5 L4 9 Z M12 16.5 L12 21.2 M9.5 18.8 L12 21.2 L14.5 18.8",
            Icon::Switch => "M4 4 L14 4 L14 14 L4 14 Z M10 17 L10 20 L20 20 L20 10 L17 10",
            Icon::OpenSheet => "M6 3.5 L18 3.5 L18 20.5 L6 20.5 Z M12 8 L12 15 M9 12.3 L12 15.3 L15 12.3",
            Icon::SheetAbove => "M6 3.5 L18 3.5 L18 20.5 L6 20.5 Z M12 16 L12 9 M9 11.7 L12 8.7 L15 11.7",
            Icon::NextSheet => "M6 3.5 L18 3.5 L18 20.5 L6 20.5 Z M8.8 12 L15 12 M12.3 9 L15.3 12 L12.3 15",
            Icon::PreviousSheet => "M6 3.5 L18 3.5 L18 20.5 L6 20.5 Z M15.2 12 L9 12 M11.7 9 L8.7 12 L11.7 15",
            Icon::Signal => "M3.5 12 L8 12 L10 6 L14 18 L16 12 L20.5 12",
            Icon::Factory => "M4 20 L4 10 L9 13.5 L9 10 L14 13.5 L14 5 L20 5 L20 20 Z",
            Icon::Buy => "M3.5 5 L6 5 L8.5 15.5 L18 15.5 L20 8 L7 8 M9.5 19 L9.5 19.1 M17 19 L17 19.1",
            Icon::Drawing => "M4 4.5 L20 4.5 L20 19.5 L4 19.5 Z M7 8 L13 8 L13 13 L7 13 Z M13 16.3 L20 16.3 M13 16.3 L13 19.5",
            Icon::Print => "M7 9 L7 4 L17 4 L17 9 M7 16 L4 16 L4 9 L20 9 L20 16 L17 16 M7 13.5 L17 13.5 L17 20 L7 20 Z",
            Icon::Panel => "M4 5 L20 5 L20 19 L4 19 Z M12 5 L12 19 M4 12 L20 12",
            Icon::Probes => "M6 4 L6 16.5 M12 4 L12 16.5 M18 4 L18 16.5 M4.5 13.5 L6 16.5 L7.5 13.5 M10.5 13.5 L12 16.5 L13.5 13.5 M16.5 13.5 L18 16.5 L19.5 13.5 M3.5 20 L20.5 20",
            Icon::Balance => "M4 4 L20 4 L20 20 L4 20 Z M8 8 L8 8.1 M12 8 L12 8.1 M16 8 L16 8.1 M8 12 L8 12.1 M12 12 L12 12.1 M16 12 L16 12.1 M8 16 L8 16.1 M12 16 L12 16.1 M16 16 L16 16.1",
            Icon::Backdrill => "M9 3.5 L15 3.5 L15 13.5 L12 17 L9 13.5 Z M9 7 L15 9.5 M9 11 L15 13.5 M4 20.5 L20 20.5",
            Icon::Coins => "M4 7 C4 3.5 14 3.5 14 7 C14 10.5 4 10.5 4 7 Z M4 7 L4 12 C4 15.5 14 15.5 14 12 L14 7 M10 15.5 L10 17.5 C10 21 20 21 20 17.5 L20 12.5 C20 10.5 17 9.7 14 10 M10 17.2 C12 20 20 19 20 15",
            Icon::StepFile => "M5 3.5 L14 3.5 L19 8.5 L19 20.5 L5 20.5 Z M12 9.5 L15.5 11.3 L15.5 15 L12 16.8 L8.5 15 L8.5 11.3 Z M8.5 11.3 L12 13 L15.5 11.3 M12 13 L12 16.8",
            Icon::Soldering => "M20.5 3.5 L14 10 M12.2 8.2 L15.8 11.8 L12.5 15 L9 11.5 Z M10.7 13.3 L6 18 M3.5 20.5 L13 20.5",
            Icon::Turning => "M12 4 L16.5 6.4 L16.5 11.3 L12 13.7 L7.5 11.3 L7.5 6.4 Z M4 14 C5 18 8.5 19.8 12 19.8 C15.5 19.8 18.5 18.2 19.8 15 M17 15.8 L20 14.3 L21 17.5",
            Icon::Code => "M8.5 7 L3.5 12 L8.5 17 M15.5 7 L20.5 12 L15.5 17 M13.5 4.5 L10.5 19.5",
            Icon::Gltf => "M12 3 L18.5 6.7 L18.5 14.3 L12 18 L5.5 14.3 L5.5 6.7 Z M5.5 6.7 L12 10.4 L18.5 6.7 M12 10.4 L12 21.5 M9.5 19 L12 21.5 L14.5 19",
            Icon::BoardView => "M3 4 L17 4 L17 18 L3 18 Z M6 8 L11 8 L11 13 L6 13 Z M14 8 L14 9 M14 12 L14 13 M21 21 L13.5 13.5 M21 21 L21 18 M21 21 L18 21",
            Icon::Etch => "M3 9 L6 19 L18 19 L21 9 M4 12 L20 12 M8 3 L8 9 M8 15.5 L13 15.5 L15.5 13.5 M12 4 L12 7 M16 3 L16 9",
            Icon::Mill => "M9 3 L15 3 L15 9 L9 9 Z M10.5 9 L10.5 14 L12 17 L13.5 14 L13.5 9 M3 20 L8 20 M16 20 L21 20 M8 20 L8 17 M16 20 L16 17",
            Icon::Photo => "M3.5 7.5 L8 7.5 L9.5 5 L14.5 5 L16 7.5 L20.5 7.5 L20.5 19 L3.5 19 Z M15.6 13 C15.6 15 14 16.6 12 16.6 C10 16.6 8.4 15 8.4 13 C8.4 11 10 9.4 12 9.4 C14 9.4 15.6 11 15.6 13 Z",
            Icon::Pinout => "M3.5 4 L11 4 L11 20 L3.5 20 Z M8 8 L14 8 M8 12 L14 12 M8 16 L14 16 M14 6.5 L21 6.5 L21 9.5 L14 9.5 Z M14 10.5 L21 10.5 L21 13.5 L14 13.5 Z M14 14.5 L21 14.5 L21 17.5 L14 17.5 Z",
            Icon::Stencil => "M3 4 L21 4 L21 20 L3 20 Z M7 8 L10 8 L10 10 L7 10 Z M14 8 L17 8 L17 10 L14 10 Z M7 14 L10 14 L10 16 L7 16 Z M14 14 L17 14 L17 16 L14 16 Z",
            Icon::Share => "M3.5 5 L20.5 5 L20.5 19 L3.5 19 Z M3.5 8.7 L20.5 8.7 M6 6.9 L6 7 M8.3 6.9 L8.3 7 M8 14 L10.5 11.5 M8 14 L10.5 16.5 M16 14 L13.5 11.5 M16 14 L13.5 16.5",
            Icon::Meter => "M6 3.5 L18 3.5 L18 20.5 L6 20.5 Z M8.8 6.5 L15.2 6.5 L15.2 10.5 L8.8 10.5 Z M15 15.5 C15 17.2 13.7 18 12 18 C10.3 18 9 17.2 9 15.5 C9 13.9 10.3 13 12 13 C13.7 13 15 13.9 15 15.5 Z M12 15.5 L13.6 14.2",
            Icon::Tools => "M4 4 L9 4 L9 9 L4 9 Z M15 4 L20 4 L20 9 L15 9 Z M4 15 L9 15 L9 20 L4 20 Z M15 15 L20 15 L20 20 L15 20 Z",
            Icon::Mark => "M0 0 L23 0 L16 7 L7 7 L7 24 L0 24 Z",
            Icon::Stone => "M14.25 8.5 L20 14.25 L14.25 20 L8.5 14.25 Z",
            Icon::Star => "M12 3.5 C12.8 8.9 15.1 11.2 20.5 12 C15.1 12.8 12.8 15.1 12 20.5 C11.2 15.1 8.9 12.8 3.5 12 C8.9 11.2 11.2 8.9 12 3.5 Z",
            Icon::After => "M9.5 6 L15.5 12 L9.5 18",
            Icon::Before => "M14.5 6 L8.5 12 L14.5 18",
            Icon::Below => "M6 9.5 L12 15.5 L18 9.5",
            Icon::Arc => "M4 19 C4 10.7 10.7 4 19 4",
            Icon::Circle => {
                "M20 12 C20 16.4 16.4 20 12 20 C7.6 20 4 16.4 4 12 C4 7.6 7.6 4 12 4 \
                 C16.4 4 20 7.6 20 12 Z"
            }
            Icon::What => {
                "M20 12 C20 16.4 16.4 20 12 20 C7.6 20 4 16.4 4 12 C4 7.6 7.6 4 12 4 \
                 C16.4 4 20 7.6 20 12 Z M9.6 9.8 C9.6 8.4 10.6 7.6 12 7.6 C13.4 7.6 14.4 8.5 \
                 14.4 9.7 C14.4 11.4 12 11.6 12 13.4 M12 16.2 L12 16.3"
            }
            Icon::Coil => {
                "M3 13 L5 13 C5 7.5 9.7 7.5 9.7 13 C9.7 7.5 14.3 7.5 14.3 13 C14.3 7.5 19 7.5 19 13 L21 13 \
                 M5 17.5 L19 17.5"
            }
            Icon::Spiral => "M4 20.5 L4 4 L20 4 L20 20 L8 20 L8 8 L16 8 L16 16 L12 16 L12 12",
            Icon::Plug => {
                "M9 3.5 L9 8 M15 3.5 L15 8 M6.5 8 L17.5 8 L17.5 11.5 C17.5 14.5 15 17 12 17 \
                 C9 17 6.5 14.5 6.5 11.5 Z M12 17 L12 20.5"
            }
            Icon::Line => "M4.5 19.5 L19.5 4.5",
            Icon::File => "M6 3.5 L14 3.5 L18.5 8 L18.5 20.5 L6 20.5 Z M14 3.5 L14 8 L18.5 8",
            Icon::Outline => {
                "M6 4 L18 4 C19.1 4 20 4.9 20 6 L20 18 C20 19.1 19.1 20 18 20 L6 20 \
                 C4.9 20 4 19.1 4 18 L4 6 C4 4.9 4.9 4 6 4 Z M8 8 L8 8.1 M16 8 L16 8.1 \
                 M8 16 L8 16.1 M16 16 L16 16.1"
            }
            Icon::Polygon => "M12 4 L20 10 L17 20 L7 20 L4 10 Z",
            Icon::Rectangle => "M4 6 L20 6 L20 18 L4 18 Z",
            Icon::Rounded => {
                "M8 6 L16 6 C18.2 6 20 7.8 20 10 L20 14 C20 16.2 18.2 18 16 18 L8 18 \
                 C5.8 18 4 16.2 4 14 L4 10 C4 7.8 5.8 6 8 6 Z"
            }
            Icon::Ring => {
                "M20 12 C20 16.4 16.4 20 12 20 C7.6 20 4 16.4 4 12 C4 7.6 7.6 4 12 4 \
                 C16.4 4 20 7.6 20 12 Z M15.2 12 C15.2 13.8 13.8 15.2 12 15.2 \
                 C10.2 15.2 8.8 13.8 8.8 12 C8.8 10.2 10.2 8.8 12 8.8 C13.8 8.8 15.2 10.2 15.2 12 Z"
            }
            Icon::Ell => "M4 5 L12 5 L12 12 L20 12 L20 19 L4 19 Z",
            Icon::Zone => {
                "M4 4 L20 4 L20 20 L4 20 Z M4 10 L10 4 M4 16 L16 4 M5 20 L20 5 M11 20 L20 11 \
                 M17 20 L20 17"
            }
            Icon::Slot => "M8.5 8.5 L15.5 8.5 A3.5 3.5 0 0 1 15.5 15.5 L8.5 15.5 A3.5 3.5 0 0 1 8.5 8.5 Z M3 4 L3 20 M21 4 L21 20",
            Icon::KeepOut => "M4 4 L20 4 L20 20 L4 20 Z M8 8 L16 16 M16 8 L8 16",
            Icon::Measure => {
                "M4 5 L4 19 M20 5 L20 19 M4 12 L20 12 M7.5 9 L4 12 L7.5 15 M16.5 9 L20 12 L16.5 15"
            }
            Icon::Note => "M4 20 L10 13 M4 15.5 L4 20 L8.5 20 M11 4 L20 4 L20 13 L11 13 Z",
            Icon::Bus => "M4 7 L13 7 L13 20 M4 11 L9 11 L9 20 M17 4 L20 7 M13 12 L17 8 L20 8",
            Icon::Check => "M5 12.5 L10 17.5 L19 7",
            Icon::Letter => "M3.5 6 L20.5 6 L20.5 18 L3.5 18 Z M4 6.5 L12 13 L20 6.5",
            Icon::Newer => {
                "M20 12 C20 16.4 16.4 20 12 20 C7.6 20 4 16.4 4 12 C4 7.6 7.6 4 12 4 \
                 C16.4 4 20 7.6 20 12 Z M12 16 L12 8.5 M8.8 11.5 L12 8.3 L15.2 11.5"
            }
            Icon::Update => {
                "M12 3.5 L12 13 M8 9.5 L12 13.5 L16 9.5 M4 14 L4 19 C4 19.6 4.4 20 5 20 L19 20 \
                 C19.6 20 20 19.6 20 19 L20 14"
            }
            Icon::Label => "M3.5 7 L15 7 L20.5 12 L15 17 L3.5 17 Z M8 12 L13 12",
            Icon::Lengths => {
                "M2.5 17 L5 17 L5 8 C5 5.4 8.5 5.4 8.5 8 L8.5 14.5 C8.5 17.1 12 17.1 12 14.5 L12 8 \
                 C12 5.4 15.5 5.4 15.5 8 L15.5 14.5 C15.5 17.1 19 17.1 19 14.5 L19 8 L21.5 8"
            }
            Icon::Rows => {
                "M3 12 L21 12 M5 7 A1.6 1.6 0 1 0 5 3.8 A1.6 1.6 0 1 0 5 7 M12 7 A1.6 1.6 0 1 0 12 3.8 A1.6 1.6 0 1 0 12 7 M19 7 A1.6 1.6 0 1 0 19 3.8 A1.6 1.6 0 1 0 19 7 M5 20.2 A1.6 1.6 0 1 0 5 17 A1.6 1.6 0 1 0 5 20.2 M12 20.2 A1.6 1.6 0 1 0 12 17 A1.6 1.6 0 1 0 12 20.2 M19 20.2 A1.6 1.6 0 1 0 19 17 A1.6 1.6 0 1 0 19 20.2"
            }
            Icon::Fanout => {
                "M8 8 L16 8 L16 16 L8 16 Z M10 8 L10 5.5 L7 2.8 M14 8 L14 5.5 L17 2.8 M10 16 L10 18.5 L7 21.2 \
                 M14 16 L14 18.5 L17 21.2 M8 10 L5.5 10 L2.8 7 M8 14 L5.5 14 L2.8 17 M16 10 L18.5 10 L21.2 7 \
                 M16 14 L18.5 14 L21.2 17"
            }
            Icon::Stroke => {
                "M3 15 C5.5 6 9 5 11.5 9.5 C13.5 13 16.5 12.5 18 5 M6 19.5 C8 12.5 9.5 11.5 11 14.5 \
                 C13.5 18.5 19 17.5 21 8"
            }
            Icon::Pointer => "M6 4 L18.5 12.5 L12.6 13.6 L9.5 19 Z",
            Icon::Text => "M5 7.5 L5 5 L19 5 L19 7.5 M12 5 L12 19 M9.5 19 L14.5 19",
            Icon::Track => {
                "M8 6 C8 7.4 6.9 8.5 5.5 8.5 C4.1 8.5 3 7.4 3 6 C3 4.6 4.1 3.5 5.5 3.5 \
                 C6.9 3.5 8 4.6 8 6 Z M21 18 C21 19.4 19.9 20.5 18.5 20.5 C17.1 20.5 16 19.4 16 18 \
                 C16 16.6 17.1 15.5 18.5 15.5 C19.9 15.5 21 16.6 21 18 Z M8 6 L11 6 L16.7 16.2"
            }
            Icon::Unused => "M3.5 12 L11 12 M11 7 L20 17 M20 7 L11 17",
            Icon::Wire => {
                "M7 18 C7 19.1 6.1 20 5 20 C3.9 20 3 19.1 3 18 C3 16.9 3.9 16 5 16 C6.1 16 7 16.9 7 18 Z \
                 M21 6 C21 7.1 20.1 8 19 8 C17.9 8 17 7.1 17 6 C17 4.9 17.9 4 19 4 C20.1 4 21 4.9 21 6 Z \
                 M7 18 L12 18 L12 6 L17 6"
            }
            Icon::Close => "M6 6 L18 18 M18 6 L6 18",
            Icon::Sound => {
                "M4 9.5 L7.5 9.5 L12 5.5 L12 18.5 L7.5 14.5 L4 14.5 Z M15 9.2 C16.6 10.8 16.6 13.2 15 14.8 \
                 M17.4 6.8 C20.3 9.7 20.3 14.3 17.4 17.2"
            }
            Icon::Silent => "M4 9.5 L7.5 9.5 L12 5.5 L12 18.5 L7.5 14.5 L4 14.5 Z M15.5 9.5 L20.5 14.5 M20.5 9.5 L15.5 14.5",
            Icon::Copy => "M9 9 L20 9 L20 20 L9 20 Z M5.5 15 L4 15 L4 4 L15 4 L15 5.5",
            Icon::Cube => {
                "M12 3 L20 7.5 L20 16.5 L12 21 L4 16.5 L4 7.5 Z M4 7.5 L12 12 L20 7.5 M12 12 L12 21"
            }
            Icon::Delete => {
                "M4 6.5 L20 6.5 M9 6.5 L9 4 L15 4 L15 6.5 M6 6.5 L7 20 L17 20 L18 6.5 \
                 M10 10.5 L10 16 M14 10.5 L14 16"
            }
            Icon::Lock => {
                "M5.5 11 L18.5 11 L18.5 20 L5.5 20 Z M8 11 L8 8 C8 5.6 9.7 4 12 4 \
                 C14.3 4 16 5.6 16 8 L16 11"
            }
            Icon::Pin => "M9 4 L15 4 M10 4 L10 10 L6.5 14 L17.5 14 L14 10 L14 4 M12 14 L12 20.5",
            Icon::Move => {
                "M12 3.5 L12 20.5 M3.5 12 L20.5 12 M9.5 6 L12 3.5 L14.5 6 M9.5 18 L12 20.5 L14.5 18 \
                 M6 9.5 L3.5 12 L6 14.5 M18 9.5 L20.5 12 L18 14.5"
            }
            Icon::Redo => {
                "M15.5 4.5 L20 9 L15.5 13.5 M20 9 L9.5 9 C6.5 9 4 11.2 4 14.2 C4 17.2 6.5 19.5 9.5 19.5 L13 19.5"
            }
            Icon::Undo => {
                "M8.5 4.5 L4 9 L8.5 13.5 M4 9 L14.5 9 C17.5 9 20 11.2 20 14.2 C20 17.2 17.5 19.5 14.5 19.5 L11 19.5"
            }
            Icon::Save => {
                "M4 4 L16 4 L20 8 L20 20 L4 20 Z M8 4 L8 9 L15 9 L15 4 M7.5 20 L7.5 14 L16.5 14 L16.5 20"
            }
            Icon::Turn => {
                "M4.5 4.5 L4.5 9.5 L9.5 9.5 M4.8 9.3 C6 6.4 8.8 4.5 12 4.5 C16.1 4.5 19.5 7.9 19.5 12 \
                 C19.5 16.1 16.1 19.5 12 19.5 C8.8 19.5 6.1 17.6 5 14.8"
            }
            Icon::LineLeft => "M4 3.5 L4 20.5 M7.5 6 L19.5 6 L19.5 10 L7.5 10 Z M7.5 14 L14.5 14 L14.5 18 L7.5 18 Z",
            Icon::LineMiddle => "M12 3.5 L12 6 M12 10 L12 14 M12 18 L12 20.5 M5 6 L19 6 L19 10 L5 10 Z M8 14 L16 14 L16 18 L8 18 Z",
            Icon::LineRight => "M20 3.5 L20 20.5 M4.5 6 L16.5 6 L16.5 10 L4.5 10 Z M9.5 14 L16.5 14 L16.5 18 L9.5 18 Z",
            Icon::LineTop => "M3.5 4 L20.5 4 M6 7.5 L10 7.5 L10 19.5 L6 19.5 Z M14 7.5 L18 7.5 L18 14.5 L14 14.5 Z",
            Icon::LineCentre => "M3.5 12 L6 12 M10 12 L14 12 M18 12 L20.5 12 M6 5 L10 5 L10 19 L6 19 Z M14 8 L18 8 L18 16 L14 16 Z",
            Icon::LineBottom => "M3.5 20 L20.5 20 M6 4.5 L10 4.5 L10 16.5 L6 16.5 Z M14 9.5 L18 9.5 L18 16.5 L14 16.5 Z",
            Icon::SpreadAcross => "M4 4 L4 20 M20 4 L20 20 M9.5 7 L14.5 7 L14.5 17 L9.5 17 Z",
            Icon::KeepDrawings => "M4 4 L11 4 L11 11 L4 11 Z M13 7.5 L18 7.5 L18 12 M16 10 L18 12 L20 10 M13 14 L20 14 L20 20 L13 20 Z M13 20 L20 14",
            Icon::Model3d => "M12 3 L19 7 L19 14 L12 18 L5 14 L5 7 Z M5 7 L12 11 L19 7 M12 11 L12 18 M4 21 L20 21",
            Icon::Logo => "M3.5 5 L20.5 5 L20.5 19 L3.5 19 Z M3.5 16 L9 10.5 L14 15.5 L16.5 13 L20.5 17 M15 8.5 L16.5 8.5",
            Icon::BoxedLabel => "M7 7 L15 7 L20.5 12 L15 17 L7 17 A5 5 0 0 1 7 7 Z M8 12 L14.5 12",
            Icon::Barcode => "M4 4 L10 4 L10 10 L4 10 Z M14 4 L20 4 L20 10 L14 10 Z M4 14 L10 14 L10 20 L4 20 Z M14 14 L14 17 L17 17 M20 14 L20 20 M14 20 L17 20",
            Icon::NumberPages => "M4 4 L12 4 L12 14 L4 14 Z M7 8 L8.5 6.5 L8.5 11.5 M15 8 L20 8 L20 20 L10 20 L10 17 M18 11 L18 17 M16 15 L18 17 L20 15",
            Icon::PushAside => "M4 8 L11 8 L11 16 L4 16 Z M16 6 L21 6 L21 12 L16 12 Z M13 17 L20 17 M18 15 L20 17 L18 19",
            Icon::Array => "M12 3 L12 7 M12 17 L12 21 M3 12 L7 12 M17 12 L21 12 M5.6 5.6 L8.5 8.5 M15.5 15.5 L18.4 18.4 M18.4 5.6 L15.5 8.5 M8.5 15.5 L5.6 18.4",
            Icon::KeyLayout => "M3 5 L8 5 L8 10 L3 10 Z M10 5 L15 5 L15 10 L10 10 Z M17 5 L21 5 L21 10 L17 10 Z M3 13 L10 13 L10 18 L3 18 Z M12 13 L21 13 L21 18 L12 18 Z",
            Icon::DefinePair => "M3 8 L13 8 M3 16 L13 16 M16 8 L21 8 M18.5 5.5 L18.5 10.5 M16 16 L21 16",
            Icon::LabelPins => "M4 4 L11 4 L11 20 L4 20 Z M11 8 L14 8 M11 16 L14 16 M14 5.5 L21 5.5 L21 10.5 L14 10.5 Z M14 13.5 L21 13.5 L21 18.5 L14 18.5 Z",
            Icon::NetTie => "M3 12 L9 12 M15 12 L21 12 M12 15 L12 21 M9 9 L15 9 L15 15 L9 15 Z",
            Icon::SquareEnds => "M3 9 L17 9 L17 15 L3 15 M20 6 L20 18",
            Icon::BareTracks => "M3 7 L21 7 M3 17 L21 17 M7 12 L17 12 M7 10.5 L17 10.5 M7 13.5 L17 13.5",
            Icon::RouterOut => "M4 5 L4 19 L12 19 M4 5 L12 5 M8 12 L21 12 M17 8 L21 12 L17 16",
            Icon::RouterBack => "M20 5 L20 19 L12 19 M20 5 L12 5 M3 12 L16 12 M12 8 L16 12 L12 16",
            Icon::TurnView => "M6 10 L14 10 L14 20 L6 20 Z M10 5 A8 8 0 0 1 19 13 M16.5 11 L19 13.5 L21.5 11",
            Icon::Keyboard => "M3 6 L21 6 L21 18 L3 18 Z M6.5 10 L7.5 10 M11.5 10 L12.5 10 M16.5 10 L17.5 10 M8 14 L16 14",
            Icon::Magnet => "M5 4 L9 4 L9 12 A3 3 0 0 0 15 12 L15 4 L19 4 L19 12 A7 7 0 0 1 5 12 Z M5 8 L9 8 M15 8 L19 8",
            Icon::ToGrid => "M4 8 L20 8 M4 16 L20 16 M8 4 L8 20 M16 4 L16 20 M13.5 13.5 L18.5 13.5 L18.5 18.5 L13.5 18.5 Z",
            Icon::SpreadDown => "M4 4 L20 4 M4 20 L20 20 M7 9.5 L17 9.5 L17 14.5 L7 14.5 Z",
            Icon::Eye => {
                "M2.5 12 C5 7.2 8.2 5 12 5 C15.8 5 19 7.2 21.5 12 C19 16.8 15.8 19 12 19 \
                 C8.2 19 5 16.8 2.5 12 Z M15 12 C15 13.66 13.66 15 12 15 C10.34 15 9 13.66 9 12 \
                 C9 10.34 10.34 9 12 9 C13.66 9 15 10.34 15 12 Z"
            }
            Icon::EyeOff => {
                "M4 4 L20 20 M9.6 5.3 C10.4 5.1 11.2 5 12 5 C15.8 5 19 7.2 21.5 12 \
                 C20.8 13.4 20 14.5 19.1 15.5 M15.6 18.3 C14.5 18.8 13.3 19 12 19 \
                 C8.2 19 5 16.8 2.5 12 C3.6 9.9 4.9 8.3 6.3 7.2"
            }
            Icon::Fit => "M4 9 L4 4 L9 4 M15 4 L20 4 L20 9 M20 15 L20 20 L15 20 M9 20 L4 20 L4 15",
            Icon::Flip => "M12 3 L12 21 M8.5 7 L3 17 L8.5 17 Z M15.5 7 L21 17 L15.5 17 Z",
            Icon::Folder => {
                "M3 18 L3 6 C3 5.4 3.4 5 4 5 L9 5 L11.5 8 L20 8 C20.6 8 21 8.4 21 9 L21 18 \
                 C21 18.6 20.6 19 20 19 L4 19 C3.4 19 3 18.6 3 18 Z"
            }
            Icon::Panels => {
                "M4 5 L20 5 C20.6 5 21 5.4 21 6 L21 18 C21 18.6 20.6 19 20 19 L4 19 \
                 C3.4 19 3 18.6 3 18 L3 6 C3 5.4 3.4 5 4 5 Z M15 5 L15 19"
            }
            Icon::Part => {
                "M7 5 L17 5 L17 19 L7 19 Z M3 9 L7 9 M3 15 L7 15 M17 9 L21 9 M17 15 L21 15"
            }
            Icon::Power => "M12 3.5 L12 12 M4 12 L20 12 M7.5 16 L16.5 16 M10.5 20 L13.5 20",
            Icon::Search => {
                "M17 11 C17 14.3 14.3 17 11 17 C7.7 17 5 14.3 5 11 C5 7.7 7.7 5 11 5 \
                 C14.3 5 17 7.7 17 11 Z M15.4 15.4 L20 20"
            }
        }
    }

    /// Coverage of a square picture, row by row.
    pub fn pixels(self, size: u32) -> Vec<u8> {
        let mut out = vec![0; (size * size) as usize];
        let scale = size as f32 / 24.0;
        let mut pen = Stroke::new(1.6);
        pen.cap(Cap::Round).join(Join::Round);
        let is_filled = matches!(self, Icon::Mark | Icon::Stone);
        let style = if is_filled { Fill::NonZero.into() } else { Style::from(pen) };
        Mask::new(self.path())
            .style(style)
            .transform(Some(Transform::scale(scale, scale)))
            .size(size, size)
            .render_into(&mut out, None);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_is_filled_and_its_stone_lies_free() {
        for size in [16, 22, 44] {
            let (mark, stone) = (Icon::Mark.pixels(size), Icon::Stone.pixels(size));
            let full = |p: &[u8]| p.iter().filter(|&&v| v > 200).count() as f32 / p.len() as f32;
            assert!(full(&mark) > 0.35 && full(&stone) > 0.05, "{size}");
            assert!(mark.iter().zip(&stone).all(|(&m, &s)| m == 0 || s == 0), "{size}");
        }
    }

    #[test]
    fn every_icon_draws_inside_its_square() {
        use Icon::*;
        for icon in [
            After, Before, Close, Copy, Delete, Eye, EyeOff, Fit, Flip, Folder, Lock, Move, Panels,
            Part, Power, Redo, Save, Search, Turn, LineLeft, LineMiddle, LineRight, LineTop, LineCentre, LineBottom, SpreadAcross, SpreadDown, ToGrid, Undo, Check, Update, Bus, Label, Lengths,
            Sound, Silent, Pointer, Text, Track, Unused, Wire, Pin, Fanout, Stroke,
            Ticks, NewFile, Windows, Home, History, Reload, FolderIn, Flag, Script, Sliders, Palette,
            Ruler, Info, Pencil, Ohm, Width, Pads, TurnBack, OtherSide, Cut, Paste,
            Duplicate, Follow, Replace, Table, SelectAll, Net, Alike, Beside, Hash, Tidy,
            Usual, Names, Chip, Cross, Arrange, Whole, Compare, Flex, Around, Block,
            Repeat, Pattern, Shelf, Team, NewerPart, FromSheet, DrawSymbol, DrawPads, AddParts, Give, Variants, Route, Pair,
            Wishes, Rules, RoundOff, SquareOff, Fill, FillSome, Teardrop, NextLoose, Loose, Mistake,
            Repair, Returns, Pairs, Radio, Encase, Product, Remark, Review, Differs, SwitchOn,
            Plots, Measured, Heat, Spark, Wrong, Broken, Hourglass, Battery, Crack, Cycling, Scales, Analyzer, ZoomTo, Closer, Further, Front,
            Back, AllCopper, OnFront, OnBack, Switch, OpenSheet, SheetAbove, NextSheet, PreviousSheet, Signal,
            Factory, Buy, Soldering, Drawing, Print, Panel, Probes, Balance, Backdrill, Coins, StepFile, Turning, Gltf, BoardView, Etch, Mill, Photo, Pinout, Stencil, Share,
            Code, Meter, Tools, Slot, KeepDrawings, Model3d, Logo, BoxedLabel, Barcode, NumberPages, PushAside, Array, KeyLayout, NetTie, DefinePair, LabelPins, SquareEnds, BareTracks, RouterOut, RouterBack, TurnView, Magnet, Keyboard, Letter,
        ] {
            assert!(zeno::validate_svg(icon.path()).is_ok(), "{icon:?}");
            let p = icon.pixels(24);
            assert!(p.iter().any(|&v| v > 200), "{icon:?} is empty");
            let edge = (0..24).flat_map(|i| [i, 23 * 24 + i, i * 24, i * 24 + 23]);
            assert!(edge.clone().all(|i| p[i] < 40), "{icon:?} is cut off");
        }
    }
}
