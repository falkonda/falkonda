//! Everything in the program that takes a file from somebody else, each as one call that goes as far as the program
//! goes by itself when a person opens the file.

use ecad_board::Board;
use ecad_connect::{Network, settle_nets};
use ecad_formats::Goal;
use ecad_schematic::Design;
use ecad_shape::item::Outlines;
use std::fs;
use std::path::Path;

/// One way into the program.
#[derive(Clone, Copy)]
pub struct Reader {
    pub name: &'static str,
    /// Endings of the files it reads, in small letters.
    pub endings: &'static [&'static str],
    /// What the files begin with, if the ending can mean several programs.
    pub is_one: fn(&[u8]) -> bool,
    /// Reads the file at this path, whose content comes along. The folder is its own and may be written to.
    pub read: fn(&Path, &[u8]),
    /// How large a file may be to begin with, in bytes.
    pub largest: usize,
}

const KB: usize = 1 << 10;

fn any(_: &[u8]) -> bool {
    true
}

fn is_compound(d: &[u8]) -> bool {
    d.starts_with(&[0xd0, 0xcf, 0x11, 0xe0])
}

fn is_xml(d: &[u8]) -> bool {
    d.trim_ascii_start().starts_with(b"<")
}

pub const ALL: &[Reader] = &[
    Reader { name: "kicad-board", endings: &["kicad_pcb"], is_one: any, read: board, largest: 200 * KB },
    Reader { name: "kicad-board-checks", endings: &["kicad_pcb"], is_one: any, read: board_checks, largest: 60 * KB },
    Reader { name: "kicad-schematic", endings: &["kicad_sch"], is_one: any, read: schematic, largest: 100 * KB },
    Reader { name: "kicad-parts", endings: &["kicad_mod", "kicad_sym", "mod", "zip"], is_one: any, read: parts, largest: 200 * KB },
    Reader { name: "kicad-old", endings: &["sch"], is_one: |d| d.starts_with(b"EESchema"), read: schematic, largest: 100 * KB },
    Reader { name: "kicad-old-parts", endings: &["lib", "dcm"], is_one: |d| d.starts_with(b"EESchema"), read: parts, largest: 200 * KB },
    Reader { name: "kicad-settings", endings: &["pro", "kicad_pro", "kicad_dru", "kicad_wks"], is_one: any, read: settings, largest: 100 * KB },
    Reader { name: "altium-board", endings: &["pcbdoc", "cmpcbdoc", "cspcbdoc", "swpcbdoc"], is_one: any, read: design, largest: 4096 * KB },
    Reader { name: "altium-schematic", endings: &["schdoc", "prjpcb"], is_one: any, read: design, largest: 1024 * KB },
    Reader { name: "altium-parts", endings: &["pcblib", "schlib", "intlib"], is_one: any, read: parts, largest: 1024 * KB },
    Reader { name: "eagle", endings: &["brd", "sch"], is_one: is_xml, read: design, largest: 300 * KB },
    Reader { name: "eagle-binary", endings: &["brd", "sch", "lbr"], is_one: |d| d.first() == Some(&0x10), read: design_or_parts, largest: 300 * KB },
    Reader { name: "eagle-parts", endings: &["lbr"], is_one: is_xml, read: parts, largest: 300 * KB },
    Reader { name: "easyeda", endings: &["json"], is_one: any, read: design_or_parts, largest: 300 * KB },
    Reader { name: "easyeda-pro", endings: &["epro", "epro2", "zip", "elibz", "elibz2"], is_one: ecad_formats::is_archive, read: design_or_parts, largest: 1024 * KB },
    Reader { name: "allegro", endings: &["brd", "dra"], is_one: |d| !is_xml(d) && d.first() != Some(&0x10), read: design_or_parts, largest: 4096 * KB },
    Reader { name: "orcad", endings: &["dsn", "olb"], is_one: is_compound, read: design_or_parts, largest: 1024 * KB },
    Reader { name: "pads-text", endings: &["asc", "txt", "p", "d", "c", "l"], is_one: |d| d.starts_with(b"!PADS") || d.starts_with(b"*PADS"), read: design_or_parts, largest: 300 * KB },
    Reader { name: "pads-binary", endings: &["pcb", "sch", "pt9", "pd9", "ld9", "ln9"], is_one: |d| d.starts_with(&[0, 0xfe]) || d.starts_with(&[0, 0xff]) || d.first() == Some(&0), read: design_or_parts, largest: 1024 * KB },
    Reader { name: "pcad", endings: &["pcb", "sch", "lia"], is_one: ecad_pcad::is_one, read: design_or_parts, largest: 1024 * KB },
    Reader { name: "gerber", endings: &["gbr", "gtl", "gbl", "gko", "art", "drl", "xln", "txt", "gbrjob", "ipc", "zip", "tgz"], is_one: |d| !ecad_formats::is_archive(d), read: design, largest: 512 * KB },
    Reader { name: "diptrace", endings: &["dip", "dch", "eli", "lib"], is_one: |d| d.get(1..3) == Some(b"DT"), read: design_or_parts, largest: 1024 * KB },
    Reader { name: "spice", endings: &["cir", "lib", "sub", "ckt", "mod", "spice", "net"], is_one: |d| d.get(1..3) != Some(b"DT") && !d.starts_with(b"EESchema") && !d.starts_with(b"PCBNEW") && !d.starts_with(b"("), read: spice, largest: 200 * KB },
    Reader { name: "step", endings: &["step", "stp", "stpz"], is_one: any, read: solid, largest: 400 * KB },
    Reader { name: "vrml", endings: &["wrl", "wrz"], is_one: any, read: solid, largest: 400 * KB },
    Reader { name: "dxf", endings: &["dxf"], is_one: any, read: outline, largest: 200 * KB },
    Reader { name: "data-sheet", endings: &["pdf"], is_one: any, read: sheet, largest: 300 * KB },
    Reader { name: "firmware", endings: &["elf", "hex", "bin", "uf2"], is_one: any, read: firmware, largest: 200 * KB },
    Reader { name: "shop-lists", endings: &["csv", "xlsx", "xls", "ods", "tsv"], is_one: any, read: shop, largest: 200 * KB },
    Reader { name: "ibis", endings: &["ibs"], is_one: any, read: ibis, largest: 200 * KB },
    Reader { name: "networks", endings: &["s1p", "s2p", "s3p", "s4p", "ts"], is_one: any, read: network, largest: 200 * KB },
    Reader { name: "pictures", endings: &["png", "jpg", "jpeg", "bmp", "gif"], is_one: any, read: picture, largest: 100 * KB },
    Reader { name: "own-files", endings: &["remarks", "product", "case", "drawings"], is_one: any, read: own, largest: 100 * KB },
    Reader { name: "zips", endings: &["zip"], is_one: any, read: folder, largest: 1024 * KB },
];

/// The reader with this name.
pub fn named(name: &str) -> Option<&'static Reader> {
    ALL.iter().find(|r| r.name == name)
}

fn text(data: &[u8]) -> String {
    String::from_utf8_lossy(data).into_owned()
}

/// Opens a board and draws it, with the lines of what is not connected yet.
fn show(path: &Path) -> Option<Board> {
    let mut board = Board::open(path).ok()?;
    let scene = ecad_scene::build(&board);
    let _ = scene.counts();
    settle_nets(&mut board);
    let _ = Network::new(&Outlines::without_rules(&board, 5000)).gaps();
    let _ = board.doc.write(Default::default());
    Some(board)
}

fn board(path: &Path, _: &[u8]) {
    show(path);
}

fn board_checks(path: &Path, _: &[u8]) {
    if let Ok(board) = Board::open(path) {
        let _ = ecad_drc::check(board, true);
    }
}

fn show_pages(design: &Design) {
    let settings = ecad_erc::Settings::of(design);
    let _ = ecad_erc::check(design, &settings, None);
    // A damaged design can show one page a thousand times.
    let classes = ecad_schematic::Classes::new(design, &ecad_schematic::Nets::new(design));
    for sheet in 0..design.sheets.len().min(4) {
        let _ = ecad_scene::build_page(design, &classes, sheet);
    }
}

fn schematic(path: &Path, _: &[u8]) {
    if let Ok(design) = Design::load(path) {
        show_pages(&design);
    }
}

fn parts(path: &Path, data: &[u8]) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut found = ecad_parts::Found::default();
    found.add(&name, data);
    let _ = found.parts();
    let mut found = ecad_parts::Found::default();
    found.open(path);
    if let Some(ending @ ("kicad_mod" | "kicad_sym")) = path.extension().and_then(|e| e.to_str()) {
        let text = text(data);
        if ending == "kicad_mod" {
            let _ = ecad_draft::FootprintDraft::read(&text);
            let inside = format!("(kicad_pcb (version 20241229) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) {text})");
            if let Ok(board) = Board::parse(inside) {
                let _ = ecad_scene::build(&board);
            }
        } else {
            let _ = ecad_draft::SymbolDraft::read(&text, None);
            let _ = ecad_library::skim(&text);
        }
    }
}

fn settings(path: &Path, data: &[u8]) {
    let text = text(data);
    match path.extension().and_then(|e| e.to_str()) {
        Some("pro") => {
            let _ = ecad_project::from_old_project(&text);
        }
        Some("kicad_wks") => {
            if let Some(frame) = ecad_project::Frame::parse(&text) {
                let names = ecad_scene::PageNames { layer: "F.Cu", sheet: "/", number: 1, count: 1 };
                let _ = ecad_scene::build_board_frame(&Board::blank(), &frame, names);
            }
        }
        _ => {
            // Beside a board with something on it, whose rules and classes they are.
            let board = path.with_extension("kicad_pcb");
            let done = fs::write(&board, SMALL).map_err(drop).and_then(|()| Board::open(&board).map_err(drop));
            if let Ok(board) = done {
                let _ = ecad_drc::check(board, true);
            }
        }
    }
}

const SMALL: &str = r#"(kicad_pcb (version 20241229) (generator "x") (general (thickness 1.6)) (paper "A4")
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user) (5 "F.SilkS" user) (1 "F.Mask" user))
(setup (pad_to_mask_clearance 0)) (net 0 "") (net 1 "GND") (net 2 "/VCC")
(footprint "R:R" (layer "F.Cu") (at 5 5) (property "Reference" "R1" (at 0 -2) (layer "F.SilkS"))
(pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask") (net 1 "GND"))
(pad "2" thru_hole circle (at 1 0) (size 1 1) (drill 0.5) (layers "*.Cu") (net 2 "/VCC")))
(gr_rect (start 0 0) (end 20 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
(segment (start 4 5) (end 4 10) (width 0.2) (layer "F.Cu") (net 1))
(via (at 4 10) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 1))
(zone (net 1) (net_name "GND") (layer "B.Cu") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
(fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3)) (polygon (pts (xy 1 1) (xy 19 1) (xy 19 19) (xy 1 19)))))"#;

/// Brings over a design of another program and opens what comes out, as the window does.
fn design(path: &Path, _: &[u8]) {
    let _ = ecad_formats::kind(path);
    let folder = path.with_file_name("made");
    let Ok(Some(done)) = ecad_formats::import(path, Goal::Folder(&folder)) else { return };
    show(&done.project.with_extension("kicad_pcb"));
    if let Ok(design) = Design::load(&done.project.with_extension("kicad_sch")) {
        show_pages(&design);
    }
}

fn design_or_parts(path: &Path, data: &[u8]) {
    design(path, data);
    parts(path, data);
}

fn spice(path: &Path, data: &[u8]) {
    use ecad_spice::Dialect;
    for dialect in [Dialect::NGSPICE, Dialect::LTSPICE_PSPICE, Dialect::HSPICE] {
        let _ = ecad_spice::Netlist::open(path, dialect);
    }
    parts(path, data);
}

fn solid(path: &Path, data: &[u8]) {
    let name = path.to_string_lossy();
    let _ = ecad_solid::read(&name, data, Default::default());
    let _ = ecad_solid::read_apart(&name, data, Default::default());
}

fn outline(_: &Path, data: &[u8]) {
    let _ = ecad_outline::Plan::read(data);
}

fn sheet(_: &Path, data: &[u8]) {
    if let Ok(pages) = ecad_datasheet::read(data.to_vec()) {
        let _ = ecad_datasheet::make::parts(&pages, Default::default());
    }
}

fn firmware(_: &Path, data: &[u8]) {
    if let Ok(program) = ecad_mcu::read(data) {
        for (from, size) in [(0, 1 << 15), (0x0800_0000, 1 << 16), (0x1000_0000, 1 << 21)] {
            let _ = program.image(from, size);
            let _ = program.outside(from, size);
        }
    }
}

fn shop(path: &Path, data: &[u8]) {
    let _ = ecad_shops::table::read(&path.to_string_lossy(), data, 0);
    let _ = ecad_table::read_csv(&text(data));
}

fn network(path: &Path, data: &[u8]) {
    let _ = ecad_wave::Touchstone::read(&text(data), None);
    let ports = path.extension().and_then(|e| e.to_str()?.strip_prefix('s')?.strip_suffix('p')?.parse().ok());
    let _ = ecad_wave::Touchstone::read(&text(data), ports);
}

fn ibis(path: &Path, _: &[u8]) {
    use ecad_ibis::{Buffer, Corner, Side};
    let Ok(opened) = ecad_ibis::open(path) else { return };
    for f in &opened.files {
        for c in &f.components {
            c.pins.iter().for_each(|p| _ = f.choices(p));
        }
        for m in &f.models {
            for corner in [Corner::Typical, Corner::Slow, Corner::Fast] {
                for side in [Side::Sends, Side::Hears] {
                    let Ok(b) = Buffer::new(f, m, corner, side) else { continue };
                    let _ = (b.ohms(true), b.ohms(false), b.range(), b.lasts());
                    let _ = b.alone(50.0, 0.0, 2e-12, false, &[(1e-9, true), (6e-9, false)], 20e-12, 500);
                }
            }
        }
    }
}

fn picture(_: &Path, data: &[u8]) {
    let _ = ecad_project::Picture::parse(data.to_vec());
}

/// What the program itself keeps beside a design. Other people send those too.
fn own(_: &Path, data: &[u8]) {
    let text = text(data);
    let _ = ecad_remarks::Remarks::parse(&text).all();
    let _ = ecad_product::Product::parse(&text);
    let _ = ecad_enclosure::Setup::parse(&text);
    let _ = ecad_drawing::Changes::parse(&text);
}

fn folder(path: &Path, _: &[u8]) {
    if let Ok(plan) = ecad_migrate::Plan::look(path, &|_| true) {
        let _ = plan.run(&path.with_file_name("made"), None, &|_| true);
    }
}

