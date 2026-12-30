// Compares every sound and answer of the sound test with what Panic's Simulator gave: node tests/sound/compare.mjs [FILE for what came out]
// A sound passes if its difference is at least so many decibels below it; known.json lists the ones that need more room, and why.
import { readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs'; import { gunzipSync } from 'node:zlib'; import { unpack, start } from '../../site/core.js';
const here = new URL('.', import.meta.url).pathname, pdx = here + 'SoundTest.pdx/', files = {}, known = JSON.parse(readFileSync(here + 'known.json')), kept = {};
for (const f of readdirSync(pdx, { recursive: true })) if (statSync(pdx + f).isFile()) files[f] = readFileSync(pdx + f);
const g = await start(readFileSync(here + '../../site/emulator.wasm'), await unpack(files['pdex.bin']), { files, log: s => { if (s[0] === '?') console.log(s); } });
g.emu.pace(0); // this many sounds at once are too much for a real one
g.begin(); for (let i = 0; i < 130; i++) { g.emu.wait(Math.max(0, 33 - g.emu.picture())); g.sound(); }
const at = g.emu.saved(), all = Buffer.from(new Uint8Array(g.emu.memory.buffer, at, g.emu.room_len()).slice()); for (let i = 0; i < all.length;) { const a = all.readUInt32LE(i), b = all.readUInt32LE(i + 4); kept[all.toString('utf8', i + 8, i + 8 + a)] = all.subarray(i + 8 + a, i + 8 + a + b); i += 8 + a + b; }
const want = gunzipSync(readFileSync(here + 'simulator.gz')), n = want.readUInt32LE(0), a = want.subarray(4, 4 + n), says = want.subarray(4 + n).toString().split('\n'), b = Buffer.from(kept['sound.bin'] ?? []), said = Buffer.from(kept['says.txt'] ?? []).toString().split('\n');
if (process.argv[2]) writeFileSync(process.argv[2], b); let bad = 0; const L = 12000, one = 36 + 4 * L;
for (let i = 0; i < a.length; i += one) {
  const name = a.subarray(i, i + 32).toString().replace(/\0.*/, ''); let all = 0, off = 0; if (b.length < i + one) { console.log('nothing more came out'); bad++; break; }
  // A tape begins at the first number that is not 0, and an MP3 begins with very small ones: one that is off by 1 there moves everything.
  let by = 0; if (name.startsWith('mp3')) { let least = Infinity; for (let d = -1500; d <= 1500; d++) { let e = 0; for (let k = 3000; k < 5000 && e < least; k++) e += (a.readInt16LE(i + 36 + 2 * k) - b.readInt16LE(i + 36 + 2 * (k + d))) ** 2; if (e < least) { least = e; by = d; } } }
  for (let k = Math.max(0, -by); k < L - Math.max(0, by); k++) for (const c of [36, 36 + 2 * L]) { const x = a.readInt16LE(i + c + 2 * k), y = b.readInt16LE(i + c + 2 * (k + by)); all += x * x; off += (x - y) ** 2; } if (process.env.MP3 && name.startsWith('mp3')) console.log(name, 'moved by', by);
  const db = off ? all ? 10 * Math.log10(all / off) : -99 : 199, need = known[name]?.[0] ?? 40; if (db < need) { bad++; console.log(`${name}: ${db.toFixed(1)} dB, not ${need}`); }
}
says.forEach((s, i) => { if (s !== said[i]) { bad++; console.log(`says ${s} | ${said[i]}`); } }); console.log(bad ? `NOT as expected: ${bad}` : `all ${a.length / one} sounds and ${says.length - 1} answers as expected`); process.exit(bad ? 1 : 0);
