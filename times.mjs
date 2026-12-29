// How long pictures take, and how fast the emulator itself is: node times.mjs PROGRAM.pdx SCENE PICTURES
import { readFileSync } from 'node:fs'; import { unpack, start } from './site/core.js';
const [pdx, scene = '0', n = '60'] = process.argv.slice(2); const files = {}; try { files['world.bin'] = readFileSync(pdx + '/world.bin'); } catch {}
const g = await start(readFileSync(new URL('site/emulator.wasm', import.meta.url)), await unpack(readFileSync(pdx + '/pdex.bin')), { files, strict: true });
g.begin(); g.message('scene ' + scene); g.emu.picture(); let sum = 0, all = []; const t = performance.now(), from = g.emu.micros();
for (let i = 0; i < +n; i++) { const ms = g.emu.picture(); all.push(ms); sum += ms; if (ms < 1000 / 30) g.emu.wait(1000 / 30 - ms); g.sound(); }
const real = performance.now() - t; console.log(`${n} pictures: ${(sum / n).toFixed(1)} ms each; longest ${Math.max(...all).toFixed(0)}; the emulator took ${real | 0} ms for ${(g.emu.micros() - from) / 1000 | 0} ms, ${((g.emu.micros() - from) / 1000 / real).toFixed(1)} times as fast as a Playdate`);
