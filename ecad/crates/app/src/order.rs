//! The order of the sheets: numbered as they lie in each other, moved in the list, or typed at the box of a sheet.

use ecad_say::{say, word};
use crate::app::App;
use crate::document::Document;
use ecad_board::EditError;

impl Document {
    /// Gives the sheets page numbers in this order. Says whether that changes anything.
    pub(crate) fn order_sheets(&mut self, order: &[usize], label: &str) -> Result<bool, EditError> {
        let Some(pages) = &self.pages else { return Ok(false) };
        let design = &pages.design;
        let mut changed = Vec::new();
        let mut number = 1;
        for &i in order {
            let Some((parent, _)) = design.sheets[i].parent else { continue };
            number += 1;
            if design.sheets[i].number != number.to_string() {
                changed.push(design.sheets[parent].page);
            }
        }
        if changed.is_empty() {
            return Ok(false);
        }
        self.change_many(label, &changed, |all| all.order_sheets(order)).map(|()| true)
    }
}

impl App {
    /// Page 1, 2, 3 as the sheets lie in each other.
    pub(crate) fn number_pages(&mut self) {
        let Some(pages) = self.doc.as_ref().and_then(|d| d.pages.as_ref()) else { return };
        let count = pages.design.sheets.len();
        let order = pages.design.sheets_by_depth();
        if count == 1 {
            return self.tell(say!("There is only one page"), false);
        }
        if self.put_sheets(&order) {
            self.tell(say!("The {count} pages are numbered in their order. Drag one in the list of sheets to move it"), false);
        } else if !self.refuses() {
            self.tell(say!("The pages are in their order already. Drag one in the list of sheets to move it"), false);
        }
    }

    /// Moves a sheet in the list to where it is dropped.
    pub(crate) fn move_sheet(&mut self, sheet: usize, to: usize) {
        let Some(pages) = self.doc.as_ref().and_then(|d| d.pages.as_ref()) else { return };
        // The top sheet stays the first.
        if pages.design.sheets[sheet].parent.is_none() || to == sheet {
            return;
        }
        let order = pages.design.sheets_with(sheet, to.max(1) + 1);
        if self.put_sheets(&order) {
            let number = to.max(1) + 1;
            self.tell(say!("That is page {number} now. All others stay in their order"), false);
        }
    }

    fn put_sheets(&mut self, order: &[usize]) -> bool {
        if self.refuses() {
            return false;
        }
        let Some(doc) = &mut self.doc else { return false };
        match doc.order_sheets(order, word!("Order of the pages")) {
            Ok(false) => false,
            Ok(true) => {
                self.behind = true;
                self.after_change();
                true
            }
            Err(e) => {
                self.tell(say!("The order did not change: {e}"), true);
                false
            }
        }
    }
}
