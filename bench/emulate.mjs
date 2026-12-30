// Runs a speed test in the emulator and prints what it says, to hold against real.txt with compare.py: node bench/emulate.mjs bench/SystemSpeed.pdx > emulated.txt
// With a third word it does not wait between pictures, which SoundSpeed.pdx needs.
import { readFileSync, readdirSync, statSync } from 'node:fs'; import { unpack, start } from '../site/core.js';
const pdx = process.argv[2] + '/', files = {}; for (const f of readdirSync(pdx, { recursive: true })) if (statSync(pdx + f).isFile()) files[f] = readFileSync(pdx + f);
let done = false; const g = await start(readFileSync(new URL('../site/emulator.wasm', import.meta.url)), await unpack(files['pdex.bin']), { files, log: s => { console.log(s); if (s === 'all done') done = true; } });
g.begin(); for (let i = 0; i < 3000 && !done; i++) { const ms = g.emu.picture(); if (!process.argv[3]) g.emu.wait(Math.max(0, 33 - ms)); }
