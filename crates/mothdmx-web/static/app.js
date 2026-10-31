// MothDMX Remote — web UI for the MothDMX DMX controller.
// Views are rebuilt only when their structure changes; live values are patched
// in place through data-* bindings so sliders never jump while you drag them.
'use strict';

const S = {
  state: null, view: localStorage.getItem('view') || 'live', pin: localStorage.getItem('pin') || '',
  ws: null, connected: false, lastKey: '', dragging: new Set(),
  cueFilter: 'used', clPage: 0, clStore: false, padPage: 0, subPage: 0, outUni: 1, apiDoc: null,
};
const $ = (q, el = document) => el.querySelector(q);
// the other scripts (scenes.js, look.js, setup.js) add their views to VIEWS, their tap commands to UI and what they
// work out from each state to DERIVE
const UI = {};
const DERIVE = [];
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const get = (o, path) => path.split('.').reduce((a, k) => (a == null ? undefined : a[k]), o);
const theme = localStorage.getItem('theme');
if (theme) document.documentElement.dataset.theme = theme;

// ------------------------------------------------------------------ icons
const I = {
  live: '<path d="M4 20V10M10 20V4M16 20v-7M22 20V8" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" fill="none"/>',
  super: '<path d="M13.5 2L4 14h7l-1.5 8L20 10h-7z" fill="currentColor"/>',
  cue: '<path d="M7 4l13 8-13 8z" fill="currentColor"/>',
  pads: '<g fill="currentColor"><rect x="3" y="3" width="7.5" height="7.5" rx="2"/><rect x="13.5" y="3" width="7.5" height="7.5" rx="2"/><rect x="3" y="13.5" width="7.5" height="7.5" rx="2"/><rect x="13.5" y="13.5" width="7.5" height="7.5" rx="2" opacity=".45"/></g>',
  fix: '<path d="M8 3h8l2 7H6z" fill="currentColor"/><path d="M9 10l-4 11h14l-4-11" fill="currentColor" opacity=".35"/>',
  subs: '<g stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M5 3v18M12 3v18M19 3v18"/></g><g fill="currentColor"><rect x="2.5" y="12" width="5" height="3" rx="1"/><rect x="9.5" y="6" width="5" height="3" rx="1"/><rect x="16.5" y="15" width="5" height="3" rx="1"/></g>',
  autodj: '<path d="M4 15v-3a8 8 0 0 1 16 0v3" stroke="currentColor" stroke-width="2.2" fill="none" stroke-linecap="round"/><rect x="2.5" y="13" width="5" height="8" rx="2" fill="currentColor"/><rect x="16.5" y="13" width="5" height="8" rx="2" fill="currentColor"/>',
  out: '<g fill="currentColor"><rect x="3" y="4" width="4" height="4"/><rect x="10" y="4" width="4" height="4" opacity=".5"/><rect x="17" y="4" width="4" height="4"/><rect x="3" y="11" width="4" height="4" opacity=".5"/><rect x="10" y="11" width="4" height="4"/><rect x="17" y="11" width="4" height="4" opacity=".3"/><rect x="3" y="18" width="4" height="3"/><rect x="10" y="18" width="4" height="3" opacity=".3"/><rect x="17" y="18" width="4" height="3" opacity=".6"/></g>',
  api: '<path d="M8 6l-6 6 6 6M16 6l6 6-6 6" stroke="currentColor" stroke-width="2.2" fill="none" stroke-linecap="round" stroke-linejoin="round"/>',
  more: '<g fill="currentColor"><circle cx="5" cy="12" r="2.2"/><circle cx="12" cy="12" r="2.2"/><circle cx="19" cy="12" r="2.2"/></g>',
  stop: '<rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor"/>',
  scenes: '<g fill="currentColor"><rect x="2" y="5" width="9" height="7" rx="2"/><rect x="13" y="5" width="9" height="7" rx="2" opacity=".5"/><rect x="2" y="14" width="9" height="7" rx="2" opacity=".5"/><rect x="13" y="14" width="9" height="7" rx="2"/></g>',
  shows: '<g fill="currentColor"><rect x="2" y="4" width="20" height="3" rx="1.5" opacity=".35"/><rect x="2" y="10.5" width="20" height="3" rx="1.5" opacity=".35"/><rect x="2" y="17" width="20" height="3" rx="1.5" opacity=".35"/><rect x="4" y="3" width="8" height="5" rx="1.5"/><rect x="10" y="9.5" width="9" height="5" rx="1.5"/><rect x="6" y="16" width="6" height="5" rx="1.5"/></g>',
  room: '<path d="M3 20V9l9-6 9 6v11z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/><circle cx="9" cy="13" r="2" fill="currentColor"/><circle cx="15" cy="13" r="2" fill="currentColor"/><path d="M9 15l-2 5M15 15l2 5" stroke="currentColor" stroke-width="1.6" opacity=".6"/>',
  setup: '<path d="M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zm8.4 5.2l1.6 1.2-2 3.5-1.9-.8a8 8 0 0 1-1.9 1.1l-.3 2h-4l-.3-2a8 8 0 0 1-1.9-1.1l-1.9.8-2-3.5 1.6-1.2a8 8 0 0 1 0-2.4L2 10.3l2-3.5 1.9.8a8 8 0 0 1 1.9-1.1l.3-2h4l.3 2a8 8 0 0 1 1.9 1.1l1.9-.8 2 3.5-1.6 1.2a8 8 0 0 1 0 2.4z" fill="currentColor"/>',
};
const svg = (k) => `<svg viewBox="0 0 24 24" aria-hidden="true">${I[k]}</svg>`;
const NAV_ALL = [
  ['live', 'Live'], ['fix', 'Lights'], ['scenes', 'Scenes'], ['autodj', 'Auto DJ'], ['super', 'Super'], ['pads', 'Buttons'],
  ['shows', 'Shows'], ['cue', 'Cue'], ['subs', 'Submasters'], ['room', 'Room'], ['setup', 'Setup'], ['out', 'Output'], ['api', 'API'],
];

function buildNav() {
  const nav = $('#nav');
  const NAV = NAV_ALL.filter(([k]) => VIEWS[k]);
  nav.innerHTML = NAV.map(([k, l], i) => `<button data-view="${k}" class="${i >= 4 ? 'desk' : ''}">${svg(k)}<span>${l}</span></button>`).join('')
    + `<button class="more" data-ui="more">${svg('more')}<span>More</span></button>`;
  $('#more-grid').innerHTML = NAV.slice(4).map(([k, l]) => `<button data-view="${k}">${svg(k)}<span>${l}</span></button>`).join('');
}

// ------------------------------------------------------------------ server I/O
function toast(msg) {
  const t = $('#toast'); t.textContent = msg; t.classList.add('show');
  clearTimeout(toast.t); toast.t = setTimeout(() => t.classList.remove('show'), 2600);
}

async function post(path, body = {}) {
  if (S.ws && S.ws.readyState === 1) { S.ws.send(JSON.stringify({ post: path, body })); return; }
  try {
    const r = await fetch('/api/' + path, { method: 'POST', headers: { 'content-type': 'application/json', 'x-pin': S.pin }, body: JSON.stringify(body) });
    if (r.status === 401) return askPin();
    const j = await r.json(); if (j.error) toast(j.error); else if (j.message) toast(j.message);
    if (j.all_on) toast('Nothing was playing, so every light was turned on too (All on)');
  } catch { toast('Not connected'); }
}

// POST and wait for the answer: {ok, ...} or null when it failed (the error is shown)
async function call(path, body = {}) {
  try {
    const r = await fetch('/api/' + path, { method: 'POST', headers: { 'content-type': 'application/json', 'x-pin': S.pin }, body: JSON.stringify(body) });
    if (r.status === 401) { askPin(); return null; }
    const j = await r.json();
    if (j.error) { toast(j.error); return null; }
    if (j.message) toast(j.message);
    return j;
  } catch { toast('Not connected'); return null; }
}
async function fetchJson(path) {
  try {
    const r = await fetch('/api/' + path, { headers: { 'x-pin': S.pin } });
    if (r.status === 401) { askPin(); return null; }
    const j = await r.json();
    if (j.error) { toast(j.error); return null; }
    return j;
  } catch { toast('Not connected'); return null; }
}

// ------------------------------------------------------------------ dialogs
// dialog({title, text, input: {value, placeholder}, buttons: [{label, value, kind}]}) → the button's value (and what
// was typed: {value, text}); null when closed. menu(title, items) is the same with a button per item.
function dialog(o) {
  return new Promise((resolve) => {
    const d = $('#dialog');
    const buttons = o.buttons || [{ label: 'Cancel', value: null }, { label: 'OK', value: true, kind: 'primary' }];
    d.innerHTML = `<form class="modal-card" method="dialog">
      ${o.title ? `<h2 class="dlg-title">${esc(o.title)}</h2>` : ''}${o.text ? `<p>${esc(o.text)}</p>` : ''}
      ${o.html || ''}
      ${o.input ? `<input type="${o.input.type || 'text'}" id="dlg-input" maxlength="${o.input.max || 80}" value="${esc(o.input.value || '')}" placeholder="${esc(o.input.placeholder || '')}" aria-label="${esc(o.title || '')}">` : ''}
      <div class="dlg-btns ${o.list ? 'list' : ''}">${buttons.map((b, i) => `<button type="button" class="btn ${b.kind || ''}" data-i="${i}">${esc(b.label)}</button>`).join('')}</div></form>`;
    d.hidden = false;
    const inp = $('#dlg-input', d);
    if (inp) setTimeout(() => { inp.focus(); inp.select(); }, 30);
    const done = (v) => { d.hidden = true; d.innerHTML = ''; resolve(v); };
    d.onclick = (ev) => {
      if (ev.target === d) return done(null);
      const b = ev.target.closest('[data-i]'); if (!b) return;
      const v = buttons[+b.dataset.i].value;
      if (v === null) return done(null);
      const extra = o.read ? o.read(d) : {};
      done(inp || o.read ? { value: v, text: inp ? inp.value.trim() : '', ...extra } : v);
    };
    d.onsubmit = (ev) => { ev.preventDefault(); const b = buttons.findIndex((x) => x.kind === 'primary'); if (b >= 0) d.querySelector(`[data-i="${b}"]`).click(); };
  });
}
const menu = (title, items) => dialog({ title, list: true, buttons: [...items.map(([label, value, kind]) => ({ label, value, kind })), { label: 'Cancel', value: null }] });
const askName = async (title, value, placeholder) => { const r = await dialog({ title, input: { value, placeholder } }); return r && r.text ? r.text : null; };
const confirmIt = (title, text, yes = 'Delete') => dialog({ title, text, buttons: [{ label: 'Cancel', value: null }, { label: yes, value: true, kind: 'danger on' }] });

const pend = new Map();
function postThrottled(key, path, body) {
  const p = pend.get(key);
  if (p) { p.path = path; p.body = body; p.dirty = true; return; }
  post(path, body);
  const o = { dirty: false };
  pend.set(key, o);
  const flush = () => { if (o.dirty) { o.dirty = false; post(o.path, o.body); setTimeout(flush, 60); } else pend.delete(key); };
  setTimeout(flush, 60);
}

function askPin() { $('#pin').hidden = false; setTimeout(() => $('#pin-input').focus(), 50); }
$('#pin-form').addEventListener('submit', (e) => {
  e.preventDefault(); S.pin = $('#pin-input').value.trim(); localStorage.setItem('pin', S.pin);
  $('#pin').hidden = true; connect();
});

async function connect() {
  try {
    const r = await fetch('/api/state', { headers: { 'x-pin': S.pin } });
    if (r.status === 401) return askPin();
    setState(await r.json());
  } catch { /* offline: websocket will retry */ }
  if (S.ws) { S.ws.onclose = null; S.ws.close(); }
  const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/ws${S.pin ? '?pin=' + encodeURIComponent(S.pin) : ''}`);
  S.ws = ws;
  ws.onopen = () => { S.connected = true; conn(); if (S.view === 'out') ws.send(JSON.stringify({ subscribe: 'dmx', universe: S.outUni })); };
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data);
    if (m.reply) {
      if (m.result && m.result.error) toast(m.result.error);
      else if (m.result && m.result.message) toast(m.result.message);
      if (m.result && m.result.all_on) toast('Nothing was playing, so every light was turned on too (All on)');
      return;
    }
    setState(m);
  };
  ws.onclose = () => { S.connected = false; conn(); setTimeout(connect, 1500); };
}
function conn() { const c = $('#conn'); c.textContent = S.connected ? 'Live' : 'Offline'; c.classList.toggle('on', S.connected); }

// the pictures on the Super page's gobo / prism / beam tiles: still line drawings (nothing animates, so old tablets keep up)
const FX_PIC = (body) => `<svg viewBox="0 0 48 32" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;
const FX_PICS = {
  Change: FX_PIC('<circle cx="12" cy="16" r="7"/><path d="M9 13l6 6M15 13l-6 6"/><path d="M22 16h8m-3-3l3 3-3 3"/><circle cx="38" cy="16" r="7"/><path d="M38 9v14M31 16h14"/>'),
  Mixed: FX_PIC('<circle cx="9" cy="16" r="6"/><path d="M6 13l6 6"/><circle cx="24" cy="16" r="6"/><path d="M24 10v12"/><circle cx="39" cy="16" r="6"/><circle cx="39" cy="16" r="2" fill="currentColor"/>'),
  Shake: FX_PIC('<circle cx="24" cy="16" r="8"/><path d="M21 13l6 6M27 13l-6 6"/><path d="M8 10q-3 6 0 12M40 10q3 6 0 12"/>'),
  Spin: FX_PIC('<circle cx="24" cy="16" r="7"/><path d="M24 9v14M17 16h14"/><path d="M36 8a14 14 0 0 1 0 16m0 0l-1-5m1 5l5-2"/>'),
  In: FX_PIC('<path d="M4 16h14"/><path d="M18 16l26-12M18 16h26M18 16l26 12"/><path d="M15 9l6 7-6 7z" fill="currentColor"/>'),
  Turning: FX_PIC('<path d="M4 16h12"/><path d="M16 16l22-10M16 16h22M16 16l22 10"/><path d="M42 6a12 12 0 0 1 0 20m0 0l-4-1m4 1l1-4"/>'),
  InAndOut: FX_PIC('<path d="M4 16h14"/><path d="M18 16l26-12M18 16l26 12" stroke-dasharray="3 4"/><path d="M18 16h26"/><path d="M15 9l6 7-6 7z" fill="currentColor"/>'),
  Tight: FX_PIC('<circle cx="6" cy="16" r="3" fill="currentColor"/><path d="M8 15l36-3M8 17l36 3"/>'),
  Wide: FX_PIC('<circle cx="6" cy="16" r="3" fill="currentColor"/><path d="M8 14l36-11M8 18l36 11"/>'),
  Breathe: FX_PIC('<circle cx="6" cy="16" r="3" fill="currentColor"/><path d="M8 15l36-3M8 17l36 3"/><path d="M8 14l36-11M8 18l36 11" stroke-dasharray="3 4"/>'),
};
// a gobo whose picture can't be had (no picture, headless): its number shows instead
document.addEventListener('error', (e) => { const img = e.target; if (img.tagName === 'IMG' && img.parentElement?.classList.contains('gobo-pic')) img.remove(); }, true);

// derived values for bindings
function setState(s) {
  s.fx = {}; for (const f of s.fixtures) s.fx[f.id] = f;
  s.btn = {}; for (const b of s.buttons) s.btn[b.i] = b;
  for (const sl of s.cue.slots) sl.stepText = sl.running ? `${sl.step}/${sl.steps}` : (sl.steps ? `${sl.steps} step${sl.steps > 1 ? 's' : ''}` : '');
  for (const sm of s.submasters) sm.levelPct = Math.round(sm.level * 100 / 255);
  s.sub_grand_pct = Math.round(s.sub_grand * 100 / 255);
  if (s.selection) {
    const ch = s.selection.channels;
    const find = (r) => ch.find((c) => c.role === r);
    s.selection.pan = find('Pan')?.value ?? 128;
    s.selection.tilt = find('Tilt')?.value ?? 128;
    s.selection.intensityIndex = find('Intensity')?.index;
  }
  const u = s.super, st = u.settings;
  u.allOn = st.level === 255;
  u.fading = st.fade < 1 || st.fade_to < 1;
  u.fadeLabel = st.fade_to < 1 ? 'Fade back in' : 'Fade out';
  u.ownColours = st.colour == null && st.colour_fx == null;
  u.ownGobos = st.gobo == null && st.gobo_fx == null && st.gobo_move == null;
  u.status = u.on ? 'Super overrides are on' : 'Your lights are following the show';
  u.levelVal = st.level ?? 0;
  u.levelText = st.level == null ? 'as the show' : Math.round(st.level * 100 / 255) + '%';
  u.hzText = (Math.round(st.strobe_hz * 10) / 10) + ' a second';
  u.bpmText = Math.round(st.bpm) + ' BPM';
  const a = s.autodj, ast = a.settings, h = a.hearing;
  a.listenKind = typeof ast.listen === 'string' ? ast.listen : 'Microphone';
  a.button = a.on ? 'Stop Auto DJ' : 'Start Auto DJ';
  a.heardText = a.listening ? `Hears ${h.heard_name.toLowerCase()}${h.heard === 'Music' && h.bpm ? ' · ' + h.bpm + ' BPM' : ''}${h.heard === 'Music' && h.section !== 'Groove' ? ' · ' + h.section : ''}` : (a.on ? 'Not listening' : 'Off');
  a.music = a.musics.find((x) => x.id === ast.music) || a.musics[0];
  a.exactOn = ast.music_bpm != null;
  a.status = !a.on ? 'Press Start: it listens to the music and plays a light show on all your lights.' : (ast.music !== 'Auto' && a.mode === 'Music' ? a.music.name + ' · ' : '') + a.describe;
  a.lookText = a.on && a.mode === 'Music' ? `${a.look}${a.look_colours ? ' · ' + a.look_colours : ''}${a.look_ai ? ' · designed by AI' : ''}${a.look_remembered != null ? ' · ♥ your moment in this song' : ''}${a.part ? ' · ' + a.part : ''}` : '';
  a.listenText = a.error ? a.error : a.listening ? 'Listening to ' + a.listening : (a.on ? 'Not listening: tap to the beat, or choose what to listen to below.' : '');
  a.songText = a.song ? (a.song.app && a.song.app !== 'Typed in' ? a.song.app + ': ' : '') + a.song.label : 'Nothing playing on this computer';
  a.wildText = a.settings.wild < 80 ? 'Calm' : a.settings.wild < 170 ? 'Lively' : 'Wild';
  a.cantVote = !a.can_vote;
  const th = a.themes;
  a.themeOn = th.on || '';
  a.themeSaid = th.busy ? 'Making your theme…' : th.said ? th.said.text : '';
  const kp = a.kept_play, kn = kp && a.kept.find((k) => k.scene === kp.scene);
  a.keptNow = kp ? kp.scene : -1;
  a.keptDone = Object.fromEntries(a.kept.map((k) => [k.scene, kp && kp.scene === k.scene ? kp.done : 0]));
  a.cantKeep = !a.playing;
  a.keptNote = !a.playing ? 'Start the Auto DJ, then tap one to play it' : kn ? `Playing "${kn.name}" until the end of the phrase` : 'Tap one: the Auto DJ plays it for a phrase, then carries on';
  if (kn) {
    a.lookText = `Your kept moment "${kn.name}", until the end of the phrase`;
    a.status = `${a.bpm} BPM · Kept: ${kn.name}`;
  }
  const ai = a.ai, k = (n) => n >= 10000 ? Math.round(n / 1000) + 'k' : n >= 1000 ? (n / 1000).toFixed(1) + 'k' : String(n);
  a.aiTotals = ai.calls ? `${ai.calls} call${ai.calls > 1 ? 's' : ''} · ${k(ai.tokens_in)} tokens in · ${k(ai.tokens_out)} out${ai.cost > 0 ? ' · $' + ai.cost.toFixed(3) : ''}` : 'no AI calls yet';
  a.aiNow = ai.now || (!a.on ? 'Waiting for the Auto DJ to start' : a.plan ? 'Ready: the song\'s show is planned' : a.song ? 'Waiting to be sure of the song, then it plans its show' : ast.recognise ? 'Listening: it recognises the song when nothing says its name' : 'Waiting for a song\'s name');
  a.aiWhy = ai.why ? 'Why this look: ' + ai.why : '';
  a.aiNext = ai.next ? 'Coming up: ' + ai.next : '';
  a.aiShape = ai.shape ? 'Song shape: ' + ai.shape + (ai.shape_parts ? ' · ' + ai.shape_parts : '') : ai.learning ? 'Song shape: learning it while it plays (next time it knows when the drops come)' : '';
  const t = a.taste;
  a.tasteText = t.votes ? [t.loves.length ? 'Loves ' + t.loves.join(', ') : '', t.nots.length ? 'not keen on ' + t.nots.join(', ') : ''].filter(Boolean).join(' · ') || `${t.votes} vote${t.votes > 1 ? 's' : ''} so far` : 'Tap Love it or Not this one while it plays and it learns your taste.';
  for (const f of DERIVE) f(s);
  S.state = s;
  render();
}

// ------------------------------------------------------------------ rendering
function render() {
  const s = S.state; if (!s) return;
  const v = VIEWS[S.view] || VIEWS.live;
  const key = S.view + '|' + v.key(s);
  // (not while a text box in it is being typed in: it would lose what is typed and the focus; nor during a drag that
  // needs its element: S.holdRender)
  const typing = document.activeElement && document.activeElement.matches('#view input[type=text], #view input[type=number], #view textarea');
  if (key !== S.lastKey && !typing && !S.holdRender) { $('#view').innerHTML = v.html(s); S.lastKey = key; }
  patch(document, s);
  for (const b of document.querySelectorAll('[data-view]')) b.classList.toggle('on', b.dataset.view === S.view);
}

function truthy(s, expr) {
  let m;
  if ((m = expr.match(/^(.+?)&(\d+)$/))) return (get(s, m[1]) & +m[2]) !== 0;
  if ((m = expr.match(/^(.+?)=(.*)$/))) return String(get(s, m[1])) === m[2];
  return !!get(s, expr);
}

function patch(root, s) {
  for (const el of root.querySelectorAll('[data-text]')) {
    const v = get(s, el.dataset.text); const t = (v == null || v === '' ? (el.dataset.empty ?? '–') : v) + (v == null ? '' : (el.dataset.suffix || ''));
    if (el.textContent !== t) el.textContent = t;
  }
  for (const el of root.querySelectorAll('[data-on]')) el.classList.toggle('on', truthy(s, el.dataset.on));
  for (const el of root.querySelectorAll('[data-toggle]')) {
    const [, sp] = el.dataset.toggle.split('|'); const on = !!get(s, sp);
    el.classList.toggle('on', on); el.setAttribute('aria-pressed', on);
  }
  for (const el of root.querySelectorAll('[data-cls]')) {
    const [cls, p] = el.dataset.cls.split(':'); el.classList.toggle(cls, !!get(s, p));
  }
  for (const el of root.querySelectorAll('[data-val]')) {
    if (S.dragging.has(el) || document.activeElement === el && el.tagName !== 'INPUT') continue;
    const v = get(s, el.dataset.val); if (v == null) continue;
    if (el.type === 'range') { if (+el.value !== +v) el.value = v; setFill(el); }
    else if (el.tagName === 'SELECT') { const sv = v === null ? '' : String(v); if (el.value !== sv) el.value = sv; }
    else if (document.activeElement !== el && el.value !== String(v)) el.value = v;
  }
  for (const el of root.querySelectorAll('[data-w]')) el.style.width = ((get(s, el.dataset.w) || 0) * 100) + '%';
  for (const el of root.querySelectorAll('[data-wpct]')) el.style.width = (get(s, el.dataset.wpct) || 0) + '%';
  for (const el of root.querySelectorAll('[data-c]')) el.style.setProperty('--c', get(s, el.dataset.c) || '#000');
  for (const el of root.querySelectorAll('[data-v255]')) el.style.setProperty('--v', ((get(s, el.dataset.v255) || 0) / 255).toFixed(3));
  for (const el of root.querySelectorAll('[data-x255]')) {
    el.style.left = ((get(s, el.dataset.x255) ?? 128) / 255 * 100) + '%';
    el.style.top = ((get(s, el.dataset.y255) ?? 128) / 255 * 100) + '%';
  }
}
function setFill(el) { const min = +el.min || 0, max = +el.max || 255; el.style.setProperty('--p', ((el.value - min) / (max - min) * 100) + '%'); }

// ------------------------------------------------------------------ small builders
const range = (o) => `<input type="range" min="${o.min ?? 0}" max="${o.max ?? 255}" step="${o.step ?? 1}" class="${o.cls || ''}"
  data-val="${o.val}" ${o.post ? `data-post="${o.post}"` : ''} data-field="${o.field || 'value'}" ${o.extra ? `data-extra='${JSON.stringify(o.extra)}'` : ''}
  ${o.scale ? `data-scale="${o.scale}"` : ''} ${o.local ? `data-local="${o.local}"` : ''} aria-label="${esc(o.label || '')}">`;
// sliders that only change something on this page (data-local="name")
const LOCAL = {};
const slider = (label, o, text, suffix = '') => `<div class="slider"><div class="lbl"><span>${esc(label)}</span><b data-text="${text}" data-suffix="${suffix}"></b></div>${range({ ...o, label })}</div>`;
const sw = (label, post, statePath, field) => `<div class="toggle-row"><span>${esc(label)}</span><button class="switch" data-toggle="${post}|${statePath}|${field}" aria-label="${esc(label)}"></button></div>`;
const tabs = (n, cur, ui, label) => `<div class="tabs">${Array.from({ length: n }, (_, i) => `<button class="chip ${i === cur ? 'on' : ''}" data-ui="${ui}:${i}">${label(i)}</button>`).join('')}</div>`;

const FLAGS = [[2, 'Loop'], [4, 'Reverse'], [8, 'Random'], [32, '♪ Sound'], [64, 'Tap'], [128, 'No fades'], [1, 'Release others'], [16, 'Restore']];
const PRESETS = ['#ff0000', '#ff6a00', '#ffb300', '#ffff00', '#00ff40', '#00ffd0', '#00a0ff', '#0030ff', '#8000ff', '#ff00c8', '#ff8fb0', '#ffffff'];

// ------------------------------------------------------------------ views
const VIEWS = {
  live: {
    key: (s) => JSON.stringify([s.groups.map((g) => g.name), s.cue.slots.filter((x) => x.running).map((x) => x.i), s.fog_info.fog, s.fog_info.fan]),
    html: (s) => {
      const running = s.cue.slots.filter((x) => x.running);
      return `<div class="view-head"><h1>Live</h1><span class="muted small">Output: <span data-text="output.name"></span></span></div>
      <div class="grid">
        <section class="card"><div class="card-head"><h2>Master</h2><b class="num" data-text="master_pct" data-suffix="%"></b></div>
          ${range({ val: 'master', post: 'master', cls: 'big', label: 'Master intensity' })}
          <div class="btns"><button class="btn" data-act="master/fade" data-body='{"to":255,"seconds":3}'>Fade in</button>
          <button class="btn" data-act="master/fade" data-body='{"to":0,"seconds":3}'>Fade out</button>
          <button class="btn" data-act="master" data-body='{"value":0}'>0 %</button><button class="btn" data-act="master" data-body='{"value":255}'>Full</button></div>
        </section>
        <section class="card"><div class="card-head"><h2>Speed</h2><b class="num" data-text="speed_pct" data-suffix="%"></b></div>
          ${range({ val: 'master_speed', post: 'speed', cls: 'big warm', label: 'Master speed' })}
          <div class="btns"><button class="btn" data-act="tap">Tap</button><button class="btn" data-act="speed" data-body='{"value":128}'>100 %</button>
          <button class="btn primary" data-act="go">GO</button></div>
        </section>
        <section class="card"><h2>Actions</h2>
          <div class="btns">
            <button class="btn" data-act="release">Release all</button>
            <button class="btn" data-act="stop-all">Stop all</button>
            <button class="btn" data-toggle="favorite|favorite|on">Favorite</button>
            <button class="btn" data-hold="fog|on" data-on="fog">Fog (hold)</button>
            <button class="btn" data-act="locate">Locate</button>
            <button class="btn" data-act="release/selected">Release selected</button>
          </div>
        </section>
        ${s.fog_info.fog ? `<section class="card"><h2>Fog machine</h2>
          <button class="btn big" data-hold="fog|on" data-on="fog">Hold for fog</button>
          ${slider('Fog amount', { val: 'fog_info.level', post: 'fog/level', extra: { role: 'Fog' } }, 'fog_info.level')}
          ${s.fog_info.fan ? slider('Fan', { val: 'fog_info.fan_level', post: 'fog/level', extra: { role: 'Fan' } }, 'fog_info.fan_level') : ''}</section>` : ''}
        <section class="card"><h2>Groups</h2>
          ${s.groups.length ? `<div class="chips">${s.groups.map((g) => `<span class="row" style="gap:4px"><button class="chip" data-act="groups/${g.i}/select">${esc(g.name)}</button><button class="chip" data-toggle="groups/${g.i}/blackout|groups.${g.i}.blackout|on" title="Group blackout">BO</button></span>`).join('')}</div>` : '<div class="empty">No groups yet. Create them in the desktop app (Edit → Groups).</div>'}
        </section>
        <section class="card"><div class="card-head"><h2>Now playing</h2><button class="chip" data-view="cue">Open cue</button></div>
          ${running.length ? `<div class="running">${running.map((x) => `<div class="run-row"><div><b>${esc(x.name || 'Slot ' + (x.i + 1))}</b> <span class="badge" data-text="cue.slots.${x.i}.stepText"></span></div>
            <button class="btn" data-act="cue/${x.i}/stop" aria-label="Stop">${svg('stop')}</button><div class="progress"><i data-w="cue.slots.${x.i}.progress"></i></div></div>`).join('')}</div>`
          : '<div class="empty">Nothing is running. Start sequences in Cue, or press a cuelist button.</div>'}
        </section>
        <section class="card"><h2>Output</h2><div class="small"><b data-text="output.name"></b><br><span class="muted">Frames sent </span><span data-text="output.frames"></span>
          <div style="color:var(--danger)" data-text="output.error" data-empty=""></div></div></section>
      </div>`;
    },
  },

  super: {
    key: (s) => {
      const u = s.super;
      return JSON.stringify([u.parts, u.movers > 0, u.colour_lights > 0, u.lights, u.kinds, u.colours.map((c) => c.can), (u.colour_fx.find((f) => f.id === u.settings.colour_fx) || {}).two,
        u.gobos, u.gobo_lights, u.shake_lights > 0, u.spin_lights > 0, u.prism_lights, u.turning_prisms > 0, u.beam_lights, u.fog_machine]);
    },
    html: (s) => {
      const u = s.super, st = u.settings;
      const chips = (list, ui, cur) => `<div class="chips">${list.map((f) => `<button class="chip" data-ui="${ui}:${f.id}" data-on="${cur}=${f.id}" title="${esc(f.tip)}">${esc(f.name)}</button>`).join('')}</div>`;
      // big picture tiles (easy to hit on a touchscreen); the pictures are still drawings, nothing moves (light on old tablets)
      const tiles = (list, ui, cur) => `<div class="fx-tiles">${list.map((f) => `<button class="fx-tile" data-ui="${ui}:${f.id}" data-on="${cur}=${f.id}" title="${esc(f.tip)}">${FX_PICS[f.id] || ''}<span>${esc(f.name)}</span></button>`).join('')}</div>`;
      const pinQ = S.pin ? '?pin=' + encodeURIComponent(S.pin) : '';
      const heads = (n) => `${n} head${n === 1 ? '' : 's'}`;
      const lightsN = (n) => `${n} light${n === 1 ? '' : 's'}`;
      const two = (u.colour_fx.find((f) => f.id === st.colour_fx) || {}).two;
      // only the colours the lights taking part can make
      const cols = u.colours.filter((c) => c.can > 0);
      const pick = (k, label) => `<div class="slider"><div class="lbl"><span>${label}</span></div><div class="swatches small">${cols.map((c) =>
        `<button class="swatch" style="background:${c.hex}" data-act="super" data-body='{"${k}":[${c.rgb}]}' data-on="super.settings.${k}=${c.rgb}" aria-label="${esc(label + ': ' + c.name)}" title="${esc(c.name)}"></button>`).join('')}</div></div>`;
      return `<div class="super-page"><div class="view-head"><h1>Super Overrides</h1>
        <button class="btn danger release" data-act="super/release" data-cls="on:super.on">Release all</button></div>
      <section class="card super-which"><div class="card-head"><h2>Which lights</h2><span class="small muted">${u.lights === u.total ? `All ${u.total} take part` : `${u.lights} of ${u.total} take part`}</span></div>
        <div class="chips">${u.kinds.map((k, i) => `<button class="chip kind ${k.inside ? 'on' : 'out'}" data-ui="sup-kind:${i}">${k.inside ? '✓ ' : ''}${esc(k.name)} · ${k.ids.length}${k.inside ? '' : ' · left out'}</button>`).join('')}</div>
        <span class="small muted">Tap to leave a kind of light out (it keeps following the show) or bring it back.</span>
      </section>
      <section class="card super-status" data-cls="live:super.on">
        <b data-text="super.status"></b>
        <span class="small muted">Every light at once (${u.lights}), whatever plays. Release goes back to the show.</span>
        <div class="chips">${u.parts.length ? u.parts.map((p) => `<button class="chip on" data-act="super/stop" data-body='{"part":"${p.part}"}' aria-label="Turn off ${esc(p.text)}">${esc(p.text)} ×</button>`).join('') : '<span class="muted small">Nothing is overridden: tap anything below.</span>'}</div>
      </section>
      <div class="super-big">
        <button class="btn big danger" data-toggle="blackout|blackout|on">Blackout</button>
        <button class="btn big" data-ui="sup-allon" data-on="super.allOn">All on</button>
        <button class="btn big" data-toggle="super|super.settings.strobe|strobe">Strobe</button>
        <button class="btn big" data-hold="super/hold|on" data-on="super.settings.strobe_held">Hold to strobe</button>
        <button class="btn big" data-act="super/fade" data-on="super.fading"><span data-text="super.fadeLabel"></span></button>
        ${u.fog_machine ? '<button class="btn big" data-hold="fog|on" data-on="fog">Hold for fog</button>' : ''}
      </div>
      <div class="grid">
        ${u.colour_lights ? `<section class="card"><h2>Colour</h2>
          <div class="swatches">${cols.map((c) => `<button class="swatch" style="background:${c.hex}" data-ui="sup-col:${c.rgb}" data-on="super.settings.colour=${c.rgb}" aria-label="${esc(c.name)}" title="${esc(c.name)}"></button>`).join('')}</div>
          <div class="chips"><button class="chip" data-act="super/colour" data-body='{"rgb":null}' data-on="super.ownColours">Their own colours</button></div>
          <div class="lbl small muted">Colours that move</div>
          ${chips(u.colour_fx, 'sup-cfx', 'super.settings.colour_fx')}
          ${two ? pick('colour_a', 'First colour') + pick('colour_b', 'Second colour') : ''}
        </section>` : ''}
        ${u.gobo_lights ? `<section class="card"><div class="card-head"><h2>Gobos</h2><span class="small muted">${heads(u.gobo_lights)}</span></div>
          <p class="small muted" style="margin:0">The same gobo in every head. Heads with fewer gobos show one of theirs.</p>
          <div class="gobo-grid">
            <button class="gobo-tile" data-ui="sup-gobo:0" data-on="super.ownGobos" title="Every head shows the gobo the show gives it"><span class="gobo-pic open"></span><span>Their own</span></button>
            ${u.gobos.map((g) => `<button class="gobo-tile" data-ui="sup-gobo:${g.n}" data-on="super.settings.gobo=${g.n}" title="${esc(g.name)}${g.lights < u.gobo_lights ? ` (${g.lights} of ${u.gobo_lights} heads have it)` : ''}" aria-label="Gobo ${g.n}: ${esc(g.name)}"><span class="gobo-pic"><b>${g.n}</b><img src="${g.pic}${pinQ}" alt="" loading="lazy" decoding="async" draggable="false"></span><span>${g.n}</span></button>`).join('')}
          </div>
          <div class="lbl small muted">Gobos that change with the music</div>
          ${tiles(u.gobo_fx, 'sup-gfx', 'super.settings.gobo_fx')}
          ${u.shake_lights || u.spin_lights ? `<div class="lbl small muted">Moving in the beam</div>
          ${tiles(u.gobo_moves.filter((m) => (m.id === 'Shake' ? u.shake_lights : u.spin_lights) > 0), 'sup-gmove', 'super.settings.gobo_move')}` : ''}
        </section>` : ''}
        ${u.prism_lights || u.beam_lights ? `<section class="card"><h2>Prism and beam</h2>
          ${u.prism_lights ? `<div class="lbl small muted">Prism · ${lightsN(u.prism_lights)}</div>
          ${tiles(u.prisms.filter((p) => p.id !== 'Turning' || u.turning_prisms > 0), 'sup-prism', 'super.settings.prism')}` : ''}
          ${u.beam_lights ? `<div class="lbl small muted">Beam size · ${lightsN(u.beam_lights)}</div>
          ${tiles(u.beams, 'sup-beam', 'super.settings.beam')}` : ''}
        </section>` : ''}
        <section class="card"><h2>Light patterns</h2>
          <p class="small muted" style="margin:0">The lights take turns, left to right in the room.</p>
          ${chips(u.light_fx, 'sup-lfx', 'super.settings.light_fx')}
        </section>
        ${u.movers ? `<section class="card"><h2>Moving heads</h2>
          ${chips(u.dances, 'sup-dance', 'super.settings.dance')}
          ${slider('How far they move', { val: 'super.settings.dance_size', post: 'super', field: 'dance_size', min: 8 }, 'super.settings.dance_size')}
        </section>` : ''}
        <section class="card"><div class="card-head"><h2>Speed</h2><b class="num" data-text="super.bpmText"></b></div>
          ${range({ val: 'super.settings.bpm', post: 'super/bpm', min: 20, max: 300, cls: 'big warm', label: 'Speed of the patterns' })}
          <div class="btns"><button class="btn big primary" data-act="super/tap">Tap to the beat</button>
          ${[['Slow', 80], ['Medium', 120], ['Fast', 160]].map(([n, v]) => `<button class="btn" data-act="super/bpm" data-body='{"value":${v}}'>${n}</button>`).join('')}</div>
        </section>
        <section class="card"><h2>Brightness</h2>
          ${slider('All lights at', { val: 'super.levelVal', post: 'super', field: 'level', cls: 'big' }, 'super.levelText')}
          <div class="chips"><button class="chip" data-act="super" data-body='{"level":null}' data-on="super.settings.level=null">As the show</button>
            ${[['25%', 64], ['50%', 128], ['Full', 255]].map(([n, v]) => `<button class="chip" data-act="super" data-body='{"level":${v}}' data-on="super.settings.level=${v}">${n}</button>`).join('')}</div>
          <div class="lbl small muted">Fade out / in takes</div>
          <div class="chips">${[1, 3, 5, 10].map((v) => `<button class="chip" data-act="super" data-body='{"fade_secs":${v}}' data-on="super.settings.fade_secs=${v}">${v} s</button>`).join('')}</div>
        </section>
        <section class="card"><div class="card-head"><h2>Strobe</h2><b class="num" data-text="super.hzText"></b></div>
          ${range({ val: 'super.settings.strobe_hz', post: 'super', field: 'strobe_hz', min: 1, max: 12, step: 0.5, cls: 'big', label: 'Strobe speed' })}
          <div class="seg"><button data-act="super" data-body='{"strobe_own":false}' data-on="super.settings.strobe_own=false">All in step</button>
            <button data-act="super" data-body='{"strobe_own":true}' data-on="super.settings.strobe_own=true">Each its own</button></div>
        </section>
      </div></div>`;
    },
  },

  cue: {
    key: (s) => JSON.stringify([s.sequences, s.cue.name, s.cue.slots.map((x) => x.sequence), s.cuelists.map((c) => [c.i, c.name]), S.cueFilter, S.clPage, S.clStore]),
    html: (s) => {
      const opts = (sel) => `<option value="">— empty —</option>` + s.sequences.map((n, i) => `<option value="${i}" ${sel === i ? 'selected' : ''}>${esc(n)}</option>`).join('');
      const slots = s.cue.slots.filter((x) => S.cueFilter === 'all' || x.sequence !== null);
      const cl = {}; for (const c of s.cuelists) cl[c.i] = c.name;
      return `<div class="view-head"><h1>Cue · ${esc(s.cue.name)}</h1>
        <div class="row">
          <select data-ui-select="loadcue" aria-label="Load a stored cue"><option value="">Load stored cue…</option>${s.cuelists.map((c) => `<option value="${c.i}">${esc(c.name)}</option>`).join('')}</select>
          <div class="seg"><button class="${S.cueFilter === 'used' ? 'on' : ''}" data-ui="cuefilter:used">Assigned</button><button class="${S.cueFilter === 'all' ? 'on' : ''}" data-ui="cuefilter:all">All 20</button></div>
          <button class="btn" data-act="stop-all">Stop all</button></div></div>
      <div class="two"><div class="slots">
        ${slots.length ? slots.map((x) => `<div class="slot" data-on="cue.slots.${x.i}.running">
          <button class="play" data-act="cue/${x.i}/toggle" aria-label="Start or stop slot ${x.i + 1}">${svg('cue')}</button>
          <div class="slot-main">
            <div class="slot-top"><span class="badge">#${x.i + 1}</span>
              <select data-post="cue/${x.i}/sequence" data-field="sequence" data-num aria-label="Sequence in slot ${x.i + 1}">${opts(x.sequence)}</select>
              <button class="chip" data-act="cue/${x.i}/goto" data-body='{"move":-1}' aria-label="Step back">◀</button><span class="badge" data-text="cue.slots.${x.i}.stepText" data-empty=""></span><button class="chip" data-act="cue/${x.i}/goto" data-body='{"move":1}' aria-label="Next step">▶</button></div>
            <div class="progress"><i data-w="cue.slots.${x.i}.progress"></i></div>
            <div class="slot-bottom">${slider('Speed', { val: `cue.slots.${x.i}.speed`, post: `cue/${x.i}/speed` }, `cue.slots.${x.i}.speed_pct`, '%')}
              <div class="opts">${FLAGS.map(([b, l]) => `<button class="chip" data-ui="flag:${x.i}:${b}" data-on="cue.slots.${x.i}.options&${b}">${l}</button>`).join('')}</div></div>
          </div></div>`).join('')
        : `<div class="empty">No sequences in this cue yet. Choose <b>All 20</b> and pick a sequence for a slot.</div>`}
      </div>
      <aside class="side card"><div class="card-head"><h2>Cuelist buttons</h2>
          <button class="chip ${S.clStore ? 'on' : ''}" data-ui="clstore">${S.clStore ? 'Tap a button to store' : 'Store current cue'}</button></div>
        ${tabs(6, S.clPage, 'clpage', (i) => 'Page ' + (i + 1))}
        <div class="cl-grid">${Array.from({ length: 16 }, (_, k) => { const i = S.clPage * 16 + k; return `<button class="btn ${cl[i] ? '' : 'ghost'}" data-ui="cl:${i}" data-on="active_cuelist=${i}">${cl[i] ? esc(cl[i]) : '<span class="muted">Empty</span>'}</button>`; }).join('')}</div>
        <p class="small muted" style="margin:0">A cuelist button starts a whole stored cue; press it again to stop.</p>
      </aside></div>`;
    },
  },

  pads: {
    key: (s) => JSON.stringify([s.buttons.map((b) => [b.i, b.label, b.flash, b.solo]), S.padPage, s.button_count]),
    html: (s) => {
      const pages = Math.max(1, Math.min(6, Math.ceil(s.button_count / 30)));
      const pads = Array.from({ length: 30 }, (_, k) => {
        const i = S.padPage * 30 + k; const b = s.btn[i];
        if (!b) return `<div class="pad empty-pad" title="Assign in the desktop app (right-click an override button)">${i + 1}</div>`;
        // flash pads are held (no scrolling from them); latch pads toggle on a tap, so a swipe over them scrolls the page
        const press = b.flash ? `class="pad hold" data-down="buttons/${i}/down" data-up="buttons/${i}/up"` : `class="pad" data-act="buttons/${i}/press"`;
        return `<button ${press} data-on="btn.${i}.active">${esc(b.label || 'Button ' + (i + 1))}<span class="tag">${b.flash ? 'FLASH' : 'LATCH'}${b.solo ? ' · SOLO' : ''}</span></button>`;
      }).join('');
      return `<div class="view-head"><h1>Override buttons</h1><div class="row pages">${tabs(pages, S.padPage, 'padpage', (i) => 'Page ' + (i + 1))}</div></div>
        <div class="pads">${pads}</div>
        <p class="small muted">Flash buttons are active while you hold them; latch buttons toggle on each tap.</p>`;
    },
  },

  fix: {
    key: (s) => JSON.stringify([s.fixtures.map((f) => [f.id, f.label]), s.groups.map((g) => g.name),
      s.selection && [s.selection.id, s.selection.type, s.selection.channels.map((c) => c.name), s.selection.colors.map((w) => w.slots.length), s.selection.gobos.map((w) => w.slots.length), s.selection.macros.length,
        s.fixtures.some((f) => f.selected && f.pan_tilt), s.fixtures.some((f) => f.selected && (f.rgb || f.cmy))]]),
    html: (s) => {
      const tiles = s.fixtures.map((f) => `<button class="fx" data-ui="fxsel:${f.id}" data-on="fx.${f.id}.selected" aria-label="${esc(f.label)}">
        <span class="beam" data-c="fx.${f.id}.color"></span><span class="name">${esc(f.label)}</span>
        <span class="meta"><span data-text="fx.${f.id}.intensity" data-suffix="%"></span> · U${f.universe}·${String(f.address).padStart(3, '0')}</span></button>`).join('');
      const sel = s.selection;
      let side = '<div class="empty">Tap fixtures to select them. Then set intensity, colour, position and channels here.</div>';
      if (sel) {
        const anyPT = s.fixtures.some((f) => f.selected && f.pan_tilt);
        const anyCol = s.fixtures.some((f) => f.selected && (f.rgb || f.cmy));
        const ii = sel.intensityIndex;
        side = `<div class="card-head"><h2><span data-text="selection.count"></span> × ${esc(sel.type)}</h2><button class="chip" data-act="select" data-body='{"mode":"none"}'>Clear</button></div>
          ${ii != null ? slider('Intensity', { val: `selection.channels.${ii}.value`, post: 'programmer/channel', extra: { channel: ii }, cls: 'big' }, `selection.channels.${ii}.value`) : ''}
          ${anyCol || sel.colors.length ? `<div class="slider"><div class="lbl"><span>Colour</span></div>
            ${anyCol ? `<div class="swatches">${PRESETS.map((c) => `<button class="swatch" style="background:${c}" data-act="programmer/color" data-body='{"hex":"${c}"}' aria-label="Colour ${c}"></button>`).join('')}</div>
            <div class="xy hs" data-xy="color" aria-label="Hue and saturation"></div>` : ''}
            ${sel.colors.map((w, wi) => `<div class="chips">${w.slots.map((sl) => `<button class="chip" data-act="programmer/wheel" data-body='{"kind":"color","wheel":${wi},"value":${sl.value}}' data-on="selection.colors.${wi}.value=${sl.value}">${sl.rgb ? `<span class="sw" style="background:${sl.rgbs && sl.rgbs.length > 1 ? `linear-gradient(90deg,${sl.rgbs.map((c, i, a) => `${c} ${100 * i / a.length}% ${100 * (i + 1) / a.length}%`).join(',')})` : sl.rgb}"></span>` : ''}${esc(sl.label)}</button>`).join('')}</div>`).join('')}</div>` : ''}
          ${anyPT ? `<div class="slider"><div class="lbl"><span>Pan / Tilt</span><button class="chip" data-act="programmer/pantilt" data-body='{"pan":128,"tilt":128}'>Centre</button></div>
            <div class="xy" data-xy="pantilt" aria-label="Pan and tilt"><span class="dot" data-x255="selection.pan" data-y255="selection.tilt"></span></div></div>` : ''}
          ${sel.gobos.map((w, wi) => `<div class="slider"><div class="lbl"><span>Gobo wheel ${wi + 1}</span></div><div class="chips">${w.slots.map((sl) => `<button class="chip" data-act="programmer/wheel" data-body='{"kind":"gobo","wheel":${wi},"value":${sl.value}}' data-on="selection.gobos.${wi}.value=${sl.value}">${esc(sl.label)}</button>`).join('')}</div></div>`).join('')}
          ${sel.macros.length ? `<div class="slider"><div class="lbl"><span>Macros</span></div><div class="chips">${sel.macros.map((m) => `<button class="chip" data-act="programmer/macro" data-body='{"i":${m.i}}'>${esc(m.label)}</button>`).join('')}</div></div>` : ''}
          <details class="chans"><summary>All channels (${sel.channels.length})</summary><div style="display:grid;gap:4px">
            ${sel.channels.map((c) => `<div class="chan" data-cls="over:selection.channels.${c.index}.overridden">
              ${slider(`${c.index + 1} · ${c.name}`, { val: `selection.channels.${c.index}.value`, post: 'programmer/channel', extra: { channel: c.index } }, `selection.channels.${c.index}.value`)}
              <button class="rel" data-act="programmer/release" data-body='{"channel":${c.index}}' title="Release override" aria-label="Release ${esc(c.name)}">×</button></div>`).join('')}
          </div></details>
          <div class="btns"><button class="btn" data-act="locate">Locate</button><button class="btn" data-act="release/selected">Release</button></div>`;
      }
      return `<div class="view-head"><h1>Fixtures</h1><div class="row">
          <button class="chip" data-act="select" data-body='{"mode":"all"}'>All</button><button class="chip" data-act="select" data-body='{"mode":"none"}'>None</button>
          ${s.groups.map((g) => `<button class="chip" data-act="groups/${g.i}/select">${esc(g.name)}</button>`).join('')}</div></div>
        <div class="two"><div>${s.fixtures.length ? `<div class="fx-grid">${tiles}</div>` : '<div class="empty">No fixtures patched. Add them in the desktop app (Setup → Add/Remove fixtures).</div>'}</div>
        <aside class="side card">${side}</aside></div>`;
    },
  },

  subs: {
    key: (s) => JSON.stringify([S.subPage, s.submasters.slice(S.subPage * 5, S.subPage * 5 + 5).map((m) => m.items), s.sequences]),
    html: (s) => {
      const cards = s.submasters.slice(S.subPage * 5, S.subPage * 5 + 5).map((m) => `<section class="card sub" data-on="submasters.${m.i}.running">
        <div class="vfader"><b data-text="submasters.${m.i}.levelPct" data-suffix="%"></b>${range({ val: `submasters.${m.i}.level`, post: `submasters/${m.i}/level`, label: `Submaster ${m.i + 1} level` })}<span class="cap">Sub ${m.i + 1}</span></div>
        <div style="display:grid;gap:8px;min-width:0">
          <div class="sub-list">${m.items.length ? m.items.map((n, k) => `<button data-act="submasters/${m.i}/select" data-body='{"pos":${k}}' data-on="submasters.${m.i}.pos=${k}">${esc(n)}</button>`).join('') : '<span class="muted small">Empty list</span>'}</div>
          <select data-post="submasters/${m.i}/add" data-field="sequence" data-num data-reset aria-label="Add a sequence"><option value="">+ Add sequence</option>${s.sequences.map((n, i) => `<option value="${i}">${esc(n)}</option>`).join('')}</select>
        </div>
        <div class="sub-actions"><button class="btn" data-act="submasters/${m.i}/toggle" data-on="submasters.${m.i}.running">Run</button>
          <button class="btn" data-act="submasters/${m.i}/back">Back</button><button class="btn" data-act="submasters/${m.i}/go">Go</button>
          <button class="btn" data-act="submasters/${m.i}/stop">Stop</button></div></section>`).join('');
      return `<div class="view-head"><h1>Submasters</h1><div class="row">${tabs(4, S.subPage, 'subpage', (i) => `${i * 5 + 1}–${i * 5 + 5}`)}
        <button class="btn primary" data-act="submasters/run-all">Run all</button></div></div>
        <section class="card" style="margin-bottom:12px">${slider('Grand master (all submasters)', { val: 'sub_grand', post: 'submasters/grand', cls: 'warm' }, 'sub_grand_pct', '%')}</section>
        <div class="subs">${cards}</div>
        <p class="small muted">Each submaster plays its list one sequence at a time. Its fader sets intensity; the highest level wins when submasters overlap.</p>`;
    },
  },

  autodj: {
    key: (s) => { const a = s.autodj; return JSON.stringify([a.on, a.lights.map((l) => [l.id, l.role, l.label]), a.song && a.song.label, a.typed, a.plan, a.palette, a.listenKind, a.ai_ready, a.settings.colours, a.settings.my_colours, a.settings.music, a.settings.music_bpm, !!a.error, a.taste.votes > 0, a.memory, a.kept.map((k) => [k.scene, k.name, k.moving, k.lights]), a.ai.count, a.ai.calls, a.ai.can_listen, !!a.ai.shape, Math.floor((a.ai.events[0] || {}).ago / 30), a.themes.list.map((t) => t.id), a.themes.theme, a.themes.busy]); },
    html: (s) => {
      const a = s.autodj, st = a.settings;
      const pills = (list, field) => `<div class="chips">${list.map((x) => `<button class="chip" data-act="autodj" data-body='${esc(JSON.stringify({ [field]: x.id }))}' data-on="autodj.settings.${field}=${x.id}" title="${esc(x.tip || '')}">${esc(x.name)}</button>`).join('')}</div>`;
      const swatches = (list) => list.length ? `<span class="dj-pal">${list.map((c) => `<i style="background:${c}"></i>`).join('')}</span>` : '';
      const ROLES = [['Ceiling', 'Hanging head'], ['Table', 'Standing head'], ['Wall', 'Wall light'], ['Laser', 'Laser'], ['Machine', 'Effect machine'], ['Out', 'Left out']];
      const fx = (list) => `<div class="chips">${list.map((l) => `<button class="chip" data-act="autodj/look" data-body='${esc(JSON.stringify({ name: l.name }))}' data-on="autodj.look=${esc(l.name)}" title="${esc(l.tip)}">${esc(l.name)}</button>`).join('')}</div>`;
      const group = (g) => a.effects.filter((l) => l.group === g);
      // what music is playing: worked out, or set (the show keeps to its tempo), and a tempo to keep exactly
      const mt = a.music, exact = st.music_bpm;
      const keep = exact != null ? exact : Math.round(st.music === 'Auto' ? mt.usual : (a.on && a.bpm >= mt.from * 0.97 && a.bpm <= mt.to * 1.03 ? a.bpm : mt.usual));
      const bpmBtn = (txt, v, tip) => `<button class="chip" data-act="autodj" data-body='${esc(JSON.stringify({ music_bpm: v }))}' title="${esc(tip)}">${txt}</button>`;
      const musicCard = `<section class="card"><h2>What music is playing</h2>
          <div class="chips">${a.musics.map((x) => `<button class="chip" data-act="autodj" data-body='${esc(JSON.stringify({ music: x.id, music_bpm: null }))}' data-on="autodj.settings.music=${x.id}" title="${esc(x.tip)}">${esc(x.name)}</button>`).join('')}</div>
          ${st.music === 'Auto'
            ? '<div class="small muted">It works out the tempo and how big the music is by itself. If it gets it wrong (drum &amp; bass at half speed, a slow R&amp;B song played too fast), pick the kind of music: the show then always keeps to its tempo, and carries on when it can\'t make out the beat.</div>'
            : `<div class="small muted">Always plays ${esc(mt.name)}: ${mt.from}-${mt.to} BPM. It follows the beat it hears within that, keeps going at the same tempo when it loses the beat, and the singing never makes it go calm.</div>
          <div class="lbl small muted">Tempo</div><div class="chips">
            <button class="chip" data-act="autodj" data-body='{"music_bpm":null}' data-on="autodj.settings.music_bpm=null" title="${esc('Any tempo from ' + mt.from + ' to ' + mt.to + ' BPM, as it hears it')}">Follow the beat</button>
            <button class="chip" data-act="autodj" data-body='${esc(JSON.stringify({ music_bpm: keep }))}' data-on="autodj.exactOn" title="The same tempo all the time, whatever it hears">${exact != null ? 'Exactly ' + exact + ' BPM' : 'Keep one tempo'}</button>
            ${exact != null ? bpmBtn('−', Math.max(40, exact - 1), '1 BPM slower') + bpmBtn('+', Math.min(250, exact + 1), '1 BPM faster') : ''}</div>`}
        </section>`;
      const roleName = (r) => (ROLES.find((x) => x[0] === r) || [r, r])[1];
      const lights = a.lights.map((l) => `<button class="chip dj-light ${l.role === 'Out' ? 'out' : 'on'}" data-ui="dj-role:${l.id}" title="Tap to change what it does">
          <b>${esc(l.label)}</b> · ${esc(roleName(l.role))}</button>`).join('');
      const mine = st.colours === 'Mine' ? `<div class="lbl small muted">My colours (tap to add or take out)</div><div class="swatches small">${PRESETS.map((h) => {
        const rgb = [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)); const on = st.my_colours.some((c) => c.join() === rgb.join());
        return `<button class="swatch ${on ? 'on' : ''}" style="background:${h}" data-ui="dj-mine:${rgb.join(',')}" aria-label="Colour ${h}"></button>`; }).join('')}</div>` : '';
      const pal = (name, list) => list && list.length ? `<span class="small muted">${name}</span>${swatches(list)}` : '';
      const plan = a.plan ? `<div class="dj-plan"><b>${esc(a.plan.summary || a.plan.genre)}</b>
          <span class="small muted">${[a.plan.genre, a.plan.mood, a.plan.bpm ? Math.round(a.plan.bpm) + ' BPM' : '', a.plan.known ? '' : 'guessed from the name'].filter(Boolean).map(esc).join(' · ')}</span>
          <div class="row">${pal('Calm', a.plan.palettes.calm)}${pal('Groove', a.plan.palettes.groove)}${pal('Peak', a.plan.palettes.peak)}</div>
          ${a.plan.looks.length ? `<div class="small muted">Looks designed for this song (tap one to play it now)</div><div class="chips">${a.plan.looks.map((l) => `<button class="chip" data-act="autodj/look" data-body='${esc(JSON.stringify({ name: l.name }))}' data-on="autodj.look=${esc(l.name)}">${esc(l.name)}</button>`).join('')}</div>` : ''}
          ${a.plan.sections.length ? `<div class="small muted">Song parts: ${a.plan.sections.map((x) => esc(x.part)).join(' → ')}</div>` : ''}</div>` : '';
      const mem = a.memory.song.length
        ? `<div class="lbl small muted">Your moments in this song: they come back at the same time when it plays again (tap one to play it now)</div>
          <div class="chips">${a.memory.song.map((m) => `<button class="chip dj-moment" data-act="autodj/memory/play" data-body='${esc(JSON.stringify({ at: m.at }))}' title="${esc(m.after_drop ? 'Right after the drop' : 'Loved ' + m.loves + (m.loves > 1 ? ' times' : ' time'))}">♥ ${esc(m.time)}${m.part ? ' · ' + esc(m.part) : ''} · <b>${esc(m.name)}</b></button>`).join('')}</div>
          <div class="btns"><button class="btn" data-act="autodj/memory/forget">Forget this song's moments</button></div>`
        : a.song ? '<div class="small muted">Love a look while this song plays and it comes back at the same moment next time.</div>' : '';
      const ago = (s) => s < 3 ? 'just now' : s < 90 ? s + ' s ago' : Math.round(s / 60) + ' min ago';
      const steps = a.ai.events.map((ev) => {
        const cost = [ev.tokens_in + ev.tokens_out ? `${ev.tokens_in} tokens in · ${ev.tokens_out} out` : '', ev.ms ? (ev.ms / 1000).toFixed(1) + ' s' : '', ev.services.join(', ')].filter(Boolean).join(' · ');
        return `<div class="dj-step ${esc(ev.kind)}"><b>${esc(ev.text)}</b> <span class="small muted">${ago(ev.ago)}</span>
          ${ev.why ? `<div class="small muted">${esc(ev.why)}</div>` : ''}${cost ? `<div class="small dj-cost">${esc(cost)}</div>` : ''}</div>`;
      }).join('');
      // kept moments: the scenes kept from the desktop's timeline, to fire from the dance floor
      const keptTiles = a.kept.map((k) => `<button class="dj-tile" data-act="autodj/kept" data-body='${esc(JSON.stringify({ scene: k.scene }))}' data-on="autodj.keptNow=${k.scene}" title="${esc(k.moving ? 'A bar of the show, moving in time with the music' : 'The lights as they were, standing still')}">
          <span class="dj-pic">${k.lights.map((c) => `<i class="${c === '#000000' ? 'dark' : ''}" style="--c:${c}"></i>`).join('')}${k.moving ? '<em>moving</em>' : ''}</span>
          <b>${esc(k.name)}</b><span class="small muted idle">${k.moving ? 'A bar, moving' : 'A still look'}</span><span class="small playing">Playing now</span>
          <span class="dj-left"><i data-w="autodj.keptDone.${k.scene}"></i></span></button>`).join('');
      const keptCard = `<section class="card dj-kept"><div class="card-head"><h2>Kept moments</h2><span class="small muted" data-text="autodj.keptNote"></span></div>
          ${a.kept.length ? `<div class="dj-tiles" data-cls="off:autodj.cantKeep">${keptTiles}</div>` : '<div class="small muted">Your best moments of the party show up here. Tap a great moment on the timeline above (or on the computer\'s) and save it as a scene; then fire it from here.</div>'}
        </section>`;
      // party themes: picked from the list, or made by the AI from a few words
      const TH = { halloween: '🎃', christmas: '🎄', winter: '❄️', spring: '🌸', summer: '☀️', autumn: '🍂', valentine: '❤️', newyear: '🥂', easter: '🥚', birthday: '🎂', disco: '🪩', tropical: '🌴', space: '🪐', bonfire: '🔥' };
      const ths = a.themes, cur = ths.theme;
      const pic = (t) => `<img class="th-pic" src="/art/theme-${esc(TH[t.art] ? t.art : t.ai ? 'ai' : 'mine')}.png" alt="">`;
      const themeChip = (t) => `<button class="chip th-chip" data-act="autodj/theme" data-body='${esc(JSON.stringify({ id: t.id }))}' data-on="autodj.themeOn=${esc(t.id)}" title="${esc(t.note || t.name)}">${pic(t)}${esc(t.name)}${t.soon ? ` <span class="small">· ${esc(ths.soon_short)}</span>` : ''}</button>`;
      const themeCard = `<section class="card dj-theme"><div class="card-head"><h2>Party theme</h2><span class="small muted">${esc(ths.soon)}</span></div>
          <div class="small muted">Only the theme's colours, gobos and looks; the Auto DJ still follows the music.</div>
          <div class="chips"><button class="chip" data-act="autodj/theme" data-body='{"id":null}' data-on="autodj.themeOn=">No theme</button>${ths.list.map(themeChip).join('')}</div>
          ${cur ? `<div class="dj-plan"><b>${pic(cur)} ${esc(cur.name)} ${swatches(cur.colours)}</b>
            ${cur.note ? `<span class="small muted">${esc(cur.note)}</span>` : ''}${cur.asked ? `<span class="small muted">Made by the AI from "${esc(cur.asked)}"</span>` : ''}
            ${cur.looks.length ? `<div class="small muted">Its looks (tap one to play it now)</div>${fx(cur.looks.map((n) => ({ name: n, tip: '' })))}` : ''}</div>` : ''}
          ${a.ai_ready ? `<div class="lbl small muted">Describe your party and the AI makes a theme for it</div>
            <div class="row"><input id="dj-theme" type="text" maxlength="300" placeholder="a spooky graveyard with green fog" value="${esc(S.themeText || '')}" aria-label="Your party in a few words">
            <button class="btn" data-ui="dj-theme-make" ${ths.busy ? 'disabled' : ''}>Make it</button></div>
            <div class="small" data-text="autodj.themeSaid" data-empty=""></div>`
          : '<p class="small muted" style="margin:0">Set up AI in the desktop app (Setup → AI Settings) and describe any party: the AI makes a theme for it.</p>'}
        </section>`;
      const aiCard = `<section class="card dj-ai"><div class="card-head"><h2>AI at work</h2><span class="small muted" data-text="autodj.aiTotals"></span></div>
          <div class="small"><b data-text="autodj.aiNow"></b></div>
          <div class="small" data-text="autodj.aiWhy" data-empty=""></div>
          <div class="small" data-text="autodj.aiNext" data-empty=""></div>
          <div class="small" data-text="autodj.aiShape" data-empty=""></div>
          ${a.ai.shape ? '<div class="btns"><button class="btn" data-act="autodj/shape/forget">Forget this song\'s shape</button></div>' : ''}
          ${steps ? `<div class="dj-steps">${steps}</div>` : ''}
          ${sw('Recognise songs by listening (sends about 12 s of the sound to AudD or OpenAI when nothing says the song\'s name)', 'autodj', 'autodj.settings.recognise', 'recognise')}
          <div class="btns"><button class="btn" data-act="autodj/recognise" ${a.ai.can_listen ? '' : 'disabled'}>Listen for the song now</button></div>
        </section>`;
      return `<div class="view-head"><h1>Auto DJ</h1>
        <div class="dj-head-btns"><a class="btn big dj-big" href="/bigscreen" target="_blank" rel="noopener" title="A full-screen show page for a TV, a projector or a wall: the 3D stage filmed from moving angles, the music and what the Auto DJ does. Open it on any computer, live.">Show on a big screen</a>
        <button class="btn big dj-go" data-ui="dj-toggle" data-on="autodj.on"><span data-text="autodj.button"></span></button></div></div>
      <div class="dj-top"><div class="dj-col"><section class="card dj-status" data-cls="live:autodj.playing">
        <div class="card-head"><b data-text="autodj.status"></b><span class="led beat" data-on="autodj.beat" title="Beat"></span></div>
        <div class="small muted" data-text="autodj.heardText"></div>
        <div class="small" data-text="autodj.lookText" data-empty=""></div>
        <div class="dj-meters"><span class="small muted">Sound</span><div class="vu"><i data-w="autodj.hearing.level"></i></div>
          <span class="small muted">Energy</span><div class="vu warm"><i data-w="autodj.energy"></i></div></div>
        ${a.on ? `<div class="dj-now">${swatches(a.palette)}</div>` : ''}
        <div class="btns dj-votes">
          <button class="btn love" data-act="autodj/vote" data-body='{"love":true}' data-cls="off:autodj.cantVote" title="Love it: more like this from now on (it stays a bit longer)">♥ Love it</button>
          <button class="btn" data-act="autodj/vote" data-body='{"love":false}' data-cls="off:autodj.cantVote" title="Not this one: something else now, and less like it from now on">Not this one</button>
          <span class="small" data-text="autodj.vote_note" data-empty=""></span>
        </div>
        <div class="btns">
          <button class="btn" data-act="autodj/next">Change it up</button>
          <button class="btn" data-act="autodj/tap">Tap the beat</button>
          <button class="btn" data-act="autodj/tempo" data-body='{"mul":0.5}' data-on="autodj.tempo_mul=0.5">½ speed</button>
          <button class="btn" data-act="autodj/tempo" data-body='{"mul":1}' data-on="autodj.tempo_mul=1">Normal</button>
          <button class="btn" data-act="autodj/tempo" data-body='{"mul":2}' data-on="autodj.tempo_mul=2">2× speed</button>
          <button class="btn" data-toggle="autodj/pause|autodj.paused|on">Pause</button>
        </div>
      </section>
      ${keptCard}</div>
      ${aiCard}</div>
      <div class="grid">
        ${themeCard}
        <section class="card"><h2>Now playing</h2>
          <div><b data-text="autodj.songText"></b></div>
          ${plan}
          ${mem}
          <div class="small muted" data-text="autodj.ai_note" data-empty=""></div>
          ${a.ai_ready ? sw('Plan each song with AI (sends only its name)', 'autodj', 'autodj.settings.use_ai', 'use_ai') : '<p class="small muted" style="margin:0">Set up AI in the desktop app (Setup → AI Settings) and the Auto DJ asks it how to light each song.</p>'}
          <div class="lbl small muted">Music playing on a phone or a speaker? Type the song:</div>
          <div class="row"><input id="dj-song" type="text" placeholder="Song - Artist" value="${esc(a.typed || '')}" aria-label="Song">
            <button class="btn" data-ui="dj-song">Use</button>${a.typed ? '<button class="btn" data-ui="dj-song-clear">Clear</button>' : ''}</div>
        </section>
        ${musicCard}
        <section class="card"><h2>Style</h2>
          ${pills(a.styles, 'style')}
          ${slider('How wild', { val: 'autodj.settings.wild', post: 'autodj', field: 'wild', cls: 'warm' }, 'autodj.wildText')}
          <div class="lbl small muted">Strobe</div>${pills(a.strobes, 'strobe')}
          <div class="lbl small muted">Fog, haze, foam, snow and bubbles</div>${pills(a.machines, 'machines')}
          <div class="lbl small muted" title="Heads lagging behind, or never finishing a move before the next one? Pick a slower one">How fast your moving heads turn</div>${pills(a.head_speeds, 'head_speed')}
          ${sw('Get ready for the drop (dark but one beam for the last two bars)', 'autodj', 'autodj.settings.ready_for_drop', 'ready_for_drop')}
          <div class="lbl small muted" title="While the music still sounds big after a drop, the lights stay big and fast for up to this long; if it calms down sooner, so do they">After the drop: stay big for up to</div>${pills(a.after_drops, 'after_drop')}
          ${sw('Always moving (the room never sits still; only silence makes it quiet)', 'autodj', 'autodj.settings.always_moving', 'always_moving')}
          <div class="lbl small muted">What it has learned of your taste</div>
          <div class="small" data-text="autodj.tasteText"></div>
          ${a.memory.songs ? `<div class="small muted">Remembers loved moments in ${a.memory.songs} song${a.memory.songs > 1 ? 's' : ''}</div>` : ''}
          ${a.taste.votes ? '<div class="btns"><button class="btn" data-act="autodj/taste/forget">Forget what it learned</button></div>' : ''}
        </section>
        <section class="card"><div class="card-head"><h2>Effects</h2><span class="small muted">${a.effects.length} looks · ${a.moments.length} moments</span></div>
          <div class="small muted">The Auto DJ picks these by itself. Tap one to play it now${a.on ? '' : ' (start the Auto DJ first)'}.</div>
          <div class="lbl small muted">Moments</div>${fx(a.moments)}
          <details><summary class="small">All the looks</summary>
            <div class="lbl small muted">Calm and dreamy</div>${fx(group('calm'))}
            <div class="lbl small muted">The groove</div>${fx(group('groove'))}
            <div class="lbl small muted">Peaks and drops</div>${fx(group('big'))}
          </details>
        </section>
        <section class="card"><h2>When the music stops</h2>${pills(a.quiets, 'when_quiet')}
          <h2 style="margin-top:6px">When someone talks</h2>${pills(a.talks, 'when_talk')}
        </section>
        <section class="card"><h2>What it listens to</h2>
          <div class="chips">
            <button class="chip" data-act="autodj/listen" data-body='{"source":"auto"}' data-on="autodj.listenKind=Auto" title="This computer's sound while something plays on it, else the microphone">Automatic</button>
            <button class="chip" data-act="autodj/listen" data-body='{"source":"computer"}' data-on="autodj.listenKind=ThisComputer" title="Spotify, YouTube or BBC Sounds playing on the computer running MothDMX">This computer</button>
            <button class="chip" data-act="autodj/listen" data-body='{"source":"mic"}' data-on="autodj.listenKind=Microphone" title="Music from a phone, a speaker or the TV, heard through a microphone">Microphone</button>
          </div>
          <div class="small" data-text="autodj.listenText" data-empty=""></div>
        </section>
        <section class="card"><h2>Colours</h2>${cur ? `<div class="small muted">The ${esc(cur.name)} theme picks the colours now (Party theme).</div>` : pills(a.colour_modes, 'colours') + mine}</section>
        <section class="card"><div class="card-head"><h2>Your lights</h2><span class="small muted">${a.counts.ceiling} hanging · ${a.counts.table} standing · ${a.counts.wall} wall${a.counts.laser ? ' · ' + a.counts.laser + ' laser' : ''}${a.counts.machine ? ' · ' + a.counts.machine + ' machine' : ''}${a.counts.out ? ' · ' + a.counts.out + ' left out' : ''}</span></div>
          ${a.lights.length ? `<div class="chips">${lights}</div>` : '<div class="empty">No lights yet. Add them in the desktop app.</div>'}
          <div class="small muted">A head right up against a wall? Right-click it in the desktop app's 3D stage so it never shines at the wall.</div>
          ${sw('Start the Auto DJ when MothDMX opens', 'autodj', 'autodj.settings.start_with_app', 'start_with_app')}
        </section>
      </div>`;
    },
  },

  out: {
    key: (s) => JSON.stringify([s.universes, S.outUni]),
    html: (s) => `<div class="view-head"><h1>Output</h1>${tabs(s.universes, S.outUni - 1, 'outuni', (i) => 'Universe ' + (i + 1))}</div>
      <div class="dmx">${Array.from({ length: 512 }, (_, k) => `<div class="cell" data-v255="dmx.values.${k}"><small>${k + 1}</small><b data-text="dmx.values.${k}"></b></div>`).join('')}</div>`,
  },

  api: {
    key: () => JSON.stringify([!!S.apiDoc, document.documentElement.dataset.theme]),
    html: (s) => {
      const base = location.origin;
      const ep = S.apiDoc ? Object.entries({ ...S.apiDoc.get }).map(([k, v]) => `<code>GET ${esc(k)}</code><span>${esc(v)}</span>`).join('')
        + Object.entries(S.apiDoc.post).map(([k, v]) => `<code>POST ${esc(k)}</code><span>${esc(v)}</span>`).join('') : '<span class="muted">Loading…</span>';
      return `<div class="view-head"><h1>Connect &amp; API</h1>
        <div class="seg">${[['dark', 'Dark'], ['light', 'Light'], ['show', 'Show mode']].map(([k, l]) => `<button class="${(document.documentElement.dataset.theme || 'dark') === k ? 'on' : ''}" data-ui="theme:${k}">${l}</button>`).join('')}</div></div>
      <div class="grid">
        <section class="card prose"><h2>This remote</h2>
          <p>Open <b>${esc(base)}</b> on any phone, tablet or computer on the same network. ${S.pin ? 'This remote is unlocked with a PIN.' : ''}</p>
          <p class="small muted">MothDMX ${esc(s.version)} · Output: <span data-text="output.name"></span></p></section>
        <section class="card prose"><h2>Help and community</h2>
          <p>Questions, ideas or stuck with a light? Chat with other MothDMX users on
            <a href="https://discord.gg/JQ5aVcgQ" target="_blank" rel="noopener noreferrer">Discord</a>.</p>
          <p class="small muted">Code and bug reports: <a href="https://github.com/MothDMX/mothdmx" target="_blank" rel="noopener noreferrer">GitHub</a></p></section>
        <section class="card prose"><h2>FreeStyler-style control</h2>
          <p class="small">The same function codes work everywhere:</p>
          <pre>TCP 3332/3333:  FSOC002255   (toggle blackout)
HTTP:           POST /api/command {"code":2}
Windows:        SendMessage(FindWindow(0,"FS"), WM_USER, 2, 1)</pre></section>
        <section class="card" style="grid-column:1/-1"><h2>Examples</h2>
<pre>curl ${esc(base)}/api/state${S.pin ? ' -H "X-PIN: …"' : ''}
curl -X POST ${esc(base)}/api/cue/0/toggle
curl -X POST ${esc(base)}/api/master -d '{"value":128}'
curl -X POST ${esc(base)}/api/programmer/color -d '{"hex":"#ff8800"}'
curl -X POST ${esc(base)}/api/command -d '{"fsoc":"FSOC505255"}'
curl ${esc(base)}/api/fsbc/1          # cue captions, like FSBC001000</pre></section>
        <section class="card" style="grid-column:1/-1"><h2>Endpoints</h2><div class="ep">${ep}</div>
          <p class="small muted">WebSocket <code>/api/ws</code> pushes the full state about 10× a second. Send <code>{"post":"cue/0/toggle"}</code> to act, or <code>{"subscribe":"dmx","universe":1}</code> for output values.</p></section>
      </div>`;
    },
  },
};

// ------------------------------------------------------------------ interaction
function loadApiDoc() {
  if (S.apiDoc) return;
  fetch('/api', { headers: { 'x-pin': S.pin } }).then((r) => r.json()).then((j) => { if (j.post) { S.apiDoc = j; S.lastKey = ''; render(); } });
}

function setView(v) {
  if (S.view === 'out' && v !== 'out' && S.ws?.readyState === 1) S.ws.send(JSON.stringify({ unsubscribe: 'dmx' }));
  S.view = v; localStorage.setItem('view', v); $('#more').hidden = true;
  if (location.hash.slice(1) !== v) history.replaceState(null, '', '#' + v);
  if (v === 'out' && S.ws?.readyState === 1) S.ws.send(JSON.stringify({ subscribe: 'dmx', universe: S.outUni }));
  if (v === 'api') loadApiDoc();
  S.lastKey = ''; render(); window.scrollTo(0, 0);
}

document.addEventListener('click', (e) => {
  const t = e.target.closest('[data-view],[data-act],[data-toggle],[data-ui]');
  if (!t) { if (e.target.id === 'more') $('#more').hidden = true; return; }
  const s = S.state;
  if (t.dataset.view) return setView(t.dataset.view);
  if (t.dataset.act) return post(t.dataset.act, t.dataset.body ? JSON.parse(t.dataset.body) : {});
  if (t.dataset.toggle) {
    const [p, sp, f] = t.dataset.toggle.split('|');
    return post(p, { [f]: !get(s, sp) });
  }
  const [cmd, a, b] = t.dataset.ui.split(':');
  switch (cmd) {
    case 'more': $('#more').hidden = false; break;
    case 'cuefilter': S.cueFilter = a; render(); break;
    case 'clpage': S.clPage = +a; render(); break;
    case 'clstore': S.clStore = !S.clStore; render(); break;
    case 'cl': if (S.clStore) { post(`cuelists/${a}/store`); S.clStore = false; toast('Cue stored'); } else post(`cuelists/${a}/toggle`); break;
    case 'padpage': S.padPage = +a; render(); break;
    case 'subpage': S.subPage = +a; render(); break;
    case 'outuni': S.outUni = +a + 1; S.ws?.readyState === 1 && S.ws.send(JSON.stringify({ subscribe: 'dmx', universe: S.outUni })); render(); break;
    case 'flag': post(`cue/${a}/options`, { flags: s.cue.slots[+a].options ^ +b }); break;
    case 'fxsel': post('select', { ids: [+a], mode: 'toggle' }); break;
    case 'sup-allon': post('super', { level: s.super.allOn ? null : 255 }); break;
    case 'sup-col': {
      const on = String(s.super.settings.colour) === a;
      post('super/colour', { rgb: on ? null : a.split(',').map(Number) });
      break;
    }
    case 'sup-kind': {
      const k = s.super.kinds[+a]; const skip = new Set(s.super.settings.skip);
      for (const id of k.ids) { if (k.inside) skip.add(id); else skip.delete(id); }
      post('super', { skip: [...skip] }); break;
    }
    case 'sup-cfx': post('super/colours', { fx: s.super.settings.colour_fx === a ? null : a }); break;
    case 'sup-lfx': post('super', { light_fx: s.super.settings.light_fx === a ? null : a }); break;
    case 'sup-dance': post('super', { dance: s.super.settings.dance === a ? null : a }); break;
    case 'sup-gobo': {
      const n = +a;
      if (!n) post('super/stop', { part: 'Gobo' });
      else post('super', { gobo: s.super.settings.gobo === n ? null : n });
      break;
    }
    case 'sup-gfx': post('super', { gobo_fx: s.super.settings.gobo_fx === a ? null : a }); break;
    case 'sup-gmove': post('super', { gobo_move: s.super.settings.gobo_move === a ? null : a }); break;
    case 'sup-prism': post('super', { prism: s.super.settings.prism === a ? null : a }); break;
    case 'sup-beam': post('super', { beam: s.super.settings.beam === a ? null : a }); break;
    case 'dj-toggle': post(s.autodj.on ? 'autodj/stop' : 'autodj/start'); break;
    case 'dj-song': post('autodj/song', { text: $('#dj-song').value }); break;
    case 'dj-song-clear': post('autodj/song', { text: '' }); break;
    case 'dj-theme-make': {
      const text = $('#dj-theme').value.trim(); if (!text) break;
      S.themeText = ''; post('autodj/theme/make', { text }); break;
    }
    case 'dj-role': {
      const l = s.autodj.lights.find((x) => x.id === +a); if (!l) break;
      const own = l.auto === 'Laser' || l.auto === 'Machine';
      const order = own ? [l.auto, 'Out'] : l.moves ? ['Ceiling', 'Table', 'Wall', 'Out'] : ['Wall', 'Out'];
      const next = order[(order.indexOf(l.role) + 1) % order.length];
      post('autodj/role', { id: l.id, role: next === l.auto && (own || !l.moves) ? null : next }); break;
    }
    case 'dj-mine': {
      const rgb = a.split(',').map(Number); const cur = s.autodj.settings.my_colours;
      const has = cur.some((c) => c.join() === rgb.join());
      post('autodj', { my_colours: has ? cur.filter((c) => c.join() !== rgb.join()) : [...cur, rgb].slice(-4) }); break;
    }
    default: if (UI[cmd]) UI[cmd](a, b, t, e); break;
    case 'theme': {
      // dark → light → show mode (red, keeps your eyes used to the dark) → dark
      const cur = document.documentElement.dataset.theme || 'dark';
      const n = a || { dark: 'light', light: 'show', show: 'dark' }[cur] || 'dark';
      document.documentElement.dataset.theme = n; localStorage.setItem('theme', n); S.lastKey = ''; render();
      toast({ dark: 'Dark', light: 'Light', show: 'Show mode: red, for a dark room' }[n]); break;
    }
  }
});

// sliders and inputs
document.addEventListener('input', (e) => {
  const el = e.target;
  if (el.id === 'dj-theme') S.themeText = el.value;
  if (el.type === 'range') {
    setFill(el);
    const v = +el.value * (el.dataset.scale ? +el.dataset.scale : 1);
    if (el.dataset.local && LOCAL[el.dataset.local]) LOCAL[el.dataset.local](v);
    if (el.dataset.post) {
      const body = { ...(el.dataset.extra ? JSON.parse(el.dataset.extra) : {}), [el.dataset.field]: v };
      postThrottled(el.dataset.post + JSON.stringify(el.dataset.extra || ''), el.dataset.post, body);
    }
  }
});
document.addEventListener('change', (e) => {
  const el = e.target;
  if (el.dataset.uiSelect === 'loadcue') { if (el.value !== '') post(`cuelists/${el.value}/load`); el.value = ''; return; }
  if (el.type === 'range' || !el.dataset.post) return;
  let v = el.value;
  if (el.dataset.num !== undefined) v = v === '' ? null : +v;
  post(el.dataset.post, { [el.dataset.field]: v });
  if (el.dataset.reset !== undefined) el.value = '';
});
const startDrag = (e) => { if (e.target.type === 'range') S.dragging.add(e.target); };
const endDrag = (e) => { const el = e.target; if (el.type === 'range') setTimeout(() => S.dragging.delete(el), 400); };
document.addEventListener('pointerdown', startDrag);
document.addEventListener('pointerup', endDrag, true);
document.addEventListener('pointercancel', endDrag, true);

// hold buttons (flash pads, fog, strobe)
document.addEventListener('pointerdown', (e) => {
  const t = e.target.closest('[data-down],[data-hold]');
  if (!t) return;
  e.preventDefault();
  t.setPointerCapture?.(e.pointerId);
  t.classList.add('down');
  if (t.dataset.down) post(t.dataset.down); else { const [p, f] = t.dataset.hold.split('|'); post(p, { [f]: true }); }
  const up = () => {
    t.classList.remove('down');
    if (t.dataset.up) post(t.dataset.up); else if (t.dataset.hold) { const [p, f] = t.dataset.hold.split('|'); post(p, { [f]: false }); }
    t.removeEventListener('pointerup', up); t.removeEventListener('pointercancel', up); t.removeEventListener('lostpointercapture', up);
  };
  t.addEventListener('pointerup', up); t.addEventListener('pointercancel', up); t.addEventListener('lostpointercapture', up);
});
document.addEventListener('contextmenu', (e) => { if (e.target.closest('[data-down],[data-hold]')) e.preventDefault(); });

// XY pads: pan/tilt and hue/saturation
function hsv(h, s) {
  const f = (n) => { const k = (n + h * 6) % 6; return 1 - s * Math.max(0, Math.min(k, 4 - k, 1)); };
  return [f(5), f(3), f(1)].map((x) => Math.round(x * 255));
}
document.addEventListener('pointerdown', (e) => {
  const pad = e.target.closest('[data-xy]');
  if (!pad) return;
  e.preventDefault(); pad.setPointerCapture(e.pointerId);
  const move = (ev) => {
    const r = pad.getBoundingClientRect();
    const x = Math.min(1, Math.max(0, (ev.clientX - r.left) / r.width));
    const y = Math.min(1, Math.max(0, (ev.clientY - r.top) / r.height));
    if (pad.dataset.xy === 'pantilt') {
      const dot = pad.querySelector('.dot'); if (dot) { dot.style.left = x * 100 + '%'; dot.style.top = y * 100 + '%'; }
      postThrottled('pt', 'programmer/aim', { pan: x, tilt: y });
    } else {
      const [r2, g, b] = hsv(x, 1 - y);
      postThrottled('col', 'programmer/color', { r: r2, g, b });
    }
  };
  move(e);
  pad.addEventListener('pointermove', move);
  const done = () => { pad.removeEventListener('pointermove', move); pad.removeEventListener('pointerup', done); pad.removeEventListener('pointercancel', done); };
  pad.addEventListener('pointerup', done); pad.addEventListener('pointercancel', done);
});

document.addEventListener('keydown', (e) => {
  if (e.target.id === 'dj-theme' && e.key === 'Enter') { e.preventDefault(); $('[data-ui="dj-theme-make"]').click(); return; }
  if (e.target.matches('input,select,textarea')) return;
  if (e.key === 'b' || e.key === 'B') post('blackout', {});
  if (e.key === ' ') { e.preventDefault(); post('go'); }
});

// ------------------------------------------------------------------ boot
// (once every script is in: they add their views first)
window.addEventListener('DOMContentLoaded', () => {
  buildNav();
  // #cue, #fix, … in the address bar opens that section (bookmarkable)
  const fromHash = () => { const h = location.hash.slice(1); if (h && VIEWS[h] && h !== S.view) setView(h); };
  if (location.hash && VIEWS[location.hash.slice(1)]) S.view = location.hash.slice(1);
  if (!VIEWS[S.view]) S.view = 'live';
  window.addEventListener('hashchange', fromHash);
  if (S.view === 'api') loadApiDoc();
  $('#view').innerHTML = '<div class="empty" style="margin-top:20vh">Connecting to MothDMX…</div>';
  connect();
});
