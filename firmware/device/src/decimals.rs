//! Replaces the part of the C library that prints and reads decimals: 16 KB that no C code here needs.
//! Rust has its own.
#![allow(unsafe_code)]

use std::ffi::c_int;

/// `printf` calls it for `%f`, and then says that it failed.
#[unsafe(no_mangle)]
extern "C" fn _printf_float() -> c_int {
    -1
}

/// `scanf` calls it for `%f`, and then finds nothing.
#[unsafe(no_mangle)]
extern "C" fn _scanf_float() -> c_int {
    1
}
