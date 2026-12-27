//! Free memory, inside the chip and in the external PSRAM, and what the stack has left.
#![allow(unsafe_code)]

use esp_idf_svc::sys::{
    MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM, heap_caps_get_free_size, heap_caps_get_largest_free_block,
    uxTaskGetStackHighWaterMark,
};

/// Bytes free inside the chip, where they are the scarcest.
pub fn free() -> usize {
    // SAFETY: only reads the state of the heap.
    unsafe { heap_caps_get_free_size(MALLOC_CAP_INTERNAL) }
}

pub fn log(when: &str) {
    // SAFETY: these functions only read the state of the heap and of the current task.
    let (internal, block, external, stack) = unsafe {
        (
            heap_caps_get_free_size(MALLOC_CAP_INTERNAL),
            heap_caps_get_largest_free_block(MALLOC_CAP_INTERNAL),
            heap_caps_get_free_size(MALLOC_CAP_SPIRAM),
            uxTaskGetStackHighWaterMark(std::ptr::null_mut()),
        )
    };
    log::info!(
        "{when}: {} KB free inside (largest block {} KB), {} KB in PSRAM, {} bytes of stack never used",
        internal / 1024,
        block / 1024,
        external / 1024,
        stack
    );
}
