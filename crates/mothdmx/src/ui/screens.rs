//! Which screen (monitor) MothDMX opens on: Setup → Screen. The choice is kept for this computer
//! (`AppConfig::screen`, not the location); a screen that isn't plugged in falls back to the main one.
//! `MOTHDMX_SCREENS` gives a made-up list where the OS gives none (Linux tests / screenshots):
//! `*Main@0,0,2560,1440,1;Touch@2560,400,1920,1080,1.5,touch` (`*` = the main screen, `touch` = a touchscreen).

use super::modern::{self, ACCENT};
use super::theme::*;
use crate::config::{AppConfig, ScreenChoice};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Windows' name for the output (`\\.\DISPLAY2`); can change when screens are plugged in again.
    pub device: String,
    /// The monitor's own name ("DELL P2419H"), empty when it gives none.
    pub name: String,
    /// The monitor's device path: the same monitor on the same socket keeps it.
    pub path: String,
    /// Where it is on the desktop and its size, in pixels.
    pub rect: Rect,
    /// The same without the taskbar.
    pub work: Rect,
    /// Windows' scaling (1.5 = 150 %).
    pub scale: f32,
    pub main: bool,
    /// Has a touch panel (Windows' pointer devices): touch mode comes on by itself there.
    pub touch: bool,
}

impl Screen {
    pub fn title(&self) -> String {
        if self.name.trim().is_empty() {
            if self.device.contains("DISPLAY") { "Screen".into() } else { self.device.clone() }
        } else {
            self.name.trim().to_string()
        }
    }

    pub fn choice(&self) -> ScreenChoice {
        ScreenChoice { name: self.name.clone(), device: self.device.clone(), path: self.path.clone() }
    }
}

/// The screens, left to right (then top to bottom).
pub fn list() -> Vec<Screen> {
    let mut v = match std::env::var("MOTHDMX_SCREENS") {
        Ok(s) => parse_fake(&s),
        Err(_) => os_list(),
    };
    v.sort_by(|a, b| (a.rect.left(), a.rect.top()).partial_cmp(&(b.rect.left(), b.rect.top())).unwrap_or(std::cmp::Ordering::Equal));
    v
}

fn parse_fake(s: &str) -> Vec<Screen> {
    s.split(';')
        .enumerate()
        .filter_map(|(i, e)| {
            let (name, nums) = e.trim().split_once('@')?;
            let n: Vec<f32> = nums.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            let [x, y, w, h] = [*n.first()?, *n.get(1)?, *n.get(2)?, *n.get(3)?];
            let rect = Rect::from_min_size(pos2(x, y), vec2(w, h));
            let main = name.starts_with('*');
            let name = name.trim_start_matches('*').to_string();
            let touch = nums.split(',').any(|x| x.trim() == "touch");
            Some(Screen { device: format!("FAKE{}", i + 1), path: String::new(), name, rect, work: rect, scale: n.get(4).copied().unwrap_or(1.0), main, touch })
        })
        .collect()
}

#[cfg(not(windows))]
fn os_list() -> Vec<Screen> {
    Vec::new()
}

#[cfg(windows)]
fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}

#[cfg(windows)]
fn os_list() -> Vec<Screen> {
    use windows_sys::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        (*(data as *mut Vec<HMONITOR>)).push(m);
        1
    }
    let rect = |r: RECT| Rect::from_min_max(pos2(r.left as f32, r.top as f32), pos2(r.right as f32, r.bottom as f32));
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only pushes into `handles`, which outlives the call
    unsafe { EnumDisplayMonitors(0, std::ptr::null(), Some(each), &mut handles as *mut Vec<HMONITOR> as LPARAM) };
    let names = friendly_names();
    let touch = touch_monitors();
    handles
        .into_iter()
        .filter_map(|m| {
            // SAFETY: plain Win32 queries into zeroed structs whose size is set
            unsafe {
                let mut mi: MONITORINFOEXW = std::mem::zeroed();
                mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
                if GetMonitorInfoW(m, &mut mi.monitorInfo) == 0 {
                    return None;
                }
                let (mut dx, mut dy) = (96u32, 96u32);
                if GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) != 0 {
                    dx = 96;
                }
                let device = wide(&mi.szDevice);
                let (name, path) = names.iter().find(|n| n.0 == device).map(|n| (n.1.clone(), n.2.clone())).unwrap_or_default();
                Some(Screen {
                    device,
                    name,
                    path,
                    rect: rect(mi.monitorInfo.rcMonitor),
                    work: rect(mi.monitorInfo.rcWork),
                    scale: dx.max(48) as f32 / 96.0,
                    main: mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                    touch: touch.contains(&m),
                })
            }
        })
        .collect()
}

/// The monitors that have a touch panel.
#[cfg(windows)]
fn touch_monitors() -> Vec<windows_sys::Win32::Graphics::Gdi::HMONITOR> {
    use windows_sys::Win32::UI::Controls::{POINTER_DEVICE_INFO, POINTER_DEVICE_TYPE_TOUCH};
    use windows_sys::Win32::UI::Input::Pointer::GetPointerDevices;
    // SAFETY: asks for the count first, then fills a buffer of that many
    unsafe {
        let mut n = 0u32;
        if GetPointerDevices(&mut n, std::ptr::null_mut()) == 0 || n == 0 {
            return Vec::new();
        }
        let mut devs = vec![std::mem::zeroed::<POINTER_DEVICE_INFO>(); n as usize];
        if GetPointerDevices(&mut n, devs.as_mut_ptr()) == 0 {
            return Vec::new();
        }
        devs.truncate(n as usize);
        devs.iter().filter(|d| d.pointerDeviceType == POINTER_DEVICE_TYPE_TOUCH).map(|d| d.monitor).collect()
    }
}

/// (`\\.\DISPLAYn`, the monitor's own name, its device path) for each screen in use.
#[cfg(windows)]
fn friendly_names() -> Vec<(String, String, String)> {
    use windows_sys::Win32::Devices::Display::*;
    // SAFETY: buffers sized by GetDisplayConfigBufferSizes; each request packet has its header's size set
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != 0 {
            return Vec::new();
        }
        let mut paths = vec![std::mem::zeroed::<DISPLAYCONFIG_PATH_INFO>(); np as usize];
        let mut modes = vec![std::mem::zeroed::<DISPLAYCONFIG_MODE_INFO>(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), std::ptr::null_mut()) != 0 {
            return Vec::new();
        }
        paths.truncate(np as usize);
        paths
            .iter()
            .filter_map(|p| {
                let mut src: DISPLAYCONFIG_SOURCE_DEVICE_NAME = std::mem::zeroed();
                src.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
                src.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
                src.header.adapterId = p.sourceInfo.adapterId;
                src.header.id = p.sourceInfo.id;
                if DisplayConfigGetDeviceInfo(&mut src.header) != 0 {
                    return None;
                }
                let mut tgt: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
                tgt.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
                tgt.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
                tgt.header.adapterId = p.targetInfo.adapterId;
                tgt.header.id = p.targetInfo.id;
                let ok = DisplayConfigGetDeviceInfo(&mut tgt.header) == 0;
                let get = |s: &[u16]| if ok { wide(s) } else { String::new() };
                Some((wide(&src.viewGdiDeviceName), get(&tgt.monitorFriendlyDeviceName), get(&tgt.monitorDevicePath)))
            })
            .collect()
    }
}

/// `mothdmx --screens`: print the screens as MothDMX sees them (checks what Windows reports, no window opens).
pub fn print_list() {
    #[cfg(windows)]
    // SAFETY: sets this process's DPI awareness (as winit does) so the sizes are real pixels
    unsafe {
        use windows_sys::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let all = list();
    if all.is_empty() {
        println!("No screens listed on this computer (MothDMX opens on the main screen).");
    }
    let chosen = AppConfig::load().screen;
    let pick = chosen.as_ref().and_then(|c| find(&all, c));
    for (i, s) in all.iter().enumerate() {
        println!(
            "{}. {} ({}) {}x{} at {},{}  work area {}x{} at {},{}  scale {:.0} %{}{}{}\n   {}",
            i + 1,
            s.title(),
            s.device,
            s.rect.width(),
            s.rect.height(),
            s.rect.left(),
            s.rect.top(),
            s.work.width(),
            s.work.height(),
            s.work.left(),
            s.work.top(),
            s.scale * 100.0,
            if s.main { "  MAIN" } else { "" },
            if s.touch { "  TOUCH" } else { "" },
            if pick == Some(i) || (pick.is_none() && s.main) { "  <- MothDMX opens here" } else { "" },
            s.path,
        );
    }
}

/// The screen a saved choice means: the same monitor (device path), else the same name and output, else the only
/// one with that name, else the same output.
pub fn find(list: &[Screen], c: &ScreenChoice) -> Option<usize> {
    let by = |f: &dyn Fn(&Screen) -> bool| {
        let hits: Vec<usize> = (0..list.len()).filter(|&i| f(&list[i])).collect();
        (hits.len() == 1).then(|| hits[0])
    };
    let named = !c.name.is_empty();
    (!c.path.is_empty())
        .then(|| by(&|s| s.path == c.path))
        .flatten()
        .or_else(|| by(&|s| s.name == c.name && s.device == c.device))
        .or_else(|| if named { by(&|s| s.name == c.name) } else { None })
        .or_else(|| by(&|s| s.device == c.device))
}

/// The screen picked in Setup, when it isn't the main one and is plugged in.
pub fn chosen(list: &[Screen]) -> Option<&Screen> {
    let c = AppConfig::load().screen?;
    find(list, &c).map(|i| &list[i]).filter(|s| !s.main)
}

/// The window before it's maximised, centred on `s`'s work area: its size and position in egui points at `ppp`
/// pixels per point. Small enough that Windows maximises it on `s` even when it grows on a screen with more scaling.
pub fn window_on(s: &Screen, ppp: f32) -> (Vec2, Pos2) {
    let size = super::START_SIZE.min(s.work.size() * 0.6 / ppp);
    let at = s.work.min + ((s.work.size() - size * ppp) / 2.0).max(Vec2::ZERO);
    (size, (at.to_vec2() / ppp).to_pos2())
}

/// Where to open at start: on the chosen screen (None = the main one). egui-winit turns the start position into
/// pixels with the main screen's scaling.
pub fn start_place() -> Option<(Vec2, Pos2)> {
    let all = list();
    let main_scale = all.iter().find(|s| s.main).map_or(1.0, |s| s.scale);
    chosen(&all).map(|s| window_on(s, main_scale))
}

/// The screen the window is on now (its middle).
fn current(ctx: &egui::Context, list: &[Screen]) -> Option<usize> {
    let r = ctx.input(|i| i.viewport().outer_rect)?;
    let mid = r.center().to_vec2() * ctx.pixels_per_point();
    list.iter().position(|s| s.rect.contains(mid.to_pos2()))
}

/// Setup → Screen, and moving the window onto a screen (restore, move, maximise: a maximised window doesn't move).
#[derive(Default)]
pub struct ScreenUi {
    list: Vec<Screen>,
    listed: bool,
    /// Moving: the screen, the next step, when to do it.
    job: Option<(Screen, u8, Instant)>,
    /// Started at; a moment later the window is checked once to be on the chosen screen (start-up placement uses the
    /// main screen's scaling and no zoom, so it can miss).
    since: Option<Instant>,
    checked: bool,
    note: String,
    /// The screen the window was on (its output) last time it was looked at, and when the list was read.
    seen: Option<String>,
    read_at: Option<Instant>,
}

impl ScreenUi {
    pub fn move_to(&mut self, s: Screen) {
        self.job = Some((s, 0, Instant::now()));
    }

    /// Every frame. Returns whether touch mode should go on or off (the window came onto a touchscreen, or left one,
    /// and Setup leaves it to MothDMX).
    pub fn tick(&mut self, ctx: &egui::Context) -> Option<bool> {
        let touch = self.follow(ctx);
        self.move_step(ctx);
        touch
    }

    /// The screen the window is on, read a moment after start and then every frame (the list every 10 s).
    fn follow(&mut self, ctx: &egui::Context) -> Option<bool> {
        let since = *self.since.get_or_insert_with(Instant::now);
        if !self.checked || self.job.is_some() {
            return None;
        }
        if self.read_at.is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
            self.refresh();
        }
        let now = current(ctx, &self.list).map(|i| &self.list[i])?;
        if self.seen.as_ref() == Some(&now.device) || since.elapsed() < Duration::from_millis(1200) {
            return None;
        }
        let was = self.seen.as_ref().and_then(|d| self.list.iter().find(|s| &s.device == d)).is_some_and(|s| s.touch);
        self.seen = Some(now.device.clone());
        if AppConfig::load().touch.is_some() {
            return None;
        }
        match (now.touch, was) {
            (true, _) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    }

    fn move_step(&mut self, ctx: &egui::Context) {
        let since = *self.since.get_or_insert_with(Instant::now);
        // (MOTHDMX_SIZE: a window of that size for screenshots, where it opened)
        if !self.checked && since.elapsed() > Duration::from_millis(800) {
            self.checked = true;
            if std::env::var_os("MOTHDMX_SIZE").is_some() {
                return;
            }
            let all = list();
            if let Some(s) = chosen(&all) {
                if current(ctx, &all).map(|i| &all[i]) != Some(s) {
                    self.move_to(s.clone());
                }
            }
        }
        let Some((s, step, at)) = &mut self.job else { return };
        if Instant::now() < *at {
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        match *step {
            0 => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
            }
            1 => {
                let (size, pos) = window_on(s, ctx.pixels_per_point());
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            }
            _ => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                self.job = None;
                return;
            }
        }
        *step += 1;
        *at = Instant::now() + Duration::from_millis(200);
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    fn refresh(&mut self) {
        self.list = list();
        self.listed = true;
        self.read_at = Some(Instant::now());
    }
}

/// What the Setup page asks the app to do.
#[derive(Default)]
pub struct SetupOut {
    /// A problem to show.
    pub problem: Option<String>,
    /// "Try touch mode".
    pub touch_now: bool,
}

/// Setup's "Screen" page in `area` (to the right of the section list).
pub fn setup_section(ui: &mut Ui, area: Rect, st: &mut ScreenUi, icon: &TextureHandle) -> SetupOut {
    let mut out = SetupOut::default();
    if !st.listed {
        st.refresh();
    }
    let x = area.left() + 6.0;
    let p = ui.painter().clone();
    p.text(pos2(x, area.top() + 30.0), Align2::LEFT_CENTER, "Which screen MothDMX opens on", bold(14.0), TITLE);
    p.text(
        pos2(x, area.top() + 52.0),
        Align2::LEFT_CENTER,
        "Click a screen: MothDMX opens there from now on. Handy for a touchscreen next to your decks.",
        FontId::proportional(11.5),
        muted(),
    );
    let pic = Rect::from_min_size(pos2(x, area.top() + 68.0), vec2(area.width() - 24.0, 160.0));
    let saved = AppConfig::load().screen;
    let picked = saved.as_ref().and_then(|c| find(&st.list, c));
    let main = st.list.iter().position(|s| s.main);
    // a screen that isn't plugged in leaves the main one lit (that's where it opens)
    let opens = picked.or(main);
    let here = current(ui.ctx(), &st.list);
    if st.list.is_empty() {
        p.rect(pic, 10.0, page(), Stroke::new(1.0_f32, card_border()), StrokeKind::Inside);
        let msg = if cfg!(windows) { "MothDMX couldn't list the screens." } else { "MothDMX can only list the screens on Windows." };
        p.text(pic.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, msg, bold(12.5), ink());
        p.text(pic.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, "It opens on the main screen.", FontId::proportional(11.5), muted());
    } else {
        // the screens as they are arranged on the desk (Windows' display settings)
        let bounds = st.list.iter().fold(Rect::NOTHING, |b, s| b.union(s.rect));
        let k = (pic.width() / bounds.width()).min(pic.height() / bounds.height());
        let off = pic.center() - bounds.center().to_vec2() * k;
        let map = |r: Rect| Rect::from_min_max(off + r.min.to_vec2() * k, off + r.max.to_vec2() * k).shrink(4.0);
        for (i, s) in st.list.iter().enumerate() {
            let r = map(s.rect);
            let resp = ui.interact(r, Id::new(("screen", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let lit = opens == Some(i);
            let (fill, stroke) = if lit {
                (accent_soft(), Stroke::new(2.0_f32, ACCENT))
            } else if resp.hovered() {
                (bg(), Stroke::new(1.5_f32, ACCENT))
            } else {
                (bg(), Stroke::new(1.0_f32, card_border()))
            };
            p.rect(r, 8.0, fill, stroke, StrokeKind::Inside);
            let pc = p.with_clip_rect(r.shrink(2.0));
            // lines stacked round the middle; a small screen drops the least needed ones: size, "Opens here" (the
            // highlight and the line below say it too), "Main screen", name
            let wide = r.width() - 14.0;
            let size = format!("{} × {}", s.rect.width(), s.rect.height());
            let scale = format!("{size} · {:.0} %", s.scale * 100.0);
            let size = if s.scale != 1.0 && modern::clipped(ui, &scale, FontId::proportional(10.5), muted(), 1e4).size().x <= wide { scale } else { size };
            let mut lines = vec![
                (0, ((i + 1).to_string(), bold(22.0), if lit { accent_dark() } else { ink() })),
                (4, (s.title(), bold(12.0), ink())),
                (1, (size, FontId::proportional(10.5), muted())),
            ];
            let kind = match (s.main, s.touch) {
                (true, true) => "Main screen · touchscreen",
                (true, false) => "Main screen",
                (false, true) => "Touchscreen",
                _ => "",
            };
            if !kind.is_empty() {
                lines.push((3, (kind.to_string(), bold(10.5), muted())));
            }
            if lit {
                lines.insert(0, (2, ("Opens here".to_string(), bold(10.5), accent_dark())));
            }
            let height = |l: &[(u8, (String, FontId, Color32))]| l.iter().map(|(_, (_, f, _))| f.size + 4.0).sum::<f32>();
            for drop in 1..=4 {
                if height(&lines) <= r.height() - 10.0 {
                    break;
                }
                lines.retain(|(k, _)| *k != drop);
            }
            let mut y = r.center().y - height(&lines) / 2.0;
            for (k, (text, font, col)) in lines {
                let g = modern::clipped(ui, &text, font.clone(), col, if k == 2 { wide - 16.0 } else { wide });
                let gx = r.center().x - g.size().x / 2.0 + if k == 2 { 8.0 } else { 0.0 };
                if k == 2 {
                    modern::tick(&pc, pos2(gx - 9.0, y + g.size().y / 2.0), 9.0, ACCENT);
                }
                pc.galley(pos2(gx, y + 2.0), g, col);
                y += font.size + 4.0;
            }
            if here == Some(i) && r.width() >= 110.0 && r.height() >= 70.0 {
                let ir = Rect::from_min_size(r.right_top() + vec2(-26.0, 6.0), vec2(20.0, 20.0));
                pc.image(icon.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            let resp = resp.on_hover_text(if here == Some(i) { "MothDMX is on this screen now" } else { "Open MothDMX on this screen" });
            if resp.clicked() {
                // the main screen = no choice: it follows whichever screen Windows calls main
                let c = (!s.main).then(|| s.choice());
                match AppConfig::update(|a| a.screen = c) {
                    Ok(()) => st.note = format!("Saved: MothDMX opens on screen {} from now on.", i + 1),
                    Err(e) => out.problem = Some(e),
                }
            }
        }
    }
    // what happens, in words
    let y = pic.bottom() + 16.0;
    let line = match (picked, opens) {
        (Some(i), _) => format!("Opens on screen {}: {}.", i + 1, st.list[i].title()),
        (None, Some(i)) if saved.is_some() => format!("The screen you picked isn't plugged in, so it opens on the main screen ({}).", i + 1),
        _ => "Opens on the main screen.".to_string(),
    };
    p.text(pos2(x, y), Align2::LEFT_CENTER, line, bold(12.0), ink());
    p.text(
        pos2(x, y + 20.0),
        Align2::LEFT_CENTER,
        "Lost the window? Press Windows key + Shift + ← or → to bring it to another screen.",
        FontId::proportional(11.0),
        muted(),
    );
    if !st.note.is_empty() {
        p.text(pos2(x, y + 38.0), Align2::LEFT_CENTER, &st.note, FontId::proportional(11.0), accent_dark());
    }
    // touch mode: big buttons for a touchscreen
    let pref = AppConfig::load().touch;
    let row = Rect::from_min_size(pos2(x, y + 52.0), vec2(area.width() - 24.0, 30.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        ui.label(egui::RichText::new("Touch mode (big buttons):").font(bold(12.0)).color(ink()));
        let any_touch = st.list.iter().any(|s| s.touch);
        for (v, name, tip) in [
            (None, "On a touchscreen", if any_touch { "Comes on by itself while MothDMX is on a touchscreen" } else { "Comes on by itself on a touchscreen (none is plugged in now)" }),
            (Some(true), "Always", "MothDMX always starts in touch mode"),
            (Some(false), "Never", "Only from Window → Touch mode"),
        ] {
            if modern::pill(ui, name, pref == v).on_hover_text(tip).clicked() {
                if let Err(e) = AppConfig::update(|a| a.touch = v) {
                    out.problem = Some(e);
                }
            }
        }
    });
    let row = Rect::from_min_size(pos2(x, area.bottom() - 40.0), vec2(area.width() - 24.0, 32.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let target = opens.map(|i| st.list[i].clone());
        let away = target.is_some() && opens != here;
        let r = modern::action_on(ui, "Move MothDMX there now", true, away && st.job.is_none());
        let r = if away { r } else { r.on_disabled_hover_text("MothDMX is already on that screen") };
        if r.clicked() {
            if let Some(t) = target {
                st.move_to(t);
            }
        }
        if modern::action(ui, "Look for screens again", false).on_hover_text("After plugging a screen in or out").clicked() {
            st.refresh();
            st.note.clear();
        }
        if modern::action(ui, "Try touch mode", false).on_hover_text("Hold \"Leave touch mode\" or press Esc to come back").clicked() {
            out.touch_now = true;
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens() -> Vec<Screen> {
        parse_fake("*Dell@0,0,2560,1440,1;Touch@2560,400,1920,1080,1.5,touch;Dell@-1920,0,1920,1080")
    }

    #[test]
    fn finds_the_saved_screen() {
        let l = screens();
        let c = |name: &str, device: &str, path: &str| ScreenChoice { name: name.into(), device: device.into(), path: path.into() };
        assert_eq!(find(&l, &c("Touch", "FAKE2", "")), Some(1));
        assert_eq!(find(&l, &c("Dell", "FAKE3", "")), Some(2));
        // plugged into another socket: the only screen with that name
        assert_eq!(find(&l, &c("Touch", "\\\\.\\DISPLAY9", "")), Some(1));
        // two "Dell"s: only the output tells them apart
        assert_eq!(find(&l, &c("Dell", "\\\\.\\DISPLAY9", "")), None);
        assert_eq!(find(&l, &c("Projector", "\\\\.\\DISPLAY9", "")), None);
        assert_eq!(l.iter().map(|s| s.touch).collect::<Vec<_>>(), [false, true, false]);
        let mut l2 = l.clone();
        l2[2].path = "monitor-path".into();
        assert_eq!(find(&l2, &c("Other name", "x", "monitor-path")), Some(2));
    }

    #[test]
    fn window_fits_on_the_screen() {
        let l = screens();
        // the touchscreen at 150 %, placed with the main screen's scaling (1.0): inside it, smaller than it
        let (size, pos) = window_on(&l[1], 1.0);
        assert_eq!(size, vec2(1152.0, 648.0));
        assert_eq!(pos, pos2(2560.0 + 384.0, 400.0 + 216.0));
        // even when Windows scales it by 1.5 on the way it still fits
        assert!(size.x * 1.5 <= l[1].rect.width() && size.y * 1.5 <= l[1].rect.height());
        // placed with its own scaling: points are pixels / 1.5
        let (size, pos) = window_on(&l[1], 1.5);
        assert_eq!(size, vec2(768.0, 432.0));
        assert!(l[1].rect.contains(pos2(pos.x * 1.5, pos.y * 1.5)));
    }
}
