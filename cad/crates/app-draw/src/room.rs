//! Room on the graphics card for the shapes of many parts. They share a few large buffers: on Windows every buffer takes
//! at least 64 KB, however little is in it, and an engine has thousands of parts.
use crate::Gpu;
use wgpu::{Buffer, BufferDescriptor, BufferSlice, BufferUsages};

const MB: u64 = 1 << 20;

/// Where something lies. Give it back with [`Room::back`].
#[derive(Debug)]
pub struct Spot { pub page: usize, pub at: u64, pub len: u64 }

struct Page { b: Buffer, /** What is not used, by place: where and how much. Neighbours are one. */ free: Vec<(u64, u64)> }

pub struct Room { label: &'static str, usage: BufferUsages, pages: Vec<Option<Page>> }

impl Room {
    pub fn new(label: &'static str, usage: BufferUsages) -> Self { Self { label, usage: usage | BufferUsages::COPY_DST, pages: vec![] } }

    /// Bytes of all pages.
    pub fn held(&self) -> u64 { self.pages.iter().flatten().map(|p| p.b.size()).sum() }

    /// `None` if the graphics card has no room for it.
    pub fn put(&mut self, g: &Gpu, data: &[u8]) -> Option<Spot> {
        let len = (data.len() as u64).next_multiple_of(4);
        let s = self.find(len).or_else(|| { self.page(g, len)?; self.find(len) })?;
        let b = &self.pages[s.page].as_ref()?.b;
        if g.send(b, s.at, data) { Some(s) } else { self.back(s); None }
    }

    fn find(&mut self, len: u64) -> Option<Spot> {
        for (page, p) in self.pages.iter_mut().enumerate() {
            let Some(p) = p else { continue };
            // the tightest gap, so that large ones stay whole
            let Some(k) = (0..p.free.len()).filter(|k| p.free[*k].1 >= len).min_by_key(|k| p.free[*k].1) else { continue };
            let (at, have) = p.free[k];
            if have == len { p.free.remove(k); } else { p.free[k] = (at + len, have - len); }
            return Some(Spot { page, at, len });
        }
        None
    }

    /// Pages grow with what there is, from 1 to 32 MB. Where that is too much, just what is needed.
    fn page(&mut self, g: &Gpu, need: u64) -> Option<()> {
        let most = g.device.limits().max_buffer_size;
        let good = self.held().clamp(MB, 32 * MB).max(need).min(most);
        if need > most { return None; }
        let b = [good, need].into_iter().find_map(|size| g.buffer(&BufferDescriptor { label: Some(self.label), size: size.max(4), usage: self.usage, mapped_at_creation: false }))?;
        let p = Some(Page { free: vec![(0, b.size())], b });
        match self.pages.iter().position(Option::is_none) { Some(k) => self.pages[k] = p, None => self.pages.push(p) }
        Some(())
    }

    /// It is not needed any more. An empty page goes back to the card.
    pub fn back(&mut self, s: Spot) {
        let Some(slot) = self.pages.get_mut(s.page) else { return };
        let Some(p) = slot else { return };
        if s.len > 0 {
            let k = p.free.partition_point(|f| f.0 < s.at);
            p.free.insert(k, (s.at, s.len));
            if k + 1 < p.free.len() && p.free[k].0 + p.free[k].1 == p.free[k + 1].0 { p.free[k].1 += p.free[k + 1].1; p.free.remove(k + 1); }
            if k > 0 && p.free[k - 1].0 + p.free[k - 1].1 == p.free[k].0 { p.free[k - 1].1 += p.free[k].1; p.free.remove(k); }
        }
        if p.free.first() == Some(&(0, p.b.size())) { *slot = None; }
    }

    /// All pages by their number.
    pub fn pages(&self) -> impl Iterator<Item = Option<&Buffer>> { self.pages.iter().map(|p| p.as_ref().map(|p| &p.b)) }
    pub fn page_of(&self, s: &Spot) -> Option<&Buffer> { self.pages.get(s.page)?.as_ref().map(|p| &p.b) }
    pub fn slice(&self, s: &Spot) -> Option<BufferSlice<'_>> { Some(self.page_of(s)?.slice(s.at..s.at + s.len)) }
}
