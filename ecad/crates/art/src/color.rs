//! What a board can look like, and which of it is closest to a colour.

use ecad_space::Look;

/// The looks a place on a board can have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seen {
    Print,
    /// Copper without solder mask.
    Bare,
    /// Copper below it.
    Covered,
    /// Solder mask on the bare board.
    Mask,
    /// Neither copper nor mask.
    Board,
}

impl Seen {
    pub const ALL: [Seen; 5] = [Seen::Print, Seen::Bare, Seen::Covered, Seen::Mask, Seen::Board];
}

/// Red, green and blue of each, as on screen, in the order of [`Seen::ALL`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette(pub [[f32; 3]; 5]);

impl Default for Palette {
    /// A green board with white print and gold.
    fn default() -> Palette {
        Palette([[0.96, 0.96, 0.96], [0.75, 0.61, 0.23], [0.16, 0.42, 0.24], [0.02, 0.26, 0.15], [0.43, 0.45, 0.29]])
    }
}

impl Palette {
    /// Of the front or the back of a board.
    pub fn of(look: &Look, is_back: bool) -> Palette {
        let side = usize::from(is_back);
        let three = |c: [f32; 4]| [c[0], c[1], c[2]];
        Palette([three(look.silk[side]), three(look.finish), look.masked(side, true), look.masked(side, false), three(look.body)])
    }

    /// White print on a dark mask, and not black on white.
    pub fn prints_light(&self) -> bool {
        darkness(self.color(Seen::Print)) < darkness(self.color(Seen::Mask))
    }

    pub fn closest(&self, color: [f32; 3]) -> Seen {
        let own = even(color);
        let far = |c: &[f32; 3]| even(*c).iter().zip(own).map(|(a, b)| (a - b) * (a - b)).sum::<f32>();
        let all = Seen::ALL.into_iter().zip(&self.0);
        all.min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map_or(Seen::Mask, |(s, _)| s)
    }

    pub fn color(&self, seen: Seen) -> [f32; 3] {
        self.0[Seen::ALL.iter().position(|s| *s == seen).unwrap_or(0)]
    }
}

fn light(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Numbers in which equal steps look equal (Oklab, Björn Ottosson, public domain).
fn even(color: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = color.map(light);
    let l = (0.412_221_47 * r + 0.536_332_54 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// How dark a colour looks, from 0 to 1.
pub fn darkness(color: [f32; 3]) -> f32 {
    1.0 - even(color)[0]
}
