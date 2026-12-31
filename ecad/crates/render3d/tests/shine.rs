//! Lamps and displays of a board that runs shine where they are, and only on their side. Needs something that draws.

use ecad_board::Board;
use ecad_library::Places;
use ecad_render3d::glam::Vec2;
use ecad_render3d::{Camera, Coat, Glass, Lamp, Renderer, Show};
use ecad_space::{Finder, Space};
use std::path::Path;

const SIZE: (u32, u32) = (200, 100);
const BOARD: &str = r#"(kicad_pcb (version 20260206) (generator "test")
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user))
    (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts")))"#;

/// Red, green and blue in the middle of the left half, close beside it, and in the four quarters of the right half.
fn seen(renderer: &mut Renderer, is_behind: bool) -> [[i32; 3]; 6] {
    let camera = Camera { is_flat: true, ..Camera::default() };
    let mut camera = if is_behind { camera.flipped() } else { camera };
    let [min, max] = renderer.bounds();
    camera.fit(min, max, Vec2::new(SIZE.0 as f32, SIZE.1 as f32));
    let pixels = renderer.image(&camera, SIZE, &Show::default()).unwrap();
    [(50, 50), (50, 68), (134, 34), (166, 34), (134, 66), (166, 66)].map(|(x, y)| {
        let at = ((y * SIZE.0 + x) * 4) as usize;
        [0, 1, 2].map(|i| i32::from(pixels[at + i]))
    })
}

#[test]
fn lamps_and_displays_shine_on_their_side_only() {
    let mut renderer = match Renderer::headless() {
        Ok((renderer, _)) => renderer,
        Err(e) => return eprintln!("not checked, as nothing draws here: {e:?}"),
    };
    let board = Board::parse(BOARD.to_owned()).unwrap();
    let space = Space::new(&board, &mut Finder::new(Places::of_user(Path::new("."))));
    renderer.set_board(&ecad_scene::build(&board), &space);
    let [min, max] = renderer.bounds();
    let (dark, behind) = (seen(&mut renderer, false), seen(&mut renderer, true));

    let (left, right, y) = (min.x * 0.5, max.x * 0.5, (min.y + max.y) / 2.0);
    let lamp = Lamp { at: [left, y, max.z], up: 1.0, radius: 2.0, color: [1.0, 0.0, 0.0], bright: 1.0 };
    let colors: [[u8; 3]; 4] = [[220, 40, 40], [40, 200, 60], [40, 60, 220], [240, 240, 240]];
    let dots: Vec<u8> = colors.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect();
    let corner = |a: f32, b: f32| [right + a * 5.0, y + b * 5.0, max.z];
    let corners = [corner(-1.0, 1.0), corner(1.0, 1.0), corner(-1.0, -1.0), corner(1.0, -1.0)];
    renderer.shine(0, &[lamp], &[Glass { corners, picture: Coat { width: 2, height: 2, dots: &dots } }]);
    let lit = seen(&mut renderer, false);
    assert!(lit[0][0] > 240, "the lamp is {:?}", lit[0]);
    // It lights up the board beside it, in its own colour.
    assert!(lit[1][0] > dark[1][0] + 25 && lit[1][0] - dark[1][0] > 2 * (lit[1][2] - dark[1][2]), "{:?}, before {:?}", lit[1], dark[1]);
    for (seen, wanted) in lit[2..].iter().zip(colors) {
        let far = (0..3).map(|i| (seen[i] - i32::from(wanted[i])).abs()).max().unwrap();
        assert!(far <= 6, "{seen:?} in place of {wanted:?}");
    }
    // Nothing of it comes through the board.
    assert_eq!(seen(&mut renderer, true), behind);

    renderer.shine(0, &[], &[]);
    assert_eq!(seen(&mut renderer, false), dark);
}
