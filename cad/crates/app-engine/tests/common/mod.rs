//! What the tests of whole parts share.
use app_doc::Part;
use app_engine::script::{Script, write};
use app_engine::{Built, Engine};
use kern_occt::{Body, Occt};
use kern_script::{Kernel, Options, Runner};

/// Volume and surface of every solid, the largest first.
fn sizes<'a>(l: impl Iterator<Item = &'a Body>) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = l.map(|b| { let m = Occt.mass(b).unwrap(); (m.volume, m.area) }).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1)));
    v
}

/// Writes the part as a script, runs that, and expects the same bodies.
#[track_caller]
pub fn said(e: &Engine, p: &Part, b: &Built) -> Script {
    let s = write(e, p, b);
    let text = s.text();
    assert!(s.unsaid.is_empty(), "not everything was said:\n{text}");
    let inputs = s.files.iter().map(|(n, d)| (n.clone(), d.as_bytes().into())).collect();
    let r = Runner::new(Occt).run(&text, &Options { inputs, ..Default::default() });
    assert!(r.ok(), "{text}\n{r}");
    let is = sizes(r.bodies.iter().filter(|(n, _)| s.out.contains(n)).flat_map(|(_, l)| l.iter()));
    let should = sizes(b.bodies.iter().map(|b| &b.body));
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6 * b.abs().max(1.0);
    assert!(is.len() == should.len() && is.iter().zip(&should).all(|(a, b)| near(a.0, b.0) && near(a.1, b.1)), "{text}\nmakes {is:?}\ninstead of {should:?}\n{r}");
    // and in the same place
    let mid = |l: Vec<&Body>| l.into_iter().map(|b| { let m = Occt.mass(b).unwrap(); m.center * if m.volume == 0.0 { m.area } else { m.volume } }).fold(kern_math::Vec3::ZERO, |a, b| a + b) / should.iter().map(|s| if s.0 == 0.0 { s.1 } else { s.0 }).sum::<f64>().max(1e-9);
    let (a, z) = (mid(r.bodies.iter().filter(|(n, _)| s.out.contains(n)).flat_map(|(_, l)| l.iter()).collect()), mid(b.bodies.iter().map(|b| &b.body).collect()));
    assert!(a.dist(z) < 1e-4, "{text}\nlies at {a:?}\ninstead of {z:?}");
    s
}
