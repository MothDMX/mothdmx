//! The top of the window, laid out like a Microsoft app (Windows 11 Paint, Office): a flat menu row (File, Edit, ...;
//! what is playing, the location and the DMX output on the right) over one ribbon of picture buttons with their names
//! under them, in captioned groups. Its first group switches the screen in the middle (Lights, Live, Shows, ...).
//! When the window is too narrow the groups fold up the way Office's do (`fit`): into one button that opens the
//! group, the screens last (into small buttons stacked three high). When even that doesn't fit, whole groups go under
//! a "More" button at the right end (and last the screens fold into one button), so every command can still be reached.
//!
//! The ribbon itself is shared (`card`, `Group`, `Item`): the 3D stage window has one too. Either can be made slim
//! (the arrow in its corner, Ctrl+F1 for the main one): one line of small buttons, a group folding into one button
//! that opens it when the line is full; the arrow brings the whole ribbon back. Kept per ribbon in egui's saved memory.
//!
//! Also the look of every menu: `menu_style` and the menu rows with a picture slot (`item`, `art_item`, `check`, ...).

use super::assets::{self, Art, Assets};
use super::icons::{self, Dir, Icon};
use super::modern::{self, font, ACCENT};
use super::theme::*;
use super::{App, MainView};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Painter, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle, Ui};
use std::hash::Hash;
use std::rc::Rc;

/// Background of the menu row, round the ribbon and behind the rail.
pub fn head_bg() -> Color32 {
    page()
}
/// The menu row is also the window's title bar (`titlebar.rs`): as tall as Windows' caption buttons.
pub const MENU_H: f32 = 32.0;
/// Box for the picture on a big button, and the picture on a small one.
const ICON_W: f32 = 46.0;
const ICON_H: f32 = 33.0;
const SMALL_ICON: f32 = 18.0;
/// A big button (picture and up to two lines of name); three small buttons stack in the same height.
const BIG_H: f32 = 70.0;
const ROW_H: f32 = 22.0;
const ROW_GAP: f32 = 2.0;
const CAPTION_H: f32 = 15.0;
const LABEL: f32 = 11.5;
const PAD: f32 = 5.0;
const GAP: f32 = 2.0;
/// Room for the line between two groups.
const SEP: f32 = 9.0;
/// The ribbon card: buttons, captions, margins and border.
const RIBBON_H: f32 = BIG_H + CAPTION_H + 8.0;
/// The slim ribbon card: one line of small buttons.
const SLIM_H: f32 = ROW_H + 12.0;
/// Room for the arrow that makes the ribbon slim / whole again, at its right end.
const FOLD_W: f32 = 20.0;
const DOT: Color32 = Color32::from_rgb(0xE0, 0x3A, 0x2F);
const GREEN: Color32 = Color32::from_rgb(0x2E, 0xA0, 0x5A);

/// What a ribbon button does.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cmd {
    View(MainView),
    SelectAll,
    SelectNone,
    ControlPanel,
    Stage,
    Groups,
    Submaster,
    ButtonsWindow,
    Cue,
    Go,
    Fog,
    Master,
    Blackout,
    Favorite,
    Freeze,
    Output,
    PhoneRemote,
    OpenBrowser,
    WebApi,
    OtherPrograms,
}

/// What a ribbon button's picture is.
#[derive(Clone)]
pub enum Picture {
    Art(Art),
    /// The picture mirrored left to right (Turn right from Turn left's).
    Mirror(Art),
    /// Drawn in its box (a thing in the room, from its 3D model).
    Draw(Rc<dyn Fn(&Painter, Rect)>),
}

impl Picture {
    /// Paint it fitted into `r` (faded when not `enabled`); where it went.
    fn paint(&self, ui: &Ui, assets: &mut Assets, r: Rect, enabled: bool) -> Rect {
        let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(90) };
        match self {
            Picture::Art(a) | Picture::Mirror(a) => {
                let tex = assets.art(ui.ctx(), *a);
                let shown = assets::fit_rect(r, &tex);
                let (u0, u1) = if matches!(self, Picture::Mirror(_)) { (1.0, 0.0) } else { (0.0, 1.0) };
                ui.painter().image(tex.id(), shown, Rect::from_min_max(pos2(u0, 0.0), pos2(u1, 1.0)), tint);
                shown
            }
            Picture::Draw(f) => {
                let mut p = ui.painter().clone();
                if !enabled {
                    p.set_opacity(0.35);
                }
                f(&p, r);
                r
            }
        }
    }
}

/// A ribbon button: what it does (`cmd`), its picture and name, and how it looks now.
pub struct Item<C> {
    pub cmd: C,
    pub pic: Picture,
    pub label: &'static str,
    pub tip: &'static str,
    /// The screen that shows, a window that is open, a switch that is on.
    pub on: bool,
    /// Red when on (Blackout).
    pub danger: bool,
    /// A dot on the picture: red while Super Overrides are on, green while the Auto DJ plays.
    pub dot: bool,
    pub dot_colour: Color32,
    /// Greyed out when false: `tip` says why.
    pub enabled: bool,
}

impl<C> Item<C> {
    pub fn new(cmd: C, art: Art, label: &'static str, tip: &'static str, on: bool) -> Self {
        Self::drawn(cmd, Picture::Art(art), label, tip, on)
    }

    pub fn drawn(cmd: C, pic: Picture, label: &'static str, tip: &'static str, on: bool) -> Self {
        Item { cmd, pic, label, tip, on, danger: false, dot: false, dot_colour: DOT, enabled: true }
    }

    /// Greyed out, saying why on hover.
    pub fn unless(mut self, enabled: bool, why: &'static str) -> Self {
        if !enabled {
            self.enabled = false;
            self.tip = why;
        }
        self
    }
}

fn item_of(cmd: Cmd, art: Art, label: &'static str, tip: &'static str, on: bool) -> Item<Cmd> {
    Item::new(cmd, art, label, tip, on)
}

/// Buttons that belong together, with their caption under them.
pub struct Group<C> {
    pub caption: &'static str,
    pub items: Vec<Item<C>>,
    /// How many items (from the first) are big buttons; the rest stack small beside them.
    pub big: usize,
    /// Its items switch between screens or modes: folded, it shows the one that is on (under its name).
    pub switch: bool,
}

impl<C> Group<C> {
    pub fn new(caption: &'static str, big: usize, items: Vec<Item<C>>) -> Self {
        Group { caption, items, big, switch: false }
    }

    pub fn switch(mut self) -> Self {
        self.switch = true;
        self
    }

    /// The name a folded group shows.
    fn folded_label(&self) -> &'static str {
        if self.switch {
            self.items.iter().find(|i| i.on).unwrap_or(&self.items[0]).label
        } else {
            self.caption
        }
    }
}

/// How a group is laid out: big buttons (and the rest small), all small, folded into one button, or under "More".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fold {
    Big = 0,
    Small = 1,
    Shut = 2,
    More = 3,
}

/// The order a ribbon's groups fold in when it doesn't fit: `steps` first (group index, how), then the groups in `hide`
/// go under "More" one by one, and last group `keep` (never hidden) folds into one button.
pub struct Folding {
    pub steps: Vec<(usize, Fold)>,
    pub hide: Vec<usize>,
    pub keep: usize,
}

const SCREENS: usize = 0;
const SELECT: usize = 1;
const PANELS: usize = 2;
const PLAY: usize = 3;
const OUTPUT: usize = 4;
const REMOTE: usize = 5;

/// The main ribbon folds what is used least first, the screens last (into small buttons, then one), and hides whole
/// groups under "More" in the same order (never the screens).
fn main_folding() -> Folding {
    Folding {
        steps: vec![(REMOTE, Fold::Shut), (PLAY, Fold::Shut), (PANELS, Fold::Shut), (SELECT, Fold::Shut), (OUTPUT, Fold::Shut), (SCREENS, Fold::Small)],
        hide: vec![REMOTE, PLAY, PANELS, SELECT, OUTPUT],
        keep: SCREENS,
    }
}

/// Width of the ribbon with these folds: the groups shown, the lines between them and the More button.
fn total_w(widths: &[[f32; 3]], folds: &[Fold], more_w: f32) -> f32 {
    let shown: Vec<f32> = widths.iter().zip(folds).filter(|(_, f)| **f != Fold::More).map(|(w, f)| w[*f as usize]).collect();
    let more = if folds.contains(&Fold::More) { more_w + SEP } else { 0.0 };
    shown.iter().sum::<f32>() + SEP * shown.len().saturating_sub(1) as f32 + more
}

/// How each group is laid out so the ribbon fits in `room`: `widths[g][fold]` is group g's width in each layout,
/// `more_w` the More button's.
pub fn fit(widths: &[[f32; 3]], room: f32, more_w: f32, folding: &Folding) -> Vec<Fold> {
    let mut folds = vec![Fold::Big; widths.len()];
    let steps = folding.steps.iter().copied().chain(folding.hide.iter().map(|g| (*g, Fold::More))).chain([(folding.keep, Fold::Shut)]);
    for (g, f) in steps {
        if total_w(widths, &folds, more_w) <= room {
            break;
        }
        if g < folds.len() {
            folds[g] = f;
        }
    }
    folds
}

/// The phone remote's address on this computer (None while it isn't running).
pub(super) fn web_url(app: &App) -> Option<String> {
    app.web_live.map(|p| format!("http://localhost:{p}"))
}

/// Setup at its Remote control page (the address, a code to scan, the ports).
pub fn open_remote_setup(app: &mut App) {
    app.st.setup_section = 1;
    app.w.setup.open = true;
}

fn groups(app: &App) -> Vec<Group<Cmd>> {
    let (frozen, blackout, fav, super_on, dj_on) = {
        let e = app.rt.engine.lock().unwrap();
        (e.freeze, e.blackout, e.favorite_on, e.super_on(), e.autodj.playing())
    };
    let w = &app.w;
    let view = |v: MainView, art, label, tip| item_of(Cmd::View(v), art, label, tip, app.view == v);
    let mut sup = view(
        MainView::Super,
        Art::RibbonSuper,
        "Super Overrides",
        "Take over every light at once (blackout, strobe, one colour, patterns), whatever is playing; Release goes back to the show",
    );
    // on, from any screen: the lights aren't doing what the show says
    sup.dot = super_on;
    let mut dj = view(MainView::AutoDj, Art::RibbonAutoDj, "Auto DJ", "Sound to light: it listens to the music and plays a light show to it on all your lights");
    dj.dot = dj_on;
    dj.dot_colour = GREEN;
    let mut black = item_of(Cmd::Blackout, Art::RibbonBlackout, "Blackout", "Blackout: every light off at once. Click again to bring them back.", blackout);
    black.danger = true;
    let mut phone = item_of(
        Cmd::PhoneRemote,
        Art::Remote,
        "Phone remote",
        "Control your lights from a phone or tablet on the same Wi-Fi: shows the address and a code to scan with the camera",
        false,
    );
    // green while phones can reach it
    phone.dot = app.web_live.is_some();
    phone.dot_colour = GREEN;
    let mut programs = item_of(
        Cmd::OtherPrograms,
        Art::DmxConnect,
        "Other programs",
        "Let other lighting, DJ and show programs drive MothDMX (FreeStyler-style TCP and Windows messages): ports and on / off",
        false,
    );
    programs.dot = app.tcp_live.is_some();
    programs.dot_colour = GREEN;
    vec![
        Group::new(
            "Screens",
            7,
            vec![
                view(MainView::Lights, Art::RibbonLights, "Lights", "Your lights: click them to pick which ones to control"),
                view(MainView::Live, Art::RibbonLive, "Live", "Play shows, tap scenes and override buttons, all from one screen"),
                view(MainView::Shows, Art::RibbonShows, "Shows", "Put scenes on a timeline, like tracks in music software"),
                view(MainView::Buttons, Art::RibbonButtons, "Buttons", "Override buttons: looks to put on top with one tap"),
                view(MainView::Moves, Art::RibbonMoves, "Moves", "Make moving heads dance: patterns, spreading, keep-out areas"),
                dj,
                sup,
            ],
        )
        .switch(),
        Group::new(
            "Pick lights",
            2,
            vec![
                item_of(Cmd::SelectAll, Art::RibbonSelectAll, "Select all", "Pick every light (Ctrl+click a light to add or take out just that one)", false),
                item_of(Cmd::SelectNone, Art::RibbonSelectNone, "Select none", "Let go of the picked lights", false),
            ],
        ),
        Group::new(
            "Panels",
            2,
            vec![
                item_of(Cmd::ControlPanel, Art::RibbonControl, "Control panel", "Fixture control panel: every control for the picked lights, and \"Save this look\" to make scenes", app.control.open),
                item_of(Cmd::Stage, Art::RibbonStage, "3D stage", "See your room in 3D: where each light hangs and where it points", w.stage.open),
                item_of(Cmd::Groups, Art::RibbonGroups, "Groups", "Save lights that belong together as a group, to pick them with one click", w.groups.open),
                item_of(Cmd::Submaster, Art::RibbonSubmaster, "Submasters", "Submaster faders: fade scenes in and out by hand", w.submaster.open),
                item_of(Cmd::ButtonsWindow, Art::RibbonButtons, "Button window", "The override buttons in a small window you can keep open over any screen", w.buttons.open),
            ],
        ),
        Group::new(
            "Play",
            2,
            vec![
                item_of(Cmd::Cue, Art::RibbonCue, "Cue", "The cue: scenes lined up to play one after another", w.cue.open),
                item_of(Cmd::Go, Art::RibbonGo, "Go", "Go: start the next scene in the cue (manual trigger)", false),
                item_of(Cmd::Fog, Art::QuickFog, "Fog", "Fog machine: puff or hold the fog", w.fog.open),
            ],
        ),
        Group::new(
            "Output",
            2,
            vec![
                item_of(Cmd::Master, Art::RibbonMaster, "Master", "Master brightness for every light", w.master.open),
                black,
                item_of(Cmd::Favorite, Art::RibbonFavorite, "Favourite", "Favourite: put out the look saved with Edit → Save as favorite (click again to go back)", fav),
                item_of(Cmd::Freeze, Art::RibbonFreeze, "Freeze", "Freeze: hold the output as it is now; nothing changes until you click again", frozen),
                item_of(Cmd::Output, Art::RibbonOutput, "Show output", "See the DMX values being sent to your lights", w.output.open),
            ],
        ),
        Group::new(
            "Remote",
            1,
            vec![
                phone,
                item_of(Cmd::OpenBrowser, Art::IfaceVirtual, "Open in browser", "Open the phone remote in this computer's web browser, to see what phones get", false),
                item_of(Cmd::WebApi, Art::IfaceNetwork, "Web API", "For developers: the REST and WebSocket API and its documentation, in the web browser", false),
                programs,
            ],
        ),
    ]
}

fn run(app: &mut App, ctx: &egui::Context, cmd: Cmd) {
    let flip = |s: &mut super::widgets::WinState| s.open = !s.open;
    let w = &mut app.w;
    match cmd {
        Cmd::View(v) => app.view = v,
        Cmd::SelectAll => {
            let mut e = app.rt.engine.lock().unwrap();
            e.selected = e.show.patch.iter().map(|f| f.id).collect();
        }
        Cmd::SelectNone => app.rt.engine.lock().unwrap().selected.clear(),
        Cmd::ControlPanel => app.control.open = !app.control.open,
        Cmd::Stage => flip(&mut w.stage),
        Cmd::Groups => flip(&mut w.groups),
        Cmd::Submaster => flip(&mut w.submaster),
        Cmd::ButtonsWindow => flip(&mut w.buttons),
        Cmd::Cue => flip(&mut w.cue),
        Cmd::Go => app.rt.engine.lock().unwrap().manual_trigger(),
        Cmd::Fog => flip(&mut w.fog),
        Cmd::Master => flip(&mut w.master),
        Cmd::Blackout => {
            let mut e = app.rt.engine.lock().unwrap();
            e.blackout = !e.blackout;
        }
        Cmd::Favorite => {
            let mut e = app.rt.engine.lock().unwrap();
            let on = !e.favorite_on;
            e.set_favorite(on);
        }
        Cmd::Freeze => {
            let mut e = app.rt.engine.lock().unwrap();
            e.freeze = !e.freeze;
        }
        Cmd::Output => flip(&mut w.output),
        Cmd::PhoneRemote | Cmd::OtherPrograms => open_remote_setup(app),
        Cmd::OpenBrowser | Cmd::WebApi => match web_url(app) {
            Some(url) => {
                let url = if cmd == Cmd::WebApi { format!("{url}/api") } else { url };
                app.status = format!("Opening {url} in your web browser");
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
            None => {
                open_remote_setup(app);
                app.status = "The phone remote isn't running: switch it on here, Save and start MothDMX again".into();
            }
        },
    }
}

/// The main ribbon's key in egui's memory (slim or whole).
pub const MAIN: &str = "main";

/// The menu row and the ribbon, at the top of the window.
pub fn show(app: &mut App, ctx: &egui::Context) {
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F1)) {
        set_slim(ctx, MAIN, !is_slim(ctx, MAIN));
    }
    egui::TopBottomPanel::top("menubar")
        .exact_height(MENU_H)
        .show_separator_line(false)
        .frame(egui::Frame::default().fill(head_bg()).inner_margin(egui::Margin { left: 8, right: 0, top: 0, bottom: 0 }))
        .show(ctx, |ui| menu_row(app, ui));
    egui::TopBottomPanel::top("ribbon")
        .exact_height(card_h(is_slim(ctx, MAIN)) + 8.0)
        .show_separator_line(false)
        .frame(egui::Frame::default().fill(head_bg()).inner_margin(egui::Margin { left: 6, right: 6, top: 0, bottom: 8 }))
        .show(ctx, |ui| {
            let groups = groups(app);
            if let Some(c) = card(ui, &mut app.assets, MAIN, &groups, &main_folding()) {
                run(app, ctx, c);
            }
        });
}

/// Whether ribbon `key` is slim (one line) rather than whole.
pub fn is_slim(ctx: &egui::Context, key: &str) -> bool {
    ctx.data_mut(|d| d.get_persisted::<bool>(Id::new(("ribbon-slim", key)))).unwrap_or(false)
}

pub fn set_slim(ctx: &egui::Context, key: &str, slim: bool) {
    ctx.data_mut(|d| d.insert_persisted(Id::new(("ribbon-slim", key)), slim));
}

/// How tall a ribbon's card is, whole or slim.
pub fn card_h(slim: bool) -> f32 {
    if slim {
        SLIM_H
    } else {
        RIBBON_H
    }
}

/// A ribbon on its white card, whole or slim (`key` keeps which, and keeps its buttons apart from another ribbon's);
/// returns the command clicked. Takes `card_h` of the ui's height (less when the ui is smaller).
pub fn card<C: Copy + Hash>(ui: &mut Ui, assets: &mut Assets, key: &'static str, groups: &[Group<C>], folding: &Folding) -> Option<C> {
    let slim = is_slim(ui.ctx(), key);
    egui::Frame::default()
        .fill(bg())
        .stroke(Stroke::new(1.0_f32, card_border()))
        .corner_radius(8)
        .shadow(egui::Shadow { offset: [0, 1], blur: 4, spread: 0, color: Color32::from_black_alpha(14) })
        .inner_margin(egui::Margin { left: 4, right: 4, top: 3, bottom: 3 })
        .show(ui, |ui| {
            let h = (card_h(slim) - 8.0).min(ui.available_height());
            let area = Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width(), h));
            ui.allocate_rect(area, Sense::hover());
            // the arrow that makes it slim (up, in the bottom right corner) or whole again (down, at the end of the line)
            let fold = if slim {
                Rect::from_center_size(pos2(area.right() - FOLD_W / 2.0, area.center().y), vec2(FOLD_W, ROW_H))
            } else {
                Rect::from_min_size(area.right_bottom() - vec2(FOLD_W, CAPTION_H + 1.0), vec2(FOLD_W, CAPTION_H))
            };
            let room = Rect::from_min_max(area.min, pos2(area.right() - FOLD_W - 2.0, area.bottom()));
            let cmd = if slim { line(ui, assets, key, groups, folding, room) } else { whole(ui, assets, key, groups, folding, room) };
            let resp = ui.interact(fold, Id::new(("ribbon-fold", key)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let resp = resp.on_hover_text(if slim {
                "Show the whole ribbon: big pictures with their names"
            } else {
                "Make the ribbon slim: one line of small buttons, more room below (click the arrow again to bring it back)"
            });
            if resp.hovered() {
                ui.painter().rect_filled(fold, 4.0, head_bg());
            }
            let col = if resp.hovered() { accent_dark() } else { muted() };
            icons::chevron(ui.painter(), Rect::from_center_size(fold.center(), vec2(10.0, 7.0)), if slim { Dir::Down } else { Dir::Up }, 1.5, col);
            if resp.clicked() {
                set_slim(ui.ctx(), key, !slim);
            }
            cmd
        })
        .inner
}

// ------------------------------------------------------------- menu row

fn menu_row(app: &mut App, ui: &mut Ui) {
    ui.horizontal_centered(|ui| {
        let icon = app.assets.art(ui.ctx(), Art::AppIcon);
        ui.add(egui::Image::new(&icon).fit_to_exact_size(vec2(18.0, 18.0)));
        ui.add_space(4.0);
        menu_titles(ui);
        app.menus(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // the window's own title bar: light / dark, minimise, maximise, close; the empty part moves the window
            if let Some(m) = super::titlebar::buttons(ui) {
                app.set_theme(&ui.ctx().clone(), m);
            }
            ui.add_space(10.0);
            status(app, ui);
            super::titlebar::drag_area(ui);
        });
    });
}

/// Flat menu titles (File, Edit...) that light up white on the grey menu row, like Windows 11 apps.
pub fn menu_titles(ui: &mut Ui) {
    let s = ui.style_mut();
    s.spacing.button_padding = vec2(9.0, 4.0);
    s.spacing.item_spacing.x = 2.0;
    s.text_styles.insert(egui::TextStyle::Button, font(12.5));
    let v = &mut s.visuals.widgets;
    for (w, fill) in [(&mut v.inactive, Color32::TRANSPARENT), (&mut v.hovered, bg()), (&mut v.active, bg()), (&mut v.open, bg())] {
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::NONE;
        w.corner_radius = 6.into();
        w.expansion = 0.0;
    }
}

/// A small white chip with a coloured dot (none when `dot` is transparent).
/// In a narrow window it is cut to the room the menus leave, and left out (an empty response) when there is none.
fn chip(ui: &mut Ui, dot: Color32, text: &str, max_w: f32) -> Response {
    let dw = if dot == Color32::TRANSPARENT { 0.0 } else { 14.0 };
    // keep a bit of the row free to drag the window by
    let room = ui.available_width() - dw - 18.0 - 24.0;
    if room < 36.0 {
        return ui.allocate_exact_size(vec2(0.0, 0.0), Sense::hover()).1;
    }
    let g = modern::clipped(ui, text, font(12.0), ink(), max_w.min(room));
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + dw + 18.0, 22.0), Sense::click());
    let p = ui.painter();
    p.rect(r, 11.0, if resp.hovered() { accent_soft() } else { bg() }, Stroke::new(1.0_f32, card_border()), StrokeKind::Inside);
    if dw > 0.0 {
        p.circle_filled(pos2(r.left() + 13.0, r.center().y), 4.0, dot);
    }
    p.galley(pos2(r.left() + 9.0 + dw, r.center().y - g.size().y / 2.0), g, ink());
    resp
}

/// Right side of the menu row: the DMX output, the location and what's playing (from any screen).
fn status(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 6.0;
    if let Some(text) = app.update.chip() {
        let tip = "A new version of MothDMX. Click to see what's new and update.";
        if chip(ui, accent_dark(), &text, 150.0).on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.w.update.open = true;
        }
    }
    let name = app.rt.output_name();
    let st = app.rt.output_status();
    let (dot, tip) = match &st.last_error {
        Some(err) => (DOT, format!("DMX output: {name}. It has a problem: {err}\nClick to choose the interface.")),
        None if name == "Virtual interface" => (faint(), "No DMX interface: nothing is sent to the lights. Click to choose one, or to see which one to get.".to_string()),
        None => (GREEN, format!("Sending to your lights through {name}. Click to change the interface.")),
    };
    if chip(ui, dot, &name, 170.0).on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        app.w.setup.open = true;
    }
    let loc = app.show_path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let unsaved = app.unsaved_now();
    let (dot, tip) = if app.loc_broken {
        (DOT, format!("{} couldn't be opened, so it isn't saved over. Click to see what you can do.", app.show_path.display()))
    } else if unsaved {
        (modern::CHANGED, format!("Location: {}\nNot saved yet. Click to save it.", app.show_path.display()))
    } else {
        (Color32::TRANSPARENT, format!("Location: {}\nEverything is saved.", app.show_path.display()))
    };
    let r = chip(ui, dot, &loc, 160.0).on_hover_text(tip);
    if app.loc_broken && r.clicked() {
        if let Some(b) = app.broken.as_mut() {
            b.asking = true;
        }
    }
    if unsaved && !app.loc_broken {
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.save_show();
            app.unsaved_seen = None;
        }
    }
    // the AI and AudD at work (planning a song, designing looks, recognising a song), from any screen
    let (busy, calls, tokens) = {
        let e = app.rt.engine.lock().unwrap();
        let a = &e.autodj.activity;
        (a.now.as_ref().map(|(w, _)| w.clone()), a.calls, a.tokens_in + a.tokens_out)
    };
    if busy.is_some() || calls > 0 {
        let (dot, text, tip) = match &busy {
            Some(what) => (accent_dark(), format!("AI: {what}"), format!("{what}\nClick to see what the AI and AudD do for the Auto DJ.")),
            None => (
                Color32::TRANSPARENT,
                format!("AI: {calls} call{}", if calls == 1 { "" } else { "s" }),
                format!("The AI and AudD were asked {calls} time{} this run ({tokens} tokens).\nClick to see each step: what was sent, what came back, the tokens.", if calls == 1 { "" } else { "s" }),
            ),
        };
        if busy.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        if chip(ui, dot, &text, 200.0).on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.view = MainView::AutoDj;
        }
    }
    let e = app.rt.engine.lock().unwrap();
    let mut bits: Vec<String> =
        e.show_plays.iter().filter_map(|p| e.show.timelines.get(p.index).map(|t| format!("{} {}", if p.running { "▶" } else { "■" }, t.name))).collect();
    let scenes = e.playbacks.iter().filter(|p| p.running).count();
    let buttons = e.buttons.iter().filter(|b| b.active).count();
    let super_on = e.super_on();
    drop(e);
    if scenes > 0 {
        bits.push(format!("{scenes} scene{}", if scenes == 1 { "" } else { "s" }));
    }
    if buttons > 0 {
        bits.push(format!("{buttons} button{}", if buttons == 1 { "" } else { "s" }));
    }
    if super_on {
        bits.push("super overrides on".into());
    }
    if !bits.is_empty() {
        // cut to the room the menus leave (narrow windows)
        let text = format!("Playing: {}", bits.join("  ·  "));
        ui.add(egui::Label::new(egui::RichText::new(&text).size(12.0).color(accent_dark())).truncate()).on_hover_text(text);
    }
}

// ------------------------------------------------------------- ribbon

fn text_w(ui: &Ui, s: &str, size: f32) -> f32 {
    ui.fonts(|f| f.layout_no_wrap(s.to_string(), font(size), ink()).size().x)
}

/// A big button's name on one line, or two when it is long (split at the space that gives the shortest lines).
fn lines(ui: &Ui, label: &str) -> Vec<String> {
    if text_w(ui, label, LABEL) <= 58.0 || !label.contains(' ') {
        return vec![label.to_string()];
    }
    let best = label
        .match_indices(' ')
        .map(|(i, _)| (i, text_w(ui, &label[..i], LABEL).max(text_w(ui, &label[i + 1..], LABEL))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
        .unwrap_or(0);
    vec![label[..best].to_string(), label[best + 1..].to_string()]
}

fn big_w(ui: &Ui, label: &str) -> f32 {
    let text = lines(ui, label).iter().map(|l| text_w(ui, l, LABEL)).fold(0.0, f32::max);
    (text.max(ICON_W) + 14.0).max(52.0)
}

fn small_w(ui: &Ui, label: &str) -> f32 {
    6.0 + SMALL_ICON + 6.0 + text_w(ui, label, 12.0) + 10.0
}

fn columns_w<C>(ui: &Ui, items: &[Item<C>]) -> f32 {
    items.chunks(3).map(|c| c.iter().map(|i| small_w(ui, i.label)).fold(0.0, f32::max) + GAP).sum()
}

/// Width of what is inside a group (without its padding).
fn content_w<C>(ui: &Ui, g: &Group<C>, fold: Fold) -> f32 {
    let big = g.big.min(g.items.len());
    match fold {
        Fold::Big => g.items[..big].iter().map(|i| big_w(ui, i.label) + GAP).sum::<f32>() + columns_w(ui, &g.items[big..]) - GAP,
        Fold::Small => columns_w(ui, &g.items) - GAP,
        Fold::Shut => big_w(ui, g.folded_label()),
        Fold::More => 0.0,
    }
}

fn group_w<C>(ui: &Ui, g: &Group<C>, fold: Fold) -> f32 {
    let caption = if fold == Fold::Shut { 0.0 } else { text_w(ui, g.caption, 11.0) + 10.0 };
    content_w(ui, g, fold).max(caption) + 2.0 * PAD
}

fn sep_line(ui: &Ui, area: Rect, x: f32, inset: f32) {
    let sx = (x + SEP / 2.0).round() + 0.5;
    ui.painter().line_segment([pos2(sx, area.top() + inset), pos2(sx, area.bottom() - inset)], Stroke::new(1.0_f32, card_border()));
}

/// The whole ribbon in `area`: groups of big buttons with their captions, folding when it doesn't fit.
fn whole<C: Copy + Hash>(ui: &mut Ui, assets: &mut Assets, key: &str, groups: &[Group<C>], folding: &Folding, area: Rect) -> Option<C> {
    let widths: Vec<[f32; 3]> = groups.iter().map(|g| [Fold::Big, Fold::Small, Fold::Shut].map(|f| group_w(ui, g, f))).collect();
    let more_w = big_w(ui, "More");
    let folds = fit(&widths, area.width(), more_w, folding);
    let mut x = area.left();
    let mut cmd = None;
    for (gi, g) in groups.iter().enumerate() {
        if folds[gi] == Fold::More {
            continue;
        }
        if x > area.left() {
            sep_line(ui, area, x, 8.0);
            x += SEP;
        }
        let w = widths[gi][folds[gi] as usize];
        let r = Rect::from_min_size(pos2(x, area.top()), vec2(w, area.height()));
        if let Some(c) = group(ui, assets, key, gi, g, folds[gi], r) {
            cmd = Some(c);
        }
        x += w;
    }
    let hidden: Vec<&Group<C>> = groups.iter().enumerate().filter(|(gi, _)| folds[*gi] == Fold::More).map(|(_, g)| g).collect();
    if !hidden.is_empty() {
        sep_line(ui, area, x, 8.0);
        x += SEP;
        let br = Rect::from_min_size(pos2(x, area.top() + 1.0), vec2(more_w, BIG_H));
        if let Some(c) = more(ui, assets, key, &hidden, br, false) {
            cmd = Some(c);
        }
    }
    cmd
}

/// Width of a group on the slim ribbon: its buttons in a line, or one button that opens it.
fn line_w<C>(ui: &Ui, g: &Group<C>, fold: Fold) -> f32 {
    let inner = match fold {
        Fold::Big | Fold::Small => g.items.iter().map(|i| small_w(ui, i.label) + GAP).sum::<f32>() - GAP,
        Fold::Shut => small_w(ui, g.folded_label()) + 12.0,
        Fold::More => return 0.0,
    };
    inner + 2.0 * GAP
}

/// The slim ribbon in `area`: one line of small buttons; groups that don't fit fold into one button each, then go
/// under "More".
fn line<C: Copy + Hash>(ui: &mut Ui, assets: &mut Assets, key: &str, groups: &[Group<C>], folding: &Folding, area: Rect) -> Option<C> {
    let widths: Vec<[f32; 3]> = groups.iter().map(|g| [Fold::Big, Fold::Big, Fold::Shut].map(|f| line_w(ui, g, f))).collect();
    let more_w = small_w(ui, "More") + 12.0;
    let folds = fit(&widths, area.width(), more_w, folding);
    let top = area.center().y - ROW_H / 2.0;
    let mut x = area.left();
    let mut cmd = None;
    for (gi, g) in groups.iter().enumerate() {
        if folds[gi] == Fold::More {
            continue;
        }
        if x > area.left() {
            sep_line(ui, area, x, 3.0);
            x += SEP;
        }
        let w = widths[gi][folds[gi] as usize];
        let mut bx = x + GAP;
        if folds[gi] == Fold::Shut {
            let r = Rect::from_min_size(pos2(bx, top), vec2(w - 2.0 * GAP, ROW_H));
            if let Some(c) = shut(ui, assets, key, gi, g, r, true) {
                cmd = Some(c);
            }
        } else {
            for it in &g.items {
                let iw = small_w(ui, it.label);
                if small_button(ui, assets, Id::new((key, "ribbon", it.cmd)), Rect::from_min_size(pos2(bx, top), vec2(iw, ROW_H)), it).clicked() {
                    cmd = Some(it.cmd);
                }
                bx += iw + GAP;
            }
        }
        x += w;
    }
    let hidden: Vec<&Group<C>> = groups.iter().enumerate().filter(|(gi, _)| folds[*gi] == Fold::More).map(|(_, g)| g).collect();
    if !hidden.is_empty() {
        sep_line(ui, area, x, 3.0);
        x += SEP;
        if let Some(c) = more(ui, assets, key, &hidden, Rect::from_min_size(pos2(x, top), vec2(more_w, ROW_H)), true) {
            cmd = Some(c);
        }
    }
    cmd
}

/// The look of a button standing for several items: on while one of them is (`any_on`), red while Blackout is on in
/// it, a dot while one has one.
fn summary<C: Copy>(items: &[&Item<C>], pic: Picture, label: &'static str, any_on: bool) -> Item<C> {
    let lit = items.iter().find(|i| i.dot);
    Item {
        on: any_on && items.iter().any(|i| i.on),
        danger: items.iter().any(|i| i.on && i.danger),
        dot: lit.is_some(),
        dot_colour: lit.map_or(DOT, |i| i.dot_colour),
        ..Item::drawn(items[0].cmd, pic, label, "", false)
    }
}

/// Menu rows for ribbon items (a folded group's menu, or a menu row's menu built from the ribbon's items): each with its
/// picture, framed while on, greyed out when it can't be used.
pub fn menu_rows<C: Copy>(ui: &mut Ui, assets: &mut Assets, items: &[Item<C>], cmd: &mut Option<C>) {
    for it in items {
        let tex = match &it.pic {
            Picture::Art(a) | Picture::Mirror(a) => Some(assets.art(ui.ctx(), *a)),
            Picture::Draw(_) => None,
        };
        let pic = match (&it.pic, &tex) {
            (Picture::Mirror(_), Some(t)) => Pic::Mirror(t),
            (_, Some(t)) => Pic::Art(t),
            (Picture::Draw(f), None) => Pic::Draw(&**f),
            _ => Pic::None,
        };
        let resp = ui.add_enabled_ui(it.enabled, |ui| row(ui, pic, it.label, it.on)).inner;
        let resp = if it.enabled { resp.on_hover_text(it.tip) } else { resp.on_disabled_hover_text(it.tip) };
        if resp.clicked() {
            *cmd = Some(it.cmd);
        }
    }
}

/// "More" at the right end when the ribbon is too narrow for every group: a menu of the groups that didn't fit, under
/// their names. `small`: a small button (the slim ribbon) in `r`.
fn more<C: Copy + Hash>(ui: &mut Ui, assets: &mut Assets, key: &str, hidden: &[&Group<C>], r: Rect, small: bool) -> Option<C> {
    let all: Vec<&Item<C>> = hidden.iter().flat_map(|g| g.items.iter()).collect();
    let shown = summary(&all, Picture::Art(Art::AppIcon), "More", true);
    let id = Id::new((key, "ribbon-more"));
    let resp = if small { drop_button(ui, assets, id, r, &shown, None) } else { big_button(ui, assets, id, r, None, &["More".to_string()], &shown, true) };
    let names: Vec<&str> = hidden.iter().map(|g| g.caption).collect();
    let resp = resp.on_hover_text(format!("Too narrow for these: {}", names.join(", ")));
    let pop = Id::new((key, "ribbon-more-pop"));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(pop));
    }
    let mut cmd = None;
    egui::popup_below_widget(ui, pop, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        menu_style(ui);
        ui.set_min_width(200.0);
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
            for (k, g) in hidden.iter().enumerate() {
                if k > 0 {
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new(g.caption).font(bold(11.5)).color(muted()));
                });
                menu_rows(ui, assets, &g.items, &mut cmd);
            }
        });
    });
    cmd
}

/// A group folded into one button in `r` (big, or `small` on the slim ribbon) that opens a menu of its items. A
/// switch group shows the item that is on, the others their first picture, lit while something in them is on.
fn shut<C: Copy + Hash>(ui: &mut Ui, assets: &mut Assets, key: &str, gi: usize, g: &Group<C>, r: Rect, small: bool) -> Option<C> {
    let first = if g.switch { g.items.iter().find(|i| i.on).unwrap_or(&g.items[0]) } else { &g.items[0] };
    let label = g.folded_label();
    let mut shown = summary(&g.items.iter().collect::<Vec<_>>(), first.pic.clone(), label, !g.switch);
    shown.cmd = first.cmd;
    let id = Id::new((key, "ribbon-shut", gi));
    let resp = if small {
        drop_button(ui, assets, id, r, &shown, Some(&first.pic))
    } else {
        big_button(ui, assets, id, r, Some(&first.pic), &lines(ui, label), &shown, true)
    };
    let names: Vec<&str> = g.items.iter().map(|i| i.label).collect();
    let resp = resp.on_hover_text(format!("{}: {}", g.caption, names.join(", ")));
    let pop = Id::new((key, "ribbon-pop", gi));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(pop));
    }
    let mut cmd = None;
    egui::popup_below_widget(ui, pop, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        menu_style(ui);
        ui.set_min_width(190.0);
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| menu_rows(ui, assets, &g.items, &mut cmd));
    });
    cmd
}

/// Draw one group in `r`; the command of the button that was clicked.
fn group<C: Copy + Hash>(ui: &mut Ui, assets: &mut Assets, key: &str, gi: usize, g: &Group<C>, fold: Fold, r: Rect) -> Option<C> {
    if fold != Fold::Shut {
        // a folded group's button says its name already
        ui.painter().text(pos2(r.center().x, r.bottom() - CAPTION_H / 2.0 - 1.0), Align2::CENTER_CENTER, g.caption, font(11.0), muted());
    }
    let top = r.top() + 1.0;
    let cw = content_w(ui, g, fold);
    // centred under a caption that is wider than the buttons
    let mut x = r.left() + PAD + ((r.width() - 2.0 * PAD - cw) / 2.0).max(0.0);
    let mut cmd = None;
    let (big, small): (&[Item<C>], &[Item<C>]) = match fold {
        Fold::Big => (&g.items[..g.big.min(g.items.len())], &g.items[g.big.min(g.items.len())..]),
        Fold::Small => (&[], &g.items),
        Fold::Shut => return shut(ui, assets, key, gi, g, Rect::from_min_size(pos2(x, top), vec2(cw, BIG_H)), false),
        Fold::More => return None,
    };
    for it in big {
        let w = big_w(ui, it.label);
        let br = Rect::from_min_size(pos2(x, top), vec2(w, BIG_H));
        if big_button(ui, assets, Id::new((key, "ribbon", it.cmd)), br, Some(&it.pic), &lines(ui, it.label), it, false).clicked() {
            cmd = Some(it.cmd);
        }
        x += w + GAP;
    }
    for col in small.chunks(3) {
        let w = col.iter().map(|i| small_w(ui, i.label)).fold(0.0, f32::max);
        for (k, it) in col.iter().enumerate() {
            let rr = Rect::from_min_size(pos2(x, top + k as f32 * (ROW_H + ROW_GAP)), vec2(w, ROW_H));
            if small_button(ui, assets, Id::new((key, "ribbon", it.cmd)), rr, it).clicked() {
                cmd = Some(it.cmd);
            }
        }
        x += w + GAP;
    }
    cmd
}

/// The background of a ribbon button for its state; the colour for its name.
fn paint_state<C>(ui: &Ui, r: Rect, resp: &Response, it: &Item<C>, radius: f32) -> Color32 {
    let p = ui.painter();
    if !it.enabled {
        return faint();
    }
    let (hov, down) = (resp.hovered(), resp.is_pointer_button_down_on());
    if it.on && it.danger {
        p.rect(r, radius, themed(Color32::from_rgb(0xFD, 0xE4, 0xE1)), Stroke::new(1.0_f32, RED), StrokeKind::Inside);
        return themed(RED);
    }
    if it.on {
        p.rect(r, radius, if hov { accent_press() } else { accent_soft() }, Stroke::new(1.0_f32, ACCENT), StrokeKind::Inside);
    } else if down {
        p.rect_filled(r, radius, track());
    } else if hov {
        p.rect_filled(r, radius, head_bg());
    }
    ink()
}

/// The response of a button in `r`: clickable with its tip when enabled, else only its reason on hover.
fn button_resp<C>(ui: &mut Ui, id: Id, r: Rect, it: &Item<C>) -> Response {
    if it.enabled {
        let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if it.tip.is_empty() {
            resp
        } else {
            resp.on_hover_text(it.tip)
        }
    } else {
        ui.interact(r, id, Sense::hover()).on_hover_text(it.tip)
    }
}

/// Picture with its name under it (`chevron`: a ▾ under the name, for a folded group; no picture: three dots, for
/// More).
#[allow(clippy::too_many_arguments)]
fn big_button<C>(ui: &mut Ui, assets: &mut Assets, id: Id, r: Rect, pic: Option<&Picture>, lines: &[String], it: &Item<C>, chevron: bool) -> Response {
    let resp = button_resp(ui, id, r, it);
    let col = paint_state(ui, r, &resp, it, 6.0);
    let icon = Rect::from_center_size(pos2(r.center().x, r.top() + 4.0 + ICON_H / 2.0), vec2(ICON_W.min(r.width() - 8.0), ICON_H));
    let shown = match pic {
        Some(pic) => pic.paint(ui, assets, icon, it.enabled),
        None => {
            for k in -1..=1 {
                ui.painter().circle_filled(icon.center() + vec2(k as f32 * 11.0, 0.0), 3.6, col);
            }
            Rect::from_center_size(icon.center(), vec2(30.0, 14.0))
        }
    };
    let p = ui.painter();
    let mut y = icon.bottom() + 3.0;
    for l in lines {
        p.text(pos2(r.center().x, y), Align2::CENTER_TOP, l, font(LABEL), col);
        y += 14.0;
    }
    if chevron {
        icons::chevron(p, Rect::from_center_size(pos2(r.center().x, y + 5.0), vec2(9.0, 6.0)), Dir::Down, 1.4, muted());
    }
    if it.dot {
        p.circle(shown.right_top() + vec2(1.0, 2.0), 5.0, it.dot_colour, Stroke::new(1.5_f32, bg()));
    }
    resp
}

/// Small picture with the name beside it (three stack in a column).
fn small_button<C>(ui: &mut Ui, assets: &mut Assets, id: Id, r: Rect, it: &Item<C>) -> Response {
    let resp = button_resp(ui, id, r, it);
    let col = paint_state(ui, r, &resp, it, 4.0);
    let icon = Rect::from_center_size(pos2(r.left() + 6.0 + SMALL_ICON / 2.0, r.center().y), vec2(SMALL_ICON + 2.0, SMALL_ICON));
    let shown = it.pic.paint(ui, assets, icon, it.enabled);
    ui.painter().text(pos2(icon.right() + 6.0, r.center().y), Align2::LEFT_CENTER, it.label, font(12.0), col);
    if it.dot {
        ui.painter().circle(shown.right_top(), 4.0, it.dot_colour, Stroke::new(1.0_f32, bg()));
    }
    resp
}

/// A small button that opens a menu: picture (three dots without one), name and ▾.
fn drop_button<C>(ui: &mut Ui, assets: &mut Assets, id: Id, r: Rect, it: &Item<C>, pic: Option<&Picture>) -> Response {
    let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let col = paint_state(ui, r, &resp, it, 4.0);
    let icon = Rect::from_center_size(pos2(r.left() + 6.0 + SMALL_ICON / 2.0, r.center().y), vec2(SMALL_ICON + 2.0, SMALL_ICON));
    let shown = match pic {
        Some(pic) => pic.paint(ui, assets, icon, true),
        None => {
            for k in -1..=1 {
                ui.painter().circle_filled(icon.center() + vec2(k as f32 * 5.0, 0.0), 2.0, col);
            }
            icon
        }
    };
    let p = ui.painter();
    p.text(pos2(icon.right() + 6.0, r.center().y), Align2::LEFT_CENTER, it.label, font(12.0), col);
    icons::chevron(p, Rect::from_center_size(pos2(r.right() - 9.0, r.center().y + 1.0), vec2(8.0, 5.0)), Dir::Down, 1.3, muted());
    if it.dot {
        p.circle(shown.right_top(), 4.0, it.dot_colour, Stroke::new(1.0_f32, bg()));
    }
    resp
}

// ------------------------------------------------------------- menus

/// The look of a menu's contents: roomy rows that light up pale blue. Call it first in every menu (and submenu).
pub fn menu_style(ui: &mut Ui) {
    let s = ui.style_mut();
    s.spacing.button_padding = vec2(32.0, 5.0);
    s.spacing.item_spacing = vec2(6.0, 1.0);
    s.text_styles.insert(egui::TextStyle::Button, font(12.5));
    s.text_styles.insert(egui::TextStyle::Body, font(12.5));
    let v = &mut s.visuals.widgets;
    for w in [&mut v.inactive, &mut v.hovered, &mut v.active, &mut v.open] {
        w.corner_radius = 5.into();
        w.bg_stroke = Stroke::NONE;
        w.expansion = 0.0;
    }
    v.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.hovered.weak_bg_fill = accent_soft();
    v.active.weak_bg_fill = accent_press();
    v.open.weak_bg_fill = accent_soft();
}

/// What sits in a menu row's picture slot.
#[derive(Clone, Copy)]
pub enum Pic<'a> {
    None,
    Art(&'a TextureHandle),
    /// The picture mirrored left to right.
    Mirror(&'a TextureHandle),
    Icon(Icon),
    Draw(&'a dyn Fn(&Painter, Rect)),
}

/// A menu row: a picture in a slot on the left (a tick when `on` and there is no picture; with a picture, `on` frames
/// it), then the text. Greyed out when the ui is disabled.
pub fn row(ui: &mut Ui, pic: Pic, text: &str, on: bool) -> Response {
    let enabled = ui.is_enabled();
    let tw = text_w(ui, text, 12.5);
    let resp = ui.allocate_response(vec2(tw + 48.0, 26.0), if enabled { Sense::click() } else { Sense::hover() });
    let r = resp.rect;
    let p = ui.painter();
    if enabled && resp.is_pointer_button_down_on() {
        p.rect_filled(r, 5.0, accent_press());
    } else if enabled && resp.hovered() {
        p.rect_filled(r, 5.0, accent_soft());
    }
    let slot = Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), vec2(18.0, 18.0));
    let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(90) };
    if on && !matches!(pic, Pic::None) {
        p.rect(slot.expand(3.0), 4.0, accent_soft(), Stroke::new(1.0_f32, ACCENT), StrokeKind::Inside);
    }
    match pic {
        Pic::Art(t) => {
            p.image(t.id(), super::assets::fit_rect(slot, t), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        }
        Pic::Mirror(t) => {
            p.image(t.id(), super::assets::fit_rect(slot, t), Rect::from_min_max(pos2(1.0, 0.0), pos2(0.0, 1.0)), tint);
        }
        Pic::Draw(f) => {
            let mut q = p.clone();
            if !enabled {
                q.set_opacity(0.35);
            }
            f(&q, slot.expand(2.0));
        }
        Pic::Icon(i) => icons::draw(p, slot.shrink(1.0), i, enabled),
        Pic::None if on => modern::tick(p, slot.center(), 12.0, if enabled { accent_dark() } else { faint() }),
        Pic::None => {}
    }
    p.text(pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, text, font(12.5), if enabled { ink() } else { faint() });
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A plain menu row (text lined up with the rows that have a picture).
pub fn item(ui: &mut Ui, text: &str) -> Response {
    row(ui, Pic::None, text, false)
}

/// A menu row with one of MothDMX's pictures.
pub fn art_item(ui: &mut Ui, assets: &mut Assets, art: Art, text: &str) -> Response {
    art_check(ui, assets, art, false, text)
}

/// A menu row with a picture that is framed while `on` (an open window, a switch that is on).
pub fn art_check(ui: &mut Ui, assets: &mut Assets, art: Art, on: bool, text: &str) -> Response {
    let tex = assets.art(&ui.ctx().clone(), art);
    row(ui, Pic::Art(&tex), text, on)
}

/// A menu row with one of the drawn icons.
pub fn icon_item(ui: &mut Ui, icon: Icon, text: &str) -> Response {
    row(ui, Pic::Icon(icon), text, false)
}

/// A menu row with a tick while `on`.
pub fn check(ui: &mut Ui, on: bool, text: &str) -> Response {
    row(ui, Pic::None, text, on)
}

/// Grey text in a menu (what something is set to).
pub fn note(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(34.0);
        ui.label(egui::RichText::new(text).size(11.5).color(muted()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit_main(widths: &[[f32; 3]], room: f32, more_w: f32) -> Vec<Fold> {
        fit(widths, room, more_w, &main_folding())
    }

    /// Everything stays big while it fits; then the groups fold one by one in `STEPS` order, the screens last; then
    /// whole groups go under More (`HIDE`) and last the screens fold into one button.
    #[test]
    fn groups_fold_in_order_when_the_ribbon_does_not_fit() {
        use Fold::*;
        // [big, small, shut] for screens, select, panels, play, output, remote
        let w = [[340.0, 230.0, 80.0], [110.0, 100.0, 70.0], [240.0, 250.0, 70.0], [230.0, 260.0, 60.0], [235.0, 240.0, 70.0], [200.0, 210.0, 70.0]];
        let more = 50.0;
        let all_big: f32 = w.iter().map(|g| g[0]).sum::<f32>() + 5.0 * SEP;
        assert_eq!(fit_main(&w, all_big, more), vec![Big; 6]);
        assert_eq!(fit_main(&w, all_big - 1.0, more), vec![Big, Big, Big, Big, Big, Shut], "the remote folds first");
        assert_eq!(fit_main(&w, all_big - 200.0, more), vec![Big, Big, Big, Shut, Big, Shut], "then play");
        // every group folded, the screens small: 230 + 5 * 70 + 5 * SEP
        let folded = 230.0 + 70.0 + 70.0 + 60.0 + 70.0 + 70.0 + 5.0 * SEP;
        assert_eq!(fit_main(&w, folded, more), vec![Small, Shut, Shut, Shut, Shut, Shut]);
        let hidden = fit_main(&w, folded - 1.0, more);
        assert_eq!(hidden, vec![Small, Shut, Shut, Shut, Shut, More], "then the remote goes under More");
        assert!(total_w(&w, &hidden, more) <= folded - 1.0);
        let tiny = fit_main(&w, 100.0, more);
        assert_eq!(tiny, vec![Shut, More, More, More, More, More], "the screens are never hidden");
        assert_eq!(total_w(&w, &tiny, more), 80.0 + SEP + more, "the screens' button and More are all that is left");
    }
}
