//! Turns the operations of a model into layers.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use crate::Error;
use crate::engine::{ADD_SHIFT, Layer, Map, Stage, Step, Sum};
use crate::flatbuffer::Table;
use crate::kernels::{Conv, Depthwise, MaxPool, Mean, Neuron, Output, Window};
use crate::model::{DataType, Model, Operator, Tensor, op};
use crate::quant::{Multiplier, quantize};

type Result<T> = core::result::Result<T, Error>;

/// The model being translated. Each operation reads the result of the previous one, or an earlier one that is
/// kept until then. An addition reads two.
pub struct Chain<'a, 'm> {
    model: &'a Model<'m>,
    pub stages: Vec<Stage<'m>>,
    /// Sizes of the results that are kept.
    pub kept: Vec<usize>,
    /// Result of the last operation.
    id: i32,
    pub tensor: Tensor<'m>,
    pub finished: bool,
}

impl<'a, 'm> Chain<'a, 'm> {
    pub fn start(model: &'a Model<'m>, input: &Tensor) -> Result<Self> {
        let operator = model.operators().next().ok_or(Error::Malformed)??;
        if !matches!(input.data_type, DataType::Float32 | DataType::UInt8)
            || operator.code != op::QUANTIZE
            || operator.inputs[..] != [model.input]
        {
            return Err(Error::Unsupported("does not start by quantizing an image"));
        }
        let tensor = computed(model, operator.output)?;
        if tensor.shape != input.shape {
            return Err(Error::Malformed);
        }
        Ok(Self { model, stages: Vec::new(), kept: Vec::new(), id: operator.output, tensor, finished: false })
    }

    pub fn push(&mut self, operator: &Operator<'m>) -> Result<()> {
        if self.finished {
            return Err(Error::Unsupported("operations after the output"));
        }
        if !operator.inputs.contains(&self.id) {
            self.recall(*operator.inputs.first().ok_or(Error::Malformed)?)?;
        }
        if operator.code == op::DEQUANTIZE {
            self.finished = operator.output == self.model.output;
            return Ok(());
        }
        if operator.code == op::QUANTIZE && operator.output == self.model.output {
            // The same numbers as unsigned bytes.
            let output = self.model.tensor(operator.output)?;
            self.finished = output.data_type == DataType::UInt8
                && output.scale()? == self.tensor.scale()?
                && output.zero_point == self.tensor.zero_point + 128;
            return Ok(());
        }

        let output = computed(self.model, operator.output)?;
        let context =
            Context { model: self.model, operator, id: self.id, input: &self.tensor, output: &output };
        let layer = match operator.code {
            op::RESHAPE => {
                context.check_same_values()?;
                None
            }
            op::TRANSPOSE => {
                context.check_same_values()?;
                if self.tensor.shape.iter().filter(|size| **size > 1).count() > 1 {
                    return Err(Error::Unsupported("transposed image"));
                }
                None
            }
            op::ADD if context.other_is_computed()? => {
                let (mut sum, other) = context.sum()?;
                sum.kept = self.keep(other)?;
                Some(Layer::Sum(sum))
            }
            op::MUL | op::ADD | op::LEAKY_RELU => {
                let (step, channels) = (context.step()?, context.channels()?);
                match self.stages.last_mut() {
                    Some(Stage { layer: Layer::Map(map), id, .. }) if map.channels == channels => {
                        map.steps.push(step);
                        *id = operator.output;
                        None
                    }
                    _ => Some(Layer::Map(Map { steps: vec![step], channels, tables: None })),
                }
            }
            op::CONV_2D => Some(context.conv()?),
            op::DEPTHWISE_CONV_2D => Some(context.depthwise()?),
            op::MAX_POOL_2D => Some(context.max_pool()?),
            op::MEAN => Some(context.mean()?),
            op::FULLY_CONNECTED => Some(context.dense()?),
            op::SOFTMAX => Some(context.softmax()?),
            code => return Err(Error::UnsupportedOp(code)),
        };
        if let Some(layer) = layer {
            let (input_len, output_len) = (self.tensor.count(), output.count());
            let id = operator.output;
            self.stages.push(Stage { layer, id, keep: None, input: 0, input_len, output: 0, output_len });
        }
        self.id = operator.output;
        self.tensor = output;
        Ok(())
    }

    /// Has an earlier result kept, and returns its place in `Engine::kept`.
    fn keep(&mut self, id: i32) -> Result<usize> {
        let stage = self.stages.iter_mut().rev().find(|stage| stage.id == id);
        let stage = stage.ok_or(Error::Unsupported("use of an unknown result"))?;
        let place = *stage.keep.get_or_insert(self.kept.len());
        if place == self.kept.len() {
            self.kept.push(stage.output_len);
        }
        Ok(place)
    }

    /// Goes back to an earlier result, for a model that splits into branches.
    fn recall(&mut self, id: i32) -> Result<()> {
        let tensor = computed(self.model, id)?;
        let layer = Layer::Recall { kept: self.keep(id)? };
        let (input_len, output_len) = (self.tensor.count(), tensor.count());
        self.stages.push(Stage { layer, id, keep: None, input: 0, input_len, output: 0, output_len });
        (self.id, self.tensor) = (id, tensor);
        Ok(())
    }
}

/// A tensor holding the result of an operation.
fn computed<'m>(model: &Model<'m>, id: i32) -> Result<Tensor<'m>> {
    let tensor = model.tensor(id)?;
    if tensor.data_type != DataType::Int8 {
        return Err(Error::Unsupported("model is not quantized to int8"));
    }
    if !tensor.data.is_empty() {
        return Err(Error::Malformed);
    }
    Ok(tensor)
}

/// Many more than the models have: each takes some memory beside its weights.
const MOST_CHANNELS: usize = 4096;

/// Checks that there is one scale for all output channels, or one for each.
fn check_weights(weights: &Tensor, channels: usize) -> Result<()> {
    if channels > MOST_CHANNELS {
        return Err(Error::Unsupported("too many channels"));
    }
    let scales = weights.scales.len();
    let known = weights.zero_point == 0 && (scales == 1 || scales == channels);
    if known { Ok(()) } else { Err(Error::Unsupported("weights quantization")) }
}

/// Everything needed to translate one operation.
struct Context<'a, 'm> {
    model: &'a Model<'m>,
    operator: &'a Operator<'m>,
    id: i32,
    input: &'a Tensor<'m>,
    output: &'a Tensor<'m>,
}

impl<'m> Context<'_, 'm> {
    fn options(&self) -> Result<Table<'m>> {
        self.operator.options.ok_or(Error::Malformed)
    }

    /// A size stored in the options.
    fn size(&self, field: usize) -> Result<usize> {
        usize::try_from(self.options()?.i32(field, 0)?).map_err(|_| Error::Malformed)
    }

    fn channels(&self) -> Result<usize> {
        self.input.shape.last().copied().ok_or(Error::Malformed)
    }

    fn constant(&self, index: usize) -> Result<Tensor<'m>> {
        self.model.tensor(*self.operator.inputs.get(index).ok_or(Error::Malformed)?)
    }

    /// Checks that the output represents the same numbers as the input.
    fn check_same_values(&self) -> Result<()> {
        let same = self.input.count() == self.output.count()
            && self.input.scale()? == self.output.scale()?
            && self.input.zero_point == self.output.zero_point;
        if same { Ok(()) } else { Err(Error::Unsupported("change of scale")) }
    }

    /// Output without activation.
    fn plain_output(&self) -> Output {
        Output { zero_point: self.output.zero_point, min: i8::MIN, max: i8::MAX }
    }

    /// Output limited by the activation in option `field`.
    fn activated_output(&self, field: usize) -> Result<Output> {
        let plain = self.plain_output();
        let scale = self.output.scale()?;
        let at = |real| quantize(real, scale, plain.zero_point);
        Ok(match self.options()?.i8(field, 0)? {
            0 => plain,
            1 => Output { min: at(0.0), ..plain },
            2 => Output { min: at(-1.0), max: at(1.0), ..plain },
            3 => Output { min: at(0.0), max: at(6.0), ..plain },
            _ => return Err(Error::Unsupported("activation")),
        })
    }

    /// The tensor added to the data.
    fn other(&self) -> Result<i32> {
        match self.operator.inputs[..] {
            [a, b] => Ok(if a == self.id { b } else { a }),
            _ => Err(Error::Malformed),
        }
    }

    fn other_is_computed(&self) -> Result<bool> {
        Ok(self.model.tensor(self.other()?)?.data.is_empty())
    }

    /// Its place of what is kept is left to the caller, with the tensor to keep.
    fn sum(&self) -> Result<(Sum, i32)> {
        let id = self.other()?;
        let other = computed(self.model, id)?;
        if other.shape != self.input.shape || other.shape != self.output.shape {
            return Err(Error::Unsupported("addition of different shapes"));
        }
        let scales = (f64::from(self.input.scale()?), f64::from(other.scale()?));
        let common = 2.0 * scales.0.max(scales.1);
        let terms = |scale: f64, zero_point: i32| {
            let multiplier = Multiplier::new(scale / common);
            Box::new(core::array::from_fn(|value| {
                multiplier.apply((i32::from(value as u8 as i8) - zero_point) << ADD_SHIFT)
            }))
        };
        let out_scale = f64::from(self.output.scale()?);
        let sum = Sum {
            kept: 0,
            data_terms: terms(scales.0, self.input.zero_point),
            kept_terms: terms(scales.1, other.zero_point),
            multiplier: Multiplier::new(common / (f64::from(1 << ADD_SHIFT) * out_scale)),
            out: self.activated_output(0)?,
        };
        Ok((sum, id))
    }

    fn step(&self) -> Result<Step> {
        if self.input.shape != self.output.shape {
            return Err(Error::Unsupported("broadcast of the data"));
        }
        let zero_point = self.input.zero_point;
        let in_scale = f64::from(self.input.scale()?);
        let out_scale = f64::from(self.output.scale()?);

        if self.operator.code == op::LEAKY_RELU {
            let slope = f64::from(self.options()?.f32(0, 0.0)?);
            if !(0.0..=1.0).contains(&slope) {
                return Err(Error::Unsupported("leaky slope"));
            }
            return Ok(Step::LeakyRelu {
                zero_point,
                positive: Multiplier::new(in_scale / out_scale),
                negative: Multiplier::new(in_scale * slope / out_scale),
                out: self.plain_output(),
            });
        }

        let data_is_first = self.operator.inputs.first() == Some(&self.id);
        let constant = self.constant(usize::from(data_is_first))?;
        let count = constant.count();
        if constant.shape.last().is_some_and(|last| *last != count)
            || (count != 1 && count != self.channels()?)
        {
            return Err(Error::Unsupported("constant is not one value per channel"));
        }
        let values = constant.int8()?.iter().map(|v| i32::from(*v) - constant.zero_point);
        let constant_scale = f64::from(constant.scale()?);
        let out = self.activated_output(0)?;

        if self.operator.code == op::MUL {
            let multiplier = Multiplier::new(in_scale * constant_scale / out_scale);
            return Ok(Step::Mul { zero_point, factors: values.collect(), multiplier, out });
        }
        let common = 2.0 * in_scale.max(constant_scale);
        let constant_multiplier = Multiplier::new(constant_scale / common);
        Ok(Step::Add {
            zero_point,
            terms: values.map(|v| constant_multiplier.apply(v << ADD_SHIFT)).collect(),
            input: Multiplier::new(in_scale / common),
            sum: Multiplier::new(common / (f64::from(1 << ADD_SHIFT) * out_scale)),
            out,
        })
    }

    /// Splits the weights by output channel and prepares the constants of each.
    fn neurons(&self, weights: &Tensor<'m>, count: usize) -> Result<Vec<Neuron<'m>>> {
        check_weights(weights, count)?;
        let mut biases = vec![0; count];
        if self.operator.inputs.get(2).is_some_and(|id| *id >= 0) {
            let bias = self.constant(2)?;
            if bias.count() != count {
                return Err(Error::Malformed);
            }
            biases = bias.int32()?.collect();
        }
        let in_scale = self.input.scale()?;
        let out_scale = f64::from(self.output.scale()?);
        // TensorFlow Lite multiplies in 32 bits here, and in 64 bits everywhere else.
        let single = self.operator.code == op::FULLY_CONNECTED && weights.scales.len() == 1;
        let product = |scale: f32| {
            if single { f64::from(in_scale * scale) } else { f64::from(in_scale) * f64::from(scale) }
        };
        let data = weights.int8()?;
        let filters = data.chunks_exact(data.len() / count);
        let scales = weights.scales.iter().cycle();
        Ok(filters
            .zip(biases)
            .zip(scales)
            .map(|((weights, bias), scale)| {
                let sum: i32 = weights.iter().map(|w| i32::from(*w)).sum();
                Neuron {
                    weights,
                    bias: bias.wrapping_sub(sum.wrapping_mul(self.input.zero_point)),
                    multiplier: Multiplier::new(product(*scale) / out_scale),
                }
            })
            .collect())
    }

    /// Vertical and horizontal windows. Padding and strides are options 0 to 2.
    fn windows(&self, height: usize, width: usize) -> Result<(Window, Window)> {
        let [1, in_height, in_width, _] = self.input.shape[..] else {
            return Err(Error::Malformed);
        };
        let same = self.options()?.i8(0, 0)? == 0;
        let rows = Window::new(in_height, height, self.size(2)?, same);
        let cols = Window::new(in_width, width, self.size(1)?, same);
        let (Some(rows), Some(cols)) = (rows, cols) else {
            return Err(Error::Unsupported("window size"));
        };
        Ok((rows, cols))
    }

    fn conv(&self) -> Result<Layer<'m>> {
        let options = self.options()?;
        if (options.i32(4, 1)?, options.i32(5, 1)?) != (1, 1) {
            return Err(Error::Unsupported("dilated convolution"));
        }
        let weights = self.constant(1)?;
        let [count, height, width, channels] = weights.shape[..] else {
            return Err(Error::Malformed);
        };
        if channels != self.channels()? {
            return Err(Error::Unsupported("grouped convolution"));
        }
        let (rows, cols) = self.windows(height, width)?;
        if self.output.shape[..] != [1, rows.output, cols.output, count] {
            return Err(Error::Malformed);
        }
        Ok(Layer::Conv(Conv {
            rows,
            cols,
            channels,
            input_zero_point: self.input.zero_point as _,
            neurons: self.neurons(&weights, count)?,
            out: self.activated_output(3)?,
        }))
    }

    fn depthwise(&self) -> Result<Layer<'m>> {
        let options = self.options()?;
        if (options.i32(3, 0)?, options.i32(5, 1)?, options.i32(6, 1)?) != (1, 1, 1) {
            return Err(Error::Unsupported("depthwise convolution"));
        }
        let weights = self.constant(1)?;
        let [1, height, width, channels] = weights.shape[..] else {
            return Err(Error::Malformed);
        };
        let (rows, cols) = self.windows(height, width)?;
        if channels != self.channels()? || self.output.shape[..] != [1, rows.output, cols.output, channels] {
            return Err(Error::Malformed);
        }
        check_weights(&weights, channels)?;
        let bias = self.constant(2)?;
        if bias.count() != channels {
            return Err(Error::Malformed);
        }
        let (in_scale, out_scale) = (f64::from(self.input.scale()?), f64::from(self.output.scale()?));
        let multipliers = weights.scales.iter().cycle();
        let multipliers = multipliers.map(|scale| Multiplier::new(in_scale * f64::from(*scale) / out_scale));
        Ok(Layer::Depthwise(Depthwise {
            rows,
            cols,
            input_zero_point: self.input.zero_point,
            weights: weights.int8()?,
            finish: bias.int32()?.zip(multipliers).collect(),
            out: self.activated_output(4)?,
        }))
    }

    fn mean(&self) -> Result<Layer<'m>> {
        let [1, height, width, channels] = self.input.shape[..] else {
            return Err(Error::Malformed);
        };
        let mut axes: Vec<_> = self.constant(1)?.int32()?.collect();
        axes.sort_unstable();
        if axes != [1, 2] || self.output.count() != channels {
            return Err(Error::Unsupported("average over something else than the image"));
        }
        let scale = f64::from(self.input.scale()?) / f64::from(self.output.scale()?);
        Ok(Layer::Mean(Mean {
            input_zero_point: self.input.zero_point,
            multiplier: Multiplier::new(scale).over(height * width),
            out: self.plain_output(),
        }))
    }

    fn max_pool(&self) -> Result<Layer<'m>> {
        let channels = self.channels()?;
        let (rows, cols) = self.windows(self.size(4)?, self.size(3)?)?;
        if self.output.shape[..] != [1, rows.output, cols.output, channels] {
            return Err(Error::Malformed);
        }
        if self.input.scale()? != self.output.scale()? || self.input.zero_point != self.output.zero_point {
            return Err(Error::Unsupported("change of scale"));
        }
        Ok(Layer::MaxPool(MaxPool { rows, cols, channels, out: self.activated_output(5)? }))
    }

    fn dense(&self) -> Result<Layer<'m>> {
        let weights = self.constant(1)?;
        let [count, inputs] = weights.shape[..] else {
            return Err(Error::Malformed);
        };
        if inputs != self.input.count() || count != self.output.count() {
            return Err(Error::Malformed);
        }
        Ok(Layer::Dense { neurons: self.neurons(&weights, count)?, out: self.activated_output(0)? })
    }

    fn softmax(&self) -> Result<Layer<'m>> {
        if self.input.count() != self.output.count() || self.input.count() != self.channels()? {
            return Err(Error::Unsupported("softmax over several rows"));
        }
        let step = self.input.scale()? * self.options()?.f32(0, 0.0)?;
        Ok(Layer::Softmax {
            weights: Box::new(core::array::from_fn(|distance| libm::expf(-step * distance as f32))),
            out_scale: self.output.scale()?,
            out: self.plain_output(),
        })
    }
}
