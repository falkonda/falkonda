//! A CAD program: one window, one part made of steps, everything on this computer.
mod about;
pub mod app;
mod asm;
mod base;
mod stood;
mod mesh;
mod flexing;
mod nets;
mod cases;
mod moulds;
mod check;
mod clips;
mod coils;
mod company;
mod curve;
mod cutting;
mod desktop;
mod differ;
mod dialog;
mod export;
mod fasten;
mod remark;
mod fault;
pub mod fingers;
pub mod fly;
pub mod files;
mod find;
mod foreign;
mod form;
mod forming;
pub mod front;
mod blank;
mod frames;
mod gcode;
mod going;
pub mod guest;
mod guide;
mod helpers;
mod inertia;
mod joins;
mod keys;
mod kit;
pub mod cloth;
pub mod make;
pub mod manual;
mod measure;
mod metal;
mod plastic;
mod num;
mod pace;
mod paper;
mod picture;
mod rec;
mod reel;
mod bars;
mod wood;
mod norms;
mod robots;
mod rounds;
mod stock;
mod air;
mod trial;
mod uses;
mod plate;
mod play;
mod bench;
mod mill;
mod nest;
mod print;
mod spools;
mod reach;
mod script;
mod send;
pub mod set;
pub mod renew;
pub mod lens;
pub mod shot;
mod show3d;
mod show_page;
mod sight;
mod sleeper; mod smooth;
mod letter;
mod lighter;
#[cfg(target_os = "macos")]
mod mac;
mod sketch;
mod table;
mod counts;
mod tells;
pub mod theme;
mod told;
mod tools;
mod sizes;
mod variants;
mod view;
#[cfg(test)]
mod walk;
#[cfg(test)]
mod walk_bring;
#[cfg(test)]
mod walk_tools;
#[cfg(test)]
mod walk_case;
#[cfg(test)]
mod walk_clips;
#[cfg(test)]
mod walk_picture;
#[cfg(test)]
mod walk_project;
#[cfg(test)]
mod walk_paper;
#[cfg(test)]
mod walk_hand;
#[cfg(test)]
mod walk_page;
#[cfg(test)]
mod walk_variants;
#[cfg(test)]
mod walk_setups;
#[cfg(all(test, unix))]
mod walk_foreign;
#[cfg(test)]
mod walk_form;
#[cfg(test)]
mod walk_going;
#[cfg(test)]
mod walk_guest;
#[cfg(test)]
mod walk_hands;
#[cfg(test)]
mod walk_pages;
#[cfg(test)]
mod walk_script;
#[cfg(test)]
mod walk_cards;
#[cfg(test)]
mod walk_edges;
#[cfg(test)]
mod walk_curves;
#[cfg(test)]
mod walk_bends;
#[cfg(test)]
mod walk_offsets;
#[cfg(test)]
mod walk_lettering;
#[cfg(test)]
mod walk_corners;
#[cfg(test)]
mod walk_cloth;
#[cfg(test)]
mod walk_make;
#[cfg(test)]
mod walk_mould;
#[cfg(test)]
mod walk_many;
#[cfg(test)]
mod walk_moving;
#[cfg(test)]
mod walk_space;
#[cfg(test)]
mod walk_walls;
#[cfg(test)]
mod walk_rounds;
#[cfg(test)]
mod walk_faces;
#[cfg(test)]
mod walk_flex;
#[cfg(test)]
mod walk_nets;
#[cfg(test)]
mod walk_smooth;
#[cfg(test)]
mod walk_surfaces;
#[cfg(test)]
mod walk_thread;
#[cfg(test)]
mod walk_renew;
#[cfg(test)]
mod walk_text;
#[cfg(test)]
mod walk_counts;
#[cfg(test)]
mod walk_tells;
#[cfg(test)]
mod walk_uses;
#[cfg(test)]
mod walk_wild;
#[cfg(test)]
mod walk_reach;
#[cfg(test)]
mod walk_heavy;
#[cfg(test)]
mod walk_air;
#[cfg(test)]
mod walk_large;
#[cfg(test)]
mod walk_trial;
#[cfg(test)]
mod walk_asm;
#[cfg(test)]
mod walk_place;
#[cfg(test)]
mod walk_copies;
#[cfg(test)]
mod walk_linking;
#[cfg(test)]
mod walk_stock;
#[cfg(test)]
mod walk_norms;
#[cfg(test)]
mod walk_gears;
#[cfg(test)]
mod walk_frames;
#[cfg(test)]
mod walk_wood;
#[cfg(test)]
mod walk_metal;
#[cfg(test)]
mod walk_forming;
#[cfg(test)]
mod walk_plastic;
#[cfg(test)]
mod walk_fasten;
#[cfg(test)]
mod walk_machines;
#[cfg(test)]
mod walk_helpers;
#[cfg(test)]
mod walk_differ;
#[cfg(test)]
mod walk_nest;
#[cfg(test)]
mod walk_print;
#[cfg(test)]
mod walk_mill;
#[cfg(test)]
mod walk_run;
#[cfg(test)]
mod walk_robots;
#[cfg(test)]
mod walk_cables;
#[cfg(test)]
mod walk_howto;
#[cfg(test)]
mod walk_stack;
mod wear;
mod window;
mod within;
mod words;
mod work;
mod worker;

/// Who the program is where people see it. The command, the crates and the files keep `cad-app`. Everything that shows
/// the name takes it from here. A program that has this one in it has a name of its own.
#[derive(Clone, Copy, Debug)]
pub struct Who {
    pub name: &'static str, pub version: &'static str,
    /// What the desktop knows the window by, to find its icon and its entry in the menu.
    pub id: &'static str,
}
pub const CAD: Who = Who { name: "Falkonda CAD", version: env!("CARGO_PKG_VERSION"), id: "cad-app" };
static WHO: std::sync::OnceLock<Who> = std::sync::OnceLock::new();
pub fn who() -> Who { WHO.get().copied().unwrap_or(CAD) }

use ecad_say::{Said, say};
use app_draw::Power;
use front::Front;
use std::path::PathBuf;

const HELP: &str = ecad_say::code("Opens a project (.cad), a STEP file, a part or assembly of Fusion 360 (.f3d, .f3z), SolidWorks (.sldprt, .sldasm) or FreeCAD (.FCStd),
or a file of IGES (.igs), AutoCAD (.dwg), Rhino (.3dm), Parasolid (.x_t) or ACIS (.sat):
  cad-app [file]

Pictures and videos from a PartScript, without a window (film --help says more):
  cad-app film part.kern

A product with a circuit board in it, its program and its motors, without a window (run --help says more):
  cad-app run product.cad press SW1 wait 3

A robot for a simulator (URDF, SDF, MJCF), and back into an assembly (robot --help says more):
  cad-app robot arm.cad arm.urdf

Assembly instructions, step by step, without a window (howto --help says more):
  cad-app howto product.cad --pdf product.pdf
Whether an assembly still fits when every part is a bit off, without a window (stack --help says more):
  cad-app stack product.cad


What differs between two versions, and two people's changes put together (--help after each says more):
  cad-app diff old.cad new.cad        cad-app merge before.cad mine.cad theirs.cad

One file that shows it in any browser, for somebody without this program (page --help says more):
  cad-app page product.cad --html product.html

Without a window, for checking:
  --do \"commands\"    click x y, click words, key Ctrl K, type text, drag x y dx dy, shot name.png, words, time
  --shot name.png    one picture of what is open
  --make             whether it can be printed, milled, bent from a sheet and moulded, with the reasons
  --test             whether the part holds and how warm it gets, for the holds, loads and heat saved in the file
  --lighter new.cad  takes away what carries little until it holds just as much as wanted, tells what it found, saves the lightest
  --print            how long it prints, on which side, what will go wrong; with --printer mk4s --filament petg
  --nest folder      lays all flat parts onto sheets, and writes a DXF for each sheet into the folder
  --mould folder     makes the halves of a mould, says how they open, and writes each piece as STEP and STL
  --flatten folder   lays the shape flat as a sewing pattern, says how far it stretches, and writes PDF, DXF and SVG into the folder
  --gcode part.gcode the steps for the printer as a file, or part.3mf as it lies on the plate
  --cuts             the bars of a frame and the boards of furniture: how many, how large, with their holes, and what to buy
  --cut-list all.csv the same as a table for a spreadsheet; all.dxf writes a drawing for each kind of board
  --mill             how it is milled, how long that takes, what will go wrong; with --machine router --stuff alu
                     and --gcode part.nc for the G-code with its setup sheet. Try it with care: no real machine has run it yet
  --size 1600x940    --scale 1.5    --dark    --thrifty (the card that uses less power)    --sample

With a window:
  --times            says when each step of the start is done");

/// When the program began, if it was asked to say how long its start takes.
static BEGAN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
pub fn done(what: &str) { if let Some(t) = BEGAN.get() { eprintln!("{:6.0} ms  {what}", t.elapsed().as_secs_f64() * 1e3); } }

/// The whole program, from the words after its command to its end. `maker` makes tabs that another program draws.
pub fn main(me: Who, maker: Option<Box<dyn guest::Maker>>) {
    let Err(e) = run(me, maker, std::env::args().skip(1).collect()) else { return };
    eprintln!("{}", e.english());
    // started from a menu nobody sees that line
    if std::env::args().nth(1).is_none_or(|a| a != "film" && a != "run" && a != "robot" && a != "cable" && a != "sizes" && a != "howto" && a != "page" && a != "stack" && a != "diff" && a != "merge") && std::env::args().all(|a| a != "--do" && a != "--shot" && a != "--test" && a != "--lighter" && a != "--make" && a != "--flatten" && a != "--print" && a != "--mill" && a != "--cuts" && a != "--cut-list" && a != "--gcode" && a != "--nest" && a != "--mould") { desktop::message(say!("{} could not go on", who().name), e); }
    std::process::exit(1);
}
/// The same with other words after the command, for a program that says itself what went wrong.
pub fn run(me: Who, maker: Option<Box<dyn guest::Maker>>, words: Vec<String>) -> Result<(), Said> {
    let _ = WHO.set(me);
    // an older file may be called just like that
    if words.first().is_some_and(|w| w == "film") && (words.len() > 1 || !std::path::Path::new("film").exists()) { return if app_film::command::command(words.into_iter().skip(1))? { Ok(()) } else { Err(say!("Nothing was made")) }; }
    if words.first().is_some_and(|w| w == "cable") { return Ok(asm::flat::command(&words[1..])?); }
    if words.first().is_some_and(|w| w == "sizes") && words.len() > 1 { return Ok(sizes::command(&words[1..])?); }
    if words.first().is_some_and(|w| w == "run") && words.len() > 1 { return asm::running::command(&words[1..]); }
    if words.first().is_some_and(|w| w == "diff") && words.len() > 1 { return Ok(differ::command::diff(&words[1..])?); }
    if words.first().is_some_and(|w| w == "merge") && words.len() > 1 { return match differ::command::together(&words[1..])? { true => Ok(()), false => std::process::exit(1) }; }
    if words.first().is_some_and(|w| w == "robot") && words.len() > 1 { return robots::command(&words[1..]); }
    if words.first().is_some_and(|w| w == "howto") && words.len() > 1 { return Ok(asm::howto_out::command(&words[1..])?); }
    if words.first().is_some_and(|w| w == "stack") && words.len() > 1 { return Ok(asm::stack_out::command(&words[1..])?); }
    if words.first().is_some_and(|w| w == "page") && words.len() > 1 { return Ok(show_page::command(&words[1..])?); }
    // the order of these doesn't matter to whoever types them
    let mut mill = words.iter().any(|w| w == "--mill" || w == "--machine");
    let mut it = words.into_iter();
    let (mut file, mut script, mut size, mut scale, mut dark, mut power, mut sample) = (None, None::<String>, app_draw::Size { w: 1600, h: 940 }, 1.0, false, None, false);
    while let Some(a) = it.next() {
        let mut want = || it.next().ok_or(say!("{a} wants something after it"));
        match a.as_str() {
            "--help" | "-h" => { println!("{HELP}"); return Ok(()); }
            "--version" => { println!("{} {}", who().name, who().version); return Ok(()); }
            "--do" => { let s = want()?; script = Some(script.map_or(s.clone(), |q| format!("{q};{s}"))); }
            "--shot" => { let s = want()?; script = Some(script.map_or(String::new(), |q| q + ";") + "shot " + &s); }
            "--make" => { script = Some(script.map_or(String::new(), |q| q + ";") + "makes"); }
            "--test" => { script = Some(script.map_or(String::new(), |q| q + ";") + "stands"); }
            "--lighter" => { let s = want()?; script = Some(script.map_or(String::new(), |q| q + ";") + &format!("save {s}; lighter; save {s}")); } // the new file first: whatever is changed is saved by itself, and the old one has to stay as it is
            "--nest" => { let s = want()?; script = Some(script.map_or(String::new(), |q| q + ";") + "nest " + &s); }
            "--mould" => { let s = want()?; script = Some(script.map_or(String::new(), |q| q + ";") + "mould " + &s); }
            "--flatten" => { let s = want()?; script = Some(script.map_or(String::new(), |q| q + ";") + "cloth " + &s); }
            "--print" => { script = Some(script.map_or(String::new(), |q| q + ";") + "print; printed"); }
            "--cuts" => { script = Some(script.map_or(String::new(), |q| q + ";") + "cuts"); }
            "--cut-list" => { let s = want()?; script = Some(script.map_or(String::new(), |q| q + ";") + "cuts " + &s); }
            "--mill" => { mill = true; script = Some(script.map_or(String::new(), |q| q + ";") + "mill; milled"); }
            // --gcode is for the machine that is spoken of
            "--gcode" => { let s = format!("{} {}", if mill { "mill" } else { "print" }, want()?); script = Some(script.map_or(String::new(), |q| q + ";") + &s); }
            "--printer" | "--filament" | "--machine" | "--stuff" => { let s = format!("{} {}", &a[2..], want()?); script = Some(script.map_or(String::new(), |q| q + ";") + &s); }
            "--size" => size = shot::size_of(&want()?).ok_or("--size wants 1600x940")?,
            "--scale" => scale = want()?.parse().map_err(|_| "--scale wants a number")?,
            "--times" => { let _ = BEGAN.set(std::time::Instant::now()); }
            "--dark" => dark = true, "--thrifty" => power = Some(Power::Thrifty), "--sample" => sample = true,
            _ if a.starts_with("--") => return Err(Said::from(format!("{a} is not known. {HELP}"))),
            // the same file is the same project, however it was named in a terminal
            _ => file = Some(std::path::absolute(&a).unwrap_or_else(|_| PathBuf::from(a))),
        }
    }
    let homes = set::Homes::find();
    fault::watch(homes.data.join("reports"));
    let set = set::Settings::find(&homes);
    // the first start asks a few things, but not somebody who opens a file
    let first = script.is_none() && !sample && file.is_none() && set::Settings::none(&homes);
    // whoever asks for the fast card always gets it, also if it has to be woken
    if power == Some(Power::Thrifty) || set.card != set::Card::Fast { sleeper::let_sleep(); }
    let power = power.unwrap_or(set.card.power());
    let ready: Box<window::Ready> = Box::new(move |mut f, stands| { let real = stands.is_some(); if let Some(mut m) = maker { if let Some((w, i)) = stands { m.window(w, i); } f.app.guests.maker = Some(m); } let first = real && (f.app.uses_told(first) || f.app.asks.is_some()); f.app.look_at_shelf(); if !first { f.app.guests_lost(); } if first { f.app.begin(); } if sample { f.app.open_sample(); } if let Some(p) = &file { f.app.open_path(p.clone()); } if real { f.app.renews(); } if fault::ended() { f.app.tell(say!("The program had to end by itself last time. Your work was saved before."), fault::latest().map(|p| (say!("Report it"), kit::act(move |a| a.open_tells(Some(&p)))))); } f });
    if let Some(s) = script {
        let mut f = Front::new(set, homes, Box::new(shot::Pocket::default()))?;
        if dark { f.app.set.shade = set::Shade::Dark; f.app.shade(); }
        return shot::play(ready(f, None), size, scale, power, &s).map_err(Said::from);
    }
    // counts nothing unless the person switched it on
    let counts = ecad_count::begin(homes.data.join("counts"), ecad_count::About { version: who().version.into(), system: tells::system() });
    let ready: Box<window::Ready> = Box::new(move |f, stands| { let mut f = ready(f, stands); f.app.counts.of = counts; f });
    window::open(set, homes, power, ready)
}
