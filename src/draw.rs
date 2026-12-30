//! Drawing in black and white: rectangles, lines, triangles and bitmaps, onto the screen or into a bitmap.
use crate::run::{peek, poke};
fn at(p: u32) -> *mut u8 { p as *mut u8 }
/// Rows of dots in the program's memory, eight to a byte, white is 1. `mask`: which of them are there, 0 if all are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bits { pub w: i32, pub h: i32, pub row: u32, pub mask: u32, pub data: u32 }
/// How a bitmap begins in memory. Programs only pass the address around; what is behind it is ours to choose.
pub const HEAD: u32 = 32; const BITMAP: u32 = 0x7069_6d62;
impl Bits {
    pub const NONE: Bits = Bits { w: 0, h: 0, row: 0, mask: 0, data: 0 };
    pub fn of(p: u32) -> Option<Bits> { if p == 0 || p & 3 != 0 || p >= crate::layout::HEAP_END || peek(p + 20) != BITMAP { return None } Some(Bits { w: peek(p) as i32, h: peek(p + 4) as i32, row: peek(p + 8), mask: peek(p + 12), data: peek(p + 16) }) }
    pub fn put(&self, p: u32) { for (i, v) in [self.w as u32, self.h as u32, self.row, self.mask, self.data, BITMAP].into_iter().enumerate() { poke(p + 4 * i as u32, v) } }
    pub fn size(&self) -> u32 { self.row * self.h as u32 }
    pub fn inside(&self, x: i32, y: i32) -> bool { x >= 0 && y >= 0 && x < self.w && y < self.h }
    fn bit(&self, base: u32, x: i32, y: i32) -> bool { unsafe { *at(base + y as u32 * self.row + x as u32 / 8) & 0x80 >> (x & 7) != 0 } }
    pub fn white(&self, x: i32, y: i32) -> bool { self.bit(self.data, x, y) }
    pub fn there(&self, x: i32, y: i32) -> bool { self.mask == 0 || self.bit(self.mask, x, y) }
    /// 0 black, 1 white, 2 nothing.
    pub fn color(&self, x: i32, y: i32) -> u32 { if !self.inside(x, y) || !self.there(x, y) { 2 } else { self.white(x, y) as u32 } }
}
/// Left, top, right, bottom; the last two are outside.
pub type Box4 = (i32, i32, i32, i32);
pub fn meet(a: Box4, b: Box4) -> Box4 { (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3)) }
pub fn boxed(x: i32, y: i32, w: i32, h: i32) -> Box4 { (x, y, x.saturating_add(w.max(0)), y.saturating_add(h.max(0))) }
/// Where to draw, and what is left alone there. `clip` never reaches out of `to`.
#[derive(Clone, Copy)]
pub struct Pen { pub to: Bits, pub clip: Box4, pub stencil: Option<(Bits, bool)> }
/// What was drawn on the screen since somebody last looked. Sprites need to know.
static mut TOUCHED: Box4 = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
pub fn touched() -> Option<Box4> { unsafe { let t = TOUCHED; if t.0 >= t.2 { return None } TOUCHED = (i32::MAX, i32::MAX, i32::MIN, i32::MIN); Some(t) } }
impl Pen {
    pub fn touch(&self, b: Box4) { if self.to.data == crate::layout::FRAME && b.0 < b.2 && b.1 < b.3 { unsafe { let t = TOUCHED; TOUCHED = (t.0.min(b.0), t.1.min(b.1), t.2.max(b.2), t.3.max(b.3)) } } }
    /// Eight dots at once: those in `m` become as in `v`, or are turned around, which leaves empty ones empty.
    fn byte(&self, x: i32, y: i32, mut m: u8, v: u8, turn: bool, gone: bool) {
        if let Some((s, tile)) = self.stencil {
            let (mut a, mut b) = (x, y); if tile { a %= s.w; b %= s.h } if b >= s.h || a >= s.w { return } if s.w - a < 8 { m &= !(0xff >> (s.w - a)) }
            unsafe { m &= *at(s.data + b as u32 * s.row + a as u32 / 8); if s.mask != 0 { m &= *at(s.mask + b as u32 * s.row + a as u32 / 8) } }
        }
        let k = y as u32 * self.to.row + x as u32 / 8;
        unsafe { let p = at(self.to.data + k); if gone { if self.to.mask != 0 { *at(self.to.mask + k) &= !m } return } *p = if turn { *p ^ (v & m) } else { *p & !m | v & m }; if self.to.mask != 0 && !turn { *at(self.to.mask + k) |= m } }
    }
    /// Some dots in a row. `k`: black, white, clear, turned around, or the address of a pattern of 8 by 8 dots.
    fn span(&self, x: i32, end: i32, y: i32, k: u32) {
        let (l, t, r, b) = self.clip; let (x, end) = (x.max(l), end.min(r)); if y < t || y >= b || x >= end { return } self.touch((x, y, end, y + 1));
        let (v, there) = match k { 0 | 2 => (0, 0xff), 1 | 3 => (0xff, 0xff), _ => unsafe { let q = at(k + (y as u32 & 7)); (*q, *q.add(8)) } };
        for a in x >> 3..=(end - 1) >> 3 { let mut m = there; if a == x >> 3 { m &= 0xff >> (x & 7) } if a == (end - 1) >> 3 { m &= 0xffu8 << (7 - (end - 1 & 7)) } self.byte(a * 8, y, m, v, k == 3, k == 2) }
    }
    pub fn rect(&self, x: i32, y: i32, w: i32, h: i32, k: u32) { let (l, t, r, b) = boxed(x, y, w, h); for q in t.max(self.clip.1)..b.min(self.clip.3) { self.span(l, r, q, k) } }
    pub fn line(&self, x: i32, y: i32, x2: i32, y2: i32, wide: i32, k: u32) {
        let n = (x2 - x).abs().max((y2 - y).abs()).clamp(1, 4000); let w = wide.max(1);
        for i in 0..=n { let (a, b) = (x + (x2 - x) * i / n - w / 2, y + (y2 - y) * i / n - w / 2); self.rect(a, b, w, w, k) }
    }
    pub fn triangle(&self, q: [(i32, i32); 3], k: u32) {
        let (top, end) = (q.iter().map(|q| q.1).min().unwrap(), q.iter().map(|q| q.1).max().unwrap());
        for y in top.max(self.clip.1)..=end.min(self.clip.3 - 1) {
            let (mut l, mut r) = (i32::MAX, i32::MIN);
            for i in 0..3 { let ((a, b), (c, d)) = (q[i], q[(i + 1) % 3]); if y < b.min(d) || y > b.max(d) { continue } for x in if b == d { [a, c] } else { [a + ((c - a) as i64 * (y - b) as i64 / (d - b) as i64) as i32; 2] } { l = l.min(x); r = r.max(x) } }
            self.rect(l, y, r - l + 1, 1, k)
        }
    }
    /// An ellipse, or a ring of it that is `wide`, or only the part between two angles: from the top, with the clock, measured as if it were a circle.
    pub fn ellipse(&self, x: i32, y: i32, w: i32, h: i32, wide: i32, from: f32, to: f32, k: u32) {
        if w <= 0 || h <= 0 || w > 0x4000 || h > 0x4000 { return } let all = from == to || (to - from).abs() == 360.; let (from, to) = (from.rem_euclid(360.), to.rem_euclid(360.));
        let inside = |i: i32, j: i32, w: i32, h: i32| { if w <= 0 || h <= 0 { return false } let (a, b, w, h) = ((2 * i + 1 - w) as f64, (2 * j + 1 - h) as f64, w as f64, h as f64); a * a * h * h + b * b * w * w < w * w * h * h };
        let on = |i: i32, j: i32| inside(i, j, w, h) && !(wide > 0 && inside(i - wide, j - wide, w - 2 * wide, h - 2 * wide)) && (all || { let a = ((2 * i + 1 - w) as f32 / w as f32).atan2((h - 2 * j - 1) as f32 / h as f32).to_degrees().rem_euclid(360.); if from < to { from <= a && a < to } else { a >= from || a < to } });
        let (l, t, r, b) = meet(boxed(x, y, w, h), self.clip);
        for q in t..b { let mut p = l; while p < r { if !on(p - x, q - y) { p += 1; continue } let a = p; while p < r && on(p - x, q - y) { p += 1 } self.span(a, p, q, k) } }
    }
    /// One dot of a bitmap, drawn as `mode` says: as it is, white or black left out, all white, all black, turning what is there where white or black, the other way around.
    fn dot(&self, x: i32, y: i32, white: bool, mode: u32) {
        let (v, turn) = match (mode, white) { (0, w) => (w, false), (1, true) | (2, false) | (5, false) | (6, true) => return, (1, _) | (4, _) => (false, false), (2, _) | (3, _) => (true, false), (5 | 6, _) => (true, true), (_, w) => (!w, false) };
        self.byte(x & !7, y, 0x80 >> (x & 7), if v { 0xff } else { 0 }, turn, false)
    }
    /// A bitmap, again and again within `area`. Bit 0 of `flip` mirrors left and right, bit 1 top and bottom.
    pub fn bitmap(&self, s: Bits, x: i32, y: i32, area: Box4, flip: u32, mode: u32) {
        if s.w <= 0 || s.h <= 0 { return } let (l, t, r, b) = meet(area, self.clip); self.touch((l, t, r, b));
        for q in t..b { let mut v = (q - y).rem_euclid(s.h); if flip & 2 != 0 { v = s.h - 1 - v } for p in l..r { let mut u = (p - x).rem_euclid(s.w); if flip & 1 != 0 { u = s.w - 1 - u } if s.there(u, v) { self.dot(p, q, s.white(u, v), mode) } } }
    }
    /// A bitmap stretched or turned: `from` leads from a dot of `area`, counted from its corner, back to one of the bitmap.
    pub fn moved(&self, s: Bits, area: Box4, mode: u32, from: impl Fn(f32, f32) -> (f32, f32)) {
        let (l, t, r, b) = meet(area, self.clip); self.touch((l, t, r, b));
        for q in t..b { for p in l..r { let (u, v) = from((p - area.0) as f32, (q - area.1) as f32); let (u, v) = (u.floor() as i32, v.floor() as i32); if s.inside(u, v) && s.there(u, v) { self.dot(p, q, s.white(u, v), mode) } } }
    }
}
