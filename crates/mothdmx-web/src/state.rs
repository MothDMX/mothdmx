//! JSON snapshot of the engine for the web UI and API clients.

use mothdmx_core::engine::{speed_factor, Engine};
use mothdmx_core::fixture::ChannelRole;
use mothdmx_core::output::OutputStatus;
use serde_json::{json, Value};

fn hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn pct(v: u8) -> u32 {
    (v as u32 * 100 + 127) / 255
}

pub fn snapshot(e: &Engine, out_name: &str, out: &OutputStatus, sound_device: Option<String>, sound_err: Option<String>) -> Value {
    let seq_name = |q: Option<usize>| q.and_then(|i| e.show.sequences.get(i)).map(|s| s.name.clone());
    let slots: Vec<Value> = e
        .show
        .cue
        .slots
        .iter()
        .enumerate()
        .map(|(i, sl)| {
            let p = &e.playbacks[i];
            let steps = sl.sequence.and_then(|q| e.show.sequences.get(q)).map(|q| q.steps.len()).unwrap_or(0);
            json!({
                "i": i,
                "sequence": sl.sequence,
                "name": seq_name(sl.sequence),
                "running": p.running,
                "step": if p.running { p.step + 1 } else { 0 },
                "steps": steps,
                "progress": e.step_progress(i),
                "speed": sl.speed,
                "speed_pct": (speed_factor(sl.speed) * 100.0).round(),
                "options": sl.options.0,
                "submaster": e.slot_htp.get(i).copied().unwrap_or(false),
            })
        })
        .collect();
    let buttons: Vec<Value> = e
        .show
        .buttons
        .iter()
        .enumerate()
        .filter(|(i, b)| b.sequence.is_some() || e.buttons.get(*i).map(|s| s.active).unwrap_or(false))
        .map(|(i, b)| {
            json!({
                "i": i,
                "label": if b.label.is_empty() { seq_name(b.sequence).unwrap_or_default() } else { b.label.clone() },
                "active": e.buttons.get(i).map(|s| s.active).unwrap_or(false),
                "flash": b.flash,
                "solo": b.exclusive,
                "scene": b.sequence,
                // the button's look: each light's colour in its scene's first step
                "colours": b.sequence.and_then(|q| e.show.sequences.get(q)).and_then(|s| s.steps.first()).map(|st| e.step_colours(st).into_iter().map(|(_, c)| hex((c[0], c[1], c[2]))).collect::<Vec<_>>()).unwrap_or_default(),
            })
        })
        .collect();
    let cuelists: Vec<Value> =
        e.show.cuelists.iter().enumerate().filter_map(|(i, c)| c.as_ref().map(|c| json!({"i": i, "name": c.name}))).collect();
    let submasters: Vec<Value> = (0..e.sub_pos.len().min(20))
        .map(|i| {
            let items: Vec<String> = e.show.submasters.get(i).map(|l| l.iter().map(|q| seq_name(Some(*q)).unwrap_or_default()).collect()).unwrap_or_default();
            json!({
                "i": i,
                "items": items,
                "pos": e.sub_pos[i],
                "running": e.playbacks.get(i).map(|p| p.running).unwrap_or(false) && e.slot_htp[i],
                "level": e.slot_intensity.get(i).copied().unwrap_or(255),
            })
        })
        .collect();
    let groups: Vec<Value> = e
        .show
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| json!({"i": i, "name": g.name, "fixtures": g.fixtures, "blackout": e.group_blackout.contains(&i)}))
        .collect();
    let fixtures: Vec<Value> = e
        .show
        .patch
        .iter()
        .map(|f| {
            let def = e.show.def_of(f);
            json!({
                "id": f.id,
                "label": f.label,
                "type": def.display_name(),
                "image": def.image,
                "universe": f.universe + 1,
                "address": f.address,
                "channels": def.channel_count(),
                "intensity": e.intensity_pct(f.id),
                "color": hex(e.fixture_color(f.id)),
                "selected": e.selected.contains(&f.id),
                "pan_tilt": def.find(ChannelRole::Pan).is_some(),
                "rgb": def.has_rgb(),
                "cmy": def.find(ChannelRole::Cyan).is_some(),
                "autodj_role": mothdmx_core::autodj::role_of(&e.show.autodj, def, f).unwrap_or(mothdmx_core::autodj::Role::Out),
                "options": f.options,
                "brand": def.manufacturer.trim(),
            })
        })
        .collect();
    // details of the first selected fixture (for channel sliders and wheels)
    let selection = e.selected.iter().next().and_then(|id| e.show.fixture(*id)).map(|f| {
        let def = e.show.def_of(f);
        let channels: Vec<Value> = def
            .channels
            .iter()
            .enumerate()
            .map(|(c, ch)| {
                let s = f.slot(c);
                json!({
                    "index": c,
                    "name": ch.name,
                    "role": ch.role,
                    "value": e.programmer.get(&s).copied().unwrap_or_else(|| e.as_set(s)),
                    "overridden": e.programmer.contains_key(&s),
                })
            })
            .collect();
        let wheel = |w: &mothdmx_core::fixture::Wheel| {
            json!({"channel": w.channel, "value": e.output().get(f.slot(w.channel)).copied().unwrap_or(0),
                   "slots": w.slots.iter().map(|s| {
                       let parts = s.colours();
                       // a split slot (half and half) or "Red + Blue": the swatch shows each colour
                       let rgbs: Vec<String> = if parts.len() > 1 { parts.iter().copied().map(hex).collect() } else { Vec::new() };
                       json!({"label": s.name(), "value": s.value, "rgb": mothdmx_core::fixture::mix_colours(&parts).map(hex), "rgbs": rgbs})
                   }).collect::<Vec<_>>()})
        };
        json!({
            "id": f.id,
            "type": def.display_name(),
            "count": e.selected.len(),
            "channels": channels,
            "colors": def.color_wheels.iter().map(wheel).collect::<Vec<_>>(),
            "gobos": def.gobo_wheels.iter().map(wheel).collect::<Vec<_>>(),
            "macros": def.macros.iter().enumerate().map(|(i, m)| json!({"i": i, "label": m.label})).collect::<Vec<_>>(),
        })
    });
    let so = &e.super_override;
    let lights = so.lights(&e.show);
    let count = |f: fn(&mothdmx_core::fixture::FixtureDef) -> bool| lights.iter().filter(|id| e.show.fixture(**id).is_some_and(|x| f(e.show.def_of(x)))).count();
    // the kinds of light, each taking part or left out as a whole
    let mut kinds: Vec<(usize, String, Vec<u32>)> = Vec::new();
    for f in &e.show.patch {
        match kinds.iter_mut().find(|k| k.0 == f.def) {
            Some(k) => k.2.push(f.id),
            None => kinds.push((f.def, e.show.def_of(f).display_name(), vec![f.id])),
        }
    }
    let kinds: Vec<Value> = kinds.into_iter().map(|(_, name, ids)| json!({"name": name, "inside": ids.iter().all(|id| !so.skip.contains(id)), "ids": ids})).collect();
    let super_override = json!({
        "on": e.super_on(),
        "settings": so,
        "parts": so.parts().into_iter().map(|(part, text)| json!({"part": part, "text": text})).collect::<Vec<_>>(),
        // with how many of the lights taking part can make each (0: don't offer it)
        "colours": mothdmx_core::super_override::COLOURS
            .iter()
            .map(|(n, c)| {
                let can = lights.iter().filter(|id| e.show.fixture(**id).is_some_and(|f| mothdmx_core::super_override::makes_colour(e.show.def_of(f), *c))).count();
                json!({"name": n, "rgb": c, "hex": hex((c[0], c[1], c[2])), "can": can})
            })
            .collect::<Vec<_>>(),
        "kinds": kinds,
        "total": e.show.patch.len(),
        "light_fx": mothdmx_core::super_override::LightFx::ALL.iter().map(|f| json!({"id": f, "name": f.name(), "tip": f.tip()})).collect::<Vec<_>>(),
        "colour_fx": mothdmx_core::super_override::ColourFx::ALL.iter().map(|f| json!({"id": f, "name": f.name(), "tip": f.tip(), "two": f.two_colours()})).collect::<Vec<_>>(),
        "dances": mothdmx_core::super_override::Dance::ALL.iter().map(|f| json!({"id": f, "name": f.name(), "tip": f.tip()})).collect::<Vec<_>>(),
        // gobos (the n-th of every head's wheel; `pic`: /api/gobo/<type>/<slot>), prisms, beam sizes
        "gobos": mothdmx_core::super_override::gobo_choices(&e.show, &lights)
            .into_iter()
            .map(|g| json!({"n": g.n, "name": g.name, "lights": g.lights, "pic": format!("/api/gobo/{}/{}", g.def, g.slot)}))
            .collect::<Vec<_>>(),
        "gobo_fx": mothdmx_core::super_override::GoboFx::ALL.iter().map(|f| json!({"id": f, "name": f.name(), "tip": f.tip()})).collect::<Vec<_>>(),
        "gobo_moves": mothdmx_core::super_override::GoboMove::ALL.iter().map(|f| json!({"id": f, "name": f.name(), "tip": f.tip()})).collect::<Vec<_>>(),
        "prisms": mothdmx_core::super_override::PrismFx::ALL.iter().map(|f| json!({"id": f, "name": f.name(), "tip": f.tip()})).collect::<Vec<_>>(),
        "beams": mothdmx_core::super_override::BeamFx::ALL.iter().map(|f| json!({"id": f, "name": f.name(), "tip": f.tip()})).collect::<Vec<_>>(),
        "lights": lights.len(),
        "colour_lights": count(mothdmx_core::super_override::has_colour),
        "movers": count(mothdmx_core::super_override::moves),
        "gobo_lights": count(mothdmx_core::super_override::has_gobos),
        "shake_lights": count(mothdmx_core::super_override::can_shake),
        "spin_lights": count(mothdmx_core::super_override::can_spin),
        "prism_lights": count(|d| mothdmx_core::super_override::has_prism(d, false)),
        "turning_prisms": count(|d| mothdmx_core::super_override::has_prism(d, true)),
        "beam_lights": count(mothdmx_core::super_override::sizes_beam),
        "fog_machine": e.show.patch.iter().any(|f| e.show.def_of(f).find(mothdmx_core::fixture::ChannelRole::Fog).is_some()),
    });
    json!({
        "super": super_override,
        "app": "MothDMX",
        "version": env!("CARGO_PKG_VERSION"),
        "blackout": e.blackout,
        "freeze": e.freeze,
        "favorite": e.favorite_on,
        "fog": e.fog,
        "master": e.master,
        "master_pct": pct(e.master),
        "master_speed": e.master_speed,
        "speed_pct": (speed_factor(e.master_speed) * 100.0).round(),
        "output": {"name": out_name, "frames": out.frames_sent, "error": out.last_error},
        "cue": {"name": e.show.cue.name, "slots": slots},
        "sequences": e.show.sequences.iter().map(|s| s.name.clone()).collect::<Vec<_>>(),
        "buttons": buttons,
        "button_count": e.show.buttons.len(),
        "cuelists": cuelists,
        "active_cuelist": e.active_cuelist,
        "submasters": submasters,
        "sub_grand": e.sub_grand,
        "groups": groups,
        "fixtures": fixtures,
        "selection": selection,
        "autodj": autodj(e, sound_device, sound_err),
        "universes": e.show.settings.universes,
    })
}

/// The Auto DJ: what it hears and does, the song, its settings and what each light does.
/// What the AI does for the Auto DJ: what it is doing now, why the look playing was chosen, what the plan has coming,
/// the last steps with their tokens, and the totals.
fn ai_activity(e: &Engine) -> Value {
    let a = &e.autodj;
    let act = &a.activity;
    let now = mothdmx_core::ai::now_secs();
    let next = a.section_next(e.clock()).map(|(dt, s)| {
        let look = if s.look.is_empty() { String::new() } else { format!(" → \"{}\"", s.look) };
        format!("{} in {}:{:02}{look}", s.part, dt.max(0.0) as u32 / 60, dt.max(0.0) as u32 % 60)
    });
    json!({
        "now": act.now.as_ref().map(|(w, since)| format!("{w} ({:.0} s)", (now - since).max(0.0))),
        "why": if a.playing() { a.why_note.clone() } else { String::new() },
        "next": next,
        "calls": act.calls,
        "tokens_in": act.tokens_in,
        "tokens_out": act.tokens_out,
        "cost": act.cost,
        "count": act.events.len(),
        "shape": a.map.as_ref().map(|m| m.summary()),
        "shape_parts": a.map.as_ref().filter(|m| m.useful()).map(|m| m.parts.iter().map(|p| format!("{} {}", p.part, mothdmx_core::songmap::mmss(p.at))).collect::<Vec<_>>().join(" → ")),
        "learning": a.map.is_none() && a.learning().is_some(),
        "pos_exact": a.pos_exact,
        "drop_in": a.drop_in(e.clock()),
        "events": act.events.iter().rev().take(6).map(|ev| json!({
            "kind": format!("{:?}", ev.kind).to_lowercase(),
            "text": ev.text,
            "why": ev.why,
            "ago": (now - ev.at).max(0.0).round(),
            "tokens_in": ev.tokens_in,
            "tokens_out": ev.tokens_out,
            "ms": ev.ms,
            "services": ev.services,
        })).collect::<Vec<_>>(),
        "can_listen": e.show.autodj.recognise && a.on && act.now.is_none()
            && e.show.ai.as_ref().is_some_and(|x| !x.audd_key.trim().is_empty() || (x.ready() && mothdmx_core::ai::speech_endpoint(x).is_some())),
    })
}

fn autodj(e: &Engine, device: Option<String>, error: Option<String>) -> Value {
    use mothdmx_core::autodj::{self as dj, Colours, HeadSpeed, MachineUse, Role, StrobeUse, Style, WhenQuiet, WhenTalk};
    let a = &e.autodj;
    let h = &e.hearing;
    let hexes = |v: &[[u8; 3]]| v.iter().map(|c| hex((c[0], c[1], c[2]))).collect::<Vec<_>>();
    let lights: Vec<Value> = e
        .show
        .patch
        .iter()
        .filter_map(|f| {
            let d = e.show.def_of(f);
            let auto = dj::auto_role(d, f)?;
            Some(json!({
                "id": f.id,
                "label": f.label,
                "type": d.display_name(),
                "role": dj::role_of(&e.show.autodj, d, f).unwrap_or(Role::Out),
                "auto": auto,
                "moves": mothdmx_core::super_override::moves(d),
                "set": e.show.autodj.roles.contains_key(&f.id),
            }))
        })
        .collect();
    let count = |r: Role| lights.iter().filter(|l| l["role"] == json!(r)).count();
    let names = |v: Vec<(Value, &str)>| v.into_iter().map(|(id, name)| json!({"id": id, "name": name})).collect::<Vec<_>>();
    // the settings without the song memory (it can be big); this song's loved looks are in "memory"
    let mut settings = serde_json::to_value(&e.show.autodj).unwrap_or_default();
    if let Some(o) = settings.as_object_mut() {
        o.remove("memory");
        // (the themes are in "themes")
        o.remove("theme");
        o.remove("my_themes");
    }
    let themes = {
        use mothdmx_core::autodj::themes;
        let set = &e.show.autodj;
        let cur = set.theme.as_ref();
        let mine = |t: &themes::Theme| set.my_themes.iter().any(|x| x.name == t.name);
        // the id of the theme playing: one of the user's, else the built-in one it was made from
        let on = cur.map(|t| if mine(t) { format!("mine:{}", t.name) } else { t.art.clone() });
        let soon = themes::coming_up(themes::today());
        let mut list: Vec<Value> = themes::BUILT_IN
            .iter()
            .map(|b| json!({"id": b.key, "name": b.name, "art": b.key, "note": b.note, "colours": hexes(b.colours), "mine": false, "soon": b.key == soon.key}))
            .collect();
        list.sort_by_key(|t| !t["soon"].as_bool().unwrap_or(false));
        list.extend(set.my_themes.iter().map(|t| {
            json!({"id": format!("mine:{}", t.name), "name": t.name, "art": t.art, "note": t.note, "colours": hexes(&t.usable()), "mine": true, "ai": !t.asked.is_empty(), "soon": false})
        }));
        let act = &a.activity;
        json!({
            "on": on,
            "theme": cur.map(|t| json!({
                "name": t.name, "note": t.note, "art": t.art, "colours": hexes(&t.usable()), "asked": t.asked,
                "looks": t.looks.iter().cloned().chain(t.own_looks.iter().map(|l| l.recipe.name.clone())).collect::<Vec<_>>(),
            })),
            "list": list,
            "soon": soon.text,
            // ("in 12 days", beside the theme's own name)
            "soon_short": match soon.days {
                Some(0) => "today!".to_string(),
                Some(1) => "tomorrow".to_string(),
                Some(n) => format!("in {n} days"),
                None => "now".to_string(),
            },
            "busy": act.theme_busy || act.make_theme.is_some(),
            "said": act.theme_said.as_ref().map(|(ok, text)| json!({"ok": ok, "text": text})),
        })
    };
    let remembered: Vec<Value> = a
        .song_key()
        .map(|k| {
            let l = e.show.autodj.memory.looks(&k);
            l.iter()
                .map(|l| json!({"at": l.at, "time": dj::memory::mmss(l.at), "part": l.part, "name": l.name(), "loves": l.loves, "after_drop": l.after_drop}))
                .collect()
        })
        .unwrap_or_default();
    json!({
        "on": a.on,
        "paused": a.paused,
        "playing": a.playing(),
        "mode": a.mode,
        "mode_name": a.mode.name(),
        "look": a.look.name(),
        "look_colours": a.look.colours_text(),
        "look_ai": a.look.from_ai,
        "look_remembered": a.look.remembered,
        "memory": {
            "songs": e.show.autodj.memory.songs.len(),
            "song": remembered,
        },
        // the kept moments (scenes kept from the desktop's timeline): tap one and it plays for a phrase
        "kept": e.show.sequences.iter().enumerate().filter(|(_, q)| q.kept).map(|(i, q)| json!({
            "scene": i,
            "name": q.name,
            "moving": q.steps.len() > 1,
            "lights": q.steps.first().map(|st| e.step_colours(st).into_iter().map(|(_, c)| hex((c[0], c[1], c[2]))).collect::<Vec<_>>()).unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "kept_play": a.kept_now().map(|(q, done)| json!({"scene": q, "done": done})),
        "looks_played": a.looks_played,
        "can_vote": !a.vote_keys().is_empty(),
        "vote_note": a.vote_note.as_ref().filter(|(_, at)| e.clock() - at < 5.0).map(|(m, _)| m.clone()),
        "taste": {
            "votes": e.show.autodj.taste.votes,
            "loves": e.show.autodj.taste.summary().0,
            "nots": e.show.autodj.taste.summary().1,
        },
        "describe": a.describe(),
        "bpm": a.bpm.round(),
        "energy": a.energy,
        "tempo_mul": a.tempo_mul,
        "palette": hexes(a.palette()),
        "drops": a.drops,
        "beats": e.beat_count,
        "beat": e.since_beat() < 0.15,
        "hearing": {
            "heard": h.heard,
            "heard_name": h.heard.name(),
            "level": h.level,
            "db": h.db,
            "bpm": h.bpm.round(),
            "clarity": h.clarity,
            "energy": h.energy,
            "section": h.section.name(),
            "speech": h.speech,
        },
        "listening": if e.listening.is_some() { device.or(e.listening.clone()) } else { None },
        "error": error,
        "song": a.song.as_ref().map(|s| json!({"app": s.app, "title": s.title, "artist": s.artist, "label": s.label(), "playing": s.playing, "duration": s.duration})),
        "song_seconds": a.song_seconds(e.clock()),
        "part": a.section_now(e.clock()).map(|x| x.1.to_string()),
        "typed": a.typed.as_ref().map(|s| s.label()),
        "plan": a.plan.as_ref().map(|p| json!({
            "summary": p.summary, "genre": p.genre, "mood": p.mood, "bpm": p.bpm, "energy": p.energy, "known": p.known,
            "kind": p.kind, "colours": hexes(&p.colours), "strobe": p.strobe,
            "palettes": {"calm": hexes(&p.palettes.calm), "groove": hexes(&p.palettes.groove), "peak": hexes(&p.palettes.peak)},
            "looks": p.looks.iter().map(|l| json!({"name": l.recipe.name, "for": l.cat})).collect::<Vec<_>>(),
            "sections": p.sections.iter().map(|x| json!({"at": x.at, "part": x.part, "energy": x.energy})).collect::<Vec<_>>(),
        })),
        "ai_note": a.ai_note,
        "ai": ai_activity(e),
        "ai_ready": e.show.ai.as_ref().is_some_and(|x| x.ready()),
        "settings": settings,
        "themes": themes,
        "lights": lights,
        "counts": {"ceiling": count(Role::Ceiling), "table": count(Role::Table), "wall": count(Role::Wall), "laser": count(Role::Laser), "machine": count(Role::Machine), "out": count(Role::Out)},
        "effects": dj::looks::TEMPLATES.iter().map(|t| json!({"name": t.name, "group": t.group(), "tip": t.describe()})).collect::<Vec<_>>(),
        "moments": dj::MOMENTS.iter().map(|k| json!({"name": k.name(), "tip": k.tip()})).collect::<Vec<_>>(),
        "after_drops": dj::AFTER_DROP_BARS.iter().map(|b| json!({"id": b, "name": dj::after_drop_name(*b)})).collect::<Vec<_>>(),
        "machines": MachineUse::ALL.iter().map(|x| json!({"id": x, "name": x.name(), "tip": x.tip()})).collect::<Vec<_>>(),
        "head_speeds": HeadSpeed::ALL.iter().map(|x| json!({"id": x, "name": x.name(), "tip": x.tip()})).collect::<Vec<_>>(),
        "styles": Style::ALL.iter().map(|x| json!({"id": x, "name": x.name(), "tip": x.tip()})).collect::<Vec<_>>(),
        "musics": dj::MusicType::ALL.iter().map(|x| {
            let f = x.feel();
            json!({"id": x, "name": x.name(), "tip": x.tip(), "from": f.from, "to": f.to, "usual": f.usual})
        }).collect::<Vec<_>>(),
        "strobes": names(StrobeUse::ALL.iter().map(|x| (json!(x), x.name())).collect()),
        "quiets": names(WhenQuiet::ALL.iter().map(|x| (json!(x), x.name())).collect()),
        "talks": names(WhenTalk::ALL.iter().map(|x| (json!(x), x.name())).collect()),
        "colour_modes": names(Colours::ALL.iter().map(|x| (json!(x), x.name())).collect()),
    })
}
