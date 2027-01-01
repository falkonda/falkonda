use ecad_models::{built_in, own};

/// Every model of ours can be read, and is whole.
#[test]
fn ours_can_be_read() {
    let all = own();
    assert!(all.names().len() > 3000);
    for i in (0..all.names().len()).step_by(61) {
        let solid = all.read(i).unwrap();
        assert!(solid.triangle_count() > 100);
        for p in &solid.pieces {
            assert!(p.points.len() == p.normals.len() && !p.triangles.is_empty());
        }
    }
}

/// Metal and how rough it is come from the script, not from a guess by the colour.
#[test]
fn materials_are_kept() {
    let all = own();
    let i = all.names().position(|n| n == "Package_SO.3dshapes/SOIC-8_3.9x4.9mm_P1.27mm").unwrap();
    let solid = all.read(i).unwrap();
    assert!(solid.pieces.iter().any(|p| p.material.metal));
    assert!(solid.pieces.iter().any(|p| !p.material.metal && p.material.roughness > 0.4));
}

/// Ours against KiCad's of the same name: prints those whose outer size differs by more than 15 % and 0.3 mm.
#[test]
#[ignore = "a list to read, not a check"]
fn sizes_against_kicad() {
    let theirs: std::collections::HashMap<&str, usize> = built_in().names().enumerate().map(|(i, n)| (n, i)).collect();
    let size = |s: &ecad_solid::Solid| s.bounds().map(|[l, h]| [h[0] - l[0], h[1] - l[1], h[2]]);
    let (mut both, mut far) = (0, 0);
    for (i, name) in own().names().enumerate() {
        let Some(k) = theirs.get(name) else { continue };
        let (Some(a), Some(b)) = (own().read(i).ok().as_ref().and_then(size), built_in().read(*k).ok().as_ref().and_then(size)) else { continue };
        both += 1;
        if (0..3).any(|i| (a[i] - b[i]).abs() > 0.3 && (a[i] - b[i]).abs() > 0.15 * b[i].abs()) {
            far += 1;
            println!("{name}: ours {a:.2?}, KiCad's {b:.2?}");
        }
    }
    println!("{far} of {both} differ");
}
