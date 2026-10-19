//! A small ready-to-play demo show, built from MothDMX's own example fixtures (no fixture library needed): two
//! moving heads with a colour wheel and gobos, and four RGB washes.

use mothdmx_core::fixture::{ChannelDef, ChannelRole as R, FixtureDef, GoboShape, Wheel, WheelSlot};
use mothdmx_core::sequence::{flags, ChannelMode, CueSlot, OverrideButton, PlaybackOptions, Sequence, Step};
use mothdmx_core::show::{Group, Show};

fn ch(name: &str, role: R) -> ChannelDef {
    ChannelDef { name: name.into(), role, ..Default::default() }
}

/// An 8-channel moving head: shutter, dimmer, colour wheel, gobo wheel, pan / tilt with their fine channels.
fn demo_spot() -> FixtureDef {
    let colour = |v: u8, name: &str, rgb: [u8; 3]| WheelSlot { colour: Some(rgb), ..WheelSlot::new(v, name) };
    let gobo = |v: u8, name: &str, shape: GoboShape| WheelSlot { gobo: Some(shape.pic()), ..WheelSlot::new(v, name) };
    FixtureDef {
        manufacturer: "Demo".into(),
        model: "Spot (8ch)".into(),
        comment: "An example moving head for the demo show.".into(),
        category: "Moving Head".into(),
        channels: vec![
            ch("Shutter", R::Shutter),
            ch("Dimmer", R::Intensity),
            ch("Colour", R::Color1),
            ch("Gobo", R::Gobo1),
            ch("Pan", R::Pan),
            ch("Pan fine", R::PanFine),
            ch("Tilt", R::Tilt),
            ch("Tilt fine", R::TiltFine),
        ],
        color_wheels: vec![Wheel {
            channel: 2,
            slots: vec![
                colour(0, "White", [255, 255, 255]),
                colour(20, "Red", [255, 0, 0]),
                colour(40, "Orange", [255, 140, 0]),
                colour(60, "Yellow", [255, 230, 0]),
                colour(80, "Green", [0, 220, 60]),
                colour(100, "Cyan", [0, 220, 255]),
                colour(120, "Blue", [0, 60, 255]),
                colour(140, "Magenta", [255, 0, 200]),
            ],
        }],
        gobo_wheels: vec![Wheel {
            channel: 3,
            slots: vec![
                gobo(0, "Open", GoboShape::Open),
                gobo(25, "Dots", GoboShape::Dots),
                gobo(50, "Star", GoboShape::Star),
                gobo(75, "Petals", GoboShape::Petals),
                gobo(100, "Rays", GoboShape::Rays),
                gobo(125, "Spiral", GoboShape::Spiral),
            ],
        }],
        shutter_values: Some((0, 255)),
        intensity_range: (0, 255),
        ..Default::default()
    }
}

/// A 4-channel RGB wash.
fn demo_wash() -> FixtureDef {
    FixtureDef {
        manufacturer: "Demo".into(),
        model: "Wash (RGB, 4ch)".into(),
        comment: "An example LED wash for the demo show.".into(),
        channels: vec![ch("Dimmer", R::Intensity), ch("Red", R::Red), ch("Green", R::Green), ch("Blue", R::Blue)],
        intensity_range: (0, 255),
        ..Default::default()
    }
}

/// Set `role` on fixture `id` in a step if the fixture has it.
fn put(show: &Show, st: &mut Step, id: u32, role: R, v: u8, mode: ChannelMode) {
    if let Some(f) = show.fixture(id) {
        if let Some(c) = show.def_of(f).find(role) {
            st.set(id, c, v, mode);
        }
    }
}

pub fn demo_show() -> Show {
    let mut show = Show::default();
    let head = show.add_def(demo_spot());
    let wash = show.add_def(demo_wash());
    let heads = show.patch_fixtures(head, 2, 0, Some(1));
    let start = show.next_free_address(0, show.library[wash].channel_count()).unwrap_or(81).max(81);
    let washes = show.patch_fixtures(wash, 4, 0, Some(start));
    show.groups.push(Group { name: "Heads".into(), fixtures: heads.clone() });
    show.groups.push(Group { name: "Washes".into(), fixtures: washes.clone() });

    let open = |show: &Show, id: u32| show.fixture(id).and_then(|f| show.def_of(f).shutter_values).map(|(_, o)| o).unwrap_or(255);

    // RGB colour chase across the washes
    let colors = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 160, 0)];
    let mut chase = Sequence::new("RGB chase", Vec::new());
    for k in 0..4 {
        let mut st = Step { scene_ms: 600, fade_ms: 400, ..Default::default() };
        for (i, id) in washes.iter().enumerate() {
            let (r, g, b) = colors[(i + k) % 4];
            put(&show, &mut st, *id, R::Intensity, 255, ChannelMode::Snap);
            put(&show, &mut st, *id, R::Shutter, open(&show, *id), ChannelMode::Snap);
            put(&show, &mut st, *id, R::Red, r, ChannelMode::Fade);
            put(&show, &mut st, *id, R::Green, g, ChannelMode::Fade);
            put(&show, &mut st, *id, R::Blue, b, ChannelMode::Fade);
        }
        chase.steps.push(st);
    }
    // slow dimmer breathe on the washes
    let mut breathe = Sequence::new("Breathe", Vec::new());
    for v in [255u8, 40] {
        let mut st = Step { scene_ms: 2000, fade_ms: 2000, ..Default::default() };
        for id in &washes {
            put(&show, &mut st, *id, R::Intensity, v, ChannelMode::Fade);
        }
        breathe.steps.push(st);
    }
    // moving-head sweep
    let mut sweep = Sequence::new("Head sweep", Vec::new());
    for (p, t) in [(64u8, 100u8), (192, 100), (192, 160), (64, 160)] {
        let mut st = Step { scene_ms: 1500, fade_ms: 1400, ..Default::default() };
        for id in &heads {
            put(&show, &mut st, *id, R::Pan, p, ChannelMode::Fade);
            put(&show, &mut st, *id, R::Tilt, t, ChannelMode::Fade);
            put(&show, &mut st, *id, R::Intensity, 255, ChannelMode::Snap);
            put(&show, &mut st, *id, R::Shutter, open(&show, *id), ChannelMode::Snap);
        }
        sweep.steps.push(st);
    }
    // white flash for an override button
    let mut flash = Sequence::new("White flash", Vec::new());
    let mut st = Step::default();
    for id in &washes {
        for r in [R::Intensity, R::Red, R::Green, R::Blue] {
            put(&show, &mut st, *id, r, 255, ChannelMode::Snap);
        }
        put(&show, &mut st, *id, R::Shutter, open(&show, *id), ChannelMode::Snap);
    }
    flash.steps.push(st);
    show.sequences = vec![chase, breathe, sweep, flash];
    show.cue.name = "Demo cue".into();
    for (i, s) in [0usize, 1, 2].iter().enumerate() {
        show.cue.slots[i] = CueSlot { sequence: Some(*s), options: PlaybackOptions(flags::LOOP), speed: 128 };
    }
    show.buttons[0] = OverrideButton { label: "WHITE".into(), sequence: Some(3), flash: true, exclusive: false };
    // Submasters 1 and 2 hold lists; cuelist buttons 1 and 2 hold whole cues
    show.submasters = vec![vec![0, 1], vec![2]];
    show.cuelists = vec![None; 32];
    let mut c1 = show.cue.clone();
    c1.name = "Full demo".into();
    show.cuelists[0] = Some(c1);
    let mut c2 = mothdmx_core::sequence::Cue { name: "Chase only".into(), ..Default::default() };
    c2.slots[0] = CueSlot { sequence: Some(0), options: PlaybackOptions(flags::LOOP), speed: 160 };
    show.cuelists[1] = Some(c2);
    show
}
