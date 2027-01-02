//! On Linux the whole way can be walked without a device: the free driver speaks through a socket, and here that is us.
#![allow(unsafe_code)]
#![cfg(target_os = "linux")]
use app_puck::{Axes, Event, Layout, listen};
use std::io::Write;
use std::os::unix::net::UnixListener;
use std::time::Duration;


#[test]
fn it_comes_goes_and_comes_again() {
    let d = std::env::temp_dir().join(format!("puck-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let at = d.join("s");
    // the only test of this file, so nobody else reads it meanwhile
    unsafe { std::env::set_var("SPNAV_SOCKET", &at); }
    let l = UnixListener::bind(&at).unwrap();
    let from = listen(|| {});
    let next = || from.recv_timeout(Duration::from_secs(10)).unwrap();
    for _ in 0..2 {
        let (mut s, _) = l.accept().unwrap();
        assert_eq!(next(), Event::Here("3D mouse".into(), Layout::Spacenavd));
        let mut say = |v: [i32; 8]| s.write_all(&v.map(i32::to_ne_bytes).concat()).unwrap();
        say([0, 350, 0, 0, 0, 0, -35, 8]);
        assert_eq!(next(), Event::Motion(Axes([1.0, 0.0, 0.0, 0.0, 0.0, 0.1])));
        say([1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(next(), Event::Button { number: 1, pressed: true });
        // stopped in the middle of a turn
        drop(s);
        assert_eq!([next(), next()], [Event::Motion(Axes::default()), Event::Gone]);
    }
    std::fs::remove_dir_all(&d).ok();
}

/// The question for the password is a program of the desktop. This one says yes and runs what it is asked to, but in a folder of ours.
#[test]
fn what_allows_it_is_a_small_file() {
    use app_puck::allow::{Denied, FILE, RULES, allow_with};
    use std::os::unix::fs::PermissionsExt;
    let d = std::env::temp_dir().join(format!("allow-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let make = |name: &str, text: String| { let p = d.join(name); std::fs::write(&p, text).unwrap(); std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap(); p.to_string_lossy().into_owned() };
    let yes = make("yes", format!("#!/bin/sh\nudevadm() {{ echo \"$@\" >> {0}/asked; }}\n. /dev/fd/3 3<<END\n$(echo \"$3\" | sed 's#{FILE}#{0}/rules#')\nEND\n", d.display()));
    allow_with(&yes).unwrap();
    assert_eq!(std::fs::read_to_string(d.join("rules")).unwrap(), RULES);
    assert_eq!(std::fs::read_to_string(d.join("asked")).unwrap().lines().count(), 2);
    assert!(RULES.lines().skip(1).all(|l| l.starts_with("SUBSYSTEM==\"hidraw\", KERNELS==\"") && l.ends_with("TAG+=\"uaccess\"")));
    let no = make("no", "#!/bin/sh\nexit 126\n".into());
    assert_eq!(allow_with(&no), Err(Denied::Closed));
    assert!(matches!(allow_with("/nowhere/pkexec"), Err(Denied::Missing(_))));
    std::fs::remove_dir_all(&d).ok();
}
