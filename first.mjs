import { readFileSync, writeFileSync } from 'node:fs'; import { unpack, start } from './site/core.js';
const [bin, world] = process.argv.slice(2); const p = await unpack(readFileSync(bin)); console.log('image', p.image.length, 'size', p.size, 'entry', p.entry.toString(16), 'relocs', p.relocs.length / 4);
const g = await start(readFileSync(new URL('site/emulator.wasm', import.meta.url)), p, { files: world ? { 'world.bin': readFileSync(world) } : {}, strict: true, code: c => writeFileSync('target/game.wasm', c), log: s => console.log('>', s) }).catch(e => { console.log((e.stack || String(e)).slice(0, 1500)); process.exit(1) });
console.log(g.functions, 'functions', g.code.length, 'bytes', g.translated | 0, 'ms', g.compiled | 0, 'ms');
g.begin(); console.log('begun', (g.emu.micros() / 1000) | 0, 'ms'); for (let i = 0; i < (+process.env.N || 5); i++) console.log(g.emu.picture().toFixed(1));
