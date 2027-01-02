//! A browser without a window, driven by a test: just enough of the protocol that its developer tools speak.
#![allow(dead_code)]
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub struct Browser { child: Child, s: TcpStream, no: u32, /** Everything it said without being asked. */ pub told: Vec<String>, home: PathBuf }
impl Drop for Browser { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); let _ = std::fs::remove_dir_all(&self.home); } }

/// Where a browser is: `CHROME`, or the usual places.
pub fn find() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CHROME") { return Some(p.into()); }
    let usual = ["/opt/pw-browsers/chromium", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/usr/bin/google-chrome", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"];
    usual.iter().map(PathBuf::from).find(|p| p.is_file())
}
/// Opens one, or says that there is none.
pub fn open(w: u32, h: u32, phone: bool) -> Option<Browser> {
    let Some(p) = find() else { eprintln!("There is no browser here, so the page was NOT tried in one. CHROME=/path/to/it says where it is."); return None };
    static NO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let home = std::env::temp_dir().join(format!("page-browser-{}-{}", std::process::id(), NO.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let mut child = Command::new(p).args(["--headless", "--no-sandbox", "--remote-debugging-port=0", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--no-first-run", "--hide-scrollbars", "--force-color-profile=srgb"])
        .arg(format!("--user-data-dir={}", home.display())).arg("about:blank").stderr(Stdio::piped()).stdout(Stdio::null()).spawn().expect("the browser does not start");
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    let port: u16 = loop { line.clear(); assert!(err.read_line(&mut line).unwrap() > 0, "the browser ended"); if let Some(r) = line.split("ws://127.0.0.1:").nth(1) { break r.split('/').next().unwrap().parse().unwrap(); } };
    std::thread::spawn(move || { let _ = std::io::copy(&mut err, &mut std::io::sink()); });
    let list = loop { let l = ask(port, "GET", "/json/list"); if l.contains("\"page\"") { break l; } std::thread::sleep(Duration::from_millis(50)); };
    let page = list.split("\"type\": \"page\"").nth(1).unwrap();
    let path = page.split(&format!("ws://127.0.0.1:{port}")).nth(1).unwrap().split('"').next().unwrap().to_string();
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n").unwrap();
    let mut head = vec![];
    while !head.ends_with(b"\r\n\r\n") { let mut b = [0]; s.read_exact(&mut b).unwrap(); head.push(b[0]); }
    assert!(head.starts_with(b"HTTP/1.1 101"), "{}", String::from_utf8_lossy(&head));
    let mut b = Browser { child, s, no: 0, told: vec![], home };
    for m in ["Page.enable", "Runtime.enable", "Network.enable", "Log.enable"] { b.call(m, "{}"); }
    b.call("Emulation.setDeviceMetricsOverride", &format!("{{\"width\":{w},\"height\":{h},\"deviceScaleFactor\":1,\"mobile\":{phone}}}"));
    if phone { b.call("Emulation.setTouchEmulationEnabled", "{\"enabled\":true}"); }
    Some(b)
}
fn ask(port: u16, how: &str, path: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(s, "{how} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").unwrap();
    let (mut r, mut long, mut l) = (BufReader::new(s), 0, String::new());
    loop { l.clear(); r.read_line(&mut l).unwrap(); if l.trim().is_empty() { break; } if let Some(n) = l.to_lowercase().strip_prefix("content-length:") { long = n.trim().parse().unwrap(); } }
    let mut b = vec![0; long];
    r.read_exact(&mut b).unwrap();
    String::from_utf8(b).unwrap()
}
pub fn quoted(s: &str) -> String { let mut o = String::from("\""); for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 32 => o.push_str(&format!("\\u{:04x}", c as u32)), c => o.push(c) } } o.push('"'); o }
/// The text that follows a name in what it answered.
fn text_of(m: &str, name: &str) -> Option<String> {
    let mut it = m.split_once(&format!("\"{name}\":\""))?.1.chars();
    let mut o: Vec<u16> = vec![];
    loop { match it.next()? { '"' => break, '\\' => match it.next()? { 'n' => o.push(10), 't' => o.push(9), 'r' => o.push(13), 'b' => o.push(8), 'f' => o.push(12), 'u' => o.push(u16::from_str_radix(&it.by_ref().take(4).collect::<String>(), 16).ok()?), c => o.push(c as u16) }, c => o.extend(c.encode_utf16(&mut [0; 2]).iter()) } }
    Some(String::from_utf16_lossy(&o))
}
fn bytes(s: &str) -> Vec<u8> {
    let mut o = vec![];
    let (mut n, mut k) = (0u32, 0);
    for c in s.bytes() { let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => break }; n = n << 6 | u32::from(v); k += 6; if k >= 8 { k -= 8; o.push((n >> k) as u8); n &= (1 << k) - 1; } }
    o
}
impl Browser {
    fn send(&mut self, t: &str) {
        let n = t.len();
        let mut b = vec![0x81];
        if n < 126 { b.push(0x80 | n as u8); } else if n < 65536 { b.push(0x80 | 126); b.extend((n as u16).to_be_bytes()); } else { b.push(0x80 | 127); b.extend((n as u64).to_be_bytes()); }
        b.extend([0; 4]);
        b.extend(t.as_bytes());
        self.s.write_all(&b).unwrap();
    }
    fn hear(&mut self) -> String {
        let mut all = vec![];
        loop {
            let mut h = [0; 2];
            self.s.read_exact(&mut h).expect("the browser is silent");
            let n = match h[1] & 127 { 126 => { let mut b = [0; 2]; self.s.read_exact(&mut b).unwrap(); u64::from(u16::from_be_bytes(b)) } 127 => { let mut b = [0; 8]; self.s.read_exact(&mut b).unwrap(); u64::from_be_bytes(b) } n => u64::from(n) };
            let mut b = vec![0; n as usize];
            self.s.read_exact(&mut b).unwrap();
            if h[0] & 15 > 2 { continue; }
            all.extend(b);
            if h[0] & 128 != 0 { return String::from_utf8(all).unwrap(); }
        }
    }
    pub fn call(&mut self, method: &str, with: &str) -> String {
        self.no += 1;
        let no = self.no;
        self.s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        self.send(&format!("{{\"id\":{no},\"method\":\"{method}\",\"params\":{with}}}"));
        loop { let m = self.hear(); if m.starts_with(&format!("{{\"id\":{no},")) { return m; } self.told.push(m); }
    }
    /// What something in the page is, as text.
    pub fn says(&mut self, what: &str) -> String {
        let r = self.call("Runtime.evaluate", &format!("{{\"expression\":{},\"returnByValue\":true,\"awaitPromise\":true}}", quoted(&format!("(async()=>String({what}))()"))));
        text_of(&r, "value").unwrap_or_else(|| panic!("{what}: {r}"))
    }
    /// Opens a file and waits until the page says that it runs.
    pub fn show(&mut self, file: &Path) -> Duration {
        let t = Instant::now();
        self.call("Page.navigate", &format!("{{\"url\":{}}}", quoted(&format!("file://{}", file.display()))));
        loop { let c = self.says("document.body?document.body.className:''"); if c == "ready" { break; } assert!(c != "sorry" && t.elapsed().as_secs() < 50, "{c}: {}", self.says("document.getElementById('wait').textContent")); std::thread::sleep(Duration::from_millis(40)); }
        t.elapsed()
    }
    pub fn click(&mut self, id: &str) { self.says(&format!("document.getElementById('{id}').click()")); }
    pub fn rest(&mut self, ms: u64) { std::thread::sleep(Duration::from_millis(ms)); self.says("1"); }
    pub fn mouse(&mut self, kind: &str, x: f64, y: f64, down: bool) { let k = u8::from(down); let b = if kind == "mouseMoved" && !down { "none" } else { "left" }; self.call("Input.dispatchMouseEvent", &format!("{{\"type\":\"{kind}\",\"x\":{x},\"y\":{y},\"button\":\"{b}\",\"buttons\":{k},\"clickCount\":1}}")); }
    pub fn click_at(&mut self, x: f64, y: f64) { self.mouse("mouseMoved", x, y, false); self.mouse("mousePressed", x, y, true); self.mouse("mouseReleased", x, y, false); }
    /// A PNG of what one sees.
    pub fn shot(&mut self) -> Vec<u8> { let r = self.call("Page.captureScreenshot", "{\"format\":\"png\"}"); bytes(&text_of(&r, "data").unwrap_or_else(|| panic!("{}", &r[..r.len().min(300)]))) }
    /// Everything it asked another computer for, and every mistake.
    pub fn bad(&self) -> Vec<&String> { self.told.iter().filter(|m| m.contains("Network.requestWillBeSent\"") && (m.contains("\"url\":\"http") || m.contains("\"url\":\"ws")) || m.contains("Runtime.exceptionThrown") || m.contains("Page.javascriptDialogOpening") || m.contains("\"level\":\"error\"")).collect() }
}
