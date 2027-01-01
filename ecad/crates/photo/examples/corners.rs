//! Where the board is in each photo.
fn main() {
    for path in std::env::args().skip(1) {
        let p = ecad_photo::pic::Pic::read(&std::fs::read(&path).expect("a file")).expect("a picture");
        let f = ecad_photo::find::find(&p);
        println!("{path} {}x{}: {:.1?}", p.w, p.h, f.map(|f| (f.corners, f.sure)));
    }
}
