//! Whole boards full of LEDs on aluminium, from a few lines of script to the finished copper: as strict as people draw them.

use ecad_board::{Board, Layer};
use ecad_geom::{MM, Vec2};
use std::path::{Path, PathBuf};
use std::process::Command;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ecad(words: &[&str], at: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_ecad")).args(words).current_dir(at).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{words:?}: {said}");
    said
}

/// Strings of LEDs at 24 V, each with its own driver, one plug for all.
fn script(strings: usize, long: usize, plug: &str, holes: usize) -> String {
    format!(
        r#"j=add("Connector_Generic:Conn_01x02","J1",30,220,mirror=True,value="24V",footprint="Connector_JST:{plug}")
c=add("Device:C","C1",45,210,value="1uF",footprint="Capacitor_SMD:C_1206_3216Metric")
power("+24V",j.pin(1),c.pin(1))
power("GND",j.pin(2),c.pin(2))
power("PWR_FLAG",j.pin(1),j.pin(2))
for s in range({strings}):
  y=50+45*s
  ds=[add("Device:LED","D"+str({long}*s+i+1),60+18*i,y,rot=180,value="white",footprint="LED_SMD:LED_PLCC_2835") for i in range({long})]
  power("+24V",ds[0].pin("A"))
  for i in range({long}-1):
    wire(ds[i].pin("K"),ds[i+1].pin("A"))
  u=add("Driver_LED:BCR430UW6","U"+str(s+1),215,y-10,value="BCR430UW6",footprint="Package_TO_SOT_SMD:SOT-23-6")
  r=add("Device:R","R"+str(s+1),190,y-20,value="12k",footprint="Resistor_SMD:R_0603_1608Metric")
  label("LAMP"+str(s+1),ds[{long}-1].pin("K"),u.pin("OUT"))
  label("SET"+str(s+1),u.pin("REXT"),r.pin(1))
  power("+24V",u.pin("VS"))
  power("GND",u.pin("GND"),r.pin(2))
for h in range({holes}):
  add("Mechanical:MountingHole","H"+str(h+1),30+15*h,20,value="M3",footprint="MountingHole:MountingHole_3.2mm_M3")
"#
    )
}

fn made(name: &str, script: &str, shape: &str) -> (Folder, Board) {
    let folder = Folder(std::env::temp_dir().join(format!("ecad-cli-{name}-{}", std::process::id())));
    std::fs::create_dir_all(&folder.0).unwrap();
    std::fs::write(folder.0.join("lamp.kern"), script).unwrap();
    ecad(&["new", "lamp"], &folder.0);
    ecad(&["script", "lamp/lamp.kicad_sch", "lamp.kern"], &folder.0);
    ecad(&["make", "lamp/lamp.kicad_sch", "--shape", shape, "--layers", "aluminium"], &folder.0);
    let board = Board::open(&folder.0.join("lamp/lamp.kicad_pcb")).unwrap();
    assert!(board.vias.is_empty() && board.tracks.iter().all(|t| t.layer == Layer::F_CU));
    assert!(board.footprints.iter().all(|f| !f.reference().starts_with("JP")), "no bridges");
    assert_eq!(ecad_metal::check(&board), []);
    (folder, board)
}

fn place(board: &Board, name: &str) -> Vec2 {
    let f = board.footprints.iter().find(|f| f.reference() == name).unwrap();
    f.transform.translate.vec().scaled(1.0 / f64::from(MM))
}

#[test]
fn a_bulb_has_equal_sectors_around_its_drivers() {
    let (_folder, board) = made("bulb", &script(3, 6, "JST_PH_B2B-PH-SM4-TB_1x02-1MP_P2.00mm_Vertical", 0), "circle 60");
    let middle = (1..=18).map(|i| place(&board, &format!("D{i}"))).fold(Vec2::default(), |a, b| a + b.scaled(1.0 / 18.0));
    // Each string and its driver look like the one before, a third of a turn on.
    let pairs = (1..=12).map(|i| (format!("D{i}"), format!("D{}", i + 6))).chain((1..=2).flat_map(|i| ["U", "R"].map(|n| (format!("{n}{i}"), format!("{n}{}", i + 1)))));
    for (a, b) in pairs {
        let turned = middle + (place(&board, &a) - middle).rotated(ecad_geom::Angle(120.0));
        assert!((turned - place(&board, &b)).length() < 0.05, "{a} and {b}");
    }
    // The drivers stand inside of all lights, and along the rings tracks are arcs.
    let far = |name: String| (place(&board, &name) - middle).length();
    let nearest = (1..=18).map(|i| far(format!("D{i}"))).fold(f64::INFINITY, f64::min);
    assert!((1..=3).all(|i| far(format!("U{i}")) < nearest));
    assert!(board.tracks.iter().filter(|t| t.mid.is_some()).count() >= 15);
}

#[test]
fn a_panel_has_straight_rows_and_its_plug_at_the_side() {
    let (_folder, board) = made("panel", &script(4, 7, "JST_PH_S2B-PH-SM4-TB_1x02-1MP_P2.00mm_Horizontal", 4), "100x100");
    let at = |s: usize, i: usize| place(&board, &format!("D{}", 7 * s + i + 1));
    for s in 0..4 {
        assert!((1..7).all(|i| (at(s, i).y - at(s, 0).y).abs() < 1e-3 && (at(s, i).x - at(0, i).x).abs() < 1e-3));
    }
    // All that is no light stands beside the rows, so nothing has to go between two lights.
    let end = at(0, 6).x;
    assert!(["J1", "C1", "U1", "U2", "U3", "U4"].iter().all(|n| place(&board, n).x > end + 2.0));
    // Each step from light to light has its own straight area.
    let areas = board.zones.iter().filter(|z| z.name == ecad_finish::HEAT).count();
    assert!(areas >= 24, "{areas}");
}

#[test]
fn drivers_and_copper_follow_lights_that_are_laid_anew() {
    let (folder, was) = made("anew", &script(3, 6, "JST_PH_B2B-PH-SM4-TB_1x02-1MP_P2.00mm_Vertical", 0), "circle 60");
    let said = ecad(&["pattern", "lamp/lamp.kicad_pcb", "rings", "12", "6", "across", "46", "--route"], &folder.0);
    assert!(said.contains("moved along with them: C1, R1, R2, R3, U1, U2, U3"), "{said}");
    let board = Board::open(&folder.0.join("lamp/lamp.kicad_pcb")).unwrap();
    assert!(board.vias.is_empty() && board.footprints.iter().all(|f| !f.reference().starts_with("JP")), "no bridges");
    assert_eq!(ecad_metal::check(&board), []);
    assert_eq!(place(&was, "J1"), place(&board, "J1"), "a plug stays where it is");
    // Every step from light to light, the supply and the way back are areas of copper.
    let areas = board.zones.iter().filter(|z| z.name == ecad_finish::HEAT).count();
    assert!(areas >= 18, "{areas}");
}
