/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `graph/node_enum.h`.

/// Names of the values of an enum socket. Make one with [`node_enum!`](crate::node_enum).
#[derive(Debug)]
pub struct NodeEnum {
    values: &'static [(&'static str, i32)],
}

impl NodeEnum {
    pub const fn new(values: &'static [(&'static str, i32)]) -> Self {
        NodeEnum { values }
    }

    pub fn empty(&self) -> bool {
        self.values.is_empty()
    }

    /// The value with this name.
    pub fn value(&self, name: &str) -> Option<i32> {
        /* From the back: in the original a later insert replaces an earlier one. */
        self.values.iter().rfind(|v| v.0 == name).map(|v| v.1)
    }

    pub fn name(&self, value: i32) -> Option<&'static str> {
        self.values.iter().rfind(|v| v.1 == value).map(|v| v.0)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, i32)> + '_ {
        self.values.iter().copied()
    }
}

/// `node_enum! { static MIX_TYPE: "mix" => NODE_MIX_BLEND, "add" => NODE_MIX_ADD }`
#[macro_export]
macro_rules! node_enum {
    ($(#[$m:meta])* $v:vis static $name:ident: $($text:literal => $value:expr),+ $(,)?) => {
        $(#[$m])*
        $v static $name: $crate::graph::NodeEnum =
            $crate::graph::NodeEnum::new(&[$(($text, $value as i32)),+]);
    };
}
