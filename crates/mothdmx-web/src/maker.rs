//! Making a fixture on the web remote (a light the library doesn't have): its name, its channels in order with what
//! each one does, the DMX test (each channel straight out to the light on the address it is set to, over everything)
//! and saving it with the user's own fixtures (My_Custom_Fixtures, first in the library). A channel's chart rows (value
//! ranges) become the colour / gobo wheels' slots, and programs / wheel effects become macros, as in the Fixture
//! Creator; gobo pictures, swatches and the AI helper stay in the desktop's Fixture Creator.

use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{self as fx, ChannelDef, ChannelRange, ChannelRole, FixtureDef, FixtureMacro, ModeChannel, Wheel, WheelSlot};
use serde_json::{json, Value};

/// What the remote offers for each channel: every role with its words.
pub fn roles() -> Value {
    json!(ChannelRole::ALL.iter().map(|r| json!({"id": r, "name": r.label()})).collect::<Vec<_>>())
}

/// A library fixture's channels, to start from it (GET /api/library/{i}).
pub fn fixture(d: &FixtureDef) -> Value {
    json!({"brand": d.manufacturer, "model": d.model, "channels": d.channels.iter().map(|c| json!({"name": c.name, "role": c.role, "default": c.default,
        "ranges": c.ranges.iter().map(|r| json!({"from": r.from, "to": r.to, "label": r.label})).collect::<Vec<_>>()})).collect::<Vec<_>>()})
}

/// The fixture the remote sent: {brand, model, channels: [{name, role, default?}]}.
pub fn def_from(b: &Value) -> Result<FixtureDef, String> {
    let text = |k: &str, max: usize| b.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().chars().take(max).collect::<String>();
    let model = text("model", 60);
    if model.is_empty() {
        return Err("Give the light a name (its model)".into());
    }
    let list = b.get("channels").and_then(|v| v.as_array()).ok_or("missing 'channels'")?;
    if list.is_empty() || list.len() > 64 {
        return Err("A light has 1 to 64 channels".into());
    }
    let mut channels = Vec::new();
    for (k, c) in list.iter().enumerate() {
        let role: ChannelRole = serde_json::from_value(c.get("role").cloned().unwrap_or(json!("Generic"))).map_err(|_| format!("channel {}: unknown role", k + 1))?;
        let name: String = c.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().chars().take(40).collect();
        let name = if name.is_empty() { role.label().to_string() } else { name };
        let default = c.get("default").and_then(|v| v.as_u64()).unwrap_or(0).min(255) as u8;
        // the chart's rows for this channel ("0-9 No function", "10-19 Red"...), in order, not overlapping
        let mut ranges: Vec<ChannelRange> = c
            .get("ranges")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|r| {
                        let from = r.get("from")?.as_u64()?.min(255) as u8;
                        let to = r.get("to")?.as_u64()?.min(255) as u8;
                        let label: String = r.get("label").and_then(|v| v.as_str()).unwrap_or("").trim().chars().take(40).collect();
                        (!label.is_empty()).then(|| ChannelRange::new(from.min(to), from.max(to), &label))
                    })
                    .take(64)
                    .collect()
            })
            .unwrap_or_default();
        ranges.sort_by_key(|r| r.from);
        channels.push(ChannelDef { name, role, default, ranges, ..Default::default() });
    }
    // colour and gobo channels' rows become the wheels' slots, effects (shake, turning) and programs become macros
    let wheel = |roles: &[ChannelRole], gobo: bool| -> Vec<Wheel> {
        channels
            .iter()
            .enumerate()
            .filter(|(_, c)| roles.contains(&c.role) && !c.ranges.is_empty())
            .map(|(k, c)| Wheel {
                channel: k,
                slots: c.ranges.iter().filter(|r| !fx::is_wheel_effect(&r.label)).map(|r| WheelSlot::new(r.value(), &slot_label(&r.label, gobo))).collect(),
            })
            .filter(|w| !w.slots.is_empty())
            .collect()
    };
    let color_wheels = wheel(&[ChannelRole::Color1, ChannelRole::Color2], false);
    let gobo_wheels = wheel(&[ChannelRole::Gobo1, ChannelRole::Gobo2, ChannelRole::Gobo3], true);
    let n = channels.len();
    let macros: Vec<FixtureMacro> = channels
        .iter()
        .enumerate()
        .flat_map(|(k, c)| {
            let wheel = matches!(c.role, ChannelRole::Color1 | ChannelRole::Color2 | ChannelRole::Gobo1 | ChannelRole::Gobo2 | ChannelRole::Gobo3);
            let keep = c.role == ChannelRole::Program || c.role == ChannelRole::Generic || c.role == ChannelRole::Prism;
            c.ranges.iter().filter(move |r| keep || (wheel && fx::is_wheel_effect(&r.label))).map(move |r| {
                let mut values = vec![None; n];
                values[k] = Some(r.value());
                FixtureMacro { label: r.label.clone(), values }
            })
        })
        .collect();
    let mode_channel = ModeChannel::detect(&channels);
    Ok(FixtureDef { manufacturer: text("brand", 40), model, channels, color_wheels, gobo_wheels, macros, intensity_range: (0, 255), mode_channel, mode_checked: true, ..Default::default() })
}

/// A slot's name from a chart row: the open position ("No function", "None") is called what the light shows.
fn slot_label(label: &str, gobo: bool) -> String {
    match (fx::is_open_slot(label, gobo), gobo) {
        (true, false) => "Open / White".into(),
        (true, true) => "Open".into(),
        _ => label.trim().to_string(),
    }
}

pub fn apply(e: &mut Engine, seg: &[&str], b: &Value) -> Option<Result<Value, String>> {
    Some(match seg {
        // the test: each channel's value straight out at the address (universe 1-based), over everything else
        ["maker", "test"] => (|| {
            let uni = b.get("universe").and_then(|v| v.as_u64()).unwrap_or(1).max(1) as usize - 1;
            let addr = b.get("address").and_then(|v| v.as_u64()).filter(|a| (1..=512).contains(a)).ok_or("the DMX address must be 1-512")? as usize;
            let vals = b.get("values").and_then(|v| v.as_array()).ok_or("missing 'values'")?;
            if addr - 1 + vals.len() > 512 {
                return Err("Those channels don't fit after that address".into());
            }
            e.test_values.clear();
            for (k, v) in vals.iter().enumerate() {
                e.test_values.insert(uni * 512 + addr - 1 + k, v.as_u64().unwrap_or(0).min(255) as u8);
            }
            Ok(json!({"ok": true}))
        })(),
        ["maker", "test", "stop"] => {
            e.test_values.clear();
            Ok(json!({"ok": true}))
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::show::Show;

    #[test]
    fn a_fixture_made_on_the_phone() {
        let d = def_from(&json!({"brand": "Cheap", "model": "Party PAR", "channels": [{"role": "Intensity"}, {"role": "Red", "name": "R"}, {"role": "Green"}, {"role": "Blue"}, {"role": "Program", "default": 0}]})).unwrap();
        assert_eq!(d.channel_count(), 5);
        assert_eq!(d.channels[0].name, "Dimmer (intensity)");
        assert_eq!(d.channels[1].name, "R");
        assert!(d.has_rgb());
        assert!(def_from(&json!({"model": "", "channels": [{}]})).is_err());
        // a wheel and a program channel with their chart rows
        let d = def_from(&json!({"model": "Head", "channels": [{"role": "Color1", "ranges": [{"from": 0, "to": 9, "label": "No function"}, {"from": 10, "to": 19, "label": "Red"}, {"from": 128, "to": 255, "label": "Rainbow rotation"}]},
            {"role": "Program", "ranges": [{"from": 200, "to": 255, "label": "Sound active"}]}]})).unwrap();
        assert_eq!(d.color_wheels[0].slots.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), vec!["Open / White", "Red"]);
        assert_eq!(d.macros.iter().map(|m| m.label.as_str()).collect::<Vec<_>>(), vec!["Rainbow rotation", "Sound active"]);
        assert_eq!(fixture(&d)["channels"][0]["ranges"][1]["label"], "Red");
        assert!(def_from(&json!({"model": "X", "channels": [{"role": "Wobble"}]})).is_err());
        let mut e = Engine::new(Show::default());
        apply(&mut e, &["maker", "test"], &json!({"address": 10, "values": [255, 0, 128]})).unwrap().unwrap();
        e.tick(0.01);
        assert_eq!(&e.output()[9..12], &[255, 0, 128]);
        assert!(apply(&mut e, &["maker", "test"], &json!({"address": 511, "values": [1, 2, 3]})).unwrap().is_err());
        apply(&mut e, &["maker", "test", "stop"], &json!({})).unwrap().unwrap();
        assert!(e.test_values.is_empty());
    }
}
