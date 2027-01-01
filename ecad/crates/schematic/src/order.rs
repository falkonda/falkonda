//! The order of the sheets, which is that of their page numbers.

use ecad_say::word;
use crate::{Design, EditAll, EditError};
use ecad_edit::values::{quoted, set_value};

impl Design {
    /// The sheets as they lie in each other: a sheet, then all below it, before the next one beside it. Beside each
    /// other they go as they are on their page, from the left and the top.
    pub fn sheets_by_depth(&self) -> Vec<usize> {
        fn below(d: &Design, sheet: usize, out: &mut Vec<usize>) {
            out.push(sheet);
            let mut inside: Vec<(usize, usize)> =
                d.sheets.iter().enumerate().filter_map(|(i, s)| Some((i, s.parent.filter(|p| p.0 == sheet)?.1))).collect();
            let at = |symbol: usize| d.page(sheet).sheets[symbol].at;
            // Symbols that are a little askew count as one column.
            inside.sort_by_key(|(i, symbol)| (at(*symbol).x / 5_080_000, at(*symbol).y, *i));
            inside.into_iter().for_each(|(i, _)| below(d, i, out));
        }
        let mut out = Vec::new();
        (0..self.sheets.len()).filter(|&i| self.sheets[i].parent.is_none()).for_each(|i| below(self, i, &mut out));
        out
    }

    /// The order in which this sheet is the `to`th page, counted from 1, and all others stay as they were.
    pub fn sheets_with(&self, sheet: usize, to: usize) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.sheets.len()).filter(|&i| i != sheet).collect();
        order.insert(to.clamp(1, order.len() + 1) - 1, sheet);
        order
    }
}

impl EditAll<'_> {
    /// Gives the sheets the page numbers 1, 2, 3 in this order. The top sheet stays page 1.
    pub fn order_sheets(&mut self, order: &[usize]) -> Result<(), EditError> {
        let design = self.refresh();
        if design.sheets.iter().filter(|s| s.parent.is_none()).count() > 1 {
            let node = design.page(0).doc.root();
            return Err(EditError::Unsupported(node, word!("a design with several top sheets has their order in its project")));
        }
        let old = design.page_with_references();
        let mut todo = Vec::new();
        let mut number = 1;
        for &i in order {
            let s = &design.sheets[i];
            let Some((parent, symbol)) = s.parent else { continue };
            number += 1;
            if s.number == number.to_string() {
                continue;
            }
            let above = &design.sheets[parent];
            let below_root = s.path[1..].find('/').map_or("/", |at| &s.path[at + 1..]).to_owned();
            todo.push((above.page, design.page(parent).sheets[symbol].node, above.path.clone(), below_root, number.to_string()));
        }
        // What the top sheet is called in its own list.
        let top = design.sheets.iter().find(|s| s.parent.is_none()).map(|s| (s.page, s.number != "1"));
        if let Some((page, true)) = top {
            self.page(page).number_in_list("/", "1")?;
        }
        for (page, node, path, below_root, number) in todo {
            match old {
                Some(root) => self.page(root).number_in_list(&below_root, &number)?,
                None => {
                    let mut e = self.page(page);
                    e.learn_sheet(node, &path, "")?;
                    e.set_instance(node, &path, "page", &quoted(&number))?;
                }
            }
        }
        self.refresh();
        Ok(())
    }
}

impl crate::Edit<'_> {
    /// Writes a page number into the list that the top page has.
    fn number_in_list(&mut self, path: &str, number: &str) -> Result<(), EditError> {
        let doc = &mut self.page.doc;
        let root = doc.root();
        let list = match doc.find(root, "sheet_instances") {
            Some(list) => list,
            None => {
                let list = doc.new_from_text("(sheet_instances)")?;
                doc.append(root, list);
                list
            }
        };
        let is_it = |n: &ecad_sexpr::NodeId| doc.arg(*n, 0).is_some_and(|a| doc.text(a) == path);
        let here = doc.find_all(list, "path").find(is_it);
        match here {
            Some(here) => set_value(doc, here, "page", &quoted(number)),
            None => {
                let new = doc.new_from_text(&format!("(path {} (page {}))", quoted(path), quoted(number)))?;
                doc.append(list, new);
                Ok(())
            }
        }
    }
}
