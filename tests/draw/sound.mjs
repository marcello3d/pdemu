// Plays the sounds of the drawing test and compares every number with what sounds.py packed: node tests/draw/sound.mjs
import { readFileSync, readdirSync, statSync } from 'node:fs'; import { unpack, start } from '../../site/core.js';
const here = new URL('.', import.meta.url).pathname, pdx = here + 'DrawTest.pdx/', files = {}, want = JSON.parse(readFileSync(here + 'sounds.json'));
for (const f of readdirSync(pdx, { recursive: true })) if (statSync(pdx + f).isFile()) files[f] = readFileSync(pdx + f);
let ended = 0; const g = await start(readFileSync(here + '../../site/emulator.wasm'), await unpack(files['pdex.bin']), { files, log: s => { if (s.startsWith('ended')) ended++; } }), heard = [];
g.begin(); for (let i = 0; i < 400 && ended < 3; i++) { g.emu.wait(Math.max(0, 33 - g.emu.picture())); heard.push(...g.sound()); }
const L = heard.filter((_, i) => !(i & 1)), R = heard.filter((_, i) => i & 1), one = want.tone[0]; let from = 0, bad = ended !== 3;
// pdc cuts off the last 19 bytes of the sound in two channels. The tone plays at 22050 samples a second and at double rate, so each number comes once.
for (const [name, l, r] of [['packed', want.packed[0], want.packed[0]], ['both', ...want.both], ['tone', [...one, ...one], [...one, ...one].map(v => Math.trunc(v / 2))]]) {
  while (from < L.length && !L[from] && !R[from]) from++; let skip = 0; while (!l[skip] && !r[skip]) skip++; let off = 0; for (let i = skip; i < l.length - (name === 'both' ? 20 : 0); i++) if (L[from + i - skip] !== l[i] || R[from + i - skip] !== r[i]) off++;
  console.log(`${name}: ${l.length} samples, ${off} wrong`); if (off) bad = true; from += l.length - skip;
}
console.log(bad ? `NOT as expected, ${ended} of 3 ended` : 'all sounds as expected'); process.exit(bad ? 1 : 0);
