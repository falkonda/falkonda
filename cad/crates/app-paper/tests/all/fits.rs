//! Limits of fits against the tables of ISO 286-2, and general tolerances against ISO 2768-1.
use app_paper::*;
use crate::common::near;

#[test]
fn fits_have_the_limits_of_the_standard() {
    // size, fit, upper and lower limit in thousandths
    let known: [(f64, &str, f64, f64); 44] = [
        (35.0, "H7", 25.0, 0.0), (22.0, "H7", 21.0, 0.0), (20.0, "g6", -7.0, -20.0), (25.0, "f7", -20.0, -41.0), (40.0, "k6", 18.0, 2.0), (50.0, "m6", 25.0, 9.0), (30.0, "n6", 28.0, 15.0),
        (30.0, "p6", 35.0, 22.0), (60.0, "s6", 72.0, 53.0), (100.0, "h6", 0.0, -22.0), (20.0, "JS7", 10.5, -10.5), (50.0, "P7", -17.0, -42.0), (50.0, "N7", -8.0, -33.0), (50.0, "K7", 7.0, -18.0),
        (50.0, "M7", 0.0, -25.0), (25.0, "R7", -20.0, -41.0), (100.0, "S7", -58.0, -93.0), (20.0, "N9", 0.0, -52.0), (10.0, "P9", -15.0, -51.0), (8.0, "E9", 61.0, 25.0), (8.0, "D10", 98.0, 40.0),
        (3.0, "K7", 0.0, -10.0), (3.0, "N7", -4.0, -14.0), (3.0, "P7", -6.0, -16.0), (3.0, "N9", -4.0, -29.0), (300.0, "M6", -9.0, -41.0), (300.0, "M7", 0.0, -52.0), (6.0, "H8", 18.0, 0.0), (6.0, "h9", 0.0, -30.0),
        (12.0, "F8", 43.0, 16.0), (12.0, "G7", 24.0, 6.0), (15.0, "j6", 8.0, -3.0), (15.0, "js6", 5.5, -5.5), (35.0, "J7", 14.0, -11.0), (120.0, "c11", -180.0, -400.0), (80.0, "H11", 190.0, 0.0), (17.0, "k5", 9.0, 1.0),
        (17.0, "k8", 27.0, 0.0), (45.0, "u6", 86.0, 70.0), (28.0, "t6", 54.0, 41.0), (4.0, "u7", 35.0, 23.0), (500.0, "H7", 63.0, 0.0), (10.0, "H01", 0.4, 0.0), (10.0, "h18", 0.0, -2200.0),
    ];
    for (d, c, up, lo) in known {
        let l = fit(c, d).unwrap_or_else(|e| panic!("{d} {c}: {e:?}"));
        near(l.up * 1000.0, up, 1e-9, &format!("{d} {c}, above"));
        near(l.lo * 1000.0, lo, 1e-9, &format!("{d} {c}, below"));
    }
}

#[test]
fn what_is_no_fit_is_told_in_words() {
    for (c, d, says) in [("7", 5.0, "no fit with the letter"), ("H", 5.0, "is no fit"), ("Q7", 5.0, "no fit with the letter Q"), ("H19", 5.0, "no grade 19"), ("H7", 501.0, "500 mm"), ("t6", 10.0, "There is no t6 at 10 mm"), ("H7", 0.0, "above zero"), ("Hh7", 5.0, "no fit"), ("K9", 20.0, "There is no K9"), ("H7", f64::NAN, "above zero"), ("", 5.0, "is no fit"), ("H07", 5.0, "no grade 07"), ("cd6", 20.0, "There is no cd6")] {
        let e = fit(c, d).unwrap_err();
        assert!(e.contains(says), "{c}: {e:?}");
    }
}

#[test]
fn general_tolerances() {
    use General::*;
    assert_eq!([Fine, Medium, Coarse, VeryCoarse].map(|g| g.length(30.0)), [Some(0.1), Some(0.2), Some(0.5), Some(1.0)]);
    assert_eq!([Fine, Medium, Coarse, VeryCoarse].map(|g| g.length(30.1)), [Some(0.15), Some(0.3), Some(0.8), Some(1.5)]);
    assert_eq!((Medium.length(0.4), Fine.length(3000.0), VeryCoarse.length(2.0), Medium.length(5000.0), Medium.length(f64::NAN)), (None, None, None, None, None));
    assert_eq!((Medium.corner(2.0), Medium.corner(6.0), Coarse.corner(80.0)), (Some(0.2), Some(0.5), Some(2.0)));
    assert_eq!((Medium.angle(8.0), Fine.angle(100.0), Coarse.angle(1000.0)), (Some(1.0), Some(1.0 / 3.0), Some(1.0 / 6.0)));
    assert_eq!((coarse_pitch(4.0), coarse_pitch(8.0), coarse_pitch(4.4)), (Some(0.7), Some(1.25), None));
}
