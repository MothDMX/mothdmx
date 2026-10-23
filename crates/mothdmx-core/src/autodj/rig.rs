//! What the Auto DJ sees in the room, so it lights it as one show and not light by light: where each light is (the
//! 3D stage), what it can do (moving or not, colour mixing or a wheel, gobos, a dimmer or only a shutter, strobe) and,
//! for a moving head, which parts of the room its beam can really land on from where it hangs or stands (`Reach`: its
//! pan and tilt ranges, how it is mounted, the walls round it).
//!
//! The show uses it three ways: a head is never sent where it can't point (its aim is pulled back into what it
//! reaches, `Rig::within_reach`, so it keeps moving instead of sitting at the end of its tilt); looks are chosen for the
//! lights there are (`Shape`, `looks::Brief::rig`); and the AI is told the rig in words when it designs looks
//! (`Rig::for_ai`). The screen shows the same words and what to fix (`Rig::notes`).

use super::{role_of, AutoDjSettings, Role};
use crate::beam::{self, Range, Vec3};
use crate::fixture::{ChannelRole as R, FixtureDef, Machine, Mount};
use crate::show::{Show, Stage};
use crate::super_override as so;
use serde_json::{json, Value};

/// How much of each surface of the room a head's beam can land on, 0-1.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reach {
    pub floor: f32,
    pub front: f32,
    /// Both side walls together.
    pub sides: f32,
    pub ceiling: f32,
    pub back: f32,
}

/// How a light makes colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    /// Red, green and blue LEDs (or CMY): any colour, changing smoothly.
    Mix,
    /// A colour wheel with this many slots: it snaps between them, and takes a moment to turn.
    Wheel(usize),
    /// One colour only.
    Fixed,
}

/// One light as the Auto DJ sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub id: u32,
    pub label: String,
    pub role: Role,
    /// Where its base is and where its beam starts (room coordinates, `room`).
    pub base: Vec3,
    pub head: Vec3,
    /// Placed in the 3D stage (else its place is a guess: a row across the middle).
    pub placed: bool,
    pub colour: Colour,
    /// The colours its colour wheel shows (single colours, whites too) and how many split slots it has.
    pub wheel_colours: Vec<[u8; 3]>,
    pub splits: usize,
    pub gobos: usize,
    /// It has a prism.
    pub prism: bool,
    /// What else it can do, in words (`extras::words`: "prism (turning)", "gobo shake", "amber LED").
    pub extras: Vec<&'static str>,
    /// It dims (a dimmer or colour LEDs); false: it only switches on and off with a shutter.
    pub dims: bool,
    pub strobe: bool,
    /// Pan and tilt ranges (degrees), moving heads only.
    pub range: Option<Range>,
    pub reach: Reach,
    /// The middle of where its beam lands on its own surface (the floor for a hanging head, the ceiling for one on a
    /// table, the front wall when it can't reach that): where it is pulled back to when sent somewhere it can't point.
    pub centre: Option<Vec3>,
    /// How much bigger its movements are made so it swings about as far as the others (a head far from where it
    /// points moves its beam further for the same turn): 1 for a head ~2.5 m from its surface.
    pub gain: f32,
    /// How it is mounted (hanging as the Auto DJ uses it).
    pub mount: Mount,
    /// The room it is in: a beam stops at its walls (the step up to a raised ceiling can be in the way).
    pub room: Stage,
    /// The effect machine it is (Role::Machine).
    pub machine: Option<crate::fixture::Machine>,
}

impl Light {
    pub fn moves(&self) -> bool {
        self.range.is_some()
    }

    /// Its beam can point along the room direction from its head to `target`, and gets there (nothing of the room, like
    /// the step down from a raised ceiling it hangs in, is in the way).
    pub fn lands(&self, target: Vec3) -> bool {
        let Some(range) = self.range else { return false };
        let r = sub(target, self.head);
        let len = norm(r);
        if len < 1e-4 {
            return true;
        }
        let want = [r[0] / len, r[1] / len, r[2] / len];
        let a = beam::aim(beam::from_room(&self.mount, want), range, (0.0, 0.0));
        let got = beam::to_room(&self.mount, beam::direction(a));
        beam::angle_between(want, got) < 1.5 && self.room.exit(self.head, want).is_none_or(|hit| norm(sub(hit, self.head)) >= len - 0.05)
    }

    /// `target`, or when its beam can't point there the furthest point towards it (from `centre`) that it can: a head
    /// sent past the end of its tilt slides along the edge of what it reaches instead of stopping there.
    pub fn within_reach(&self, target: Vec3) -> Vec3 {
        if self.range.is_none() || self.lands(target) {
            return target;
        }
        let Some(c) = self.centre else { return target };
        let at = |t: f32| [c[0] + (target[0] - c[0]) * t, c[1] + (target[1] - c[1]) * t, c[2] + (target[2] - c[2]) * t];
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..8 {
            let mid = (lo + hi) / 2.0;
            if self.lands(at(mid)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        at(lo)
    }
}

/// What lights there are, in counts, for choosing looks.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Shape {
    /// Moving heads (hanging and standing).
    pub heads: usize,
    /// Of them, the ones hanging (they light the crowd below them).
    pub hanging: usize,
    /// Lights that don't move.
    pub walls: usize,
    /// How much of the front wall / side walls the heads reach, on average.
    pub front: f32,
    /// How much of their own surface (the floor for hanging heads, the ceiling for standing ones) they reach.
    pub floor: f32,
    pub sides: f32,
    /// Some head has gobos.
    pub gobos: bool,
    /// Some head has a prism.
    pub prisms: bool,
    /// Every head changes colour with a wheel (colour chases look slow on them).
    pub wheels: bool,
    /// Lasers in the show.
    pub lasers: usize,
    /// A fog machine or a hazer in the show.
    pub fog: bool,
    /// A foam, snow or bubble machine in the show.
    pub party: bool,
    /// How many of the lights (not lasers or machines) dim, 0-1: the others only switch on and off, so glows, candles
    /// and slow fades don't show on them.
    pub fades: f32,
    /// Some light mixes any colour (LEDs): glitter, confetti and colour blends show; wheels snap once a bar.
    pub mixes: bool,
}

impl Shape {
    /// A made-up rig of `heads` heads that reach everything and `walls` wall lights (tests, no rig known).
    pub fn of(heads: usize, walls: usize) -> Shape {
        Shape { heads, hanging: 0, walls, front: 1.0, floor: 1.0, sides: 1.0, gobos: true, prisms: true, wheels: false, lasers: 0, fog: false, party: false, fades: 1.0, mixes: true }
    }

    /// Most of the heads hang (over the dance floor).
    pub fn hangs(&self) -> bool {
        self.heads > 0 && self.hanging * 2 >= self.heads
    }

    pub fn lights(&self) -> usize {
        self.heads + self.walls
    }
}

/// Every light in the Auto DJ's show and the room they are in.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rig {
    pub room: Stage,
    /// Left to right.
    pub lights: Vec<Light>,
    /// Changes when anything here changes (a light moved, added, a range set): the AI's room looks are kept by it.
    pub key: u64,
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn norm(a: Vec3) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// The key of what a rig is made from (`Rig::key`), cheap enough to work out every second.
pub fn key_of(show: &Show, set: &AutoDjSettings) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // (things in the room don't change what the lights reach)
    format!("{:?}", crate::show::Stage { props: Vec::new(), ..show.stage.clone() }).hash(&mut h);
    for f in &show.patch {
        let d = show.def_of(f);
        (f.id, &f.label, f.options.disabled, d.pan_range, d.tilt_range, d.channels.len(), role_of(set, d, f)).hash(&mut h);
        format!("{:?}", f.mount).hash(&mut h);
        crate::moves::Against::of(&f.keep_out).hash(&mut h);
    }
    h.finish()
}

impl Rig {
    /// Read the rig of `show` (`places`: every patched light's place, `room::places`).
    pub fn read(show: &Show, set: &AutoDjSettings, places: &[Vec3]) -> Rig {
        let room = show.stage.clone();
        let mut lights = Vec::new();
        for (k, f) in show.patch.iter().enumerate() {
            let d = show.def_of(f);
            let Some(role) = role_of(set, d, f) else { continue };
            if d.channels.is_empty() || f.options.disabled {
                continue;
            }
            let base = places.get(k).copied().unwrap_or([0.0, 0.0, 0.0]);
            let mut mount = f.mount;
            mount.hanging = role == Role::Ceiling || (role != Role::Table && f.mount.hanging);
            let head = crate::room::head_of(&room, base, &mount);
            let range = (matches!(role, Role::Ceiling | Role::Table) && so::moves(d)).then(|| Range::of(d));
            let mut l = Light {
                id: f.id,
                label: f.label.clone(),
                role,
                base,
                head,
                placed: f.mount.pos.is_some(),
                colour: colour_of(d),
                wheel_colours: if colour_of(d) == Colour::Mix { Vec::new() } else { super::extras::wheel_colours(d) },
                splits: super::extras::split_count(d),
                prism: d.find(R::Prism).is_some(),
                extras: super::extras::words(d),
                gobos: d.gobo_wheels.first().map(|w| w.slots.len().saturating_sub(1)).unwrap_or(0),
                dims: !so::only_switches(d),
                strobe: so::can_strobe(d),
                range,
                reach: Reach::default(),
                centre: None,
                gain: 1.0,
                mount,
                room: room.clone(),
                machine: d.machine(),
            };
            if l.moves() {
                measure(&mut l, &room, crate::moves::Against::of(&f.keep_out));
            }
            lights.push(l);
        }
        lights.sort_by(|a, b| a.base[0].total_cmp(&b.base[0]).then(a.id.cmp(&b.id)));
        Rig { room, lights, key: key_of(show, set) }
    }

    pub fn light(&self, id: u32) -> Option<&Light> {
        self.lights.iter().find(|l| l.id == id)
    }

    pub fn shape(&self) -> Shape {
        let heads: Vec<&Light> = self.lights.iter().filter(|l| l.moves()).collect();
        let n = heads.len();
        let avg = |f: fn(&Reach) -> f32| if n == 0 { 0.0 } else { heads.iter().map(|l| f(&l.reach)).sum::<f32>() / n as f32 };
        Shape {
            heads: n,
            hanging: heads.iter().filter(|l| l.role == Role::Ceiling).count(),
            walls: self.lights.iter().filter(|l| l.role == Role::Wall).count(),
            front: avg(|r| r.front),
            floor: if n == 0 { 0.0 } else { heads.iter().map(|l| if l.role == Role::Table { l.reach.ceiling } else { l.reach.floor }).sum::<f32>() / n as f32 },
            sides: avg(|r| r.sides),
            gobos: heads.iter().any(|l| l.gobos > 0),
            prisms: heads.iter().any(|l| l.prism),
            wheels: n > 0 && heads.iter().all(|l| matches!(l.colour, Colour::Wheel(_))),
            lasers: self.lights.iter().filter(|l| l.role == Role::Laser).count(),
            fog: self.lights.iter().any(|l| l.role == Role::Machine && matches!(l.machine, Some(Machine::Fog | Machine::Haze))),
            party: self.lights.iter().any(|l| l.role == Role::Machine && l.machine.is_some_and(Machine::party)),
            fades: {
                let lit: Vec<&Light> = self.lights.iter().filter(|l| !matches!(l.role, Role::Laser | Role::Machine)).collect();
                if lit.is_empty() {
                    1.0
                } else {
                    lit.iter().filter(|l| l.dims).count() as f32 / lit.len() as f32
                }
            },
            mixes: self.lights.iter().any(|l| !matches!(l.role, Role::Laser | Role::Machine) && l.colour == Colour::Mix),
        }
    }

    /// Where `p` is in the room in words ("at the back on the left").
    pub fn place_words(&self, p: Vec3) -> String {
        let (w, d) = (self.room.width, self.room.depth);
        let side = if p[0] < -w / 6.0 {
            "on the left"
        } else if p[0] > w / 6.0 {
            "on the right"
        } else {
            "in the middle"
        };
        let deep = if p[1] < -d / 6.0 {
            "at the back"
        } else if p[1] > d / 6.0 {
            "at the front"
        } else {
            "half way down the room"
        };
        format!("{deep} {side}")
    }

    /// One line about `l` for the screen: where it is, what it reaches, what it can do.
    pub fn describe(&self, l: &Light) -> String {
        let how = match l.role {
            Role::Ceiling => "Hangs",
            Role::Table => {
                if l.base[2] > 0.3 {
                    "Stands on a table"
                } else {
                    "Stands on the floor"
                }
            }
            Role::Wall => {
                if l.mount.hanging {
                    "Hangs"
                } else {
                    "Stands"
                }
            }
            Role::Laser => "Laser",
            Role::Machine => l.machine.map(Machine::label).unwrap_or("Effect machine"),
            Role::Out => "Left out,",
        };
        let mut s = format!("{how} {}", self.place_words(l.base));
        if !l.placed {
            s.push_str(" (a guess: not placed yet)");
        }
        match l.role {
            Role::Machine => return format!("{s} · {}", machine_words(l.machine)),
            Role::Laser => s.push_str(" · on and off with the looks, changing pattern"),
            _ if l.moves() => {
                let reach = reach_words(&l.reach);
                if !reach.is_empty() {
                    s.push_str(&format!(" · reaches {reach}"));
                }
            }
            _ => s.push_str(" · washes colour"),
        }
        let mut can = Vec::new();
        match l.colour {
            Colour::Mix => can.push("any colour".to_string()),
            Colour::Wheel(n) => can.push(format!("colour wheel ({n})")),
            Colour::Fixed => {}
        }
        if l.gobos > 0 {
            can.push(format!("{} gobos", l.gobos));
        }
        can.extend(l.extras.iter().map(|x| x.split(" (").next().unwrap_or(x).to_string()));
        if !l.dims {
            can.push("on / off only".into());
        }
        if !can.is_empty() {
            s.push_str(&format!(" · {}", can.join(", ")));
        }
        s
    }

    /// What to fix so the show fits the room better, in words.
    pub fn notes(&self) -> Vec<String> {
        let mut v = Vec::new();
        let unplaced: Vec<&str> = self.lights.iter().filter(|l| l.moves() && !l.placed).map(|l| l.label.as_str()).collect();
        if !unplaced.is_empty() {
            v.push(format!(
                "{} not placed in the 3D stage: the Auto DJ guesses {} in the middle of the room. Place {} where {} really {}, so the beams land where you want.",
                list(&unplaced),
                if unplaced.len() == 1 { "it hangs" } else { "they hang" },
                if unplaced.len() == 1 { "it" } else { "them" },
                if unplaced.len() == 1 { "it" } else { "they" },
                if unplaced.len() == 1 { "is" } else { "are" },
            ));
        }
        // without its front the Auto DJ takes the middle of the pan for the front of the room: the real head can face
        // a side wall while the 3D stage shows it facing the front
        let no_front: Vec<&str> = self.lights.iter().filter(|l| l.moves() && l.placed && l.mount.front.is_none()).map(|l| l.label.as_str()).collect();
        if !no_front.is_empty() {
            let one = no_front.len() == 1;
            v.push(format!(
                "{} {} never been told which way the front of the room is, so {} may face another way than the 3D stage shows. \
                 Pick {}, open the Fixture control panel → Move, drag the dot until the real light points at the front wall, \
                 press \"This is the front\", then \"Point right\" to check it turns to your right.",
                list(&no_front),
                if one { "has" } else { "have" },
                if one { "it" } else { "they" },
                if one { "it" } else { "each one" },
            ));
        }
        for l in self.lights.iter().filter(|l| l.moves()) {
            let own = if l.role == Role::Table { l.reach.ceiling } else { l.reach.floor };
            if own < 0.35 {
                v.push(format!(
                    "{} reaches only {:.0} % of the {} from where it is. Check its place, whether it hangs or stands, and how far it moves (Fixture control panel → Move → How far it moves → Check…).",
                    l.label,
                    own * 100.0,
                    if l.role == Role::Table { "ceiling" } else { "floor" }
                ));
            }
        }
        v
    }

    /// The rig for the AI: the room and each light in plain fields.
    pub fn for_ai(&self) -> Value {
        let lights: Vec<Value> = self
            .lights
            .iter()
            .map(|l| {
                let mut o = json!({
                    "name": l.label.chars().take(40).collect::<String>(),
                    "kind": match l.role {
                        Role::Ceiling => "moving head, hanging",
                        Role::Table => "moving head, standing",
                        Role::Laser => "laser (switched on and off by the look's lasers)",
                        Role::Machine => match l.machine {
                            Some(Machine::Haze) => "hazer (runs while the music plays)",
                            Some(Machine::Fog) => "fog machine (bursts in looks with fog)",
                            _ => "foam / snow / bubble machine (runs in looks with foam)",
                        },
                        _ => "wash light (doesn't move)",
                    },
                    "where": self.place_words(l.base),
                    "colour": match l.colour {
                        Colour::Mix => "mixes any colour".to_string(),
                        Colour::Wheel(n) if !l.wheel_colours.is_empty() => format!(
                            "colour wheel ({n} slots): {}",
                            l.wheel_colours.iter().map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])).collect::<Vec<_>>().join(" ")
                        ),
                        Colour::Wheel(n) => format!("colour wheel with {n} colours"),
                        Colour::Fixed => "one colour".into(),
                    },
                    "dims": l.dims,
                });
                if l.gobos > 0 {
                    o["gobos"] = json!(l.gobos);
                }
                if !l.extras.is_empty() {
                    o["also_has"] = json!(l.extras);
                }
                if l.moves() {
                    let pct = |x: f32| (x * 100.0).round();
                    o["reach_percent"] = json!({"floor": pct(l.reach.floor), "front_wall": pct(l.reach.front), "side_walls": pct(l.reach.sides), "ceiling": pct(l.reach.ceiling)});
                }
                o
            })
            .collect();
        let mut room = json!({"width": self.room.width, "depth": self.room.depth, "height": self.room.height});
        let raised: Vec<Value> = self
            .room
            .parts()
            .iter()
            .map(|r| json!({"where": self.place_words([(r.left + r.right) / 2.0, (r.back + r.front) / 2.0, 0.0]), "width": r.right - r.left, "depth": r.front - r.back, "ceiling_height": r.height, "roof": r.roof_words()}))
            .collect();
        if !raised.is_empty() {
            room["raised_ceiling"] = json!(raised);
        }
        json!({
            "room_metres": room,
            "lights_left_to_right": lights,
        })
    }

    /// The rig in a few words ("2 moving heads hanging at the back, 1 wash light").
    pub fn summary(&self) -> String {
        let s = self.shape();
        let mut bits = Vec::new();
        let hang = self.lights.iter().filter(|l| l.role == Role::Ceiling).count();
        let stand = self.lights.iter().filter(|l| l.role == Role::Table).count();
        if hang > 0 {
            bits.push(format!("{hang} hanging head{}", if hang == 1 { "" } else { "s" }));
        }
        if stand > 0 {
            bits.push(format!("{stand} standing head{}", if stand == 1 { "" } else { "s" }));
        }
        if s.walls > 0 {
            bits.push(format!("{} wash light{}", s.walls, if s.walls == 1 { "" } else { "s" }));
        }
        if s.lasers > 0 {
            bits.push(format!("{} laser{}", s.lasers, if s.lasers == 1 { "" } else { "s" }));
        }
        let machines = self.lights.iter().filter(|l| l.role == Role::Machine).count();
        if machines > 0 {
            bits.push(format!("{machines} effect machine{}", if machines == 1 { "" } else { "s" }));
        }
        bits.join(", ")
    }
}

/// What an effect machine does in the show, in words.
fn machine_words(m: Option<Machine>) -> &'static str {
    match m {
        Some(Machine::Haze) => "a thin haze while the music plays, so the beams show",
        Some(Machine::Fog) => "short bursts of fog in big looks and on the drops",
        Some(Machine::Foam) => "foam on the drops and in foam party looks",
        Some(Machine::Snow) => "snow at the peaks and in calm, dreamy looks",
        Some(Machine::Bubbles) => "bubbles in calm looks and at the peaks",
        _ => "only by hand",
    }
}

fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [a] => a.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn colour_of(d: &FixtureDef) -> Colour {
    if d.has_rgb() || d.find(R::Cyan).is_some() {
        Colour::Mix
    } else if let Some(w) = d.color_wheels.first() {
        Colour::Wheel(w.slots.len())
    } else {
        Colour::Fixed
    }
}

/// "the floor, the front wall and the left wall" from how much of each it reaches.
fn reach_words(r: &Reach) -> String {
    let mut v: Vec<&str> = Vec::new();
    if r.floor >= 0.5 {
        v.push("the floor");
    } else if r.floor >= 0.15 {
        v.push("part of the floor");
    }
    if r.front >= 0.5 {
        v.push("the front wall");
    } else if r.front >= 0.15 {
        v.push("part of the front wall");
    }
    if r.sides >= 0.4 {
        v.push("the side walls");
    } else if r.sides >= 0.12 {
        v.push("part of the side walls");
    }
    if r.ceiling >= 0.5 {
        v.push("the ceiling");
    } else if r.ceiling >= 0.15 {
        v.push("part of the ceiling");
    }
    if v.is_empty() {
        return "little of the room".into();
    }
    let names: Vec<&str> = v;
    list(&names)
}

/// Sample the room's surfaces and see where `l`'s beam lands: its `reach` and `centre`.
fn measure(l: &mut Light, room: &Stage, against: crate::moves::Against) {
    let (w, d) = (room.width / 2.0, room.depth / 2.0);
    let m = 0.25;
    let n = 7;
    let t = |i: usize| i as f32 / (n - 1) as f32;
    let lerp = |a: f32, b: f32, x: f32| a + (b - a) * x;
    let share = |pts: &[Vec3], l: &Light| pts.iter().filter(|p| l.lands(**p)).count() as f32 / pts.len().max(1) as f32;
    // a head up against a wall: the floor (ceiling) past it towards that wall doesn't count
    let behind = |p: &Vec3| against.cuts(l.head, *p);
    let mut floor = Vec::new();
    let mut ceiling = Vec::new();
    let mut front = Vec::new();
    let mut sides = Vec::new();
    let mut back = Vec::new();
    for i in 0..n {
        for j in 0..n {
            let (x, y) = (lerp(-w + m, w - m, t(i)), lerp(-d + m, d - m, t(j)));
            floor.push([x, y, 0.0]);
            ceiling.push([x, y, room.ceiling_at(x, y)]);
        }
        // up each wall to the ceiling there (higher under a raised part)
        let (x, y) = (lerp(-w + m, w - m, t(i)), lerp(-d + m, d - m, t(i)));
        for j in 0..4 {
            let z = |at: f32| lerp(0.3, at - 0.15, j as f32 / 3.0);
            front.push([x, d, z(room.ceiling_at(x, d))]);
            back.push([x, -d, z(room.ceiling_at(x, -d))]);
            sides.push([-w, y, z(room.ceiling_at(-w, y))]);
            sides.push([w, y, z(room.ceiling_at(w, y))]);
        }
    }
    let own_floor: Vec<Vec3> = floor.iter().copied().filter(|p| !behind(p)).collect();
    let own_ceiling: Vec<Vec3> = ceiling.iter().copied().filter(|p| !behind(p)).collect();
    l.reach = Reach {
        floor: share(&own_floor, l),
        front: share(&front, l),
        sides: share(&sides, l),
        ceiling: share(&ceiling, l),
        back: share(&back, l),
    };
    // never up a wall it is up against
    if against.back {
        l.reach.back = 0.0;
    }
    if against.front {
        l.reach.front = 0.0;
    }
    if against.left && against.right {
        l.reach.sides = 0.0;
    }
    let own = if l.role == Role::Table { &own_ceiling } else { &own_floor };
    let centre = |pts: &[Vec3]| {
        let hit: Vec<&Vec3> = pts.iter().filter(|p| l.lands(**p)).collect();
        (!hit.is_empty()).then(|| {
            let k = hit.len() as f32;
            [hit.iter().map(|p| p[0]).sum::<f32>() / k, hit.iter().map(|p| p[1]).sum::<f32>() / k, hit.iter().map(|p| p[2]).sum::<f32>() / k]
        })
    };
    l.centre = centre(own).or_else(|| centre(&front)).or_else(|| centre(&sides));
    l.gain = l.centre.map(|c| (norm(sub(c, l.head)) / 2.5).clamp(0.8, 1.6)).unwrap_or(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{ChannelDef, Mount};

    fn ch(n: &str, r: R) -> ChannelDef {
        ChannelDef { name: n.into(), role: r, ..Default::default() }
    }

    fn head(tilt: u16) -> FixtureDef {
        FixtureDef {
            model: format!("Head {tilt}"),
            channels: vec![ch("Pan", R::Pan), ch("Tilt", R::Tilt), ch("Dimmer", R::Intensity)],
            pan_range: Some(540),
            tilt_range: Some(tilt),
            intensity_range: (0, 255),
            ..Default::default()
        }
    }

    fn room_with(heads: &[(Vec3, u16)]) -> Show {
        let mut show = Show::default();
        let height = heads.iter().map(|h| h.0[2]).fold(2.2, f32::max);
        show.stage = Stage { width: 6.0, depth: 6.0, height, ..Stage::default() };
        for (p, tilt) in heads {
            let k = show.add_def(head(*tilt));
            let id = show.patch_fixtures(k, 1, 0, None)[0];
            show.patch.iter_mut().find(|f| f.id == id).unwrap().mount = Mount { hanging: true, pos: Some(*p), ..Mount::default() };
        }
        show
    }

    fn rig(show: &Show) -> Rig {
        Rig::read(show, &AutoDjSettings::default(), &crate::room::places(show))
    }

    #[test]
    fn it_knows_what_each_head_reaches() {
        // the user's room: a 180° tilt head hanging on the back wall, a 270° one in the middle
        let show = room_with(&[([1.87, -3.0, 2.2], 180), ([-1.6, -0.6, 2.2], 270)]);
        let r = rig(&show);
        assert_eq!(r.lights.len(), 2);
        let (left, right) = (&r.lights[0], &r.lights[1]);
        assert!(right.base[0] > left.base[0], "left to right");
        // tilt 180: level at most, so the floor in front but hardly any of the ceiling
        assert!(right.reach.floor > 0.9, "{:?}", right.reach);
        assert!(right.reach.ceiling < 0.25, "{:?}", right.reach);
        // tilt 270 leans past level: it reaches the ceiling too
        assert!(left.reach.ceiling > right.reach.ceiling + 0.3, "{:?} vs {:?}", left.reach, right.reach);
        let c = right.centre.unwrap();
        assert!(c[2].abs() < 1e-3 && c[1] > -2.5, "its floor centre is in front of it: {c:?}");
        assert!(r.describe(right).contains("at the back on the right"), "{}", r.describe(right));
        assert_eq!(r.shape().heads, 2);
    }

    #[test]
    fn a_head_sent_where_it_cant_point_slides_along_its_edge() {
        // a tall room: the top of the front wall is above the head, past the end of its tilt
        let mut show = room_with(&[([1.87, -3.0, 2.5], 180)]);
        show.stage.height = 4.0;
        let r = rig(&show);
        let l = &r.lights[0];
        assert!(l.reach.front < 0.9, "{:?}", l.reach);
        let high = [0.0, 3.0, 3.9];
        assert!(!l.lands(high));
        let got = l.within_reach(high);
        assert!(l.lands(got), "pulled back to where it can point");
        assert!(got[1] > 0.5, "still towards the front wall: {got:?}");
        // two unreachable points give two different places (it keeps moving)
        let other = l.within_reach([-2.5, 3.0, 3.9]);
        assert!(beam_gap(l, got, other) > 10.0);
    }

    /// The user's room: the front half of the ceiling is a raised lantern with skylights, a head hangs up inside it.
    /// The step down to the low ceiling hides the back wall and the back of the floor from it.
    #[test]
    fn a_head_up_in_a_raised_ceiling_cant_see_past_the_step() {
        let mut show = room_with(&[([0.0, 1.0, 3.5], 270)]);
        show.stage = Stage { width: 6.0, depth: 6.0, height: 2.2, raised: vec![crate::show::Raised { left: -3.0, right: 3.0, back: 0.0, front: 3.0, height: 3.5, roof: None }], ..Default::default() };
        let r = rig(&show);
        let l = &r.lights[0];
        assert!(l.head[2] > 3.0, "it hangs up in the raised part: {:?}", l.head);
        // the same head in a room as high everywhere reaches the back wall and the whole floor
        let mut flat = show.clone();
        flat.stage = Stage { width: 6.0, depth: 6.0, height: 3.5, ..Stage::default() };
        let open = rig(&flat).lights[0].reach;
        assert!(open.back > 0.3 && open.floor > 0.9, "{open:?}");
        assert!(l.reach.back < 0.05, "the step hides the back wall: {:?}", l.reach);
        // sent to the back of the floor (hidden by the step too) it lands where it can still see, towards the front
        let back = [0.0, -2.7, 0.0];
        assert!(!l.lands(back));
        let got = l.within_reach(back);
        assert!(l.lands(got) && got[1] > -2.4, "just past where the step hides it: {got:?}");
        // the AI hears about the raised ceiling
        assert!(r.for_ai()["room_metres"]["raised_ceiling"][0]["ceiling_height"].as_f64().unwrap() > 3.4);
    }

    fn beam_gap(l: &Light, a: Vec3, b: Vec3) -> f32 {
        let d = |p: Vec3| {
            let r = sub(p, l.head);
            let n = norm(r);
            [r[0] / n, r[1] / n, r[2] / n]
        };
        beam::angle_between(d(a), d(b))
    }

    #[test]
    fn unplaced_heads_and_poor_reach_are_pointed_out() {
        let mut show = room_with(&[([0.0, 0.0, 2.2], 270)]);
        show.patch[0].mount.pos = None;
        let notes = rig(&show).notes();
        assert!(notes.iter().any(|n| n.contains("not placed")), "{notes:?}");
        // a head with almost no tilt reaches hardly any of the floor
        let show = room_with(&[([0.0, 0.0, 2.2], 20)]);
        let notes = rig(&show).notes();
        assert!(notes.iter().any(|n| n.contains("reaches only")), "{notes:?}");
    }
}
