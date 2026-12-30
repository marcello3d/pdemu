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
    /// A line has its middle on its ends. `ends`: cut off there, or longer by half its width, or round.
    pub fn line(&self, x: i32, y: i32, x2: i32, y2: i32, wide: i32, ends: u32, k: u32) {
        if wide <= 1 { let n = (x2 - x).abs().max((y2 - y).abs()).clamp(1, 4000); for i in 0..=n { let (a, b) = (x + (x2 - x) * i / n, y + (y2 - y) * i / n); self.rect(a, b, 1, 1, k) } return }
        let (dx, dy) = ((x2 - x) as f32, (y2 - y) as f32); let far = dx.hypot(dy); let half = wide as f32 / 2.; let (u, v) = if far == 0. { (0., 0.) } else { (dx / far * half, dy / far * half) }; let long = if ends == 1 { 1. } else { 0. };
        if far > 0. {
            // An odd width has its middle in the middle of a dot, but only across the line. Where dots at the edge count was fitted to the Simulator.
            let (a, b) = if wide & 1 == 0 { (0., 0.) } else if dy.abs() >= dx.abs() { (0.5, 0.) } else { (0., 0.5) }; let p = |x: i32, y: i32, s: f32, t: f32| (x as f32 + a + s * u * long - t * v, y as f32 + b + s * v * long + t * u);
            let q = [p(x, y, -1., -1.), p(x2, y2, 1., -1.), p(x2, y2, 1., 1.), p(x, y, -1., 1.)]; let (top, end) = q.iter().fold((f32::MAX, f32::MIN), |m, q| (m.0.min(q.1), m.1.max(q.1)));
            for y in (top.floor() as i32 - 1).max(self.clip.1)..(end.ceil() as i32 + 1).min(self.clip.3) {
                let s = y as f32 + 0.49; let (mut l, mut r) = (f32::MAX, f32::MIN); for i in 0..4 { let ((a, b), (c, d)) = (q[i], q[(i + 1) % 4]); if b <= s && s < d || d <= s && s < b { let x = a + (c - a) * (s - b) / (d - b); l = l.min(x); r = r.max(x) } } if l < r { self.span((l - 0.75).ceil() as i32, (r - 0.75).ceil() as i32, y, k) }
            }
        }
        if ends == 2 { for (a, b) in [(x, y), (x2, y2)] { self.ellipse(a - wide / 2, b - wide / 2, wide, wide, 0, 0., 0., k); if far == 0. { break } } }
    }
    pub fn triangle(&self, q: [(i32, i32); 3], k: u32) { self.polygon(&q, false, k); }
    /// Everything within these corners; `odd`: not what is within twice. Returns how many rows and dots that were.
    /// Edges are followed as when drawing lines dot by dot: this gives the same dots as the Simulator.
    pub fn polygon(&self, q: &[(i32, i32)], odd: bool, k: u32) -> (u64, u64) {
        let edge = |(x0, y0): (i64, i64), (x1, y1): (i64, i64), y: i64| { let (dx, dy, t) = (x1 - x0, y1 - y0, y - y0); if dx.abs() < dy { if dx >= 0 { x0 + (2 * dx * t + dy).div_euclid(2 * dy) } else { x0 - (-2 * dx * t + dy).div_euclid(2 * dy) } } else if dx > 0 { x0 + (dx * (2 * t + 1)).div_euclid(2 * dy) + 1 } else { x0 - (-dx * (2 * t + 1)).div_euclid(2 * dy) - 1 } };
        let q: Vec<_> = q.iter().map(|p| (p.0 as i64, p.1 as i64)).collect(); let (Some(top), Some(end)) = (q.iter().map(|q| q.1).min(), q.iter().map(|q| q.1).max()) else { return (0, 0) }; let (mut rows, mut dots) = (0, 0); let mut c: Vec<(i64, i32)> = vec![];
        for y in top.max(self.clip.1 as i64)..end.min(self.clip.3 as i64) {
            c.clear(); for i in 0..q.len() { let (a, b) = (q[i], q[(i + 1) % q.len()]); if a.1 <= y && y < b.1 { c.push((edge(a, b, y), 1)) } else if b.1 <= y && y < a.1 { c.push((edge(b, a, y), -1)) } }
            c.sort(); let mut n = 0; rows += 1; for i in 0..c.len().saturating_sub(1) { n += if odd { 1 } else { c[i].1 }; if (if odd { n & 1 } else { n }) != 0 { let (a, b) = (c[i].0.max(0) as i32, c[i + 1].0.min(0x4000) as i32); if b > a { dots += (b - a) as u64; self.span(a, b, y as i32, k) } } }
        }
        (rows, dots)
    }
    /// A rectangle with round corners, or a frame of it. The line lies in the middle of the frame.
    pub fn rounded(&self, x: i32, y: i32, w: i32, h: i32, round: i32, wide: i32, k: u32) {
        if w <= 0 || h <= 0 { return } let half = wide / 2;
        let cut = |i: i32, w: i32, h: i32, r: f32| { let m = w.min(h); let r = r.max(if wide > 0 { 0. } else { 1. }).min(m as f32 / 2.); let j = i.min(h - 1 - i) as f32 + 0.5; if j >= r { return 0 } let d = r - j; let q = (r * r - (r * 0.7).min(4.) - d * d).max(0.).sqrt(); (r - q - 0.5).ceil().max(0.).min(w as f32 / 2.) as i32 };
        let (x, y, w, h, r) = (x - half, y - half, w + 2 * half, h + 2 * half, round.max(0) as f32); let (iw, ih) = (w - 2 * wide, h - 2 * wide);
        for i in (self.clip.1 - y).max(0)..h.min(self.clip.3 - y) { let a = cut(i, w, h, if wide > 1 { r + ((wide - 1) as f32 / 2.).min(1.) } else { r }); let j = i - wide; if wide > 0 && j >= 0 && j < ih && iw > 0 { let b = wide + cut(j, iw, ih, r - (wide as f32 * 0.6).floor()); self.span(x + a, x + b, y + i, k); self.span(x + w - b, x + w - a, y + i, k) } else { self.span(x + a, x + w - a, y + i, k) } }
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
