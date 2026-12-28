/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/tables.h` and `scene/tables.cpp`.

use super::devicescene::DeviceScene;

pub const TABLE_CHUNK_SIZE: usize = 256;
pub const TABLE_OFFSET_INVALID: usize = !0;

#[derive(Clone, Copy, Debug)]
pub struct Table {
    pub offset: usize,
    pub size: usize,
}

/// Tables of numbers that share one array of the kernel.
#[derive(Clone, Debug)]
pub struct LookupTables {
    need_update_: bool,
    /// By offset.
    pub lookup_tables: Vec<Table>,
}

impl Default for LookupTables {
    fn default() -> Self {
        LookupTables { need_update_: true, lookup_tables: Vec::new() }
    }
}

const fn round_up_to_multiple(size: usize, chunk: usize) -> usize {
    size.div_ceil(chunk) * chunk
}

impl LookupTables {
    pub fn device_update(&mut self, dscene: &mut DeviceScene) {
        if !self.need_update() {
            return;
        }
        if !self.lookup_tables.is_empty() {
            dscene.lookup_table.copy_to_device();
        }
        self.need_update_ = false;
    }

    pub fn device_free(&mut self, dscene: &mut DeviceScene) {
        dscene.lookup_table.free();
    }

    pub fn need_update(&self) -> bool {
        self.need_update_
    }

    /// Gives the offset of the table.
    pub fn add_table(&mut self, dscene: &mut DeviceScene, data: &[f32]) -> usize {
        debug_assert!(!data.is_empty());

        self.need_update_ = true;

        let mut new_table = Table { offset: 0, size: round_up_to_multiple(data.len(), TABLE_CHUNK_SIZE) };

        /* find space to put lookup table */
        let mut place = self.lookup_tables.len();
        for (i, table) in self.lookup_tables.iter().enumerate() {
            if new_table.offset + new_table.size <= table.offset {
                place = i;
                break;
            }
            new_table.offset = table.offset + table.size;
        }
        if place == self.lookup_tables.len() {
            /* add at the end */
            dscene.lookup_table.resize(new_table.offset + new_table.size);
        }
        self.lookup_tables.insert(place, new_table);

        /* copy table data and return offset */
        dscene.lookup_table[new_table.offset..new_table.offset + data.len()].copy_from_slice(data);
        new_table.offset
    }

    pub fn remove_table(&mut self, offset: &mut usize) {
        if *offset == TABLE_OFFSET_INVALID {
            /* The table isn't even allocated, so just return here. */
            return;
        }

        self.need_update_ = true;

        if let Some(i) = self.lookup_tables.iter().position(|table| table.offset == *offset) {
            self.lookup_tables.remove(i);
            *offset = TABLE_OFFSET_INVALID;
        } else {
            debug_assert!(false, "the table is not there");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_are_filled() {
        let mut dscene = DeviceScene::default();
        let mut tables = LookupTables::default();
        let mut a = tables.add_table(&mut dscene, &[1.0; 300]);
        let b = tables.add_table(&mut dscene, &[2.0; 256]);
        assert_eq!((a, b, dscene.lookup_table.len()), (0, 512, 768));
        tables.remove_table(&mut a);
        assert_eq!(a, TABLE_OFFSET_INVALID);
        assert_eq!(tables.add_table(&mut dscene, &[3.0; 10]), 0);
        assert_eq!(tables.add_table(&mut dscene, &[4.0; 256]), 256);
        assert_eq!(tables.add_table(&mut dscene, &[5.0; 1]), 768);
        assert_eq!((dscene.lookup_table[9], dscene.lookup_table[256], dscene.lookup_table[768]), (3.0, 4.0, 5.0));
        assert_eq!(dscene.lookup_table.len(), 1024);
    }
}
