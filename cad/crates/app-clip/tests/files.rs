//! Films made with ffmpeg: picture `i` of 48 is a grey of 30 + 3 i with a white corner at its upper left, and after one second a tone begins.
use app_clip::{Movie, Pcm, Reader, scaled};
use std::sync::Arc;

const FILES: [&str; 4] = ["h264-b-frames.mp4", "h265-ten-bits.mov", "fragments.mp4", "upright.mp4"];
fn file(n: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/data/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }
fn late(n: &str) -> f64 { if n == "fragments.mp4" { 1024.0 / 48_000.0 } else { 0.0 } }
/// What the brightness 30 + 3 i of a film is on a screen.
fn grey(i: usize) -> i32 { ((30.0 + 3.0 * i as f64 - 16.0) / 219.0 * 255.0).round() as i32 }

#[test]
fn each_time_has_its_picture() {
    for n in FILES {
        let d = Arc::new(file(n));
        let m = Movie::read(&d).unwrap();
        let up = n == "upright.mp4";
        // the sound begins with 1024 empty parts, and this file moves the pictures along instead of leaving them out
        let late = late(n);
        assert_eq!((m.size(), m.seen.pieces.len()), (if up { (72, 128) } else { (128, 72) }, 48), "{n}");
        assert!((m.long - late - 2.0).abs() < 0.03, "{n}: {}", m.long);
        let mut r = Reader::new(d, &m).unwrap();
        // on, back, over the borders of the groups, the end, and beyond it
        for i in (0..48).chain([47, 3, 40, 39, 13, 12, 11, 24, 0, 46, 90]) {
            let p = r.at(i as f64 / 24.0 + late + 0.01).unwrap();
            let q = |x: usize, y: usize| i32::from(p.px[(y * p.w + x) * 4 + 1]);
            assert!((q(p.w / 2, p.h / 2) - grey(i.min(47))).abs() <= 2, "{n}, picture {i}: {} instead of {}", q(p.w / 2, p.h / 2), grey(i.min(47)));
            // held on its side the corner goes along
            let corner = if up { q(5, p.h - 5) } else { q(5, 5) };
            assert!(corner > 245, "{n}, picture {i}: {corner}");
        }
    }
}
#[test]
fn the_sound_begins_with_its_picture() {
    for n in FILES {
        let d = file(n);
        for p in [Pcm::of_film(&d, &Movie::read(&d).unwrap()).unwrap().unwrap(), Pcm::read(&d).unwrap()] {
            let at = p.both.iter().position(|s| s[0].abs() > 0.02).unwrap() as f64 / f64::from(p.rate);
            assert!((at - late(n) - 1.0).abs() < 0.003, "{n}: {at}");
        }
    }
}
fn tone(rate: u32, from: f64, long: f64, hz: f64) -> Pcm { Pcm { rate, both: (0..(long * f64::from(rate)) as usize).map(|i| { let t = i as f64 / f64::from(rate); if t < from { [0.0; 2] } else { [(0.5 * (std::f64::consts::TAU * hz * t).sin()) as f32, 0.0] } }).collect() } }
#[test]
fn sound_keeps_its_place_and_its_loudness() {
    for rate in [16_000, 22_050, 44_100, 48_000, 96_000] {
        let p = tone(rate, 0.5, 1.5, 1000.0);
        let q = p.at_rate(48_000);
        assert!((q.secs() - 1.5).abs() < 1e-3);
        let want = tone(48_000, 0.5, 1.5, 1000.0);
        let off = q.both[30_000..60_000].iter().zip(&want.both[30_000..60_000]).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max);
        assert!(off < 0.002, "{rate}: {off}");
        let m = Pcm::read(&p.mp3(160).unwrap()).unwrap();
        let at = m.both.iter().position(|s| s[0].abs() > 0.05).unwrap() as f64 / f64::from(m.rate);
        assert!((at - 0.5).abs() < 0.001 && (m.secs() - 1.5).abs() < 0.001, "{rate}: {at} of {}", m.secs());
    }
    // too high for fewer samples: gone, and no other tone instead of it
    let q = tone(48_000, 0.0, 0.5, 15_000.0).at_rate(16_000);
    assert!(q.both[1000..7000].iter().all(|s| s[0].abs() < 0.001));
}
#[test]
fn every_wav_that_is_usual() {
    let wav = |tag: u16, ways: u16, bits: u16, data: &[u8]| -> Vec<u8> { let mut d = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0".to_vec(); d.extend(tag.to_le_bytes()); d.extend(ways.to_le_bytes()); d.extend(8000u32.to_le_bytes()); d.extend([0; 6]); d.extend(bits.to_le_bytes()); d.extend(b"LIST\x03\0\0\0abc\0data"); d.extend((data.len() as u32).to_le_bytes()); d.extend(data); d };
    let half: [(u16, u16, Vec<u8>); 6] = [(1, 8, vec![192]), (1, 16, vec![0, 0x40]), (1, 24, vec![0, 0, 0x40]), (1, 32, vec![0, 0, 0, 0x40]), (3, 32, 0.5f32.to_le_bytes().to_vec()), (3, 64, 0.5f64.to_le_bytes().to_vec())];
    for (tag, bits, one) in half {
        let p = Pcm::read(&wav(tag, 1, bits, &one.repeat(100))).unwrap();
        assert!(p.rate == 8000 && p.both.len() == 100 && p.both.iter().all(|s| *s == [0.5; 2]), "{tag} {bits}: {:?}", p.both[0]);
    }
    assert!(Pcm::read(&wav(2, 1, 4, &[0; 99])).unwrap_err().contains("WAV"));
}
#[test]
fn what_cannot_be_read_says_so() {
    for (d, say) in [(&b"\x1a\x45\xdf\xa3 and more"[..], "WebM"), (b"RIFF1234AVI LIST", "AVI"), (b"hello, I am a text", "not an MP4"), (b"", "not an MP4"), (b"\0\0\0\x10ftypqt  \0\0\0\0", "never finished")] { let e = Movie::read(d).unwrap_err(); assert!(e.contains(say), "{}", e.english()); }
    for d in [&b"fLaC1234"[..], b"OggS", b"", b"hello", &[0; 5000], &[255; 5000]] { assert!(Pcm::read(d).is_err()); }
    // the name of what it is packed with stands in the message
    let mut d = file("h264-b-frames.mp4");
    let at = d.windows(4).rposition(|w| w == b"avc1").unwrap();
    d[at..at + 4].copy_from_slice(b"av01");
    let e = Movie::read(&d).unwrap_err();
    assert!(e.contains("AV1"), "{}", e.english());
}
/// Damaged files from anywhere: nothing falls over, and nothing takes for ever.
#[test]
fn hurt_files_do_no_harm() {
    let mut seed = 7u64;
    let mut next = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
    let many: usize = std::env::var("HURT").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
    for n in FILES {
        let good = file(n);
        // what the film is stands in the last or first box; hurt that more often than the pictures
        let moov = good.windows(4).position(|w| w == b"moov").unwrap();
        for k in 0..many {
            let mut d = good.clone();
            match k % 3 { 0 => d.truncate(next(good.len())), 1 => for _ in 0..1 + next(6) { let i = moov + next((good.len() - moov).min(1800)); d[i] = next(256) as u8; }, _ => for _ in 0..1 + next(30) { let i = next(good.len()); d[i] = next(256) as u8; } }
            let d = Arc::new(d);
            let Ok(m) = Movie::read(&d) else { continue };
            let _ = Pcm::of_film(&d, &m);
            if let Ok(mut r) = Reader::new(d, &m) { for t in [0.0, 0.6, 1.9, 0.3] { let _ = r.at(t); } }
        }
    }
}
#[test]
fn a_picture_gets_another_size() {
    let (w, h) = (200, 100);
    let p = app_clip::Pixels { w, h, px: (0..w * h).flat_map(|i| [(i % w) as u8, (i / w * 2) as u8, 77, 255]).collect() };
    let same = scaled(&p, [0.0, 0.0, 200.0, 100.0], (w, h));
    assert!(same == p.px);
    let small = scaled(&p, [50.0, 20.0, 100.0, 50.0], (50, 25));
    let q = &small[(12 * 50 + 25) * 4..][..4];
    assert!(q[0].abs_diff(100) <= 1 && q[1].abs_diff(89) <= 2 && q[2] == 77, "{q:?}");
    // half a point further is half a point further
    let a = scaled(&p, [50.5, 20.0, 50.0, 50.0], (50, 50));
    assert!(a[(25 * 50 + 25) * 4].abs_diff(76) <= 1);
    // beyond it is black
    let wide = scaled(&p, [-100.0, 0.0, 400.0, 100.0], (400, 100));
    assert!(wide[(50 * 400 + 20) * 4..][..3] == [0, 0, 0] && wide[(50 * 400 + 380) * 4..][..3] == [0, 0, 0] && wide[(50 * 400 + 200) * 4 + 2] == 77);
}
