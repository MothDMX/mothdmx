//! Setup: the DMX interface, remote control, preferences and the screen, as pages listed down the left.

use super::*;
use crate::ui::assets::Art;
use crate::ui::theme;
use crate::ui::modern::{self, ACCENT};
use egui::{RichText, TextureHandle};

/// The DMX interfaces MothDMX drives, by name; `iface_kind` says which tile each one is set up like. Saved settings keep
/// the kind and its details, not the name.
const IFACES: [&str; 14] = [
    "Enttec Open DMX USB",
    "Other FTDI USB DMX cables",
    "Enttec DMX USB Pro",
    "Enttec DMX USB Pro Mk2",
    "DMXking ultraDMX Pro",
    "DMXking ultraDMX Micro",
    "DMXking USB DMX512-A",
    "Eurolite USB-DMX512 Pro",
    "Eurolite USB-DMX512 Pro MK2",
    "Art-Net",
    "Art-Net node or wireless DMX box",
    "sACN E1.31",
    "sACN node or lighting desk",
    "No interface (on screen only)",
];

/// The kinds of interface MothDMX drives: one picture tile each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Usb,
    Pro,
    ArtNet,
    Sacn,
    Screen,
}

impl Kind {
    const ALL: [Kind; 5] = [Kind::Usb, Kind::Pro, Kind::ArtNet, Kind::Sacn, Kind::Screen];

    /// The name in `IFACES` a tile stands for.
    fn name(self) -> &'static str {
        match self {
            Kind::Usb => "Enttec Open DMX USB",
            Kind::Pro => "Enttec DMX USB Pro",
            Kind::ArtNet => "Art-Net",
            Kind::Sacn => "sACN E1.31",
            Kind::Screen => "No interface (on screen only)",
        }
    }

    fn index(self) -> usize {
        IFACES.iter().position(|n| *n == self.name()).unwrap_or(IFACES.len() - 1)
    }

    fn title(self) -> &'static str {
        match self {
            Kind::Usb => "USB DMX cable",
            Kind::Pro => "USB DMX box",
            Kind::ArtNet => "Art-Net",
            Kind::Sacn => "sACN / E1.31",
            Kind::Screen => "No interface",
        }
    }

    fn sub(self) -> &'static str {
        match self {
            Kind::Usb => "Open DMX / FT232",
            Kind::Pro => "DMX USB Pro and compatible",
            Kind::ArtNet => "over the network",
            Kind::Sacn => "over the network",
            Kind::Screen => "just show it on screen",
        }
    }

    fn setup_title(self) -> &'static str {
        match self {
            Kind::Usb => "Plug in the USB DMX cable",
            Kind::Pro => "Plug in the USB DMX box",
            Kind::ArtNet => "Set up Art-Net",
            Kind::Sacn => "Set up sACN",
            Kind::Screen => "Nothing to plug in",
        }
    }

    /// "works like …" for the other names in the list.
    fn like(self) -> &'static str {
        match self {
            Kind::Usb => "a USB DMX cable",
            Kind::Pro => "a USB DMX box",
            Kind::ArtNet => "Art-Net",
            Kind::Sacn => "sACN",
            Kind::Screen => "no interface",
        }
    }

    fn art(self) -> Art {
        match self {
            Kind::Usb => Art::IfaceUsb,
            Kind::Pro => Art::IfacePro,
            Kind::ArtNet | Kind::Sacn => Art::IfaceNetwork,
            Kind::Screen => Art::IfaceVirtual,
        }
    }

    fn of(cfg: &InterfaceConfig) -> Kind {
        match cfg {
            InterfaceConfig::Virtual => Kind::Screen,
            InterfaceConfig::ArtNet { .. } => Kind::ArtNet,
            InterfaceConfig::Sacn { .. } => Kind::Sacn,
            InterfaceConfig::EnttecPro { .. } => Kind::Pro,
            InterfaceConfig::OpenDmx { .. } => Kind::Usb,
        }
    }

    /// How to fix it when it doesn't send.
    fn fix(self) -> &'static str {
        match self {
            Kind::Usb | Kind::Pro => {
                "Unplug the cable and plug it back in, then press Reset output. Still nothing? Pick another USB port above, \
                 and close any other lighting program that may be using it."
            }
            Kind::ArtNet | Kind::Sacn => {
                "Check the IP address above and that this computer is on the same network as your lights, then press Reset output."
            }
            Kind::Screen => "",
        }
    }
}

fn iface_kind(name: &str) -> Option<Kind> {
    Some(match name {
        "Enttec Open DMX USB" | "Other FTDI USB DMX cables" => Kind::Usb,
        "Art-Net" | "Art-Net node or wireless DMX box" => Kind::ArtNet,
        "sACN E1.31" | "sACN node or lighting desk" => Kind::Sacn,
        "No interface (on screen only)" => Kind::Screen,
        n if IFACES.contains(&n) => Kind::Pro,
        _ => return None,
    })
}

/// The label of the "first USB DMX cable" choice (the FTDI driver's device 0, Windows only).
const FTDI_FIRST: &str = "The first USB DMX cable (FTDI driver)";

/// Where to find the interface we suggest to someone who has none yet.
const OPEN_DMX_SHOP: &str = "https://www.google.com/search?q=enttec+open+dmx+usb";

/// "Don't have one yet?": the interface to get, the adapter most lights need with it, and where to find it.
fn get_one(ui: &mut Ui) {
    ui.label(RichText::new("Don't have one yet?").font(bold(13.0)).color(ink()));
    modern::hint(
        ui,
        "Get an Enttec Open DMX USB: a cheap cable that plugs into a USB port and drives up to 512 channels. Its DMX end \
         has 5 pins and most lights have 3-pin DMX sockets, so you may also need a 5-pin to 3-pin DMX adapter.",
    );
    ui.hyperlink_to(RichText::new("Find an Enttec Open DMX USB").size(12.0).color(accent_dark()).underline(), OPEN_DMX_SHOP)
        .on_hover_text("Search the web for where to buy one");
}

/// What the page is set to, as an interface to open (an error when the IP address can't be read).
fn chosen(s: &WindowStates) -> Result<InterfaceConfig, String> {
    let kind = iface_kind(IFACES[s.setup_iface.min(IFACES.len() - 1)]).unwrap_or(Kind::Screen);
    let ip = s.setup_ip.trim();
    Ok(match kind {
        Kind::ArtNet => {
            let target = ip.parse().map_err(|_| format!("\"{ip}\" isn't an IP address"))?;
            let p = mothdmx_core::output::artnet::PortAddress::from_index(s.setup_uni);
            InterfaceConfig::ArtNet { target, net: p.net, subnet: p.subnet, universe: p.universe }
        }
        Kind::Sacn => {
            let unicast = if ip.is_empty() { None } else { Some(ip.parse().map_err(|_| format!("\"{ip}\" isn't an IP address"))?) };
            InterfaceConfig::Sacn { universe: s.setup_uni.max(1), unicast, priority: 100 }
        }
        Kind::Usb => InterfaceConfig::OpenDmx { device: s.setup_device.clone() },
        Kind::Pro => InterfaceConfig::EnttecPro { port: s.setup_device.clone() },
        Kind::Screen => InterfaceConfig::Virtual,
    })
}

/// Fill the page from the interface in use (when Setup opens).
fn load(s: &mut WindowStates, cur: &InterfaceConfig) {
    s.setup_iface = Kind::of(cur).index();
    match cur {
        InterfaceConfig::Virtual => {}
        InterfaceConfig::ArtNet { target, net, subnet, universe } => {
            s.setup_ip = target.to_string();
            s.setup_uni = mothdmx_core::output::artnet::PortAddress { net: *net, subnet: *subnet, universe: *universe }.index();
        }
        InterfaceConfig::Sacn { universe, unicast, .. } => {
            s.setup_uni = *universe;
            s.setup_ip = unicast.map(|ip| ip.to_string()).unwrap_or_default();
        }
        InterfaceConfig::EnttecPro { port } => s.setup_device = port.clone(),
        InterfaceConfig::OpenDmx { device } => s.setup_device = device.clone(),
    }
}

/// A web address: click opens it in the browser, right-click copies it.
fn link(ui: &mut Ui, label: &str, url: &str, font: FontId) {
    let col = accent_dark();
    let resp = ui.add(egui::Label::new(RichText::new(label).font(font).color(col)).sense(Sense::click()));
    if resp.hovered() {
        let r = resp.rect;
        ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, col));
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open in your browser (right-click to copy)");
    if resp.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
    if resp.secondary_clicked() {
        ui.ctx().copy_text(url.to_string());
    }
}

// ----------------------------------------------------------------- small pieces of the pages

fn page_title(ui: &mut Ui, title: &str, hint: &str) {
    ui.label(RichText::new(title).font(bold(19.0)).color(ink()));
    modern::hint(ui, hint);
    ui.add_space(6.0);
}

/// "1  Which one do you have?": a numbered step.
fn step(ui: &mut Ui, n: usize, text: &str) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 11.0, ACCENT);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, n.to_string(), bold(12.0), Color32::WHITE);
        ui.add_space(4.0);
        ui.label(RichText::new(text).font(bold(14.5)).color(ink()));
    });
}

/// A label on the left (with a hint under it) and its control on the right.
fn field(ui: &mut Ui, label: &str, hint: &str, add: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    let left = (w * 0.42).clamp(150.0, 230.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left);
            ui.label(RichText::new(label).font(bold(12.5)).color(ink()));
            if !hint.is_empty() {
                ui.add(egui::Label::new(RichText::new(hint).size(11.5).color(muted())).wrap());
            }
        });
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.set_width((w - left - 16.0).max(80.0));
            add(ui);
        });
    });
}

fn red(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(themed(RED))).wrap());
}

/// A picture tile: the picture, a title and a line under it; lit when `selected`.
fn tile(ui: &mut Ui, w: f32, tex: &TextureHandle, title: &str, sub: &str, selected: bool) -> egui::Response {
    let h = 150.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter();
    let (fill, stroke) = if selected {
        (accent_soft(), Stroke::new(2.0_f32, ACCENT))
    } else if resp.hovered() {
        (bg(), Stroke::new(1.5_f32, ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 10.0, fill, stroke, StrokeKind::Inside);
    assets::paint_fit(p, Rect::from_center_size(pos2(r.center().x, r.top() + 44.0), vec2(w - 24.0, 64.0)), tex);
    let tg = p.layout(title.to_string(), bold(12.5), ink(), w - 12.0);
    let ty = r.top() + 84.0;
    p.galley(pos2(r.center().x - tg.size().x / 2.0, ty), tg.clone(), ink());
    let sg = p.layout(sub.to_string(), FontId::proportional(11.0), muted(), w - 12.0);
    p.galley(pos2(r.center().x - sg.size().x / 2.0, ty + tg.size().y + 2.0), sg, muted());
    if selected {
        let c = r.right_top() + vec2(-14.0, 14.0);
        p.circle_filled(c, 9.0, ACCENT);
        modern::tick(p, c, 9.0, Color32::WHITE);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A dot in the colour of how the output is doing.
fn dot(ui: &mut Ui, col: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 6.0, col);
}

const GREEN: Color32 = Color32::from_rgb(0x2E, 0xA0, 0x5A);

/// The icon of a page in the list on the left: a picture, else a drawn sign.
enum PageIcon {
    Pic(TextureHandle),
    Gear,
    Screen,
}

fn page_icon(p: &egui::Painter, r: Rect, icon: &PageIcon, on: bool) {
    let col = if on { accent_dark() } else { muted() };
    match icon {
        PageIcon::Pic(t) => assets::paint_fit(p, r, t),
        PageIcon::Gear => {
            let c = r.center();
            let s = r.width() * 0.4;
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                p.line_segment([c, c + vec2(a.cos(), a.sin()) * s], Stroke::new(s * 0.42, col));
            }
            p.circle_filled(c, s * 0.74, col);
            p.circle_filled(c, s * 0.32, if on { bg() } else { page() });
        }
        PageIcon::Screen => {
            let m = Rect::from_center_size(r.center() - vec2(0.0, 3.0), vec2(r.width() * 0.82, r.height() * 0.56));
            p.rect(m, 3.0, Color32::TRANSPARENT, Stroke::new(2.2_f32, col), StrokeKind::Inside);
            p.line_segment([pos2(m.center().x, m.bottom()), pos2(m.center().x, m.bottom() + 5.0)], Stroke::new(2.2_f32, col));
            p.line_segment([pos2(m.center().x - 7.0, m.bottom() + 6.0), pos2(m.center().x + 7.0, m.bottom() + 6.0)], Stroke::new(2.2_f32, col));
        }
    }
}

/// One page in the list on the left.
fn side_tab(ui: &mut Ui, r: Rect, i: usize, icon: &PageIcon, label: &str, on: bool) -> bool {
    let resp = ui.interact(r, Id::new(("setup-page", i)), Sense::click());
    let p = ui.painter();
    if on {
        p.rect(r, 8.0, bg(), Stroke::new(1.0_f32, card_border()), StrokeKind::Inside);
        p.rect_filled(Rect::from_min_size(r.min + vec2(0.0, 10.0), vec2(3.0, r.height() - 20.0)), 1.5, ACCENT);
    } else if resp.hovered() {
        p.rect_filled(r, 8.0, bar_hover());
    }
    page_icon(p, Rect::from_center_size(r.left_center() + vec2(26.0, 0.0), vec2(28.0, 28.0)), icon, on);
    p.text(r.left_center() + vec2(50.0, 0.0), Align2::LEFT_CENTER, label, if on { bold(13.0) } else { FontId::proportional(13.0) }, ink());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// How the output is doing, worked out from the frames it has sent (kept between frames in egui memory).
struct Live {
    /// Frames are going out (the count grew in the last 1.5 s).
    moving: bool,
}

fn live(ctx: &egui::Context, frames: u64) -> Live {
    let id = Id::new("setup-frames");
    let now = ctx.input(|i| i.time);
    let (mut seen, mut at) = ctx.data(|d| d.get_temp::<(u64, f64)>(id)).unwrap_or((frames, now));
    if frames != seen {
        seen = frames;
        at = now;
    }
    ctx.data_mut(|d| d.insert_temp(id, (seen, at)));
    ctx.request_repaint_after(std::time::Duration::from_millis(500));
    Live { moving: now - at < 1.5 }
}

// ----------------------------------------------------------------- the window

pub(super) fn setup(app: &mut App, ctx: &egui::Context) {
    let mut st = app.w.setup;
    if !st.open {
        return;
    }
    let s = &mut app.st;
    if s.setup_iface == usize::MAX {
        let (cur, port) = {
            let e = app.rt.engine.lock().unwrap();
            (e.show.settings.interface.clone(), e.show.settings.remote_port)
        };
        load(s, &cur);
        s.ports = mothdmx_core::output::serial_ports();
        s.setup_port = port.to_string();
    }
    let pics: Vec<TextureHandle> = Kind::ALL.iter().map(|k| app.assets.art(ctx, k.art())).collect();
    let remote_pic = app.assets.art(ctx, Art::Remote);
    let usb_pic = app.assets.art(ctx, Art::IfaceUsb);
    let icon = app.assets.art(ctx, Art::AppIcon);
    let rt_name = app.rt.output_name();
    let status = app.rt.output_status();
    let live = live(ctx, status.frames_sent);
    let mut apply = false;
    let mut reset = false;
    let mut cancel = false;
    let mut look: Option<theme::Mode> = None;
    let rt = &app.rt;
    let screen = &mut app.screen;
    let autosave = &mut app.autosave;
    let mut problem: Option<String> = None;
    let mut touch_now = false;
    w::tool_window_resizable(
        ctx,
        "setup",
        "Setup",
        &mut st,
        vec2(880.0, 680.0),
        vec2(700.0, 470.0),
        vec2(0.0, 0.0),
        |_| {},
        |ui| {
            let body = ui.max_rect();
            ui.painter().rect_filled(body, egui::CornerRadius { sw: 9, se: 9, ..Default::default() }, page());
            // the pages down the left, Cancel / Save under them
            let nav = Rect::from_min_size(body.min, vec2(200.0, body.height()));
            ui.painter().line_segment([nav.right_top(), nav.right_bottom()], Stroke::new(1.0_f32, card_border()));
            let icons = [PageIcon::Pic(usb_pic.clone()), PageIcon::Pic(remote_pic.clone()), PageIcon::Gear, PageIcon::Screen];
            for (i, n) in ["DMX interface", "Remote control", "Preferences", "Screen"].iter().enumerate() {
                let r = Rect::from_min_size(nav.min + vec2(10.0, 14.0 + i as f32 * 50.0), vec2(nav.width() - 20.0, 44.0));
                if side_tab(ui, r, i, &icons[i], n, s.setup_section == i) {
                    s.setup_section = i;
                }
            }
            let foot = Rect::from_min_max(pos2(nav.left() + 14.0, nav.bottom() - 112.0), pos2(nav.right() - 14.0, nav.bottom() - 12.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(foot).layout(egui::Layout::bottom_up(egui::Align::Min)), |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    if modern::action(ui, "Cancel", false).clicked() {
                        cancel = true;
                    }
                    if modern::action(ui, "Save", true).on_hover_text("Use these settings and keep them in this location").clicked() {
                        apply = true;
                    }
                });
                ui.add(egui::Label::new(RichText::new("Save keeps these settings in the location you have open.").size(11.0).color(muted())).wrap());
            });
            // the page
            let content = Rect::from_min_max(pos2(nav.right() + 1.0, body.top()), body.max);
            let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
            egui::ScrollArea::vertical().id_salt(("setup-scroll", s.setup_section)).auto_shrink([false, false]).show(&mut cui, |ui| {
                egui::Frame::default().inner_margin(egui::Margin { left: 20, right: 20, top: 16, bottom: 16 }).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    match s.setup_section {
                        0 => reset = interface_page(ui, s, rt, &pics, &rt_name, &status, &live),
                        1 => remote_page(ui, s, rt, &remote_pic),
                        2 => look = prefs_page(ui, rt, autosave),
                        _ => {
                            // its heading sits 30 px down: line it up with the other pages' titles
                            let area = ui.allocate_exact_size(vec2(ui.available_width(), 400.0), Sense::hover()).0.translate(vec2(-6.0, -16.0));
                            let out = crate::ui::screens::setup_section(ui, area, screen, &icon);
                            problem = out.problem;
                            touch_now = out.touch_now;
                        }
                    }
                });
            });
        },
    );
    if let Some(e) = problem {
        app.status = e;
    }
    if touch_now {
        app.touch.on = true;
        cancel = true;
    }
    if let Some(m) = look {
        app.set_theme(ctx, m);
    }
    // the title bar's close button is Cancel
    if !st.open {
        cancel = true;
    }
    app.w.setup = st;
    let s = &mut app.st;
    if apply || reset {
        app.status = match chosen(s) {
            Ok(c) => match app.rt.set_interface(c) {
                Ok(()) => format!("Output: {}", app.rt.output_name()),
                Err(e) => format!("Interface error: {e}"),
            },
            Err(e) => e,
        };
    }
    if apply {
        if let Ok(p) = s.setup_port.trim().parse() {
            app.rt.engine.lock().unwrap().show.settings.remote_port = p;
        }
        // save the settings into the current location now; values chosen here are kept even if they started as
        // command-line flags
        app.cli = Default::default();
        app.base_settings = app.rt.engine.lock().unwrap().show.settings.clone();
        app.w.setup.open = false;
        s.setup_iface = usize::MAX;
    } else if cancel {
        app.w.setup.open = false;
        s.setup_iface = usize::MAX;
    }
    if apply {
        match app.persist_settings() {
            Ok(()) if app.status.starts_with("Output:") => app.status = format!("{} — settings saved to this location", app.status),
            Ok(()) => {}
            Err(e) => app.status = e,
        }
    }
}

// ----------------------------------------------------------------- DMX interface

/// Returns true when Reset output was pressed.
fn interface_page(
    ui: &mut Ui,
    s: &mut WindowStates,
    rt: &mothdmx_core::runtime::Runtime,
    pics: &[TextureHandle],
    rt_name: &str,
    status: &mothdmx_core::output::OutputStatus,
    live: &Live,
) -> bool {
    let mut reset = false;
    page_title(ui, "Your DMX interface", "The cable or box between this computer and your lights. Pick the one you have, set it up, then check it works.");
    let name = IFACES[s.setup_iface.min(IFACES.len() - 1)];
    let kind = iface_kind(name).unwrap_or(Kind::Screen);

    step(ui, 1, "Which one do you have?");
    let gap = 8.0;
    let avail = ui.available_width();
    let per_row = (((avail + gap) / (118.0 + gap)).floor() as usize).clamp(2, 5);
    let tw = ((avail - gap * (per_row as f32 - 1.0)) / per_row as f32).floor();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for (i, k) in Kind::ALL.iter().enumerate() {
            if tile(ui, tw, &pics[i], k.title(), k.sub(), kind == *k).clicked() && kind != *k {
                s.setup_iface = k.index();
                match k {
                    // the network kinds share the address box: Art-Net needs one, sACN usually goes to everyone
                    Kind::ArtNet if s.setup_ip.trim().is_empty() => s.setup_ip = "2.255.255.255".into(),
                    Kind::Sacn if s.setup_ip.trim().ends_with(".255") => s.setup_ip.clear(),
                    Kind::Usb | Kind::Pro => {
                        s.ports = mothdmx_core::output::serial_ports();
                        if *k == Kind::Pro && s.setup_device.is_empty() {
                            s.setup_device = s.ports.first().cloned().unwrap_or_default();
                        }
                    }
                    _ => {}
                }
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Have a different one?").size(12.0).color(muted()));
        let canonical = Kind::ALL.iter().any(|k| k.index() == s.setup_iface);
        let shown = if canonical { "Other interfaces…".to_string() } else { name.to_string() };
        egui::ComboBox::from_id_salt("ifaces").width(280.0).height(420.0).selected_text(shown).show_ui(ui, |ui| {
            for (i, n) in IFACES.iter().enumerate() {
                match iface_kind(n) {
                    Some(k) if k.index() == i => {
                        ui.selectable_value(&mut s.setup_iface, i, *n);
                    }
                    Some(k) => {
                        ui.selectable_value(&mut s.setup_iface, i, format!("{n}  (works like {})", k.like()));
                    }
                    None => {
                        ui.add_enabled(false, egui::SelectableLabel::new(false, format!("{n}  (not supported)")));
                    }
                }
            }
        });
    });
    if !Kind::ALL.iter().any(|k| k.index() == s.setup_iface) {
        modern::hint(ui, &format!("{name} is set up like {} (the tile lit above).", kind.like()));
    }
    if kind == Kind::Usb {
        modern::hint(
            ui,
            "An Open DMX cable is ideal for small rigs and mobile DJs: cheap, tiny and powered by the USB port, for up to \
             512 channels (one universe). For a big rig or two universes, use a DMX USB Pro box, Art-Net or sACN.",
        );
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
        ui.label(
            RichText::new(
                "Many DMX interfaces aren't supported yet. MothDMX is made by its community: if yours isn't listed, tell us \
                 which one and help test it so it can work too.",
            )
            .size(12.0)
            .color(muted()),
        );
        ui.hyperlink_to(RichText::new("MothDMX on Discord").size(12.0).color(accent_dark()).underline(), super::about::DISCORD)
            .on_hover_text("Ask for your interface, or help get it working");
    });

    step(ui, 2, kind.setup_title());
    modern::card(ui, true, |ui| {
        if kind != Kind::Screen {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.label(RichText::new("Settings for").size(12.0).color(muted()));
                for u in 0..2 {
                    if modern::pill(ui, &format!("Universe {}", u + 1), s.setup_universe == u).clicked() {
                        s.setup_universe = u;
                    }
                }
            });
        }
        let universes = rt.engine.lock().unwrap().show.settings.universes;
        if s.setup_universe == 1 && kind != Kind::Screen {
            let note = match kind {
                Kind::Usb | Kind::Pro => "A USB interface sends universe 1 only. For a second universe use Art-Net or sACN.".to_string(),
                Kind::ArtNet | Kind::Sacn => format!("Universe 2 goes out through the same interface, as universe {}.", s.setup_uni as u32 + 1),
                Kind::Screen => "Nothing is sent for universe 2 either: it shows on screen only.".to_string(),
            };
            modern::hint(ui, &note);
            if universes < 2 {
                red(ui, "MothDMX is set to 1 universe. Turn it up under Advanced below.");
            }
        }
        ui.add_space(2.0);
        match kind {
            Kind::Usb | Kind::Pro => {
                modern::hint(
                    ui,
                    if kind == Kind::Usb {
                        "Plug the cable into a USB port, and its DMX end into the DMX IN of your first light. An Enttec Open DMX has \
                         5 pins there: if your light's DMX socket has 3, put a 5-pin to 3-pin DMX adapter in between."
                    } else {
                        "Plug the box into a USB port, and your first light into its DMX OUT."
                    },
                );
                let mut opts: Vec<String> = Vec::new();
                if kind == Kind::Usb && cfg!(windows) {
                    opts.push(String::new());
                }
                opts.extend(s.ports.iter().cloned());
                let label = |d: &str| if d.is_empty() { if cfg!(windows) && kind == Kind::Usb { FTDI_FIRST.to_string() } else { "Pick a port".to_string() } } else { d.to_string() };
                field(ui, "Which USB port", "Not in the list? Unplug the cable, plug it back in and press Look again.", |ui| {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("devs").width(230.0).selected_text(label(&s.setup_device)).show_ui(ui, |ui| {
                            for d in &opts {
                                ui.selectable_value(&mut s.setup_device, d.clone(), label(d));
                            }
                        });
                        if modern::pill(ui, "Look again", false).on_hover_text("List the USB ports again").clicked() {
                            s.ports = mothdmx_core::output::serial_ports();
                        }
                    });
                    if opts.is_empty() {
                        red(ui, "No USB port found. Plug the interface in and press Look again.");
                    }
                });
            }
            Kind::ArtNet => {
                modern::hint(ui, "Connect your Art-Net node (the box your lights plug into) to the same network as this computer.");
                field(ui, "Send to (IP address)", "2.255.255.255 reaches every node on a 2.x.x.x network. Or type your node's own address, e.g. 192.168.1.50.", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut s.setup_ip).desired_width(180.0));
                    if s.setup_ip.trim().parse::<std::net::Ipv4Addr>().is_err() {
                        red(ui, "That isn't an IP address (four numbers with dots).");
                    }
                });
                field(ui, "Universe", "The universe your node is set to (often 0).", |ui| {
                    ui.add(egui::DragValue::new(&mut s.setup_uni).range(0..=32767));
                });
            }
            Kind::Sacn => {
                modern::hint(ui, "Connect your sACN receiver (the box your lights plug into) to the same network as this computer.");
                field(ui, "Universe", "The universe your receiver listens to (usually 1).", |ui| {
                    ui.add(egui::DragValue::new(&mut s.setup_uni).range(1..=63999));
                });
                field(ui, "Send to (IP address)", "Leave it empty to send to every receiver on the network.", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut s.setup_ip).desired_width(180.0).hint_text("every receiver"));
                    let ip = s.setup_ip.trim();
                    if !ip.is_empty() && ip.parse::<std::net::Ipv4Addr>().is_err() {
                        red(ui, "That isn't an IP address (four numbers with dots).");
                    }
                });
            }
            Kind::Screen => {
                modern::hint(
                    ui,
                    "Nothing is sent to real lights. They still light up on the Lights screen and in the 3D stage: handy to build \
                     a show before you plug anything in.",
                );
                ui.add_space(4.0);
                get_one(ui);
            }
        }
    });

    step(ui, 3, "Check it works");
    modern::card(ui, true, |ui| {
        let running = rt.engine.lock().unwrap().show.settings.interface.clone();
        let hz = rt.engine.lock().unwrap().show.settings.refresh_hz;
        let run_kind = Kind::of(&running);
        let changed = chosen(s).map(|c| c != running).unwrap_or(true);
        ui.horizontal_top(|ui| {
            if let Some(err) = &status.last_error {
                dot(ui, themed(RED));
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("Problem: {err}")).font(bold(13.0)).color(themed(RED)));
                    modern::hint(ui, run_kind.fix());
                });
            } else if run_kind == Kind::Screen {
                dot(ui, faint());
                ui.vertical(|ui| {
                    ui.label(RichText::new("Showing on screen only").font(bold(13.0)).color(ink()));
                    modern::hint(ui, "Nothing is sent to your lights. Pick your interface above and press Reset output.");
                });
            } else if !live.moving {
                dot(ui, themed(RED));
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("Nothing is going out to {rt_name}")).font(bold(13.0)).color(themed(RED)));
                    modern::hint(ui, run_kind.fix());
                });
            } else {
                dot(ui, GREEN);
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("Sending to {rt_name} — {hz} frames a second")).font(bold(13.0)).color(ink()));
                    modern::hint(ui, "Your lights should follow what MothDMX shows. Nothing happens? Check each light's DMX address and the cable.");
                });
            }
        });
        if changed {
            ui.label(RichText::new("You changed the interface: press Reset output to try it now, or Save to keep it.").size(12.0).color(accent_dark()));
        }
        ui.horizontal(|ui| {
            if modern::action(ui, "Reset output", changed).on_hover_text("Open the interface again with the settings above").clicked() {
                reset = true;
            }
            ui.label(RichText::new("Try it after plugging the cable back in.").size(11.5).color(muted()));
        });
    });

    // Advanced: frames a second and universes (they work straight away)
    let adv_id = Id::new("setup-advanced");
    let mut shut = ui.ctx().data(|d| d.get_temp::<bool>(adv_id)).unwrap_or(true);
    modern::card(ui, true, |ui| {
        if modern::card_header(ui, icons::Icon::Sliders, "Advanced", "frames a second, universes", true, Some(shut)).clicked() {
            shut = !shut;
        }
        if !shut {
            let mut e = rt.engine.lock().unwrap();
            field(ui, "Frames a second", "40 suits almost every light. Lower it if an old light flickers.", |ui| {
                ui.add(egui::DragValue::new(&mut e.show.settings.refresh_hz).range(1..=100));
            });
            field(ui, "Universes", "How many sets of 512 DMX channels MothDMX works with.", |ui| {
                let mut u = e.show.settings.universes;
                if ui.add(egui::DragValue::new(&mut u).range(1..=8)).changed() {
                    e.show.settings.universes = u;
                    e.resize();
                }
            });
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(adv_id, shut));
    reset
}

// ----------------------------------------------------------------- remote control

fn remote_page(ui: &mut Ui, s: &mut WindowStates, rt: &mothdmx_core::runtime::Runtime, pic: &TextureHandle) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
        assets::paint_fit(ui.painter(), r, pic);
        ui.vertical(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("Remote control").font(bold(19.0)).color(ink()));
            modern::hint(ui, "Control your lights from a phone or tablet, or let other programs drive MothDMX.");
        });
    });
    let mut e = rt.engine.lock().unwrap();
    let web_port = e.show.settings.web_port;
    let url = mothdmx_web::local_urls(web_port).first().cloned().unwrap_or_default();
    modern::card(ui, true, |ui| {
        ui.label(RichText::new("Phone / tablet remote").font(bold(15.0)).color(ink()));
        modern::hint(ui, "Play scenes, shows and buttons from a phone or tablet. Nothing to install: it opens in the web browser.");
        let mut on = e.show.settings.web_enabled;
        if modern::switch(ui, on, "Turn on the phone and tablet remote", true).clicked() {
            on = !on;
            e.show.settings.web_enabled = on;
        }
        ui.horizontal_top(|ui| {
            let qr = 156.0;
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - qr - 16.0).max(200.0));
                if on && !url.is_empty() {
                    ui.label(RichText::new("On a phone or tablet on the same Wi-Fi, open").size(12.5).color(ink()));
                    link(ui, &url, &url, bold(16.0));
                    modern::hint(ui, "or scan the code with the phone's camera.");
                } else if on {
                    red(ui, "This computer isn't on a network, so phones can't reach it.");
                } else {
                    modern::hint(ui, "Switched off: phones and tablets can't reach MothDMX.");
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Port").font(bold(12.5)).color(ink()));
                    let mut wp = web_port as u32;
                    if ui.add(egui::DragValue::new(&mut wp).range(1..=65535)).changed() {
                        e.show.settings.web_port = wp as u16;
                    }
                    ui.add_space(12.0);
                    ui.label(RichText::new("PIN").font(bold(12.5)).color(ink()));
                    ui.add(egui::TextEdit::singleline(&mut e.show.settings.web_pin).desired_width(90.0).hint_text("none"));
                });
                modern::hint(ui, "A PIN stops other people on the Wi-Fi from using it. The port, PIN and on / off take effect after Save and restarting MothDMX.");
            });
            if on && !url.is_empty() {
                if let Ok(code) = qrcode::QrCode::new(url.as_bytes()) {
                    let n = code.width();
                    let px = (qr / (n as f32 + 4.0)).floor().max(2.0);
                    let side = px * (n as f32 + 4.0);
                    let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                    // a QR code is black on white in every theme
                    ui.painter().rect_filled(r, 6.0, Color32::WHITE);
                    for (k, c) in code.to_colors().iter().enumerate() {
                        if *c == qrcode::Color::Dark {
                            let (x, y) = ((k % n) as f32, (k / n) as f32);
                            ui.painter().rect_filled(Rect::from_min_size(r.min + vec2((x + 2.0) * px, (y + 2.0) * px), vec2(px, px)), 0.0, Color32::BLACK);
                        }
                    }
                }
            }
        });
    });
    modern::card(ui, true, |ui| {
        ui.label(RichText::new("Other programs").font(bold(15.0)).color(ink()));
        let port: u32 = s.setup_port.trim().parse().unwrap_or(3332);
        modern::hint(
            ui,
            &format!(
                "FreeStyler-style remote control (partly compatible): other lighting, DJ and show programs can drive MothDMX over TCP \
                 (ports {} / {}) and Windows messages.",
                port,
                port + 1
            ),
        );
        let mut on = e.show.settings.remote_enabled;
        if modern::switch(ui, on, "Let other programs control MothDMX", true).clicked() {
            on = !on;
            e.show.settings.remote_enabled = on;
        }
        field(ui, "TCP port", "It also listens on the next port. Takes effect after Save and restarting MothDMX.", |ui| {
            ui.add(egui::TextEdit::singleline(&mut s.setup_port).desired_width(80.0));
            if s.setup_port.trim().parse::<u16>().is_err() {
                red(ui, "Type a port number (1 to 65535).");
            }
        });
        field(ui, "Windows messages", "", |ui| {
            let sm = if cfg!(windows) { "On: the window \"FS\" accepts WM_USER and WM_COPYDATA." } else { "Only on Windows." };
            ui.label(RichText::new(sm).size(12.0).color(ink()));
        });
        if !url.is_empty() {
            let api = format!("{url}/api");
            field(ui, "For developers", "REST and WebSocket API; the documentation is at that address.", |ui| link(ui, &api, &api, FontId::proportional(12.5)));
        }
    });
}

// ----------------------------------------------------------------- preferences

/// Returns the look picked, if one was.
fn prefs_page(ui: &mut Ui, rt: &mothdmx_core::runtime::Runtime, autosave: &mut bool) -> Option<theme::Mode> {
    page_title(ui, "Preferences", "How MothDMX behaves on this computer and with this location.");
    modern::card(ui, true, |ui| {
        ui.label(RichText::new("Saving").font(bold(15.0)).color(ink()));
        if modern::switch(ui, *autosave, "Save the location by itself when MothDMX closes", true).clicked() {
            *autosave = !*autosave;
            rt.engine.lock().unwrap().show.settings.autosave_on_exit = *autosave;
        }
        modern::hint(ui, "When it's off, MothDMX asks before closing if something isn't saved. The same as File → Autosave location on exit.");
    });
    let mut picked = None;
    modern::card(ui, true, |ui| {
        ui.label(RichText::new("How MothDMX looks").font(bold(15.0)).color(ink()));
        let now = theme::mode();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for m in theme::Mode::ALL {
                if modern::pill(ui, m.name(), now == m).on_hover_text(m.note()).clicked() && now != m {
                    picked = Some(m);
                }
            }
        });
        modern::hint(ui, &format!("{}. Kept for this computer, whatever location is open.", now.note()));
    });
    picked
}
