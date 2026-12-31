//! How far the points of a layer are from their regular places. Only those near pads are, so the others take no room.

#[derive(Clone, Debug, Default)]
pub struct Shifts {
    /// For each 64 points, a bit for each that is not at its place, and how many come before them.
    blocks: Vec<(u64, u32)>,
    moved: Vec<[i16; 2]>,
}

impl Shifts {
    pub fn new(all: &[[i16; 2]]) -> Shifts {
        let mut out = Shifts { blocks: Vec::with_capacity(all.len().div_ceil(64)), moved: Vec::new() };
        for block in all.chunks(64) {
            let bits = block.iter().enumerate().filter(|s| *s.1 != [0; 2]).map(|(i, _)| 1 << i).sum();
            out.blocks.push((bits, out.moved.len() as u32));
            out.moved.extend(block.iter().filter(|s| **s != [0; 2]));
        }
        out.moved.shrink_to_fit();
        out
    }

    /// Those that are not at their places, in order.
    pub fn all(&self) -> impl Iterator<Item = (usize, [i16; 2])> + '_ {
        let bits = |b: u64| (0..64).filter(move |i| b >> i & 1 == 1);
        self.blocks.iter().enumerate().flat_map(move |(k, b)| bits(b.0).map(move |i| k * 64 + i)).zip(self.moved.iter().copied())
    }

    #[inline]
    pub fn of(&self, i: usize) -> [i16; 2] {
        let Some(&(bits, before)) = self.blocks.get(i / 64) else { return [0; 2] };
        let bit = 1 << (i % 64);
        if bits & bit == 0 { [0; 2] } else { self.moved[before as usize + (bits & (bit - 1)).count_ones() as usize] }
    }
}

#[cfg(test)]
mod tests {
    use super::Shifts;

    #[test]
    fn all_come_back() {
        let all: Vec<[i16; 2]> = (0..300).map(|i| if i % 7 == 0 || i > 250 { [i, -i] } else { [0; 2] }).collect();
        let shifts = Shifts::new(&all);
        assert!((0..300).all(|i| shifts.of(i) == all[i]));
        assert!(shifts.all().eq((0..300).filter(|&i| all[i] != [0; 2]).map(|i| (i, all[i]))));
        assert_eq!(Shifts::default().of(5), [0; 2]);
    }
}
