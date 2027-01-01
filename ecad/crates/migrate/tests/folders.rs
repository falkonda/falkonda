//! Folders as people have them: projects, loose files, libraries, and things that are no use here.

use ecad_altium::Compound;
use ecad_library::{Libraries, Places};
use ecad_migrate::{Done, Plan};
use ecad_parts::Store;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("ecad-migrate-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("old")).unwrap();
        Folder(path)
    }

    /// Writes a file of the old program.
    fn has(&self, path: &str, content: impl AsRef<[u8]>) {
        let path = self.0.join("old").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn look(&self) -> Plan {
        Plan::look(&self.0.join("old"), &|_| true).unwrap()
    }

    fn run(&self) -> Done {
        let store = Store::at(self.0.join("own"));
        self.look().run(&self.0.join("new"), Some(&store), &|_| true).unwrap()
    }

    fn there(&self, path: &str) -> bool {
        self.0.join("new").join(path).is_file()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A sheet of Altium with one resistor, and boxes that lead to other sheets.
fn sheet(part: &str, below: &[&str]) -> String {
    let mut out = "|HEADER=Protel for Windows - Schematic Capture Ascii File Version 5.0\n\
        |RECORD=31|SHEETSTYLE=5\n"
        .to_owned();
    out += &format!(
        "|RECORD=1|LIBREFERENCE=Res|LOCATION.X=300|LOCATION.Y=300|PARTCOUNT=2|CURRENTPARTID=1|UNIQUEID={part}\n\
         |RECORD=2|OWNERINDEX=1|OWNERPARTID=1|PINCONGLOMERATE=26|PINLENGTH=20|LOCATION.X=280|LOCATION.Y=300|DESIGNATOR=1\n\
         |RECORD=34|OWNERINDEX=1|LOCATION.X=300|LOCATION.Y=320|TEXT={part}\n"
    );
    for (i, file) in below.iter().enumerate() {
        out += &format!(
            "|RECORD=15|LOCATION.X=200|LOCATION.Y={}|XSIZE=100|YSIZE=50|UNIQUEID=BOX{i}\n\
             |RECORD=33|OWNERINDEX={}|TEXT={file}\n",
            400 + 60 * i,
            4 + 2 * i
        );
    }
    out
}

/// A board of Altium with one part, which comes from a sheet.
fn board(part: &str, sheet: &str) -> Vec<u8> {
    let record = |text: String| {
        let mut out = (text.len() as u32 + 1).to_le_bytes().to_vec();
        out.extend(text.as_bytes());
        out.push(0);
        out
    };
    let part = format!(
        "|LAYER=TOP|X=500mil|Y=500mil|ROTATION=0|PATTERN=SOT23|SOURCEDESIGNATOR={part}|UNIQUEID=ABCDEFGH|\
         SOURCEHIERARCHICALPATH={sheet}"
    );
    let streams = [
        ("Board6/Header", 1u32.to_le_bytes().to_vec()),
        ("Board6/Data", record("|RECORD=Board|ORIGINX=0mil|ORIGINY=0mil".to_owned())),
        ("Components6/Header", 1u32.to_le_bytes().to_vec()),
        ("Components6/Data", record(part)),
    ];
    Compound::new(streams.map(|(path, data)| (path.to_owned(), data))).write().unwrap()
}

fn project(files: &[&str]) -> String {
    let one = |(i, f): (usize, &&str)| format!("[Document{}]\nDocumentPath={f}\n", i + 1);
    let files: String = files.iter().enumerate().map(one).collect();
    format!("[Design]\nHierarchyMode=0\n{files}")
}

const EAGLE: &str = r#"<?xml version="1.0"?><eagle version="9.6.2"><drawing><layers/>"#;

fn eagle(what: &str) -> String {
    format!("{EAGLE}<{what}></{what}></drawing></eagle>")
}

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Windows writes paths its own way.
fn plain(path: impl AsRef<Path>) -> String {
    path.as_ref().to_str().unwrap().replace('\\', "/")
}

/// Which designs there are, and where each goes.
fn shown(plan: &Plan) -> Vec<[String; 2]> {
    plan.designs.iter().map(|d| [plain(&d.shown), plain(&d.goal)]).collect()
}

#[test]
fn every_design_is_there_once() {
    let f = Folder::new("once");
    f.has("Lamp/Lamp.PrjPcb", project(&["Sheets\\Top.SchDoc", "Lamp.PcbDoc", "Panel.PcbDoc"]));
    f.has("Lamp/Lamp.PcbDoc", board("R1", "Top"));
    f.has("Lamp/Panel.PcbDoc", board("R1", "Top"));
    f.has("Lamp/Sheets/Top.SchDoc", sheet("R1", &["Below.SchDoc"]));
    f.has("Lamp/Sheets/Below.SchDoc", sheet("R2", &[]));
    // Sheets without a project. The top one brings the other, and the circle ends somewhere.
    f.has("Loose/Main.SchDoc", sheet("R1", &["A.SchDoc"]));
    f.has("Loose/A.SchDoc", sheet("R2", &["B.SchDoc"]));
    f.has("Loose/B.SchDoc", sheet("R3", &["A.SchDoc"]));
    f.has("Loose/Board.PcbDoc", board("R9", "Other"));
    f.has("clock.brd", eagle("board"));
    f.has("clock.sch", eagle("schematic"));
    f.has("own.sch", "EESchema Schematic File Version 4");
    f.has(".hidden/x.brd", eagle("board"));
    f.has("Radio.pdsprj", "?");
    f.has("Empty.PrjPcb", project(&["Gone.SchDoc"]));
    let plan = f.look();
    assert_eq!(
        shown(&plan),
        [
            ["Lamp/Lamp.PrjPcb", "Lamp"],
            ["Loose/Board.PcbDoc", "Loose/Board"],
            ["Loose/Main.SchDoc", "Loose/Main"],
            ["clock.brd", "clock"],
        ]
    );
    assert_eq!((plan.own.len(), plan.unreadable.len()), (1, 1));
    assert_eq!(plan.others["Proteus"], [Path::new("Radio.pdsprj")]);

    let done = f.run();
    assert_eq!(done.projects().count(), 4, "{done}");
    for file in ["Lamp/Lamp.kicad_pcb", "Lamp/Panel/Panel.kicad_pcb", "Lamp/Panel/Panel.kicad_sch"]
    {
        assert!(f.there(file), "{file}: {done}");
    }
    assert!(f.there("Loose/Main/Main.kicad_sch") && f.there("clock/clock.kicad_pcb"));
    let notes = plain(fs::read_to_string(f.0.join("new/import-notes.txt")).unwrap());
    assert!(notes.contains("Files of Proteus, which cannot be brought over yet: Radio.pdsprj"));
    assert!(notes.contains("Lamp/Lamp.kicad_pro, from Lamp/Lamp.PrjPcb (Altium Designer)"));
    assert!(notes.contains("names is there: Empty.PrjPcb"), "{notes}");
}

#[test]
fn a_damaged_design_does_not_end_the_others() {
    let f = Folder::new("damaged");
    f.has("a/Good.SchDoc", sheet("R1", &[]));
    f.has("b/Bad.PcbDoc", "nothing");
    let done = f.run();
    let results: Vec<bool> = done.designs.iter().map(|(_, r)| r.is_ok()).collect();
    assert_eq!(results, [true, false]);
    assert!(!f.0.join("new/b").exists());
    assert!(format!("{done}").contains("The file cannot be read"), "{done}");
    // The folder with the results is not used twice.
    assert!(f.look().run(&f.0.join("new"), None, &|_| true).is_err());
}

#[test]
fn a_zip_is_like_a_folder() {
    let f = Folder::new("zip");
    let list = project(&["Top.SchDoc"]);
    let top = sheet("R1", &[]);
    let files = [("Lamp/Lamp.PrjPcb", list.as_bytes()), ("Lamp/Top.SchDoc", top.as_bytes())];
    let outside = [files[0], files[1], ("../../evil.brd", b"x".as_slice())];
    f.has("backup/2019.zip", zip(&outside));
    f.has("pictures.zip", zip(&[("a.png", b"x")]));
    let plan = f.look();
    assert_eq!(shown(&plan), [["backup/2019/Lamp/Lamp.PrjPcb", "backup/2019/Lamp"]]);
    assert!(!f.0.join("evil.brd").exists());
    let unpacked = plan.designs[0].file.clone();
    assert!(unpacked.is_file());
    drop(plan);
    assert!(!unpacked.exists());

    // By itself.
    let file = f.0.join("old/backup/2019.zip");
    assert!(
        ecad_migrate::is_packed(&file) && !ecad_migrate::is_packed(&f.0.join("old/pictures.zip"))
    );
    let plan = Plan::look(&file, &|_| true).unwrap();
    assert_eq!(shown(&plan), [["Lamp/Lamp.PrjPcb", "Lamp"]]);
    let place = ecad_migrate::place_for(&file, None);
    assert_eq!(place, dunce::canonicalize(&f.0).unwrap().join("old/backup/2019 (imported)"));
    assert_eq!(plan.run(&place, None, &|_| true).unwrap().projects().count(), 1);
}

const RES: &[u8] = include_bytes!("../../parts/tests/data/Res.SchLib");
const PAD: &[u8] = include_bytes!("../../parts/tests/data/Res.PcbLib");

#[test]
fn libraries_keep_their_names_and_find_each_other() {
    let f = Folder::new("libraries");
    f.has("Lib/Symbols.SchLib", RES);
    f.has("Lib/Footprints.PcbLib", PAD);
    // The same once more, and one that is called like a library that everybody has.
    f.has("Output/Symbols.SchLib", RES);
    f.has("Other/Device.SchLib", RES);
    // A file for each part.
    for name in ["A", "B", "C"] {
        f.has(&format!("Single/{name}.SchLib"), RES);
    }
    let done = f.run();
    let names: Vec<(&str, usize, usize)> =
        done.new_libraries().map(|l| (&*l.name, l.symbols, l.footprints)).collect();
    let all = [("Footprints", 0, 1), ("Symbols", 1, 0), ("My_Device", 1, 0), ("Single", 1, 0)];
    assert_eq!(names, all, "{done}");
    let copy = done.libraries.iter().find(|l| l.copy_of.is_some()).unwrap();
    assert_eq!(copy.copy_of.as_deref(), Some(Path::new("Lib/Symbols.SchLib")));

    let places = Places { own: f.0.join("own"), built_in: true, ..Places::default() };
    let there = Libraries::with(&places);
    for name in ["Symbols:Res", "My_Device:Res", "Single:Res"] {
        let symbol = there.symbol(name).unwrap().doc.write(Default::default());
        assert!(symbol.contains("\"Footprints:Pad_One\""), "{name}: {symbol}");
    }
    assert!(there.footprint("Footprints:Pad_One").is_ok());
    // Those of the program are still there.
    assert!(there.symbol("Device:R").is_ok());

    // Once more, nothing is there twice.
    let store = Store::at(f.0.join("own"));
    f.look().run(&f.0.join("again"), Some(&store), &|_| true).unwrap();
    let files = fs::read_dir(f.0.join("own/Symbols.kicad_symdir")).unwrap().count();
    assert_eq!((files, Libraries::with(&places).symbols.len()), (1, there.symbols.len()));
}

/// EasyEDA exports the schematic and the board one by one.
#[test]
fn halves_of_a_design_find_each_other() {
    let f = Folder::new("halves");
    let part = |name: &str| {
        format!(
            "LIB~400~300~package`R`~0~0~g~1~0~0#@$TEXT~P~400~290~0.6~0~none~3~~5~{name}~M 0 0~~t"
        )
    };
    let sch = |name: &str| {
        let part = format!(
            "LIB~400~300~package`R`~0~0~g~1~0~0#@$T~P~400~290~0~#000080~Arial~~~~~comment~{name}~1~start~t~0~"
        );
        format!(
            r#"{{"editorVersion": "6.5", "docType": "5", "title": "Lamp", "schematics": [{{"docType": "1", "title": "Sheet_1",
            "dataStr": {{"head": {{"docType": "1"}}, "shape": ["{part}"]}}}}]}}"#
        )
    };
    let pcb = |name: &str| {
        format!(
            r#"{{"head": {{"docType": "3"}}, "shape": ["{}", "HOLE~10~10~3~h~0"]}}"#,
            part(name)
        )
    };
    f.has("PCB_PCB_Lamp_2023-09-02.json", pcb("R1"));
    f.has("SCH_Lamp_2023-09-02.json", sch("R1"));
    // Of the same name, but not the same parts.
    f.has("PCB_Clock_2023-09-02.json", pcb("R1"));
    f.has("SCH_Clock_2023-09-02.json", sch("U7"));
    f.has("package.json", r#"{"name": "something else"}"#);
    let plan = f.look();
    assert_eq!(
        shown(&plan),
        [
            ["PCB_Clock_2023-09-02.json", "Clock"],
            ["PCB_PCB_Lamp_2023-09-02.json", "Lamp"],
            ["SCH_Clock_2023-09-02.json", "Clock 2"],
        ]
    );
    f.run();
    assert!(f.there("Lamp/Lamp.kicad_pcb") && f.there("Lamp/Lamp.kicad_sch"));
}

/// A type of part of PADS with its footprint.
fn pads_type(name: &str, footprint: &str) -> String {
    format!(
        "*PADS-LIBRARY-PART-TYPES-V9*\n\n{name} {footprint} I RES 1 1 0 0 0\n\
         TIMESTAMP 2026.01.01.00.00.00\nGATE 0 2 0\n1 1 L \n2 1 L \n\n*END*\n"
    )
}

fn pads_footprint(name: &str) -> String {
    format!(
        "*PADS-LIBRARY-PCB-DECALS-V9*\n\n{name} M 0 0 0 0 0 0 2 1 0\n\
         TIMESTAMP 2026.01.01.00.00.00\nT-1 0 -1 0 1\nT1 0 1 0 2\n\
         PAD 0 3 P 0\n-2 0.9 R\n-1 0 R\n0 0 R\n\n*END*\n"
    )
}

#[test]
fn libraries_of_pads_are_several_files() {
    let f = Folder::new("pads-parts");
    // What a part site gives: the footprint is called otherwise.
    f.has("site/R1K.p", pads_type("R1K", "R0603"));
    f.has("site/R0603.d", pads_footprint("R0603"));
    // Two libraries of one folder, and a program in C.
    f.has("all/one.p", pads_type("R2K", "R0805"));
    f.has("all/one.d", pads_footprint("R0805"));
    f.has("all/two.p", pads_type("R3K", "R0805"));
    f.has("all/main.c", "int main(void) { return 0; }");
    f.has("all/main.d", "main.o: main.c");
    let plan = f.look();
    let files = |i: usize| plan.libraries[i].iter().map(|l| plain(&l.shown)).collect::<Vec<_>>();
    assert_eq!(plan.libraries.len(), 3);
    assert_eq!(files(0), ["all/one.p", "all/one.d"]);
    assert_eq!(files(1), ["all/two.p"]);
    assert_eq!(files(2), ["site/R1K.p", "site/R0603.d"]);
    let done = f.run();
    let all: Vec<_> =
        done.libraries.iter().map(|l| (l.name.as_str(), l.symbols, l.footprints)).collect();
    assert_eq!(all, [("one", 1, 1), ("two", 1, 1), ("R1K", 1, 1)]);
    assert!(done.libraries.iter().all(|l| l.without_footprint.is_empty()));
}

#[test]
fn a_board_and_a_schematic_of_pads_are_one_design() {
    let f = Folder::new("pads-pair");
    let parts = |line: &str| (1..=3).map(|i| line.replace('#', &i.to_string())).collect::<String>();
    let sheet = |net: &str| {
        let parts = parts("R# RES 1#000 5000 0 0 100 10 100 10 0 0 0 0 0 0\n\"Arial\"\n\"Arial\"\n");
        format!(
            "*PADS-LOGIC-V9.0* DESIGN EXPORT FILE FROM PADS LOGIC\n\n*SHT* 1 Main -1 $$$NONE\n\n\
             *PARTTYPE*   ITEMS\n\nRES RES 1 0 0 0\nTIMESTAMP 2026.01.01.00.00.00\n\
             GATE 1 2 0\nRES\n1 1 L \n2 1 L \n\n*PART*       ITEMS\n\n{parts}\n*CONNECTION*\n\n\
             *SIGNAL* {net} 0 0\nR1.2 R2.1 2 0\n2300 5000\n3700 5000\n\n*END*\n"
        )
    };
    let board = |net: &str| {
        let parts = parts("R# RES #0 10 0 U N 0 -1 0 -1 0\n");
        format!(
            "!PADS-POWERPCB-V9.5-METRIC! DESIGN DATABASE ASCII FILE 1.0\n\n*PART*       ITEMS\n\n\
             {parts}\n*ROUTE*      ITEMS\n\n*SIGNAL* {net} 0 0\nR1.2 R2.1\n\n*END*\n"
        )
    };
    f.has("lamp/sheet.txt", sheet("LIGHT"));
    f.has("lamp/layout.asc", board("LIGHT"));
    // Every small design has an R1, so names of parts alone say little.
    f.has("other/layout.asc", board("SOUND"));
    f.has("readme.txt", "*PADS* are nice");
    let plan = f.look();
    assert_eq!(shown(&plan), [["lamp/layout.asc", "lamp"], ["other/layout.asc", "other"]]);
    f.run();
    assert!(f.there("lamp/layout.kicad_pcb") && f.there("lamp/layout.kicad_sch"));
    assert!(f.there("other/layout.kicad_pcb") && !f.there("other/layout.kicad_sch"));
}

#[test]
fn it_can_be_stopped() {
    let f = Folder::new("stop");
    f.has("a.SchDoc", sheet("R1", &[]));
    let stopped = Plan::look(&f.0.join("old"), &|_| false).unwrap_err();
    assert_eq!(stopped.kind(), std::io::ErrorKind::Interrupted);
    let stopped = f.look().run(&f.0.join("new"), None, &|_| false).unwrap_err();
    assert_eq!(stopped.kind(), std::io::ErrorKind::Interrupted);
}

const LAYER: &str = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10R,1X1*%\nD10*\nX1000000Y1000000D03*\nX9000000Y1000000D03*\nM02*\n";
const HOLES: &str = "M48\nMETRIC,TZ\nT1C0.800\n%\nT1\nX1.0Y1.0\nX9.0Y1.0\nM30\n";

/// Which files and folders are boards for a factory, and which only belong to a design.
#[test]
fn files_for_a_factory_are_one_board_for_each_folder() {
    let f = Folder::new("factory");
    // Layers and holes in two folders beside each other are one board.
    f.has("clock/gerber/clock.gtl", LAYER);
    f.has("clock/gerber/clock.gbl", LAYER);
    f.has("clock/gerber/readme.txt", "Please make ten of them");
    f.has("clock/drill/clock.drl", HOLES);
    f.has("radio.zip", zip(&[("radio.gtl", LAYER.as_bytes()), ("radio.drl", HOLES.as_bytes())]));
    // The design itself knows more.
    f.has("lamp/lamp.PcbDoc", board("Q1", ""));
    f.has("lamp/made/lamp.gtl", LAYER);
    f.has("lamp/made/lamp.drl", HOLES);
    let plan = f.look();
    let all: Vec<String> = plan.designs.iter().map(|d| plain(&d.shown)).collect();
    assert_eq!(all, ["lamp/lamp.PcbDoc", "clock/drill", "radio.zip"]);
    assert!(plan.libraries.is_empty(), "{:?}", plan.libraries);
    assert_eq!(plan.unreadable.len(), 1);
    assert_eq!(plain(&plan.unreadable[0].0), "lamp/made");
    let done = f.run();
    assert!(done.designs.iter().all(|d| d.1.is_ok()), "{done}");
    let clock = done.designs[1].1.as_ref().unwrap();
    let text = fs::read_to_string(clock.project.with_extension("kicad_pcb")).unwrap();
    assert_eq!(text.matches("(drill 0.8)").count(), 2, "{text}");
}
