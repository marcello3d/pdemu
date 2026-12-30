// Runs the drawing test and compares every screen and every answer with what Panic's Simulator gave: node tests/draw/compare.mjs [FOLDER to keep the screens in]
// simulator.gz holds what the Simulator gave (see record.sh). `known`: dots that still differ, and why, so that new differences stand out.
import { readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs'; import { gunzipSync } from 'node:zlib'; import { unpack, start } from '../../site/core.js';
const here = new URL('.', import.meta.url).pathname, pdx = here + 'DrawTest.pdx/', out = process.argv[2], SIZE = 52 * 240, files = {};
const known = JSON.parse(readFileSync(here + 'known.json'));
for (const f of readdirSync(pdx, { recursive: true })) if (statSync(pdx + f).isFile()) files[f] = readFileSync(pdx + f);
const missing = []; let done = false;
const g = await start(readFileSync(here + '../../site/emulator.wasm'), await unpack(files['pdex.bin']), { files, log: s => { if (s.startsWith('? ')) missing.push(s.slice(2)); else if (s === 'all done') done = true; else console.log(s); } });
g.begin(); for (let i = 0; i < 100 && !done; i++) { g.emu.picture(); g.emu.wait(20); }
const at = g.emu.saved(), all = Buffer.from(new Uint8Array(g.emu.memory.buffer, at, g.emu.room_len()).slice()), mine = {};
for (let i = 0; i < all.length;) { const a = all.readUInt32LE(i), b = all.readUInt32LE(i + 4); mine[all.toString('utf8', i + 8, i + 8 + a)] = all.subarray(i + 8 + a, i + 8 + a + b); i += 8 + a + b; }
if (out) for (const n in mine) writeFileSync(out + '/' + n, mine[n]);
const want = gunzipSync(readFileSync(here + 'simulator.gz')), n = want.readUInt32LE(0), frames = want.subarray(4, 4 + n), says = want.toString('utf8', 4 + n); let bad = !done, dots = 0;
if (!done) console.log('it did not finish'); if (missing.length) { bad = true; console.log('missing:', missing.join(' ')); }
for (let s = 0; s < n / SIZE; s++) {
  let d = 0; for (let y = 0; y < 240; y++) for (let x = 0; x < 50; x++) for (let b = frames[s * SIZE + y * 52 + x] ^ (mine['frames.bin'][s * SIZE + y * 52 + x] ?? 0); b; b &= b - 1) d++;
  const k = known.dots[s]?.[0] ?? 0; dots += d; if (d !== k) { console.log(`screen ${s}: ${d} dots differ${k ? `, ${k} were known` : ''}`); if (d > k) bad = true; }
}
const a = says.split('\n'), b = mine['says.txt'].toString().split('\n'); let scene = '';
for (let i = 0; i < Math.max(a.length, b.length); i++) { if (a[i]?.startsWith('==')) scene = a[i]; if (a[i] !== b[i] && !known.says.includes(a[i])) { bad = true; console.log(`${scene}: "${b[i]}" instead of "${a[i]}"`); } }
console.log(bad ? 'NOT as expected' : `${n / SIZE} screens as expected, ${dots} dots differ in all`); process.exit(bad ? 1 : 0);
