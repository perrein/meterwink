//! Reads the parts of a `.tflite` file the engine needs.
//!
//! Field numbers come from TensorFlow Lite's `schema.fbs`.

use alloc::vec::Vec;

use crate::Error;
use crate::flatbuffer::{Table, Vector};

type Result<T> = core::result::Result<T, Error>;

/// TensorFlow Lite operation codes.
pub mod op {
    pub const ADD: i32 = 0;
    pub const CONV_2D: i32 = 3;
    pub const DEPTHWISE_CONV_2D: i32 = 4;
    pub const DEQUANTIZE: i32 = 6;
    pub const FULLY_CONNECTED: i32 = 9;
    pub const MAX_POOL_2D: i32 = 17;
    pub const MUL: i32 = 18;
    pub const RESHAPE: i32 = 22;
    pub const SOFTMAX: i32 = 25;
    pub const TRANSPOSE: i32 = 39;
    pub const MEAN: i32 = 40;
    pub const LEAKY_RELU: i32 = 98;
    pub const QUANTIZE: i32 = 114;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DataType {
    Float32,
    Int32,
    UInt8,
    Int8,
}

pub struct Tensor<'m> {
    pub shape: Vec<usize>,
    pub data_type: DataType,
    /// One scale, or one per channel for weights.
    pub scales: Vec<f32>,
    pub zero_point: i32,
    /// Empty when the tensor is computed at run time.
    pub data: &'m [u8],
}

impl<'m> Tensor<'m> {
    /// Number of values.
    pub fn count(&self) -> usize {
        self.shape.iter().product()
    }

    pub fn scale(&self) -> Result<f32> {
        match self.scales[..] {
            [scale] => Ok(scale),
            _ => Err(Error::Unsupported("tensor without a single scale")),
        }
    }

    /// Constant int8 content.
    pub fn int8(&self) -> Result<&'m [i8]> {
        if self.data_type != DataType::Int8 || self.data.len() != self.count() {
            return Err(Error::Unsupported("expected constant int8 data"));
        }
        Ok(bytemuck::cast_slice(self.data))
    }

    /// Constant int32 content.
    pub fn int32(&self) -> Result<impl Iterator<Item = i32> + use<'m>> {
        if self.data_type != DataType::Int32 || self.data.len() != 4 * self.count() {
            return Err(Error::Unsupported("expected constant int32 data"));
        }
        Ok(self.data.as_chunks().0.iter().map(|b| i32::from_le_bytes(*b)))
    }
}

pub struct Operator<'m> {
    pub code: i32,
    pub inputs: Vec<i32>,
    pub output: i32,
    pub options: Option<Table<'m>>,
}

pub struct Model<'m> {
    codes: Vector<'m>,
    buffers: Vector<'m>,
    tensors: Vector<'m>,
    operators: Vector<'m>,
    pub input: i32,
    pub output: i32,
}

/// The only element of a list of tensor numbers.
fn single(mut ids: impl Iterator<Item = i32>) -> Result<i32> {
    match (ids.next(), ids.next()) {
        (Some(id), None) => Ok(id),
        _ => Err(Error::Unsupported("several inputs or outputs")),
    }
}

impl<'m> Model<'m> {
    pub fn parse(data: &'m [u8]) -> Result<Self> {
        if data.get(4..8) != Some(b"TFL3") {
            return Err(Error::Malformed);
        }
        let root = Table::root(data)?;
        let graphs = root.tables(2)?;
        if graphs.len() != 1 {
            return Err(Error::Unsupported("several graphs"));
        }
        let graph = graphs.get(0)?;
        Ok(Self {
            codes: root.tables(1)?,
            buffers: root.tables(4)?,
            tensors: graph.tables(0)?,
            operators: graph.tables(3)?,
            input: single(graph.i32s(1)?)?,
            output: single(graph.i32s(2)?)?,
        })
    }

    pub fn tensor(&self, id: i32) -> Result<Tensor<'m>> {
        let table = self.tensors.get(usize::try_from(id).map_err(|_| Error::Malformed)?)?;

        // Limits that keep every later size computation far from overflowing, on 32-bit chips too.
        let mut shape = Vec::new();
        let mut count = 1usize;
        for dimension in table.i32s(0)? {
            let dimension = usize::try_from(dimension).map_err(|_| Error::Malformed)?;
            count = count
                .checked_mul(dimension)
                .filter(|n| (1..=1 << 22).contains(n))
                .ok_or(Error::Unsupported("tensor size"))?;
            shape.push(dimension);
        }

        let data_type = match table.i8(1, 0)? {
            0 => DataType::Float32,
            2 => DataType::Int32,
            3 => DataType::UInt8,
            9 => DataType::Int8,
            _ => return Err(Error::Unsupported("tensor type")),
        };

        let mut scales = Vec::new();
        let mut zero_point = 0;
        if let Some(quantization) = table.table(4)? {
            scales.extend(quantization.f32s(2)?);
            if !scales.iter().all(|s| s.is_finite() && *s > 0.0) {
                return Err(Error::Malformed);
            }
            let mut zero_points = quantization.i64s(3)?;
            let first = zero_points.next().unwrap_or(0);
            if zero_points.any(|z| z != first) {
                return Err(Error::Unsupported("several zero points"));
            }
            if !(-128..=127).contains(&first) {
                return Err(Error::Unsupported("zero point"));
            }
            zero_point = first as i32;
        }

        let buffer = usize::try_from(table.i32(2, 0)?).map_err(|_| Error::Malformed)?;
        let data = self.buffers.get(buffer)?.bytes(0)?;
        Ok(Tensor { shape, data_type, scales, zero_point, data })
    }

    pub fn operators(&self) -> impl Iterator<Item = Result<Operator<'m>>> {
        (0..self.operators.len()).map(|i| {
            let table = self.operators.get(i)?;
            let index = usize::try_from(table.i32(0, 0)?).map_err(|_| Error::Malformed)?;
            let code = self.codes.get(index)?;
            Ok(Operator {
                // Old files only have the 8-bit code, recent ones have both.
                code: code.i32(3, 0)?.max(code.i8(0, 0)?.into()),
                inputs: table.i32s(1)?.collect(),
                output: single(table.i32s(2)?)?,
                options: table.table(4)?,
            })
        })
    }
}
