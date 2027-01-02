//! The computations. Images are height x width x channels, stored row by row.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use crate::dot::{self, Block, dot};
use crate::quant::Multiplier;

/// One output channel of a convolution or of a dense layer. `dot::pixel` knows where its parts are.
#[repr(C)]
pub struct Neuron<'m> {
    /// Includes the correction for the input zero point.
    pub bias: i32,
    pub multiplier: Multiplier,
    pub weights: &'m [i8],
}

/// Working memory shared by all layers.
pub struct Scratch {
    patch: Box<[Block]>,
    weights: Box<[Block]>,
}

/// Weights are handled in batches of this size, to stay in the fast memory.
const BATCH: usize = 16 * 1024 / size_of::<Block>();

impl Scratch {
    /// For layers given by their number of neurons and of weights per neuron.
    pub fn new(layers: impl Iterator<Item = (usize, usize)>) -> Self {
        let (mut patch, mut weights) = (1, 1);
        for (neurons, len) in layers {
            let blocks = len.div_ceil(dot::LEN);
            patch = patch.max(blocks);
            weights = weights.max((neurons * blocks).min(BATCH).max(blocks));
        }
        Self { patch: vec![Block::ZERO; patch].into(), weights: vec![Block::ZERO; weights].into() }
    }

    pub fn memory(&self) -> usize {
        size_of_val(&self.patch[..]) + size_of_val(&self.weights[..])
    }

    /// Runs `work` on batches of neurons: index of the first one, neurons, their weights
    /// copied one after the other, and memory for the values they are applied to.
    fn batches<'n, 'm>(
        &mut self,
        neurons: &'n [Neuron<'m>],
        len: usize,
        mut work: impl FnMut(usize, &'n [Neuron<'m>], &[Block], &mut [Block]),
    ) {
        let blocks = len.div_ceil(dot::LEN).max(1);
        let patch = &mut self.patch[..blocks];
        let size = self.weights.len() / blocks;
        for (i, batch) in neurons.chunks(size).enumerate() {
            for (neuron, to) in batch.iter().zip(self.weights.chunks_exact_mut(blocks)) {
                let to = Block::values_mut(to);
                dot::copy(neuron.weights, to);
                to[len..].fill(0);
            }
            work(i * size, batch, &self.weights, patch);
        }
    }
}

/// Output offset and limits (the limits implement the activation).
#[derive(Clone, Copy)]
pub struct Output {
    pub zero_point: i32,
    pub min: i8,
    pub max: i8,
}

impl Output {
    #[inline(always)]
    pub fn finish(self, x: i32) -> i8 {
        // Not `clamp`, which panics when a corrupt model gives min > max.
        x.saturating_add(self.zero_point).max(self.min.into()).min(self.max.into()) as i8
    }
}

pub fn dense(neurons: &[Neuron], out: Output, input: &[i8], output: &mut [i8], scratch: &mut Scratch) {
    scratch.batches(neurons, input.len(), |first, batch, weights, values| {
        dot::copy(input, Block::values_mut(values));
        let weights = weights.chunks_exact(values.len());
        for ((o, n), weights) in output[first..].iter_mut().zip(batch).zip(weights) {
            *o = out.finish(n.multiplier.apply_once(dot(weights, values).wrapping_add(n.bias)));
        }
    });
}

/// Positions of a sliding window along one dimension.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub input: usize,
    pub output: usize,
    pub size: usize,
    stride: usize,
    padding: usize,
}

impl Window {
    /// `same` pads the image so that a stride of 1 keeps its size.
    pub fn new(input: usize, size: usize, stride: usize, same: bool) -> Option<Self> {
        if !(1..=input + 1).contains(&size) || !(1..=input).contains(&stride) {
            return None;
        }
        let (output, padding) = if same {
            let output = input.div_ceil(stride);
            (output, ((output - 1) * stride + size).saturating_sub(input) / 2)
        } else {
            (input.checked_sub(size)? / stride + 1, 0)
        };
        Some(Self { input, output, size, stride, padding })
    }

    /// Part of the window inside the image: (first input index, first window index, length).
    #[inline]
    fn at(&self, i: usize) -> (usize, usize, usize) {
        let start = i * self.stride;
        let skipped = self.padding.saturating_sub(start);
        let first = (start + skipped) - self.padding;
        (first, skipped, (self.size - skipped).min(self.input - first))
    }
}

pub struct Conv<'m> {
    pub rows: Window,
    pub cols: Window,
    pub channels: usize,
    pub input_zero_point: dot::Value,
    pub neurons: Vec<Neuron<'m>>,
    pub out: Output,
}

impl Conv<'_> {
    /// Number of weights of one filter.
    pub fn patch_len(&self) -> usize {
        self.rows.size * self.cols.size * self.channels
    }

    pub fn run(&self, input: &[i8], output: &mut [i8], scratch: &mut Scratch) {
        let reduces = self.neurons.iter().all(|neuron| neuron.multiplier.reduces());
        scratch.batches(&self.neurons, self.patch_len(), |first, batch, weights, patch| {
            let mut pixels = output.chunks_exact_mut(self.neurons.len());
            for y in 0..self.rows.output {
                for x in 0..self.cols.output {
                    let Some(pixel) = pixels.next() else { return };
                    self.copy_patch(input, y, x, Block::values_mut(patch));
                    if reduces && dot::pixel(batch, self.out, weights, patch, &mut pixel[first..]) {
                        continue;
                    }
                    let weights = weights.chunks_exact(patch.len());
                    for ((o, n), weights) in pixel[first..].iter_mut().zip(batch).zip(weights) {
                        let sum = dot(weights, patch).wrapping_add(n.bias);
                        *o = self.out.finish(n.multiplier.apply(sum));
                    }
                }
            }
        });
    }

    /// Copies the part of the input under the window.
    fn copy_patch(&self, input: &[i8], y: usize, x: usize, patch: &mut [dot::Value]) {
        let depth = self.channels;
        let (row, patch_row, height) = self.rows.at(y);
        let (col, patch_col, width) = self.cols.at(x);
        // Outside the image counts as zero, which is the zero point once quantized.
        if height < self.rows.size || width < self.cols.size {
            patch.fill(self.input_zero_point);
        }
        for r in 0..height {
            let from = ((row + r) * self.cols.input + col) * depth;
            let to = ((patch_row + r) * self.cols.size + patch_col) * depth;
            dot::copy(&input[from..][..width * depth], &mut patch[to..][..width * depth]);
        }
    }
}

/// A convolution where each output channel only sees the input channel of the same number.
pub struct Depthwise<'m> {
    pub rows: Window,
    pub cols: Window,
    pub input_zero_point: i32,
    /// Row by row, then by channel.
    pub weights: &'m [i8],
    /// For each channel.
    pub finish: Vec<(i32, Multiplier)>,
    pub out: Output,
}

impl Depthwise<'_> {
    pub fn run(&self, input: &[i8], output: &mut [i8]) {
        /// Channels handled together.
        const PART: usize = 32;
        let depth = self.finish.len();
        let mut pixels = output.chunks_exact_mut(depth);
        for y in 0..self.rows.output {
            let (row, window_row, height) = self.rows.at(y);
            for x in 0..self.cols.output {
                let Some(pixel) = pixels.next() else { return };
                let (col, window_col, width) = self.cols.at(x);
                for (part, (pixel, finish)) in
                    pixel.chunks_mut(PART).zip(self.finish.chunks(PART)).enumerate()
                {
                    let mut sums = [0i32; PART];
                    for r in 0..height {
                        for c in 0..width {
                            // What is outside of the image counts as zero.
                            let from = ((row + r) * self.cols.input + col + c) * depth + part * PART;
                            let at =
                                ((window_row + r) * self.cols.size + window_col + c) * depth + part * PART;
                            let values = input[from..][..pixel.len()].iter().zip(&self.weights[at..]);
                            for (sum, (value, weight)) in sums.iter_mut().zip(values) {
                                *sum += (i32::from(*value) - self.input_zero_point) * i32::from(*weight);
                            }
                        }
                    }
                    for ((o, sum), (bias, multiplier)) in pixel.iter_mut().zip(sums).zip(finish) {
                        *o = self.out.finish(multiplier.apply(sum.wrapping_add(*bias)));
                    }
                }
            }
        }
    }
}

/// The average of each channel over the whole image.
pub struct Mean {
    pub input_zero_point: i32,
    pub multiplier: Multiplier,
    pub out: Output,
}

impl Mean {
    pub fn run(&self, input: &[i8], output: &mut [i8]) {
        let output_len = output.len();
        for (channel, o) in output.iter_mut().enumerate() {
            let values = input[channel..].iter().step_by(output_len);
            let sum: i32 = values.map(|value| i32::from(*value) - self.input_zero_point).sum();
            *o = self.out.finish(self.multiplier.apply(sum));
        }
    }
}

pub struct MaxPool {
    pub rows: Window,
    pub cols: Window,
    pub channels: usize,
    pub out: Output,
}

impl MaxPool {
    pub fn run(&self, input: &[i8], output: &mut [i8]) {
        let depth = self.channels;
        let mut pixels = output.chunks_exact_mut(depth);
        for y in 0..self.rows.output {
            let (row, _, height) = self.rows.at(y);
            for x in 0..self.cols.output {
                let Some(pixel) = pixels.next() else { return };
                let (col, _, width) = self.cols.at(x);
                pixel.fill(self.out.min);
                for r in row..row + height {
                    let from = (r * self.cols.input + col) * depth;
                    for values in input[from..from + width * depth].chunks_exact(depth) {
                        for (o, v) in pixel.iter_mut().zip(values) {
                            *o = (*o).max(*v);
                        }
                    }
                }
                for o in pixel {
                    *o = (*o).min(self.out.max);
                }
            }
        }
    }
}

/// `weights[d]` is the exponential for a value `d` below the largest one.
pub fn softmax(weights: &[f32; 256], out_scale: f32, out: Output, values: &mut [i8]) {
    let max = values.iter().copied().max().unwrap_or(0);
    let weight = |v: i8| weights[usize::from(max.abs_diff(v))];
    let sum: f32 = values.iter().map(|v| weight(*v)).sum();
    let factor = 1.0 / (sum * out_scale);
    for v in values {
        *v = out.finish((weight(*v) * factor + 0.5) as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_positions() {
        let same = Window::new(32, 5, 1, true).unwrap();
        assert_eq!(same.output, 32);
        assert_eq!(same.at(0), (0, 2, 3));
        assert_eq!(same.at(2), (0, 0, 5));
        assert_eq!(same.at(31), (29, 0, 3));

        let pool = Window::new(20, 2, 2, false).unwrap();
        assert_eq!(pool.output, 10);
        assert_eq!(pool.at(9), (18, 0, 2));

        assert!(Window::new(2, 3, 1, false).is_none());
    }
}
