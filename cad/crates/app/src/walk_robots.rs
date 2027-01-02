//! Robots at the desk: an assembly goes out to the simulators and comes back, a file opens with joints that work, and damaged ones say why not.
use crate::app::Sheet;
use crate::walk::Desk;
use app_doc::app_joint::JointId;
use app_robot::{Form, Kind, Robot, read};
use std::path::{Path, PathBuf};

const ARM: &str = r#"<robot name="Little arm">
  <material name="orange"><color rgba="1 0.5 0 1"/></material>
  <link name="foot"><inertial><mass value="2"/><inertia ixx="0.01" iyy="0.01" izz="0.01" ixy="0" ixz="0" iyz="0"/></inertial>
    <visual><origin xyz="0 0 0.05"/><geometry><cylinder radius="0.06" length="0.1"/></geometry></visual></link>
  <link name="upper"><inertial><origin xyz="0 0 0.15"/><mass value="1.5"/><inertia ixx="0.01" iyy="0.01" izz="0.002" ixy="0" ixz="0" iyz="0"/></inertial>
    <visual><origin xyz="0 0 0.15"/><geometry><box size="0.05 0.05 0.3"/></geometry><material name="orange"/></visual>
    <collision><origin xyz="0 0 0.15"/><geometry><box size="0.06 0.06 0.3"/></geometry></collision></link>
  <link name="rod"><inertial><origin xyz="0 0 0.1"/><mass value="0.5"/><inertia ixx="0.002" iyy="0.002" izz="0.0002" ixy="0" ixz="0" iyz="0"/></inertial>
    <visual><origin xyz="0 0 0.1"/><geometry><box size="0.02 0.02 0.2"/></geometry></visual></link>
  <joint name="shoulder" type="revolute"><parent link="foot"/><child link="upper"/><origin xyz="0 0 0.1"/><axis xyz="0 1 0"/><limit lower="-1.5" upper="1.5" effort="40" velocity="3"/></joint>
  <joint name="slide" type="prismatic"><parent link="upper"/><child link="rod"/><origin xyz="0 0 0.3"/><axis xyz="0 0 1"/><limit lower="0" upper="0.1" effort="100" velocity="0.5"/></joint>
</robot>"#;

impl Desk {
    fn robot(name: &str, file: &str, text: &str) -> (Self, PathBuf) {
        let mut d = Self::new(name);
        std::fs::create_dir_all(&d.home).unwrap();
        let p = d.home.join(file);
        std::fs::write(&p, text).unwrap();
        d.go(&format!("open {}; wait 800", p.display()));
        (d, p)
    }
    /// Saves what the open page for exporting offers, and reads it again.
    fn sent(&mut self, name: &str) -> (PathBuf, Robot) {
        let p = self.home.join(name);
        self.s.f.app.write_export(p);
        self.s.rest().unwrap();
        let t = match &self.app().sheet { Some(Sheet::Ask(a)) => a.text.english().to_string(), _ => self.told().to_string() };
        assert!(t.is_empty() || t.starts_with("The robot is in the folder"), "{t}"); // on a busy computer the message is gone by now
        self.s.f.app.sheet = None;
        let dir = self.home.join(Path::new(name).file_stem().unwrap());
        let main = match Path::new(name).extension().unwrap().to_str().unwrap() { "urdf" => dir.join(format!("urdf/{}.urdf", dir.file_name().unwrap().to_string_lossy())), "sdf" => dir.join("model.sdf"), _ => dir.join(name) };
        let r = read(&main).unwrap_or_else(|e| panic!("{}: {}", main.display(), e.english()));
        (main, r)
    }
    fn shot(&mut self, name: &str) { if let Ok(to) = std::env::var("SHOTS") { self.go(&format!("shot {to}/{name}.png")); } }
}

#[test]
fn an_assembly_goes_to_all_three() {
    let mut d = Desk::new("robot-out");
    d.bring_barrier(false);
    let grams = d.app().asm().unwrap().mass(None).1;
    d.go("click Robot for a simulator; wait 800");
    assert!(d.says("Export Barrier") && d.says("Joints that move") && d.says("Free to walk and fall"), "{}", d.told());
    d.shot("robot-export");
    for s in ["1280x720", "960x600", "1600x940"] { let z = crate::shot::size_of(s).unwrap(); d.s.f.resize(z, 1.0); d.s.f.tick(); d.s.f.view(); let c = d.s.cut(); assert!(c.is_empty(), "{s}: {c:?}"); }
    for (tab, end) in [("URDF", "urdf"), ("SDF", "sdf"), ("MJCF", "xml")] {
        if !d.says("Export Barrier") { d.go("click Robot for a simulator; wait 800"); }
        // the word stands beside the way, too
        let at = d.s.place(tab, usize::from(d.s.place(tab, 1).is_some())).unwrap();
        d.go(&format!("click {} {}; wait 500", at.x + at.w / 2.0, at.y + at.h / 2.0));
        let (_, r) = d.sent(&format!("gate{end}.{end}"));
        let j: Vec<_> = r.joints.iter().filter(|j| j.kind == Kind::Turn).collect();
        assert_eq!((r.links.iter().filter(|l| !l.looks.is_empty()).count(), j.len(), r.motors.len()), (2, 1, if end == "xml" { 1 } else { r.motors.len() }), "{end}: the post and the board stand still, so they are one link");
        assert!((j[0].lo.unwrap().to_degrees() + 2.0).abs() < 1e-6 && (j[0].hi.unwrap().to_degrees() - 95.0).abs() < 1e-6);
        assert!((r.mass() * 1000.0 - grams).abs() < 1e-6 * grams, "{end}: {} kg, {grams} g", r.mass());
    }
    // again into the same folder, and never into one that is something else
    std::fs::create_dir_all(d.home.join("mine")).unwrap();
    std::fs::write(d.home.join("mine/letter.txt"), "keep").unwrap();
    d.go("click Robot for a simulator; wait 800");
    d.s.f.app.write_export(d.home.join("mine.xml"));
    d.s.rest().unwrap();
    assert!(d.home.join("mine_2/urdf/mine_2.urdf").is_file() && std::fs::read_dir(d.home.join("mine")).unwrap().count() == 1);
}
#[test]
fn a_robot_opens_with_joints_that_work() {
    let (mut d, _) = Desk::robot("robot-in", "arm.urdf", ARM);
    let short = d.app().came.as_ref().unwrap().short.english(); // the message itself is gone by now on a busy computer
    assert!(short.contains("3 links, 2 joints that move, 4 kg"), "{short}");
    let a = d.app().asm().expect("no assembly is open");
    assert!((a.mass(None).1 - 4000.0).abs() < 1e-9 && a.open(None) == 0 && a.pieces.len() == 3);
    let of = |n: &str| a.doc.mech.joints().iter().find(|j| j.name == n).map(|j| j.id).unwrap();
    let (turn, way): (JointId, JointId) = (of("shoulder"), of("slide"));
    // it goes as far as the file says, and no farther
    let mut m = a.doc.mech.clone();
    m.drive(turn, 85.0).unwrap();
    m.drive(way, 100.0).unwrap();
    assert!(m.drive(turn, 87.0).is_err() && m.drive(way, 101.0).is_err());
    d.shot("robot-arm");
    d.go("click upper; wait 200");
    assert!(d.says("As its file says") && d.says("1.5 kg"));
    d.go("click Weigh it by its material; wait 200");
    assert!(!d.says("As its file says") && d.app().asm().unwrap().open(None) == 1);
    d.go("key Ctrl Z; wait 200");
    assert_eq!(d.app().asm().unwrap().open(None), 0);
    // out again as another kind: the same numbers
    d.go("key Escape");
    d.s.f.app.open_robot();
    d.s.rest().unwrap();
    let (_, r) = d.sent("back.urdf");
    let j = &r.joints[r.joint("shoulder").unwrap()];
    assert_eq!((j.lo, j.hi, j.force, j.speed), (Some(-1.5), Some(1.5), Some(40.0), Some(3.0)));
    let h = r.links[r.link("upper").unwrap()].heavy.unwrap();
    assert!((h.mass - 1.5).abs() < 1e-12 && (h.middle.z - 0.15).abs() < 1e-12 && (r.mass() - 4.0).abs() < 1e-12);
}
#[test]
fn a_robot_is_saved_with_the_project() {
    let (mut first, p) = Desk::robot("robot-keep", "arm.urdf", ARM);
    let to = p.with_file_name("arm.cad");
    let was = first.app().asm().unwrap().doc.clone();
    first.s.f.app.save_to(to.clone());
    first.s.rest().unwrap();
    let kept = app_doc::Project::open(&to).unwrap();
    let a = kept.items.iter().find_map(|i| i.assembly()).unwrap();
    assert!(!was.robot.none() && a.robot == was.robot && a.mech == was.mech);
    // and opened anew at another desk
    let mut d = Desk::new("robot-kept");
    d.go(&format!("open {}; wait 500", to.display()));
    assert!((d.app().asm().unwrap().mass(None).1 - 4000.0).abs() < 1e-9);
}
#[test]
fn what_is_no_robot_says_why() {
    for (file, text, why) in [
        ("a.xml", "<note>Milk</note>", "it is no robot"),
        ("b.urdf", "<robot name=\"x\"><link name=\"a\">", "cannot be opened"),
        ("c.urdf", "<robot name=\"x\"><link name=\"a\"/><link name=\"b\"/><joint name=\"j\" type=\"fixed\"><parent link=\"a\"/><child link=\"c\"/></joint></robot>", "c"),
        ("d.sdf", "", "cannot be opened"),
        ("e.xml", "<mujoco><worldbody><body><joint type=\"spin\"/></body></worldbody></mujoco>", "cannot be opened"),
    ] {
        let (d, _) = Desk::robot(&format!("robot-bad-{}", &file[..1]), file, text);
        assert!(d.told().contains("cannot be opened") && d.told().contains(why), "{file}: {}", d.told());
    }
    assert_eq!(Form::of("<robot/>"), Some(Form::Urdf));
}
