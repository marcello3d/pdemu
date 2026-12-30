import { gather, game as sort } from './files.js';
const $ = id => document.getElementById(id), worker = new Worker(new URL('worker.js', import.meta.url), { type: 'module' });
// Whole games on a real Playdate take this much longer than the single costs add up to; see ../bench.
const PACE = 1.35;
const lcd = $('lcd').getContext('2d'), image = lcd.createImageData(400, 240), dots = new Uint32Array(image.data.buffer), LIGHT = 0xffa7aeb1, DARK = 0xff191c1d;
let now, held = 0, angle = 0, docked = true, running = false, paused = false, audio, soundAt = 0, times = [], sums = null, lacks = [], menuWas = '', shown = 0;
// ---- What games save stays in this browser.
const db = new Promise((a, b) => { const r = indexedDB.open('playdate-emulator', 1); r.onupgradeneeded = () => r.result.createObjectStore('saved'); r.onsuccess = () => a(r.result); r.onerror = () => b(r.error); });
const store = async (mode, f) => { try { const s = (await db).transaction('saved', mode).objectStore('saved'); return await new Promise((a, b) => { const r = f(s); r.onsuccess = () => a(r.result); r.onerror = () => b(r.error); }); } catch { return undefined; } };
function note(head, why, busy) { $('load2').hidden = !!busy; $('drop').hidden = false; $('drop').style.display = ''; $('head').textContent = head; $('why').textContent = why; }
async function play(g) {
  now = g; running = false; paused = false; $('pause').textContent = 'pause'; times = []; sums = null; lacks = []; menuWas = ''; $('menu').replaceChildren(); $('says').textContent = ''; $('facts').textContent = 'loading ' + g.name; $('lack').hidden = true;
  document.title = g.name + ' - pdemu'; note('Translating…', g.name + ' is being turned into WebAssembly.', true); $('load').textContent = 'load other…'; $('load2').textContent = 'Load another…';
  worker.postMessage({ kind: 'load', files: g.files, kept: await store('readonly', s => s.get(g.id)) || {}, pace: PACE });
}
const take = async p => { try { sound(); await play(await p); } catch (e) { note('This does not work', e.message); } };
worker.onerror = e => note('This does not work', e.message || 'The emulator could not start.');
worker.onmessage = ({ data: m }) => {
  if (m.kind === 'ready') { $('facts').textContent = `${now.name}: ${(m.bytes / 1024).toFixed(0)} KB of ARM code -> ${(m.made / 1048576).toFixed(1)} MB of WebAssembly\n${m.functions.toLocaleString('en')} functions translated in ${(m.translated / 1000).toFixed(2)} s, compiled in ${(m.compiled / 1000).toFixed(2)} s`; note('Starting…', now.name, true); }
  else if (m.kind === 'begun') { $('drop').style.display = 'none'; running = true; $('pause').disabled = false; }
  else if (m.kind === 'says') { if (m.text.startsWith('? ')) { lacks.push(m.text.slice(2)); $('lack').hidden = false; $('lack').textContent = 'not supported yet: ' + lacks.join(' '); } else { const p = $('says'); p.textContent = (p.textContent + m.text + '\n').slice(-6000); p.scrollTop = 1e9; } }
  else if (m.kind === 'stopped') { running = false; $('pause').disabled = true; note('The game stopped', m.why); }
  else if (m.kind === 'saved') store('readwrite', s => s.put(m.files, now.id));
  else if (m.kind === 'picture' && running) picture(m);
};
function picture(m) {
  for (let y = 0, k = 0; y < 240; y++) for (let x = 0; x < 50; x++) { const b = m.picture[y * 52 + x]; for (let i = 7; i >= 0; i--) dots[k++] = b >> i & 1 ? LIGHT : DARK; }
  lcd.putImageData(image, 0, 0); hear(m.sound);
  times.push(m.ms); if (times.length > 126) times.shift(); sums ??= { n: 0, ms: 0, whole: 0, all: 0, took: 0, p: [0, 0, 0, 0] }; sums.n++; sums.ms += m.ms; sums.whole += m.whole; sums.all += m.cycles; sums.took += m.took; m.parts.forEach((v, i) => sums.p[i] += v);
  if (performance.now() - shown > 500 && sums.n) { hood(m); shown = performance.now(); sums = null; }
  if (m.menu !== menuWas) menu(menuWas = m.menu);
}
const PARTS = ['computing', 'wait: code', 'wait: data', 'wait: write', 'system'], EIGHTHS = ' ▁▂▃▄▅▆▇█', W = 42;
const left = (s, n) => String(s).padEnd(n), right = (s, n) => String(s).padStart(n);
function hood(m) {
  const ms = sums.ms / sums.n, slow = m.behind && sums.took > sums.whole;
  $('top').innerHTML = [['fps', `<i>${(1000 * sums.n / sums.whole).toFixed(1)}</i>`], ['frame', `${ms.toFixed(1)} ms`], ['cycles', `${(ms * 0.168).toFixed(1)} M per frame, of 168 M a second`], ['host', `${(sums.took / sums.n).toFixed(1)} ms per frame${slow ? '  <i>too slow: slow motion</i>' : ''}`]].map(([a, b]) => `${left(a, 8)}<b>${b}</b>`).join('\n');
  const c = [sums.all - sums.p.reduce((a, b) => a + b), ...sums.p].map((v, i) => Math.max(0, v) * (i < 4 ? PACE : 1)), all = c.reduce((a, b) => a + b) || 1, p = c.map(v => v / all); // the system's part was measured as it is
  $('parts').innerHTML = p.map((v, i) => { const n = Math.round(v * 14); return `${left(PARTS[i], 12)}<i>${'#'.repeat(n)}</i>${'.'.repeat(14 - n)}<b>${right((v * ms).toFixed(1), 6)}</b> ms${right((v * 100).toFixed(0), 4)}%`; }).join('\n');
  // Three pictures to a sign, the slowest counts. Five lines high.
  const top = Math.max(100, Math.ceil(Math.max(...times) / 50) * 50), cells = []; for (let i = 0; i < times.length; i += 3) cells.push(Math.max(...times.slice(i, i + 3))); const rows = [];
  for (let y = 4; y >= 0; y--) rows.push(cells.map(t => EIGHTHS[Math.max(0, Math.min(8, Math.round((t / top * 5 - y) * 8)))]).join('').padEnd(W));
  $('graph').textContent = rows.join('\n') + `\n${left('^ ' + top + ' ms at the top', 24)}${right('slowest ' + Math.max(...times).toFixed(0) + ' ms', W - 24)}`;
}
function menu(text) {
  $('menu').replaceChildren(...text.split('\n').filter(Boolean).map(l => { const [k, kind, value, title, ...options] = l.split('\t'); let e; const say = v => worker.postMessage({ kind: 'choose', item: +k, value: v });
    if (kind === '2') { e = document.createElement('select'); e.setAttribute('aria-label', title); options.forEach((o, i) => e.add(new Option(`${title}: ${o}`, i, false, i == value))); e.onchange = () => say(+e.value); }
    else if (kind === '1') { e = document.createElement('label'); const c = document.createElement('input'); const t = document.createElement('span'); t.textContent = title.toLowerCase(); c.type = 'checkbox'; c.checked = value === '1'; c.onchange = () => say(+c.checked); e.append(c, t); }
    else { e = document.createElement('button'); e.textContent = title.toLowerCase(); e.onclick = () => { say(0); e.blur(); }; } return e; }));
}
// ---- Sound
// An iPhone with its ringer off keeps web pages silent, unless they say that they play something, as a video does. With the sound off here, other music may go on.
function session() { if (navigator.audioSession) navigator.audioSession.type = $('loud').checked ? 'playback' : 'ambient'; }
function sound() { session(); audio ??= new AudioContext({ sampleRate: 44100 }); audio.resume(); }
$('loud').addEventListener('change', () => { if (audio) sound(); });
// After a call or a locked screen the sound only comes back with a touch.
addEventListener('pointerup', () => { if (audio && audio.state !== 'running') audio.resume(); });
function hear(s) {
  if (!audio || !$('loud').checked || !s.length || audio.state !== 'running') return; const n = s.length / 2, b = audio.createBuffer(2, n, 44100), l = b.getChannelData(0), r = b.getChannelData(1); for (let i = 0; i < n; i++) { l[i] = s[2 * i] / 32768; r[i] = s[2 * i + 1] / 32768; }
  const q = audio.createBufferSource(); q.buffer = b; q.connect(audio.destination); if (soundAt < audio.currentTime + .01 || soundAt > audio.currentTime + 1) soundAt = audio.currentTime + .12; q.start(soundAt); soundAt += n / 44100;
}
// ---- Buttons and the crank
const KEYS = { ArrowLeft: 1, ArrowRight: 2, ArrowUp: 4, ArrowDown: 8, KeyZ: 16, KeyX: 32 };
const hold = (k, on) => { held = on ? held | k : held & ~k; worker.postMessage({ kind: 'keys', held }); document.querySelectorAll('[data-k]').forEach(b => b.classList.toggle('on', !!(held & b.dataset.k))); };
const turn = (a, d) => { angle = (a % 360 + 360) % 360; docked = d; worker.postMessage({ kind: 'crank', angle, docked }); $('crank').firstElementChild.style.transform = `rotate(${angle}deg)`; $('crank').setAttribute('aria-valuenow', Math.round(angle)); $('fold').textContent = d ? 'crank: in' : `crank: ${Math.round(angle)}°`; };
addEventListener('keydown', e => { if (e.metaKey || e.ctrlKey || !running || /SELECT/.test(e.target.tagName)) return; const k = KEYS[e.code]; if (k) { hold(k, true); e.preventDefault(); } else if (e.key === ',') turn(angle - 12, false); else if (e.key === '.') turn(angle + 12, false); else if (e.code === 'KeyC') turn(angle, true); });
addEventListener('keyup', e => { const k = KEYS[e.code]; if (k) hold(k, false); }); addEventListener('blur', () => hold(63, false));
document.querySelectorAll('[data-k]').forEach(b => { b.onpointerdown = e => { b.setPointerCapture(e.pointerId); hold(+b.dataset.k, true); }; b.onpointerup = b.onpointercancel = () => hold(+b.dataset.k, false); });
$('crank').onpointerdown = e => { $('crank').setPointerCapture(e.pointerId); $('crank').onpointermove(e); };
$('crank').onpointermove = e => { if (!e.buttons) return; const r = $('crank').getBoundingClientRect(); turn(Math.atan2(e.clientX - r.x - r.width / 2, r.y + r.height / 2 - e.clientY) * 180 / Math.PI, false); };
// ---- Opening things
$('open').onclick = () => { $('games').hidePopover(); $('file').click(); }; $('file').onchange = e => { if (e.target.files.length) take(gather([...e.target.files])); e.target.value = ''; };
addEventListener('dragover', e => { e.preventDefault(); $('device').classList.add('over'); }); addEventListener('dragleave', e => { if (!e.relatedTarget) $('device').classList.remove('over'); });
addEventListener('drop', e => { e.preventDefault(); $('device').classList.remove('over'); const l = [...e.dataTransfer.items].map(i => i.webkitGetAsEntry?.()).filter(Boolean); take(gather([...e.dataTransfer.files], l)); });
$('real').onchange = e => worker.postMessage({ kind: 'real', on: e.target.checked }); $('pause').onclick = () => { paused = !paused; $('pause').textContent = paused ? 'go on' : 'pause'; worker.postMessage({ kind: 'pause', on: paused }); };
document.addEventListener('visibilitychange', () => { if (running && !paused) worker.postMessage({ kind: 'pause', on: document.hidden }); });
// Games that lie beside this page. They are in the menu if they are there.
const HERE = { coconut: ['pdex.bin', 'pdxinfo', 'world.bin'], train: ['pdex.bin', 'pdxinfo'] };
for (const [dir, names] of Object.entries(HERE)) {
  const get = n => fetch(`${dir}/${n}`), b = document.querySelector(`[data-game=${dir}]`);
  get('pdxinfo').then(r => { if (r.ok) b.hidden = false; }).catch(() => {});
  b.onclick = () => { $('games').hidePopover(); take(Promise.all(names.map(async n => { const r = await get(n); if (!r.ok) throw new Error('The game could not be loaded.'); return [n, new Uint8Array(await r.arrayBuffer())]; })).then(l => sort(Object.fromEntries(l)))); };
}
// ---- The menu to load them from opens under its button, or above where there is no room.
const choices = () => [...$('games').children].filter(b => b.offsetParent || b.getClientRects().length);
for (const b of [$('load'), $('load2')]) b.onclick = () => {
  const m = $('games'); m.showPopover(); const r = b.getBoundingClientRect(), w = m.offsetWidth, h = m.offsetHeight, under = r.bottom + 6;
  m.style.left = Math.max(8, Math.min(b.id === 'load' ? r.left : r.left + r.width / 2 - w / 2, innerWidth - w - 8)) + 'px'; m.style.top = Math.max(8, under + h > innerHeight - 8 ? r.top - h - 6 : under) + 'px'; choices()[0]?.focus({ focusVisible: false });
};
$('games').onkeydown = e => { const l = choices(), d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (d) { l[(l.indexOf(document.activeElement) + d + l.length) % l.length].focus(); e.preventDefault(); } e.stopPropagation(); };
addEventListener('scroll', () => $('games').hidePopover()); addEventListener('resize', () => $('games').hidePopover());
