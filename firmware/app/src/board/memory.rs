//! Where large things go. The memory inside the chip is fast and scarce: the models and the network
//! need it.

/// The device puts anything larger beside the chip: see `CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL`.
pub(crate) const LARGEST_INSIDE: usize = 64 * 1024;

/// A copy that is beside the chip whatever its length.
pub(crate) fn outside(content: &[u8]) -> Vec<u8> {
    let mut copy = Vec::with_capacity(content.len().max(LARGEST_INSIDE + 1));
    copy.extend_from_slice(content);
    copy
}
