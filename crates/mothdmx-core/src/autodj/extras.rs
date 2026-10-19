//! What a light can do beyond brightness, colour and where it points, read from its channels and their DMX charts, so
//! the Auto DJ uses every feature a light has: gobos that shake or turn, a prism (in, or turning), zoom (tight beams,
//! wide washes), frost and iris, and the split slots of a colour wheel (two colours in one beam).
//!
//! Charts say things in many ways ("Gobo 2 shake", "Pattern 2 dithering", "Prism rotation slow to fast"), so the words
//! are matched loosely. When a chart says nothing the light is left as it is, except for a prism and frost, which are
//! out / off at 0 on nearly every light.

use crate::fixture::{colour_distance, ChannelRange, ChannelRole as R, FixtureDef};

/// A split slot is used for two colours when both halves are this close to them (`colour_distance`).
const NEAR_SPLIT: f32 = 230.0;

fn lower(r: &ChannelRange) -> String {
    r.label.to_lowercase()
}

fn has(s: &str, words: &[&str]) -> bool {
    words.iter().any(|w| s.contains(w))
}

/// A value `frac` of the way into range `r` from its slow end ("fast to slow" charts run the other way).
fn speed_in(r: &ChannelRange, frac: f32) -> u8 {
    let l = lower(r);
    let fast_first = match (l.find("fast"), l.find("slow")) {
        (Some(f), Some(s)) => f < s,
        _ => false,
    };
    let frac = if fast_first { 1.0 - frac } else { frac };
    (r.from as f32 + (r.to as f32 - r.from as f32) * frac.clamp(0.0, 1.0)).round() as u8
}

/// The first number in a label ("Gobo 2 shake" → 2).
fn number(s: &str) -> Option<u32> {
    let digits: String = s.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

const ROTATE: &[&str] = &["rot", "spin", "turn", "clockwise", " cw", "ccw", "scroll"];
const SHAKE: &[&str] = &["shak", "dither", "wobb", "scratch", "vibrat", "jitter", "bounce", "flicker"];

/// The gobo wheel's value for slot `k` shaking (a "Gobo 2 shake" range at a medium speed), when the chart has it.
pub fn gobo_shake(d: &FixtureDef, k: usize) -> Option<u8> {
    let w = d.gobo_wheels.first()?;
    let slot = w.slots.get(k)?;
    let ranges: Vec<&ChannelRange> = d.channels.get(w.channel)?.ranges.iter().filter(|r| has(&lower(r), SHAKE)).collect();
    if ranges.is_empty() {
        return None;
    }
    // by the gobo's number ("Pattern 2" ↔ "Pattern 2 dithering"), else the k-th shake for the k-th gobo
    let by_number = number(&slot.label).and_then(|n| ranges.iter().find(|r| number(&r.label) == Some(n)));
    let r = by_number.or_else(|| ranges.get(k.checked_sub(1)?))?;
    Some(speed_in(r, 0.5))
}

/// A gobo rotation channel turning slowly: (channel, value).
pub fn gobo_spin(d: &FixtureDef) -> Option<(usize, u8)> {
    gobo_spins(d).first().copied()
}

/// Every way a gobo rotation channel turns slowly (one value per turning range: clockwise, the other way...).
pub fn gobo_spins(d: &FixtureDef) -> Vec<(usize, u8)> {
    let Some(c) = d.find(R::GoboRot1) else { return Vec::new() };
    d.channels[c]
        .ranges
        .iter()
        .filter(|r| {
            let l = lower(r);
            has(&l, ROTATE) && !has(&l, &["index", "position", "stop", "no rot", "no function"])
        })
        .map(|r| (c, speed_in(r, 0.3)))
        .collect()
}

/// The prism: the channels and values that take it out, put it in, and make it turn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prism {
    pub off: Vec<(usize, u8)>,
    pub on: Vec<(usize, u8)>,
    pub spin: Vec<(usize, u8)>,
}

/// What the prism channels can do (None: no prism). "Out" is the range that says so ("Closed", "Off", "No prism"), else
/// the one with the channel's resting value; the first other range that doesn't turn is "in".
pub fn prism(d: &FixtureDef) -> Option<Prism> {
    let c = d.find(R::Prism)?;
    let ch = &d.channels[c];
    let mut ranges: Vec<&ChannelRange> = ch.ranges.iter().filter(|r| r.to >= r.from).collect();
    ranges.sort_by_key(|r| r.from);
    let rot_ch = d.find(R::PrismRot).and_then(|rc| {
        let r = d.channels[rc].ranges.iter().find(|r| has(&lower(r), ROTATE) && !has(&lower(r), &["index", "position", "stop", "no function"]));
        match r {
            Some(r) => Some((rc, speed_in(r, 0.3))),
            None if d.channels[rc].ranges.is_empty() => Some((rc, 160)),
            None => None,
        }
    });
    if ranges.is_empty() {
        // no chart: in at 200 on nearly every light (0-127 out / 128-255 in, or 0-7 out / 8-255 in)
        let on = vec![(c, 200)];
        let spin = rot_ch.map(|r| vec![(c, 200), r]).unwrap_or_default();
        return Some(Prism { off: vec![(c, 0)], on, spin });
    }
    let off_words = ["out", "off", "no prism", "none", "no function", "close"];
    let out = ranges
        .iter()
        .position(|r| has(&lower(r), &off_words) && !has(&lower(r), ROTATE))
        .or_else(|| ranges.iter().position(|r| (r.from..=r.to).contains(&ch.default)))
        .unwrap_or(0);
    let still = ranges.iter().enumerate().find(|(i, r)| *i != out && !has(&lower(r), ROTATE) && !has(&lower(r), &off_words)).map(|(_, r)| r);
    let turning = ranges.iter().enumerate().find(|(i, r)| *i != out && has(&lower(r), ROTATE)).map(|(_, r)| r);
    let mid = |r: &ChannelRange| ((r.from as u16 + r.to as u16) / 2) as u8;
    let on = match (still, turning) {
        (Some(r), _) => vec![(c, mid(r))],
        // only a turning prism: in, turning slowly
        (None, Some(r)) => vec![(c, speed_in(r, 0.05))],
        (None, None) => return None,
    };
    let spin = match (turning, rot_ch) {
        (_, Some(rc)) => {
            let mut v = on.clone();
            v.push(rc);
            v
        }
        (Some(r), None) => vec![(c, speed_in(r, 0.3))],
        (None, None) => Vec::new(),
    };
    let mut off = vec![(c, mid(ranges[out]))];
    if let Some((rc, _)) = rot_ch {
        off.push((rc, d.channels[rc].default));
    }
    Some(Prism { off, on, spin })
}

/// Zoom: (channel, narrow, wide), when the chart says which end is which.
pub fn zoom(d: &FixtureDef) -> Option<(usize, u8, u8)> {
    let c = d.find(R::Zoom)?;
    let narrow = ["narrow", "small", "tight", "spot", "min"];
    let wide = ["wide", "big", "large", "flood", "max"];
    for r in &d.channels[c].ranges {
        let l = lower(r);
        let n = narrow.iter().filter_map(|w| l.find(w)).min();
        let w = wide.iter().filter_map(|x| l.find(x)).min();
        let at = |f: f32| (r.from as f32 + (r.to as f32 - r.from as f32) * f).round() as u8;
        match (n, w) {
            (Some(n), Some(w)) if n < w => return Some((c, at(0.1), at(0.9))),
            (Some(_), Some(_)) => return Some((c, at(0.9), at(0.1))),
            _ => {}
        }
    }
    None
}

/// Frost in: (channel, value).
pub fn frost(d: &FixtureDef) -> Option<(usize, u8)> {
    let c = d.find(R::Frost)?;
    let ranges = &d.channels[c].ranges;
    if ranges.is_empty() {
        return Some((c, 200));
    }
    let r = ranges.iter().find(|r| {
        let l = lower(r);
        !has(&l, &["off", "out", "no ", "open"]) && r.to > d.channels[c].default
    })?;
    Some((c, (r.from as f32 + (r.to as f32 - r.from as f32) * 0.7).round() as u8))
}

/// Iris closed down for a tight beam: (channel, value), when the chart says how it closes.
pub fn iris_tight(d: &FixtureDef) -> Option<(usize, u8)> {
    let c = d.find(R::Iris)?;
    let r = d.channels[c].ranges.iter().find(|r| {
        let l = lower(r);
        has(&l, &["close", "small", "min"]) && !has(&l, &["pulse", "strobe", "random"])
    })?;
    // "open to close" / "max to min": 60 % of the way; "close to open": 40 %
    let l = lower(r);
    let closes_last = match (l.find("open").or(l.find("max")).or(l.find("big")), l.find("clos").or(l.find("min")).or(l.find("small"))) {
        (Some(o), Some(cl)) => o < cl,
        _ => true,
    };
    let f = if closes_last { 0.6 } else { 0.4 };
    Some((c, (r.from as f32 + (r.to as f32 - r.from as f32) * f).round() as u8))
}

/// A split slot of the colour wheel showing colours `a` and `b` (either way round): (channel, value).
pub fn split_slot(d: &FixtureDef, a: (u8, u8, u8), b: (u8, u8, u8)) -> Option<(usize, u8)> {
    let w = d.color_wheels.first()?;
    w.slots
        .iter()
        .filter_map(|s| match s.colours()[..] {
            [x, y] => {
                let d1 = colour_distance(x, a).max(colour_distance(y, b));
                let d2 = colour_distance(x, b).max(colour_distance(y, a));
                Some((d1.min(d2), s.value))
            }
            _ => None,
        })
        .filter(|(dist, _)| *dist < NEAR_SPLIT)
        .min_by(|p, q| p.0.total_cmp(&q.0))
        .map(|(_, v)| (w.channel, v))
}

/// The colours a light's colour wheel can show (single colours, whites included), for palettes made from them.
pub fn wheel_colours(d: &FixtureDef) -> Vec<[u8; 3]> {
    let Some(w) = d.color_wheels.first() else { return Vec::new() };
    let mut v: Vec<[u8; 3]> = Vec::new();
    for s in &w.slots {
        if let [c] = s.colours()[..] {
            let c = [c.0, c.1, c.2];
            if c.iter().any(|x| *x > 40) && !v.contains(&c) {
                v.push(c);
            }
        }
    }
    v
}

/// The wheel's split slots (two colours in one beam).
pub fn split_count(d: &FixtureDef) -> usize {
    d.color_wheels.first().map(|w| w.slots.iter().filter(|s| s.colours().len() == 2).count()).unwrap_or(0)
}

/// What a light can do beyond brightness, colour and aim, in words for the AI and the screen ("prism", "gobo shake").
pub fn words(d: &FixtureDef) -> Vec<&'static str> {
    let mut v = Vec::new();
    let leds = [(R::White, "white LED"), (R::Amber, "amber LED"), (R::Uv, "UV LED")];
    for (r, w) in leds {
        if d.has_rgb() && d.find(r).is_some() {
            v.push(w);
        }
    }
    if split_count(d) > 0 {
        v.push("split colours (two colours in one beam)");
    }
    if (1..d.gobo_wheels.first().map(|w| w.slots.len()).unwrap_or(0)).any(|k| gobo_shake(d, k).is_some()) {
        v.push("gobo shake");
    }
    if gobo_spin(d).is_some() {
        v.push("gobo rotation");
    }
    if let Some(p) = prism(d) {
        v.push(if p.spin.is_empty() { "prism" } else { "prism (turning)" });
    }
    if zoom(d).is_some() {
        v.push("zoom");
    }
    if frost(d).is_some() {
        v.push("frost");
    }
    if iris_tight(d).is_some() {
        v.push("iris");
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{ChannelDef, Wheel, WheelSlot};

    fn ch(n: &str, r: R, ranges: &[(u8, u8, &str)]) -> ChannelDef {
        ChannelDef { name: n.into(), role: r, ranges: ranges.iter().map(|(a, b, l)| ChannelRange::new(*a, *b, l)).collect(), ..Default::default() }
    }

    /// The user's 12-channel head: gobos that shake ("dithering"), a prism that is "Closed", "Open" or turning.
    fn head() -> FixtureDef {
        FixtureDef {
            channels: vec![
                ch("Pan", R::Pan, &[]),
                ch("Gobo", R::Gobo1, &[(0, 7, "Open"), (8, 15, "Pattern 2"), (16, 23, "Pattern 3"), (64, 71, "Pattern 1 dithering"), (72, 79, "Pattern 2 dithering"), (80, 87, "Pattern 3 dithering")]),
                ch("Prism", R::Prism, &[(0, 7, "Closed"), (8, 127, "Open"), (128, 255, "Prism rotation slow to fast")]),
                ch("Colour", R::Color1, &[]),
            ],
            gobo_wheels: vec![Wheel { channel: 1, slots: vec![WheelSlot::new(3, "Open"), WheelSlot::new(11, "Pattern 2"), WheelSlot::new(19, "Pattern 3")] }],
            color_wheels: vec![Wheel {
                channel: 3,
                slots: vec![WheelSlot::new(0, "White"), WheelSlot::new(10, "Red"), WheelSlot { colour: Some([255, 0, 0]), colour2: Some([0, 60, 255]), ..WheelSlot::new(80, "Split") }],
            }],
            ..Default::default()
        }
    }

    #[test]
    fn gobos_shake_by_their_number() {
        let d = head();
        assert_eq!(gobo_shake(&d, 1), Some(76), "Pattern 2 → Pattern 2 dithering");
        assert_eq!(gobo_shake(&d, 2), Some(84));
        assert_eq!(gobo_shake(&d, 0), None, "the open slot doesn't shake");
    }

    #[test]
    fn the_prism_goes_in_and_turns() {
        let p = prism(&head()).unwrap();
        assert_eq!(p.on, vec![(2, 67)], "the range after the closed one is in");
        assert_eq!(p.off, vec![(2, 3)]);
        // resting in "Open" doesn't make "Closed" the prism
        let mut d = head();
        d.channels[2].default = 8;
        assert_eq!(prism(&d).unwrap().on, vec![(2, 67)]);
        assert_eq!(p.spin.len(), 1);
        assert!((128..170).contains(&p.spin[0].1), "turning slowly: {}", p.spin[0].1);
        // fast to slow charts run the other way
        let mut d = head();
        d.channels[2].ranges[2].label = "Rotation fast to slow".into();
        assert!(prism(&d).unwrap().spin[0].1 > 200);
    }

    #[test]
    fn split_slots_show_two_colours() {
        let d = head();
        assert_eq!(split_slot(&d, (255, 0, 0), (0, 60, 255)), Some((3, 80)));
        assert_eq!(split_slot(&d, (0, 60, 255), (250, 10, 0)), Some((3, 80)), "either way round");
        assert_eq!(split_slot(&d, (0, 255, 0), (0, 60, 255)), None);
        assert_eq!(wheel_colours(&d).len(), 2, "white and red; the split slot isn't one colour");
    }

    #[test]
    fn zoom_and_frost_follow_the_chart() {
        let d = FixtureDef { channels: vec![ch("Zoom", R::Zoom, &[(0, 255, "Zoom wide to narrow")]), ch("Frost", R::Frost, &[(0, 9, "Off"), (10, 255, "Frost 0-100%")])], ..Default::default() };
        let (_, narrow, wide) = zoom(&d).unwrap();
        assert!(narrow > 200 && wide < 50);
        assert!(frost(&d).unwrap().1 > 150);
        let unknown = FixtureDef { channels: vec![ch("Zoom", R::Zoom, &[])], ..Default::default() };
        assert!(zoom(&unknown).is_none(), "a chart that doesn't say: left alone");
    }
}
