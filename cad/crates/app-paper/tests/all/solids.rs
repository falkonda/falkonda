//! The solids the other tests are made with are what they claim to be.
use crate::common::*;
use std::f64::consts::PI;

#[test]
fn they_close_and_have_the_right_size() {
    let v: std::collections::HashMap<_, _> = zoo().into_iter().map(|(n, b)| { println!("{n}: {} faces, {} edges, {} triangles", b.faces.len(), b.edges.len(), b.tri.len()); (n, (volume(&b), b)) }).collect();
    let is = |n: &str, want: f64, e: f64| near(v[n].0, want, e * want, n);
    is("block", 6000.0, 1e-12);
    is("ball", 4.0 / 3.0 * PI * 1000.0, 0.01);
    is("cone", PI * 100.0 * 24.0 / 3.0, 0.005);
    is("ring", 2.0 * PI * PI * 20.0 * 25.0, 0.01);
    is("tube", PI * (100.0 - 9.6 * 9.6) * 30.0, 0.005);
    is("shaft", PI * (81.0 + 90.0 + 100.0) / 3.0 + PI * (100.0 * 29.0 + 225.0 * 37.0 + 144.0 * 3.0 + 64.0 * 28.0) + PI * 64.0 * 2.0 + 2.0 * PI * (4.0 * (1.0 - PI / 4.0)) * 8.4, 0.005);
    let edges = |n: &str| v[n].1.edges.len();
    assert_eq!((edges("block"), edges("ball"), edges("cone"), edges("ring"), edges("tube")), (12, 0, 1, 0, 4));
    assert_eq!((v["block"].1.faces.len(), v["drilled"].1.faces.len()), (6, 6 + 1 + 2 + 3 + 2));
    // 12 edges, and per hole: 2 circles, 2, 4 and 3
    assert_eq!(edges("drilled"), 12 + 2 + 2 + 4 + 3);
}
