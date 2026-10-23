//! Add lights: find a light in the fixture library (your own fixtures first), say how many there are and where they
//! go on the DMX line, and look after the lights you have (address, options, remove).
//!
//! Three cards, side by side when the window is wide and stacked when it is narrow: 1 Find your light, 2 How many and
//! where, 3 Your lights.

use super::super::assets::Art;
use super::super::modern::{self as m, ACCENT, ACCENT_DEEP};
use super::*;
use eframe::egui::TextureHandle;
use mothdmx_core::autodj::Role;
use mothdmx_core::custom;
use mothdmx_core::show::Show;
use std::path::Path;

/// Gap between the cards.
const GAP: f32 = 12.0;
/// Green of a done step (the same as `modern::workflow`).
const DONE: Color32 = Color32::from_rgb(0x2E, 0xA0, 0x5A);

/// What the cards ask the window to do once they are drawn.
#[derive(Default)]
struct Out {
    open_creator: bool,
    open_map: bool,
    close: bool,
    status: Option<String>,
}

/// One brand in the library list: its name as shown, the library indices of its lights, and whether it is the user's
/// own fixtures (made with the Fixture Creator).
struct Brand {
    key: String,
    name: String,
    items: Vec<usize>,
    mine: bool,
}

/// Everything the cards work on.
struct Cx<'a> {
    s: &'a mut WindowStates,
    lib: &'a [FixtureDef],
    assets: &'a mut assets::Assets,
    e: &'a mut Engine,
    out: Out,
    /// A light was just added: scroll "Your lights" to it.
    scroll_to_new: bool,
    /// A light was just picked in the library: scroll to "How many and where" (it is below the list when the window is
    /// narrow).
    picked_now: bool,
}

pub(super) fn addfix(app: &mut App, ctx: &egui::Context) {
    let focus_id = Id::new("addfix-search-focused");
    if !app.w.addfix.open {
        ctx.data_mut(|d| d.remove::<bool>(focus_id));
        return;
    }
    let custom_dir = app.custom_dir();
    let brands = brands(&app.library, &custom_dir);
    let mut st = app.w.addfix;
    let mut guard = app.rt.engine.lock().unwrap();
    let mut cx = Cx { s: &mut app.st, lib: &app.library, assets: &mut app.assets, e: &mut *guard, out: Out::default(), scroll_to_new: false, picked_now: false };
    w::tool_window_resizable(ctx, "addfix", "Add lights", &mut st, vec2(1200.0, 760.0), vec2(560.0, 480.0), vec2(0.0, 0.0), |_| {}, |ui| {
        body(ui, &mut cx, &brands);
    });
    if cx.scroll_to_new {
        ctx.data_mut(|d| d.insert_temp(Id::new("addfix-scroll-new"), true));
    }
    let out = std::mem::take(&mut cx.out);
    drop(cx);
    drop(guard);
    app.w.addfix = st;
    if out.close {
        app.w.addfix.open = false;
    }
    if out.open_creator {
        app.w.creator.open = true;
    }
    if out.open_map {
        app.w.dmxmap.open = true;
    }
    if let Some(msg) = out.status {
        app.status = msg;
    }
}

/// The library by brand, the user's own fixtures first, then the brands A to Z.
fn brands(lib: &[FixtureDef], custom_dir: &Path) -> Vec<Brand> {
    let mut out: Vec<Brand> = Vec::new();
    for (i, d) in lib.iter().enumerate() {
        let mine = custom::is_custom(d, custom_dir);
        let shown = d.manufacturer.trim();
        let key = if mine {
            custom::FOLDER.to_string()
        } else if shown.is_empty() {
            "OTHER".into()
        } else {
            shown.to_uppercase()
        };
        match out.iter_mut().find(|b| b.key == key) {
            Some(b) => b.items.push(i),
            None => {
                let name = if mine {
                    "My own fixtures".to_string()
                } else if shown.is_empty() {
                    "Other".to_string()
                } else {
                    nice_brand(shown)
                };
                out.push(Brand { key, name, items: vec![i], mine });
            }
        }
    }
    out.sort_by(|a, b| (!a.mine, &a.key).cmp(&(!b.mine, &b.key)));
    out
}

fn body(ui: &mut Ui, cx: &mut Cx, brands: &[Brand]) {
    let whole = ui.max_rect();
    let footer_h = 52.0;
    let area = Rect::from_min_max(whole.min, pos2(whole.right(), whole.bottom() - footer_h));
    // cards sit on the page colour; the window's bottom corners stay round
    ui.painter().rect_filled(whole, egui::CornerRadius { nw: 0, ne: 0, sw: 9, se: 9 }, page());
    let inner = area.shrink(GAP);
    let wdt = inner.width();
    let col = |x0: f32, x1: f32| Rect::from_min_max(pos2(x0, inner.top()), pos2(x1, inner.bottom()));
    if wdt >= 1060.0 {
        // 1 | 2 | 3 side by side
        let w1 = ((wdt - 2.0 * GAP) * 0.36).floor();
        let w2 = ((wdt - 2.0 * GAP - w1) / 2.0).floor();
        let c1 = col(inner.left(), inner.left() + w1);
        let c2 = col(c1.right() + GAP, c1.right() + GAP + w2);
        let c3 = col(c2.right() + GAP, inner.right());
        column(ui, c1, |ui| find_card(ui, cx, brands, Some(c1.bottom())));
        scroll_column(ui, c2, "addfix-c2", |ui| setup_card(ui, cx));
        scroll_column(ui, c3, "addfix-c3", |ui| lights_card(ui, cx));
    } else if wdt >= 700.0 {
        // 1 | 2 over 3
        let w1 = ((wdt - GAP) * 0.45).floor();
        let c1 = col(inner.left(), inner.left() + w1);
        let c2 = col(c1.right() + GAP, inner.right());
        column(ui, c1, |ui| find_card(ui, cx, brands, Some(c1.bottom())));
        scroll_column(ui, c2, "addfix-c2", |ui| {
            setup_card(ui, cx);
            ui.add_space(GAP);
            lights_card(ui, cx);
        });
    } else {
        scroll_column(ui, inner, "addfix-one", |ui| {
            find_card(ui, cx, brands, None);
            ui.add_space(GAP);
            setup_card(ui, cx);
            ui.add_space(GAP);
            lights_card(ui, cx);
        });
    }
    footer(ui, cx, Rect::from_min_max(pos2(whole.left(), area.bottom()), whole.max));
}

fn column(ui: &mut Ui, r: Rect, add: impl FnOnce(&mut Ui)) {
    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
    cui.spacing_mut().item_spacing = vec2(8.0, 8.0);
    add(&mut cui);
}

fn scroll_column(ui: &mut Ui, r: Rect, id: &str, add: impl FnOnce(&mut Ui)) {
    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(&mut cui, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        // room for the shadow and the scroll bar
        ui.set_width(ui.available_width() - 6.0);
        add(ui);
        ui.add_space(4.0);
    });
}

/// The bar at the bottom: how many lights and channels, and Done.
fn footer(ui: &mut Ui, cx: &mut Cx, r: Rect) {
    let p = ui.painter();
    p.rect_filled(r, egui::CornerRadius { nw: 0, ne: 0, sw: 9, se: 9 }, bg());
    p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0_f32, bar_line()));
    let n = cx.e.show.patch.len();
    let used: usize = cx.e.show.patch.iter().map(|f| cx.e.show.def_of(f).channel_count()).sum();
    let text = match n {
        0 => "You have no lights yet. Find yours on the left and add it.".to_string(),
        1 => format!("You have 1 light. It uses {used} DMX channels."),
        _ => format!("You have {n} lights. They use {used} DMX channels."),
    };
    p.text(pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, text, m::font(12.5), muted());
    let br = Rect::from_min_size(pos2(r.right() - 18.0 - 96.0, r.center().y - 16.0), vec2(96.0, 32.0));
    let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(br).layout(egui::Layout::right_to_left(egui::Align::Center)));
    if m::action(&mut bui, "Done", true).on_hover_text("Close this window. Your lights are on the Lights screen.").clicked() {
        cx.out.close = true;
    }
}

// ------------------------------------------------------------------ 1 Find your light

fn find_card(ui: &mut Ui, cx: &mut Cx, brands: &[Brand], bottom: Option<f32>) {
    let ctx = ui.ctx().clone();
    let library_pic = cx.assets.art(&ctx, Art::FixtureLibrary);
    let make_pic = cx.assets.art(&ctx, Art::MakeFixture);
    let picked = cx.s.lib_sel.is_some();
    let total = cx.lib.len();
    m::card(ui, true, |ui| {
        // a short window keeps the header to the title, so the list has room
        let short = bottom.is_some_and(|b| b - ui.max_rect().top() < 560.0);
        ui.horizontal(|ui| {
            if !short {
                picture(ui, &library_pic, vec2(64.0, 56.0));
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                step_title(ui, 1, "Find your light", picked);
                if !short {
                    m::hint(ui, &format!("{total} lights in the fixture library, your own ones first. Click yours to pick it."));
                }
            });
        });
        // the search box, big
        let focus_id = Id::new("addfix-search-focused");
        let full_w = ui.available_width();
        let resp = ui.add_sized(
            vec2(full_w, 36.0),
            egui::TextEdit::singleline(&mut cx.s.search)
                .hint_text("Type the brand or model, e.g. 'par' or 'Stairville'")
                .font(m::font(14.0))
                .margin(egui::Margin { left: 10, right: 34, top: 8, bottom: 8 }),
        );
        if !cx.s.search.is_empty() {
            // a round × inside the box clears it
            let c = pos2(resp.rect.right() - 18.0, resp.rect.center().y);
            let xr = Rect::from_center_size(c, vec2(22.0, 22.0));
            let x = ui.interact(xr, Id::new("addfix-clear"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Clear the search");
            ui.painter().circle_filled(c, 10.0, if x.hovered() { accent_soft() } else { track() });
            icons::cross(ui.painter(), Rect::from_center_size(c, vec2(9.0, 9.0)), 1.5, if x.hovered() { accent_dark() } else { muted() });
            if x.clicked() {
                cx.s.search.clear();
            }
        }
        if !ui.ctx().data(|d| d.get_temp::<bool>(focus_id).unwrap_or(false)) {
            resp.request_focus();
            ui.ctx().data_mut(|d| d.insert_temp(focus_id, true));
        }
        let words: Vec<String> = cx.s.search.to_lowercase().split_whitespace().map(str::to_string).collect();
        let searching = !words.is_empty();
        let found: Vec<(&Brand, Vec<usize>)> = brands
            .iter()
            .filter_map(|b| {
                let items: Vec<usize> = if searching {
                    b.items
                        .iter()
                        .copied()
                        .filter(|&i| {
                            let name = format!("{} {}", b.name, cx.lib[i].display_name()).to_lowercase();
                            words.iter().all(|w| name.contains(w.as_str()))
                        })
                        .collect()
                } else {
                    b.items.clone()
                };
                (!items.is_empty()).then_some((b, items))
            })
            .collect();
        if searching {
            let n: usize = found.iter().map(|(_, v)| v.len()).sum();
            let note = match n {
                0 => String::new(),
                1 => "1 light matches".to_string(),
                _ => format!("{n} lights match"),
            };
            if !note.is_empty() {
                ui.label(egui::RichText::new(note).size(12.0).color(muted()));
            }
        }
        // the list fills the card down to "Make your own"
        let bottom_h = 64.0;
        let list_h = match bottom {
            Some(b) => (b - ui.cursor().top() - bottom_h - 12.0 - 2.0 * 8.0 - 2.0).max(140.0),
            None => 360.0,
        };
        egui::ScrollArea::vertical().id_salt("addfix-lib").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
            ui.set_width(ui.available_width() - 8.0);
            if found.is_empty() {
                ui.add_space(8.0);
                if searching {
                    ui.label(egui::RichText::new(format!("Nothing matches \"{}\".", cx.s.search.trim())).font(bold(13.0)).color(ink()));
                    m::hint(ui, "Try just the brand, or part of the model (e.g. 'par', 'spot', 'wash'). Still nothing? Make your own below: it only takes a few minutes with the light's manual.");
                } else {
                    m::hint(ui, "The fixture library is empty. Make your own light below.");
                }
            }
            for (b, items) in &found {
                let open = searching || cx.s.tree_open.contains(&b.key);
                if brand_row(ui, b, items.len(), open, searching).clicked() && !searching {
                    if !cx.s.tree_open.remove(&b.key) {
                        cx.s.tree_open.insert(b.key.clone());
                    }
                }
                if open {
                    for &i in items {
                        let resp = fixture_row(ui, cx, i);
                        if resp.clicked() || resp.double_clicked() {
                            cx.picked_now = cx.s.lib_sel != Some(i);
                            cx.s.lib_sel = Some(i);
                        }
                    }
                    ui.add_space(4.0);
                }
            }
        });
        // can't find it?
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), bottom_h - 8.0), Sense::click());
        let p = ui.painter();
        let hov = resp.hovered();
        p.rect(r, 8.0, if hov { accent_soft() } else { bg() }, Stroke::new(1.0_f32, if hov { ACCENT } else { card_border() }), StrokeKind::Inside);
        assets::paint_fit(p, Rect::from_min_size(r.min + vec2(8.0, 6.0), vec2(44.0, r.height() - 12.0)), &make_pic);
        let tx = r.left() + 60.0;
        let g = m::clipped(ui, "Can't find it? Make your own…", bold(13.0), accent_dark(), r.right() - tx - 8.0);
        p.galley(pos2(tx, r.top() + 9.0), g, accent_dark());
        let g = m::clipped(ui, "The Fixture Creator walks you through it, step by step.", m::font(11.5), muted(), r.right() - tx - 8.0);
        p.galley(pos2(tx, r.top() + 29.0), g, muted());
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open the Fixture Creator").clicked() {
            cx.out.open_creator = true;
        }
    });
}

/// A brand: chevron, name (a badge on the user's own fixtures) and how many lights it has.
fn brand_row(ui: &mut Ui, b: &Brand, n: usize, open: bool, searching: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let p = ui.painter();
    if resp.hovered() && !searching {
        p.rect_filled(r, 6.0, accent_soft());
    }
    let chev = Rect::from_center_size(pos2(r.left() + 14.0, r.center().y), vec2(12.0, 12.0));
    icons::chevron(p, chev, if open { Dir::Down } else { Dir::Right }, 1.6, if searching { faint() } else { muted() });
    let mut x = r.left() + 30.0;
    let count = format!("{n}");
    let cg = p.layout_no_wrap(count, m::font(11.5), muted());
    let badge_w = if b.mine { 54.0 } else { 0.0 };
    let g = m::clipped(ui, &b.name, bold(13.0), ink(), r.right() - x - cg.size().x - 28.0 - badge_w);
    let gw = g.size().x;
    p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, ink());
    x += gw + 8.0;
    if b.mine {
        let br = Rect::from_min_size(pos2(x, r.center().y - 9.0), vec2(46.0, 18.0));
        p.rect_filled(br, 9.0, ACCENT);
        p.text(br.center(), Align2::CENTER_CENTER, "Yours", bold(10.5), Color32::WHITE);
    }
    let cr = Rect::from_min_size(pos2(r.right() - cg.size().x - 22.0, r.center().y - 10.0), vec2(cg.size().x + 16.0, 20.0));
    p.rect_filled(cr, 10.0, track());
    p.galley(pos2(cr.left() + 8.0, cr.center().y - cg.size().y / 2.0), cg, muted());
    if searching {
        resp
    } else {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// A light in the library: its picture, model and channel count.
fn fixture_row(ui: &mut Ui, cx: &mut Cx, i: usize) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let d = &cx.lib[i];
    let sel = cx.s.lib_sel == Some(i);
    let r = Rect::from_min_max(pos2(r.left() + 22.0, r.top()), r.max);
    let p = ui.painter();
    let (fill, stroke) = if sel {
        (accent_soft(), Stroke::new(1.5_f32, ACCENT))
    } else if resp.hovered() {
        (bg(), Stroke::new(1.0_f32, ACCENT))
    } else {
        (bg(), Stroke::new(1.0_f32, card_border()))
    };
    p.rect(r, 8.0, fill, stroke, StrokeKind::Inside);
    let tex = cx.assets.fixture(ui.ctx(), &d.image, icons::fallback(d) == icons::Icon::PanTilt);
    let p = ui.painter();
    assets::paint_fit(p, Rect::from_min_size(r.min + vec2(6.0, 5.0), vec2(40.0, 40.0)), &tex);
    let tx = r.left() + 54.0;
    let max = r.right() - tx - 10.0;
    let model = if d.model.trim().is_empty() { d.display_name() } else { d.model.clone() };
    let g = m::clipped(ui, &model, bold(13.0), ink(), max);
    p.galley(pos2(tx, r.top() + 8.0), g, ink());
    let ch = d.channel_count();
    let sub = format!("{} · {ch} channel{}", d.body().label(), if ch == 1 { "" } else { "s" });
    let g = m::clipped(ui, &sub, m::font(11.5), muted(), max);
    p.galley(pos2(tx, r.top() + 27.0), g, muted());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{}\nClick to pick it, then say how many you have.", d.display_name()))
}

// ------------------------------------------------------------------ 2 How many and where

fn setup_card(ui: &mut Ui, cx: &mut Cx) {
    let ctx = ui.ctx().clone();
    let Some(i) = cx.s.lib_sel.filter(|i| *i < cx.lib.len()) else {
        let pic = cx.assets.art(&ctx, Art::AddLights);
        m::card(ui, false, |ui| {
            step_title_off(ui, 2, "How many and where");
            ui.horizontal(|ui| {
                picture(ui, &pic, vec2(72.0, 60.0));
                ui.vertical(|ui| {
                    m::hint(ui, "Pick your light in the list first. Then say how many of them you have, and MothDMX gives each one its own DMX address.");
                });
            });
        });
        return;
    };
    let d = cx.lib[i].clone();
    let n = d.channel_count().max(1);
    let tex = cx.assets.fixture(&ctx, &d.image, icons::fallback(&d) == icons::Icon::PanTilt);
    let addr_pic = cx.assets.art(&ctx, Art::DmxAddress);
    let add_pic = cx.assets.art(&ctx, Art::AddLights);
    let universes = cx.e.show.settings.universes.max(1);
    let card = m::card_lit(ui, true, true, |ui| {
        step_title(ui, 2, "How many and where", false);
        // the light picked
        ui.horizontal(|ui| {
            let (pr, _) = ui.allocate_exact_size(vec2(76.0, 76.0), Sense::hover());
            ui.painter().rect(pr, 8.0, page(), Stroke::new(1.0_f32, card_border()), StrokeKind::Inside);
            assets::paint_fit(ui.painter(), pr.shrink(6.0), &tex);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                ui.add(egui::Label::new(egui::RichText::new(&d.model).font(bold(15.0)).color(ink())).wrap());
                if !d.manufacturer.trim().is_empty() {
                    ui.label(egui::RichText::new(d.manufacturer.trim()).size(12.5).color(muted()));
                }
                let file = d.source.as_ref().and_then(|p| Path::new(p).file_name().map(|f| f.to_string_lossy().to_string())).unwrap_or_default();
                let facts = format!("{} · {n} DMX channels", d.body().label());
                let resp = ui.add(egui::Label::new(egui::RichText::new(facts).size(11.5).color(muted())).wrap());
                if !file.is_empty() {
                    resp.on_hover_text(format!("File: {file}"));
                }
            });
        });
        let comment = d.comment.replace("\r\n", "\n");
        let comment = comment.trim();
        if !comment.is_empty() {
            let short: String = if comment.chars().count() > 240 { format!("{}…", comment.chars().take(240).collect::<String>().trim_end()) } else { comment.to_string() };
            m::hint(ui, &short);
        }
        ui.add_space(2.0);
        // how many, which universe
        let mut qty: usize = cx.s.qty.trim().parse().unwrap_or(1).clamp(1, 512);
        let mut uni1: usize = cx.s.qty_universe.trim().parse().unwrap_or(1).clamp(1, universes);
        egui::Grid::new("addfix-qty").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
            ui.label(egui::RichText::new("How many?").font(bold(13.0)).color(ink()));
            if stepper(ui, "qty", &mut qty, 1, 512, true) {
                cx.s.qty = qty.to_string();
            }
            ui.end_row();
            ui.label(egui::RichText::new("Universe").font(bold(13.0)).color(ink()));
            ui.horizontal(|ui| {
                if stepper(ui, "uni", &mut uni1, 1, universes, universes > 1) {
                    cx.s.qty_universe = uni1.to_string();
                }
                if universes == 1 {
                    ui.label(egui::RichText::new("the only one set up").size(11.5).color(muted()));
                }
            })
            .response
            .on_hover_text("A universe is one DMX line of 512 channels. Most home rigs need only one.");
            ui.end_row();
        });
        let uni = uni1 - 1;
        // where: free addresses, or from an address of the user's choice
        let mut auto = !cx.s.qty_enable_addr;
        if m::switch(ui, auto, "Pick free DMX addresses for me", true)
            .on_hover_text("Each light gets the first free addresses, so no two lights share a channel.")
            .clicked()
        {
            auto = !auto;
            cx.s.qty_enable_addr = !auto;
        }
        let suggestion = cx.e.show.next_free_address(uni, n);
        let mut start: Option<u16> = None;
        if !auto {
            let mut a: u16 = cx.s.qty_addr.trim().parse().ok().or(suggestion).unwrap_or(1).clamp(1, 512);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Start at DMX address").size(12.5).color(ink()));
                if ui.add(egui::DragValue::new(&mut a).range(1..=512)).changed() || cx.s.qty_addr.trim().is_empty() {
                    cx.s.qty_addr = a.to_string();
                }
                if let Some(f) = suggestion.filter(|f| *f != a) {
                    if m::pill(ui, &format!("Use the next free one ({f})"), false).clicked() {
                        a = f;
                        cx.s.qty_addr = f.to_string();
                    }
                }
            });
            start = Some(a);
        }
        let mut group = cx.s.qty_group;
        let gname = d.model.clone();
        if m::switch(ui, group, &format!("Put them in a group called \"{gname}\""), true)
            .on_hover_text("A group picks all of them with one click on the left of the main window.")
            .clicked()
        {
            group = !group;
            cx.s.qty_group = group;
        }
        // where they will go, and what to set on the lights
        let plan = plan_addresses(&cx.e.show, uni, n, qty, start);
        let clash = if auto { Vec::new() } else { clashes(&cx.e.show, uni, &plan, n) };
        if plan.len() < qty {
            warn(
                ui,
                &if plan.is_empty() {
                    format!("There is no room for this light in universe {uni1}: it needs {n} free channels in a row. Remove a light below, or use another universe.")
                } else {
                    format!("Only {} of the {qty} lights fit in universe {uni1}. Remove a light below, or add the rest in another universe.", plan.len())
                },
            );
        }
        if !clash.is_empty() {
            let fix = suggestion.map(|f| format!(" Turn on \"Pick free DMX addresses for me\", or start at {f}.")).unwrap_or_default();
            warn(ui, &format!("Those addresses are already used by {}. Lights that share addresses react to the same channels.{fix}", list_words(&clash)));
        }
        ui.add_space(2.0);
        let text = if qty == 1 { "Add to my lights".to_string() } else { format!("Add {qty} lights to my lights") };
        if big_button(ui, &add_pic, &text, !plan.is_empty()).clicked() {
            add_lights(cx, i, qty, uni, start, &d);
        }
        ui.add_space(2.0);
        if let Some(&first) = plan.first() {
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Then, on the light itself").font(bold(13.0)).color(ink()));
            egui::Frame::default().fill(page()).corner_radius(8).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    picture(ui, &addr_pic, vec2(70.0, 70.0));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                        let title = if plan.len() == 1 { format!("Set the light's DMX address to {first}") } else { format!("Set the first light's DMX address to {first}") };
                        ui.add(egui::Label::new(egui::RichText::new(title).font(bold(14.0)).color(ink())).wrap());
                        if plan.len() > 1 {
                            m::hint(ui, &format!("and the next ones to {}.", list_words(&plan[1..])));
                        }
                        m::hint(
                            ui,
                            &format!(
                                "On the light, press MENU until the display shows A{first:03} or d{first:03}. Each light uses {n} channel{} ({first}–{}). Set it to its {n}-channel mode too.",
                                if n == 1 { "" } else { "s" },
                                first as usize + n - 1
                            ),
                        );
                    });
                });
                ui.add_space(4.0);
                ui.label(egui::RichText::new("If your light has DIP switches, set them like this").font(bold(12.0)).color(muted()));
                dip_switches(ui, first);
            });
        }
    });
    if cx.picked_now {
        card.response.scroll_to_me(Some(egui::Align::Min));
    }
}

/// Patch `qty` lights of library fixture `i` (the same calls as always: into the show's library, then the patch, and a
/// group of them when asked).
fn add_lights(cx: &mut Cx, i: usize, qty: usize, uni: usize, start: Option<u16>, d: &FixtureDef) {
    let e = &mut *cx.e;
    let di = e.show.add_def(cx.lib[i].clone());
    let ids = e.show.patch_fixtures(di, qty, uni, start);
    if cx.s.qty_group && !ids.is_empty() {
        e.show.groups.push(Group { name: d.model.clone(), fixtures: ids.clone() });
    }
    let what = if ids.len() == 1 { format!("1 {}", d.model) } else { format!("{} × {}", ids.len(), d.model) };
    cx.out.status = Some(if ids.is_empty() {
        format!("There is no room for {} in universe {}", d.model, uni + 1)
    } else if ids.len() < qty {
        format!("Added {what}: only {} of {qty} fit in universe {}", ids.len(), uni + 1)
    } else {
        format!("Added {what} to your lights")
    });
    // the first new one opens in "Your lights" (with what to set on it); a typed address moves on past them
    if let Some(r) = ids.first().and_then(|id| e.show.patch.iter().position(|f| f.id == *id)) {
        cx.s.patch_row = Some(r);
        cx.s.start_text = e.show.patch[r].address.to_string();
        cx.s.lib_sel = None;
        cx.scroll_to_new = true;
    }
    if cx.s.qty_enable_addr {
        if let Some(f) = e.show.next_free_address(uni, d.channel_count().max(1)) {
            cx.s.qty_addr = f.to_string();
        }
    }
}

/// Where `qty` lights of `n` channels would go in `universe`: from `start` one after the other, or each at the first
/// free addresses (as `Show::patch_fixtures` places them).
fn plan_addresses(show: &Show, universe: usize, n: usize, qty: usize, start: Option<u16>) -> Vec<u16> {
    let mut used = used_channels(show, universe, None);
    let mut out = Vec::new();
    for k in 0..qty {
        let a = match start {
            Some(s) => s as usize + k * n,
            None => match first_free(&used, n) {
                Some(a) => a,
                None => break,
            },
        };
        if a + n - 1 > 512 {
            break;
        }
        for c in a - 1..a - 1 + n {
            used[c] = true;
        }
        out.push(a as u16);
    }
    out
}

/// Which channels of `universe` the lights use (leaving out patch row `skip`).
fn used_channels(show: &Show, universe: usize, skip: Option<usize>) -> [bool; 512] {
    let mut used = [false; 512];
    for (r, f) in show.patch.iter().enumerate() {
        if f.universe != universe || Some(r) == skip {
            continue;
        }
        for c in 0..show.def_of(f).channel_count() {
            if let Some(u) = used.get_mut(f.address as usize - 1 + c) {
                *u = true;
            }
        }
    }
    used
}

/// First address (1-based) with `n` free channels in a row.
fn first_free(used: &[bool; 512], n: usize) -> Option<usize> {
    (0..=512usize.saturating_sub(n)).find(|&s| used[s..s + n].iter().all(|u| !u)).map(|s| s + 1)
}

/// The lights already on the addresses of `plan`.
fn clashes(show: &Show, universe: usize, plan: &[u16], n: usize) -> Vec<String> {
    show.patch
        .iter()
        .filter(|f| f.universe == universe)
        .filter(|f| {
            let (fa, fb) = (f.address as usize, f.address as usize + show.def_of(f).channel_count().max(1) - 1);
            plan.iter().any(|&a| fa <= a as usize + n - 1 && a as usize <= fb)
        })
        .map(|f| f.label.clone())
        .collect()
}

/// For each light in the patch, the other lights it shares DMX channels with.
fn overlaps(show: &Show) -> Vec<Vec<usize>> {
    let span = |f: &mothdmx_core::fixture::PatchedFixture| (f.address as usize, f.address as usize + show.def_of(f).channel_count().max(1) - 1);
    let p = &show.patch;
    (0..p.len())
        .map(|i| {
            let (a, b) = span(&p[i]);
            (0..p.len())
                .filter(|&j| j != i && p[j].universe == p[i].universe && {
                    let (c, d) = span(&p[j]);
                    a <= d && c <= b
                })
                .collect()
        })
        .collect()
}

/// Give the lights that share addresses free ones: lights that share with no one stay where they are, and of the ones
/// that do, the first keeps its place. Returns how many moved.
fn spread_out(show: &mut Show) -> usize {
    let over = overlaps(show);
    let mut moved = 0;
    let universes: Vec<usize> = {
        let mut u: Vec<usize> = show.patch.iter().map(|f| f.universe).collect();
        u.sort_unstable();
        u.dedup();
        u
    };
    for uni in universes {
        let mut used = [false; 512];
        let mark = |used: &mut [bool; 512], a: usize, n: usize| {
            for c in a - 1..(a - 1 + n).min(512) {
                used[c] = true;
            }
        };
        let rows: Vec<usize> = (0..show.patch.len()).filter(|&r| show.patch[r].universe == uni).collect();
        for &r in rows.iter().filter(|&&r| over[r].is_empty()) {
            let f = &show.patch[r];
            mark(&mut used, f.address as usize, show.def_of(f).channel_count());
        }
        for &r in rows.iter().filter(|&&r| !over[r].is_empty()) {
            let n = show.def_of(&show.patch[r]).channel_count().max(1);
            let a = show.patch[r].address as usize;
            let free = a + n - 1 <= 512 && used[a - 1..a - 1 + n].iter().all(|u| !u);
            if free {
                mark(&mut used, a, n);
            } else if let Some(to) = first_free(&used, n) {
                show.patch[r].address = to as u16;
                mark(&mut used, to, n);
                moved += 1;
            }
        }
    }
    moved
}

// ------------------------------------------------------------------ 3 Your lights

fn lights_card(ui: &mut Ui, cx: &mut Cx) {
    let ctx = ui.ctx().clone();
    let n = cx.e.show.patch.len();
    if cx.s.patch_row.is_some_and(|r| r >= n) {
        cx.s.patch_row = None;
    }
    let universes = cx.e.show.settings.universes.max(1);
    let over = overlaps(&cx.e.show);
    m::card(ui, true, |ui| {
        ui.horizontal(|ui| {
            step_title(ui, 3, "Your lights", false);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if n > 0 {
                    ui.label(egui::RichText::new(if n == 1 { "1 light".to_string() } else { format!("{n} lights") }).size(12.0).color(muted()));
                }
            });
        });
        if n == 0 {
            m::hint(ui, "Nothing here yet. The lights you add show up here, each with its DMX address.");
            return;
        }
        m::hint(ui, "Click a light to change its DMX address or its options, or to remove it. Or drag them along the DMX line:");
        let mini = super::dmxmap::mini_line(ui, &cx.e.show);
        if mini.clicked() | m::action(ui, "Arrange them on the DMX line…", false).on_hover_text("Drag lights to new addresses; the lights in the way move along").clicked() {
            cx.out.open_map = true;
        }
        // lights sharing addresses
        let sharing: Vec<usize> = (0..n).filter(|&r| !over[r].is_empty()).collect();
        if !sharing.is_empty() {
            let pairs: Vec<String> = sharing
                .iter()
                .filter_map(|&r| over[r].iter().find(|&&j| j > r).map(|&j| format!("{} and {}", cx.e.show.patch[r].label, cx.e.show.patch[j].label)))
                .take(3)
                .collect();
            let msg = format!(
                "Some lights share DMX addresses ({}). They react to the same channels, so they can't do different things. Click one and give it a free address, or let MothDMX move them.",
                pairs.join("; ")
            );
            let fix = warn_with(ui, &msg, "Give them free addresses");
            if fix {
                let moved = spread_out(&mut cx.e.show);
                cx.out.status = Some(match moved {
                    0 => "No free addresses left to move them to: remove a light or use another universe".to_string(),
                    1 => "Moved 1 light to free addresses".to_string(),
                    k => format!("Moved {k} lights to free addresses"),
                });
                if let Some(r) = cx.s.patch_row {
                    cx.s.start_text = cx.e.show.patch[r].address.to_string();
                }
            }
        }
        ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
        for r in 0..n {
            // a light was removed above: the rest show on the next frame
            if cx.e.show.patch.len() != n {
                break;
            }
            let f = &cx.e.show.patch[r];
            let d = cx.e.show.def_of(f);
            let tex = cx.assets.fixture(&ctx, &d.image, icons::fallback(d) == icons::Icon::PanTilt);
            let ch = d.channel_count().max(1);
            let range = if ch == 1 { format!("DMX {}", f.address) } else { format!("DMX {}–{}", f.address, f.address as usize + ch - 1) };
            let right = (range, if universes > 1 { format!("Universe {}", f.universe + 1) } else { String::new() });
            let sub = d.display_name();
            let label = f.label.clone();
            let sel = cx.s.patch_row == Some(r);
            let shares = !over[r].is_empty();
            if sel {
                egui::Frame::default()
                    .fill(accent_soft())
                    .stroke(Stroke::new(1.5_f32, ACCENT))
                    .corner_radius(8)
                    .inner_margin(egui::Margin { left: 0, right: 10, top: 0, bottom: 10 })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        let resp = light_row(ui, &tex, &label, &sub, &right, shares, true);
                        if ui.ctx().data_mut(|d| d.remove_temp::<bool>(Id::new("addfix-scroll-new")).unwrap_or(false)) {
                            resp.scroll_to_me(Some(egui::Align::Min));
                        }
                        if resp.clicked() {
                            cx.s.patch_row = None;
                        }
                        egui::Frame::default().inner_margin(egui::Margin { left: 12, right: 0, top: 0, bottom: 0 }).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            light_details(ui, cx, r, &over);
                        });
                    });
            } else if light_row(ui, &tex, &label, &sub, &right, shares, false).clicked() {
                cx.s.patch_row = Some(r);
                cx.s.start_text = cx.e.show.patch[r].address.to_string();
            }
        }
    });
}

/// One of the user's lights: picture, name, kind, its DMX addresses (orange when they share them).
fn light_row(ui: &mut Ui, tex: &TextureHandle, label: &str, sub: &str, right: &(String, String), shares: bool, selected: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let p = ui.painter();
    if !selected {
        let stroke = if resp.hovered() { Stroke::new(1.0_f32, ACCENT) } else { Stroke::new(1.0_f32, card_border()) };
        p.rect(r, 8.0, bg(), stroke, StrokeKind::Inside);
    }
    if shares {
        p.rect_filled(Rect::from_min_size(r.min + vec2(0.0, 10.0), vec2(3.0, r.height() - 20.0)), 1.5, warn_col());
    }
    assets::paint_fit(p, Rect::from_min_size(r.min + vec2(8.0, 6.0), vec2(40.0, 40.0)), tex);
    // the addresses on the right (the universe under them when there are several)
    let col = if shares { warn_col() } else { accent_dark() };
    let rg = p.layout_no_wrap(right.0.clone(), bold(12.5), col);
    let ug = p.layout_no_wrap(right.1.clone(), m::font(11.0), muted());
    let rx = r.right() - 12.0 - rg.size().x.max(ug.size().x);
    if right.1.is_empty() {
        p.galley(pos2(r.right() - 12.0 - rg.size().x, r.center().y - rg.size().y / 2.0), rg, col);
    } else {
        p.galley(pos2(r.right() - 12.0 - rg.size().x, r.top() + 8.0), rg, col);
        p.galley(pos2(r.right() - 12.0 - ug.size().x, r.top() + 28.0), ug, muted());
    }
    let tx = r.left() + 56.0;
    let max = (rx - tx - 10.0).max(30.0);
    let g = m::clipped(ui, label, bold(13.0), ink(), max);
    p.galley(pos2(tx, r.top() + 8.0), g, ink());
    let g = m::clipped(ui, sub, m::font(11.5), muted(), max);
    p.galley(pos2(tx, r.top() + 28.0), g, muted());
    let tip = if shares { "Shares DMX addresses with another light. Click it to give it a free address." } else if selected { "Click to close" } else { "Click to change its address or options" };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip)
}

/// Under the selected light: its address (and the DIP switches for it), universe, options and Remove.
fn light_details(ui: &mut Ui, cx: &mut Cx, r: usize, over: &[Vec<usize>]) {
    let universes = cx.e.show.settings.universes.max(1);
    let (id, label, addr, uni, n) = {
        let f = &cx.e.show.patch[r];
        (f.id, f.label.clone(), f.address, f.universe, cx.e.show.def_of(f).channel_count().max(1))
    };
    let last_ok = 512 - n + 1;
    // the start address: Enter (or Set) sets it and goes on to the next light, its address filled in after this one
    ui.label(egui::RichText::new("DMX start address").font(bold(12.5)).color(ink()));
    let mut submit = false;
    ui.horizontal(|ui| {
        let t = ui.add(egui::TextEdit::singleline(&mut cx.s.start_text).font(m::font(14.0)).margin(egui::Margin::symmetric(8, 5)).desired_width(70.0));
        if t.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
        if m::action(ui, "Set", true).on_hover_text("Set this address and go on to the next light").clicked() {
            submit = true;
        }
        let free = {
            let used = used_channels(&cx.e.show, uni, Some(r));
            first_free(&used, n)
        };
        if let Some(f) = free.filter(|f| *f != addr as usize && !over[r].is_empty()) {
            if m::pill(ui, &format!("Use a free one ({f})"), false).on_hover_text("The first addresses no other light uses").clicked() {
                cx.e.readdress(&[(id, uni, f as u16)]);
                cx.s.start_text = f.to_string();
            }
        }
    });
    let typed = cx.s.start_text.trim().parse::<u16>().ok();
    if submit {
        if let Some(a) = typed.filter(|a| *a >= 1 && *a as usize + n - 1 <= 512) {
            cx.e.readdress(&[(id, uni, a)]);
            if r + 1 < cx.e.show.patch.len() {
                cx.s.patch_row = Some(r + 1);
                cx.s.start_text = (a as usize + n).to_string();
            }
        }
    }
    match typed {
        Some(a) if a >= 1 && a as usize <= last_ok => m::hint(ui, &format!("Press Enter to set it and go on to the next light. It uses channels {a}–{}.", a as usize + n - 1)),
        _ => warn(ui, &format!("Use an address from 1 to {last_ok}: this light needs {n} channels and a universe has 512.")),
    }
    if !over[r].is_empty() {
        let names: Vec<String> = over[r].iter().map(|&j| cx.e.show.patch[j].label.clone()).collect();
        warn(ui, &format!("{label} shares addresses with {}. Give it a free address so each light does its own thing.", list_words(&names)));
    }
    if universes > 1 {
        let mut u1 = uni + 1;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Universe").font(bold(12.5)).color(ink()));
            if stepper(ui, ("puni", id), &mut u1, 1, universes, true) {
                cx.e.show.patch[r].universe = u1 - 1;
            }
        });
    }
    let addr = cx.e.show.patch[r].address;
    m::hint(ui, &format!("On the light: set its DMX address to {addr} (A{addr:03} or d{addr:03} on its display). With DIP switches, like this:"));
    dip_switches(ui, addr);
    // options
    ui.add_space(2.0);
    ui.label(egui::RichText::new("Options").font(bold(12.5)).color(ink()));
    let was_in = cx.e.show.autodj.roles.get(&id) != Some(&Role::Out);
    if m::switch(ui, was_in, "Takes part in the Auto DJ", true).on_hover_text("Off: the Auto DJ leaves this light alone").clicked() {
        if was_in {
            cx.e.show.autodj.roles.insert(id, Role::Out);
        } else {
            cx.e.show.autodj.roles.remove(&id);
        }
    }
    let op = cx.e.show.patch[r].options.clone();
    if m::switch(ui, op.ignore_master, "Ignores the master fader (stays as bright when you turn the master down)", true).clicked() {
        cx.e.show.patch[r].options.ignore_master = !op.ignore_master;
    }
    if m::switch(ui, op.ignore_blackout, "Stays on during a blackout", true).clicked() {
        cx.e.show.patch[r].options.ignore_blackout = !op.ignore_blackout;
    }
    // remove, after asking
    ui.add_space(2.0);
    let ask_id = Id::new(("addfix-remove", id));
    let asking = ui.ctx().data(|d| d.get_temp::<bool>(ask_id).unwrap_or(false));
    if asking {
        warn(ui, &format!("Remove {label} from your lights? Scenes and shows keep their steps, but nothing is sent to it any more."));
        ui.horizontal(|ui| {
            if m::action(ui, "Yes, remove it", true).clicked() {
                if r < cx.e.show.patch.len() {
                    cx.e.selected.remove(&id);
                    cx.e.show.patch.remove(r);
                }
                cx.s.patch_row = None;
                cx.out.status = Some(format!("Removed {label}"));
                ui.ctx().data_mut(|d| d.remove::<bool>(ask_id));
            }
            if m::action(ui, "Keep it", false).clicked() {
                ui.ctx().data_mut(|d| d.remove::<bool>(ask_id));
            }
        });
    } else if m::action(ui, "Remove this light", false).clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(ask_id, true));
    }
}

// ------------------------------------------------------------------ small helpers

/// Orange for "this needs fixing".
fn warn_col() -> Color32 {
    themed(Color32::from_rgb(0xC0, 0x62, 0x00))
}

/// A pale orange note that says what is wrong and how to fix it.
fn warn(ui: &mut Ui, text: &str) {
    warn_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(egui::RichText::new(text).size(12.0).color(ink())).wrap());
    });
}

/// A warning with a button that fixes it; true when it was clicked.
fn warn_with(ui: &mut Ui, text: &str, button: &str) -> bool {
    warn_frame()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.add(egui::Label::new(egui::RichText::new(text).size(12.0).color(ink())).wrap());
            m::action(ui, button, false).clicked()
        })
        .inner
}

fn warn_frame() -> egui::Frame {
    egui::Frame::default()
        .fill(themed(Color32::from_rgb(0xFF, 0xF4, 0xE2)))
        .stroke(Stroke::new(1.0_f32, themed(Color32::from_rgb(0xF2, 0xC4, 0x80))))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 8))
}

/// A numbered step title: the number in a circle (a tick when done) and the title.
fn step_title(ui: &mut Ui, n: usize, title: &str, done: bool) {
    let g = ui.painter().layout_no_wrap(title.to_string(), bold(16.0), ink());
    let (r, _) = ui.allocate_exact_size(vec2(32.0 + g.size().x, 26.0), Sense::hover());
    let c = pos2(r.left() + 12.0, r.center().y);
    let p = ui.painter();
    if done {
        p.circle_filled(c, 12.0, DONE);
        m::tick(p, c, 11.0, Color32::WHITE);
    } else {
        p.circle_filled(c, 12.0, ACCENT);
        p.text(c, Align2::CENTER_CENTER, format!("{n}"), bold(12.5), Color32::WHITE);
    }
    p.galley(pos2(r.left() + 32.0, r.center().y - g.size().y / 2.0), g, ink());
}

/// A step that can't be done yet: grey number and title.
fn step_title_off(ui: &mut Ui, n: usize, title: &str) {
    let g = ui.painter().layout_no_wrap(title.to_string(), bold(16.0), faint());
    let (r, _) = ui.allocate_exact_size(vec2(32.0 + g.size().x, 26.0), Sense::hover());
    let c = pos2(r.left() + 12.0, r.center().y);
    let p = ui.painter();
    p.circle_filled(c, 12.0, track());
    p.text(c, Align2::CENTER_CENTER, format!("{n}"), bold(12.5), muted());
    p.galley(pos2(r.left() + 32.0, r.center().y - g.size().y / 2.0), g, faint());
}

fn picture(ui: &mut Ui, tex: &TextureHandle, max: egui::Vec2) {
    let (r, _) = ui.allocate_exact_size(max, Sense::hover());
    assets::paint_fit(ui.painter(), r, tex);
}

/// − [value] + ; true when the value changed.
fn stepper(ui: &mut Ui, id: impl std::hash::Hash, v: &mut usize, lo: usize, hi: usize, enabled: bool) -> bool {
    let before = *v;
    ui.push_id(id, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            if m::pill_on(ui, "−", false, 30.0, enabled && *v > lo).clicked() {
                *v -= 1;
            }
            ui.add_enabled(enabled, egui::DragValue::new(v).range(lo..=hi).speed(0.1));
            if m::pill_on(ui, "+", false, 30.0, enabled && *v < hi).clicked() {
                *v += 1;
            }
        });
    });
    *v = (*v).clamp(lo, hi);
    *v != before
}

/// The big main button: a picture and the text, filled with the accent colour.
fn big_button(ui: &mut Ui, pic: &TextureHandle, text: &str, enabled: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let (fill, fg) = if !enabled {
        (track_off(), faint())
    } else if resp.is_pointer_button_down_on() {
        (ACCENT_DEEP, Color32::WHITE)
    } else if resp.hovered() {
        (Color32::from_rgb(0x1C, 0x93, 0xC2), Color32::WHITE)
    } else {
        (ACCENT, Color32::WHITE)
    };
    p.rect_filled(r, 10.0, fill);
    let g = p.layout_no_wrap(text.to_string(), bold(15.0), fg);
    let total = 44.0 + 10.0 + g.size().x;
    let x = r.center().x - total / 2.0;
    // the picture sits on a white disc so it reads on the accent fill
    let pc = pos2(x + 22.0, r.center().y);
    p.circle_filled(pc, 21.0, if enabled { Color32::WHITE } else { bg() });
    assets::paint_fit(p, Rect::from_center_size(pc, vec2(34.0, 34.0)), pic);
    p.galley(pos2(x + 54.0, r.center().y - g.size().y / 2.0), g, fg);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// DIP switches set to `addr`: switch k is on when the address has 2^(k-1) in it. Drawn like the real thing (a blue
/// block with white sliders, ON at the top), with the switches that are on spelled out under it.
fn dip_switches(ui: &mut Ui, addr: u16) {
    let count = 10;
    let avail = ui.available_width().min(320.0);
    let pitch = ((avail - 20.0) / count as f32).clamp(16.0, 28.0);
    let sw_w = pitch - 7.0;
    let size = vec2(pitch * count as f32 + 20.0, 76.0);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 8.0, ACCENT_DEEP);
    p.text(pos2(r.left() + 10.0, r.top() + 11.0), Align2::LEFT_CENTER, "ON", bold(10.0), Color32::WHITE);
    let mut on = Vec::new();
    for bit in 0..count {
        let x = r.left() + 10.0 + bit as f32 * pitch + (pitch - sw_w) / 2.0;
        let slot = Rect::from_min_size(pos2(x, r.top() + 20.0), vec2(sw_w, 34.0));
        p.rect_filled(slot, 3.0, Color32::from_black_alpha(130));
        let is_on = (addr as u32) & (1 << bit) != 0;
        if is_on {
            on.push((bit + 1, 1u32 << bit));
        }
        let knob = Rect::from_min_size(pos2(slot.left() + 2.0, if is_on { slot.top() + 2.0 } else { slot.center().y + 1.0 }), vec2(sw_w - 4.0, slot.height() / 2.0 - 3.0));
        p.rect_filled(knob, 2.0, Color32::WHITE);
        p.text(pos2(slot.center().x, r.bottom() - 11.0), Align2::CENTER_CENTER, format!("{}", bit + 1), m::font(10.5), Color32::WHITE);
    }
    let words = if on.is_empty() {
        "All switches off.".to_string()
    } else {
        let nums: Vec<String> = on.iter().map(|(k, _)| k.to_string()).collect();
        let sum: Vec<String> = on.iter().map(|(_, v)| v.to_string()).collect();
        if on.len() == 1 {
            format!("Switch {} on, the others off.", nums[0])
        } else {
            format!("Switches {} on, the others off ({} = {addr}).", list_words(&nums), sum.join(" + "))
        }
    };
    m::hint(ui, &words);
}

/// A brand typed all in small letters gets capitals ("abstract" → "Abstract"); others stay as they are ("ADJ").
fn nice_brand(name: &str) -> String {
    if name.chars().any(|c| c.is_uppercase()) {
        return name.to_string();
    }
    name.split(' ')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// "a", "a and b", "a, b and c"; more than six are cut short.
fn list_words<T: ToString>(items: &[T]) -> String {
    let v: Vec<String> = items.iter().map(|x| x.to_string()).collect();
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        k if k > 6 => format!("{}, … and {}", v[..5].join(", "), v[k - 1]),
        k => format!("{} and {}", v[..k - 1].join(", "), v[k - 1]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mothdmx_core::fixture::ChannelDef;

    fn show_with(lights: &[(u16, usize)]) -> Show {
        let mut s = Show::default();
        for (k, &(addr, n)) in lights.iter().enumerate() {
            let def = FixtureDef {
                manufacturer: "Test".into(),
                model: format!("L{k}"),
                channels: (0..n).map(|c| ChannelDef { name: format!("c{c}"), ..Default::default() }).collect(),
                ..Default::default()
            };
            let di = s.add_def(def);
            s.patch_fixtures(di, 1, 0, Some(addr));
        }
        s
    }

    #[test]
    fn plan_follows_patching() {
        let s = show_with(&[(1, 10), (21, 10)]);
        // free addresses fill the gap first, like patch_fixtures
        assert_eq!(plan_addresses(&s, 0, 10, 3, None), vec![11, 31, 41]);
        assert_eq!(plan_addresses(&s, 0, 8, 2, Some(505)), vec![505]);
        let mut t = s.clone();
        let di = t.add_def(FixtureDef { model: "X".into(), channels: vec![ChannelDef::default(); 10], ..Default::default() });
        let ids = t.patch_fixtures(di, 3, 0, None);
        let got: Vec<u16> = ids.iter().map(|id| t.fixture(*id).unwrap().address).collect();
        assert_eq!(got, plan_addresses(&s, 0, 10, 3, None));
    }

    #[test]
    fn overlapping_lights_get_free_addresses() {
        // 1-10 and 21-30 share with nobody; 5-14 and 8-17 share with the first and each other
        let mut s = show_with(&[(1, 10), (5, 10), (21, 10), (8, 10)]);
        let over = overlaps(&s);
        assert!(over[2].is_empty());
        assert_eq!(over[1], vec![0, 3]);
        assert_eq!(clashes(&s, 0, &[9], 3).len(), 3);
        let moved = spread_out(&mut s);
        let addrs: Vec<u16> = s.patch.iter().map(|f| f.address).collect();
        // the light at 1 had a light overlapping it, but it comes first so it keeps its place
        assert_eq!(addrs, vec![1, 11, 21, 31]);
        assert_eq!(moved, 2);
        assert!(overlaps(&s).iter().all(|v| v.is_empty()));
    }

    #[test]
    fn words() {
        assert_eq!(list_words(&[1]), "1");
        assert_eq!(list_words(&["a", "b", "c"]), "a, b and c");
        assert_eq!(nice_brand("abstract"), "Abstract");
        assert_eq!(nice_brand("ADJ"), "ADJ");
    }
}
