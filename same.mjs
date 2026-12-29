// Compares every picture with the emulator in reference/: node same.mjs PROGRAM.pdx numbers-of-the-other.txt SCENE
import { readFileSync } from 'node:fs'; import { unpack, start } from './site/core.js';
const [pdx, other, scene = '0'] = process.argv.slice(2), want = readFileSync(other, 'utf8').split('\n').filter(l => /^[0-9a-f]{8}$/.test(l));
const g = await start(readFileSync(new URL('site/emulator.wasm', import.meta.url)), await unpack(readFileSync(pdx + '/pdex.bin')), { files: { 'world.bin': readFileSync(pdx + '/world.bin') }, strict: true });
const B = [4, 36, 2, 5, 32, 16, 0, 8]; let t = 1e7, bad = 0, first = -1; g.begin(); g.emu.even(t); g.message('scene ' + scene);
for (let i = 0; i < want.length; i++) {
  g.emu.even(t += 40000); g.emu.buttons(B[Math.floor(i / 13) % 8]); g.emu.picture();
  const f = g.frame(); let h = 2166136261; for (let y = 0; y < 240; y++) for (let x = 0; x < 50; x++) h = Math.imul(h ^ f[y * 52 + x], 16777619);
  if ((h >>> 0).toString(16).padStart(8, '0') !== want[i]) { bad++; if (first < 0) first = i; }
}
console.log(`scene ${scene}: ${want.length} pictures, ${bad} differ${bad ? ', the first is ' + first : ''}`);
