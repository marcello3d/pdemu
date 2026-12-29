// Finds the program in whatever was dropped: a .pdx folder, a .zip with one inside, or a pdex.bin.
async function unzip(blob) {
  const b = new Uint8Array(await blob.arrayBuffer()), v = new DataView(b.buffer); let end = b.length - 22; while (end >= 0 && v.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0) throw new Error('This zip file is damaged.');
  let at = v.getUint32(end + 16, true); const out = {};
  for (let i = v.getUint16(end + 10, true); i > 0; i--) {
    const how = v.getUint16(at + 10, true), size = v.getUint32(at + 20, true), n = v.getUint16(at + 28, true), skip = n + v.getUint16(at + 30, true) + v.getUint16(at + 32, true), local = v.getUint32(at + 42, true), name = new TextDecoder().decode(b.subarray(at + 46, at + 46 + n));
    const from = local + 30 + v.getUint16(local + 26, true) + v.getUint16(local + 28, true), raw = b.slice(from, from + size); at += 46 + skip;
    if (name.endsWith('/') || name.startsWith('__MACOSX')) continue;
    out[name] = how === 0 ? raw : new Uint8Array(await new Response(new Blob([raw]).stream().pipeThrough(new DecompressionStream('deflate-raw'))).arrayBuffer());
  }
  return out;
}
const read = async f => new Uint8Array(await f.arrayBuffer());
async function walk(entry, path, out) {
  if (entry.isFile) out[path + entry.name] = await read(await new Promise((a, b) => entry.file(a, b)));
  else { const r = entry.createReader(); for (;;) { const l = await new Promise((a, b) => r.readEntries(a, b)); if (!l.length) break; for (const e of l) await walk(e, path + entry.name + '/', out); } }
}
/** Names and contents of what was dropped or chosen. */
export async function gather(list, entries) {
  const out = {}; if (entries?.length) for (const e of entries) await walk(e, '', out); else for (const f of list) out[f.webkitRelativePath || f.name] = await read(f);
  for (const [n, d] of Object.entries(out)) if (/\.zip$/i.test(n)) { delete out[n]; Object.assign(out, await unzip(new Blob([d]))); }
  return game(out);
}
/** Keeps what lies beside the program, with names as the program knows them. */
export function game(all) {
  const names = Object.keys(all), main = names.filter(n => /(^|\/)pdex\.bin$/.test(n)).sort((a, b) => a.length - b.length)[0];
  if (!main) throw new Error(names.some(n => /(^|\/)main\.pdz$/.test(n)) ? 'This game is written in Lua. It needs the Playdate’s own system, so it cannot run here. Games written in C or Rust can.' : 'There is no Playdate program in there. Drop a .pdx folder, or a .zip with one inside.');
  const base = main.slice(0, -8), files = {}; for (const n of names) if (n.startsWith(base)) files[n.slice(base.length)] = all[n];
  const info = Object.fromEntries((files.pdxinfo ? new TextDecoder().decode(files.pdxinfo) : '').split('\n').map(l => l.split(/=(.*)/s).slice(0, 2)).filter(p => p[1]));
  return { files, name: info.name || base.replace(/\.pdx\/$/, '').split('/').pop() || 'Playdate game', id: info.bundleID || info.name || 'unknown' };
}
