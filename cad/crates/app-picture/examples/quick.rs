//! How fast pictures of a window become a film: `quick PICTURE.png`.
fn main() -> Result<(), String> {
    let f = std::env::args().nth(1).ok_or("quick PICTURE.png")?;
    let c = app_picture::clip::read(std::path::Path::new(&f), &|_| true)?;
    let (w, h) = (c.w as usize, c.h as usize);
    let mut s = app_picture::clip::Source::open(&c, [255; 3])?;
    let show = |near| app_picture::clip::Shown { clip: c.name.clone(), at: 0.0, near, whole: false };
    let l: Vec<Vec<u8>> = (0..10).map(|i| s.picture(&show(1.0 + f64::from(i) * 0.004), (w, h))).collect::<Result<_, _>>()?;
    for (what, same) in [("nothing moves", true), ("everything moves", false)] {
        let mut f = app_picture::film::Film::quick(w, h)?;
        let t = std::time::Instant::now();
        for i in 0..30 { f.add_for(&l[if same { 0 } else { i % 10 }], 33)?; }
        println!("{what}: {w} x {h}, {:.1} ms a picture, {} KB", t.elapsed().as_secs_f64() * 1e3 / 30.0, f.file()?.len() / 1024);
    }
    Ok(())
}
