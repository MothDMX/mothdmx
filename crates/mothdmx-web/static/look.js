// MothDMX Remote: the Lights screen (pick lights, then quick picks, brightness and beam, colour, where they point,
// movement patterns, effects and "Save this look") and making override buttons.
// Loaded after app.js and scenes.js.
'use strict';

const LK = { style: localStorage.getItem('fx.style') || 'Together', fxBpm: +(localStorage.getItem('fx.bpm') || 120), size: localStorage.getItem('lights.size') || 'm' };
const BT = { edit: false, pick: null };

const pinQ = () => (S.pin ? '?pin=' + encodeURIComponent(S.pin) : '');
const art = (name) => `/art/${name}.png`;
// a light's own picture, else a picture of its kind (see the 'error' listener below)
const lightPic = (f) => `<img class="lpic" src="/api/picture/${f.id}${pinQ()}" data-fallback="${art(f.pan_tilt ? 'moving-head' : 'led-par')}" alt="" loading="lazy" draggable="false">`;
document.addEventListener('error', (e) => {
  const img = e.target;
  if (img.tagName === 'IMG' && img.dataset.fallback && img.src.indexOf(img.dataset.fallback) < 0) img.src = img.dataset.fallback;
}, true);

DERIVE.push((s) => {
  for (const f of s.fixtures) f.intText = f.intensity + '%';
  const sel = s.selection;
  if (sel) {
    sel.roleOf = {};
    for (const r of sel.roles) sel.roleOf[r.role] = r;
    for (const r of sel.roles) r.text = r.range ? r.range : Math.round(r.value * 100 / 255) + '%';
  }
  const m = s.moves;
  if (m) {
    m.speedText = (m.round_ms / 1000).toFixed(1) + ' s a round';
    m.sizeText = Math.round(m.size / 255 * 120) + '°';
    m.spreadPct = Math.round(m.spread * 100);
    m.secs = m.round_ms / 1000;
  }
  s.fxBpmText = LK.fxBpm + ' BPM';
  s.fxBpm = LK.fxBpm;
  s.lk = { style: LK.style };
  const fx = s.live_fx;
  for (const f of fx.live) f.text = `${f.name} · ${f.style_name} · ${f.lights} light${f.lights > 1 ? 's' : ''}`;
  s.fxOn = {}; for (const f of fx.live) s.fxOn[f.kind] = true;
  s.bt = { pick: BT.pick };
});

// ------------------------------------------------------------------ the Lights screen
const QUICK = [
  ['off', 'Off', 'quick-off', 'selection.quick.off', 'selection.quick.off_on', 'Turn the light off'],
  ['full', 'Full', 'quick-full', 'selection.quick.full', 'selection.quick.full_on', 'Full brightness, shutter open'],
  ['strobe', 'Strobe', 'quick-strobe', 'selection.quick.strobe', 'selection.quick.strobe_on', 'Flash on and off; tap again to stop'],
  ['white', 'White', 'quick-full', 'selection.quick.white', '', 'Plain white'],
  ['up', 'Point up', 'quick-up', 'selection.quick.moves', '', 'Point straight up (down for hanging lights)'],
  ['circle', 'Circle', 'quick-circle', 'selection.quick.moves', 'selection.quick.circle_on', 'Go round in a circle where it points; tap again to stop'],
  ['sound', 'Sound', 'quick-sound', 'selection.quick.sound', 'selection.quick.sound_on', 'The light\'s own sound-to-light program'],
];

function quickStrip(s) {
  const q = s.selection.quick;
  const tiles = QUICK.filter(([, , , can]) => get(s, can)).map(([what, label, pic, , on, tip]) =>
    `<button class="qtile" data-ui="quick:${what}" ${on ? `data-on="${on}"` : ''} title="${esc(tip)}"><img src="${art(pic)}" alt="" draggable="false"><span>${label}</span></button>`).join('');
  const fog = q.fog ? `<button class="qtile hold" data-hold="programmer/fog|on" title="Hold for fog, let go to stop"><img src="${art('quick-fog')}" alt="" draggable="false"><span>Fog (hold)</span></button>` : '';
  return tiles || fog ? `<div class="qstrip">${tiles}${fog}</div>` : '';
}

function roleSliders(s) {
  const sel = s.selection;
  const rows = sel.roles.filter((r) => r.role !== 'Intensity').map((r) => `<div class="chan" data-cls="over:selection.roleOf.${r.role}.over">
      ${slider(r.name, { val: `selection.roleOf.${r.role}.value`, post: 'programmer/role', extra: { role: r.role } }, `selection.roleOf.${r.role}.text`)}
      <span></span></div>`).join('');
  return rows ? `<details class="chans" open><summary>Beam and more (${sel.roles.length - (sel.roleOf.Intensity ? 1 : 0)})</summary><div style="display:grid;gap:4px">${rows}</div></details>` : '';
}

function patternPic(p) {
  const pts = p.path.map(([x, y]) => `${(x * 40 + 50).toFixed(1)},${(y * 40 + 50).toFixed(1)}`).join(' ');
  return `<svg viewBox="0 0 100 100" aria-hidden="true"><polyline points="${pts} ${pts.split(' ')[0]}" fill="none" stroke="currentColor" stroke-width="6" stroke-linejoin="round" stroke-linecap="round"/></svg>`;
}

function movementCard(s) {
  const m = s.moves;
  const groups = [...new Set(m.patterns.map((p) => p.group))];
  return `<details class="chans" ${LK.openMove ? 'open' : ''} data-remember="openMove"><summary>Movement patterns</summary>
    <div class="row"><b data-text="moves.lights" data-suffix=" moving"></b><span class="spacer"></span>
      <button class="btn" data-act="moves" data-body='{"on":false}' data-cls="on:moves.on">Stop moving</button></div>
    ${groups.map((g) => `<div class="lbl small muted">${esc(g)}</div><div class="pgrid">${m.patterns.filter((p) => p.group === g).map((p) =>
      `<button class="ptile" data-ui="pattern:${p.id}" data-on="moves.pattern=${p.id}" title="${esc(p.name)}">${patternPic(p)}<span>${esc(p.name)}</span>${p.group === 'Mine' ? `<i class="pdel" data-ui="pattern-del:${p.id.slice(1)}" aria-label="Delete ${esc(p.name)}">×</i>` : ''}</button>`).join('')}</div>`).join('')}
    ${slider('How big', { val: 'moves.size', post: 'moves', field: 'size', min: 5 }, 'moves.sizeText')}
    ${slider('How fast', { val: 'moves.secs', post: 'moves', field: 'round_ms', min: 0.5, max: 20, step: 0.1, scale: 1000 }, 'moves.speedText')}
    ${slider('Spread over the lights', { val: 'moves.spreadPct', post: 'moves', field: 'spread', min: 0, max: 100, scale: 0.01 }, 'moves.spreadPct', '%')}
    <div class="row"><div class="seg">${[['Forward', 'Forwards'], ['Backward', 'Backwards'], ['BackAndForth', 'Back and forth']].map(([v, l]) => `<button data-act="moves" data-body='{"dir":"${v}"}' data-on="moves.dir=${v}">${l}</button>`).join('')}</div>
      <button class="chip" data-toggle="moves|moves.mirror|mirror" title="Every other light goes the mirror way">Mirror</button></div>
    <div class="row"><button class="btn" data-ui="bake" title="The movement as a scene you can put in shows">Save the movement as a scene</button>
      <button class="btn" data-ui="draw-pattern" title="Draw a pattern with your finger">Draw your own…</button></div>
    <p class="small muted" style="margin:0">Tap a pattern: the picked heads go round it where they point. Aim them first with the pad above.</p></details>`;
}

function effectsCard(s) {
  const fx = s.live_fx;
  return `<details class="chans" ${LK.openFx ? 'open' : ''} data-remember="openFx"><summary>Effects</summary>
    <div class="lbl small muted">How the lights take turns</div>
    <div class="chips">${fx.styles.map((st) => `<button class="chip" data-ui="fx-style:${st.id}" data-on="lk.style=${st.id}">${esc(st.name)}</button>`).join('')}</div>
    ${slider('Speed', { val: 'fxBpm', min: 20, max: 300, cls: 'warm', local: 'fx-bpm' }, 'fxBpmText')}
    <div class="chips">${fx.kinds.map((k) => `<button class="chip" data-ui="fx:${k.id}" data-on="fxOn.${k.id}" title="Start ${esc(k.name.toLowerCase())} on the picked lights">${esc(k.name)}</button>`).join('')}</div>
    ${fx.live.length ? `<div class="lbl small muted">Playing now</div>${fx.live.map((f) => `<div class="fx-row"><span data-text="live_fx.live.${f.n}.text"></span>
        ${range({ val: `live_fx.live.${f.n}.bpm`, post: `fx/${f.n}`, field: 'bpm', min: 20, max: 300, label: 'Speed of ' + f.name })}
        <button class="chip" data-toggle="fx/${f.n}|live_fx.live.${f.n}.reverse|reverse">Other way</button>
        <button class="chip" data-act="fx/stop" data-body='${esc(JSON.stringify({ kind: f.kind }))}' aria-label="Stop ${esc(f.name)}">Stop</button></div>`).join('')}` : ''}
    <p class="small muted" style="margin:0">Pick the lights, how they take turns and the speed, then tap an effect. Save this look keeps it in the scene.</p></details>`;
}

function saveCard(s) {
  const scenes = s.scenes.filter((q) => !q.button);
  return `<div class="save-look"><h2>Save this look</h2>
    <div class="btns"><button class="btn primary" data-ui="scene-new">As a new scene</button>
      ${scenes.length ? `<select data-ui-select="add-step" aria-label="Add as a step to a scene"><option value="">As a step of…</option>${scenes.map((q) => `<option value="${q.i}">${esc(q.name)}</option>`).join('')}</select>` : ''}
      <button class="btn" data-ui="into-button">Into a button…</button></div>
    <div class="btns"><button class="btn" data-act="release/selected" title="The picked lights go back to what plays">Undo my changes</button><button class="btn" data-act="locate">Locate</button></div>
    <details class="chans"><summary class="small">More</summary><div class="btns">
      <button class="btn" data-act="programmer/copy" title="The first picked light's channel values">Copy channels</button>
      <button class="btn" data-act="programmer/paste" title="Onto the picked lights of the same kind">Paste channels</button>
      <button class="btn" data-act="favorite/save" title="What the lights show now: the Favorite button puts it out again">Save as Favorite</button>
      <button class="btn" data-ui="startup-save" title="What you set becomes what the lights show when nothing plays">Save as startup values</button></div></details></div>`;
}

VIEWS.fix = {
  key: (s) => JSON.stringify([new Set(s.fixtures.filter((f) => f.selected).map((f) => f.type)).size,s.fixtures.map((f) => [f.id, f.label, f.universe, f.address, f.pan_tilt]), s.groups.map((g) => g.name), LK.size,
    s.selection && [s.selection.id, s.selection.type, s.selection.channels.map((c) => c.name), s.selection.colors.map((w) => w.slots.length), s.selection.gobos.map((w) => w.slots.length), s.selection.macros.length,
      s.selection.roles.map((r) => r.role), s.selection.quick.off, s.selection.quick.full, s.selection.quick.strobe, s.selection.quick.moves, s.selection.quick.sound, s.selection.quick.fog, s.selection.quick.white,
      s.fixtures.some((f) => f.selected && f.pan_tilt), s.fixtures.some((f) => f.selected && (f.rgb || f.cmy)), s.live_fx.live.map((f) => f.kind), s.moves.patterns.length],
    s.scenes.filter((q) => !q.button).map((q) => q.name)]),
  html: (s) => {
    const tiles = s.fixtures.map((f) => `<button class="fx lcard" data-ui="fxsel:${f.id}" data-on="fx.${f.id}.selected" aria-label="${esc(f.label)}">
        <span class="lglow" data-c="fx.${f.id}.color">${lightPic(f)}</span><span class="name">${esc(f.label)}</span>
        <span class="meta">U${f.universe}·${String(f.address).padStart(3, '0')}</span>
        <span class="ibar"><i data-wpct="fx.${f.id}.intensity"></i></span></button>`).join('');
    const sel = s.selection;
    let side = `<div class="empty">Tap lights to pick them (tap again to leave one out). Then set brightness, colour, where they point, effects and movement here, and save the look as a scene or a button.</div>`;
    if (sel) {
      const anyPT = s.fixtures.some((f) => f.selected && f.pan_tilt);
      const anyCol = s.fixtures.some((f) => f.selected && (f.rgb || f.cmy));
      const ii = sel.intensityIndex;
      const types = new Set(s.fixtures.filter((f) => f.selected).map((f) => f.type));
      side = `<div class="card-head"><h2>${types.size > 1 ? `<span data-text="selection.count"></span> lights · ${types.size} kinds` : `<span data-text="selection.count"></span> × ${esc(sel.type)}`}</h2><button class="chip" data-act="select" data-body='{"mode":"none"}'>Clear</button></div>
        ${quickStrip(s)}
        ${ii != null ? slider('Brightness', { val: `selection.channels.${ii}.value`, post: 'programmer/channel', extra: { channel: ii }, cls: 'big' }, `selection.channels.${ii}.value`) : ''}
        ${anyCol || sel.colors.length ? `<div class="slider"><div class="lbl"><span>Colour</span></div>
          <div class="swatches">${PRESETS.map((c) => `<button class="swatch" style="background:${c}" data-act="programmer/pick" data-body='{"hex":"${c}"}' aria-label="Colour ${c}"></button>`).join('')}</div>
          ${anyCol ? '<div class="xy hs" data-xy="color" aria-label="Hue and saturation"></div>' : ''}
          ${sel.colors.map((w, wi) => `<div class="lbl small muted">Colour wheel${sel.colors.length > 1 ? ' ' + (wi + 1) : ''} <button class="chip" data-ui="wheel-edit:color:${wi}">Edit the colours</button></div><div class="chips">${w.slots.map((sl) => `<button class="chip" data-act="programmer/wheel" data-body='{"kind":"color","wheel":${wi},"value":${sl.value}}' data-on="selection.colors.${wi}.value=${sl.value}">${sl.rgb ? `<span class="sw" style="background:${sl.rgbs && sl.rgbs.length > 1 ? `linear-gradient(90deg,${sl.rgbs.map((c, i, a) => `${c} ${100 * i / a.length}% ${100 * (i + 1) / a.length}%`).join(',')})` : sl.rgb}"></span>` : ''}${esc(sl.label)}</button>`).join('')}</div>`).join('')}</div>` : ''}
        ${anyPT ? `<div class="slider"><div class="lbl"><span>Where they point</span><button class="chip" data-ui="quick:up">Point up</button></div>
          <div class="xy" data-xy="pantilt" aria-label="Pan and tilt"><span class="dot" data-x255="selection.pan" data-y255="selection.tilt"></span></div></div>` : ''}
        ${roleSliders(s)}
        ${sel.gobos.map((w, wi) => `<div class="slider"><div class="lbl"><span>Gobos${sel.gobos.length > 1 ? ' (wheel ' + (wi + 1) + ')' : ''}</span><button class="chip" data-ui="wheel-edit:gobo:${wi}">Edit the names</button></div><div class="chips">${w.slots.map((sl) => `<button class="chip" data-act="programmer/wheel" data-body='{"kind":"gobo","wheel":${wi},"value":${sl.value}}' data-on="selection.gobos.${wi}.value=${sl.value}">${esc(sl.label)}</button>`).join('')}</div></div>`).join('')}
        ${sel.macros.length ? `<div class="slider"><div class="lbl"><span>Macros</span></div><div class="chips">${sel.macros.map((m) => `<button class="chip" data-act="programmer/macro" data-body='{"i":${m.i}}'>${esc(m.label)}</button>`).join('')}</div></div>` : ''}
        ${effectsCard(s)}
        ${anyPT ? movementCard(s) : ''}
        <details class="chans"><summary>All channels (${sel.channels.length})</summary><div style="display:grid;gap:4px">
          ${sel.channels.map((c) => `<div class="chan" data-cls="over:selection.channels.${c.index}.overridden">
            ${slider(`${c.index + 1} · ${c.name}`, { val: `selection.channels.${c.index}.value`, post: 'programmer/channel', extra: { channel: c.index } }, `selection.channels.${c.index}.value`)}
            <button class="rel" data-act="programmer/release" data-body='{"channel":${c.index}}' title="Let go of this channel" aria-label="Let go of ${esc(c.name)}">×</button></div>`).join('')}
        </div></details>
        ${saveCard(s)}`;
    }
    return `<div class="view-head"><h1>Lights</h1><div class="row">
        <button class="chip" data-act="select" data-body='{"mode":"all"}'>All</button><button class="chip" data-act="select" data-body='{"mode":"none"}'>None</button>
        <button class="chip" data-act="select" data-body='{"mode":"invert"}' title="The others">Swap</button>
        <button class="chip" data-act="select" data-body='{"mode":"odd"}'>Odd</button><button class="chip" data-act="select" data-body='{"mode":"even"}'>Even</button>
        <button class="chip" data-act="select" data-body='{"mode":"prev"}' aria-label="Previous light">◀</button><button class="chip" data-act="select" data-body='{"mode":"next"}' aria-label="Next light">▶</button>
        <div class="seg">${[['s', 'S'], ['m', 'M'], ['l', 'L']].map(([k, l]) => `<button class="${LK.size === k ? 'on' : ''}" data-ui="lsize:${k}" aria-label="Card size ${l}">${l}</button>`).join('')}</div></div></div>
      <div class="row groups-row">${s.groups.map((g) => `<span class="grp"><button class="chip" data-act="groups/${g.i}/select">${esc(g.name)}</button><button class="chip more-chip" data-ui="group-menu:${g.i}" aria-label="More for ${esc(g.name)}">⋯</button></span>`).join('')}
        <button class="chip" data-ui="group-new" title="A group of the picked lights">+ Group</button></div>
      <div class="two"><div>${s.fixtures.length ? `<div class="fx-grid size-${LK.size}">${tiles}</div>` : '<div class="empty">No lights yet. Add them in <b>Setup → Add lights</b>.</div>'}</div>
      <aside class="side card">${side}</aside></div>`;
  },
};

LOCAL['fx-bpm'] = (v) => {
  LK.fxBpm = v; localStorage.setItem('fx.bpm', v);
  if (S.state) { S.state.fxBpm = v; S.state.fxBpmText = v + ' BPM'; patch(document, S.state); }
};
UI['lsize'] = (a) => { LK.size = a; localStorage.setItem('lights.size', a); S.lastKey = ''; render(); };
UI['quick'] = (what) => {
  if (what === 'circle') {
    const m = S.state.moves;
    if (m.on && m.pattern === 'b1') post('moves', { on: false }); else post('moves', { pattern: 'b1', on: true });
    return;
  }
  post('programmer/quick', { what });
};
UI['pattern'] = (id) => post('moves', { pattern: id, on: true });
UI['bake'] = async () => {
  const name = await askName('Save the movement as a scene', '', 'Scene name (leave empty for the pattern\'s name)');
  const r = await call('moves/bake', name ? { name } : {});
  if (r) toast('Saved as a scene: it moves in shows too');
};
UI['fx-style'] = (id) => {
  LK.style = id; localStorage.setItem('fx.style', id);
  S.lastKey = ''; render();
};
UI['fx'] = (kind) => {
  if (S.state.fxOn[kind]) return post('fx/stop', { kind });
  post('fx', { kind, style: LK.style, bpm: LK.fxBpm });
};
UI['group-new'] = async () => {
  if (!S.state.selection) return toast('Pick the lights for the group first');
  const name = await askName('A group of the picked lights', '', 'Group name');
  if (name) post('groups/new', { name });
};
UI['group-menu'] = async (a) => {
  const g = S.state.groups[+a]; if (!g) return;
  const v = await menu(g.name, [['Pick its lights', 'pick', 'primary'], ['Make it the picked lights', 'set'], ['Rename', 'rename'], ['Delete…', 'delete', 'danger']]);
  if (v === 'pick') post(`groups/${g.i}/select`);
  if (v === 'set') post(`groups/${g.i}/set`);
  if (v === 'rename') { const n = await askName('Rename the group', g.name); if (n) post(`groups/${g.i}/rename`, { name: n }); }
  if (v === 'delete' && await confirmIt(`Delete the group “${g.name}”?`, 'Its lights stay.')) post(`groups/${g.i}/delete`);
};
UI['into-button'] = async () => {
  const s = S.state;
  const used = new Map(s.buttons.map((b) => [b.i, b.label]));
  const opts = Array.from({ length: 180 }, (_, i) => `<option value="${i}">${i + 1}${used.has(i) ? ' · ' + esc(used.get(i)) + ' (replace)' : ''}</option>`);
  const r = await dialog({
    title: 'Record the look into a button', text: 'The button puts this look on top of whatever plays.',
    html: `<label class="small">Button <select id="dlg-btn">${opts.join('')}</select></label>`,
    input: { placeholder: 'Button name' },
    read: (d) => ({ button: +$('#dlg-btn', d).value }),
    buttons: [{ label: 'Cancel', value: null }, { label: 'Record', value: true, kind: 'primary' }],
  });
  if (!r) return;
  if (await call(`buttons/${r.button}/record`, r.text ? { name: r.text } : {})) toast(`Recorded into button ${r.button + 1}`);
};
// (the select starts on the first empty button)
new MutationObserver(() => {
  const el = $('#dlg-btn');
  if (el && !el.dataset.set) {
    el.dataset.set = '1';
    const used = new Set(S.state.buttons.map((b) => b.i));
    el.value = String(Array.from({ length: 180 }, (_, i) => i).find((i) => !used.has(i)) ?? 0);
  }
}).observe(document.getElementById('dialog'), { childList: true });

document.addEventListener('change', async (e) => {
  const el = e.target;
  if (el.dataset.uiSelect === 'add-step' && el.value !== '') {
    const q = +el.value; el.value = '';
    if (await call(`scenes/${q}/steps/add`)) toast(`Added as a step of “${S.state.scenes[q].name}”`);
  }
});
document.addEventListener('toggle', (e) => {
  const d = e.target;
  if (d.dataset && d.dataset.remember) LK[d.dataset.remember] = d.open;
}, true);

// ------------------------------------------------------------------ Buttons: make and edit them here too
const padsHtml = VIEWS.pads.html, padsKey = VIEWS.pads.key;
VIEWS.pads.key = (s) => padsKey(s) + JSON.stringify([BT.edit, BT.pick, s.buttons.map((b) => [b.i, b.colours]), s.scenes.filter((q) => !q.button).map((q) => q.name), s.touch.map((t) => t.button)]);
VIEWS.pads.html = (s) => {
  let html = padsHtml(s);
  // the look of each button as dots
  for (const b of s.buttons) {
    if (!b.colours.length) continue;
    const re = new RegExp(`(data-on="btn\\.${b.i}\\.active">)`);
    html = html.replace(re, `$1<span class="pad-dots">${b.colours.slice(0, 12).map((c) => `<i style="--c:${esc(c === '#000000' ? '#263045' : c)}"></i>`).join('')}</span>`);
  }
  const head = `<div class="row" style="margin-bottom:10px"><button class="btn ${BT.edit ? 'on' : ''}" data-ui="bt-edit">${BT.edit ? 'Done editing' : 'Make & edit buttons'}</button>
    <button class="btn" data-act="buttons/release-all">Let go of all buttons</button>
    ${BT.edit ? '<span class="small muted">Tap a button to change it, or an empty one to make it.</span>' : ''}</div>`;
  html = html.replace('<div class="pads">', head + `<div class="pads ${BT.edit ? 'editing' : ''}">`);
  if (BT.edit) {
    // every pad opens the editor instead of playing
    html = html.replace(/<button class="pad[^"]*"[^>]*?data-on="btn\.(\d+)\.active">/g, (m, i) => `<button class="pad ${BT.pick === +i ? 'picked' : ''}" data-ui="bt-pick:${i}">`);
    html = html.replace(/<div class="pad empty-pad"[^>]*>(\d+)<\/div>/g, (m, n) => `<button class="pad empty-pad ${BT.pick === +n - 1 ? 'picked' : ''}" data-ui="bt-pick:${+n - 1}">+ ${n}</button>`);
    if (BT.pick != null) html = html.replace('<p class="small muted">Flash', buttonEditor(s, BT.pick) + '<p class="small muted">Flash');
  }
  return html;
};

function buttonEditor(s, i) {
  const b = s.btn[i] || { label: '', flash: false, solo: false, scene: null };
  const own = b.scene != null && s.scenes[b.scene] && s.scenes[b.scene].button;
  const onSet = s.touch.some((t) => t.button === i);
  return `<section class="card bt-editor"><div class="card-head"><h2>Button ${i + 1}</h2><button class="chip" data-ui="bt-pick:-1">Close</button></div>
    <div class="row"><input type="text" id="bt-name" maxlength="80" placeholder="Name" value="${esc(b.label)}" aria-label="Button name"><button class="btn" data-ui="bt-rename">Rename</button></div>
    <div class="row"><div class="seg"><button data-act="buttons/${i}/edit" data-body='{"flash":false}' class="${b.flash ? '' : 'on'}">Tap on / off</button><button data-act="buttons/${i}/edit" data-body='{"flash":true}' class="${b.flash ? 'on' : ''}">Only while held</button></div>
      <button class="chip ${b.solo ? 'on' : ''}" data-act="buttons/${i}/edit" data-body='${JSON.stringify({ solo: !b.solo })}' title="Lets go of the other buttons when it comes on">Lets go of the others</button></div>
    <div class="row"><button class="btn primary" data-ui="bt-record:${i}">Record the look on the lights</button>
      <select data-ui-select="bt-scene" data-i="${i}" aria-label="Or play a scene"><option value="">Or play a scene…</option>${s.scenes.filter((q) => !q.button).map((q) => `<option value="${q.i}" ${b.scene === q.i ? 'selected' : ''}>${esc(q.name)}</option>`).join('')}</select></div>
    <div class="small muted">${b.scene == null ? 'Empty: set a look in Lights, then Record.' : own ? 'Plays its own recorded look.' : 'Plays the scene “' + esc((s.scenes[b.scene] || {}).name || '') + '”.'}</div>
    <div class="row"><button class="btn" data-act="buttons/${i}/touch">${onSet ? 'Take off My set' : 'Put on My set'}</button>
      ${b.scene != null || b.label ? `<button class="btn danger" data-ui="bt-clear:${i}">Clear the button</button>` : ''}</div></section>`;
}

UI['bt-edit'] = () => { BT.edit = !BT.edit; BT.pick = null; S.lastKey = ''; render(); };
UI['bt-pick'] = (a) => { BT.pick = +a < 0 ? null : +a; S.lastKey = ''; render(); };
UI['bt-rename'] = () => { if (BT.pick != null) post(`buttons/${BT.pick}/edit`, { label: $('#bt-name').value }); };
UI['bt-record'] = async (a) => {
  const name = $('#bt-name') ? $('#bt-name').value.trim() : '';
  if (await call(`buttons/${a}/record`, name ? { name } : {})) toast(`Recorded into button ${+a + 1}`);
};
UI['bt-clear'] = async (a) => { if (await confirmIt(`Clear button ${+a + 1}?`, 'Its own recorded look goes with it.', 'Clear')) post(`buttons/${a}/clear`); };
document.addEventListener('change', (e) => {
  const el = e.target;
  if (el.dataset.uiSelect === 'bt-scene' && el.value !== '') post(`buttons/${el.dataset.i}/edit`, { scene: +el.value });
});

UI['startup-save'] = async () => { if (await confirmIt('Save as startup values?', 'What you set on the lights becomes what each kind of light shows when nothing plays.', 'Save')) post('startup/save'); };

// draw a movement pattern with a finger: the points, then a name
UI['draw-pattern'] = async () => {
  let pts = [];
  const r = await dialog({
    title: 'Draw a movement', text: 'Draw the path the beams should follow, in one go. The middle is where the heads point now.',
    html: '<canvas id="draw-pad" class="draw-pad" width="300" height="300"></canvas><label class="toggle-row small"><span>Back to the start (a loop)</span><input type="checkbox" id="draw-closed" checked></label><label class="toggle-row small"><span>Round the corners</span><input type="checkbox" id="draw-smooth" checked></label>',
    input: { placeholder: 'Name' },
    read: (d) => ({ closed: $('#draw-closed', d).checked, smooth: $('#draw-smooth', d).checked }),
    buttons: [{ label: 'Cancel', value: null }, { label: 'Clear', value: 'clear' }, { label: 'Save the pattern', value: 'save', kind: 'primary' }],
  });
  if (r && r.value === 'save') {
    pts = DRAW.pts;
    if (pts.length < 2) return toast('Draw a line first');
    const got = await call('moves/pattern', { name: r.text, points: pts, closed: r.closed, smooth: r.smooth });
    if (got) { toast('Saved: tap it under “Mine” to use it'); }
  } else if (r && r.value === 'clear') UI['draw-pattern']();
};
const DRAW = { pts: [] };
new MutationObserver(() => {
  const cv = $('#draw-pad');
  if (!cv || cv.dataset.on) return;
  cv.dataset.on = '1';
  DRAW.pts = [];
  const g = cv.getContext('2d');
  const grid = () => {
    g.clearRect(0, 0, 300, 300); g.strokeStyle = '#2a333c'; g.lineWidth = 1;
    g.beginPath(); g.arc(150, 150, 140, 0, Math.PI * 2); g.moveTo(150, 0); g.lineTo(150, 300); g.moveTo(0, 150); g.lineTo(300, 150); g.stroke();
  };
  grid();
  cv.addEventListener('pointerdown', (e) => {
    e.preventDefault(); cv.setPointerCapture(e.pointerId); grid(); DRAW.pts = [];
    const at = (ev) => { const b = cv.getBoundingClientRect(); return [(ev.clientX - b.left) / b.width * 300, (ev.clientY - b.top) / b.height * 300]; };
    let last = at(e); DRAW.pts.push(last);
    g.strokeStyle = '#2ba8d8'; g.lineWidth = 4; g.lineCap = 'round';
    const mv = (ev) => { const p = at(ev); g.beginPath(); g.moveTo(last[0], last[1]); g.lineTo(p[0], p[1]); g.stroke(); last = p; DRAW.pts.push(p); };
    const up = () => { cv.removeEventListener('pointermove', mv); cv.removeEventListener('pointerup', up); };
    cv.addEventListener('pointermove', mv); cv.addEventListener('pointerup', up);
  });
}).observe(document.getElementById('dialog'), { childList: true });
UI['pattern-del'] = async (n, b, t, e) => {
  e.stopPropagation();
  if (await confirmIt('Delete this pattern?', 'Scenes already saved with it keep moving.')) post(`moves/pattern/${n}/delete`);
};

// a wheel's slots: their names (and colours for a colour wheel), for every light of the picked kind
UI['wheel-edit'] = async (kind, wi) => {
  const sel = S.state.selection; if (!sel) return;
  const w = (kind === 'gobo' ? sel.gobos : sel.colors)[+wi]; if (!w) return;
  const rows = w.slots.map((sl, k) => `<div class="row wheel-row"><span class="badge">${sl.value}</span>
      <input type="text" maxlength="40" value="${esc(sl.label)}" data-ws="${k}" aria-label="Slot name">
      ${kind === 'color' ? `<input type="color" value="${esc(sl.rgb || '#ffffff')}" data-wc="${k}" aria-label="Its colour">` : ''}</div>`).join('');
  const r = await dialog({
    title: kind === 'gobo' ? 'The gobos\' names' : 'The wheel\'s colours', text: 'For every light of this kind in the location (your own fixtures keep it in their file too). Gobo pictures: the desktop\'s Colours / Gobos window.',
    html: `<div class="wheel-rows">${rows}</div>`,
    read: (d) => ({ names: [...d.querySelectorAll('[data-ws]')].map((x) => x.value.trim()), colours: [...d.querySelectorAll('[data-wc]')].map((x) => x.value) }),
    buttons: [{ label: 'Cancel', value: null }, { label: 'Save', value: true, kind: 'primary' }],
  });
  if (!r) return;
  for (let k = 0; k < w.slots.length; k++) {
    const sl = w.slots[k], body = { kind, wheel: +wi, slot: k };
    if (r.names[k] && r.names[k] !== sl.label) body.label = r.names[k];
    if (kind === 'color' && r.colours[k] && r.colours[k] !== (sl.rgb || '#ffffff')) body.colour = r.colours[k];
    if (body.label || body.colour) await call('wheel/slot', body);
  }
  toast('Saved');
};
