//! The copper on paper or film, for boards that are etched at home.

use crate::{Color, Page, pages};
use ecad_board::{Board, Layer};
use ecad_geom::Nm;
use ecad_scene::{MARKS, Scene, Surface, TABLE};

/// How a board is printed for etching.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Etching {
    /// The copper is left clear and all around it is black, for film that gets hard in light.
    pub is_negative: bool,
    /// How wide the white point in the middle of each hole is, where the drill starts by itself. Without it
    /// holes have their real size.
    pub mark: Option<Nm>,
}

impl Default for Etching {
    fn default() -> Etching {
        Etching { is_negative: false, mark: Some(300_000) }
    }
}

/// The sides of a board with copper on them, ready to become pages with [`etching_page`].
pub fn etching(board: &Board, how: Etching) -> Vec<(Layer, Scene)> {
    let scene = ecad_scene::build(board);
    let has = |l: &Layer| scene.sheet(Surface::Layer(*l)).is_some_and(|s| !s.bars.is_empty() || !s.indices.is_empty());
    let sides = [Layer::F_CU, Layer::B_CU].into_iter().filter(has);
    sides.map(|l| (l, ecad_scene::build_etching(&scene, l, how.mark))).collect()
}

/// Mirrored where it has to be: the ink comes to lie on the copper.
pub fn etching_page((side, scene): &(Layer, Scene), how: Etching) -> Page<'_> {
    const BLACK: Color = [0.0, 0.0, 0.0, 1.0];
    const WHITE: Color = [1.0; 4];
    let (copper, around) = if how.is_negative { (WHITE, BLACK) } else { (BLACK, WHITE) };
    let edge = Surface::Layer(Layer::EDGE);
    let holes = [(Surface::PlatedHoles, around), (Surface::BareHoles, around)];
    let ground = how.is_negative.then_some((TABLE, BLACK));
    let drawn = [(Surface::Layer(*side), copper), (edge, copper), (MARKS, copper)];
    Page {
        scene,
        paints: ground.into_iter().chain(drawn).chain(holes).collect(),
        paper: None,
        area: pages::around(scene.bounds, 1.0),
        scale: 1.0,
        flipped: *side == Layer::F_CU,
        title: if *side == Layer::F_CU { "Front".to_owned() } else { "Back".to_owned() },
        depth: 0,
        words: Vec::new(),
        links: Vec::new(),
        frame: None,
    }
}
