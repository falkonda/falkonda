//! `cargo run -p xtask -- site`: the website, with the user guide in it.
//!
//! The pages of the guide stay where people read them on GitHub: circuit boards in `docs/`, 3D parts in `../cad/docs/`, and
//! what is about both in `../docs/`. `docs/SUMMARY.md` gives their order. This copies them into `target/site/source` beside the theme
//! (`site/`), points their links at the website, and runs `zola` (the pages) and `pagefind` (the search). Both are
//! programs in Rust and have to be in the PATH. The result is `target/site/html`, which any server
//! for plain files can show.
//!
//! Its address and that of the repository stand in `site/config.toml`, and nowhere else.
//! `--base ADDRESS` builds it for another address, such as a server on your own computer.

use std::error::Error;
use std::fmt::Write;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

struct Page {
    /// From the top of the repository, such as `ecad/docs/guide/check.md`.
    source: PathBuf,
    /// The name of its file in the content of the website, and so of its address.
    name: String,
    /// Its name in the menu.
    title: String,
    group: String,
    /// What somebody wants who should read it, as the first page says it, such as "Order it".
    wish: String,
    /// The address of its first picture, for the first page. Of a film, the still.
    picture: String,
}

/// The folder of the table of contents, from the top of the repository.
const DOCS: &str = "ecad/docs";

pub fn build(root: &Path, args: &[&str]) -> Result<(), Box<dyn Error>> {
    let config = fs::read_to_string(root.join("site/config.toml"))?;
    let repository = setting(&config, "repository")?;
    let base = match args {
        [] => setting(&config, "base_url")?,
        ["--base", base] => base.trim_end_matches('/'),
        _ => return Err("usage: xtask site [--base ADDRESS]".into()),
    };
    let out = root.join("target/site");
    let source = out.join("source");
    if source.exists() {
        fs::remove_dir_all(&source)?;
    }
    copy(&root.join("site"), &source)?;
    let top = root.parent().ok_or("this folder has to be in the repository")?;
    for (from, to) in PICTURES {
        copy(&top.join(from), &source.join("static").join(to))?;
    }

    let mut pages = contents(&fs::read_to_string(root.join("docs/SUMMARY.md"))?);
    for at in 0..pages.len() {
        let text = fs::read_to_string(top.join(&pages[at].source))?;
        let folder = pages[at].source.parent().unwrap_or(Path::new("")).to_owned();
        if let Some(picture) = first_picture(&text) {
            let still = picture.replace(".webp", "-still.webp");
            let still = if top.join(resolve(&folder, &still)).exists() { still } else { picture.to_owned() };
            pages[at].picture = point(&still, &pages[at], &pages, base, repository);
        }
        if pages[at].name == "_index" {
            for (wish, link) in wishes(&text) {
                let target = resolve(&folder, link);
                if let Some(page) = pages.iter_mut().find(|p| p.source == target && p.wish.is_empty()) {
                    page.wish = wish.to_owned();
                }
            }
        }
    }
    let released = Released::newest(top);
    let folder = source.join("content/docs");
    fs::create_dir_all(&folder)?;
    for (at, page) in pages.iter().enumerate() {
        let text = fs::read_to_string(top.join(&page.source))?;
        let is_film = |picture: &str| top.join(resolve(page.source.parent().unwrap_or(Path::new("")), picture)).with_extension("mp4").exists();
        let text = with_head(&text, page, at, |link| point(link, page, &pages, base, repository), is_film, |t| match &released {
            Some(released) if page.source.starts_with("cad") => released.mark(&page.source, t),
            _ => t.to_owned(),
        })
            .ok_or_else(|| format!("{}: no title in the first line", page.source.display()))?;
        fs::write(folder.join(format!("{}.md", page.name)), text)?;
    }

    let html = out.join("html");
    run(Command::new("zola").arg("--root").arg(&source).args(["build", "--force"]).args([
        "--base-url",
        base,
        "--output-dir",
    ]).arg(&html))?;
    run(Command::new("pagefind").arg("--site").arg(&html))?;
    println!("{}", html.display());
    Ok(())
}

/// The texts of the guide as the newest release has them, so that the website says what is only to come.
struct Released {
    top: PathBuf,
    /// Such as `v0.8.1`.
    tag: String,
}

impl Released {
    /// Needs the tags of the repository. Without one, as in a copy without history, nothing gets marked.
    fn newest(top: &Path) -> Option<Self> {
        let tags = git(top, &["tag", "--list", "v*", "--sort=-v:refname"])?;
        let tag = tags.lines().find(|t| t[1..].split('.').all(|n| n.parse::<u32>().is_ok()))?.to_owned();
        Some(Self { top: top.to_owned(), tag })
    }

    /// The text with a line wherever something is newer than the release.
    fn mark(&self, page: &Path, text: &str) -> String {
        let old = git(&self.top, &["show", &format!("{}:{}", self.tag, web(page))]);
        marked(text, old.as_deref(), &self.tag[1..])
    }
}

fn git(top: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(top).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Says so at a new page, and at each new section of an old one. A section is new if its heading is not in the released page and most
/// of its lines are not either, so a section with only another name gets no mark. One that says it by itself gets no second one.
fn marked(text: &str, old: Option<&str>, version: &str) -> String {
    let says = format!("*This comes with the version after {version}.*");
    let mut sections: Vec<(Option<&str>, Vec<&str>)> = vec![(None, Vec::new())];
    let mut is_code = false;
    for line in text.lines() {
        is_code ^= line.starts_with("```");
        if !is_code && line.starts_with("## ") {
            sections.push((Some(line), Vec::new()));
        } else if let Some((_, lines)) = sections.last_mut() {
            lines.push(line);
        }
    }
    let known: std::collections::HashSet<&str> = old.unwrap_or_default().lines().map(str::trim).collect();
    let mut out = String::new();
    for (heading, lines) in sections {
        let full = || lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty());
        let is_new = match (heading, old) {
            (None, None) => true,
            (Some(h), Some(_)) => !known.contains(h.trim()) && full().filter(|l| known.contains(l)).count() * 2 < full().count(),
            _ => false,
        };
        let told = lines.iter().any(|l| l.contains("the version after"));
        if let Some(heading) = heading {
            out.push_str(heading);
            out.push('\n');
            if is_new && !told { let _ = writeln!(out, "\n{says}\n"); }
        }
        let body = lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        if heading.is_none() && is_new && !told {
            let (title, rest) = body.split_once('\n').unwrap_or((&body, ""));
            let _ = writeln!(out, "{title}\n\n{says}");
            out.push_str(rest);
        } else {
            out.push_str(&body);
        }
    }
    out
}

/// Where pictures of the guides lie, and where they go on the website.
const PICTURES: [(&str, &str); 3] =
    [("docs/pictures", "pictures"), ("ecad/docs/pictures", "pictures"), ("cad/docs/guide/images", "pictures/3d")];

/// The text that `name = "..."` sets in the configuration of the website.
fn setting<'a>(config: &'a str, name: &str) -> Result<&'a str, String> {
    let value = config.lines().find_map(|l| l.strip_prefix(name)?.trim_start().strip_prefix('='));
    let value = value.map(|v| v.trim().trim_matches('"')).filter(|v| !v.is_empty());
    value.ok_or_else(|| format!("site/config.toml: {name} is missing"))
}

/// The pages that the table of contents lists.
fn contents(summary: &str) -> Vec<Page> {
    let mut group = String::new();
    let mut pages: Vec<Page> = Vec::new();
    for line in summary.lines() {
        if let Some(name) = line.strip_prefix("# ") {
            group = name.trim().to_owned();
        }
        let link = line.trim_start().trim_start_matches("- ");
        if let Some((title, path)) = link.strip_prefix('[').and_then(|l| l.split_once("](")) {
            let source = resolve(Path::new(DOCS), path.trim_end().trim_end_matches(')'));
            let stem = source.file_stem().unwrap_or_default().to_string_lossy();
            let mut name = if stem == "README" { "_index".to_owned() } else { stem.into_owned() };
            // Boards and parts both have a page of keys, for example.
            if pages.iter().any(|p| p.name == name) {
                name = format!("{}-{name}", if source.starts_with("cad") { "3d" } else { "boards" });
            }
            pages.push(Page {
                source,
                name,
                title: title.to_owned(),
                group: group.clone(),
                wish: String::new(),
                picture: String::new(),
            });
        }
    }
    pages
}

/// What the first page offers: `| Order it | [Files for the factory](make.md) |`.
fn wishes(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| {
        let (wish, page) = line.strip_prefix("| ")?.split_once(" | [")?;
        Some((wish, page.split_once("](")?.1.split_once(')')?.0))
    })
}

/// The first picture that stands alone on a line.
fn first_picture(text: &str) -> Option<&str> {
    text.lines().find_map(|line| line.strip_prefix("![")?.strip_suffix(')')?.split_once("](").map(|(_, picture)| picture))
}

/// The page with what Zola wants to know about it in front, and with its links changed.
fn with_head(
    text: &str,
    page: &Page,
    at: usize,
    link: impl Fn(&str) -> String,
    is_film: impl Fn(&str) -> bool,
    mark: impl Fn(&str) -> String,
) -> Option<String> {
    let (title, body) = text.strip_prefix("# ")?.split_once('\n')?;
    let mut out = String::from("+++\n");
    let about = about(body);
    writeln!(out, "title = {title:?}\ndescription = {about:?}").ok()?;
    if page.name == "_index" {
        writeln!(out, "sort_by = \"weight\"\ntemplate = \"docs.html\"\npage_template = \"docs.html\"").ok()?;
    } else {
        writeln!(out, "weight = {at}").ok()?;
    }
    writeln!(out, "[extra]\nmenu = {:?}\ngroup = {:?}", page.title, page.group).ok()?;
    writeln!(out, "wish = {:?}\npicture = {:?}", page.wish, page.picture).ok()?;
    writeln!(out, "source = {:?}\n+++", web(&page.source)).ok()?;

    let film_of = |picture: &str| is_film(picture).then(|| link(picture));
    let mut is_code = false;
    let text = mark(text);
    let (_, body) = text.split_once('\n')?;
    for line in body.lines() {
        is_code ^= line.starts_with("```");
        if is_code {
            out.push_str(line);
        } else if let Some(film) = film(line, &film_of) {
            out.push_str(&film);
        } else if let Some(says) = not_yet(line) {
            write!(out, "<p class=\"soon\">{says}</p>").ok()?;
        } else {
            let mut rest = line;
            while let Some((before, after)) = rest.split_once("](") {
                let (target, after) = after.split_once(')').unwrap_or((after, ""));
                write!(out, "{before}]({})", link(target)).ok()?;
                rest = after;
            }
            match rest.split_once(" *After ").and_then(|(before, after)| Some((before, after.split_once('*')?))) {
                Some((before, (version, after))) if is_version(version) => write!(out, "{before} <span class=\"soon\">After {version}</span>{after}").ok()?,
                _ => out.push_str(rest),
            }
        }
        out.push('\n');
    }
    Some(out)
}

/// `*Comes after 0.8.0.*` on a line of its own: what the last release does not have yet gets a mark that is seen at once.
fn not_yet(line: &str) -> Option<&str> {
    let says = line.strip_prefix('*')?.strip_suffix(".*")?;
    let (words, version) = says.rsplit_once(" after ")?;
    (is_version(version) && !words.contains(['*', '<', '['])).then_some(says)
}

fn is_version(text: &str) -> bool {
    text.split('.').count() == 3 && text.split('.').all(|n| n.parse::<u32>().is_ok())
}

/// A picture that has a film of the same name beside it becomes that film. GitHub and the window, which show no films, keep the
/// moving picture. `NAME.webp` moves, `NAME.mp4` is the film, `NAME-still.webp` shows until it plays.
fn film(line: &str, film_of: impl Fn(&str) -> Option<String>) -> Option<String> {
    let (says, picture) = line.strip_prefix("![")?.strip_suffix(')')?.split_once("](")?;
    let at = film_of(picture)?;
    let at = at.strip_suffix(".webp")?;
    let says = says.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
    Some(format!(
        "<figure class=\"film\"><video src=\"{at}.mp4\" poster=\"{at}-still.webp\" width=\"1440\" height=\"900\" aria-label=\"{says}\" muted loop playsinline controls preload=\"none\"></video></figure>"
    ))
}

/// What a page is about, for searches: the first text on it that is no picture, list or table, as many whole sentences as they show.
fn about(body: &str) -> String {
    let is_text = |p: &&str| {
        let numbered = p.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(". ");
        !numbered && p.starts_with(|c: char| c.is_alphanumeric() || "*`[".contains(c)) && !p.starts_with("* ")
    };
    let text = plain(body.split("\n\n").map(str::trim).find(is_text).unwrap_or_default());
    let mut end = 0;
    for (at, _) in text.match_indices(['.', '?', '!']) {
        let is_end = text[at + 1..].is_empty() || text[at + 1..].starts_with(' ');
        if is_end && (end == 0 || at < 170) {
            end = at + 1;
        }
    }
    let text = if end == 0 { &text } else { &text[..end] };
    text.strip_suffix(':').map_or_else(|| text.to_owned(), |t| format!("{t}."))
}

/// Text without the marks of Markdown, in one line.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("](") {
        out.push_str(before);
        rest = after.split_once(')').map_or("", |(_, r)| r);
    }
    out.push_str(rest);
    // A star inside of code is no mark: `25.4*3`.
    let parts = out.split('`').enumerate();
    let parts: String = parts.map(|(i, p)| if i % 2 == 0 { p.replace(['*', '['], "") } else { p.to_owned() }).collect();
    parts.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where a link of the guide leads on the website: to a page of it, to a picture, or to the
/// repository. Links to a page on GitHub stay on the website too.
fn point(link: &str, from: &Page, pages: &[Page], base: &str, repository: &str) -> String {
    let own = link.strip_prefix(repository).and_then(|l| l.strip_prefix("/blob/main/"));
    if link.starts_with('#') || (link.contains("://") && own.is_none()) {
        return link.to_owned();
    }
    let (path, anchor) = own.unwrap_or(link).split_once('#').map_or((own.unwrap_or(link), None), |(p, a)| (p, Some(a)));
    let folder = if own.is_some() { Path::new("") } else { from.source.parent().unwrap_or(Path::new("")) };
    let target = resolve(folder, path);
    let picture = PICTURES.iter().find_map(|(from, to)| Some(Path::new(to).join(target.strip_prefix(from).ok()?)));
    let mut to = if let Some(page) = pages.iter().find(|p| p.source == target) {
        format!("@/docs/{}.md", page.name)
    } else if let Some(picture) = picture {
        format!("{base}/{}", web(&picture))
    } else {
        format!("{repository}/blob/main/{}", web(&target))
    };
    if let Some(anchor) = anchor {
        write!(to, "#{anchor}").expect("text can be written");
    }
    to
}

/// The path that a link in a file of `folder` means, from the top of the repository.
fn resolve(folder: &Path, link: &str) -> PathBuf {
    let mut target = folder.to_owned();
    for part in Path::new(link).components() {
        match part {
            Component::ParentDir => drop(target.pop()),
            Component::Normal(name) => target.push(name),
            _ => {}
        }
    }
    target
}

/// A path as it is in an address, also when the website is made on Windows.
fn web(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn copy(from: &Path, to: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn run(command: &mut Command) -> Result<(), Box<dyn Error>> {
    let name = command.get_program().to_string_lossy().into_owned();
    let end = command.status().map_err(|e| format!("{name}: {e}. Is it installed?"))?;
    if end.success() { Ok(()) } else { Err(format!("{name}: {end}").into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMMARY: &str = "# Falkonda\n\n[Welcome](README.md)\n\n# Start\n\n- [Install](guide/install.md)\n\n\
        # Parts\n\n- [Install the parts](../../cad/docs/guide/install.md)\n";

    #[test]
    fn links_lead_to_the_website_or_to_the_repository() {
        let pages = contents(SUMMARY);
        let at = |link| point(link, &pages[1], &pages, "https://a.b/c", "https://g.h/r");
        assert_eq!(at("install.md#build"), "@/docs/install.md#build");
        assert_eq!(at("../README.md"), "@/docs/_index.md");
        assert_eq!(at("../pictures/a.webp"), "https://a.b/c/pictures/a.webp");
        assert_eq!(at("../../LICENSE"), "https://g.h/r/blob/main/ecad/LICENSE");
        assert_eq!(at("https://x.y"), "https://x.y");
        assert_eq!(at("#here"), "#here");
        assert_eq!(at("https://g.h/r/blob/main/ecad/docs/README.md#a"), "@/docs/_index.md#a");
        assert_eq!(at("https://g.h/r/releases"), "https://g.h/r/releases");
        assert_eq!(at("../../../cad/docs/guide/install.md"), "@/docs/3d-install.md");
        assert_eq!(at("../../../cad/docs/guide/images/a.png"), "https://a.b/c/pictures/3d/a.png");
    }

    #[test]
    fn a_page_says_what_it_is_about() {
        assert_eq!(about("\n![A](b)\n\n<!-- web -->\n\n1. One\n\n**Two** [words](c).\n"), "Two words.");
        assert_eq!(about("The most useful:\n\n| a |\n"), "The most useful.");
        let long = about(&"Twenty letters here. ".repeat(20));
        assert!(long.len() < 180 && long.ends_with("here."), "{long}");
        assert_eq!(about("A **sum**: `25.4*3`. More."), "A sum: 25.4*3. More.");
        assert_eq!(about("| a |\n"), "");
    }

    #[test]
    fn the_first_page_says_what_a_page_is_for() {
        let all: Vec<_> = wishes("| I want to | Guide |\n| --- | --- |\n| Order it | [Files](make.md) |\n").collect();
        assert_eq!(all, [("Order it", "make.md")]);
        assert_eq!(first_picture("Text\n\n![A board](a.webp)\n![B](b.webp)\n"), Some("a.webp"));
    }

    #[test]
    fn addresses_come_from_the_configuration() {
        let config = "base_url = \"https://a.b/c\"\n[extra]\nrepository = \"https://g.h/r\"\n";
        assert_eq!(setting(config, "base_url").unwrap(), "https://a.b/c");
        assert_eq!(setting(config, "repository").unwrap(), "https://g.h/r");
        assert!(setting(config, "other").is_err());
    }

    #[test]
    fn a_page_gets_its_title_and_group() {
        let pages = contents(SUMMARY);
        let text = "# Install it\n\nRuns on [Linux](a.md).\n\n```sh\necho [a](b)\n```\n\n![A \"cut\"](cut.webp)\n";
        let page = with_head(text, &pages[1], 1, |l| if l == "cut.webp" { "p/cut.webp".into() } else { "x".into() }, |p| p == "cut.webp", str::to_owned).unwrap();
        assert!(page.contains("title = \"Install it\"\ndescription = \"Runs on Linux.\""), "{page}");
        assert!(page.contains("group = \"Start\""));
        assert!(page.contains("[Linux](x)") && page.contains("echo [a](b)"));
        assert_eq!(not_yet("*Comes after 0.8.0.*"), Some("Comes after 0.8.0"));
        assert_eq!(not_yet("**Bold** and after 0.8.0.*"), None);
        assert_eq!(not_yet("*Look at it after lunch.*"), None);
        assert!(page.contains("src=\"p/cut.mp4\" poster=\"p/cut-still.webp\"") && page.contains("aria-label=\"A &quot;cut&quot;\""), "{page}");
    }

    #[test]
    fn what_is_newer_than_the_release_says_so() {
        let says = "*This comes with the version after 0.8.1.*";
        assert_eq!(marked("# A\n\nText.\n", None, "0.8.1"), format!("# A\n\n{says}\n\nText.\n"));
        let old = "# A\n\nText.\n\n## One\n\nFirst.\n\nSecond.\n";
        assert_eq!(marked(old, Some(old), "0.8.1"), old);
        let new = "# A\n\nOther text.\n\n## Number one\n\nFirst.\n\nSecond.\n\n## Two\n\nNew.\n\n```\n## no heading\n```\n\n## Three\n\nIt comes with the version after 0.8.0.\n";
        let got = marked(new, Some(old), "0.8.1");
        assert_eq!(got, new.replace("## Two\n", &format!("## Two\n\n{says}\n\n")));
    }
}
