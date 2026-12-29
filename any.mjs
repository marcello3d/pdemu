// Runs any program for some pictures and tells what is missing: node any.mjs PROGRAM.pdx [PICTURES] [picture.pbm]
import { readFileSync, readdirSync, writeFileSync, statSync } from 'node:fs'; import { unpack, start } from './site/core.js';
const [pdx, n = '60', shot] = process.argv.slice(2), files = {}; for (const f of readdirSync(pdx, { recursive: true })) if (statSync(pdx + '/' + f).isFile()) files[f] = readFileSync(pdx + '/' + f);
const missing = []; let g, sum = 0, i = 0;
try { g = await start(readFileSync(new URL('site/emulator.wasm', import.meta.url)), await unpack(files['pdex.bin']), { files, log: s => s.startsWith('? ') ? missing.push(s.slice(2)) : 0 }); g.begin(); for (; i < +n; i++) { sum += g.emu.picture(); g.emu.wait(20); } } catch (e) { console.log('  stopped after', i, 'pictures:', g?.stopped || String(e).slice(0, 160)); }
if (g) { const f = g.frame(); let dark = 0; for (let y = 0; y < 240; y++) for (let x = 0; x < 50; x++) for (let b = f[y * 52 + x] ^ 255; b; b &= b - 1) dark++; console.log(`${pdx.split('/').slice(-2)[0]}: ${i} pictures, ${(sum / Math.max(1, i)).toFixed(1)} ms each, ${dark} dark dots; missing: ${missing.join(' ') || 'nothing'}`);
  if (shot) { const o = Buffer.alloc(12000); for (let y = 0; y < 240; y++) for (let x = 0; x < 50; x++) o[y * 50 + x] = f[y * 52 + x] ^ 255; writeFileSync(shot, Buffer.concat([Buffer.from('P4\n400 240\n'), o])); } }
