//! The simplest drawing functions of the system: rectangles, lines and triangles in black, white, or a pattern of 8 by 8 dots.
use crate::layout::FRAME;
fn dot(x: i32, y: i32, k: u32) {
    if !(0..400).contains(&x) || !(0..240).contains(&y) { return } let p = (FRAME + y as u32 * 52 + x as u32 / 8) as *mut u8; let bit = 0x80 >> (x & 7);
    let (white, there) = match k { 0 => (false, true), 1 => (true, true), 2 => (false, false), 3 => unsafe { (*p & bit == 0, true) }, _ => unsafe { let q = (k + (y as u32 & 7)) as *const u8; (*q & bit != 0, *q.add(8) & bit != 0) } };
    if there { unsafe { if white { *p |= bit } else { *p &= !bit } } }
}
pub fn rect(x: i32, y: i32, w: i32, h: i32, k: u32) { for b in y.max(0)..y.saturating_add(h).min(240) { for a in x.max(0)..x.saturating_add(w).min(400) { dot(a, b, k) } } }
pub fn line(o: (i32, i32), x: i32, y: i32, x2: i32, y2: i32, wide: i32, k: u32) {
    let (x, y, x2, y2) = (x + o.0, y + o.1, x2 + o.0, y2 + o.1); let n = (x2 - x).abs().max((y2 - y).abs()).clamp(1, 4000); let w = wide.max(1);
    for i in 0..=n { let (a, b) = (x + (x2 - x) * i / n - w / 2, y + (y2 - y) * i / n - w / 2); if w == 1 { dot(a, b, k) } else { rect(a, b, w, w, k) } }
}
pub fn triangle(o: (i32, i32), p: [i32; 6], k: u32) {
    let q = [(p[0] + o.0, p[1] + o.1), (p[2] + o.0, p[3] + o.1), (p[4] + o.0, p[5] + o.1)]; let (top, end) = (q.iter().map(|q| q.1).min().unwrap(), q.iter().map(|q| q.1).max().unwrap());
    for y in top.max(0)..=end.min(239) {
        let (mut l, mut r) = (i32::MAX, i32::MIN);
        for i in 0..3 { let ((a, b), (c, d)) = (q[i], q[(i + 1) % 3]); if y < b.min(d) || y > b.max(d) { continue } for x in if b == d { [a, c] } else { [a + ((c - a) as i64 * (y - b) as i64 / (d - b) as i64) as i32; 2] } { l = l.min(x); r = r.max(x) } }
        rect(l, y, r - l + 1, 1, k)
    }
}
