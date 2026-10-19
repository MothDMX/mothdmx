//! Gobo pictures made with OpenAI's image model (only with an OpenAI key, `AiSettings::images`): the gobo editor's
//! "Make a picture with AI" and the Fixture Creator helper's `make_gobo_picture` tool.
//!
//! The model's picture becomes a round black-and-white gobo (`gobo_png`) saved in `My_Gobos` next to
//! My_Custom_Fixtures. A slot refers to it as `My_Gobos\name.png` in `WheelSlot.image`, which `Assets` finds there, so
//! every place that shows gobo pictures shows it. The slot keeps its drawn shape for a PC without the file.

use super::ai::Job;
use eframe::egui;
use mothdmx_core::ai::{self, Endpoint};
use mothdmx_core::fixture::WheelSlot;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Folder for AI-made gobo pictures, in MothDMX's data folder; also the start of a slot's `image`.
pub const FOLDER: &str = "My_Gobos";
/// Side of a saved gobo picture, in pixels.
const SIZE: u32 = 256;

pub fn dir() -> PathBuf {
    crate::config::data_dir().join(FOLDER)
}

/// The model's picture as a gobo: square, grey levels stretched so the pattern is white on black (turned round when
/// the model drew dark shapes on white paper), `SIZE` px, transparent outside the round gobo. PNG bytes.
pub fn gobo_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|_| "The picture service sent a picture MothDMX can't read.".to_string())?.to_luma8();
    let side = img.width().min(img.height());
    let sq = image::imageops::crop_imm(&img, (img.width() - side) / 2, (img.height() - side) / 2, side, side).to_image();
    let small = image::imageops::resize(&sq, SIZE, SIZE, image::imageops::FilterType::Triangle);
    let c = (SIZE as f32 - 1.0) / 2.0;
    let r = SIZE as f32 / 2.0;
    let dist = |x: u32, y: u32| ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
    // levels from the disc; which way round from the corners (asked for black there)
    let (mut inside, mut corner) = (Vec::new(), Vec::new());
    for (x, y, p) in small.enumerate_pixels() {
        if dist(x, y) < r - 1.0 {
            inside.push(p.0[0]);
        } else {
            corner.push(p.0[0] as u32);
        }
    }
    inside.sort_unstable();
    let pick = |q: f32| inside[((inside.len() - 1) as f32 * q) as usize] as f32;
    let (lo, hi) = (pick(0.02), pick(0.98));
    if hi - lo < 40.0 {
        return Err("The picture came back without a pattern. Describe the gobo differently and try again.".into());
    }
    let invert = corner.iter().sum::<u32>() / corner.len().max(1) as u32 > 128;
    let mut out = image::RgbaImage::new(SIZE, SIZE);
    for (x, y, p) in small.enumerate_pixels() {
        let mut v = ((p.0[0] as f32 - lo) / (hi - lo)).clamp(0.0, 1.0);
        if invert {
            v = 1.0 - v;
        }
        let v = (v * 255.0).round() as u8;
        // a soft 1.5 px edge round the disc
        let a = ((r - 0.5 - dist(x, y)) / 1.5).clamp(0.0, 1.0);
        out.put_pixel(x, y, image::Rgba([v, v, v, (a * 255.0).round() as u8]));
    }
    let mut png = Vec::new();
    out.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| format!("Could not make the gobo picture: {e}"))?;
    Ok(png)
}

/// Save a gobo picture under a new name made from `label`; returns what goes in the slot's `image`
/// (`My_Gobos\Pattern 3 1760570000123.png`).
pub fn save(dir: &Path, label: &str, png: &[u8]) -> Result<String, String> {
    let name: String = label.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).take(40).collect();
    let name = if name.trim().is_empty() { "Gobo".to_string() } else { name.trim().to_string() };
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let file = format!("{name} {ms}.png");
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not make {}: {e}", dir.display()))?;
    std::fs::write(dir.join(&file), png).map_err(|e| format!("Could not save the gobo picture: {e}"))?;
    Ok(format!("{FOLDER}\\{file}"))
}

/// Put a saved picture on the slot at `value` (its drawn shape stays, for a PC without the file). False when the
/// wheel has no slot there any more.
pub fn apply(slots: &mut [WheelSlot], value: u8, image: &str) -> bool {
    match slots.iter_mut().find(|s| s.value == value) {
        Some(s) => {
            s.image = image.to_string();
            true
        }
        None => false,
    }
}

/// A gobo picture being made for the slot at `value`.
pub struct Making {
    pub value: u8,
    pub label: String,
    pub started: Instant,
    job: Job<Vec<u8>>,
}

impl Making {
    /// Ask the image model for a picture of `description` (an error at once when the description is refused).
    pub fn start(ctx: &egui::Context, ep: &Endpoint, value: u8, label: &str, description: &str) -> Result<Self, String> {
        let prompt = ai::gobo_prompt(description)?;
        let ep = ep.clone();
        let job = Job::spawn(ctx, move || gobo_png(&ai::make_image(&ep, &prompt)?));
        Ok(Self { value, label: label.to_string(), started: Instant::now(), job })
    }

    /// The finished gobo picture (PNG), once it is ready.
    pub fn poll(&self) -> Option<Result<Vec<u8>, String>> {
        self.job.poll()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_of(img: image::GrayImage) -> Vec<u8> {
        let mut v = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
        v
    }

    /// A white square on black, the same drawn black on white, and a blank picture.
    #[test]
    fn model_pictures_become_round_white_on_black_gobos() {
        let shape = |bg: u8, fg: u8| image::GrayImage::from_fn(1024, 1024, |x, y| image::Luma([if (400..624).contains(&x) && (400..624).contains(&y) { fg } else { bg }]));
        for (bg, fg) in [(10, 240), (250, 5)] {
            let out = image::load_from_memory(&gobo_png(&png_of(shape(bg, fg))).unwrap()).unwrap().to_rgba8();
            assert_eq!(out.dimensions(), (SIZE, SIZE));
            assert_eq!(out.get_pixel(0, 0).0[3], 0, "outside the disc is transparent");
            assert_eq!(out.get_pixel(128, 128).0, [255, 255, 255, 255], "the pattern is white");
            assert_eq!(out.get_pixel(128, 30).0, [0, 0, 0, 255], "the rest of the disc is black");
        }
        assert!(gobo_png(&png_of(image::GrayImage::from_pixel(1024, 1024, image::Luma([0])))).is_err());
        assert!(gobo_png(b"not a picture").is_err());
    }

    #[test]
    fn saved_pictures_go_on_their_slot() {
        let d = std::env::temp_dir().join(format!("mothdmx-gobo-ai-{}", std::process::id()));
        let image = save(&d, "Pattern 3: swoosh!", b"png").unwrap();
        assert!(image.starts_with("My_Gobos\\Pattern 3 swoosh ") && image.ends_with(".png"), "{image}");
        assert!(d.join(image.trim_start_matches("My_Gobos\\")).is_file());
        let _ = std::fs::remove_dir_all(&d);
        let mut slots = vec![WheelSlot::new(4, "Pattern 1"), WheelSlot::new(20, "Pattern 3")];
        slots[1].gobo = Some(mothdmx_core::fixture::GoboShape::Spiral.pic());
        assert!(apply(&mut slots, 20, &image));
        assert_eq!(slots[1].image, image);
        assert!(slots[1].gobo.is_some(), "the drawn shape stays as a fallback");
        assert!(!apply(&mut slots, 99, &image));
    }
}
