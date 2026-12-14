// lz-streamer · Oberfläche. Ohne Build-Schritt, ohne Abhängigkeiten.
'use strict';

const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const fmt = new Intl.NumberFormat('de-DE', { maximumFractionDigits: 1 });
const fmt0 = new Intl.NumberFormat('de-DE', { maximumFractionDigits: 0 });

let cfg = null;          // aktuelle Konfiguration (Quelle der Wahrheit: Formular)
let last = null;         // letzter /api/state
let saveTimer = 0;
let pendingSave = Promise.resolve();
let quick = true, busy = false, setupChoice = null;

// ---------- Darstellung ----------
function setTheme(t) {
  const r = document.documentElement;
  t === 'auto' ? delete r.dataset.theme : (r.dataset.theme = t);
  $$('.themes button').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.t === t)));
  try { localStorage.setItem('theme', t); } catch {}
}
$$('.themes button').forEach(b => b.addEventListener('click', () => setTheme(b.dataset.t)));
setTheme((() => { try { return localStorage.getItem('theme') || 'auto'; } catch { return 'auto'; } })());

function toast(text) {
  const t = $('#toast');
  t.textContent = text;
  t.dataset.show = '';
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => delete t.dataset.show, 3200);
}

// ---------- Konfiguration <-> Formular ----------
const get = (o, p) => p.split('.').reduce((a, k) => (a == null ? a : a[k]), o);
function set(o, p, v) {
  const ks = p.split('.'); const last = ks.pop();
  ks.reduce((a, k) => (a[k] ??= {}), o)[last] = v;
}

function fillForm() {
  for (const el of $$('[data-path]')) {
    if (el === document.activeElement) continue;
    const v = get(cfg, el.dataset.path);
    if (el.type === 'checkbox') el.checked = !!v;
    else el.value = v ?? '';
  }
  for (const seg of $$('[data-seg]')) {
    const v = get(cfg, seg.dataset.seg);
    $$('button', seg).forEach(b => b.setAttribute('aria-pressed', String(b.dataset.v === v)));
  }
  const v = cfg.encoder.video;
  const key = `${v.width}x${v.height}@${v.fps}`;
  const sel = $('#format');
  if (![...sel.options].some(o => o.value === key)) sel.add(new Option(`${v.width}×${v.height} ${v.fps} fps`, key));
  sel.value = key;
  if (document.activeElement !== $('#bitrate')) $('#bitrate').value = fmt.format(v.bitrate_kbps / 1000);
  if (document.activeElement !== $('#hls-ladder')) $('#hls-ladder').value = (cfg.encoder.hls?.ladder || []).map(r => r.bitrate_kbps ? `${r.height}:${r.bitrate_kbps}` : `${r.height}`).join(', ');
  applyVisibility();
}

function applyVisibility() {
  for (const el of $$('[data-show-mode]')) {
    const [p, want] = el.dataset.showMode.split('=');
    el.hidden = !want.split('|').includes(String(get(cfg, p)));
  }
  const role = cfg.role;
  $$('[data-role]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.role === role)));
  $('#enc-form').hidden = role !== 'encoder';
  $('#source-settings').hidden = role !== 'encoder';
  $('#setup-mode').hidden = role !== 'encoder' || view !== 'betrieb';
  document.body.classList.toggle('quick', quick && role === 'encoder');
  $('#dec-form').hidden = role !== 'decoder';
  $('#enc-device-field').hidden = ['test', 'file', 'srt', 'udp', 'rtp', 'rtmp'].includes(cfg.encoder.input.kind);
}

function readField(el) {
  if (el.type === 'checkbox') return el.checked;
  if ('num' in el.dataset) { const n = parseInt(el.value, 10); return Number.isFinite(n) ? n : 0; }
  return el.value;
}

function changed(path, value) {
  if (quick && path === 'encoder.input.kind' && value === 'uvc') {
    cfg.encoder.input.uvc_audio = true;
    $('[data-path="encoder.input.uvc_audio"]').checked = true;
  }
  set(cfg, path, value);
  applyVisibility();
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => save(), 450);
}

function save(next = cfg) {
  const body = JSON.stringify(next), original = JSON.stringify(cfg);
  // Serialize writes so that a slow source change cannot undo the start preset.
  pendingSave = pendingSave.then(async () => {
    const r = await fetch('/api/config', { method: 'PUT', headers: { 'content-type': 'application/json' }, body });
    if (!r.ok) throw new Error();
    const saved = await api('GET', '/api/config');
    if (original === JSON.stringify(cfg) || busy) { cfg = saved; fillForm(); }
    if (last?.runtime?.running) toast('Gespeichert – Kanal startet mit den neuen Einstellungen neu');
    return true;
  }).catch(() => { toast('Speichern fehlgeschlagen'); return false; });
  return pendingSave;
}

for (const el of $$('[data-path]')) {
  const ev = el.tagName === 'SELECT' || el.type === 'checkbox' ? 'change' : 'input';
  el.addEventListener(ev, () => changed(el.dataset.path, readField(el)));
}
for (const seg of $$('[data-seg]')) {
  seg.addEventListener('click', e => {
    const b = e.target.closest('button'); if (!b) return;
    $$('button', seg).forEach(x => x.setAttribute('aria-pressed', String(x === b)));
    changed(seg.dataset.seg, b.dataset.v);
  });
}
// ABR-Stufen als „720:4000, 480“ (ohne Bitrate: geschätzt)
$('#hls-ladder').addEventListener('input', e => {
  const ladder = e.target.value.split(/[,;\s]+/).filter(Boolean).map(t => {
    const [h, b] = t.split(':').map(x => parseInt(x, 10));
    return { height: Number.isFinite(h) ? h : 0, bitrate_kbps: Number.isFinite(b) ? b : 0 };
  }).filter(r => r.height > 0);
  changed('encoder.hls.ladder', ladder);
});
$('#format').addEventListener('change', e => {
  const [, w, h, f] = e.target.value.match(/(\d+)x(\d+)@(\d+)/);
  Object.assign(cfg.encoder.video, { width: +w, height: +h, fps: +f, ntsc: false });
  if (+w > 1920 && cfg.encoder.video.bitrate_kbps < 15000) cfg.encoder.video.bitrate_kbps = cfg.encoder.video.codec === 'h265' ? 15000 : 25000;
  fillForm();
  changed('encoder.video.width', +w);
});
$('#bitrate').addEventListener('input', e => {
  const n = parseFloat(e.target.value.replace(',', '.'));
  if (Number.isFinite(n) && n > 0) changed('encoder.video.bitrate_kbps', Math.round(n * 1000));
});
$$('[data-role]').forEach(b => b.addEventListener('click', () => {
  if (cfg.role === b.dataset.role) return;
  changed('role', b.dataset.role);
}));

// ---------- Aktionen ----------
$('#btn-main').addEventListener('click', async () => {
  const running = last?.runtime?.running;
  try {
    if (!running && last.user.role !== 'operator') { clearTimeout(saveTimer); if (!await save()) return; }
    await api('POST', running ? '/api/stop' : '/api/start');
    poll();
  } catch (e) { toast(e.message); }
});
$('#btn-signal').addEventListener('click', async e => {
  const lost = e.currentTarget.getAttribute('aria-pressed') !== 'true';
  e.currentTarget.setAttribute('aria-pressed', String(lost));
  e.currentTarget.textContent = lost ? 'Eingang wieder freigeben' : 'Signalverlust testen';
  await fetch('/api/signal', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ lost }) });
});

// ---------- Anzeige ----------
function tile(label, value, unit = '', state = '') {
  return `<div class="tile" ${state ? `data-s="${state}"` : ''}><b>${value}${unit ? `<small>${unit}</small>` : ''}</b><span>${label}</span></div>`;
}
const dash = '–';
function dur(s) {
  if (!s) return dash;
  const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), x = Math.floor(s % 60);
  return h ? `${h}:${String(m).padStart(2, '0')}:${String(x).padStart(2, '0')}` : `${m}:${String(x).padStart(2, '0')}`;
}

function render(st) {
  last = st;
  const rt = st.runtime, s = rt.status, role = st.config.role;
  if (!cfg) {
    cfg = structuredClone(st.config);
    const r = cfg.encoder.rtmp;
    setSetup(setupChoice ?? (cfg.role === 'encoder' && (!rt.running || r.skip_srt || r.enabled)));
    loadPreset();
    fillForm();
  }

  // fehlende Bausteine
  $('#missing').hidden = !st.missing.length;
  $('#missing').textContent = st.missing.join(' ');

  // Geräte- und Encoderlisten
  fillSelect($('#enc-device'), st.devices.filter(d => d.direction === 'input'), cfg.encoder.input.device);
  fillSelect($('#dec-device'), st.devices.filter(d => d.direction === 'output'), cfg.decoder.device);
  const codec = cfg.encoder.video.codec;
  const encs = st.caps[codec] || [];
  const es = $('#enc-encoder');
  const want = ['auto', ...encs.map(e => e.factory)].join();
  if (es.dataset.list !== want) {
    es.innerHTML = '<option value="auto">Automatisch (Hardware zuerst)</option>' +
      encs.map(e => `<option value="${e.factory}">${e.label}</option>`).join('');
    es.dataset.list = want;
    es.value = cfg.encoder.video.encoder;
  }
  $('#detected').textContent = st.devices.some(d => d.direction === 'input')
    ? `Erkannt: ${st.devices.filter(d => d.direction === 'input').map(d => d.name).join(', ')} · bei „Automatisch“: ${st.detected_input}`
    : 'Keine DeckLink/UltraStudio gefunden – „Automatisch“ sendet das Testbild.';

  // Hinweise
  const hints = st.hints.map(h => `<li data-l="${h.level}">${esc(h.text)}</li>`).join('');
  $('#enc-hints').innerHTML = role === 'encoder' ? hints : '';
  $('#dec-hints').innerHTML = role === 'decoder' ? hints : '';

  // Bühne
  const running = rt.running, live = running && !!s;
  const btn = $('#btn-main');
  btn.textContent = running ? 'Stoppen' : (role === 'encoder' ? 'Senden starten' : 'Empfang starten');
  running ? (btn.dataset.live = '') : delete btn.dataset.live;
  $('#chip-live').hidden = !live;
  $('#chip-live').textContent = role === 'encoder' ? 'Live' : 'Empfang';
  $('#btn-signal').hidden = !(live && role === 'encoder');

  const sig = $('#chip-signal');
  sig.hidden = !live;
  if (live) {
    if (s.standby) { sig.dataset.s = 'warn'; sig.textContent = 'Kein Signal – Standbild läuft'; }
    else if (s.signal === 'ok') { sig.dataset.s = 'ok'; sig.textContent = s.input_format ? `Signal ${s.input_format}` : 'Signal ok'; }
    else { sig.dataset.s = 'warn'; sig.textContent = role === 'decoder' ? 'Warte auf Bild' : 'Signal unklar'; }
  }
  const peer = $('#chip-peer');
  peer.hidden = !live;
  if (live) {
    peer.dataset.s = s.srt.connected ? 'ok' : 'warn';
    peer.textContent = s.srt.connected ? (s.srt.peers > 1 ? `${s.srt.peers} Gegenstellen` : 'Gegenstelle verbunden') : 'Keine Gegenstelle';
  }
  const srt = role === 'encoder' ? st.config.encoder.srt : st.config.decoder.srt;
  const target = srt.mode !== 'listener' ? `${srt.host || '127.0.0.1'}:${srt.port}` : `Port ${srt.port}`;
  $('#stage-title').textContent = !running ? 'Bereit' : !s ? rt.phase.replace(/^./, c => c.toUpperCase()) : (role === 'encoder' ? 'Sendet' : 'Empfängt');
  $('#stage-sub').textContent = !running
    ? (role === 'encoder' ? `${st.detected_input} → SRT ${srt.mode === 'caller' ? 'an ' + target : 'wartet auf ' + target}` : `SRT ${srt.mode === 'caller' ? 'von ' + target : 'wartet auf ' + target}`)
    : !s ? (rt.last_error ? `Letzter Fehler: ${rt.last_error}` : 'Kanal startet …')
    : role === 'encoder' ? `${s.input} · ${s.encoder_label}${s.rtmp ? ' · RTMP ' + s.rtmp : ''}` : `${s.input}${s.resolution ? ' · ' + s.resolution : ''}`;

  updatePreview(st);
  // Kennzahlen
  const q = s?.srt;
  const lostState = q && q.lost > 0 ? 'warn' : '';
  $('#tiles').innerHTML = role === 'encoder' ? [
    tile('Bitrate', s ? fmt.format(s.bitrate_kbps / 1000) : dash, s ? 'Mbit/s' : ''),
    tile('Laufzeit (RTT)', q?.rtt_ms != null ? fmt.format(q.rtt_ms) : dash, q?.rtt_ms != null ? 'ms' : ''),
    tile('Verloren / wiederholt', q ? `${fmt0.format(q.lost)} / ${fmt0.format(q.retransmitted)}` : dash, '', lostState),
    tile(s?.encoder_hw ? 'Encoder · Hardware' : 'Encoder', s ? esc((s.encoder || '').replace(/_/g, ' ')) : dash),
    tile('Bilder/s', s ? fmt.format(s.fps) : dash),
    tile('Sendezeit', dur(s?.uptime_s)),
    tile('Neustarts', fmt0.format(rt.restarts), '', rt.restarts ? 'warn' : ''),
  ].join('') : [
    tile('Bilder/s', s ? fmt.format(s.fps) : dash),
    tile('Format', s?.resolution ? esc(s.resolution) : dash),
    tile('Bitrate', s ? fmt.format(s.bitrate_kbps / 1000) : dash, s ? 'Mbit/s' : ''),
    tile('Laufzeit (RTT)', q?.rtt_ms != null ? fmt.format(q.rtt_ms) : dash, q?.rtt_ms != null ? 'ms' : ''),
    tile('Verloren', q ? fmt0.format(q.lost) : dash, '', lostState),
    tile('Empfangszeit', dur(s?.uptime_s)),
    tile('Neustarts', fmt0.format(rt.restarts), '', rt.restarts ? 'warn' : ''),
  ].join('');

  // ABR-Stufen und Hochladen
  const abr = (s?.abr || []).map(r => `${esc(r.resolution)} ${fmt.format(r.fps)} Bilder/s`).join(' · ');
  const up = s?.hls_upload;
  $('#hls-state').textContent = [abr && `Stufen: ${abr}`, up && `Hochgeladen: ${fmt0.format(up.uploaded)} Dateien${up.last_error ? ` – Fehler: ${up.last_error}` : ''}`].filter(Boolean).join(' – ');

  // Ereignisse (neueste oben)
  $('#ev-restarts').textContent = rt.restarts ? `${rt.restarts} Neustart${rt.restarts > 1 ? 's' : ''}` : '';
  $('#events').innerHTML = rt.events.slice().reverse().map(e =>
    `<li data-l="${e.level}"><time>${new Date(e.at_ms).toLocaleTimeString('de-DE')}</time><span>${esc(e.text)}</span></li>`).join('')
    || '<li><time></time><span>Noch nichts passiert.</span></li>';
}


function fillSelect(sel, devices, current) {
  const key = devices.map(d => d.device + d.name).join('|');
  if (sel.dataset.key === key) return;
  sel.dataset.key = key;
  sel.innerHTML = devices.length
    ? devices.map(d => `<option value="${d.device}">${esc(d.name)} (Nr. ${d.device})</option>`).join('')
    : '<option value="0">Kein Gerät gefunden (Nr. 0)</option>';
  sel.value = String(current);
}

function esc(s) { return String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]); }

async function poll() {
  try {
    const r = await fetch('/api/state');
    if (r.status === 401) { showLogin(); return; }
    render(await r.json());
  } catch {
    $('#stage-title').textContent = 'Keine Verbindung';
    $('#stage-sub').textContent = 'Der lz-streamer-Dienst antwortet nicht. Läuft er noch?';
  }
}
poll();
setInterval(poll, 1000);

// ================================================================ Listen-Editoren
function rowEditor(host, items, fields, onChange, removeLabel) {
  host.innerHTML = '';
  items.forEach((item, i) => {
    const row = document.createElement('div');
    row.className = 'edit-row';
    for (const f of fields) {
      if (f.show && !f.show(item)) continue;
      const lab = document.createElement('label');
      lab.className = f.type === 'check' ? 'switch' : 'field';
      let el;
      if (f.type === 'select') {
        el = document.createElement('select');
        for (const [v, t] of (typeof f.options === 'function' ? f.options(item) : f.options)) el.add(new Option(t, v));
        el.value = String(f.get ? f.get(item) : item[f.key]);
      } else if (f.type === 'check') {
        el = document.createElement('input'); el.type = 'checkbox';
        el.checked = !!(f.get ? f.get(item) : item[f.key]);
      } else if (f.type === 'days') {
        el = document.createElement('div'); el.className = 'days';
        ['Mo', 'Di', 'Mi', 'Do', 'Fr', 'Sa', 'So'].forEach((d, k) => {
          const b = document.createElement('button'); b.type = 'button'; b.textContent = d;
          b.setAttribute('aria-pressed', String(item.days.includes(k + 1)));
          b.onclick = () => {
            item.days = item.days.includes(k + 1) ? item.days.filter(x => x !== k + 1) : [...item.days, k + 1].sort();
            b.setAttribute('aria-pressed', String(item.days.includes(k + 1)));
            onChange();
          };
          el.append(b);
        });
      } else {
        el = document.createElement('input');
        el.value = f.get ? f.get(item) : (item[f.key] ?? '');
        if (f.placeholder) el.placeholder = f.placeholder;
        if (f.type === 'password') el.type = 'password';
      }
      if (f.type !== 'days') {
        el.className = f.type === 'check' ? '' : 'input';
        const ev = f.type === 'select' || f.type === 'check' ? 'change' : 'input';
        el.addEventListener(ev, () => {
          const raw = f.type === 'check' ? el.checked : el.value;
          if (f.set) f.set(item, raw); else item[f.key] = f.num ? (parseFloat(String(raw).replace(',', '.')) || 0) : raw;
          if (f.rerender) rowEditor(host, items, fields, onChange, removeLabel);
          onChange();
        });
      }
      if (f.type === 'check') { lab.append(el, ' ' + f.label); }
      else { const sp = document.createElement('span'); sp.textContent = f.label; lab.append(sp, el); }
      row.append(lab);
    }
    const del = document.createElement('button');
    del.type = 'button'; del.className = 'btn btn--danger'; del.textContent = removeLabel;
    del.onclick = () => { items.splice(i, 1); rowEditor(host, items, fields, onChange, removeLabel); onChange(); };
    row.append(del);
    host.append(row);
  });
}

const trackFields = [
  { key: 'name', label: 'Name' },
  { key: 'language', label: 'Sprache', placeholder: 'deu' },
  { key: 'layout', label: 'Format', type: 'select', options: [['stereo', 'Stereo'], ['mono', 'Mono']] },
  { key: 'channels', label: 'Kanäle', get: t => t.channels.join(','), set: (t, v) => { t.channels = String(v).split(/[ ,;]+/).map(Number).filter(n => n > 0); } },
  { key: 'gain_db', label: 'Pegel (dB)', num: true },
  { key: 'bitrate_kbps', label: 'kbit/s', num: true },
  { key: 'mute', label: 'Stumm', type: 'check' },
  { key: 'lev', label: 'Lautheit regeln', type: 'check', rerender: true, get: t => t.leveler?.enabled, set: (t, v) => { t.leveler = { ...(t.leveler || {}), enabled: v }; } },
  { key: 'levt', label: 'Ziel (LUFS)', show: t => t.leveler?.enabled, get: t => t.leveler.target, set: (t, v) => { t.leveler.target = parseFloat(String(v).replace(',', '.')) || -23; } },
  { key: 'levp', label: 'Regelung', type: 'select', show: t => t.leveler?.enabled, options: [['soft', 'sanft'], ['mid', 'mittel'], ['hard', 'schnell']], get: t => t.leveler.preset, set: (t, v) => { t.leveler.preset = v; } },
  { key: 'cs', label: 'Klare Sprache', type: 'check', rerender: true, get: t => t.clear_speech?.enabled, set: (t, v) => { t.clear_speech = { residual_db: -9, keep_singing: true, ...(t.clear_speech || {}), enabled: v }; } },
  { key: 'csr', label: 'Rest (dB)', show: t => t.clear_speech?.enabled, get: t => t.clear_speech.residual_db, set: (t, v) => { const n = parseFloat(String(v).replace(',', '.')); t.clear_speech.residual_db = Number.isFinite(n) ? Math.min(0, n) : -9; } },
  { key: 'csg', label: 'Bei Gesang nicht absenken', type: 'check', show: t => t.clear_speech?.enabled, get: t => t.clear_speech.keep_singing, set: (t, v) => { t.clear_speech.keep_singing = v; } },
  { key: 'plug', label: 'Plugin (VST3/CLAP/AU)', type: 'select', options: t => pluginOptions(t), get: t => t.plugins?.find(p => p.enabled)?.path || '', set: (t, v) => { t.plugins = v ? [{ enabled: true, path: v }] : []; } },
];
let installedPlugins = [];
function pluginOptions(t) {
  const opts = [['', 'keins'], ...installedPlugins.map(p => [p.id, p.format === 'au' ? `${p.name} (AU)` : p.format === 'clap' ? `${p.name} (CLAP)` : p.name])];
  // gespeichertes Plugin, das hier nicht installiert ist, trotzdem zeigen
  for (const p of t.plugins || []) if (p.path && !opts.some(o => o[0] === p.path)) opts.push([p.path, p.path.split(/[\\/]/).pop().replace(/\.(vst3|clap)$/, '') + ' (fehlt)']);
  return opts;
}
async function loadPlugins() {
  try {
    const r = await (await fetch('/api/plugins')).json();
    installedPlugins = r.plugins || [];
    const h = $('#plugin-hint');
    if (h) h.textContent = r.scanning ? 'Plugins werden geprüft …'
      : `${installedPlugins.length} Plugins geprüft` + ((r.blocked || []).length ? ` · gesperrt (stürzten beim Prüfen ab oder hingen): ${r.blocked.map(b => b.name).join(', ')}` : '');
    if (cfg && !$('#tracks').contains(document.activeElement)) renderEditors();
    if (r.scanning) setTimeout(loadPlugins, 2000);
  } catch { /* ohne Liste bleibt die Auswahl leer */ }
}
loadPlugins();
$('#plugin-scan').onclick = async () => { await fetch('/api/plugins/scan', { method: 'POST' }); setTimeout(loadPlugins, 300); };
const outputFields = [
  { key: 'enabled', label: 'An', type: 'check' },
  { key: 'name', label: 'Name' },
  { key: 'kind', label: 'Art', type: 'select', options: [['srt', 'SRT'], ['udp', 'UDP (TS)'], ['rtp', 'RTP (TS)'], ['rist', 'RIST']], rerender: true },
  { key: 'mode', label: 'SRT-Modus', type: 'select', options: [['caller', 'An Ziel senden'], ['listener', 'Auf Gegenstelle warten']], show: o => o.kind === 'srt', get: o => o.srt.mode, set: (o, v) => { o.srt.mode = v; } },
  { key: 'shost', label: 'Ziel', show: o => o.kind === 'srt', get: o => o.srt.host, set: (o, v) => { o.srt.host = v; } },
  { key: 'sport', label: 'Port', show: o => o.kind === 'srt', get: o => o.srt.port, set: (o, v) => { o.srt.port = parseInt(v, 10) || 0; } },
  { key: 'host', label: 'Ziel (auch Multicast)', show: o => o.kind !== 'srt' },
  { key: 'port', label: 'Port', num: true, show: o => o.kind !== 'srt' },
  { key: 'multicast_iface', label: 'Netzwerkkarte (z. B. en0)', show: o => ['udp','rtp'].includes(o.kind) },
  { key: 'ttl', label: 'Multicast TTL', num:true, show: o => ['udp','rtp'].includes(o.kind) },
  { key: 'sfec', label: 'SRT-FEC', show: o => o.kind === 'srt', get: o => o.srt.fec || '', set: (o, v) => { o.srt.fec = v; } },
  { key: 'rist_paths', label: 'Weitere Wege (Host:Port, …)', show: o => o.kind === 'rist' },
];
function renderEditors() {
  rowEditor($('#replacements'), cfg.encoder.captions.asr.replacements, [{ key: 'from', label: 'erkannt' }, { key: 'to', label: 'geschrieben' }],
    () => changed('encoder.captions.asr.replacements', cfg.encoder.captions.asr.replacements), 'Entfernen');
  rowEditor($('#tracks'), cfg.encoder.audio.tracks, trackFields, () => changed('encoder.audio.tracks', cfg.encoder.audio.tracks), 'Entfernen');
  rowEditor($('#outputs'), cfg.encoder.outputs, outputFields, () => changed('encoder.outputs', cfg.encoder.outputs), 'Entfernen');
}
$('#add-replacement').onclick = () => {
  cfg.encoder.captions.asr.replacements.push({ from: '', to: '' });
  renderEditors(); changed('encoder.captions.asr.replacements', cfg.encoder.captions.asr.replacements);
};
$('#add-track').onclick = () => {
  const n = cfg.encoder.audio.tracks.length;
  cfg.encoder.audio.tracks.push({ name: `Ton ${n + 1}`, language: 'und', layout: 'stereo', channels: [2 * n + 1, 2 * n + 2], gain_db: 0, mute: false, bitrate_kbps: 192, leveler: { enabled: false, target: -23, preset: 'mid', ceiling: -1, range_db: 15, freeze_below: -45 } });
  renderEditors(); changed('encoder.audio.tracks', cfg.encoder.audio.tracks);
};
// Klare Sprache: gleiche Quelle wie die erste Spur, Rest −9 dB, mit Lautheitsregelung
$('#add-clear-speech').onclick = () => {
  const src = cfg.encoder.audio.tracks[0] || { language: 'deu', layout: 'stereo', channels: [1, 2] };
  cfg.encoder.audio.tracks.push({ name: 'Klare Sprache', language: src.language, layout: src.layout, channels: [...src.channels], gain_db: 0, mute: false, bitrate_kbps: 128,
    leveler: { enabled: true, target: -23, preset: 'mid', ceiling: -1, range_db: 15, freeze_below: -45 }, plugins: [],
    clear_speech: { enabled: true, residual_db: -9, keep_singing: true } });
  renderEditors(); changed('encoder.audio.tracks', cfg.encoder.audio.tracks);
};
$('#add-output').onclick = () => {
  cfg.encoder.outputs.push({ enabled: true, name: `Ausgang ${cfg.encoder.outputs.length + 2}`, kind: 'srt', srt: { mode: 'caller', host: '', port: 9001, latency_ms: 120, passphrase: '', streamid: '' }, host: '239.0.0.1', port: 5000, ttl: 16 });
  renderEditors(); changed('encoder.outputs', cfg.encoder.outputs);
};
// ---------------- Weitere Kanäle
const channelFields = [
  { key: 'autostart', label: 'Mitstarten', type: 'check' },
  { key: 'name', label: 'Name' },
  { key: 'input', label: 'Eingang', type: 'select', options: [['test', 'Testbild'], ['decklink', 'DeckLink'], ['uvc', 'USB-Video'], ['srt', 'SRT'], ['udp', 'UDP'], ['file', 'Datei']], get: c => c.encoder.input.kind, set: (c, v) => { c.encoder.input.kind = v; } },
  { key: 'device', label: 'Gerät Nr.', get: c => c.encoder.input.device ?? 0, set: (c, v) => { c.encoder.input.device = parseInt(v, 10) || 0; } },
  { key: 'mode', label: 'SRT-Modus', type: 'select', options: [['listener', 'Auf Gegenstelle warten'], ['caller', 'An Ziel senden']], get: c => c.encoder.srt.mode, set: (c, v) => { c.encoder.srt.mode = v; } },
  { key: 'host', label: 'Ziel', get: c => c.encoder.srt.host, set: (c, v) => { c.encoder.srt.host = v; } },
  { key: 'port', label: 'SRT-Port', get: c => c.encoder.srt.port, set: (c, v) => { c.encoder.srt.port = parseInt(v, 10) || 0; } },
  { key: 'rate', label: 'kbit/s', get: c => c.encoder.video.bitrate_kbps, set: (c, v) => { c.encoder.video.bitrate_kbps = parseInt(v, 10) || 0; } },
];
function renderChannelEditor() {
  if (!cfg.channels) cfg.channels = [];
  rowEditor($('#channels'), cfg.channels, channelFields, () => changed('channels', cfg.channels), 'Entfernen');
}
$('#add-channel').onclick = () => {
  if (!cfg.channels) cfg.channels = [];
  const enc = structuredClone(cfg.encoder);
  enc.outputs = []; enc.rtmp.enabled = false; enc.hls.enabled = false; enc.record.enabled = false; enc.rsp.enabled = false;
  enc.srt.port = (cfg.encoder.srt.port || 9000) + cfg.channels.length + 1;
  cfg.channels.push({ name: `Kanal ${cfg.channels.length + 2}`, autostart: false, role: 'encoder', encoder: enc, decoder: structuredClone(cfg.decoder) });
  renderChannelEditor(); changed('channels', cfg.channels);
};
async function pollChannels() {
  try {
    const r = await fetch('/api/channels');
    if (!r.ok) return;
    const list = (await r.json()).channels || [];
    $('#channels-state').innerHTML = list.map(c => `<li><span>${esc(c.name)} <small>${esc(c.phase)}${c.status ? ` · ${fmt0.format(c.status.fps)} Bilder/s · ${fmt0.format(c.status.bitrate_kbps)} kbit/s` : ''}${c.restarts ? ` · ${c.restarts} Neustarts` : ''}${c.last_error ? ` · ${esc(c.last_error)}` : ''}</small></span>
      <button class="btn btn--soft" data-ch="${c.index}" data-act="${c.running ? 'stop' : 'start'}">${c.running ? 'Stoppen' : 'Starten'}</button></li>`).join('');
    $$('#channels-state [data-ch]').forEach(b => b.onclick = async () => { await api('POST', `/api/channels/${b.dataset.ch}/${b.dataset.act}`); pollChannels(); });
  } catch { /* Dienst kurz weg */ }
}
setInterval(pollChannels, 2000);
pollChannels();
const _fillForm = fillForm;
fillForm = function () { _fillForm(); if (!['#tracks', '#outputs', '#replacements'].some(id => $(id).contains(document.activeElement))) renderEditors(); if (!$('#channels').contains(document.activeElement)) renderChannelEditor(); };

// ================================================================ Ansichten
let view = 'betrieb';
$$('[data-view]').forEach(b => b.addEventListener('click', () => {
  view = b.dataset.view;
  $$('[data-view]').forEach(x => x.setAttribute('aria-pressed', String(x === b)));
  $('#view-betrieb').hidden = view !== 'betrieb';
  $('#view-verwaltung').hidden = view !== 'verwaltung';
  $('#role-seg').hidden = view !== 'betrieb';
  $('#setup-mode').hidden = view !== 'betrieb' || cfg?.role !== 'encoder';
  if (view === 'verwaltung') loadAdmin();
}));

async function api(method, url, body) {
  const r = await fetch(url, { method, headers: body !== undefined ? { 'content-type': 'application/json' } : {}, body: body !== undefined ? JSON.stringify(body) : undefined });
  if (r.status === 401) { showLogin(); throw new Error('login'); }
  const j = await r.json().catch(() => ({}));
  if (!r.ok) { toast(j.error || 'Fehlgeschlagen'); throw new Error(j.error); }
  return j;
}

// ---------------- Anmeldung
function showLogin() { const d = $('#login'); if (!d.open) d.showModal(); }
$('#login-form').addEventListener('submit', async e => {
  e.preventDefault();
  const r = await fetch('/api/login', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name: $('#l-name').value, password: $('#l-pw').value }) });
  if (r.ok) { $('#login').close(); $('#l-err').textContent = ''; cfg = null; poll(); }
  else $('#l-err').textContent = 'Name oder Passwort falsch.';
});
$('#logout').onclick = async () => { await fetch('/api/logout', { method: 'POST' }); location.reload(); };

// ---------------- Verwaltung laden
let settings = null;
async function loadAdmin() {
  try {
    renderModels(await api('GET', '/api/models'));
    const [presets, s, recs, imgs, users, stats, me] = await Promise.all([
      api('GET', '/api/presets'), api('GET', '/api/settings'), api('GET', '/api/recordings'),
      api('GET', '/api/standby'), api('GET', '/api/users'), api('GET', '/api/stats?minutes=60'), api('GET', '/api/me')]);
    settings = s;
    $('#auto-delete').checked = !!s.delete_oldest_recordings;
    renderPresets(presets); renderSchedule(presets); renderAlarmFields(); renderMail(); renderRecordings(recs);
    renderStandby(imgs); renderUsers(users, me); renderChart(stats);
    renderTls(await api('GET', '/api/tls'));
    uploads = await api('GET', '/api/uploads'); renderUploadSettings();
  } catch {}
}

function renderPresets(list) {
  $('#presets').innerHTML = list.map(p => `<li><span>${esc(p.name)} ${p.builtin ? '<small>Vorlage</small>' : ''}</span>
    <button class="btn btn--soft" data-load="${esc(p.name)}">Laden</button>${p.builtin ? '' : `<button class="btn btn--danger" data-del="${esc(p.name)}">Löschen</button>`}</li>`).join('');
  $$('#presets [data-load]').forEach(b => b.onclick = async () => {
    await api('POST', `/api/presets/${encodeURIComponent(b.dataset.load)}/load`); cfg = null; toast(`Profil „${b.dataset.load}“ geladen`); poll();
  });
  $$('#presets [data-del]').forEach(b => b.onclick = async () => { await api('DELETE', `/api/presets/${encodeURIComponent(b.dataset.del)}`); loadAdmin(); });
}
$('#preset-save').onclick = async () => {
  const name = $('#preset-name').value.trim(); if (!name) return;
  await api('POST', '/api/presets', { name }); $('#preset-name').value = ''; toast('Profil gesichert'); loadAdmin();
};

let settingsTimer = 0;
function saveSettings() { clearTimeout(settingsTimer); settingsTimer = setTimeout(() => api('PUT', '/api/settings', settings).then(() => toast('Gespeichert')), 500); }

function renderSchedule(presets) {
  const opts = [['', 'aktuelle Einstellungen'], ...presets.map(p => [p.name, p.name])];
  rowEditor($('#schedule'), settings.schedule, [
    { key: 'enabled', label: 'An', type: 'check' },
    { key: 'name', label: 'Name' },
    { key: 'days', label: 'Tage', type: 'days' },
    { key: 'date', label: 'oder einmalig am', placeholder: 'JJJJ-MM-TT' },
    { key: 'start', label: 'Start', placeholder: '09:00' },
    { key: 'stop', label: 'Stopp', placeholder: '10:00' },
    { key: 'preset', label: 'Profil', type: 'select', options: opts },
  ], saveSettings, 'Entfernen');
}
$('#add-schedule').onclick = () => {
  settings.schedule.push({ enabled: true, name: 'Sendung', date: '', days: [1, 2, 3, 4, 5], start: '09:00', stop: '10:00', preset: '' });
  renderSchedule([]); saveSettings(); loadAdmin();
};

$('#cfg-import').addEventListener('change', async e => {
  const f = e.target.files?.[0]; if (!f) return;
  try {
    const cfgIn = JSON.parse(await f.text());
    const r = await fetch('/api/config', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify(cfgIn) });
    $('#cfg-import-hint').textContent = r.ok ? `„${f.name}“ eingespielt.` : 'Datei abgelehnt.';
  } catch { $('#cfg-import-hint').textContent = 'Keine gültige Kanal-Datei (JSON).'; }
  e.target.value = '';
});

// UVC-Geräte einmal abrufen, wenn der Eingang auf UVC steht
let uvcLoaded = false;
async function loadUvc() {
  if (uvcLoaded) return;
  uvcLoaded = true;
  try {
    const list = await (await fetch('/api/devices/uvc')).json();
    const sel = $('#uvc-device');
    const cur = cfg?.encoder?.input?.uvc_device ?? 0;
    sel.replaceChildren(...(list.length ? list : [{ index: 0, name: 'kein Gerät gefunden' }]).map(d => new Option(`${d.index}: ${d.name}`, d.index)));
    sel.value = String(cur);
  } catch { uvcLoaded = false; }
}
document.addEventListener('change', e => { if (e.target.matches?.('[data-path="encoder.input.kind"]') && e.target.value === 'uvc') loadUvc(); });
const _render8 = render;
render = function (st) { _render8(st); if (st.config.encoder.input.kind === 'uvc') loadUvc(); };

// HLS-Adresse vollständig zeigen
if ($('#hls-url')) $('#hls-url').textContent = `${location.origin}/hls/index.m3u8`;

const alarmLabels = {
  signal_loss_s: 'Kein Signal länger als (s)', no_peer_s: 'Keine Gegenstelle länger als (s)', min_bitrate_kbps: 'Bitrate unter (kbit/s)',
  max_lost_per_min: 'Verluste je Minute über', max_restarts: 'Neustarts in 10 min ab', cpu_percent: 'CPU über (%)',
  memory_percent: 'Speicher über (%)', disk_free_gb: 'Freier Platz unter (GB)',
  loudness_target: 'Ziel-Lautheit (LUFS)', loudness_tolerance_lu: 'Erlaubte Abweichung (LU)', silence_s: 'Spur still länger als (s)',
  true_peak_max_dbtp: 'True Peak über (dBTP)', gpu_percent: 'GPU über (%)', min_fps_percent: 'Bildrate unter (% der eingestellten)'
};
function renderAlarmFields() {
  const host = $('#alarm-fields'); host.innerHTML = '';
  for (const [k, label] of Object.entries(alarmLabels)) {
    const l = document.createElement('label'); l.className = 'field';
    const i = document.createElement('input'); i.className = 'input'; i.inputMode = 'numeric'; i.value = settings.alarms[k];
    i.oninput = () => { const v = parseFloat(i.value.replace(',', '.')); settings.alarms[k] = Number.isFinite(v) ? v : 0; saveSettings(); };
    const sp = document.createElement('span'); sp.textContent = label + (k === 'loudness_target' || k === 'true_peak_max_dbtp' ? '' : ' (0 = aus)');
    l.append(sp, i); host.append(l);
  }
}

// ---------------- Alarme per Mail, Messwerte
// Passwort und Token kommen leer zurück; leer gespeichert heißt unverändert.
function bindSettings(sel, obj, key) {
  $$(sel).forEach(i => {
    const k = i.dataset[key], o = obj();
    if (i.type === 'checkbox') i.checked = !!o[k];
    else i.value = o[k] ?? '';
    if (i.type === 'password') i.placeholder = o[k + '_set'] ? 'gespeichert – leer lassen = unverändert' : '';
    const num = i.inputMode === 'numeric';
    i.oninput = i.onchange = () => {
      o[k] = i.type === 'checkbox' ? i.checked : num ? (parseInt(i.value, 10) || 0) : i.value;
      mailHint(); saveSettings();
    };
  });
}
function mailHint() {
  const m = settings.mail, h = $('#mail-hint');
  const miss = !m.host?.trim() ? 'Kein Mailserver eingetragen – es geht keine Mail raus.' : !m.to?.trim() ? 'Kein Empfänger eingetragen – es geht keine Mail raus.' : '';
  h.textContent = m.enabled && miss ? miss : 'Zugangsdaten bleiben auf diesem Rechner; das Passwort zeigt die Oberfläche nie wieder an.';
}
function renderMail() {
  bindSettings('[data-mail]', () => settings.mail, 'mail');
  bindSettings('[data-metrics]', () => settings.metrics, 'metrics');
  bindSettings('[data-influx]', () => settings.metrics.influx, 'influx');
  $('#metrics-url').textContent = `${location.origin}/metrics`;
  mailHint();
}
$('#mail-test').onclick = async () => {
  clearTimeout(settingsTimer);
  try {
    await api('PUT', '/api/settings', settings);
    await api('POST', '/api/mail/test');
    toast(`Testmail an ${settings.mail.to} verschickt`);
  } catch {}
};

const bytes = n => n > 1e9 ? `${fmt.format(n / 1e9)} GB` : `${fmt.format(n / 1e6)} MB`;
let exportingAV2 = false;
async function exportAV2(name) {
  if (exportingAV2) return;
  exportingAV2 = true;
  const status = $('#av2-status');
  status.textContent = 'AV2-Probe wird kodiert und zur Kontrolle dekodiert …';
  $$('#recordings [data-av2]').forEach(b => b.disabled = true);
  try {
    const r = await fetch('/api/recordings/' + encodeURIComponent(name) + '/av2', {method:'POST'});
    if (!r.ok) throw new Error((await r.json()).error || 'AV2-Export fehlgeschlagen');
    const link = document.createElement('a');
    link.href = URL.createObjectURL(await r.blob());
    link.download = name.replace(/\.(ts|mp4)$/, '') + '-av2.ivf';
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 30000);
    status.textContent = 'AV2-Probe geprüft · 8 Bilder dekodiert. Download gestartet.';
  } catch (e) { status.textContent = e.message; }
  finally {
    exportingAV2 = false;
    $$('#recordings [data-av2]').forEach(b => b.disabled = false);
  }
}
function renderRecordings(list) {
  const av2 = last?.caps?.av2_export && last.user.role === 'admin';
  $('#av2-note').textContent = av2 ? 'AV2-Probe bei gestopptem Hauptkanal · erste Sekunde · 320 × 180 · 8 fps · IVF ohne Ton. Der Referenzencoder kann mehrere Minuten benötigen.' :
    last?.user.role === 'admin' ? 'Für lokale AV2-Proben werden avmenc und avmdec benötigt.' : '';
  $('#recordings').innerHTML = list.length ? list.map(f => `<li><span>${esc(f.name)} <small>${bytes(f.bytes)} · ${new Date(f.modified_ms).toLocaleString('de-DE')}</small></span>
    <a class="btn btn--soft" href="/api/recordings/${encodeURIComponent(f.name)}">Herunterladen</a>${(f.subtitles || []).map(s => `<a class="btn btn--soft" href="/api/recordings/${encodeURIComponent(s)}" download>${esc(s.split('.').pop().toUpperCase())}</a>`).join('')}${av2 ? '<button class="btn btn--soft" data-av2="'+esc(f.name)+'">AV2-Probe</button>' : ''}<button class="btn btn--soft" data-up="${esc(f.name)}">Hochladen</button><button class="btn btn--danger" data-del="${esc(f.name)}">Löschen</button></li>`).join('')
    : '<li class="empty">Noch keine Aufnahmen. Einschalten unter Betrieb → Mehr Einstellungen → Aufnahme parallel.</li>';
  $$('#recordings [data-av2]').forEach(b => { b.disabled = exportingAV2; b.onclick = () => exportAV2(b.dataset.av2); });
  $$('#recordings [data-del]').forEach(b => b.onclick = async () => { await api('DELETE', `/api/recordings/${encodeURIComponent(b.dataset.del)}`); loadAdmin(); });
  $$('#recordings [data-up]').forEach(b => b.onclick = async () => { const r = await api('POST', `/api/recordings/${encodeURIComponent(b.dataset.up)}/upload`); toast(`${r.jobs} Upload(s) eingereiht`); });
}

function renderStandby(list) {
  const cur = cfg?.encoder.standby.image_path || '';
  $('#standby').innerHTML = list.map(f => `<figure><img src="/api/standby/${encodeURIComponent(f.name)}" alt="Standbild ${esc(f.name)}" loading="lazy">
    <figcaption>${esc(f.name)}${cur.endsWith('/' + f.name) && cfg.encoder.standby.pattern === 'image' ? ' · aktiv' : ''}</figcaption>
    <div class="actions"><button class="btn btn--soft" data-use="${esc(f.name)}">Verwenden</button><button class="btn btn--danger" data-del="${esc(f.name)}">Löschen</button></div></figure>`).join('')
    || '<p class="hint">Noch keine eigenen Standbilder – bis dahin kommen Farbbalken.</p>';
  $$('#standby [data-use]').forEach(b => b.onclick = async () => { await api('POST', `/api/standby/${encodeURIComponent(b.dataset.use)}/use`); cfg = null; toast('Standbild gesetzt'); await poll(); loadAdmin(); });
  $$('#standby [data-del]').forEach(b => b.onclick = async () => { await api('DELETE', `/api/standby/${encodeURIComponent(b.dataset.del)}`); loadAdmin(); });
}
$('#standby-file').onchange = async e => {
  const f = e.target.files[0]; if (!f) return;
  const r = await fetch(`/api/standby?name=${encodeURIComponent(f.name)}`, { method: 'POST', body: f });
  toast(r.ok ? 'Standbild hochgeladen' : 'Nur PNG oder JPEG'); e.target.value = ''; loadAdmin();
};

function renderUsers(list, me) {
  $('#me').textContent = me.open ? 'offen, ohne Anmeldung' : me.name ? `angemeldet: ${me.name}` : '';
  $('#logout').hidden = !me.name;
  const roles = { admin: 'Verwalten', operator: 'Bedienen', observer: 'Ansehen' };
  $('#users').innerHTML = list.length ? list.map(u => `<li><span>${esc(u.name)} <small>${roles[u.role]}</small></span><button class="btn btn--danger" data-del="${esc(u.name)}">Entfernen</button></li>`).join('')
    : '<li class="empty">Keine Benutzer.</li>';
  $$('#users [data-del]').forEach(b => b.onclick = async () => { await api('DELETE', `/api/users/${encodeURIComponent(b.dataset.del)}`); loadAdmin(); });
}
$('#u-add').onclick = async () => {
  await api('POST', '/api/users', { name: $('#u-name').value, password: $('#u-pw').value, role: $('#u-role').value });
  $('#u-pw').value = ''; toast('Benutzer angelegt'); loadAdmin();
};

function renderChart(points) {
  if (points.length < 2) { $('#chart').innerHTML = '<p class="hint">Sammelt Werte, sobald der Dienst läuft (alle 5 s).</p>'; return; }
  const W = 600, H = 140, P = 24;
  const maxB = Math.max(1, ...points.map(p => p.bitrate_kbps));
  const maxR = Math.max(1, ...points.map(p => p.rtt_ms || 0));
  const x = i => P + (i / (points.length - 1)) * (W - 2 * P);
  const path = (f, max) => points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${(H - P - (f(p) / max) * (H - 2 * P)).toFixed(1)}`).join('');
  $('#chart').innerHTML = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Bitrate und RTT der letzten Stunde">
    <path class="line" d="${path(p => p.bitrate_kbps, maxB)}"/><path class="line2" d="${path(p => p.rtt_ms || 0, maxR)}"/>
    <text class="axis" x="${P}" y="14">Bitrate bis ${fmt.format(maxB / 1000)} Mbit/s</text>
    <text class="axis" x="${W - P}" y="14" text-anchor="end">RTT bis ${fmt.format(maxR)} ms</text></svg>`;
}

// ---------------- Laufend: Alarme, System, Tonspuren
function renderOps(st) {
  const al = st.alarms || [];
  $('#alarm-banner').hidden = !al.length;
  $('#alarm-banner').textContent = al.map(a => a.text).join(' · ');
  $('#alarms').innerHTML = al.length ? al.map(a => `<li><span class="chip" data-s="${a.level === 'error' ? 'error' : 'warn'}">${esc(a.text)}</span><small>seit ${new Date(a.since_ms).toLocaleTimeString('de-DE')}</small></li>`).join('')
    : '<li class="empty">Keine Alarme.</li>';
  const s = st.system || {};
  $('#system').innerHTML = [
    tile('CPU', fmt0.format(s.cpu_percent || 0), '%', s.cpu_percent > 90 ? 'warn' : ''),
    tile('Arbeitsspeicher', fmt0.format(s.memory_percent || 0), '%'),
    ...(s.gpu_percent != null ? [tile('GPU', fmt0.format(s.gpu_percent), '%', s.gpu_percent > 90 ? 'warn' : '')] : []),
    tile('Frei für Aufnahmen', fmt.format(s.disk_free_gb || 0), 'GB'),
    tile('Rechner', esc(s.hostname || dash)),
    tile('Läuft seit', dur(s.uptime_s)),
  ].join('');
  $('#rec-free').textContent = s.disk_free_gb ? `${fmt.format(s.disk_free_gb)} GB frei` : '';
  const tr = st.runtime.status?.audio_tracks || [];
  $('#dec-tracks').textContent = st.config.role === 'decoder' && tr.length
    ? 'Empfangene Spuren: ' + tr.map(t => `${t.index}: ${t.language || '?'}${t.selected ? ' (spielt)' : ''}`).join(' · ') : '';
  const u = st.user;
  if (!u.open && !u.name) showLogin();
}
const _render = render;
render = function (st) { _render(st); renderOps(st); };

$('#auto-delete').onchange = e => { settings.delete_oldest_recordings = e.target.checked; saveSettings(); };

// ---------------- HTTPS
function renderTls(t) {
  $('#tls-on').checked = !!t.enabled;
  $('#tls-state').textContent = t.active ? 'aktiv' : t.enabled ? 'nach Neustart' : 'aus';
  const c = t.cert || {};
  $('#tls-info').textContent = !c.sha256 ? 'Noch kein Zertifikat – entsteht beim ersten Start mit HTTPS.'
    : (c.self_signed ? `Selbst signiert für ${c.names.join(', ')} · gültig bis ${c.not_after}` : `Eigenes Zertifikat · ${c.chain} in der Kette`) + ` · SHA-256 ${c.sha256}`;
}
$('#tls-on').onchange = e => { settings.https = e.target.checked; saveSettings(); };
$('#tls-install').onclick = async () => {
  const r = await api('POST', '/api/tls', { cert: $('#tls-cert').value, key: $('#tls-key').value });
  $('#tls-key').value = ''; $('#tls-cert').value = ''; toast('Zertifikat übernommen'); renderTls({ ...(await api('GET', '/api/tls')), cert: r.cert });
};
$('#tls-self').onclick = async () => { await api('POST', '/api/tls/self-signed'); toast('Neues Zertifikat erzeugt'); loadAdmin(); };

// ---------------- Lautheit je Spur
function renderMeters(st) {
  const tr = (st.runtime.status?.audio_tracks || []).filter(t => st.config.role === 'encoder' || t.selected);
  $('#audio-card').hidden = !tr.length;
  if (!tr.length) return;
  const target = st.loudness_target ?? -23;
  const pos = v => Math.max(0, Math.min(100, (v + 60) / 60 * 100));
  const f = v => v == null ? dash : fmt.format(v);
  $('#meters').innerHTML = tr.map(t => {
    const l = t.loudness || {};
    const m = l.momentary;
    const tg = t.target ?? target;
    const state = m == null ? '' : (l.true_peak > -1 ? 'error' : Math.abs((l.short_term ?? m) - tg) > 5 ? 'warn' : '');
    return `<div class="meter"><header>${esc(t.name || 'Spur ' + (t.index + 1))} <small>${esc(t.language || '')}${l.silent_s >= 2 ? ' · still' : ''}</small></header>
      <div class="bar" role="meter" aria-label="Momentary-Lautheit" aria-valuemin="-60" aria-valuemax="0" aria-valuenow="${m ?? -60}"><span data-s="${state}" style="inline-size:${m == null ? 0 : pos(m)}%"></span><i style="inset-inline-start:${pos(tg)}%"></i></div>
      <div class="vals"><span>M <b>${f(m)}</b></span><span>S <b>${f(l.short_term)}</b></span><span>I <b>${f(l.integrated)}</b> LUFS</span><span>LRA <b>${f(l.lra)}</b> LU</span><span>TP <b>${f(l.true_peak)}</b> dBTP</span>${t.leveler_gain ? `<span>Regelung <b>${fmt.format(t.leveler_gain[0] + t.leveler_gain[1])}</b> dB</span>` : ''}${t.clear_speech ? `<span>Rest <b>${fmt.format(t.clear_speech.residual_db)}</b> dB${t.clear_speech.singing ? ' · Gesang' : ''}</span>` : ''}${(t.plugins || []).map(p => `<span>${esc(installedPlugins.find(x => x.id === p.name)?.name || p.name)} <b data-s="${p.running && !p.bypass ? '' : 'warn'}">${p.bypass ? 'umgangen' : p.running ? 'aktiv' : 'Bypass'}</b></span>`).join('')}</div></div>`;
  }).join('');
}
const _render2 = render;
render = function (st) { _render2(st); renderMeters(st); };

// ---------------- Untertitel
$('#caption-send').addEventListener('submit', async e => {
  e.preventDefault();
  const text = $('#caption-text').value.trim(); if (!text) return;
  await api('POST', '/api/caption', { text }); $('#caption-text').value = '';
});
$('#caption-send2').addEventListener('submit', async e => {
  e.preventDefault();
  const text = $('#caption-text2').value.trim(); if (!text) return;
  await api('POST', '/api/caption', { text, second: true }); $('#caption-text2').value = '';
});
function renderCaptions(st) {
  const s = st.runtime.status, enc = st.config.role === 'encoder';
  $('#caption-send').hidden = !(enc && s && st.config.encoder.captions.source === 'live');
  $('#caption-send2').hidden = $('#caption-send').hidden || !st.config.encoder.captions.second?.enabled;
  const cc = s?.captions;
  $('#chip-cc').hidden = !cc?.present;
  const line = $('#caption-line');
  line.hidden = !(cc?.text && cc.present);
  if (cc?.text) line.textContent = cc.text;
}
const _render3 = render;
render = function (st) { _render3(st); renderCaptions(st); };

// ---------------- Whisper-Modelle
function renderModels(list) {
  $('#models').innerHTML = list.map(m => `<li><span>${esc(m.name)} <small>${bytes(m.bytes)}${m.present ? ' · vorhanden' : m.downloading ? ` · lädt ${m.loaded_bytes ? Math.round(m.loaded_bytes * 100 / m.bytes) : 0} %` : ''}</small></span>
    ${m.present ? `<button class="btn btn--danger" data-mdel="${m.name}">Löschen</button>` : m.downloading ? '' : `<button class="btn btn--soft" data-mget="${m.name}">Laden (${bytes(m.bytes)})</button>`}</li>`).join('');
  $$('#models [data-mget]').forEach(b => b.onclick = async () => { await api('POST', `/api/models/${b.dataset.mget}/download`); toast('Modell wird geladen'); setTimeout(loadAdmin, 1500); });
  $$('#models [data-mdel]').forEach(b => b.onclick = async () => { await api('DELETE', `/api/models/${b.dataset.mdel}`); loadAdmin(); });
}
function renderAsr(st) {
  const a = st.runtime.status?.captions?.asr;
  if (!a) return;
  const sub = $('#stage-sub');
  sub.textContent += ` · Spracherkennung: ${a.state}${a.last_delay_ms != null ? `, Verzug ${fmt.format(a.last_delay_ms / 1000)} s` : ''}`;
}
function renderYoutubeCc(st) {
  const y = st.runtime.status?.captions?.youtube;
  if (!y) return;
  $('#stage-sub').textContent += ` · YouTube-Untertitel: ${y.last_error ? `Fehler (${y.last_error})` : `${y.sent} angenommen`}`;
}
function renderAnc(st) {
  const a = st.runtime.status?.anc;
  if (!a || (!a.timecode && !a.afd)) return;
  $('#stage-sub').textContent += ` · ${[a.timecode && `TC ${a.timecode}`, a.afd].filter(Boolean).join(' · ')}`;
}
const _render4c = render;
render = function (st) { _render4c(st); renderAnc(st); };
const _render4b = render;
render = function (st) { _render4b(st); renderYoutubeCc(st); };
const _render4 = render;
render = function (st) { _render4(st); renderAsr(st); };

// ---------------- Grafik
function renderGfx(st) {
  const g = st.runtime.status?.graphics, r = st.renderer;
  const h = $('#gfx-hint'); if (!h) return;
  h.textContent = st.config.encoder.graphics.burn === 'off' ? '' :
    (r?.connected ? 'Renderer verbunden' : 'Kein Renderer verbunden – Untertitel erscheinen als schlichte Texteinblendung')
    + (g ? ` · Bild-Port ${g.frame_port}${g.graphic_visible ? ' · Grafik im Bild' : ''}` : '');
}
const _render5 = render;
render = function (st) { _render5(st); renderGfx(st); };

// ---------------- Schalter (live, /api/control)
function ctlLabel(st, path) {
  const tr = st.config.encoder.audio.tracks;
  const m = path.match(/^audio\.tracks\.(\d+)\.(.+)$/);
  const tname = m ? (tr[+m[1]]?.name || `Spur ${+m[1] + 1}`) : '';
  const rest = m ? m[2] : path;
  const pm = rest.match(/^plugins\.(\d+)\.bypass$/);
  if (pm) {
    const p = tr[+m[1]]?.plugins?.[+pm[1]];
    const pn = installedPlugins.find(x => x.id === p?.path)?.name || (p?.path || '').split('/').pop();
    return `${tname}: ${pn} umgehen`;
  }
  const names = { 'captions.enabled': 'Untertitel', 'graphics.layer2.visible': 'Grafik im Bild', 'clearSpeech.enabled': 'Klare Sprache', 'leveler.enabled': 'Lautheit regeln', 'leveler.preset': 'Regelung' };
  return (tname ? tname + ': ' : '') + (names[rest] || rest);
}
function renderControls(st) {
  const on = st.config.role === 'encoder' && (st.controls || []).length;
  $('#ctl-card').hidden = !on;
  if (!on || $('#ctl-list').contains(document.activeElement)) return;
  const relevant = st.controls.filter(c => !(c.path.endsWith('leveler.preset') && !st.config.encoder.audio.tracks[+c.path.split('.')[2]]?.leveler?.enabled)
    && !(c.path === 'graphics.layer2.visible' && st.config.encoder.graphics.burn === 'off'));
  // nur neu aufbauen, wenn sich etwas geändert hat (sonst gehen Klicks ins Leere)
  const sig = JSON.stringify(relevant.map(c => [c.path, c.value])) + installedPlugins.length;
  if (sig === renderControls.sig) return;
  renderControls.sig = sig;
  $('#ctl-list').replaceChildren(...relevant.map(c => {
    const lab = document.createElement('label');
    let el;
    if (c.kind === 'bool') { el = document.createElement('input'); el.type = 'checkbox'; el.checked = !!c.value; }
    else { el = document.createElement('select'); el.className = 'input'; for (const o of c.options || []) el.add(new Option({ soft: 'sanft', mid: 'mittel', hard: 'schnell' }[o] || o, o)); el.value = c.value; }
    el.addEventListener('change', async () => {
      const value = c.kind === 'bool' ? el.checked : el.value;
      const r = await fetch('/api/control', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ path: c.path, value }) });
      if (!r.ok) { el.title = (await r.json().catch(() => ({}))).error || 'abgelehnt'; }
    });
    lab.append(el, ' ' + ctlLabel(st, c.path));
    lab.dataset.path = c.path;
    return lab;
  }));
}
const _render7 = render;
render = function (st) { _render7(st); renderControls(st); };

// ---------------- Freie Grafik (Ebene 2)
const gfxTemplates = {
  'lz-lower-third': { name: 'Name', title: 'Funktion' },
  'lz-title': { title: 'Titel' },
  'lz-lyrics': { title: 'Lied', layout: 'lowerthird', slides: [{ part: 'Strophe 1', lines: [['Erste Zeile', 'Zweite Zeile']] }] },
  'lz-bug': {},
};
function renderGfxCard(st) {
  const on = st.config.role === 'encoder' && st.config.encoder.graphics.burn !== 'off';
  $('#gfx-card').hidden = !on;
  if (!on) return;
  const r = st.renderer || {};
  const ids = [...new Set([...(r.library || []).filter(id => id !== st.config.encoder.graphics.graphic), ...Object.keys(gfxTemplates)])];
  const sel = $('#gfx-id');
  if (sel.options.length !== ids.length || [...sel.options].some((o, i) => o.value !== ids[i])) {
    const keep = sel.value || r.gfx?.graphic_id || ids[0];
    sel.replaceChildren(...ids.map(id => new Option(id, id)));
    sel.value = ids.includes(keep) ? keep : ids[0];
    if (!$('#gfx-data').value) $('#gfx-data').value = JSON.stringify(gfxTemplates[sel.value] || {}, null, 1);
  }
  const l = r.layers?.[2] || r.layers?.['2'];
  const g = r.gfx || {};
  $('#gfx-state').textContent = !r.connected ? 'Kein Renderer verbunden – Befehle werden gemerkt und beim Verbinden ausgeführt.'
    : g.graphic_id ? `${g.graphic_id}: ${g.playing ? 'im Bild' : 'geladen'}${l?.step != null ? ` · Schritt ${l.step + 1}` : ''}${l?.error ? ` · Fehler: ${l.error}` : ''}`
    : 'Nichts geladen.';
}
$('#gfx-id').addEventListener('change', () => { $('#gfx-data').value = JSON.stringify(gfxTemplates[$('#gfx-id').value] || {}, null, 1); });
document.querySelectorAll('[data-gfx]').forEach(b => b.addEventListener('click', async () => {
  const action = b.dataset.gfx;
  const body = { action };
  if (action === 'show' || action === 'update') {
    try { body.data = JSON.parse($('#gfx-data').value || '{}'); }
    catch { $('#gfx-state').textContent = 'Inhalt ist kein gültiges JSON.'; return; }
  }
  if (action === 'show') body.graphicId = $('#gfx-id').value;
  const r = await fetch('/api/graphics', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
  if (!r.ok) $('#gfx-state').textContent = (await r.json().catch(() => ({}))).error || 'Befehl abgelehnt';
}));
const _render6 = render;
render = function (st) { _render6(st); renderGfxCard(st); };

// ---------------- PDF-Bericht mit Zeitraum
function repLink() {
  const q = new URLSearchParams();
  if ($('#rep-from').value) q.set('from', $('#rep-from').value);
  if ($('#rep-to').value) q.set('to', $('#rep-to').value);
  $('#rep-pdf').href = '/api/report.pdf' + (q.toString() ? '?' + q : '');
}
$('#rep-from').addEventListener('change', repLink);
$('#rep-to').addEventListener('change', repLink);

// ================================================================ Gesicherte Übertragung / Empfangsstelle
const _applyVis9 = applyVisibility;
applyVisibility = function () {
  _applyVis9();
  $('#relay-form').hidden = cfg.role !== 'relay';
};

async function pairWith(urlEl, codeEl) {
  const url = urlEl.value.trim(), code = codeEl.value.trim();
  if (!url || !code) { toast('Adresse und Code eintragen'); return; }
  try {
    const r = await api('POST', '/api/rsp/pair-with', { url, code });
    codeEl.value = '';
    toast(`Mit ${r.relay || url} gekoppelt`);
    cfg = null; poll();
  } catch {}
}
$('#rsp-pair-btn').onclick = () => pairWith($('#rsp-url'), $('#rsp-code'));
$('#dec-rsp-pair').onclick = () => pairWith($('#dec-rsp-url'), $('#dec-rsp-code'));
$('#rsp-unpair').onclick = async () => { await api('POST', '/api/rsp/unpair'); cfg = null; poll(); };
$('#rsp-mark').onclick = async () => {
  const r = await api('POST', '/api/rsp/mark', { label: $('#rsp-mark-label').value });
  $('#rsp-mark-label').value = '';
  toast(`Marke „${r.label}“ gesetzt`);
};
$('#relay-catchup').onclick = () => api('POST', '/api/rsp/catchup').then(() => toast('Springt zurück auf die Soll-Verzögerung'));
$('#relay-pairing').onclick = async () => {
  const r = await api('POST', '/api/rsp/pairing');
  $('#relay-code').innerHTML = `Kopplungscode <strong class="code">${esc(r.code.replace(/(\d{3})(\d{3})/, '$1 $2'))}</strong> · gültig bis ${new Date(r.expires_ms).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' })}`;
};

const destFields = [
  { key: 'enabled', label: 'An', type: 'check' },
  { key: 'name', label: 'Name' },
  { key: 'kind', label: 'Art', type: 'select', options: [['rtmp', 'RTMP/RTMPS'], ['srt', 'SRT'], ['udp', 'UDP (TS)']], rerender: true },
  { key: 'platform', label: 'Plattform', type: 'select', options: [['custom', 'Eigene Adresse'], ['youtube', 'YouTube'], ['facebook', 'Facebook'], ['twitch', 'Twitch'], ['vimeo', 'Vimeo']], show: d => d.kind === 'rtmp', rerender: true },
  { key: 'url', label: 'RTMP-Adresse', placeholder: 'rtmp://…/app', show: d => d.kind === 'rtmp' && d.platform === 'custom' },
  { key: 'key', label: 'Stream-Schlüssel', type: 'password', show: d => d.kind === 'rtmp' },
  { key: 'smode', label: 'SRT-Modus', type: 'select', options: [['caller', 'An Ziel senden'], ['listener', 'Auf Gegenstelle warten']], show: d => d.kind === 'srt', get: d => d.srt.mode, set: (d, v) => { d.srt.mode = v; } },
  { key: 'shost', label: 'Ziel', show: d => d.kind === 'srt', get: d => d.srt.host, set: (d, v) => { d.srt.host = v; } },
  { key: 'sport', label: 'Port', show: d => d.kind === 'srt', get: d => d.srt.port, set: (d, v) => { d.srt.port = parseInt(v, 10) || 0; } },
  { key: 'host', label: 'Ziel (auch Multicast)', show: d => d.kind === 'udp' },
  { key: 'port', label: 'Port', num: true, show: d => d.kind === 'udp' },
  { key: 'extra_delay_s', label: 'Zusätzlich verzögern (s)', num: true },
];
function renderDests() {
  rowEditor($('#relay-dests'), cfg.relay.destinations, destFields, () => changed('relay.destinations', cfg.relay.destinations), 'Entfernen');
}
$('#add-dest').onclick = () => {
  cfg.relay.destinations.push({ enabled: true, name: '', kind: 'rtmp', platform: 'youtube', url: '', key: '', srt: { mode: 'caller', host: '', port: 9000, latency_ms: 500, passphrase: '', streamid: '' }, host: '239.0.0.1', port: 5000, extra_delay_s: 0 });
  renderDests(); changed('relay.destinations', cfg.relay.destinations);
};
const _fill9 = fillForm;
fillForm = function () { _fill9(); if (!$('#relay-dests').contains(document.activeElement)) renderDests(); };

let relayListAt = 0;
async function loadRelayLists() {
  relayListAt = Date.now();
  const [devs, sessions] = await Promise.all([api('GET', '/api/rsp/devices'), api('GET', '/api/rsp/sessions')]).catch(() => [[], []]);
  const ago = ms => !ms ? 'nie' : Date.now() - ms < 90000 ? 'gerade aktiv' : new Date(ms).toLocaleString('de-DE', { dateStyle: 'short', timeStyle: 'short' });
  $('#relay-devices').innerHTML = devs.map(d => `<li><span>${esc(d.name)} <small>${d.kind === 'decoder' ? 'Standort-Decoder' : 'Encoder'} · ${ago(d.last_seen_ms)}</small></span>
    <button class="btn btn--danger" data-dev="${esc(d.id)}">Entkoppeln</button></li>`).join('') || '<li><span>Noch kein Gerät gekoppelt.</span></li>';
  $$('#relay-devices [data-dev]').forEach(b => b.onclick = async () => { await api('DELETE', `/api/rsp/devices/${encodeURIComponent(b.dataset.dev)}`); loadRelayLists(); });
  const mins = s => `${Math.round(s / 60)} min`;
  $('#relay-sessions').innerHTML = sessions.map(s => `<li><span>${esc(s.title)} <small>${new Date(s.started_ms).toLocaleString('de-DE', { dateStyle: 'short', timeStyle: 'short' })} · ${mins(s.duration_s)} · ${fmt.format(s.bytes / 1e9)} GB${s.airing ? ' · läuft' : ''} · ${s.viewers.unique} Zuschauer, höchstens ${s.viewers.peak} gleichzeitig, ${fmt.format(s.viewers.watch_minutes)} min gesehen${s.cues.length ? ' · ' + s.cues.length + ' Marken' : ''}</small></span>
    <a class="btn btn--soft" href="/player?session=${encodeURIComponent(s.id)}" target="_blank" rel="noopener">Ansehen</a>
    <a class="btn btn--soft" href="/api/rsp/sessions/${encodeURIComponent(s.id)}/download">Laden</a>
    <button class="btn btn--danger" data-ses="${esc(s.id)}">Löschen</button></li>`).join('') || '<li><span>Noch keine Sendung empfangen.</span></li>';
  $$('#relay-sessions [data-ses]').forEach(b => b.onclick = async () => { await api('DELETE', `/api/rsp/sessions/${encodeURIComponent(b.dataset.ses)}`); loadRelayLists(); });
}

const _render9 = render;
render = function (st) {
  _render9(st);
  const role = st.config.role, s = st.runtime.status, rt = st.runtime;
  // Encoder: Zustand des Uploaders
  const r = st.rsp, rc = st.config.encoder.rsp;
  const paired = rc.token && rc.token.length > 0;
  $('#rsp-pair').hidden = !!paired && !!rc.enabled;
  if ($('#rsp-url') !== document.activeElement && !$('#rsp-url').value) $('#rsp-url').value = rc.url || '';
  if (rc.enabled && r) {
    $('#rsp-status').textContent = !paired ? 'Noch nicht gekoppelt: Adresse und Code der Empfangsstelle eintragen.'
      : r.connected ? `Verbunden mit ${rc.url} · ${r.sent} Segmente quittiert · ${fmt.format(r.rate_kbps / 1000)} Mbit/s${r.pending > 1 ? ` · ${r.pending} im Puffer (${fmt.format(r.backlog_s)} s)` : ''}${r.dropped ? ` · ${r.dropped} verworfen` : ''}`
      : `Puffert: ${r.pending} Segmente (${fmt.format(r.backlog_s)} s)${r.last_error ? ' · ' + r.last_error : ''}`;
  }
  $('#site-chat').hidden=!(role==='relay'||(role==='encoder' && rc.token)||(role==='decoder' && st.config.decoder.relay.token));
  // Decoder: Abruf
  const dr = st.config.decoder.relay;
  if ($('#dec-rsp-url') !== document.activeElement && !$('#dec-rsp-url').value) $('#dec-rsp-url').value = dr.url || '';
  const pf = s?.playout;
  if (role === 'decoder' && st.config.decoder.source === 'relay' && pf) {
    const d = pf.destinations[0];
    const cues=$('#site-cues');
    const data=JSON.stringify(pf.feed.cues);
    if(cues.dataset.items!==data){
      cues.dataset.items=data; cues.replaceChildren();
      for(const cue of pf.feed.cues||[]){
        const b=document.createElement('button');b.type='button';b.className='btn';b.dataset.wall=cue.wall_ms;
        b.textContent=new Date(cue.wall_ms).toLocaleTimeString()+' · '+cue.label;b.onclick=()=>siteSeek(cue.wall_ms);cues.append(b);
      }
    }
    for(const b of cues.children)b.title=Math.round((Number(b.dataset.wall)-pf.feed.wall_ms)/1000)+' s';
    $('#seek-plus').disabled=pf.feed.buffered_s<5;
    $('#dec-rsp-status').textContent = `${d ? d.state : ''} · Verzögerung ${fmt.format(pf.feed.current_delay_s)} s · Puffer ${fmt.format(pf.feed.buffered_s)} s${pf.feed.stalls ? ` · ${pf.feed.stalls}× gewartet` : ''}`;
  }
  if (role !== 'relay') return;
  // Empfangsstelle
  $('#relay-hints').innerHTML = st.hints.map(h => `<li data-l="${h.level}">${esc(h.text)}</li>`).join('');
  $('#btn-main').textContent = rt.running ? 'Stoppen' : 'Empfangsstelle starten';
  $('#chip-live').textContent = 'Empfang';
  $('#stage-title').textContent = !rt.running ? 'Bereit' : !s ? rt.phase.replace(/^./, c => c.toUpperCase()) : pf?.feed.session ? 'Verteilt' : 'Wartet auf Sendung';
  $('#stage-sub').textContent = !rt.running ? `Nimmt gesicherte Übertragungen an · Verzögerung ${st.config.relay.delay_s} s`
    : s ? `${s.input}${pf ? ` · ${pf.destinations.filter(d => d.state === 'sendet').length} von ${pf.destinations.length} Zielen senden` : ''}` : 'Startet …';
  $('#chip-peer').hidden = true;
  const f = pf?.feed;
  $('#tiles').innerHTML = [
    tile('Verzögerung', f ? fmt.format(f.current_delay_s) : fmt.format(st.config.relay.delay_s), 's', f && f.current_delay_s > f.delay_s + 2 ? 'warn' : ''),
    tile('Puffer bereit', f ? fmt.format(f.buffered_s) : dash, f ? 's' : '', f?.stalled ? 'warn' : ''),
    tile('Bitrate', s ? fmt.format(s.bitrate_kbps / 1000) : dash, s ? 'Mbit/s' : ''),
    ...(pf?.destinations || []).map(d => tile(esc(d.name), esc(d.state), '', d.state === 'sendet' ? '' : 'warn')),
    tile('Gewartet', f ? fmt0.format(f.stalls) : dash, '', f?.stalls ? 'warn' : ''),
    tile('Laufzeit', dur(s?.uptime_s)),
    tile('Neustarts', fmt0.format(rt.restarts), '', rt.restarts ? 'warn' : ''),
  ].join('');
  $('#player-embed').textContent = `<iframe src="${location.origin}/player?embed" style="width:100%;aspect-ratio:16/9;border:0" allow="autoplay; fullscreen" allowfullscreen></iframe>`;
  $('#player-link').textContent = `${location.origin}/player`;
  if (Date.now() - relayListAt > 15000) loadRelayLists();
};
// ---------------- Upload-Ziele
let uploads = null, uploadsTimer = 0;
function saveUploads() {
  clearTimeout(uploadsTimer);
  uploadsTimer = setTimeout(() => api('PUT', '/api/uploads', uploads).then(() => toast('Gespeichert')), 600);
}
const isKind = (...k) => t => k.includes(t.kind);
const uploadFields = [
  { key: 'enabled', label: 'An', type: 'check' },
  { key: 'name', label: 'Name' },
  { key: 'kind', label: 'Art', type: 'select', rerender: true, options: [['webdav', 'WebDAV'], ['s3', 'S3'], ['sftp', 'SFTP']] },
  { key: 'url', label: 'Ordner-URL', placeholder: 'https://nas.local/remote.php/dav/files/studio', show: isKind('webdav') },
  { key: 'url', label: 'Endpunkt', placeholder: 'https://s3.eu-central-1.amazonaws.com', show: isKind('s3') },
  { key: 'host', label: 'Rechner', placeholder: 'nas.local', show: isKind('sftp') },
  { key: 'port', label: 'Port', num: true, show: isKind('sftp') },
  { key: 'bucket', label: 'Bucket', show: isKind('s3') },
  { key: 'region', label: 'Region', placeholder: 'us-east-1', show: isKind('s3') },
  { key: 'virtual_host', label: 'Bucket im Rechnernamen', type: 'check', show: isKind('s3') },
  { key: 'user', label: 'Benutzer', show: isKind('webdav', 'sftp') },
  { key: 'user', label: 'Access Key', show: isKind('s3') },
  { key: 'secret', label: 'Passwort', type: 'password', show: isKind('webdav') },
  { key: 'secret', label: 'Secret Key', type: 'password', show: isKind('s3') },
  { key: 'key_file', label: 'Schlüsseldatei', placeholder: '~/.ssh/id_ed25519', show: isKind('sftp') },
  { key: 'dir', label: 'Zielordner' },
];
function renderUploadSettings() {
  $('#up-on').checked = !!uploads.enabled;
  $('#up-del').checked = !!uploads.delete_after;
  $('#up-limit').value = uploads.limit_kbps || 0;
  rowEditor($('#up-targets'), uploads.targets, uploadFields, saveUploads, 'Entfernen');
  // gespeicherte Geheimnisse nur andeuten
  $$('#up-targets .edit-row').forEach((row, i) => row.querySelectorAll('input[type=password]').forEach(el => {
    el.autocomplete = 'new-password';
    if (uploads.targets[i]?.has_secret) el.placeholder = 'gespeichert';
  }));
}
$('#up-on').onchange = e => { uploads.enabled = e.target.checked; saveUploads(); };
$('#up-del').onchange = e => { uploads.delete_after = e.target.checked; saveUploads(); };
$('#up-limit').oninput = e => { uploads.limit_kbps = Math.max(0, parseInt(e.target.value, 10) || 0); saveUploads(); };
$('#up-add').onclick = () => {
  uploads.targets.push({ enabled: true, name: `Ziel ${uploads.targets.length + 1}`, kind: 'webdav', url: '', user: '', secret: '', bucket: '', region: '', virtual_host: false, host: '', port: 22, key_file: '', known_hosts: '', dir: '' });
  renderUploadSettings(); saveUploads();
};
$('#up-retry').onclick = async () => { await api('POST', '/api/uploads/retry'); toast('Neuer Versuch'); };
$('#up-clear').onclick = async () => { await api('POST', '/api/uploads/clear'); toast('Warteschlange geleert'); };

function renderUploads(st) {
  const u = st.uploads; if (!u) return;
  const a = u.active;
  $('#up-state').textContent = a ? `lädt ${fmt0.format(a.rate_kbps)} kbit/s` : u.queue.length ? `${u.queue.length} wartend` : u.enabled ? 'bereit' : 'aus';
  const rows = [];
  if (a) rows.push(`<li><span>${esc(a.file)} → ${esc(a.target)} <small>${a.total ? fmt0.format(a.sent * 100 / a.total) + ' %' : ''} · ${fmt0.format(a.rate_kbps)} kbit/s</small></span><progress max="${a.total || 1}" value="${a.sent}"></progress></li>`);
  for (const j of u.queue) if (!a || j.file !== a.file || j.target !== a.target)
    rows.push(`<li><span>${esc(j.file)} → ${esc(j.target)} <small>${j.attempts ? `${j.attempts}. Versuch gescheitert, nächster ${new Date(j.next_ms).toLocaleTimeString('de-DE')}` : 'wartet'}</small>${j.error ? ` <small class="up-err">${esc(j.error)}</small>` : ''}</span></li>`);
  for (const d of u.done.slice(0, 5)) rows.push(`<li><span>${esc(d.file)} → ${esc(d.target)} <small>fertig ${new Date(d.at_ms).toLocaleTimeString('de-DE')} · ${bytes(d.bytes)} in ${fmt0.format(d.seconds)} s</small></span></li>`);
  $('#up-status').innerHTML = rows.join('') || '<li class="empty">Nichts in der Warteschlange.</li>';
}
const _render9u = render;
render = function (st) { _render9u(st); renderUploads(st); };

// One monitor for both setup modes. Never show a frame from the last broadcast.
let previewMode = '', previewBusy = false, previewGeneration = 0, lastPicture = 0;
function updatePreview(st) {
  const rt = st.runtime;
  const mode = rt.running ? (rt.status ? 'program' : '') :
    st.config.role === 'encoder' ? 'input' + JSON.stringify(st.config.encoder.input) : '';
  if (mode !== previewMode) {
    previewMode = mode;
    previewGeneration++;
    lastPicture = 0;
    $('#preview').hidden = true;
    $('#preview-empty').hidden = false;
    $('#preview-empty').textContent = mode ? 'Bild wird geladen …' : rt.running ? 'Kanal startet …' : 'Vorschau nach Empfangsstart';
    refreshPicture();
  }
  $('#chip-preview').hidden = !mode.startsWith('input');
  $('#chip-preview').textContent = st.detected_input.startsWith('Testbild') ? 'Testbild · nicht live' : 'Vorschau · nicht live';
  const frame = $('#portrait-frame');
  const left = rt.running ? rt.status?.portrait_left_pct :
    (quick ? $('#destination').value === 'youtube' && $('#yt-dual').checked : cfg.encoder.rtmp.enabled && cfg.encoder.rtmp.portrait)
      ? Math.min(68.359375, Math.max(0, (quick ? 50 : cfg.encoder.rtmp.center_pct) - 15.8203125)) : null;
  frame.hidden = st.config.role !== 'encoder' || !Number.isFinite(left);
  if (!frame.hidden) frame.style.left = left + '%';
}
async function refreshPicture() {
  if (!previewMode || previewBusy || document.hidden || view !== 'betrieb') return;
  previewBusy = true;
  const generation = previewGeneration;
  const img = $('#preview'), empty = $('#preview-empty');
  let url;
  try {
    const endpoint = previewMode === 'program' ? 'preview' : 'input';
    const r = await fetch('/api/' + endpoint + '.jpg', { cache: 'no-store', signal: AbortSignal.timeout(2500) });
    if (r.status !== 200) throw new Error();
    url = URL.createObjectURL(await r.blob());
    const probe = new Image();
    probe.src = url;
    await probe.decode();
    if (generation !== previewGeneration) return;
    if (img.src.startsWith('blob:')) URL.revokeObjectURL(img.src);
    img.src = url;
    url = null;
    lastPicture = Date.now();
    img.hidden = false;
    empty.hidden = true;
  } catch {
    if (generation === previewGeneration && Date.now() - lastPicture > 1200) {
      img.hidden = true;
      empty.hidden = false;
      empty.textContent = 'Kein Bild · Quelle und Anschluss prüfen';
    }
  } finally {
    if (url) URL.revokeObjectURL(url);
    previewBusy = false;
  }
}
setInterval(refreshPicture, 350);

function setSetup(simple) {
  quick = simple;
  $('#mode-quick').setAttribute('aria-pressed', String(simple));
  $('#mode-advanced').setAttribute('aria-pressed', String(!simple));
  if (cfg) applyVisibility();
}
for (const [id, simple] of [['#mode-quick', true], ['#mode-advanced', false]]) {
  $(id).onclick = () => {
    if (!cfg || busy) return;
    if (simple && !quick) loadPreset();
    setupChoice = simple;
    setSetup(simple);
    if (last) render(last);
  };
}
// Both destinations use the same accessible key editor. A saved key never
// enters the input, even temporarily when switching presets.
function keyControl(host) {
  host.append($('#key-control').content.cloneNode(true));
  const field = $('input', host), label = $('label', host);
  const reveal = $('[data-reveal]', host), replace = $('[data-replace]', host);
  label.textContent = host.dataset.label;
  field.id = label.htmlFor = host.dataset.keyField;
  let stored = false, using = false;
  function show(visible) {
    field.type = visible ? 'text' : 'password';
    reveal.textContent = visible ? 'Verbergen' : 'Zeigen';
    reveal.setAttribute('aria-pressed', String(visible));
  }
  function display(saved) {
    using = saved;
    show(false);
    field.hidden = reveal.hidden = saved;
    field.required = !saved;
    field.value = '';
    $('.saved-value', host).hidden = !saved;
    replace.hidden = !stored;
    replace.textContent = saved ? 'Ändern' : 'Abbrechen';
    replace.setAttribute('aria-label', label.textContent + (saved ? ' ändern' : ' behalten'));
  }
  reveal.onclick = () => show(field.type === 'password');
  replace.onclick = () => {
    display(!using);
    if (!using) field.focus();
    updatePreset();
  };
  return {
    load(key) { stored = key === '•••'; display(stored); if (!stored) field.value = key; },
    value: () => using ? '•••' : field.value.trim(),
    saved: () => using,
  };
}
const [primaryKey, secondKey] = $$('[data-key-field]').map(keyControl);
for (const [quality, [,height]] of Object.entries(streaming.profiles)) {
  $('#yt-quality').add(new Option((height === 2160 ? '4K · ' : height === 1440 ? 'QHD · ' : height === 1080 ? 'Full HD · ' : 'HD · ') + quality, quality));
}
function loadPreset() {
  const { rtmp, video } = cfg.encoder;
  const platform = rtmp.local_test || !rtmp.url ? 'local' : streaming.detect(rtmp.url);
  $('#destination').value = platform;
  selectDestination();
  $('#live-mode').value=rtmp.latency || 'balanced';
  const current = video.height + 'p' + (video.ntsc && video.fps===60 ? '59.94' : video.fps);
  $('#yt-quality').value = rtmp.skip_srt && streaming.profiles[current] ? current : '1080p30';
  $('#yt-codec').value = video.codec || 'h264';
  updatePreset();
}
function selectDestination() {
  const id = $('#destination').value, r = cfg.encoder.rtmp;
  const [base, key] = streaming.split(r.url);
  const known = r.url && streaming.detect(r.url) === id && key;
  $('#yt-url').value = known ? base : streaming.destinations[id].server;
  primaryKey.load(known ? key : '');
  const [portraitBase, key2] = streaming.split(r.portrait_url);
  secondKey.load(known && portraitBase === base ? key2 : '');
  $('#yt-backup').checked=id==='youtube' && !!r.backup;
  $('#yt-dual').checked = id === 'youtube' && r.portrait;
  $('#yt-follow').checked = !r.portrait || r.follow_motion;
  $('#yt-quality').value = '1080p30';
  $('#yt-codec').value = 'h264';
  updatePreset();
}
$('#destination').onchange = selectDestination;
let measuring = false;
function uploadRate() { return Number($('#upload-rate').value) || 0; }
$('#upload-test').onclick = async () => {
  if (measuring || busy || last.runtime.running) return;
  const status = $('#upload-status'), rate = $('#upload-rate'), test = $('#upload-test');
  measuring = true;
  test.disabled = rate.disabled = true;
  renderSetup(last);
  try {
    const data = new Uint8Array(4_000_000);
    const results = [];
    for (let i = 1; i <= 3; i++) {
      if (last.runtime.running) throw new Error();
      status.textContent = 'Upload wird gemessen · ' + i + ' / 3';
      const start = performance.now();
      const res = await fetch('https://speed.cloudflare.com/__up', { method:'POST', body:data,
        credentials:'omit', referrerPolicy:'no-referrer', redirect:'error', signal:AbortSignal.timeout(12000) });
      if (!res.ok) throw new Error();
      await res.arrayBuffer();
      results.push(data.length * 8 / (performance.now() - start) / 1000);
    }
    rate.value = results.sort((a,b) => a-b)[1].toFixed(1);
    status.textContent = 'Gemessen in diesem Browser · 25 % Reserve. Wert löschen zum Zurücksetzen.';
  } catch {
    status.textContent = 'Messung nicht möglich. Upload manuell eintragen oder Feld leer lassen.';
  } finally {
    measuring = false;
    test.disabled = rate.disabled = false;
    updatePreset();
  }
};
function encoderChoices(caps, codec) {
  const uhd = $('#yt-quality').value.startsWith('2160');
  return caps[codec === 'av1' && uhd ? 'av1_uhd' : codec] || [];
}
function progress() {
  const id = $('#destination').value, codec = $('#yt-codec').value;
  let target = id === 'local';
  if (!target) {
    try {
      const current = cfg.encoder.rtmp;
      const base = $('#yt-url').value.replace(/\/+$/, '');
      const ok = (key, old) => streaming.split(old)[0] === base || !key.saved();
      const dual = id === 'youtube' && $('#yt-dual').checked;
      const a = streaming.target(base, primaryKey.value(), id);
      const b = dual && streaming.target(base, secondKey.value(), id);
      target = ok(primaryKey,current.url) && (!dual || (ok(secondKey,current.portrait_url) && (a !== b || primaryKey.saved())));
    } catch { target = false; }
  }
  const caps = last.caps;
  const checks = {picture: !$('#preview').hidden, target,
    codec: !!(encoderChoices(caps, codec).length && caps.aac && caps.standby_switch && (id === 'local' || caps.rtmp) &&
      (codec !== 'h265' || caps.enhanced_rtmp))};
  for (const [name, ok] of Object.entries(checks))
    $('[data-check="'+name+'"]').toggleAttribute('data-done', ok);
  const n = Object.values(checks).filter(Boolean).length;
  const score = $('#score'), text = n === 3 ? '✓ 3/3' : n + '/3';
  if (score.textContent !== text) score.textContent = text;
}
function updatePreset() {
  const id = $('#destination').value, local = id === 'local', yt = id === 'youtube';
  const dual = yt && $('#yt-dual').checked;
  const caps = last.caps;
  const quality = $('#yt-quality'), codecs = $('#yt-codec');
  for (const option of quality.options) option.disabled = !local && !yt && option.value.startsWith('2160');
  if (quality.value.startsWith('2160') && !local && !yt) quality.value = '1080p30';
  for (const option of codecs.options) {
    option.disabled = option.value !== 'h264' && (!(local || yt) || (option.value === 'h265' && !caps.enhanced_rtmp) || !encoderChoices(caps, option.value).length);
  }
  if (!codecs.value || codecs.selectedOptions[0]?.disabled) codecs.value = 'h264';
  const codec = codecs.value;
  $('#yt-studio').hidden = !yt;
  $('#target-fields').hidden = local;
  for (const field of [$('#yt-url'), $('#yt-key')]) field.disabled = local;
  $('.yt-portrait').hidden = !yt;
  $('#key-hint').textContent = primaryKey.saved() ? 'Der vollständige Key bleibt lokal gespeichert.' :
    yt ? 'Den Key aus dem geplanten Livestream in YouTube Studio einfügen.' : 'Den Schlüssel vom Streaming-Anbieter einfügen.';
  $('#yt-portrait-options').hidden = !dual;
  $('#yt-key2').disabled = !dual;
  $('#bandwidth').hidden = local;
  $('#upload-rate').disabled = local || measuring;
  const plan = streaming.settings(quality.value, id, codec, dual, uploadRate(), yt && $('#yt-backup').checked);
  const first = encoderChoices(caps, codec)[0];
  const notes = [first ? 'Automatisch · ' + first.label : 'Kein Encoder verfügbar'];
  if (plan.height === 2160) notes.push(yt ? 'HD wird hochskaliert. YouTube nutzt normale Latenz.' : 'HD wird hochskaliert.');
  if (codec === 'av1') notes.push((plan.height === 2160 ? 'Zwei Kachelspalten · ' : '') + 'AV1 · SDR · ohne Aufnahme, TS und eingebettete Untertitel.');
  if (plan.height === 2160 && !caps.av1_uhd?.length) notes.push('AV1 in 4K benötigt einen Encoder mit zwei Kachelspalten.');
  if (yt && codec !== 'h264') notes.push('Empfang in Studio vorab prüfen. Bei Problemen H.264 wählen.');
  if (codec !== 'h264' && !first?.hardware) notes.push('Software-Encoding vorab lokal auf volle Bildrate testen.');
  if (!caps.enhanced_rtmp && (yt || local)) notes.push('HEVC benötigt GStreamer mit eflvmux.');
  $('#latency-help').textContent=({realtime:'Kurzer Puffer. Bei schwankendem Upload können Bilder ausfallen.', balanced:'Passt die Puffergrenze an die Auslastung an.',broadcast:'Mehr Reserve für kurze Engpässe. Benötigt bei Stau mehr Zeit.'})[$('#live-mode').value] + (yt && plan.height===2160 ? ' YouTube verwendet bei 4K normale Latenz.' : '');
  $('#codec-note').textContent = notes.join(' · ');
  $('#yt-summary').textContent = '16:9 · ' + fmt.format(plan.bitrate_kbps/1000) + ' Mbit/s' +
    (dual ? ' + 9:16 · ' + (plan.height === 2160 ? '1080 × 1920' : '720 × 1280') + ' · ' + fmt.format(plan.vertical/1000) + ' Mbit/s' : '') + ' · AAC';
  $('#yt-budget').textContent = local ? 'Lokale Probe ohne Upload' :
    (plan.insufficient ? 'Upload zu knapp. Qualität reduzieren. ' : plan.bitrate_kbps < plan.recommended ? 'Bitrate angepasst. ' : '') +
    'Mit Reserve ' + plan.need + ' Mbit/s Upload einplanen.';
  $('#yt-budget').toggleAttribute('data-alert',plan.insufficient);
  $('#yt-error').hidden = true;
  if (last) { updatePreview(last); renderSetup(last); }
}
$('#yt-form').addEventListener('input', updatePreset);
function youtubeError(message) {
  $('#yt-error').hidden = false;
  $('#yt-error').textContent = message;
}
$('#yt-form').onsubmit = async event => {
  event.preventDefault();
  if (busy || (measuring && !last?.runtime.running) || !last || cfg?.role !== 'encoder' || !quick) return;
  busy = true;
  const running = last.runtime.running;
  $('#yt-start').disabled = true;
  $('#yt-fields').disabled = true;
  $('#source-settings').disabled = true;
  try {
    if (running) {
      await api('POST', '/api/stop');
    } else if (last.user.role === 'operator') {
      await api('POST', '/api/start');
    } else {
      if ((!last.caps.rtmp && $('#destination').value !== 'local') || !last.caps[$('#yt-codec').value]?.length || !last.caps.aac || !last.caps.standby_switch)
        throw new Error('GStreamer benötigt RTMP, den Video-Encoder, AAC und fallbackswitch. Bitte Installation prüfen.');
      const next = streaming.configure(cfg, {
        platform: $('#destination').value,
        base: $('#yt-url').value, key: primaryKey.value(), key2: secondKey.value(),
        latency: $('#live-mode').value, codec: $('#yt-codec').value, upload: uploadRate(),
        backup: $('#yt-backup').checked, dual: $('#yt-dual').checked, follow: $('#yt-follow').checked, quality: $('#yt-quality').value,
      });
      clearTimeout(saveTimer);
      if (!await save(next)) throw new Error('Einstellungen konnten nicht gespeichert werden. Der Stream wurde nicht gestartet.');
      loadPreset();
      await api('POST', '/api/start');
    }
    $('#yt-error').hidden = true;
  } catch (error) { youtubeError(error.message || 'Dienst nicht erreichbar.'); }
  finally {
    await poll();
    busy = false;
    renderSetup(last);
  }
};

function renderLive(status,running) {
  const values=status?.live || [];
  $('#live-metrics').hidden=!running || !values.length;
  const warnings=[];
  if (running && status?.signal==='lost') warnings.push('Eingangssignal fehlt. Quelle prüfen.');
  $('#live-values').innerHTML=values.map(v=>{
    const pressure=v.queue_ms>=v.limit_ms*0.75;
    if (/Fehler|stockt/.test(v.state)) warnings.push(v.target+' · '+v.state);
    if (pressure) warnings.push(v.target+' · Sendepuffer fast voll. Upload und Bitrate prüfen.');
    if (v.dropped) warnings.push(v.target+' · '+v.dropped+' Videobilder seit Start am Sender verworfen.');
    const metric=(name,value,unit='ms')=>value==null?'':'<div><dt>'+name+'</dt><dd>'+fmt.format(value)+' '+unit+'</dd></div>';
    return '<strong>'+esc(v.target)+' · '+esc(v.state)+'</strong><dl class="live-grid">'+
      metric('Eingangsalter',v.input_ms)+metric('Verarbeitung',v.processing_ms)+metric('Encoderpfad',v.encoder_ms)+
      metric('Intern gesamt',v.internal_ms)+metric('Sendepuffer',v.queue_ms)+metric('Puffergrenze',v.limit_ms)+
      metric('Tonabstand',v.audio_lead_ms)+metric('Bildtakt-Jitter',v.cadence_jitter_ms)+metric('Upload',v.kbps,'kbit/s')+
      metric('Neuverbindungen',v.retries,'')+'</dl>';
  }).join('');
  $('#live-health').hidden=!running || !warnings.length;
  $('#live-health').textContent=warnings.join(' ');
}

function renderSetup(st) {
  const { running, status, last_error } = st.runtime;
  document.body.classList.toggle('on-air', running);
  $('#mode-quick').disabled = busy || (running && !st.config.encoder.rtmp.enabled);
  $('#source-settings').disabled = busy || (quick && running);
  if (st.config.role !== 'encoder') return;
  const locked = running && st.config.encoder.rtmp.enabled && !st.config.encoder.rtmp.local_test &&
    [st.config.encoder.rtmp.url,st.config.encoder.rtmp.portrait && st.config.encoder.rtmp.portrait_url].some(url=>url && streaming.detect(url)==='youtube');
  $('#live-lock').hidden=!locked;
  $('#enc-form .form').inert=locked;
  $('#source-settings').disabled=busy || (quick && running) || locked;
  $('#role-seg').inert=locked;
  renderLive(status,running);
  $('#listen-panel').hidden=!running || !st.config.encoder.audio.listen;
  const ts=status?.tr101290;
  $('#ts-check').hidden=!running || !ts;
  if(ts) $('#ts-check').textContent='TR 101 290 · Stichprobe '+ts.packets+' Pakete · Sync '+ts.sync_errors+' · CC '+ts.cc_errors+' · PAT '+ts.pat_errors+' · PMT '+ts.pmt_errors+' · CRC '+ts.crc_errors+' · PCR-Lücke max. '+fmt.format(ts.max_pcr_gap_ms)+' ms · PIDs '+ts.es_pids.join(', ');
  if (!quick) {
    if (running && status?.rtmp?.includes('Fehler')) {
      $('#stage-title').textContent = 'RTMP-Verbindung fehlgeschlagen';
      $('#chip-live').textContent = 'RTMP-Fehler';
      $('#chip-live').dataset.s = 'warn';
    } else if (running && st.config.encoder.rtmp.local_test) {
      $('#chip-live').textContent = 'Test';
      $('#stage-title').textContent = 'Lokaler Test';
    }
    return;
  }
  const local = running ? st.config.encoder.rtmp.local_test : $('#destination').value === 'local';
  const platform = running ? (local ? 'local' : streaming.detect(st.config.encoder.rtmp.url)) : $('#destination').value;
  const target = streaming.destinations[platform].name;
  $('#yt-fields').disabled = busy || running || st.user.role === 'operator';
  $('#yt-form').noValidate = running;
  $('#yt-heading').textContent = running ? target : 'Stream einrichten';
  $('#yt-start').disabled = busy || (measuring && !running);
  if (!running) progress();
  const rateWarning = $('#rate-warning');
  const expected = st.config.encoder.video.fps;
  rateWarning.hidden = !running || !streaming.belowRealtime(status, expected);
  if (!rateWarning.hidden) {
    const warning = 'Bildrate unter Soll (' + expected + ' fps). Kleinere Auflösung, weniger Bilder pro Sekunde oder einen Hardware-Encoder wählen.';
    if (rateWarning.textContent !== warning) rateWarning.textContent = warning;
  }
  const transport = $('#transport');
  transport.hidden = !running || local;
  if (!transport.hidden) {
    const streams = status?.rtmp_transport || [];
    const traffic = streams.map(([sent, ack], i) => (status.live?.[i]?.target || (i ? '9:16' : '16:9')) + ' · ' +
      fmt.format(sent/1e6) + ' MB gesendet · ' + (ack ? fmt.format(ack/1e6) + ' MB vom Server quittiert' : 'noch keine RTMP-Quittung'));
    transport.textContent = [status?.encoder, ...traffic].filter(Boolean).join(' · ') || 'Verbindung wird aufgebaut …';
  }
  $('#yt-account').hidden = platform !== 'youtube' || st.user.role!=='admin';
  $('#yt-studio').hidden = platform !== 'youtube';
  $('#yt-start').textContent = busy ? 'Bitte warten …' : local ? (running ? 'Test stoppen' : 'Test starten') : running ? 'Stream stoppen' : 'Stream starten';
  $('#yt-start').toggleAttribute('data-live', running);
  $('#yt-note').textContent = local ? 'Prüft Bild, Ton und Encoder auf diesem Rechner. Kein Stream-Key und kein Upload erforderlich.' :
    running ? 'RTMP bestätigt den Transport. Vorschau und Freigabe beim Anbieter prüfen.' :
    'Beim Start wird der Schlüssel lokal gespeichert. Andere Streaming-Ziele des Hauptkanals werden deaktiviert.';
  const test = st.detected_input.startsWith('Testbild');
  $('#detected').textContent = test ? 'Testbild mit Prüfton. Für Kamerabild bitte eine Videoquelle wählen.' :
    st.config.encoder.input.kind === 'uvc' && !st.config.encoder.input.uvc_audio ? 'USB-Video ohne Ton' : st.detected_input;
  const testing = local && status?.rtmp === 'Test läuft';
  const sending = status?.rtmp === 'sendet' || status?.rtmp === '16:9 sendet · 9:16 sendet';
  const failed = /Fehler|stockt/.test(status?.rtmp) || (running && !status && !!last_error);
  $('#chip-live').hidden = !running || !status;
  $('#chip-live').textContent = testing ? 'Test · kein Upload' : sending ? 'Sendet' : failed ? 'Fehler' : 'Startet';
  $('#chip-live').dataset.s = sending ? 'live' : 'warn';
  $('#stage-title').textContent = !running ? 'Vorschau' : testing ? 'Test läuft' : sending ? 'Sendet an ' + target :
    failed ? 'Start oder Verbindung fehlgeschlagen' : local ? 'Encoder startet …' : 'Verbindung wird aufgebaut …';
  $('#stage-sub').textContent = !running ? 'Noch nicht auf Sendung' :
    status ? [status.input, status.rtmp || 'Kein RTMP-Ausgang', status.audio_tracks?.length ? 'AAC' : 'Keine Tonspur'].join(' · ') :
      last_error || 'Encoder startet …';
  if (running) $('#tiles').innerHTML = [
    tile('Sendezeit', dur(status?.uptime_s)),
    tile('Bilder/s', status ? fmt.format(status.fps) : dash),
    tile('Bitrate', status ? fmt.format(status.bitrate_kbps / 1000) : dash, 'Mbit/s'),
  ].join('');
}
const renderAdvanced = render;
render = function (st) { renderAdvanced(st); renderSetup(st); };

$('#caption-link').ontoggle=()=>{
  if(!$('#caption-link').open)return;
  const url=new URL('/captions',location.href);
  const local=['localhost','127.0.0.1','[::1]'].includes(url.hostname);
  $('#caption-qr').hidden=local;
  $('#qr-help').textContent=local?'Für ein Handy die Oberfläche über die LAN-Adresse des Senderechners öffnen. Zugriff mit Benutzerkonten absichern.':'Mit dem Handy im selben Netz scannen. Anmeldung und Berechtigungen gelten auch hier.';
  if(local)return;
  const qr=LzQR.create(url.href).modules, c=$('#caption-qr'),ctx=c.getContext('2d');
  c.width=c.height=(qr.size+8)*6;
  ctx.fillStyle='white';ctx.fillRect(0,0,c.width,c.height);ctx.fillStyle='black';
  for(let y=0;y<qr.size;y++)for(let x=0;x<qr.size;x++)if(qr.get(y,x))ctx.fillRect((x+4)*6,(y+4)*6,6,6);
};

function siteSeek(wall_ms){return api('POST','/api/rsp/seek',{wall_ms});}
for(const [id,delta] of [['#seek-minus',-5000],['#seek-plus',5000]])
  $(id).onclick=()=>{const t=last?.runtime.status?.playout?.feed.wall_ms;if(t)siteSeek(t+delta);};
$('#seek-live').onclick=()=>api('POST','/api/rsp/catchup');
async function siteChat(text=''){
  const items=await api('POST','/api/rsp/chat',{text});
  $('#site-log').replaceChildren(...items.slice(-12).map(m=>{
    const row=document.createElement('li');row.textContent=new Date(m.at).toLocaleTimeString()+' · '+m.name+' · '+m.text;return row;
  }));
}
$('#site-send').onsubmit=async e=>{e.preventDefault();const field=$('#site-send input');await siteChat(field.value);field.value='';};
setInterval(()=>{if($('#site-chat').open&&!$('#site-chat').hidden&&!document.hidden)siteChat().catch(()=>{});},4000);
