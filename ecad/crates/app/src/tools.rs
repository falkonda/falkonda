//! Every command in one table: its name and keys, the group it belongs to, its sign, where it works, what it
//! needs before it can do anything, and one line on when somebody wants it.
//!
//! The menus, the search, the bar on the left and the right click are all made from this table, so a new command
//! has its place as soon as it has its line here. The order of the lines in a group is the order on the screen,
//! what is used most first. The words by which it is found stand in `origin.rs`.

use crate::document::Document;
use crate::icons::Icon;
use ecad_say::word;

/// What one wants to do. In the order of the work, the same as for 3D parts.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Group {
    Draw,
    Change,
    Reuse,
    Connect,
    Check,
    Simulate,
    Look,
    Make,
    File,
    Help,
}

impl Group {
    /// The groups of the tools. What is left is about files and the app itself.
    pub const OF_TOOLS: [Group; 8] = {
        use Group::*;
        [Draw, Change, Reuse, Connect, Check, Simulate, Look, Make]
    };
    pub const OF_FILES: [Group; 2] = [Group::File, Group::Help];

    pub fn name(self) -> &'static str {
        match self {
            Group::Draw => word!("Draw and place"),
            Group::Change => word!("Change"),
            Group::Reuse => word!("Repeat and reuse"),
            Group::Connect => word!("Connect"),
            Group::Check => word!("Check"),
            Group::Simulate => word!("Simulate"),
            Group::Look => word!("Look"),
            Group::Make => word!("Make"),
            Group::File => word!("File"),
            Group::Help => word!("Help and settings"),
        }
    }

    pub fn commands(self) -> impl Iterator<Item = Command> {
        Command::ALL.iter().copied().filter(move |c| c.group() == self)
    }
}

/// Where a command works.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    Any,
    /// Only in the schematic.
    Page,
    /// Only on the board.
    Board,
}

/// What there has to be before a command can do anything. Until then it is grey, and says so.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Need {
    Nothing,
    Design,
    /// A schematic.
    Pages,
    /// Parts in it.
    Symbols,
    Board,
    /// Parts, in the schematic or on the board.
    SomeParts,
    /// Parts on the board.
    Parts,
    Tracks,
    Areas,
    Selected,
    PartSelected,
    /// The same, and only the board will do.
    PartOnBoard,
    Two,
    Three,
    TrackSelected,
    AreaSelected,
    NetSelected,
    /// In the schematic.
    TwoNets,
    Sheets,
    SheetSelected,
    /// A processor for which programs can be written.
    Processor,
    ToUndo,
    ToRedo,
}

macro_rules! commands {
    ($($variant:ident $name:literal $keys:literal $group:ident $icon:ident $scope:ident $need:ident $says:literal,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Command { $($variant,)* }

        impl Command {
            pub const ALL: &[Command] = &[$(Command::$variant,)*];

            pub fn name(self) -> &'static str {
                match self { $(Command::$variant => $name,)* }
            }

            pub fn keys(self) -> &'static str {
                match self { $(Command::$variant => $keys,)* }
            }

            pub fn group(self) -> Group {
                match self { $(Command::$variant => Group::$group,)* }
            }

            pub fn icon(self) -> Icon {
                match self { $(Command::$variant => Icon::$icon,)* }
            }

            pub fn scope(self) -> Scope {
                match self { $(Command::$variant => Scope::$scope,)* }
            }

            pub fn need(self) -> Need {
                match self { $(Command::$variant => Need::$need,)* }
            }

            /// When one needs it, in one line.
            pub fn says(self) -> &'static str {
                match self { $(Command::$variant => $says,)* }
            }
        }
    };
}

commands! {
    // Draw and place
    Part "Place part" "A" Draw Part Page Pages "Search for LED, USB or anything else, and click where it goes",
    Around "Application circuit" "Shift A" Draw Around Page Symbols "What a chip needs around it: its capacitors and resistors, with their wires",
    Power "Place power symbol" "P" Draw Power Page Pages "Ground, 3V3 and other supplies",
    Feed "Power connector" "" Draw Plug Page Symbols "For each supply that nothing feeds yet",
    Supplies "Power supply designer" "" Draw Coil Page Pages "Say what goes in and what comes out, and choose among finished supplies",
    Text "Text" "T" Draw Text Page Pages "A title, or what somebody has to know",
    Arrange "Auto-place parts" "Shift M" Draw Arrange Any SomeParts "Finds the best place for each one, or for the selected ones. Lays no tracks",
    Whole "Auto-place and autoroute" "Shift F8" Draw Whole Any Pages "Places the parts, lays the tracks and checks the board, all in one go",
    Update "Update board from schematic" "F8" Draw Update Any Pages "Brings over what changed. New parts wait beside the board",
    Outline "Board outline" "O" Draw Outline Board Board "Its shape and size, typed, drawn or taken from a drawing of the case",
    Compare "Compare layouts" "Alt F8" Draw Compare Any SomeParts "Makes smaller, cheaper and cooler boards and shows them side by side",
    Coils "Coil designer" "" Draw Spiral Board Board "Coils, NFC antennas, charging pads and flat transformers made of tracks",
    Flex "Rigid-flex" "" Draw Flex Board Board "Rigid boards joined by film that bends, or a board that is film all over",
    Line "Line" "D" Draw Line Board Board "On any layer: print, edge or copper",
    Arc "Arc" "Shift D" Draw Arc Board Board "Through three points",
    Rectangle "Rectangle" "S" Draw Rectangle Board Board "From one corner to the other",
    Circle "Circle" "C" Draw Circle Board Board "From its middle to its edge",
    Polygon "Polygon" "G" Draw Polygon Board Board "A filled shape with as many corners as you like",
    BoardText "Text on the board" "T" Draw Text Board Board "Its name, a version, what a plug is for",
    Measure "Dimension" "Shift S" Draw Measure Board Board "Sizes with arrows, for whoever makes the board or its case. Also all at once",
    Note "Leader" "" Draw Note Board Board "A note with an arrow: what somebody has to know about one place",
    KeepOut "Keepout area" "Shift O" Draw KeepOut Board Board "No tracks, vias or copper there. Around antennas, or below something high",
    KeepDrawings "Keepout from drawings" "" Draw KeepDrawings Board Board "Lines and shapes that are drawn or selected become areas without copper",
    Slot "Slot" "" Draw Slot Board Board "A long hole through the board, for a tab, a strap or air between voltages",
    Logo "Image or logo" "" Draw Logo Board Board "A picture or a drawing as print, as shining copper or in all colours",
    BoxedLabel "Label in a box" "" Draw BoxedLabel Board Board "Words in a filled box, as beside plugs and buttons",
    Barcode "QR code or barcode" "" Draw Barcode Board Board "A link or a serial number that a phone reads from the board",
    KeyLayout "Keyboard layout" "" Draw KeyLayout Board Parts "Switches and diodes go where a file of keyboard-layout-editor or VIA says",
    Model3d "Insert 3D model" "" Draw Model3d Board Board "A screw, a heat sink or a display that belongs to no part",

    // Change
    Pointer "Select and move" "Esc" Change Pointer Any Design "Click a thing, or pull a box around several",
    Undo "Undo" "Ctrl Z" Change Undo Any ToUndo "Takes back the last step",
    Redo "Redo" "Ctrl Shift Z" Change Redo Any ToRedo "Does again what was taken back",
    Move "Move" "M" Change Move Any Selected "It hangs on the pointer until you click",
    Turn "Rotate" "R" Change Turn Any Selected "A quarter turn, also while it moves",
    TurnBack "Rotate back" "Shift R" Change TurnBack Any Selected "A quarter turn back",
    Swap "Flip to the other side" "F" Change OtherSide Any Selected "From the front of the board to its back",
    MirrorDown "Mirror vertically" "Shift F" Change Flip Page Selected "Its upper side goes down",
    Delete "Delete" "Del" Change Delete Any Selected "Takes away what is selected",
    Edit "Edit name or text" "E" Change Pencil Any Selected "R1 becomes R5, or other words",
    Value "Edit value" "V" Change Ohm Any Selected "10k becomes 4k7",
    Width "Track width" "" Change Width Board TrackSelected "A track that carries more current has to be wider",
    Footprint "Change footprint" "Shift P" Change Pads Any PartSelected "Another size or package of the same part",
    Copy "Copy" "Ctrl C" Change Copy Any Selected "Also into another design",
    Cut "Cut" "Ctrl X" Change Cut Any Selected "Takes it away, to paste it somewhere else",
    Paste "Paste" "Ctrl V" Change Paste Any Design "What was copied, at the pointer",
    Lock "Lock or unlock" "Shift L" Change Lock Board Selected "Nothing moves it by accident",
    Keep "Fix in place" "Shift K" Change Pin Board PartOnBoard "The part stays here and all others go around it. Once more lets it go",
    Follow "Drag tracks along" "T" Change Follow Any Design "They stay joined to a part when it moves. Once more leaves them behind",
    SelectAll "Select all" "Ctrl A" Change SelectAll Any Design "All that can be seen",
    SelectNet "Select net" "N" Change Net Any NetSelected "Everything that is joined to it",
    Alike "Select similar" "Ctrl Shift A" Change Alike Any Selected "The same value, width or kind, to change them at once",
    Replace "Find and replace" "Ctrl H" Change Replace Any Design "Names, values and texts, all at once",
    Table "Symbol fields table" "" Change Table Any Pages "All parts in one table, to change many values, footprints or fields at once",
    Number "Annotate" "Shift N" Change Hash Page Symbols "Numbers the parts: R? becomes R1, R2 and so on",
    NumberPages "Renumber sheets" "" Change NumberPages Page Sheets "Page 1, 2, 3 as in the list on the left, where you can drag them",
    Tidy "Tidy up page" "Shift T" Change Tidy Page Symbols "Parts and wires in good order",
    Fields "Autoplace fields" "O" Change Beside Page PartSelected "Puts name and value beside the part, where they are easy to read",
    Usual "Assign usual footprints" "Shift U" Change Usual Page Symbols "For all parts that have none yet",
    Pins "Pin planner" "" Change Chip Any Parts "Better pins for the processor, so that tracks get short",
    SwapGates "Pin and gate swap" "" Change Cross Any Parts "Gates and pins that do the same change places, so that tracks get short",
    Names "Silkscreen names" "" Change Names Board Parts "All names of parts, or without those of small ones where it is tight",
    LineLeft "Align left" "" Change LineLeft Any Two "Their left edges on one line",
    LineMiddle "Align in a column" "" Change LineMiddle Any Two "One below the other, by their middles",
    LineRight "Align right" "" Change LineRight Any Two "Their right edges on one line",
    LineTop "Align top" "" Change LineTop Any Two "Their upper edges on one line",
    LineCentre "Align in a row" "" Change LineCentre Any Two "Side by side, by their middles",
    LineBottom "Align bottom" "" Change LineBottom Any Two "Their lower edges on one line",
    SpreadAcross "Distribute horizontally" "" Change SpreadAcross Any Three "The same gaps from left to right. The first and the last one stay",
    SpreadDown "Distribute vertically" "" Change SpreadDown Any Three "The same gaps from top to bottom. The first and the last one stay",
    ToGrid "Align to grid" "" Change ToGrid Any PartSelected "Each selected part goes to the next point of the grid",
    PushAside "Push aside" "" Change PushAside Board PartOnBoard "Parts that lie in the way of the selected ones make room, with their tracks",
    Array "Circular or grid array" "" Change Array Board Two "By their numbers, as on a clock: you say the radius, or the rows and steps",

    // Repeat and reuse
    Duplicate "Duplicate" "Ctrl D" Reuse Duplicate Any Selected "One more of it, on the pointer",
    Repeat "Replicate layout" "" Reuse Repeat Board PartOnBoard "Select a part of the finished circuit. Equal ones get the same layout",
    Pattern "Pattern" "" Reuse Pattern Board Parts "Equal parts in rings, a grid, a row or along the edge: LEDs, keys, sensors",
    Blocks "Design blocks" "Shift B" Reuse Block Page Pages "A circuit to use again, such as a USB plug with all it needs",
    Variants "Assembly variants" "Shift V" Reuse Variants Any Design "The same board with other parts on it",
    MakePart "Part from datasheet" "" Reuse FromSheet Any Nothing "Reads pins and size from the PDF",
    DrawSymbol "Symbol editor" "" Reuse DrawSymbol Any Design "Draw or change one: of the chosen part, of one of yours, or a new one",
    DrawFootprint "Footprint editor" "" Reuse DrawPads Any Design "Its pads, holes and print, or a new one",
    AddParts "Import parts" "" Reuse AddParts Any Nothing "Files from a maker or a library site",
    Packs "Part libraries" "" Reuse Shelf Any Design "What you added, packs from others, and sharing your own",
    Team "Team library" "" Reuse Team Any Design "The same parts for all of you, through a folder or git. Who changed what",
    NewerParts "Update from library" "" Reuse NewerPart Any SomeParts "What was changed in your team’s library since you took a part from it",
    Give "Share a part" "" Reuse Give Any Design "It goes into Falkonda’s collection for everyone, once it was checked",

    // Connect
    Wire "Wire" "W" Connect Wire Page Symbols "Click on one pin, then on the other",
    Label "Net label" "L" Connect Label Page Symbols "Names a net. Wires with the same name belong together",
    LabelPins "Label open pins" "" Connect LabelPins Page PartSelected "Each open pin gets a label with its name, so that a chip is connected by names",
    Bus "Bus" "B" Connect Bus Page Symbols "One thick line for many wires",
    Unused "No connect" "X" Connect Unused Page Symbols "A pin that stays open on purpose",
    DefinePair "Define differential pair" "" Connect DefinePair Page TwoNets "Names two nets alike, NAME_P and NAME_N, so that they are routed side by side",
    NetTie "Net tie" "" Connect NetTie Page Symbols "Grounds or other nets that have to meet, but only at one place",
    Route "Autoroute" "Shift W" Connect Route Board Parts "Lays the tracks that are missing. Moves no part",
    Wanted "Autorouter settings" "I" Connect Wishes Board Parts "Layers, order, nets to leave alone. Nothing has to be set",
    Rules "Design rules" "Shift I" Connect Rules Board Board "Track widths, gaps, vias, net classes, and who can make it",
    Track "Route track" "W" Connect Track Board Parts "By hand: click on a pad and lead the track to the other one",
    Pair "Route differential pair" "Alt W" Connect Pair Board Parts "By hand: two lines side by side, as USB needs them",
    Zone "Copper zone" "P" Connect Zone Board Board "Fills an area with copper, mostly for ground",
    Stroke "Sketch route" "Q" Connect Stroke Board Parts "Draw one line from part to part. All tracks that connect them go along it",
    Fanout "Fanout" "X" Connect Fanout Board Parts "Leads all pads of a chip out. For chips with rows of pads below them",
    Rows "Via stitching" "" Connect Rows Board Board "A wall beside a fast track or at the board's edge, or all over an area",
    Lengths "Tune length" "L" Connect Lengths Board Tracks "For signals that have to arrive together",
    Fill "Refill all zones" "B" Connect Fill Board Areas "After tracks or parts have moved",
    FillSome "Refill selected zones" "" Connect FillSome Board AreaSelected "The others keep their copper. Quicker on large boards",
    Teardrops "Teardrops" "" Connect Teardrop Board Tracks "Tracks get wider at pads and vias, so they don’t tear off there",
    RoundOff "Fillet tracks" "" Connect RoundOff Board Tracks "Makes the corners round: of the selected tracks, or of all",
    SquareOff "Remove track fillets" "" Connect SquareOff Board Tracks "Makes round corners sharp again: of the selected tracks, or of all",
    SquareEnds "Square track ends" "" Connect SquareEnds Board Tracks "For wide tracks that carry current or radio. Once more makes them round",
    BareTracks "Open solder mask over tracks" "" Connect BareTracks Board Tracks "Bare copper that takes solder and carries more. Once more closes it",
    Dsn "Export Specctra DSN" "" Connect RouterOut Board Parts "For another autorouter, such as Freerouting",
    Ses "Import Specctra session" "" Connect RouterBack Board Parts "Puts the tracks of another autorouter on the board (.ses)",

    // Check
    Check "Design rule check (DRC)" "F7" Check Mistake Any Design "Distances, holes, connections and solder, with a way to put them right",
    Repair "Fix errors" "" Check Repair Board Parts "All that the app can put right by itself",
    What "Inspect: what is this, and why?" "?" Check What Any Design "For the part, track or place under the pointer",
    Returns "Return current path" "Shift F12" Check Returns Board Tracks "Where the current of a signal flows back, and whether a gap is in its way",
    Pairs "Differential pair check" "Alt F7" Check Pairs Board Parts "Where one line of a pair falls behind, and buttons that mend it",
    Signals "Signal integrity and EMC" "Shift F7" Check Radio Board Parts "Do clocks ring, does fast data arrive, and how loud is it for FCC and CE",
    Encase "Check in enclosure" "Shift F5" Check Encase Board Parts "Do plugs meet their openings, is a part in the way, how warm does it get",
    Product "Multi-board assembly" "" Check Product Any Design "Which plug goes to which, the cables, and whether all boards fit into one case",
    Remarks "Comments" "Shift F9" Check Remark Any Design "Say something about a place. Others answer there, and tick it off",
    Review "Design review" "" Check Review Any Design "The list to go through before the board is made: what no program can see",
    Differs "Compare versions" "" Check Differs Any Design "What has changed against an earlier version or another file",

    // Simulate
    Live "Live simulation" "F11" Simulate SwitchOn Board Parts "Switch the board on and try it out: buttons, lights, voltages",
    Plots "SPICE simulation" "Shift F11" Simulate Plots Page Symbols "The circuit in plots: voltages and currents over time and frequency",
    Measured "Compare with a measurement" "" Simulate Measured Any Parts "Lay the file of your oscilloscope over the simulation: what differs, and why",
    Model "Assign SPICE model…" "" Simulate Part Page PartSelected "The file that the maker of a chip offers, for the selected part",
    Loops "Loop stability" "" Simulate Swing Page Symbols "Does a switched supply stay calm when its load jumps? And parts that calm it",
    Simulate "Power and thermal analysis" "F10" Simulate Heat Board Parts "How warm it gets, and where voltage is lost",
    Cycle "Power cycling" "Alt O" Simulate Cycling Board Parts "Switched on, unplugged and plugged in again: what fails then, and the cure",
    Shocks "ESD and surge" "Alt F11" Simulate Spark Board Parts "What a static spark or a coil that is switched off breaks, and the cure",
    Conducted "Conducted emissions" "Alt F10" Simulate Quiet Board Parts "Noise on the supply cable against CISPR and FCC, and the filter for it",
    Misuse "Misuse analysis" "" Simulate Wrong Board Parts "A battery turned round, 24 V into the 5 V plug, a short: what dies, what saves",
    Broken "Failure analysis" "Alt F12" Simulate Broken Board Parts "Breaks each part once: what dies, and whether your test finds it",
    Exact "Measurement accuracy" "Alt M" Simulate Scales Board Parts "How far off a measured weight, temperature or current is, and through what",
    Ages "Lifetime" "Alt A" Simulate Hourglass Board Parts "What ages, and when: relays, fans, batteries, lamps, memories",
    Battery "Battery life" "Alt B" Simulate Battery Board Parts "How many days a battery lasts with the real program, and what empties it",
    Cracks "Solder joint fatigue" "Alt J" Simulate Crack Board Parts "Which joints crack first from warmth, shaking and falls, and what helps",
    Analyzer "Network analyzer" "F12" Simulate Analyzer Board Parts "Measures antennas, coils and fast lines",

    // Look
    Space "3D view" "Alt 3" Look Cube Any Parts "As it will look when it is made. Once more for the flat one",
    Fit "Zoom to fit" "Home" Look Fit Any Design "All of it in the window",
    ZoomToSelection "Zoom to selection" "Z" Look ZoomTo Any Selected "Close to what is selected",
    Closer "Zoom in" "+" Look Closer Any Design "Also with the wheel of the mouse",
    Further "Zoom out" "-" Look Further Any Design "Also with the wheel of the mouse",
    Flip "Flip board view" "Shift F" Look Flip Board Board "Look at its back as if you held it",
    TurnView "Rotate view" "Alt R" Look TurnView Board Board "You see it a quarter further round. The board itself stays as it is",
    Catch "Snap and grid" "" Look Magnet Any Design "How wide the grid is, and what the pointer goes to by itself",
    Switch "Switch to schematic" "Tab" Look Switch Any Design "The other half of the project",
    Signal "Trace signal" "S" Look Signal Page Symbols "Follow it through all sheets, from its source to its end",
    NextLoose "Next unrouted connection" "J" Look NextLoose Board Parts "What is not joined yet",
    Loose "Ratsnest" "K" Look Loose Any SomeParts "Thin lines between pads without a track, and between equal names on a sheet",
    Front "Show front layers" "1" Look Front Board Board "Without the back",
    Back "Show back layers" "2" Look Back Board Board "Without the front",
    Copper "Show all copper layers" "3" Look AllCopper Board Board "Every copper layer and nothing else",
    Default "Show default layers" "4" Look Eye Board Board "As it was when it was opened",
    OnFront "Front as active layer" "Page Up" Look OnFront Board Board "New tracks and lines go there",
    OnBack "Back as active layer" "Page Down" Look OnBack Board Board "New tracks and lines go there",
    OpenSheet "Enter sheet" "Enter" Look OpenSheet Page SheetSelected "What is inside of it",
    SheetAbove "Leave sheet" "Alt Up" Look SheetAbove Page Sheets "To the one above, where this one is used",
    NextSheet "Next sheet" "Page Down" Look NextSheet Page Sheets "By the page numbers",
    PreviousSheet "Previous sheet" "Page Up" Look PreviousSheet Page Sheets "By the page numbers",
    Panels "Hide or show panels" "H" Look Panels Any Design "The whole window for the design",

    // Make
    Make "Fabrication files (Gerber)" "Ctrl M" Make Factory Board Parts "Copper, holes, mask and part places in one folder",
    Cost "Cost check" "" Make Coins Board Parts "What makes the board dearer than it has to be, and ways to change that",
    Buy "Bill of materials (BOM)" "" Make Buy Any Design "Parts to buy: what they cost, who has them, and lists to order by",
    Soldering "Interactive BOM" "" Make Soldering Board Parts "For soldering by hand: a page that shows where each part goes",
    Drawings "Fabrication drawings" "" Make Drawing Board Parts "For the board house and assembly: sizes, holes, layers and parts on paper",
    Print "Print or export a PDF" "Ctrl P" Make Print Any Design "The schematic, or layers of the board",
    Many "Panelize" "" Make Panel Board Parts "Several boards on one sheet, the same or different ones, to break apart later",
    Balance "Copper balancing" "" Make Balance Any Tracks "Dots where a layer has too little copper, so that the board stays flat",
    Backdrill "Backdrilling" "" Make Backdrill Any Tracks "Finds holes whose unused ends harm fast signals, and has those drilled away",
    Probes "Test points" "" Make Probes Any Tracks "Spots that needles can touch, and a frame to print that tests your boards",
    ForCase "Export STEP" "" Make StepFile Board Parts "The board with all parts, for whoever draws its case",
    Turning "Export 3D PDF" "" Make Turning Board Parts "For somebody without a program for boards: they turn it in Acrobat",
    Gltf "Export 3D for Blender" "" Make Gltf Board Parts "A glTF file, also for web pages: the board with all parts, each with its name",
    BoardView "Export board view" "" Make BoardView Board Parts "For OpenBoardView: a repairer sees each pin and its net, not the design",
    Etch "Etch at home" "" Make Etch Board Board "Copper to print on film or for toner: mirrored, with a point for the drill",
    Mill "Mill at home" "" Make Mill Board Board "G-code for a small milling machine: around the copper, holes, outline",
    Photo "Render picture" "" Make Photo Board Parts "The finished board from the front, the back and at an angle",
    Pinout "Pinout picture" "" Make Pinout Board Parts "The board with a label at each pin of its plugs, for a page or a guide",
    Stencil "Solder paste stencil" "" Make Stencil Board Parts "To print in 3D: a plate with the openings, and a wall that holds it",
    Share "Share as web page" "" Make Share Any Design "For somebody without a program for boards: all of it in any browser",
    Program "Generate code" "" Make Code Any Processor "First program for the processor: its pins, and a loop that tries each part",
    FirstOn "Board bring-up" "Shift F10" Make Meter Board Parts "Your real board is here: where to measure, and what is broken",

    // File
    New "New project…" "Ctrl N" File NewFile Any Nothing "An empty schematic and its board",
    Listed "New board from a list…" "" File Ticks Any Nothing "Tick what it shall have, and get the finished circuit and its board",
    Open "Open…" "Ctrl O" File Folder Any Nothing "A design of this app, KiCad, Altium, Eagle and others",
    Save "Save" "Ctrl S" File Save Any Design "What was there before is kept as an earlier version",
    Start "Start screen" "" File Home Any Nothing "All designs you worked on, and the courses",
    Window "New window" "Ctrl Shift N" File Windows Any Nothing "Two designs side by side",
    Earlier "Version history" "" File History Any Design "Go back to an earlier one. Each save keeps the one before",
    Reload "Reload file" "F5" File Reload Any Design "After another program has changed it",
    Bring "Import folder…" "" File FolderIn Any Nothing "All designs and libraries of another program in it at once",

    // Help and settings
    Search "Search" "Ctrl K" Help Search Any Nothing "Any tool, part, net or layer, by the word you know for it",
    Guide "Next step" "F1" Help Flag Any Design "What is still to do on the way to the finished board. Once more hides it",
    Aide "Work with an AI" "" Help Star Any Design "It works on this design, and you watch",
    Script "Script console" "F9" Help Script Any Design "What has to be done many times, in a few lines",
    Look "Read-only" "Ctrl L" Help EyeOff Any Design "You only look, so that nothing changes by accident. Once more allows changes",
    Units "Units" "U" Help Ruler Any Nothing "Millimetres, mils or inches",
    Colors "Colours" "" Help Palette Any Nothing "Of the window and the design, light or dark",
    Preferences "Preferences" "Ctrl ," Help Sliders Any Nothing "Keys of the program you know, size, processor cores",
    Keys "Keyboard shortcuts" "" Help Keyboard Any Nothing "Your own keys and mouse buttons for any tool, and for your scripts",
    Newer "Check for updates" "" Help Newer Any Nothing "And what is new in it",
    Problem "Report a problem" "" Help Letter Any Nothing "For a mistake, an idea or a question: a form opens, and you press send",
    About "About Falkonda" "" Help Info Any Nothing "Its version, and whose work is in it",
}

impl Command {
    pub(crate) fn is_for_board(self) -> bool {
        self.scope() == Scope::Board
    }

    pub(crate) fn is_for_schematic(self) -> bool {
        self.scope() == Scope::Page
    }

    /// Whether it can do something for what is open.
    pub fn fits(self, doc: Option<&Document>) -> bool {
        use Command::*;
        match self {
            OpenSheet | SheetAbove | NextSheet | PreviousSheet => {
                let pages = doc.and_then(|d| d.pages.as_ref());
                pages.is_some_and(|p| p.design.sheets.len() > 1)
            }
            _ => match (self.scope(), doc) {
                (Scope::Any, None) => self.need() == Need::Nothing,
                (Scope::Any, Some(_)) => true,
                (scope, doc) => doc.is_some_and(|d| d.is_schematic() == (scope == Scope::Page)),
            },
        }
    }

    /// The name that fits what is open.
    pub fn title(self, doc: Option<&Document>) -> &'static str {
        if !doc.is_some_and(Document::is_schematic) {
            return self.name();
        }
        match self {
            Command::Switch => word!("Switch to board"),
            Command::Check => word!("Electrical rule check (ERC)"),
            Command::Swap => word!("Mirror horizontally"),
            Command::Follow => word!("Drag wires along"),
            _ => self.name(),
        }
    }

    /// The same for its line of words.
    pub fn note(self, doc: Option<&Document>) -> &'static str {
        if !doc.is_some_and(Document::is_schematic) {
            return self.says();
        }
        match self {
            Command::Swap => word!("Its left side goes to the right"),
            Command::Check => word!("Looks for pins and wires that are open, joined wrongly or without a name"),
            Command::Pointer => word!("Click a part or wire, or pull a box around several"),
            _ => self.says(),
        }
    }
}

/// The lines of a right click: what one may want to do with this kind of thing, in the order of the groups.
pub(crate) mod on {
    use super::Command::{self, *};

    pub const PART: &[Command] = &[
        Coils, Move, Turn, Swap, Delete, Edit, Value, Footprint, Lock, Keep, PushAside, Array, Alike, Duplicate, Repeat, Pattern, Track, What, ZoomToSelection, Program,
    ];
    pub const SYMBOL: &[Command] = &[
        Around, Move, Turn, Swap, MirrorDown, Delete, Edit, Value, Footprint, Fields, Alike, Duplicate, Blocks, DrawSymbol, LabelPins, What, Model, ZoomToSelection, OpenSheet, Program,
    ];
    pub const PAD: &[Command] = &[SelectNet, Track, Pair, Fanout, What, Returns, ZoomToSelection];
    pub const TRACK: &[Command] = &[
        Move, Delete, Width, Lock, SelectNet, Alike, Lengths, Teardrops, RoundOff, SquareOff, Rows, What, Returns, ZoomToSelection,
    ];
    pub const VIA: &[Command] = &[Move, Delete, Edit, Lock, SelectNet, Alike, What, Returns, ZoomToSelection];
    pub const AREA: &[Command] = &[Move, Delete, SelectNet, Lock, Alike, Fill, FillSome, What, ZoomToSelection];
    pub const WIRE: &[Command] = &[Move, Delete, SelectNet, Label, DefinePair, What, Signal, ZoomToSelection];
    pub const LABEL: &[Command] = &[Move, Turn, Delete, Edit, SelectNet, DefinePair, What, Signal, ZoomToSelection];
    pub const SHEET: &[Command] = &[Move, Delete, Edit, What, OpenSheet, ZoomToSelection];
    pub const NET: &[Command] = &[Width, Alike, What, Returns, Signal, ZoomToSelection];
    pub const DRAWN: &[Command] = &[Move, Turn, Swap, Delete, Edit, Lock, Alike, Duplicate, What, ZoomToSelection];
    pub const SEVERAL: &[Command] = &[
        Move, Turn, Swap, Delete, Value, Width, Footprint, Lock, Keep, LineLeft, LineMiddle, LineRight, LineTop, LineCentre, LineBottom, SpreadAcross,
        SpreadDown, Array, Duplicate, Pattern, Blocks, ZoomToSelection,
    ];
    /// Nothing is there.
    pub const BOARD: &[Command] = &[
        Arrange, Outline, Undo, Paste, SelectAll, Route, Track, Zone, Rules, Check, What, Live, Space, Fit, Flip, Make,
    ];
    pub const PAGE: &[Command] = &[
        Part, Power, Text, Undo, Paste, SelectAll, Number, Tidy, Blocks, Wire, Label, Check, Plots, Fit, Switch, Print,
    ];
    #[cfg(test)]
    pub const ALL: [&[Command]; 14] = [PART, SYMBOL, LABEL, SHEET, PAD, TRACK, VIA, AREA, WIRE, NET, DRAWN, SEVERAL, BOARD, PAGE];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::origin::Word;

    /// A tool without group, sign, words or a condition does not compile, or fails here.
    #[test]
    fn every_tool_is_finished() {
        let mut names = Vec::new();
        for &c in Command::ALL {
            assert!(!c.name().is_empty() && c.name().chars().count() <= 42, "{c:?} has no name, or a long one");
            // The server that adds up usage numbers takes only such names.
            assert!(c.name().trim_end_matches('…').bytes().all(|b| (b' '..=b'~').contains(&b) && !b"<>\"\\{}".contains(&b)), "{c:?}");
            assert!(!names.contains(&c.name()), "{} is there twice", c.name());
            names.push(c.name());
            assert!((10..=78).contains(&c.says().chars().count()) && !c.says().ends_with('.'), "{c:?} doesn't say when one needs it, or in too many words");
            assert!(Word::all().any(|w| w.command == c), "{c:?} has no other word in `origin.rs` to find it by");
        }
        for group in Group::OF_TOOLS.into_iter().chain(Group::OF_FILES) {
            let all: Vec<Icon> = group.commands().map(Command::icon).collect();
            assert!(!all.is_empty(), "{group:?} is empty");
            for (i, icon) in all.iter().enumerate() {
                // A text is a text, on paper and on a board.
                assert!(*icon == Icon::Text || !all[..i].contains(icon), "{icon:?} stands for two tools of {group:?}");
            }
        }
    }

    #[test]
    fn the_groups_keep_their_order_everywhere() {
        let order: Vec<Group> = Command::ALL.iter().map(|c| c.group()).collect();
        assert!(order.is_sorted(), "the table goes by the groups");
        for list in on::ALL {
            let groups: Vec<Group> = list.iter().map(|c| c.group()).collect();
            assert!(groups.is_sorted(), "{list:?}");
        }
    }
}
