//! The networks as a list of steps on tensors, and the numbers of their convolutions. Nothing here says how the steps are
//! computed: `cpu` does it on the processor, and a graphics card can do the same steps with the same numbers.
//!
//! All networks have the same shape, a U: on the way down every level halves the picture, on the way up it is doubled
//! again and what the way down knew at that size is put beside it. The smaller ones have one convolution on a level of the
//! way down, the large one two.

use crate::tza::{self, Damaged};

/// Pictures go in with sizes that can be halved this often without a rest.
pub const LEVELS: u32 = 4;
/// Tiles begin at multiples of this and have such sizes.
pub const ALIGNMENT: usize = 1 << LEVELS;

/// A tensor: `channels` numbers for each place, in a picture whose sides are halved `level` times.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TensorShape {
    pub channels: usize,
    pub level: u32,
}

/// What a convolution reads. Several sources are put beside each other, their channels in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// Index in `Network::tensors`.
    pub tensor: usize,
    /// Doubled in both directions first, every value four times.
    pub upsample: bool,
}

/// One step: a convolution of 3 x 3, everything outside of the picture is 0, then `max(x, 0)`, then, with `pool`, the
/// largest of every 2 x 2 values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// Index in `Network::convolutions`.
    pub convolution: usize,
    pub sources: Vec<Source>,
    pub pool: bool,
    /// Index in `Network::tensors`.
    pub target: usize,
}

/// The numbers of a convolution.
#[derive(Clone, Debug, PartialEq)]
pub struct Convolution {
    pub name: &'static str,
    pub inputs: usize,
    pub outputs: usize,
    /// `[output][input][row][column]`, rows and columns 3 each.
    pub weight: Vec<f32>,
    /// One for each output.
    pub bias: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub tensors: Vec<TensorShape>,
    pub steps: Vec<Step>,
    pub convolutions: Vec<Convolution>,
    /// The tensor that the picture goes into; the last step makes the result.
    pub input: usize,
    /// So far a pixel can have an influence, rounded up to the alignment: what tiles must share with their neighbours.
    pub overlap: usize,
}

struct Builder {
    archive: Vec<tza::Tensor>,
    network: Network,
}

impl Builder {
    fn channels(&self, sources: &[Source]) -> usize {
        sources.iter().map(|s| self.network.tensors[s.tensor].channels).sum()
    }

    /// Adds a convolution; its sizes come from the archive and have to fit to the sources.
    fn convolution(&mut self, name: &'static str, sources: &[Source], pool: bool) -> Result<Source, Damaged> {
        let mut take = |part: &str, layout: &str| {
            let wanted = format!("{name}.{part}");
            let index = self.archive.iter().position(|t| t.name == wanted).ok_or(Damaged("a convolution is missing"))?;
            let tensor = self.archive.swap_remove(index);
            if tensor.layout != layout { Err(Damaged("unknown order of the weights")) } else { Ok(tensor) }
        };
        let weight = take("weight", "oihw")?;
        let bias = take("bias", "x")?;
        let (outputs, inputs) = (weight.dims[0], weight.dims[1]);
        if weight.dims[2..] != [3, 3] || bias.dims[0] != outputs || inputs != self.channels(sources) {
            return Err(Damaged("a convolution has the wrong size"));
        }
        let level = self.network.tensors[sources[0].tensor].level - sources[0].upsample as u32 + pool as u32;
        self.network.tensors.push(TensorShape { channels: outputs, level });
        let target = self.network.tensors.len() - 1;
        self.network.convolutions.push(Convolution { name, inputs, outputs, weight: weight.values, bias: bias.values });
        let convolution = self.network.convolutions.len() - 1;
        self.network.steps.push(Step { convolution, sources: sources.to_vec(), pool, target });
        Ok(Source { tensor: target, upsample: false })
    }
}

impl Network {
    /// The network that these weights were made for.
    pub fn new(archive: &[u8]) -> Result<Network, Damaged> {
        let archive = tza::read(archive)?;
        let large = archive.iter().any(|t| t.name == "enc_conv1a.weight");
        let first = if large { "enc_conv1a.weight" } else { "enc_conv0.weight" };
        let first = archive.iter().find(|t| t.name == first).ok_or(Damaged("a convolution is missing"))?;
        let channels = *first.dims.get(1).ok_or(Damaged("a convolution has the wrong size"))?;
        let network = Network {
            tensors: vec![TensorShape { channels, level: 0 }],
            steps: Vec::new(),
            convolutions: Vec::new(),
            input: 0,
            overlap: 0,
        };
        let input = Source { tensor: 0, upsample: false };
        let up = |s: Source| Source { upsample: true, ..s };
        let mut b = Builder { archive, network };

        if large {
            let x = b.convolution("enc_conv1a", &[input], false)?;
            let pool1 = b.convolution("enc_conv1b", &[x], true)?;
            let x = b.convolution("enc_conv2a", &[pool1], false)?;
            let pool2 = b.convolution("enc_conv2b", &[x], true)?;
            let x = b.convolution("enc_conv3a", &[pool2], false)?;
            let pool3 = b.convolution("enc_conv3b", &[x], true)?;
            let x = b.convolution("enc_conv4a", &[pool3], false)?;
            let pool4 = b.convolution("enc_conv4b", &[x], true)?;
            let x = b.convolution("enc_conv5a", &[pool4], false)?;
            let x = b.convolution("enc_conv5b", &[x], false)?;
            let x = b.convolution("dec_conv4a", &[up(x), pool3], false)?;
            let x = b.convolution("dec_conv4b", &[x], false)?;
            let x = b.convolution("dec_conv3a", &[up(x), pool2], false)?;
            let x = b.convolution("dec_conv3b", &[x], false)?;
            let x = b.convolution("dec_conv2a", &[up(x), pool1], false)?;
            let x = b.convolution("dec_conv2b", &[x], false)?;
            let x = b.convolution("dec_conv1a", &[up(x), input], false)?;
            let x = b.convolution("dec_conv1b", &[x], false)?;
            b.convolution("dec_conv1c", &[x], false)?;
        } else {
            let x = b.convolution("enc_conv0", &[input], false)?;
            let pool1 = b.convolution("enc_conv1", &[x], true)?;
            let pool2 = b.convolution("enc_conv2", &[pool1], true)?;
            let pool3 = b.convolution("enc_conv3", &[pool2], true)?;
            let pool4 = b.convolution("enc_conv4", &[pool3], true)?;
            let x = b.convolution("enc_conv5a", &[pool4], false)?;
            let x = b.convolution("enc_conv5b", &[x], false)?;
            let x = b.convolution("dec_conv4a", &[up(x), pool3], false)?;
            let x = b.convolution("dec_conv4b", &[x], false)?;
            let x = b.convolution("dec_conv3a", &[up(x), pool2], false)?;
            let x = b.convolution("dec_conv3b", &[x], false)?;
            let x = b.convolution("dec_conv2a", &[up(x), pool1], false)?;
            let x = b.convolution("dec_conv2b", &[x], false)?;
            let x = b.convolution("dec_conv1a", &[up(x), input], false)?;
            let x = b.convolution("dec_conv1b", &[x], false)?;
            b.convolution("dec_conv0", &[x], false)?;
        }
        if !b.archive.is_empty() {
            return Err(Damaged("there are weights that no convolution uses"));
        }
        let mut network = b.network;
        let result = network.tensors[network.steps[network.steps.len() - 1].target];
        if result != (TensorShape { channels: 3, level: 0 }) {
            return Err(Damaged("the result is not a picture"));
        }
        network.overlap = network.reach().next_multiple_of(ALIGNMENT);
        Ok(network)
    }

    /// How many pixels away from a pixel of the result the input can still change it. A convolution reaches one place
    /// further. Halving and doubling join places to groups, so a pixel is as far as the far end of its group.
    pub fn reach(&self) -> usize {
        /* Walks back from the result: the places of every tensor that a result of the group [0, 16) depends on, as an
         * interval in pixels, its ends at multiples of the size of a place. */
        let mut needed = vec![(0i64, 0i64); self.tensors.len()];
        let group = ALIGNMENT as i64;
        needed[self.steps[self.steps.len() - 1].target] = (0, group);
        for step in self.steps.iter().rev() {
            let (from, to) = needed[step.target];
            /* The convolution works on places half as large when the result is halved. */
            let place = 1i64 << (self.tensors[step.target].level - step.pool as u32);
            for source in &step.sources {
                let size = 1i64 << self.tensors[source.tensor].level;
                let from = (from - place).div_euclid(size) * size;
                let to = -(-(to + place)).div_euclid(size) * size;
                let old = &mut needed[source.tensor];
                *old = if *old == (0, 0) { (from, to) } else { (old.0.min(from), old.1.max(to)) };
            }
        }
        let (from, to) = needed[self.input];
        (-from).max(to - group) as usize
    }
}
