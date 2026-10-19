// MothDMX: the Auto DJ on a big screen, in the browser (served at /bigscreen).
//
// The same page as the desktop's big screen (crates/mothdmx/src/ui/bigscreen.rs): the 3D stage filmed by a moving
// camera, the look and the big moments over it, tempo & energy, listening, the song, AI at work, and the last minute
// of sound and light along the bottom. What it shows comes from the server (mothdmx_core::bigscreen: the camera's
// Director and the cards' Board; mothdmx_core::view3d: the lights) over /api/bigscreen/ws, so it shows the same as
// the desktop. Only the drawing is here; keep it in step with the desktop's drawing:
//   - the room and beams: ui/stage.rs (draw_room, draw_beams, show_off); the models: meshes from the scene
//     (mothdmx_core::model3d, placed by `frames` as model3d places them), lit as ui/stage/models.rs lights them
//   - the timeline: ui/autodj.rs (timeline_sized)
// Touch controls (Touch controls button, C, ?controls=1; on by itself on a touchscreen): picture tiles down the right
// side for the super overrides over every light (blackout, strobe, colours, patterns...); what they are and what is on
// comes from the server (mothdmx_core::bigscreen::Controls), a touch goes back as {"ctl": ...} (bigscreen::Act).
// The 3D stage uses three.js (vendored: static/vendor), WebGL 2. Weaker graphics drop to simpler quality by
// themselves (Quality button: Auto / High / Medium / Low / Lite); without WebGL 2 it draws a 2D plan of the room.
// Text from the show (names, songs) only ever goes in as text (textContent / canvas), never as HTML.
import * as THREE from '/vendor/three-0.186.1.min.js';

'use strict';

// ------------------------------------------------------------------ little helpers
const $ = (id) => document.getElementById(id);
const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
const lerp = (a, b, t) => a + (b - a) * t;
const smooth = (x) => { x = clamp(x, 0, 1); return x * x * (3 - 2 * x); };
const wrap = (a) => { const T = Math.PI * 2; return ((a + Math.PI) % T + T) % T - Math.PI; };
const hexRgb = (h) => [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)];
const css = (c, a = 1) => a >= 1 ? `rgb(${c[0]},${c[1]},${c[2]})` : `rgba(${c[0]},${c[1]},${c[2]},${a})`;
const mix = (a, b, t) => [0, 1, 2].map((i) => Math.round(lerp(a[i], b[i], clamp(t, 0, 1))));
const mmss = (s) => { s = Math.max(0, Math.round(s)); return s >= 3600 ? `${Math.floor(s / 3600)}:${String(Math.floor(s / 60) % 60).padStart(2, '0')}:${String(s % 60).padStart(2, '0')}` : `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; };
const store = { get(k) { try { return localStorage.getItem(k); } catch { return null; } }, set(k, v) { try { localStorage.setItem(k, v); } catch { /* private window */ } } };
const nowS = () => performance.now() / 1000;
// vectors as [x, y, z]
const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const scl = (a, k) => [a[0] * k, a[1] * k, a[2] * k];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const norm = (a) => { const l = Math.hypot(a[0], a[1], a[2]); return l < 1e-9 ? [0, 0, 1] : scl(a, 1 / l); };

// the page's colours (mothdmx_core::bigscreen::colours)
const C = {
  edge: [0x1c, 0x28, 0x3d], text: [0xee, 0xf3, 0xfa], dim: [0x8a, 0x9b, 0xb4], faint: [0x4e, 0x5d, 0x75], track: [0x18, 0x22, 0x36],
  cyan: [0x3f, 0xd0, 0xf0], pink: [0xff, 0x3d, 0x8b], amber: [0xff, 0xc4, 0x3c], live: [0xff, 0x3b, 0x30], calmPart: [0x2b, 0x5c, 0xd8],
};
const BANDS = [['Lows', [255, 50, 140]], ['Mids', [255, 196, 60]], ['Highs', [40, 214, 255]]];
const PUSH = 0.018;

// ------------------------------------------------------------------ what the server said
const S = {
  pin: store.get('pin') || '',
  ws: null,
  scene: null,       // the room and the lights
  gobos: [],         // [{def, slot, png}]
  frame: null,       // the latest frame
  board: null,       // the cards
  controls: null,    // the touch controls
  wave: { slices: [], marks: [] },
  // the engine's clock and the beat clock, run on locally between messages
  clockOff: null, beats: 0, rate: 0, playing: false, energy: 0, levels: [0, 0, 0], shown: [0, 0, 0],
  cam: { shot: 0, from: { yaw: 0, pitch: 0.42, zoom: 0.95 }, since: 0, glide: 0.01, cuts: -1 },
  dirs: [], yokes: [],
};
const engineNow = () => (S.clockOff == null ? 0 : nowS() + S.clockOff);

function onMessage(m) {
  if (m.f) onFrame(m.f);
  else if (m.wave) onWave(m.wave);
  else if (m.board) { S.board = m.board; drawBoard(); }
  else if (m.controls) { S.controls = m.controls; drawControls(); }
  else if (m.scene) { S.scene = prepareScene(m.scene); S.dirs = []; S.yokes = []; view && view.setScene(S.scene); layout(); }
  else if (m.gobos) { S.gobos = m.gobos; view && view.setGobos(S.gobos); }
  else if (m.started) {
    $('start').disabled = false;
    if (m.started.error) notice(m.started.error);
  }
}

function onFrame(f) {
  const local = nowS();
  // the clock: follow the server's gently (messages arrive a little early or late)
  const off = f.clock - local;
  S.clockOff = S.clockOff == null || Math.abs(off - S.clockOff) > 0.5 ? off : S.clockOff + (off - S.clockOff) * 0.1;
  const err = f.beats - S.beats;
  S.beats = Math.abs(err) > 0.5 || !S.playing ? f.beats : S.beats + err * 0.25;
  S.rate = f.rate; S.playing = f.playing; S.energy = f.energy; S.levels = f.levels;
  if (f.cam.cuts !== S.cam.cuts) {
    S.cam = { shot: f.cam.shot, from: f.cam.from, glide: f.cam.glide, since: local - f.cam.age, cuts: f.cam.cuts };
  }
  S.frame = f;
}

function onWave(w) {
  const W = S.wave;
  if (w.reset) W.slices = [];
  const n = S.scene ? S.scene.order.length : 0;
  for (const s of w.slices) {
    const lights = new Uint8Array(n * 3);
    for (let j = 0; j < n && j * 6 + 6 <= s[9].length; j++) {
      const c = hexRgb(s[9].slice(j * 6, j * 6 + 6));
      lights[j * 3] = c[0]; lights[j * 3 + 1] = c[1]; lights[j * 3 + 2] = c[2];
    }
    W.slices.push({ at: s[0], peak: s[1], rms: s[2], low: s[3], mid: s[4], high: s[5], beat: s[6], drop: s[7] === 1, heard: s[8], lights });
  }
  if (w.marks) W.marks = w.marks.map((m) => ({ at: m[0], kind: m[1], name: m[2], palette: m[3].map(hexRgb) }));
  const cut = w.clock - 62;
  let i = 0;
  while (i < W.slices.length && W.slices[i].at < cut) i++;
  if (i) W.slices.splice(0, i);
}

// ------------------------------------------------------------------ the room, for beams
function prepareScene(sc) {
  const surf = sc.room.surfaces.map((s) => {
    const c = s.c;
    // which way round the corners go, from all of them (a roof's gable end is a triangle with two corners the same)
    let turn = 0;
    for (let j = 1; j + 1 < c.length; j++) turn += dot(cross(sub(c[j], c[0]), sub(c[j + 1], c[0])), s.n);
    const s0 = Math.sign(turn) || 1;
    return { c, n: s.n, k: s.k, s0 };
  });
  sc.surf = surf;
  sc.lights.forEach((l, i) => { l.i = i; l.beams = l.beams ? l.beams.map(hexRgb) : null; });
  for (const q of sc.props || []) for (const p of q.parts) p.reach = Math.hypot(p.h[0], p.h[1], p.h[2]);
  return sc;
}

/// Where a ray from `p` along `r` leaves the room (a wall, the floor, the ceiling, the step up to a raised part or
/// its roof), null when it never goes through it: `Stage::exit` in mothdmx-core, on the room's solids (each a list of
/// sides: outward normal, distance), so beams end where the desktop's do.
function exitPoint(sc, p, r) {
  const spans = [];
  for (const sides of sc.room.solids) {
    let near = -Infinity, far = Infinity, ok = true;
    for (const [n, d] of sides) {
      const den = dot(n, r), num = d - dot(n, p);
      if (Math.abs(den) < 1e-7) {
        if (num < -1e-3) { ok = false; break; }
        continue;
      }
      const t = num / den;
      if (den > 0) far = Math.min(far, t); else near = Math.max(near, t);
    }
    if (ok && near <= far && far > 0) spans.push([Math.max(near, 0), far]);
  }
  if (!spans.length) return null;
  spans.sort((x, y) => x[0] - y[0]);
  // from the first stretch on, while the next solid starts where this one ends, the ray is still inside
  let end = spans[0][1];
  for (let i = 1; i < spans.length; i++) if (spans[i][0] <= end + 1e-4) end = Math.max(end, spans[i][1]);
  return add(p, scl(r, end));
}

/// How far along `r` a ray from `p` first goes into a part of a thing in the room (a box, a ball or an upright round
/// shape, sized and turned), null when it misses or starts inside: `props::Part::hit` in mothdmx-core.
function partHit(q, p, r) {
  const rel = partUnturned(q, sub(p, q.c)), dir = partUnturned(q, r);
  const o = rel.map((x, i) => x / Math.max(q.h[i], 1e-4)), d = dir.map((x, i) => x / Math.max(q.h[i], 1e-4));
  const slab = (i) => {
    if (Math.abs(d[i]) < 1e-9) return Math.abs(o[i]) <= 1 ? [-Infinity, Infinity] : null;
    const a = (-1 - o[i]) / d[i], b = (1 - o[i]) / d[i];
    return [Math.min(a, b), Math.max(a, b)];
  };
  // the stretch inside a round shape over the axes `ax` (a tube's or a disc's two, the ball's three)
  const round = (ax) => {
    let a = 0, b = 0, cc = -1;
    for (const i of ax) { a += d[i] * d[i]; b += 2 * o[i] * d[i]; cc += o[i] * o[i]; }
    if (a < 1e-12) return cc <= 0 ? [-Infinity, Infinity] : null;
    const disc = b * b - 4 * a * cc;
    if (disc < 0) return null;
    const k = Math.sqrt(disc);
    return [(-b - k) / (2 * a), (-b + k) / (2 * a)];
  };
  const spans = q.u === 'cube' ? [slab(0), slab(1), slab(2)] : q.u === 'ball' ? [round([0, 1, 2])] : q.u === 'disc' ? [round([0, 2]), slab(1)] : [round([0, 1]), slab(2)];
  if (spans.some((x) => !x)) return null;
  const near = Math.max(...spans.map((x) => x[0])), far = Math.min(...spans.map((x) => x[1]));
  return near > 1e-5 && near <= far ? near : null;
}

// ------------------------------------------------------------------ lasers (view3d.rs `LaserMove`, `pattern_points`)
const LASER_SPREAD = 25, PATTERN_GRID = 48, PATTERN_POINTS = 240;

/// Where a laser's pattern is at `time`, from the frame's [x, y, size, turn, roll x, roll y] (amount, speed each).
function laserPose(m, time) {
  const T = Math.PI * 2, at = (k) => m[2 * k], sp = (k) => m[2 * k + 1];
  const swing = (k) => sp(k) !== 0 ? Math.sin(time * Math.abs(sp(k)) * T) * 0.6 : at(k) * 0.6;
  const roll = (k) => Math.cos(at(k) * Math.PI + time * sp(k) * T);
  return {
    x: swing(0), y: swing(1),
    size: sp(2) !== 0 ? 0.6 + 0.4 * Math.sin(time * Math.abs(sp(2)) * T) : 1 - 0.75 * at(2),
    turn: at(3) * T + time * sp(3) * T, sx: roll(4), sy: roll(5),
  };
}
const STILL = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// The direction of point `p` (-1..1, x right, y down) of a laser's pattern along `dir`, `side` across it, posed `q`.
function laserRay(dir, side, q, p) {
  let x = p[0] * q.sx * q.size, y = p[1] * q.sy * q.size;
  const c = Math.cos(q.turn), s = Math.sin(q.turn);
  [x, y] = [x * c - y * s + q.x, x * s + y * c - q.y];
  const k = Math.tan(LASER_SPREAD * Math.PI / 180), up = cross(dir, side);
  return norm([0, 1, 2].map((i) => dir[i] + k * (x * side[i] - y * up[i])));
}

/// Which of `n` colours point `p` of a pattern is drawn in (view3d.rs `pattern_colour`).
function patternColour(p, n) {
  const t = Math.atan2(p[1], p[0]) / (2 * Math.PI) + 0.5;
  return Math.min(Math.floor(t * n), Math.max(n, 1) - 1);
}

/// The points of a pattern picture (a grey mask, light where the laser draws), as `pattern_points` does.
function patternPoints(img) {
  const size = img.width, cv = document.createElement('canvas');
  cv.width = cv.height = size;
  const g = cv.getContext('2d');
  g.drawImage(img, 0, 0);
  const px = g.getImageData(0, 0, size, size).data, n = PATTERN_GRID;
  let pts = [];
  for (let gy = 0; gy < n; gy++) {
    for (let gx = 0; gx < n; gx++) {
      const x0 = Math.floor(gx * size / n), x1 = Math.max(Math.floor((gx + 1) * size / n), x0 + 1);
      const y0 = Math.floor(gy * size / n), y1 = Math.max(Math.floor((gy + 1) * size / n), y0 + 1);
      let lit = false;
      for (let y = y0; y < y1 && !lit; y++) for (let x = x0; x < x1 && !lit; x++) lit = px[(y * size + x) * 4] > 110;
      if (lit) pts.push([(gx + 0.5) / n * 2 - 1, (gy + 0.5) / n * 2 - 1]);
    }
  }
  if (pts.length > PATTERN_POINTS) {
    const all = pts;
    pts = Array.from({ length: PATTERN_POINTS }, (_, i) => all[Math.floor(i * all.length / PATTERN_POINTS)]);
  }
  return pts;
}

/// Where a ray from `p` along `r` first lands: on a thing in the room, else where it leaves the room (`Stage::hit`).
function hitPoint(sc, p, r) {
  const out = exitPoint(sc, p, r);
  if (!out || !sc.props || !sc.props.length) return out;
  let best = dot(sub(out, p), r) / Math.max(dot(r, r), 1e-12);
  let found = false;
  for (const q of sc.props) for (const part of q.parts) {
    const t = partHit(part, p, r);
    if (t !== null && t < best) { best = t; found = true; }
  }
  return found ? add(p, scl(r, best)) : out;
}

// ------------------------------------------------------------------ things hidden behind other things
// mothdmx_core::outlines: the stretches of the things' outlines another thing hides, drawn dashed over it (DASH long,
// GAP between, in CSS pixels, as ui/stage/props.rs `hidden` draws them)
const ROUND = 32, CLEAR = 0.01, FIND = 4, DASH = 5, GAP = 3.5;

/// Whether thing `q` shows from `eye`: one flat on a wall only while that wall does (props::Prop::seen_from).
const seenFrom = (q, eye) => !q.inward || q.inward[0] * (eye[0] - q.pos[0]) + q.inward[1] * (eye[1] - q.pos[1]) >= 0;

/// The colour of a thing's dashes (outlines::colour): its own colour, much lighter.
const outlineColour = (rgb) => rgb.map((v, i) => Math.round(v * 0.4 + [0xdc, 0xe6, 0xf2][i] * 0.6));

/// A part's own direction `v` in the room (props::Part::turned): tipped by `tilt` round its x, then turned by `yaw`.
function partTurned(q, v) {
  const ct = Math.cos(q.tilt || 0), st = Math.sin(q.tilt || 0), c = Math.cos(q.yaw), s = Math.sin(q.yaw);
  const y = v[1] * ct - v[2] * st, z = v[1] * st + v[2] * ct;
  return [v[0] * c - y * s, v[0] * s + y * c, z];
}

/// Direction `v` in the room in a part's own axes (props::Part::unturn).
function partUnturned(q, v) {
  const ct = Math.cos(q.tilt || 0), st = Math.sin(q.tilt || 0), c = Math.cos(q.yaw), s = Math.sin(q.yaw);
  const x = v[0] * c + v[1] * s, y = -v[0] * s + v[1] * c;
  return [x, y * ct + v[2] * st, -y * st + v[2] * ct];
}

/// A part's own point `u` (-1..1) in the room (props::Part::point).
function partPoint(q, u) {
  return add(q.c, partTurned(q, [u[0] * q.h[0], u[1] * q.h[1], u[2] * q.h[2]]));
}

/// The edges of part `q` an eye at `e` would see with nothing else in the way, each [from, to] (outlines::edges).
function partEdges(q, e) {
  const out = [];
  const turned = (v) => partTurned(q, v);
  if (q.u === 'cube') {
    // whether the side across axis `ax` at end `sg` faces the eye
    const side = (ax, sg) => { const u = [0, 0, 0]; u[ax] = sg; return dot(turned(u), sub(e, partPoint(q, u))) > 0; };
    for (let i = 0; i < 3; i++) {
      const j = (i + 1) % 3, k = (i + 2) % 3;
      for (const sj of [-1, 1]) for (const sk of [-1, 1]) {
        if (!side(j, sj) && !side(k, sk)) continue;
        const a = [0, 0, 0]; a[i] = -1; a[j] = sj; a[k] = sk;
        const b = a.slice(); b[i] = 1;
        out.push([partPoint(q, a), partPoint(q, b)]);
      }
    }
  } else if (q.u === 'ball') {
    // in the unit ball's own space, the rim seen from `v` is the circle of the points p with p·v = 1
    const own = partUnturned(q, sub(e, q.c));
    const v = own.map((x, i) => x / Math.max(q.h[i], 1e-4));
    const l2 = dot(v, v);
    if (l2 <= 1) return out;
    const mid = scl(v, 1 / l2), r = Math.sqrt(1 - 1 / l2);
    const u = norm(cross(v, Math.abs(v[2]) < 0.9 * Math.sqrt(l2) ? [0, 0, 1] : [1, 0, 0])), w = cross(norm(v), u);
    const at = (m) => { const a = Math.PI * 2 * m / ROUND; return partPoint(q, add(mid, add(scl(u, r * Math.cos(a)), scl(w, r * Math.sin(a))))); };
    for (let m = 0; m < ROUND; m++) out.push([at(m), at(m + 1)]);
  } else {
    // round in axes `i`, `j` round its axis `a` (z for a tube, its own y for a disc)
    const [a, i, j] = q.u === 'disc' ? [1, 0, 2] : [2, 0, 1];
    const own = partUnturned(q, sub(e, q.c));
    const top = own[a] > q.h[a], bottom = own[a] < -q.h[a];
    const unit = (t, z) => { const u = [0, 0, 0]; u[i] = Math.cos(t); u[j] = Math.sin(t); u[a] = z; return u; };
    const ring = (t, z) => partPoint(q, unit(t, z));
    // how much the side at angle `t` faces the eye (above 0: it does)
    const facing = (t) => { const n = [0, 0, 0]; n[i] = Math.cos(t) / Math.max(q.h[i], 1e-4); n[j] = Math.sin(t) / Math.max(q.h[j], 1e-4); return dot(turned(n), sub(e, ring(t, 0))); };
    for (let m = 0; m < ROUND; m++) {
      const t0 = Math.PI * 2 * m / ROUND, t1 = Math.PI * 2 * (m + 1) / ROUND;
      const seen = facing((t0 + t1) / 2) > 0;
      if (seen || top) out.push([ring(t0, 1), ring(t1, 1)]);
      if (seen || bottom) out.push([ring(t0, -1), ring(t1, -1)]);
      // where the side turns away: an edge as seen, from the bottom to the top
      const f0 = facing(t0), f1 = facing(t1);
      if ((f0 > 0) !== (f1 > 0)) { const t = t0 + (t1 - t0) * f0 / (f0 - f1); out.push([ring(t, -1), ring(t, 1)]); }
    }
  }
  return out;
}

/// The stretches of the things' outlines another of them hides from `eye`, each [thing, from, to]: behind another
/// thing and not behind its own other parts; things the view leaves out neither hide nor show. `step` is how finely
/// to look along them (radians seen from the eye).
function hiddenOutlines(sc, eye, step) {
  const props = (sc.props || []).filter((q) => seenFrom(q, eye)), out = [];
  if (props.length < 2) return out;
  // whether part `q` is in front of a point `dist` along the ray from the eye along `r` (the ball round it first)
  const before = (q, r, dist) => {
    const to = sub(q.c, eye), along = dot(to, r);
    if (along + q.reach < 0 || along - q.reach > dist || dot(to, to) - along * along > q.reach * q.reach) return false;
    const t = partHit(q, eye, r);
    return t !== null && t < dist - CLEAR;
  };
  props.forEach((thing, i) => thing.parts.forEach((part, k) => {
    if (part.line === false) return;
    for (const [a, b] of partEdges(part, eye)) {
      // the parts that could be in front of some of it: near the flat through the eye and the edge, and not wholly
      // beyond it (most edges have none from another thing: nothing to look for)
      const da = sub(a, eye), db = sub(b, eye);
      const far = Math.max(Math.hypot(da[0], da[1], da[2]), Math.hypot(db[0], db[1], db[2]));
      const flat = cross(da, db), wide = Math.hypot(flat[0], flat[1], flat[2]);
      const near = (q) => {
        const to = sub(q.c, eye);
        return Math.hypot(to[0], to[1], to[2]) - q.reach < far && (wide < 1e-9 || Math.abs(dot(to, flat)) / wide <= q.reach);
      };
      const others = [];
      props.forEach((t, j) => { if (j !== i) for (const q of t.parts) if (near(q)) others.push(q); });
      if (!others.length) continue;
      const own = thing.parts.filter((q, m) => m !== k && near(q));
      // whether its point `p` is hidden: behind another thing, not behind its own other parts
      const hides = (p) => {
        const d = sub(p, eye), dist = Math.hypot(d[0], d[1], d[2]);
        if (dist < 1e-4) return false;
        const r = scl(d, 1 / dist);
        return others.some((q) => before(q, r, dist)) && !own.some((q) => before(q, r, dist));
      };
      const at = (f) => add(a, scl(sub(b, a), f));
      const cos = dot(da, db) / Math.max(Math.hypot(da[0], da[1], da[2]) * Math.hypot(db[0], db[1], db[2]), 1e-9);
      const n = clamp(Math.ceil(Math.acos(clamp(cos, -1, 1)) / Math.max(step, 1e-4)), 1, 256);
      // where along the edge it goes from seen to hidden (or back) between `seen` and `hid`
      const find = (seen, hid) => {
        for (let x = 0; x < FIND; x++) { const f = (seen + hid) / 2; if (hides(at(f))) hid = f; else seen = f; }
        return (seen + hid) / 2;
      };
      let start = null, was = false;
      for (let m = 0; m <= n; m++) {
        const f = m / n, now = hides(at(f)), last = (m - 1) / n;
        if (!was && now) start = m === 0 ? 0 : find(last, f);
        else if (was && !now) { out.push([thing, at(start), at(find(f, last))]); start = null; }
        was = now;
      }
      if (start !== null) out.push([thing, at(start), b]);
    }
  }));
  return out;
}

/// Two directions across a beam (its gobo picture's right and down), as ui/stage.rs `across`.
function across(d) {
  const other = Math.abs(d[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0];
  const u = norm(cross(d, other));
  return [u, cross(d, u)];
}

/// The camera for the room (ui/stage.rs `View::new`): where the eye is and what it looks at.
function camView(sc, cam) {
  const st = sc.room;
  const target = [0, 0, st.top * 0.3];
  const size = Math.max(st.width, st.depth, st.top);
  const dist = (size * 1.2 + 1.5 * (st.top - st.height)) * cam.zoom;
  const cp = Math.cos(cam.pitch), sp = Math.sin(cam.pitch);
  const eye = add(target, scl([-Math.sin(cam.yaw) * cp, -Math.cos(cam.yaw) * cp, sp], dist));
  return { eye, target };
}

/// The camera now: gliding to its shot, circling, pushed in on the beat (mothdmx_core::bigscreen::glide).
function camNow() {
  const sc = S.scene, k = S.cam;
  const shots = sc ? sc.shots : null;
  if (!shots) return { yaw: 0, pitch: 0.42, zoom: 0.95 };
  const age = nowS() - k.since;
  const s = shots[k.shot % shots.length];
  const goal = { yaw: s.yaw + s.spin * age, pitch: s.pitch, zoom: s.zoom };
  const t = smooth(age / Math.max(k.glide, 1e-3));
  const cam = { yaw: k.from.yaw + wrap(goal.yaw - k.from.yaw) * t, pitch: lerp(k.from.pitch, goal.pitch, t), zoom: lerp(k.from.zoom, goal.zoom, t) };
  if (S.playing) cam.zoom *= 1 - PUSH * flash() * (0.4 + S.energy);
  return cam;
}

/// 1 on the beat, fading before the next.
function flash() {
  if (!S.playing) return 0;
  return Math.exp(-6 * (S.beats - Math.floor(S.beats)));
}

// ------------------------------------------------------------------ each light this frame
/// The lights as drawn now: the frame's values, the heads turning smoothly between frames.
function lightsNow(dt) {
  const sc = S.scene, f = S.frame;
  if (!sc || !f || f.l.length !== sc.lights.length) return null;
  const k = 1 - Math.exp(-dt * 30);
  return sc.lights.map((l, i) => {
    const v = f.l[i];
    const want = [v[0], v[1], v[2]];
    let d = S.dirs[i];
    d = S.dirs[i] = d ? norm([lerp(d[0], want[0], k), lerp(d[1], want[1], k), lerp(d[2], want[2], k)]) : want;
    let h = S.yokes[i];
    const wantH = [v[3], v[4], v[5]];
    h = S.yokes[i] = h && dot(h, wantH) > -0.5 ? norm([lerp(h[0], wantH[0], k), lerp(h[1], wantH[1], k), lerp(h[2], wantH[2], k)]) : wantH;
    const colour = hexRgb(v[6]);
    // a laser also says the colours its beams are now and how fast its pattern turns
    const beams = v[10] && v[10].length ? v[10].map(hexRgb) : null;
    return { l, dir: d, yoke: h, colour, bright: v[7], gobo: v[8], fog: v[9], lit: v[7] > 0.04, beams, laser: v[11] || STILL };
  });
}

// ------------------------------------------------------------------ the 3D stage (three.js)
// how the models are lit (mothdmx_core::model3d: KEY, FILL, AMBIENT, KEY_K, FILL_K, RIM, RIM_K)
const KEY = norm([-0.32, -0.45, 0.83]), FILL = norm([0.55, 0.6, 0.25]);
const AMBIENT = 0.38, KEY_K = 0.72, FILL_K = 0.22, RIM = [0x7e, 0xa2, 0xcc], RIM_K = 0.32;

/// Where a light's base, yoke and head are (model3d `frames`), each [origin from the light's place, x, y, z]: `dir`
/// where it points, `yoke` along a head's yoke (it turns with pan).
const fxz = (o, x, z) => { z = norm(z); x = norm(sub(x, scl(z, dot(x, z)))); return [o, x, cross(z, x), z]; };
const fxy = (o, x, y) => { y = norm(y); x = norm(sub(x, scl(y, dot(x, y)))); return [o, x, y, cross(x, y)]; };
function frames(l, dir, yoke) {
  const u = l.up, p = scl(u, l.pivot), O = [0, 0, 0];
  if (l.body === 'head') {
    const t = norm(cross(yoke, u)), yk = fxz(O, t, u);
    return [fxz(O, l.base[0], u), yk, Math.abs(dot(t, dir)) > 0.999 ? [p, yk[1], yk[2], yk[3]] : fxy(p, t, dir)];
  }
  if (l.body === 'scanner') {
    const bx = l.base[0], base = fxz(O, bx, u);
    let n = sub(dir, u);
    n = dot(n, n) < 1e-3 ? scl(u, -1) : norm(n);
    const e = cross(u, n);
    return [base, base, fxz(p, dot(e, e) < 1e-4 ? bx : e, n)];
  }
  const s = l.side, lv = [s[0], s[1], 0];
  const br = fxz(O, dot(lv, lv) < 1e-4 ? [1, 0, 0] : norm(lv), u);
  return [br, br, fxy(p, s, dir)];
}
const setFrame = (obj, [o, x, y, z]) => { obj.matrix.set(x[0], y[0], z[0], o[0], x[1], y[1], z[1], o[1], x[2], y[2], z[2], o[2], 0, 0, 0, 1); };

/// A model piece's numbers (base64 of little-endian i16 / i8 / u16, as mothdmx-web `model_json` writes them).
function bytes(b64) {
  const s = atob(b64), out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out.buffer;
}
function pieceGeometry(p) {
  const pos = new Int16Array(bytes(p.pos)), nor = new Int8Array(bytes(p.nor)), idx = new Uint16Array(bytes(p.idx));
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(Float32Array.from(pos, (v) => v * 1e-4), 3));
  g.setAttribute('normal', new THREE.BufferAttribute(Float32Array.from(nor, (v) => v / 127), 3));
  g.setIndex(new THREE.BufferAttribute(idx, 1));
  return g;
}
const MAX_BEAMS = 96;
const ATLAS = 8, CELL = 128;

const ROOM_VS = `
attribute vec3 aCol;
varying vec3 vPos;
varying vec3 vCol;
varying float vFloor;
void main() {
  vPos = position;
  vCol = aCol;
  vFloor = normal.z > 0.5 ? 1.0 : 0.0;
  gl_Position = projectionMatrix * viewMatrix * vec4(position, 1.0);
}`;
// the room lit by every beam (one pass: where each beam lands, its gobo, the soft glow round it), darkened and tinted
// by the lights as show_off does
const ROOM_FS = `
precision highp float;
uniform highp sampler2D uBeams;
uniform sampler2D uGobos;
uniform int uCount;
uniform float uDark;
uniform vec3 uTint;
uniform float uTintA;
uniform vec2 uHalf;
uniform float uGrid;
uniform float uKnee;
varying vec3 vPos;
varying vec3 vCol;
varying float vFloor;
void main() {
  vec3 col = vCol;
  if (uGrid > 0.5 && vFloor > 0.5 && abs(vPos.x) < uHalf.x - 0.01 && abs(vPos.y) < uHalf.y - 0.01) {
    vec2 g = abs(fract(vPos.xy - 0.5) - 0.5) / max(fwidth(vPos.xy), vec2(1e-4));
    float line = 1.0 - min(min(g.x, g.y), 1.0);
    col = mix(col, vec3(0.204, 0.275, 0.353), line);
  }
  col = mix(col, vec3(4.0, 6.0, 12.0) / 255.0, uDark);
  col = mix(col, uTint, uTintA);
  // a light-coloured thing doesn't glow by itself in the dark: brightness over uKnee is squeezed (bloom starts at 0.55),
  // the beams below still light it fully
  float lum = dot(col, vec3(0.299, 0.587, 0.114));
  if (lum > uKnee) col *= (uKnee + (lum - uKnee) * 0.3) / lum;
  for (int i = 0; i < ${MAX_BEAMS}; i++) {
    if (i >= uCount) break;
    vec4 t0 = texelFetch(uBeams, ivec2(0, i), 0);
    vec4 t1 = texelFetch(uBeams, ivec2(1, i), 0);
    vec4 t2 = texelFetch(uBeams, ivec2(2, i), 0);
    vec4 t3 = texelFetch(uBeams, ivec2(3, i), 0);
    vec3 L = vPos - t0.xyz;
    float d = dot(L, t1.xyz);
    if (d <= 0.0) continue;
    vec3 v = cross(t1.xyz, t3.xyz);
    float x = dot(L, t3.xyz) / (d * t0.w);
    float y = dot(L, v) / (d * t0.w);
    float r2 = x * x + y * y;
    if (t3.w > 0.0) {
      float r = sqrt(r2);
      col = mix(col, t2.rgb, t3.w * 0.03 * (1.0 - smoothstep(1.7, 2.0, r)));
      col = mix(col, t2.rgb, t3.w * 0.05 * (1.0 - smoothstep(1.2, 1.4, r)));
    }
    float m;
    if (t1.w >= 0.0) {
      if (abs(x) >= 1.0 || abs(y) >= 1.0) continue;
      float cell = t1.w;
      vec2 base = vec2(mod(cell, ${ATLAS}.0), floor(cell / ${ATLAS}.0));
      vec2 uv = (base + vec2(x + 1.0, y + 1.0) * 0.5) / ${ATLAS}.0;
      m = texture(uGobos, uv).r;
    } else {
      m = 1.0 - smoothstep(0.93, 1.0, r2);
    }
    col = mix(col, t2.rgb, t2.a * m);
  }
  gl_FragColor = vec4(col, 1.0);
}`;
// a beam's haze: brighter in the middle and near the light, fading to its end (drawn once per pixel: the far side)
const BEAM_VS = `
attribute vec3 aApex;
attribute vec3 aAxis;
attribute vec4 aInfo;
attribute vec3 aCol;
varying vec3 vPos;
varying vec3 vApex;
varying vec3 vAxis;
varying vec4 vInfo;
varying vec3 vCol;
void main() {
  vPos = position; vApex = aApex; vAxis = aAxis; vInfo = aInfo; vCol = aCol;
  gl_Position = projectionMatrix * viewMatrix * vec4(position, 1.0);
}`;
const BEAM_FS = `
precision highp float;
varying vec3 vPos;
varying vec3 vApex;
varying vec3 vAxis;
varying vec4 vInfo;
varying vec3 vCol;
void main() {
  vec3 d = normalize(vPos - cameraPosition);
  vec3 w0 = cameraPosition - vApex;
  float b = dot(d, vAxis);
  float dd = dot(d, w0);
  float e = dot(vAxis, w0);
  float den = max(1.0 - b * b, 1e-4);
  float s = (b * e - dd) / den;
  float u = max((e - b * dd) / den, 0.02);
  vec3 off = w0 + s * d - u * vAxis;
  float rr = clamp(length(off) / (u * vInfo.x), 0.0, 1.0);
  float along = clamp(u / max(vInfo.z, 0.01), 0.0, 1.0);
  float a = vInfo.y * (1.0 - rr * rr * 0.7) * (1.25 - 0.5 * along) * 2.6;
  gl_FragColor = vec4(vCol * a, 1.0);
}`;
// round points: soft glows (additive) or fog puffs
const POINT_VS = `
attribute float aSize;
attribute vec4 aCol;
uniform float uScale;
varying vec4 vCol;
void main() {
  vCol = aCol;
  vec4 mv = viewMatrix * vec4(position, 1.0);
  gl_PointSize = aSize * uScale;
  gl_Position = projectionMatrix * mv;
}`;
const POINT_FS = `
precision highp float;
varying vec4 vCol;
uniform float uSoft;
void main() {
  vec2 p = gl_PointCoord * 2.0 - 1.0;
  float r = length(p);
  if (r > 1.0) discard;
  float a = uSoft > 0.5 ? (1.0 - r) : (1.0 - smoothstep(0.8, 1.0, r));
  gl_FragColor = vec4(vCol.rgb * vCol.a * a, vCol.a * a);
}`;
const PUFF_VS = `
attribute float aSize;
attribute vec4 aCol;
uniform float uFocal;
varying vec4 vCol;
void main() {
  vCol = aCol;
  vec4 mv = viewMatrix * vec4(position, 1.0);
  gl_PointSize = clamp(2.0 * aSize * uFocal / max(-mv.z, 0.05), 1.0, 256.0);
  gl_Position = projectionMatrix * mv;
}`;

class Stage3D {
  constructor(canvas, tier) {
    THREE.ColorManagement.enabled = false;
    this.canvas = canvas;
    this.tier = tier;
    // smooth edges at every quality: it costs little (the shaders still run once a pixel), and Low's fewer pixels are
    // blown up to the screen, so its steps would show the most
    const r = new THREE.WebGLRenderer({ canvas, antialias: true, powerPreference: tier >= 2 ? 'high-performance' : 'default', stencil: false });
    r.outputColorSpace = THREE.LinearSRGBColorSpace;
    r.setClearColor(0x0a101c, 1);
    this.renderer = r;
    this.scene = new THREE.Scene();
    // the room is a backdrop, as the desktop paints it first: drawn, then the depth cleared, so no wall, ceiling or
    // roof ever hides a light or a beam (from wherever the camera looks)
    this.back = new THREE.Scene();
    this.camera = new THREE.PerspectiveCamera(50, 1, 0.05, 300);
    this.camera.up.set(0, 0, 1);
    // the models are lit as the desktop lights them (model3d KEY, FILL, AMBIENT)
    this.scene.add(new THREE.AmbientLight(0xffffff, AMBIENT * Math.PI));
    for (const [d, k] of [[KEY, KEY_K], [FILL, FILL_K]]) {
      const sun = new THREE.DirectionalLight(0xffffff, k * Math.PI);
      sun.position.set(d[0], d[1], d[2]);
      this.scene.add(sun);
    }
    // the beams for the room's shader, a row of four texels each
    this.beamData = new Float32Array(MAX_BEAMS * 4 * 4);
    this.beamTex = new THREE.DataTexture(this.beamData, 4, MAX_BEAMS, THREE.RGBAFormat, THREE.FloatType);
    this.beamTex.needsUpdate = true;
    // the gobo pictures in one atlas
    this.atlas = document.createElement('canvas');
    this.atlas.width = ATLAS * CELL; this.atlas.height = ATLAS * CELL;
    this.goboTex = new THREE.CanvasTexture(this.atlas);
    this.goboTex.flipY = false;
    this.goboTex.generateMipmaps = false;
    this.goboTex.minFilter = THREE.LinearFilter;
    this.goboCells = new Map();
    this.roomMat = new THREE.ShaderMaterial({
      vertexShader: ROOM_VS, fragmentShader: ROOM_FS,
      uniforms: { uBeams: { value: this.beamTex }, uGobos: { value: this.goboTex }, uCount: { value: 0 }, uDark: { value: 0.55 }, uTint: { value: new THREE.Vector3() }, uTintA: { value: 0 }, uHalf: { value: new THREE.Vector2(3, 3) }, uGrid: { value: 1 }, uKnee: { value: 1 } },
    });
    // things in the room are lit by the beams the same way (the same uniforms, without the floor's grid)
    this.propMat = new THREE.ShaderMaterial({ vertexShader: ROOM_VS, fragmentShader: ROOM_FS, uniforms: { ...this.roomMat.uniforms, uGrid: { value: 0 }, uKnee: { value: 0.38 } } });
    this.edgeMat = new THREE.LineBasicMaterial({ color: 0x3a4b5e });
    this.beamMat = new THREE.ShaderMaterial({ vertexShader: BEAM_VS, fragmentShader: BEAM_FS, side: THREE.BackSide, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending });
    this.rayMat = new THREE.LineBasicMaterial({ vertexColors: true, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending });
    this.glowMat = new THREE.ShaderMaterial({ vertexShader: POINT_VS, fragmentShader: POINT_FS, uniforms: { uScale: { value: 1 }, uSoft: { value: 1 } }, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending });
    this.dotMat = new THREE.ShaderMaterial({ vertexShader: POINT_VS, fragmentShader: POINT_FS, uniforms: { uScale: { value: 1 }, uSoft: { value: 0 } }, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending });
    this.puffMat = new THREE.ShaderMaterial({ vertexShader: PUFF_VS, fragmentShader: POINT_FS, uniforms: { uFocal: { value: 500 }, uSoft: { value: 1 } }, transparent: true, depthWrite: false, blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneMinusSrcAlphaFactor });
    // the models' materials (made from the scene's `materials`) and pieces (from its `models`, once per kind)
    this.mats = null;
    this.modelGeo = new Map();
    // the dynamic geometry: beam cones, laser rays, glows and dots, fog puffs
    this.beams = this.dynamic(this.beamMat, THREE.Mesh, { position: 3, aApex: 3, aAxis: 3, aInfo: 4, aCol: 3 }, MAX_BEAMS * 24 * 3);
    this.rays = this.dynamic(this.rayMat, THREE.LineSegments, { position: 3, color: 3 }, 2048);
    // the faint sheet of light between a laser's rays (as haze shows it; each triangle both ways round, so it shows
    // from either side)
    this.sheetMat = new THREE.MeshBasicMaterial({ vertexColors: true, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending });
    this.sheets = this.dynamic(this.sheetMat, THREE.Mesh, { position: 3, color: 3 }, 1536);
    this.glows = this.dynamic(this.glowMat, THREE.Points, { position: 3, aSize: 1, aCol: 4 }, 512);
    this.dots = this.dynamic(this.dotMat, THREE.Points, { position: 3, aSize: 1, aCol: 4 }, 2048);
    this.puffs = this.dynamic(this.puffMat, THREE.Points, { position: 3, aSize: 1, aCol: 4 }, 512);
    // things behind other things, dashed over them: in the backdrop, after the things (under the lights and beams)
    this.hiddenMat = new THREE.LineBasicMaterial({ vertexColors: true, transparent: true, opacity: 0.78, depthTest: false, depthWrite: false });
    this.hidden = this.dynamic(this.hiddenMat, THREE.LineSegments, { position: 3, color: 3 }, 16384);
    this.scene.remove(this.hidden.obj); this.back.add(this.hidden.obj); this.hidden.obj.renderOrder = 10;
    this.beams.obj.renderOrder = 1; this.sheets.obj.renderOrder = 2; this.rays.obj.renderOrder = 2; this.puffs.obj.renderOrder = 3; this.glows.obj.renderOrder = 4; this.dots.obj.renderOrder = 5;
    this.models = new THREE.Group();
    this.scene.add(this.models);
    this.room = null;
    this.props = [];
    this.lightObjs = [];
    this.composer = null;
    this.w = 0; this.h = 0;
    this.setTier(tier);
  }

  /// A geometry rewritten every frame (one draw call for all of its kind).
  dynamic(mat, Kind, attrs, max) {
    const g = new THREE.BufferGeometry();
    const arrays = {};
    for (const [name, n] of Object.entries(attrs)) {
      arrays[name] = new Float32Array(max * n);
      const a = new THREE.BufferAttribute(arrays[name], n);
      a.setUsage(THREE.DynamicDrawUsage);
      g.setAttribute(name, a);
    }
    g.setDrawRange(0, 0);
    const obj = new Kind(g, mat);
    obj.frustumCulled = false;
    this.scene.add(obj);
    return { g, obj, arrays, attrs, max, n: 0 };
  }

  push(d, vals) {
    if (d.n >= d.max) return;
    let k = 0;
    for (const [name, n] of Object.entries(d.attrs)) {
      const arr = d.arrays[name];
      for (let j = 0; j < n; j++) arr[d.n * n + j] = vals[k++];
    }
    d.n++;
  }

  flush(d) {
    for (const name of Object.keys(d.attrs)) {
      const a = d.g.getAttribute(name);
      a.needsUpdate = true;
      a.clearUpdateRanges();
      a.addUpdateRange(0, d.n * d.attrs[name]);
    }
    d.g.setDrawRange(0, d.n);
    d.n = 0;
  }

  setTier(tier) {
    this.tier = tier;
    this.segments = tier >= 2 ? 24 : 14;
    if (this.composer) { this.composer.dispose(); this.composer = null; }
    if (tier >= 3 && THREE.EffectComposer) {
      try {
        const c = new THREE.EffectComposer(this.renderer);
        // the glow draws the scene into pictures of its own, which aren't smoothed like the canvas: give them
        // several samples a pixel too (set before they are first used)
        c.renderTarget1.samples = c.renderTarget2.samples = Math.min(4, this.renderer.capabilities.maxSamples || 0);
        c.addPass(new THREE.RenderPass(this.back, this.camera));
        const front = new THREE.RenderPass(this.scene, this.camera);
        front.clear = false;
        front.clearDepth = true;
        c.addPass(front);
        this.bloom = new THREE.UnrealBloomPass(new THREE.Vector2(256, 256), 0.55, 0.35, 0.55);
        c.addPass(this.bloom);
        c.addPass(new THREE.OutputPass());
        this.composer = c;
      } catch (e) { console.warn('no bloom', e); this.composer = null; }
    }
    this.w = 0; // size again
  }

  resize(w, h) {
    const dpr = window.devicePixelRatio || 1;
    const pr = this.tier >= 3 ? Math.min(dpr, 2) : this.tier === 2 ? Math.min(dpr, 1.5) : Math.min(dpr, 1) * 0.7;
    if (w === this.w && h === this.h && pr === this.pr) return;
    this.w = w; this.h = h; this.pr = pr;
    this.renderer.setPixelRatio(pr);
    this.renderer.setSize(w, h, false);
    if (this.composer) {
      this.composer.setPixelRatio(pr);
      this.composer.setSize(w, h);
      this.bloom.resolution.set(w * pr / 2, h * pr / 2);
    }
  }

  setScene(sc) {
    if (this.room) { this.back.remove(this.room, this.edges); this.room.geometry.dispose(); this.edges.geometry.dispose(); }
    // the room: the surfaces seen from inside (the near walls drop away as in the desktop's view)
    const pos = [], col = [], nor = [];
    const base = (n) => n[2] > 0.5 ? [0x2b, 0x3a, 0x4c] : n[2] < -0.5 ? [0x20, 0x2a, 0x37] : n[1] < -0.5 ? [0x26, 0x33, 0x43] : [0x22, 0x2e, 0x3c];
    for (const s of sc.surf) {
      const c = s.c;
      const tris = s.s0 > 0 ? [[0, 1, 2], [0, 2, 3]] : [[0, 2, 1], [0, 3, 2]];
      const bc = base(s.n).map((x) => x / 255);
      for (const t of tris) for (const i of t) { pos.push(...c[i]); col.push(...bc); nor.push(...s.n); }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    g.setAttribute('aCol', new THREE.Float32BufferAttribute(col, 3));
    g.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
    this.room = new THREE.Mesh(g, this.roomMat);
    this.roomMat.uniforms.uHalf.value.set(sc.room.width / 2, sc.room.depth / 2);
    const ep = [];
    for (const [a, b] of sc.room.edges) ep.push(...a, ...b);
    const eg = new THREE.BufferGeometry();
    eg.setAttribute('position', new THREE.Float32BufferAttribute(ep, 3));
    this.edges = new THREE.LineSegments(eg, this.edgeMat);
    this.back.add(this.room, this.edges);
    // things in the room: their meshes, shaded as the desktop shades them (ui/stage/props.rs `shade`), in the backdrop
    // with the room so beams light them too; everything in one mesh, but each thing flat on a wall in its own, hidden
    // while the camera can't see its wall (`Prop::seen_from`)
    for (const m of this.props || []) { this.back.remove(m); m.geometry.dispose(); }
    this.props = [];
    const free = (sc.props || []).filter((q) => !q.inward);
    if (free.length) this.props.push(this.propMesh(free));
    for (const q of (sc.props || []).filter((q) => q.inward)) {
      const m = this.propMesh([q]);
      m.userData.wall = { inward: q.inward, pos: q.pos };
      this.props.push(m);
    }
    for (const m of this.props) this.back.add(m);
    // the lights' models: three parts each (base, yoke, head) holding its pieces
    if (!this.mats) this.mats = this.materials(sc.materials || {});
    for (const o of this.lightObjs) { this.models.remove(o.group); o.lens.dispose(); o.hot.dispose(); }
    const off = (k) => hexRgb((sc.materials && sc.materials[k] || { rgb: '2a3546' }).rgb).map((v) => v / 255);
    this.lensOff = off('lens'); this.hotOff = off('hot');
    this.lightObjs = sc.lights.map((l) => {
      const group = new THREE.Group();
      group.position.set(l.pos[0], l.pos[1], l.pos[2]);
      this.models.add(group);
      const parts = [0, 1, 2].map(() => { const g = new THREE.Group(); g.matrixAutoUpdate = false; group.add(g); return g; });
      const lens = new THREE.MeshBasicMaterial(), hot = new THREE.MeshBasicMaterial();
      let pieces = this.modelGeo.get(l.model);
      if (!pieces && sc.models && sc.models[l.model]) {
        pieces = sc.models[l.model].map((p) => ({ part: p.part, mat: p.mat, decal: p.decal, geo: pieceGeometry(p) }));
        this.modelGeo.set(l.model, pieces);
      }
      for (const p of pieces || []) {
        const mat = p.mat === 'lens' ? lens : p.mat === 'hot' ? hot : this.mats[p.mat + (p.decal ? '+' : '')] || this.mats.body;
        const mesh = new THREE.Mesh(p.geo, mat);
        mesh.renderOrder = p.decal ? 0.5 : 0;
        parts[p.part].add(mesh);
      }
      // a light that can't move sits the same way until the scene changes
      if (l.dir) frames(l, l.dir, null).forEach((f, j) => { setFrame(parts[j], f); parts[j].matrixWorldNeedsUpdate = true; });
      return { group, parts, lens, hot };
    });
  }

  /// One mesh for the things in `list` (their colour groups shaded per corner, lit by the beams through `propMat`).
  propMesh(list) {
    const pp = [], pc = [], pn = [], ix = [];
    for (const q of list) for (const m of q.mesh) {
      const rgb = hexRgb(m.rgb).map((v) => v / 255);
      const pos = new Int16Array(bytes(m.pos)), nor = new Int8Array(bytes(m.nor)), idx = new Uint32Array(bytes(m.idx));
      const base = pp.length / 3;
      for (let i = 0; i < pos.length / 3; i++) {
        const n = norm([nor[3 * i] / 127, nor[3 * i + 1] / 127, nor[3 * i + 2] / 127]);
        const k = AMBIENT + KEY_K * Math.max(dot(n, KEY), 0) + FILL_K * Math.max(dot(n, FILL), 0);
        pp.push(pos[3 * i] / 1000, pos[3 * i + 1] / 1000, pos[3 * i + 2] / 1000);
        pc.push(...rgb.map((v) => Math.min(v * k, 1)));
        pn.push(...n);
      }
      for (const i of idx) ix.push(base + i);
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(pp, 3));
    g.setAttribute('aCol', new THREE.Float32BufferAttribute(pc, 3));
    g.setAttribute('normal', new THREE.Float32BufferAttribute(pn, 3));
    g.setIndex(new THREE.BufferAttribute(new Uint32Array(ix), 1));
    return new THREE.Mesh(g, this.propMat);
  }

  /// The models' materials: shaded with highlights and a cool rim (model3d `RIM`), decals ('+') pulled towards the
  /// camera so they never sink into the surface under them.
  materials(list) {
    const out = {};
    for (const [key, m] of Object.entries(list)) {
      for (const decal of [false, true]) {
        const c = hexRgb(m.rgb).map((v) => v / 255);
        let mat;
        if (m.glow) {
          mat = new THREE.MeshBasicMaterial({ color: new THREE.Color(c[0], c[1], c[2]) });
        } else {
          mat = new THREE.MeshPhongMaterial({ color: new THREE.Color(c[0], c[1], c[2]), specular: new THREE.Color().setScalar(m.spec * 0.3), shininess: m.shine });
          mat.onBeforeCompile = (sh) => {
            sh.uniforms.uRim = { value: new THREE.Color(RIM[0] / 255 * RIM_K, RIM[1] / 255 * RIM_K, RIM[2] / 255 * RIM_K) };
            sh.fragmentShader = 'uniform vec3 uRim;\n' + sh.fragmentShader.replace('#include <opaque_fragment>',
              'outgoingLight += uRim * pow(1.0 - clamp(dot(normal, normalize(vViewPosition)), 0.0, 1.0), 3.0);\n#include <opaque_fragment>');
          };
        }
        if (decal) { mat.polygonOffset = true; mat.polygonOffsetFactor = -1; mat.polygonOffsetUnits = -4; }
        out[key + (decal ? '+' : '')] = mat;
      }
    }
    if (!out.body) out.body = new THREE.MeshPhongMaterial({ color: 0x3c444f });
    return out;
  }

  setGobos(list) {
    const g = this.atlas.getContext('2d');
    g.fillStyle = '#000';
    g.fillRect(0, 0, this.atlas.width, this.atlas.height);
    this.goboCells = new Map();
    this.patterns = new Map();
    let cell = 0;
    list.forEach((gb, i) => {
      if (!gb.png) return;
      const img = new Image();
      if (gb.laser) {
        // a laser's pattern: the points it draws
        img.onload = () => { const pts = patternPoints(img); if (pts.length) this.patterns.set(i, pts); };
      } else {
        if (cell >= ATLAS * ATLAS) return;
        const at = cell++;
        this.goboCells.set(i, at);
        img.onload = () => {
          g.drawImage(img, (at % ATLAS) * CELL, Math.floor(at / ATLAS) * CELL, CELL, CELL);
          this.goboTex.needsUpdate = true;
        };
      }
      img.src = gb.png;
    });
    this.goboTex.needsUpdate = true;
  }

  render(lights, cam, dt, time) {
    const sc = S.scene;
    if (!sc || !this.room) { this.renderer.autoClear = true; this.renderer.render(this.scene, this.camera); return; }
    const w = this.w, h = this.h;
    const { eye, target } = camView(sc, cam);
    const minSide = Math.max(1, Math.min(w, h));
    const tan25 = Math.tan(25 * Math.PI / 180);
    this.camera.fov = 2 * Math.atan(tan25 * h / minSide) * 180 / Math.PI;
    this.camera.aspect = w / Math.max(h, 1);
    this.camera.position.set(eye[0], eye[1], eye[2]);
    this.camera.lookAt(target[0], target[1], target[2]);
    this.camera.updateProjectionMatrix();
    this.camera.updateMatrixWorld();
    // a thing flat on a wall shows while the camera can see that wall (the near walls are left out)
    for (const m of this.props || []) {
      const w = m.userData.wall;
      if (w) m.visible = seenFrom(w, eye);
    }
    const focal = minSide / 2 / tan25;
    const fwd = norm(sub(target, eye));
    const px = (p) => focal / Math.max(dot(sub(p, eye), fwd), 0.05);
    this.puffMat.uniforms.uFocal.value = focal * this.pr * (this.h / minSide) * (minSide / this.h);
    this.glowMat.uniforms.uScale.value = this.pr;
    this.dotMat.uniforms.uScale.value = this.pr;
    let nb = 0;
    const tex = this.beamData;
    const beam = (apex, axis, half, col, litA, glowB, gobo) => {
      if (nb >= MAX_BEAMS) return;
      const [uu] = across(axis);
      const o = nb * 16;
      tex.set([apex[0], apex[1], apex[2], Math.tan(half * Math.PI / 180), axis[0], axis[1], axis[2], gobo, col[0] / 255, col[1] / 255, col[2] / 255, litA, uu[0], uu[1], uu[2], glowB], o);
      nb++;
    };
    // the room in the dark, lit a little by the lights' colours (show_off)
    const lit = (lights || []).filter((x) => x.lit && x.l.body !== 'fog');
    const total = lit.reduce((a, x) => a + x.bright, 0);
    const kk = clamp(total / Math.max(1, (lights || []).length), 0, 1);
    const ru = this.roomMat.uniforms;
    // (the desktop darkens and tints through egui's blending, which comes out lighter than a plain mix: matched by eye)
    ru.uDark.value = (150 - 50 * kk) / 255 * 0.45;
    if (total > 0) {
      const m = [0, 1, 2].map((i) => lit.reduce((a, x) => a + x.colour[i] * x.bright, 0) / total / 255);
      ru.uTint.value.set(m[0], m[1], m[2]);
      ru.uTintA.value = 0.05 + 0.12 * kk;
    } else ru.uTintA.value = 0;
    // things behind other things show through them, dashed (ui/stage/props.rs `hidden`): DASH pixels on, GAP off along
    // each stretch as seen, each dash put back in the room where it is seen
    const proj = new THREE.Vector3();
    const onScreen = (p) => { proj.set(p[0], p[1], p[2]).project(this.camera); return [proj.x * w / 2, proj.y * h / 2, Math.max(dot(sub(p, eye), fwd), 0.05)]; };
    for (const [q, a, b] of hiddenOutlines(sc, eye, DASH / focal * (this.tier >= 2 ? 1 : 2))) {
      const c = mix(outlineColour(hexRgb(q.rgb)), [4, 6, 12], ru.uDark.value).map((v) => v / 255);
      const sa = onScreen(a), sb = onScreen(b), long = Math.hypot(sb[0] - sa[0], sb[1] - sa[1]);
      // how far along the stretch in the room a share `f` of it on the screen is
      const deep = (f) => f * sa[2] / ((1 - f) * sb[2] + f * sa[2]);
      const at = (f) => { const t = deep(f); return add(a, scl(sub(b, a), t)); };
      for (let x = 0; x < long; x += DASH + GAP) {
        this.push(this.hidden, [...at(x / long), ...c]);
        this.push(this.hidden, [...at(Math.min(x + DASH, long) / long), ...c]);
      }
    }
    const edge = mix([0x3a, 0x4b, 0x5e], [4, 6, 12], ru.uDark.value);
    this.edgeMat.color.setRGB(edge[0] / 255, edge[1] / 255, edge[2] / 255);
    const bg = mix([0x0a, 0x10, 0x1c], [4, 6, 12], ru.uDark.value);
    this.renderer.setClearColor(new THREE.Color(bg[0] / 255, bg[1] / 255, bg[2] / 255), 1);

    const seg = this.segments;
    const cone = (apex, from, axis, half, col, haze) => {
      const [uu, vv] = across(axis), t = Math.tan(half * Math.PI / 180);
      const ring = [];
      let len = 0;
      for (let j = 0; j < seg; j++) {
        const q = j / seg * Math.PI * 2;
        const d = norm(add(axis, scl(add(scl(uu, Math.cos(q)), scl(vv, Math.sin(q))), t)));
        const hit = hitPoint(sc, from, d);
        ring.push(hit);
        if (hit) len = Math.max(len, dot(sub(hit, apex), axis));
      }
      if (len <= 0) return;
      const c = col.map((x) => x / 255);
      const info = [t, haze, len, 0];
      for (let j = 0; j < seg; j++) {
        const a = ring[j], b = ring[(j + 1) % seg];
        if (!a || !b) continue;
        for (const p of [apex, a, b]) this.push(this.beams, [p[0], p[1], p[2], apex[0], apex[1], apex[2], axis[0], axis[1], axis[2], ...info, ...c]);
      }
    };
    (lights || []).forEach((x, i) => {
      const l = x.l, o = this.lightObjs[i];
      if (!o) return;
      // drawn bigger than life when far, so it can still be seen (models.rs `grow`)
      const k = clamp(34 / (0.45 * px(l.pos)), 1, 1.8);
      const apex = add(l.pos, scl(sub(l.head, l.pos), k));
      // the model: its parts where the head points now, the lenses in the light's colour when it is on (a strobe's
      // flash white, a laser its first beam's colour; their bright middles towards white: model3d `lens_colours`)
      if (!l.dir) frames(l, x.dir, x.yoke).forEach((f, j) => { setFrame(o.parts[j], f); o.parts[j].matrixWorldNeedsUpdate = true; });
      if (x.lit) {
        const c = l.body === 'strobe' ? [0xf4, 0xf8, 0xff] : l.body === 'laser' ? (x.beams || l.beams || [x.colour])[0] : x.colour;
        o.lens.color.setRGB(c[0] / 255, c[1] / 255, c[2] / 255);
        o.hot.color.setRGB(...c.map((v) => (v + (255 - v) * 0.55) / 255));
      } else {
        o.lens.color.setRGB(...this.lensOff);
        o.hot.color.setRGB(...this.hotOff);
      }
      o.group.scale.setScalar(k);
      // its light
      if (l.body === 'fog') {
        if (x.fog > 0.02) {
          for (let p = 0; p < 8; p++) {
            const kf = (p + ((time * 0.4) % 1)) / 8;
            const wob = Math.sin(p * 2.3 + time * 0.7) * 0.15 * kf;
            const atp = add(apex, add(scl(x.dir, 0.15 + 1.8 * kf), [wob, -wob, 0.4 * kf * kf]));
            const a = Math.min(kf * 4, 1) * (1 - kf) * 10 * Math.sqrt(x.fog) / 255;
            this.push(this.puffs, [...atp, 0.06 + 0.5 * kf, 0xb8 / 255, 0xc2 / 255, 0xce / 255, Math.min(1, a * 1.6)]);
          }
        }
        return;
      }
      if (!x.lit) return;
      const pattern = l.body === 'laser' && x.gobo >= 0 && this.patterns ? this.patterns.get(x.gobo) : null;
      if (pattern) {
        // its pattern in dots where it lands, faint beams to it (stage.rs `draw_pattern`)
        const q = laserPose(x.laser, time), cols = x.beams || l.beams || [x.colour];
        const every = Math.max(1, Math.ceil(pattern.length / 40));
        pattern.forEach((p, i) => {
          const end = hitPoint(sc, l.head, laserRay(x.dir, l.side, q, p));
          if (!end) return;
          const c = cols[patternColour(p, cols.length)].map((v) => v / 255);
          if (i % every === 0) {
            const al = 0.06 + 0.12 * x.bright;
            this.push(this.rays, [...apex, ...c.map((v) => v * al)]);
            this.push(this.rays, [...end, ...c.map((v) => v * al)]);
          }
          this.push(this.dots, [...end, 1.8, c[0], c[1], c[2], 0.55 + 0.45 * x.bright]);
        });
      } else if (l.body === 'laser') {
        // the fan, posed and moving as its channels say (stage.rs `draw_rays`)
        const q = laserPose(x.laser, time);
        const sweep = Math.sin(time * 1.3) * 12;
        const cols = x.beams || l.beams || [x.colour];
        let last = null;
        for (let r = 0; r < 9; r++) {
          const d = laserRay(x.dir, l.side, q, [(-30 + r * 7.5 + sweep) / LASER_SPREAD, 0]);
          const end = hitPoint(sc, l.head, d);
          const c = cols[r % cols.length].map((v) => v / 255);
          // the sheet between this ray and the one before, in their colours
          if (end && last) {
            const sh = 0.05 + 0.07 * x.bright, m = c.map((v, j) => (v + last.c[j]) / 2 * sh);
            for (const p of [apex, last.end, end, apex, end, last.end]) this.push(this.sheets, [...p, ...m]);
          }
          last = end ? { end, c } : null;
          if (!end) continue;
          const al = 0.35 + 0.5 * x.bright;
          this.push(this.rays, [...apex, ...c.map((v) => v * al)]);
          this.push(this.rays, [...end, ...c.map((v) => v * al)]);
          this.push(this.dots, [...end, 2.5, c[0], c[1], c[2], 1]);
        }
      } else if (l.body === 'effect') {
        const [uu, ww] = across(x.dir), lean = 30 * Math.PI / 180;
        for (let r = 0; r < 6; r++) {
          const a = r / 6 * Math.PI * 2 + time * 0.6;
          const side = add(scl(uu, Math.cos(a)), scl(ww, Math.sin(a)));
          const d = norm(add(scl(x.dir, Math.cos(lean)), scl(side, Math.sin(lean))));
          cone(apex, l.head, d, l.half, x.colour, 0.08 + 0.12 * x.bright);
          beam(l.head, d, l.half, x.colour, 0.4 + 0.5 * x.bright, 0, -1);
        }
      } else {
        const cell = x.gobo >= 0 && this.goboCells.has(x.gobo) ? this.goboCells.get(x.gobo) : -1;
        const patterned = cell >= 0;
        cone(apex, l.head, x.dir, l.half, x.colour, patterned ? 0.03 + 0.07 * x.bright : 0.06 + 0.14 * x.bright);
        beam(l.head, x.dir, l.half, x.colour, patterned ? 0.4 + 0.6 * x.bright : 0.25 + 0.45 * x.bright, x.bright, cell);
      }
      // the lens glows in the light's colour
      const r = clamp(px(l.head) * 0.16, 4, 20);
      const c = x.colour.map((v) => v / 255);
      this.push(this.glows, [...apex, r * 1.8, c[0], c[1], c[2], 0.07 * x.bright * 4]);
      this.push(this.glows, [...apex, r, c[0], c[1], c[2], 0.16 * x.bright * 4]);
    });
    ru.uCount.value = nb;
    this.beamTex.needsUpdate = true;
    for (const d of [this.beams, this.sheets, this.rays, this.glows, this.dots, this.puffs, this.hidden]) this.flush(d);
    if (this.composer) this.composer.render(dt);
    else {
      const r = this.renderer;
      r.autoClear = false;
      r.clear();
      r.render(this.back, this.camera);
      r.clearDepth();
      r.render(this.scene, this.camera);
    }
  }

  dispose() {
    this.composer && this.composer.dispose();
    this.renderer.dispose();
    this.renderer.forceContextLoss && this.renderer.forceContextLoss();
  }
}

// ------------------------------------------------------------------ the 2D plan (no WebGL 2)
class Plan2D {
  constructor(canvas) { this.canvas = canvas; this.g = canvas.getContext('2d'); this.w = 0; this.h = 0; }
  resize(w, h) {
    const pr = Math.min(window.devicePixelRatio || 1, 2);
    if (w === this.w && h === this.h) return;
    this.w = w; this.h = h;
    this.canvas.width = Math.round(w * pr); this.canvas.height = Math.round(h * pr);
    this.g.setTransform(pr, 0, 0, pr, 0, 0);
  }
  setScene() {}
  setGobos() {}
  render(lights) {
    const g = this.g, w = this.w, h = this.h, sc = S.scene;
    g.fillStyle = '#0a101c'; g.fillRect(0, 0, w, h);
    if (!sc) return;
    const rw = sc.room.width, rd = sc.room.depth;
    const k = Math.min((w - 60) / rw, (h - 80) / rd);
    const cx = w / 2, cy = h / 2 + 10;
    // seen from above, the front of the room at the top
    const P = (p) => [cx + p[0] * k, cy - p[1] * k];
    g.fillStyle = '#141d2b'; g.strokeStyle = '#3a4b5e'; g.lineWidth = 1;
    g.fillRect(cx - rw * k / 2, cy - rd * k / 2, rw * k, rd * k);
    g.strokeRect(cx - rw * k / 2, cy - rd * k / 2, rw * k, rd * k);
    g.fillStyle = '#8a9bb4'; g.font = '12px ' + getComputedStyle(document.body).fontFamily; g.textAlign = 'center';
    g.fillText('Front', cx, cy - rd * k / 2 - 8);
    g.strokeStyle = 'rgba(52,70,90,0.6)';
    for (let x = Math.ceil(-rw / 2); x < rw / 2; x++) { g.beginPath(); g.moveTo(...P([x, -rd / 2])); g.lineTo(...P([x, rd / 2])); g.stroke(); }
    for (let y = Math.ceil(-rd / 2); y < rd / 2; y++) { g.beginPath(); g.moveTo(...P([-rw / 2, y])); g.lineTo(...P([rw / 2, y])); g.stroke(); }
    // things in the room, seen from above: each part, low ones first (a table's top over its legs, cushions over a
    // sofa's base)
    const parts = [];
    for (const q of sc.props || []) parts.push(...q.parts);
    parts.sort((a, b) => (a.c[2] + a.h[2]) - (b.c[2] + b.h[2]));
    for (const p of parts) {
      const c = hexRgb(p.rgb);
      g.fillStyle = css(c.map((v) => Math.round(v * 0.7))); g.strokeStyle = css(c); g.lineWidth = 1;
      g.beginPath();
      const m = P(p.c);
      if (p.u === 'cube' || p.u === 'disc') {
        const co = Math.cos(p.yaw), si = Math.sin(p.yaw);
        [[-1, -1], [1, -1], [1, 1], [-1, 1]].forEach(([sx, sy], i) => {
          const x = sx * p.h[0], y = sy * p.h[1];
          const s = P([p.c[0] + x * co - y * si, p.c[1] + x * si + y * co]);
          if (i) g.lineTo(...s); else g.moveTo(...s);
        });
        g.closePath();
      } else {
        // a tipped part (a leaf, a leaning trunk) is shorter seen from above
        const t = p.tilt || 0, deep = Math.abs(p.h[1] * Math.cos(t)) + Math.abs(p.h[2] * Math.sin(t));
        g.ellipse(m[0], m[1], p.h[0] * k, deep * k, -p.yaw, 0, Math.PI * 2);
      }
      g.fill(); g.stroke();
    }
    if (!lights) return;
    g.globalCompositeOperation = 'lighter';
    for (const x of lights) {
      if (!x.lit || x.l.body === 'fog') continue;
      const end = hitPoint(sc, x.l.head, x.dir);
      if (!end) continue;
      const a = P(x.l.head), b = P(end);
      const r = Math.max(6, Math.tan(x.l.half * Math.PI / 180) * Math.hypot(...sub(end, x.l.head)) * k);
      g.strokeStyle = css(x.colour, 0.25 + 0.3 * x.bright); g.lineWidth = 2;
      g.beginPath(); g.moveTo(...a); g.lineTo(...b); g.stroke();
      const grad = g.createRadialGradient(b[0], b[1], 0, b[0], b[1], r);
      grad.addColorStop(0, css(x.colour, 0.3 + 0.5 * x.bright)); grad.addColorStop(1, css(x.colour, 0));
      g.fillStyle = grad; g.beginPath(); g.arc(b[0], b[1], r, 0, Math.PI * 2); g.fill();
    }
    g.globalCompositeOperation = 'source-over';
    for (const x of lights) {
      const a = P(x.l.pos);
      g.fillStyle = x.lit ? css(x.colour) : '#55657a';
      g.strokeStyle = '#a8b8ca'; g.lineWidth = 1;
      g.beginPath(); g.arc(a[0], a[1], x.l.body === 'head' || x.l.body === 'scanner' ? 7 : 5, 0, Math.PI * 2); g.fill(); g.stroke();
    }
  }
  dispose() {}
}

// ------------------------------------------------------------------ quality: what this computer's graphics can take
const QUALITIES = ['auto', 'high', 'medium', 'low', 'lite'];
const QUALITY_NAMES = { auto: 'Auto', high: 'High', medium: 'Medium', low: 'Low', lite: 'Lite (2D)' };
let quality = QUALITIES.includes(store.get('bigscreen.quality')) ? store.get('bigscreen.quality') : 'auto';
let tier = 3;          // 3 high (glow), 2 medium, 1 low (fewer pixels, 30 frames a second), 0 lite (2D plan)
let view = null;
const perf = { frames: 0, since: nowS(), last: nowS(), stallT: 0, stalls: 0, slow: 0 };

function startView(t) {
  if (view) { view.dispose(); view = null; }
  // a fresh canvas: a WebGL canvas can't become a 2D one
  const old = $('gl'), canvas = document.createElement('canvas');
  canvas.id = 'gl';
  old.replaceWith(canvas);
  tier = t;
  if (t > 0) {
    try { view = new Stage3D(canvas, t); } catch (e) { console.warn('3D unavailable, using the 2D plan', e); tier = 0; }
  }
  if (!view) {
    const c2 = document.createElement('canvas');
    c2.id = 'gl';
    canvas.replaceWith(c2);
    view = new Plan2D(c2);
  }
  if (S.scene) view.setScene(S.scene);
  if (S.gobos.length) view.setGobos(S.gobos);
  perf.frames = 0; perf.since = perf.last = nowS(); perf.stallT = perf.stalls = 0; perf.slow = 0;
  showQuality();
  layout();
}

function wantedTier() {
  return { high: 3, medium: 2, low: 1, lite: 0 }[quality] ?? (navigator.hardwareConcurrency >= 4 ? 3 : 2);
}

function showQuality() {
  const now = quality === 'auto' ? `Auto (${['Lite', 'Low', 'Medium', 'High'][tier]})` : QUALITY_NAMES[quality];
  $('btn-quality').textContent = 'Quality: ' + now;
}

/// Auto: a step down when frames come too slowly for 6 s (measured over 3 s at a time), down to the 2D plan when even
/// Low can't keep up. Stalls (the room or the gobo pictures arriving, shaders being made, the tab coming back) say
/// nothing about the graphics: they are left out, so a slow start never leaves it on Low, unless nearly every frame
/// is one (graphics that slow).
function watchSpeed(t) {
  perf.frames++;
  const gap = t - perf.last;
  perf.last = t;
  if (gap > 0.25) { perf.stallT += gap; perf.stalls++; }
  const span = t - perf.since;
  if (span < 3) return;
  const steady = span - perf.stallT;
  const fps = steady >= 1 ? (perf.frames - perf.stalls) / steady : perf.frames / span;
  perf.frames = 0; perf.since = t; perf.stallT = perf.stalls = 0;
  if (quality !== 'auto' || document.hidden) return;
  const need = tier === 1 ? 22 : 40;
  if (fps < need) perf.slow++; else perf.slow = 0;
  if (perf.slow >= (tier === 1 ? 3 : 2) && tier > 0) {
    perf.slow = 0;
    if (tier === 3 && view && view.setTier) { tier = 2; view.setTier(2); showQuality(); layout(); }
    else startView(tier - 1);
  }
}

// ------------------------------------------------------------------ layout (as the desktop's: one unit `u`)
let U = 1, boardH = 120;
function layout() {
  const W = window.innerWidth, H = window.innerHeight;
  const narrow = W < 900 || W < H * 1.15;
  document.body.classList.toggle('narrow', narrow);
  $('page').classList.toggle('narrow', narrow);
  // the touch controls down the side take their width from the page
  const railW = railOn && !narrow ? 104 * clamp(Math.min(H / 1000, W / 1700), 0.55, 2.4) : 0;
  U = clamp(Math.min(H / 1000, (W - railW) / 1700), 0.55, 2.4);
  if (narrow) U = clamp(Math.min(W / 900, H / 1000), 0.55, 1.2);
  document.documentElement.style.setProperty('--u', U);
  const pad = 22 * U;
  if (railOn && !narrow) sizeRail(H, pad);
  const big = 1.5 * U;
  const n = S.scene ? S.scene.lights.length : 0;
  const rowH = n === 0 ? 0 : Math.floor(clamp(26 * big / n, 2, 6 * big));
  boardH = 6 + 18 + 58 * big + 7 + (n > 0 ? rowH * n + 5 : 0) + 14;
  $('board').style.height = boardH + 'px';
  const inner = W - 2 * pad - (railW ? 104 * U + 0.7 * pad : 0);
  const side = clamp(inner * 0.27, 300 * U, 520 * U);
  document.documentElement.style.setProperty('--side-w', narrow ? 'auto' : side + 'px');
  // the cards down the side, as many as fit (the AI card takes what is left, if it is enough)
  if (!narrow) {
    requestAnimationFrame(() => {
      const sideH = $('side').clientHeight;
      let y = 0;
      const gap = 14 * U;
      for (const [id, hh] of [['card-tempo', 150], ['card-listen', 140], ['card-song', 150]]) {
        const fits = y + hh * U <= sideH + 0.5;
        $(id).hidden = !fits;
        if (fits) y += hh * U + gap;
      }
      $('card-ai').hidden = sideH - y < 110 * U;
    });
  } else for (const id of ['card-tempo', 'card-listen', 'card-song', 'card-ai']) $(id).hidden = false;
  sizeCanvases();
}

function sizeCanvases() {
  const st = $('stage');
  if (view) view.resize(st.clientWidth, st.clientHeight);
  const wv = $('wave'), pr = Math.min(window.devicePixelRatio || 1, tier <= 1 ? 1 : 2);
  const w = $('board').clientWidth, h = $('board').clientHeight;
  if (wv.width !== Math.round(w * pr) || wv.height !== Math.round(h * pr)) { wv.width = Math.round(w * pr); wv.height = Math.round(h * pr); }
  wave.pr = pr; wave.w = w; wave.h = h;
  const dl = $('dial');
  const dw = dl.clientWidth, dh = dl.clientHeight, dpr = Math.min(window.devicePixelRatio || 1, 2);
  if (dl.width !== Math.round(dw * dpr)) { dl.width = Math.round(dw * dpr); dl.height = Math.round(dh * dpr); }
}
window.addEventListener('resize', layout);

// ------------------------------------------------------------------ the cards (from the board)
const last = new Map();
/// Text into an element only when it changed (no layout work every frame).
function setText(id, s) {
  s = s ?? '';
  if (last.get(id) === s) return;
  last.set(id, s);
  $(id).textContent = s;
}
function pill(p) {
  const e = document.createElement('span');
  e.className = 'pill' + (p.lit ? ' lit' : '');
  e.style.setProperty('--c', p.colour.join(','));
  e.textContent = p.text;
  return e;
}
/// Rebuild a part of the page from `items` only when they changed.
function setKids(id, key, build) {
  const k = JSON.stringify(key);
  if (last.get(id) === k) return;
  last.set(id, k);
  const el = $(id);
  el.replaceChildren(...build());
}
function div(cls, text) {
  const e = document.createElement('div');
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function drawBoard() {
  const b = S.board;
  if (!b) return;
  const t = b.top;
  setText('loc', t.line);
  if (t.song) {
    setText('song-cap', t.song.caption); setText('song-title', t.song.title); setText('song-sub', t.song.sub); setText('idle', '');
  } else {
    setText('song-cap', ''); setText('song-title', ''); setText('song-sub', ''); setText('idle', t.idle);
  }
  $('air').classList.toggle('on', t.on_air != null);
  setText('air-label', t.on_air != null ? t.air : 'Auto DJ off');
  setText('air-time', t.on_air != null ? mmss(t.on_air) : '');
  // over the stage
  $('look').hidden = !b.look;
  if (b.look) {
    setText('look-name', b.look.name);
    setKids('look-row', [b.look.palette, b.look.colours, b.look.tags], () => {
      const kids = b.look.palette.map((c) => {
        const s = document.createElement('span');
        s.className = 'swatch';
        s.style.background = css(c);
        s.style.boxShadow = `0 0 0 ${4 * U}px ${css(c, 0.25)}`;
        return s;
      });
      if (b.look.colours) kids.push(Object.assign(document.createElement('span'), { className: 'look-colours', textContent: b.look.colours }));
      for (const tg of b.look.tags) kids.push(pill(tg));
      return kids;
    });
    setText('look-why', b.look.why);
  }
  setKids('hears', [b.hears, b.section], () => [b.hears, b.section].filter(Boolean).map(pill));
  setText('totals', b.totals);
  $('off').hidden = b.on || !S.connected;
  // tempo & energy
  setText('bpm', b.tempo.bpm);
  setText('tempo-note', b.tempo.note);
  // listening
  setText('listen-src', b.listen.source);
  setKids('heard', b.listen.heard, () => b.listen.heard.map(pill));
  // the song
  const s = b.song;
  setText('song-time', s.time);
  setKids('song-body', [s.parts.map((p) => [p.name, p.at, p.end, p.energy, p.now]), s.length, s.now, s.next, s.next_is_drop, s.from, s.line, s.heard, s.heard_for, s.drops, s.summary], () => {
    if (!s.parts.length) {
      const kids = [div('song-line', s.line)];
      if (s.heard) {
        const row = div('song-row');
        row.append(pill(s.heard), div('for', s.heard_for), div('drops', s.drops));
        kids.push(row);
      }
      if (s.summary) kids.push(div('song-foot', s.summary));
      return kids;
    }
    const strip = div('strip');
    for (const p of s.parts) {
      const x0 = clamp(p.at / s.length, 0, 1), x1 = clamp(p.end / s.length, 0, 1);
      if (x1 <= x0) continue;
      const e = div('part', p.name);
      e.style.left = `calc(${x0 * 100}% + 1px)`;
      e.style.width = `calc(${(x1 - x0) * 100}% - 2px)`;
      e.style.background = css(mix(C.calmPart, C.pink, p.energy), p.now ? 0.95 : 0.4);
      strip.append(e);
    }
    const head = div('head');
    head.id = 'song-head';
    head.hidden = true;
    strip.append(head);
    const nx = div('song-next');
    const next = div('next' + (s.next_is_drop ? ' drop' : ''), s.next);
    next.id = 'song-next';
    nx.append(div('now', s.now), next);
    return [strip, nx, div('song-foot', s.from)];
  });
  // AI at work
  const ai = b.ai;
  setText('ai-totals', ai.totals);
  setKids('ai-body', [ai.now, ai.none, ai.idle, ai.steps], () => {
    if (!ai.now && ai.none) return [div('ai-none', 'No AI set up: every look is designed right here, live, from what it hears.')];
    const top = div('ai-now' + (ai.now ? ' busy' : ''));
    if (ai.now) {
      const dots = div('ai-dots');
      dots.id = 'ai-dots';
      dots.append(document.createElement('i'), document.createElement('i'), document.createElement('i'));
      top.append(dots, document.createTextNode(ai.now));
    } else top.textContent = ai.idle;
    const steps = div('ai-steps');
    for (const ev of ai.steps) {
      const st = div('ai-step');
      st.style.setProperty('--c', ev.colour.join(','));
      const tline = div('t');
      tline.append(Object.assign(document.createElement('b'), { textContent: ev.text }), Object.assign(document.createElement('span'), { className: 'ago', textContent: ev.ago }));
      st.append(tline);
      if (ev.why) st.append(div('why', ev.why));
      steps.append(st);
    }
    return [top, steps];
  });
  // as many steps as fit
  const body = $('ai-body');
  const room = body.parentElement.clientHeight - 36 * U - 14 * U - 34 * U;
  [...body.querySelectorAll('.ai-step')].forEach((e, i) => { e.hidden = (i + 1) * 44 * U > room; });
}

/// What moves every frame: the beat, the glows, the moments, the dial, the levels, the song's playhead.
function animate(t, dt) {
  const b = S.board, fl = flash();
  const palette = b && b.palette && b.palette.length ? b.palette : [C.cyan, C.pink];
  const energy = b ? b.energy : 0;
  // the page glows in the look's colours, a little brighter on the beat
  const lift = 0.10 + 0.10 * energy + 0.08 * fl * energy;
  const st = $('stage').getBoundingClientRect(), sd = $('side').getBoundingClientRect();
  glowAt('glow-a', st.left + st.width / 2, st.bottom, st.width * 0.75, palette[0], lift);
  glowAt('glow-b', sd.right, sd.top, sd.width * 1.6, palette[1 % palette.length], lift * 0.8);
  const tl = $('topline');
  const grad = `linear-gradient(to right, ${(palette.length > 1 ? palette : [palette[0], palette[0]]).map((c) => css(c)).join(',')})`;
  if (last.get('topline') !== grad) { last.set('topline', grad); tl.style.background = grad; }
  tl.style.opacity = S.playing ? 0.35 + 0.65 * fl : 0.25;
  const edge = S.playing ? mix(C.edge, palette[0], 0.25 + 0.5 * fl * energy) : C.edge;
  $('stage').style.setProperty('--stage-edge', css(edge));
  // on air: the dot beats
  const dotEl = $('air-dot');
  const kk = S.playing ? fl : 0;
  dotEl.style.boxShadow = `0 0 0 ${(1 + 3 * kk) * U}px rgba(255,59,48,${0.25 + 0.3 * kk})`;
  // the four beats of the bar
  const beat = b ? b.tempo.beat : 0;
  const beatsBox = document.querySelectorAll('.beats i');
  beatsBox.forEach((e, i) => {
    const on = S.playing && i === beat;
    e.style.background = on ? css(mix(C.cyan, [255, 255, 255], fl * 0.6)) : css(C.track);
    e.style.boxShadow = on ? `0 0 0 ${6 * U * fl}px ${css(C.cyan, 0.3 * fl)}` : 'none';
  });
  drawDial(b ? b.tempo : null, fl);
  // lows / mids / highs: they rise at once and fall slowly
  const keep = Math.pow(0.92, clamp(dt, 0, 0.5) * 60);
  S.shown = S.shown.map((v, i) => (S.levels[i] > v ? S.levels[i] : v * keep + S.levels[i] * (1 - keep)));
  const bands = $('bands');
  if (!bands.childElementCount) {
    for (const [name, c] of BANDS) {
      const row = div('band');
      const track = document.createElement('div');
      const fill = document.createElement('i');
      fill.style.background = css(c);
      fill.style.boxShadow = `0 0 0 ${3 * U}px ${css(c, 0.18)}`;
      track.append(fill);
      row.append(Object.assign(document.createElement('span'), { textContent: name }), track);
      bands.append(row);
    }
  }
  [...bands.querySelectorAll('i')].forEach((e, i) => { e.style.width = (clamp(S.shown[i], 0, 1) * 100).toFixed(1) + '%'; });
  // the song's playhead and the drop counting down
  const s = b && b.song;
  const head = $('song-head');
  if (head && s && s.at != null && s.length > 0) { head.hidden = false; head.style.left = clamp(s.at / s.length, 0, 1) * 100 + '%'; } else if (head) head.hidden = true;
  const nx = $('song-next');
  if (nx) nx.style.opacity = s && s.next_is_drop && s.drop_soon ? 0.6 + 0.4 * (Math.sin(t * 6) * 0.5 + 0.5) : 1;
  const dots = $('ai-dots');
  if (dots) [...dots.children].forEach((e, i) => { e.style.background = css(mix(C.track, C.cyan, Math.sin(t * 4 - i * 0.7) * 0.5 + 0.5)); });
  moment(b, t);
  setText('shot', S.scene ? `3D view  ·  ${S.scene.shots[S.cam.shot % S.scene.shots.length].name}` : '');
}

function glowAt(id, x, y, r, c, a) {
  const e = $(id);
  const k = JSON.stringify([Math.round(x), Math.round(y), Math.round(r), c]);
  if (last.get(id) !== k) {
    last.set(id, k);
    e.style.left = x + 'px'; e.style.top = y + 'px'; e.style.width = e.style.height = 2 * r + 'px';
    e.style.background = `radial-gradient(circle closest-side, ${css(c)}, ${css(c, 0)})`;
  }
  e.style.opacity = clamp(a, 0, 1);
}

/// The energy dial (beat_card): an arc from cyan to pink, the number in the middle and the word under it.
function drawDial(tp, fl) {
  const cv = $('dial');
  if (!cv.width) return;
  const g = cv.getContext('2d'), dpr = cv.width / Math.max(cv.clientWidth, 1);
  const w = cv.clientWidth, h = cv.clientHeight;
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  g.clearRect(0, 0, w, h);
  const rad = Math.max(10, Math.min(w, h * 1.25) / 2 - 8 * U);
  const cx = w / 2, cy = rad + 8 * U;
  const a0 = Math.PI * 0.75, sweep = Math.PI * 1.5, lw = 10 * U;
  g.lineWidth = lw; g.lineCap = 'butt';
  g.strokeStyle = css(C.track);
  g.beginPath(); g.arc(cx, cy, rad, a0, a0 + sweep); g.stroke();
  const v = tp ? tp.energy : 0;
  const n = Math.ceil(v * 40);
  for (let i = 0; i < n; i++) {
    const f0 = i / 40, f1 = Math.min((i + 1) / 40, v);
    g.strokeStyle = css(mix(C.cyan, C.pink, (f0 + f1) / 2));
    g.beginPath(); g.arc(cx, cy, rad, a0 + sweep * f0, a0 + sweep * f1 + 0.01); g.stroke();
  }
  if (v > 0) {
    const tip = a0 + sweep * v;
    g.fillStyle = css(mix(C.cyan, C.pink, v));
    g.beginPath(); g.arc(cx + Math.cos(tip) * rad, cy + Math.sin(tip) * rad, lw * 0.5 + 3 * U * fl, 0, Math.PI * 2); g.fill();
  }
  const font = getComputedStyle(document.body).fontFamily;
  g.fillStyle = css(C.text); g.textAlign = 'center'; g.textBaseline = 'middle';
  g.font = `700 ${28 * U}px ${font}`;
  g.fillText(String(Math.round(v * 100)), cx, cy);
  g.fillStyle = css(C.dim);
  g.font = `700 ${10.5 * U}px ${font}`;
  if ('letterSpacing' in g) g.letterSpacing = `${10.5 * U * 0.14}px`;
  g.fillText((tp ? tp.word : 'energy').toUpperCase(), cx, cy + rad * 0.62);
  if ('letterSpacing' in g) g.letterSpacing = '0px';
}

/// The big moments in the middle of the stage (moment in ui/bigscreen.rs).
function moment(b, t) {
  const mo = b && b.moment;
  const el = $('moment'), fl = $('flash');
  const kind = mo ? mo.kind : '';
  if (last.get('moment') !== kind) {
    last.set('moment', kind);
    el.replaceChildren();
    if (kind === 'Drop') el.append(div('drop caps-none', 'DROP'));
    else if (kind === 'Ready') {
      const bt = div('ready-beats');
      for (let i = 0; i < 4; i++) bt.append(document.createElement('i'));
      el.append(div('ready caps', 'Get ready'), bt);
    } else if (kind === 'Riser') {
      const bar = div('riser-bar');
      bar.append(document.createElement('i'));
      el.append(div('riser caps', 'Building up'), bar);
    } else if (kind === 'Flash') el.append(div('flash-name caps', ''));
  }
  fl.style.opacity = 0;
  if (!mo) return;
  if (kind === 'Drop') {
    // the drop: a white flash fading, DROP shrinking and fading over four beats (it runs on between boards)
    const since = mo.since + (S.playing ? (nowS() - (S.boardAt || nowS())) * S.rate : 0);
    fl.style.opacity = 0.30 * Math.exp(-2.5 * since);
    const grow = 1 + 0.25 * (1 - since / 4), fade = clamp(1 - since / 4, 0, 1);
    const d = el.firstChild;
    d.style.fontSize = 120 * U * grow + 'px';
    d.style.opacity = fade;
    d.style.setProperty('--shadow', 0.5 * fade);
  } else if (kind === 'Ready') {
    el.firstChild.style.opacity = 0.6 + 0.4 * (Math.sin(t * 8) * 0.5 + 0.5);
    [...el.querySelectorAll('.ready-beats i')].forEach((e, i) => e.classList.toggle('on', i <= mo.beat));
  } else if (kind === 'Riser') {
    el.querySelector('.riser-bar i').style.width = mo.fill * 100 + '%';
  } else if (kind === 'Flash') {
    const f = el.firstChild;
    f.textContent = mo.name;
    f.style.opacity = 0.4 + 0.6 * mo.k;
  }
}

// ------------------------------------------------------------------ the timeline (timeline_sized in ui/autodj.rs)
const LOWS = [255, 50, 140], MIDS = [255, 196, 60], HIGHS = [40, 214, 255];
const STAGE_BG = [0x1a, 0x23, 0x36], LIGHT_OFF = [0x26, 0x30, 0x45], SOFT = '#8e9ab4', ACCENT = [0x24, 0xa0, 0xcd];
const SPAN = 60;
const wave = { pr: 1, w: 0, h: 0, loudest: 0.02 };

function drawWave(dt) {
  const cv = $('wave'), g = cv.getContext('2d');
  const { pr, w, h } = wave;
  if (!w || !h) return;
  g.setTransform(pr, 0, 0, pr, 0, 0);
  g.clearRect(0, 0, w, h);
  const font = getComputedStyle(document.body).fontFamily;
  const big = 1.5 * U;
  const order = S.scene ? S.scene.order : [];
  const nL = order.length;
  const rowH = nL === 0 ? 0 : Math.floor(clamp(26 * big / nL, 2, 6 * big));
  const lightsH = rowH * nL;
  const marksH = 18, waveH = 58 * big, ticksH = 7, timesH = 14;
  g.fillStyle = css(STAGE_BG);
  roundRect(g, 0, 0, w, h, 8); g.fill();
  const now = engineNow();
  const W = S.wave;
  const L = 10, R = w - 10, IW = R - L;
  const xOf = (t) => R - (now - t) / SPAN * IW;
  const marksT = 6, waveT = marksT + marksH, ticksT = waveT + waveH, lightsT = ticksT + ticksH + 2;
  const timesY = h - timesH / 2 - 1;
  const mid = waveT + waveH / 2;
  const recent = W.slices.length && W.slices[W.slices.length - 1].at > now - SPAN;
  if (!recent) {
    g.fillStyle = SOFT; g.font = `12.5px ${font}`; g.textAlign = 'center'; g.textBaseline = 'middle';
    g.fillText('The last minute of music shows here while the Auto DJ listens', w / 2, mid);
    return;
  }
  g.save();
  g.beginPath(); g.rect(0, 0, w, h); g.clip();
  // the looks: each tints the time it played, in its first colour
  const looks = W.marks.filter((m) => m.kind === 'look');
  looks.forEach((m, i) => {
    const end = i + 1 < looks.length ? looks[i + 1].at : now;
    const x0 = Math.max(xOf(m.at), L), x1 = xOf(end);
    if (m.palette.length && x1 > x0) { g.fillStyle = css(m.palette[0], 0.09); g.fillRect(x0, waveT, x1 - x0, ticksT + ticksH - waveT); }
  });
  g.strokeStyle = 'rgba(255,255,255,0.05)'; g.lineWidth = 1;
  for (let k = 1; k < 4; k++) { const x = xOf(now - SPAN * k / 4); g.beginPath(); g.moveTo(x, waveT); g.lineTo(x, ticksT + ticksH); g.stroke(); }
  g.strokeStyle = 'rgba(255,255,255,0.07)';
  g.beginPath(); g.moveTo(L, mid); g.lineTo(R, mid); g.stroke();
  // the slices added up into columns 2 px apart, by their own time (so they don't shimmer as they scroll)
  const pitch = 2, cols = Math.max(1, Math.floor(IW / pitch)), dtc = SPAN / cols;
  const first = Math.floor((now - SPAN) / dtc);
  const B = new Array(cols + 2);
  for (let k = 0; k < B.length; k++) B[k] = null;
  W.slices.forEach((s, i) => {
    const k = Math.floor(s.at / dtc) - first;
    if (k < 0 || k >= B.length) return;
    const b = B[k] || (B[k] = { n: 0, loud: 0, rms: 0, col: [0, 0, 0], beat: null, drop: false, talk: 0, last: i });
    b.n++; b.loud = Math.max(b.loud, s.rms); b.rms += s.rms;
    const sh = [s.low ** 3, s.mid ** 3, s.high ** 3], sum = Math.max(sh[0] + sh[1] + sh[2], 1e-9);
    for (let c = 0; c < 3; c++) b.col[c] += (sh[0] * LOWS[c] + sh[1] * MIDS[c] + sh[2] * HIGHS[c]) / sum;
    if (s.beat >= 0) b.beat = b.beat == null ? s.beat : Math.min(b.beat, s.beat);
    b.drop = b.drop || s.drop;
    if (s.heard === 1) b.talk++;
    b.last = i;
  });
  const colX = (k) => xOf((first + k) * dtc + dtc / 2);
  // talking: a band behind the wave
  const bands = [];
  B.forEach((b, k) => {
    if (!b || b.talk * 2 <= b.n) return;
    const x = colX(k);
    const lastB = bands[bands.length - 1];
    if (lastB && x - lastB[1] < IW / SPAN) lastB[1] = x + pitch / 2; else bands.push([x - pitch / 2, x + pitch / 2]);
  });
  for (const [x0, x1] of bands) {
    g.fillStyle = 'rgba(150,120,255,0.12)';
    roundRect(g, Math.max(x0, L), waveT, Math.min(x1, R) - Math.max(x0, L), waveH, 4); g.fill();
    if (x1 - x0 > 60) { g.fillStyle = SOFT; g.font = `10.5px ${font}`; g.textAlign = 'left'; g.textBaseline = 'bottom'; g.fillText('talking', Math.max(x0, L) + 5, waveT + waveH - 3); }
  }
  // the waveform, mirrored round the middle: the average loudness bright, the loudest moment soft round it
  const half = waveH / 2 - 2;
  let loudNow = 0.02;
  for (const b of B) if (b) loudNow = Math.max(loudNow, b.loud);
  loudNow *= 1.05;
  wave.loudest = Math.max(loudNow, wave.loudest * Math.exp(-Math.min(dt, 0.1) / 3));
  const loudest = wave.loudest;
  const ribbon = (getH, alpha) => {
    for (let k = 0; k < B.length - 1; k++) {
      const a = B[k];
      if (!a) continue;
      const b = B[k + 1];
      const c = a.col.map((v) => v / a.n), top = Math.max(c[0], c[1], c[2], 1);
      const rgb = c.map((v) => Math.round(v / top * 255));
      const xa = colX(k), ha = getH(a);
      const [xb, hb] = b ? [colX(k + 1), getH(b)] : [xa + pitch / 2, ha];
      const xs = b ? xa : xa - pitch / 2;
      g.fillStyle = css(rgb, alpha);
      g.beginPath(); g.moveTo(xs, mid - ha); g.lineTo(xb, mid - hb); g.lineTo(xb, mid + hb); g.lineTo(xs, mid + ha); g.closePath(); g.fill();
    }
  };
  const hp = (b) => Math.max(clamp(b.loud / loudest, 0, 1) * half, 0.5);
  ribbon(hp, 0.4);
  ribbon((b) => clamp(b.rms / b.n / loudest * half, 0.5, hp(b)), 1);
  // the light rows: each light's colour at the time, left to right in the room top to bottom
  for (let row = 0; row < nL; row++) {
    const y0 = lightsT + row * rowH, y1 = y0 + rowH - (rowH >= 4 ? 1 : 0);
    let runStart = null, runCol = null, runEnd = 0, held = 0;
    const flushRun = () => { if (runCol) { g.fillStyle = runCol; g.fillRect(runStart, y0, runEnd - runStart, y1 - y0); } };
    for (let k = 0; k < B.length; k++) {
      const b = B[k];
      if (!b) {
        // a column without a slice in it: the light kept its colour (up to a few columns), else a gap
        if (runCol && held < 3) { held++; runEnd = Math.round(colX(k) + pitch / 2); continue; }
        flushRun(); runCol = null; continue;
      }
      held = 0;
      const s = W.slices[b.last];
      const c = s ? [s.lights[row * 3], s.lights[row * 3 + 1], s.lights[row * 3 + 2]] : [0, 0, 0];
      const lit = Math.max(c[0], c[1], c[2]);
      const colour = lit < 8 || c[0] === undefined ? css(LIGHT_OFF) : css(mix(LIGHT_OFF, c.map((v) => Math.round(v * 255 / lit)), Math.sqrt(lit / 255)));
      const xa = Math.round(colX(k) - pitch / 2), xb = Math.round(colX(k) + pitch / 2);
      if (colour === runCol && Math.abs(xa - runEnd) < 1.5) runEnd = xb;
      else { flushRun(); runStart = xa; runEnd = xb; runCol = colour; }
    }
    flushRun();
  }
  // the beats under it, the first of each bar taller
  g.lineWidth = 1.5;
  B.forEach((b, k) => {
    if (!b || b.beat == null) return;
    const [hh, a] = b.beat === 0 ? [ticksH - 1, 0.85] : [3, 0.45];
    const x = colX(k);
    g.strokeStyle = `rgba(255,255,255,${a})`;
    g.beginPath(); g.moveTo(x, ticksT + 1); g.lineTo(x, ticksT + 1 + hh); g.stroke();
  });
  // the drops, the songs and the looks: a line where each came in, and a label (the newest win when they crowd)
  const placed = [];
  const label = (x, text, colour, fnt, dots, sticky) => {
    g.font = fnt;
    const tw = g.measureText(text).width;
    const dotsW = Math.min(dots.length, 3) * 9;
    const wd = tw + dotsW + 4;
    let x0 = (sticky ? Math.max(x, L) : x) + 4;
    x0 = Math.min(x0, R - wd - 2);
    if (placed.some(([a, b]) => x0 < b + 6 && x0 + wd > a - 6) || x0 < L) return;
    placed.push([x0, x0 + wd]);
    const cy = marksT + marksH / 2;
    dots.slice(0, 3).forEach((d, i) => { g.fillStyle = css(d); g.beginPath(); g.arc(x0 + 4 + i * 9, cy, 3.5, 0, Math.PI * 2); g.fill(); });
    g.fillStyle = colour; g.textAlign = 'left'; g.textBaseline = 'middle';
    g.fillText(text, x0 + dotsW + 2, cy);
  };
  for (let k = B.length - 1; k >= 0; k--) {
    const b = B[k];
    if (!b || !b.drop) continue;
    const x = colX(k);
    g.strokeStyle = '#fff'; g.lineWidth = 2;
    g.beginPath(); g.moveTo(x, marksT + marksH - 2); g.lineTo(x, ticksT + ticksH); g.stroke();
    label(x, 'Drop!', '#fff', `700 11.5px ${font}`, [], false);
  }
  for (const m of [...W.marks].reverse()) {
    if (m.kind !== 'song') continue;
    const x = xOf(m.at);
    if (x >= L) { g.strokeStyle = css(ACCENT); g.lineWidth = 1.5; g.beginPath(); g.moveTo(x, marksT + 2); g.lineTo(x, ticksT + ticksH); g.stroke(); }
    label(x, '▶ ' + m.name, '#6fd6f5', `700 11px ${font}`, [], true);
  }
  for (const m of [...W.marks].reverse()) {
    if (m.kind !== 'look') continue;
    const x = xOf(m.at);
    if (x >= L) { g.strokeStyle = 'rgba(255,255,255,0.2)'; g.lineWidth = 1; g.beginPath(); g.moveTo(x, marksT + marksH - 3); g.lineTo(x, ticksT); g.stroke(); }
    label(x, m.name, SOFT, `10.5px ${font}`, m.palette, true);
  }
  // now: a line at the right that flashes on the beat
  const kk = flash();
  g.strokeStyle = css(mix(ACCENT, [255, 255, 255], kk)); g.lineWidth = 1.5 + 1.5 * kk;
  g.beginPath(); g.moveTo(R, waveT); g.lineTo(R, ticksT + ticksH); g.stroke();
  // older is fainter
  const fade = g.createLinearGradient(0, 0, 10 + 48, 0);
  fade.addColorStop(0, css(STAGE_BG)); fade.addColorStop(1, css(STAGE_BG, 0));
  g.fillStyle = fade;
  g.fillRect(0, marksT + marksH, 58, Math.max(lightsT + lightsH, ticksT + ticksH) - (marksT + marksH));
  g.fillStyle = SOFT; g.font = `10.5px ${font}`; g.textAlign = 'left'; g.textBaseline = 'middle';
  g.fillText('Sound', L, mid);
  if (nL > 0) g.fillText('Lights', L, lightsT + lightsH / 2);
  g.font = `10px ${font}`;
  const taken = [];
  for (const [secs, txt, align] of [[SPAN, '1 min ago', 'left'], [0, 'now', 'right'], [30, '30 s', 'center'], [45, '45 s', 'center'], [15, '15 s', 'center']]) {
    const tw = g.measureText(txt).width, x = xOf(now - secs);
    const x0 = align === 'left' ? x : align === 'right' ? x - tw : x - tw / 2;
    if (taken.some(([a, b]) => x0 < b + 8 && x0 + tw > a - 8)) continue;
    taken.push([x0, x0 + tw]);
    g.textAlign = 'left';
    g.fillText(txt, x0, timesY);
  }
  g.restore();
}

function roundRect(g, x, y, w, h, r) {
  g.beginPath();
  if (g.roundRect) g.roundRect(x, y, w, h, r); else g.rect(x, y, w, h);
}

// ------------------------------------------------------------------ touch controls (down the right side)
const forced = new URLSearchParams(location.search).get('controls');
let railOn = forced != null ? forced !== '0' : (store.get('bigscreen.controls') ?? (matchMedia('(pointer: coarse)').matches ? '1' : '0')) === '1';
const tiles = new Map();   // key -> {el, lbl, det}
let flyKey = null, flyTimer = 0;
const SPEEDS = [['Slow', 80], ['Medium', 120], ['Fast', 160]];

/// Send a touch to MothDMX (bigscreen::Act).
function ctl(m) {
  if (S.ws && S.ws.readyState === 1) S.ws.send(JSON.stringify(m));
}

function setRail(on, keep = true) {
  railOn = on;
  if (keep) store.set('bigscreen.controls', on ? '1' : '0');
  $('rail').hidden = !on;
  document.body.classList.toggle('rail', on);
  $('btn-touch').textContent = on ? 'Hide touch controls' : 'Touch controls';
  if (!on) closeFly();
  layout();
}

/// The tiles share the height (the Let go button under them); details go when they get small.
function sizeRail(H, pad) {
  const n = Math.max(S.controls ? S.controls.buttons.length : 8, 1);
  const gap = 8 * U, release = 62 * U;
  const tile = clamp((H - 1.8 * pad - release - gap * n) / n, 46 * U, 92 * U);
  const root = document.documentElement.style;
  root.setProperty('--tile-h', tile + 'px');
  $('rail').classList.toggle('small', tile < 72 * U);
  $('rail').classList.toggle('tiny', tile < 56 * U);
}

/// A tile: its picture, label and what it is doing. Taps, holds or opens its choices (`press`).
function buildTile(b) {
  const el = document.createElement('button');
  el.type = 'button';
  el.className = 'ctl';
  el.dataset.key = b.key;
  const img = new Image();
  img.alt = '';
  img.draggable = false;
  img.src = `/art/${encodeURIComponent(b.picture)}.png`;
  const lbl = div('lbl'), det = div('det');
  el.append(img, lbl, det);
  if (b.press === 'menu') el.append(div('mark', '‹'));
  if (b.press === 'tap') el.addEventListener('click', () => ctl({ ctl: b.key }));
  else if (b.press === 'menu') el.addEventListener('click', () => openFly(b.key));
  else holdable(el, b.key, b.press === 'tap_or_hold');
  tiles.set(b.key, { el, lbl, det });
  return el;
}

/// On while a finger is on it (fog; the strobe's flash). The strobe also switches on / off with a quick tap.
function holdable(el, key, tap) {
  const msg = (on) => ({ ctl: key === 'strobe' ? 'hold' : key, on });
  let down = 0, id = null;
  el.addEventListener('pointerdown', (e) => {
    if (down) return;
    down = nowS(); id = e.pointerId;
    try { el.setPointerCapture(e.pointerId); } catch { /* fine */ }
    el.classList.add('down');
    ctl(msg(true));
    e.preventDefault();
  });
  const up = (e, cancelled) => {
    if (!down || e.pointerId !== id) return;
    const quick = nowS() - down < 0.3;
    down = 0;
    el.classList.remove('down');
    ctl(msg(false));
    if (tap && quick && !cancelled) ctl({ ctl: key });
  };
  el.addEventListener('pointerup', (e) => up(e, false));
  el.addEventListener('pointercancel', (e) => up(e, true));
  el.addEventListener('lostpointercapture', (e) => up(e, true));
  // the keyboard (Enter / Space): a tap
  el.addEventListener('click', (e) => { if (e.detail === 0 && tap) ctl({ ctl: key }); });
  el.addEventListener('contextmenu', (e) => e.preventDefault());
}

function drawControls() {
  const c = S.controls;
  if (!c) return;
  const keys = c.buttons.map((b) => b.key + b.picture + b.press);
  if (last.get('rail-keys') !== keys.join()) {
    last.set('rail-keys', keys.join());
    tiles.clear();
    $('rail-buttons').replaceChildren(...c.buttons.map(buildTile));
    if (flyKey && !tiles.has(flyKey)) closeFly();
    layout();
  }
  for (const b of c.buttons) {
    const t = tiles.get(b.key);
    t.el.classList.toggle('on', b.on);
    t.el.classList.toggle('open', flyKey === b.key);
    t.el.style.setProperty('--c', b.tint.join(','));
    if (t.lbl.textContent !== b.label) t.lbl.textContent = b.label;
    if (t.det.textContent !== b.detail) t.det.textContent = b.detail;
    t.el.setAttribute('aria-pressed', String(b.on));
    t.el.setAttribute('aria-label', `${b.label}: ${b.detail}`);
  }
  const rel = $('rail-release');
  rel.classList.toggle('on', c.on.length > 0);
  setText('rail-on', c.on.length === 0 ? 'Nothing on' : c.on.length === 1 ? c.on[0] : `${c.on.length} things on`);
  rel.title = c.on.length ? 'Let go of: ' + c.on.join(', ') : 'Nothing is overridden';
  if (flyKey) drawFly();
}

const FLY = {
  colour: ['Colour on every light', 'colours'],
  lights: ['Lights take turns', 'light_fx'],
  dance: ['Moving heads dance', 'dances'],
};

function openFly(key) {
  if (flyKey === key) { closeFly(); return; }
  flyKey = key;
  last.delete('fly-body');
  $('fly').hidden = false;
  drawControls();
  stillFly();
}

function closeFly() {
  flyKey = null;
  clearTimeout(flyTimer);
  $('fly').hidden = true;
  for (const t of tiles.values()) t.el.classList.remove('open');
}

/// The choices close by themselves when left alone for a while.
function stillFly() {
  clearTimeout(flyTimer);
  flyTimer = setTimeout(closeFly, 15000);
}

function button(cls, on, kids, act) {
  const e = document.createElement('button');
  e.type = 'button';
  e.className = cls + (on ? ' on' : '');
  e.append(...kids);
  e.addEventListener('click', () => { ctl(act); stillFly(); });
  return e;
}
const textEl = (tag, t) => Object.assign(document.createElement(tag), { textContent: t });

/// A menu's choices: colours / patterns / dances, a way back to none, and the patterns' speed.
function drawFly() {
  const c = S.controls, key = flyKey;
  const [title] = FLY[key] || [''];
  setText('fly-title', title);
  setText('fly-note', `On ${c.lights.charAt(0).toLowerCase()}${c.lights.slice(1)}, whatever plays`);
  setKids('fly-body', [key, c.colours, c.colour_fx, c.light_fx, c.dances, c.speed, c.music, c.with_music], () => {
    const kids = [];
    const sec = (t) => kids.push(div('caps fly-sec', t));
    const choices = (list, ctlName) => {
      const g = div('choices');
      for (const x of list) g.append(button('choice', x.on, [textEl('b', x.name), textEl('span', x.tip)], { ctl: ctlName, fx: x.id }));
      kids.push(g);
    };
    if (key === 'colour') {
      sec('One colour');
      const g = div('sws');
      for (const x of c.colours) {
        const b = button('sw', x.on, [document.createTextNode(x.name)], { ctl: 'colour', rgb: x.rgb });
        b.style.background = css(x.rgb);
        b.style.setProperty('--c', x.rgb.join(','));
        const light = x.rgb[0] * 0.3 + x.rgb[1] * 0.59 + x.rgb[2] * 0.11 > 150;
        b.style.color = light ? '#0b1220' : '#fff';
        b.setAttribute('aria-label', x.name);
        g.append(b);
      }
      kids.push(g);
      sec('Moving colours');
      choices(c.colour_fx, 'colours');
      const own = !c.colours.some((x) => x.on) && !c.colour_fx.some((x) => x.on);
      const row = div('chips fly-gap');
      row.append(button('chip', own, [document.createTextNode('Their own colours')], { ctl: 'colour', rgb: null }));
      kids.push(row);
    } else if (key === 'lights' || key === 'dance') {
      const list = key === 'lights' ? c.light_fx : c.dances;
      choices(list, key);
      const row = div('chips fly-gap');
      row.append(button('chip', !list.some((x) => x.on), [document.createTextNode(key === 'lights' ? 'No pattern' : 'Heads as the show has them')], { ctl: key, fx: null }));
      kids.push(row);
    }
    sec('Speed · ' + c.speed);
    const sp = div('chips');
    if (c.music) sp.append(button('chip', c.with_music, [document.createTextNode('With the music')], { ctl: 'music' }));
    sp.append(button('chip', false, [document.createTextNode('Tap')], { ctl: 'tap' }));
    for (const [name, bpm] of SPEEDS) sp.append(button('chip', false, [document.createTextNode(name)], { ctl: 'speed', bpm }));
    kids.push(sp);
    return kids;
  });
  placeFly();
}

/// Beside its tile (along the bottom: above the bar), on the screen.
function placeFly() {
  const f = $('fly');
  if (f.hidden) return;
  if (document.body.classList.contains('narrow')) { f.style.top = ''; f.style.right = ''; return; }
  const H = window.innerHeight, pad = 22 * U;
  const r = $('rail').getBoundingClientRect();
  const t = tiles.get(flyKey), tr = t ? t.el.getBoundingClientRect() : r;
  f.style.right = (window.innerWidth - r.left + 12 * U) + 'px';
  const fh = f.offsetHeight;
  f.style.top = clamp(tr.top + tr.height / 2 - fh / 2, 0.8 * pad, Math.max(0.8 * pad, H - fh - pad)) + 'px';
}

$('rail-release').addEventListener('click', () => { ctl({ ctl: 'release' }); closeFly(); });
$('fly-close').addEventListener('click', closeFly);
$('fly').addEventListener('pointerdown', stillFly);
// a touch anywhere else closes the choices
window.addEventListener('pointerdown', (e) => {
  if (flyKey && !$('fly').contains(e.target) && !(tiles.get(flyKey) && tiles.get(flyKey).el.contains(e.target))) closeFly();
}, true);
$('btn-touch').addEventListener('click', () => setRail(!railOn));
window.addEventListener('resize', placeFly);

// ------------------------------------------------------------------ every frame
let lastT = nowS(), skip = false;
function loop() {
  requestAnimationFrame(loop);
  const t = nowS();
  // Low: 30 frames a second
  if (tier <= 1) { skip = !skip; if (skip) return; }
  const dt = Math.min(t - lastT, 0.25);
  lastT = t;
  if (S.playing) S.beats += S.rate * dt;
  const lights = lightsNow(dt);
  try {
    if (view) view.render(lights, camNow(), dt, t);
  } catch (e) {
    console.error(e);
    // the graphics gave up (a lost context): carry on in 2D
    startView(0);
  }
  animate(t, dt);
  drawWave(dt);
  watchSpeed(t);
}

// ------------------------------------------------------------------ talking to MothDMX
S.connected = false;
async function connect() {
  let r;
  try {
    r = await fetch('/api/bigscreen', { headers: { 'x-pin': S.pin }, cache: 'no-store' });
  } catch {
    offline('Can\'t reach MothDMX: trying again…');
    setTimeout(connect, 2000);
    return;
  }
  if (r.status === 401 || r.status === 429) {
    $('pin').hidden = false;
    $('pin-err').textContent = r.status === 429 ? 'Too many wrong PINs: wait a minute and try again.' : (S.pin ? 'That PIN isn\'t right.' : '');
    setTimeout(() => $('pin-input').focus(), 50);
    return;
  }
  const proto = location.protocol === 'https:' ? 'wss' : 'ws';
  const ws = new WebSocket(`${proto}://${location.host}/api/bigscreen/ws${S.pin ? '?pin=' + encodeURIComponent(S.pin) : ''}`);
  S.ws = ws;
  ws.onopen = () => { S.connected = true; notice(''); $('rail').classList.remove('offline'); };
  ws.onmessage = (ev) => {
    let m;
    try { m = JSON.parse(ev.data); } catch { return; }
    if (m.board) S.boardAt = nowS();
    onMessage(m);
  };
  ws.onclose = () => {
    S.connected = false;
    S.ws = null;
    $('rail').classList.add('offline');
    offline('Lost the connection to MothDMX: trying again…');
    setTimeout(connect, 1500);
  };
}

function offline(msg) {
  notice(msg);
  $('off').hidden = true;
}

function notice(msg) {
  const n = $('notice');
  n.hidden = !msg;
  n.textContent = msg || '';
}

$('pin-form').addEventListener('submit', (e) => {
  e.preventDefault();
  S.pin = $('pin-input').value.trim();
  store.set('pin', S.pin);
  $('pin').hidden = true;
  connect();
});

$('start').addEventListener('click', () => {
  if (S.ws && S.ws.readyState === 1) { $('start').disabled = true; S.ws.send(JSON.stringify({ start: true })); setTimeout(() => { $('start').disabled = false; }, 4000); }
});

// the arrow keys change the view
window.addEventListener('keydown', (e) => {
  if (!$('pin').hidden) return;
  if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && S.ws && S.ws.readyState === 1) {
    S.ws.send(JSON.stringify({ shot: e.key === 'ArrowRight' ? 1 : -1 }));
    e.preventDefault();
  } else if (e.key === 'f' || e.key === 'F') toggleFull();
  else if (e.key === 'c' || e.key === 'C') setRail(!railOn);
  else if (e.key === 'Escape' && flyKey) closeFly();
});

// the controls and the pointer show when the mouse moves, for three seconds (not for a touch on the touch controls:
// the bar would cover the song every time)
let moved = 0;
function poke(e) {
  moved = nowS();
  document.body.classList.remove('hide-pointer');
  if (!(e && e.target && e.target.closest && e.target.closest('#rail, #fly'))) $('controls').classList.add('show');
}
for (const ev of ['mousemove', 'pointerdown', 'touchstart']) window.addEventListener(ev, poke, { passive: true });
setInterval(() => {
  if (nowS() - moved > 3 && $('pin').hidden) {
    $('controls').classList.remove('show');
    document.body.classList.add('hide-pointer');
  }
}, 500);

function toggleFull() {
  const d = document;
  if (d.fullscreenElement || d.webkitFullscreenElement) (d.exitFullscreen || d.webkitExitFullscreen).call(d);
  else { const el = d.documentElement; const f = el.requestFullscreen || el.webkitRequestFullscreen; if (f) f.call(el).catch?.(() => {}); }
}
$('btn-full').addEventListener('click', toggleFull);
document.addEventListener('fullscreenchange', () => { $('btn-full').textContent = document.fullscreenElement ? 'Leave full screen' : 'Full screen'; });

$('btn-quality').addEventListener('click', () => {
  quality = QUALITIES[(QUALITIES.indexOf(quality) + 1) % QUALITIES.length];
  store.set('bigscreen.quality', quality);
  startView(wantedTier());
});

// keep the screen awake while it shows (where the browser allows it)
async function stayAwake() {
  try { if (navigator.wakeLock && document.visibilityState === 'visible') await navigator.wakeLock.request('screen'); } catch { /* not allowed: fine */ }
}
document.addEventListener('visibilitychange', stayAwake);

startView(wantedTier());
setRail(railOn, false);
$('rail').classList.add('offline');
connect();
stayAwake();
requestAnimationFrame(loop);
poke();
