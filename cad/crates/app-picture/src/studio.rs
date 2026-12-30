//! Light and ground.
use app_doc::pic::{Ground, Lamp as Put, Light, Pic};
use render_studio::{Backdrop, Error, Floor, Lamp, LampId, LampKind, Light as Around, Look, Result, Scene, Surroundings};

/// The colour of light by its warmth in kelvin, seen by a camera that is set to 5600. After Kim and others (2002).
pub fn warmth(kelvin: f64) -> [f64; 3] {
    let (c, w) = (planck(kelvin), planck(5600.0));
    let c = [0, 1, 2].map(|i| c[i] / w[i]);
    let most = c[0].max(c[1]).max(c[2]);
    c.map(|v| v / most)
}
fn planck(t: f64) -> [f64; 3] {
    let t = t.clamp(1700.0, 20_000.0);
    let u = 1e3 / t;
    let x = if t < 4000.0 { ((-0.2661239 * u - 0.234358) * u + 0.8776956) * u + 0.17991 } else { ((-3.0258469 * u + 2.1070379) * u + 0.2226347) * u + 0.24039 };
    let y = if t < 2222.0 { ((-1.1063814 * x - 1.3481102) * x + 2.18555832) * x - 0.20219683 } else if t < 4000.0 { ((-0.9549476 * x - 1.37418593) * x + 2.09137015) * x - 0.16748867 } else { ((3.081758 * x - 5.8733867) * x + 3.75112997) * x - 0.37001483 };
    let (x, z) = (x / y, (1.0 - x - y) / y);
    [3.2406 * x - 1.5372 - 0.4986 * z, -0.9689 * x + 1.8758 + 0.0415 * z, 0.0557 * x - 0.204 + 1.057 * z].map(|v| v.max(0.005))
}

/// Brightness is not light in the scene but how it is developed: so it changes at once, without rendering again.
pub fn look(pic: &Pic) -> Look { Look { exposure: (pic.power.clamp(1.0, 10_000.0) / 100.0).log2(), contrast: 1.12, saturation: 1.1, ..Look::default() } }

/// From the middle of the part to a lamp put by hand.
pub fn toward(l: &Put) -> [f64; 3] {
    let ((st, ct), (su, cu)) = (l.turn.to_radians().sin_cos(), l.up.to_radians().sin_cos());
    [cu * ct, cu * st, su]
}

/// `old` are the lamps that were put there the last time. `turn` takes all the light around the part, counterclockwise from above.
pub fn light(scene: &mut Scene, old: &mut Vec<LampId>, pic: &Pic, turn: f64, floor: Option<f64>) -> Result<()> {
    let linear = |c: [f64; 3]| c.map(|v| { let v = v.clamp(0.0, 1.0); if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } });
    let (color, roughness) = match pic.ground { Ground::Color => (linear(pic.paint).map(|v| v.clamp(0.004, 0.86)), 0.55), Ground::White | Ground::None => ([0.86, 0.86, 0.86], 0.6), Ground::Grey => ([0.30, 0.30, 0.305], 0.5), Ground::Dark => ([0.022, 0.022, 0.0235], 0.3) };
    let (around, back) = match pic.light {
        Light::Box => (Around::Softbox, [1.35, 0.33, 0.014]),
        Light::Window => (Around::Daylight, [1.25, 0.32, 0.016]),
        Light::Evening => (Around::Dark, [0.30, 0.09, 0.010]),
        Light::Studio => (Around::Color([0.035, 0.037, 0.042]), [0.85, 0.16, 0.007]),
        Light::Own => (Around::Color([pic.fill.clamp(0.0, 100.0) / 100.0; 3]), [0.9, 0.24, 0.010]),
        Light::Photo => match &pic.photo {
            Some(p) => (Around::Picture(crate::photo::file(p).map_err(Error::File)?), [1.35, 0.33, 0.014]),
            None => (Around::Softbox, [1.35, 0.33, 0.014]),
        },
    };
    // lamps that stand behind would lie on a smooth floor as glaring spots
    let roughness = if pic.light == Light::Studio || pic.light == Light::Own && !pic.lamps.is_empty() { 0.55 } else { roughness };
    let roughness = pic.shine.map_or(roughness, |s| 0.62 - 0.6 * (s.clamp(0.0, 100.0) / 100.0));
    // against the grey ground, which is 0.3
    let own = back[1] / 0.3;
    let back = back[match pic.ground { Ground::Color => 1, Ground::White | Ground::None => 0, Ground::Grey => 1, Ground::Dark => 2 }];
    let mut s = Surroundings { backdrop: Backdrop::Color(if pic.ground == Ground::Color { color.map(|v| v * own) } else { [back; 3] }), floor: Floor::Color { color, roughness }, floor_height: floor, turn: if pic.light == Light::Photo { turn + pic.turn.to_radians() } else { turn }, ..Surroundings::studio(around) };
    // a lit floor is never as white as paper: there it only takes the shadow, and `finished` puts the paper below
    if pic.see_through() || pic.paper() { s = s.cut_out(); }
    let lamps = scene.bounds().map_or(vec![], |b| {
        let (c, r) = (b.center(), b.radius().max(1e-3));
        // light is counted in the square of the size, so that a screw and a gearbox look the same
        let m = r * 1e-3;
        let (st, ct) = turn.sin_cos();
        let around = |x: f64, y: f64, z: f64| [c[0] + (x * ct - y * st) * r, c[1] + (x * st + y * ct) * r, c[2] + z * r];
        match pic.light {
            Light::Evening => vec![Lamp { kind: LampKind::Area { place: around(-4.2, 1.2, 1.15), target: c, width: 0.7 * r, height: 0.7 * r, round: true, power: 210.0 * m * m }, color: warmth(2700.0) }],
            Light::Studio => {
                let lamp = |turn: f64, up: f64, far: f64, (w, h): (f64, f64), power: f64, warm: f64| {
                    let ((s, k), (su, cu)) = (turn.to_radians().sin_cos(), up.to_radians().sin_cos());
                    Lamp { kind: LampKind::Area { place: around(cu * k * far, cu * s * far, su * far), target: c, width: w * r, height: h * r, round: false, power: power * m * m }, color: warmth(warm) }
                };
                // a wide one above, a strip behind on each side for the edges, and little from the front so that nothing is lost
                vec![lamp(-140.0, 62.0, 4.0, (3.0, 2.2), 150.0, 5600.0), lamp(28.0, 24.0, 4.2, (0.7, 3.4), 190.0, 6800.0), lamp(-196.0, 30.0, 4.2, (0.7, 3.4), 230.0, 4300.0), lamp(100.0, 64.0, 4.4, (2.4, 1.0), 90.0, 5600.0), lamp(-60.0, 18.0, 6.0, (4.0, 3.0), 45.0, 5600.0)]
            }
            Light::Own => (0..pic.lamp_count()).map(|i| {
                let l = pic.lamp(i);
                let d = toward(&l);
                let (wide, tall) = (l.wide.clamp(0.05, 6.0) * 2.0 * r, l.tall.clamp(0.05, 20.0).sqrt());
                Lamp { kind: LampKind::Area { place: around(d[0] * 4.4, d[1] * 4.4, d[2] * 4.4), target: c, width: wide / tall, height: wide * tall, round: false, power: 3.4 * l.power.clamp(0.0, 1000.0) * m * m }, color: l.tone.map_or_else(|| warmth(l.warm), linear) }
            }).collect(),
            _ => vec![],
        }
    });
    for id in old.drain(lamps.len().min(old.len())..) { scene.remove_lamp(id)?; }
    for (i, n) in lamps.into_iter().enumerate() { if let Some(id) = old.get(i) { scene.set_lamp(*id, n)?; } else { old.push(scene.add_lamp(n)?); } }
    if *scene.surroundings() != s { scene.set_surroundings(s)?; }
    Ok(())
}
