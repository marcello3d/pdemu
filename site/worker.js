// Runs the program and hands over each picture when a real Playdate would have finished it.
import { unpack, start } from './core.js';
let game, timer, asked, due = 0, held = 0, tapped = 0, crank = [0, true], real = true, paused = false, last = [0, 0, 0, 0, 0, 0], lastCycles = 0, behind = 0;
const MHZ = 164.5;
const fail = e => { clearTimeout(timer); const why = game?.stopped || e?.message || String(e);
  if (why.startsWith('again ')) { const s = split2(); game = null; return onmessage({ data: { ...asked, kept: { ...asked.kept, ...s }, args: why.slice(6) } }); } // the game wants to start anew
  game = null; postMessage({ kind: 'stopped', why }); };
function split(u, n) { const v = new DataView(u.buffer); let at = 0; const o = {}; while (at < n) { const a = v.getUint32(at, true), b = v.getUint32(at + 4, true); at += 8; o[new TextDecoder().decode(u.subarray(at, at + a))] = u.slice(at + a, at + a + b); at += a + b; } return o; }
const split2 = () => { try { const s = room(game.emu.saved()); if (s.length) { const f = split(s, s.length); postMessage({ kind: 'saved', files: f }); return f; } } catch {} return {}; };
const room = at => new Uint8Array(game.emu.memory.buffer, at, game.emu.room_len()).slice();
function step() {
  if (!game || paused) return;
  try {
    const e = game.emu; e.buttons(held | tapped); tapped = 0; /* also what was let go again since the last picture */ e.crank(crank[0], crank[1]);
    const t0 = performance.now(), ms = e.picture(), took = performance.now() - t0, least = 1000 / e.rate(); if (ms < least) e.wait(least - ms);
    const spent = game.spent(), cycles = e.cycles(), all = cycles - lastCycles, parts = spent.slice(0, 4).map((v, i) => v - last[i]); last = spent; lastCycles = cycles;
    const sound = game.sound(), picture = game.frame().slice(), saved = room(e.saved());
    const now = performance.now(), whole = Math.max(ms, least); due = real ? due + whole : now; if (due < now - 250) { due = now; behind++; } if (due > now + 2000) due = now;
    timer = setTimeout(() => { if (!game) return;
      postMessage({ kind: 'picture', picture, sound, ms, whole, took, cycles: all, parts, behind, functions: e.functions(), menu: new TextDecoder().decode(room(e.menu())) }, [picture.buffer, sound.buffer]);
      if (saved.length) postMessage({ kind: 'saved', files: split(saved, saved.length) }); step(); }, Math.max(0, due - now));
  } catch (e) { fail(e); }
}
onmessage = async ({ data: m }) => {
  if (m.kind === 'load') {
    clearTimeout(timer); game = null; asked = m; last = [0, 0, 0, 0, 0, 0]; lastCycles = 0; behind = 0; paused = false;
    try {
      const wasm = await (await fetch(new URL('emulator.wasm', import.meta.url))).arrayBuffer(), program = await unpack(m.files['pdex.bin']);
      game = await start(wasm, program, { files: m.files, kept: m.kept, args: m.args, log: s => postMessage({ kind: 'says', text: s }) }); game.emu.pace(m.pace); const t = new Date(); game.emu.clock((t - t.getTimezoneOffset() * 6e4) / 1000 - 946684800);
      postMessage({ kind: 'ready', functions: game.functions, bytes: program.image.length, made: game.code.length, translated: game.translated, compiled: game.compiled });
      game.begin(); postMessage({ kind: 'begun', ms: game.emu.micros() / 1000 }); last = game.spent(); lastCycles = game.emu.cycles(); due = performance.now(); step();
    } catch (e) { fail(e); }
  } else if (m.kind === 'keys') { held = m.held; tapped |= held; } else if (m.kind === 'crank') crank = [m.angle, m.docked]; else if (m.kind === 'real') real = m.on;
  else if (m.kind === 'pause') { clearTimeout(timer); paused = m.on; if (!paused) { due = performance.now(); step(); } }
  else if (m.kind === 'choose' && game) try { game.emu.choose(m.item, m.value); } catch (e) { fail(e); }
};
