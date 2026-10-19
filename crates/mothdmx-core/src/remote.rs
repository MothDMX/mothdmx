//! FreeStyler-style TCP remote control (ports 3332 and 3333).
//!
//! * input is processed in **10-byte frames**; the first four bytes say what the frame is:
//!   - `FSOD`: bytes 4-5 = function code (little-endian), byte 6 = argument, bytes 7-8 reserved
//!   - `FSOC`: ASCII "FSOC" + 3-digit code + 3-digit argument
//!   - `FSBC`: ASCII "FSBC" + 3-digit request + "000" (captions / status)
//!   - `FSAS`: we treat it as "enable status push"
//! * button codes act on argument 255 (press) and ignore 0 (release); faders take 0-255.
//!
//! Function codes are the table in `codes.rs`.

use crate::codes::{lookup, CodeKind};
use crate::engine::Engine;
use crate::fixture::ChannelRole;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

pub const DEFAULT_PORT: u16 = 3332;
pub const FRAME: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// Function code + argument (FSOD binary or FSOC ASCII).
    Function { code: u16, arg: u8 },
    /// FSBC caption/status request.
    Request(u16),
    /// FSAS (undocumented flag).
    AutoSend,
}

pub fn parse_frame(f: &[u8]) -> Option<Frame> {
    if f.len() < FRAME {
        return None;
    }
    let num = |s: &[u8]| -> Option<u16> { std::str::from_utf8(s).ok()?.trim().parse().ok() };
    match &f[0..4] {
        b"FSOD" => Some(Frame::Function { code: u16::from_le_bytes([f[4], f[5]]), arg: f[6] }),
        b"FSOC" => Some(Frame::Function { code: num(&f[4..7])?, arg: num(&f[7..10])?.min(255) as u8 }),
        b"FSBC" => Some(Frame::Request(num(&f[4..7])?)),
        b"FSAS" => Some(Frame::AutoSend),
        _ => None,
    }
}

pub fn fsoc(code: u16, arg: u8) -> [u8; FRAME] {
    let s = format!("FSOC{:03}{:03}", code, arg);
    s.as_bytes().try_into().unwrap()
}

pub fn fsod(code: u16, arg: u8) -> [u8; FRAME] {
    let c = code.to_le_bytes();
    [b'F', b'S', b'O', b'D', c[0], c[1], arg, 0, 0, 0]
}

pub fn fsbc(req: u16) -> [u8; FRAME] {
    format!("FSBC{:03}000", req).as_bytes().try_into().unwrap()
}

/// Execute one function code against the engine. Returns false for unknown/unsupported codes.
pub fn execute(e: &mut Engine, code: u16, arg: u8) -> bool {
    let kind = lookup(code).map(|(k, _)| k);
    let pressed = arg != 0;
    // Buttons fire on press only.
    if kind == Some(CodeKind::Button) && !pressed {
        return true;
    }
    use ChannelRole as R;
    let fader_role = |c: u16| -> Option<ChannelRole> {
        Some(match c {
            124 => R::Gobo1,
            125 => R::Gobo2,
            126 => R::GoboRot1,
            127 => R::GoboRot2,
            128 => R::Color1,
            129 => R::Color2,
            130 => R::Cyan,
            131 => R::Magenta,
            132 => R::Yellow,
            133 => R::Pan,
            135 => R::Tilt,
            137 => R::Shutter,
            138 => R::Intensity,
            139 => R::Prism,
            140 => R::PrismRot,
            141 => R::Focus,
            142 => R::Zoom,
            143 => R::Iris,
            144 => R::Frost,
            582 => R::Amber,
            583 => R::White,
            584 => R::White2,
            _ => return None,
        })
    };
    if let Some(role) = fader_role(code) {
        e.set_role_selected(role, arg);
        return true;
    }
    match code {
        0 => e.toggle_all(),
        1 => e.set_favorite(!e.favorite_on),
        2 => e.blackout = !e.blackout,
        9 => e.tap(),
        16 => e.step_wheel_selected(true, 0, 1),
        17 => e.step_wheel_selected(false, 0, 1),
        18 => e.step_wheel_selected(true, 1, 1),
        19 => e.step_wheel_selected(false, 1, 1),
        177 => e.step_wheel_selected(true, 0, -1),
        178 => e.step_wheel_selected(false, 0, -1),
        179 => e.step_wheel_selected(true, 1, -1),
        180 => e.step_wheel_selected(false, 1, -1),
        20 => e.nudge_role_selected(R::Pan, 4),
        21 => e.nudge_role_selected(R::Pan, -4),
        22 => e.nudge_role_selected(R::Tilt, 4),
        23 => e.nudge_role_selected(R::Tilt, -4),
        585 => e.nudge_role_selected(R::PanFine, 8),
        586 => e.nudge_role_selected(R::PanFine, -8),
        587 => e.nudge_role_selected(R::TiltFine, 8),
        588 => e.nudge_role_selected(R::TiltFine, -8),
        566 => {
            e.set_role_selected(R::Pan, 128);
            e.set_role_selected(R::Tilt, 128);
        }
        24 => e.release_all(),
        34..=43 => e.select_group((code - 34) as usize),
        550..=563 => e.select_group((code - 550 + 10) as usize),
        46..=65 => e.toggle_slot((code - 46) as usize),
        505..=524 => e.start_slot((code - 505) as usize),
        525..=544 => e.stop_slot((code - 525) as usize),
        66..=97 => {
            let i = (code - 66) as usize;
            if pressed {
                e.button_down(i)
            } else {
                e.button_up(i)
            }
        }
        98..=121 => {
            let g = (code - 98) as usize;
            if !e.group_blackout.remove(&g) {
                e.group_blackout.insert(g);
            }
        }
        123 => e.freeze = !e.freeze,
        151 => e.set_master(255),
        152 => e.set_master(0),
        153 => e.fade_master(255, 3.0),
        154 => e.fade_master(0, 3.0),
        155 => e.set_master(arg),
        156..=175 => {
            let i = (code - 156) as usize;
            if let Some(s) = e.show.cue.slots.get_mut(i) {
                s.speed = arg;
            }
        }
        176 => e.fog = pressed,
        206 => e.master_speed = arg,
        207 => e.manual_trigger(),
        265 => e.disable_all_buttons(),
        288 => e.select_step(1),
        289 => e.select_step(-1),
        290 => e.select_parity(true),
        291 => e.select_parity(false),
        294 => e.locate_selected(),
        545 => {
            let ids: Vec<u32> = e.selected.iter().copied().collect();
            for id in ids {
                open_shutter(e, id, true);
            }
        }
        546 => {
            let ids: Vec<u32> = e.selected.iter().copied().collect();
            for id in ids {
                open_shutter(e, id, false);
            }
        }
        // ---- submasters (5 per page)
        182..=186 => {
            let i = e.sub_page * 5 + (code - 182) as usize;
            e.sub_toggle(i)
        }
        187..=196 => {
            let k = ((code - 187) / 2) as usize;
            let i = e.sub_page * 5 + k;
            if (code - 187) % 2 == 0 {
                e.sub_go(i)
            } else {
                e.sub_back(i)
            }
        }
        197..=200 => e.sub_page = (code - 197) as usize,
        302 => e.sub_page = e.sub_page.saturating_sub(1),
        303 => e.sub_page = (e.sub_page + 1).min(3),
        201..=205 => {
            let i = e.sub_page * 5 + (code - 201) as usize;
            e.sub_level(i, arg)
        }
        385..=404 => e.sub_run((code - 385) as usize),
        405..=424 => e.sub_stop((code - 405) as usize),
        425..=444 => e.sub_go((code - 425) as usize),
        445..=464 => e.sub_back((code - 445) as usize),
        465..=484 => e.sub_level((code - 465) as usize, arg),
        595..=614 => e.sub_select((code - 595) as usize, arg),
        615..=634 => e.sub_toggle((code - 615) as usize),
        // ---- cuelist buttons (16 per tab)
        266..=271 => e.cuelist_page = (code - 266) as usize,
        300 => e.cuelist_page = e.cuelist_page.saturating_sub(1),
        301 => e.cuelist_page = (e.cuelist_page + 1).min(5),
        272..=287 => {
            let idx = e.cuelist_page * 16 + (code - 272) as usize;
            e.toggle_cuelist(idx)
        }
        671..=686 => e.toggle_cuelist(16 + (code - 671) as usize),
        // ---- sound to light: the Auto DJ (the old DMX400 chaser codes 306-318 and 564 are gone with it)
        232 => e.manual_beat(),
        664 => e.autodj.paused = !e.autodj.paused,
        295 => e.autodj_toggle_selected(),
        666 => e.master_speed = e.master_speed.saturating_add(3),
        667 => e.master_speed = 128,
        668 => e.master_speed = e.master_speed.saturating_sub(3),
        _ => return false,
    }
    true
}

fn open_shutter(e: &mut Engine, id: u32, open: bool) {
    let Some(f) = e.show.fixture(id) else { return };
    let def = e.show.def_of(f);
    if let (Some(c), Some(_)) = (def.find(ChannelRole::Shutter), def.shutter_values) {
        let (closed, op) = def.shutter();
        e.set_channel(id, c, if open { op } else { closed });
    }
}

/// Answer an FSBC request (comma separated, CRLF terminated).
pub fn captions(e: &Engine, req: u16) -> String {
    let b = |v: bool| if v { "1" } else { "0" };
    let list: Vec<String> = match req {
        1 => e
            .show
            .cue
            .slots
            .iter()
            .map(|s| s.sequence.and_then(|i| e.show.sequences.get(i)).map(|q| q.name.clone()).unwrap_or_default())
            .collect(),
        2 => e.show.buttons.iter().map(|b| b.label.clone()).collect(),
        5 => e.playbacks.iter().map(|p| b(p.running).to_string()).collect(),
        6 => e.show.buttons.iter().map(|x| if x.flash { "flash" } else { "latch" }.to_string()).collect(),
        7 => e.buttons.iter().map(|x| b(x.active).to_string()).collect(),
        8 => e.show.groups.iter().map(|g| g.name.clone()).collect(),
        9 => (0..e.show.groups.len()).map(|g| b(e.group_blackout.contains(&g)).to_string()).collect(),
        10 => vec![format!("MothDMX {}", env!("CARGO_PKG_VERSION"))],
        3 => (0..16)
            .map(|k| e.show.cuelists.get(e.cuelist_page * 16 + k).cloned().flatten().map(|c| c.name).unwrap_or_default())
            .collect(),
        4 => e.show.cuelists.iter().map(|c| c.as_ref().map(|c| c.name.clone()).unwrap_or_default()).collect(),
        11 => (0..20).map(|i| format!("Submaster {}", i + 1)).collect(),
        12 => (0..20.min(e.playbacks.len())).map(|i| b(e.playbacks[i].running && e.slot_htp[i]).to_string()).collect(),
        13 => e.slot_intensity.iter().take(20).map(|v| v.to_string()).collect(),
        15 => e
            .sub_pos
            .iter()
            .take(20)
            .enumerate()
            .map(|(i, p)| {
                e.show.submasters.get(i).and_then(|l| l.get(*p)).and_then(|q| e.show.sequences.get(*q)).map(|q| q.name.clone()).unwrap_or_default()
            })
            .collect(),
        16 => (0..e.show.cuelists.len()).map(|i| b(e.active_cuelist == Some(i)).to_string()).collect(),
        14 => vec![b(e.blackout).into(), b(e.freeze).into(), b(e.favorite_on).into()],
        17 => e.show.patch.iter().map(|f| f.label.clone()).collect(),
        18 => e.show.patch.iter().map(|f| format!("{}", f.universe * 512 + f.address as usize)).collect(),
        19 => e.show.cue.slots.iter().map(|s| s.speed.to_string()).collect(),
        20 => vec![e.master_speed.to_string()],
        21 => vec![e.master.to_string()],
        23 => e.show.patch.iter().map(|f| b(e.selected.contains(&f.id)).to_string()).collect(),
        _ => vec![],
    };
    format!("{}\r\n", list.join(","))
}

/// Feed raw TCP bytes; returns reply text for any FSBC requests.
pub fn process(e: &mut Engine, pending: &mut Vec<u8>, data: &[u8]) -> Vec<String> {
    pending.extend_from_slice(data);
    let mut replies = Vec::new();
    while pending.len() >= FRAME {
        let frame: Vec<u8> = pending.drain(..FRAME).collect();
        match parse_frame(&frame) {
            Some(Frame::Function { code, arg }) => {
                execute(e, code, arg);
            }
            Some(Frame::Request(r)) => replies.push(captions(e, r)),
            Some(Frame::AutoSend) | None => {}
        }
    }
    replies
}

fn serve_client(mut s: TcpStream, engine: Arc<Mutex<Engine>>) {
    let mut buf = [0u8; 1024];
    let mut pending = Vec::new();
    loop {
        let n = match s.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        let replies = {
            let mut e = engine.lock().unwrap();
            process(&mut e, &mut pending, &buf[..n])
        };
        for r in replies {
            if s.write_all(r.as_bytes()).is_err() {
                return;
            }
        }
    }
}

/// Start the TCP listener on a background thread.
pub fn spawn_server(port: u16, engine: Arc<Mutex<Engine>>) -> std::io::Result<std::thread::JoinHandle<()>> {
    let l = TcpListener::bind(("0.0.0.0", port))?;
    Ok(std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            let e = engine.clone();
            std::thread::spawn(move || serve_client(c, e));
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::FixtureDef;
    use crate::show::Show;

    #[test]
    fn frames() {
        assert_eq!(parse_frame(b"FSOC002255"), Some(Frame::Function { code: 2, arg: 255 }));
        assert_eq!(parse_frame(b"FSOC124025"), Some(Frame::Function { code: 124, arg: 25 }));
        assert_eq!(parse_frame(&fsod(569, 255)), Some(Frame::Function { code: 569, arg: 255 }));
        assert_eq!(parse_frame(b"FSBC001000"), Some(Frame::Request(1)));
        assert_eq!(&fsoc(155, 7), b"FSOC155007");
    }

    /// Code 1 "Toggle favorite" shows the favorite look, like the toolbar button.
    #[test]
    fn toggle_favorite_shows_the_favorite_look() {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_dimmer(4));
        show.patch_fixtures(d, 1, 0, Some(1));
        show.favorite = Some(vec![180, 0, 0, 0]);
        let mut e = Engine::new(show);
        assert!(execute(&mut e, 1, 255));
        e.tick(0.0);
        assert_eq!((e.favorite_on, e.output()[0]), (true, 180));
    }

    #[test]
    fn blackout_and_master_over_tcp_frames() {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_dimmer(4));
        show.patch_fixtures(d, 1, 0, Some(1));
        let mut e = Engine::new(show);
        e.set_channel(1, 0, 200);
        let mut p = Vec::new();
        // split across reads like a TCP stream would
        process(&mut e, &mut p, b"FSOC002");
        assert!(!e.blackout);
        process(&mut e, &mut p, b"255FSOC002000");
        assert!(e.blackout, "button acts on 255, ignores 0");
        e.tick(0.0);
        assert_eq!(e.output()[0], 0);
        process(&mut e, &mut p, &fsod(2, 255));
        process(&mut e, &mut p, b"FSOC155128");
        e.tick(0.0);
        assert_eq!(e.output()[0], 100);
        let r = process(&mut e, &mut p, b"FSBC021000");
        assert_eq!(r, vec!["128\r\n".to_string()]);
    }
}
