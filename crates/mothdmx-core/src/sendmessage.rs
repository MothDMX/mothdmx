//! FreeStyler-style Windows message API.
//!
//! Other programs find the window titled **"FS"** with `FindWindow(NULL, "FS")` and
//! * `SendMessage(h, WM_USER, code, arg)` – run a function code (same table as TCP);
//!   buttons use arg 1, faders 0-255, momentary buttons 1 = down / 0 = up;
//! * `SendMessage(h, WM_COPYDATA, sender, &COPYDATASTRUCT{dwData = function, cbData, lpData})`:
//!   1 output values (512 or 1024 bytes), 2 override values, 3 override mask (1 = apply),
//!   4 output mask (0 = apply, 1 = discard), 5 load sequence into cue ("NNname"),
//!   6 set sequence options [slot, flags], 7 sequence go to step [slot, step].
//!
//! MothDMX answers with a hidden window titled "FS".

use crate::engine::Engine;
use std::sync::{Arc, Mutex};

/// Apply one WM_COPYDATA payload. Returns false for unknown functions or bad data.
pub fn copydata(e: &mut Engine, function: usize, data: &[u8]) -> bool {
    let n = e.output().len();
    match function {
        1 => {
            for (i, v) in data.iter().take(n).enumerate() {
                e.ext_output[i] = *v;
            }
        }
        2 => {
            for (i, v) in data.iter().take(n).enumerate() {
                e.ext_override[i] = *v;
            }
        }
        3 => {
            for (i, v) in data.iter().take(n).enumerate() {
                e.ext_override_mask[i] = *v == 1;
            }
        }
        4 => {
            for (i, v) in data.iter().take(n).enumerate() {
                e.ext_output_mask[i] = *v == 0;
            }
        }
        5 => {
            // two ASCII digits (the cue slot), then the scene name in the sender's ANSI code page
            let data = data.split(|&b| b == 0).next().unwrap_or_default();
            if data.len() < 3 {
                return false;
            }
            let Some(slot) = std::str::from_utf8(&data[..2]).ok().and_then(|d| d.parse::<usize>().ok()) else { return false };
            return e.load_sequence_named(slot, &ansi(&data[2..]));
        }
        6 => {
            if data.len() < 2 || data[0] as usize >= e.show.cue.slots.len() {
                return false;
            }
            e.show.cue.slots[data[0] as usize].options.0 = data[1];
        }
        7 => {
            if data.len() < 2 {
                return false;
            }
            e.goto_step(data[0] as usize, data[1] as usize);
        }
        _ => return false,
    }
    true
}

/// Text from another program (often Windows-1252): UTF-8 when it is valid UTF-8, otherwise byte by byte.
fn ansi(b: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(b) {
        return s.to_string();
    }
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜',
        '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
    ];
    b.iter().map(|&c| if (0x80..0xA0).contains(&c) { HIGH[(c - 0x80) as usize] } else { c as char }).collect()
}

/// WM_USER argument → TCP-style argument (buttons 1 → 255).
pub fn user_message(e: &mut Engine, code: usize, arg: isize) -> bool {
    let a = arg.clamp(0, 255) as u8;
    let kind = crate::codes::lookup(code as u16).map(|(k, _)| k);
    let a = match kind {
        Some(crate::codes::CodeKind::Fader) => a,
        _ => {
            if a != 0 {
                255
            } else {
                0
            }
        }
    };
    crate::remote::execute(e, code as u16, a)
}

#[cfg(windows)]
pub fn spawn(engine: Arc<Mutex<Engine>>) -> std::io::Result<()> {
    win::spawn(engine)
}

#[cfg(not(windows))]
pub fn spawn(_engine: Arc<Mutex<Engine>>) -> std::io::Result<()> {
    Ok(())
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    static ENGINE: OnceLock<Arc<Mutex<Engine>>> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if let Some(eng) = ENGINE.get() {
            if msg == WM_USER {
                let ok = user_message(&mut eng.lock().unwrap(), wp, lp);
                return ok as LRESULT;
            }
            if msg == WM_COPYDATA && lp != 0 {
                let cds = &*(lp as *const COPYDATASTRUCT);
                let data = if cds.lpData.is_null() || cds.cbData == 0 {
                    &[][..]
                } else {
                    std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize)
                };
                let ok = copydata(&mut eng.lock().unwrap(), cds.dwData, data);
                return ok as LRESULT;
            }
        }
        DefWindowProcW(h, msg, wp, lp)
    }

    pub fn spawn(engine: Arc<Mutex<Engine>>) -> std::io::Result<()> {
        let _ = ENGINE.set(engine);
        std::thread::Builder::new().name("sendmessage-FS".into()).spawn(|| unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let class = wide("MothDMXFS");
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: inst,
                hIcon: 0,
                hCursor: 0,
                hbrBackground: 0,
                lpszMenuName: std::ptr::null(),
                lpszClassName: class.as_ptr(),
            };
            RegisterClassW(&wc);
            let title = wide("FS");
            // A normal (never shown) top-level window: FindWindow does not see message-only windows.
            let h = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                0,
                0,
                inst,
                std::ptr::null(),
            );
            if h == 0 {
                return;
            }
            let mut m: MSG = std::mem::zeroed();
            while GetMessageW(&mut m, 0, 0, 0) > 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::FixtureDef;
    use crate::sequence::{ChannelMode, Sequence, Step};
    use crate::show::Show;

    fn rig() -> Engine {
        let mut show = Show::default();
        let d = show.add_def(FixtureDef::generic_dimmer(4));
        show.patch_fixtures(d, 1, 0, Some(1));
        let mut st = Step::default();
        st.set(1, 0, 77, ChannelMode::Snap);
        let mut st2 = Step::default();
        st2.set(1, 0, 99, ChannelMode::Snap);
        show.sequences.push(Sequence::new("intro", vec![st, st2]));
        Engine::new(show)
    }

    #[test]
    fn wm_user_codes() {
        let mut e = rig();
        assert!(user_message(&mut e, 2, 1));
        assert!(e.blackout);
        user_message(&mut e, 155, 128);
        assert_eq!(e.master, 128);
    }

    #[test]
    fn a_scene_name_with_accents_loads_and_never_crashes() {
        let mut show = Show::default();
        show.sequences.push(Sequence::new("Élan", Vec::new()));
        let mut e = Engine::new(show);
        assert!(copydata(&mut e, 5, b"01\xC9lan"), "Windows-1252 É");
        assert!(!copydata(&mut e, 5, b"1\xE9lan"), "not a slot number, and no panic");
        assert!(!copydata(&mut e, 5, b"\xE9\xE9x"));
    }

    #[test]
    fn copydata_functions() {
        let mut e = rig();
        // 4 output mask (0 = apply) then 1 values on channel 3 only
        let mut mask = vec![1u8; 512];
        mask[2] = 0;
        assert!(copydata(&mut e, 4, &mask));
        let mut vals = vec![0u8; 512];
        vals[2] = 200;
        copydata(&mut e, 1, &vals);
        e.tick(0.0);
        assert_eq!(e.output()[2], 200);
        assert_eq!(e.output()[0], 0);
        // 5 load "intro.sqs" into slot 3, 7 go to step 2
        assert!(copydata(&mut e, 5, b"03intro.sqs"));
        assert_eq!(e.show.cue.slots[3].sequence, Some(0));
        copydata(&mut e, 7, &[3, 1]);
        e.tick(0.0);
        assert_eq!(e.output()[0], 99);
        // 6 options
        copydata(&mut e, 6, &[3, 2 | 8]);
        assert_eq!(e.show.cue.slots[3].options.0, 10);
    }
}
