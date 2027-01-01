//! What once brought the program down, made here as small as it goes. Each has to end soon, on a stack as small as
//! that of the threads that read files. Files that were cut in half or changed at random are the work of `ecad-harm`.

use ecad_harm::readers::named;
use std::sync::mpsc::channel;
use std::time::Duration;

/// Reads it as a file with this ending. Fails after a time in which a computer reads megabytes.
fn reads(reader: &str, ending: &str, data: impl AsRef<[u8]>) {
    let read = named(reader).expect("it is in the list").read;
    let data = data.as_ref().to_vec();
    let folder = std::env::temp_dir().join(format!("ecad-damaged-{}-{reader}-{}", std::process::id(), data.len()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("it.{ending}"));
    std::fs::write(&file, &data).unwrap();
    let (done, is_done) = channel();
    let thread = std::thread::Builder::new().stack_size(4 << 20);
    let thread = thread.spawn(move || {
        read(&file, &data);
        let _ = done.send(());
    });
    let end = is_done.recv_timeout(Duration::from_secs(60));
    assert_ne!(end, Err(std::sync::mpsc::RecvTimeoutError::Timeout), "{reader} does not come to an end");
    thread.unwrap().join().expect("it reads without a panic");
    let _ = std::fs::remove_dir_all(folder);
}

const DEEP: usize = 20_000;

fn nested(begin: &str, open: &str, close: &str, end: &str) -> String {
    format!("{begin}{}{}{end}", open.repeat(DEEP), close.repeat(DEEP))
}

#[test]
fn lists_in_lists() {
    reads("kicad-board", "kicad_pcb", nested("(kicad_pcb (version 20241229)", "(a ", ")", ")"));
    reads("kicad-schematic", "kicad_sch", nested("(kicad_sch (version 20250114)", "(a ", ")", ")"));
    reads("kicad-parts", "kicad_mod", nested("(footprint \"a\"", "(a ", ")", ")"));
    reads("eagle", "sch", nested("<?xml version=\"1.0\"?><eagle><drawing>", "<note>", "</note>", "</drawing></eagle>"));
    reads("eagle-parts", "lbr", nested("<eagle><drawing><library>", "<b>", "</b>", "</library></drawing></eagle>"));
    reads("step", "step", nested("ISO-10303-21;\nDATA;\n#1=A(", "(", ")", ");\nENDSEC;"));
    reads("spice", "cir", nested("* a\nR1 a b {", "(", ")", "}\n"));
    reads("spice", "cir", nested("* a\nR1 a b ic=", "[a=", "]", "\n"));
    reads("spice", "lib", (0..DEEP).map(|i| format!(".subckt a{i} b\n")).collect::<String>());
}

#[test]
fn long_expressions() {
    let sum = "1+".repeat(DEEP);
    reads("spice", "cir", format!("* a\nR1 a b {{{sum}1}}\n"));
    let either = "A.NetName == 'a' || ".repeat(DEEP);
    reads("kicad-settings", "kicad_dru", format!("(version 1)(rule a (condition \"{either}1\")(constraint clearance (min 1mm)))"));
    // Each word looks like the beginning of an expression that goes to the end.
    reads("spice", "cir", format!("* a\nR1 {}\n", "a ( b + ".repeat(DEEP)));
}

#[test]
fn marks_in_texts() {
    let text = |t: String| format!("(kicad_pcb (version 20241229) (layers (0 \"F.Cu\" signal) (5 \"F.SilkS\" user)) (gr_text \"{t}\" (at 0 0) (layer \"F.SilkS\") (effects (font (size 1 1)))))");
    reads("kicad-board", "kicad_pcb", text("~{".repeat(DEEP)));
    reads("kicad-board", "kicad_pcb", text("^{a}\\t".repeat(DEEP)));
    reads("kicad-board", "kicad_pcb", text("a".repeat(500_000)));
    // Letters so wide that they leave the plane, and a tab after them.
    reads("kicad-board", "kicad_pcb", text("aaaaaaaa\\ta".into()).replace("(size 1 1)", "(size 2000 2000)"));
}

#[test]
fn a_list_in_the_place_of_a_word() {
    reads("kicad-parts", "kicad_mod", "(footprint (a) (layer (b)) (uuid (c)) (pad (d) smd rect (at 0 0) (size 1 1) (layers (e)) (uuid (f))))");
    reads("kicad-schematic", "kicad_sch", "(kicad_sch (version (a)) (uuid (b)) (symbol (lib_id (c)) (at (d)) (uuid (e)) (property (f) (g))))");
}

#[test]
fn many_things_in_one_place() {
    let begin = "(kicad_pcb (version 20241229) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (net 0 \"\")";
    let via = "(via (at 10 10) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\") (net 0))";
    reads("kicad-board-checks", "kicad_pcb", format!("{begin}{})", via.repeat(700)));
    let pad = "(pad \"1\" thru_hole circle (at 0 0) (size 2 2) (drill 1) (layers \"*.Cu\"))";
    reads("kicad-board-checks", "kicad_pcb", format!("{begin}(footprint \"a\" (layer \"F.Cu\") (at 5 5) {}))", pad.repeat(400)));
}

#[test]
fn many_wires_from_one_place() {
    let wire = |i: usize| format!("(wire (pts (xy 50 50) (xy {} 100)) (uuid \"{i:08}-0000-0000-0000-000000000000\"))", i as f64 * 1.27);
    let wires: String = (0..8000).map(wire).collect();
    reads("kicad-schematic", "kicad_sch", format!("(kicad_sch (version 20250114) (paper \"A4\") {wires})"));
}

/// The same sheet many times, and pages that hold each other again and again.
#[test]
fn many_sheets() {
    let sheet = "(sheet (at 10 10) (size 20 20) (property \"Sheetname\" \"a\" (at 0 0 0)) (property \"Sheetfile\" \"b.kicad_sch\" (at 0 0 0)))";
    reads("kicad-schematic", "kicad_sch", format!("(kicad_sch (version 20250114) (paper \"A4\") {})", sheet.repeat(2000)));
}

#[test]
fn an_outline_that_crosses_itself() {
    let mut dice = ecad_harm::damage::Dice(7);
    let mut points = |n: usize| (0..n).map(|_| format!("(xy {} {})", dice.below(200), dice.below(200))).collect::<String>();
    let begin = "(kicad_pcb (version 20241229) (layers (0 \"F.Cu\" signal))";
    let area = format!("{begin}(gr_poly (pts {}) (layer \"F.Cu\") (width 0) (fill yes)))", points(3000));
    reads("kicad-board", "kicad_pcb", area);
    // Few corners, but two metres wide.
    let mut far = |n: usize| (0..n).map(|_| format!("(xy {} {})", dice.below(2_000_000_000) as f64 / 1e6, dice.below(2_000_000_000) as f64 / 1e6)).collect::<String>();
    let areas: String = (0..10).map(|_| format!("(gr_poly (pts {}) (layer \"F.Cu\") (width 0) (fill yes))", far(108))).collect();
    reads("kicad-board", "kicad_pcb", format!("{begin}{areas})"));
}

#[test]
fn a_data_sheet_of_remarks() {
    reads("data-sheet", "pdf", format!("%PDF-1.7\n{}", "%PDF0 360\n".repeat(100_000)));
    reads("data-sheet", "pdf", format!("%PDF-1.7\n{}", "<% 0 %bj] 25 ".repeat(80_000)));
}

/// A part with thousands of gates, all with one name, and each with a pin for the supply.
#[test]
fn a_part_of_many_gates() {
    let gates = "<gate name=\"A\" symbol=\"S\" x=\"0\" y=\"0\"/>".repeat(3000);
    reads("eagle", "sch", many_gates(&gates));
    let gates: String = (0..3000).map(|i| format!("<gate name=\"{i}\" symbol=\"S\" x=\"0\" y=\"0\"/>")).collect();
    reads("eagle", "sch", many_gates(&gates));
}

#[test]
fn a_gate_in_many_places() {
    let pins: String = (0..40).map(|i| format!("<pin name=\"{i}\" x=\"0\" y=\"{i}\" direction=\"out\"/>")).collect();
    let file = many_gates("<gate name=\"Z\" symbol=\"S\" x=\"0\" y=\"0\"/>").replace("</symbol>", &format!("{pins}</symbol>"));
    let instance = "<instance part=\"U1\" gate=\"Z\" x=\"0\" y=\"0\"/>";
    reads("eagle", "sch", file.replace(instance, &instance.repeat(3000)));
}

fn many_gates(gates: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><!DOCTYPE eagle SYSTEM \"eagle.dtd\"><eagle version=\"9.6.2\"><drawing><schematic>\
        <libraries><library name=\"L\"><packages><package name=\"P\"/></packages><symbols><symbol name=\"S\">\
        <pin name=\"V\" x=\"0\" y=\"0\" direction=\"pwr\"/><pin name=\"O\" x=\"0\" y=\"5.08\" direction=\"out\"/></symbol></symbols>\
        <devicesets><deviceset name=\"D\"><gates>{gates}</gates><devices><device name=\"\"><technologies><technology name=\"\"/></technologies>\
        </device></devices></deviceset></devicesets></library></libraries><parts><part name=\"U1\" library=\"L\" deviceset=\"D\" device=\"\"/></parts>\
        <sheets><sheet><instances><instance part=\"U1\" gate=\"Z\" x=\"0\" y=\"0\"/></instances><nets><net name=\"N\"><segment>\
        <pinref part=\"U1\" gate=\"A\" pin=\"V\"/></segment></net></nets></sheet></sheets></schematic></drawing></eagle>"
    )
}

/// Each remark made the reader look for an end through the whole rest.
#[test]
fn a_gerber_file_of_remarks() {
    reads("gerber", "gbr", format!("%FSLAX46Y46*%%MOMM*%{}M02*", "G04 a*".repeat(150_000)));
}

/// Each line looked through all of them for the number of its layer.
#[test]
fn a_layer_without_a_number() {
    let lines = "(line (pt 3.54 -1.0) (pt 3.54 3.0) (width 0))\n".repeat(20_000);
    reads("pcad", "pcb", format!("ACCEL_ASCII \"a.pcb\"\n(pcbDesign \"a\"\n(layerContents\n{lines}))\n"));
}

/// An ellipse that goes around a billion times.
#[test]
fn round_and_round() {
    let ellipse = "0\nELLIPSE\n8\n0\n10\n0\n20\n0\n11\n5\n21\n0\n40\n0.5\n41\n0\n42\n1e300\n";
    reads("dxf", "dxf", format!("0\nSECTION\n2\nENTITIES\n{ellipse}0\nENDSEC\n0\nEOF\n"));
}

#[test]
fn numbers_that_nothing_has() {
    reads("networks", "s2p", "[Version] 2.0\n# GHz S MA R 50\n[Number of Ports] 9223372036854775807\n[Network Data]\n1 1 1\n");
    let part = "EESchema-LIBRARY Version 2.4\nDEF A U 0 40 Y Y 4000000000 F N\nF0 \"U\" 0 0 50 H V C CNN\nDRAW\nX A 1 0 0 100 R 50 50 0 1 I\nENDDRAW\nENDDEF\n";
    reads("kicad-old-parts", "lib", part);
}

#[test]
fn the_beginning_alone() {
    let compound = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    for size in [8, 34, 61, 76, 511] {
        let mut head = compound.to_vec();
        head.resize(size, 0);
        if size > 32 {
            (head[30], head[32]) = (9, 6);
        }
        for (reader, ending) in [("altium-board", "pcbdoc"), ("altium-schematic", "schdoc"), ("altium-parts", "schlib"), ("orcad", "dsn")] {
            reads(reader, ending, &head);
        }
    }
    for reader in ecad_harm::readers::ALL {
        for ending in reader.endings {
            reads(reader.name, ending, "");
            reads(reader.name, ending, [0; 40]);
        }
    }
}

/// A cylinder wider than the moon, on which the kernel would work for ever.
#[test]
fn a_wild_solid() {
    let circle = "#7=CIRCLE('',#4,2.);#8=CIRCLE('',#6,2.);#9=CYLINDRICAL_SURFACE('',#4,4294967295.);";
    let text = format!(
        "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#1=CARTESIAN_POINT('',(0.,0.,0.));#2=DIRECTION('',(0.,0.,1.));\
        #3=DIRECTION('',(1.,0.,0.));#4=AXIS2_PLACEMENT_3D('',#1,#2,#3);#5=CARTESIAN_POINT('',(0.,0.,3.));\
        #6=AXIS2_PLACEMENT_3D('',#5,#2,#3);{circle}#11=CARTESIAN_POINT('',(2.,0.,0.));#12=CARTESIAN_POINT('',(2.,0.,3.));\
        #15=VERTEX_POINT('',#11);#16=VERTEX_POINT('',#12);#19=VECTOR('',#2,1.);#20=LINE('',#11,#19);\
        #22=EDGE_CURVE('',#15,#16,#20,.T.);#24=EDGE_CURVE('',#15,#15,#7,.T.);#25=EDGE_CURVE('',#16,#16,#8,.T.);\
        #30=ORIENTED_EDGE('',*,*,#24,.T.);#31=ORIENTED_EDGE('',*,*,#22,.T.);#32=ORIENTED_EDGE('',*,*,#25,.F.);\
        #33=ORIENTED_EDGE('',*,*,#22,.F.);#34=EDGE_LOOP('',(#30,#31,#32,#33));#35=FACE_OUTER_BOUND('',#34,.T.);\
        #80=ADVANCED_FACE('',(#35),#9,.T.);#81=CLOSED_SHELL('',(#80));#82=MANIFOLD_SOLID_BREP('',#81);\nENDSEC;\nEND-ISO-10303-21;\n"
    );
    reads("step", "step", text);
}
