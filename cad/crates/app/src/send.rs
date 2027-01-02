//! Sends a print to a printer in the same network. Which program answers there is found out by asking: PrusaLink, Moonraker (Klipper) and
//! OctoPrint all take a file this way. Nothing leaves the network, and nothing goes anywhere without a click.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::act;
use app_print::Watch;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Who takes the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Prusa, Klipper, Octo }
impl Kind { pub fn name(self) -> Said { match self { Kind::Prusa => say!("PrusaLink"), Kind::Klipper => say!("Klipper"), Kind::Octo => say!("OctoPrint") } } }

/// What went wrong, in words, and whether the key was the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fail { pub say: Said, pub key: bool }
fn fail(s: impl Into<String>) -> Fail { Fail { say: Said::from(s.into()), key: false } }

/// An address as somebody types it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Place { host: String, port: Option<u16>, base: String }
fn place(s: &str) -> Result<Place, Fail> {
    let s = s.trim();
    if s.to_lowercase().starts_with("https://") { return Err(fail(say!("Printers in the house answer without https. Leave it out"))); }
    let s = if s.to_lowercase().starts_with("http://") { &s[7..] } else { s };
    let s = s.split(['?', '#']).next().unwrap_or("");
    let (at, base) = s.split_once('/').map_or((s, ""), |(a, b)| (a, b.trim_end_matches('/')));
    let (host, port) = match at.rsplit_once(':') { Some((h, p)) if !h.contains(':') || h.ends_with(']') => (h, Some(p.parse().map_err(|_| fail(say!("\"{p}\" is no port")))?)), _ => (at, None) };
    // nothing that could end the line in the request
    if host.is_empty() || s.contains(|c: char| c.is_whitespace() || c.is_control() || c == '@') { return Err(fail(say!("Type the address of the printer, like 192.168.1.40"))); }
    Ok(Place { host: host.into(), port, base: if base.is_empty() { String::new() } else { format!("/{base}") } })
}

struct Answer { code: u16, body: String }
/// One question to the printer. `watch` gets how much of the body is over.
fn ask(p: &Place, port: u16, what: &str, path: &str, key: &str, heads: &[(&str, &str)], body: &[u8], watch: Option<&Watch>) -> Result<Answer, Fail> {
    let lost = |e: std::io::Error| fail(match e.kind() { std::io::ErrorKind::ConnectionRefused => say!("Nothing answers at {}", p.host), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => say!("{} does not answer. Is it switched on, and in the same network?", p.host), _ => say!("The connection to {} broke off: {e}", p.host) });
    let all: Vec<_> = (p.host.trim_matches(['[', ']']), port).to_socket_addrs().map_err(|_| fail(say!("There is no \"{}\" in this network", p.host)))?.collect();
    let mut s = Err(fail(say!("There is no \"{}\" in this network", p.host)));
    for a in all { s = TcpStream::connect_timeout(&a, Duration::from_secs(4)).map_err(lost); if s.is_ok() { break; } }
    let mut s = s?;
    // a printer that is busy writing to its stick can take a while
    s.set_read_timeout(Some(Duration::from_secs(60))).ok();
    s.set_write_timeout(Some(Duration::from_secs(60))).ok();
    let mut h = format!("{what} {}{path} HTTP/1.1\r\nHost: {}{}\r\nUser-Agent: cad\r\nAccept: application/json\r\nConnection: close\r\nContent-Length: {}\r\n", p.base, p.host, if port == 80 { String::new() } else { format!(":{port}") }, body.len());
    if !key.is_empty() { h += &format!("X-Api-Key: {key}\r\n"); }
    for (k, v) in heads { h += &format!("{k}: {v}\r\n"); }
    h += "\r\n";
    s.write_all(h.as_bytes()).map_err(lost)?;
    let mut broke = None;
    for (i, b) in body.chunks(32 << 10).enumerate() {
        if watch.is_some_and(Watch::stopped) { return Err(fail(say!("Stopped"))); }
        // who says no does not wait for the rest: what it said is read below
        if let Err(e) = s.write_all(b) { broke = Some(e); break; }
        if let Some(w) = watch { w.at((i * (32 << 10) + b.len()) as f64 / body.len() as f64); }
    }
    let mut got = vec![];
    let mut buf = [0u8; 8192];
    loop {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => { got.extend(&buf[..n]); if got.len() > 4 << 20 || whole(&got) { break; } }
            Err(e) => { if got.is_empty() { return Err(lost(broke.unwrap_or(e))); } break; }
        }
    }
    read(&got).ok_or_else(|| broke.map_or_else(|| fail(say!("{} answers, but not like a printer", p.host)), lost))
}
/// The head has come, and as much after it as it says.
fn whole(b: &[u8]) -> bool {
    let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") else { return false };
    let h = String::from_utf8_lossy(&b[..i]).to_lowercase();
    match h.lines().find_map(|l| l.strip_prefix("content-length:")?.trim().parse::<usize>().ok()) { Some(n) => b.len() - i - 4 >= n, None => h.contains("transfer-encoding: chunked") && b.ends_with(b"0\r\n\r\n") }
}
fn read(b: &[u8]) -> Option<Answer> {
    let i = b.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(b.len());
    let h = String::from_utf8_lossy(&b[..i]);
    let mut first = h.lines().next()?.split(' ');
    if !first.next()?.starts_with("HTTP/") { return None; }
    // the lengths of chunks between the text do not disturb what is looked for in it
    Some(Answer { code: first.next()?.parse().ok()?, body: String::from_utf8_lossy(b.get(i + 4..).unwrap_or(&[])).into_owned() })
}
/// The words after a name in JSON, or its bare value.
fn after<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let r = s[s.find(&format!("\"{name}\""))? + name.len() + 2..].trim_start().strip_prefix(':')?.trim_start();
    match r.strip_prefix('"') { Some(q) => q.split('"').next(), None => r.split([',', '}', ']', '\n']).next().map(str::trim) }
}

/// A printer that answered.
#[derive(Clone, Debug)]
pub struct Found { pub kind: Kind, place: Place, port: u16 }
const NO_KEY: Said = say!("It wants its key");
fn wants_key(k: &str) -> Fail { Fail { say: if k.is_empty() { NO_KEY } else { say!("This key is not right") }, key: true } }

/// Asks who is there.
pub fn find(at: &str, key: &str) -> Result<Found, Fail> {
    let key = key.trim();
    if key.contains(|c: char| c.is_control() || !c.is_ascii()) { return Err(Fail { say: say!("This key has letters that no key has"), key: true }); }
    let p = place(at)?;
    let mut shut = None;
    let mut last = fail(say!("Something answers at {}, but it takes no prints", p.host));
    // Klipper without a page of its own listens elsewhere, and so does PrusaLink on a small computer
    for port in p.port.map_or(vec![80, 7125, 5000, 8080], |q| vec![q]) {
        let found = |kind| Found { kind, place: p.clone(), port };
        match ask(&p, port, "GET", "/server/info", key, &[], &[], None) {
            Ok(a) if a.code == 200 && a.body.contains("klippy") => return Ok(found(Kind::Klipper)),
            Ok(a) if matches!(a.code, 401 | 403) => shut = Some(wants_key(key)),
            Err(e) => { if port == 80 || p.port.is_some() { last = e; } continue; }
            _ => {}
        }
        match ask(&p, port, "GET", "/api/version", key, &[], &[], None) {
            Ok(a) if a.code == 200 && (a.body.contains("PrusaLink") || a.body.contains("Prusa")) => return Ok(found(Kind::Prusa)),
            Ok(a) if a.code == 200 && a.body.contains("OctoPrint") => return Ok(found(Kind::Octo)),
            Ok(a) if matches!(a.code, 401 | 403) => shut = Some(wants_key(key)),
            _ => {}
        }
        if shut.is_some() { break; }
    }
    Err(shut.unwrap_or(last))
}

impl Found {
    fn get(&self, path: &str, key: &str) -> Result<Answer, Fail> { ask(&self.place, self.port, "GET", path, key, &[], &[], None) }
    /// Whether it prints right now.
    fn prints(&self, key: &str) -> Result<bool, Fail> {
        Ok(match self.kind {
            Kind::Prusa => after(&self.get("/api/v1/status", key)?.body, "state").is_some_and(|s| matches!(s, "PRINTING" | "PAUSED" | "BUSY" | "ATTENTION")),
            Kind::Klipper => after(&self.get("/printer/objects/query?print_stats", key)?.body, "state").is_some_and(|s| matches!(s, "printing" | "paused")),
            Kind::Octo => { let a = self.get("/api/printer?exclude=temperature,sd", key)?; ["printing", "paused", "pausing"].iter().any(|k| after(&a.body, k) == Some("true")) }
        })
    }
    /// Hands the file over. True: it has begun to print.
    fn give(&self, key: &str, name: &str, data: &[u8], start: bool, watch: &Watch) -> Result<bool, Fail> {
        if start && self.prints(key)? { return Err(fail(say!("It is printing something else. Send the file only, and start it there later"))); }
        let bad = |a: &Answer| match a.code { 401 | 403 => wants_key(key), 409 => fail(say!("It is busy with a file of this name")), 413 | 507 => fail(say!("The file is too large for it")), c => fail(say!("{} did not take it (it said {c})", self.kind.name())) };
        if self.kind == Kind::Prusa {
            let s = self.get("/api/v1/storage", key)?;
            if matches!(s.code, 401 | 403) { return Err(wants_key(key)); }
            // its own places, the first that can be written to
            let to = s.body.split('{').filter(|q| after(q, "read_only") != Some("true") && after(q, "available") != Some("false")).find_map(|q| after(q, "path").filter(|p| p.starts_with('/')));
            let Some(to) = to.or(if s.code == 200 { None } else { Some("/usb") }) else { return Err(fail(say!("There is no USB stick in the printer"))) };
            let mut h = vec![("Content-Type", "text/x.gcode"), ("Overwrite", "?1")];
            if start { h.push(("Print-After-Upload", "?1")); }
            let a = ask(&self.place, self.port, "PUT", &format!("/api/v1/files{to}/{}", percent(name)), key, &h, data, Some(watch))?;
            return if (200..300).contains(&a.code) { Ok(start) } else { Err(bad(&a)) };
        }
        // a line that cannot stand in the file
        let edge = format!("----------{:016x}{:08x}", data.len() as u64 ^ 0x9e37_79b9_7f4a_7c15, crate::export::crc(data));
        let part = |k: &str, v: &str| format!("--{edge}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n");
        let mut b = if self.kind == Kind::Klipper { part("root", "gcodes") } else { part("select", if start { "true" } else { "false" }) };
        b += &part("print", if start { "true" } else { "false" });
        b += &format!("--{edge}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n", name.replace(['"', '\r', '\n', '\\'], "-"));
        let mut b = b.into_bytes();
        b.extend(data);
        b.extend(format!("\r\n--{edge}--\r\n").as_bytes());
        let path = if self.kind == Kind::Klipper { "/server/files/upload" } else { "/api/files/local" };
        let a = ask(&self.place, self.port, "POST", path, key, &[("Content-Type", &"multipart/form-data; boundary={edge}")], &b, Some(watch))?;
        if !(200..300).contains(&a.code) { return Err(bad(&a)); }
        Ok(start && after(&a.body, if self.kind == Kind::Klipper { "print_started" } else { "effectivePrint" }) != Some("false"))
    }
}
pub fn percent(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect() }

/// Finds the printer and hands the file over.
pub fn send(at: &str, key: &str, name: &str, data: &[u8], start: bool, watch: &Watch) -> Result<(Kind, bool), Fail> {
    let f = find(at, key)?;
    Ok((f.kind, f.give(key.trim(), name, data, start, watch)?))
}

/// The card with the address.
pub struct Sending { pub at: String, pub key: String, pub busy: Option<(Watch, f64)>, pub said: Option<Result<Said, Fail>> }

impl App {
    /// Where this printer was reached the last time.
    fn link(&self) -> (String, String) { let id = self.printer().id; self.set.links.iter().find(|l| l.0 == id).and_then(|l| l.1.split_once(' ')).map_or_else(Default::default, |(a, k)| (a.into(), k.into())) }
    pub fn print_send(&mut self) {
        self.print_compare(false);
        let (at, key) = self.link();
        if let Some(p) = &mut self.print { p.send = Some(Sending { at, key, busy: None, said: None }); (p.strand, p.ring) = (None, false); }
        (self.right, self.dirty) = (true, true);
        self.sized();
    }
    pub fn send_close(&mut self) { if let Some(s) = self.print.as_mut().and_then(|p| p.send.take()) && let Some(b) = s.busy { b.0.stop.store(true, std::sync::atomic::Ordering::Relaxed); } self.dirty = true; }
    pub fn send_words(&mut self, f: impl FnOnce(&mut Sending)) { if let Some(s) = self.print.as_mut().and_then(|p| p.send.as_mut()) { f(s); s.said = None; } self.dirty = true; }
    /// Sends the file. `start`: and prints it at once.
    pub fn send_now(&mut self, start: bool) {
        if !self.prints().is_some_and(|p| p.exact()) { self.tell(say!("Wait until it is sliced"), None); return; }
        let (Some(make), name, id, clock) = (self.print_bytes(true), self.print_name("gcode"), self.printer().id, self.clock) else { return };
        let Some(s) = self.print.as_mut().and_then(|p| p.send.as_mut()).filter(|s| s.busy.is_none()) else { return };
        let (watch, at, key) = (Watch::default(), s.at.trim().to_string(), s.key.trim().to_string());
        (s.busy, s.said) = (Some((watch.clone(), clock)), None);
        self.dirty = true;
        self.worker.quiet(move || {
            let r = send(&at, &key, &name, &make(), start, &watch);
            move |a: &mut App| {
                if r.is_ok() { a.set.links.retain(|l| l.0 != id); a.set.links.push((id.into(), format!("{at} {key}"))); a.keep_settings(); }
                a.dirty = true;
                let Some(s) = a.print.as_mut().and_then(|p| p.send.as_mut()).filter(|s| s.busy.as_ref().is_some_and(|b| std::sync::Arc::ptr_eq(&b.0.stop, &watch.stop))) else { return };
                s.busy = None;
                s.said = Some(r.map(|(k, on)| if on { say!("{} has it and begins to print", k.name()) } else if start { say!("{} has the file, but did not begin. Start it there", k.name()) } else { say!("{} has the file. Start it there", k.name()) }));
            }
        });
    }
    /// Opens the part as it lies here in the program that belongs to the printer.
    pub fn print_studio(&mut self) {
        let Some(app) = studio() else { self.print_save(false); return };
        if !self.prints().is_some_and(|p| p.exact()) { self.tell(say!("Wait until it is sliced"), None); return; }
        let Some(make) = self.print_bytes(false) else { return };
        let to = self.homes.data.join("printing").join(self.print_name("3mf"));
        let hold = self.long(say!("Opening Bambu Studio"));
        self.worker.later(move |_| {
            let r = std::fs::create_dir_all(to.parent().unwrap_or(Path::new("."))).map_err(|e| Said::name(e.to_string())).and_then(|()| app_doc::file::replace(&to, &make())).and_then(|()| app.open(&to).map_err(Said::from));
            move |a: &mut App| { drop(hold); match r { Ok(()) => a.tell_done(say!("Bambu Studio opens. Slice and send it there")), Err(e) => a.tell(&say!("Bambu Studio could not be opened: {e}"), Some((say!("Save the file"), act(|a| a.print_save(false))))) } }
        });
    }
}

/// How Bambu Studio is started on this computer.
#[derive(Clone, Debug)]
pub struct Studio(Vec<String>);
impl Studio {
    fn open(&self, p: &Path) -> Result<(), String> {
        let mut c = std::process::Command::new(&self.0[0]);
        c.args(&self.0[1..]).arg(p).env_remove(crate::sleeper::HIDE).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        let mut k = c.spawn().map_err(|e| e.to_string())?;
        std::thread::spawn(move || { let _ = k.wait(); });
        Ok(())
    }
}
pub fn studio() -> Option<Studio> {
    static HERE: std::sync::OnceLock<Option<Studio>> = std::sync::OnceLock::new();
    HERE.get_or_init(|| {
        let one = |p: PathBuf| p.exists().then(|| Studio(vec![p.to_string_lossy().into_owned()]));
        if cfg!(windows) { return one(PathBuf::from(std::env::var_os("ProgramFiles")?).join("Bambu Studio").join("bambu-studio.exe")); }
        if cfg!(target_os = "macos") { return Path::new("/Applications/BambuStudio.app").exists().then(|| Studio(["open", "-a", "BambuStudio"].map(String::from).to_vec())); }
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        std::env::split_paths(&std::env::var_os("PATH")?).flat_map(|d| ["bambu-studio", "BambuStudio"].map(|n| d.join(n))).find_map(one)
            .or_else(|| ["/var/lib/flatpak/exports/bin".into(), home.join(".local/share/flatpak/exports/bin")].into_iter().find_map(|d: PathBuf| one(d.join("com.bambulab.BambuStudio"))))
    }).clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// A printer that writes down what it is asked and answers what `f` says.
    fn printer(f: impl Fn(&str, &str) -> (u16, String) + Send + 'static) -> (String, Arc<Mutex<Vec<(String, Vec<u8>)>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/", l.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(vec![]));
        let to = seen.clone();
        std::thread::spawn(move || for s in l.incoming() {
            let mut s = s.unwrap();
            let (mut got, mut buf) = (vec![], [0u8; 4096]);
            while !whole(&got) { let n = s.read(&mut buf).unwrap(); if n == 0 { break; } got.extend(&buf[..n]); }
            let i = got.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            let head = String::from_utf8_lossy(&got[..i]).into_owned();
            let line = head.lines().next().unwrap().to_string();
            let (code, body) = f(&line, &head);
            to.lock().unwrap().push((head, got[i + 4..].to_vec()));
            s.write_all(format!("HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).unwrap();
        });
        (at, seen)
    }
    const DATA: &[u8] = b"G28\nG1 X1 Y1 E1\n";

    #[test]
    fn prusa() {
        let (at, seen) = printer(|l, h| if !h.contains("X-Api-Key: abc") { (401, String::new()) } else if l.contains("/server/info") { (404, String::new()) } else if l.contains("/api/version") { (200, r#"{"api":"2.0.0","text":"PrusaLink"}"#.into()) } else if l.contains("/status") { (200, r#"{"printer":{"state":"IDLE"}}"#.into()) } else if l.contains("/storage") { (200, r#"{"storage_list":[{"path":"/local","read_only":true,"available":true},{"name":"usb","path":"/usb","read_only":false,"available":true}]}"#.into()) } else { (201, "{}".into()) });
        assert_eq!(send(&at, "", "a b.gcode", DATA, true, &Watch::default()), Err(Fail { say: NO_KEY, key: true }));
        assert_eq!(send(&at, "wrong", "a b.gcode", DATA, true, &Watch::default()).unwrap_err().say, "This key is not right");
        assert_eq!(send(&at, " abc ", "a b.gcode", DATA, true, &Watch::default()), Ok((Kind::Prusa, true)));
        let l = seen.lock().unwrap();
        let (h, b) = l.last().unwrap();
        assert!(h.starts_with("PUT /api/v1/files/usb/a%20b.gcode HTTP/1.1") && h.contains("Print-After-Upload: ?1") && h.contains("Overwrite: ?1"), "{h}");
        assert_eq!(b, DATA);
    }
    #[test]
    fn klipper_that_prints_is_left_alone() {
        let (at, seen) = printer(|l, _| if l.contains("/server/info") { (200, r#"{"result":{"klippy_connected":true,"klippy_state":"ready"}}"#.into()) } else if l.contains("print_stats") { (200, r#"{"result":{"status":{"print_stats":{"state":"printing"}}}}"#.into()) } else { (201, r#"{"print_started":false}"#.into()) });
        assert!(send(&at, "", "a.gcode", DATA, true, &Watch::default()).unwrap_err().say.starts_with("It is printing"));
        assert!(seen.lock().unwrap().iter().all(|s| s.0.starts_with("GET")), "nothing was handed over");
        assert_eq!(send(&at, "", "a.gcode", DATA, false, &Watch::default()), Ok((Kind::Klipper, false)));
        let l = seen.lock().unwrap();
        let (h, b) = l.last().unwrap();
        let b = String::from_utf8_lossy(b);
        assert!(h.starts_with("POST /server/files/upload") && b.contains("name=\"root\"\r\n\r\ngcodes") && b.contains("name=\"print\"\r\n\r\nfalse") && b.contains("filename=\"a.gcode\"") && b.contains("\r\n\r\nG28\nG1 X1 Y1 E1\n\r\n--"), "{h}\n{b}");
    }
    #[test]
    fn octoprint() {
        let on = |yes: &'static str| printer(move |l, _| if l.contains("/server/info") { (404, String::new()) } else if l.contains("/api/version") { (200, r#"{"text": "OctoPrint 1.11.0"}"#.into()) } else if l.contains("/api/printer") { (200, r#"{"state":{"flags":{"operational":true,"printing":false,"paused":false}}}"#.into()) } else { (201, format!("{{\"done\": true, \"effectivePrint\": {yes}}}")) });
        assert_eq!(send(&on("true").0, "k", "a.gcode", DATA, true, &Watch::default()), Ok((Kind::Octo, true)));
        // it has the file, but the printer behind it is not there
        assert_eq!(send(&on("false").0, "k", "a.gcode", DATA, true, &Watch::default()), Ok((Kind::Octo, false)));
    }
    #[test]
    fn addresses() {
        assert_eq!(place(" http://mk4.local:8080/octoprint/ "), Ok(Place { host: "mk4.local".into(), port: Some(8080), base: "/octoprint".into() }));
        assert_eq!(place("192.168.1.40"), Ok(Place { host: "192.168.1.40".into(), port: None, base: String::new() }));
        for s in ["", "https://a", "a b", "a:x", "a\r\nX: y", "me@there"] { assert!(place(s).is_err(), "{s}"); }
        assert!(find("127.0.0.1:1", "").unwrap_err().say.contains("Nothing answers"));
    }
}
