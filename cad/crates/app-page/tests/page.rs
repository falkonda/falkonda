//! The page: what goes into the file, and that a real browser shows it as it should.
mod browser;
use app_page::pack::{Group, Model, Note};
use app_page::{html, sample};
use kern_math::Vec3;
use std::path::PathBuf;

/// Somebody gives a part this name.
const EVIL: [&str; 7] = ["</script><script>window.evil=1</script>", "<img src=x onerror=window.evil=1>", "\"><svg onload=window.evil=1>", "{{js}}{{program}}{{design}}", "${window.evil=1}`'\"\\", "--><script>window.evil=1</script><!--", "\u{202e}evil\u{0}\u{7}\u{fffe}"];

fn saved(name: &str, m: &Model) -> (PathBuf, usize) {
    let p = std::env::temp_dir().join(format!("page-{}-{name}.html", std::process::id()));
    let t = html::page(m, Some(&app_page::poster::png(m)));
    std::fs::write(&p, &t).unwrap();
    (p, t.len())
}

#[test]
fn nothing_gets_lost_in_the_file() {
    let m = sample::machine(60, 24);
    let b = m.write();
    let r = Model::read(&b).expect("it cannot be read");
    assert_eq!((&r.title, r.exact, &r.looks, &r.groups, &r.stands, &r.joints, &r.poses, &r.notes), (&m.title, m.exact, &m.looks, &m.groups, &m.stands, &m.joints, &m.poses, &m.notes));
    assert_eq!(r.forms.len(), m.forms.len());
    for (a, b) in r.forms.iter().zip(&m.forms) {
        assert_eq!((a.grid, a.open, &a.edges), (b.grid, b.open, &b.edges));
        for (a, b) in a.faces.iter().zip(&b.faces) {
            assert_eq!((&a.on, a.hollow, a.area, a.look, a.at.len()), (&b.on, b.hollow, b.area, b.look, b.at.len()));
            // corners may come in another order, the triangles are the same places all the same
            let places = |f: &app_page::pack::Face| { let mut l: Vec<_> = f.tri.iter().map(|t| { let p = t.map(|i| f.at[i as usize]); let k = (0..3).min_by_key(|k| p[*k]).unwrap(); [p[k], p[(k + 1) % 3], p[(k + 2) % 3]] }).collect(); l.sort_unstable(); l };
            assert_eq!(places(a), places(b));
        }
    }
    assert_eq!(r.write(), b);
}

#[test]
fn a_damaged_file_is_refused_and_never_crashes() {
    let b = sample::machine(12, 12).write();
    for n in (0..b.len()).step_by(7) { assert!(Model::read(&b[..n]).is_none(), "cut after {n} of {}", b.len()); }
    // one wrong byte anywhere: either it is noticed or everything in it still stands for something
    let mut x = 0x2545_f491_u32;
    for _ in 0..4000 { x ^= x << 13; x ^= x >> 17; x ^= x << 5; let mut c = b.clone(); let i = x as usize % c.len(); c[i] ^= (x >> 24) as u8 | 1; if let Some(m) = Model::read(&c) { m.write(); } }
}

#[test]
fn names_stay_names() {
    let mut m = sample::machine(12, 12);
    for (s, e) in m.stands.iter_mut().zip(EVIL) { (s.name, s.stuff) = (e.into(), e.into()); }
    m.title = EVIL.concat();
    let t = html::page(&m, None);
    // besides its own there is no script, no end of one, and nothing was filled in twice
    assert_eq!((t.matches("<script").count(), t.matches("</script").count(), t.matches("<img").count(), t.matches("<svg onload").count()), (3, 3, 0, 0));
    assert_eq!(t.matches("id=\"design\"").count(), 1);
    assert!(!t.contains('\u{202e}') && !t.contains('\u{0}'));
    assert!(t.contains("default-src 'none'") && !t.contains("unsafe-inline") && !t.contains("'unsafe-eval'"));
}

#[test]
fn the_program_in_the_page_is_the_newest() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let old = std::fs::read_to_string(here.join("page.stamp")).unwrap();
    assert_eq!(old.trim(), html::stamp(&here.join("..")).unwrap(), "page.bin is old. This makes it anew: cargo run --locked -p app-page --example build");
}

#[test]
fn a_browser_shows_evil_names_as_names() {
    let Some(mut b) = browser::open(1280, 800, false) else { return };
    let mut m = sample::machine(12, 12);
    for (s, e) in m.stands.iter_mut().zip(EVIL) { (s.name, s.stuff) = (e.into(), e.into()); }
    m.title = EVIL.concat();
    m.groups.push(Group { name: EVIL[1].into(), up: None });
    let g = m.groups.len() as u32 - 1;
    m.stands[8].group = Some(g);
    for p in &mut m.poses { p.name = EVIL[0].into(); }
    m.notes = EVIL.iter().enumerate().map(|(i, e)| Note { text: (*e).into(), stand: i as u32, at: Vec3::ZERO, out: Vec3::Z }).collect();
    let (p, _) = saved("evil", &m);
    b.show(&p);
    for t in ["to-parts", "to-notes", "to-cut", "to-measure", "to-apart", "to-move", "to-view"] { b.click(t); b.rest(60); }
    for i in 0..4 { b.says(&format!("(document.querySelectorAll('#rows button')[{i}]||document.body).click()")); b.says(&format!("(document.querySelectorAll('#flags button,#note-rows button')[{i}]||document.body).click()")); }
    b.rest(200);
    assert_eq!(b.says("window.evil"), "undefined");
    assert_eq!(b.says("document.scripts.length+' '+document.images.length"), "1 1", "the two blocks of data go once they are read");
    assert!(b.says("document.getElementById('rows').textContent").contains("<img src=x onerror=window.evil=1>"));
    assert_eq!(b.bad(), Vec::<&String>::new());
    std::fs::remove_file(p).ok();
}

/// How long this browser takes for a picture that is always the same, in milliseconds: 500 things of 400 triangles each, in a small
/// canvas. Some test machines are many times slower at this than any computer that people use, whatever the page does.
const SAME: &str = r#"(()=>{const c=document.createElement('canvas');c.width=576;c.height=360;const g=c.getContext('webgl2'),p=g.createProgram();
for(const [k,t] of [[g.VERTEX_SHADER,'uniform float n;out vec3 v;void main(){float i=float(gl_VertexID/3),k=float(gl_VertexID%3);float a=i*.05+k*2.1+n;v=vec3(k,i*.002,n*.002);gl_Position=vec4(sin(n)*.8+cos(a)*.06,cos(n*1.7)*.8+sin(a)*.06,i*.001,1.);}'],[g.FRAGMENT_SHADER,'in vec3 v;out vec4 o;void main(){o=vec4(normalize(v+.1)*.5+.5,1.);}']]){const s=g.createShader(k);g.shaderSource(s,'#version 300 es\nprecision highp float;'+t);g.compileShader(s);g.attachShader(p,s)}
g.linkProgram(p);g.useProgram(p);g.enable(g.DEPTH_TEST);const n=g.getUniformLocation(p,'n'),one=new Uint8Array(4);let best=1e9;
for(let k=0;k<5;k++){const t=performance.now();g.clear(g.COLOR_BUFFER_BIT|g.DEPTH_BUFFER_BIT);for(let i=0;i<500;i++){g.uniform1f(n,i);g.drawArrays(g.TRIANGLES,0,1200)}g.readPixels(0,0,1,1,g.RGBA,g.UNSIGNED_BYTE,one);best=Math.min(best,performance.now()-t)}
return g.getError()?'broken':best})()"#;

/// The goal of the task: 500 parts below 10 MB, fluid without a graphics card.
#[test]
fn five_hundred_parts_are_small_and_turn_fluidly() {
    let m = sample::machine(500, 48);
    assert!(m.stands.len() >= 500);
    let (p, size) = saved("many", &m);
    assert!(size < 10_000_000, "{size}");
    let Some(mut b) = browser::open(1280, 800, false) else { return };
    let took = b.show(&p);
    b.rest(300);
    // the times at which the browser got a new picture while it is turned
    b.says("(window.at=[],window.going=1,(function f(t){at.push(t);if(going)requestAnimationFrame(f)})(0))");
    b.mouse("mousePressed", 760.0, 300.0, true);
    for i in 0..90 { b.mouse("mouseMoved", 760.0 + f64::from(i) * 3.0, 300.0 + f64::from(i), true); std::thread::sleep(std::time::Duration::from_millis(8)); }
    b.mouse("mouseReleased", 1030.0, 390.0, false);
    let l = b.says("(window.going=0,at.slice(3).map((t,i)=>at[i+4]-t).filter(x=>x>0).join(' '))");
    let mut l: Vec<f64> = l.split(' ').map(|s| s.parse().unwrap()).collect();
    l.sort_by(f64::total_cmp);
    let (mid, most) = (l[l.len() / 2], l[l.len() * 95 / 100]);
    let same: f64 = b.says(SAME).parse().unwrap();
    eprintln!("{size} bytes, open after {} ms, {} pictures, the usual one after {mid:.0} ms, 95 of 100 within {most:.0} ms; always the same takes {same:.0} ms", took.as_millis(), l.len());
    // a computer that does other things at the same time is no reason to fail, a slide show is. Usual is 33 ms, and 0.16 of the same work
    assert!(mid < 70.0_f64.max(0.3 * same), "{l:?}");
    assert_eq!(b.bad(), Vec::<&String>::new());
    std::fs::remove_file(p).ok();
}

#[test]
fn it_works_on_a_phone() {
    let Some(mut b) = browser::open(390, 780, true) else { return };
    let (p, _) = saved("phone", &sample::machine(40, 24));
    b.show(&p);
    b.rest(400);
    for t in ["to-parts", "to-notes", "to-cut", "to-measure", "to-apart", "to-move", "to-view", "to-fit"] {
        b.click(t);
        b.rest(80);
        // no button hangs over the edge, and none is too small for a finger
        assert_eq!(b.says("[...document.querySelectorAll('button,input')].filter(e=>{const r=e.getBoundingClientRect();return r.width>0&&(r.left<-0.5||r.right>innerWidth+0.5)&&!e.closest('#flags')}).map(e=>e.id||e.textContent).join()"), "", "{t}");
        assert_eq!(b.says("[...document.querySelectorAll('button')].filter(e=>{const r=e.getBoundingClientRect();return r.width>0&&(r.width<30||r.height<30)&&!e.closest('#flags')}).map(e=>(e.id||e.textContent||e.className)+' '+e.getBoundingClientRect().width+'x'+e.getBoundingClientRect().height).join()"), "", "{t}");
        assert_eq!(b.says("document.documentElement.scrollWidth<=innerWidth"), "true", "{t}");
    }
    assert_eq!(b.bad(), Vec::<&String>::new());
    std::fs::remove_file(p).ok();
}

/// No two parts alike is the worst there is: nothing can be in the file once for several.
#[test]
fn five_hundred_different_parts_are_below_ten_megabytes() {
    let mut m = sample::machine(500, 48);
    let of: Vec<_> = m.stands.iter().map(|s| m.forms[s.form as usize].clone()).collect();
    for (i, s) in m.stands.iter_mut().enumerate() { s.form = i as u32; }
    m.forms = of;
    // every one a little larger than the one before, so that the packer finds nothing twice either
    for (i, f) in m.forms.iter_mut().enumerate() { let k = |p: &mut [i32; 3]| for v in p { *v = (f64::from(*v) * (1.0 + i as f64 * 0.0013)).round() as i32; }; f.faces.iter_mut().flat_map(|f| &mut f.at).for_each(k); f.edges.iter_mut().flat_map(|e| &mut e.at).for_each(k); }
    let n: usize = m.forms.iter().flat_map(|f| &f.faces).map(|f| f.tri.len()).sum();
    let (p, size) = saved("different", &m);
    eprintln!("{} different parts, {n} triangles: {size} bytes", m.forms.len());
    assert!(size < 10_000_000, "{size}");
    std::fs::remove_file(p).ok();
}

#[test]
fn it_comes_back_when_the_graphics_card_was_taken_away() {
    let Some(mut b) = browser::open(900, 700, false) else { return };
    let (p, _) = saved("lost", &sample::machine(20, 24));
    b.show(&p);
    b.rest(600);
    let was = b.shot();
    b.says("(window.before=1,window.x=document.getElementById('stage').getContext('webgl2').getExtension('WEBGL_lose_context'),x.loseContext(),setTimeout(()=>x.restoreContext(),100),0)");
    b.rest(1200);
    assert_eq!(b.says("document.body.className+' '+window.before"), "ready 1", "it goes on, nothing is loaded again");
    b.rest(600);
    let now = b.shot();
    assert!(was.len().abs_diff(now.len()) < was.len() / 20, "{} {}", was.len(), now.len());
    std::fs::remove_file(p).ok();
}

/// Saved pages are free of the GPL by an exception, which we can only give for code of our own. Whatever else comes into the page has to be looked at first (docs/LICENCES.md).
#[test]
fn only_our_own_code_is_in_the_page() {
    let t = std::process::Command::new(env!("CARGO")).args(["tree", "--locked", "--offline", "-p", "app-page", "--target", "wasm32-unknown-unknown", "-e", "normal", "--prefix", "none", "-f", "{lib}"]).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
    assert!(t.status.success(), "{}", String::from_utf8_lossy(&t.stderr));
    let t = String::from_utf8(t.stdout).unwrap();
    assert_eq!(t.lines().map(|l| l.trim_end_matches(" (*)")).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>(), ["app_joint", "app_page", "app_stage", "ecad_say", "ecad_say_macro", "kern_math"]);
    assert!(app_page::html::page(&sample::machine(4, 8), None).contains("As an exception from it, this page may be copied"));
}
