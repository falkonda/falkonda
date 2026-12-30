//! Surfaces: what is chosen in words, as materials of the renderer.
use crate::{Stuff, Thing};
use app_doc::pic::{Coat, Skin, Tint};
use render_studio::{Material, Wood, srgb};

/// The dye of anodised aluminium, and colours of plastic: amounts of light, not of the screen.
fn dye(s: Skin) -> [f64; 3] {
    match s { Skin::Black => [0.016, 0.016, 0.018], Skin::Blue => [0.014, 0.085, 0.42], Skin::Orange => [0.80, 0.17, 0.012], _ => [0.66, 0.665, 0.67] }
}
pub fn tint(t: Tint) -> [f64; 3] {
    match t {
        Tint::White => [0.80, 0.80, 0.78], Tint::Grey => [0.24, 0.25, 0.26], Tint::Black => [0.018, 0.018, 0.02], Tint::Red => [0.52, 0.022, 0.018],
        Tint::Orange => [0.82, 0.17, 0.012], Tint::Yellow => [0.80, 0.50, 0.015], Tint::Green => [0.028, 0.27, 0.10], Tint::Blue => [0.018, 0.085, 0.44],
    }
}

/// What depends on the shape of a body: which way it is brushed, and how much its edges are broken.
pub struct Look { along: [f64; 3], edge: f64 }

impl Look {
    pub fn of(t: &Thing) -> Self {
        let b = t.shape.bounds();
        let s = [0, 1, 2].map(|i| b.max[i] - b.min[i]);
        let long = (0..3).fold(0, |a, i| if s[i] > s[a] * 1.001 { i } else { a });
        let mut along = [0.0; 3];
        along[long] = 1.0;
        // a workshop breaks every edge; more than a glint would show on small parts
        Self { along, edge: if t.name.is_some() { (b.radius() * 0.004).clamp(0.01, 0.25) } else { 0.0 } }
    }

    pub fn coat(&self, c: Coat) -> Material {
        let color = tint(c.tint);
        match c.skin {
            Skin::Raw => Material::aluminium(),
            Skin::Blasted => Material::aluminium_blasted(),
            Skin::Brushed => Material::aluminium().brushed_along(self.along),
            Skin::Polished => Material { roughness: 0.045, brushed: None, ..Material::aluminium() },
            s @ (Skin::Black | Skin::Blue | Skin::Orange | Skin::Natural) => Material::aluminium_anodised(dye(s)),
            Skin::Steel => Material::steel(),
            Skin::Oxide => Material::steel_black(),
            Skin::Brass => Material::brass(),
            Skin::Copper => Material::copper(),
            Skin::Bronze => Material::bronze(),
            Skin::Titanium => Material::titanium(),
            Skin::Gold => Material::gold(),
            Skin::Chrome => Material::chrome(),
            Skin::Zinc => Material::zinc(),
            Skin::Iron => Material::cast_iron(),
            Skin::Rubber => Material::rubber(),
            Skin::Glass => Material::glass(),
            Skin::Frosted => Material::glass_frosted(),
            // the grain runs along the part, as a carpenter would lay it
            s @ (Skin::Oak | Skin::Walnut) => { let m = if s == Skin::Oak { Material::oak() } else { Material::walnut() }; Material { wood: m.wood.map(|w| Wood { along: self.along, ..w }), ..m } }
            Skin::Carbon => Material::carbon_fibre(),
            Skin::Leather => Material::leather(hide(c.tint)),
            Skin::Fabric => Material::fabric(color.map(|v| v * 0.7)),
            Skin::Paint => Material::paint(color),
            Skin::Powder => Material::powder_coat(color),
            Skin::Matte => Material::plastic_textured(color),
            Skin::Glossy => Material::plastic_glossy(color),
            Skin::Printed => Material::plastic_printed(color),
            Skin::Clear => Material::acrylic(clear(c.tint)),
        }
        .with_rounded_edges(if matches!(c.skin, Skin::Clear | Skin::Glass | Skin::Frosted) { 0.0 } else { self.edge })
    }

    /// What comes to light where the bath was kept away.
    pub fn under(&self, c: Coat) -> Material { self.coat(if c.skin == Skin::Oxide { Skin::Steel } else { Skin::Raw }.into()) }

    pub fn stuff(&self, s: Stuff) -> Material {
        let light = |c: [f32; 3]| { let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8); srgb(r, g, b) };
        match s {
            Stuff::Coat(c) => self.coat(c),
            Stuff::Paint(c) => Material::plastic_textured(light(c)).with_rounded_edges(self.edge),
            Stuff::Plain(c, metal, rough) => Material { color: light(c), metal: f64::from(metal), roughness: f64::from(rough), ..Material::default() },
        }
    }
}

/// Leather is dyed darker than plastic, and its orange is the brown of a saddle.
fn hide(t: Tint) -> [f64; 3] { match t { Tint::White => [0.62, 0.58, 0.50], Tint::Orange => [0.20, 0.068, 0.024], _ => tint(t).map(|v| v * 0.6) } }

/// Clear plastic lets most of the light through, so its colour is a weaker one.
fn clear(t: Tint) -> [f64; 3] {
    match t {
        Tint::White => [0.97, 0.98, 0.98], Tint::Grey => [0.60, 0.61, 0.62], Tint::Black => [0.16, 0.16, 0.17], Tint::Red => [0.86, 0.12, 0.10],
        Tint::Orange => [0.95, 0.42, 0.07], Tint::Yellow => [0.96, 0.80, 0.13], Tint::Green => [0.18, 0.74, 0.38], Tint::Blue => [0.14, 0.38, 0.88],
    }
}

const BALL: usize = Skin::OWN + (Skin::ALL.len() - Skin::OWN) * 8;
/// The surfaces that have a ball in the sheet of the window, in its order: `examples/balls.rs` draws it.
pub static BALLS: [Coat; BALL] = {
    let mut l = [Coat { skin: Skin::Raw, tint: Tint::Orange }; BALL];
    let mut i = 0;
    while i < Skin::OWN { l[i].skin = Skin::ALL[i]; i += 1; }
    while i < BALL { l[i] = Coat { skin: Skin::ALL[Skin::OWN + (i - Skin::OWN) / 8], tint: Tint::ALL[(i - Skin::OWN) % 8] }; i += 1; }
    l
};
/// Which ball stands for a surface.
pub fn ball(c: Coat) -> usize { let s = Skin::ALL.iter().position(|s| *s == c.skin).unwrap_or(0); if s < Skin::OWN { s } else { Skin::OWN + (s - Skin::OWN) * 8 + Tint::ALL.iter().position(|t| *t == c.tint).unwrap_or(0) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_ball_stands_for_its_surface() { for (i, c) in BALLS.iter().enumerate() { assert_eq!(ball(*c), i, "{c:?}"); assert_eq!(c.skin.tinted(), i >= Skin::OWN, "{c:?}"); } }
    /// The table of colours for the stage and for files says what the renderer does.
    #[test]
    fn the_stage_shows_what_the_renderer_does() {
        let l = Look { along: [1.0, 0.0, 0.0], edge: 0.0 };
        for c in BALLS.iter().copied() {
            let (m, (rgb, metal, rough)) = (l.coat(c), c.seen());
            let is = m.color.map(|v| 255.0 * if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 });
            assert!(is.iter().zip(rgb).all(|(a, b)| (a - f64::from(b)).abs() < 3.0), "{c:?}: {is:?}, not {rgb:?}");
            assert!((m.metal - f64::from(metal)).abs() < 0.02 && (m.roughness - f64::from(rough)).abs() < 0.02, "{c:?}: {} {}, not {metal} {rough}", m.metal, m.roughness);
        }
    }
}
