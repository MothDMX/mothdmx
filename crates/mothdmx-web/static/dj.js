// MothDMX Remote: more of the Auto DJ. Its timeline (the last minute of sound, beats, looks and each light's colour;
// tap a moment to keep it as a scene or on a button), the looks the AI made for the room and for what plays now,
// what it sees of each light, and keeping a party theme. Loaded after app.js.
'use strict';

const DJ = { slices: [], marks: [], clock: 0, last: null, timer: 0, frame: 0, at: null };
const SPAN = 60;

async function pollWave() {
  clearTimeout(DJ.timer);
  if (S.view !== 'autodj') return;
  if (!document.hidden) {
    const w = await fetchJson('autodj/wave' + (DJ.last != null ? '?after=' + DJ.last : ''));
    if (w && w.wave) {
      const v = w.wave;
      if (v.reset || (DJ.clock && v.clock < DJ.clock)) DJ.slices = [];
      DJ.slices.push(...v.slices);
      DJ.marks = v.marks;
      DJ.clock = v.clock;
      if (DJ.slices.length) DJ.last = DJ.slices[DJ.slices.length - 1][0];
      const from = DJ.clock - SPAN;
      while (DJ.slices.length && DJ.slices[0][0] < from) DJ.slices.shift();
      drawWave();
    }
  }
  DJ.timer = setTimeout(pollWave, 400);
}

function drawWave() {
  const cv = $('#dj-wave'); if (!cv) return;
  const pr = Math.min(window.devicePixelRatio || 1, 2);
  const w = cv.clientWidth, h = cv.clientHeight;
  if (cv.width !== Math.round(w * pr)) { cv.width = Math.round(w * pr); cv.height = Math.round(h * pr); }
  const g = cv.getContext('2d');
  g.setTransform(pr, 0, 0, pr, 0, 0);
  g.clearRect(0, 0, w, h);
  const now = DJ.clock, xOf = (t) => w - (now - t) / SPAN * w;
  const lights = DJ.slices.length ? DJ.slices[DJ.slices.length - 1][9].length / 6 : 0;
  const waveH = Math.max(40, h - 22 - Math.min(lights, 12) * 5);
  const mid = 16 + waveH / 2;
  // looks: a band of their first colour, the name at the start
  const looks = DJ.marks.filter((m) => m[1] === 'look');
  g.font = '11px system-ui, sans-serif'; g.textBaseline = 'top';
  looks.forEach((m, k) => {
    const x0 = Math.max(0, xOf(m[0])), x1 = k + 1 < looks.length ? xOf(looks[k + 1][0]) : w;
    if (x1 <= 0) return;
    if (m[3].length) { g.fillStyle = m[3][0] + '22'; g.fillRect(x0, 14, x1 - x0, waveH + 4); }
    g.fillStyle = getComputedStyle(document.body).getPropertyValue('--muted');
    g.fillText(m[2], x0 + 3, 1, Math.max(10, x1 - x0 - 6));
    g.fillStyle = m[3][0] || '#888'; g.fillRect(x0, 0, 2, 14);
  });
  let loud = 0.02;
  for (const s of DJ.slices) loud = Math.max(loud, s[2]);
  const bw = Math.max(1, w / (SPAN * 20));
  for (const s of DJ.slices) {
    const x = xOf(s[0]); if (x < 0) continue;
    const a = Math.min(1, s[2] / loud) * (waveH / 2 - 2);
    // lows magenta, mids violet, highs cyan, mixed by how much of each
    const r = Math.round(255 * s[3] + 140 * s[4] + 40 * s[5]), gg = Math.round(40 * s[3] + 80 * s[4] + 200 * s[5]), b = Math.round(160 * s[3] + 255 * s[4] + 240 * s[5]);
    g.fillStyle = s[8] === 1 ? '#8a8f98' : s[8] === 2 ? '#3a3f48' : `rgb(${Math.min(255, r)},${Math.min(255, gg)},${Math.min(255, b)})`;
    g.fillRect(x, mid - a, bw + 0.5, a * 2);
    if (s[6] >= 0) { g.fillStyle = s[6] === 0 ? '#ffffffcc' : '#ffffff55'; g.fillRect(x, 14 + waveH, 1.5, s[6] === 0 ? 7 : 4); }
    if (s[7]) { g.fillStyle = '#ff3d8b'; g.fillRect(x - 1, 14, 3, waveH); }
    // each light's colour, a thin row each
    const n = Math.min(lights, 12);
    for (let k = 0; k < n; k++) { g.fillStyle = '#' + s[9].slice(k * 6, k * 6 + 6); g.fillRect(x, 22 + waveH + k * 5, bw + 0.5, 4); }
  }
  if (DJ.at != null) { const x = xOf(DJ.at); g.fillStyle = '#ffb21e'; g.fillRect(x - 1, 0, 2, h); }
}

// ------------------------------------------------------------------ the Auto DJ screen, with more in it
const djHtml = VIEWS.autodj.html, djKey = VIEWS.autodj.key;
VIEWS.autodj.key = (s) => djKey(s) + JSON.stringify([s.autodj.room_looks.map((l) => l.name), s.autodj.live_looks.map((l) => l.name), s.autodj.rig_notes, s.autodj.room_busy, s.autodj.live_busy, s.autodj.settings.live_ai, s.autodj.room_summary]);
VIEWS.autodj.html = (s) => {
  const a = s.autodj;
  let html = djHtml(s);
  const chip = (l) => `<button class="chip" data-act="autodj/look" data-body='${esc(JSON.stringify({ name: l.name }))}' data-on="autodj.look=${esc(l.name)}" title="For ${esc(l.for)}">${esc(l.name)} <span class="dj-pal">${l.palette.map((c) => `<i style="background:${esc(c)}"></i>`).join('')}</span></button>`;
  const timeline = `<section class="card dj-timeline"><div class="card-head"><h2>The last minute</h2><span class="small muted">Tap a great moment to keep it</span></div>
    <canvas id="dj-wave" class="dj-wave" aria-label="The Auto DJ's timeline: tap a moment to keep it"></canvas></section>`;
  html = html.replace('<section class="card dj-kept">', timeline + '<section class="card dj-kept">');
  const aiLooks = `<div class="lbl small muted">Fresh looks from the AI</div>
    ${sw('Every few minutes of music, the AI designs new looks for what plays (needs "Plan each song with AI")', 'autodj', 'autodj.settings.live_ai', 'live_ai')}
    ${a.live_note ? `<div class="small"><b>“${esc(a.live_note)}”</b></div>` : ''}
    ${a.live_looks.length ? `<div class="chips">${a.live_looks.map(chip).join('')}</div>` : ''}
    <div class="btns"><button class="btn" data-act="autodj/live/design" ${a.ai_ready && a.on && !a.live_busy ? '' : 'disabled'}>${a.live_busy ? 'Designing…' : 'New looks now'}</button></div>`;
  html = html.replace('<div class="btns"><button class="btn" data-act="autodj/recognise"', aiLooks + '<div class="btns"><button class="btn" data-act="autodj/recognise"');
  const notes = a.rig_notes.map((n) => `<div class="warn">${esc(n)}</div>`).join('');
  const roomLooks = `<div class="lbl small muted">Looks made for your room</div>
    ${a.room_summary ? `<div class="small"><b>“${esc(a.room_summary)}”</b></div>` : ''}
    ${a.room_notes.map((n) => `<div class="small muted">• ${esc(n)}</div>`).join('')}
    ${a.room_looks.length ? `<div class="chips">${a.room_looks.map(chip).join('')}</div>` : '<div class="small muted">The AI can design looks for these lights: where each one is, what it can do and where its beam reaches go to your AI service (nothing about the music).</div>'}
    <div class="btns"><button class="btn" data-act="autodj/room/design" ${a.ai_ready && !a.room_busy ? '' : 'disabled'}>${a.room_busy ? 'Designing…' : a.room_looks.length ? 'Design them again' : 'Design looks for my room'}</button></div>`;
  html = html.replace('<div class="small muted">A head right up against a wall?', notes + `<div class="dj-rig">${a.lights.map((l) => a.rig_lights[l.id] ? `<div class="small"><b>${esc(l.label)}</b> <span class="muted">${esc(a.rig_lights[l.id])}</span></div>` : '').join('')}</div>` + roomLooks + '<div class="small muted">A head right up against a wall?');
  // a theme playing: keep it as one of yours, or forget one of yours
  const th = a.themes;
  if (th.theme) {
    const mine = (th.on || '').startsWith('mine:');
    html = html.replace('<div class="lbl small muted">Describe your party', `<div class="row">${mine ? `<button class="btn danger" data-ui="dj-theme-forget">Forget “${esc(th.theme.name)}”</button>` : '<button class="btn" data-ui="dj-theme-keep">Keep as my theme…</button>'}</div><div class="lbl small muted">Describe your party`);
  }
  setTimeout(() => { drawWave(); }, 0);
  return html;
};

UI['dj-theme-keep'] = async () => {
  const t = S.state.autodj.themes.theme;
  const name = await askName('Keep it as your theme', t ? t.name : '', 'Theme name');
  if (name) post('autodj/theme/keep', { name });
};
UI['dj-theme-forget'] = async () => {
  const t = S.state.autodj.themes.theme;
  if (t && await confirmIt(`Forget your theme “${t.name}”?`, '', 'Forget')) post('autodj/theme/forget', { name: t.name });
};

document.addEventListener('click', async (e) => {
  const cv = e.target.closest('#dj-wave'); if (!cv || !DJ.slices.length) return;
  const r = cv.getBoundingClientRect();
  const at = DJ.clock - (r.right - e.clientX) / r.width * SPAN;
  if (at < DJ.slices[0][0]) return;
  DJ.at = at; drawWave();
  const ago = Math.round(DJ.clock - at);
  const look = DJ.marks.filter((m) => m[1] === 'look' && m[0] <= at).pop();
  const v = await dialog({
    title: `Keep the moment ${ago} s ago?`, text: look ? `The look then: ${look[2]}` : '',
    input: { placeholder: 'Name (e.g. The big drop)', value: look ? look[2] : '' },
    html: '<div class="seg" id="keep-how"><button type="button" class="on" data-how="moment">Just this moment</button><button type="button" data-how="bar">The bar round it, moving</button></div>',
    read: (d) => ({ how: (d.querySelector('#keep-how .on') || {}).dataset?.how || 'moment' }),
    buttons: [{ label: 'Cancel', value: null }, { label: 'Put it on a button', value: 'button' }, { label: 'Save as a scene', value: 'scene', kind: 'primary' }],
  });
  DJ.at = null; drawWave();
  if (!v) return;
  call('autodj/keep', { at, how: v.how, name: v.text, button: v.value === 'button' });
});
// the dialog's two-way choice
document.addEventListener('click', (e) => {
  const b = e.target.closest('#keep-how [data-how]'); if (!b) return;
  for (const x of b.parentNode.children) x.classList.toggle('on', x === b);
});
window.addEventListener('resize', drawWave);
const djSetView = setView;
setView = (v) => { djSetView(v); if (v === 'autodj') { DJ.last = null; pollWave(); } };
window.addEventListener('DOMContentLoaded', () => { if (S.view === 'autodj') setTimeout(pollWave, 300); });
