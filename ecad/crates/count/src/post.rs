//! Sends the days that are over.

use crate::book::{Book, now};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

/// Nobody waits for it and nobody is told if it fails. A server that answers, even with a no, is
/// not asked again about the same day.
pub(crate) fn send_due(book: &Book, address: &str) {
    let due = book.take_due(now());
    if due.is_empty() {
        return;
    }
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
    let seconds = |s| Some(Duration::from_secs(s));
    let agent = ureq::Agent::config_builder().tls_config(tls).user_agent("falkonda");
    let agent: ureq::Agent = agent.timeout_global(seconds(30)).max_redirects(0).build().into();
    for (day, what) in due {
        let call = agent.post(address).header("Content-Type", "application/json");
        match call.send(what.message()) {
            Ok(_) | Err(ureq::Error::StatusCode(_)) => {}
            Err(_) => book.put_back(day, what),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn a_day_goes_out_once_and_waits_while_offline() {
        let folder = std::env::temp_dir().join(format!("count-post-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let book = Book::new(folder.clone());
        book.switch(true).unwrap();
        book.add_on(now() - 1, |d| d.faults = 3).unwrap();
        // Nobody listens on this one.
        send_due(&book, "http://127.0.0.1:9/");
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", server.local_addr().unwrap());
        let said = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut head, mut long) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    long = n.trim().parse().unwrap();
                }
                if line.trim().is_empty() {
                    break;
                }
                head.push_str(&line);
            }
            let mut body = vec![0; long];
            reader.read_exact(&mut body).unwrap();
            stream.write_all(b"HTTP/1.1 204 No Content\r\n\r\n").unwrap();
            (head, String::from_utf8(body).unwrap())
        });
        send_due(&book, &address);
        let (head, body) = said.join().unwrap();
        assert!(head.starts_with("POST / ") && body.contains("\"faults\": 3"), "{head}{body}");
        assert!(!head.to_lowercase().contains("cookie"), "{head}");
        assert!(book.take_due(now()).is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
