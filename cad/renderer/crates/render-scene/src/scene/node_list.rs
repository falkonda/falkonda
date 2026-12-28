/* SPDX-License-Identifier: Apache-2.0 */

//! Lists of nodes and the numbers that point into them, in place of `unique_ptr_vector<T>` and `T *` of the original
//! (`util/unique_ptr_vector.h`).

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::ops::{Index, IndexMut};

use crate::graph::{NodeRef, NodeReference, NodeType};

/// What a list holds: a node, or a base class with nodes derived from it.
pub trait NodeClass {
    fn class() -> &'static NodeType;
}

macro_rules! node_class {
    ($($class:ty)*) => {$(
        impl NodeClass for $class {
            fn class() -> &'static NodeType {
                <$class>::get_node_type()
            }
        }
    )*};
}
node_class! { super::shader::Shader super::object::Object super::particles::ParticleSystem }

/// Points at a node of a [`NodeList<T>`]. Stays the same while other nodes come and go; never used twice in one list.
pub struct NodeId<T> {
    index: u32,
    list_of: PhantomData<fn() -> T>,
}

impl<T> NodeId<T> {
    /// The number, for `NodeRef`.
    pub const fn from_index(index: u32) -> Self {
        NodeId { index, list_of: PhantomData }
    }

    pub const fn index(self) -> u32 {
        self.index
    }
}

/* Not derived: `T` does not have to have these traits. */
impl<T> Clone for NodeId<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for NodeId<T> {}
impl<T> PartialEq for NodeId<T> {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
    }
}
impl<T> Eq for NodeId<T> {}
impl<T> PartialOrd for NodeId<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl<T> Ord for NodeId<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.index.cmp(&other.index)
    }
}
impl<T> Hash for NodeId<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
    }
}
impl<T: NodeClass> NodeReference for NodeId<T> {
    fn target_type() -> &'static NodeType {
        T::class()
    }
    fn to_ref(self) -> NodeRef {
        NodeRef { node_type: T::class(), index: self.index }
    }
    fn from_ref(node: NodeRef) -> Self {
        NodeId::from_index(node.index)
    }
}
impl<T> fmt::Debug for NodeId<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "#{}", self.index)
    }
}

/// Nodes in an order (the kernel's numbers of objects and shaders are places in it), found by their id.
pub struct NodeList<T> {
    /// By id.
    slots: Vec<Option<Box<T>>>,
    order: Vec<NodeId<T>>,
}

impl<T> Default for NodeList<T> {
    fn default() -> Self {
        NodeList { slots: Vec::new(), order: Vec::new() }
    }
}

impl<T> NodeList<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, node: T) -> NodeId<T> {
        let id = NodeId::from_index(u32::try_from(self.slots.len()).expect("too many nodes"));
        self.slots.push(Some(Box::new(node)));
        self.order.push(id);
        id
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The node at a place of the order.
    pub fn id_at(&self, i: usize) -> NodeId<T> {
        self.order[i]
    }

    /// The ids in order, as a copy, for loops that change the scene.
    pub fn ids(&self) -> Vec<NodeId<T>> {
        self.order.clone()
    }

    pub fn get(&self, id: NodeId<T>) -> Option<&T> {
        self.slots.get(id.index as usize)?.as_deref()
    }

    pub fn get_mut(&mut self, id: NodeId<T>) -> Option<&mut T> {
        self.slots.get_mut(id.index as usize)?.as_deref_mut()
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> + '_ {
        self.order.iter().map(|id| &self[*id])
    }

    pub fn iter_ids(&self) -> impl DoubleEndedIterator<Item = (NodeId<T>, &T)> + '_ {
        self.order.iter().map(|id| (*id, &self[*id]))
    }

    /// Takes a node out for a while, to change it with the rest of the scene at hand; [`put`](Self::put) brings it back.
    /// Until then nobody may ask for it.
    pub fn take(&mut self, id: NodeId<T>) -> Box<T> {
        self.slots[id.index as usize].take().expect("the node is there")
    }

    pub fn put(&mut self, id: NodeId<T>, node: Box<T>) {
        let slot = &mut self.slots[id.index as usize];
        assert!(slot.is_none(), "the place of the node was taken");
        *slot = Some(node);
    }

    /// The last node takes the place of the one that goes, as in the original.
    pub fn erase_by_swap(&mut self, id: NodeId<T>) -> Option<Box<T>> {
        let i = self.order.iter().position(|other| *other == id)?;
        self.order.swap_remove(i);
        self.slots[id.index as usize].take()
    }

    /// Puts the nodes into another order: `order` has every id of the list once. Says whether that changed anything; the
    /// managers have to be told then. (Not in the original, where the order depends on what was deleted before.)
    pub fn reorder(&mut self, order: Vec<NodeId<T>>) -> bool {
        if order == self.order {
            return false;
        }
        let (mut old, mut new) = (self.order.clone(), order.clone());
        old.sort_unstable();
        new.sort_unstable();
        assert!(old == new, "another order of the same nodes");
        self.order = order;
        true
    }

    /// Every node once, for work on many threads. In order.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> + '_ {
        let mut nodes: Vec<Option<&mut T>> = self.slots.iter_mut().map(|slot| slot.as_deref_mut()).collect();
        self.order.iter().map(move |id| nodes[id.index as usize].take().expect("the node is there"))
    }

    /// Same, with ids.
    pub fn iter_ids_mut(&mut self) -> impl Iterator<Item = (NodeId<T>, &mut T)> + '_ {
        let order = self.order.clone();
        order.into_iter().zip(self.iter_mut())
    }
}

impl<T> Index<NodeId<T>> for NodeList<T> {
    type Output = T;
    fn index(&self, id: NodeId<T>) -> &T {
        self.get(id).expect("the node was deleted")
    }
}

impl<T> IndexMut<NodeId<T>> for NodeList<T> {
    fn index_mut(&mut self, id: NodeId<T>) -> &mut T {
        self.get_mut(id).expect("the node was deleted")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_stay_and_order_is_that_of_the_original() {
        let mut list = NodeList::new();
        let ids: Vec<_> = (0..5).map(|i| list.push(i * 10)).collect();
        assert_eq!(*list.erase_by_swap(ids[1]).unwrap(), 10);
        assert_eq!(list.iter().copied().collect::<Vec<_>>(), [0, 40, 20, 30]);
        assert_eq!(list[ids[4]], 40);
        assert!(list.get(ids[1]).is_none());
        assert!(list.erase_by_swap(ids[1]).is_none());
        let new = list.push(7);
        assert_ne!(new, ids[1]);
        for (id, node) in list.iter_ids_mut() {
            *node += id.index() as i32;
        }
        assert_eq!(list.iter().copied().collect::<Vec<_>>(), [0, 44, 22, 33, 12]);
        let mut order = list.ids();
        assert!(!list.reorder(order.clone()));
        order.sort_unstable();
        assert!(list.reorder(order));
        assert_eq!(list.iter().copied().collect::<Vec<_>>(), [0, 22, 33, 44, 12]);
        let node = list.take(ids[2]);
        list.put(ids[2], node);
        assert_eq!(list[list.id_at(1)], 22);
    }
}
