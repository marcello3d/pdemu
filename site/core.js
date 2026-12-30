// Loads a Playdate program into the emulator. Works in a browser, in a worker and in node.
const text = new TextEncoder(), say = new TextDecoder();
async function inflate(bytes, kind) {
  const s = new Blob([bytes]).stream().pipeThrough(new DecompressionStream(kind));
  return new Uint8Array(await new Response(s).arrayBuffer());
}
/** Takes a pdex.bin apart. */
export async function unpack(bin) {
  const v = new DataView(bin.buffer, bin.byteOffset, bin.byteLength);
  if (say.decode(bin.subarray(0, 12)) !== 'Playdate PDX') throw new Error('This is not a Playdate program (pdex.bin).');
  if (v.getUint32(12, true) & 0x40000000) throw new Error('This game is locked to its owner’s Playdate, so it cannot run here.');
  const [file, size, entry, relocs] = [32, 36, 40, 44].map(at => v.getUint32(at, true));
  const all = await inflate(bin.subarray(48), 'deflate');
  if (all.length < file + relocs * 4) throw new Error('This program is damaged or incomplete.');
  return { image: all.subarray(0, file), size, entry, relocs: all.slice(file, file + relocs * 4) };
}
/** Starts the emulator with a program. `files`: name → bytes, `kept`: what the game saved earlier. */
export async function start(wasm, program, { files = {}, kept = {}, strict = false, args = '', log = () => {}, code: seen = () => {} } = {}) {
  const table = new WebAssembly.Table({ element: 'anyfunc', initial: 1 });
  let made, stopped = '';
  const read = (at, n) => new Uint8Array(emu.memory.buffer, at, n);
  const { instance } = await WebAssembly.instantiate(wasm, { page: {
    enter: (...a) => made.enter(...a),
    compile(at, n) { new WebAssembly.Instance(new WebAssembly.Module(read(at, n).slice()), { e: env, g: made }); },
    say(kind, at, n) { const s = say.decode(read(at, n).slice()); if (s[0] === '~') return; if (kind) { stopped = s; throw new Error(s); } log(s); },
  } });
  const emu = instance.exports;
  const env = { memory: emu.memory, table, miss_i: emu.miss_i, miss_d: emu.miss_d, wrote: emu.wrote, host: emu.host, absent: emu.absent };
  const put = (...parts) => { const n = parts.reduce((a, p) => a + p.length, 0); let at = emu.room(n); for (const p of parts) { read(at, p.length).set(p); at += p.length; } };
  const file = (name, data, own) => { const n = text.encode(name); put(n, data); emu.file(n.length, own); };
  for (const [n, d] of Object.entries(files)) file(n, d, false);
  for (const [n, d] of Object.entries(kept)) file(n, d, true);
  if (strict) emu.strict(); if (args) { put(text.encode(args)); emu.args(); }
  put(program.image, program.relocs);
  const t0 = performance.now();
  emu.load(program.image.length, program.size, program.relocs.length / 4, program.entry);
  const t1 = performance.now(), code = read(emu.made(), emu.made_len()).slice();
  seen(code); table.grow(emu.table_len());
  const module = await WebAssembly.compile(code);
  made = (await WebAssembly.instantiate(module, { e: env })).exports;
  const t2 = performance.now();
  return { emu, code, entry: program.entry, functions: emu.functions(), translated: t1 - t0, compiled: t2 - t1,
    begin() { emu.begin(program.entry); }, message(s) { put(text.encode(s)); emu.message(); },
    frame: () => read(emu.frame(), 52 * 240), spent: () => [...new Float64Array(emu.memory.buffer, emu.spent(), 6)],
    sound() { const at = emu.sound(), n = emu.room_len() >> 1; return n ? new Int16Array(emu.memory.buffer, at, n).slice() : new Int16Array(0); }, get stopped() { return stopped; } };
}
