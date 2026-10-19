// MothDMX Remote: scenes and shows. Tap scenes on and off, change their steps, play shows and change their timeline.
// Loaded after app.js (uses S, $, esc, post, call, fetchJson, dialog, menu, VIEWS, UI, DERIVE).
'use strict';

const SC = { solo: localStorage.getItem('scenes.solo') === '1', edit: null, detail: null, tl: null, tlSel: null, zoom: +(localStorage.getItem('tl.zoom') || 40), snap: true, saving: 0 };

const dots = (path, n) => Array.from({ length: n }, (_, k) => `<i data-c="${path}.${k}"></i>`).join('');
const secs = (v) => (Math.round(v * 10) / 10).toString().replace(/\.0$/, '');
const clock = (t) => `${Math.floor(t / 60)}:${String(Math.floor(t % 60)).padStart(2, '0')}`;
const stepsWord = (n) => `${n} step${n === 1 ? '' : 's'}`;

// the scenes to show (not the buttons' own)
const sceneList = (s) => s.scenes.filter((q) => !q.button);

DERIVE.push((s) => {
  for (const q of s.scenes) {
    q.sub = q.playing ? `step ${q.step} of ${q.steps}` : `${stepsWord(q.steps)} · ${secs(q.secs)} s`;
    // dark lights look dark, not black
    q.colours = q.colours.map((c) => (c === '#000000' ? '#263045' : c));
  }
  for (const t of s.shows) {
    t.clock = `${clock(t.pos)} / ${clock(t.len)}`;
    t.frac = t.len > 0 ? Math.min(1, t.pos / t.len) : 0;
    t.state = t.running ? 'Playing' : t.paused ? 'Paused' : '';
  }
  s.anyPlaying = s.scenes.some((q) => q.playing) || s.shows.some((t) => t.running || t.paused) || s.buttons.some((b) => b.active) || s.live_fx.live.length > 0 || (s.moves && s.moves.on);
  if (SC.tl && s.shows[SC.tl.i]) { const t = s.shows[SC.tl.i]; SC.tlPos = t.pos; s.tlFrac = SC.tl.total > 0 ? t.pos / SC.tl.total : 0; s.tlPlaying = t.running; }
});

// ------------------------------------------------------------------ building blocks
function sceneTile(q) {
  return `<div class="tile-wrap"><button class="dj-tile scene-tile" data-ui="scene:${q.i}" data-on="scenes.${q.i}.playing" title="Tap to play, tap again to stop">
      <span class="dj-pic">${q.colours.length ? dots(`scenes.${q.i}.colours`, q.colours.length) : '<em>effects</em>'}</span>
      <b>${esc(q.name)}</b><span class="small muted" data-text="scenes.${q.i}.sub"></span>${q.repeat ? `<span class="small muted">${esc(q.repeat)}</span>` : ''}
      <span class="dj-left"><i data-w="scenes.${q.i}.progress"></i></span></button>
    <button class="tile-more" data-ui="scene-menu:${q.i}" aria-label="More for ${esc(q.name)}" title="Edit, rename, delete…">⋯</button></div>`;
}

function showCard(t) {
  return `<div class="show-card" data-on="shows.${t.i}.running">
    <div class="card-head"><b class="show-name">${esc(t.name)}</b><span class="small muted">${esc(t.repeat)}</span>
      <button class="tile-more static" data-ui="show-menu:${t.i}" aria-label="More for ${esc(t.name)}">⋯</button></div>
    <div class="mini-tl">${t.mini.map(([y, x, w, c]) => `<i style="top:${(y * 100).toFixed(1)}%;height:${(100 / t.tracks).toFixed(1)}%;left:${(x * 100).toFixed(2)}%;width:${Math.max(0.6, w * 100).toFixed(2)}%;background:${esc(c)}"></i>`).join('')}
      <span class="mini-head" data-w="shows.${t.i}.frac"></span></div>
    <div class="row"><button class="play round" data-act="shows/${t.i}/play" data-on="shows.${t.i}.running" aria-label="Play" ${t.len ? '' : 'disabled'}>${svg('cue')}</button>
      <button class="play round" data-act="shows/${t.i}/pause" data-on="shows.${t.i}.paused" aria-label="Pause"><svg viewBox="0 0 24 24"><rect x="6" y="5" width="4" height="14" rx="1" fill="currentColor"/><rect x="14" y="5" width="4" height="14" rx="1" fill="currentColor"/></svg></button>
      <button class="play round" data-act="shows/${t.i}/stop" aria-label="Stop">${svg('stop')}</button>
      <span class="small muted num" data-text="shows.${t.i}.clock"></span><span class="small" data-text="shows.${t.i}.state" data-empty=""></span></div>
    ${t.len ? `<input type="range" min="0" max="${t.len}" step="0.1" data-val="shows.${t.i}.pos" data-post="shows/${t.i}/seek" data-field="pos" aria-label="Where in ${esc(t.name)}">` : '<span class="small muted">Empty: put scenes on its timeline.</span>'}
  </div>`;
}

function showsBlock(s, withEdit) {
  if (!s.shows.length) return `<div class="empty">No shows yet. A show plays your scenes on a timeline, like tracks in music software.${withEdit ? '<br><button class="btn primary" data-ui="show-new" style="margin-top:10px">Make a show</button>' : ''}</div>`;
  return `<div class="row small muted" style="justify-content:space-between"><span>Several shows can play at once.</span>
      <button class="chip" data-act="shows/layer" data-on="layer_shows" title="On: a show starts on top of the others. Off: it takes the lights of the shows using the same lights.">Play on top of each other</button></div>
    <div class="show-grid">${s.shows.map(showCard).join('')}</div>`;
}

function scenesBlock(s) {
  const list = sceneList(s);
  if (!list.length) return '<div class="empty">No scenes yet. Pick lights in <b>Lights</b>, set a look, then press <b>Save this look</b>.</div>';
  return `<div class="dj-tiles scene-grid">${list.map(sceneTile).join('')}</div>`;
}

function mySetBlock(s) {
  if (!s.touch.length) return '';
  return `<section class="card"><div class="card-head"><h2>My set</h2><span class="small muted">The page for touch mode</span></div>
    <div class="chips">${s.touch.map((t) => t.scene != null
      ? `<button class="chip big-chip" data-ui="scene:${t.scene}" data-on="scenes.${t.scene}.playing" ${t.colour ? `style="border-color:${esc(t.colour)}"` : ''}>${esc(t.name)}</button>`
      : `<button class="chip big-chip ${s.btn[t.button] && s.btn[t.button].flash ? 'hold-chip' : ''}" ${s.btn[t.button] && s.btn[t.button].flash ? `data-down="buttons/${t.button}/down" data-up="buttons/${t.button}/up"` : `data-act="buttons/${t.button}/press"`} data-on="btn.${t.button}.active" ${t.colour ? `style="border-color:${esc(t.colour)}"` : ''}>▣ ${esc(t.name)}</button>`).join('')}</div></section>`;
}

// ------------------------------------------------------------------ Live: shows, scenes and My set too
const liveHtml = VIEWS.live.html, liveKey = VIEWS.live.key;
VIEWS.live.key = (s) => liveKey(s) + JSON.stringify([s.shows.map((t) => [t.name, t.len > 0, t.repeat, t.mini]), sceneList(s).map((q) => [q.i, q.name, q.colours.length, q.repeat]), s.touch, SC.solo]);
VIEWS.live.html = (s) => {
  const base = liveHtml(s);
  const extra = `<div class="live-top">
    <section class="card"><div class="card-head"><h2>Shows</h2><button class="chip" data-view="shows">Edit shows</button></div>${showsBlock(s, false)}</section>
    <section class="card"><div class="card-head"><h2>Scenes</h2><span class="row"><button class="chip" data-ui="scene-solo" data-on="soloScenes">One at a time</button><button class="chip" data-view="scenes">Edit scenes</button></span></div>${scenesBlock(s)}</section>
    ${mySetBlock(s)}
    <button class="btn big danger stop-everything" data-act="stop-everything" data-cls="on:anyPlaying">■ Stop everything</button></div>`;
  return base.replace('<div class="grid">', extra + '<div class="grid">');
};
DERIVE.push((s) => { s.soloScenes = SC.solo; });

// ------------------------------------------------------------------ Scenes view
VIEWS.scenes = {
  key: (s) => JSON.stringify([sceneList(s).map((q) => [q.i, q.name, q.colours.length, q.repeat, q.touch]), s.shows.map((t) => [t.name, t.len > 0, t.repeat, t.mini]), SC.edit, SC.detail, SC.solo, s.layer_shows]),
  html: (s) => {
    const d = SC.detail && SC.detail.i === SC.edit ? SC.detail : null;
    const editor = d ? stepsEditor(s, d) : '';
    return `<div class="view-head"><h1>Scenes &amp; shows</h1><div class="row">
        <button class="chip" data-ui="scene-solo" data-on="soloScenes" title="Starting a scene stops the others">One at a time</button>
        <button class="btn" data-act="scenes/stop-all">Stop all scenes</button>
        <button class="btn primary" data-ui="scene-new" title="The look set on the lights now becomes a new scene">+ Save the look as a scene</button></div></div>
      ${editor}
      <section class="card" style="margin-bottom:var(--gap)"><div class="card-head"><h2>Scenes</h2><span class="small muted">Tap to play, tap again to stop. ⋯ to edit.</span></div>${scenesBlock(s)}</section>
      <section class="card"><div class="card-head"><h2>Shows</h2><span class="row"><button class="chip" data-ui="show-new">+ New show</button><button class="chip" data-view="shows">Timeline editor</button></span></div>${showsBlock(s, true)}</section>`;
  },
};

function stepsEditor(s, d) {
  const rows = d.steps.map((st) => `<div class="step-row">
      <span class="badge">${st.k + 1}</span>
      <span class="dj-pic step-pic">${st.colours.map((c) => `<i style="--c:${esc(c === '#000000' ? '#263045' : c)}"></i>`).join('') || '<em>no lights</em>'}</span>
      <label class="small">Hold <input type="number" min="0.02" step="0.1" value="${secs(st.scene_ms / 1000)}" data-step="${st.k}" data-key="scene_ms" aria-label="Step ${st.k + 1} time in seconds"> s</label>
      <label class="small">Fade <input type="number" min="0" step="0.1" value="${secs(st.fade_ms / 1000)}" data-step="${st.k}" data-key="fade_ms" aria-label="Step ${st.k + 1} fade in seconds"> s</label>
      ${st.effects.length ? `<span class="small muted">${st.effects.map(esc).join(', ')}</span>` : ''}
      <span class="row step-btns">
        <button class="chip" data-ui="step:show:${st.k}" title="Put this step on the lights to change it">Show on lights</button>
        <button class="chip" data-ui="step:record:${st.k}" title="Replace this step with the look on the lights now">Record here</button>
        <button class="chip" data-ui="step:up:${st.k}" ${st.k === 0 ? 'disabled' : ''} aria-label="Move up">↑</button>
        <button class="chip" data-ui="step:down:${st.k}" ${st.k === d.steps.length - 1 ? 'disabled' : ''} aria-label="Move down">↓</button>
        <button class="chip" data-ui="step:delete:${st.k}" ${d.steps.length === 1 ? 'disabled' : ''} aria-label="Delete step">×</button></span></div>`).join('');
  const r = d.repeat;
  const kind = typeof r === 'string' ? r : Object.keys(r)[0];
  const n = typeof r === 'object' ? Object.values(r)[0] : '';
  return `<section class="card editing" style="margin-bottom:var(--gap)"><div class="card-head"><h2>Editing “${esc(d.name)}”</h2><button class="chip" data-ui="scene-done">Done</button></div>
    <p class="small muted" style="margin:0">To change a step: <b>Show on lights</b>, change the look in <b>Lights</b>, then <b>Record here</b>. ${d.uses ? 'Used by ' + esc(d.uses) + '.' : ''}</p>
    <div class="steps">${rows}</div>
    <div class="row"><button class="btn primary" data-ui="step-add">+ Add the look on the lights as a step</button>
      <button class="btn" data-ui="scene:${d.i}" data-on="scenes.${d.i}.playing">Try it</button></div>
    <div class="row small"><span>Plays</span>
      <select data-ui-select="scene-repeat" aria-label="How often it plays">${[['Forever', 'over and over'], ['Once', 'once'], ['Times', 'a number of times'], ['For', 'for a time']].map(([k, l]) => `<option value="${k}" ${k === kind ? 'selected' : ''}>${l}</option>`).join('')}</select>
      ${kind === 'Times' ? `<input type="number" min="1" max="999" value="${n}" data-ui-input="scene-times" aria-label="Times"> times` : ''}
      ${kind === 'For' ? `<input type="number" min="1" max="36000" step="1" value="${Math.round(n / 1000)}" data-ui-input="scene-for" aria-label="Seconds"> s` : ''}
      ${kind !== 'Forever' ? `<span>then</span><select data-ui-select="scene-then" aria-label="Then"><option value="">stop</option>${sceneList(s).filter((q) => q.i !== d.i).map((q) => `<option value="${q.i}" ${d.then === q.i ? 'selected' : ''}>${esc(q.name)}</option>`).join('')}</select>` : ''}
    </div></section>`;
}

async function openScene(q) {
  SC.edit = q;
  SC.detail = await fetchJson('scenes/' + q);
  if (S.view !== 'scenes') setView('scenes'); else { S.lastKey = ''; render(); }
}
async function refreshScene() {
  if (SC.edit == null) return;
  SC.detail = await fetchJson('scenes/' + SC.edit);
  if (!SC.detail) SC.edit = null;
  render();
}

UI['scene'] = (a) => {
  const q = S.state.scenes[+a];
  if (q && !q.playing && SC.solo) post('scenes/' + a + '/toggle', { solo: true }); else post('scenes/' + a + '/toggle');
};
UI['scene-solo'] = () => { SC.solo = !SC.solo; localStorage.setItem('scenes.solo', SC.solo ? '1' : '0'); S.lastKey = ''; render(); };
UI['scene-new'] = async () => {
  const name = await askName('Save the look as a scene', '', 'Scene name');
  if (!name) return;
  const r = await call('scenes/new', { name });
  if (r) { toast(`“${name}” saved`); openScene(r.scene); }
};
UI['scene-done'] = () => { SC.edit = null; SC.detail = null; S.lastKey = ''; render(); };
UI['scene-menu'] = async (a) => {
  const q = S.state.scenes[+a]; if (!q) return;
  const v = await menu(q.name, [['Edit its steps', 'edit', 'primary'], ['Rename', 'rename'], ['Duplicate', 'dup'], ['Put it in the cue', 'cue'], [q.touch ? 'Take off My set' : 'Put on My set (touch mode)', 'touch'], ['Delete…', 'delete', 'danger']]);
  if (v === 'edit') openScene(q.i);
  if (v === 'rename') { const n = await askName('Rename the scene', q.name); if (n) post(`scenes/${q.i}/rename`, { name: n }); }
  if (v === 'dup') { const r = await call(`scenes/${q.i}/duplicate`); if (r) toast('Copied'); }
  if (v === 'cue') { const r = await call(`scenes/${q.i}/cue`); if (r) toast(`In cue slot ${r.slot + 1}`); }
  if (v === 'touch') post(`scenes/${q.i}/touch`);
  if (v === 'delete') {
    const d = await fetchJson('scenes/' + q.i);
    if (await confirmIt(`Delete “${q.name}”?`, d && d.uses ? `It is used by ${d.uses}: they let go of it.` : 'Nothing else uses it.')) {
      if (SC.edit === q.i) { SC.edit = null; SC.detail = null; }
      await call(`scenes/${q.i}/delete`);
    }
  }
};
UI['step'] = async (act, k) => {
  const q = SC.edit; if (q == null) return;
  const d = SC.detail;
  if (act === 'show') { if (await call(`scenes/${q}/steps/${k}/show`)) toast(`Step ${+k + 1} is on the lights: change it in Lights, then Record here`); return; }
  if (act === 'record') { if (await call(`scenes/${q}/steps/${k}/record`)) toast(`Step ${+k + 1} recorded`); }
  if (act === 'up') await call(`scenes/${q}/steps/${k}/move`, { to: +k - 1 });
  if (act === 'down') await call(`scenes/${q}/steps/${k}/move`, { to: +k + 1 });
  if (act === 'delete' && d && await confirmIt(`Delete step ${+k + 1}?`, '')) await call(`scenes/${q}/steps/${k}/delete`);
  refreshScene();
};
UI['step-add'] = async () => { if (SC.edit != null && await call(`scenes/${SC.edit}/steps/add`)) { toast('Step added'); refreshScene(); } };

async function sceneRepeat(patch) {
  const d = SC.detail; if (!d) return;
  if (await call(`scenes/${d.i}/repeat`, patch)) refreshScene();
}
document.addEventListener('change', (e) => {
  const el = e.target;
  if (el.dataset.step != null && SC.edit != null) {
    const v = Math.max(0, Math.round(parseFloat(el.value || '0') * 1000));
    call(`scenes/${SC.edit}/steps/${el.dataset.step}`, { [el.dataset.key]: v }).then(refreshScene);
  }
  const u = el.dataset.uiSelect, ui = el.dataset.uiInput;
  if (u === 'scene-repeat') sceneRepeat({ repeat: el.value === 'Times' ? { Times: 2 } : el.value === 'For' ? { For: 60000 } : el.value });
  if (u === 'scene-then') sceneRepeat({ then: el.value === '' ? null : +el.value });
  if (ui === 'scene-times') sceneRepeat({ repeat: { Times: Math.max(1, Math.round(+el.value || 1)) } });
  if (ui === 'scene-for') sceneRepeat({ repeat: { For: Math.max(1, Math.round(+el.value || 1)) * 1000 } });
  if (u === 'show-repeat' || ui === 'show-times' || ui === 'show-for' || u === 'show-then') showRepeat(el);
  if (ui === 'tl-bpm' && SC.tl) { SC.tl.timeline.bpm = Math.min(300, Math.max(20, +el.value || 120)); saveTl(); }
  if (el.dataset.clip) clipField(el);
});

// ------------------------------------------------------------------ shows
UI['show-new'] = async () => {
  const name = await askName('A new show', '', 'Show name');
  if (!name) return;
  const r = await call('shows/new', { name });
  if (r) openShow(r.show);
};
UI['show-menu'] = async (a) => {
  const t = S.state.shows[+a]; if (!t) return;
  const v = await menu(t.name, [['Edit the timeline', 'edit', 'primary'], ['Rename', 'rename'], ['Duplicate', 'dup'], ['Delete…', 'delete', 'danger']]);
  if (v === 'edit') openShow(t.i);
  if (v === 'rename') { const n = await askName('Rename the show', t.name); if (n) { await call(`shows/${t.i}/rename`, { name: n }); if (SC.tl && SC.tl.i === t.i) SC.tl.timeline.name = n; } }
  if (v === 'dup') { if (await call(`shows/${t.i}/duplicate`)) toast('Copied'); }
  if (v === 'delete' && await confirmIt(`Delete the show “${t.name}”?`, 'Its scenes stay.')) { if (SC.tl && SC.tl.i === t.i) SC.tl = null; call(`shows/${t.i}/delete`); }
};

async function openShow(i) {
  const d = await fetchJson('shows/' + i);
  if (!d) return;
  SC.tl = { i, timeline: d.timeline, total: 0 };
  SC.tlSel = null;
  if (S.view !== 'shows') setView('shows'); else { S.lastKey = ''; render(); }
}

let saveTimer = 0;
function saveTl(now) {
  const t = SC.tl; if (!t) return;
  clearTimeout(saveTimer);
  const go = () => call(`shows/${t.i}/timeline`, { timeline: t.timeline });
  if (now) go(); else saveTimer = setTimeout(go, 250);
  S.lastKey = ''; render();
}

async function showRepeat(el) {
  const t = SC.tl; if (!t) return;
  const r = t.timeline.repeat;
  let body = {};
  if (el.dataset.uiSelect === 'show-repeat') body = { repeat: el.value === 'Times' ? { Times: 2 } : el.value === 'For' ? { For: 60000 } : el.value };
  if (el.dataset.uiInput === 'show-times') body = { repeat: { Times: Math.max(1, Math.round(+el.value || 1)) } };
  if (el.dataset.uiInput === 'show-for') body = { repeat: { For: Math.max(1, Math.round(+el.value || 1)) * 1000 } };
  if (el.dataset.uiSelect === 'show-then') body = { then: el.value === '' ? null : +el.value };
  if (await call(`shows/${t.i}/repeat`, body)) {
    const d = await fetchJson('shows/' + t.i);
    if (d) { t.timeline = d.timeline; S.lastKey = ''; render(); }
  }
  void r;
}

const TRACK_H = 54;
VIEWS.shows = {
  key: (s) => JSON.stringify([s.shows.map((t) => t.name), SC.tl && SC.tl.i, SC.tl && SC.tl.timeline, SC.tlSel, SC.zoom, SC.snap, sceneList(s).map((q) => [q.i, q.name, q.secs, q.colours.join()])]),
  html: (s) => {
    if (!SC.tl || !s.shows[SC.tl.i]) {
      SC.tl = null;
      return `<div class="view-head"><h1>Shows</h1><button class="btn primary" data-ui="show-new">+ New show</button></div>
        ${s.shows.length ? `<div class="chips">${s.shows.map((t) => `<button class="chip big-chip" data-ui="show-open:${t.i}">${esc(t.name)}</button>`).join('')}</div><p class="muted small">Pick a show to change its timeline.</p>` : '<div class="empty">No shows yet: make one, then put your scenes on its timeline.</div>'}`;
    }
    const tl = SC.tl.timeline, i = SC.tl.i;
    const z = SC.zoom; // px a second
    const len = tl.tracks.reduce((m, tr) => Math.max(m, ...tr.clips.map((c) => c.start_ms + c.len_ms)), 0) / 1000;
    const total = Math.max(60, Math.ceil((len + 30) / 10) * 10);
    SC.tl.total = total;
    const beat = 60 / tl.bpm;
    const scenes = s.scenes;
    const colourOf = (q) => { const c = (scenes[q] || {}).colours || []; const lit = c.filter((x) => x !== '#263045'); return lit.length ? avg(lit) : '#4a5563'; };
    const ruler = Array.from({ length: Math.floor(total / 5) + 1 }, (_, k) => `<span style="left:${k * 5 * z}px">${clock(k * 5)}</span>`).join('');
    const lanes = tl.tracks.map((tr, k) => `<div class="tl-lane ${tr.mute ? 'muted-lane' : ''}" data-track="${k}" style="height:${TRACK_H}px">
        ${tr.clips.map((c, j) => {
          const sel = SC.tlSel && SC.tlSel[0] === k && SC.tlSel[1] === j;
          return `<div class="tl-clip ${sel ? 'sel' : ''}" data-clip-at="${k}:${j}" style="left:${c.start_ms / 1000 * z}px;width:${Math.max(6, c.len_ms / 1000 * z)}px;--c:${esc(colourOf(c.scene))}">
            ${c.fade_in_ms ? `<i class="fade-in" style="width:${c.fade_in_ms / 1000 * z}px"></i>` : ''}${c.fade_out_ms ? `<i class="fade-out" style="width:${c.fade_out_ms / 1000 * z}px"></i>` : ''}
            <span>${esc((scenes[c.scene] || {}).name || '?')}</span><b class="tl-grip" data-grip="${k}:${j}" aria-hidden="true"></b></div>`;
        }).join('')}</div>`).join('');
    const heads = tl.tracks.map((tr, k) => `<div class="tl-th" style="height:${TRACK_H}px"><button class="tl-tname" data-ui="track:rename:${k}" title="Rename">${esc(tr.name)}</button>
        <span class="row"><button class="chip ${tr.mute ? 'on' : ''}" data-ui="track:mute:${k}" title="Muted tracks don't play">${tr.mute ? 'Muted' : 'Mute'}</button>${tl.tracks.length > 1 ? `<button class="chip" data-ui="track:delete:${k}" aria-label="Delete track">×</button>` : ''}</span></div>`).join('');
    const sel = SC.tlSel && tl.tracks[SC.tlSel[0]] && tl.tracks[SC.tlSel[0]].clips[SC.tlSel[1]];
    const r = tl.repeat, kind = typeof r === 'string' ? r : Object.keys(r)[0], n = typeof r === 'object' ? Object.values(r)[0] : '';
    const inspector = sel ? `<section class="card"><div class="card-head"><h2>Clip</h2><button class="chip" data-ui="clip:none">Done</button></div>
        <div class="clip-grid">
          <label><span>Scene</span><span class="unit"><select data-clip="scene">${sceneList(s).map((q) => `<option value="${q.i}" ${q.i === sel.scene ? 'selected' : ''}>${esc(q.name)}</option>`).join('')}</select></span></label>
          <label><span>Starts at</span><span class="unit"><input type="number" min="0" step="0.1" value="${secs(sel.start_ms / 1000)}" data-clip="start_ms"> s</span></label>
          <label><span>Plays for</span><span class="unit"><input type="number" min="0.1" step="0.1" value="${secs(sel.len_ms / 1000)}" data-clip="len_ms"> s</span></label>
          <label><span>Fade in</span><span class="unit"><input type="number" min="0" step="0.1" value="${secs(sel.fade_in_ms / 1000)}" data-clip="fade_in_ms"> s</span></label>
          <label><span>Fade out</span><span class="unit"><input type="number" min="0" step="0.1" value="${secs(sel.fade_out_ms / 1000)}" data-clip="fade_out_ms"> s</span></label>
          <label><span>Speed</span><span class="unit"><input type="number" min="0.05" max="20" step="0.05" value="${sel.speed}" data-clip="speed"> ×</span></label></div>
        <div class="row"><button class="btn" data-ui="clip:fit">Fit to the scene's length</button><button class="btn" data-ui="clip:dup">Duplicate</button><button class="btn danger" data-ui="clip:delete">Delete</button></div></section>` : '';
    return `<div class="view-head"><h1>${esc(tl.name)}</h1><div class="row">
        <select data-ui-select="show-pick" aria-label="Show">${s.shows.map((t) => `<option value="${t.i}" ${t.i === i ? 'selected' : ''}>${esc(t.name)}</option>`).join('')}</select>
        <button class="chip" data-ui="show-new">+ New</button><button class="chip" data-ui="show-menu:${i}">⋯</button></div></div>
      <section class="card tl-card">
        <div class="row tl-tools">
          <button class="play round" data-act="shows/${i}/play" data-on="shows.${i}.running" aria-label="Play">${svg('cue')}</button>
          <button class="play round" data-act="shows/${i}/pause" data-on="shows.${i}.paused" aria-label="Pause"><svg viewBox="0 0 24 24"><rect x="6" y="5" width="4" height="14" rx="1" fill="currentColor"/><rect x="14" y="5" width="4" height="14" rx="1" fill="currentColor"/></svg></button>
          <button class="play round" data-act="shows/${i}/stop" aria-label="Stop">${svg('stop')}</button>
          <span class="small num" data-text="shows.${i}.clock"></span><span class="spacer"></span>
          <label class="small">Tempo <input type="number" min="20" max="300" value="${Math.round(tl.bpm)}" data-ui-input="tl-bpm" aria-label="Beats per minute"> BPM</label>
          <button class="chip ${SC.snap ? 'on' : ''}" data-ui="tl-snap" title="Clips snap to the beat">Snap to beat</button>
          <button class="chip" data-ui="tl-zoom:-1" aria-label="Zoom out">−</button><button class="chip" data-ui="tl-zoom:1" aria-label="Zoom in">+</button></div>
        <div class="tl">
          <div class="tl-heads"><div class="tl-th ruler-h"></div>${heads}<button class="chip" data-ui="track:add" style="margin:6px">+ Track</button></div>
          <div class="tl-scroll" id="tl-scroll"><div class="tl-body" style="width:${total * z}px">
            <div class="tl-ruler" data-ui="tl-seek">${ruler}</div>
            ${Array.from({ length: Math.ceil(total / beat / 4) }, (_, k) => `<i class="tl-bar" style="left:${k * 4 * beat * z}px"></i>`).join('')}
            ${lanes}
            <div class="tl-playhead"><i data-w="tlFrac"></i></div></div></div></div>
        <p class="small muted" style="margin:0">Tap a scene below to put it on the ${SC.tlSel ? 'picked clip\'s' : 'first'} track. Drag clips to move them (up and down to another track), drag their right edge to make them longer. Tap the time ruler to jump there.</p>
        <div class="chips">${sceneList(s).map((q) => `<button class="chip" data-ui="tl-add:${q.i}"><span class="sw" style="background:${esc(colourOf(q.i))}"></span>${esc(q.name)}</button>`).join('') || '<span class="muted small">No scenes yet: save some looks as scenes first.</span>'}</div>
        <div class="row small"><span>Plays</span>
          <select data-ui-select="show-repeat" aria-label="How often it plays">${[['Once', 'once'], ['Forever', 'over and over'], ['Times', 'a number of times'], ['For', 'for a time']].map(([k, l]) => `<option value="${k}" ${k === kind ? 'selected' : ''}>${l}</option>`).join('')}</select>
          ${kind === 'Times' ? `<input type="number" min="1" max="999" value="${n}" data-ui-input="show-times" aria-label="Times"> times` : ''}
          ${kind === 'For' ? `<input type="number" min="1" step="1" value="${Math.round(n / 1000)}" data-ui-input="show-for" aria-label="Seconds"> s` : ''}
          ${kind !== 'Forever' ? `<span>then</span><select data-ui-select="show-then" aria-label="Then"><option value="">stop</option>${s.shows.filter((t) => t.i !== i).map((t) => `<option value="${t.i}" ${tl.then === t.i ? 'selected' : ''}>${esc(t.name)}</option>`).join('')}</select>` : ''}</div>
      </section>
      ${inspector}`;
  },
};

function avg(hexes) {
  const v = hexes.map((h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)));
  const m = [0, 1, 2].map((k) => Math.round(v.reduce((a, c) => a + c[k], 0) / v.length));
  return '#' + m.map((x) => x.toString(16).padStart(2, '0')).join('');
}

UI['show-open'] = (a) => openShow(+a);
UI['tl-snap'] = () => { SC.snap = !SC.snap; S.lastKey = ''; render(); };
UI['tl-zoom'] = (a) => {
  SC.zoom = Math.min(320, Math.max(5, Math.round(SC.zoom * (+a > 0 ? 1.5 : 1 / 1.5))));
  localStorage.setItem('tl.zoom', SC.zoom); S.lastKey = ''; render();
};
UI['tl-seek'] = (a, b, t, e) => {
  const r = t.getBoundingClientRect();
  const pos = (e.clientX - r.left) / SC.zoom;
  const st = S.state.shows[SC.tl.i];
  if (st && (st.running || st.paused)) post(`shows/${SC.tl.i}/seek`, { pos }); else post(`shows/${SC.tl.i}/play`, { from: pos });
};
UI['tl-add'] = (a) => {
  const t = SC.tl; if (!t) return;
  const k = SC.tlSel ? SC.tlSel[0] : 0;
  const tr = t.timeline.tracks[k];
  const q = S.state.scenes[+a];
  const beatMs = 60000 / t.timeline.bpm;
  const len = Math.max(beatMs * 4, Math.round((q ? q.secs : 4) * 1000));
  const start = tr.clips.reduce((m, c) => Math.max(m, c.start_ms + c.len_ms), 0);
  tr.clips.push({ scene: +a, start_ms: start, len_ms: Math.round(len), fade_in_ms: 0, fade_out_ms: 0, speed: 1 });
  tr.clips.sort((x, y) => x.start_ms - y.start_ms);
  SC.tlSel = [k, tr.clips.findIndex((c) => c.start_ms === start)];
  saveTl();
};
UI['track'] = async (act, k) => {
  const t = SC.tl; if (!t) return;
  const tracks = t.timeline.tracks;
  if (act === 'add') { tracks.push({ name: `Track ${tracks.length + 1}`, clips: [], mute: false }); return saveTl(); }
  const tr = tracks[+k]; if (!tr) return;
  if (act === 'mute') { tr.mute = !tr.mute; saveTl(); }
  if (act === 'rename') { const n = await askName('Rename the track', tr.name); if (n) { tr.name = n; saveTl(); } }
  if (act === 'delete' && await confirmIt(`Delete “${tr.name}”?`, tr.clips.length ? `Its ${tr.clips.length} clip${tr.clips.length > 1 ? 's go' : ' goes'} with it.` : '')) { tracks.splice(+k, 1); SC.tlSel = null; saveTl(); }
};
UI['clip'] = (act) => {
  const t = SC.tl; if (!t) return;
  if (act === 'none') { SC.tlSel = null; S.lastKey = ''; return render(); }
  const [k, j] = SC.tlSel || []; const tr = t.timeline.tracks[k]; const c = tr && tr.clips[j]; if (!c) return;
  if (act === 'delete') { tr.clips.splice(j, 1); SC.tlSel = null; }
  if (act === 'dup') { const n = { ...c, start_ms: c.start_ms + c.len_ms }; tr.clips.push(n); tr.clips.sort((x, y) => x.start_ms - y.start_ms); SC.tlSel = [k, tr.clips.indexOf(n)]; }
  if (act === 'fit') { const q = S.state.scenes[c.scene]; if (q) c.len_ms = Math.max(100, Math.round(q.secs * 1000 / (c.speed || 1))); }
  saveTl();
};
function clipField(el) {
  const t = SC.tl; if (!t || !SC.tlSel) return;
  const c = t.timeline.tracks[SC.tlSel[0]].clips[SC.tlSel[1]]; if (!c) return;
  const f = el.dataset.clip;
  if (f === 'scene') c.scene = +el.value;
  else if (f === 'speed') c.speed = Math.min(20, Math.max(0.05, +el.value || 1));
  else c[f] = Math.max(f === 'len_ms' ? 100 : 0, Math.round((parseFloat(el.value) || 0) * 1000));
  saveTl();
}
document.addEventListener('change', (e) => {
  if (e.target.dataset.uiSelect === 'show-pick') openShow(+e.target.value);
});

// dragging clips (move, other track) and their right edge (length)
document.addEventListener('pointerdown', (e) => {
  const clip = e.target.closest('[data-clip-at]');
  if (!clip || !SC.tl) return;
  e.preventDefault();
  const grip = !!e.target.closest('[data-grip]');
  const [k, j] = clip.dataset.clipAt.split(':').map(Number);
  const tl = SC.tl.timeline, c = tl.tracks[k].clips[j];
  const x0 = e.clientX, y0 = e.clientY, start0 = c.start_ms, len0 = c.len_ms;
  const beatMs = 60000 / tl.bpm;
  const snap = (ms) => SC.snap ? Math.round(ms / beatMs) * beatMs : Math.round(ms / 10) * 10;
  let moved = false, dk = 0;
  clip.setPointerCapture(e.pointerId);
  S.holdRender = true;
  const move = (ev) => {
    const dx = (ev.clientX - x0) / SC.zoom * 1000, dy = ev.clientY - y0;
    if (!moved && Math.abs(ev.clientX - x0) < 4 && Math.abs(dy) < 4) return;
    moved = true;
    if (grip) {
      c.len_ms = Math.max(100, Math.round(snap(start0 + len0 + dx) - start0));
      clip.style.width = Math.max(6, c.len_ms / 1000 * SC.zoom) + 'px';
    } else {
      c.start_ms = Math.max(0, Math.round(snap(start0 + dx)));
      clip.style.left = c.start_ms / 1000 * SC.zoom + 'px';
      dk = Math.max(-k, Math.min(tl.tracks.length - 1 - k, Math.round(dy / TRACK_H)));
      clip.style.transform = `translateY(${dk * TRACK_H}px)`;
    }
  };
  const up = () => {
    clip.removeEventListener('pointermove', move); clip.removeEventListener('pointerup', up); clip.removeEventListener('pointercancel', up);
    S.holdRender = false;
    if (!moved) { SC.tlSel = [k, j]; S.lastKey = ''; return render(); }
    tl.tracks[k].clips.splice(j, 1);
    const to = tl.tracks[k + dk];
    to.clips.push(c); to.clips.sort((x, y) => x.start_ms - y.start_ms);
    SC.tlSel = [k + dk, to.clips.indexOf(c)];
    saveTl();
  };
  clip.addEventListener('pointermove', move); clip.addEventListener('pointerup', up); clip.addEventListener('pointercancel', up);
});
