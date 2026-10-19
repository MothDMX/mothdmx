//! Import every .fxt fixture in a directory and report statistics.
//! usage: cargo run --example import_fxt -- <fixture library folder>
use mothdmx_core::fixture::ChannelRole;
use std::path::Path;

fn main() {
    let dir = std::env::args().nth(1).expect("usage: import_fxt <fixture library folder>");
    let (defs, errors) = mothdmx_core::fxt::load_dir(Path::new(&dir));
    let with = |r: ChannelRole| defs.iter().filter(|d| d.find(r).is_some()).count();
    println!("imported {} fixtures, {} failed", defs.len(), errors.len());
    println!(
        "pan/tilt: {}  intensity: {}  rgb: {}  gobo wheels: {}  color wheels: {}  macros: {}",
        with(ChannelRole::Pan),
        with(ChannelRole::Intensity),
        defs.iter().filter(|d| d.has_rgb()).count(),
        defs.iter().filter(|d| !d.gobo_wheels.is_empty()).count(),
        defs.iter().filter(|d| !d.color_wheels.is_empty()).count(),
        defs.iter().filter(|d| !d.macros.is_empty()).count(),
    );
    let placeholder = defs.iter().filter(|d| d.channels.iter().any(|c| c.name.starts_with("Ch "))).count();
    let macros_missing = defs
        .iter()
        .filter(|d| d.macros.is_empty())
        .filter(|d| {
            let src = std::fs::read(d.source.as_ref().unwrap()).unwrap_or_default();
            let txt = String::from_utf8_lossy(&src);
            // a Macros header whose row count implies at least one macro
            txt.split("Macros\r\n").nth(1).map(|t| t.trim_start().split_whitespace().next().unwrap_or("0").parse::<i32>().unwrap_or(0) > 2).unwrap_or(false)
        })
        .count();
    println!("fixtures with placeholder channel names: {placeholder}; macros expected but not parsed: {macros_missing}");
    for (p, e) in errors.iter().take(15) {
        println!("  FAIL {p}: {e}");
    }
    if let Some(name) = std::env::args().nth(2) {
        for d in defs.iter().filter(|d| d.model.contains(&name)) {
            println!("{}", serde_json::to_string_pretty(d).unwrap());
        }
    }
}
