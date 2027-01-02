//! Sheet metal: a sheet, and what is bent out of it. All sizes are outside sizes, as they are on a workshop drawing.
use crate::names::{Edge, Face};
use crate::steps::{Num, On, Pick, Region, Spot};
use crate::{choice, record};
use ecad_say::{Said, say, word};

choice! {
    /// What is cut beside a bend that ends within the sheet, so that the metal does not tear there.
    pub enum Relief { Round = "round", Square = "square", /** Only a slit up to the bend. */ Tear = "tear" }
}
record! {
    /// What holds for all bends of a sheet.
    pub struct Rule {
        /// How thick the sheet is.
        pub t: Num = Num::from(2.0),
        /// The radius inside of a bend.
        pub r: Num = Num::from(2.0),
        /// Where the line lies that a bend neither stretches nor squeezes: 0 at the inside, 1 at the outside.
        pub k: Num = Num::from(0.44),
        pub relief: Relief = Relief::Round,
        /// How wide a relief is; none means as wide as the sheet is thick.
        pub slot: Option<Num> = None,
        /// How far two sides stay apart where they meet in a corner.
        pub gap: Num = Num::from(0.5),
    }
}
choice! {
    pub enum Form {
        /// A rectangle.
        Rect = "rect",
        /// The closed shapes of a sketch.
        Drawn = "drawn",
        /// An open line of a sketch, seen from the side: every corner becomes a bend.
        Path = "path",
    }
}
record! {
    /// The first sheet of a body.
    pub struct Plate {
        pub on: On = On::Top,
        pub form: Form = Form::Rect,
        pub of: u32 = 0,
        pub shapes: Vec<Region> = vec![],
        /// The lines of the sketch that a bent sheet follows; none means all.
        pub lines: Vec<u32> = vec![],
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub w: Num = Num::from(80.0),
        pub l: Num = Num::from(50.0),
        /// How wide a bent sheet is, square to its sketch.
        pub wide: Num = Num::from(50.0),
        /// The metal lies on the other side of what was drawn.
        pub flip: bool = false,
        pub rule: Rule = Rule::default(),
    }
}
choice! {
    /// Where a side stands on the edge it was pulled from.
    pub enum Seat {
        /// Flush: the part does not get longer.
        Inside = "inside",
        /// Its inner face is where the edge was.
        Outside = "outside",
        /// The bend begins at the edge, so nothing of the sheet is lost.
        Beyond = "beyond",
    }
}
choice! {
    /// What two sides do where they meet in a corner.
    pub enum Corner { /** The first one covers the end of the other. */ Over = "over", Mitre = "mitre", Open = "open" }
}
record! {
    /// Sides folded up from edges of the sheet.
    pub struct Flange {
        pub edges: Vec<Edge> = vec![],
        /// From the outside of the bend to the end.
        pub h: Num = Num::from(20.0),
        /// By how much it is bent: 90 stands upright, more leans inwards.
        pub angle: Num = Num::from(90.0),
        /// Another radius than the sheet has.
        pub r: Option<Num> = None,
        /// How far it stays away from both ends of the edge.
        pub from: Num = Num::from(0.0),
        pub upto: Num = Num::from(0.0),
        pub seat: Seat = Seat::Inside,
        pub corner: Corner = Corner::Over,
        /// To the other side of the sheet.
        pub flip: bool = false,
    }
}
choice! {
    pub enum Curl {
        /// Folded flat onto the sheet.
        Closed = "closed",
        /// Folded back with a gap.
        Open = "open",
        /// A drop: its end leans on the sheet.
        Drop = "drop",
        /// Rolled up.
        Rolled = "rolled",
    }
}
record! {
    /// Edges folded over, so that they are stiff and cut nobody.
    pub struct Hem {
        pub edges: Vec<Edge> = vec![],
        pub curl: Curl = Curl::Closed,
        /// How far it reaches back over the sheet.
        pub l: Num = Num::from(8.0),
        /// The gap of an open one, and the inner diameter of a drop or a roll.
        pub d: Num = Num::from(3.0),
        /// How far a roll goes round.
        pub angle: Num = Num::from(270.0),
        pub flip: bool = false,
    }
}
record! {
    /// A flat sheet bent along a line drawn on it. What it needs for the bend comes out of the sheet.
    pub struct Fold {
        pub of: u32 = 0,
        /// The lines of the sketch, none means all.
        pub lines: Vec<u32> = vec![],
        pub angle: Num = Num::from(90.0),
        pub r: Option<Num> = None,
        /// A step to a second level this much higher, by two bends that cancel each other.
        pub jog: Option<Num> = None,
        /// The other side of the line moves.
        pub flip: bool = false,
        /// Away from the drawing in place of towards it.
        pub down: bool = false,
    }
}
record! {
    /// A solid becomes a sheet: its faces get a thickness, edges become bends, and where two faces meet without a bend it is torn open.
    pub struct Convert {
        /// The face that stays where it is. All others hang on it.
        pub face: Option<Face> = None,
        /// What becomes a bend: an edge between two flat faces, or a round face that is one already. A face that no bend leads to stays open.
        pub bends: Vec<Pick> = vec![],
        /// The metal lies around the solid, and not within it.
        pub flip: bool = false,
        /// What two sides do along an edge that is torn open.
        pub corner: Corner = Corner::Over,
        pub rule: Rule = Rule::default(),
    }
}
choice! {
    /// What a punch presses into a sheet.
    pub enum Press {
        /// Cut along one side and raised there, for air.
        Louver = "louver",
        /// Cut along two sides and raised between them, for a strap or a cable tie.
        Bridge = "bridge",
        /// Raised with a flat top, round or long.
        Emboss = "emboss",
        /// Raised like half a pipe, so that the sheet is stiff.
        Bead = "bead",
        /// Sunk around a hole, for the head of a countersunk screw.
        Dimple = "dimple",
        /// A hole with a collar, for a thread or a pipe.
        Collar = "collar",
    }
}
record! {
    /// The same form pressed into a sheet, once or several times.
    pub struct Stamp {
        pub on: On = On::Top,
        pub spots: Vec<Spot> = vec![],
        /// At the points of this sketch, and not at `spots`. 0 for none.
        pub of: u32 = 0,
        pub dots: Vec<(u32, u32)> = vec![],
        pub press: Press = Press::Louver,
        /// How long it is, how wide and how high, all outside on the side it rises to.
        pub l: Num = Num::from(40.0),
        pub w: Num = Num::from(10.0),
        pub h: Num = Num::from(5.0),
        /// The hole of a dimple or a collar.
        pub d: Num = Num::from(4.3),
        /// The radius inside of its bends; none means half as much as the sheet is thick.
        pub r: Option<Num> = None,
        pub turn: Num = Num::from(0.0),
        /// To the other side of the sheet.
        pub flip: bool = false,
    }
}
record! {
    /// A sheet from one open line to another one, in many small bends.
    pub struct Morph {
        pub from: u32 = 0,
        pub to: u32 = 0,
        /// How many bends make a quarter turn.
        pub n: Num = Num::from(4.0),
        pub flip: bool = false,
        pub rule: Rule = Rule::default(),
    }
}
choice! {
    /// What a bend table gives.
    pub enum Gives { /** How much of the flat sheet a bend takes. */ Allowance = "allowance", /** How much shorter the flat sheet is than both outside sizes. */ Deduction = "deduction", K = "k" }
}
record! { /** One trial: the radius inside, the angle it was bent by, and what was found. */ pub struct Sample { pub r: f64 = 2.0, pub angle: f64 = 90.0, pub v: f64 = 0.0 } }
record! {
    /// How a workshop found that a sheet stretches, for one material and one thickness.
    pub struct Chart {
        pub name: String = String::new(),
        /// The material it was found for, by its short name. Empty for every one.
        pub of: String = String::new(),
        pub t: f64 = 2.0,
        pub gives: Gives = Gives::Deduction,
        pub rows: Vec<Sample> = vec![],
    }
}
record! {
    /// How a part is bent: what somebody chose themselves.
    pub struct Brake {
        /// The bends in the order they are made, each by a round face of it. Empty for the order that is proposed.
        pub order: Vec<Face> = vec![],
        /// The upper tool by its short name. Empty for the first one that fits.
        pub punch: String = String::new(),
    }
}
impl Press {
    pub const ALL: [Press; 6] = [Press::Louver, Press::Bridge, Press::Emboss, Press::Bead, Press::Dimple, Press::Collar];
    /// As it is called in the window, and in a file for the laser the name of its layer, in capitals.
    pub fn name(&self) -> &'static str { match self { Press::Louver => word!("Louver"), Press::Bridge => word!("Bridge"), Press::Emboss => word!("Emboss"), Press::Bead => word!("Bead"), Press::Dimple => word!("Dimple"), Press::Collar => word!("Extruded hole") } }
    pub fn icon(&self) -> &'static str { match self { Press::Louver => "louver", Press::Bridge => "bridgelance", Press::Emboss => "emboss", Press::Bead => "bead", Press::Dimple => "dimple", Press::Collar => "collar" } }
}
impl Chart {
    /// How much of a flat sheet the bend of a row takes. `None` where that can't be.
    fn takes(&self, s: &Sample) -> Option<f64> {
        let th = s.angle.to_radians();
        let v = match self.gives { Gives::Allowance => s.v, Gives::Deduction => 2.0 * (th / 2.0).tan().clamp(0.0, 1.0) * (s.r + self.t) - s.v, Gives::K => th * (s.r + s.v * self.t) };
        (self.t > 0.0 && s.r >= 0.0 && th > 1e-3 && v.is_finite() && v > 0.0).then_some(v)
    }
    /// The K factor that a row comes to.
    pub fn k_of(&self, s: &Sample) -> Option<f64> { Some((self.takes(s)? / s.angle.to_radians() - s.r) / self.t) }
    /// The K factor for a bend, from the rows beside it, and whether it lies between them. Angles in degrees.
    pub fn k(&self, r: f64, angle: f64) -> Option<(f64, bool)> {
        let mut all: Vec<(f64, f64, f64)> = self.rows.iter().filter_map(|s| Some((s.r, s.angle, self.k_of(s)?))).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let between = |l: &[(f64, f64)], x: f64| -> (f64, bool) {
            let n = l.len();
            if x <= l[0].0 { return (l[0].1, x > l[0].0 - 1e-6); }
            if x >= l[n - 1].0 { return (l[n - 1].1, x < l[n - 1].0 + 1e-6); }
            let i = l.partition_point(|p| p.0 <= x);
            let (a, b) = (l[i - 1], l[i]);
            (a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0).max(1e-12), true)
        };
        let by_r: Vec<(f64, (f64, bool))> = all.chunk_by(|a, b| (a.0 - b.0).abs() < 1e-6).map(|c| (c[0].0, between(&c.iter().map(|s| (s.1, s.2)).collect::<Vec<_>>(), angle))).collect();
        if by_r.is_empty() { return None; }
        let (k, near) = between(&by_r.iter().map(|q| (q.0, q.1.0)).collect::<Vec<_>>(), r);
        Some((k, near && by_r.iter().all(|q| q.1.1)))
    }
    /// What it is known by among others: its name, and the sheet it is for.
    pub fn key(&self) -> String { format!("{}|{}|{}", self.name, self.of, self.t) }
    /// What is wrong with it, in words. The number is the row.
    pub fn wrong(&self) -> Option<(Option<usize>, Said)> {
        if self.t <= 0.0 { return Some((None, say!("It needs the thickness of the sheet"))); }
        if self.rows.is_empty() { return Some((None, say!("It has no row yet"))); }
        for (i, s) in self.rows.iter().enumerate() {
            if !(1.0..=180.0).contains(&s.angle) { return Some((Some(i), say!("An angle lies between 1° and 180°"))); }
            match self.k_of(s) { Some(k) if (-0.2..=1.2).contains(&k) => {} _ => return Some((Some(i), say!("No sheet of {} mm can have this value with R{} and {}°", crate::sums::number(self.t), crate::sums::number(s.r), crate::sums::number(s.angle)))) }
        }
        None
    }
    /// Whether it is meant for a sheet: of this thickness, and of this material if it says one.
    pub fn fits(&self, material: &str, t: f64) -> bool { (self.t - t).abs() < 0.011 && (self.of.is_empty() || self.of == material) && self.rows.iter().any(|s| self.takes(s).is_some()) }

    /// One table as text, as a program for tables writes and reads it.
    pub fn csv(&self) -> String {
        let n = crate::sums::number;
        let mut s = format!("Name,{}\r\nMaterial,{}\r\nThickness,{}\r\nRadius,Angle,{}\r\n", self.name.replace([',', '\n', '\r'], " "), self.of, n(self.t), match self.gives { Gives::Allowance => ecad_say::code("Allowance"), Gives::Deduction => ecad_say::code("Deduction"), Gives::K => ecad_say::code("K factor") });
        for r in &self.rows { s.push_str(&format!("{},{},{}\r\n", n(r.r), n(r.angle), n(r.v))); }
        s
    }
    /// Reads tables: one row below the other, or radii across the top and angles down the side, as other programs write them. Commas, semicolons and
    /// tabs are fine, and so is a comma in a number where something else separates them. Inches are turned into millimetres if the text says so.
    pub fn read(text: &str) -> Result<Vec<Chart>, Said> {
        let text = text.trim_start_matches('\u{feff}');
        let by = ['\t', ';', ','].into_iter().find(|c| text.lines().filter(|l| l.contains(*c)).count() >= 2).ok_or(say!("This is no table: nothing separates its columns"))?;
        let num = |s: &str| { let s = s.trim().trim_end_matches('°').trim_end_matches("mm").trim(); (if by == ',' { s.to_string() } else { s.replace(',', ".") }).parse::<f64>().ok().filter(|v| v.is_finite()) };
        let low = text.to_lowercase();
        let inch = low.contains("inch") || low.lines().any(|l| l.split(by).any(|c| matches!(c.trim(), "in" | "(in)")));
        let kind = |s: &str| { let s = s.to_lowercase(); if s.contains("deduction") || s.trim() == "bd" { Some(Gives::Deduction) } else if s.contains("allowance") || s.trim() == "ba" { Some(Gives::Allowance) } else if s.contains("k-factor") || s.contains("k factor") || s.trim() == "k" { Some(Gives::K) } else { None } };
        let mut out: Vec<Chart> = vec![];
        let fresh = || Chart { name: String::new(), t: 0.0, rows: vec![], ..Default::default() };
        let mut now = fresh();
        // the columns of a long table, or the radii of a wide one
        let mut cols: Option<[usize; 3]> = None;
        let mut across: Vec<(usize, f64)> = vec![];
        let mut own_t: Option<usize> = None;
        let close = |now: &mut Chart, out: &mut Vec<Chart>| { if !now.rows.is_empty() { let n = Chart { rows: vec![], t: now.t, ..now.clone() }; out.push(std::mem::replace(now, n)); } };
        for line in text.lines() {
            let c: Vec<&str> = line.split(by).map(|s| s.trim().trim_matches('"').trim()).collect();
            if c.iter().all(|s| s.is_empty()) { continue; }
            let head = c[0].to_lowercase().trim_end_matches(':').to_string();
            let value = c.iter().skip(1).copied().find(|s| !s.is_empty()).unwrap_or("");
            // the line that names the columns
            let find = |w: &[&str]| c.iter().position(|s| { let s = s.to_lowercase(); w.iter().any(|w| s.starts_with(w)) });
            if let (Some(a), Some(r)) = (find(&["angle"]), find(&["radius", "r ", "inside radius", "bend radius"]).or_else(|| c.iter().position(|s| s.eq_ignore_ascii_case("r")))) && let Some((v, k)) = c.iter().enumerate().find_map(|(i, s)| Some((i, kind(s)?))) {
                close(&mut now, &mut out);
                now.gives = k;
                (cols, across, own_t) = (Some([r, a, v]), vec![], find(&["thickness"]));
                continue;
            }
            if let Some([r, a, v]) = cols && let (Some(r), Some(a), Some(v)) = (c.get(r).and_then(|s| num(s)), c.get(a).and_then(|s| num(s)), c.get(v).and_then(|s| num(s))) {
                if let Some(t) = own_t.and_then(|i| c.get(i)).and_then(|s| num(s)) && (t - now.t).abs() > 1e-9 { close(&mut now, &mut out); now.t = t; }
                now.rows.push(Sample { r, angle: a, v });
                continue;
            }
            match head.as_str() {
                "name" | "table" => { close(&mut now, &mut out); now.name = value.into(); cols = None; across.clear(); continue; }
                "material" => { close(&mut now, &mut out); now.of = crate::materials::MATERIALS.iter().find(|m| m.id.eq_ignore_ascii_case(value) || m.name.eq_ignore_ascii_case(value)).map_or(String::new(), |m| m.id.into()); if now.name.is_empty() { now.name = value.into(); } continue; }
                h if h.starts_with("thickness") => { close(&mut now, &mut out); now.t = num(value).ok_or(say!("The thickness is no number"))?; cols = None; across.clear(); continue; }
                "type" | "unit" | "units" | "process" | "comment" => { if let Some(k) = kind(value) { now.gives = k; } continue; }
                _ => {}
            }
            if let Some(k) = c.iter().find_map(|s| kind(s)) { now.gives = k; }
            // radii across the top: numbers after a first cell that is none
            let numbers: Vec<(usize, f64)> = c.iter().enumerate().skip(1).filter_map(|(i, s)| Some((i, num(s)?))).collect();
            match (num(c[0]), across.is_empty()) {
                (None, _) if !numbers.is_empty() => { across = numbers; cols = None; }
                (Some(a), false) => for (i, v) in numbers { if let Some((_, r)) = across.iter().find(|q| q.0 == i) { now.rows.push(Sample { r: *r, angle: a, v }); } },
                _ => {}
            }
        }
        close(&mut now, &mut out);
        if out.is_empty() { return Err(say!("No row with a radius, an angle and a value was found in it")); }
        for (i, q) in out.iter_mut().enumerate() {
            if inch { q.t *= 25.4; for s in &mut q.rows { s.r *= 25.4; if q.gives != Gives::K { s.v *= 25.4; } } }
            if q.name.is_empty() { q.name = say!("Bend table {}", i + 1).english().to_string(); }
            if let Some((n, e)) = q.wrong() { let name = Said::name(q.name.clone()); return Err(n.map_or_else(|| say!("{name}: {e}"), |n| say!("{name}, row {}: {e}", n + 1))); }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart(gives: Gives, rows: &[(f64, f64, f64)]) -> Chart { Chart { name: "Shop".into(), t: 2.0, gives, rows: rows.iter().map(|r| Sample { r: r.0, angle: r.1, v: r.2 }).collect(), ..Default::default() } }
    #[test]
    fn a_table_gives_back_what_stands_in_it() {
        for g in [Gives::Deduction, Gives::Allowance, Gives::K] {
            let v = |r: f64, a: f64| { let th = a.to_radians(); let ba = th * (r + (0.3 + 0.02 * r) * 2.0); match g { Gives::K => 0.3 + 0.02 * r, Gives::Allowance => ba, Gives::Deduction => 2.0 * (th / 2.0).tan().min(1.0) * (r + 2.0) - ba } };
            let rows: Vec<(f64, f64, f64)> = [1.0, 2.0, 4.0].iter().flat_map(|r| [30.0, 90.0, 120.0].map(|a| (*r, a, v(*r, a)))).collect();
            let c = chart(g.clone(), &rows);
            assert_eq!(c.wrong(), None);
            for (r, a, _) in &rows { let (k, near) = c.k(*r, *a).unwrap(); assert!(near && (k - 0.3 - 0.02 * r).abs() < 1e-9); }
            let (k, near) = c.k(3.0, 75.0).unwrap();
            assert!(near && (k - 0.36).abs() < 1e-9);
            let (k, near) = c.k(9.0, 90.0).unwrap();
            assert!(!near && (k - 0.38).abs() < 1e-9);
            let back = Chart::read(&c.csv()).unwrap();
            assert!(back.len() == 1 && back[0].gives == g && back[0].rows.len() == 9 && back[0].name == "Shop" && back[0].t == 2.0, "{back:?}");
        }
        assert!(chart(Gives::K, &[(2.0, 90.0, 3.0)]).wrong().is_some() && chart(Gives::K, &[]).k(2.0, 90.0).is_none());
    }
    #[test]
    fn tables_of_other_programs_are_read() {
        // wide, as SolidWorks lays it out, with two thicknesses
        let t = "Type:;Bend Deduction\nMaterial:;Steel\nThickness:;1,5\nAngle;Radius\n;1,0;2,0\n90;2,5;2,9\n45;0,6;0,9\nThickness:;3,0\n;3,0\n90;5,1\n";
        let l = Chart::read(t).unwrap();
        assert_eq!((l.len(), l[0].rows.len(), l[1].rows.len(), l[1].t), (2, 4, 1, 3.0), "{l:?}");
        assert!(l[0].rows.contains(&Sample { r: 2.0, angle: 45.0, v: 0.9 }));
        // long, in inches, with the thickness in a column
        let t = "Units,inch\nThickness,Inside radius,Angle,Bend allowance\n0.06,0.06,90,0.136\n0.06,0.12,90,0.230\n0.125,0.125,90,0.283\n";
        let l = Chart::read(t).unwrap();
        assert!(l.len() == 2 && (l[0].t - 1.524).abs() < 1e-9 && (l[1].rows[0].v - 7.1882).abs() < 1e-9 && l[0].gives == Gives::Allowance, "{l:?}");
        for bad in ["", "hello", "a,b\nc,d\n", "Thickness,2\nRadius,Angle,K factor\n2,90,7\n"] { assert!(Chart::read(bad).is_err(), "{bad}"); }
    }
}
