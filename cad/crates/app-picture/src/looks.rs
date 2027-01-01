//! Ready looks: light, ground and lens for a kind of product, with one click. Whoever knows nothing of lamps takes one of these.
//! The surfaces of the part stay. A look that names one gives it to what is picked, or to the bodies without a colour of their own.
use ecad_say::word;
use app_doc::pic::{Coat, Ground, Lamp, Light, Pic, Skin, Tint};

pub struct Look {
    pub name: &'static str, pub say: &'static str,
    /// What else somebody may look for.
    pub also: &'static str,
    pub coat: Option<Coat>,
    light: Light, /** Around the part as the camera sees it: 0 is where it stands, 90 to its right, 180 behind the part. */ lamps: &'static [Lamp], fill: f64,
    power: f64, ground: Ground, paint: [f64; 3], shine: Option<f64>,
    pub lens: f64, /** How much stays sharp, against the size of the part. */ deep: f64, /** Near to it, too. */ pub close: bool,
}
pub struct Kind { pub name: &'static str, pub looks: &'static [Look] }

/// A colour as it is written for a screen.
const fn hex(c: u32) -> [f64; 3] { [((c >> 16) & 255) as f64 / 255.0, ((c >> 8) & 255) as f64 / 255.0, (c & 255) as f64 / 255.0] }
/// A lamp by its warmth, and one with a colour.
const fn k(turn: f64, up: f64, wide: f64, tall: f64, warm: f64, power: f64) -> Lamp { Lamp { turn, up, wide, tall, warm, tone: None, power } }
const fn c(turn: f64, up: f64, wide: f64, tall: f64, tone: u32, power: f64) -> Lamp { Lamp { turn, up, wide, tall, warm: 5600.0, tone: Some(hex(tone)), power } }

const fn look(name: &'static str, say: &'static str, also: &'static str) -> Look {
    Look { name, say, also, coat: None, light: Light::Box, lamps: &[], fill: 20.0, power: 100.0, ground: Ground::White, paint: hex(0), shine: None, lens: 50.0, deep: 0.0, close: false }
}
impl Look {
    const fn coat(self, skin: Skin) -> Self { Look { coat: Some(Coat { skin, tint: Tint::Orange }), ..self } }
    const fn light(self, light: Light) -> Self { Look { light, ..self } }
    const fn lamps(self, fill: f64, lamps: &'static [Lamp]) -> Self { Look { light: Light::Own, lamps, fill, ..self } }
    const fn power(self, power: f64) -> Self { Look { power, ..self } }
    const fn on(self, ground: Ground) -> Self { Look { ground, ..self } }
    const fn paint(self, c: u32) -> Self { Look { ground: Ground::Color, paint: hex(c), ..self } }
    const fn shine(self, v: f64) -> Self { Look { shine: Some(v), ..self } }
    const fn lens(self, lens: f64) -> Self { Look { lens, ..self } }
    const fn deep(self, deep: f64) -> Self { Look { deep, ..self } }
}

pub const KINDS: [Kind; 10] = [
    Kind { name: word!("Online shop"), looks: &[
        look(word!("Pure white"), word!("White paper, soft light"), word!("Amazon, marketplace, web shop, listing, packshot")).lamps(30.0, &[k(-35.0, 55.0, 1.92, 1.0, 5600.0, 100.0), k(60.0, 35.0, 1.8, 1.0, 5600.0, 45.0)]),
        look(word!("Crisp white"), word!("White paper, a clear shadow"), word!("marketplace, web shop, hard light")).lamps(16.0, &[k(-50.0, 50.0, 0.35, 1.0, 5600.0, 100.0)]),
        look(word!("Soft grey"), word!("Light grey, for white products"), word!("web shop, white product")).paint(0xd3d7dc).lamps(16.0, &[k(-40.0, 60.0, 1.44, 1.0, 5600.0, 100.0), k(75.0, 30.0, 1.4, 1.0, 5600.0, 35.0)]).power(135.0),
        look(word!("Warm white"), word!("Cream, friendly light"), word!("beige, web shop")).paint(0xf7ead6).lamps(16.0, &[k(-45.0, 52.0, 1.2, 1.0, 4700.0, 100.0), k(70.0, 30.0, 1.6, 1.0, 5200.0, 35.0)]).power(145.0),
        look(word!("From straight above"), word!("Even light, hardly a shadow"), word!("flat lay, top view, table top")).paint(0xeceef0).lamps(24.0, &[k(0.0, 88.0, 2.24, 1.0, 5600.0, 100.0)]).power(140.0),
        look(word!("Catalogue"), word!("Blue anodised on white"), word!("aluminium, anodised")).coat(Skin::Blue),
    ] },
    Kind { name: word!("Machines"), looks: &[
        look(word!("Machine hall"), word!("Long lamps under the roof"), word!("CNC, industry, factory, gearbox")).paint(0x8f979f).shine(45.0).lamps(9.0, &[k(-70.0, 62.0, 1.1, 8.0, 5200.0, 100.0), k(80.0, 55.0, 1.0, 8.0, 5200.0, 90.0), k(170.0, 50.0, 1.0, 6.0, 6500.0, 80.0)]).power(105.0),
        look(word!("Steel blue"), word!("Cool and exact"), word!("engineering, turbine, blue")).paint(0x4c6480).lamps(12.0, &[k(-55.0, 48.0, 1.6, 1.0, 5600.0, 100.0), k(100.0, 28.0, 0.7, 5.0, 8500.0, 110.0), k(-165.0, 35.0, 0.7, 5.0, 7500.0, 90.0)]),
        look(word!("Heavy duty"), word!("Dark, with a glow like a forge"), word!("excavator, hydraulic, press, orange")).on(Ground::Dark).shine(35.0).lamps(5.0, &[k(-50.0, 45.0, 1.3, 1.0, 5200.0, 100.0), c(140.0, 22.0, 0.9, 4.0, 0xff7a1e, 220.0), c(-150.0, 25.0, 0.7, 4.0, 0xffa050, 110.0)]),
        look(word!("Data sheet"), word!("Even grey, every edge clear"), word!("technical, manual, documentation")).paint(0xdfe2e5).lamps(14.0, &[k(-40.0, 58.0, 1.28, 1.0, 5600.0, 100.0), k(50.0, 30.0, 1.2, 1.0, 5600.0, 40.0), k(175.0, 40.0, 0.8, 5.0, 5600.0, 60.0)]).lens(100.0).power(115.0),
        look(word!("Night shift"), word!("Black, two cold strips"), word!("dark, dramatic, edges, rim light")).on(Ground::Dark).lamps(3.0, &[k(115.0, 28.0, 0.7, 6.0, 8000.0, 100.0), k(-125.0, 30.0, 0.7, 6.0, 8000.0, 100.0), k(-30.0, 60.0, 1.6, 1.0, 6000.0, 28.0)]).power(120.0),
        Look { close: true, ..look(word!("Close up"), word!("Blasted metal, soft behind"), word!("macro, detail, near, aluminium")).coat(Skin::Blasted).lens(100.0).deep(0.36) },
    ] },
    Kind { name: word!("Electronics"), looks: &[
        look(word!("Black glass"), word!("A dark, mirroring table"), word!("phone, tablet, smart home, reflection")).on(Ground::Dark).shine(92.0).lamps(5.0, &[k(-40.0, 60.0, 1.6, 1.0, 6000.0, 100.0), k(120.0, 26.0, 0.7, 6.0, 7200.0, 120.0), k(-135.0, 30.0, 0.6, 6.0, 6500.0, 90.0)]),
        look(word!("Circuit blue"), word!("Deep blue, cyan edges"), word!("board, sensor, controller, tech, IoT")).paint(0x0f2a55).shine(55.0).lamps(7.0, &[k(-45.0, 52.0, 1.5, 1.0, 6200.0, 100.0), c(125.0, 24.0, 0.8, 5.0, 0x34c8ff, 200.0), c(-140.0, 26.0, 0.7, 5.0, 0x4b7bff, 150.0)]),
        look(word!("Neon"), word!("Magenta and cyan"), word!("gaming, headset, keyboard, RGB, music")).paint(0x16121f).shine(80.0).lamps(4.0, &[c(80.0, 30.0, 1.0, 3.0, 0xff2f9e, 100.0), c(-85.0, 30.0, 1.0, 3.0, 0x1fd0ff, 100.0), k(-10.0, 70.0, 1.4, 1.0, 6000.0, 22.0)]).power(130.0),
        look(word!("Clean desk"), word!("Light grey, light from a window"), word!("gadget, laptop, office, charger")).paint(0xe6ebf1).shine(30.0).lamps(13.0, &[k(-75.0, 38.0, 1.32, 1.0, 6000.0, 100.0), k(80.0, 40.0, 1.2, 1.0, 5200.0, 20.0)]).power(140.0),
        look(word!("Graphite"), word!("Dark grey, calm light"), word!("speaker, camera, audio, amplifier")).paint(0x3a3d42).shine(35.0).lamps(12.0, &[k(-60.0, 55.0, 2.0, 1.0, 5600.0, 100.0), k(110.0, 32.0, 0.8, 5.0, 5600.0, 90.0)]),
        look(word!("Prototype"), word!("Plastic in one colour"), word!("3D print, housing, enclosure, case")).coat(Skin::Matte),
    ] },
    Kind { name: word!("Tools"), looks: &[
        look(word!("Workbench"), word!("Window light on grey"), word!("workshop, hand tool, vice")).light(Light::Window).on(Ground::Grey),
        look(word!("Builder yellow"), word!("Strong and loud"), word!("construction, drill, power tool")).paint(0xffb600).lamps(11.0, &[k(-50.0, 50.0, 0.9, 1.0, 5600.0, 100.0), k(80.0, 30.0, 1.2, 1.0, 5600.0, 40.0)]).power(130.0),
        look(word!("Safety orange"), word!("For power tools"), word!("drill, saw, construction, garden")).paint(0xf25a0c).lamps(10.0, &[k(-45.0, 52.0, 1.1, 1.0, 5600.0, 100.0), k(120.0, 30.0, 0.8, 4.0, 5600.0, 90.0)]).power(125.0),
        look(word!("Garage"), word!("One warm lamp in the dark"), word!("car repair, spanner, old")).paint(0x2c2622).shine(30.0).lamps(6.0, &[k(-35.0, 68.0, 0.7, 1.0, 3300.0, 100.0), k(130.0, 25.0, 0.7, 4.0, 5200.0, 70.0)]).power(120.0),
        look(word!("Concrete"), word!("Grey, light from the side"), word!("stone, brutal, raw")).paint(0x8d8b87).lamps(14.0, &[k(-88.0, 26.0, 0.6, 1.0, 5200.0, 100.0)]),
        look(word!("Workshop window"), word!("Raw metal on grey"), word!("aluminium, milled")).coat(Skin::Raw).light(Light::Window).on(Ground::Grey),
    ] },
    Kind { name: word!("Jewellery"), looks: &[
        look(word!("Black mirror"), word!("It stands on its reflection"), word!("ring, watch, gold, silver, luxury")).on(Ground::Dark).shine(97.0).lamps(6.0, &[k(-30.0, 72.0, 1.8, 1.0, 5400.0, 100.0), k(95.0, 24.0, 0.8, 5.0, 5000.0, 110.0), k(-100.0, 24.0, 0.8, 5.0, 6200.0, 100.0)]).lens(100.0),
        look(word!("Champagne"), word!("Warm gold, soft behind"), word!("ring, wedding, perfume, luxury")).paint(0xdcb877).shine(55.0).lamps(9.0, &[k(-45.0, 55.0, 1.12, 1.0, 4300.0, 100.0), k(110.0, 30.0, 0.8, 4.0, 3600.0, 90.0)]).lens(100.0).deep(0.8).power(130.0),
        look(word!("Red velvet"), word!("Deep red, warm light"), word!("ring, gift, burgundy, luxury")).paint(0x6b1020).lamps(9.0, &[k(-40.0, 60.0, 1.1, 1.0, 4600.0, 100.0), k(125.0, 30.0, 0.7, 5.0, 4000.0, 130.0), k(-130.0, 30.0, 0.6, 5.0, 5600.0, 90.0)]).lens(100.0),
        look(word!("Bright diamond"), word!("White, with many small sparks"), word!("gem, crystal, ring, brilliant")).paint(0xeff1f4).shine(50.0).lamps(10.0, &[k(-40.0, 58.0, 0.25, 1.0, 6500.0, 100.0), k(20.0, 42.0, 0.2, 1.0, 6500.0, 55.0), k(75.0, 55.0, 0.2, 1.0, 6500.0, 60.0), k(-100.0, 40.0, 0.2, 1.0, 6500.0, 60.0), k(170.0, 48.0, 0.25, 1.0, 6500.0, 80.0)]).lens(100.0).power(115.0),
        look(word!("Midnight"), word!("Dark blue, silver edges"), word!("watch, silver, pen, night")).paint(0x101a33).shine(75.0).lamps(5.0, &[k(105.0, 30.0, 0.8, 6.0, 6500.0, 100.0), k(-110.0, 30.0, 0.8, 6.0, 6500.0, 90.0), k(-20.0, 70.0, 1.4, 1.0, 5600.0, 45.0)]).lens(100.0).power(115.0),
    ] },
    Kind { name: word!("Cars and bikes"), looks: &[
        look(word!("Showroom"), word!("A long lamp above, shiny floor"), word!("car, motorcycle, wheel, rim, dealer")).on(Ground::Dark).shine(85.0).lamps(6.0, &[k(90.0, 84.0, 1.5, 7.0, 6000.0, 100.0), k(140.0, 22.0, 0.8, 5.0, 6500.0, 70.0), k(-60.0, 24.0, 1.0, 1.0, 5600.0, 30.0)]),
        look(word!("Race red"), word!("Red, hard light"), word!("sport, motorsport, brake, engine")).paint(0xb3121d).shine(50.0).lamps(12.0, &[k(-55.0, 46.0, 0.7, 1.0, 5800.0, 100.0), k(115.0, 28.0, 0.7, 6.0, 6500.0, 130.0)]),
        look(word!("Sunset road"), word!("Low sun, long shadow"), word!("outdoor, travel, evening, bicycle")).paint(0x6e5a50).lamps(9.0, &[k(-105.0, 11.0, 0.5, 1.0, 2900.0, 100.0), k(80.0, 45.0, 2.0, 1.0, 9500.0, 25.0)]),
        look(word!("Silver studio"), word!("Bright metal, light all round"), word!("aluminium, wheel, chrome")).paint(0xa9b0b8).shine(60.0).lamps(11.0, &[k(-60.0, 50.0, 1.6, 1.0, 5800.0, 100.0), k(60.0, 50.0, 2.0, 1.0, 5800.0, 70.0), k(180.0, 35.0, 1.6, 4.0, 5800.0, 80.0)]).power(110.0),
        look(word!("Tunnel"), word!("Lamps left and right"), word!("speed, night, e-bike, scooter")).paint(0x1b1e22).shine(70.0).lamps(3.0, &[k(90.0, 35.0, 0.6, 14.0, 6800.0, 100.0), k(-90.0, 35.0, 0.6, 14.0, 6800.0, 100.0), k(180.0, 60.0, 0.6, 14.0, 4200.0, 60.0)]).power(125.0),
        look(word!("Evening"), word!("Black anodised, low sun"), word!("sunset, aluminium")).coat(Skin::Black).light(Light::Evening).on(Ground::Dark),
    ] },
    Kind { name: word!("Beauty"), looks: &[
        look(word!("Rose"), word!("Soft pink"), word!("cosmetics, perfume, lipstick, skin care, bottle")).paint(0xf4a9b4).shine(35.0).lamps(15.0, &[k(-45.0, 52.0, 1.2, 1.0, 5300.0, 100.0), k(80.0, 35.0, 1.4, 1.0, 5000.0, 35.0)]).lens(100.0).power(140.0),
        look(word!("Lavender"), word!("Light violet, dreamy"), word!("cosmetics, soap, candle, bath")).paint(0xb9a4ee).lamps(14.0, &[k(-50.0, 48.0, 1.32, 1.0, 5800.0, 100.0), c(110.0, 30.0, 1.0, 3.0, 0xffc4e8, 60.0)]).lens(100.0).deep(0.9).power(140.0),
        look(word!("Peach"), word!("Warm and fresh"), word!("cosmetics, cream, summer, food")).paint(0xffb27c).lamps(14.0, &[k(-55.0, 45.0, 0.96, 1.0, 4900.0, 100.0), k(75.0, 35.0, 1.6, 1.0, 5200.0, 30.0)]).lens(100.0).power(140.0),
        look(word!("Spa"), word!("Pale green, morning light"), word!("wellness, natural, bio, bottle, mint")).paint(0xa5d6b4).lamps(14.0, &[k(-80.0, 34.0, 0.98, 1.0, 5000.0, 100.0), k(60.0, 45.0, 1.8, 1.0, 6200.0, 30.0)]).lens(100.0).power(140.0),
        look(word!("Pearl"), word!("Shimmering light grey"), word!("perfume, glass, flacon, luxury")).paint(0xe4dfe2).shine(75.0).lamps(12.0, &[k(-60.0, 40.0, 1.0, 5.0, 5600.0, 100.0), c(100.0, 30.0, 0.9, 4.0, 0xffd9ec, 80.0), c(175.0, 40.0, 0.9, 4.0, 0xd6e8ff, 80.0)]).lens(100.0).power(115.0),
    ] },
    Kind { name: word!("Household"), looks: &[
        look(word!("Morning kitchen"), word!("Sun through the window"), word!("cup, pan, coffee, cooking, breakfast")).paint(0xf8e6c4).lamps(13.0, &[k(-80.0, 30.0, 0.35, 1.0, 4300.0, 100.0), k(60.0, 50.0, 2.2, 1.0, 6800.0, 25.0)]).power(150.0),
        look(word!("Linen"), word!("Natural beige"), word!("furniture, textile, wood, handle")).paint(0xdcc39c).lamps(12.0, &[k(-60.0, 45.0, 1.2, 1.0, 5000.0, 100.0), k(90.0, 35.0, 1.4, 1.0, 5200.0, 25.0)]).power(140.0),
        look(word!("Sage"), word!("Quiet green"), word!("garden, plant, vase, natural")).paint(0x8fae86).lamps(11.0, &[k(-55.0, 48.0, 1.19, 1.0, 5300.0, 100.0), k(85.0, 32.0, 1.4, 1.0, 5000.0, 30.0)]).power(140.0),
        look(word!("Terracotta"), word!("Warm like clay"), word!("pot, ceramic, south, autumn")).paint(0xc25a30).lamps(10.0, &[k(-65.0, 38.0, 0.8, 1.0, 4500.0, 100.0), k(80.0, 40.0, 1.6, 1.0, 6000.0, 28.0)]).power(130.0),
        look(word!("Cosy evening"), word!("Lamp light in a dark room"), word!("lamp, candle, living room, wine")).paint(0x4a3426).shine(40.0).lamps(8.0, &[k(-60.0, 40.0, 0.9, 1.0, 2900.0, 100.0), k(130.0, 30.0, 1.0, 3.0, 3400.0, 70.0)]).power(115.0),
    ] },
    Kind { name: word!("Toys and colour"), looks: &[
        look(word!("Candy"), word!("Bright pink"), word!("toy, kids, children, sweet, pop")).paint(0xff5a9c).lamps(15.0, &[k(-45.0, 52.0, 1.0, 1.0, 5600.0, 100.0), k(75.0, 35.0, 1.4, 1.0, 5600.0, 40.0)]).power(150.0),
        look(word!("Sky"), word!("Light blue"), word!("toy, kids, children, baby, air")).paint(0x5cb8f7).lamps(15.0, &[k(-45.0, 52.0, 0.96, 1.0, 5400.0, 100.0), k(75.0, 35.0, 1.4, 1.0, 6000.0, 35.0)]).power(150.0),
        look(word!("Lemon"), word!("Fresh yellow"), word!("toy, kids, children, summer")).paint(0xffdc1e).lamps(15.0, &[k(-50.0, 50.0, 0.9, 1.0, 5600.0, 100.0), k(75.0, 35.0, 1.4, 1.0, 5600.0, 35.0)]).power(155.0),
        look(word!("Meadow"), word!("Lively green"), word!("toy, garden, outdoor, football")).paint(0x62bf3a).lamps(14.0, &[k(-55.0, 48.0, 0.9, 1.0, 5300.0, 100.0), k(75.0, 35.0, 1.6, 1.0, 6200.0, 35.0)]).power(145.0),
        look(word!("Grape"), word!("Strong violet, pink edges"), word!("toy, game, figure, 3D print")).paint(0x6231c0).shine(35.0).lamps(11.0, &[k(-45.0, 52.0, 1.1, 1.0, 5600.0, 100.0), c(120.0, 28.0, 0.8, 4.0, 0xff6ad5, 140.0)]).power(120.0),
    ] },
    Kind { name: word!("Medical and lab"), looks: &[
        look(word!("Clean room"), word!("Very bright and cool"), word!("medical, implant, sterile, pharma")).paint(0xeef5fa).shine(45.0).lamps(18.0, &[k(-35.0, 65.0, 1.56, 1.0, 6500.0, 100.0), k(80.0, 40.0, 1.8, 1.0, 6500.0, 45.0)]).power(150.0),
        look(word!("Clinic blue"), word!("Calm light blue"), word!("medical, hospital, device, health")).paint(0x9fcdec).lamps(14.0, &[k(-45.0, 55.0, 1.2, 1.0, 5900.0, 100.0), k(80.0, 35.0, 1.4, 1.0, 6200.0, 35.0)]).power(145.0),
        look(word!("Surgery green"), word!("The green of the operating room"), word!("medical, instrument, scalpel, implant, titanium")).paint(0x3f9c8a).lamps(11.0, &[k(-30.0, 70.0, 0.8, 1.0, 5800.0, 100.0), k(100.0, 35.0, 0.9, 4.0, 6000.0, 60.0)]).power(130.0),
        look(word!("Under the lamp"), word!("One round light, dark around it"), word!("medical, operation, inspection, dental")).paint(0x25343c).shine(40.0).lamps(6.0, &[k(-10.0, 80.0, 0.6, 1.0, 5800.0, 100.0), k(140.0, 28.0, 0.7, 4.0, 7000.0, 60.0)]).power(115.0),
        look(word!("Laboratory"), word!("Neutral, from all sides"), word!("science, glass, measuring, research")).paint(0xd5dde2).shine(55.0).lamps(13.0, &[k(-70.0, 45.0, 1.12, 1.0, 5800.0, 100.0), k(70.0, 45.0, 1.6, 1.0, 5800.0, 75.0), k(180.0, 45.0, 1.6, 1.0, 5800.0, 60.0)]).power(120.0),
    ] },
];

/// Colours for the ground and for lamps, as a script calls them. Any other is said like `#c25a30`.
pub const PAINTS: [(&str, u32); 14] = [
    (word!("silver"), 0xc9ced4), (word!("graphite"), 0x3a3d42), (word!("cream"), 0xf7ead6), (word!("sand"), 0xdcc39c), (word!("terracotta"), 0xc25a30), (word!("rose"), 0xf4a9b4), (word!("burgundy"), 0x6b1020),
    (word!("lemon"), 0xffdc1e), (word!("sage"), 0x8fae86), (word!("mint"), 0xa5d6b4), (word!("teal"), 0x3f9c8a), (word!("sky"), 0x5cb8f7), (word!("navy"), 0x0f2a55), (word!("violet"), 0x6231c0),
];
pub const GLOWS: [(&str, u32); 6] = [(word!("amber"), 0xff7a1e), (word!("red"), 0xff3b30), (word!("magenta"), 0xff2f9e), (word!("violet light"), 0x8a5bff), (word!("blue"), 0x4b7bff), (word!("cyan"), 0x1fd0ff)];
/// A colour by its name or its number.
pub fn color(s: &str) -> Option<[f64; 3]> {
    let s = s.trim();
    let by_name = PAINTS.iter().chain(&GLOWS).find(|p| p.0.eq_ignore_ascii_case(s)).map(|p| p.1);
    by_name.or_else(|| s.strip_prefix('#').filter(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).and_then(|h| u32::from_str_radix(h, 16).ok())).map(|c| short(hex(c)))
}
pub fn color_name(c: [f64; 3]) -> String {
    let n = c.iter().fold(0, |s, v| s << 8 | (v.clamp(0.0, 1.0) * 255.0).round() as u32);
    PAINTS.iter().chain(&GLOWS).find(|p| p.1 == n).map_or_else(|| format!("#{n:06x}"), |p| p.0.to_string())
}

/// A number that is easy to read.
pub fn nice(v: f64) -> f64 { if v < 10.0 { v.round().max(1.0) } else { (v / 5.0).round() * 5.0 } }
fn short(c: [f64; 3]) -> [f64; 3] { c.map(|v| (v * 1e3).round() / 1e3) }
/// Whole degrees, between -180 and 180.
fn degrees(v: f64) -> f64 { (v.round() + 180.0).rem_euclid(360.0) - 180.0 }

impl Look {
    /// From where the lamps are placed when nothing else is said: the view that a picture begins with.
    pub const YAW: f64 = -58.0;
    /// All looks, with their kind.
    pub fn all() -> impl Iterator<Item = (usize, usize, &'static Look)> { KINDS.iter().enumerate().flat_map(|(k, q)| q.looks.iter().enumerate().map(move |(i, l)| (k, i, l))) }
    pub fn named(name: &str) -> Option<&'static Look> { Self::all().map(|l| l.2).find(|l| l.name.eq_ignore_ascii_case(name)) }
    /// All of it, with nothing picked. `size` is that of the part, half from corner to corner, and `yaw` from where it is seen, in degrees.
    pub fn put(&self, p: &mut Pic, size: f64, yaw: f64) {
        if self.coat.is_some() { (p.coat, p.keep) = (self.coat, true); }
        self.scene(p, size, yaw);
    }
    /// Only light, ground and lens.
    pub fn scene(&self, p: &mut Pic, size: f64, yaw: f64) {
        (p.light, p.ground, p.lens, p.power, p.sharp, p.shine) = (self.light, self.ground, self.lens, self.power, None, self.shine);
        p.deep = if self.deep > 0.0 { nice(size * self.deep) } else { 0.0 };
        if self.ground == Ground::Color { p.paint = short(self.paint); }
        if self.light != Light::Own { return; }
        let place = |l: &Lamp| Lamp { turn: degrees(l.turn + yaw), tone: l.tone.map(short), ..*l };
        if let Some((first, more)) = self.lamps.split_first() {
            p.alter_lamp(0, |l| *l = place(first));
            (p.lamps, p.fill) = (more.iter().map(place).collect(), self.fill);
        }
    }
    /// Whether the picture has this look, from wherever its lamps were placed: from there, in degrees.
    pub fn of(&self, p: &Pic) -> Option<f64> {
        if self.coat.is_some() && p.coat != self.coat || (p.deep > 0.0) != (self.deep > 0.0) { return None; }
        let yaw = match self.lamps.first() { Some(l) if self.light == Light::Own => degrees(p.turn - l.turn), _ => Self::YAW };
        let mut q = p.clone();
        self.scene(&mut q, 1.0, yaw);
        (q.deep, q.sharp) = (p.deep, p.sharp);
        (q == *p).then_some(yaw)
    }
    /// Whether somebody who sees the picture would say that it has this look: its surface may be on one body or face only.
    pub fn seen(&self, p: &Pic) -> bool {
        self.of(p).is_some() || self.coat.is_some_and(|c| p.bodies.values().chain(p.faces.values()).any(|q| *q == c) && self.of(&Pic { coat: self.coat, ..p.clone() }).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_is_one_of_its_own() {
        let all: Vec<_> = Look::all().collect();
        assert_eq!(all.len(), 55);
        for (k, i, l) in &all {
            assert!(l.lamps.len() <= Pic::LAMPS && (l.light == Light::Own) == !l.lamps.is_empty(), "{}", l.name);
            assert!(l.lamps.first().is_none_or(|q| q.power == 100.0), "{}: the others are counted against the first", l.name);
            assert!(l.lamps.iter().all(|q| (4.0..=89.0).contains(&q.up) && (0.05..=4.0).contains(&q.wide) && (0.05..=20.0).contains(&q.tall) && (1500.0..=12000.0).contains(&q.warm)), "{}: a script could not say it", l.name);
            assert_eq!(Look::all().filter(|o| o.2.name.eq_ignore_ascii_case(l.name)).count(), 1, "{}", l.name);
            // it is known again, and is no other
            for yaw in [-58.0, 171.0] {
                let mut p = Pic::default();
                l.put(&mut p, 80.0, yaw);
                let same: Vec<_> = Look::all().filter(|o| o.2.of(&p).is_some()).map(|o| (o.0, o.1)).collect();
                assert!(same.contains(&(*k, *i)) && (same.len() == 1 || l.coat.is_some() || l.name == "Workbench"), "{}: {same:?}", l.name);
                if l.light == Light::Own { assert_eq!(l.of(&p), Some(yaw)); }
                p.power += 1.0;
                assert!(l.of(&p).is_none());
            }
            // only those that say so change the surface
            let mut p = Pic { coat: Some(Skin::Gold.into()), ..Pic::default() };
            l.put(&mut p, 80.0, 0.0);
            assert_eq!(p.coat == Some(Skin::Gold.into()), l.coat.is_none(), "{}", l.name);
            // and what has a colour of its own keeps it, unless it was covered before and the look says nothing
            assert_eq!(p.keep, l.coat.is_some(), "{}", l.name);
        }
    }

    #[test]
    fn a_surface_leaves_own_colours_alone() {
        let (a, b) = (app_doc::Body { step: 1, piece: 0 }, app_doc::Body { step: 2, piece: 0 });
        let (blue, gold) = (Some(Skin::Blue.into()), Some(Skin::Gold.into()));
        let mut p = Pic::default();
        Look::named("Catalogue").unwrap().put(&mut p, 80.0, 0.0);
        assert_eq!((p.on(&a, false), p.on(&a, true)), (blue, None));
        p.bodies.insert(b, Skin::Gold.into());
        assert_eq!((p.on(&b, false), p.on(&b, true)), (gold, gold));
        // a file from before looks as it did
        let old = Pic { coat: blue, ..Pic::default() };
        assert_eq!((old.on(&a, false), old.on(&a, true)), (blue, blue));
        // on one body only it is still that look for whoever sees it, but not all of it
        let mut p = Pic::default();
        p.bodies.insert(a, Skin::Blue.into());
        let l = Look::named("Catalogue").unwrap();
        assert!(l.seen(&p) && l.of(&p).is_none() && !l.seen(&Pic::default()));
    }
}
