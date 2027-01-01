//! Whether two colours can be told apart. Colours are red, green and blue from 0 to 1, as they are written in files.

pub type Rgb = [f32; 3];

/// The ways to see colours. About one man in twelve and one woman in two hundred sees them in one of the other ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sight {
    Usual,
    /// Without the cones for red.
    Protan,
    /// Without the cones for green, which is the most frequent.
    Deutan,
    /// Without the cones for blue, which is rare.
    Tritan,
}
impl Sight {
    pub const ALL: [Sight; 4] = [Sight::Usual, Sight::Protan, Sight::Deutan, Sight::Tritan];
}

fn linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
fn written(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}
fn times(m: [[f32; 3]; 3], v: Rgb) -> Rgb {
    m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
}

/// How a colour looks to somebody with this sight. After Machado, Oliveira and Fernandes, "A Physiologically-based
/// Model for Simulation of Color Vision Deficiency" (2009), for eyes that lack one kind of cones altogether.
pub fn seen(c: Rgb, by: Sight) -> Rgb {
    let m = match by {
        Sight::Usual => return c,
        Sight::Protan => [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
        Sight::Deutan => [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
        Sight::Tritan => [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]],
    };
    times(m, c.map(linear)).map(|v| written(v.clamp(0.0, 1.0)))
}

/// Lightness and the two axes of colour of Oklab (Björn Ottosson, 2020), in which equal steps look equally large.
fn lab(c: Rgb) -> [f32; 3] {
    let l = times([[0.412_221_46, 0.536_332_55, 0.051_445_995], [0.211_903_5, 0.680_699_5, 0.107_396_96], [0.088_302_46, 0.281_718_85, 0.629_978_7]], c.map(linear)).map(f32::cbrt);
    times([[0.210_454_26, 0.793_617_8, -0.004_072_047], [1.977_998_5, -2.428_592_2, 0.450_593_7], [0.025_904_037, 0.782_771_77, -0.808_675_77]], l)
}

/// How different two colours look, from 0 to 100, which is black and white. 2 can just be seen side by side; from about
/// 10 on a thin line or a small dot is told from another without looking twice.
pub fn apart(a: Rgb, b: Rgb, by: Sight) -> f32 {
    let (p, q) = (lab(seen(a, by)), lab(seen(b, by)));
    100.0 * p.iter().zip(q).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt()
}

/// The least difference of two colours for all eyes, and whose eyes those are.
pub fn least_apart(a: Rgb, b: Rgb) -> (f32, Sight) {
    Sight::ALL.map(|s| (apart(a, b, s), s)).into_iter().reduce(|x, y| if y.0 < x.0 { y } else { x }).unwrap_or((0.0, Sight::Usual))
}

/// A colour that lets `share` of itself be seen, on top of another one.
pub fn over(up: Rgb, share: f32, low: Rgb) -> Rgb {
    std::array::from_fn(|i| up[i] * share + low[i] * (1.0 - share))
}

/// How much two colours differ in brightness, from 1 to 21, the way WCAG 2 counts it. Words need 4.5, large words,
/// signs and the edges of controls 3.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let light = |c: Rgb| {
        let c = c.map(linear);
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_numbers() {
        let (black, white) = ([0.0; 3], [1.0; 3]);
        assert!((contrast(black, white) - 21.0).abs() < 0.01);
        assert!((contrast([0.466_67; 3], white) - 4.48).abs() < 0.01, "#777777 on white, the usual example");
        for s in Sight::ALL {
            // what has no colour stays as it is
            for g in [0.0, 0.3, 0.7, 1.0] {
                assert!(seen([g; 3], s).iter().all(|v| (v - g).abs() < 0.004), "{s:?} {g}");
            }
            assert!((apart(black, white, s) - 100.0).abs() < 0.2);
        }
    }

    #[test]
    fn red_and_green_are_close_for_many() {
        // a red and a green of the same brightness
        let (red, green) = ([0.80, 0.20, 0.10], [0.45, 0.50, 0.10]);
        let usual = apart(red, green, Sight::Usual);
        assert!(usual > 15.0 && apart(red, green, Sight::Deutan) < usual / 3.0, "{usual}");
        // blue and orange are the pair that holds
        let (blue, orange) = ([0.17, 0.23, 0.86], [0.85, 0.28, 0.06]);
        assert!(least_apart(blue, orange).0 > 20.0, "{:?}", least_apart(blue, orange));
    }
}
