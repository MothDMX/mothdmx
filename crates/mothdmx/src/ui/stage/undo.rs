//! Undo and redo in the 3D stage (Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z, the Undo / Redo buttons): one list of steps, newest
//! last. A change to the room (its size, the raised ceiling, its objects) or to how the lights sit in it (their place,
//! how they are mounted, where the ones that can't move point, the walls they are up against) is noticed by `watch`
//! once it has settled (no mouse button down, no field being typed in), wherever it was made, so a new control never
//! has to remember to keep a step. Aiming heads writes pan / tilt into the programmer, which `watch` leaves alone
//! (shapes and faders change it all the time): `keep_aim` keeps those values before an aim.

use super::props;
use eframe::egui;
use mothdmx_core::engine::Engine;
use mothdmx_core::fixture::{ChannelRole, Mount, Zone};
use mothdmx_core::show::Stage;
use std::cmp::Ordering;

/// Steps kept each way (a step is a copy of the room and the mounts: small).
const KEPT: usize = 60;

/// The room and how every light sits in it.
#[derive(Clone, PartialEq)]
struct Rig {
    stage: Stage,
    lights: Vec<(u32, Mount, Vec<Zone>)>,
}

impl Rig {
    fn of(e: &Engine) -> Rig {
        Rig { stage: e.show.stage.clone(), lights: e.show.patch.iter().map(|f| (f.id, f.mount, f.keep_out.clone())).collect() }
    }

    /// The same lights as `o` (none added or taken out since).
    fn same_lights(&self, o: &Rig) -> bool {
        self.lights.len() == o.lights.len() && self.lights.iter().zip(&o.lights).all(|(a, b)| a.0 == b.0)
    }

    fn put_back(&self, e: &mut Engine) {
        e.show.stage = self.stage.clone();
        for (id, mount, keep_out) in &self.lights {
            if let Some(f) = e.show.patch.iter_mut().find(|f| f.id == *id) {
                f.mount = *mount;
                f.keep_out.clone_from(keep_out);
            }
        }
    }
}

/// How things were before a step (or, on the redo list, after it).
#[derive(Clone)]
struct Step {
    rig: Rig,
    /// The user's pan / tilt values on the heads it aimed (None: not set, the head was free).
    values: Vec<(usize, Option<u8>)>,
    /// The room object picked then.
    picked: Option<usize>,
    /// What the step did, for the toast and the menu: "moving Spot 1".
    what: String,
}

#[derive(Clone, Default)]
struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The rig when nothing was last being changed, and the room object picked then.
    settled: Option<(Rig, Option<usize>)>,
    /// An aim was kept since `settled`: the change to the rig that comes with it (lights that can't move point with
    /// `Mount::aim`) is part of that step.
    aiming: bool,
    /// The pass `watch` last ran in (a gap: the window was shut, start again from how things are).
    pass: u64,
    /// What the change being made is called, when the control making it knows better (`call_it`).
    name: Option<String>,
}

fn id() -> egui::Id {
    egui::Id::new("stage-undo")
}

/// (`get_temp` would copy every step.)
fn with<R>(ctx: &egui::Context, f: impl FnOnce(&mut History) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<History>(id())))
}

fn push(h: &mut History, step: Step) {
    h.undo.push(step);
    if h.undo.len() > KEPT {
        h.undo.remove(0);
    }
    h.redo.clear();
}

/// The rig changed since it last settled: that becomes a step (unless it came with an aim, which kept its own).
fn settle(h: &mut History, now: Rig, picked: Option<usize>, e: &Engine) {
    let name = h.name.take();
    match h.settled.take() {
        Some((before, was)) if before != now => {
            if !h.aiming {
                let what = name.unwrap_or_else(|| what_changed(&before, &now, e));
                push(h, Step { rig: before, values: Vec::new(), picked: was, what });
            }
        }
        _ => {}
    }
    h.settled = Some((now, picked));
    h.aiming = false;
}

/// Once a frame while the 3D stage is open, after it is drawn: a change to the rig that has settled becomes a step.
/// `busy`: something is being changed right now (a mouse button is down, a field is being typed in).
pub(super) fn watch(ctx: &egui::Context, e: &Engine, busy: bool) {
    let now = Rig::of(e);
    let picked = props::picked(ctx, &e.show.stage);
    let pass = ctx.cumulative_pass_nr();
    with(ctx, |h| {
        let gap = pass > h.pass + 1;
        h.pass = pass;
        if gap || !h.settled.as_ref().is_some_and(|(r, _)| r.same_lights(&now)) {
            // a first look, the window was shut, or lights were added or taken out: nothing to undo in that
            h.settled = Some((now, picked));
            h.aiming = false;
        } else if !busy {
            settle(h, now, picked, e);
        }
    });
}

/// Keep how the selected heads are aimed (and the rig), before aiming them in the room.
pub(super) fn keep_aim(ctx: &egui::Context, e: &Engine) {
    let ids: Vec<u32> = e.show.patch.iter().filter(|f| e.selected.contains(&f.id)).map(|f| f.id).collect();
    if ids.is_empty() {
        return;
    }
    let mut values = Vec::new();
    for f in e.show.patch.iter().filter(|f| ids.contains(&f.id)) {
        for (c, ch) in e.show.def_of(f).channels.iter().enumerate() {
            if matches!(ch.role, ChannelRole::Pan | ChannelRole::PanFine | ChannelRole::Tilt | ChannelRole::TiltFine) {
                values.push((f.slot(c), e.programmer.get(&f.slot(c)).copied()));
            }
        }
    }
    let now = Rig::of(e);
    let picked = props::picked(ctx, &e.show.stage);
    let pass = ctx.cumulative_pass_nr();
    with(ctx, |h| {
        // a change still settling is a step of its own (not one made while the window was shut)
        if pass <= h.pass + 1 && h.settled.as_ref().is_some_and(|(r, _)| r.same_lights(&now)) {
            settle(h, now.clone(), picked, e);
        }
        push(h, Step { rig: now.clone(), values, picked, what: format!("aiming {}", names(e, &ids)) });
        h.settled = Some((now, picked));
        h.aiming = true;
    });
}

/// What the change starting now is called ("moving Spot 1"), when the words `watch` would find are wrong (dragging
/// one light pins the others where they are, so they all change).
pub(super) fn call_it(ctx: &egui::Context, what: String) {
    with(ctx, |h| h.name = Some(what));
}

pub(super) fn can_undo(ctx: &egui::Context) -> bool {
    with(ctx, |h| !h.undo.is_empty())
}

pub(super) fn can_redo(ctx: &egui::Context) -> bool {
    with(ctx, |h| !h.redo.is_empty())
}

/// What Undo would undo: "moving Spot 1".
pub(super) fn next(ctx: &egui::Context) -> Option<String> {
    with(ctx, |h| h.undo.last().map(|s| s.what.clone()))
}

/// Undo the last step; what it did, None when there was nothing to undo.
pub(super) fn undo(ctx: &egui::Context, e: &mut Engine) -> Option<String> {
    swap(ctx, e, true)
}

/// Do the last undone step again.
pub(super) fn redo(ctx: &egui::Context, e: &mut Engine) -> Option<String> {
    swap(ctx, e, false)
}

/// Another location was opened: its rig has nothing to undo.
pub(super) fn forget(ctx: &egui::Context) {
    with(ctx, |h| *h = History::default());
}

fn swap(ctx: &egui::Context, e: &mut Engine, back: bool) -> Option<String> {
    // a change made this frame, not noticed yet, is the one to undo
    let now = Rig::of(e);
    let picked = props::picked(ctx, &e.show.stage);
    let step = with(ctx, |h| {
        if back && h.settled.as_ref().is_some_and(|(r, _)| r.same_lights(&now)) {
            settle(h, now, picked, e);
        }
        if back { h.undo.pop() } else { h.redo.pop() }
    })?;
    // how things are now, to go the other way
    let other = Step {
        rig: Rig::of(e),
        values: step.values.iter().map(|(slot, _)| (*slot, e.programmer.get(slot).copied())).collect(),
        picked,
        what: step.what.clone(),
    };
    step.rig.put_back(e);
    for (slot, v) in &step.values {
        match v {
            Some(v) => {
                e.programmer.insert(*slot, *v);
            }
            None => {
                e.programmer.remove(slot);
            }
        }
    }
    props::pick(ctx, step.picked);
    let now = Rig::of(e);
    with(ctx, |h| {
        if back {
            h.redo.push(other);
        } else {
            h.undo.push(other);
        }
        h.settled = Some((now, step.picked));
        h.aiming = false;
    });
    Some(step.what)
}

/// "Spot 1", or "3 lights".
fn names(e: &Engine, ids: &[u32]) -> String {
    match ids {
        [one] => e.show.fixture(*one).map(|f| f.label.clone()).unwrap_or_else(|| "a light".into()),
        _ => format!("{} lights", ids.len()),
    }
}

/// What changed from `a` to `b`, in a few words: "moving Spot 1", "adding Table".
fn what_changed(a: &Rig, b: &Rig, e: &Engine) -> String {
    let (pa, pb) = (&a.stage.props, &b.stage.props);
    if pa != pb {
        return match pb.len().cmp(&pa.len()) {
            Ordering::Greater => format!("adding {}", pb.last().map(|q| q.title()).unwrap_or("a thing")),
            Ordering::Less => match pa.iter().find(|q| !pb.contains(q)) {
                Some(q) => format!("taking out {}", q.title()),
                None => "taking a thing out of the room".into(),
            },
            Ordering::Equal => match pa.iter().zip(pb).find(|(x, y)| x != y) {
                Some((q, _)) => format!("changing {}", q.title()),
                None => "changing the room's objects".into(),
            },
        };
    }
    if a.stage != b.stage {
        return "changing the room".into();
    }
    let changed: Vec<(&(u32, Mount, Vec<Zone>), &(u32, Mount, Vec<Zone>))> = a.lights.iter().zip(&b.lights).filter(|(x, y)| x != y).collect();
    let ids: Vec<u32> = changed.iter().map(|(x, _)| x.0).collect();
    let who = names(e, &ids);
    let only = |same: fn(&Mount, &Mount) -> bool| changed.iter().all(|(x, y)| x.2 == y.2 && same(&x.1, &y.1));
    if only(|x, y| Mount { pos: y.pos, ..*x } == *y) {
        format!("moving {who}")
    } else if only(|x, y| Mount { aim: y.aim, roll: y.roll, ..*x } == *y) {
        format!("pointing {who}")
    } else if changed.iter().all(|(x, y)| x.1 == y.1) {
        format!("the walls {who} {} up against", if ids.len() == 1 { "is" } else { "are" })
    } else {
        format!("how {who} {} mounted", if ids.len() == 1 { "is" } else { "are" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> (Engine, u32, u32) {
        super::super::tests::engine()
    }

    /// A light moved, then the room's size changed: Ctrl+Z puts them back one at a time, newest first, and Redo does
    /// them again; nothing settles while a button is held.
    #[test]
    fn changes_are_undone_newest_first() {
        let (mut e, head, _) = rig();
        let ctx = egui::Context::default();
        watch(&ctx, &e, false);
        assert!(!can_undo(&ctx));
        let start = Rig::of(&e);
        e.show.patch.iter_mut().find(|f| f.id == head).unwrap().mount.pos = Some([1.0, 1.0, 0.0]);
        watch(&ctx, &e, true);
        assert!(!can_undo(&ctx), "still being dragged");
        e.show.patch.iter_mut().find(|f| f.id == head).unwrap().mount.pos = Some([1.5, 1.0, 0.0]);
        watch(&ctx, &e, false);
        assert!(next(&ctx).unwrap().starts_with("moving "), "{:?}", next(&ctx));
        let moved = Rig::of(&e);
        e.show.stage.width += 2.0;
        watch(&ctx, &e, false);
        assert_eq!(next(&ctx).as_deref(), Some("changing the room"));
        assert_eq!(undo(&ctx, &mut e).as_deref(), Some("changing the room"));
        assert!(Rig::of(&e) == moved);
        watch(&ctx, &e, false);
        assert!(can_redo(&ctx), "undoing isn't a change of its own");
        undo(&ctx, &mut e);
        assert!(Rig::of(&e) == start, "one drag is one step");
        assert!(!can_undo(&ctx));
        redo(&ctx, &mut e);
        redo(&ctx, &mut e);
        assert_eq!(e.show.stage.width, start.stage.width + 2.0);
        // a new change after undoing: nothing left to redo
        undo(&ctx, &mut e);
        e.show.stage.depth += 1.0;
        watch(&ctx, &e, false);
        assert!(!can_redo(&ctx));
    }

    /// Aiming a head and a PAR together is one step: the head's pan / tilt (it was free) and the PAR's aim go back.
    #[test]
    fn an_aim_is_one_step() {
        let (mut e, head, par) = rig();
        let ctx = egui::Context::default();
        watch(&ctx, &e, false);
        e.selected = [head, par].into_iter().collect();
        keep_aim(&ctx, &e);
        super::super::aim_at(&mut e, &super::super::WindowStates::default(), [1.0, 2.0, 0.0]);
        assert!(!e.held_heads().is_empty());
        watch(&ctx, &e, false);
        assert_eq!(next(&ctx).as_deref(), Some("aiming 2 lights"));
        undo(&ctx, &mut e);
        assert!(e.held_heads().is_empty() && e.show.fixture(par).unwrap().mount.aim.is_none());
        assert!(!can_undo(&ctx), "the PAR's aim didn't make a step of its own");
        redo(&ctx, &mut e);
        assert!(!e.held_heads().is_empty() && e.show.fixture(par).unwrap().mount.aim.is_some());
    }

    /// Things added to the room are undone, and the thing picked before comes back.
    #[test]
    fn room_objects_are_undone() {
        let (mut e, _, _) = rig();
        let ctx = egui::Context::default();
        watch(&ctx, &e, false);
        props::add_preset(&ctx, &mut e, 0);
        watch(&ctx, &e, false);
        props::add_preset(&ctx, &mut e, 1);
        watch(&ctx, &e, false);
        assert_eq!(props::picked(&ctx, &e.show.stage), Some(1));
        assert!(next(&ctx).unwrap().starts_with("adding "));
        undo(&ctx, &mut e);
        assert_eq!((e.show.stage.props.len(), props::picked(&ctx, &e.show.stage)), (1, Some(0)));
        undo(&ctx, &mut e);
        assert!(e.show.stage.props.is_empty());
    }

    /// Lights added or taken out, or another location: nothing to undo in that.
    #[test]
    fn a_new_rig_is_not_a_step() {
        let (mut e, head, _) = rig();
        let ctx = egui::Context::default();
        watch(&ctx, &e, false);
        e.show.patch.retain(|f| f.id != head);
        watch(&ctx, &e, false);
        assert!(!can_undo(&ctx));
        e.show.stage.width += 1.0;
        watch(&ctx, &e, false);
        assert!(can_undo(&ctx));
        forget(&ctx);
        assert!(!can_undo(&ctx));
    }
}
