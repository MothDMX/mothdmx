//! DMX addresses: every universe as a line of 512 channels with each light a block on it (its picture, name and start
//! address). Drag a block along the line to give the light other addresses: the lights in the way move along to make
//! room (`dmxline::place`). Close the gaps, Keep them packed, Undo, and a list of the lights whose address changed,
//! because the new address has to be set on the light itself too.

use super::super::modern::{self as m, ACCENT, CHANGED};
use super::*;
use eframe::egui::TextureHandle;
use mothdmx_core::dmxline::{self, Block, CHANNELS};

/// Room left and right of the line inside its scroll area.
const PAD: f32 = 16.0;
/// Height of a row of blocks (lights that share addresses get a row each).
const LANE: f32 = 78.0;
const LANE_GAP: f32 = 4.0;
/// The universe's title and the channel numbers over its line.
const HEAD: f32 = 24.0;
const RULER: f32 = 18.0;
/// Space under each universe.
const AFTER: f32 = 18.0;
/// Most pixels per channel.
const MAX_ZOOM: f32 = 64.0;
/// Height of the card under the line.
const DETAILS: f32 = 150.0;

/// The window's own state (kept while MothDMX runs).
#[derive(Default)]
pub struct DmxMapUi {
    /// Pixels per channel set with the zoom buttons; None fits the lights in the window.
    zoom: Option<f32>,
    /// Where the lights were before each change made here, newest last.
    undo: Vec<Vec<(u32, usize, u16)>>,
    /// Where each light was when the window opened: the lights to set again on the fixture are the ones that moved.
    was: HashMap<u32, (usize, u16)>,
    opened: bool,
    drag: Option<Drag>,
    /// The light clicked last (its details are under the line).
    picked: Option<u32>,
    /// Every light right after the one before after each move.
    packed: bool,
    /// Each universe's line on the screen last frame, the left edge at channel 1.
    bars: Vec<Rect>,
    /// Channels the fitted zoom shows: it only grows while the window is open, so the line doesn't change scale
    /// under the mouse after each move.
    span: usize,
    /// Pixels per channel drawn last frame (what the zoom buttons start from).
    ppc: f32,
}

impl DmxMapUi {
    /// Open with `id` picked.
    pub fn pick(&mut self, id: Option<u32>) {
        if id.is_some() {
            self.picked = id;
        }
    }
}

#[derive(Clone, Copy)]
struct Drag {
    id: u32,
    /// Channels from the block's start to where it was grabbed.
    grab: f32,
    /// Esc while dragging: nothing happens on release.
    cancelled: bool,
}

/// A light as the line draws it.
struct Item {
    id: u32,
    universe: usize,
    start: usize,
    len: usize,
    label: String,
    kind: String,
    tex: TextureHandle,
    /// Lights of the same kind share a colour.
    tint: usize,
}

impl Item {
    fn end(&self) -> usize {
        self.start + self.len - 1
    }

    fn block(&self) -> Block {
        Block::new(self.id, self.start, self.len)
    }
}

/// Where a drag would put the lights: the dragged one's universe and start, and every light that moves (it too).
struct Plan {
    universe: usize,
    start: usize,
    moves: Vec<(u32, usize, u16)>,
    /// No room there: nothing moves on release.
    full: bool,
}

/// What the window asks of the app once it is drawn.
#[derive(Default)]
struct Out {
    /// Open Add lights at this patch row.
    edit: Option<usize>,
    add: bool,
    status: Option<String>,
}

pub(super) fn dmxmap(app: &mut App, ctx: &egui::Context) {
    let map = &mut app.dmx_map;
    if !app.w.dmxmap.open {
        if map.opened {
            *map = DmxMapUi { zoom: map.zoom, packed: map.packed, ..Default::default() };
        }
        return;
    }
    let mut st = app.w.dmxmap;
    let assets = &mut app.assets;
    let mut e = app.rt.engine.lock().unwrap();
    if !map.opened {
        map.opened = true;
        map.was = e.show.patch.iter().map(|f| (f.id, (f.universe, f.address))).collect();
        map.undo.clear();
    }
    let mut out = Out::default();
    w::tool_window_resizable(ctx, "dmxmap", "DMX addresses", &mut st, vec2(1180.0, 600.0), vec2(560.0, 420.0), vec2(0.0, 0.0), |_| {}, |ui| {
        body(ui, map, assets, &mut e, &mut out);
    });
    drop(e);
    app.w.dmxmap = st;
    if let Some(r) = out.edit {
        let addr = app.rt.engine.lock().unwrap().show.patch.get(r).map(|f| f.address);
        if let Some(a) = addr {
            app.w.addfix.open = true;
            app.st.patch_row = Some(r);
            app.st.start_text = a.to_string();
        }
    }
    if out.add {
        app.w.addfix.open = true;
    }
    if let Some(s) = out.status {
        app.status = s;
    }
}

fn items(e: &Engine, assets: &mut assets::Assets, ctx: &egui::Context) -> Vec<Item> {
    e.show
        .patch
        .iter()
        .map(|f| {
            let d = e.show.def_of(f);
            Item {
                id: f.id,
                universe: f.universe,
                start: f.address.max(1) as usize,
                len: d.channel_count().max(1),
                label: f.label.clone(),
                kind: d.display_name(),
                tex: assets.fixture(ctx, &d.image, icons::fallback(d) == icons::Icon::PanTilt),
                tint: f.def,
            }
        })
        .collect()
}

fn body(ui: &mut Ui, map: &mut DmxMapUi, assets: &mut assets::Assets, e: &mut Engine, out: &mut Out) {
    let whole = ui.max_rect();
    ui.painter().rect_filled(whole, egui::CornerRadius { nw: 0, ne: 0, sw: 9, se: 9 }, page());
    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(whole.shrink(12.0)).layout(egui::Layout::top_down(egui::Align::Min)));
    let ui = &mut cui;
    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
    let ctx = ui.ctx().clone();
    if map.picked.is_some_and(|id| e.show.fixture(id).is_none()) {
        map.picked = None;
    }
    let items = items(e, assets, &ctx);
    if items.is_empty() {
        m::card(ui, true, |ui| {
            m::hint(ui, "You have no lights yet. Add them first: each one then shows here as a block on the DMX line, and you can drag them to new addresses.");
            if m::action(ui, "Add lights", true).clicked() {
                out.add = true;
            }
        });
        return;
    }
    m::hint(ui, "Drag a light along the line to give it other DMX addresses: the lights in the way move along to make room. Then set the new address on the light itself (the list at the bottom).");
    toolbar(ui, map, e, &items);
    let line_h = (ui.available_height() - DETAILS - 8.0).max(150.0);
    let (lr, _) = ui.allocate_exact_size(vec2(ui.available_width(), line_h), Sense::hover());
    ui.painter().rect(lr, 10.0, bg(), Stroke::new(1.0_f32, card_border()), StrokeKind::Inside);
    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(lr.shrink2(vec2(2.0, 6.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    line(&mut lui, map, e, &items, out);
    // the line may have moved lights: the details show where they are now
    let items = self::items(e, assets, &ctx);
    details(ui, map, e, &items, out);
}

fn toolbar(ui: &mut Ui, map: &mut DmxMapUi, e: &mut Engine, items: &[Item]) {
    ui.horizontal(|ui| {
        if m::action_on(ui, "Undo", false, !map.undo.is_empty()).on_hover_text("Put the lights back where they were before the last change made here").clicked() {
            if let Some(back) = map.undo.pop() {
                e.readdress(&back);
            }
        }
        let gaps = all_gaps(items);
        if m::action_on(ui, "Close the gaps", false, !gaps.is_empty())
            .on_hover_text("Every light right after the one before it, from channel 1, in the order they are in now")
            .clicked()
        {
            apply(map, e, &gaps);
        }
        ui.add_space(8.0);
        for (text, tip, z) in [("−", "Smaller", Some(1.0 / 1.5)), ("Fit", "Fit the lights in the window", None), ("+", "Bigger", Some(1.5))] {
            let selected = z.is_none() && map.zoom.is_none();
            if m::pill_sized(ui, text, selected, 34.0).on_hover_text(tip).clicked() {
                map.zoom = z.map(|z| (map.ppc * z).min(MAX_ZOOM));
            }
        }
        if m::pill(ui, "All 512", false).on_hover_text("Show the whole universe").clicked() {
            map.zoom = Some(0.0);
        }
        ui.add_space(8.0);
        if m::switch(ui, map.packed, "Keep them packed (no gaps)", true)
            .on_hover_text("After each move every light goes right after the one before it")
            .clicked()
        {
            map.packed = !map.packed;
            if map.packed {
                apply(map, e, &gaps);
            }
        }
    });
}

/// Pixels per channel that fit the lights (and a little free line after them) in `width`.
fn fit_zoom(map: &mut DmxMapUi, width: f32, items: &[Item]) -> f32 {
    let need = (items.iter().map(|i| i.end()).max().unwrap_or(0) + 16).div_ceil(32) * 32;
    map.span = map.span.max(need).clamp(48, CHANNELS);
    ((width - 2.0 * PAD - 14.0) / map.span as f32).clamp(1.0, MAX_ZOOM)
}

/// The moves that close the gaps on every universe.
fn all_gaps(items: &[Item]) -> Vec<(u32, usize, u16)> {
    let mut unis: Vec<usize> = items.iter().map(|i| i.universe).collect();
    unis.sort_unstable();
    unis.dedup();
    let mut out = Vec::new();
    for u in unis {
        let line: Vec<Block> = items.iter().filter(|i| i.universe == u).map(Item::block).collect();
        for (id, s) in dmxline::close_gaps(&line).unwrap_or_default() {
            out.push((id, u, s as u16));
        }
    }
    out
}

/// Give lights new addresses (one Undo step).
fn apply(map: &mut DmxMapUi, e: &mut Engine, moves: &[(u32, usize, u16)]) {
    if moves.is_empty() {
        return;
    }
    let before: Vec<(u32, usize, u16)> = moves.iter().filter_map(|&(id, ..)| e.show.fixture(id).map(|f| (id, f.universe, f.address))).collect();
    e.readdress(moves);
    map.undo.push(before);
    if map.undo.len() > 100 {
        map.undo.remove(0);
    }
}

/// Light `id` dropped at `want` on `universe`.
fn plan(items: &[Item], id: u32, universe: usize, want: usize, packed: bool) -> Option<Plan> {
    let me = items.iter().find(|i| i.id == id)?;
    let others: Vec<Block> = items.iter().filter(|i| i.universe == universe && i.id != id).map(Item::block).collect();
    let p = dmxline::place(&others, me.len, want)?;
    let mut moves: Vec<(u32, usize, u16)> = p.moved.iter().map(|&(i, s)| (i, universe, s as u16)).collect();
    let mut start = p.start;
    if packed {
        let set = |moves: &mut Vec<(u32, usize, u16)>, i: u32, u: usize, s: usize| match moves.iter_mut().find(|m| m.0 == i) {
            Some(m) => *m = (i, u, s as u16),
            None => moves.push((i, u, s as u16)),
        };
        let mut line = dmxline::apply(&others, &p.moved);
        line.push(Block::new(id, p.start, me.len));
        for (i, s) in dmxline::close_gaps(&line)? {
            if i == id {
                start = s;
            } else {
                set(&mut moves, i, universe, s);
            }
        }
        // the universe it left closes up too
        if me.universe != universe {
            let old: Vec<Block> = items.iter().filter(|i| i.universe == me.universe && i.id != id).map(Item::block).collect();
            for (i, s) in dmxline::close_gaps(&old).unwrap_or_default() {
                set(&mut moves, i, me.universe, s);
            }
        }
    }
    moves.push((id, universe, start as u16));
    moves.retain(|&(i, u, a)| items.iter().any(|x| x.id == i && (x.universe != u || x.start != a as usize)));
    Some(Plan { universe, start, moves, full: false })
}

/// Rows for the lights of one universe so that lights sharing addresses don't hide each other: (id, row).
fn lanes(blocks: &[(u32, usize, usize)]) -> (Vec<(u32, usize)>, usize) {
    let mut order: Vec<&(u32, usize, usize)> = blocks.iter().collect();
    order.sort_by_key(|b| (b.1, b.0));
    let mut ends: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    for &&(id, start, len) in &order {
        let lane = match ends.iter().position(|&e| e < start) {
            Some(l) => l,
            None => {
                ends.push(0);
                ends.len() - 1
            }
        };
        ends[lane] = start + len - 1;
        out.push((id, lane));
    }
    (out, ends.len().max(1))
}

fn line(ui: &mut Ui, map: &mut DmxMapUi, e: &mut Engine, items: &[Item], out: &mut Out) {
    let ctx = ui.ctx().clone();
    let view_w = ui.available_width();
    let all = ((view_w - 2.0 * PAD - 14.0) / CHANNELS as f32).max(0.5);
    // Ctrl + scroll zooms
    if ui.rect_contains_pointer(ui.max_rect()) {
        let z = ui.input(|i| i.zoom_delta());
        if z != 1.0 {
            map.zoom = Some((map.ppc * z).min(MAX_ZOOM));
        }
    }
    let fit = fit_zoom(map, view_w, items);
    let ppc = map.zoom.unwrap_or(fit).clamp(all, MAX_ZOOM);
    map.ppc = ppc;
    let universes = e.show.settings.universes.max(1).max(items.iter().map(|i| i.universe + 1).max().unwrap_or(1));
    let pointer = ctx.pointer_interact_pos();
    if map.drag.is_some() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if let Some(d) = map.drag.as_mut() {
            d.cancelled = true;
        }
    }
    // where the light being dragged would land (the lines as they were on the screen last frame)
    let dragged = map.drag.filter(|d| !d.cancelled);
    let plan = dragged.and_then(|d| {
        let ptr = pointer?;
        let me = items.iter().find(|i| i.id == d.id)?;
        let u = map
            .bars
            .iter()
            .enumerate()
            .min_by(|a, b| (ptr.y - a.1.y_range().clamp(ptr.y)).abs().total_cmp(&(ptr.y - b.1.y_range().clamp(ptr.y)).abs()))
            .map(|(u, _)| u)
            .unwrap_or(me.universe);
        let left = map.bars.get(u)?.left();
        let want = ((ptr.x - left) / ppc - d.grab).round().max(0.0) as usize + 1;
        // no room: the ghost shows where it was asked for, in red
        Some(plan(items, d.id, u, want, map.packed).unwrap_or(Plan { universe: u, start: want.min(CHANNELS + 1 - me.len.min(CHANNELS)), moves: Vec::new(), full: true }))
    });
    let no_room = plan.as_ref().is_some_and(|p| p.full);
    // where each light is drawn: where the drop would put it
    let target = |it: &Item| -> (usize, usize) {
        if !no_room {
            if let Some(&(_, u, a)) = plan.as_ref().and_then(|p| p.moves.iter().find(|m| m.0 == it.id)) {
                return (u, a as usize);
            }
        }
        (it.universe, it.start)
    };
    let shared = sharing(items);
    let mut bars = Vec::new();
    let mut drop_now = false;
    let mut grab_now: Option<Drag> = None;
    egui::ScrollArea::both().id_salt("dmxmap-line").auto_shrink([false, false]).drag_to_scroll(false).show(ui, |ui| {
        let clip = ui.clip_rect();
        // rows per universe first: the height of each
        let mut rows: Vec<(Vec<(u32, usize)>, usize)> = Vec::new();
        for u in 0..universes {
            let mut blocks: Vec<(u32, usize, usize)> = items.iter().filter(|i| target(i).0 == u && Some(i.id) != dragged.map(|d| d.id)).map(|i| (i.id, target(i).1, i.len)).collect();
            if let (Some(p), Some(d)) = (plan.as_ref().filter(|p| p.universe == u && !no_room), dragged) {
                blocks.push((d.id, p.start, items.iter().find(|i| i.id == d.id).map(|i| i.len).unwrap_or(1)));
            }
            rows.push(lanes(&blocks));
        }
        let height: f32 = rows.iter().map(|r| HEAD + RULER + r.1 as f32 * (LANE + LANE_GAP) + AFTER).sum();
        let width = CHANNELS as f32 * ppc + 2.0 * PAD + 70.0;
        let (all_r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let p = ui.painter().clone();
        let mut y = all_r.top();
        for (u, (lane_of, n_lanes)) in rows.iter().enumerate() {
            let x0 = all_r.left() + PAD;
            let x_of = |ch: f32| x0 + (ch - 1.0) * ppc;
            // title, kept at the left of what shows
            let used: usize = {
                let mut ch = vec![false; CHANNELS];
                for it in items.iter().filter(|i| i.universe == u) {
                    for c in it.start - 1..it.end().min(CHANNELS) {
                        ch[c] = true;
                    }
                }
                ch.iter().filter(|c| **c).count()
            };
            let title = p.layout_no_wrap(format!("Universe {}", u + 1), bold(13.5), ink());
            let tx = clip.left().max(all_r.left()) + PAD;
            let tw = title.size().x;
            p.galley(pos2(tx, y + 3.0), title, ink());
            p.text(
                pos2(tx + tw + 10.0, y + 4.0),
                Align2::LEFT_TOP,
                format!("{used} of {CHANNELS} channels used, {} free", CHANNELS - used),
                m::font(12.0),
                muted(),
            );
            y += HEAD;
            // the channel numbers
            let step = [1usize, 2, 5, 10, 20, 50, 100].into_iter().find(|s| *s as f32 * ppc >= 30.0).unwrap_or(100);
            let mut ch = 1usize;
            while ch <= CHANNELS {
                let cx = x_of(ch as f32) + ppc / 2.0;
                p.text(pos2(cx, y + RULER - 3.0), Align2::CENTER_BOTTOM, ch.to_string(), m::font(10.5), faint());
                p.line_segment([pos2(cx, y + RULER - 2.0), pos2(cx, y + RULER + 2.0)], Stroke::new(1.0_f32, faint()));
                ch = if ch == 1 { step } else { ch + step };
            }
            y += RULER;
            let bar_h = *n_lanes as f32 * (LANE + LANE_GAP) - LANE_GAP;
            let bar = Rect::from_min_size(pos2(x0, y), vec2(CHANNELS as f32 * ppc, bar_h));
            bars.push(bar);
            // the free line: channel lines where there is room for them
            p.rect(bar, 6.0, page(), Stroke::new(1.0_f32, card_border()), StrokeKind::Inside);
            if ppc >= 6.0 {
                for c in 1..CHANNELS {
                    let x = x_of(c as f32 + 1.0);
                    if x > clip.left() - 2.0 && x < clip.right() + 2.0 {
                        let strong = (c % 10) == 0;
                        let col = if strong { card_border() } else { bar_line().gamma_multiply(0.6) };
                        p.line_segment([pos2(x, bar.top() + 3.0), pos2(x, bar.bottom() - 3.0)], Stroke::new(1.0_f32, col));
                    }
                }
            }
            p.text(pos2(bar.right() + 8.0, bar.center().y), Align2::LEFT_CENTER, "end", m::font(11.0), faint());
            let lane_y = |l: usize| bar.top() + l as f32 * (LANE + LANE_GAP);
            // where the dragged light lands
            if let (Some(pl), Some(d)) = (plan.as_ref().filter(|p| p.universe == u), dragged) {
                let len = items.iter().find(|i| i.id == d.id).map(|i| i.len).unwrap_or(1);
                let lane = lane_of.iter().find(|l| l.0 == d.id).map(|l| l.1).unwrap_or(0);
                let r = Rect::from_min_size(pos2(x_of(pl.start as f32), lane_y(lane)), vec2(len as f32 * ppc, LANE)).shrink2(vec2(1.0, 0.0));
                let col = if no_room { RED } else { ACCENT };
                p.rect_filled(r, 7.0, col.gamma_multiply(0.12));
                dashed_rect(&p, r, col);
            }
            // the lights
            for it in items.iter().filter(|i| target(i).0 == u) {
                if Some(it.id) == dragged.map(|d| d.id) {
                    continue;
                }
                let (_, start) = target(it);
                let shown = ctx.animate_value_with_time(Id::new(("dmxmap-x", it.id)), start as f32, 0.15);
                let lane = lane_of.iter().find(|l| l.0 == it.id).map(|l| l.1).unwrap_or(0);
                let r = Rect::from_min_size(pos2(x_of(shown), lane_y(lane)), vec2(it.len as f32 * ppc, LANE)).shrink2(vec2(1.0, 0.0));
                let resp = ui.interact(r, Id::new(("dmxmap-block", it.id)), Sense::click_and_drag());
                if ui.is_rect_visible(r) {
                    let moved = map.was.get(&it.id).is_some_and(|&(wu, wa)| (wu, wa as usize) != (u, start));
                    let look = Look { hover: resp.hovered() && map.drag.is_none(), picked: map.picked == Some(it.id), shared: shared.contains(&it.id), moved, lifted: false };
                    paint_block(&p, r, it, start, ppc, &look);
                }
                if resp.drag_started() {
                    let at = resp.interact_pointer_pos().map(|q| (q.x - r.left()) / ppc).unwrap_or(0.0);
                    grab_now = Some(Drag { id: it.id, grab: at, cancelled: false });
                    map.picked = Some(it.id);
                }
                if resp.clicked() {
                    map.picked = Some(it.id);
                    e.selected = std::iter::once(it.id).collect();
                }
                if resp.double_clicked() {
                    out.edit = e.show.patch.iter().position(|f| f.id == it.id);
                }
                if map.drag.is_none() {
                    let uni = if universes > 1 { format!(", universe {}", it.universe + 1) } else { String::new() };
                    let ch = if it.len == 1 { format!("DMX {}{uni}", it.start) } else { format!("DMX {}–{}{uni}", it.start, it.end()) };
                    resp.on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text(format!("{}\n{}\n{ch}\n\nDrag it along the line to move it. Double-click for its options.", it.label, it.kind));
                }
            }
            y += bar_h + LANE_GAP + AFTER;
        }
        // the light being dragged, under the pointer
        if let (Some(d), Some(ptr)) = (map.drag, pointer) {
            if let Some(it) = items.iter().find(|i| i.id == d.id) {
                let resp_id = Id::new(("dmxmap-block", it.id));
                let top = plan.as_ref().and_then(|p| bars.get(p.universe)).map(|b| b.top()).unwrap_or(ptr.y - LANE / 2.0);
                let r = Rect::from_min_size(pos2(ptr.x - d.grab * ppc, top - 6.0), vec2(it.len as f32 * ppc, LANE));
                let resp = ui.interact(r, resp_id, Sense::click_and_drag());
                if !d.cancelled {
                    let fp = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("dmxmap-drag")));
                    let start = plan.as_ref().map(|p| p.start).unwrap_or(it.start);
                    paint_block(&fp, r, it, start, ppc, &Look { hover: false, picked: true, shared: false, moved: false, lifted: true });
                    // what dropping it here does
                    let text = match plan.as_ref() {
                        _ if no_room => "No room here: this universe is full".to_string(),
                        Some(p) => {
                            let end = p.start + it.len - 1;
                            let others = p.moves.iter().filter(|m| m.0 != it.id).count();
                            let uni = if universes > 1 { format!(", universe {}", p.universe + 1) } else { String::new() };
                            match others {
                                0 => format!("DMX {}–{end}{uni}", p.start),
                                1 => format!("DMX {}–{end}{uni} · 1 light moves along", p.start),
                                k => format!("DMX {}–{end}{uni} · {k} lights move along", p.start),
                            }
                        }
                        None => String::new(),
                    };
                    if !text.is_empty() {
                        let g = fp.layout_no_wrap(text, bold(12.5), Color32::WHITE);
                        let tr = Rect::from_min_size(pos2(r.left(), r.top() - g.size().y - 12.0), g.size() + vec2(16.0, 8.0));
                        fp.rect_filled(tr, 6.0, if no_room { RED } else { ACCENT });
                        fp.galley(tr.min + vec2(8.0, 4.0), g, Color32::WHITE);
                    }
                    // near the edges the line scrolls along
                    let edge = 48.0;
                    let dx = if ptr.x > clip.right() - edge {
                        -(ptr.x - (clip.right() - edge)).min(edge) * 0.4
                    } else if ptr.x < clip.left() + edge {
                        ((clip.left() + edge) - ptr.x).min(edge) * 0.4
                    } else {
                        0.0
                    };
                    if dx != 0.0 {
                        ui.scroll_with_delta(vec2(dx, 0.0));
                    }
                    ctx.request_repaint();
                }
                if resp.drag_stopped() || !ctx.input(|i| i.pointer.any_down()) {
                    drop_now = !d.cancelled && !no_room;
                    map.drag = None;
                }
            } else {
                map.drag = None;
            }
        }
    });
    map.bars = bars;
    if let Some(g) = grab_now {
        map.drag = Some(g);
    }
    if let Some(p) = plan.filter(|_| drop_now) {
        if !p.moves.is_empty() {
            let others = p.moves.iter().filter(|m| Some(m.0) != map.picked).count();
            apply(map, e, &p.moves);
            if others > 0 {
                out.status = Some(match others {
                    1 => "1 other light moved along to make room".to_string(),
                    k => format!("{k} other lights moved along to make room"),
                });
            }
        }
    }
}

/// The lights that share DMX channels with another light.
fn sharing(items: &[Item]) -> HashSet<u32> {
    let mut out = HashSet::new();
    for a in items {
        for b in items {
            if a.id != b.id && a.universe == b.universe && a.start <= b.end() && b.start <= a.end() {
                out.insert(a.id);
            }
        }
    }
    out
}

struct Look {
    hover: bool,
    picked: bool,
    shared: bool,
    /// Its address isn't the one it had when the window opened.
    moved: bool,
    /// Being dragged: a shadow under it.
    lifted: bool,
}

/// Soft fills and stronger stripes, one pair per kind of light.
const TINTS: [(Color32, Color32); 6] = [
    (Color32::from_rgb(0xE3, 0xF4, 0xFB), Color32::from_rgb(0x24, 0xA0, 0xCD)),
    (Color32::from_rgb(0xEE, 0xE9, 0xFB), Color32::from_rgb(0x7B, 0x5C, 0xD6)),
    (Color32::from_rgb(0xFB, 0xE9, 0xF3), Color32::from_rgb(0xD0, 0x4C, 0x9A)),
    (Color32::from_rgb(0xFD, 0xF1, 0xDF), Color32::from_rgb(0xE0, 0x8A, 0x00)),
    (Color32::from_rgb(0xE6, 0xF6, 0xEC), Color32::from_rgb(0x2E, 0xA0, 0x5A)),
    (Color32::from_rgb(0xE8, 0xEE, 0xF6), Color32::from_rgb(0x5C, 0x7A, 0x9E)),
];

/// A light on the line: its kind's colour, start address top left (the last channel top right when there is room),
/// its picture and name, and a tick for each channel along the bottom.
fn paint_block(p: &egui::Painter, r: Rect, it: &Item, start: usize, ppc: f32, look: &Look) {
    let (fill, stripe) = TINTS[it.tint % TINTS.len()];
    let fill = themed(fill);
    if look.lifted {
        p.rect_filled(r.translate(vec2(0.0, 4.0)).expand(2.0), 9.0, Color32::from_black_alpha(50));
    }
    let stroke = if look.picked || look.lifted {
        Stroke::new(2.0_f32, ACCENT)
    } else if look.hover {
        Stroke::new(1.5_f32, ACCENT)
    } else if look.shared {
        Stroke::new(1.5_f32, warn_col())
    } else {
        Stroke::new(1.0_f32, themed(stripe.gamma_multiply(0.5)))
    };
    p.rect(r, 7.0, if look.shared { themed(Color32::from_rgb(0xFF, 0xF1, 0xDE)) } else { fill }, Stroke::NONE, StrokeKind::Inside);
    let stripe_r = Rect::from_min_size(r.min, vec2(r.width(), 4.0));
    p.rect_filled(stripe_r, egui::CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 }, if look.shared { warn_col() } else { stripe });
    p.rect_stroke(r, 7.0, stroke, StrokeKind::Inside);
    let w = r.width();
    if ppc >= 6.0 {
        for c in 1..it.len {
            let x = r.left() + c as f32 * ppc;
            p.line_segment([pos2(x, r.bottom() - 6.0), pos2(x, r.bottom() - 2.0)], Stroke::new(1.0_f32, themed(stripe.gamma_multiply(0.45))));
        }
    }
    let end = start + it.len - 1;
    let ng = p.layout_no_wrap(start.to_string(), bold(13.0), accent_dark());
    let nw = ng.size().x;
    if w >= nw + 8.0 {
        p.galley(pos2(r.left() + 5.0, r.top() + 7.0), ng, accent_dark());
        if it.len > 1 {
            let eg = p.layout_no_wrap(format!("–{end}"), m::font(11.0), muted());
            if w >= nw + eg.size().x + 18.0 {
                let ex = r.right() - 5.0 - eg.size().x;
                p.galley(pos2(ex, r.top() + 8.5), eg, muted());
            }
        }
    }
    let side = (w - 8.0).min(LANE - 7.0 - 18.0 - 19.0).min(40.0);
    if side >= 14.0 {
        assets::paint_fit(p, Rect::from_center_size(pos2(r.center().x, r.top() + 25.0 + side / 2.0), vec2(side, side)), &it.tex);
    }
    if w >= 30.0 {
        let mut job = egui::text::LayoutJob::simple_singleline(it.label.clone(), m::font(11.5), ink());
        job.wrap = egui::text::TextWrapping::truncate_at_width(w - 10.0);
        let g = p.layout_job(job);
        p.galley(pos2(r.center().x - g.size().x / 2.0, r.bottom() - 19.0), g, ink());
    }
    if look.moved && w >= 14.0 {
        p.circle_filled(pos2(r.right() - 6.0, r.bottom() - 9.0), 3.5, CHANGED);
    }
}

fn dashed_rect(p: &egui::Painter, r: Rect, col: Color32) {
    let s = Stroke::new(1.5_f32, col);
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    for k in 0..4 {
        p.extend(egui::Shape::dashed_line(&[pts[k], pts[k + 1]], s, 5.0, 4.0));
    }
}

/// Orange for "this needs fixing" (as in Add lights).
fn warn_col() -> Color32 {
    themed(Color32::from_rgb(0xC0, 0x62, 0x00))
}

/// Under the line: the picked light (its address, what to set on the light, a channel left / right) and the lights
/// whose address changed since the window opened.
fn details(ui: &mut Ui, map: &mut DmxMapUi, e: &mut Engine, items: &[Item], out: &mut Out) {
    egui::Frame::default()
        .fill(bg())
        .stroke(Stroke::new(1.0_f32, card_border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(ui.available_height() - 2.0);
            egui::ScrollArea::vertical().id_salt("dmxmap-details").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                let multi = items.iter().map(|i| i.universe).max().unwrap_or(0) > 0 || e.show.settings.universes > 1;
                match map.picked.and_then(|id| items.iter().find(|i| i.id == id)) {
                    Some(it) => {
                        ui.horizontal(|ui| {
                            let (pr, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                            assets::paint_fit(ui.painter(), pr, &it.tex);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
                                ui.label(egui::RichText::new(&it.label).font(bold(14.5)).color(ink()));
                                let ch = if it.len == 1 { format!("DMX {}", it.start) } else { format!("DMX {}–{} ({} channels)", it.start, it.end(), it.len) };
                                let uni = if multi { format!(" · universe {}", it.universe + 1) } else { String::new() };
                                let was = match map.was.get(&it.id) {
                                    Some(&(u, a)) if (u, a as usize) != (it.universe, it.start) => {
                                        if u != it.universe { format!(" · was {a} on universe {}", u + 1) } else { format!(" · was {a}") }
                                    }
                                    _ => String::new(),
                                };
                                ui.label(egui::RichText::new(format!("{} · {ch}{uni}{was}", it.kind)).size(12.0).color(muted()));
                                let a = it.start;
                                ui.label(egui::RichText::new(format!("On the light: set its DMX address to {a} (A{a:03} or d{a:03} on its display).")).size(12.0).color(ink()));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if m::action(ui, "Options…", false).on_hover_text("Its address, universe and options in Add lights").clicked() {
                                    out.edit = e.show.patch.iter().position(|f| f.id == it.id);
                                }
                                if !map.packed {
                                    let next = plan(items, it.id, it.universe, it.start + 1, false).filter(|p| p.start == it.start + 1);
                                    if m::pill_on(ui, "1 ▶", false, 40.0, next.is_some()).on_hover_text("One channel up (lights in the way move along)").clicked() {
                                        if let Some(p) = next {
                                            apply(map, e, &p.moves);
                                        }
                                    }
                                    let prev = (it.start > 1).then(|| plan(items, it.id, it.universe, it.start - 1, false)).flatten().filter(|p| p.start + 1 == it.start);
                                    if m::pill_on(ui, "◀ 1", false, 40.0, prev.is_some()).on_hover_text("One channel down, when it is free").clicked() {
                                        if let Some(p) = prev {
                                            apply(map, e, &p.moves);
                                        }
                                    }
                                }
                            });
                        });
                    }
                    None => m::hint(ui, "Click a light to see its address and what to set on the light itself. Double-click it for its options."),
                }
                // the lights to set again on the fixture
                let mut changed: Vec<&Item> = items.iter().filter(|i| map.was.get(&i.id).is_some_and(|&(u, a)| (u, a as usize) != (i.universe, i.start))).collect();
                changed.sort_by_key(|i| (i.universe, i.start));
                if !changed.is_empty() {
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("Set the new address on these lights:").font(bold(12.5)).color(ink()));
                        for it in changed {
                            let uni = if multi { format!(" (U{})", it.universe + 1) } else { String::new() };
                            let text = format!("{} → {}{uni}", it.label, it.start);
                            if m::pill(ui, &text, map.picked == Some(it.id)).on_hover_text("Click to see it").clicked() {
                                map.picked = Some(it.id);
                                e.selected = std::iter::once(it.id).collect();
                            }
                        }
                    });
                }
            });
        });
}

/// A small picture of the DMX line for Add lights: each universe with lights as a strip, each light a block in its
/// kind's colour (orange where lights share addresses). Click it to open the DMX addresses window.
pub(super) fn mini_line(ui: &mut Ui, show: &mothdmx_core::show::Show) -> egui::Response {
    let mut unis: Vec<usize> = show.patch.iter().map(|f| f.universe).collect();
    unis.sort_unstable();
    unis.dedup();
    let row = 22.0;
    let width = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(width, unis.len() as f32 * (row + 4.0) + 14.0), Sense::click());
    let p = ui.painter();
    let blocks: Vec<(usize, usize, usize, usize)> = show.patch.iter().map(|f| (f.universe, f.address.max(1) as usize, show.def_of(f).channel_count().max(1), f.def)).collect();
    let span = (blocks.iter().map(|b| b.1 + b.2 - 1).max().unwrap_or(0) + 8).clamp(32, CHANNELS);
    let ppc = width / span as f32;
    for (k, &u) in unis.iter().enumerate() {
        let bar = Rect::from_min_size(pos2(r.left(), r.top() + k as f32 * (row + 4.0)), vec2(width, row));
        p.rect(bar, 4.0, page(), Stroke::new(1.0_f32, if resp.hovered() { ACCENT } else { card_border() }), StrokeKind::Inside);
        for &(_, start, len, def) in blocks.iter().filter(|b| b.0 == u) {
            let shares = blocks.iter().filter(|o| o.0 == u && o.1 <= start + len - 1 && start <= o.1 + o.2 - 1).count() > 1;
            let br = Rect::from_min_size(pos2(bar.left() + (start - 1) as f32 * ppc, bar.top()), vec2(len as f32 * ppc, row)).shrink(1.0);
            let (fill, stripe) = TINTS[def % TINTS.len()];
            p.rect(br, 3.0, if shares { themed(Color32::from_rgb(0xFF, 0xF1, 0xDE)) } else { themed(fill) }, Stroke::new(1.0_f32, if shares { warn_col() } else { stripe }), StrokeKind::Inside);
            let g = p.layout_no_wrap(start.to_string(), m::font(10.5), ink());
            if br.width() >= g.size().x + 4.0 {
                p.galley(pos2(br.left() + 2.5, br.center().y - g.size().y / 2.0), g, ink());
            }
        }
    }
    p.text(pos2(r.left(), r.bottom()), Align2::LEFT_BOTTOM, "1", m::font(10.0), faint());
    p.text(pos2(r.right(), r.bottom()), Align2::RIGHT_BOTTOM, span.to_string(), m::font(10.0), faint());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Your lights on the DMX line. Click to drag them to new addresses.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_that_share_addresses_get_a_row_each() {
        let (rows, n) = lanes(&[(1, 1, 12), (2, 1, 12), (3, 13, 8), (4, 20, 4)]);
        let row = |id| rows.iter().find(|r| r.0 == id).unwrap().1;
        assert_eq!(n, 2);
        assert_eq!((row(1), row(2), row(3)), (0, 1, 0));
        // 4 overlaps 3 (20 is 3's last channel)
        assert_eq!(row(4), 1);
    }
}
