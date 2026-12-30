//! The system's bitmaps: making them, reading them from files, and what is set for drawing.
use crate::{draw::*, layout::*, run::*};
/// What is set for drawing. Programs put these on a stack.
#[derive(Clone, Copy)]
pub struct Set { pub to: u32, pub off: (i32, i32), pub clip: Option<Box4>, pub mode: u32, pub stencil: u32, pub tile: bool, pub font: u32, pub tracking: i32, pub leading: i32 }
impl Default for Set { fn default() -> Set { Set { to: 0, off: (0, 0), clip: None, mode: 0, stencil: 0, tile: false, font: 0, tracking: 0, leading: 0 } } }
pub const SCREEN: Bits = Bits { w: 400, h: 240, row: 52, mask: 0, data: FRAME };
const TABLE: u32 = 0x6c62_6174;
fn copy(from: u32, to: u32, n: u32) { bytes(to, n).copy_from_slice(bytes(from, n)) }
/// A picture in a file: how large the whole is, the part that was kept, where that lies, and its dots.
struct Cell<'a> { w: i32, h: i32, x: i32, y: i32, cw: i32, ch: i32, row: usize, data: &'a [u8], mask: Option<&'a [u8]> }
fn cell(b: &[u8]) -> Option<Cell<'_>> {
    let v = |i: usize| b.get(2 * i..2 * i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as i32); let (cw, ch, row, l, r, t, d, kind) = (v(0)?, v(1)?, v(2)? as usize, v(3)?, v(4)?, v(5)?, v(6)?, v(7)?);
    if row * 8 < cw as usize { return None } let n = row * ch as usize; let data = b.get(16..16 + n)?; let mask = if kind & 3 != 0 { Some(b.get(16 + n..16 + 2 * n)?) } else { None };
    Some(Cell { w: cw + l + r, h: ch + t + d, x: l, y: t, cw, ch, row, data, mask })
}
impl Cell<'_> {
    /// A mask is needed also when an empty border was cut off.
    fn masked(&self) -> bool { self.mask.is_some() || self.w != self.cw || self.h != self.ch }
    fn write(&self, b: Bits) {
        bytes(b.data, b.size()).fill(0); if b.mask != 0 { bytes(b.mask, b.size()).fill(0) }
        for y in 0..self.ch { for x in 0..self.cw {
            let (k, bit) = (y as usize * self.row + x as usize / 8, 0x80 >> (x & 7)); let (u, v) = (x + self.x, y + self.y); let q = v as u32 * b.row + u as u32 / 8; let m = 0x80u8 >> (u & 7);
            if self.data[k] & bit != 0 { bytes(b.data + q, 1)[0] |= m } if b.mask != 0 && self.mask.is_none_or(|a| a[k] & bit != 0) { bytes(b.mask + q, 1)[0] |= m }
        } }
    }
}
fn words(l: i32, r: i32) -> u64 { ((r + 31 >> 5) - (l >> 5)) as u64 }
/// Finding a file on the Playdate's disk and opening it: 10 ms, whatever is in it. What each byte adds is a guess.
pub const OPENING: u64 = 1_600_000;
impl Run {
    pub fn set(&mut self) -> &mut Set { if self.sets.is_empty() { self.sets.push(Set::default()) } self.sets.last_mut().unwrap() }
    /// Before every picture: back to the screen, nothing cut off. The rest stays as it was.
    pub fn unwind(&mut self) { self.set(); self.sets.truncate(1); let s = self.set(); s.to = 0; s.clip = None; s.stencil = 0; }
    pub fn pen(&mut self) -> Pen {
        let s = *self.set(); let to = if s.to == 0 { SCREEN } else { Bits::of(s.to).unwrap_or(Bits::NONE) }; let all = if s.to == 0 { (0, 0, 400 / self.view.scale, 240 / self.view.scale) } else { (0, 0, to.w, to.h) };
        Pen { to, clip: s.clip.map_or(all, |c| meet(c, all)), stencil: Bits::of(s.stencil).map(|b| (b, s.tile)) }
    }
    // ---- Drawing takes time: so many cycles for each row, and for each word of 32 dots in it. What lines up with whole bytes is cheaper. All of this fits what a real Playdate took, see bench/system.
    /// Once a program has sprites, the system also writes down where something was drawn on the screen.
    pub fn noted(&mut self) { if self.sprites.used && !self.sprites.painting && self.set().to == 0 { self.cost(900) } }
    /// One color or pattern in a rectangle.
    pub fn flat(&mut self, b: Box4) {
        if b.0 >= b.2 || b.1 >= b.3 { return self.cost(200) } self.noted(); let odd = b.0 & 7 != 0 || b.2 & 7 != 0;
        self.cost(80 + (b.3 - b.1) as u64 * (60 + 8 * words(b.0, b.2) + if odd { 106 - 40 * (b.2 - b.0 == 1) as u64 } else { 0 }))
    }
    /// The part `a` of a bitmap whose left side is at `x`.
    fn copied(&mut self, b: Bits, a: Box4, x: i32, flip: u32, mode: u32, stencil: bool) -> u64 {
        if a.0 >= a.2 || a.1 >= a.3 { return 290 } let (n, h) = (words(a.0, a.2), (a.3 - a.1) as u64); let even = flip & 1 == 0 && mode == 0 && !stencil;
        let far = (h * b.row as u64).saturating_sub(1024); // more than fits in the cache beside the screen
        let n = if b.mask != 0 { if even && x & 31 == 0 { 580 + h * (198 + 17 * n) + 12 * far } else { 550 + h * (220 + 41 * n) + 6 * far } }
            else if !even || (x | a.0 | a.2) & 7 != 0 { 570 + h * (214 + 26 * n) } else { 380 + h * (30 + 9 * n) + 3 * far }; if stencil { n * 3 / 2 } else { n }
    }
    /// Dot by dot, turned around.
    fn turned(&mut self, b: Bits, t: &Turn) {
        let dots = t.w.clamp(0, 400) as u64 * t.h.clamp(0, 240) as u64; let own = (b.w * b.h) as u64; let far = b.size() * (1 + (b.mask != 0) as u32) > 4096;
        let n = if t.sin.abs() < 1e-4 && t.cos > 0. && t.sx == 1. && t.sy == 1. { self.copied(b, (0, 0, b.w, b.h), 1, 0, 0, false) } else if t.sin.abs() < 1e-4 || t.cos.abs() < 1e-4 { 500 + dots * 87 / 2 }
            else { 13_600 + dots * if far { 105 } else { 72 } - 5 * own.min(dots) }; self.cost(n)
    }
    pub fn bitmap(&mut self, w: i32, h: i32, row: u32, mask: bool) -> u32 {
        if w <= 0 || h <= 0 || w > 0x4000 || h > 0x4000 { return 0 } let n = row * h as u32; let p = self.take(HEAD + n * (1 + mask as u32)); if p == 0 { return 0 } self.cost(6500 + n as u64 * 13 / 2);
        Bits { w, h, row, data: p + HEAD, mask: if mask { p + HEAD + n } else { 0 } }.put(p); poke(p + 24, 0); bytes(p + HEAD, n * (1 + mask as u32)).fill(0); p
    }
    pub fn new_bitmap(&mut self, w: i32, h: i32, k: u32) -> u32 {
        let holes = k == 2 || k > 3 && bytes(k + 8, 8).iter().any(|b| *b != 0xff); let p = self.bitmap(w, h, (w.max(0) as u32 + 31) / 32 * 4, holes); if p != 0 { self.clear(p, k); if holes && k > 3 { let b = Bits::of(p).unwrap(); for y in 0..h as u32 { let v = bytes(k + 8 + (y & 7), 1)[0]; bytes(b.mask + y * b.row, b.row).fill(v) } } } p
    }
    pub fn clear(&mut self, p: u32, k: u32) {
        let Some(b) = Bits::of(p) else { return }; bytes(b.data, b.size()).fill(if k == 1 || k == 3 { 255 } else { 0 }); if b.mask != 0 { bytes(b.mask, b.size()).fill(if k == 2 { 0 } else { 255 }) }
        if k > 3 { for y in 0..b.h as u32 { let v = bytes(k + (y & 7), 1)[0]; bytes(b.data + y * b.row, b.row).fill(v) } } // the holes of a pattern do not count here
        self.cost(b.size() as u64 * 8)
    }
    pub fn copy_bitmap(&mut self, b: Bits) -> u32 { let p = self.bitmap(b.w, b.h, b.row, b.mask != 0); if let Some(q) = Bits::of(p) { copy(b.data, q.data, b.size()); if b.mask != 0 { copy(b.mask, q.mask, b.size()) } self.cost(b.size() as u64 * if b.mask != 0 { 23 } else { 9 }) } p }
    pub fn free_bitmap(&mut self, p: u32) { if self.blocks.contains_key(&p) && Bits::of(p).is_some() { self.cost(1200); let m = peek(p + 24); poke(p + 20, 0); self.blocks.remove(&m); self.blocks.remove(&p); } }
    pub fn set_mask(&mut self, p: u32, m: u32) -> u32 {
        let (Some(b), Some(m)) = (Bits::of(p), Bits::of(m)) else { return 0 }; if (b.w, b.h) != (m.w, m.h) { return 0 }
        let mask = if b.mask != 0 { b.mask } else { let q = self.take(b.size()); if q == 0 { return 0 } poke(p + 12, q); poke(p + 24, q); q }; bytes(mask, b.size()).fill(0);
        for y in 0..b.h { for x in 0..b.w { if m.white(x, y) { bytes(mask + y as u32 * b.row + x as u32 / 8, 1)[0] |= 0x80 >> (x & 7) } } } 1
    }
    /// A bitmap that is the mask of another one, not a copy.
    pub fn get_mask(&mut self, p: u32) -> u32 { let Some(b) = Bits::of(p) else { return 0 }; if b.mask == 0 { return 0 } self.view(Bits { data: b.mask, mask: 0, ..b }) }
    pub fn view(&mut self, b: Bits) -> u32 { let p = self.take(HEAD); if p != 0 { b.put(p); poke(p + 24, 0) } p }

    // ---- Files
    /// A file of the program, however its name was written: with or without an ending. Unpacked and without its head, which says what kind it is.
    pub fn asset(&mut self, name: &str, end: &str, kind: &[u8]) -> Result<(Vec<u8>, u32), String> {
        let (b, flags) = self.found(name, end, kind)?; self.cost(OPENING + b.len() as u64 * 60); Ok((b, flags))
    }
    fn found(&mut self, name: &str, end: &str, kind: &[u8]) -> Result<(Vec<u8>, u32), String> {
        let name = name.trim_start_matches('/'); let bare = match name.rfind('.') { Some(i) if !name[i..].contains('/') => &name[..i], _ => name };
        let find = |all: &std::collections::BTreeMap<String, Vec<u8>>| [format!("{name}{end}"), format!("{bare}{end}")].iter().find_map(|n| all.get(n).or_else(|| all.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, d)| d)).cloned());
        let Some(b) = find(&self.kept).or_else(|| find(&self.given)) else { return Err(format!("file {bare} not found: No such file")) };
        let (b, flags) = unpack(&b, kind).ok_or(format!("file {bare} is damaged"))?; Ok((b, flags))
    }
    /// A sound, and what kind it is. It is read `whole`, or bit by bit while it plays.
    pub fn sound_asset(&mut self, name: u32, whole: bool) -> Option<(Vec<u8>, u32)> { let n = text(name); if n.ends_with(".wav") { return None } let q = self.found(&n, ".pda", b"Playdate AUD").ok()?; self.cost(OPENING + if whole { q.0.len() as u64 * 60 } else { 0 }); Some(q) }
    pub fn load_bitmap(&mut self, name: &str) -> Result<u32, String> {
        let (b, _) = self.asset(name, ".pdi", b"Playdate IMG")?; let c = cell(&b).ok_or(format!("file {name} is damaged"))?;
        let p = self.bitmap(c.w, c.h, (c.w as u32 + 7) / 8, c.masked()); if let Some(q) = Bits::of(p) { c.write(q); Ok(p) } else { Err("out of memory".into()) }
    }
    /// One that stands in memory as it does in a file.
    pub fn cell_bitmap(&mut self, at: u32) -> u32 { let v = |i: u32| peek(at + 2 * i) & 0xffff; let Some(c) = cell(bytes(at, 16 + 2 * v(1) * v(2))) else { return 0 }; let p = self.bitmap(c.w, c.h, (c.w as u32 + 7) / 8, true); if let Some(q) = Bits::of(p) { c.write(q) } p }
    /// The bitmap keeps its place and its size.
    pub fn load_into(&mut self, name: &str, p: u32) -> Result<(), String> {
        let Some(b) = Bits::of(p) else { return Ok(()) }; let q = self.load_bitmap(name)?; let from = Bits::of(q).unwrap();
        if (from.w, from.h) == (b.w, b.h) {
            if from.mask != 0 { let m = self.get_mask(q); self.set_mask(p, m); self.free_bitmap(m) } else if b.mask != 0 { bytes(b.mask, b.size()).fill(255) }
            for y in 0..b.h { copy(from.data + y as u32 * from.row, b.data + y as u32 * b.row, from.row.min(b.row)) }
        }
        self.free_bitmap(q); Ok(())
    }
    /// A table: what it is, how many bitmaps, how many beside each other, and where they are.
    fn cells(&mut self, n: u32, w: i32, h: i32, mask: bool) -> u32 {
        let row = (w as u32 + 7) / 8; let size = row * h as u32 * (1 + mask as u32); let p = self.take(n * (HEAD + size)); if p == 0 { return 0 } bytes(p, n * (HEAD + size)).fill(0);
        for i in 0..n { let d = p + n * HEAD + i * size; Bits { w, h, row, data: d, mask: if mask { d + size / 2 } else { 0 } }.put(p + i * HEAD) } p
    }
    pub fn new_table(&mut self, n: u32, w: i32, h: i32) -> u32 {
        if n == 0 || n > 0xffff || w <= 0 || h <= 0 || w > 0x4000 || h > 0x4000 { return 0 } let c = self.cells(n, w, h, true); let p = self.take(HEAD); if c == 0 || p == 0 { self.blocks.remove(&c); self.blocks.remove(&p); return 0 }
        for (i, v) in [TABLE, n, n, c].into_iter().enumerate() { poke(p + 4 * i as u32, v) } p
    }
    pub fn table_of(&self, p: u32) -> Option<(u32, u32, u32)> { if p == 0 || p & 3 != 0 || p >= HEAP_END || peek(p) != TABLE { return None } Some((peek(p + 4), peek(p + 8), peek(p + 12))) }
    pub fn free_table(&mut self, p: u32) { if let Some((n, _, c)) = self.table_of(p) { for i in 0..n { let own = peek(c + i * HEAD + 24); self.blocks.remove(&own); } poke(p, 0); self.blocks.remove(&c); self.blocks.remove(&p); } }
    pub fn load_table(&mut self, name: &str, into: u32) -> Result<u32, String> {
        let (b, _) = self.asset(name, ".pdt", b"Playdate IMT")?; let bad = || format!("file {name} is damaged"); let half = |i: usize| b.get(i..i + 2).map(|v| u16::from_le_bytes([v[0], v[1]]) as u32);
        let n = half(0).ok_or_else(bad)?; let wide = half(2).ok_or_else(bad)?; let base = 4 + 4 * n as usize; let end = |i: u32| if i == 0 { Some(0) } else { b.get(4 * i as usize..4 * i as usize + 4).map(|v| u32::from_le_bytes(v.try_into().unwrap()) as usize) };
        let all = (0..n).map(|i| cell(b.get(base + end(i)?..)?)).collect::<Option<Vec<_>>>().ok_or_else(bad)?; let first = all.first().ok_or_else(bad)?; let (w, h) = (first.w, first.h); if w <= 0 || h <= 0 || all.iter().any(|c| (c.w, c.h) != (w, h)) { return Err(bad()) }
        let c = self.cells(n, w, h, all.iter().any(|c| c.masked())); let p = if into != 0 { into } else { self.take(HEAD) }; if c == 0 || p == 0 { return Err("out of memory".into()) }
        for (i, a) in all.iter().enumerate() { a.write(Bits::of(c + i as u32 * HEAD).unwrap()) }
        if into != 0 { let (n, _, old) = self.table_of(into).ok_or("this is no table")?; for i in 0..n { let own = peek(old + i * HEAD + 24); self.blocks.remove(&own); } self.blocks.remove(&old); }
        for (i, v) in [TABLE, n, wide, c].into_iter().enumerate() { poke(p + 4 * i as u32, v) } Ok(p)
    }

    // ---- Drawing
    pub fn draw_bitmap(&mut self, b: Bits, x: i32, y: i32, area: Option<Box4>, flip: u32) {
        let s = *self.set(); let tiled = area.is_some(); let (x, y) = (x + s.off.0, y + s.off.1); let area = area.map_or(boxed(x, y, b.w, b.h), |a| (a.0 + s.off.0, a.1 + s.off.1, a.2 + s.off.0, a.3 + s.off.1));
        let pen = self.pen(); pen.bitmap(b, x, y, area, flip, s.mode); let a = meet(area, pen.clip); let hard = pen.stencil.is_some();
        // Tiles are drawn one by one.
        let n = if !tiled || b.w <= 0 || b.h <= 0 || a.0 >= a.2 || a.1 >= a.3 { self.copied(b, a, x, flip, s.mode, hard) } else {
            let row = |l: i32, r: i32, x: i32, w: i32| { let k = (l - x).div_euclid(w); (k, (r - x + w - 1).div_euclid(w)) }; let ((p0, p1), (q0, q1)) = (row(a.0, a.2, x, b.w), row(a.1, a.3, y, b.h));
            (p0..p1).map(|p| self.copied(b, (a.0.max(x + p * b.w), 0, a.2.min(x + (p + 1) * b.w), b.h), x + p * b.w, flip, s.mode, hard)).sum::<u64>() * (q1 - q0) as u64 * if b.mask != 0 { 4 } else { 5 } / 5
        }; self.noted(); self.cost(n)
    }
    pub fn draw_scaled(&mut self, b: Bits, x: i32, y: i32, sx: f32, sy: f32) {
        if !(sx != 0. && sy != 0.) { return } let s = *self.set(); let (w, h) = ((b.w as f32 * sx.abs()) as i32, (b.h as f32 * sy.abs()) as i32); let area = boxed(x + s.off.0, y + s.off.1, w, h);
        let one = |p: f32, s: f32, n: i32| { let u = (p / s.abs()).floor(); if s > 0. { u } else { (n - 1) as f32 - u } }; let pen = self.pen(); let mid = if sx.abs() < 1. { 0.5 } else { 0. }; pen.moved(b, area, s.mode, |p, q| (one(p + mid, sx, b.w), one(q, sy, b.h))); let seen = meet(area, pen.clip); let (w, rows) = ((seen.2 - seen.0).max(0) as u64, (seen.3 - seen.1).max(0) as u64); let own = rows.min(b.h as u64); /* a row that comes twice is only copied */ self.noted(); self.cost(330 + own * (273 + 39 * w))
    }
    pub fn draw_rotated(&mut self, b: Bits, x: i32, y: i32, turn: f32, cx: f32, cy: f32, sx: f32, sy: f32) {
        let Some(t) = Turn::new(b, turn, sx, sy) else { return }; let s = *self.set(); let (u, v) = ((0.5 - cx) * b.w as f32 * sx, (0.5 - cy) * b.h as f32 * sy);
        // The Simulator draws it one dot further up and left than the middle would say.
        let (l, m) = (u * t.cos - v * t.sin - 1., u * t.sin + v * t.cos - 1.); let corner = |d: f32, n: i32| d.floor() as i32 - n / 2 - 1; let (p0, q0) = (corner(l, t.w), corner(m, t.h));
        let area = boxed(x + s.off.0 + p0, y + s.off.1 + q0, t.w + 3, t.h + 3); let pen = self.pen(); pen.moved(b, area, s.mode, |p, q| t.around(p + p0 as f32 - l, q + q0 as f32 - m)); self.noted(); self.turned(b, &t)
    }
    pub fn rotated(&mut self, b: Bits, turn: f32, sx: f32, sy: f32) -> u32 {
        let Some(t) = Turn::new(b, turn, sx, sy) else { return 0 }; let straight = t.sin.abs() < 1e-4 || t.cos.abs() < 1e-4; let p = self.bitmap(t.w, t.h, (t.w as u32 + 7) / 8, b.mask != 0 || !straight); let Some(to) = Bits::of(p) else { return 0 };
        let all = (0, 0, t.w, t.h); Pen { to, clip: all, stencil: None }.moved(b, all, 0, |p, q| t.back(p, q)); self.turned(b, &t); p
    }
    pub fn hits(&mut self, a: Bits, p: (i32, i32), fa: u32, b: Bits, q: (i32, i32), fb: u32, area: Box4) -> bool {
        let c = meet(meet(boxed(p.0, p.1, a.w, a.h), boxed(q.0, q.1, b.w, b.h)), area); self.cost(if c.0 >= c.2 { 150 } else { 0 } + (c.3 - c.1).max(0) as u64 * (if c.0 >= c.2 { 0 } else { 100 } + 10 * (c.2 - c.0).max(0) as u64));
        let on = |s: Bits, x: i32, y: i32, f: u32| s.there(if f & 1 != 0 { s.w - 1 - x } else { x }, if f & 2 != 0 { s.h - 1 - y } else { y });
        (c.1..c.3).any(|y| (c.0..c.2).any(|x| on(a, x - p.0, y - p.1, fa) && on(b, x - q.0, y - q.1, fb)))
    }
    /// 8 by 8 dots of a bitmap as a pattern. The program frees nothing, so the same one is found again.
    pub fn pattern(&mut self, b: Bits, x: i32, y: i32) -> u32 {
        let mut k = [0u8; 16]; for j in 0..8 { for i in 0..8 { match b.color(x + i, y + j) { 2 => {} c => { k[j as usize + 8] |= 0x80 >> i; if c == 1 { k[j as usize] |= 0x80 >> i } } } } }
        if let Some(p) = self.patterns.get(&k) { return *p } let p = self.take(16); if p != 0 { bytes(p, 16).copy_from_slice(&k); self.patterns.insert(k, p); } p
    }
}
/// Takes the head off a file and unpacks the rest.
pub fn unpack(b: &[u8], kind: &[u8]) -> Option<(Vec<u8>, u32)> {
    if b.get(..12)? != kind { return None } let flags = u32::from_le_bytes(b.get(12..16)?.try_into().unwrap());
    if flags >> 31 == 1 { Some((crate::inflate::zlib(b.get(32..)?, 1 << 24)?, flags)) } else { Some((b[16..].to_vec(), flags)) }
}
/// A bitmap that is stretched and then turned around its middle, and how much room it needs then.
struct Turn { sin: f32, cos: f32, w: i32, h: i32, sx: f32, sy: f32, half: (f32, f32), mid: (f32, f32) }
impl Turn {
    fn new(b: Bits, turn: f32, sx: f32, sy: f32) -> Option<Turn> {
        if !(sx != 0. && sy != 0. && turn.is_finite()) { return None } let (sin, cos) = turn.to_radians().sin_cos(); let (w, h) = (b.w as f32 * sx.abs(), b.h as f32 * sy.abs());
        let (w, h) = ((w * cos).abs() + (h * sin).abs(), (w * sin).abs() + (h * cos).abs()); let size = |a: f32| (a - 1e-3).ceil().clamp(0., 16384.) as i32;
        Some(Turn { sin, cos, w: size(w), h: size(h), sx, sy, mid: ((w + 1e-3).floor() / 2., (h + 1e-3).floor() / 2.), half: (b.w as f32 / 2., b.h as f32 / 2.) })
    }
    /// From a dot of the new bitmap, or from one counted from the middle, back to the old bitmap.
    fn back(&self, p: f32, q: f32) -> (f32, f32) { self.around(p + 0.5 - self.mid.0, q + 0.5 - self.mid.1) }
    fn around(&self, a: f32, c: f32) -> (f32, f32) { const NEAR: f32 = 1e-4; (self.half.0 + (self.cos * a + self.sin * c) / self.sx + NEAR, self.half.1 + (self.cos * c - self.sin * a) / self.sy + NEAR) }
}
