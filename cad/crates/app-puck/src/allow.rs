//! Older Linux systems let only the administrator read 3D mice (systemd does it right since the end of 2024). One small file
//! changes that for good. It is written only when somebody asks for it, and the desktop asks for the password.
use std::io::Write;
use std::process::{Command, Stdio};

/// Before 73, where the system hands such devices to whoever sits at the screen.
pub const FILE: &str = "/etc/udev/rules.d/70-falkonda-3d-mouse.rules";
/// The makers of 3D mice, by cable, by receiver and by Bluetooth.
pub const RULES: &str = "# 3D mice may be read by whoever sits at the screen. Written by Falkonda.
SUBSYSTEM==\"hidraw\", KERNELS==\"*:256F:*\", TAG+=\"uaccess\"
SUBSYSTEM==\"hidraw\", KERNELS==\"*:046D:C603.*|*:046D:C605.*|*:046D:C606.*|*:046D:C621.*|*:046D:C623.*|*:046D:C625.*|*:046D:C626.*|*:046D:C627.*|*:046D:C628.*|*:046D:C629.*|*:046D:C62B.*\", TAG+=\"uaccess\"
";

/// Why it was not written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Denied { /** Somebody closed the question. */ Closed, /** The password was wrong, or nothing here asks for it. */ Unanswered, /** There is no program that asks. */ Missing(String), /** What the system said. */ Told(String) }

/// Writes it, and has the system look at what is plugged in again. Waits for the password, so not on the thread of the window.
pub fn allow() -> Result<(), Denied> { allow_with("pkexec") }
pub fn allow_with(ask: &str) -> Result<(), Denied> {
    let all = format!("cat > {FILE} && udevadm control --reload && udevadm trigger --subsystem-match=hidraw");
    let mut c = Command::new(ask).args(["/bin/sh", "-c", &all]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| Denied::Missing(e.to_string()))?;
    // whoever closes the question closes this, too; how it ended says more
    if let Some(mut i) = c.stdin.take() { i.write_all(RULES.as_bytes()).ok(); }
    let o = c.wait_with_output().map_err(|e| Denied::Told(e.to_string()))?;
    match o.status.code() {
        Some(0) => Ok(()),
        Some(126) => Err(Denied::Closed),
        Some(127) => Err(Denied::Unanswered),
        _ => Err(String::from_utf8_lossy(&o.stderr).lines().next().map_or(Denied::Closed, |l| Denied::Told(l.trim().to_string()))),
    }
}
