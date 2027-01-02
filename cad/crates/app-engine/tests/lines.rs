//! Typed lines become steps of a part. What the part is after each of them has to be what the language itself makes of
//! all the lines so far.
use app_doc::steps::*;
use app_doc::Part;
use app_engine::script::{Fact, Said, ask, checked, read, write};
use app_engine::{Built, Engine, Is, Order};
use kern_occt::{Body, Occt};
use kern_script::{Kernel, Options, Runner};
use std::f64::consts::PI;

struct Talk { eng: Engine, run: Runner<Occt>, part: Part, lines: Vec<String> }

fn sizes<'a>(l: impl Iterator<Item = &'a Body>) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = l.map(|b| { let m = Occt.mass(b).unwrap(); (m.volume, m.area) }).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1)));
    v
}

impl Talk {
    fn new() -> Self { Self { eng: Engine::default(), run: Runner::new(Occt), part: Part::new("Talk"), lines: vec![] } }
    fn built(&self) -> Built { self.eng.build(&self.part, &Order::default()).unwrap() }
    fn read(&self, line: &str) -> Result<Said, String> { let b = self.built(); read(&self.eng, &self.part, &b, &write(&self.eng, &self.part, &b), line).map_err(String::from) }
    /// Types a line. What it makes is only kept if it works.
    fn say(&mut self, line: &str) -> Result<String, String> {
        let Said::Part { part, made, on, say } = self.read(line)? else { return Err("that is no step".into()) };
        checked(&self.eng, &part, &made, &on, &Order::default()).unwrap()?;
        self.part = *part;
        self.lines.push(line.into());
        Ok(say.into())
    }
    /// Types a line and holds the part against the language.
    #[track_caller]
    fn both(&mut self, line: &str) -> String {
        let s = self.say(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        self.same();
        s
    }
    #[track_caller]
    fn same(&mut self) {
        let text = self.lines.join("\n") + "\n";
        let b = self.built();
        for (d, s) in b.steps.iter().zip(&self.part.steps) { assert_eq!(d.is, Is::Fine, "{text}{} ({:?})", s.name, s.does); }
        let script = write(&self.eng, &self.part, &b);
        let r = self.run.run(&text, &Options::default());
        assert!(r.ok(), "{text}\n{r}");
        for (name, holds) in &script.holds {
            let is = sizes(holds.iter().map(|n| &b.body(*n).unwrap().body));
            let should = sizes(r.bodies.iter().find(|x| x.0 == *name).unwrap_or_else(|| panic!("no {name}\n{text}\n{}", script.text())).1.iter());
            let near = |a: f64, b: f64| (a - b).abs() < 1e-6 * b.abs().max(1.0);
            assert!(is.len() == should.len() && is.iter().zip(&should).all(|(a, b)| near(a.0, b.0) && near(a.1, b.1)), "{text}\n{name} is {is:?}\ninstead of {should:?}\n{}", script.text());
        }
    }
    fn last(&self) -> &Does { &self.part.steps.last().unwrap().does }
    fn volume(&self) -> f64 { self.built().bodies.iter().map(|b| Occt.mass(&b.body).unwrap().volume).sum() }
}
#[track_caller]
fn all(lines: &[&str]) -> Talk { let mut t = Talk::new(); for l in lines { t.both(l); } t }

#[test]
fn a_plate_with_holes() {
    let mut t = all(&["b=box(80,60,10)", "b.fillet(5,Z)", "b.hole(6.6,at=grid(2,2,60,40),cbore=[11,6])", "b.chamfer(1,top,outer)", "b.hole(8,at=[0,0],csink=[16,90],name=\"drain\")"]);
    assert_eq!(t.part.steps.len(), 5);
    assert_eq!(t.part.steps[4].name, "Drain");
    // on the top, so it follows when the plate gets thicker
    assert!(matches!(t.last(), Does::Hole(Hole { on: On::Face(_), .. })));
    assert_eq!(t.both("b.hole(3,at=ring(6,15))"), "6 holes");
    assert!(matches!(t.last(), Does::Hole(Hole { circle: Some(c), .. }) if c.n.0 == "6" && c.d.0 == "30"));
    t.both("b.chamfer(0.5,\"drain\",bottom)");
}

#[test]
fn bosses_and_pockets() {
    let mut t = all(&["b=box(60,40,10)", "b+=cylinder(8,15).at(-15,0,10)", "b-=box(20,20,5).at(15,0,5)", "b-=box(6,6,20).at(15,0,0)", "b.fillet(2,concave)"]);
    let on: Vec<bool> = t.part.steps[1..4].iter().map(|s| matches!(&s.does, Does::Simple(Simple { on: On::Face(_), .. }))).collect();
    assert_eq!(on, [true; 3], "they stand on faces of the part");
    assert!(matches!(&t.part.steps[3].does, Does::Simple(Simple { to: To::Through, .. })), "a cut through everything stays one");
    // from below, from the sides, and one that ends in the air above
    t.both("b-=box(10,10,4).at(-15,0,0)");
    t.both("b-=cylinder(d=6,h=100,axis=Y,center=True).at(0,0,5)");
    t.both("b-=box(12,4,30).at(-15,0,20)");
    t.both("b+=box(4,10,3).at(32,0,2)");
    t.both("b&=box(200,30,100)");
}

#[test]
fn smooth_rounds() {
    let mut t = all(&["b=box(60,40,10)", "b.fillet(6,Z)", "b.fillet(2,top,smooth=True)", "b.fillet(1,bottom)"]);
    let smooth: Vec<bool> = t.part.steps.iter().filter_map(|s| if let Does::Round(r) = &s.does { Some(r.smooth) } else { None }).collect();
    assert_eq!(smooth, [false, true, false]);
    t.both("b-=box(20,10,4).at(0,0,6)");
    t.both("b.fillet(1,Z and concave,smooth=True)");
}

#[test]
fn shapes_that_lie_or_hang() {
    let mut t = all(&["b=box(20,20,20)", "b+=cylinder(4,6).on(b,right)", "b+=cylinder(3,10,axis=-X).at(-10,5,15)", "b-=rect(6,4).extrude(-5).on(b,front)", "b+=rect(6,4,r=1).extrude(7).rotate(X,180).at(3,2,0)"]);
    t.both("b+=box(4,8,3).rotate(Z,90).at(0,0,20)");
    t.both("b-=box(3,9,50).rotate(Z,30).at(0,0,-10)");
    t.both("b+=slot(12,4).extrude(3).rotate(Z,90).at(z=20)");
    assert!(t.say("b+=box(4,4,4).rotate(X,30)").unwrap_err().contains("tilted"));
}

#[test]
fn drawn_shapes_become_sketches() {
    let mut t = all(&["b=poly([0,0],[40,0],[40,10],[10,10],[10,30],[0,30],r=2).extrude(8)", "b+=ngon(6,across=12).extrude(12).at(20,5,0)", "b-=(rect(10,4)+circle(3)).extrude(20).at(33,5,-5)", "b-=poly([0,0],[4,0],arc([6,2],[4,4]),[0,4]).extrude(3).at(3,20,5)"]);
    assert!(matches!(&t.part.steps[0].does, Does::Sketch(_)));
    let b = t.built();
    let s = &b.flats[&t.part.steps[0].id].plan.sketch;
    assert!(s.constraints().len() > 12, "level and upright lines and smooth corners are held: {}", s.constraints().len());
    t.both("b+=ellipse(5,3).extrude(2).at(20,20,0)");
}

#[test]
fn several_at_once() {
    let mut t = all(&["b=cylinder(30,6)", "b-=cylinder(3,20).at(ring(6,20),z=-5)", "b+=box(4,4,10).at(grid(2,2,12,12),z=6)", "b-=box(2,10,20).at(28,0,-5).around(8)", "b-=cylinder(1,10).at([[0,0],[5,0],[0,5]])"]);
    assert_eq!(t.part.steps.iter().filter(|s| matches!(s.does, Does::Pattern(_))).count(), 3);
    t.both("b+=sphere(1).at([[0,-10,6],[10,-10,6]])");
    t.both("b.hole(1,at=[[x,-6] for x in [-4,0,4]])");
    assert_eq!(t.both("b-=cylinder(0.5,30).at(ring(3,9,start=30),z=-5)"), "Cut away");
}

#[test]
fn walls_and_solids() {
    all(&["b=box(50,40,20)", "b.draft(3,left,right)", "b.shell(2,top)"]);
    all(&["b=box(50,40,20)", "b.shell(3,name=\"void\")"]);
    all(&["b=box(30,20,15)", "b.draft(4,at=[0,0,5])"]);
    all(&["b=box(30,20,15)", "b.draft(-2,front,pull=Z)", "b.draft(3,right,pull=-Y)"]);
    let mut t = all(&["b=box(30,30,10)", "b+=sphere(6).at(0,0,10)", "b-=cone(2,5,3).at(10,10,7)", "b+=torus(10,1.5).at(0,0,10)", "b+=cone(5,0,8).rotate(X,180)", "b-=sphere(d=4).at(15,0,5)", "b+=cone(2,1,4,axis=-Y).at(0,-15,5)"]);
    assert_eq!(t.both("b.chamfer(1,left and top,d2=2,on=left)"), "1 edge chamfered");
    t.both("b.chamfer(1,right and top,d2=2,on=top)");
}

#[test]
fn several_bodies() {
    let mut t = all(&["b=box(20,20,5)", "lid=box(20,20,2).at(0,0,10)", "lid.at(5,0,0)", "lid.rotate(Z,45)", "c=b.at(50,0,0)", "c.rotate(X,90,at=[50,0,0])", "b+=b.mirror(X,at=[10,0,0])"]);
    let b = t.built();
    assert_eq!(b.bodies.len(), 3);
    assert!(b.bodies.iter().any(|s| t.part.look(s.id).name == "Lid"));
    t.both("lid.fillet(1,Z)");
    // joined with air between them they stay two, and one once they touch
    let mut far = Talk { part: t.part.clone(), ..Talk::new() };
    far.say("b+=lid").unwrap();
    assert_eq!(far.built().bodies.len(), 3);
    t.say("lid.at(0,0,-5)").unwrap();
    t.say("b+=lid").unwrap();
    assert_eq!(t.built().bodies.len(), 2);
}

#[test]
fn numbers_keep_their_names() {
    let mut t = Talk::new();
    assert_eq!(t.say("w=30").unwrap(), "New: w is 30");
    t.say("wall=w/10").unwrap();
    t.say("b=box(w,w/2,10)").unwrap();
    t.say("b.fillet(wall,Z)").unwrap();
    t.say("b.hole(wall*2,at=[w/4,0])").unwrap();
    let v = |w: f64| { let r = w / 10.0; w * w / 2.0 * 10.0 - (4.0 - PI) * r * r * 10.0 - PI * r * r * 10.0 };
    assert!((t.volume() - v(30.0)).abs() < 1e-6);
    assert_eq!(t.say("w=40").unwrap(), "w is 40 now");
    assert!((t.volume() - v(40.0)).abs() < 1e-6);
    assert_eq!(t.say("w+=2").unwrap(), "w is 42 now");
    assert_eq!(t.say("wall*=1.5").unwrap(), "wall is 6.3 now");
    assert_eq!(t.say("w=wall").unwrap_err(), "This number and wall need each other");
    assert_eq!(t.say("3x=4").is_err(), true);
    assert_eq!(t.say("top=4").unwrap_err(), "top has a meaning already. Give the number another name.");
    assert_eq!(t.say("b=5").is_err(), true);
}

#[test]
fn a_blind_hole_ends_in_a_tip() {
    let mut t = all(&["b=box(40,30,20)"]);
    assert_eq!(t.say("b.hole(4,on=right,at=[0,5],depth=8)").unwrap(), "1 hole, with the tip of a drill");
    assert!((t.volume() - (24000.0 - PI * 4.0 * (8.0 + 2.0 / 59f64.to_radians().tan() / 3.0))).abs() < 1e-6);
    let mut t = all(&["b=box(60,40,8)", "b+=cylinder(10,12).at(0,0,8)"]);
    // two holes from above that begin on different faces
    t.both("b.hole(5,at=[[0,0],[20,0]],cbore=[9,3])");
    assert_eq!(t.part.steps.iter().filter(|s| matches!(s.does, Does::Hole(_))).count(), 2);
    t.both("b.hole(4,at=[-20,0],on=bottom,csink=[8,90])");
    // across a round shaft
    let mut t = all(&["b=cylinder(10,40)"]);
    t.both("b.hole(4,on=right,at=[0,20])");
    assert!(t.say("b.hole(4,on=right,at=[0,10],depth=5)").unwrap_err().contains("not flat"));
}

#[test]
fn what_does_not_work_says_why() {
    let mut t = all(&["b=box(20,20,5)", "b+=cylinder(5,10,name=\"pin\").at(0,0,5)"]);
    t.both("b.fillet(1,\"pin\",top)");
    let mut no = |l: &str, w: &str| { let e = t.say(l).unwrap_err(); assert!(e.contains(w), "{l}: {e:?}"); };
    no("b.fillet(20,Z)", "does not fit");
    no("b.fillet(1,Z,smooth=3)", "True or False");
    no("b.fillet(1,\"pan\")", "No step is called pan. There are");
    no("b.fillet(1,sphere)", "That does not choose edges");
    no("b.fillet(top)", "How big?");
    no("b.fillet(1,torus and top)", "That does not choose edges");
    no("b.filet(1,top)", "no step");
    no("b.fillet(1", "");
    no("q", "Nothing is called q");
    no("box(3,4,5)", "Add it or cut it away: b+=box(3,4,5) or b-=box(3,4,5)");
    no("b-=box(5,5,5).at(100,0,0)", "");
    no("for i in range(3): b.hole(1,at=[i,0])", "A loop has no step of its own");
    no("b.section(Z,2)", "no step for .section");
    no("b.hole(5,at=[50,0])", "The hole at [50,0] is beside the part");
    no("b+=rect(5,5)", "is flat. Pull it up with .extrude(h).");
    no("b.fillet(1,circle,n=7)", "not 7");
    no("export(b,\"x.step\")", "written with Export");
    assert_eq!(t.part.steps.len(), 3);
}

#[test]
fn questions_are_answered() {
    let mut t = all(&["b=box(20,30,5)", "b.hole(4,at=ring(3,6),name=\"screws\")", "lid=box(5,5,5).at(0,0,20)"]);
    let v = 3000.0 - 3.0 * PI * 4.0 * 5.0;
    let Ok(Said::Fact(Fact::Volume(x))) = t.read("b.volume") else { panic!() };
    assert!((x - v).abs() < 1e-6);
    assert!(matches!(t.read("b.size"), Ok(Said::Fact(Fact::Size(s))) if (s.y - 30.0).abs() < 1e-6));
    assert!(matches!(t.read("2+3*4"), Ok(Said::Fact(Fact::Number(14.0)))));
    let Ok(Said::Picks { on, say }) = t.read("b.edges(\"screws\",top)") else { panic!() };
    assert_eq!((on.len(), say.english()), (3, "3 edges: 3 circle r 2"));
    assert!(matches!(t.read("b.faces(round).count"), Ok(Said::Fact(Fact::Number(3.0)))));
    let b = t.built();
    let mut run = Runner::new(Occt);
    let mut q = |l: &str| { assert!(matches!(t.read(l), Ok(Said::Ask)), "{l}"); ask(&mut run, &t.eng, &t.part, &b, l, &Options::default()) };
    assert_eq!(q("dist(b,lid)").unwrap(), "15");
    assert_eq!(q("b.volume>2000 and b.edges(top).count>3").unwrap(), "True");
    assert_eq!(q("print(b.size,1+1)").unwrap(), "[20,30,5] 2");
    assert_eq!(q("b.edges(\"screws\",bottom).count+1").unwrap(), "4");
    assert!(q("b.inside(0,0)").is_ok());
    let e = q("dist(b,box(3,3))").unwrap_err();
    assert!(e.contains("Box needs h"), "{e:?}");
    let _ = &mut t;
}

#[test]
fn bodies_grow() {
    let mut t = all(&["b=box(20,30,5)", "b+=cylinder(4,6).at(5,0,5)", "b.scale(2)", "b.scale([1,1,1.5])", "b.scale([0.5,2,1],at=[10,0,4])", "c=b.scale([2,1,1],at=[100,0,0])", "c.scale(0.5,at=[0,0,3])", "c.hole(3)"]);
    let v = t.volume();
    t.say("k=1.5").unwrap();
    t.say("b.scale([k,1,2*k])").unwrap();
    let Does::Move(m) = t.last() else { panic!() };
    assert!(m.each && m.sx.0.contains('k') && m.sz.0.contains('k') && m.sy.0 == "100", "{m:?}");
    assert!(t.volume() > v);
    assert_eq!(t.say("b.scale([1,0,1])").unwrap_err(), "Every factor has to be more than zero");
    assert!(t.say("b.scale()").unwrap_err().contains("b.scale(2)"));
}
