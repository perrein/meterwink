//! Compresses the web interface and the models, and lists the files of the interface.

use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

use flate2::Compression;
use flate2::write::{DeflateEncoder, GzEncoder};
use zopfli::Format;

const WEB: &str = "../../web/dist";
const MODELS: &str = "../../models";
/// Those that are in the firmware. The small ESP32 has less room.
const INCLUDED: &[&str] = &["dig-wink_v1_2", "dig-wink-large_v1_3", "ana-wink_v1_0"];
const INCLUDED_SMALL: &[&str] = &["dig-wink_v1_2", "dig-mini_23_s1_q", "ana-wink_v1_0"];

/// Slower for the firmware, where each kilobyte counts: a few percent smaller, in the same format.
fn compress(content: &[u8], format: Format) -> Vec<u8> {
    let mut packed = Vec::new();
    if env::var("PROFILE").is_ok_and(|profile| profile == "release") {
        zopfli::compress(zopfli::Options::default(), format, content, &mut packed).expect("in memory");
    } else if matches!(format, Format::Gzip) {
        GzEncoder::new(&mut packed, Compression::best()).write_all(content).expect("in memory");
    } else {
        DeflateEncoder::new(&mut packed, Compression::best()).write_all(content).expect("in memory");
    }
    packed
}

fn main() {
    println!("cargo::rerun-if-changed={WEB}");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo"));
    let small = env::var("TARGET").is_ok_and(|target| target == "xtensa-esp32-espidf");
    println!("cargo::rustc-check-cfg=cfg(small)");
    if small {
        println!("cargo::rustc-cfg=small");
    }
    for name in if small { INCLUDED_SMALL } else { INCLUDED } {
        let file = format!("{MODELS}/{name}.tflite");
        println!("cargo::rerun-if-changed={file}");
        let content = fs::read(&file).unwrap_or_else(|e| panic!("{file}: {e}"));
        fs::write(out.join(name), compress(&content, Format::Deflate)).expect("OUT_DIR");
    }
    let mut names = Vec::new();
    list(Path::new(WEB), "", &mut names);
    assert!(
        names.iter().any(|name| name == "index.html"),
        "the web interface is not built: run `npm install` then `npm run build` in the folder `web`"
    );
    assert!(names.iter().any(|name| name == "licences.txt"), "the licences must come with the firmware");
    names.sort();

    let mut hasher = DefaultHasher::new();
    let mut list = String::from("pub const FILES: &[File] = &[\n");
    for (i, name) in names.iter().enumerate() {
        let content = fs::read(Path::new(WEB).join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        (name, &content).hash(&mut hasher);
        let compressed = out.join(format!("{i}.gz"));
        fs::write(&compressed, compress(&content, Format::Gzip)).expect("OUT_DIR");

        let path = if name == "index.html" { "" } else { name };
        let kind = match name.rsplit('.').next() {
            Some("html") => "text/html; charset=utf-8",
            Some("css") => "text/css; charset=utf-8",
            Some("js") => "text/javascript; charset=utf-8",
            Some("svg") => "image/svg+xml",
            Some("png") => "image/png",
            Some("webp") => "image/webp",
            Some("webmanifest") => "application/manifest+json",
            Some("woff2") => "font/woff2",
            Some("txt") => "text/plain; charset=utf-8",
            _ => panic!("{name}: unknown type of file"),
        };
        // Vite puts the files named after their content in this folder.
        let fixed = name.starts_with("assets/");
        writeln!(
            list,
            "File {{ path: \"/{path}\", content_type: \"{kind}\", gzip: include_bytes!({compressed:?}), fixed: {fixed} }},"
        )
        .expect("in memory");
    }
    list.push_str("];\n");
    fs::write(out.join("files.rs"), list).expect("OUT_DIR");
    println!("cargo::rustc-env=WEB_TAG=\"{:016x}\"", hasher.finish());
}

/// Adds the files of a folder, with `/` in their names.
fn list(folder: &Path, start: &str, names: &mut Vec<String>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = format!("{start}{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            list(&entry.path(), &format!("{name}/"), names);
        } else {
            names.push(name);
        }
    }
}
