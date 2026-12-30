//! The system's fonts: reading them, how wide text is, and drawing it.
use crate::{draw::*, layout::*, picture::*, run::*};
const FONT: u32 = 0x746e_6f66;
/// What the Playdate uses if a program names no font: Asheville Sans 14 Light by Panic, CC BY 4.0.
static USUAL: &[u8] = include_bytes!("Asheville-Sans-14-Light.pft");
fn half(p: u32) -> u32 { peek(p) & 0xffff }
fn byte(p: u32) -> u32 { bytes(p, 1)[0] as u32 }
/// A letter: how far to the next one, where its kerning and where its dots are.
#[derive(Clone, Copy)]
struct Glyph { at: u32, advance: i32, near: u32, far: u32 }
impl Glyph {
    fn of(at: u32) -> Glyph { Glyph { at, advance: byte(at) as i32, near: byte(at + 1), far: half(at + 2) } }
    fn cell(&self) -> u32 { self.at + 4 + (self.near * 2 + 3 & !3) + self.far * 4 }
    fn kerning(&self, c: u32, next: u32) -> i32 {
        if c >> 8 == next >> 8 { for i in 0..self.near { let p = self.at + 4 + 2 * i; if byte(p) == next & 255 { return byte(p + 1) as i8 as i32 } } }
        let p = self.at + 4 + (self.near * 2 + 3 & !3); (0..self.far).map(|i| peek(p + 4 * i)).find(|v| v & 0xff_ffff == next).map_or(0, |v| (v >> 24) as u8 as i8 as i32)
    }
}
/// The part of a font for 256 letters: which there are, and where each one ends.
pub fn glyph_at(page: u32, c: u32) -> u32 {
    let k = c & 255; if page == 0 || byte(page + 4 + k / 8) >> (k & 7) & 1 == 0 { return 0 } let n = byte(page + 3); let n = if n == 0 { 256 } else { n };
    let i: u32 = (0..k).map(|k| byte(page + 4 + k / 8) >> (k & 7) & 1).sum(); page + 36 + (n * 2 + 3 & !3) + if i == 0 { 0 } else { half(page + 36 + 2 * (i - 1)) }
}
pub fn page(font: u32, c: u32) -> u32 {
    let (d, k, n) = (peek(font + 4), c >> 8, if peek(font + 8) != 0 { 0x1100 } else { 512 }); if k >= n || byte(d + 4 + k / 8) >> (k & 7) & 1 == 0 { return 0 }
    let count = |to: u32| (0..to).map(|k| byte(d + 4 + k / 8) >> (k & 7) & 1).sum::<u32>(); let i = count(k); d + 4 + n / 8 + 4 * count(n) + if i == 0 { 0 } else { peek(d + 4 + n / 8 + 4 * (i - 1)) }
}
fn glyph(font: u32, c: u32) -> Option<Glyph> { let g = glyph_at(page(font, c), c); if g != 0 { Some(Glyph::of(g)) } else { None } }
/// The letter, or the sign for a missing one, if the font has that.
fn letter(font: u32, c: u32) -> Option<Glyph> { glyph(font, c).or_else(|| glyph(font, 0xfffd)) }
fn is_font(p: u32) -> bool { p != 0 && p & 3 == 0 && p < HEAP_END && peek(p) == FONT }
pub fn height(font: u32) -> i32 { byte(peek(font + 4) + 1) as i32 }
/// At most `len` letters, up to a zero. `kind`: single bytes, UTF-8, or 16 bits each.
pub fn letters(mut p: u32, len: u32, kind: u32) -> Vec<u32> {
    let mut o = vec![]; if p == 0 { return o }
    while (o.len() as u32) < len {
        let c = if kind == 2 { p += 2; half(p - 2) } else {
            let a = byte(p); p += 1; let more = if kind != 1 { 0 } else { match a { 0xc0..=0xdf => 1, 0xe0..=0xef => 2, 0xf0..=0xf7 => 3, _ => 0 } }; let mut c = if more == 0 { a } else { a & 0x3f >> more };
            for _ in 0..more { let b = byte(p); if b & 0xc0 != 0x80 { c = 0xfffd; break } c = c << 6 | b & 0x3f; p += 1 } c };
        if c == 0 { break } o.push(c)
    }
    o
}
/// The room before a letter: none at the start, nor behind one that the font does not have.
fn between(last: Option<(Glyph, u32)>, c: u32, gap: i32) -> i32 { last.map_or(0, |(g, was)| gap + g.kerning(was, c)) }
/// How wide one line is.
fn width(font: u32, t: &[u32], tracking: i32) -> i32 {
    let gap = tracking + half(peek(font + 4) + 2) as i32; let mut w = 0; let mut last = None;
    for &c in t { let g = letter(font, c); if let Some(g) = &g { w += g.advance + between(last, c, gap) } last = g.map(|g| (g, c)) } w
}
/// Cuts text into lines no wider than `most`. `how`: only where the text says so, anywhere, or between words.
fn lines(font: u32, t: &[u32], most: i32, how: u32, tracking: i32) -> Vec<Vec<u32>> {
    let mut o = vec![];
    for l in t.split(|c| *c == 10) {
        let mut l = l; if how == 0 { o.push(l.to_vec()); continue }
        loop {
            let mut n = l.len(); while n > 1 && width(font, &l[..n], tracking) > most { n -= 1 } if n == l.len() { o.push(l.to_vec()); break }
            let mut next = n + (l[n] == 32) as usize; if how == 2 { if let Some(k) = (1..=n).rev().find(|k| l[*k] == 32) { n = k; next = k + 1 } } o.push(l[..n].to_vec()); l = &l[next..];
        }
    }
    o
}
impl Run {
    fn font_from(&mut self, b: &[u8], flags: u32) -> u32 { let p = self.take(HEAD + b.len() as u32 + 4); if p != 0 { bytes(p + HEAD, b.len() as u32).copy_from_slice(b); self.wrap_font(p, p + HEAD, flags & 1) } p }
    fn wrap_font(&mut self, p: u32, data: u32, wide: u32) { for (i, v) in [FONT, data, wide].into_iter().enumerate() { poke(p + 4 * i as u32, v) } }
    /// A font from data that the program keeps itself.
    pub fn make_font(&mut self, data: u32, wide: u32) -> u32 { let p = self.take(HEAD); if p != 0 { self.wrap_font(p, data, wide) } p }
    pub fn load_font(&mut self, name: &str) -> Result<u32, String> {
        match self.asset(name, ".pft", b"Playdate FNT") {
            Ok((b, flags)) => { if b.len() < 68 { return Err(format!("file {name} is damaged")) } let p = self.font_from(&b, flags); if p == 0 { Err("out of memory".into()) } else { Ok(p) } }
            // The system's own fonts are not here; one that looks alike has to do.
            Err(_) if name.starts_with("/System/Fonts/") => { let (b, flags) = unpack(USUAL, b"Playdate FNT").unwrap(); Ok(self.font_from(&b, flags)) }
            Err(e) => Err(e),
        }
    }
    /// The font asked for, or the usual one.
    pub fn font(&mut self, p: u32) -> u32 { if is_font(p) { return p } if self.usual == 0 { let (b, flags) = unpack(USUAL, b"Playdate FNT").unwrap(); self.usual = self.font_from(&b, flags) } self.usual }
    /// A letter as a bitmap of its own, made when somebody first asks.
    pub fn glyph_bitmap(&mut self, g: u32) -> u32 { if let Some(p) = self.glyphs.get(&g) { return *p } let c = Glyph::of(g).cell(); let p = self.cell_bitmap(c); self.glyphs.insert(g, p); p }
    /// When a font goes, so do the bitmaps of its letters.
    pub fn forget_glyphs(&mut self, from: u32, n: u32) { let old: Vec<_> = self.glyphs.range(from..from + n).map(|(k, v)| (*k, *v)).collect(); for (k, v) in old { self.glyphs.remove(&k); self.blocks.remove(&v); } }
    fn line_of(&mut self, font: u32, t: &[u32], x: i32, y: i32, clip: Option<Box4>) -> i32 {
        let s = *self.set(); let mut pen = self.pen(); if let Some(c) = clip { pen.clip = meet(pen.clip, (c.0 + s.off.0, c.1 + s.off.1, c.2 + s.off.0, c.3 + s.off.1)) } let gap = s.tracking + half(peek(font + 4) + 2) as i32; let mut at = x + s.off.0; let y = y + s.off.1; let mut last = None; let seen = y < pen.clip.3 && y + height(font) > pen.clip.1; self.cost(if seen { 3500 } else { 350 });
        for &c in t {
            let Some(g) = letter(font, c) else { last = None; continue }; at += between(last, c, gap); last = Some((g, c)); let v = |i: u32| half(g.cell() + 2 * i); let (w, h, row) = (v(0) as i32, v(1) as i32, v(2)); let data = g.cell() + 16; let b = Bits { w, h, row, data, mask: if v(7) & 3 != 0 { data + row * h as u32 } else { 0 } };
            let (p, q) = (at + v(3) as i32, y + v(5) as i32); pen.bitmap(b, p, q, boxed(p, q, w, h), 0, s.mode); if seen { self.cost(1100 + h as u64 * (80 + 124 * ((p + w + 31 >> 5) - (p >> 5)) as u64)) } at += g.advance;
        }
        width(font, t, s.tracking)
    }
    pub fn draw_text(&mut self, t: &[u32], x: i32, y: i32) -> i32 { let s = *self.set(); let font = self.font(s.font); let mut wide = 0; for (i, l) in t.split(|c| *c == 10).enumerate() { wide = wide.max(self.line_of(font, l, x, y + i as i32 * (height(font) + s.leading), None)) } wide }
    pub fn draw_text_in(&mut self, t: &[u32], r: [i32; 4], how: u32, align: u32) {
        let s = *self.set(); let font = self.font(s.font); let [x, y, w, h] = r;
        for (i, l) in lines(font, t, w, how, s.tracking).iter().enumerate() { let q = y + i as i32 * (height(font) + s.leading); if q >= y + h { break } let room = w - width(font, l, s.tracking); self.line_of(font, l, x + match align { 1 => room / 2, 2 => room, _ => 0 }, q, Some(boxed(x, y, w, h))); }
    }
    pub fn text_width(&mut self, font: u32, t: &[u32], tracking: i32) -> i32 { self.cost(700 + t.len() as u64 * 720); let f = self.font(font); t.split(|c| *c == 10).map(|l| width(f, l, tracking)).max().unwrap_or(0) }
    pub fn text_height(&mut self, font: u32, t: &[u32], most: i32, how: u32, tracking: i32, leading: i32) -> i32 { self.cost(4500 + t.len() as u64 * 750); let f = self.font(font); let n = lines(f, t, most, how, tracking).len() as i32; n * height(f) + (n - 1) * leading }
}
pub fn kerning(g: u32, c: u32, next: u32) -> i32 { if g == 0 { 0 } else { Glyph::of(g).kerning(c, next) } }
pub fn advance(g: u32) -> i32 { Glyph::of(g).advance }
