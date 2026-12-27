//! The version of this firmware at a fixed place of its file. The installation page reads it there through the
//! cable, while the chip is stopped, to tell what a board has.
#![allow(unsafe_code)]

use std::hint::black_box;

/// What the page looks for, before the version.
const NAME: &[u8] = b"MeterWink ";

/// The name, the version, then zeros.
const fn mark() -> [u8; 32] {
    let version = meter_app::VERSION.as_bytes();
    let mut mark = [0; 32];
    let mut at = 0;
    // The last byte stays zero: it ends the text.
    while at < mark.len() - 1 && at < NAME.len() + version.len() {
        mark[at] = if at < NAME.len() { NAME[at] } else { version[at - NAME.len()] };
        at += 1;
    }
    mark
}

/// ESP-IDF puts this section right after its own description of the firmware, which starts every file: the mark
/// is 0x120 bytes into it.
#[used]
#[unsafe(link_section = ".rodata_custom_desc")]
static MARK: [u8; 32] = mark();

/// The linker only keeps what is used.
pub fn keep() {
    black_box(&MARK);
}
