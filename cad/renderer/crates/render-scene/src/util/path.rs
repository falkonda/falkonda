/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of what the scene needs of `util/path.cpp`. Paths are text, as in the original.

const DIR_SEP: char = if cfg!(windows) { '\\' } else { '/' };

fn is_slash(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

pub fn path_filename(path: &str) -> &str {
    match path.rfind(is_slash) {
        /* Corner cases to match boost behavior. */
        Some(0) if path.len() == 1 && !cfg!(windows) => path,
        Some(index) if index == path.len() - 1 => ".",
        Some(index) => &path[index + 1..],
        None => path,
    }
}

pub fn path_dirname(path: &str) -> &str {
    match path.rfind(is_slash) {
        Some(0) if path.len() > 1 && !cfg!(windows) => &path[..1],
        Some(index) => &path[..index],
        None => "",
    }
}

pub fn path_join(dir: &str, file: &str) -> String {
    if dir.is_empty() {
        return file.to_string();
    }
    if file.is_empty() {
        return dir.to_string();
    }
    let mut result = dir.to_string();
    if !dir.ends_with(is_slash) && !file.starts_with(is_slash) {
        result.push(DIR_SEP);
    }
    result + file
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(path_filename("a/b.xml"), "b.xml");
        assert_eq!(path_filename("b.xml"), "b.xml");
        assert_eq!(path_filename("/"), "/");
        assert_eq!(path_filename("a/"), ".");
        assert_eq!(path_dirname("a/b.xml"), "a");
        assert_eq!(path_dirname("/b.xml"), "/");
        assert_eq!(path_dirname("b.xml"), "");
        assert_eq!(path_join("", "f"), "f");
        assert_eq!(path_join("d", ""), "d");
        assert_eq!(path_join("d", "f"), "d/f");
        assert_eq!(path_join("d/", "f"), "d/f");
        assert_eq!(path_join("d", "/f"), "d/f");
    }
}
