/* SPDX-License-Identifier: Apache-2.0 */

//! What a body is made of, by a few simple values, and ready materials for machine parts.

use crate::error::{Error, Result, color, within};
use crate::place::{Vec3, unit};

/// What a body or one of its faces is made of. Begin with a ready one and change what is different:
///
/// ```
/// use render_studio::{Material, srgb};
/// let handle = Material { roughness: 0.6, ..Material::plastic(srgb(0xe0, 0x4a, 0x1a)) };
/// ```
///
/// Colours are amounts of light from 0 to 1, not the numbers of a colour picker: [`srgb`] turns those into them. All
/// lengths are millimetres, whatever the unit of the scene is. Patterns lie in the coordinates of the shape: they move with the body.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub color: [f64; 3],
    /// 1 for bare metal, 0 for everything else. Between them only for dirt and thin layers.
    pub metal: f64,
    /// 0 is a mirror, 1 is chalk.
    pub roughness: f64,
    /// A layer of clear lacquer: 0 none, 1 whole.
    pub coat: f64,
    pub coat_roughness: f64,
    /// How much light goes through: 1 for glass and clear plastic. The body has to be closed.
    pub glass: f64,
    /// Index of refraction: 1.33 water, 1.49 acrylic, 1.5 glass and most plastics, 1.59 polycarbonate. It also says how much
    /// a surface that is no metal reflects.
    pub refraction: f64,
    /// Light that the surface gives by itself: colour, and how strong. At 1 the colour is seen as it is, whatever lamps there are.
    pub glow: [f64; 3],
    pub glow_strength: f64,
    /// Fine parallel scratches.
    pub brushed: Option<Brushed>,
    /// Fine unevenness that only changes how light is reflected.
    pub bump: Option<Bump>,
    /// Rings and fibres of wood. The colour of the material is that of the early wood, the light part of a ring.
    pub wood: Option<Wood>,
    /// Woven of strands, each as wide as `size`: cloth, or the fibres under the lacquer of a carbon part.
    pub weave: Option<Weave>,
    /// Fine hairs that shimmer at grazing angles, as cloth has: 0 none, 1 much.
    pub fuzz: f64,
    /// Sharp edges are drawn as if they had this radius, as every real one has. 0: sharp. Takes more time.
    pub rounded_edges: f64,
}

/// Scratches of a brush, a grinding belt or a turning tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brushed {
    pub direction: Grain,
    /// How much longer the reflections are drawn across the scratches: 0 not at all, 1 most.
    pub strength: f64,
    /// Distance of the scratches in millimetres.
    pub size: f64,
}

/// Which way scratches run, in the coordinates of the shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grain {
    /// Straight along this direction.
    Along(Vec3),
    /// Round an axis, as from a lathe: a point on the axis and its direction.
    Around(Vec3, Vec3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bump {
    pub kind: BumpKind,
    /// Distance from one hill to the next, in millimetres.
    pub size: f64,
    /// From valley to hill, in millimetres.
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BumpKind {
    /// Irregular with fine detail: cast, sandblasted, rubber, the texture of moulded plastic.
    Grain,
    /// Soft and wavy, as sprayed paint is ("orange peel").
    Waves,
    /// Layers on top of each other along this direction, as from a 3D printer.
    Layers(Vec3),
    /// Pads with creases between them, which are darker too.
    Leather,
}

/// It is laid onto a shape from the three main directions, from wherever a surface looks most, for cloth is flat. So flat faces
/// have it as it is; where a round one turns from one direction to the next, there is a seam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weave {
    pub kind: WeaveKind,
    /// Width of a strand in millimetres.
    pub size: f64,
    /// How much the strands draw out reflections, as bundles of straight smooth fibres do: 0 not at all, 1 most.
    pub shine: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaveKind {
    /// Over one, under one.
    Plain,
    /// Over two, under two, each strand one further than its neighbour: slanting lines.
    Twill,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wood {
    /// Of the late wood, the dark part of a ring.
    pub dark: [f64; 3],
    /// The way the tree grew, in the coordinates of the shape.
    pub along: Vec3,
    /// Width of a ring in millimetres.
    pub ring: f64,
}

/// A colour as pickers and other programs write it, three numbers from 0 to 255, turned into amounts of light.
pub fn srgb(r: u8, g: u8, b: u8) -> [f64; 3] {
    [r, g, b].map(|v| {
        let v = f64::from(v) / 255.0;
        if v < 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    })
}

const Z: Vec3 = [0.0, 0.0, 1.0];

impl Default for Material {
    /// Light grey plastic.
    fn default() -> Self {
        Material {
            color: [0.6; 3],
            metal: 0.0,
            roughness: 0.4,
            coat: 0.0,
            coat_roughness: 0.03,
            glass: 0.0,
            refraction: 1.5,
            glow: [1.0; 3],
            glow_strength: 0.0,
            brushed: None,
            bump: None,
            wood: None,
            weave: None,
            fuzz: 0.0,
            rounded_edges: 0.0,
        }
    }
}

/// Bare metals. The colours are what the clean surface reflects straight on, of white light in the colours of a screen.
impl Material {
    pub fn metal(color: [f64; 3], roughness: f64) -> Self {
        Material { color, metal: 1.0, roughness, ..Default::default() }
    }

    /// The same metal, brushed straight along a direction.
    pub fn brushed_along(self, direction: Vec3) -> Self {
        Material { brushed: Some(Brushed { direction: Grain::Along(direction), strength: 0.75, size: 0.12 }), ..self }
    }

    /// The same metal, turned on a lathe around an axis: a point on it and its direction.
    pub fn turned_around(self, point: Vec3, axis: Vec3) -> Self {
        Material { brushed: Some(Brushed { direction: Grain::Around(point, axis), strength: 0.7, size: 0.15 }), ..self }
    }

    /// Machined steel.
    pub fn steel() -> Self {
        Self::metal([0.56, 0.57, 0.58], 0.28)
    }
    /// Polished stainless steel.
    pub fn steel_polished() -> Self {
        Self::metal([0.60, 0.59, 0.57], 0.06)
    }
    /// Brushed stainless steel, along x.
    pub fn steel_brushed() -> Self {
        Self::metal([0.60, 0.59, 0.57], 0.3).brushed_along([1.0, 0.0, 0.0])
    }
    /// Turned steel around z.
    pub fn steel_turned() -> Self {
        Self::steel().turned_around([0.0; 3], Z)
    }
    /// Steel with a black oxide finish, as screws have.
    pub fn steel_black() -> Self {
        Material { metal: 0.6, refraction: 1.8, ..Self::metal([0.028, 0.029, 0.032], 0.36) }
    }
    /// Galvanised or zinc-plated.
    pub fn zinc() -> Self {
        Self::metal([0.62, 0.64, 0.67], 0.34)
    }
    pub fn cast_iron() -> Self {
        let bump = Bump { kind: BumpKind::Grain, size: 0.9, height: 0.07 };
        Material { bump: Some(bump), metal: 0.85, ..Self::metal([0.17, 0.17, 0.175], 0.55) }
    }
    /// Milled aluminium.
    pub fn aluminium() -> Self {
        Self::metal([0.85, 0.855, 0.86], 0.27)
    }
    /// Brushed aluminium, along x.
    pub fn aluminium_brushed() -> Self {
        Self::metal([0.85, 0.855, 0.86], 0.32).brushed_along([1.0, 0.0, 0.0])
    }
    /// Sandblasted and anodised without colour.
    pub fn aluminium_blasted() -> Self {
        let bump = Bump { kind: BumpKind::Grain, size: 0.12, height: 0.006 };
        Material { bump: Some(bump), ..Self::metal([0.72, 0.725, 0.735], 0.42) }
    }
    /// Sandblasted and anodised in a colour: the dye lies in a clear layer on the metal.
    pub fn aluminium_anodised(color: [f64; 3]) -> Self {
        let bump = Bump { kind: BumpKind::Grain, size: 0.12, height: 0.005 };
        Material { bump: Some(bump), coat: 0.35, coat_roughness: 0.3, ..Self::metal(color, 0.38) }
    }
    pub fn brass() -> Self {
        Self::metal([0.89, 0.67, 0.31], 0.2)
    }
    pub fn copper() -> Self {
        Self::metal([0.93, 0.53, 0.38], 0.2)
    }
    pub fn bronze() -> Self {
        Self::metal([0.71, 0.48, 0.27], 0.3)
    }
    pub fn titanium() -> Self {
        Self::metal([0.54, 0.50, 0.46], 0.33)
    }
    pub fn chrome() -> Self {
        Self::metal([0.65, 0.685, 0.70], 0.03)
    }
    pub fn gold() -> Self {
        Self::metal([1.0, 0.77, 0.34], 0.12)
    }
}

/// Everything else.
impl Material {
    /// Moulded plastic with a silky surface.
    pub fn plastic(color: [f64; 3]) -> Self {
        Material { color, roughness: 0.34, ..Default::default() }
    }
    pub fn plastic_glossy(color: [f64; 3]) -> Self {
        Material { color, roughness: 0.08, ..Default::default() }
    }
    /// Moulded plastic with a fine texture, as housings and handles have.
    pub fn plastic_textured(color: [f64; 3]) -> Self {
        let bump = Bump { kind: BumpKind::Grain, size: 0.35, height: 0.018 };
        Material { color, roughness: 0.45, bump: Some(bump), ..Default::default() }
    }
    /// From a 3D printer that lays 0.2 mm on 0.2 mm along z.
    pub fn plastic_printed(color: [f64; 3]) -> Self {
        let bump = Bump { kind: BumpKind::Layers(Z), size: 0.2, height: 0.04 };
        Material { color, roughness: 0.38, bump: Some(bump), ..Default::default() }
    }
    /// Glossy paint under clear lacquer.
    pub fn paint(color: [f64; 3]) -> Self {
        let bump = Bump { kind: BumpKind::Waves, size: 2.5, height: 0.0012 };
        Material { color, roughness: 0.4, coat: 1.0, coat_roughness: 0.02, bump: Some(bump), ..Default::default() }
    }
    /// Powder coating, half matt.
    pub fn powder_coat(color: [f64; 3]) -> Self {
        let bump = Bump { kind: BumpKind::Waves, size: 0.8, height: 0.012 };
        Material { color, roughness: 0.42, bump: Some(bump), ..Default::default() }
    }
    pub fn rubber() -> Self {
        let bump = Bump { kind: BumpKind::Grain, size: 0.25, height: 0.012 };
        Material { color: [0.021, 0.021, 0.022], roughness: 0.62, bump: Some(bump), ..Default::default() }
    }
    pub fn glass() -> Self {
        Material { color: [0.985, 0.995, 0.99], roughness: 0.0, glass: 1.0, refraction: 1.52, ..Default::default() }
    }
    pub fn glass_frosted() -> Self {
        Material { roughness: 0.32, ..Self::glass() }
    }
    /// Clear plastic in a colour.
    pub fn acrylic(color: [f64; 3]) -> Self {
        Material { color, roughness: 0.0, glass: 1.0, refraction: 1.49, ..Default::default() }
    }
    /// The grain runs along x.
    pub fn oak() -> Self {
        let wood = Wood { dark: [0.235, 0.125, 0.052], along: [1.0, 0.0, 0.0], ring: 4.5 };
        Material { color: [0.44, 0.27, 0.13], roughness: 0.42, wood: Some(wood), ..Default::default() }
    }
    /// The grain runs along x.
    pub fn walnut() -> Self {
        let wood = Wood { dark: [0.036, 0.019, 0.010], along: [1.0, 0.0, 0.0], ring: 6.0 };
        Material { color: [0.115, 0.059, 0.031], roughness: 0.38, wood: Some(wood), ..Default::default() }
    }

    /// Carbon fibre under clear lacquer: strands of 2 mm, two over and two under.
    pub fn carbon_fibre() -> Self {
        let weave = Weave { kind: WeaveKind::Twill, size: 2.0, shine: 0.8 };
        let weave = Some(weave);
        Material { color: [0.042, 0.043, 0.046], metal: 0.85, roughness: 0.3, coat: 1.0, coat_roughness: 0.015, weave, ..Default::default() }
    }
    pub fn leather(color: [f64; 3]) -> Self {
        let bump = Bump { kind: BumpKind::Leather, size: 0.9, height: 0.06 };
        Material { color, roughness: 0.46, bump: Some(bump), ..Default::default() }
    }
    /// Woven cloth with threads of 0.6 mm.
    pub fn fabric(color: [f64; 3]) -> Self {
        let weave = Weave { kind: WeaveKind::Plain, size: 0.6, shine: 0.0 };
        Material { color, roughness: 0.9, fuzz: 0.35, weave: Some(weave), ..Default::default() }
    }

    /// The same, with edges rounded by this radius in millimetres.
    pub fn with_rounded_edges(self, radius: f64) -> Self {
        Material { rounded_edges: radius, ..self }
    }

    /// All ready materials with their names, for a list to choose from. Those that take a colour have one as an example.
    pub fn ready() -> Vec<(&'static str, Material)> {
        vec![
            ("Steel", Self::steel()),
            ("Steel, polished", Self::steel_polished()),
            ("Steel, brushed", Self::steel_brushed()),
            ("Steel, turned", Self::steel_turned()),
            ("Steel, black oxide", Self::steel_black()),
            ("Zinc", Self::zinc()),
            ("Cast iron", Self::cast_iron()),
            ("Aluminium", Self::aluminium()),
            ("Aluminium, brushed", Self::aluminium_brushed()),
            ("Aluminium, blasted", Self::aluminium_blasted()),
            ("Aluminium, anodised black", Self::aluminium_anodised([0.03, 0.031, 0.034])),
            ("Aluminium, anodised blue", Self::aluminium_anodised([0.03, 0.12, 0.42])),
            ("Aluminium, anodised red", Self::aluminium_anodised([0.45, 0.025, 0.03])),
            ("Brass", Self::brass()),
            ("Copper", Self::copper()),
            ("Bronze", Self::bronze()),
            ("Titanium", Self::titanium()),
            ("Chrome", Self::chrome()),
            ("Gold", Self::gold()),
            ("Plastic, white", Self::plastic([0.75, 0.75, 0.74])),
            ("Plastic, black", Self::plastic([0.022, 0.022, 0.024])),
            ("Plastic, orange", Self::plastic([0.80, 0.16, 0.02])),
            ("Plastic, glossy", Self::plastic_glossy([0.70, 0.02, 0.02])),
            ("Plastic, textured", Self::plastic_textured([0.06, 0.063, 0.07])),
            ("Plastic, 3D print", Self::plastic_printed([0.10, 0.28, 0.42])),
            ("Paint", Self::paint([0.55, 0.012, 0.012])),
            ("Powder coat", Self::powder_coat([0.05, 0.12, 0.09])),
            ("Rubber", Self::rubber()),
            ("Glass", Self::glass()),
            ("Glass, frosted", Self::glass_frosted()),
            ("Acrylic", Self::acrylic([0.95, 0.35, 0.10])),
            ("Oak", Self::oak()),
            ("Walnut", Self::walnut()),
            ("Carbon fibre", Self::carbon_fibre()),
            ("Leather", Self::leather([0.16, 0.055, 0.022])),
            ("Fabric", Self::fabric([0.055, 0.085, 0.14])),
        ]
    }

    pub(crate) fn check(&self) -> Result<()> {
        color("the colour of a material", self.color, 1.0)?;
        color("the colour of a glow", self.glow, 1.0)?;
        for (what, value) in [
            ("metal", self.metal),
            ("roughness", self.roughness),
            ("clear coat", self.coat),
            ("roughness of the clear coat", self.coat_roughness),
            ("glass", self.glass),
            ("fuzz", self.fuzz),
        ] {
            within(what, value, 0.0, 1.0)?;
        }
        within("index of refraction", self.refraction, 1.0, 4.0)?;
        within("glow", self.glow_strength, 0.0, 1e6)?;
        within("radius of the edges", self.rounded_edges, 0.0, 1e6)?;
        if let Some(brushed) = &self.brushed {
            within("strength of the brushing", brushed.strength, 0.0, 1.0)?;
            within("distance of the scratches", brushed.size, 1e-4, 1e6)?;
            match brushed.direction {
                Grain::Along(direction) => check_direction("the brushing", direction)?,
                Grain::Around(point, axis) => {
                    crate::error::finite("the axis of the brushing", &point)?;
                    check_direction("the axis of the brushing", axis)?;
                }
            }
        }
        if let Some(bump) = &self.bump {
            within("size of the bumps", bump.size, 1e-4, 1e6)?;
            within("height of the bumps", bump.height, 0.0, 1e6)?;
            if let BumpKind::Layers(direction) = bump.kind {
                check_direction("the layers", direction)?;
            }
        }
        if let Some(weave) = &self.weave {
            within("width of a strand", weave.size, 1e-3, 1e6)?;
            within("shine of the strands", weave.shine, 0.0, 1.0)?;
        }
        if let Some(wood) = &self.wood {
            color("the dark colour of wood", wood.dark, 1.0)?;
            within("width of a ring", wood.ring, 1e-3, 1e6)?;
            check_direction("the wood", wood.along)?;
        }
        Ok(())
    }
}

pub(crate) fn check_direction(what: &str, direction: Vec3) -> Result<()> {
    crate::error::finite(what, &direction)?;
    match unit(direction) {
        Some(_) => Ok(()),
        None => Err(Error::Number(format!("{what} has no direction"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_materials_are_right_and_different() {
        let ready = Material::ready();
        for (i, (name, material)) in ready.iter().enumerate() {
            material.check().unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(ready[..i].iter().all(|(n, m)| n != name && m != material), "{name} is there twice");
        }
    }

    #[test]
    fn colours_of_a_picker() {
        assert_eq!(srgb(0, 255, 0), [0.0, 1.0, 0.0]);
        assert!((srgb(188, 0, 0)[0] - 0.5029).abs() < 1e-4);
        assert!((srgb(5, 0, 0)[0] - 5.0 / 255.0 / 12.92).abs() < 1e-12);
    }

    #[test]
    fn wrong_numbers_are_refused() {
        let ok = Material::default();
        let wrong = [
            Material { color: [f64::NAN, 0.0, 0.0], ..ok.clone() },
            Material { color: [1.5, 0.0, 0.0], ..ok.clone() },
            Material { metal: -0.1, ..ok.clone() },
            Material { roughness: f64::INFINITY, ..ok.clone() },
            Material { refraction: 0.5, ..ok.clone() },
            Material { glow_strength: -1.0, ..ok.clone() },
            Material { bump: Some(Bump { kind: BumpKind::Layers([0.0; 3]), size: 1.0, height: 1.0 }), ..ok.clone() },
            Material { bump: Some(Bump { kind: BumpKind::Grain, size: 0.0, height: 1.0 }), ..ok.clone() },
            ok.clone().brushed_along([0.0; 3]),
            ok.clone().turned_around([f64::NAN; 3], Z),
            ok.clone().with_rounded_edges(-1.0),
            Material { fuzz: 1.5, ..ok.clone() },
            Material { weave: Some(Weave { kind: WeaveKind::Plain, size: 0.0, shine: 0.0 }), ..ok.clone() },
        ];
        for material in wrong {
            assert!(material.check().is_err(), "{material:?}");
        }
    }
}
