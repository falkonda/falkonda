//! What a person reads about coils: an answer to their words, and a table of what was found.

use crate::offers::{hertz, micro};
use crate::{Coil, Form, Offer, Place, Stack, Transformer, Work, Wound, ask, offers, transformers};

/// What was asked for.
#[derive(Clone, Debug)]
pub enum Found {
    Coils(Vec<Offer>),
    Transformers(Vec<Transformer>),
}

/// Finds what was asked for. `None` if the words are about something else. Without a board the words say how many layers there are.
pub fn answer(words: &str, place: &Place) -> Option<Result<Found, String>> {
    if let Some(task) = ask::transformer(words) {
        return Some(task.and_then(|t| transformers(t, place)).map(Found::Transformers));
    }
    Some(ask::read(words)?.and_then(|a| offers(&a, place)).map(Found::Coils))
}

/// A place without a board, with as many layers as the words say, else what such a coil mostly has.
pub fn no_board(words: &str) -> Place {
    let layers = ask::layers(words).unwrap_or(if ask::transformer(words).is_some() { 6 } else { 2 });
    Place { stack: Stack::usual(layers.clamp(1, 32)), ..Place::default() }
}

pub type Table = Vec<(&'static str, Vec<String>)>;

impl Found {
    pub fn len(&self) -> usize {
        match self {
            Found::Coils(all) => all.len(),
            Found::Transformers(all) => all.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn wound(&self, i: usize) -> Option<Wound<'_>> {
        match self {
            Found::Coils(all) => all.get(i).map(|o| Wound::Coil(&o.coil)),
            Found::Transformers(all) => all.get(i).map(Wound::Transformer),
        }
    }

    /// What it is, and what it is best at.
    pub fn title(&self, i: usize) -> (String, String) {
        let (kind, best) = match self {
            Found::Coils(all) => (all[i].kind.clone(), &all[i].best),
            Found::Transformers(all) => (all[i].core.name(), &all[i].best),
        };
        let best = match (&best[..], i) {
            ([], 0) => "best all round".to_owned(),
            ([], _) => "another way".to_owned(),
            (best, _) => best.join(", "),
        };
        (kind, best)
    }

    /// A row for each thing to know, with a cell for each that was found.
    pub fn table(&self) -> Table {
        match self {
            Found::Coils(all) => rows(all, coil_row),
            Found::Transformers(all) => rows(all, transformer_row),
        }
    }

    /// What one has to know before building it.
    pub fn notes(&self, i: usize) -> Vec<String> {
        match self {
            Found::Coils(all) => all[i].notes.clone(),
            Found::Transformers(all) => all[i].notes(),
        }
    }
}

/// Rows that are empty for all are left out.
fn rows<T>(all: &[T], row: impl Fn(&T) -> Vec<(&'static str, String)>) -> Table {
    let each: Vec<Vec<(&'static str, String)>> = all.iter().map(row).collect();
    let Some(first) = each.first() else { return Vec::new() };
    (0..first.len()).map(|i| (first[i].0, each.iter().map(|e| e[i].1.clone()).collect::<Vec<_>>())).filter(|r| r.1.iter().any(|c| !c.is_empty())).collect()
}

fn size([a, b]: [f64; 2]) -> String {
    let short = |v: f64| format!("{v:.1}").trim_end_matches(".0").to_owned();
    format!("{} × {} mm", short(a), short(b))
}

pub fn ohms(v: f64) -> String {
    match v {
        v if v < 0.0995 => format!("{:.1} mΩ", v * 1e3),
        v if v < 0.9995 => format!("{:.0} mΩ", v * 1e3),
        v => format!("{v:.2} Ω"),
    }
}

fn watts(v: f64) -> String {
    if v < 0.9995 { format!("{:.0} mW", v * 1e3) } else { format!("{v:.2} W") }
}

fn farads(v: f64) -> String {
    match v {
        v if v < 1e-9 => format!("{:.1} pF", v * 1e12),
        v if v < 1e-6 => format!("{:.1} nF", v * 1e9),
        v => format!("{:.2} µF", v * 1e6),
    }
}

/// How the turns lie, such as `2 x 15, 0.36 mm wide`.
fn turns(c: &Coil) -> String {
    let (after, beside) = (c.layers.len(), c.layers.first().map_or(1, Vec::len));
    let count = if after == 1 { c.turns.to_string() } else { format!("{after} × {}", c.turns) };
    if beside > 1 { format!("{count}, {beside} side by side") } else { count }
}

fn coil_row(o: &Offer) -> Vec<(&'static str, String)> {
    let (c, v, w) = (&o.coil, o.values, o.work);
    let flows = w.amps > 0.0 || w.alternating > 0.0;
    let link = |f: &dyn Fn(&crate::Link) -> String| o.link.as_ref().map_or(String::new(), f);
    vec![
        ("Inductance", micro(v.henries)),
        ("Resistance", ohms(v.ohms)),
        ("At its frequency", format!("{} at {}", ohms(v.ohms_there), hertz(w.hertz))),
        ("Quality", format!("{:.0}", v.quality)),
        ("Own resonance", hertz(v.resonance)),
        ("Warmer by", if flows { format!("{:.0} °C, {}", v.warmer, watts(v.watts)) } else { String::new() }),
        ("Efficiency", link(&|l| format!("{:.0} % over {} mm", 100.0 * l.efficiency, l.away))),
        ("Copper near it", match &o.feels[..] {
            [(near, more), (far, less)] => format!("\u{2212}{:.0} and \u{2212}{:.0} % at {near} and {far} mm", 100.0 * more, 100.0 * less),
            _ => String::new(),
        }),
        ("In series", link(&|l| farads(l.farads))),
        ("Size", size(c.form.size())),
        ("Turns", turns(c)),
        ("Track, gap", format!("{:.2}, {:.2} mm", c.width, c.gap)),
    ]
}

fn transformer_row(t: &Transformer) -> Vec<(&'static str, String)> {
    let d = t.does();
    let [a, b] = t.turns();
    vec![
        ("Turns", format!("{a} to {b}")),
        ("Gives", format!("{:.2} V without a load", d.output)),
        ("Resistance", format!("{}, {}", ohms(d.ohms_there[0]), ohms(d.ohms_there[1]))),
        ("Magnetizing", micro(d.magnetizing)),
        ("Leakage", micro(d.leakage)),
        ("Lost", format!("{} core, {} copper", watts(d.core), watts(d.copper))),
        ("Warmer by", format!("{:.0} °C", d.warmer)),
        ("Field", format!("{:.0} mT, {}", d.tesla * 1e3, t.material.name)),
        ("Size", size(t.size())),
    ]
}

impl Transformer {
    pub fn notes(&self) -> Vec<String> {
        let half = self.core.half;
        vec![
            format!("Buy the core: {} of {}, clamped or glued without a gap. The board gets three slots for it.", self.core.name(), self.material.name),
            "It is worked out for a square wave from a full bridge, and for its copper and core alone.".into(),
            "Only the board lies between the windings. It is not for mains voltage.".into(),
            format!("The core stands {:.1} mm above and below the board together.", self.core.window() + 2.0 * (half.b - half.d)),
        ]
    }
}

impl Coil {
    /// The same coil with one side moved outwards by so much: 0 left, 1 right, 2 down, 3 up. What is on the other side stays.
    /// The middle of the new one lies `shift` from the old one's.
    pub fn pulled(&self, side: usize, by: f64) -> (Coil, [f64; 2]) {
        let axis = side / 2;
        let sign = if side.is_multiple_of(2) { -1.0 } else { 1.0 };
        let old = self.form.size()[axis];
        let new = (old + by).max(1.0);
        let mut shift = [0.0; 2];
        shift[axis] = sign * 0.5 * (new - old);
        let form = match &self.form {
            Form::Round(_) => Form::Round(new),
            Form::Sides(points) => Form::Sides(points.iter().map(|p| {
                let mut p = *p;
                p[axis] *= new / old;
                p
            }).collect()),
        };
        (Coil { form, ..self.clone() }, shift)
    }
}

impl Offer {
    /// A coil that was changed by hand, for the same work. `quick`: while something still moves. `None` if it has no room.
    pub fn changed(&self, coil: Coil, quick: bool) -> Option<Offer> {
        let values = if quick { coil.quick_values(self.work)? } else { coil.values(self.work)? };
        let mut new = Offer { kind: self.kind.clone(), best: vec!["changed by hand"], coil, work: self.work, values, link: self.link, feels: self.feels.clone(), notes: Vec::new() };
        if let Some(l) = self.link.filter(|_| !quick) {
            new.link = crate::link(&new.coil, l.away, l.load, self.work);
        }
        if !self.feels.is_empty() && !quick {
            crate::offers::finish(&mut new, crate::ask::Purpose::Metal);
        }
        let place = Place { stack: new.coil.stack.clone(), track: 0.0, ..Place::default() };
        crate::offers::remarks(&mut new, &place);
        Some(new)
    }

    /// A coil that is on a board already, as an offer to change.
    pub fn of(coil: Coil, work: Work) -> Option<Offer> {
        let kind = match &coil.form {
            Form::Round(_) => "Round",
            Form::Sides(p) if p.len() == 4 => "Square",
            Form::Sides(_) => "Along the edge",
        };
        let values = coil.values(work)?;
        let layers = coil.on_layers();
        let kind = format!("{kind}, {layers} layer{}", if layers == 1 { "" } else { "s" });
        let blank = Offer { kind, best: vec!["as it is"], coil: coil.clone(), work, values, link: None, feels: Vec::new(), notes: Vec::new() };
        blank.changed(coil, false).map(|o| Offer { best: vec!["as it is"], ..o })
    }

    /// The coil that this part of a board is, with what was asked for. `None` if its copper is no longer as it was drawn.
    pub fn on(board: &ecad_board::Board, f: &ecad_board::Footprint, stack: &Stack) -> Option<Offer> {
        let mut offer = Offer::of(crate::kept(f, stack)?, crate::work_of(board, f))?;
        if let Some(Ok(a)) = ask::read(&crate::asked(board, f)) {
            crate::offers::finish(&mut offer, a.purpose);
        }
        Some(offer)
    }
}
