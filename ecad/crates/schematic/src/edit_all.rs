//! Changes to the pages of a design, each one step to undo, whatever pages it is on.

use crate::edit::Edit;
use crate::design::list_path;
use crate::{Design, Page};
use ecad_edit::EditError;
use ecad_sexpr::NodeId;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The ways to change a design, inside [`Design::edit_all`].
pub struct EditAll<'a> {
    design: &'a mut Design,
    /// The pages that were asked for.
    pages: Vec<usize>,
    /// Those among them that may have changed since their lists were read.
    old: Vec<usize>,
    /// Whether the sheets and parts were brought up to date on the way.
    arranged: bool,
    /// Project and sheet path of each use of the page that was asked for last.
    uses: Vec<(String, String)>,
    /// What [`EditAll::add_page`] wrote over.
    replaced: Vec<(usize, Page)>,
    /// Values and footprints from before the edit, in designs that have them in a list too.
    listed: Vec<Listed>,
}

/// A symbol with its value and footprint.
struct Listed {
    page: usize,
    symbol: NodeId,
    uuid: String,
    texts: [Option<String>; 2],
}

const LISTED: [(&str, &str); 2] = [("Value", "value"), ("Footprint", "footprint")];

fn listed_texts(page: &Page, symbol: NodeId) -> [Option<String>; 2] {
    let doc = &page.doc;
    LISTED.map(|(name, _)| {
        let is_it = |p: &NodeId| doc.arg(*p, 0).is_some_and(|a| doc.text(a) == name);
        let value = doc.find_all(symbol, "property").find(is_it).and_then(|p| doc.arg(p, 1))?;
        Some(doc.text(value).into_owned())
    })
}

/// Another design that stands in the place of this one, and what that change is called.
#[derive(Debug, Clone)]
struct Swap {
    label: String,
    design: Design,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Swaps {
    before: Option<Arc<Swap>>,
    after: Option<Arc<Swap>>,
}

impl EditAll<'_> {
    /// The lists show the state from before the edit, or from the last [`EditAll::refresh`].
    pub fn design(&self) -> &Design {
        self.design
    }

    /// Changes one of the pages. `page` is its place in [`Design::pages`].
    pub fn page(&mut self, page: usize) -> Edit<'_> {
        let design = &mut *self.design;
        if !self.pages.contains(&page) {
            design.pages[page].1.doc.record_changes();
            self.pages.push(page);
            if design.page_with_references().is_some() {
                let own = &design.pages[page].1;
                let all = own.symbols.iter().map(|s| Listed {
                    page,
                    symbol: s.node,
                    uuid: s.uuid.clone(),
                    texts: listed_texts(own, s.node),
                });
                self.listed.extend(all);
            }
        }
        if !self.old.contains(&page) {
            self.old.push(page);
        }
        let uses = design.sheets.iter().filter(|s| s.page == page);
        self.uses = uses.map(|s| (design.project.name.clone(), s.path.clone())).collect();
        Edit { page: &mut design.pages[page].1, uses: &self.uses }
    }

    /// Adds a page that is a file of its own, which nothing shows until a sheet symbol names it.
    /// Gives its place in [`Design::pages`]. Undo takes the symbol away and leaves the page there,
    /// where it does no harm: see [`Design::is_used`]. The file is not written.
    ///
    /// `None` if there already is a page or a file with this path.
    pub fn add_page(&mut self, path: &Path, page: Page) -> Option<usize> {
        let path = full(path);
        if !self.design.can_add_page(&path) {
            return None;
        }
        let design = &mut *self.design;
        let Some(i) = design.pages.iter().position(|(p, _)| *p == path) else {
            design.pages.push((path, page));
            return Some(design.pages.len() - 1);
        };
        self.replaced.push((i, std::mem::replace(&mut design.pages[i].1, page)));
        Some(i)
    }

    /// The page of all references also has values and footprints, and there they count more than in the symbols.
    /// So what changed in a symbol changes there too.
    fn bring_to_list(&mut self) -> Result<(), EditError> {
        let Some(root) = self.design.page_with_references() else { return Ok(()) };
        let mut new = Vec::new();
        for l in std::mem::take(&mut self.listed) {
            let now = listed_texts(&self.design.pages[l.page].1, l.symbol);
            for (((_, key), now), before) in LISTED.iter().zip(now).zip(l.texts) {
                if let Some(now) = now.filter(|n| before.as_ref() != Some(n)) {
                    let sheets = self.design.sheets.iter().filter(|s| s.page == l.page);
                    new.extend(sheets.map(|s| (list_path(&s.path, &l.uuid), *key, now.clone())));
                }
            }
        }
        if new.is_empty() {
            return Ok(());
        }
        self.page(root).put_in_list(&new)
    }

    /// Brings all lists up to date with what was done so far, so that the edit can go on from it.
    pub fn refresh(&mut self) -> &Design {
        if !self.old.is_empty() {
            for page in self.old.drain(..) {
                self.design.pages[page].1.read();
            }
            self.design.arrange();
            self.arranged = true;
        }
        self.design
    }
}

/// The path as [`Design::pages`] has it, also if there is no such file yet.
pub(crate) fn full(path: &Path) -> PathBuf {
    if let Ok(path) = dunce::canonicalize(path) {
        return path;
    }
    let folder = path.parent().and_then(|f| dunce::canonicalize(f).ok());
    folder.zip(path.file_name()).map_or(path.to_owned(), |(folder, name)| folder.join(name))
}

impl Design {
    /// Whether a new page can have this path: no page has it, except one whose making was undone
    /// for good, and there is no such file.
    pub fn can_add_page(&self, path: &Path) -> bool {
        let path = full(path);
        match self.pages.iter().position(|(p, _)| *p == path) {
            Some(i) => {
                !self.is_used(i) && self.made.iter().any(|m| m.0 == i && m.1 > self.undo.len())
            }
            None => !path.exists(),
        }
    }

    /// Whether any sheet shows this page. Pages that none shows are not part of the design, and
    /// need no file: undo took their sheet away.
    pub fn is_used(&self, page: usize) -> bool {
        self.sheets.iter().any(|s| s.page == page)
    }

    /// Makes one change to a page that can be undone, as [`Page::edit`](crate::Page::edit) does,
    /// and brings the sheets and parts up to date.
    pub fn edit<R>(
        &mut self,
        page: usize,
        label: impl Into<String>,
        f: impl FnOnce(&mut Edit) -> Result<R, EditError>,
    ) -> Result<R, EditError> {
        self.edit_all(label, |all| f(&mut all.page(page)))
    }

    /// Makes one change to any number of pages that is undone in one step, named `label`. If `f`
    /// fails, nothing changes.
    pub fn edit_all<R>(
        &mut self,
        label: impl Into<String>,
        f: impl FnOnce(&mut EditAll) -> Result<R, EditError>,
    ) -> Result<R, EditError> {
        let (pages, old, uses) = Default::default();
        let count = self.pages.len();
        let replaced = Vec::new();
        let mut all = EditAll { design: self, pages, old, arranged: false, uses, replaced, listed: Vec::new() };
        let result = f(&mut all).and_then(|r| all.bring_to_list().map(|()| r));
        let EditAll { mut pages, old, arranged, replaced, .. } = all;
        let label = result.is_ok().then(|| label.into());
        let new: Vec<usize> =
            replaced.iter().map(|r| r.0).chain(count..self.pages.len()).collect();
        if label.is_none() {
            // No list of changes knows these.
            for &page in pages.iter().filter(|p| new.contains(p)) {
                self.pages[page].1.end_edit(None);
            }
            pages.retain(|p| !new.contains(p));
            replaced.into_iter().rev().for_each(|(i, page)| self.pages[i].1 = page);
            // The sheets still name the pages that go, until they are arranged again.
            if !new.is_empty() && pages.is_empty() && arranged {
                self.pages.truncate(count);
                self.arrange();
            }
        }
        pages.retain(|&p| self.pages[p].1.end_edit(label.clone()));
        // What is kept and was read since is up to date. What was taken back is not.
        let is_old = |p: &&usize| label.is_none() || old.contains(p);
        for &page in pages.iter().filter(is_old) {
            self.pages[page].1.read();
        }
        if label.is_none() {
            self.pages.truncate(count);
        }
        if !pages.is_empty() && (label.is_some() || arranged) {
            self.arrange();
        }
        if label.is_some() && !pages.is_empty() {
            // What was undone before this cannot come back.
            let depth = self.undo.len();
            self.made.retain(|m| !new.contains(&m.0));
            self.made.iter_mut().filter(|m| m.1 > depth).for_each(|m| m.1 = usize::MAX);
            self.made.extend(new.iter().map(|&page| (page, depth + 1)));
            self.undo.push(pages);
            self.redo.clear();
            self.swaps.after = None;
        }
        result
    }

    /// Makes several changes that are undone in one step, named `label`. If `f` fails, all of them are taken
    /// back.
    pub fn as_one<R>(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut Design) -> Result<R, EditError>,
    ) -> Result<R, EditError> {
        let start = self.undo.len();
        let result = f(self);
        if result.is_err() {
            while self.undo.len() > start && self.undo().is_some() {}
            self.redo.clear();
            self.pages.iter_mut().for_each(|p| p.1.history.forget_undone());
            return result;
        }
        let steps = self.undo.split_off(start);
        let mut pages: Vec<usize> = steps.iter().flatten().copied().collect();
        pages.sort_unstable();
        pages.dedup();
        for &page in &pages {
            let count = steps.iter().filter(|s| s.contains(&page)).count();
            self.pages[page].1.history.join(count, label);
        }
        if !pages.is_empty() {
            self.undo.push(pages);
            let made = self.made.iter_mut().filter(|m| m.1 > start && m.1 != usize::MAX);
            made.for_each(|m| m.1 = start + 1);
        }
        result
    }

    /// The pages that all changes that can be undone are on, with their paths.
    pub fn changed_pages(&self) -> Vec<&(PathBuf, Page)> {
        let changed = |i: &usize| self.undo.iter().flatten().any(|p| p == i);
        (0..self.pages.len()).filter(changed).map(|i| &self.pages[i]).collect()
    }

    /// This design as what became of `old` in one change named `label`, however it was made. One undo leads
    /// back to the old one. Nodes and pages of the two have nothing to do with each other.
    pub fn in_place_of(mut self, mut old: Design, label: impl Into<String>) -> Design {
        old.redo.clear();
        old.pages.iter_mut().for_each(|p| p.1.history.forget_undone());
        old.swaps.after = None;
        self.swaps = Swaps { before: Some(Arc::new(Swap { label: label.into(), design: old })), after: None };
        self
    }

    /// Puts the other design in the place of this one. That is a change of all its pages.
    fn swap(&mut self, back: bool) -> Option<(Vec<usize>, String)> {
        let swap = if back { self.swaps.before.take() } else { self.swaps.after.take() };
        let Swap { label, design } = Arc::unwrap_or_clone(swap?);
        let other = Some(Arc::new(Swap { label: label.clone(), design: std::mem::replace(self, design) }));
        match back {
            true => self.swaps.after = other,
            false => self.swaps.before = other,
        }
        let all = (0..self.pages.len()).filter(|&p| self.is_used(p)).collect();
        Some((all, label))
    }

    /// How many changes can be taken back.
    pub fn steps_back(&self) -> usize {
        self.undo.len() + self.swaps.before.as_ref().map_or(0, |s| 1 + s.design.steps_back())
    }

    /// The pages that the last `count` changes were on.
    pub fn last_pages(&self, count: usize) -> Vec<usize> {
        let mut pages: Vec<usize> = self.undo.iter().rev().take(count).flatten().copied().collect();
        pages.sort_unstable();
        pages.dedup();
        pages
    }

    /// Takes the last change back. Gives the pages it was on, and its name.
    pub fn undo(&mut self) -> Option<(Vec<usize>, String)> {
        if self.undo.is_empty() {
            return self.swap(true);
        }
        let pages = self.undo.pop()?;
        let mut label = None;
        for &page in &pages {
            label = self.pages[page].1.undo();
        }
        let label = label?;
        self.redo.push(pages.clone());
        self.arrange();
        Some((pages, label))
    }

    /// Makes the last undone change again. Gives the pages it was on, and its name.
    pub fn redo(&mut self) -> Option<(Vec<usize>, String)> {
        if self.redo.is_empty() {
            return self.swap(false);
        }
        let pages = self.redo.pop()?;
        let mut label = None;
        for &page in &pages {
            label = self.pages[page].1.redo();
        }
        let label = label?;
        self.undo.push(pages.clone());
        self.arrange();
        Some((pages, label))
    }

    /// The name of the change that [`Design::undo`] would take back.
    pub fn next_undo(&self) -> Option<&str> {
        let Some(pages) = self.undo.last() else { return self.swaps.before.as_ref().map(|s| &*s.label) };
        self.pages[*pages.first()?].1.next_undo()
    }

    pub fn next_redo(&self) -> Option<&str> {
        let Some(pages) = self.redo.last() else { return self.swaps.after.as_ref().map(|s| &*s.label) };
        self.pages[*pages.first()?].1.next_redo()
    }
}
