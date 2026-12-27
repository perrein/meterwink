//! Runs the meter reading models (`.tflite`, int8) on a raw RGB image.
//!
//! The engine only knows the operations these models use, and only graphs that are a
//! single chain of operations. Everything is checked and allocated in [`Engine::new`];
//! [`Engine::run`] allocates nothing.
//!
//! All the heavy work goes through one function, `dot::dot`, which has a version for the
//! special instructions of each chip.

#![no_std]
// The compiler for the Xtensa chips accepts assembly code only with this.
#![cfg_attr(target_arch = "xtensa", feature(asm_experimental_arch))]

extern crate alloc;

mod dot;
mod engine;
mod flatbuffer;
mod kernels;
mod model;
mod quant;
mod translate;

pub use engine::{Engine, InputShape};

/// Why a model or an image was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The file is truncated or is not a `.tflite` file.
    Malformed,
    /// The model uses an operation the engine does not know (TensorFlow Lite code).
    UnsupportedOp(i32),
    /// The model uses a known operation in a way the engine does not handle.
    Unsupported(&'static str),
    /// The image does not have the size the model expects.
    InputSize { expected: usize, got: usize },
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::Malformed => f.write_str("malformed model file"),
            Error::UnsupportedOp(code) => write!(f, "unsupported operation {code}"),
            Error::Unsupported(what) => write!(f, "unsupported model: {what}"),
            Error::InputSize { expected, got } => {
                write!(f, "image has {got} bytes, the model expects {expected}")
            }
        }
    }
}

impl core::error::Error for Error {}
