//! Checks that a firmware has the signature of the project, with the library that the connections already use.
#![allow(unsafe_code)]

use esp_idf_svc::sys::{
    mbedtls_md_type_t_MBEDTLS_MD_SHA256, mbedtls_pk_context, mbedtls_pk_free, mbedtls_pk_init,
    mbedtls_pk_parse_subpubkey, mbedtls_pk_verify, mbedtls_sha256_context, mbedtls_sha256_finish,
    mbedtls_sha256_free, mbedtls_sha256_init, mbedtls_sha256_starts, mbedtls_sha256_update,
};
use meter_app::SIGNING_KEY;

/// The SHA-256 of what it is given, part by part.
pub struct Digest(mbedtls_sha256_context);

impl Digest {
    pub fn new() -> Self {
        let mut context = mbedtls_sha256_context::default();
        // SAFETY: the context is ours, and stays where it is until it is freed.
        unsafe {
            mbedtls_sha256_init(&mut context);
            mbedtls_sha256_starts(&mut context, 0);
        }
        Self(context)
    }

    pub fn add(&mut self, part: &[u8]) {
        // SAFETY: the part is read, not kept.
        unsafe { mbedtls_sha256_update(&mut self.0, part.as_ptr(), part.len()) };
    }

    pub fn finish(mut self) -> [u8; 32] {
        let mut digest = [0; 32];
        // SAFETY: 32 bytes are what SHA-256 writes.
        unsafe { mbedtls_sha256_finish(&mut self.0, digest.as_mut_ptr()) };
        digest
    }
}

impl Drop for Digest {
    fn drop(&mut self) {
        // SAFETY: initialised in `new`.
        unsafe { mbedtls_sha256_free(&mut self.0) };
    }
}

/// Whether `signature` is the one of the project for a file with this digest.
pub fn is_signed(digest: &[u8; 32], signature: &[u8]) -> bool {
    let mut key = mbedtls_pk_context::default();
    let ends = SIGNING_KEY.as_ptr_range();
    // The function that reads the key of a certificate: it moves this pointer, and writes nothing there.
    let mut at = ends.start.cast_mut();
    // SAFETY: the key is ours and freed here; the others are only read.
    unsafe {
        mbedtls_pk_init(&mut key);
        let parsed = mbedtls_pk_parse_subpubkey(&mut at, ends.end, &mut key);
        let verified = parsed == 0
            && mbedtls_pk_verify(
                &mut key,
                mbedtls_md_type_t_MBEDTLS_MD_SHA256,
                digest.as_ptr(),
                digest.len(),
                signature.as_ptr(),
                signature.len(),
            ) == 0;
        mbedtls_pk_free(&mut key);
        verified
    }
}
