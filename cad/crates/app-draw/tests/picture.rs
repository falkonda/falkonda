//! Draws real pictures without a window and looks at their pixels. `SHOT=folder` keeps them.
use app_draw::{Behind, Draw, Gpu, Power, Size};
use app_stage::{Bent, Cut, EdgeLine, Item, Look, Mesh, Mode, Scene, Skins, Surface, Tris, corner};
use app_ui::font::{Fonts, Type};
use app_ui::geom::{Color, pt, rect, rgb, rgba};
use app_ui::scene::{Brush, Icons, Inks, Quad, Studio};
use kern_math::{Point3, Vec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// A round plate with a hole: faces top, bottom, outside, inside.
fn washer(r: f64, hole: f64, h: f64, n: u32) -> Mesh {
    let (mut v, mut tri, mut edges) = (vec![], vec![], vec![]);
    let at = |i: u32, r: f64, z: f64| { let a = i as f64 / n as f64 * TAU; Point3::new(a.cos() * r, a.sin() * r, z) };
    let mut band = |a: &dyn Fn(u32) -> Point3, b: &dyn Fn(u32) -> Point3, d: &dyn Fn(u32) -> Vec3, face: u32| {
        let i = v.len() as u32;
        for k in 0..=n { v.push(corner(a(k), d(k), face)); v.push(corner(b(k), d(k), face)); }
        for k in 0..n { let j = i + k * 2; tri.extend([[j, j + 2, j + 1], [j + 1, j + 2, j + 3]]); }
    };
    band(&|k| at(k, r, h), &|k| at(k, hole, h), &|_| Vec3::Z, 0);
    band(&|k| at(k, hole, 0.0), &|k| at(k, r, 0.0), &|_| -Vec3::Z, 1);
    band(&|k| at(k, r, 0.0), &|k| at(k, r, h), &|k| at(k, 1.0, 0.0), 2);
    band(&|k| at(k, hole, h), &|k| at(k, hole, 0.0), &|k| -at(k, 1.0, 0.0), 3);
    for (q, z, f) in [(r, h, [0, 2]), (r, 0.0, [1, 2]), (hole, h, [0, 3]), (hole, 0.0, [1, 3])] { edges.push(EdgeLine { pts: (0..=n).map(|k| at(k, q, z)).collect(), sharp: true, faces: f }); }
    Mesh::new(v, tri, 4, edges)
}

fn studio() -> Studio {
    let names: &[&str] = &["Ubuntu Sans", "Noto Sans", "DejaVu Sans", "Segoe UI"];
    Studio::new(Fonts::new(&[], names, &["JetBrainsMono Nerd Font", "DejaVu Sans Mono", "Consolas"]), Icons::parse(include_str!("../../app/assets/icons.txt")).unwrap())
}

fn keep(name: &str, s: Size, px: &[u8]) {
    let Ok(dir) = std::env::var("SHOT") else { return };
    let mut e = png::Encoder::new(std::fs::File::create(format!("{dir}/{name}.png")).unwrap(), s.w, s.h);
    e.set_color(png::ColorType::Rgba);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

/// A computer without a graphics card cannot run these; that is said, not hidden.
fn card() -> Option<Draw> { card_for(wgpu::TextureFormat::Rgba8Unorm) }
fn card_for(format: wgpu::TextureFormat) -> Option<Draw> {
    match Gpu::alone(if std::env::var("THRIFTY").is_ok() { Power::Thrifty } else { Power::Fast }) {
        Ok(g) => { eprintln!("on {} ({}, {})", g.card.name, g.card.kind, g.card.driver); Some(Draw::new(g, format)) }
        Err(e) => { eprintln!("not checked: {e:?}"); None }
    }
}

/// Most windows keep blue first. What is read back has red first either way, or saved pictures get the wrong colours.
#[test]
fn a_picture_looks_the_same_from_every_window() {
    let s = Size { w: 64, h: 64 };
    let mut got = vec![];
    for f in [wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Bgra8Unorm] {
        let Some(mut d) = card_for(f) else { return };
        let (mut st, mut q) = (studio(), vec![]);
        Brush::new(&mut q, &mut st, 1.0).fill(rect(0.0, 0.0, 64.0, 64.0), 0.0, rgb(0x2b3bdb));
        got.push(d.picture(s, &q, &mut st.atlas, Behind::Nothing).unwrap());
    }
    assert_eq!(got[0][..4], [0x2b, 0x3b, 0xdb, 255]);
    assert!(got[0] == got[1]);
}

/// Outside the round corners of the window the desktop shows, not black.
#[test]
fn round_corners_let_the_desktop_through() {
    let Some(mut d) = card() else { return };
    let (s, mut st, mut q) = (Size { w: 64, h: 64 }, studio(), vec![]);
    Brush::new(&mut q, &mut st, 1.0).fill(rect(0.0, 0.0, 64.0, 64.0), 12.0, rgb(0xeaebeb));
    let px = d.picture(s, &q, &mut st.atlas, Behind::Nothing).unwrap();
    assert_eq!(px[..4], [0; 4]);
    assert_eq!(px[(32 * 64 + 32) * 4..][..4], [0xea, 0xeb, 0xeb, 255]);
}

/// Every way a part can be shown is drawn once: a drawing step that does not fit the picture ends the program.
#[test]
fn every_way_of_showing_a_part_can_be_drawn() {
    let Some(mut d) = card() else { return };
    let mut st = studio();
    let s = Size { w: 640, h: 480 };
    let mut shot = |name: &str, change: &dyn Fn(&mut Scene)| {
        let mut scene = Scene::default();
        let mesh = Arc::new(washer(40.0, 18.0, 14.0, 96));
        scene.items.push(Item::new(mesh.clone()));
        scene.items.push(Item::new(mesh));
        scene.items[1].visible = false;
        scene.cam = scene.cam.fit(scene.bounds(), 640.0, 480.0, [0.0; 4], 1.28);
        change(&mut scene);
        let mut q: Vec<Quad> = vec![];
        Brush::new(&mut q, &mut st, 1.0).stage(rect(0.0, 0.0, 640.0, 480.0), 0.0);
        let px = d.picture(s, &q, &mut st.atlas, Behind::Scene(&scene, s, true)).unwrap();
        keep(&format!("way-{name}"), s, &px);
        let e = scene.eye(640.0, 480.0);
        // the brightest and the darkest spot around a place in space
        let look = move |p: Point3| {
            let (x, y, _) = e.project(p);
            let mut r = (0u8, 255u8);
            for dy in -9i32..=9 { for dx in -9i32..=9 { let i = (((y as i32 + dy) * 640 + x as i32 + dx) * 4) as usize; r = (r.0.max(px[i]), r.1.min(px[i])); } }
            r
        };
        look
    };
    let (ring, hole) = (Point3::new(29.0, 0.0, 7.0), Point3::new(0.0, 0.0, 0.0));
    let cut = |n: Vec3, d: f64| move |s: &mut Scene| s.cut = Some(Cut { n, d });
    // cut open: the ring shows a light face with dark hatching, the hole stays a hole
    let at = shot("cut", &cut(Vec3::Z, 7.0));
    let (light, dark) = at(ring);
    assert!(light >= 248 && dark < 170, "the cut face is hatched: {light} {dark}");
    let (light, dark) = at(hole);
    assert!(light - dark < 12, "the hole is not closed by the cut: {light} {dark}");
    let whole = shot("whole", &|_| {});
    assert_ne!(at(ring), whole(ring));
    let at = shot("cut-upright", &cut(-Vec3::Y, 0.0));
    assert!(at(ring).0 >= 248 && at(ring).1 < 170, "{:?}", at(ring));
    // two parts through one plane: each is closed by itself
    let at = shot("cut-two", &|s| { s.cut = Some(Cut { n: Vec3::Z, d: 7.0 }); s.items[1].visible = true; });
    assert!(at(ring).0 >= 248, "{:?}", at(ring));
    for m in [Mode::Glass, Mode::Stripes, Mode::Lines, Mode::Draft, Mode::Values] {
        let at = shot(&format!("{m:?}"), &move |s| s.mode = m);
        if m != Mode::Values { assert_ne!(at(ring), whole(ring), "{m:?} looks like the usual picture"); }
        let _ = shot(&format!("{m:?}-cut"), &move |s| { s.mode = m; s.cut = Some(Cut { n: Vec3::Z, d: 7.0 }); });
    }
    let _ = shot("fading", &|s| { s.items[0].alpha = 0.4; s.items[0].hidden = 0.5; s.items[1].visible = true; s.items[1].alpha = 0.7; });
    let _ = shot("fading-cut", &|s| { s.items[0].alpha = 0.4; s.cut = Some(Cut { n: Vec3::X, d: 0.0 }); });
    let _ = shot("bare", &|s| { (s.floor, s.edges) = (false, false); });
    let _ = shot("empty", &|s| s.items.clear());
    let _ = shot("empty-cut", &|s| { s.items.clear(); s.cut = Some(Cut { n: Vec3::Z, d: 7.0 }); });
    let sheet = |z: f32, top| Tris { v: [[-50.0, -50.0], [50.0, -50.0], [50.0, 50.0]].map(|[x, y]| [x, y, z, 0.17, 0.23, 0.86, 0.3]).to_vec(), top };
    let _ = shot("sheets", &|s| s.tris = vec![sheet(20.0, true), sheet(-5.0, false), sheet(7.0, false)]);
}

/// Reflection lines are fixed to the part. Zebra stripes hang in the room, so they wander over it.
#[test]
fn reflection_lines_stay_while_the_part_turns() {
    let Some(mut d) = card() else { return };
    let mut st = studio();
    let s = Size { w: 640, h: 480 };
    let places: Vec<(Point3, Vec3)> = (0..360).map(|i| { let a = f64::from(i).to_radians(); (Point3::new(a.cos() * 40.0, a.sin() * 40.0, 7.0), Vec3::new(a.cos(), a.sin(), 0.0)) }).collect();
    let mut look = |mode: Mode, turn: f64| -> Vec<Option<bool>> {
        let mut scene = Scene { mode, ..Default::default() };
        scene.items.push(Item::new(Arc::new(washer(40.0, 18.0, 14.0, 360))));
        scene.cam.yaw += turn;
        scene.cam = scene.cam.fit(scene.bounds(), 640.0, 480.0, [0.0; 4], 1.28);
        let mut q: Vec<Quad> = vec![];
        Brush::new(&mut q, &mut st, 1.0).stage(rect(0.0, 0.0, 640.0, 480.0), 0.0);
        let px = d.picture(s, &q, &mut st.atlas, Behind::Scene(&scene, s, true)).unwrap();
        keep(&format!("lines-{mode:?}-{turn}"), s, &px);
        let e = scene.eye(640.0, 480.0);
        places.iter().map(|(p, n)| {
            if n.dot(e.at - *p) / (e.at - *p).norm() < 0.25 { return None; }
            let (x, y, _) = e.project(*p);
            let mut r = (0u8, 255u8);
            for dy in -1i32..=1 { for dx in -1i32..=1 { let i = (((y.round() as i32 + dy) * 640 + x.round() as i32 + dx) * 4) as usize; r = (r.0.max(px[i]), r.1.min(px[i])); } }
            // not where one stripe ends
            (r.0 - r.1 < 40).then_some(r.1 > 128)
        }).collect()
    };
    for (mode, stays) in [(Mode::Lines, true), (Mode::Stripes, false)] {
        let (a, b) = (look(mode, 0.0), look(mode, 0.35));
        let both: Vec<(bool, bool)> = a.iter().zip(&b).filter_map(|(a, b)| Some(((*a)?, (*b)?))).collect();
        let (n, moved) = (both.len(), both.iter().filter(|(a, b)| a != b).count());
        println!("{mode:?}: {n} places, {moved} changed");
        assert!(n > 50 && both.iter().any(|x| x.0) && both.iter().any(|x| !x.0));
        assert!(if stays { moved == 0 } else { moved * 5 > n }, "{mode:?}: {moved} of {n}");
    }
}

#[test]
fn boxes_letters_and_the_stage() {
    let Some(mut d) = card() else { return };
    let mut st = studio();
    let s = Size { w: 1200, h: 760 };
    for dark in [false, true] {
        let mut scene = Scene { look: if dark { Look::DARK } else { Look::LIGHT }, ..Scene::default() };
        let mut i = Item::new(Arc::new(washer(40.0, 18.0, 14.0, 96)));
        i.faces.set([(3, [0.17, 0.23, 0.86, 1.0])], true);
        i.edges.set([(2, [0.17, 0.23, 0.86, 1.0])], true);
        scene.items.push(i);
        let inner = Size { w: 800, h: 640 };
        scene.cam = scene.cam.fit(scene.bounds(), inner.w as f64, inner.h as f64, [0.0; 4], 1.28);
        let mut q: Vec<Quad> = vec![];
        let (case, ink, float) = if dark { (rgb(0x27292c), rgb(0xf0f1f3), rgb(0x303337)) } else { (rgb(0xeaebeb), rgb(0x15191d), rgb(0xfbfbfa)) };
        {
            let mut b = Brush::new(&mut q, &mut st, 1.0);
            b.fill(rect(0.0, 0.0, 1200.0, 760.0), 0.0, case);
            b.stage(rect(280.0, 60.0, 800.0, 640.0), 11.0);
            b.shadow(rect(40.0, 90.0, 200.0, 120.0), 11.0, pt(0.0, 14.0), 38.0, rgba(18, 24, 30, 0.16));
            b.panel(rect(40.0, 90.0, 200.0, 120.0), 11.0, float, 1.0, rgba(18, 24, 30, 0.16));
            let t = Type::new(15.0);
            for (n, (w, text)) in [(400, "Upper link, 150 mm"), (600, "Round 3 mm"), (500, "⌀35 × 10")].into_iter().enumerate() { let l = b.studio.fonts.line(text, t.weight(w)); b.text(pt(56.0, 124.0 + n as f32 * 26.0), &l, t.weight(w), ink); }
            for (n, name) in ["sketch", "extrude", "hole", "round", "pocket"].iter().enumerate() { b.icon(name, pt(40.0 + n as f32 * 44.0, 240.0), 23.0, 1.5, Inks { ink, new: rgb(0x2b3bdb), gone: rgb(0xd9480f) }); }
            b.line(pt(40.0, 300.0), pt(240.0, 320.0), 1.0, ink);
            b.triangle(pt(240.0, 320.0), pt(230.0, 316.0), pt(229.0, 322.0), ink);
            b.disc(pt(60.0, 350.0), 8.0, float, 2.5, rgb(0x2b3bdb));
        }
        let px = d.picture(s, &q, &mut st.atlas, Behind::Scene(&scene, inner, true)).unwrap();
        keep(if dark { "dark" } else { "light" }, s, &px);
        let at = |x: u32, y: u32| { let i = ((y * s.w + x) * 4) as usize; [px[i], px[i + 1], px[i + 2]] };
        let same = |a: [u8; 3], c: Color| a.iter().zip(c.0).all(|(a, c)| (*a as f32 - c * 255.0).abs() < 2.0);
        assert!(same(at(10, 10), case) && same(at(200, 200), float), "flat colours stay as they are");
        // the hole is looked into: its inside is blue
        let e = scene.eye(800.0, 640.0);
        let (x, y, _) = e.project(Point3::new(-18.0 * 0.5, 18.0 * 0.86, 10.0));
        let c = at(280 + x as u32, 60 + y as u32);
        assert!(c[2] > c[0].saturating_add(20), "the inside of the hole is blue: {c:?}");
        let (x, y, _) = e.project(Point3::new(29.0, 0.0, 14.0));
        let c = at(280 + x as u32, 60 + y as u32);
        assert!(c.iter().all(|v| *v > 90) && c[0].abs_diff(c[2]) < 24, "bare metal: {c:?}");
    }
}

/// A field of `n` by `n` washers, each made anew or all the same one in other places.
fn field(n: u32, same: bool) -> Scene {
    let mut s = Scene::default();
    let one = washer(4.0, 1.8, 2.0, 41);
    for k in 0..n * n {
        let t = kern_math::Transform::rotation(Point3::ZERO, Vec3::Z, k as f64).unwrap().then(&kern_math::Transform::translation(Vec3::new((k % n) as f64 * 10.0, (k / n) as f64 * 10.0, 0.0)));
        let m = one.moved(&t);
        let m = if same { m } else { Mesh::new(m.v.clone(), m.tri.clone(), m.faces, m.edges.clone()) };
        s.items.push(Item::new(Arc::new(m)));
    }
    s.items[1].faces.set([(0, [0.9, 0.1, 0.1, 1.0])], true);
    s.items[1].edges.set([(0, [0.1, 0.1, 0.9, 1.0])], true);
    s.cam = s.cam.fit(s.bounds(), 640.0, 480.0, [0.0; 4], 1.28);
    s
}
fn stage_of(d: &mut Draw, st: &mut Studio, scene: &Scene) -> Vec<u8> {
    let (s, mut q) = (Size { w: 640, h: 480 }, vec![]);
    Brush::new(&mut q, st, 1.0).stage(rect(0.0, 0.0, 640.0, 480.0), 0.0);
    d.picture(s, &q, &mut st.atlas, Behind::Scene(scene, s, true)).unwrap()
}
fn far(a: &[u8], b: &[u8]) -> usize { a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 24)).count() }

/// Equal parts are on the card once, and look as if each were there by itself.
#[test]
fn equal_parts_take_room_once() {
    let Some(mut d) = card() else { return };
    let mut st = studio();
    let apart = stage_of(&mut d, &mut st, &field(14, false));
    let much = d.held();
    d.forget(&Default::default());
    assert!(d.held() <= 2 << 20, "what is not needed goes, up to a block");
    let same = stage_of(&mut d, &mut st, &field(14, true));
    keep("field-apart", Size { w: 640, h: 480 }, &apart);
    keep("field-same", Size { w: 640, h: 480 }, &same);
    assert!(far(&apart, &same) < 60, "{} spots differ", far(&apart, &same));
    // a few large pages, not a page for each part
    assert!(d.held() <= 3 << 20 && much <= 8 << 20, "{} and {much}", d.held());
}

/// A card without room for everything ends in a simpler picture, never in the end of the program, and everything comes
/// back as soon as there is room again.
#[test]
fn a_full_card_draws_what_fits() {
    let Some(d) = card() else { return };
    let mut st = studio();
    let Draw { gpu, .. } = d;
    let mut d = Draw::new(gpu.at_most(6 << 20), wgpu::TextureFormat::Rgba8Unorm);
    let small = field(6, false);
    let good = stage_of(&mut d, &mut st, &small);
    assert_eq!(d.short(), 0);
    let full = stage_of(&mut d, &mut st, &field(40, false));
    keep("full", Size { w: 640, h: 480 }, &full);
    assert!(d.short() > 100, "{} things are drawn simpler", d.short());
    assert!(d.held() <= 6 << 20);
    let empty = stage_of(&mut d, &mut st, &Scene { cam: field(40, false).cam, ..Scene::default() });
    assert!(far(&full, &empty) > 60_000, "every part shows, if only as a block: {}", far(&full, &empty));
    d.forget(&small.items.iter().map(|i| i.mesh.kin.0).collect());
    let again = stage_of(&mut d, &mut st, &small);
    assert_eq!((d.short(), far(&good, &again)), (0, 0));
}

/// The card itself says that it is full: that is an answer, not a crash. A card made of software promises everything; `prlimit --as=8000000000` helps.
#[test]
fn more_than_there_is_can_be_asked_for() {
    let Some(d) = card() else { return };
    let much = wgpu::BufferDescriptor { label: None, size: d.gpu.device.limits().max_buffer_size & !3, usage: wgpu::BufferUsages::COPY_DST, mapped_at_creation: false };
    let all: Vec<_> = (0..4096).map_while(|_| d.gpu.buffer(&much)).collect();
    if all.len() == 4096 { eprintln!("not checked: this card promises more than there is"); return; }
    assert!(!d.gpu.was_full(), "whoever asks this way is told at once");
    let _ = d.gpu.device.create_buffer(&much);
    assert!(d.gpu.was_full() && !d.gpu.was_full() && !d.gpu.lost());
}

/// Of a long list of triangles only some stretches are drawn, as for a print that is not finished.
#[test]
fn a_thing_can_be_drawn_in_part() {
    let Some(mut d) = card() else { return };
    let (s, mut st) = (Size { w: 320, h: 240 }, studio());
    let whole = Arc::new(washer(20.0, 8.0, 10.0, 48));
    let n = whole.tri.len() as u32 * 3;
    let mut shot = |parts: Option<Vec<std::ops::Range<u32>>>| {
        let mut sc = Scene { floor: false, ..Scene::default() };
        sc.items.push(Item { parts, show_edges: false, shadow: false, ..Item::new(whole.clone()) });
        sc.cam = sc.cam.fit(sc.bounds(), 320.0, 240.0, [0.0; 4], 1.2);
        let mut q = vec![];
        Brush::new(&mut q, &mut st, 1.0).stage(rect(0.0, 0.0, 320.0, 240.0), 0.0);
        d.picture(s, &q, &mut st.atlas, Behind::Scene(&sc, s, true)).unwrap()
    };
    let (all, none) = (shot(None), shot(Some(vec![])));
    let off = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 6)).count();
    assert!(off(&all, &none) > 5000);
    // the upper face is the first eighth of the list, and both halves together are the whole again
    let top = off(&shot(Some(vec![0..n / 4])), &none);
    assert!(top > 1000 && top < off(&all, &none));
    assert_eq!(off(&shot(Some(vec![0..n / 2, n / 2..n])), &all), 0);
}

/// Many parts with colours, surfaces of single faces and bending: lists far longer than one row of the picture that holds them on old cards.
fn colourful() -> Scene {
    let mut s = Scene::default();
    for k in 0..16usize {
        let mut i = Item::new(Arc::new(washer(4.0, 1.8, 2.0, 90)));
        i.place = kern_math::Transform::translation(Vec3::new((k % 4) as f64 * 10.0, (k / 4) as f64 * 10.0, 0.0));
        let c = k as f32 / 15.0;
        i.faces.set([(k % 4, [c, 0.3, 1.0 - c, 1.0])], true);
        i.edges.set([((k + 1) % 4, [1.0 - c, 0.1, c, 1.0])], true);
        if k % 3 == 1 { i.skins = Skins::new((0..4).map(|f| (f != k % 4).then_some(Surface { color: [0.1, c, 0.2], metal: 0.2, rough: 0.7 })).collect()); }
        if k % 2 == 1 {
            let by = |p: Point3| { let w = (p.x / 4.0) as f32; [w.abs(), 0.0, 0.0, w * w * 2.0] };
            let b = Bent::new(i.mesh.v.iter().map(|c| by(Point3::new(c[0] as f64, c[1] as f64, c[2] as f64))).collect(), i.mesh.edges.iter().flat_map(|e| e.pts.iter().map(|p| by(*p))).collect());
            (i.bent, i.swell, i.mode) = (Some(Arc::new(b)), 1.0, if k % 4 == 1 { Mode::Values } else { Mode::Normal });
        }
        s.items.push(i);
    }
    s.cam = s.cam.fit(s.bounds(), 640.0, 480.0, [0.0; 4], 1.28);
    s
}

/// Cards with OpenGL 3.3 get their lists another way, and show the same.
#[test]
fn old_cards_show_the_same_colours_and_bending() {
    let mut got = vec![];
    for old in [false, true] {
        let Some(Draw { gpu, .. }) = card() else { return };
        let mut d = Draw::new(if old { gpu.as_bare() } else { gpu }, wgpu::TextureFormat::Rgba8Unorm);
        let (mut st, all) = (studio(), colourful());
        // few first, so that the lists have to grow
        let few = Scene { items: all.items[..2].to_vec(), cam: all.cam, ..Scene::default() };
        got.push([stage_of(&mut d, &mut st, &few), stage_of(&mut d, &mut st, &all), stage_of(&mut d, &mut st, &few)]);
        keep(if old { "colourful-old" } else { "colourful" }, Size { w: 640, h: 480 }, &got[old as usize][1]);
    }
    assert!(far(&got[0][0], &got[0][1]) > 10_000);
    assert!(got[0][0] == got[0][2]);
    // their lines are put together from other triangles, so the last digit may differ
    let most = [0, 1, 2].map(|k| got[0][k].iter().zip(&got[1][k]).map(|(a, b)| a.abs_diff(*b)).max().unwrap());
    assert!(most.iter().all(|m| *m <= 3), "colours differ by up to {most:?}");
}

/// What a picture of thousands of parts takes: first what this program does for it, then what the card does.
/// `MANY=10000 cargo test --release -p app-draw --test picture thousands -- --ignored --nocapture`
#[test]
#[ignore = "measures, and wants the computer for itself"]
fn thousands_of_parts() {
    let Some(mut d) = card() else { return };
    let n: usize = std::env::var("MANY").ok().and_then(|m| m.parse().ok()).unwrap_or(10_000);
    let mut st = studio();
    let shapes: Vec<Arc<Mesh>> = (0..60).map(|k| Arc::new(washer(3.0 + f64::from(k % 7) * 0.25, 1.0 + f64::from(k % 5) * 0.2, 2.0 + f64::from(k) * 0.05, 48))).collect();
    let mut s = Scene::default();
    let side = (n as f64).cbrt().ceil() as usize;
    for k in 0..n {
        let mut i = Item::new(shapes[k * 7 % 60].clone());
        i.place = kern_math::Transform::translation(Vec3::new((k % side) as f64, (k / side % side) as f64, (k / side / side) as f64) * 11.0);
        s.items.push(i);
    }
    let size = Size { w: 640, h: 480 };
    s.cam = s.cam.fit(s.bounds(), 640.0, 480.0, [0.0; 4], 1.28);
    let to = d.gpu.texture("to", size, 1, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
    let mut q = vec![];
    Brush::new(&mut q, &mut st, 1.0).stage(rect(0.0, 0.0, 640.0, 480.0), 0.0);
    for (what, cut) in [("turned", None), ("cut open", Some(app_stage::Cut { n: Vec3::X, d: side as f64 * 5.5 }))] {
        s.cut = cut;
        let (mut own, mut card) = (vec![], vec![]);
        for k in 0..8 {
            s.cam.yaw += 0.01;
            let t = std::time::Instant::now();
            d.frame(&to, size, &q, &mut st.atlas, Behind::Scene(&s, size, true));
            let a = t.elapsed().as_secs_f64() * 1e3;
            d.gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
            if k > 1 { own.push(a); card.push(t.elapsed().as_secs_f64() * 1e3 - a); }
        }
        own.sort_by(f64::total_cmp);
        card.sort_by(f64::total_cmp);
        println!("{n} parts {what}: {:.2} ms to order the picture, {:.1} ms until it is there", own[3], card[3]);
    }
}
