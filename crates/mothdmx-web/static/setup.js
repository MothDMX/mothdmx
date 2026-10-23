// MothDMX Remote: setting up. The location (open, save, new), your lights (addresses, options, remove), adding
// lights from the fixture library, the DMX output and a few settings. Loaded last.
'use strict';

const SU = { lib: null, libLoading: false, q: '', brand: null, pick: null, light: null, out: null, outKind: null, list: null };

DERIVE.push((s) => {
  const l = s.location;
  s.locText = l ? (l.name ? `“${l.name}”` : 'A new location (not saved yet)') + (l.unsaved ? ' · changes not saved' : l.saved_before ? ' · saved' : '') : '';
  // lights that share DMX channels
  const used = new Map();
  for (const f of s.fixtures) for (let c = 0; c < Math.max(1, f.channels); c++) {
    const k = f.universe * 1000 + f.address + c;
    if (!used.has(k)) used.set(k, []);
    used.get(k).push(f.id);
  }
  s.clash = {};
  for (const ids of used.values()) if (ids.length > 1) for (const id of ids) s.clash[id] = (s.clash[id] || new Set()), ids.forEach((x) => x !== id && s.clash[id].add(x));
});

// the PC is asked about unsaved changes through the remote: save first, don't save, or stop
async function switchLocation(path, body) {
  let r = await call(path, body);
  if (r && r.unsaved) {
    const l = S.state.location;
    const v = await dialog({
      title: `Save the changes to ${l.name ? '“' + l.name + '”' : 'this location'} first?`, text: 'Scenes, shows, buttons or lights changed since it was saved. If you don\'t save, those changes are lost.',
      buttons: [{ label: 'Cancel', value: null }, { label: 'Don\'t save', value: 'discard' }, { label: 'Save', value: 'save', kind: 'primary' }],
    });
    if (!v) return null;
    r = await call(path, { ...body, unsaved: v });
  }
  if (r && r.ok) { SU.list = null; SU.light = null; S.lastKey = ''; render(); }
  return r;
}

const IFACES = [
  ['OpenDmx', 'Enttec Open DMX USB', 'iface-usb', 'The usual USB to DMX cable'],
  ['EnttecPro', 'Enttec DMX USB Pro', 'iface-pro', 'A USB box with its own timing'],
  ['ArtNet', 'Art-Net (network)', 'iface-network', 'A network node or a light on the network'],
  ['Sacn', 'sACN (network)', 'iface-network', 'Streaming ACN to a network node'],
  ['Virtual', 'No interface', 'iface-virtual', 'Only on screen: nothing goes to the lights'],
];
const kindOf = (cur) => (cur && cur.kind) || 'Virtual';

function dip(addr) {
  return `<div class="dip" aria-label="DIP switches for address ${addr}">${[1, 2, 4, 8, 16, 32, 64, 128, 256].map((v, i) =>
    `<span class="${addr & v ? 'up' : ''}"><i></i><small>${i + 1}</small></span>`).join('')}</div>`;
}

function lightEditor(s, f) {
  const clash = s.clash[f.id];
  const last = 513 - Math.max(1, f.channels);
  const o = f.options || {};
  const sw2 = (k, label) => `<div class="toggle-row"><span>${label}</span><button class="switch ${o[k] ? 'on' : ''}" data-act="fixtures/${f.id}" data-body='${JSON.stringify({ [k]: !o[k] })}' aria-label="${esc(label)}"></button></div>`;
  return `<section class="card editing"><div class="card-head"><h2>${esc(f.label)}</h2><button class="chip" data-ui="su-light:-1">Close</button></div>
    <div class="small muted">${esc(f.type)} · ${f.channels} channel${f.channels === 1 ? '' : 's'}</div>
    <div class="row"><input type="text" id="su-label" maxlength="80" value="${esc(f.label)}" aria-label="Name"><button class="btn" data-ui="su-rename:${f.id}">Rename</button></div>
    <div class="row"><label class="small">DMX start address <input type="number" id="su-addr" min="1" max="${last}" value="${f.address}"></label>
      ${s.universes > 1 ? `<label class="small">Universe <input type="number" id="su-uni" min="1" max="${s.universes}" value="${f.universe}"></label>` : ''}
      <button class="btn primary" data-ui="su-addr:${f.id}">Set</button></div>
    <div class="small">It uses channels ${f.address}–${f.address + Math.max(1, f.channels) - 1}${s.universes > 1 ? ' of universe ' + f.universe : ''}.</div>
    ${clash ? `<div class="warn">It shares channels with ${[...clash].map((id) => esc((s.fx[id] || {}).label || '?')).join(', ')}: give it a free address so each light does its own thing.</div>` : ''}
    <div class="small"><b>On the light itself:</b> set its DMX address to ${f.address} (A${String(f.address).padStart(3, '0')} or d${String(f.address).padStart(3, '0')} on its display). With DIP switches, like this:</div>
    ${dip(f.address)}
    ${sw2('ignore_master', 'Ignores the master fader')}
    ${sw2('ignore_blackout', 'Stays on during a blackout')}
    ${f.pan_tilt ? sw2('invert_pan', 'Pan the other way') + sw2('invert_tilt', 'Tilt the other way') + sw2('swap_pan_tilt', 'Swap pan and tilt') : ''}
    ${sw2('disabled', 'Switched off (nothing is sent to it)')}
    <div class="row"><button class="btn" data-ui="su-copy:${f.id}">Add another one like it</button><button class="btn danger" data-ui="su-remove:${f.id}">Remove this light</button></div>
  </section>`;
}

function libraryCard(s) {
  if (!SU.lib) return `<section class="card"><h2>Add lights</h2>
    <p class="small muted" style="margin:0">Find your light in the fixture library (your own fixtures first).</p>
    <div class="row"><button class="btn primary" data-ui="su-lib" ${SU.libLoading ? 'disabled' : ''}>${SU.libLoading ? 'Opening the library…' : 'Open the fixture library'}</button><button class="btn" data-ui="mk-open:">Make a fixture</button></div></section>`;
  const q = SU.q.trim().toLowerCase();
  const all = SU.lib.fixtures;
  const brands = [];
  const seen = new Map();
  for (const d of all) {
    const b = d.mine ? 'My own fixtures' : (d.brand || 'Other');
    if (!seen.has(b)) { seen.set(b, []); brands.push(b); }
    seen.get(b).push(d);
  }
  brands.sort((a, b) => (a === 'My own fixtures' ? -1 : b === 'My own fixtures' ? 1 : a.localeCompare(b)));
  let body;
  if (q) {
    const hits = all.filter((d) => (d.brand + ' ' + d.model).toLowerCase().includes(q)).slice(0, 80);
    body = hits.length ? `<div class="lib-list">${hits.map(libRow).join('')}</div>` : '<div class="empty">Nothing found. Try the brand or part of the model name.</div>';
  } else if (SU.brand && seen.has(SU.brand)) {
    body = `<button class="chip" data-ui="su-brand:">← All brands</button><div class="lib-list">${seen.get(SU.brand).map(libRow).join('')}</div>`;
  } else {
    body = `<div class="chips">${brands.map((b) => `<button class="chip" data-ui="su-brand:${esc(b)}">${esc(b)} · ${seen.get(b).length}</button>`).join('')}</div>`;
  }
  const p = SU.pick != null ? all[SU.pick] : null;
  return `<section class="card"><div class="card-head"><h2>Add lights</h2><span class="small muted">${all.length} in the library</span></div>
    <input type="text" id="su-q" placeholder="Search: brand or model" value="${esc(SU.q)}" aria-label="Search the library">
    <div class="row small"><span class="muted">Not in the library?</span><button class="chip" data-ui="mk-open:">Make a fixture</button></div>
    ${p ? `<div class="pick-card"><b>${esc(p.name)}</b><span class="small muted">${p.channels} channels${p.moves ? ' · moves' : ''}${p.rgb ? ' · colour mixing' : ''}</span>
      <div class="row"><label class="small">How many <input type="number" id="su-count" min="1" max="64" value="1"></label>
        ${s.universes > 1 ? `<label class="small">Universe <input type="number" id="su-auni" min="1" max="${s.universes}" value="1"></label>` : ''}
        <label class="small">Start address <input type="number" id="su-aaddr" min="1" max="512" placeholder="next free"></label></div>
      <div class="toggle-row"><span>Make a group of them</span><button class="switch" id="su-group" data-ui="su-group" aria-label="Make a group of them"></button></div>
      <div class="row"><button class="btn primary" data-ui="su-add">Add to my lights</button><button class="btn" data-ui="mk-open:${p.i}">${p.mine ? 'Change it' : 'Make my own from it'}</button><button class="btn" data-ui="su-pick:-1">Cancel</button></div></div>` : ''}
    ${body}</section>`;
}
const libRow = (d) => `<button class="lib-row ${SU.pick === d.i ? 'on' : ''}" data-ui="su-pick:${d.i}"><b>${esc(d.model || d.name)}</b><span class="small muted">${esc(d.mine ? 'mine' : d.brand)} · ${d.channels} ch</span></button>`;

function outputCard(s) {
  const o = SU.out;
  if (!o) return `<section class="card"><h2>DMX output</h2><div class="small">Now: <b data-text="output.name"></b></div><button class="btn" data-ui="su-out">Change the interface</button></section>`;
  const kind = SU.outKind || kindOf(o.current);
  const cur = kindOf(o.current) === kind ? o.current : {};
  const field = (id, label, v, ph) => `<label class="small">${label} <input type="text" id="${id}" value="${esc(v ?? '')}" placeholder="${esc(ph || '')}"></label>`;
  let fields = '';
  if (kind === 'OpenDmx') fields = field('su-dev', 'Device (empty: the first one plugged in)', cur.device, 'first USB device');
  if (kind === 'EnttecPro') fields = `<label class="small">Port <select id="su-dev">${o.ports.map((p) => `<option ${p === cur.port ? 'selected' : ''}>${esc(p)}</option>`).join('') || '<option value="">no ports found</option>'}</select></label>`;
  if (kind === 'ArtNet') fields = field('su-ip', 'Send to (IP address)', cur.target || '2.255.255.255') + field('su-uni', 'Universe (0-32767)', cur.universe != null ? (cur.net * 256 + cur.subnet * 16 + cur.universe) : 0);
  if (kind === 'Sacn') fields = field('su-uni', 'Universe (1-63999)', cur.universe || 1) + field('su-ip', 'Send to one address (empty: multicast)', cur.unicast || '');
  return `<section class="card"><div class="card-head"><h2>DMX output</h2><button class="chip" data-ui="su-out-close">Close</button></div>
    <div class="small">Now: <b data-text="output.name"></b> · <span data-text="output.frames"></span> frames sent</div>
    <div class="iface-grid">${IFACES.map(([k, name, pic, tip]) => `<button class="qtile ${k === kind ? 'on' : ''}" data-ui="su-kind:${k}" title="${esc(tip)}"><img src="/art/${pic}.png" alt=""><span>${esc(name)}</span></button>`).join('')}</div>
    ${kind === 'OpenDmx' ? '<p class="small muted" style="margin:0">No interface yet? An Enttec Open DMX USB and a 5-pin to 3-pin DMX adapter is the simplest way to start.</p>' : ''}
    <div class="row">${fields}</div>
    <button class="btn primary" data-ui="su-out-use">Use this interface</button></section>`;
}

function shareCard(s) {
  const chk = (k, label, on) => `<label class="toggle-row small"><span>${label}</span><input type="checkbox" id="sh-${k}" ${on ? 'checked' : ''}></label>`;
  return `<section class="card"><h2>Share my setup</h2>
    <p class="small muted" style="margin:0">A file with your lights and looks for a friend (or another computer). Nothing private goes in: no AI keys, PIN, interface or microphone.</p>
    <input type="text" id="sh-name" maxlength="80" placeholder="Name (e.g. Sam's garage party)" value="${esc((s.location && s.location.name) || '')}" aria-label="Name">
    <input type="text" id="sh-note" maxlength="200" placeholder="A line about it (4 heads over the decks, PARs on the walls)" aria-label="Note">
    ${chk('looks', 'Scenes, shows, buttons and moves', true)}${chk('autodj', 'The Auto DJ\'s style and what it learned', true)}${chk('songs', 'Looks loved in songs (song names)', false)}${chk('gobos', 'Gobo pictures made with AI', true)}
    <div class="row"><button class="btn primary" data-ui="sh-make">Make the file</button>
      <label class="btn">Open a shared setup…<input type="file" id="sh-file" accept=".mothsetup" hidden></label></div></section>`;
}

// ------------------------------------------------------------------ Update: a new version from GitHub
const UP = { info: null, infoFor: null, from: null };

DERIVE.push((s) => {
  const u = s.update;
  if (!u) return;
  const mb = (b) => (b / 1e6).toFixed(1);
  u.frac = u.total ? Math.min(1, u.got / u.total) : 0;
  u.text = u.phase === 'fetching' ? (u.total && u.got >= u.total ? 'Putting the new version in place…' : `Fetching the new version: ${mb(u.got)} of ${mb(u.total)} MB`) : '';
  // back after an update: say what this is now
  if (UP.from && u.built_from && u.built_from !== UP.from) { toast(`MothDMX is updated: this is ${u.built_from}`); UP.from = null; UP.info = null; }
});

function updateCard(s) {
  const u = s.update;
  if (!u) return '';
  const f = u.found;
  // the list of changes comes with GET /api/update, once per version found
  if (f && f.status === 'available' && UP.infoFor !== f.commit) { UP.infoFor = f.commit; fetchJson('update').then((r) => { UP.info = r; S.lastKey = ''; render(); }); }
  const changes = (UP.info && UP.info.found && UP.info.found.commit === (f && f.commit) && UP.info.found.changes) || [];
  const more = UP.info && UP.info.found ? UP.info.found.more : 0;
  let body;
  if (u.phase === 'checking') body = '<p class="small">Looking on GitHub…</p>';
  else if (u.phase === 'fetching') body = '<p class="small" data-text="update.text"></p><div class="progress"><i data-w="update.frac"></i></div><p class="small muted" style="margin:0">MothDMX starts again by itself when this is done.</p>';
  else if (u.phase === 'ready') body = '<p class="small"><b>The new version is in place.</b> MothDMX is starting again: the remote comes back by itself in a few seconds.</p>';
  else if (f && f.status === 'available') {
    body = `<p class="small" style="margin:0"><b>A new version is ready</b> · ${esc(f.commit)} · published ${esc(f.published)}</p>
      ${changes.length ? `<ul class="small" style="margin:0;padding-left:18px">${changes.map((c) => `<li>${esc(c)}</li>`).join('')}${more ? `<li class="muted">…and ${more} more</li>` : ''}</ul>` : ''}
      <button class="btn primary" data-ui="up-now" ${f.can_install ? '' : 'disabled'}>Update now</button>
      <p class="small muted" style="margin:0">${f.can_install ? 'MothDMX swaps itself for the new version and starts again on the same location. The lights pause for a few seconds.' : 'The new version has no download for that computer (there is one for Windows, 64-bit).'}</p>`;
  } else if (f && f.status === 'up_to_date') body = `<p class="small">You have the newest version (published ${esc(f.published)}).</p>`;
  else if (f && f.status === 'newer') body = `<p class="small">This copy is newer than the one on GitHub (${esc(f.commit)}).</p>`;
  else body = '<p class="small muted">Not looked yet.</p>';
  return `<section class="card"><div class="card-head"><h2>Update MothDMX</h2><span class="small muted">${esc('MothDMX ' + u.version + (u.built_from ? ' (' + u.built_from + ')' : ''))}</span></div>
    ${body}
    ${u.problem ? `<div class="warn">${esc(u.problem)}</div>` : ''}
    ${u.phase === 'idle' ? '<div class="btns"><button class="btn" data-ui="up-check">Check for updates</button></div>' : ''}
    <div class="toggle-row"><span>Look for new versions when MothDMX starts</span><button class="switch ${u.check_at_start ? 'on' : ''}" data-act="update/settings" data-body='${JSON.stringify({ check_at_start: !u.check_at_start })}' aria-label="Look for new versions"></button></div>
    <p class="small muted" style="margin:0">From github.com/${esc(u.repo)}${u.token ? ' (with an access token)' : ''}. Where updates come from is set on the computer itself.</p></section>`;
}

UI['up-check'] = () => call('update/check');
UI['up-now'] = async () => {
  const from = S.state.update && S.state.update.built_from;
  let r = await call('update/now');
  if (r && r.unsaved) {
    const l = S.state.location;
    const v = await dialog({
      title: `Save the changes to ${l && l.name ? '“' + l.name + '”' : 'this location'} first?`, text: 'MothDMX starts again for the new version. If you don\'t save, those changes are lost.',
      buttons: [{ label: 'Cancel', value: null }, { label: 'Don\'t save', value: 'discard' }, { label: 'Save', value: 'save', kind: 'primary' }],
    });
    if (!v) return;
    r = await call('update/now', { unsaved: v });
  }
  if (r && r.ok) UP.from = from;
};

VIEWS.setup = {
  key: (s) => JSON.stringify([s.location, s.update && [s.update.phase, s.update.found, s.update.problem, s.update.check_at_start, s.update.built_from], UP.info && UP.info.found, s.fixtures.map((f) => [f.id, f.label, f.universe, f.address, f.channels, f.options]), s.universes, SU.lib && SU.lib.count, SU.libLoading, SU.q, SU.brand, SU.pick, SU.light, SU.out, SU.outKind, SU.list, s.groups.length]),
  html: (s) => {
    const l = s.location;
    const f = SU.light != null ? s.fx[SU.light] : null;
    const rows = s.fixtures.map((x) => `<button class="patch-row ${SU.light === x.id ? 'on' : ''} ${s.clash[x.id] ? 'clash' : ''}" data-ui="su-light:${x.id}">
        <span class="lglow small-glow" data-c="fx.${x.id}.color"><img class="lpic" src="/api/picture/${x.id}${S.pin ? '?pin=' + encodeURIComponent(S.pin) : ''}" alt="" loading="lazy"></span>
        <b>${esc(x.label)}</b><span class="small muted">${esc(x.type)}</span><span class="badge">${s.universes > 1 ? 'U' + x.universe + ' · ' : ''}${x.address}–${x.address + Math.max(1, x.channels) - 1}</span>${s.clash[x.id] ? '<span class="small warn-text">shares channels</span>' : ''}</button>`).join('');
    const locs = SU.list ? `<div class="chips">${SU.list.map((n) => `<button class="chip" data-ui="su-open:${esc(n)}" ${l && l.name === n ? 'disabled' : ''}>${esc(n)}</button>`).join('') || '<span class="muted small">No saved locations yet.</span>'}</div>` : '';
    return `<div class="view-head"><h1>Setup</h1></div>
      <div class="two"><div style="display:grid;gap:var(--gap)">
        <section class="card"><div class="card-head"><h2>Location</h2><span class="small" data-text="locText"></span></div>
          <p class="small muted" style="margin:0">A location keeps your lights, scenes, shows, buttons and settings: one for each place you light.</p>
          <div class="btns"><button class="btn primary" data-ui="su-save" ${l && l.broken ? 'disabled' : ''}>Save</button><button class="btn" data-ui="su-saveas">Save as…</button>
            <button class="btn" data-ui="su-list">Open…</button><button class="btn" data-ui="su-new">New location</button><button class="btn" data-ui="su-demo">Demo rig</button></div>
          ${l && l.broken ? '<div class="warn">This location\'s file couldn\'t be opened, so it is never saved over: use Save as.</div>' : ''}
          ${locs}
          <div class="toggle-row"><span>Save it by itself when MothDMX closes</span><button class="switch ${l && l.autosave ? 'on' : ''}" data-act="settings" data-body='${JSON.stringify({ autosave_on_exit: !(l && l.autosave) })}' aria-label="Autosave"></button></div>
        </section>
        <section class="card"><div class="card-head"><h2>Your lights</h2><span class="small muted">${s.fixtures.length} light${s.fixtures.length === 1 ? '' : 's'}</span></div>
          ${rows ? `<div class="patch-list">${rows}</div>` : '<div class="empty">No lights yet: add them from the fixture library.</div>'}
          <div class="row small"><span>DMX universes</span><input type="number" min="1" max="16" value="${s.universes}" data-ui-input="su-universes" aria-label="Universes" style="width:80px"></div>
        </section>
        ${outputCard(s)}
        ${shareCard(s)}
        ${updateCard(s)}
      </div>
      <aside class="side" style="display:grid;gap:var(--gap)">${f ? lightEditor(s, f) : ''}${libraryCard(s)}</aside></div>`;
  },
};

UI['su-save'] = async () => { const r = await call('location/save'); if (r) S.lastKey = ''; };
UI['su-saveas'] = async () => {
  const l = S.state.location;
  const name = await askName('Save the location as', l && l.name ? l.name + ' copy' : '', 'Location name');
  if (name && await call('location/save', { name })) { SU.list = null; S.lastKey = ''; render(); }
};
UI['su-list'] = async () => { const r = await fetchJson('locations'); if (r) { SU.list = r.list; S.lastKey = ''; render(); } };
UI['su-open'] = (name) => switchLocation('location/open', { name });
UI['su-new'] = async () => { if (await confirmIt('Start a new, empty location?', 'Your lights, scenes and shows stay in the location they were saved in.', 'New location')) switchLocation('location/new', {}); };
UI['su-demo'] = () => switchLocation('location/new', { demo: true });
UI['su-light'] = (a) => { SU.light = +a < 0 ? null : +a; S.lastKey = ''; render(); };
UI['su-rename'] = (id) => { const v = $('#su-label').value.trim(); if (v) post(`fixtures/${id}`, { label: v }); };
UI['su-addr'] = async (id) => {
  const body = { address: +$('#su-addr').value };
  const u = $('#su-uni'); if (u) body.universe = +u.value;
  if (await call(`patch/${id}/address`, body)) toast('Address set: set the same on the light itself');
};
UI['su-copy'] = async (id) => { const r = await call(`patch/${id}/copy`); if (r) { SU.light = r.id; toast('Added another one'); } };
UI['su-remove'] = async (id) => {
  const f = S.state.fx[+id];
  if (await confirmIt(`Remove ${f ? f.label : 'this light'}?`, 'Scenes and shows keep their steps, but nothing is sent to it any more.', 'Remove')) { SU.light = null; post(`patch/${id}/remove`); }
};
UI['su-lib'] = async () => {
  SU.libLoading = true; S.lastKey = ''; render();
  SU.lib = await fetchJson('library');
  SU.libLoading = false; S.lastKey = ''; render();
};
UI['su-brand'] = (b) => { SU.brand = b || null; S.lastKey = ''; render(); };
UI['su-pick'] = (i) => { SU.pick = +i < 0 ? null : +i; S.lastKey = ''; render(); };
UI['su-group'] = (a, b, t) => t.classList.toggle('on');
UI['su-add'] = async () => {
  const body = { lib: SU.pick, count: +$('#su-count').value || 1 };
  const u = $('#su-auni'); if (u) body.universe = +u.value;
  const a = $('#su-aaddr').value; if (a) body.address = +a;
  if ($('#su-group').classList.contains('on')) body.group = true;
  const r = await call('patch/add', body);
  if (r) { SU.pick = null; SU.light = r.ids[0]; S.lastKey = ''; render(); }
};
UI['su-out'] = async () => { SU.out = await fetchJson('outputs'); SU.outKind = null; S.lastKey = ''; render(); };
UI['su-out-close'] = () => { SU.out = null; S.lastKey = ''; render(); };
UI['su-kind'] = (k) => { SU.outKind = k; S.lastKey = ''; render(); };
UI['su-out-use'] = async () => {
  const kind = SU.outKind || kindOf(SU.out.current);
  const v = (id) => ($('#' + id) ? $('#' + id).value.trim() : '');
  let iface;
  if (kind === 'Virtual') iface = { kind };
  if (kind === 'OpenDmx') iface = { kind, device: v('su-dev') };
  if (kind === 'EnttecPro') iface = { kind, port: v('su-dev') };
  if (kind === 'ArtNet') { const n = Math.max(0, Math.min(32767, +v('su-uni') || 0)); iface = { kind, target: v('su-ip') || '2.255.255.255', net: n >> 8, subnet: (n >> 4) & 15, universe: n & 15 }; }
  if (kind === 'Sacn') iface = { kind, universe: Math.max(1, +v('su-uni') || 1), unicast: v('su-ip') || null, priority: 100 };
  const r = await call('output', { interface: iface });
  if (r) { SU.out = null; S.lastKey = ''; render(); }
};
document.addEventListener('input', (e) => {
  if (e.target.id === 'su-q') {
    SU.q = e.target.value;
    // the list follows the typing; the box keeps its focus
    clearTimeout(SU.qt); SU.qt = setTimeout(() => { const pos = e.target.selectionStart; S.lastKey = ''; const a = document.activeElement; a && a.blur(); render(); const box = $('#su-q'); if (box) { box.focus(); box.setSelectionRange(pos, pos); } }, 200);
  }
});
document.addEventListener('change', (e) => {
  if (e.target.dataset.uiInput === 'su-universes') post('settings', { universes: Math.max(1, Math.min(16, +e.target.value || 1)) });
});

// ------------------------------------------------------------------ the room from above
const RM = { data: null, mode: localStorage.getItem('room.mode') || 'move', timer: 0, drag: null };

async function pollRoom() {
  clearTimeout(RM.timer);
  if (S.view !== 'room') return;
  if (!document.hidden && !RM.drag) {
    const d = await fetchJson('room');
    if (d) {
      const key = (x) => JSON.stringify([x.width, x.depth, x.height, x.props, x.lights.map((l) => [l.id, l.label, l.moves])]);
      const changed = !RM.data || key(RM.data) !== key(d);
      RM.data = d;
      if (changed) { S.lastKey = ''; render(); } else updatePlan();
    }
  }
  RM.timer = setTimeout(pollRoom, 250);
}

const sel = () => (RM.data ? RM.data.lights.filter((l) => l.selected) : []);

function planSvg(d) {
  const w = d.width, h = d.depth, m = 0.6;
  const props = d.props.map((p) => `<g class="pl-prop ${RM.prop === p.i ? 'picked' : ''}" data-prop="${p.i}" transform="translate(${p.pos[0]} ${-p.pos[1]}) rotate(${p.turn})"><title>${esc(p.words)}</title><rect x="${-p.size[0] / 2}" y="${-p.size[1] / 2}" width="${p.size[0]}" height="${p.size[1]}" rx="0.05" fill="${esc(p.colour)}" opacity=".55" stroke="var(--line)" stroke-width="0.02"/>
      <text y="0.05" font-size="0.16" text-anchor="middle" fill="var(--text)" opacity=".8" pointer-events="none">${esc(p.name)}</text></g>`).join('');
  // each light numbered as patched; the picked ones also get their name
  const lights = d.lights.map((l, k) => `<g class="pl" data-light="${l.id}"><title>${esc(l.label)}</title>
      <line class="pl-beam" stroke-width="0.06" stroke-linecap="round"/><circle class="pl-spot" r="0.28"/>
      <circle class="pl-dot" r="0.2" stroke-width="0.05"/><text class="pl-num" font-size="0.17" text-anchor="middle">${k + 1}</text>
      <text class="pl-label" font-size="0.15" text-anchor="middle">${esc(l.label)}</text></g>`).join('');
  return `<svg class="plan" id="plan" viewBox="${-w / 2 - m} ${-h / 2 - m} ${w + 2 * m} ${h + 2 * m}" preserveAspectRatio="xMidYMid meet">
    <defs><radialGradient id="spotg"><stop offset="0" stop-color="#fff" stop-opacity=".9"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient></defs>
    <rect class="pl-floor" x="${-w / 2}" y="${-h / 2}" width="${w}" height="${h}" rx="0.04"/>
    ${Array.from({ length: Math.floor(w) + 1 }, (_, k) => `<line x1="${-w / 2 + k}" x2="${-w / 2 + k}" y1="${-h / 2}" y2="${h / 2}" class="pl-grid"/>`).join('')}
    ${Array.from({ length: Math.floor(h) + 1 }, (_, k) => `<line y1="${-h / 2 + k}" y2="${-h / 2 + k}" x1="${-w / 2}" x2="${w / 2}" class="pl-grid"/>`).join('')}
    <text x="0" y="${-h / 2 - 0.2}" font-size="0.22" text-anchor="middle" class="pl-wall">FRONT (the wall you face)</text>
    <text x="0" y="${h / 2 + 0.38}" font-size="0.22" text-anchor="middle" class="pl-wall">BACK</text>
    ${props}${lights}</svg>`;
}

// the live part: where each light is, its colour, where its beam lands, picked or not
function updatePlan() {
  if (RM.wiz) return wizPad();
  const d = RM.data, svg = $('#plan');
  if (!d || !svg) return;
  for (const l of d.lights) {
    const g = svg.querySelector(`[data-light="${l.id}"]`); if (!g) continue;
    if (RM.drag && RM.drag.id === l.id) continue;
    const [x, y] = l.pos, lit = l.bright > 0.04;
    const dot = g.querySelector('.pl-dot'), beam = g.querySelector('.pl-beam'), spot = g.querySelector('.pl-spot'), lab = g.querySelector('.pl-label');
    dot.setAttribute('cx', x); dot.setAttribute('cy', -y);
    dot.setAttribute('fill', lit ? l.colour : 'var(--surface-2)');
    dot.classList.toggle('picked', l.selected); dot.classList.toggle('hanging', l.hanging);
    lab.setAttribute('x', x); lab.setAttribute('y', -y + 0.4); lab.style.display = l.selected ? '' : 'none';
    const num = g.querySelector('.pl-num'); num.setAttribute('x', x); num.setAttribute('y', -y + 0.06);
    if (l.lands && lit) {
      beam.setAttribute('x1', l.head[0]); beam.setAttribute('y1', -l.head[1]); beam.setAttribute('x2', l.lands[0]); beam.setAttribute('y2', -l.lands[1]);
      beam.setAttribute('stroke', l.colour); beam.setAttribute('opacity', (0.25 + 0.5 * l.bright).toFixed(2));
      spot.setAttribute('cx', l.lands[0]); spot.setAttribute('cy', -l.lands[1]); spot.setAttribute('fill', l.colour); spot.setAttribute('opacity', (0.35 + 0.5 * l.bright).toFixed(2));
      beam.style.display = spot.style.display = '';
    } else if (l.lands && l.moves) {
      beam.setAttribute('x1', l.head[0]); beam.setAttribute('y1', -l.head[1]); beam.setAttribute('x2', l.lands[0]); beam.setAttribute('y2', -l.lands[1]);
      beam.setAttribute('stroke', 'var(--muted)'); beam.setAttribute('opacity', '0.35');
      beam.style.display = ''; spot.style.display = 'none';
    } else { beam.style.display = spot.style.display = 'none'; }
  }
  const p = sel();
  const txt = $('#room-picked');
  if (txt) txt.textContent = p.length ? `${p.length} picked: ${p.map((l) => l.label).join(', ')}` : 'Tap lights to pick them';
  for (const b of document.querySelectorAll('[data-wall]')) b.classList.toggle('on', p.length > 0 && p.every((l) => l.walls.includes(b.dataset.wall)));
  for (const b of document.querySelectorAll('[data-hang]')) b.classList.toggle('on', p.length > 0 && p.every((l) => l.hanging === (b.dataset.hang === '1')));
}

function propEditor(d) {
  const p = RM.prop != null ? d.props[RM.prop] : null;
  if (!p) return '';
  const cm = (v) => Math.round(v * 100);
  return `<section class="card editing prop-ed"><div class="card-head"><h2>${esc(p.name)}</h2><button class="chip" data-ui="prop-pick:-1">Done</button></div>
    <div class="small muted">${esc(p.words)}</div>
    <div class="row"><input type="text" id="prop-name" maxlength="40" value="${esc(p.name)}" aria-label="Name"><button class="btn" data-ui="prop-rename">Rename</button></div>
    <div class="row room-size">${[['Wide', 0], ['Deep', 1], ['High', 2]].map(([l, k]) => `<label class="small">${l} <input type="number" min="5" max="3000" value="${cm(p.size[k])}" data-ui-input="prop-size" data-k="${k}"> cm</label>`).join('')}</div>
    ${p.wall ? '<div class="small muted">It stays flat on its wall: drag it along to where it is.</div>' : `<div class="row"><button class="chip" data-ui="prop-turn:-15">↺ Turn</button><button class="chip" data-ui="prop-turn:15">Turn ↻</button>
      <label class="small">Up off the floor <input type="number" min="0" max="3000" value="${cm(p.pos[2])}" data-ui-input="prop-z"> cm</label></div>`}
    <div class="row"><button class="btn" data-ui="prop-copy">Another one</button><button class="btn danger" data-ui="prop-remove">Take it out</button></div></section>`;
}

// ---------------------------------------------------------------- the line-up wizard
// Standing by the lights with the phone: tick the heads, then one at a time, each lit white so the real one is easy to
// find. Once per kind of light: which channel turns the arm and which tips the head (one moves at a time and the user
// says what it did: a head whose chart had them the wrong way round tips when it should pan), then level and half a
// turn (how far it tilts / turns). Each head: the pad (as on the desktop's Move card) to point it at the front wall,
// and a check that right is right. Finish (or Stop) gives the heads back to the show and the Auto DJ.
const TILTS = [180, 190, 200, 210, 240, 270], PANS = [360, 450, 540, 630];
const wizHead = () => RM.wiz && RM.data && RM.data.lights.find((l) => l.id === RM.wiz.ids[RM.wiz.i]);
const PAD = { busy: false, next: null, drag: false };

function wizPick(d) {
  const w = RM.wiz, heads = d.lights.filter((l) => l.moves);
  return `<div class="view-head"><h1>Line up my heads</h1><button class="chip" data-ui="wiz-stop">✕ Close</button></div>
    <section class="card wiz"><p>Tick the heads to line up. They go one at a time: each lights up white so you can find it, then you answer a few questions about what the real light does.</p>
      <p class="small muted">Stand where you can see them, facing the front of the room.</p>
      <div class="wiz-pick">${heads.map((l) => `<button class="wiz-item ${w.pick.includes(l.id) ? 'on' : ''}" data-ui="wiz-tick:${l.id}"><span class="wiz-box">${w.pick.includes(l.id) ? '✓' : ''}</span>
        <span><b>${esc(l.label)}</b><small>${l.hanging ? 'Hanging' : 'Standing'} · ${l.front ? 'lined up before' : 'not lined up yet'}</small></span></button>`).join('')}</div>
      <div class="row"><button class="chip" data-ui="wiz-tickall:1">Tick all</button><button class="chip" data-ui="wiz-tickall:0">Tick none</button></div>
      <button class="btn big" data-ui="wiz-go" ${w.pick.length ? '' : 'disabled'}>Line up ${w.pick.length} head${w.pick.length === 1 ? '' : 's'}</button></section>`;
}

// the pad seen from above: the middle points straight out of the top of the light, the dashed ring is level
function padSvg(l) {
  const lab = (x, y, t) => `<text x="${x}" y="${y}" font-size="0.12" text-anchor="middle" class="pad-lab">${t}</text>`;
  return `<svg class="wiz-pad" id="wiz-pad" viewBox="-1.3 -1.3 2.6 2.6">
    <circle r="1" class="pad-disc"/><circle r="${(90 / l.edge).toFixed(3)}" class="pad-ring"/>
    <line x1="-0.07" x2="0.07" class="pad-mid"/><line y1="-0.07" y2="0.07" class="pad-mid"/>
    ${l.front ? lab(0, -1.12, 'FRONT') + lab(1.18, 0.04, 'R') + lab(-1.18, 0.04, 'L') + lab(0, 1.22, 'BACK') : ''}
    <line id="wiz-arm" class="pad-arm" x1="0" y1="0" x2="0" y2="0"/><circle id="wiz-dot" r="0.1" class="pad-dot"/></svg>`;
}

function wizardHtml() {
  const w = RM.wiz, d = RM.data;
  if (w.step === 'pick') return wizPick(d);
  if (w.step === 'done') {
    return `<div class="view-head"><h1>All lined up</h1></div>
      <section class="card wiz"><div class="wiz-list">${w.ids.map((id) => d.lights.find((l) => l.id === id)).filter(Boolean).map((l) => `<div>${l.front ? '✓' : '○'} ${esc(l.label)}</div>`).join('')}</div>
        <p>The 3D stage, the big screen and the Auto DJ now point the heads where the real ones go. It's saved with the location.</p>
        <button class="btn big" data-ui="wiz-stop">Finish (the show gets the heads back)</button></section>`;
  }
  const l = wizHead();
  if (!l) return `<section class="card wiz"><p>That light has gone.</p><button class="btn" data-ui="wiz-stop">Finish</button></section>`;
  const [pan, tilt] = l.range, down = l.hanging ? 'down' : 'up', up = l.hanging ? 'up' : 'down';
  const once = ['axes', 'level', 'half'].includes(w.step) ? ' · checked once for this kind of light' : '';
  const head = `<div class="view-head"><div><div class="small muted">Head ${w.i + 1} of ${w.ids.length}${once}</div><h1>${esc(l.label)}</h1></div><button class="chip" data-ui="wiz-stop">✕ Stop</button></div>`;
  const ax = l.axes[w.ax] || [0, '', ''];
  const body = {
    axes: `<p><b>Which part moves?</b> (${w.ax + 1} of ${l.axes.length}) It's moving back and forth now. Watch the light: what moves?</p>
      <button class="btn big" data-ui="wiz-axis:Pan">The arm turns round</button>
      <button class="btn big" data-ui="wiz-axis:Tilt">The head tips ${down} and ${up}</button>
      <button class="btn" data-ui="wiz-axis:none">Nothing much</button>
      <div class="small muted">Both move? Pick the one that moves the most (on many heads tipping the head tugs the arm a little). A tiny twitch is "Nothing much": that's a fine-tuning channel.</div>
      <div class="small muted">The arm is the U-shaped part holding the head; the head tips inside it. (Channel ${ax[0] + 1}: ${esc(ax[2])})</div>`,
    level: `<p><b>Level?</b> It should point straight across the room at a wall: not ${down} at the ${l.hanging ? 'floor' : 'ceiling'}, not ${up} at the ${l.hanging ? 'ceiling' : 'floor'}.</p>
      <button class="btn big" data-ui="wiz-level-ok">Yes, straight across</button>
      <button class="btn" data-ui="wiz-tilt:1">It points ${up} a bit</button>
      <button class="btn" data-ui="wiz-tilt:-1">It still points ${down} a bit</button>
      <div class="small muted">Tilts ${tilt}° now.</div>`,
    half: `<p><b>Half a turn?</b> It turned round: it should point the exact opposite way now, still straight across.</p>
      <button class="btn big" data-ui="wiz-half-ok">Yes, the opposite way</button>
      <button class="btn" data-ui="wiz-pan:1">It turned too far</button>
      <button class="btn" data-ui="wiz-pan:-1">It didn't turn far enough</button>
      <div class="row"><button class="chip" data-ui="wiz-again">Show me again</button><span class="small muted">Turns ${pan}° now.</span></div>`,
    front: `<p><b>Point it at the front wall.</b> Drag the dot round the dashed ring until the real light points at the front wall (the one you face).</p>
      ${padSvg(l)}
      <div class="small muted">The middle points straight ${down}, the dashed ring is level.</div>
      <button class="btn big" data-ui="wiz-front">It points at the front wall</button>
      ${l.front ? '<button class="btn" data-ui="wiz-next">It was lined up before: skip it</button>' : ''}`,
    right: `<p><b>Right is right?</b> It should point to <b>your right</b> now, as you face the front.${w.swapped ? ' (Swapped: look again.)' : ''}</p>
      ${padSvg(l)}
      <button class="btn big" data-ui="wiz-right:yes">Yes, to my right</button>
      <button class="btn" data-ui="wiz-right:left">No, to my left</button>
      <button class="btn" data-ui="wiz-right:other">Somewhere else: point it at the front again</button>`,
  }[w.step];
  if (w.step === 'front' || w.step === 'right') setTimeout(wizBind, 0);
  return `${head}<section class="card wiz">${body}<div class="row"><button class="chip" data-ui="wiz-back">← Back</button></div></section>`;
}

// where the head is sent, on the pad (not while a finger is on it)
function wizPad() {
  const l = wizHead(), dot = $('#wiz-dot'), arm = $('#wiz-arm');
  if (!l || !dot || PAD.drag) return;
  padDot(l.disc[0], l.disc[1]);
}
function padDot(x, y) {
  const dot = $('#wiz-dot'), arm = $('#wiz-arm');
  if (!dot) return;
  dot.setAttribute('cx', x); dot.setAttribute('cy', y);
  arm.setAttribute('x2', x); arm.setAttribute('y2', y);
}
async function padSend(x, y) {
  PAD.next = [x, y];
  if (PAD.busy) return;
  PAD.busy = true;
  while (PAD.next) {
    const [a, b] = PAD.next;
    PAD.next = null;
    await wizCall('room/disc', { x: a, y: b });
  }
  PAD.busy = false;
}
function wizBind() {
  wizPad();
  const svg = $('#wiz-pad');
  if (!svg || svg.dataset.bound) return;
  svg.dataset.bound = '1';
  const at = (ev) => {
    const r = svg.getBoundingClientRect();
    let x = ((ev.clientX - r.left) / r.width) * 2.6 - 1.3, y = ((ev.clientY - r.top) / r.height) * 2.6 - 1.3;
    const k = Math.max(1, Math.hypot(x, y));
    return [x / k, y / k];
  };
  const move = (ev) => { const [x, y] = at(ev); padDot(x, y); padSend(x, y); };
  svg.addEventListener('pointerdown', (ev) => { PAD.drag = true; S.holdRender = true; svg.setPointerCapture(ev.pointerId); move(ev); });
  svg.addEventListener('pointermove', (ev) => { if (PAD.drag) move(ev); });
  const up = () => { PAD.drag = false; S.holdRender = false; };
  svg.addEventListener('pointerup', up);
  svg.addEventListener('pointercancel', up);
}

// the wizard's calls go to the head it is on (its id given, so nothing else picked moves)
const wizShow = () => { S.lastKey = ''; render(); window.scrollTo(0, 0); };
const wizCall = (path, body = {}) => call(path, { ids: [RM.wiz.ids[RM.wiz.i]], ...body });

// "Which part moves?": every aiming channel in the middle, the one asked about swinging back and forth
let wiggle = 0;
const stopWiggle = () => { clearInterval(wiggle); wiggle = 0; };
async function startWiggle() {
  stopWiggle();
  const l = wizHead();
  if (!l || !l.axes.length) return;
  for (const [ch] of l.axes) await call('programmer/channel', { channel: ch, value: 128 });
  const ch = l.axes[RM.wiz.ax][0];
  let hi = false;
  const go = () => {
    if (S.view !== 'room' || !RM.wiz || RM.wiz.step !== 'axes') return stopWiggle();
    hi = !hi;
    call('programmer/channel', { channel: ch, value: hi ? 176 : 80 });
  };
  go();
  wiggle = setInterval(go, 1800);
}
// what the answers make of the channels: the arm's (Pan), the head's (Tilt), the rest fine-tune them, right after
// their own channel (Pan, Pan fine, Tilt, Tilt fine) or, when the two are side by side, in the same order after them
// (Pan, Tilt, Pan fine, Tilt fine); null when two channels did the same or none moved
function axisRoles(axes, answers) {
  const chs = axes.map((a) => a[0]), coarse = {};
  for (let k = 0; k < answers.length; k++) {
    const a = answers[k];
    if (a === 'none') continue;
    if (coarse[a] != null) return null;
    coarse[a] = chs[k];
  }
  const found = ['Pan', 'Tilt'].filter((r) => coarse[r] != null).sort((a, b) => coarse[a] - coarse[b]);
  if (!found.length) return null;
  const roles = new Map(found.map((r) => [coarse[r], r]));
  const rest = chs.filter((c) => !roles.has(c));
  const free = (r) => ![...roles.values()].includes(r + 'Fine');
  const side = found.length === 2 && Math.abs(coarse.Pan - coarse.Tilt) === 1;
  const left = [];
  for (const c of rest) {
    const r = side ? null : found.find((f) => coarse[f] + 1 === c && free(f));
    if (r) roles.set(c, r + 'Fine'); else left.push(c);
  }
  for (const c of left) {
    const r = found.find(free);
    roles.set(c, r ? r + 'Fine' : 'Generic');
  }
  return chs.map((c) => [c, roles.get(c)]);
}

async function wizEnter(i) {
  const w = RM.wiz;
  stopWiggle();
  w.i = i; w.swapped = false; w.kindHere = false;
  // the heads done before go back to the show, so only this one is lit
  await call('select', { ids: w.ids, mode: 'set' });
  await call('release/selected');
  if (i >= w.ids.length) { w.step = 'done'; await call('select', { mode: 'none' }); await pollRoom(); return wizShow(); }
  // just this head picked, lit white, so the real one is easy to find
  await call('select', { ids: [w.ids[i]], mode: 'set' });
  await call('programmer/quick', { what: 'full' });
  await call('programmer/quick', { what: 'white' });
  await pollRoom();
  const l = wizHead();
  return wizStep(l && !w.kinds.includes(l.kind) ? (l.axes.length > 1 ? 'axes' : 'level') : 'front');
}
async function wizStep(step) {
  const w = RM.wiz;
  stopWiggle();
  w.step = step;
  if (step === 'axes') { w.ax = 0; w.answers = []; w.kindHere = true; startWiggle(); }
  if (step === 'level') { w.kindHere = true; await wizCall('room/point', { to: 'level' }); }
  if (step === 'front') await wizCall('room/point', { to: 'level' });
  if (step === 'half') await wizCall('room/point', { to: 'half' });
  if (step === 'right') await wizCall('room/point', { to: 'right' });
  await pollRoom();
  wizShow();
}
// the next tilt / pan number up (+1) or down (-1) from the one it has, sent with the check again
async function wizRange(k, dir) {
  const l = wizHead();
  if (!l) return;
  const list = k === 'tilt' ? TILTS : PANS, now = l.range[k === 'tilt' ? 1 : 0];
  const v = dir > 0 ? list.find((x) => x > now) : [...list].reverse().find((x) => x < now);
  if (v == null) return toast(dir > 0 ? `${now}° is as far as it goes here` : `${now}° is the smallest here`);
  if (await wizCall('room/range', { [k]: v, check: RM.wiz.step === 'level' ? 'level' : 'half' })) toast(`Now ${v}°: look again`);
  await pollRoom();
  wizShow();
}
UI['wiz-open'] = () => {
  const heads = RM.data.lights.filter((l) => l.moves), todo = heads.filter((l) => !l.front);
  RM.wiz = { step: 'pick', pick: (todo.length ? todo : heads).map((l) => l.id), ids: [], i: 0, kinds: [], ax: 0, answers: [] };
  wizShow();
};
UI['wiz-tick'] = (id) => { const p = RM.wiz.pick, k = p.indexOf(+id); if (k < 0) p.push(+id); else p.splice(k, 1); wizShow(); };
UI['wiz-tickall'] = (on) => { RM.wiz.pick = on === '1' ? RM.data.lights.filter((l) => l.moves).map((l) => l.id) : []; wizShow(); };
UI['wiz-go'] = () => {
  const w = RM.wiz;
  w.ids = RM.data.lights.filter((l) => l.moves && w.pick.includes(l.id)).map((l) => l.id);
  if (w.ids.length) wizEnter(0);
};
UI['wiz-stop'] = async () => {
  stopWiggle();
  const ids = RM.wiz ? RM.wiz.ids : [];
  RM.wiz = null;
  // everything the wizard set (white, full, where they point) goes; nothing stays picked
  if (ids.length) { await call('select', { ids, mode: 'set' }); await call('release/selected'); await call('select', { mode: 'none' }); }
  await pollRoom();
  wizShow();
};
UI['wiz-axis'] = async (what) => {
  const w = RM.wiz, l = wizHead();
  w.answers.push(what);
  if (w.answers.length < l.axes.length) { w.ax++; startWiggle(); return wizShow(); }
  stopWiggle();
  const roles = axisRoles(l.axes, w.answers);
  const again = () => { w.ax = 0; w.answers = []; startWiggle(); wizShow(); };
  if (!roles) { toast(w.answers.every((a) => a === 'none') ? 'Nothing moved: is the light on its DMX address and switched to DMX? Watch again' : "Two channels can't both do that: watch again"); return again(); }
  if (!(await wizCall('room/axes', { roles }))) return again();
  wizStep('level');
};
UI['wiz-level-ok'] = () => wizStep('half');
UI['wiz-half-ok'] = () => { const l = wizHead(); if (l) RM.wiz.kinds.push(l.kind); wizStep('front'); };
UI['wiz-again'] = async () => { await wizCall('room/point', { to: 'level' }); setTimeout(() => RM.wiz && RM.wiz.step === 'half' && wizCall('room/point', { to: 'half' }), 2500); };
UI['wiz-tilt'] = (dir) => wizRange('tilt', +dir);
UI['wiz-pan'] = (dir) => wizRange('pan', +dir);
UI['wiz-front'] = async () => { if (await wizCall('room/front')) wizStep('right'); };
UI['wiz-next'] = () => wizEnter(RM.wiz.i + 1);
UI['wiz-right'] = async (a) => {
  if (a === 'yes') return wizEnter(RM.wiz.i + 1);
  if (a === 'other') return wizStep('front');
  await wizCall('room/swap');
  RM.wiz.swapped = true;
  wizStep('right');
};
UI['wiz-back'] = () => {
  const w = RM.wiz;
  const prev = { right: 'front', half: 'level', level: w.answers.length || w.kindHere && wizHead()?.axes.length > 1 ? 'axes' : null, front: w.kindHere ? 'half' : null }[w.step];
  if (prev && !(prev === 'axes' && !(wizHead()?.axes.length > 1))) return wizStep(prev);
  if (w.i > 0) return wizEnter(w.i - 1);
  stopWiggle();
  w.step = 'pick';
  wizShow();
};

VIEWS.room = {
  key: (s) => JSON.stringify([RM.data && [RM.data.width, RM.data.depth, RM.data.height, RM.data.props, RM.data.lights.map((l) => [l.id, l.label])], RM.mode, RM.prop,
    RM.wiz, RM.wiz && RM.data && RM.data.lights.filter((l) => l.moves).map((l) => [l.front, l.range, l.mirror])]),
  html: (s) => {
    if (!RM.data) { setTimeout(pollRoom, 0); return '<div class="empty">Opening the room…</div>'; }
    if (RM.wiz) return wizardHtml();
    const d = RM.data;
    setTimeout(updatePlan, 0);
    return `<div class="view-head"><h1>The room from above</h1>
        <div class="seg"><button class="${RM.mode === 'move' ? 'on' : ''}" data-ui="room-mode:move">Move lights</button><button class="${RM.mode === 'aim' ? 'on' : ''}" data-ui="room-mode:aim">Point at the floor</button></div></div>
      <div class="two"><section class="card plan-card">${planSvg(d)}
          <p class="small muted" style="margin:0">${RM.mode === 'move' ? 'Drag a light to where it is in the room. Tap lights to pick them.' : 'Tap or drag on the floor: the picked lights point there.'} The front of the room (the wall you face) is at the top.</p></section>
        <aside class="side card">${d.lights.some((l) => l.moves) ? '<button class="btn big" data-ui="wiz-open">Line up my heads</button>' : ''}<b id="room-picked" class="small"></b>
          <div class="lbl small muted">How it is mounted</div>
          <div class="row"><button class="chip" data-hang="0" data-ui="room-hang:0">On the floor / a table</button><button class="chip" data-hang="1" data-ui="room-hang:1">Hanging</button></div>
          <div class="row"><button class="chip" data-ui="room-turn:-45">↺ Turn left</button><button class="chip" data-ui="room-turn:45">Turn right ↻</button></div>
          <div class="lbl small muted">Up against a wall (it never shines at it)</div>
          <div class="chips">${d.walls.map((w) => `<button class="chip" data-wall="${w.id}" data-ui="room-wall:${w.id}">${esc(w.name)}</button>`).join('')}</div>
          <div class="row"><button class="btn" data-ui="room-release" title="The show and the Auto DJ point them again">Let go of where they point</button></div>
          <div class="lbl small muted">The room's size (metres)</div>
          <div class="row room-size">${[['width', 'Wide'], ['depth', 'Deep'], ['height', 'High']].map(([k, l]) => `<label class="small">${l} <input type="number" min="1" max="100" step="0.1" value="${Math.round(d[k] * 100) / 100}" data-ui-input="room-size" data-k="${k}"></label>`).join('')}</div>
          ${propEditor(d)}
          <div class="lbl small muted">Add to the room (lights stand on tables, beams land on things)</div>
          <div class="chips">${d.presets.map((p, k) => `<button class="chip" data-ui="prop-add:${k}" title="${esc(p.tip)}">+ ${esc(p.name)}</button>`).join('')}</div>
        </aside></div>`;
  },
};

UI['room-mode'] = (m) => { RM.mode = m; localStorage.setItem('room.mode', m); S.lastKey = ''; render(); };
const roomPost = async (path, body = {}) => { await call(path, body); pollRoom(); };
UI['room-hang'] = (on) => (sel().length ? roomPost('room/hang', { on: on === '1' }) : toast('Tap lights to pick them first'));
UI['room-turn'] = (deg) => (sel().length ? roomPost('room/turn', { deg: +deg }) : toast('Tap lights to pick them first'));
UI['room-release'] = () => roomPost('room/release');
UI['room-wall'] = (w) => {
  const p = sel(); if (!p.length) return toast('Tap lights to pick them first');
  roomPost('room/wall', { wall: w, on: !p.every((l) => l.walls.includes(w)) });
};
document.addEventListener('change', (e) => {
  if (e.target.dataset.uiInput === 'room-size') roomPost('room/size', { [e.target.dataset.k]: +e.target.value });
});

// room coordinates (metres, y towards the front) of a pointer on the plan
function roomPoint(svg, ev) {
  const pt = svg.createSVGPoint(); pt.x = ev.clientX; pt.y = ev.clientY;
  const p = pt.matrixTransform(svg.getScreenCTM().inverse());
  return [p.x, -p.y];
}
document.addEventListener('pointerdown', (e) => {
  const svg = e.target.closest('#plan'); if (!svg || !RM.data) return;
  const g = e.target.closest('[data-light]');
  e.preventDefault();
  svg.setPointerCapture(e.pointerId);
  if (RM.mode === 'aim' && !g) {
    const go = (ev) => { const [x, y] = roomPoint(svg, ev); postThrottled('room-aim', 'room/aim', { x, y }); };
    go(e);
    const up = () => { svg.removeEventListener('pointermove', go); svg.removeEventListener('pointerup', up); svg.removeEventListener('pointercancel', up); };
    svg.addEventListener('pointermove', go); svg.addEventListener('pointerup', up); svg.addEventListener('pointercancel', up);
    return;
  }
  const pg = !g && e.target.closest('[data-prop]');
  if (pg && RM.mode === 'move') {
    const i = +pg.dataset.prop, x0 = e.clientX, y0 = e.clientY;
    const p0 = RM.data.props[i]; const start = roomPoint(svg, e);
    RM.drag = { prop: i, moved: false };
    const move = (ev) => {
      if (!RM.drag.moved && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 6) return;
      RM.drag.moved = true;
      const [x, y] = roomPoint(svg, ev);
      RM.drag.at = [p0.pos[0] + x - start[0], p0.pos[1] + y - start[1]];
      pg.setAttribute('transform', `translate(${RM.drag.at[0]} ${-RM.drag.at[1]}) rotate(${p0.turn})`);
    };
    const up = async () => {
      svg.removeEventListener('pointermove', move); svg.removeEventListener('pointerup', up); svg.removeEventListener('pointercancel', up);
      const d = RM.drag; RM.drag = null;
      if (d.moved && d.at) await call(`room/prop/${i}`, { x: d.at[0], y: d.at[1] });
      else { RM.prop = RM.prop === i ? null : i; S.lastKey = ''; render(); }
      pollRoom();
    };
    svg.addEventListener('pointermove', move); svg.addEventListener('pointerup', up); svg.addEventListener('pointercancel', up);
    return;
  }
  if (!g) return;
  const id = +g.dataset.light;
  const x0 = e.clientX, y0 = e.clientY;
  RM.drag = { id, moved: false };
  const dot = g.querySelector('.pl-dot'), lab = g.querySelector('.pl-label');
  const move = (ev) => {
    if (!RM.drag.moved && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 6) return;
    RM.drag.moved = true;
    const [x, y] = roomPoint(svg, ev);
    RM.drag.at = [x, y];
    dot.setAttribute('cx', x); dot.setAttribute('cy', -y); lab.setAttribute('x', x); lab.setAttribute('y', -y + 0.4);
    const num = g.querySelector('.pl-num'); num.setAttribute('x', x); num.setAttribute('y', -y + 0.06);
    g.querySelector('.pl-beam').style.display = g.querySelector('.pl-spot').style.display = 'none';
  };
  const up = async () => {
    svg.removeEventListener('pointermove', move); svg.removeEventListener('pointerup', up); svg.removeEventListener('pointercancel', up);
    const d = RM.drag; RM.drag = null;
    if (d.moved && d.at) await call('room/place', { id, x: d.at[0], y: d.at[1] });
    else await call('select', { ids: [id], mode: 'toggle' });
    pollRoom();
  };
  svg.addEventListener('pointermove', move); svg.addEventListener('pointerup', up); svg.addEventListener('pointercancel', up);
});
// start / stop asking for the room with the screen
const roomSetView = setView;
setView = (v) => { roomSetView(v); if (v === 'room') pollRoom(); };
window.addEventListener('DOMContentLoaded', () => { if (S.view === 'room') setTimeout(pollRoom, 300); });

UI['sh-make'] = async () => {
  const v = (id) => ($('#' + id) ? $('#' + id).value.trim() : '');
  const c = (k) => ($('#sh-' + k).checked ? '1' : '0');
  const q = new URLSearchParams({ name: v('sh-name'), note: v('sh-note'), looks: c('looks'), autodj: c('autodj'), songs: c('songs'), gobos: c('gobos') });
  try {
    const r = await fetch('/api/share?' + q, { headers: { 'x-pin': S.pin } });
    if (!r.ok) { const j = await r.json().catch(() => ({})); return toast(j.error || 'Couldn\'t make the file'); }
    const name = (r.headers.get('content-disposition') || '').match(/filename="([^"]+)"/);
    const a = document.createElement('a');
    a.href = URL.createObjectURL(await r.blob());
    a.download = name ? name[1] : 'setup.mothsetup';
    document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 5000);
    toast('Saved the file: send it to whoever you like');
  } catch { toast('Not connected'); }
};
async function postBytes(path, bytes) {
  try {
    const r = await fetch('/api/' + path, { method: 'POST', headers: { 'content-type': 'application/octet-stream', 'x-pin': S.pin }, body: bytes });
    const j = await r.json();
    if (j.error) { toast(j.error); return null; }
    return j;
  } catch { toast('Not connected'); return null; }
}
document.addEventListener('change', async (e) => {
  if (e.target.id !== 'sh-file' || !e.target.files.length) return;
  const bytes = await e.target.files[0].arrayBuffer();
  e.target.value = '';
  const p = await postBytes('share/peek', bytes);
  if (!p) return;
  const what = [`${p.lights} light${p.lights === 1 ? '' : 's'}`, p.scenes && `${p.scenes} scenes`, p.shows && `${p.shows} shows`, p.buttons && `${p.buttons} buttons`, p.moves && `${p.moves} moves`, p.custom && `${p.custom} own fixtures`, p.gobos && `${p.gobos} gobo pictures`].filter(Boolean).join(', ');
  const ok = await dialog({ title: `Open “${p.name || 'shared setup'}”?`, text: `${p.note ? p.note + ' · ' : ''}${what}. It opens as a new location; your own stays as it is. ${p.kinds.slice(0, 4).map((k) => k.count + ' × ' + k.name).join(', ')}`, buttons: [{ label: 'Cancel', value: null }, { label: 'Open it', value: true, kind: 'primary' }] });
  if (!ok) return;
  let r = await postBytes('share/open', bytes);
  if (r && r.unsaved) {
    const v = await dialog({ title: 'Save the changes to this location first?', text: 'If you don\'t save, those changes are lost.', buttons: [{ label: 'Cancel', value: null }, { label: 'Don\'t save', value: 'discard' }, { label: 'Save', value: 'save', kind: 'primary' }] });
    if (!v) return;
    r = await postBytes('share/open?unsaved=' + v, bytes);
  }
  if (r && r.message) toast(r.message);
});

// ------------------------------------------------------------------ making a fixture
const MK = { brand: '', model: '', chans: [], roles: null, addr: 1, uni: 1, vals: [], testing: false, replace: false, saved: null };
const TEMPLATES = [
  ['LED PAR: dimmer + RGB', ['Intensity', 'Red', 'Green', 'Blue']],
  ['LED PAR: RGB only', ['Red', 'Green', 'Blue']],
  ['LED PAR: RGBW + strobe', ['Intensity', 'Red', 'Green', 'Blue', 'White', 'Strobe']],
  ['LED PAR: 7 channels', ['Intensity', 'Red', 'Green', 'Blue', 'Strobe', 'Program', 'ProgramSpeed']],
  ['Moving head (basic)', ['Pan', 'Tilt', 'Intensity', 'Shutter', 'Color1', 'Gobo1', 'PtSpeed']],
  ['Moving head (16-bit)', ['Pan', 'PanFine', 'Tilt', 'TiltFine', 'PtSpeed', 'Intensity', 'Shutter', 'Color1', 'Gobo1', 'GoboRot1', 'Prism', 'Focus']],
  ['Fog machine', ['Fog']],
  ['Dimmer channel', ['Intensity']],
];

async function openMaker(from) {
  if (!MK.roles) MK.roles = await fetchJson('roles');
  MK.saved = null; MK.replace = false;
  if (from != null) {
    const d = await fetchJson('library/' + from);
    if (!d) return;
    const mine = SU.lib && SU.lib.fixtures[from] && SU.lib.fixtures[from].mine;
    MK.brand = d.brand; MK.model = mine ? d.model : d.model + ' (mine)'; MK.replace = !!mine;
    MK.chans = d.channels.map((c) => ({ name: c.name, role: c.role, default: c.default }));
  } else if (!MK.chans.length) {
    MK.chans = TEMPLATES[0][1].map((r) => ({ name: '', role: r, default: 0 }));
  }
  MK.vals = MK.chans.map((c) => c.default || 0);
  MK.addr = freeAddress(S.state, 1, MK.chans.length);
  setView('maker');
}
// the first address in `uni` with `n` channels no light uses (1 when the universe is full)
function freeAddress(s, uni, n) {
  const used = new Array(513).fill(false);
  for (const f of s.fixtures) if (f.universe === uni) for (let c = 0; c < Math.max(1, f.channels); c++) used[f.address + c] = true;
  for (let a = 1; a + n - 1 <= 512; a++) { let ok = true; for (let c = 0; c < n; c++) if (used[a + c]) { ok = false; break; } if (ok) return a; }
  return 1;
}
function rangeRows(c, k) {
  const rs = c.ranges || [];
  return `<div class="mk-ranges">
    <p class="small muted" style="margin:0">From the light's DMX chart: which values do what (a colour wheel's colours, gobos, programs, strobe). Colour and gobo rows become the wheel; programs and effects become one-tap buttons.</p>
    ${rs.map((r, j) => `<div class="row mk-range"><input type="number" min="0" max="255" value="${r.from}" data-mr="from" data-k="${k}" data-j="${j}" aria-label="From"> – <input type="number" min="0" max="255" value="${r.to}" data-mr="to" data-k="${k}" data-j="${j}" aria-label="To">
      <input type="text" maxlength="40" value="${esc(r.label)}" placeholder="What it does (Red, Strobe, Sound…)" data-mr="label" data-k="${k}" data-j="${j}" aria-label="What it does">
      ${MK.testing ? `<button class="chip" data-ui="mk-try:${k}:${j}">Try</button>` : ''}<button class="chip" data-ui="mk-rdel:${k}:${j}" aria-label="Remove">×</button></div>`).join('')}
    <div class="row"><button class="chip" data-ui="mk-radd:${k}">+ A row</button><span class="small muted">or split 0-255 into</span>
      <input type="number" min="2" max="32" value="8" id="mk-split-${k}" style="width:70px" aria-label="Rows"><button class="chip" data-ui="mk-split:${k}">equal rows</button></div></div>`;
}
const roleName = (r) => ((MK.roles || []).find((x) => x.id === r) || { name: r }).name;

VIEWS.maker = {
  key: () => JSON.stringify([MK.chans.map((c) => [c.role, c.name, c.default]), MK.roles && MK.roles.length, MK.addr, MK.uni, MK.testing, MK.saved, MK.replace]),
  html: (s) => {
    if (!MK.roles) { openMaker(); return '<div class="empty">Opening…</div>'; }
    const rows = MK.chans.map((c, k) => `<div class="mk-row">
        <span class="badge">${k + 1}</span>
        <select data-mk="role" data-k="${k}" aria-label="What channel ${k + 1} does">${MK.roles.map((r) => `<option value="${r.id}" ${r.id === c.role ? 'selected' : ''}>${esc(r.name)}</option>`).join('')}</select>
        <input type="text" data-mk="name" data-k="${k}" maxlength="40" placeholder="${esc(roleName(c.role))}" value="${esc(c.name)}" aria-label="Channel ${k + 1} name">
        <span class="row mk-btns"><button class="chip ${MK.open === k ? 'on' : ''}" data-ui="mk-ranges:${k}" title="What the values do (the chart's rows: 0-9 off, 10-19 red...)">Values${(c.ranges || []).length ? ' · ' + c.ranges.length : ''}</button><button class="chip" data-ui="mk-move:${k}:-1" ${k === 0 ? 'disabled' : ''} aria-label="Up">↑</button><button class="chip" data-ui="mk-move:${k}:1" ${k === MK.chans.length - 1 ? 'disabled' : ''} aria-label="Down">↓</button><button class="chip" data-ui="mk-del:${k}" aria-label="Remove">×</button></span>
        ${MK.open === k ? rangeRows(c, k) : ''}
        ${MK.testing ? `<div class="mk-test">${range({ val: `mk.vals.${k}`, local: `mk-${k}`, label: 'Test channel ' + (k + 1) })}<b class="num" data-text="mk.vals.${k}"></b></div>` : ''}
      </div>`).join('');
    return `<div class="view-head"><h1>Make a fixture</h1><button class="chip" data-view="setup">← Setup</button></div>
      <div class="two"><div style="display:grid;gap:var(--gap)">
        <section class="card"><h2>1 · Its name</h2>
          <div class="row"><input type="text" id="mk-brand" maxlength="40" placeholder="Brand (e.g. Stairville)" value="${esc(MK.brand)}" aria-label="Brand">
            <input type="text" id="mk-model" maxlength="60" placeholder="Model (e.g. LED PAR 56)" value="${esc(MK.model)}" aria-label="Model"></div>
          ${MK.replace ? '<div class="small muted">Changing one of your own fixtures: saving replaces it, and the lights of it in this location follow.</div>' : ''}</section>
        <section class="card"><div class="card-head"><h2>2 · Its channels, in order</h2><span class="small muted">${MK.chans.length} channel${MK.chans.length === 1 ? '' : 's'}</span></div>
          <p class="small muted" style="margin:0">The light's manual lists them (the "DMX chart"): channel 1 first. Pick what each one does.</p>
          <div class="chips">${TEMPLATES.map(([n], i) => `<button class="chip" data-ui="mk-tpl:${i}">${esc(n)}</button>`).join('')}</div>
          <div class="mk-rows">${rows}</div>
          <button class="btn" data-ui="mk-add">+ Add a channel</button></section>
      </div>
      <aside class="side" style="display:grid;gap:var(--gap)">
        <section class="card"><h2>3 · Test it</h2>
          <p class="small muted" style="margin:0">Set the light's DMX address to ${MK.addr} (on the light itself: A${String(MK.addr).padStart(3, '0')} or d${String(MK.addr).padStart(3, '0')}), then move the faders: each goes straight to the light, over everything.</p>
          <div class="row"><label class="small">DMX address <input type="number" min="1" max="512" value="${MK.addr}" data-ui-input="mk-addr"></label>
            ${s.universes > 1 ? `<label class="small">Universe <input type="number" min="1" max="${s.universes}" value="${MK.uni}" data-ui-input="mk-uni"></label>` : ''}</div>
          ${dip(MK.addr)}
          <div class="row"><button class="btn ${MK.testing ? 'on' : ''}" data-ui="mk-test">${MK.testing ? 'Stop testing' : 'Test with faders'}</button>${MK.testing ? '<button class="btn" data-ui="mk-zero">All to 0</button><button class="btn" data-ui="mk-full">All to full</button>' : ''}</div></section>
        <section class="card"><h2>4 · Save it</h2>
          <p class="small muted" style="margin:0">It goes with your own fixtures, first in the library. Gobo pictures, colour swatches and the AI helper are in the Fixture Creator on the computer.</p>
          <button class="btn primary" data-ui="mk-save">Save the fixture</button>
          ${MK.saved ? `<div class="pick-card"><b>Saved “${esc(MK.saved)}”</b><div class="row"><label class="small">How many <input type="number" id="mk-count" min="1" max="64" value="1"></label><button class="btn primary" data-ui="mk-patch">Add to my lights</button></div></div>` : ''}</section>
      </aside></div>`;
  },
};
DERIVE.push((s) => { s.mk = { vals: MK.vals }; });

function mkSend() {
  if (!MK.testing) return;
  postThrottled('mk', 'maker/test', { universe: MK.uni, address: MK.addr, values: MK.vals.slice(0, MK.chans.length) });
}
const mkRedraw = () => { S.lastKey = ''; render(); };
for (let k = 0; k < 64; k++) LOCAL[`mk-${k}`] = (v) => { MK.vals[k] = v; if (S.state) { S.state.mk.vals = MK.vals; patch(document, S.state); } mkSend(); };
UI['mk-tpl'] = (i) => { MK.chans = TEMPLATES[+i][1].map((r) => ({ name: '', role: r, default: 0 })); MK.vals = MK.chans.map(() => 0); mkRedraw(); mkSend(); };
UI['mk-add'] = () => { MK.chans.push({ name: '', role: 'Generic', default: 0 }); MK.vals.push(0); mkRedraw(); };
UI['mk-del'] = (k) => { MK.chans.splice(+k, 1); MK.vals.splice(+k, 1); mkRedraw(); mkSend(); };
UI['mk-move'] = (k, d) => {
  const i = +k, j = i + +d; if (j < 0 || j >= MK.chans.length) return;
  [MK.chans[i], MK.chans[j]] = [MK.chans[j], MK.chans[i]]; [MK.vals[i], MK.vals[j]] = [MK.vals[j], MK.vals[i]]; mkRedraw(); mkSend();
};
UI['mk-test'] = () => {
  MK.testing = !MK.testing;
  if (MK.testing) { while (MK.vals.length < MK.chans.length) MK.vals.push(0); mkSend(); } else post('maker/test/stop');
  mkRedraw();
};
UI['mk-zero'] = () => { MK.vals = MK.chans.map(() => 0); mkRedraw(); mkSend(); };
UI['mk-full'] = () => { MK.vals = MK.chans.map(() => 255); mkRedraw(); mkSend(); };
UI['mk-save'] = async () => {
  MK.brand = $('#mk-brand').value.trim(); MK.model = $('#mk-model').value.trim();
  const r = await call('maker/save', { brand: MK.brand, model: MK.model, channels: MK.chans, replace: MK.replace });
  if (r) { MK.saved = (MK.brand ? MK.brand + ' ' : '') + MK.model; MK.replace = true; SU.lib = null; mkRedraw(); }
};
UI['mk-patch'] = async () => {
  const lib = await fetchJson('library'); if (!lib) return;
  const d = lib.fixtures.find((x) => x.mine && x.model === MK.model && x.brand === MK.brand);
  if (!d) return toast('Find it under "My own fixtures" in Add lights');
  const r = await call('patch/add', { lib: d.i, count: +$('#mk-count').value || 1, address: MK.addr, universe: MK.uni });
  if (r) { if (MK.testing) { MK.testing = false; post('maker/test/stop'); } SU.lib = lib; SU.light = r.ids[0]; setView('setup'); }
};
UI['mk-open'] = (i) => openMaker(i === '' ? null : +i);
document.addEventListener('change', (e) => {
  const el = e.target;
  if (el.dataset.mk) {
    const c = MK.chans[+el.dataset.k]; if (!c) return;
    c[el.dataset.mk] = el.value;
    if (el.dataset.mk === 'role') mkRedraw();
  }
  if (el.dataset.uiInput === 'mk-addr') { MK.addr = Math.max(1, Math.min(512, +el.value || 1)); mkRedraw(); mkSend(); }
  if (el.dataset.uiInput === 'mk-uni') { MK.uni = Math.max(1, +el.value || 1); mkSend(); }
});
// leaving the maker stops the test
const mkSetView = setView;
setView = (v) => { if (S.view === 'maker' && v !== 'maker' && MK.testing) { MK.testing = false; post('maker/test/stop'); } mkSetView(v); };
// what is typed is kept as it is typed (the screen is drawn again when channels change)
document.addEventListener('input', (e) => {
  const el = e.target;
  if (el.id === 'mk-brand') MK.brand = el.value;
  if (el.id === 'mk-model') MK.model = el.value;
  if (el.dataset.mk === 'name') { const c = MK.chans[+el.dataset.k]; if (c) c.name = el.value; }
});

UI['prop-add'] = async (k) => { const r = await call('room/prop/add', { preset: +k }); if (r) { RM.prop = r.prop; pollRoom(); } };
UI['prop-pick'] = (i) => { RM.prop = +i < 0 ? null : +i; S.lastKey = ''; render(); };
UI['prop-rename'] = () => roomPost(`room/prop/${RM.prop}`, { name: $('#prop-name').value });
UI['prop-turn'] = (d) => { const p = RM.data.props[RM.prop]; if (p) roomPost(`room/prop/${RM.prop}`, { turn: p.turn + +d }); };
UI['prop-copy'] = async () => { const r = await call(`room/prop/${RM.prop}/copy`); if (r) { RM.prop = r.prop; pollRoom(); } };
UI['prop-remove'] = async () => { if (await confirmIt('Take it out of the room?', 'Lights standing on it go down to the floor.', 'Take it out')) { const i = RM.prop; RM.prop = null; roomPost(`room/prop/${i}/remove`); } };
document.addEventListener('change', (e) => {
  const el = e.target;
  if (el.dataset.uiInput === 'prop-size' && RM.prop != null) {
    const p = RM.data.props[RM.prop]; const size = p.size.slice(); size[+el.dataset.k] = Math.max(5, +el.value || 5) / 100;
    roomPost(`room/prop/${RM.prop}`, { size });
  }
  if (el.dataset.uiInput === 'prop-z' && RM.prop != null) roomPost(`room/prop/${RM.prop}`, { z: Math.max(0, +el.value || 0) / 100 });
});

UI['mk-ranges'] = (k) => { MK.open = MK.open === +k ? null : +k; mkRedraw(); };
UI['mk-radd'] = (k) => {
  const c = MK.chans[+k]; c.ranges = c.ranges || [];
  const last = c.ranges[c.ranges.length - 1];
  const from = last ? Math.min(255, last.to + 1) : 0;
  c.ranges.push({ from, to: Math.min(255, from + 9), label: '' }); mkRedraw();
};
UI['mk-rdel'] = (k, j) => { MK.chans[+k].ranges.splice(+j, 1); mkRedraw(); };
UI['mk-split'] = (k) => {
  const n = Math.max(2, Math.min(32, +$('#mk-split-' + k).value || 8)), c = MK.chans[+k];
  c.ranges = Array.from({ length: n }, (_, i) => ({ from: Math.round(i * 256 / n), to: Math.round((i + 1) * 256 / n) - 1, label: (c.ranges && c.ranges[i] && c.ranges[i].label) || '' }));
  mkRedraw();
};
UI['mk-try'] = (k, j) => { const r = MK.chans[+k].ranges[+j]; MK.vals[+k] = Math.round((r.from + r.to) / 2); mkRedraw(); mkSend(); };
document.addEventListener('input', (e) => {
  const el = e.target; if (!el.dataset.mr) return;
  const r = MK.chans[+el.dataset.k].ranges[+el.dataset.j]; if (!r) return;
  r[el.dataset.mr] = el.dataset.mr === 'label' ? el.value : Math.max(0, Math.min(255, +el.value || 0));
});
