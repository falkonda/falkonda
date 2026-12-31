//! A page that is one file, with the data of a design in it.

use serde::Serialize;
use sha2::{Digest, Sha256};

/// What such a page is made of. In `body` the words `{{MARK}}`, `{{TITLE}}`, `{{STYLE}}`, `{{SCRIPT}}`, `{{STYLE SUM}}`,
/// `{{SCRIPT SUM}}` and `{{PLAN}}` stand for the rest.
pub struct Page {
    pub body: &'static str,
    pub style: &'static str,
    pub script: &'static str,
    /// What is in every such page, so that one of ours can be told from other files.
    pub mark: &'static str,
}

impl Page {
    pub fn with(&self, title: &str, data: &impl Serialize) -> String {
        // Browsers count each end of a line as one letter, so a checkout with two would change the sums.
        let [style, script] = [self.style, self.script].map(|t| t.replace("\r\n", "\n"));
        let parts = [
            ("{{MARK}}", self.mark.to_owned()),
            ("{{STYLE SUM}}", sum(&style)),
            ("{{SCRIPT SUM}}", sum(&script)),
            ("{{TITLE}}", as_text(title)),
            ("{{STYLE}}", style),
            ("{{SCRIPT}}", script),
            ("{{PLAN}}", as_data(&serde_json::to_string(data).unwrap_or_default())),
        ];
        // Each is put in once, from the start to the end, so that a name that looks like one of them stays a name.
        let mut out = String::new();
        let mut rest = self.body;
        while let Some((at, (word, text))) = parts.iter().filter_map(|p| Some((rest.find(p.0)?, p))).min_by_key(|p| p.0) {
            out += &rest[..at];
            out += text;
            rest = &rest[at + word.len()..];
        }
        out + rest
    }
}

/// The sum by which the browser knows a script or a style.
fn sum(text: &str) -> String {
    format!("'sha256-{}'", ecad_paper::base64(&Sha256::digest(text.as_bytes())))
}

fn as_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// JSON that can't end the element it stands in, or begin another.
fn as_data(json: &str) -> String {
    json.replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}
