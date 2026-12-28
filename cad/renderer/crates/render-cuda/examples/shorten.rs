/* SPDX-License-Identifier: Apache-2.0 */

//! For `tools/cuda.sh`: makes a program for the card smaller without changing what it does. Reads it from the first file,
//! and writes it to the second one without comments, indents and long names.

use std::collections::HashMap;
use std::fmt::Write;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let (from, to) = (args.next().expect("from which file"), args.next().expect("to which file"));
    std::fs::write(to, shorten(&std::fs::read_to_string(from)?))
}

fn shorten(program: &str) -> String {
    let in_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let mut names = HashMap::new();
    let mut out = String::with_capacity(program.len() / 2);
    for line in program.lines() {
        let line = if line.contains('"') { line } else { line.split("//").next().unwrap() };
        let mut rest = line.trim();
        if rest.is_empty() {
            continue;
        }
        while !rest.is_empty() {
            let end = rest.find(|c| !in_name(c)).unwrap_or(rest.len());
            let (name, after) = rest.split_at(end);
            /* Names of Rust. Those that the host asks for are written out in the source. */
            if name.starts_with("_R") {
                let next = names.len();
                write!(out, "R{}", names.entry(name).or_insert(next)).unwrap();
            } else {
                out.push_str(name);
            }
            let other = after.find(in_name).unwrap_or(after.len());
            out.push_str(&after[..other].replace('\t', " "));
            rest = &after[other..];
        }
        out.push('\n');
    }
    out
}
