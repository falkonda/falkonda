//! The files that a factory needs to make a board and to put its parts on.

use ecad_board::Board;
use ecad_fab::{ExcellonOptions, GerberOptions, Job, Stamp};
use ecad_geom::Pt;
use ecad_panel::{Design, Panel};
use ecad_sexpr::Style;

/// A finished file that is not written yet.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Output {
    pub name: String,
    /// What it is for.
    pub about: &'static str,
    pub bytes: Vec<u8>,
}

/// The layers and holes that make the board, in the one archive that board houses take.
pub fn archive(job: &Job, origin: Pt) -> Output {
    // Factories look for the grooves of a panel on the layer of the edge.
    let milled = ecad_panel::for_the_mill(job.board);
    let plotted = Job { board: milled.as_ref().unwrap_or(job.board), ..*job };
    let (plots, holes) = rayon::join(
        || ecad_fab::gerbers(&plotted, &GerberOptions { origin, ..GerberOptions::to_make() }),
        || ecad_fab::excellon(job, &ExcellonOptions { origin, ..ExcellonOptions::default() }),
    );
    let all: Vec<_> = plots.into_iter().chain(holes).collect();
    Output {
        name: format!("{}-gerber.zip", job.name),
        about: "The board itself. Upload this one to a board house",
        bytes: ecad_fab::zip(&all, job.stamp),
    }
}

/// One archive with all layers and holes, and for each variant the places and the list of parts.
pub fn files(board: &Board, name: &str) -> Vec<Output> {
    // A track that lies on a pad belongs to the net of that pad, whatever it was drawn for.
    let mut board = board.clone();
    ecad_connect::settle_nets(&mut board);
    let board = &board;
    let stamp = &Stamp::now();
    let job = Job { board, name, stamp };
    let mut files = vec![archive(&job, Pt::default())];
    if let Some(bytes) = ecad_paper::drill_map(board, name) {
        let about = "Where the holes are, and how many of each size";
        files.push(Output { name: format!("{name}-drill-map.pdf"), about, bytes });
    }
    let day = stamp.time.split('T').next().unwrap_or("");
    let drawings = ecad_drawing::drawings(board, name, day);
    files.push(Output {
        name: format!("{name}-drawing.pdf"),
        about: "Sizes, layers and notes for the factory, and where each part goes",
        bytes: ecad_drawing::as_pdf(&drawings),
    });
    files.push(Output {
        name: format!("{name}-ipc2581.zip"),
        about: "The whole board in one file, for factories that ask for IPC-2581",
        bytes: ecad_fab::zip(&[ecad_exchange::ipc2581(&job)], stamp),
    });
    let (odb, bytes) = ecad_exchange::odb(&job);
    let about = "The whole board in one file, for factories that ask for ODB++";
    files.push(Output { name: odb, about, bytes });
    let test = ecad_fab::test_points(&job, Default::default());
    files.push(Output {
        name: test.name,
        about: "Where to touch each net, for the electrical test",
        bytes: test.text.into_bytes(),
    });
    for b in ecad_fab::assembly(&job, Default::default(), &crate::columns(board)) {
        let both = [(b.places, "Where the machine puts the parts"), (b.parts, "Parts to buy")];
        for (file, about) in both {
            // Without a row under its head it says nothing.
            if file.text.lines().nth(1).is_some() {
                files.push(Output { name: file.name, about, bytes: file.text.into_bytes() });
            }
        }
    }
    files
}

/// The files for a sheet with several boards, made of these, and the sheet itself as a board with its settings.
pub fn panel_files(designs: &[Design], panel: &Panel, name: &str) -> Vec<Output> {
    let name = format!("{name}-panel");
    let mut all = files(&panel.board, &name);
    all.push(Output {
        name: format!("{name}.kicad_pcb"),
        about: "The panel itself, to look at or to change",
        bytes: panel.board.doc.write(Style::Normal).into_bytes(),
    });
    let settings = |board: &Board| {
        let beside = || std::fs::read_to_string(board.path.with_extension("kicad_pro")).ok();
        board.beside.settings.as_deref().map(str::to_owned).or_else(beside)
    };
    let texts: Vec<_> = designs.iter().map(|d| settings(d.board)).collect();
    let copies = |design: usize| (1..).zip(&panel.plan.copies).filter(move |(_, c)| c.design == design).map(|(n, _)| n).collect();
    // Those of the first board with settings count for the sheet.
    let mut of: Vec<_> = (0..designs.len()).map(|i| (designs[i].name, texts[i].as_deref(), copies(i))).collect();
    let first = of.iter().position(|o| o.1.is_some()).unwrap_or(0);
    of[..=first].rotate_right(1);
    if let Some(text) = ecad_panel::settings(&of) {
        all.push(Output { name: format!("{name}.kicad_pro"), about: "Its rules", bytes: text.into_bytes() });
    }
    all
}
