use super::*;

/// One that has a bit of everything.
const ARM: &str = r#"<?xml version="1.0"?><!-- made for this test -->
<robot name="arm">
  <material name="blue"><color rgba="0 0 1 1"/></material>
  <link name="base"><inertial><origin xyz="0 0 0.05"/><mass value="2"/><inertia ixx="0.01" iyy="0.01" izz="0.01" ixy="0" ixz="0" iyz="0"/></inertial>
    <visual><origin xyz="0 0 0.05"/><geometry><box size="0.2 0.2 0.1"/></geometry><material name="blue"/></visual>
    <collision><origin xyz="0 0 0.05"/><geometry><box size="0.2 0.2 0.1"/></geometry></collision></link>
  <link name="upper"><inertial><origin xyz="0 0 0.2" rpy="0.1 0.2 0.3"/><mass value="1"/><inertia ixx="0.01" iyy="0.0115" izz="0.002" ixy="0.0001" ixz="0" iyz="0"/></inertial>
    <visual><origin xyz="0 0 0.2"/><geometry><cylinder radius="0.03" length="0.4"/></geometry></visual></link>
  <link name="hand"><inertial><mass value="0.3"/><inertia ixx="0.001" iyy="0.001" izz="0.001" ixy="0" ixz="0" iyz="0"/></inertial></link>
  <link name="left"><inertial><mass value="0.05"/><inertia ixx="1e-5" iyy="1e-5" izz="1e-5" ixy="0" ixz="0" iyz="0"/></inertial></link>
  <link name="right"><inertial><mass value="0.05"/><inertia ixx="1e-5" iyy="1e-5" izz="1e-5" ixy="0" ixz="0" iyz="0"/></inertial></link>
  <joint name="shoulder" type="revolute"><origin xyz="0 0 0.1" rpy="0 0 1.5707963267948966"/><parent link="base"/><child link="upper"/><axis xyz="0 1 0"/><limit lower="-1" upper="2" effort="30" velocity="3"/><dynamics damping="0.1" friction="0.2"/></joint>
  <joint name="wrist" type="continuous"><origin xyz="0 0 0.4"/><parent link="upper"/><child link="hand"/><axis xyz="0 0 1"/></joint>
  <joint name="l" type="prismatic"><origin xyz="0 0.02 0.05"/><parent link="hand"/><child link="left"/><axis xyz="0 1 0"/><limit lower="0" upper="0.04" effort="10" velocity="1"/></joint>
  <joint name="r" type="prismatic"><origin xyz="0 -0.02 0.05"/><parent link="hand"/><child link="right"/><axis xyz="0 -1 0"/><limit lower="0" upper="0.04" effort="10" velocity="1"/><mimic joint="l"/></joint>
</robot>"#;
fn all(r: &Robot) -> [(Form, String); 3] { let n = |p: &Path| p.display().to_string(); [(Form::Urdf, urdf::write(r, &n).0), (Form::Sdf, sdf::write(r, &n).0), (Form::Mjcf, mjcf::write(r, &n).0)] }

#[test]
fn an_arm_goes_through_all_three_and_stays() {
    let r = read_text(ARM).unwrap();
    assert_eq!((r.links.len(), r.joints.len(), r.notes.len()), (5, 4, 0));
    assert!((r.mass() - 3.4).abs() < 1e-12);
    let mut q = r.zero();
    (q[0][0], q[1][0], q[2][0]) = (std::f64::consts::FRAC_PI_2, 0.3, 0.01);
    r.along(&mut q);
    assert_eq!(q[3][0], 0.01);
    // turned about its own y, which points along -x of the world: it leans to +y there
    let at = r.places(&q);
    assert!((at[2].at - Vec3::new(0.0, 0.4, 0.1)).norm() < 1e-12, "{:?}", at[2].at);
    for (f, t) in all(&r) {
        assert_eq!(Form::of(&t), Some(f));
        let b = read_text(&t).unwrap_or_else(|e| panic!("{f:?}: {}\n{t}", e.english()));
        assert!((b.mass() - 3.4).abs() < 1e-12, "{f:?}");
        let mut p = b.zero();
        for (i, j) in r.joints.iter().enumerate() { let k = b.joint(&j.name).unwrap(); p[k] = q[i].clone(); assert_eq!((b.joints[k].lo, b.joints[k].hi, b.joints[k].damping, b.joints[k].force), (j.lo, j.hi, j.damping, j.force), "{f:?} {}", j.name); assert_eq!(b.joints[k].follows.is_some(), j.follows.is_some()); }
        let to = b.places(&p);
        for (i, l) in r.links.iter().enumerate() { let k = b.link(&l.name).unwrap(); assert!((to[k].at - at[i].at).norm() < 1e-10 && to[k].angle_to(&at[i]) < 1e-6, "{f:?} {}", l.name); assert_eq!((b.links[k].looks.len(), b.links[k].hits.len()), (l.looks.len(), l.hits.len())); for (x, y) in b.links[k].heavy.unwrap().about.iter().zip(l.heavy.unwrap().about) { assert!((x - y).abs() < 1e-12, "{f:?} {}: {x} for {y}", l.name); } }
        assert_eq!(all(&b).iter().find(|a| a.0 == f).unwrap().1, t, "{f:?} once more");
    }
}
#[test]
fn several_joints_in_one_body_of_mujoco() {
    let r = read_text(r#"<mujoco model="two"><compiler angle="degree"/><worldbody><geom type="plane" size="1 1 1"/><light pos="0 0 3"/>
      <body name="car" pos="0 0 0.5"><joint name="x" type="slide" axis="1 0 0"/><joint name="turn" axis="0 0 1" pos="0.1 0 0" range="-90 90" ref="30"/><geom type="box" size="0.1 0.2 0.3"/>
        <body name="eye" pos="0.1 0 0"><joint name="look" type="ball"/><geom size="0.05" mass="0.2"/></body></body>
      <body name="loose" pos="1 0 1"><freejoint/><geom type="capsule" fromto="0 0 0 0 0 1" size="0.1" rgba="1 0 0 1" contype="0" conaffinity="0"/></body></worldbody>
      <actuator><position name="m" joint="turn" kp="20" ctrlrange="-1 1"/></actuator><keyframe><key name="home" qpos="0.2 0.4 1 0 0 0 1 0 1 1 0 0 0"/></keyframe></mujoco>"#).unwrap();
    assert_eq!((r.links.len(), r.links.iter().filter(|l| l.between).count(), r.joints.len(), r.loose.len()), (5, 1, 3, 1));
    assert!((r.links[r.link("car").unwrap()].heavy.unwrap().mass - 48.0).abs() < 1e-9);
    // it is drawn while it stands at 30°
    let mut q = r.zero();
    q[r.joint("turn").unwrap()][0] = 30f64.to_radians();
    let car = r.places(&q)[r.link("car").unwrap()];
    assert!((car.at - Vec3::new(0.0, 0.0, 0.5)).norm() < 1e-12 && car.angle_to(&app_joint::Place::HOME) < 1e-6);
    assert_eq!(r.stances[0].at.len(), 3);
    let (t, _) = mjcf::write(&r, &|p| p.display().to_string());
    let b = read_text(&t).unwrap();
    assert_eq!(mjcf::write(&b, &|p| p.display().to_string()).0, t);
    assert_eq!((b.links.len(), b.joints.len(), b.motors.len(), b.loose.len()), (5, 3, 1, 1), "{t}");
    // the others need links between, and three hinges for the ball
    for (f, t) in all(&r) { let b = read_text(&t).unwrap(); assert!((b.mass() - r.mass()).abs() < 1e-3, "{f:?}"); }
}
#[test]
fn what_is_damaged_ends_in_a_sentence() {
    let r = read_text(ARM).unwrap();
    for (_, t) in all(&r) {
        for cut in (0..t.len()).step_by(37) { if t.is_char_boundary(cut) { assert!(read_text(&t[..cut]).is_err()); } }
        // any number or word may be wrong
        for (i, _) in t.match_indices('"').step_by(3) { let bad = format!("{}nan{}", &t[..i], &t[i..]); let _ = read_text(&bad); let bad = format!("{}{}", &t[..i], &t[i + 1..]); assert!(read_text(&bad).is_err()); }
    }
    for t in ["", "<robot/>", "<robot name=\"a\"/>", "<sdf version=\"1.7\"/>", "<mujoco/>", "hello", "<robot><link name=\"a\"/><joint name=\"j\" type=\"fixed\"><parent link=\"a\"/><child link=\"a\"/></joint></robot>"] { assert!(read_text(t).is_err(), "{t}"); }
}
#[test]
fn a_recipe_becomes_a_robot() {
    let dir = std::env::temp_dir().join(format!("app-robot-recipe-{}", std::process::id()));
    // the folder is called otherwise than the package in it
    let put = |f: &str, t: &str| { let p = dir.join(f); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, t).unwrap(); };
    put("fetched-main/package.xml", "<package><name>arm_parts</name></package>");
    put("fetched-main/urdf/link.xacro", r#"<robot xmlns:xacro="http://www.ros.org/wiki/xacro"><xacro:macro name="bar" params="name long parent:=none *at">
      <link name="${name}"><inertial><mass value="${long * density}"/><inertia ixx="1" iyy="1" izz="1" ixy="0" ixz="0" iyz="0"/></inertial></link>
      <xacro:unless value="${parent == 'none'}"><joint name="${name}_turns" type="revolute"><xacro:insert_block name="at"/><parent link="${parent}"/><child link="${name}"/><axis xyz="0 0 1"/><limit lower="${-pi/2}" upper="${radians(45)}" effort="1" velocity="1"/></joint></xacro:unless>
    </xacro:macro></robot>"#);
    put("fetched-main/config/sizes.yaml", "upper: {long: 0.4}\n");
    put("arm/arm.urdf.xacro", r#"<robot name="arm" xmlns:xacro="http://www.ros.org/wiki/xacro"><xacro:arg name="heavy" default="true"/><xacro:property name="density" value="${10 if '$(arg heavy)' == 'true' else 1}"/>
      <xacro:include filename="$(find arm_parts)/urdf/link.xacro"/><xacro:property name="s" value="${xacro.load_yaml('$(find arm_parts)/config/sizes.yaml')}"/>
      <xacro:bar name="foot" long="0.1"><origin/></xacro:bar><xacro:bar name="upper" parent="foot" long="${s['upper']['long']}"><origin xyz="0 0 0.1"/></xacro:bar></robot>"#);
    let r = read(&dir.join("arm/arm.urdf.xacro"));
    put("arm/lost.xacro", r#"<robot name="arm" xmlns:xacro="http://www.ros.org/wiki/xacro"><xacro:include filename="$(find other_parts)/a.xacro"/></robot>"#);
    let lost = read(&dir.join("arm/lost.xacro")).unwrap_err();
    std::fs::remove_dir_all(&dir).unwrap();
    let r = r.unwrap();
    assert_eq!((r.links.len(), r.joints.len(), r.joints[0].lo.unwrap(), r.joints[0].hi.unwrap()), (2, 1, -std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_4));
    assert!((r.mass() - 5.0).abs() < 1e-12 && r.joints[0].at.at.z == 0.1);
    assert!(lost.contains("other_parts"), "{lost:?}");
}
