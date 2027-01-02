//! One quiet case around a lit stage. Blue means "this one", orange means "goes away".
use app_ui::el::El;
use app_ui::font::Type;
use app_ui::geom::{Color, rgb, rgba};

#[derive(Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub case: Color, pub well: Color, pub field: Color, pub float: Color, pub shelf: Color,
    pub ink: Color, pub ink2: Color, pub ink3: Color, pub line: Color, pub line2: Color, pub hover: Color, pub press: Color,
    pub blue: Color, pub blue_ink: Color, pub blue_soft: Color, pub blue_line: Color,
    pub orange: Color, pub orange_ink: Color, pub orange_soft: Color, pub teal: Color, pub teal_soft: Color,
    pub red: Color, pub red_soft: Color, pub amber: Color, pub amber_soft: Color, pub green: Color,
    pub main: Color, pub main_ink: Color,
    /// Ring, near and far shadow of things that float.
    pub shade: [Color; 3],
    /// The bright rim behind lines and numbers on the part, and how wide it is.
    pub halo: Color, pub halo_w: f32, pub stage: Color,
    pub axis: [Color; 3],
}

pub type T = &'static Theme;
impl Theme {
    /// The rim of a dot in a colour of its own: a black one has to be seen on dark panels too.
    pub fn edge(&self) -> Color { if self.dark { rgba(255, 255, 255, 0.3) } else { rgba(0, 0, 0, 0.2) } }
}

/// The look that is asked for. The clear one has the same colours with darker words and lines that stand out.
pub fn of(dark: bool, clear: bool) -> T { match (dark, clear) { (false, false) => &LIGHT, (true, false) => &DARK, (false, true) => &LIGHT_CLEAR, (true, true) => &DARK_CLEAR } }

pub static LIGHT: Theme = DAY;
pub static DARK: Theme = NIGHT;
static LIGHT_CLEAR: Theme = Theme {
    ink: rgb(0x07090b), ink2: rgb(0x22282e), ink3: rgb(0x384048), line: rgba(18, 24, 30, 0.64), line2: rgba(18, 24, 30, 0.5), hover: rgba(18, 24, 30, 0.1), press: rgba(18, 24, 30, 0.18),
    blue: rgb(0x1f2ec8), blue_ink: rgb(0x1a27a6), blue_line: rgba(31, 46, 200, 0.9), orange: rgb(0xaf3024), orange_ink: rgb(0x802805), teal: rgb(0x054e45), red: rgb(0x8c181a), amber: rgb(0x44250e), green: rgb(0x075127),
    ..DAY
};
static DARK_CLEAR: Theme = Theme {
    ink: rgb(0xffffff), ink2: rgb(0xe4e7ea), ink3: rgb(0xc9ced4), line: rgba(255, 255, 255, 0.56), line2: rgba(255, 255, 255, 0.43), hover: rgba(255, 255, 255, 0.13), press: rgba(255, 255, 255, 0.22),
    blue: rgb(0x93a0ff), blue_ink: rgb(0xc3caff), blue_line: rgba(147, 160, 255, 0.92), orange: rgb(0xfd9561), orange_ink: rgb(0xffb897), teal: rgb(0x66e7d4), red: rgb(0xfeb6b0), amber: rgb(0xf0d282), green: rgb(0xaaf5b2),
    ..NIGHT
};

const DAY: Theme = Theme {
    dark: false,
    case: rgb(0xeaebeb), well: rgb(0xdfe1e2), field: rgb(0xffffff), float: rgb(0xfbfbfa), shelf: rgb(0xdee0e2),
    ink: rgb(0x15191d), ink2: rgb(0x434b53), ink3: rgb(0x5c646d), line: rgba(18, 24, 30, 0.13), line2: rgba(18, 24, 30, 0.075), hover: rgba(18, 24, 30, 0.06), press: rgba(18, 24, 30, 0.11),
    blue: rgb(0x2b3bdb), blue_ink: rgb(0x2433c4), blue_soft: rgb(0xdfe3fc), blue_line: rgba(43, 59, 219, 0.42),
    orange: rgb(0xd3491e), orange_ink: rgb(0xb23909), orange_soft: rgb(0xfbe5da), teal: rgb(0x0c5e51), teal_soft: rgb(0xd5efeb),
    red: rgb(0x9d092e), red_soft: rgb(0xfae0df), amber: rgb(0x905608), amber_soft: rgb(0xf7e9cc), green: rgb(0x08542d),
    main: rgb(0x1a1f24), main_ink: rgb(0xffffff),
    shade: [rgba(18, 24, 30, 0.16), rgba(18, 24, 30, 0.07), rgba(18, 24, 30, 0.16)],
    halo: rgb(0xf4f4f3), halo_w: 4.0, stage: rgb(0xf4f4f3),
    axis: [rgb(0xaa2732), rgb(0x68926b), rgb(0x3d62a7)],
};

const NIGHT: Theme = Theme {
    dark: true,
    case: rgb(0x27292c), well: rgb(0x1f2123), field: rgb(0x34373b), float: rgb(0x303337), shelf: rgb(0x36383c),
    ink: rgb(0xf0f1f3), ink2: rgb(0xc0c5cb), ink3: rgb(0xa4aab1), line: rgba(255, 255, 255, 0.14), line2: rgba(255, 255, 255, 0.075), hover: rgba(255, 255, 255, 0.07), press: rgba(255, 255, 255, 0.13),
    blue: rgb(0x6f80ff), blue_ink: rgb(0xa3aeff), blue_soft: rgb(0x353b68), blue_line: rgba(130, 145, 255, 0.5),
    orange: rgb(0xf46a29), orange_ink: rgb(0xff9d70), orange_soft: rgb(0x54341f), teal: rgb(0x3dbdb1), teal_soft: rgb(0x1f4641),
    red: rgb(0xe9867f), red_soft: rgb(0x552c2b), amber: rgb(0xe0ae50), amber_soft: rgb(0x4b3c1d), green: rgb(0x23e2a5),
    main: rgb(0xeceef0), main_ink: rgb(0x17191c),
    shade: [rgba(255, 255, 255, 0.14), rgba(0, 0, 0, 0.3), rgba(0, 0, 0, 0.46)],
    halo: rgb(0x1b1e23), halo_w: 3.0, stage: rgb(0x50545a),
    axis: [rgb(0xe1736d), rgb(0x78dba1), rgb(0x73a1e3)],
};

/// Corners: small things, buttons, cards.
pub const R1: f32 = 5.0;
pub const R2: f32 = 7.0;
pub const R3: f32 = 11.0;

/// The usual text and the sizes beside it.
pub fn body() -> Type { Type::new(15.0) }
pub fn mid() -> Type { Type::new(15.0).weight(500) }
pub fn bold() -> Type { Type::new(15.0).weight(600) }
pub fn small() -> Type { Type::new(13.5) }
pub fn size(v: f32) -> Type { Type::new(v) }

/// How something looks that lies above everything else.
pub trait Floats { fn floats(self, t: T) -> Self; fn sits(self, t: T) -> Self; }
impl<M> Floats for El<M> {
    fn floats(self, t: T) -> Self { self.fill(t.float).ring(0.5, t.shade[0]).shadow(0.0, 2.0, if t.dark { 6.0 } else { 5.0 }, t.shade[1]).shadow(0.0, if t.dark { 18.0 } else { 14.0 }, if t.dark { 44.0 } else { 38.0 }, t.shade[2]) }
    /// A button or a tab that stands out a little from the case.
    fn sits(self, t: T) -> Self { self.fill(t.field).ring(0.5, t.line).shadow(0.0, 1.0, 2.0, rgba(0, 0, 0, 0.06)) }
}

pub fn arr(c: Color) -> [f32; 3] { [c.0[0], c.0[1], c.0[2]] }

#[cfg(test)]
mod tests {
    use super::*;

    /// How much two colours differ in brightness, from 1 to 21, the way WCAG 2 counts it. The upper one may let the lower one through.
    fn contrast(up: Color, low: Color) -> f32 {
        let k = up.0[3];
        let over: [f32; 3] = std::array::from_fn(|i| up.0[i] * k + low.0[i] * (1.0 - k));
        let l = |c: [f32; 3]| { let q = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }); 0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2] };
        let (a, b) = (l(over), l(arr(low)));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn words_can_be_read_in_every_look() {
        let mut bad = vec![];
        for (look, t) in [("light", of(false, false)), ("dark", of(true, false)), ("light, clear", of(false, true)), ("dark, clear", of(true, true))] {
            let clear = look.ends_with("clear");
            // words on everything they can lie on; the plates on the part let a little of it through
            let plate = { let (h, s) = (arr(t.halo), arr(t.stage)); rgb((0..3).fold(0, |n, i| n << 8 | ((h[i] * 0.84 + s[i] * 0.16) * 255.0).round() as u32)) };
            let grounds = [("case", t.case), ("well", t.well), ("field", t.field), ("float", t.float), ("shelf", t.shelf), ("plate", plate)];
            let words = [("ink", t.ink), ("ink2", t.ink2), ("ink3", t.ink3), ("blue_ink", t.blue_ink), ("orange_ink", t.orange_ink), ("teal", t.teal), ("red", t.red), ("amber", t.amber), ("green", t.green)];
            let least = if clear { 7.0 } else { 4.5 };
            for (w, c) in words {
                for (g, low) in grounds { let q = contrast(c, low); if q < least { bad.push(format!("{look}: {w} on {g} {q:.2}")); } }
            }
            for (w, c, g, low) in [("ink", t.ink, "blue_soft", t.blue_soft), ("ink3", t.ink3, "blue_soft", t.blue_soft), ("blue_ink", t.blue_ink, "blue_soft", t.blue_soft), ("orange_ink", t.orange_ink, "orange_soft", t.orange_soft), ("teal", t.teal, "teal_soft", t.teal_soft), ("red", t.red, "red_soft", t.red_soft), ("amber", t.amber, "amber_soft", t.amber_soft), ("ink", t.ink, "red_soft", t.red_soft), ("ink", t.ink, "amber_soft", t.amber_soft), ("main_ink", t.main_ink, "main", t.main)] {
                let q = contrast(c, low);
                if q < 4.5 { bad.push(format!("{look}: {w} on {g} {q:.2}")); }
            }
            // signs, lines on the part and the ring of the keyboard
            for (w, c) in [("blue", t.blue), ("orange", t.orange), ("teal", t.teal), ("red", t.red), ("amber", t.amber)] {
                for (g, low) in [("case", t.case), ("field", t.field), ("plate", plate)] { let q = contrast(c, low); if q < 3.0 { bad.push(format!("{look}: the line {w} on {g} {q:.2}")); } }
            }
            // whoever asks for clear lines can see every border
            if clear { for (g, low) in [("case", t.case), ("field", t.field), ("float", t.float)] { for (w, c) in [("line", t.line), ("line2", t.line2), ("blue_line", t.blue_line)] { let q = contrast(c, low); if q < 3.0 { bad.push(format!("{look}: {w} on {g} {q:.2}")); } } } }
        }
        assert!(bad.is_empty(), "{} pairs are too close:\n{}", bad.len(), bad.join("\n"));
    }

    /// Colours that mean different things differ for people who see red, green or blue another way too. From about 10 on a thin line is told
    /// without looking twice; where words have to be read on a light ground there is less room, and a sign stands beside the colour.
    #[test]
    fn colours_are_told_apart_by_all_eyes() {
        use ecad_access::colour::least_apart;
        let mut bad = vec![];
        let mut all = |what: &str, l: &[(&str, Color)], least: f32| for (i, (a, x)) in l.iter().enumerate() { for (b, y) in &l[..i] { let (d, by) = least_apart(arr(*x), arr(*y)); if d < least { bad.push(format!("{what}: {a} and {b} {d:.1} {by:?}")); } } };
        for (dark, clear) in [(false, false), (true, false), (false, true), (true, true)] {
            let t = of(dark, clear);
            let look = format!("dark {dark}, clear {clear}");
            let least = if clear { 5.5 } else { 6.9 };
            all(&look, &[("ink", t.ink), ("blue", t.blue), ("orange", t.orange), ("teal", t.teal), ("red", t.red)], least);
            all(&look, &[("red", t.red), ("amber", t.amber), ("green", t.green)], least);
            if clear { continue; }
            all(&look, &[("x", t.axis[0]), ("y", t.axis[1]), ("z", t.axis[2])], 12.0);
            let tools: Vec<_> = ["T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8"].into_iter().enumerate().map(|(i, n)| (n, crate::view::mill::hue(t, i))).collect();
            all(&look, &tools, 10.0);
            let q = crate::plate::inks(dark);
            let names = crate::plate::Group::ALL.map(|g| g.name().english().to_string());
            all(&look, &crate::plate::Group::ALL.iter().zip(&names).map(|(g, n)| (&n[..], q.of(*g))).collect::<Vec<_>>(), 9.0);
        }
        // a fifth of the scale of strength and heat is seen anywhere on it
        for i in 20..=100 { for j in 0..=i - 20 { all("scale", &[("here", crate::view::trial::ramp(i as f32 / 100.0)), ("there", crate::view::trial::ramp(j as f32 / 100.0))], 11.0); } }
        assert!(bad.is_empty(), "{} pairs are too close:\n{}", bad.len(), bad.join("\n"));
    }
}
