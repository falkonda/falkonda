//! One field for everything: tools, steps, numbers, sums, and the words of other programs.
use app_ui::tongue::shown;
use ecad_say::{Said, Say, say, word};
use crate::app::*;
use crate::kit::*;
use crate::table::{TOOLS, tool};
use crate::theme::*;
use crate::view::V;
use crate::work::Sel;
use app_doc::At;
use app_ui::el::{Cursor, Field, Put, Raw, col, field, icon, key, row};
use app_ui::geom::{Pt, rgba};
use std::rc::Rc;

pub struct Find { pub text: String, /** The answer Enter takes. */ pub at: usize, /** Small and beside the pointer. */ pub near: Option<Pt> }

struct Hit { s: f64, icon: &'static str, name: Said, hint: Said, key: String, go: Act }

fn plain_letters(s: &str) -> String {
    s.chars().flat_map(|c| c.to_lowercase()).map(|c| match c { 'à'..='å' => 'a', 'ç' => 'c', 'è'..='ë' => 'e', 'ì'..='ï' => 'i', 'ñ' => 'n', 'ò'..='ö' | 'ø' => 'o', 'ù'..='ü' => 'u', 'ý' | 'ÿ' => 'y', c => c }).collect()
}
/// How well a text answers a question. Every word must begin a word of the text, longer ones may also sit inside.
pub fn score(ask: &str, text: impl Say) -> f64 {
    let (here, english) = (shown(&text), text.english().to_string());
    let s = fits(ask, &here);
    if here == english { s } else { s.max(fits(ask, &english)) }
}
/// Scripts without gaps between words: any sign can be the first one of a word.
fn gapless(c: char) -> bool { matches!(c, '\u{0E00}'..='\u{0E7F}' | '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}') }
fn fits(ask: &str, text: &str) -> f64 {
    let (q, t) = (plain_letters(ask), plain_letters(text));
    let mut s = 0.0;
    for w in q.split_whitespace() {
        let begins = |i: usize| i == 0 || !t[..i].ends_with(|c: char| c.is_alphanumeric()) || t[i..].starts_with(gapless);
        let i = if w.chars().count() < 4 { t.match_indices(w).map(|m| m.0).find(|i| begins(*i)) } else { t.match_indices(w).map(|m| m.0).find(|i| begins(*i)).or_else(|| t.find(w)) };
        let Some(i) = i else { return 0.0 };
        s += if i == 0 { 6.0 } else if begins(i) { 4.0 } else { 1.0 };
        if t.len() == w.len() { s += 6.0; }
    }
    s / (1.0 + t.chars().count() as f64 * 0.01)
}
/// How well a word fits to a list of names with commas between them: the best of them counts, however long the list is.
pub fn score_of(ask: &str, list: impl Say) -> f64 {
    let one = |l: &str| names(l).map(|w| fits(ask, w)).fold(fits(ask, l) * 0.5, f64::max);
    one(&shown(&list)).max(one(&list.english()))
}
/// The names in a list, with the commas of every script.
fn names(list: &str) -> impl Iterator<Item = &str> { list.split([',', '、', '，']).map(str::trim).filter(|w| !w.is_empty()) }
/// How well the names fit that a tool has in other programs. What the part itself is made of comes before them.
fn elsewhere(ask: &str, t: &crate::table::Tool) -> f64 { OTHER.iter().filter(|o| o.1 == t.id).map(|o| score_of(ask, &o.0)).fold(score_of(ask, &t.also), f64::max) * 1.1 }
/// How well a tool fits: its own name first, then what other programs call it, then what it does.
pub fn of_tool(ask: &str, t: &crate::table::Tool) -> f64 { (score(ask, &t.name) * 3.0).max(elsewhere(ask, t)).max(score(ask, &t.say) * 0.7).max(score(ask, all_of([&t.name, &t.also, &t.say])) * 0.5) }
/// The word of a list that fits, with a capital letter.
fn known(ask: &str, list: &Said) -> Said {
    let (here, english) = (shown(list), list.english());
    let hit = names(&here).find(|w| fits(ask, w) > 0.0).or_else(|| names(english).find(|w| fits(ask, w) > 0.0)).or_else(|| names(&here).next()).unwrap_or_default().to_string();
    Said::name(hit)
}
/// Several texts as one, to look in all of them at once.
fn all_of<const N: usize>(l: [&Said; N]) -> Said { Said::join(l.into_iter().cloned(), ", ") }

/// The first names of a list, as many as fit into a row.
fn few(list: &Said) -> Said { let (here, mut n) = (shown(list), 0); Said::name(names(&here).take_while(|w| { n += w.chars().count() + 2; n <= 62 }).collect::<Vec<_>>().join(", ")) }

/// What other programs call it, where the table of tools does not say so.
const OTHER: &[(Said, &str)] = &[(say!("Workplane, datum plane, offset plane, construct"), "plane"), (say!("Press pull, push pull"), "pull"), (say!("Circular pattern, polar array, rectangular pattern"), "pattern"), (say!("Countersink, counterbore"), "hole"), (say!("Section analysis"), "section"), (say!("Inspect"), "measure")];

/// The commands that have nothing to do with 3D parts.
// By their English names.
const ALWAYS: [&str; 12] = [word!("Accessibility"), word!("Tab goes through the whole window"), word!("Record the window"), "Light look", "Dark look", "More contrast", "Less motion", "Settings", "Speed", "Guides", "About", "Open a file"];
type Command = (&'static str, Said, Said, &'static str, fn(&mut App));
const COMMANDS: &[Command] = &[
    ("sun", say!("Light look"), say!("Colours, light mode, theme"), "", |a| { a.set.shade = crate::set::Shade::Light; a.shade(); a.keep_settings(); }),
    ("moon", say!("Dark look"), say!("Colours, dark mode, night, theme"), "", |a| { a.set.shade = crate::set::Shade::Dark; a.shade(); a.keep_settings(); }),
    ("look", say!("More contrast"), say!("High contrast, darker words, stronger lines, easier to read, accessibility"), "", |a| { a.set.clear = !a.set.clear; a.shade(); a.keep_settings(); }),
    ("pause", say!("Less motion"), say!("Reduce animation, no gliding, accessibility"), "", |a| { a.set.calm = !a.set.calm; a.keep_settings(); let s = if a.calm() { say!("The view jumps from now on") } else { say!("The view glides again") }; a.tell(s, None); }),
    ("person", say!("Accessibility"), say!("Without a mouse, keyboard only, screen reader, NVDA, JAWS, Narrator, Orca, VoiceOver, blind, low vision, colour blind, larger text, zoom, focus, a11y"), "", |a| a.sheet = Some(Sheet::Settings("access"))),
    ("person", say!("Tab goes through the whole window"), say!("Keyboard navigation, focus, without a mouse, accessibility"), "", |a| { a.set.walk = !a.set.walk; a.keep_settings(); let s = if a.set.walk { say!("Tab goes through the whole window") } else { say!("Tab hides the panels beside a part") }; a.tell(s, None); }),
    ("settings", say!("Settings"), say!("Options, preferences, size of everything, larger text"), "Ctrl ,", |a| a.sheet = Some(Sheet::Settings("look"))),
    ("cpu", say!("Speed"), say!("Cores, processor, graphics card"), "", |a| a.sheet = Some(Sheet::Settings("speed"))),
    ("mouse", say!("Mouse like another program"), say!("Fusion, SolidWorks, Onshape, Blender, FreeCAD, navigation"), "", |a| a.sheet = Some(Sheet::Settings("mouse"))),
    ("puck", say!("3D mouse"), say!("SpaceMouse, SpaceNavigator, 3Dconnexion, spacemouse buttons, speed, lean, horizon"), "", |a| a.show_hands()),
    ("puck", say!("Trackpad and touch screen"), say!("Touchpad, two fingers, pinch, gestures, scroll, turn, direction, touchscreen, tablet"), "", |a| a.show_hands()),
    ("keyboard", say!("Shortcuts"), say!("Keys, hotkeys"), "?", |a| a.open_keys()),
    ("book", say!("Guides"), say!("Help, how to, manual, tutorial, documentation, step by step, learn, beginner"), "F1", |a| a.open_manual()),
    ("info", say!("Report a problem"), say!("Bug, mistake, error, crash, feedback, idea, wish, question, support, contact, tell us, GitHub"), "", |a| a.open_tells(None)),
    ("info", say!("About"), say!("Version, licences, kernel"), "", |a| a.sheet = Some(Sheet::Settings("about"))),
    ("people", say!("Page for the browser"), say!("Share, send, show somebody, customer, viewer, web page, HTML, 3D PDF, eDrawings, view only, without this program, phone, publish"), "", |a| a.export_page()),
    ("export", say!("Export"), say!("STEP, STL, 3MF, 3D print, save as"), "Ctrl E", |a| a.open_export()),
    ("motor", say!("Robot for a simulator"), say!("URDF, SDF, MJCF, ROS, RViz, Gazebo, MuJoCo, Isaac Sim, Drake, sw2urdf, URDF exporter, Simscape Multibody, robot arm, robot dog, reinforcement learning, inertia, links and joints"), "", |a| a.open_robot()),
    ("drawing", say!("Drawing"), say!("Workshop drawing, technical drawing, blueprint, sheet, draft, 2D, dimensions, sizes, tolerances, GD&T, title block, views, section, projection, print, PDF, DXF"), "", |a| a.open_paper()),
    ("table", say!("Hole table"), say!("Hole chart, table of holes, drill table, coordinates, ordinate, positions of holes, drawing"), "", |a| { a.open_paper(); a.paper_holes(); }),
    ("flat", say!("Flat pattern on the drawing"), say!("Unfold, unroll, develop, flat view, blank, sheet metal, bend lines, laser"), "", |a| { a.open_paper(); a.paper_flat(); }),
    ("table", say!("Bend table"), say!("Bends, bend lines, bend notes, bending angle, press brake, sheet metal, flat pattern, drawing"), "", |a| { a.open_paper(); a.paper_bends(); }),
    ("sheetsize", say!("Template"), say!("Company, logo, title block, own frame, border, sheet format, drawing template, letterhead, custom fields, slddrt, dwt, customer"), "", |a| { a.open_paper(); a.paper_select(Some(crate::paper::On::Template)); }),
    ("check", say!("Company rules"), say!("Standards, drafting standard, drawing standard, style, company standard, layers, layer names, DXF layers, allowed materials, required fields, check drawing, design checker, compliance, norms"), "", |a| { a.open_paper(); a.paper_select(Some(crate::paper::On::Rules)); }),
    ("auxview", say!("Auxiliary view"), say!("Straight onto a slanted face, inclined face, view A, true shape, normal view, drawing"), "", |a| { a.open_paper(); a.paper_take(crate::paper::Hand::Straight); }),
    ("wayview", say!("Aligned section"), say!("Unfolded section, several planes, section along a line, offset section, stepped section, revolved section, bolt circle, drawing"), "", |a| { a.open_paper(); a.paper_take(crate::paper::Hand::Way); }),
    ("cropview", say!("Crop view"), say!("Partial view, cut off view, trim view, only a piece, drawing"), "", |a| { a.open_paper(); a.paper_take(crate::paper::Hand::Crop); }),
    ("breakview", say!("Broken view"), say!("Break view, break line, shorten, long part, shaft, interrupted view, foreshortened, drawing"), "", |a| { a.open_paper(); a.paper_shorten(None); }),
    ("ruler", say!("Sizes in inches"), say!("Inch, inches, imperial, metric, millimetres, mm, units, dual dimensions, decimals, precision, decimal places, ASME, ANSI, American, drawing"), "", |a| { a.open_paper(); a.paper_select(None); }),
    ("history", say!("Revision"), say!("List of changes, revision table, revision block, revision triangle, cloud, change note, ECO, ECN, new version of a drawing, index"), "", |a| { a.open_paper(); a.paper_select(Some(crate::paper::On::Change)); }),
    ("printer", say!("3D print"), say!("Slicer, slice, slicing, layers, supports, brim, infill, G-code, additive, FDM, filament, PLA, PETG, Bambu, Prusa, Creality, Klipper"), "", |a| if a.prints().is_none() { a.open_print() }),
    ("mill", say!("Milling"), say!("CAM, CNC, G-code, toolpath, machining, mill, router, manufacture, pocket, contour, facing, drilling, adaptive clearing, feeds and speeds, setup, stock, post processor, Grbl, Mach3, LinuxCNC, Haas, Fanuc, Siemens, Sinumerik, HSM, CAMWorks"), "", |a| if a.mills().is_none() { a.open_mill() }),
    ("load", say!("Strength"), say!("Simulation, simulate, FEA, FEM, finite elements, stress, stress analysis, strain, load, force, does it hold, will it break, bending, deflection, von Mises, safety factor, test, buckling, contact, bolt preload, tightened screws, press fit, friction, interference fit"), "", |a| a.open_trial(Some(app_doc::trial::Asks::Strength))),
    ("load", say!("How long it lasts"), say!("Fatigue, durability, cycles, S-N curve, Wöhler, Goodman, endurance, repeated load, lifetime, wear out"), "", |a| a.open_trial(Some(app_doc::trial::Asks::Strength))),
    ("vibrate", say!("Vibration"), say!("Simulation, natural frequency, own frequency, modal analysis, modes, resonance, eigenfrequency, shaking, rattle, hum, swing, Hz"), "", |a| a.open_trial(Some(app_doc::trial::Asks::Swing))),
    ("flatten", say!("Sewing pattern"), say!("Pattern, cover, upholstery, seat cover, leather, fabric, textile, veneer, wrap, unroll, unwrap, UV, seam, dart, papercraft"), "", |a| if a.cloths().is_none() { a.open_cloth() }),
    ("slim", say!("Make it lighter"), say!("Lightweight, lightening, generative design, topology optimization, optimisation, shape optimization, save weight, save material, less mass, weight reduction, holes, pockets, ribs"), "", |a| a.open_lighter()),
    ("make", say!("Can it be made?"), say!("DFM, design for manufacturing, manufacturability, machinable, millable, printable, mouldable, moldable, undercut analysis, wall thickness analysis, draft analysis, minimum radius, producible, factory"), "", |a| if a.makes().is_none() { a.open_make() }),
    ("sun", say!("Heat"), say!("Simulation, thermal, temperature, how hot, warm, cooling, heat sink, thermal analysis"), "", |a| a.open_trial(Some(app_doc::trial::Asks::Heat))),
    ("wind", say!("Air and water"), say!("Simulation, flow, CFD, fluid, computational fluid dynamics, aerodynamics, wind tunnel, air flow, drag, drag coefficient, pressure loss, fan, ventilation, cooling, enclosure, slits, vents, chip temperature, pipe flow, FlowSimulation, streamlines"), "", |a| a.open_trial(Some(app_doc::trial::Asks::Flow))),
    ("image", say!("Picture"), say!("Render, rendering, photo, realistic, Cycles, studio light, catalogue, product picture, image, film, video, turntable, animation, MP4"), "", |a| a.open_picture()),
    ("image", say!("How to make a picture"), say!("Guide, help, tutorial, manual, rendering, documentation"), "", |a| a.pic_guide(Some(0))),
    ("image", say!("How to make a product video"), say!("Guide, help, tutorial, manual, product film, turntable, animation, MP4, documentation"), "", |a| a.pic_guide(Some(1))),
    ("image", say!("How to add clips, a voice and moving words"), say!("Guide, help, tutorial, manual, voice-over, narration, screen recording, subtitles, film, documentation"), "", |a| a.pic_guide(Some(2))),
    ("image", say!("Logo on a part"), say!("Label, sticker, decal, brand, print, own picture"), "", |a| a.open_picture()),
    ("image", say!("Lamps for a picture"), say!("Light setup, three-point lighting, studio light, softbox, own light"), "", |a| a.open_picture()),
    ("image", say!("Moving parts in a video"), say!("Animation, timeline, keyframes, exploded view, assembly video"), "", |a| a.open_picture()),
    ("image", say!("Music for a video"), say!("Sound, song, audio, MP3, soundtrack"), "", |a| a.open_picture()),
    ("image", say!("A clip or a photo in a video"), say!("Add footage, insert video, MP4, MOV, B-roll, image, slideshow, cut, trim"), "", |a| a.open_picture()),
    ("mic", say!("Voice for a video"), say!("Speak, narration, voiceover, voice-over, microphone, dub, recording, WAV, M4A"), "", |a| a.open_picture()),
    ("image", say!("Moving words in a video"), say!("Title, text, caption, subtitle, lower third, typewriter, animated text"), "", |a| a.open_picture()),
    ("record", say!("Record the window"), say!("Screen recording, screen capture, screencast, record screen, film the screen, tutorial, video of my work"), "", |a| a.rec_open()),
    ("import", say!("Open a file"), say!("Import, URDF, SDF, MJCF, robot, STEP, Fusion 360, F3D, SolidWorks, SLDPRT, FreeCAD, FCStd, IGES, IGS, AutoCAD, DWG, DXF, Rhino, 3DM, Parasolid, X_T, ACIS, SAT, mesh, STL, 3MF, OBJ, PLY, scan, triangles, KiCad board, PCB"), "Ctrl O", |a| a.open_dialog()),
    ("import", say!("What became of the opened file"), say!("Report, import, Fusion 360, SolidWorks, FreeCAD, IGES, DWG, missing steps"), "", |a| a.show_came()),
    ("plus", say!("New part"), say!("Empty part, new component"), "Ctrl N", |a| a.new_part()),
    ("asm", say!("New assembly"), say!("Put parts together, SolidWorks assembly, joints, mates, components, mechanism, movement"), "", |a| { let with = a.work().filter(|w| w.asm.is_none() && !w.shown.is_empty()).map(|w| w.id); a.new_assembly(with); }),
    ("asm", say!("Assembly from the bodies"), say!("Break up, separate bodies, components from bodies, STEP assembly"), "", |a| if a.work().is_some_and(|w| w.asm.is_none() && w.shown.len() > 1) { a.assembly_of_bodies(); } else { a.tell(say!("This is for a part with more than one body"), None); }),
    ("insert", say!("Insert a part"), say!("Component, place component, into the assembly"), "", |a| if a.asm().is_some() { let at = a.stage().mid(); a.insert_menu(app_ui::el::To::Box(app_ui::geom::rect(at.x, at.y, 0.0, 0.0)), app_ui::el::Side::Below); } else { a.new_assembly(None); }),
    ("board", say!("Insert a circuit board"), say!("PCB, KiCad, board as a part, into the assembly"), "", |a| a.ask_board(|a, p| a.bring_circuit(p))),
    ("joint", say!("Join two parts"), say!("Joint, mate, constraint, hinge, connect, motion, revolute, slider, rigid"), "", |a| if a.asm().is_some() { a.join_start(); } else { a.tell(say!("Joints hold parts together in an assembly"), Some((say!("New assembly"), act(|a| a.new_assembly(None))))); }),
    ("drive", say!("Motion link"), say!("Gear, gears, gear mate, gear relation, gear ratio, transmission, gearbox, planetary, worm, bevel, belt, timing belt, pulley, chain, sprocket, rack and pinion, lead screw, cam, camshaft, cam mate, follower, tie two joints, one drives the other, mechanical mate"), "", |a| if a.asm().is_some() { a.link_start(); } else { a.tell(say!("Gears and belts tie two joints of an assembly"), Some((say!("New assembly"), act(|a| a.new_assembly(None))))); }),
    ("motor", say!("Simulate the product"), say!("Run, simulation, motion study, motion analysis, digital twin, mechatronics, co-simulation, multibody, dynamics, physics, contact, collision, gravity, friction, falling, drop, motor, servo, firmware, program, limit switch, does it move, whole product"), "", |a| a.open_run()),
    ("inplace", say!("Edit in place"), say!("Edit in context, edit component, edit part in assembly, activate component, in-place, top-down design, show the neighbours, project from another part, cover that follows its housing, adaptive, external reference"), "", |a| if let Some(q) = a.asm() { match q.comp() { Some(c) => a.edit_in_place(c), None => a.tell(say!("Pick a part first, then edit it in place"), None) } } else { a.show_near(); }),
    ("fasten", say!("Fasten"), say!("Screws into all holes, insert fastener, bolted connection, fill holes, drill and screw together, fix parts"), "", |a| if a.asm().is_some() { a.open_fasten(); } else { a.tell(say!("Screws hold parts together in an assembly"), Some((say!("New assembly"), act(|a| a.new_assembly(None))))); }),
    ("pattern", say!("Pattern of components"), say!("Linear pattern, circular pattern, array, copy a part many times, row, circle, multiply, duplicate, repeat, bolt circle, instances, polar array, one in each hole"), "", |a| a.repeat_start(false)),
    ("mirror", say!("Mirror components"), say!("Opposite hand, left and right, symmetric, other side, mirrored part, flip, reflect"), "", |a| a.repeat_start(true)),
    ("replace", say!("Replace a part"), say!("Replace components, exchange, swap, substitute, change symbol, another part instead, other size"), "", |a| a.swap_tool()),
    ("cable", say!("Cable"), say!("Routing, route, wire, wiring, harness, electrical, flexible cable, cord, lead, ribbon, connect plugs, cable length, bend radius"), "", |a| a.cable_find(app_doc::cables::Sort::Cable)),
    ("bundle", say!("Bundle of wires"), say!("Wire harness, loom, cable tree, wiring, single wires, crimp, JST"), "", |a| a.cable_find(app_doc::cables::Sort::Bundle)),
    ("bundle", say!("Cables from the board app"), say!("Import cables, wiring harness, multi-board, several boards, connect boards, product"), "", |a| if a.asm().is_some() { a.bring_looms(); } else { a.tell(say!("Open an assembly first"), None); }),
    ("hose", say!("Hose"), say!("Tube, tubing, flexible tube, water, air, pneumatic, hydraulic, coolant"), "", |a| a.cable_find(app_doc::cables::Sort::Hose)),
    ("pipe", say!("Pipe"), say!("Piping, tube, tubing, rigid tube, elbow, fitting, bent tube, conduit, copper, water, gas"), "", |a| a.cable_find(app_doc::cables::Sort::Pipe)),
    ("explode", say!("Pull an assembly apart"), say!("Exploded view, explosion"), "", |a| if a.asm().is_some() { a.explode(); } else { a.tell(say!("Open an assembly first"), None); }),
    ("look", say!("Overlaps in orange"), say!("Interference, clash, collision, overlap, run into each other, interference detection, colour, color, red, highlight, remove colour, turn off, hide"), "", |a| if let Some(on) = a.asm().map(|q| q.check.colours()) { a.colour_clashes(!on); a.tell(if on { say!("Overlaps are not coloured any more") } else { say!("Overlaps are orange") }, None); } else { a.tell(say!("Open an assembly first"), None); }),
    ("howto", say!("Assembly instructions"), say!("Step by step, work instructions, how it goes together, build guide, order of assembly, assembly sequence, IKEA, furniture, manual, exploded animation, animation workspace, Composer, storyboard, technical illustration, PDF, instruction film"), "", |a| a.open_howto()),
    ("stack", say!("Tolerance stack-up"), say!("Does it still fit, tolerance analysis, tolerance chain, stackup, stack up, worst case, RSS, root sum square, Monte Carlo, TolAnalyst, statistical tolerancing, gap, clearance, play, slack, fits together, parts a bit off, ISO 2768, Cpk, Inventor Tolerance Analysis, CETOL"), "", |a| a.open_stack()),
    ("list", say!("Parts list"), say!("Bill of materials, BOM, how many parts"), "", |a| if a.asm().is_some() { a.show_list(true); } else { a.tell(say!("Open an assembly first"), None); }),
    ("history", say!("Versions"), say!("History, earlier state, backup"), "Ctrl H", |a| a.show_versions()),
    ("differ", say!("Put two versions together"), say!("Merge, join the work of two people, combine changes, conflict, git merge, take over changes, bring back one change, revert"), "", |a| if a.differs().is_none() { a.open_differ() }),
    ("undo", say!("Undo"), say!("Back, step back"), "Ctrl Z", |a| a.undo()),
    ("redo", say!("Redo"), say!("Forward again"), "Ctrl Y", |a| a.redo()),
    ("fit", say!("Fit to window"), say!("Zoom to fit, zoom all, see everything"), "F6", |a| a.see_all()),
    ("straight", say!("Look at it"), say!("Normal to, straight, view from above"), "N", |a| a.look_at_it()),
    ("material", say!("Appearance"), say!("Colour or surface of a face or a body (color, paint, finish)"), "", |a| a.open_wear()),
    ("material", say!("Material"), say!("Density, strength, aluminium, steel, plastic, wood, your own"), "A", |a| { a.pick_at(None, false); a.open_stock(vec![]); }),
    ("eyeoff", say!("Switch a step off"), say!("Suppress, unsuppress, switch on"), "", |a| match a.work().and_then(|w| w.step_picked()) { Some(id) => a.switch_step(id), None => a.tell(say!("Pick a step first, then switch it off or on"), None) }),
    ("params", say!("New parameter"), say!("User parameters, change parameters, variables, equations"), "", |a| { a.left = true; a.sized(); a.new_param(None); }),
    ("table", say!("Table of variants"), say!("Variants, sizes, configurations, design table, family of parts, size table, suppress in some sizes, Excel, spreadsheet"), "", |a| if a.asm().is_some() { a.setup_add(None); } else { a.show_table(true); }),
    ("insert", say!("Sizes from a spreadsheet"), say!("Excel, CSV, LibreOffice, Google Sheets, import a table, paste a table, export the table"), "", |a| { a.show_table(true); a.spread_menu(app_ui::el::key("size-sheet")); }),
    ("part", say!("Mass"), say!("Weight, volume, size, centre of mass"), "", |a| { a.right = true; a.sized(); a.pick_at(None, false); }),
    ("steps", say!("Steps"), say!("Timeline, feature tree, history, rollback"), "", |a| { a.left = true; a.script = false; a.sized(); }),
    ("script", say!("Script"), say!("Code, text, program, command line, console, PartScript, macro"), "", |a| a.show_script(true)),
    ("folder", say!("Save as"), say!("Save it elsewhere, save a copy"), "Ctrl Shift S", |a| a.save_as()),
];

fn answers(a: &App, raw: &str) -> Vec<Hit> {
    let raw = raw.trim();
    let mut out: Vec<Hit> = vec![];
    let mut add = |s: f64, icon: &'static str, name: Said, hint: Said, key: &str, go: Act| if s > 0.0 { out.push(Hit { s, icon, name, hint, key: key.into(), go }) };
    let of = |s: &str| match a.work() { Some(w) => w.vals.of(s), None => app_doc::sums::evaluate(s, &|_| None) };
    let words: Vec<&str> = raw.split_whitespace().collect();
    let copy = |s: String| { let t = s.clone(); act(move |a| { a.clip = Some(t.clone()); a.tell(&say!("{t} is copied"), None); }) };
    // units and sums
    const UNIT: [(&str, f64); 7] = [("mm", 1.0), ("cm", 10.0), ("m", 1000.0), ("in", 25.4), ("inch", 25.4), ("inches", 25.4), ("ft", 304.8)];
    if let [first @ .., link, u] = &words[..] && !first.is_empty() && matches!(*link, "in" | "to" | "as") && let Some((_, k)) = UNIT.iter().find(|x| x.0 == *u) && let Ok(v) = of(&first.join(" ")) {
        let s = format!("{} {u}", fmt(v / k, 4));
        add(60.0, "ask", Said::name(s.clone()), Said::name(raw.to_string()), "Copy", copy(s));
    } else if raw.contains(|c: char| c.is_ascii_digit()) && (raw.contains(['+', '-', '*', '/', '^', '×', '÷', '(']) || raw.ends_with(|c: char| c.is_alphabetic()) && raw.starts_with(|c: char| c.is_ascii_digit())) && let Ok(v) = of(raw) {
        let s = fmt(v, 4);
        add(58.0, "ask", Said::name(format!("= {s}")), Said::name(raw.to_string()), "Copy", copy(s));
    }
    // m4: the sizes of a screw
    if let Some(p) = app_doc::tables::pipe_said(raw).or_else(|| words.windows(2).find_map(|w| app_doc::tables::pipe_said(&w.join(" ")))).or_else(|| words.iter().find_map(|w| app_doc::tables::pipe_said(w))) {
        let name = p.name;
        add(50.0, "hole", say!("{name} pipe thread"), say!("Outside ⌀{}, bore ⌀{}, {} turns on an inch", fmt(p.d, 2), fmt(p.bore(0.0), 2), fmt(app_doc::tables::INCH / p.pitch, 1)), "Place it", act(move |a| { a.last.hole.screw = name.into(); a.last.hole.fit = app_doc::steps::Fit::Pipe; a.start("hole"); }));
    }
    if let Some(s) = words.iter().find_map(|w| app_doc::tables::screw_said(w)) {
        use app_doc::steps::Fit;
        let name = s.name;
        let says = |l: &[&str]| words.iter().any(|w| l.contains(w));
        let (fit, title) = if let (true, Some((w, _))) = (says(&["insert", "inserts", "heatset", "melt"]), s.insert) { (Fit::Insert, say!("{name} insert: ⌀{}", fmt(w, 2))) }
            else if says(&["thread", "threaded", "tap", "tapped"]) { (Fit::Thread, say!("{name} thread: drill ⌀{}", fmt(s.tap, 2))) }
            else { (Fit::Clear, say!("{name} hole: ⌀{}", fmt(s.clear, 2))) };
        add(50.0, "hole", title, say!("Head pocket ⌀{} × {}, cone ⌀{}, thread drill ⌀{}, key {}, washer ⌀{}, nut {} × {}", fmt(s.sunk.0, 1), fmt(s.sunk.1, 1), fmt(s.cone, 2), fmt(s.tap, 2), fmt(s.key, 1), fmt(s.washer.0, 1), fmt(s.nut.0, 1), fmt(s.nut.1, 1)), "Place it", act(move |a| { a.last.hole.screw = name.to_string(); a.last.hole.fit = fit.clone(); a.start("hole"); }));
    }
    if let [first, rest @ ..] = &words[..] && !rest.is_empty() {
        let v = of(rest.join(" ").trim_start_matches('='));
        // round 3
        if let (Some(id), Ok(v)) = (match plain_letters(first).as_str() { "round" | "fillet" => Some("round"), "chamfer" | "bevel" => Some("chamfer"), _ => None }, &v) && *v > 0.0 {
            let v = *v;
            add(62.0, tool(id).icon, say!("{} with {} mm", tool(id).name, fmt(v, 3)), say!("Then click the edges"), "Enter", act(move |a| { if id == "round" { a.last.r = v; } else { a.last.bevel = v; } a.start(id); }));
        }
        // reach 180
        if let (Some(w), Ok(v)) = (a.work(), &v) && let Some(p) = w.part.params.iter().find(|p| plain_letters(&p.id).starts_with(&plain_letters(first))) {
            let (id, text) = (p.id.clone(), rest.join(" ").trim_start_matches('=').trim().to_string());
            add(64.0, "params", say!("Set {id} to {}", fmt(*v, 3)), say!("Now {}", w.vals.of(&id).map_or(String::new(), |v| fmt(v, 3))), "Enter", act(move |a| { let (id, t) = (id.clone(), text.clone()); if let Err(e) = a.edit(|p| p.set_text(&At::Param(id), &t).map_err(Said::from)) { a.tell(&e, None); } }));
        }
    }
    // two tools have the same name in a sketch and in the part: the one that works right here is meant
    let here = a.work().is_some_and(|w| w.sketch.is_some());
    let parts = a.has_parts() || a.here.is_some();
    let twin = parts && TOOLS.iter().any(|t| score(raw, &t.name) >= 5.0 && a.lacks(t.id).is_none());
    for t in TOOLS.iter().filter(|_| parts).filter(|t| !here || crate::sketch::DRAW.iter().all(|d| d.name != t.name)).filter(|t| a.shaping().is_none() || crate::form::tools::FORM.iter().all(|d| d.name != t.name)) {
        let id = t.id;
        let other = [&t.also].into_iter().chain(OTHER.iter().filter(|o| o.1 == id).map(|o| &o.0)).find(|l| score(raw, l) > 0.0);
        // what cannot be used now comes behind a tool that can and is called the same, or Enter would open a dead end
        add(of_tool(raw, t) * if a.lacks(id).is_some() && twin { 0.4 } else { 1.0 }, t.icon, t.name.clone(), match other { Some(l) if score(raw, &t.name) == 0.0 => say!("Known elsewhere as {}", known(raw, l)), _ => match a.lacks(id) { Some(w) => w.sentence().then(t.say.clone(), " "), None => t.say.clone() } }, &t.key(), act(move |a| a.start(id)));
    }
    for t in crate::sketch::DRAW.iter().filter(|_| parts).filter(|t| here || TOOLS.iter().all(|q| q.name != t.name)) {
        let (n, al) = (score(raw, &t.name), score_of(raw, &t.also));
        let s = (n * if here { 3.0 } else { 2.0 }).max(al * if here { 1.1 } else { 0.9 }).max(score(raw, &t.say) * 0.5);
        let id = t.id;
        let say = if n == 0.0 && al > 0.0 { say!("Known elsewhere as {}", known(raw, &t.also)) } else { t.say.clone() };
        let say = match a.session().and_then(|q| crate::sketch::waits(id, q)) { Some(w) => w.sentence().then(say, " "), None => say };
        add(s, t.icon, t.name.clone(), if here { say } else { say!("In a sketch. {say}") }, &if here { t.key() } else { String::new() }, act(move |a| a.draw_with(id)));
    }
    // the tools of a form, while one is shaped
    if let Some(s) = a.shaping() {
        for t in crate::form::tools::FORM {
            let id = t.id;
            let say = match crate::form::tools::waits(id, s) { Some(w) => Said::join([Said::known(w), t.say.clone()], ". "), None => t.say.clone() };
            add(of_tool(raw, t) * 1.2, t.icon, t.name.clone(), say, &t.key(), act(move |a| a.form_do(id)));
        }
    }
    if let Some(w) = a.work() {
        for s in &w.part.steps { let id = s.id; add(score(raw, &s.name) * 2.4, s.icon(), Said::from(s.name.clone()), say!("Step in {}", w.part.name), "", act(move |a| { a.left = true; a.sized(); a.pick(Sel::Step(id), false); })); }
        for p in &w.part.params { let id = p.id.clone(); add(score(raw, &format!("{} {}", p.id, p.note)) * 2.2, "params", Said::name(format!("{} = {}", p.id, w.vals.of(&p.id).map_or(String::new(), |v| fmt(v, 3)))), if p.note.is_empty() { say!("Parameter") } else { Said::from(p.note.clone()) }, "", act(move |a| { a.left = true; a.sized(); let n = crate::num::param(&id); let k = crate::num::place("param", &n); a.type_into(n, k, None); })); }
        for b in w.bodies() { let n = w.body_name(b); if w.bodies().len() > 1 { add(score(raw, &n) * 2.2, "part", n, say!("Body"), "", act(move |a| a.pick(Sel::Body(b), false))); } }
    }
    // "m5x20" can only be a screw, and "bearing" is found by its own name
    if !parts {} else if let Some(f) = crate::norms::best(raw).filter(|_| crate::norms::meant(raw)) { let ask = raw.to_string(); add(if a.asm().is_some() { 66.0 } else { 40.0 }, crate::norms::sign(f), Said::known(f.name).then(Said::name(raw.trim().to_string()), ", "), say!("Standard part"), "Enter", act(move |a| a.open_norms_with(Some(f), &ask))); }
    else { for f in &app_doc::norms::FAMILIES { let ask = raw.to_string(); add((score(raw, f.name) * 2.0).max(score(raw, f.norm) * 1.5), crate::norms::sign(f), Said::known(f.name), say!("Standard part"), "", act(move |a| a.open_norms_with(Some(f), &ask))); } }
    for w in a.works.iter().filter(|w| !w.spare) { let id = w.id; if Some(id) != a.here { add(score(raw, &w.part.name) * 2.3, "part", Said::from(w.part.name.clone()), if a.tabs.contains(&id) { say!("Open tab") } else { say!("Part of this project") }, "", act(move |a| a.go(Some(id)))); } }
    if a.work().is_some() {
        for (k, i, l) in app_picture::looks::Look::all() {
            // whatever makes or changes the part comes before how it looks in a picture
            let s = (score(raw, &Said::known(l.name)) * 1.2).max(score_of(raw, &Said::known(l.also)) * 0.6);
            add(s, "image", say!("Ready look: {}", Said::known(l.name)), Said::known(app_picture::looks::KINDS[k].name).sentence().then(Said::known(l.say), " "), "", act(move |a| a.pic_look_named(k, i)));
        }
    }
    if let Some(m) = a.maker() {
        let name = say!("New {}", m.what());
        add(score(raw, &name) * 2.2, m.icon(), name, say!("Schematic, PCB, KiCad"), "", act(|a| a.open_guest(None, true)));
        for s in &a.guests.seats { let id = s.id; add(score(raw, &s.guest.name()) * 2.3, m.icon(), Said::from(s.guest.name()), say!("Open tab"), "", act(move |a| a.go_guest(id))); }
        for o in a.shelf.list.iter().filter(|o| o.guest) { let p = o.path.clone(); add(score(raw, &o.name) * 2.0, m.icon(), Said::from(o.name.clone()), say!("A {} of yours", m.what()), "", act(move |a| a.open_guest(Some(&p), false))); }
    }
    if a.renews.from.is_some() {
        let (name, also) = (say!("New versions"), say!("Update, upgrade, look for a new version, what is new, release notes, go back to the version before"));
        add((score(raw, &name) * 2.1).max(score_of(raw, &also) * 0.95), "history", name, a.waits().map_or(say!("Look for one, or go back"), |v| say!("{v} is ready")), "", act(|a| a.show_new()));
    }
    if a.counts.of.is_some() {
        let (name, also) = (say!("Usage numbers"), say!("Privacy, data, telemetry, statistics, analytics, tracking, what is sent, opt in, opt out"));
        add((score(raw, &name) * 2.1).max(score_of(raw, &also) * 0.9), "shield", name, say!("What is sent, and only if you switch it on"), "", act(|a| a.sheet = Some(Sheet::Settings("counts"))));
    }
    if a.guests.maker.is_some() {
        let (name, also) = (say!("Parts and boards"), say!("CAD, ECAD, 3D parts, circuit boards, PCB, show, hide, switch on, add, only"));
        add((score(raw, &name) * 2.1).max(score_of(raw, &also) * 0.9), "case", name, say!("Show 3D parts, circuit boards or both"), "", act(|a| a.sheet = Some(Sheet::Settings("uses"))));
    }
    for p in a.guides_here() {
        let s = (score(raw, p.title()) * 1.2).max(score_of(raw, &p.heads()) * 0.6);
        add(s, "book", say!("Guide: {}", p.title()), say!("Step by step"), "", act(move |a| a.open_guide(p.id)));
    }
    for (ic, name, also, k, f) in COMMANDS.iter().filter(|c| parts || ALWAYS.contains(&c.1.english())) {
        let s = (score(raw, &name) * 2.1).max(score(raw, also) * 0.9).max(score(raw, all_of([name, also])) * 0.8);
        let f = *f;
        let hint = if score(raw, name) == 0.0 && score_of(raw, also) > 0.0 { say!("Known elsewhere as {}", known(raw, also)) } else { few(also) };
        add(s, ic, name.clone(), hint, k, act(f));
    }
    out.sort_by(|a, b| b.s.total_cmp(&a.s));
    out.truncate(9);
    out
}

/// What stands there before anything is typed: first the tools used last, then examples that work.
fn begin(a: &App, near: bool) -> Vec<(Option<Said>, Vec<Hit>)> {
    if !a.has_parts() && a.here.is_none() { return vec![(None, [say!("new circuit board"), say!("open a file"), say!("guides"), say!("settings")].iter().filter_map(|w| answers(a, &shown(w)).into_iter().next()).collect())]; }
    let hit = |icon: &'static str, name: Said, hint: Said, key: &str, go: Act| Hit { s: 1.0, icon, name: name, hint, key: key.into(), go };
    let write = |s: Said| act(move |a| { if let Some(f) = &mut a.find { f.text = shown(&s); f.at = 0; } a.refill = true; a.focus = Some(key("finder")); });
    let used = a.used.iter().map(|id| { let t = tool(id); let id = t.id; hit(t.icon, t.name.clone(), t.say.clone(), &t.key(), act(move |a| a.start(id))) }).collect();
    let mut l = vec![(Some(say!("Used lately")), used)];
    if near { return l; }
    let mut tries = vec![hit("round", say!("fillet 3"), say!("Rounds the edges you click with 3 mm"), "", write(say!("fillet 3")))];
    if let Some(w) = a.work() && let Some(p) = w.part.params.first() { let v = w.vals.of(&p.id).unwrap_or(10.0); let s = format!("{} {}", p.id, fmt((v * 1.2).round(), 0)); tries.push(hit("params", Said::from(&s.clone()), say!("Changes a parameter"), "", write(Said::from(s)))); }
    tries.push(hit("hole", say!("m4 hole"), say!("Drill sizes, and places it"), "", write(say!("m4 hole"))));
    tries.push(hit("ask", say!("5/8 in to mm"), say!("Sums and units"), "", write(say!("5/8 in to mm"))));
    tries.push(hit("search", say!("pocket"), say!("Words from other CAD programs work too"), "", write("pocket".into())));
    l.push((Some(say!("Try typing")), tries));
    l
}

fn lists(a: &App) -> Vec<(Option<Said>, Vec<Hit>)> {
    let Some(f) = &a.find else { return vec![] };
    if f.text.trim().is_empty() { begin(a, f.near.is_some()) } else { vec![(None, answers(a, &f.text))] }
}

pub fn panel(v: &mut V<'_>) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let Some(f) = &a.find else { return vec![] };
    let close = || act(|a| { a.find = None; a.dirty = true; });
    let c = close();
    let mut cover = row().cover().solid().raw(move |r, _| matches!(r, Raw::Down(_)).then(|| c.clone()));
    if f.near.is_none() { cover = cover.round(if a.framed { crate::view::CORNER } else { 0.0 }).fill(rgba(14, 18, 22, 0.16)); }
    let input = field(Field { text: f.text.clone(), hint: if f.near.is_some() { say!("Tool, number or sum") } else { say!("Find or do anything") }, ty: size(if f.near.is_some() { 15.0 } else { 17.0 }), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: Some(Rc::new(|s| act(move |a| { if let Some(f) = &mut a.find { f.text.clone_from(&s); f.at = 0; } a.dirty = true; }))), enter: Some(Rc::new(|_| act(|a| a.find_go(None)))), leave: None, cancel: Some(close()) }).id("finder").grow(1.0).h(40.0);
    let head = row().h(if f.near.is_some() { 44.0 } else { 50.0 }).pads(0.0, 14.0, 0.0, 16.0).gap(11.0).kid(icon("search", 19.0).ink(t.ink3)).kid(input).kid(keys(t, "Esc"));
    let mut list = col().id("answers").scroll().max_h(430.0).pad(6.0, 6.0).line_top(t.line2);
    let all = lists(a);
    let mut i = 0;
    for (name, hits) in all {
        if hits.is_empty() { continue; }
        if let Some(n) = name { list = list.kid(row().h(28.0).pads(4.0, 0.0, 0.0, 11.0).kid(line(n, small(), t.ink3))); }
        for h in hits {
            let (k, on) = (i, i == f.at);
            let e = row().id(("answer", i)).min_h(40.0).pad(11.0, 5.0).gap(11.0).round(8.0).cursor(Cursor::Hand).no_focus().click(act(move |a| a.find_go(Some(k)))).enter(act(move |a| if let Some(f) = &mut a.find && f.at != k { f.at = k; a.dirty = true; }))
                .kid(icon(h.icon, 21.0).ink(if on { t.blue_ink } else { t.ink2 })).kid(line(h.name, mid(), t.ink).shrink(0.0).max_w(300.0)).kid(line(h.hint, size(14.0), t.ink3).grow(1.0)).maybe((!h.key.is_empty()).then(|| keys(t, &h.key)));
            list = list.kid(if on { e.fill(t.blue_soft) } else { e });
            i += 1;
        }
    }
    if i == 0 { list = list.kid(para(say!("Nothing called that. Try a tool, a step, a sum like 25.4*3, or a size like “m4 hole”."), body(), t.ink2).pad(14.0, 16.0)); }
    let mut e = col().round(13.0).floats(t).solid().clip();
    match f.near {
        None => {
            e = e.kid(head).kid(list);
            let w = 640f32.min(a.size.x - 24.0);
            vec![cover, e.abs(Some(((a.size.x - w) / 2.0).round()), Some(54.0), None, None).w(w)]
        }
        Some(p) => {
            // the tools of every day in one row, right beside the hand
            let b = |id: &'static str| { let q = tool(id); ib_of(t, q.icon, 40.0, 22.0, false, act(move |a| a.start(id))).id(("quick", id)).even().tip(&q.name, q.key(), "") };
            e = e.kid(row().pads(6.0, 6.0, 4.0, 6.0).gap(1.0).kids(["sketch", "extrude", "hole", "round", "pull", "pattern", "measure", "section"].map(b))).kid(head.line_top(t.line2)).kid(list);
            let w = 430f32.min(a.size.x - 24.0);
            let x = (p.x - 60.0).clamp(12.0, a.size.x - w - 12.0);
            let y = (p.y + 10.0).clamp(12.0, (a.size.y - 380.0).max(12.0));
            vec![cover, e.abs(Some(x.round()), Some(y.round()), None, None).w(w)]
        }
    }
}

impl App {
    pub fn open_find(&mut self) { (self.menu, self.ring, self.sheet) = (None, None, None); self.find = Some(Find { text: String::new(), at: 0, near: None }); self.focus = Some(key("finder")); self.dirty = true; }
    /// Key S: the same field, small and where the hand is.
    pub fn open_quick(&mut self) { let p = self.at.unwrap_or(self.stage().mid()); self.open_find(); if let Some(f) = &mut self.find { f.near = Some(p); } }
    pub fn find_go(&mut self, i: Option<usize>) {
        let Some(at) = self.find.as_ref().map(|f| f.at) else { return };
        let hit = lists(self).into_iter().flat_map(|l| l.1).nth(i.unwrap_or(at));
        let Some(h) = hit else { self.focus = Some(key("finder")); return };
        self.dirty = true;
        (h.go.0)(self);
        // an example only writes itself into the field
        if !std::mem::take(&mut self.refill) { self.find = None; }
    }
    pub fn find_key(&mut self, k: &str) -> bool {
        let n = lists(self).iter().map(|l| l.1.len()).sum::<usize>();
        let Some(f) = &mut self.find else { return false };
        match k {
            "Down" | "Up" if n > 0 => { f.at = (f.at + if k == "Down" { 1 } else { n - 1 }) % n; self.reveal = Some(key(("answer", f.at))); self.dirty = true; true }
            "Ctrl K" => { self.find = None; true }
            "Esc" => self.escape(),
            _ => false,
        }
    }
    pub fn note_used(&mut self, id: &'static str) { if let Some(t) = TOOLS.iter().find(|t| t.id == id) { ecad_count::tool(t.name.english()); } self.used.retain(|u| *u != id); self.used.insert(0, id); self.used.truncate(3); }
    pub fn show_versions(&mut self) { if self.here.is_none() { self.tell(say!("Open a part first"), None); } else if self.versions().is_empty() { self.tell(say!("No versions yet. The first one is kept with the next change."), None); } else { self.versions_menu(key("doc")); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_are_found_where_they_begin() {
        assert!(score("fillet", "Fillet") > score("fillet", "A fillet of edges or whole faces"));
        assert!(score("po", "Pocket") > 0.0 && score("ck", "Pocket") == 0.0 && score("cket", "Pocket") > 0.0);
        assert_eq!(score("round hole", "Fillet"), 0.0);
        assert!(score("Fläche", "flache") > 0.0);
    }
    #[test]
    fn the_first_answer_is_the_one_that_was_meant() {
        let mut a = App::new(crate::set::Settings::default(), crate::set::Homes { config: std::env::temp_dir(), data: std::env::temp_dir() });
        let p = app_doc::file::Project::read(include_str!("../../app-doc/assets/upper-link.cad")).unwrap();
        a.take_project(p, None);
        let first = |a: &App, s: &str| answers(a, s).first().map(|h| h.name.clone()).unwrap_or_default();
        for (ask, is) in [("fillet", "Fillet"), ("round", "Fillet"), ("fillet 3", "Fillet with 3 mm"), ("round 3", "Fillet with 3 mm"), ("bevel 1.5", "Chamfer with 1.5 mm"), ("5/8 in to mm", "15.875 mm"), ("25.4*3", "= 76.2"), ("m4 hole", "M4 hole: ⌀4.5"), ("pocket", "Pockets"), ("boss", "Extrude"), ("dark", "Dark look"), ("hollow", "Shell"), ("ring", "Torus"), ("ball", "Sphere"), ("sew", "Stitch"), ("unfold", "Flat pattern"), ("base picture", "Canvas"), ("dimension", "Dimension"), ("weight", "Mass"), ("export", "Export"), ("press pull", "Press pull"), ("reach 180", "Set reach to 180")] { assert_eq!(first(&a, ask), is, "{ask}"); }
        assert!(answers(&a, "qqxz").is_empty());
    }
}
