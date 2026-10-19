//! Importer for FreeStyler-style `.fxt` fixture definitions.
//!
//! An `.fxt` file is plain text: fields separated by commas or line ends, a field in double quotes may hold commas
//! and line breaks. The fields come in a fixed order:
//!
//! 1. manufacturer, optionally `Comments:` + a comment, then the model name
//! 2. channel count, pan channel, tilt channel, picture file
//! 3. gobo wheel, colour wheel, second gobo wheel, second colour wheel (each: channel, and when it isn't 0 the
//!    number of slots and that many value / picture pairs)
//! 4. shutter channel, its "light on" and "light off" values
//! 5. colour mixing on / off, then its three channels
//! 6. a name for every channel
//! 7. strobe channel and slow / medium / fast values, dimmer, iris, focus, zoom, reset channel and value, two gobo
//!    rotation channels, prism
//! 8. `Macros`, a row count, then for each macro a value (or -1) per channel and a picture name
//! 9. CTO, framing (on / off, then 8 blade channels and a rotation channel), frost, a third gobo wheel, pan fine,
//!    tilt fine, second frost, prism rotation, "dimmer pack", lamp channel with on / off values, RGB instead of CMY,
//!    fog machine (on / off, fog channel, fan channel)
//!
//! Channel numbers start at 1; 0 means the fixture has no such channel. Newer fields come last, so older files simply
//! end early: the parser stops wherever the file does.

use crate::fixture::{ChannelDef, ChannelRole, FixtureDef, FixtureMacro, Wheel, WheelSlot};
use anyhow::{bail, Context, Result};
use std::path::Path;

/// Reads one field the way `.fxt` files are written: skips leading blanks, honours double
/// quotes (which may span lines), and stops at a comma or line end.
pub struct FieldReader {
    s: Vec<u8>,
    pos: usize,
}

impl FieldReader {
    pub fn new(bytes: &[u8]) -> Self {
        Self { s: bytes.to_vec(), pos: 0 }
    }

    pub fn eof(&self) -> bool {
        self.pos >= self.s.len()
    }

    fn consume_terminator(&mut self) {
        while self.pos < self.s.len() && (self.s[self.pos] == b' ' || self.s[self.pos] == b'\t') {
            self.pos += 1;
        }
        if self.pos < self.s.len() {
            match self.s[self.pos] {
                b',' => self.pos += 1,
                b'\r' => {
                    self.pos += 1;
                    if self.pos < self.s.len() && self.s[self.pos] == b'\n' {
                        self.pos += 1;
                    }
                }
                b'\n' => self.pos += 1,
                _ => {}
            }
        }
    }

    pub fn next(&mut self) -> Result<String> {
        if self.eof() {
            bail!("unexpected end of file");
        }
        while self.pos < self.s.len() && (self.s[self.pos] == b' ' || self.s[self.pos] == b'\t') {
            self.pos += 1;
        }
        let text;
        if self.pos < self.s.len() && self.s[self.pos] == b'"' {
            self.pos += 1;
            let start = self.pos;
            while self.pos < self.s.len() && self.s[self.pos] != b'"' {
                self.pos += 1;
            }
            text = latin1(&self.s[start..self.pos]);
            self.pos = (self.pos + 1).min(self.s.len());
            // skip anything up to the delimiter
            while self.pos < self.s.len() && !matches!(self.s[self.pos], b',' | b'\r' | b'\n') {
                self.pos += 1;
            }
        } else {
            let start = self.pos;
            while self.pos < self.s.len() && !matches!(self.s[self.pos], b',' | b'\r' | b'\n') {
                self.pos += 1;
            }
            text = latin1(&self.s[start..self.pos]).trim_end().to_string();
        }
        self.consume_terminator();
        Ok(text)
    }

    pub fn int(&mut self) -> Result<i32> {
        let s = self.next()?;
        Ok(leading_int(&s))
    }

    fn opt(&mut self) -> Result<Option<String>> {
        if self.eof() {
            Ok(None)
        } else {
            self.next().map(Some)
        }
    }
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

/// The number a field starts with (" 35 " = 35, "12abc" = 12); 0 when it doesn't start with one.
fn leading_int(s: &str) -> i32 {
    let t = s.trim();
    let mut end = 0;
    for (i, c) in t.char_indices() {
        if c.is_ascii_digit() || (i == 0 && (c == '-' || c == '+')) {
            end = i + c.len_utf8();
        } else {
            break;
        }
    }
    t[..end].parse().unwrap_or(0)
}

/// Raw record as read from the file; channel numbers are 1-based, 0 = none.
#[derive(Debug, Default, Clone)]
pub struct FxtRecord {
    pub manufacturer: String,
    pub comment: String,
    pub name: String,
    pub channels: usize,
    pub pan: i32,
    pub tilt: i32,
    pub picture: String,
    pub gobo: (i32, Vec<(i32, String)>),
    pub color: (i32, Vec<(i32, String)>),
    pub gobo2: (i32, Vec<(i32, String)>),
    pub color2: (i32, Vec<(i32, String)>),
    pub blackout: (i32, i32, i32),
    /// Colour mixing: three channels (RGB when `rgb_flag`, else CMY).
    pub mix: Option<(i32, i32, i32)>,
    pub channel_names: Vec<String>,
    pub strobe: (i32, i32, i32, i32),
    pub intensity: i32,
    pub iris: i32,
    pub focus: i32,
    pub zoom: i32,
    pub reset: (i32, i32),
    pub gobo_rot: (i32, i32),
    pub prism: i32,
    pub macros: Vec<(Vec<Option<u8>>, String)>,
    pub cto: i32,
    pub frost: i32,
    pub gobo3: (i32, Vec<(i32, String)>),
    pub pan16: i32,
    pub tilt16: i32,
    pub frost2: i32,
    pub prism_rot: i32,
    pub dimmer_pack: bool,
    pub lamp: (i32, i32, i32),
    pub rgb_flag: Option<bool>,
    pub fogger: bool,
    pub fog: i32,
    pub fan: i32,
}

fn wheel(inp: &mut FieldReader) -> Result<(i32, Vec<(i32, String)>)> {
    // channel; unless it is 0: the number of slots, then each slot's value and picture
    let ch = inp.next()?;
    if ch == "0" {
        return Ok((0, Vec::new()));
    }
    let n = inp.int()?.max(0) as usize;
    let mut slots = Vec::with_capacity(n);
    for _ in 0..n {
        let v = inp.int()?;
        let img = inp.next()?;
        slots.push((v, img));
    }
    Ok((leading_int(&ch), slots))
}

pub fn parse_record(bytes: &[u8]) -> Result<FxtRecord> {
    let mut inp = FieldReader::new(bytes);
    let mut r = FxtRecord::default();
    r.manufacturer = inp.next().context("manufacturer")?;
    let x = inp.next()?;
    if x == "Comments:" {
        r.comment = inp.next()?;
        r.name = inp.next()?;
    } else {
        r.name = x;
    }
    r.channels = inp.int()?.clamp(0, 512) as usize;
    r.pan = inp.int()?;
    r.tilt = inp.int()?;
    r.picture = inp.next()?;
    r.gobo = wheel(&mut inp).context("gobo wheel")?;
    r.color = wheel(&mut inp).context("color wheel")?;
    r.gobo2 = wheel(&mut inp).context("gobo2 wheel")?;
    r.color2 = wheel(&mut inp).context("color2 wheel")?;
    r.blackout = (inp.int()?, inp.int()?, inp.int()?);
    if inp.eof() {
        return Ok(r);
    }
    let mix = inp.int()?;
    if mix != 0 {
        r.mix = Some((inp.int()?, inp.int()?, inp.int()?));
    }
    if inp.eof() {
        return Ok(r);
    }
    for _ in 0..r.channels {
        match inp.opt()? {
            Some(s) => r.channel_names.push(s),
            None => return Ok(r),
        }
    }
    if inp.eof() {
        return Ok(r);
    }
    r.strobe = (inp.int()?, inp.int()?, inp.int()?, inp.int()?); // channel, slow, medium, fast
    r.intensity = inp.int()?;
    r.iris = inp.int()?;
    r.focus = inp.int()?;
    r.zoom = inp.int()?;
    r.reset = (inp.int()?, inp.int()?); // channel, value
    r.gobo_rot = (inp.int()?, inp.int()?); // two rotation channels
    r.prism = inp.int()?;
    // "Macros", a row count (two more than the macros), then each macro: a value per channel and a picture
    match inp.opt()? {
        Some(m) if m == "Macros" => {
            let rows = inp.int()?.max(0) as usize;
            for _ in 0..rows.saturating_sub(2) {
                let mut vals = Vec::with_capacity(r.channels);
                for _ in 0..r.channels {
                    let s = inp.next()?;
                    let v = leading_int(&s);
                    vals.push(if s.trim().is_empty() || v < 0 { None } else { Some(v.min(255) as u8) });
                }
                let label = inp.next()?;
                r.macros.push((vals, label));
            }
        }
        _ => return Ok(r),
    }
    let Some(cto) = inp.opt()? else { return Ok(r) };
    r.cto = leading_int(&cto);
    let framing = inp.int()?;
    if framing == 1 {
        for _ in 0..8 {
            inp.next()?; // the blade channels
        }
        inp.next()?; // framing rotation
    }
    r.frost = inp.int()?;
    if inp.eof() {
        return Ok(r);
    }
    r.gobo3 = wheel(&mut inp)?;
    if inp.eof() {
        return Ok(r);
    }
    r.pan16 = inp.int()?;
    r.tilt16 = inp.int()?;
    r.frost2 = inp.int()?;
    r.prism_rot = inp.int()?;
    if inp.eof() {
        return Ok(r);
    }
    r.dimmer_pack = inp.int()? != 0;
    if inp.eof() {
        return Ok(r);
    }
    r.lamp = (inp.int()?, inp.int()?, inp.int()?);
    if inp.eof() {
        return Ok(r);
    }
    r.rgb_flag = Some(inp.int()? != 0);
    if inp.eof() {
        return Ok(r);
    }
    r.fogger = inp.int()? != 0;
    r.fog = inp.opt()?.map(|s| leading_int(&s)).unwrap_or(0);
    r.fan = inp.opt()?.map(|s| leading_int(&s)).unwrap_or(0);
    Ok(r)
}

/// Guess a role from a channel label when the record has no explicit field for it.
fn role_from_label(label: &str) -> ChannelRole {
    let l = label.to_ascii_lowercase();
    let has = |k: &str| l.contains(k);
    if has("fine") || has("16b") || has("lsb") {
        ChannelRole::Generic
    } else if has("red") {
        ChannelRole::Red
    } else if has("green") {
        ChannelRole::Green
    } else if has("blue") {
        ChannelRole::Blue
    } else if has("white") {
        ChannelRole::White
    } else if has("amber") {
        ChannelRole::Amber
    } else if has("dim") || has("intens") || l == "master" {
        ChannelRole::Intensity
    } else if has("strob") {
        ChannelRole::Strobe
    } else if has("shut") {
        ChannelRole::Shutter
    } else {
        ChannelRole::Generic
    }
}

impl FxtRecord {
    pub fn to_def(&self) -> FixtureDef {
        let n = self.channels;
        let mut chans: Vec<ChannelDef> = (0..n)
            .map(|i| ChannelDef {
                name: self.channel_names.get(i).cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| format!("Ch {}", i + 1)),
                ..Default::default()
            })
            .collect();
        let mut set = |ch: i32, role: ChannelRole| {
            if ch >= 1 && (ch as usize) <= n && chans[ch as usize - 1].role == ChannelRole::Generic {
                chans[ch as usize - 1].role = role;
            }
        };
        set(self.pan, ChannelRole::Pan);
        set(self.tilt, ChannelRole::Tilt);
        set(self.pan16, ChannelRole::PanFine);
        set(self.tilt16, ChannelRole::TiltFine);
        set(self.intensity, ChannelRole::Intensity);
        set(self.gobo.0, ChannelRole::Gobo1);
        set(self.gobo2.0, ChannelRole::Gobo2);
        set(self.gobo3.0, ChannelRole::Gobo3);
        set(self.color.0, ChannelRole::Color1);
        set(self.color2.0, ChannelRole::Color2);
        set(self.gobo_rot.0, ChannelRole::GoboRot1);
        set(self.gobo_rot.1, ChannelRole::GoboRot2);
        set(self.blackout.0, ChannelRole::Shutter);
        set(self.strobe.0, ChannelRole::Strobe);
        set(self.iris, ChannelRole::Iris);
        set(self.focus, ChannelRole::Focus);
        set(self.zoom, ChannelRole::Zoom);
        set(self.prism, ChannelRole::Prism);
        set(self.prism_rot, ChannelRole::PrismRot);
        set(self.frost, ChannelRole::Frost);
        set(self.frost2, ChannelRole::Frost2);
        set(self.cto, ChannelRole::Amber);
        set(self.lamp.0, ChannelRole::Lamp);
        set(self.reset.0, ChannelRole::Reset);
        if self.fogger {
            set(self.fog, ChannelRole::Fog);
            set(self.fan, ChannelRole::Fan);
        }
        if let Some((a, b, c)) = self.mix {
            let rgb = self.rgb_flag.unwrap_or_else(|| {
                let l = |ch: i32| self.channel_names.get((ch - 1).max(0) as usize).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
                !l(a).contains("cyan")
            });
            if rgb {
                set(a, ChannelRole::Red);
                set(b, ChannelRole::Green);
                set(c, ChannelRole::Blue);
            } else {
                set(a, ChannelRole::Cyan);
                set(b, ChannelRole::Magenta);
                set(c, ChannelRole::Yellow);
            }
        }
        for c in chans.iter_mut() {
            if c.role == ChannelRole::Generic {
                c.role = role_from_label(&c.name);
            }
        }
        if self.dimmer_pack {
            for c in chans.iter_mut() {
                c.role = ChannelRole::Intensity;
            }
        }
        // the shutter's "light on" value opens it, "light off" closes it (e.g. channel 1, on 35, off 0); it rests open
        // so a patched fixture lights up
        let (bch, bl_on, bl_off) = self.blackout;
        let shutter_values =
            if bch >= 1 && (bch as usize) <= n { Some((bl_off.clamp(0, 255) as u8, bl_on.clamp(0, 255) as u8)) } else { None };
        // files with the same value for on and off (often 0/0) mean 0 = closed, 255 = open (`FixtureDef::shutter`)
        if let Some((closed, open)) = shutter_values {
            chans[bch as usize - 1].default = if closed != open { open } else { 255 };
        }
        let mk_wheel = |w: &(i32, Vec<(i32, String)>)| -> Option<Wheel> {
            (w.0 >= 1 && (w.0 as usize) <= n).then(|| Wheel {
                channel: w.0 as usize - 1,
                slots: w
                    .1
                    .iter()
                    .map(|(v, l)| WheelSlot { value: (*v).clamp(0, 255) as u8, label: strip_ext(l), image: l.trim().to_string(), ..Default::default() })
                    .collect(),
            })
        };
        FixtureDef {
            manufacturer: self.manufacturer.trim().to_string(),
            model: self.name.trim().to_string(),
            comment: self.comment.trim().to_string(),
            image: self.picture.clone(),
            channels: chans,
            gobo_wheels: [&self.gobo, &self.gobo2, &self.gobo3].into_iter().filter_map(mk_wheel).collect(),
            color_wheels: [&self.color, &self.color2].into_iter().filter_map(mk_wheel).collect(),
            macros: self
                .macros
                .iter()
                .map(|(v, l)| FixtureMacro { label: strip_ext(l), values: v.clone() })
                .collect(),
            shutter_values,
            strobe_values: (self.strobe.0 >= 1).then(|| {
                let c = |v: i32| v.clamp(0, 255) as u8;
                (c(self.strobe.1), c(self.strobe.2), c(self.strobe.3))
            }),
            lamp_values: (self.lamp.0 >= 1).then(|| (self.lamp.1.clamp(0, 255) as u8, self.lamp.2.clamp(0, 255) as u8)),
            reset_value: (self.reset.0 >= 1).then(|| self.reset.1.clamp(0, 255) as u8),
            intensity_range: (0, 255),
            category: if self.pan >= 1 && self.tilt >= 1 { "Moving Head".into() } else { String::new() },
            source: None,
            mode_channel: None,
            mode_checked: false,
            pan_range: None,
            tilt_range: None,
        }
    }
}

fn strip_ext(s: &str) -> String {
    let t = s.trim();
    match t.rfind('.') {
        Some(i) if t.len() - i <= 5 => t[..i].to_string(),
        _ => t.to_string(),
    }
}

pub fn load(path: &Path) -> Result<FixtureDef> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let rec = parse_record(&bytes).with_context(|| format!("parsing {}", path.display()))?;
    let mut def = rec.to_def();
    def.source = Some(path.display().to_string());
    def.colours_from_presets();
    Ok(def)
}

/// Load every `*.fxt` in a fixture library directory.
pub fn load_dir(dir: &Path) -> (Vec<FixtureDef>, Vec<(String, String)>) {
    let mut ok = Vec::new();
    let mut errors = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return (ok, errors) };
    let mut paths: Vec<_> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("fxt")).unwrap_or(false))
        .collect();
    paths.sort();
    for p in paths {
        match load(&p) {
            Ok(d) if d.channel_count() > 0 => ok.push(d),
            Ok(_) => errors.push((p.display().to_string(), "zero channels".into())),
            Err(e) => errors.push((p.display().to_string(), format!("{e:#}"))),
        }
    }
    (ok, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up fixture: an 11-channel spot with a gobo wheel, a colour wheel, a shutter and one macro.
    const SPOT: &str = concat!(
        "Example Lights\r\nComments:\r\n\"Made up for this test\r\nsecond line\"\r\nDemo Spot 11\r\n",
        "11\r\n8\r\n10\r\ndemo-spot.png\r\n",
        "4\r\n2\r\n0\r\nopen.png\r\n20\r\nstar.png\r\n",
        "3\r\n1\r\n0\r\nwhite.png\r\n0\r\n0\r\n",
        "1\r\n40\r\n0\r\n 0 \r\n",
        "Shutter\r\nDimmer\r\nColour\r\nGobo\r\nGobo turn\r\nFocus\r\nPrism\r\nPan\r\nPan fine\r\nTilt\r\nTilt fine\r\n",
        "1\r\n30\r\n60\r\n90\r\n2\r\n\r\n6\r\n\r\n1\r\n200\r\n5\r\n\r\n7\r\n",
        "Macros\r\n 3 \r\n-1 \r\n-1 \r\n-1 \r\n-1 \r\n-1 \r\n-1 \r\n120\r\n-1 \r\n-1 \r\n-1 \r\n-1 \r\nprism in.png\r\n",
    );

    #[test]
    fn fields_are_read_like_the_files_write_them() {
        let mut i = FieldReader::new(b" 12 \r\n\"a, b\r\nc\"\r\nx,y\r\n\r\n");
        assert_eq!(i.next().unwrap(), "12");
        assert_eq!(i.next().unwrap(), "a, b\r\nc");
        assert_eq!(i.next().unwrap(), "x");
        assert_eq!(i.next().unwrap(), "y");
        assert_eq!(i.next().unwrap(), "");
        assert!(i.eof());
    }

    #[test]
    fn parses_moving_head() {
        let r = parse_record(SPOT.as_bytes()).unwrap();
        assert_eq!(r.manufacturer, "Example Lights");
        assert_eq!(r.comment, "Made up for this test\r\nsecond line");
        assert_eq!(r.name, "Demo Spot 11");
        assert_eq!(r.channels, 11);
        assert_eq!((r.pan, r.tilt), (8, 10));
        assert_eq!(r.gobo.0, 4);
        assert_eq!(r.gobo.1.len(), 2);
        assert_eq!(r.color.0, 3);
        assert_eq!(r.blackout, (1, 40, 0));
        assert_eq!(r.channel_names[0], "Shutter");
        assert_eq!(r.intensity, 2);
        assert_eq!(r.prism, 7);
        assert_eq!(r.macros.len(), 1);
        assert_eq!(r.macros[0].0[6], Some(120));
        assert_eq!(r.macros[0].1, "prism in.png");
        let d = r.to_def();
        assert_eq!(d.channels[7].role, ChannelRole::Pan);
        assert_eq!(d.channels[1].role, ChannelRole::Intensity);
        assert_eq!(d.channels[0].role, ChannelRole::Shutter);
        assert_eq!(d.gobo_wheels[0].channel, 3);
    }
}
