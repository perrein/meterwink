//! Chooses the version of the sum of products, see `src/dot.rs`.

use std::env;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=METER_KERNEL");
    println!("cargo::rustc-check-cfg=cfg(kernel, values(\"pie\", \"mac16\", \"portable\"))");
    let target = env::var("TARGET").unwrap_or_default();
    let best = match target.split('-').nth(1) {
        _ if !target.starts_with("xtensa") => "portable",
        Some("esp32s3") => "pie",
        Some("esp32") => "mac16",
        _ => "portable",
    };
    // To compare them on the same chip.
    let kernel = env::var("METER_KERNEL").unwrap_or(best.into());
    println!("cargo::rustc-cfg=kernel=\"{kernel}\"");
}
