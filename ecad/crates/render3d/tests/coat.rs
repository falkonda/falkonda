//! Numbers in colours lie at the right place on the board, and can be read. Needs something that draws.

use ecad_board::Board;
use ecad_geom::Pt;
use ecad_library::Places;
use ecad_render3d::glam::Vec2;
use ecad_render3d::{Camera, Coat, Renderer, Show};
use ecad_space::{Finder, Space};
use std::path::Path;

const SIZE: (u32, u32) = (200, 100);
const BOARD: &str = r#"(kicad_pcb (version 20260206) (generator "test")
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user))
    (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts")))"#;

/// Red, green and blue in the four quarters: above left and right, below left and right.
fn quarters(renderer: &mut Renderer, is_behind: bool) -> [[i32; 3]; 4] {
    let camera = Camera { is_flat: true, ..Camera::default() };
    let mut camera = if is_behind { camera.flipped() } else { camera };
    let [min, max] = renderer.bounds();
    camera.fit(min, max, Vec2::new(SIZE.0 as f32, SIZE.1 as f32));
    let pixels = renderer.image(&camera, SIZE, &Show::default()).unwrap();
    [(1, 1), (3, 1), (1, 3), (3, 3)].map(|(x, y)| {
        let at = ((SIZE.1 * y / 4 * SIZE.0 + SIZE.0 * x / 4) * 4) as usize;
        [0, 1, 2].map(|i| i32::from(pixels[at + i]))
    })
}

#[test]
fn colours_lie_where_they_belong_and_can_be_read() {
    let mut renderer = match Renderer::headless() {
        Ok((renderer, _)) => renderer,
        Err(e) => return eprintln!("not checked, as nothing draws here: {e:?}"),
    };
    let board = Board::parse(BOARD.to_owned()).unwrap();
    let space = Space::new(&board, &mut Finder::new(Places::of_user(Path::new("."))));
    renderer.set_board(&ecad_scene::build(&board), &space);
    let own = quarters(&mut renderer, false);

    let colors: [[u8; 3]; 4] = [[196, 61, 12], [251, 176, 74], [36, 22, 26], [138, 33, 21]];
    let dots: Vec<u8> = colors.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect();
    let coat = || Coat { width: 2, height: 2, dots: &dots };
    let corners = [Pt { x: 0, y: 0 }, Pt { x: 40_000_000, y: 20_000_000 }].map(|p| space.at(p));
    renderer.coat(Some([coat(), coat()]), &[(0, corners)]);
    let is_near = |seen: [i32; 3], wanted: [u8; 3]| {
        let far = (0..3).map(|i| (seen[i] - i32::from(wanted[i])).abs()).max().unwrap();
        assert!(far <= 22, "{seen:?} in place of {wanted:?}");
    };
    let seen = quarters(&mut renderer, false);
    (0..4).for_each(|i| is_near(seen[i], colors[i]));
    // From behind, left is right.
    let seen = quarters(&mut renderer, true);
    [1, 0, 3, 2].into_iter().enumerate().for_each(|(i, k)| is_near(seen[i], colors[k]));

    renderer.coat(None, &[]);
    assert_eq!(quarters(&mut renderer, false), own);
}
