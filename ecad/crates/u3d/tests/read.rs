//! Reads such a file as the standard says a reader does (ECMA-363, annex A), with nothing from the code that writes
//! it, and looks if everything is there.

use ecad_board::Board;
use ecad_library::Places;
use ecad_space::{Finder, Place, Shelf, Space};
use ecad_u3d::{Model, Options, Written, model, write};
use std::collections::HashMap;
use std::io::Read;

const BLINKER: &str = include_str!("../../app/courses/blinker.kicad_pcb");

/// How a reader keeps count of what came: the first symbol says that a new one follows.
struct Count(Vec<u32>);

impl Count {
    fn add(&mut self, symbol: usize) {
        if symbol >= 0xFFFF {
            return;
        }
        if self.0.len() <= symbol {
            self.0.resize(symbol + 1, 0);
        }
        if self.0.iter().sum::<u32>() >= 0x1FFF {
            self.0.iter_mut().for_each(|c| *c /= 2);
            self.0[0] += 1;
        }
        self.0[symbol] += 1;
    }
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    low: u32,
    high: u32,
    underflow: usize,
}

impl Reader<'_> {
    fn new(data: &[u8]) -> Reader<'_> {
        Reader { data, at: 0, low: 0, high: 0xFFFF, underflow: 0 }
    }

    fn bit(&self, i: usize) -> u32 {
        u32::from(self.data.get(i / 8).copied().unwrap_or(0) >> (i % 8) & 1)
    }

    /// Finds the symbol whose share of the range holds the code: `(symbol, below, own)` comes from `find`.
    fn symbol(&mut self, total: u32, find: impl Fn(u32) -> (u32, u32, u32)) -> u32 {
        let mut code = self.bit(self.at);
        for i in 0..15 {
            code = code << 1 | self.bit(self.at + 1 + self.underflow + i);
        }
        let range = self.high + 1 - self.low;
        let (symbol, below, own) = find((total * (1 + code - self.low) - 1) / range);
        let mut high = (self.low + range * (below + own) / total).wrapping_sub(1);
        let mut low = self.low + range * below / total;
        let mut count = 0;
        while (low ^ high) & 0x8000 == 0 {
            low = (low & 0x7FFF) << 1;
            high = (high & 0x7FFF) << 1 | 1;
            count += 1;
        }
        if count > 0 {
            self.at += count + self.underflow;
            self.underflow = 0;
        }
        while low & 0x4000 != 0 && high & 0x4000 == 0 {
            low = (low & 0x3FFF) << 1;
            high = (high & 0x3FFF) << 1 | 0x8001;
            self.underflow += 1;
        }
        (self.low, self.high) = (low, high);
        symbol
    }

    fn u8(&mut self) -> u8 {
        (self.symbol(256, |f| (f, f, 1)) as u8).reverse_bits()
    }

    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }

    fn u32(&mut self) -> u32 {
        u32::from_le_bytes([self.u8(), self.u8(), self.u8(), self.u8()])
    }

    fn u32s<const N: usize>(&mut self) -> [u32; N] {
        std::array::from_fn(|_| self.u32())
    }

    fn floats<const N: usize>(&mut self) -> [f32; N] {
        std::array::from_fn(|_| f32::from_bits(self.u32()))
    }

    fn text(&mut self) -> String {
        let n = self.u16();
        String::from_utf8((0..n).map(|_| self.u8()).collect()).unwrap()
    }

    fn below(&mut self, limit: u32) -> u32 {
        if limit < 0x3FFF { self.symbol(limit, |f| (f, f, 1)) } else { self.u32() }
    }

    fn seen(&mut self, count: &mut Count) -> u32 {
        let total = count.0.iter().sum();
        let symbol = self.symbol(total, |f| {
            let mut below = 0;
            for (i, own) in count.0.iter().enumerate() {
                if f < below + own {
                    return (i as u32, below, *own);
                }
                below += own;
            }
            unreachable!()
        });
        count.add(symbol as usize);
        if symbol > 0 {
            return symbol - 1;
        }
        let v = self.u32();
        count.add(v as usize + 1);
        v
    }
}

fn blocks(mut data: &[u8]) -> Vec<(u32, &[u8])> {
    let mut out = Vec::new();
    while !data.is_empty() {
        let [kind, size, extra] = [0, 4, 8].map(|i| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()));
        assert_eq!(extra, 0);
        let end = 12 + size as usize;
        out.push((kind, &data[12..end]));
        assert!(data[end..end.next_multiple_of(4)].iter().all(|b| *b == 0));
        data = &data[end.next_multiple_of(4)..];
    }
    out
}

fn inner(data: &[u8]) -> (String, u32, Vec<(u32, &[u8])>) {
    let mut r = Reader::new(data);
    let (name, kind, extras) = (r.text(), r.u32(), r.u32());
    assert_eq!(extras, 0);
    let at = (2 + name.len() + 8).next_multiple_of(4);
    let count = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let all = blocks(&data[at + 4..]);
    assert_eq!(all.len(), count as usize);
    (name, kind, all)
}

#[derive(Default)]
struct Read3d {
    /// Name, name of what it hangs under, its place, the mesh, its colours.
    nodes: Vec<(String, String, [f32; 16], Option<String>, Vec<String>)>,
    /// Three corners with point and normal, and the number of the colour.
    meshes: HashMap<String, Vec<(u32, [[[f32; 3]; 2]; 3])>>,
    declared: HashMap<String, [u32; 3]>,
    materials: HashMap<String, [f32; 4]>,
    shaders: HashMap<String, String>,
}

fn hangs(r: &mut Reader) -> (String, [f32; 16]) {
    match r.u32() {
        0 => Default::default(),
        n => {
            assert_eq!(n, 1);
            (r.text(), r.floats())
        }
    }
}

fn read(data: &[u8]) -> Read3d {
    let mut out = Read3d::default();
    let all = blocks(data);
    let (kind, head) = all[0];
    assert_eq!(kind, 0x0044_3355);
    let [_, profile, declared, size, size_high, encoding] = Reader::new(head).u32s();
    assert_eq!([profile & !8, size_high, encoding], [0, 0, 106], "8 says that a scale follows");
    // KiCad does not count the eight bytes of the scale.
    assert!([0, profile as usize].contains(&(data.len() - size as usize)));
    let mut at = 0;
    for (kind, own) in all {
        let is_rest = kind == 0xFFFF_FF3B;
        assert_eq!(at + (profile as usize) >= declared as usize, is_rest);
        at += 12 + own.len().next_multiple_of(4);
        let mut r = Reader::new(own);
        match kind {
            0x0044_3355 => {}
            0xFFFF_FF21 => {
                let name = r.text();
                let (above, place) = hangs(&mut r);
                out.nodes.push((name, above, place, None, Vec::new()));
            }
            0xFFFF_FF14 => {
                let (name, of, all) = inner(own);
                if of == 0 && all[0].0 == 0xFFFF_FF21 {
                    for (kind, own) in all {
                        assert_eq!(kind, 0xFFFF_FF21);
                        let mut r = Reader::new(own);
                        let name = r.text();
                        let (above, place) = hangs(&mut r);
                        out.nodes.push((name, above, place, None, Vec::new()));
                    }
                    continue;
                }
                if of == 1 {
                    assert_eq!(all[0].0, 0xFFFF_FF31);
                    let mut r = Reader::new(all[0].1);
                    assert_eq!(r.text(), name);
                    let [chain, attributes, faces, points, normals, diffuse, specular, pictures, colors] = r.u32s();
                    assert_eq!([chain, attributes & !1, diffuse, specular, pictures], [0; 5], "1 says that there are no normals");
                    assert_eq!(attributes == 1, normals == 0);
                    (0..colors).for_each(|i| assert_eq!(r.u32s(), [0, 0, i]));
                    assert_eq!(r.u32s::<2>()[1], points);
                    out.declared.insert(name, [faces, points, normals]);
                    continue;
                }
                let mut r = Reader::new(all[0].1);
                assert_eq!((of, all[0].0), (0, 0xFFFF_FF22));
                let node = r.text();
                assert!(node == name || name == format!("n_{node}"), "KiCad names them so");
                let (above, place) = hangs(&mut r);
                let mesh = r.text();
                assert!(matches!(r.u32(), 1 | 3));
                let mut r = Reader::new(all[1].1);
                assert_eq!((all[1].0, r.text()), (0xFFFF_FF45, name.clone()));
                let [_, _, lists] = r.u32s();
                let colors = (0..lists).map(|_| (r.u32(), r.text())).map(|(n, t)| (n == 1).then_some(t).unwrap()).collect();
                out.nodes.push((name, above, place, Some(mesh), colors));
            }
            0xFFFF_FF3B => {
                let name = r.text();
                let [chain, faces, points, normals, diffuse, specular, pictures] = r.u32s();
                assert_eq!([chain, diffuse, specular, pictures], [0; 4]);
                assert_eq!(out.declared[&name], [faces, points, normals]);
                let mut list = |n| (0..n).map(|_| r.floats::<3>()).collect::<Vec<_>>();
                let (p, n) = (list(points), list(normals));
                let mut colors = Count(vec![1]);
                let corner = |r: &mut Reader| {
                    let p = p[r.below(points) as usize];
                    [p, if normals == 0 { [0.0, 0.0, 1.0] } else { n[r.below(normals) as usize] }]
                };
                let mesh = (0..faces).map(|_| (r.seen(&mut colors), std::array::from_fn(|_| corner(&mut r)))).collect();
                out.meshes.insert(name, mesh);
            }
            0xFFFF_FF53 => {
                let name = r.text();
                let lit = r.u32();
                let _ = (r.floats::<1>(), r.u32s::<5>());
                assert_eq!(lit, 1);
                out.shaders.insert(name, r.text());
            }
            0xFFFF_FF54 => {
                let name = r.text();
                assert_eq!(r.u32() & !0x3F, 0);
                let f: [f32; 14] = r.floats();
                out.materials.insert(name, [f[3], f[4], f[5], f[13]]);
            }
            other => panic!("unknown block {other:x}"),
        }
    }
    out
}

fn of(text: &str, o: Options) -> (Model, Written) {
    let board = Board::parse(text.to_owned()).unwrap();
    let mut finder = Finder::new(Places::default());
    let space = Space::new(&board, &mut finder);
    let mut shelf = Shelf::new(None, ecad_compute::Compute::new(Default::default()), || {});
    shelf.fetch(&board, &space);
    shelf.finish();
    let done = write(&board, &space, &shelf, "blinker", "2026-12-28", o);
    (model(&board, &space, &shelf, o, &mut Written::default()), done)
}

/// Takes the model out of the PDF.
fn taken(pdf: &[u8]) -> (String, Vec<u8>) {
    let find = |what: &[u8], from: usize| from + pdf[from..].windows(what.len()).position(|w| w == what).unwrap();
    let at = find(b"/Subtype/U3D", 0);
    let start = find(b"stream\n", at) + 7;
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(&pdf[start..]).read_to_end(&mut out).unwrap();
    (String::from_utf8_lossy(pdf).into_owned(), out)
}

#[test]
fn a_reader_finds_every_triangle_where_it_belongs() {
    let (model, done) = of(BLINKER, Options::default());
    let (pdf, u3d) = taken(&done.pdf);
    let all = read(&u3d);
    assert_eq!(done.parts, 8);
    let count: usize = all.nodes.iter().filter_map(|n| n.3.as_ref()).map(|m| all.meshes[m].len()).sum();
    assert_eq!(count, done.triangles);

    // Every corner of every triangle, with its place in the whole and its colour.
    let known: HashMap<&str, usize> = all.nodes.iter().enumerate().map(|(i, n)| (n.0.as_str(), i)).collect();
    assert_eq!(known.len(), all.nodes.len(), "a name came twice");
    let put = |m: &[f32; 16], p: [f32; 3]| -> [f32; 3] {
        std::array::from_fn(|i| p[0] * m[i] + p[1] * m[4 + i] + p[2] * m[8 + i] + m[12 + i])
    };
    let mut shown = model.shown();
    let mut far = 0f32;
    for (name, above, place, mesh, colors) in all.nodes.iter().filter(|n| n.3.is_some()) {
        let (node, whole, skins) = shown.next().unwrap();
        assert!(name.starts_with(node.name.trim()));
        let wanted = skins.iter().flat_map(|s| s.triangles.iter().map(move |t| (s, t)));
        for ((color, corners), (skin, t)) in all.meshes[mesh.as_ref().unwrap()].iter().zip(wanted) {
            let [r, g, b, opacity] = all.materials[&all.shaders[&colors[*color as usize]]];
            assert_eq!(([r, g, b], opacity), (skin.paint.color, skin.paint.opacity));
            for ([p, n], i) in corners.iter().zip(t) {
                let mut p = put(place, *p);
                let mut up = above;
                while let Some(i) = known.get(up.as_str()) {
                    p = put(&all.nodes[*i].2, p);
                    up = &all.nodes[*i].1;
                }
                assert!(up.is_empty());
                let own = whole.point(skin.points[*i as usize]);
                far = (0..3).map(|i| (p[i] - own[i]).abs()).fold(far, f32::max);
                let own = skin.normals[*i as usize];
                assert!((0..3).all(|k| (n[k] - own[k]).abs() < 1e-3));
            }
        }
    }
    assert!(shown.next().is_none());
    assert!(far < 2e-4, "{far} mm off");

    for name in ["Board", "Parts", "Copper on the front", "Pads on the back", "Print on the front"] {
        assert!(known.contains_key(name), "{name}");
    }
    assert!(known.keys().any(|n| n.starts_with("U1 ")));
    assert_eq!(pdf.matches("/Type/3DView").count(), 5);
    assert!(pdf.contains("/Subtype/3D/Rect") && pdf.contains("/AP<</N"));
}

#[test]
fn options_leave_things_out() {
    let (_, done) = of(BLINKER, Options { parts: false, ..Options::default() });
    let all = read(&taken(&done.pdf).1);
    assert_eq!(done.parts, 0);
    assert!(!all.nodes.iter().any(|n| n.0 == "Parts" || n.0.starts_with("U1")));
}

#[test]
fn large_shapes_are_cut_and_many_colours_are_told_apart() {
    use ecad_u3d::{Paint, Skin, What, u3d};
    // A strip of 40,000 triangles, each with corners of its own, in 700 colours.
    let mut skins: Vec<Skin> = Vec::new();
    for c in 0..700u32 {
        let paint = Paint { color: [c as f32 / 700.0, 0.5, 0.25], opacity: 1.0, shine: 0.0, is_metal: false };
        let mut s = Skin { paint, points: Vec::new(), normals: Vec::new(), triangles: Vec::new() };
        for i in 0..57u32 {
            let (x, y) = ((c * 57 + i) as f32, s.points.len() as u32);
            s.points.extend([[x, 0.0, 0.0], [x + 0.5, 0.0, 0.0], [x, 1.0, 0.0]]);
            s.triangles.push([y, y + 1, y + 2]);
        }
        s.normals = vec![[0.0, 0.0, 1.0]; s.points.len()];
        skins.push(s);
    }
    let mut m = Model { shapes: vec![skins], nodes: Vec::new() };
    let up = m.group("Above", None);
    for _ in 0..2 {
        m.add("Strip", Some(up), Place::default(), What::Shape(0), true);
    }
    let all = read(&u3d(&m));
    assert_eq!(all.nodes.iter().filter(|n| n.3.is_some()).count(), 2 * all.meshes.len());
    assert!(all.meshes.len() > 7);
    let mut x = 0;
    for i in 1..=all.meshes.len() {
        for (color, corners) in &all.meshes[&format!("Shape 1.{i}")] {
            assert_eq!((*color, corners[0][0][0]), (x / 57, x as f32));
            x += 1;
        }
    }
    assert_eq!(x, 700 * 57);
}

/// The reader of this file is our own, so it is tried on a file that another program wrote.
#[test]
#[ignore = "needs a U3D file of another program in ECAD_U3D"]
fn the_reader_reads_the_files_of_others_too() {
    let data = std::fs::read(std::env::var("ECAD_U3D").unwrap()).unwrap();
    let read = read(&data);
    for (name, mesh) in &read.meshes {
        let all = || mesh.iter().flat_map(|(_, c)| c.iter().map(|[p, _]| *p));
        let edge = |f: fn(f32, f32) -> f32| [0, 1, 2].map(|i| all().map(|p| p[i]).reduce(f).unwrap());
        println!("{name}: {} triangles from {:?} to {:?}", mesh.len(), edge(f32::min), edge(f32::max));
        let lengths = mesh.iter().flat_map(|(_, c)| c.iter().map(|[_, n]| n.iter().map(|v| v * v).sum::<f32>().sqrt()));
        assert!(lengths.into_iter().all(|l| (l - 1.0).abs() < 0.01), "normals have length one");
    }
    assert!(!read.meshes.is_empty());
}

fn blinker() -> (Model, Written) {
    let board = Board::parse(BLINKER).unwrap();
    let space = Space::new(&board, &mut Finder::new(Places::default()));
    let mut shelf = Shelf::new(None, ecad_compute::Compute::new(ecad_compute::Choice::default()), || {});
    shelf.fetch(&board, &space);
    shelf.finish();
    let mut done = Written::default();
    (model(&board, &space, &shelf, Options::default(), &mut done), done)
}

#[test]
fn gltf_holds_what_the_standard_wants() {
    let (model, _) = blinker();
    let file = ecad_u3d::glb(&model, "blinker");
    let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!((&file[..4], number(4), number(8)), (&b"glTF"[..], 2, file.len()));
    let text = number(12);
    assert_eq!((&file[16..20], text % 4), (&b"JSON"[..], 0));
    let about: serde_json::Value = serde_json::from_slice(&file[20..20 + text]).unwrap();
    let data = &file[28 + text..];
    assert_eq!((number(20 + text), about["buffers"][0]["byteLength"].as_u64()), (data.len(), Some(data.len() as u64)));
    let list = |v: &serde_json::Value| v.as_array().unwrap().clone();
    let (nodes, lists, views) = (list(&about["nodes"]), list(&about["accessors"]), list(&about["bufferViews"]));
    let count = |i: &serde_json::Value| lists[i.as_u64().unwrap() as usize]["count"].as_u64().unwrap();
    let mut triangles = 0;
    // Each node hangs in one place, below the first.
    let mut met = vec![0; nodes.len()];
    let mut at = vec![0];
    while let Some(i) = at.pop() {
        met[i] += 1;
        at.extend(nodes[i]["children"].as_array().into_iter().flatten().map(|c| c.as_u64().unwrap() as usize));
        let Some(mesh) = nodes[i]["mesh"].as_u64() else { continue };
        triangles += list(&about["meshes"][mesh as usize]["primitives"]).iter().map(|p| count(&p["indices"]) / 3).sum::<u64>();
    }
    assert!(met.iter().all(|m| *m == 1));
    assert_eq!(triangles, model.triangle_count() as u64);
    for l in &lists {
        let v = &views[l["bufferView"].as_u64().unwrap() as usize];
        let [start, length, count] = [&v["byteOffset"], &v["byteLength"], &l["count"]].map(|n| n.as_u64().unwrap());
        assert_eq!((start % 4, length), (0, count * if l["type"] == "VEC3" { 12 } else { 4 }));
        assert!(start + length <= data.len() as u64);
    }
    // No corner that isn't there, and every normal has the length 1.
    for m in list(&about["meshes"]) {
        for p in list(&m["primitives"]) {
            let read = |i: &serde_json::Value| {
                let v = &views[lists[i.as_u64().unwrap() as usize]["bufferView"].as_u64().unwrap() as usize];
                let from = v["byteOffset"].as_u64().unwrap() as usize;
                data[from..from + v["byteLength"].as_u64().unwrap() as usize].as_chunks::<4>().0.to_vec()
            };
            let points = count(&p["attributes"]["POSITION"]);
            assert!(read(&p["indices"]).iter().all(|b| u64::from(u32::from_le_bytes(*b)) < points));
            for n in read(&p["attributes"]["NORMAL"]).as_chunks::<3>().0 {
                let length = n.iter().map(|v| f32::from_le_bytes(*v).powi(2)).sum::<f32>();
                assert!((length - 1.0).abs() < 1e-3, "{length}");
            }
        }
    }
}

#[test]
fn a_picture_shows_the_board_and_is_clear_around_it() {
    let (model, _) = blinker();
    let shot = |s: ecad_u3d::Shot| {
        let (file, [w, h]) = ecad_u3d::photo(&model, &ecad_u3d::Shot { width: 300, ..s }).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(file)).read_info().unwrap();
        let mut all = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut all).unwrap();
        (all, w, h)
    };
    for s in [ecad_u3d::Shot::FRONT, ecad_u3d::Shot::BACK, ecad_u3d::Shot::ANGLE] {
        let (all, w, h) = shot(s);
        let opacity = |x: usize, y: usize| all[(y * w + x) * 4 + 3];
        assert_eq!((opacity(0, 0), opacity(w - 1, h - 1), opacity(w / 2, h / 2)), (0, 0, 255), "{s:?}");
        // It fills the picture: something is seen close to each edge.
        let near = |n: usize| (n as f32 * 0.08) as usize;
        let is_there = |x: std::ops::Range<usize>, y: std::ops::Range<usize>| y.clone().any(|y| x.clone().any(|x| opacity(x, y) > 0));
        assert!(is_there(0..near(w), 0..h) && is_there(w - near(w)..w, 0..h) || is_there(0..w, 0..near(h)) && is_there(0..w, h - near(h)..h), "{s:?}");
    }
    let (all, w, _) = shot(ecad_u3d::Shot { ground: Some([1.0, 0.0, 0.0]), ..ecad_u3d::Shot::FRONT });
    assert_eq!((&all[..3], all.len() % (w * 3)), (&[255, 0, 0][..], 0));
}
