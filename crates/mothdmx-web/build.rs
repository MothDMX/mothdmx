//! Gzips the vendored three.js once at build time, so the big screen page loads fast over a slow link too
//! (`lib.rs` serves it gzipped when the browser takes it), and names it by what is in it (`THREE_HASH`): browsers keep it
//! for a year, so a rebuilt file under the same name would never reach them.

use std::io::Write;

fn main() {
    let src = "static/vendor/three-0.186.1.min.js";
    println!("cargo:rerun-if-changed={src}");
    let js = std::fs::read(src).expect("the vendored three.js (static/vendor/README.md says how it is built)");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    gz.write_all(&js).unwrap();
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("three.min.js.gz");
    std::fs::write(out, gz.finish().unwrap()).unwrap();
    // FNV-1a over the file: any change gives the served file a new name
    let hash = js.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    println!("cargo:rustc-env=THREE_HASH={:08x}", hash >> 32);
}
