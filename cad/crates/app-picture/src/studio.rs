//! Light and ground.
use app_doc::pic::{Ground, Light, Pic};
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

/// From the middle of the part to the lamp put by hand.
pub fn toward(pic: &Pic) -> [f64; 3] {
    let ((st, ct), (su, cu)) = (pic.turn.to_radians().sin_cos(), pic.up.to_radians().sin_cos());
    [cu * ct, cu * st, su]
}

/// `old` is the lamp that was put there the last time. `turn` takes all the light around the part, counterclockwise from above.
pub fn light(scene: &mut Scene, old: &mut Option<LampId>, pic: &Pic, turn: f64) -> Result<()> {
    let (color, roughness) = match pic.ground { Ground::White | Ground::None => ([0.86, 0.86, 0.86], 0.6), Ground::Grey => ([0.30, 0.30, 0.305], 0.5), Ground::Dark => ([0.022, 0.022, 0.0235], 0.3) };
    let (around, back) = match pic.light {
        Light::Box => (Around::Softbox, [1.35, 0.33, 0.014]),
        Light::Window => (Around::Daylight, [1.25, 0.32, 0.016]),
        Light::Evening => (Around::Dark, [0.30, 0.09, 0.010]),
        Light::Own => (Around::Color([0.20; 3]), [0.9, 0.24, 0.010]),
        Light::Photo => match &pic.photo {
            Some(p) => (Around::Picture(crate::photo::file(p).map_err(Error::File)?), [1.35, 0.33, 0.014]),
            None => (Around::Softbox, [1.35, 0.33, 0.014]),
        },
    };
    let back = back[match pic.ground { Ground::White | Ground::None => 0, Ground::Grey => 1, Ground::Dark => 2 }];
    let mut s = Surroundings { backdrop: Backdrop::Color([back; 3]), floor: Floor::Color { color, roughness }, turn: if pic.light == Light::Photo { turn + pic.turn.to_radians() } else { turn }, ..Surroundings::studio(around) };
    // a lit floor is never as white as paper: there it only takes the shadow, and `finished` puts the paper below
    if pic.see_through() || pic.paper() { s = s.cut_out(); }
    let lamp = scene.bounds().and_then(|b| {
        let (c, r) = (b.center(), b.radius().max(1e-3));
        // light is counted in the square of the size, so that a screw and a gearbox look the same
        let m = r * 1e-3;
        let (st, ct) = turn.sin_cos();
        let around = |x: f64, y: f64, z: f64| [c[0] + (x * ct - y * st) * r, c[1] + (x * st + y * ct) * r, c[2] + z * r];
        match pic.light {
            Light::Evening => Some(Lamp { kind: LampKind::Area { place: around(-4.2, 1.2, 1.15), target: c, width: 0.7 * r, height: 0.7 * r, round: true, power: 210.0 * m * m }, color: warmth(2700.0) }),
            Light::Own => {
                let d = toward(pic);
                let at = around(d[0] * 4.4, d[1] * 4.4, d[2] * 4.4);
                let wide = pic.wide.clamp(0.05, 6.0) * 2.0 * r;
                Some(Lamp { kind: LampKind::Area { place: at, target: c, width: wide, height: wide, round: false, power: 340.0 * m * m }, color: warmth(pic.warm) })
            }
            _ => None,
        }
    });
    match (*old, lamp) {
        (Some(id), Some(n)) => scene.set_lamp(id, n)?,
        (Some(id), None) => { scene.remove_lamp(id)?; *old = None; }
        (None, Some(n)) => *old = Some(scene.add_lamp(n)?),
        (None, None) => {}
    }
    if *scene.surroundings() != s { scene.set_surroundings(s)?; }
    Ok(())
}
