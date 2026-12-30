//! All ready looks of one part beside each other: `ready part.kern sheet.png samples [kinds, such as 0,3]`. The script ends with `film(...)`.
use app_picture::looks::Look;
use kern_script::{Options, Runner};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut r = app_film::run(&mut Runner::new(kern_occt::Occt), &std::fs::read_to_string(&a[1]).unwrap(), &Options::default());
    assert!(r.report.ok(), "{}", r.report);
    let all: Vec<_> = Look::all().filter(|l| a.get(4).is_none_or(|k| k.split(',').any(|k| k == l.0.to_string()))).collect();
    let (job, (w, h)) = (&mut r.jobs[0], (300, 200));
    job.pic.reel = Default::default();
    let own = job.pic.clone();
    let mut px = vec![];
    for (_, _, l) in &all {
        job.pic = own.clone();
        l.put(&mut job.pic, 40.0, Look::YAW);
        job.moments(&r.report.given, &[0.0], (w, h), a[3].parse().unwrap(), |_, p| px.push(p)).unwrap();
        eprintln!("{} {}", px.len(), l.name);
    }
    std::fs::write(&a[2], app_film::sheet(&px, (w, h), 6).unwrap()).unwrap();
}
