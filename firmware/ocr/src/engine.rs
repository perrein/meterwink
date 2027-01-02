//! Runs the layers of a model, one after the other.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use crate::Error;
use crate::kernels::{Conv, Depthwise, MaxPool, Mean, Neuron, Output, Scratch, dense, softmax};
use crate::model::{DataType, Model};
use crate::quant::{Multiplier, quantize};
use crate::translate::Chain;

type Result<T> = core::result::Result<T, Error>;

/// Of the results of a model, in bytes, and of its operations. Several times what the models for meters need: without
/// a limit, a file made for something else would fill the memory of the device, which then restarts.
const MOST_MEMORY: usize = 1 << 20;
const MOST_OPERATORS: usize = 500;

/// Size of the image a model expects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputShape {
    pub height: usize,
    pub width: usize,
    pub channels: usize,
}

/// One result per possible input byte, for each channel.
type Tables = Box<[[i8; 256]]>;

/// A computation that handles each value on its own, depending only on its channel.
pub enum Step {
    /// `factors`: one, or one per channel, zero point removed.
    Mul {
        zero_point: i32,
        factors: Vec<i32>,
        multiplier: Multiplier,
        out: Output,
    },
    /// `terms`: one, or one per channel, already rescaled.
    Add {
        zero_point: i32,
        terms: Vec<i32>,
        input: Multiplier,
        sum: Multiplier,
        out: Output,
    },
    LeakyRelu {
        zero_point: i32,
        positive: Multiplier,
        negative: Multiplier,
        out: Output,
    },
}

/// Extra precision TensorFlow Lite gives to both sides of an addition.
pub const ADD_SHIFT: u32 = 20;

impl Step {
    fn apply(&self, channel: usize, x: i8) -> i8 {
        let of_channel = |values: &[i32]| values[if values.len() == 1 { 0 } else { channel }];
        let x = i32::from(x);
        match self {
            Step::Mul { zero_point, factors, multiplier, out } => {
                out.finish(multiplier.apply((x - zero_point) * of_channel(factors)))
            }
            Step::Add { zero_point, terms, input, sum, out } => {
                let x = input.apply((x - zero_point) << ADD_SHIFT);
                out.finish(sum.apply(x.wrapping_add(of_channel(terms))))
            }
            Step::LeakyRelu { zero_point, positive, negative, out } => {
                let x = x - zero_point;
                out.finish(if x >= 0 { positive.apply(x) } else { negative.apply(x) })
            }
        }
    }
}

/// Consecutive steps merged into one pass over the data.
pub struct Map {
    pub steps: Vec<Step>,
    pub channels: usize,
    /// Present when looking results up is less work than computing them.
    pub tables: Option<Tables>,
}

impl Map {
    fn compute(&self, channel: usize, x: i8) -> i8 {
        self.steps.iter().fold(x, |x, step| step.apply(channel, x))
    }

    fn build_tables(&mut self) {
        let table = |c| core::array::from_fn(|x| self.compute(c, x as u8 as i8));
        self.tables = Some((0..self.channels).map(table).collect());
    }

    fn run(&self, data: &mut [i8]) {
        for pixel in data.chunks_exact_mut(self.channels) {
            if let Some(tables) = &self.tables {
                for (v, table) in pixel.iter_mut().zip(tables) {
                    *v = table[usize::from(*v as u8)];
                }
            } else {
                for (c, v) in pixel.iter_mut().enumerate() {
                    *v = self.compute(c, *v);
                }
            }
        }
    }
}

/// Adds what an earlier stage kept to the data.
pub struct Sum {
    /// Its place in `Engine::kept`.
    pub kept: usize,
    /// Both sides rescaled, for each possible value.
    pub data_terms: Box<[i32; 256]>,
    pub kept_terms: Box<[i32; 256]>,
    pub multiplier: Multiplier,
    pub out: Output,
}

impl Sum {
    fn run(&self, data: &mut [i8], kept: &[i8]) {
        for (value, other) in data.iter_mut().zip(kept) {
            let term = |terms: &[i32; 256], value: i8| terms[usize::from(value as u8)];
            let sum = term(&self.data_terms, *value).wrapping_add(term(&self.kept_terms, *other));
            *value = self.out.finish(self.multiplier.apply(sum));
        }
    }
}

pub enum Layer<'m> {
    Map(Map),
    Conv(Conv<'m>),
    Depthwise(Depthwise<'m>),
    MaxPool(MaxPool),
    Mean(Mean),
    Sum(Sum),
    /// Takes back the result of an earlier stage, from its place in `Engine::kept`.
    Recall {
        kept: usize,
    },
    Dense {
        neurons: Vec<Neuron<'m>>,
        out: Output,
    },
    Softmax {
        weights: Box<[f32; 256]>,
        out_scale: f32,
        out: Output,
    },
}

impl Layer<'_> {
    /// Whether the result replaces the input.
    fn is_in_place(&self) -> bool {
        matches!(self, Layer::Map(_) | Layer::Softmax { .. } | Layer::Sum(_))
    }
}

/// A layer and where its data is in the arena.
pub struct Stage<'m> {
    pub layer: Layer<'m>,
    /// The tensor of its result.
    pub id: i32,
    /// Where to keep a copy of the result for a later stage, in `Engine::kept`.
    pub keep: Option<usize>,
    pub input: usize,
    pub input_len: usize,
    pub output: usize,
    pub output_len: usize,
}

/// A model ready to run. Borrows the weights from the model file.
pub struct Engine<'m> {
    shape: InputShape,
    pixels: Tables,
    stages: Vec<Stage<'m>>,
    arena: Box<[i8]>,
    kept: Vec<Box<[i8]>>,
    scratch: Scratch,
    result: usize,
    result_scale: f32,
    result_zero_point: i32,
    output: Box<[f32]>,
}

impl<'m> Engine<'m> {
    /// Checks the model and allocates everything needed to run it.
    pub fn new(file: &'m [u8]) -> Result<Self> {
        let model = Model::parse(file)?;
        let input = model.tensor(model.input)?;
        let [1, height, width, channels] = input.shape[..] else {
            return Err(Error::Unsupported("input is not one image"));
        };
        if channels > 4 {
            return Err(Error::Unsupported("input is not in colour"));
        }
        if model.operators().count() > MOST_OPERATORS {
            return Err(Error::Unsupported("too many operations"));
        }
        let mut chain = Chain::start(&model, &input)?;
        let (scale, zero_point) = (chain.tensor.scale()?, chain.tensor.zero_point);
        for operator in model.operators().skip(1) {
            chain.push(&operator?)?;
        }
        if !chain.finished {
            return Err(Error::Unsupported("does not end with a float output"));
        }
        let Chain { mut stages, kept, tensor: result, .. } = chain;

        // Steps right after the input are merged into the pixel tables.
        let mut leading = None;
        if matches!(&stages.first(), Some(Stage { layer: Layer::Map(_), keep: None, .. }))
            && let Layer::Map(map) = stages.remove(0).layer
        {
            leading = Some(map);
        }
        // Models take the values of the pixels as they are, or as fractions. The largest number that a model
        // tells apart shows which.
        let unit = match input.data_type {
            DataType::UInt8 => input.scale()?,
            _ if scale * 255.0 < 2.0 => 1.0 / 255.0,
            _ => 1.0,
        };
        let pixel = |c, value: usize| {
            let x = quantize(value as f32 * unit, scale, zero_point);
            leading.as_ref().map_or(x, |map| map.compute(c, x))
        };
        let pixels = (0..channels).map(|c| core::array::from_fn(|value| pixel(c, value))).collect();

        // Data moves back and forth between the two ends of the arena.
        let needed = |s: &Stage| s.input_len + if s.layer.is_in_place() { 0 } else { s.output_len };
        let arena_len = stages.iter().map(needed).fold(input.count(), usize::max);
        if arena_len + kept.iter().sum::<usize>() > MOST_MEMORY {
            return Err(Error::Unsupported("too large"));
        }
        let mut position = 0;
        for stage in &mut stages {
            stage.input = position;
            if !stage.layer.is_in_place() {
                position = if position == 0 { arena_len - stage.output_len } else { 0 };
            }
            stage.output = position;
            if let Layer::Map(map) = &mut stage.layer
                && stage.input_len > 256 * map.channels
            {
                map.build_tables();
            }
        }

        let scratch = Scratch::new(stages.iter().filter_map(|stage| match &stage.layer {
            Layer::Conv(conv) => Some((conv.neurons.len(), conv.patch_len())),
            Layer::Dense { neurons, .. } => Some((neurons.len(), stage.input_len)),
            _ => None,
        }));

        Ok(Self {
            shape: InputShape { height, width, channels },
            pixels,
            stages,
            arena: vec![0; arena_len].into(),
            kept: kept.into_iter().map(|len| vec![0; len].into()).collect(),
            scratch,
            result: position,
            result_scale: result.scale()?,
            result_zero_point: result.zero_point,
            output: vec![0.0; result.count()].into(),
        })
    }

    pub fn input_shape(&self) -> InputShape {
        self.shape
    }

    pub fn output_len(&self) -> usize {
        self.output.len()
    }

    /// Bytes of working memory, on top of the model file.
    pub fn memory(&self) -> usize {
        let of_layer = |stage: &Stage| match &stage.layer {
            Layer::Map(Map { tables: Some(tables), .. }) => size_of_val(&tables[..]),
            Layer::Conv(Conv { neurons, .. }) | Layer::Dense { neurons, .. } => size_of_val(&neurons[..]),
            _ => 0,
        };
        let layers: usize = self.stages.iter().map(of_layer).sum();
        let kept: usize = self.kept.iter().map(|kept| kept.len()).sum();
        self.arena.len() + kept + self.scratch.memory() + size_of_val(&self.pixels[..]) + layers
    }

    /// Runs the model on an image (rows of RGB bytes) and returns its raw outputs.
    pub fn run(&mut self, image: &[u8]) -> Result<&[f32]> {
        let InputShape { height, width, channels } = self.shape;
        let expected = height * width * channels;
        if image.len() != expected {
            return Err(Error::InputSize { expected, got: image.len() });
        }
        for (to, from) in self.arena.chunks_exact_mut(channels).zip(image.chunks_exact(channels)) {
            for ((to, from), table) in to.iter_mut().zip(from).zip(&self.pixels) {
                *to = table[usize::from(*from)];
            }
        }

        for stage in &self.stages {
            let (input, output) = stage.split(&mut self.arena);
            match &stage.layer {
                Layer::Map(map) => map.run(input),
                Layer::Conv(conv) => conv.run(input, output, &mut self.scratch),
                Layer::Depthwise(conv) => conv.run(input, output),
                Layer::MaxPool(pool) => pool.run(input, output),
                Layer::Mean(mean) => mean.run(input, output),
                Layer::Sum(sum) => sum.run(input, &self.kept[sum.kept]),
                Layer::Recall { kept } => output.copy_from_slice(&self.kept[*kept]),
                Layer::Dense { neurons, out } => dense(neurons, *out, input, output, &mut self.scratch),
                Layer::Softmax { weights, out_scale, out } => softmax(weights, *out_scale, *out, input),
            }
            if let Some(keep) = stage.keep {
                self.kept[keep].copy_from_slice(if stage.layer.is_in_place() { input } else { output });
            }
        }

        for (o, q) in self.output.iter_mut().zip(&self.arena[self.result..]) {
            *o = (i32::from(*q) - self.result_zero_point) as f32 * self.result_scale;
        }
        Ok(&self.output)
    }
}

impl Stage<'_> {
    /// Input and output of the stage. The output is empty for in-place layers.
    fn split<'a>(&self, arena: &'a mut [i8]) -> (&'a mut [i8], &'a mut [i8]) {
        let (low, high) = arena.split_at_mut(self.input.max(self.output));
        if self.layer.is_in_place() {
            (&mut high[..self.input_len], &mut [])
        } else if self.input < self.output {
            (&mut low[self.input..][..self.input_len], &mut high[..self.output_len])
        } else {
            (&mut high[..self.input_len], &mut low[self.output..][..self.output_len])
        }
    }
}
