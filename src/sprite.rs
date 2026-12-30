//! The system's sprites: a list of things on the screen that move, are drawn again only where something changed, and bump into each other.
//! Everything here is a free function that asks for `run()` anew after each call of the program, since that may have changed it.
use crate::{draw::*, picture::{Set, SCREEN}, run::*};
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
const NONE: Rect = Rect { x: 0., y: 0., w: 0., h: 0. };
#[derive(Clone)]
pub struct Sprite {
    pos: (f32, f32), center: (f32, f32), size: (f32, f32), image: u32, flip: u32, mode: u32, z: i16, tag: u8, user: u32, stencil: u32, tile: bool, pattern: u32, clip: Option<Box4>,
    map: u32, fixed: bool, visible: bool, updates: bool, hits: bool, update: u32, paint: u32, answer: u32, hit: Option<Rect>, here: bool, known: bool,
}
impl Sprite {
    fn new() -> Sprite { Sprite { pos: (0., 0.), center: (0.5, 0.5), size: (0., 0.), image: 0, flip: 0, mode: 0, z: 0, tag: 0, user: 0, stencil: 0, tile: false, pattern: 0, clip: None, map: 0, fixed: false, visible: true, updates: true, hits: true, update: 0, paint: 0, answer: 0, hit: None, here: false, known: true } }
    fn bounds(&self) -> Rect { Rect { x: self.pos.0 - self.center.0 * self.size.0, y: self.pos.1 - self.center.1 * self.size.1, w: self.size.0, h: self.size.1 } }
    fn body(&self) -> Rect { let (b, h) = (self.bounds(), self.hit.unwrap_or(NONE)); Rect { x: b.x + h.x, y: b.y + h.y, ..h } }
    fn solid(&self) -> bool { self.here && self.known && self.hits && self.hit.is_some() }
}
/// What `run()` keeps for all of them. `dirty`: where on the screen something changed since they were drawn. That counts from the first sprite on.
#[derive(Default)]
pub struct Sprites { all: std::collections::BTreeMap<u32, Sprite>, order: Vec<u32>, dirty: Vec<Box4>, always: bool, pub painting: bool, pub used: bool, pub ground: Option<u32> }

fn whole() -> Box4 { (0, 0, SCREEN.w, SCREEN.h) }
fn empty(b: Box4) -> bool { b.0 >= b.2 || b.1 >= b.3 }
/// Something changed there. Areas that overlap become one, and if there are too many, all do.
pub fn changed(b: Box4) {
    let s = &mut run().sprites; let mut b = meet(b, whole()); if !s.used || s.painting || empty(b) { return }
    let join = |a: Box4, b: Box4| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3));
    while let Some(i) = s.dirty.iter().position(|d| !empty(meet(*d, b))) { b = join(b, s.dirty.swap_remove(i)) } s.dirty.push(b);
    if s.dirty.len() > 200 { let all = s.dirty.drain(..).reduce(join).unwrap(); s.dirty.push(all) }
}
fn off(s: &Sprite) -> (i32, i32) { if s.fixed { (0, 0) } else { run().set().off } }
fn spot(s: &Sprite) -> Box4 {
    let (b, o) = (s.bounds(), off(s)); let (x, y) = (b.x as i32 + o.0, b.y as i32 + o.1); let area = boxed(x, y, b.w.ceil() as i32, b.h.ceil() as i32);
    // The offset pushes the clipping the other way. The Simulator does it like this.
    meet(s.clip.map_or(area, |c| meet(area, (c.0 - o.0, c.1 - o.1, c.2 - o.0, c.3 - o.1))), whole())
}
fn mark(p: u32) { if let Some(s) = run().sprites.all.get(&p) { if s.here && s.visible { let b = spot(s); changed(b) } } }
/// Changes a sprite, which leaves traces where it was and where it is then.
fn change(p: u32, f: impl FnOnce(&mut Sprite)) { mark(p); if let Some(s) = run().sprites.all.get_mut(&p) { f(s) } mark(p) }
/// The program is about to move everything on the screen, or just did.
pub fn moving() { let r = run(); for p in r.sprites.order.clone() { if r.sprites.all.get(&p).is_some_and(|s| !s.fixed) { mark(p) } } }
/// Into the list, above those with the same height.
fn insert(p: u32) { let s = &mut run().sprites; s.order.retain(|q| *q != p); let Some(z) = s.all.get(&p).map(|s| s.z) else { return }; let at = s.order.iter().position(|q| s.all[q].z > z).unwrap_or(s.order.len()); s.order.insert(at, p) }
fn add(p: u32) { let Some(s) = run().sprites.all.get_mut(&p) else { return }; if s.here { return } s.here = true; s.known = true; insert(p); mark(p) }
fn remove(p: u32) { mark(p); let s = &mut run().sprites; if let Some(q) = s.all.get_mut(&p) { q.here = false } s.order.retain(|q| *q != p) }

fn draw() {
    let r = run(); if !r.sprites.used || r.sprites.dirty.is_empty() && !r.sprites.always { let n = r.sprites.order.len() as u64; r.cost(550 + n * (71 + n.saturating_sub(24).min(16) * 38)); return }
    let areas = if r.sprites.always { r.sprites.dirty.clear(); vec![whole()] } else { std::mem::take(&mut r.sprites.dirty) };
    let list = r.sprites.order.clone(); r.sprites.painting = true; let ground = r.sprites.ground.unwrap_or(1); let n = list.len() as u64; let far = n.saturating_sub(20).min(28); r.cost(440 + 1370 * far);
    for area in areas {
        let r = run(); if ground != 2 { Pen { to: SCREEN, clip: area, stencil: None }.rect(area.0, area.1, area.2 - area.0, area.3 - area.1, ground); r.flat(area) }
        // Every sprite is looked at for every place that changed. With more than 20 of them they no longer all fit in the cache.
        run().cost(4400 + n * 140 + 1050 * far);
        for &p in &list {
            let r = run(); let Some(s) = r.sprites.all.get(&p).filter(|s| s.visible).cloned() else { continue }; let part = meet(spot(&s), area); if empty(part) { continue }
            let (b, o) = (s.bounds(), off(&s)); let old = *r.set(); let depth = r.sets.len(); r.sets.push(Set { to: 0, off: o, clip: Some(part), mode: s.mode, stencil: s.stencil, tile: s.tile, ..old });
            if let Some(i) = Bits::of(s.image) { r.draw_bitmap(i, b.x as i32, b.y as i32, None, s.flip) }
            else if s.map != 0 { crate::system::call(25, 10, &|_| s.map, &|i| if i == 0 { b.x } else { b.y }); }
            // The part comes with the offset added instead of taken away. The Simulator does it like this.
            else if s.paint != 0 { let q = Rect { x: (part.0 + o.0) as f32, y: (part.1 + o.1) as f32, w: (part.2 - part.0) as f32, h: (part.3 - part.1) as f32 }; guest(s.paint, [p, 0, 0, 0], &[b.x, b.y, b.w, b.h, q.x, q.y, q.w, q.h]); }
            run().sets.truncate(depth);
        }
    }
    touched(); run().sprites.painting = false;
}
/// One of the tile maps looks different.
pub fn map_changed(m: u32) { let l: Vec<u32> = run().sprites.all.iter().filter(|(_, s)| s.map == m).map(|(p, _)| *p).collect(); for p in l { mark(p) } }
fn update() { for p in run().sprites.order.clone() { if let Some(s) = run().sprites.all.get(&p) { if s.updates && s.update != 0 { let f = s.update; run().cost(200); guest(f, [p, 0, 0, 0], &[]); } } } }

// ---- Bumping into each other. Moving a rectangle against another one is moving a point against a larger one; "ti" says how far along the way.
struct Hit { other: u32, kind: u32, inside: bool, ti: f32, way: (f32, f32), side: (i32, i32), touch: (f32, f32), from: Rect, at: Rect }
const NEAR: f32 = 1e-10;
/// Where a line from the origin along `d` enters and leaves, within `lo` and `hi`, and through which side it enters.
fn cross(r: Rect, o: (f32, f32), d: (f32, f32), mut lo: f32, mut hi: f32) -> Option<(f32, f32, (i32, i32))> {
    let mut side = (0, 0);
    for (n, p, q) in [((-1, 0), -d.0, o.0 - r.x), ((1, 0), d.0, r.x + r.w - o.0), ((0, -1), -d.1, o.1 - r.y), ((0, 1), d.1, r.y + r.h - o.1)] {
        if p == 0. { if q <= 0. { return None } } else { let t = q / p; if p < 0. { if t > hi { return None } if t > lo { lo = t; side = n } } else { if t < lo { return None } if t < hi { hi = t } } }
    }
    Some((lo, hi, side))
}
fn touches(a: Rect, b: Rect) -> bool { a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h }
fn holds(r: Rect, x: f32, y: f32) -> bool { x - r.x > NEAR && y - r.y > NEAR && r.x + r.w - x > NEAR && r.y + r.h - y > NEAR }
fn detect(a: Rect, b: Rect, to: (f32, f32)) -> Option<Hit> {
    let d = (to.0 - a.x, to.1 - a.y); let r = Rect { x: b.x - a.x - a.w, y: b.y - a.y - a.h, w: a.w + b.w, h: a.h + b.h }; let near = |lo: f32, n: f32| if lo.abs() < (lo + n).abs() { lo } else { lo + n };
    let hit = |inside, ti, side, touch| Some(Hit { other: 0, kind: 0, inside, ti, way: d, side, touch, from: a, at: b });
    if holds(r, 0., 0.) {
        let (px, py) = (near(r.x, r.w), near(r.y, r.h)); let ti = -a.w.min(px.abs()) * a.h.min(py.abs()); let sign = |v: f32| if v > 0. { 1 } else if v < 0. { -1 } else { 0 };
        if d == (0., 0.) { let (px, py) = if px.abs() < py.abs() { (px, 0.) } else { (0., py) }; return hit(true, ti, (sign(px), sign(py)), (a.x + px, a.y + py)) }
        let (t, _, side) = cross(r, (0., 0.), d, f32::NEG_INFINITY, 1.)?; return hit(true, ti, side, (a.x + d.0 * t, a.y + d.1 * t))
    }
    let (t, end, side) = cross(r, (0., 0.), d, f32::NEG_INFINITY, f32::INFINITY)?;
    if t < 1. && (t - end).abs() >= NEAR && (0. < t + NEAR || t == 0. && end > 0.) { hit(false, t, side, (a.x + d.0 * t, a.y + d.1 * t)) } else { None }
}
/// The solid sprites that reach into an area, in the order in which the system finds them: by squares of 64 dots.
fn near(area: Rect) -> Vec<u32> {
    let cell = |v: f32| (v / 64.).floor() as i64; let mut o: Vec<_> = run().sprites.all.iter().filter(|(_, s)| s.solid()).filter_map(|(p, s)| {
        let b = s.body(); let (l, t) = (cell(b.x).max(cell(area.x)), cell(b.y).max(cell(area.y))); if b.x >= area.x + area.w && area.w > 0. || b.y >= area.y + area.h && area.h > 0. || b.x + b.w <= area.x || b.y + b.h <= area.y || b.x > area.x + area.w || b.y > area.y + area.h { return None } Some((t, l, *p)) }).collect();
    o.sort(); run().cost(2500 + 150 * o.len() as u64); o.into_iter().map(|v| v.2).collect()
}
/// Everything in the way, nearest first. The program is asked what to do about each one before it is known whether they meet.
fn project(p: u32, a: Rect, to: (f32, f32), seen: &[u32]) -> Vec<Hit> {
    let area = Rect { x: a.x.min(to.0), y: a.y.min(to.1), w: (a.x - to.0).abs() + a.w, h: (a.y - to.1).abs() + a.h }; let mut o = vec![];
    for q in near(area) {
        if q == p || seen.contains(&q) { continue } let Some(f) = run().sprites.all.get(&p).map(|s| s.answer) else { break };
        let kind = if f != 0 { guest(f, [p, q, 0, 0], &[]) & 255 } else { 1 }; let Some(b) = run().sprites.all.get(&q).map(|s| s.body()) else { continue }; run().cost(6800);
        if let Some(h) = detect(a, b, to) { o.push(Hit { other: q, kind, ..h }) }
    }
    let far = |h: &Hit| { let (a, b) = (h.from, h.at); let (x, y) = (a.x - b.x + (a.w - b.w) / 2., a.y - b.y + (a.h - b.h) / 2.); x * x + y * y };
    o.sort_by(|a, b| a.ti.total_cmp(&b.ti).then(far(a).total_cmp(&far(b)))); o
}
fn advance(p: u32, goal: (f32, f32), go: bool, out: [u32; 3]) -> u32 {
    let Some(s) = run().sprites.all.get(&p).cloned() else { return 0 }; let (b, mut a) = (s.bounds(), s.body()); let mut hits: Vec<Hit> = vec![];
    let shift = (b.x - s.pos.0 + a.x - b.x, b.y - s.pos.1 + a.y - b.y); let mut to = (goal.0 + shift.0, goal.1 + shift.1); let mut seen = vec![];
    if s.solid() { for _ in 0..64 {
        let Some(h) = project(p, a, to, &seen).into_iter().next() else { break }; seen.push(h.other); let (t, moves) = (h.touch, h.way != (0., 0.)); let kind = h.kind; let side = h.side; let other = h.other; hits.push(h);
        match kind {
            1 => { to = t; break } 2 => {} // stay there; go on as if nothing were there
            3 => { if moves { if side.0 == 0 { to.1 = 2. * t.1 - to.1 } else { to.0 = 2. * t.0 - to.0 } } else { to = t } (a.x, a.y) = t; seen = vec![other] }
            _ => { if moves { if side.0 != 0 { to.0 = t.0 } else { to.1 = t.1 } } (a.x, a.y) = t; seen = vec![other] }
        }
    } }
    let end = (to.0 - shift.0, to.1 - shift.1); if go { change(p, |s| s.pos = end) } for (q, v) in out.into_iter().zip([end.0.to_bits(), end.1.to_bits(), hits.len() as u32]) { if q != 0 { poke(q, v) } }
    if hits.is_empty() { return 0 } let o = run().take(72 * hits.len() as u32); if o == 0 { return 0 } bytes(o, 72 * hits.len() as u32).fill(0);
    for (i, h) in hits.iter().enumerate() {
        let q = o + 72 * i as u32; let (f, t) = (h.from, h.at); poke(q, p); poke(q + 4, h.other); bytes(q + 8, 2).copy_from_slice(&[h.kind as u8, h.inside as u8]); poke(q + 24, h.side.0 as u32); poke(q + 28, h.side.1 as u32);
        for (k, v) in [(12, h.ti), (16, h.way.0), (20, h.way.1), (32, h.touch.0), (36, h.touch.1), (40, f.x), (44, f.y), (48, f.w), (52, f.h), (56, t.x), (60, t.y), (64, t.w), (68, t.h)] { poke(q + k, v.to_bits()) }
    }
    o
}
/// An array for the program to free. Nothing in it: no array.
fn list(v: &[u32], len: u32) -> u32 { if len != 0 { poke(len, v.len() as u32) } if v.is_empty() { return 0 } let o = run().take(4 * v.len() as u32); if o != 0 { for (i, p) in v.iter().enumerate() { poke(o + 4 * i as u32, *p) } } o }
fn within(a: Rect, not: u32) -> Vec<u32> { near(a).into_iter().filter(|p| *p != not && run().sprites.all.get(p).is_some_and(|s| touches(s.body(), a))).collect() }
fn along(x: f32, y: f32, x2: f32, y2: f32) -> Vec<(u32, f32, f32)> {
    let d = (x2 - x, y2 - y); let mut o: Vec<(f32, u32, f32, f32)> = near(Rect { x: x.min(x2), y: y.min(y2), w: d.0.abs(), h: d.1.abs() }).into_iter().filter_map(|p| {
        let b = run().sprites.all[&p].body(); let (a, e, _) = cross(b, (x, y), d, 0., 1.)?; if !(0. < a && a < 1. || 0. < e && e < 1.) { return None } let (l, h, _) = cross(b, (x, y), d, f32::NEG_INFINITY, f32::INFINITY)?; Some((l.min(h), p, a, e)) }).collect();
    o.sort_by(|a, b| a.0.total_cmp(&b.0)); o.into_iter().map(|v| (v.1, v.2, v.3)).collect()
}
/// One of the functions for sprites. Gives back a number, or a rectangle. None: that one is missing.
pub fn call(e: u32, arg: &dyn Fn(u32) -> u32, float: &dyn Fn(usize) -> f32) -> Option<(u32, Option<Rect>)> {
    let (p, q) = (arg(0), arg(1)); let rect = |i| Rect { x: float(i), y: float(i + 1), w: float(i + 2), h: float(i + 3) }; let edges = |i| (arg(i) as i32, arg(i + 2) as i32, arg(i + 1) as i32, arg(i + 3) as i32); // left, right, top, bottom
    let get = || run().sprites.all.get(&p).cloned(); let number = |f: &dyn Fn(&Sprite) -> u32| get().map_or(0, |s| f(&s)); let set = |f: &dyn Fn(&mut Sprite)| if let Some(s) = run().sprites.all.get_mut(&p) { f(s) };
    let mut v = 0; let mut back = None;
    match e {
        0 => run().sprites.always = p != 0, 1 => changed(edges(0)), 2 => draw(), 3 => { update(); draw() }
        4 => { v = run().take(32); if v != 0 { run().sprites.used = true; run().sprites.all.insert(v, Sprite::new()); } }
        5 => { remove(p); let r = run(); if let Some(s) = r.sprites.all.remove(&p) { r.free_bitmap(s.pattern); r.blocks.remove(&p); } }
        6 => if let Some(s) = get() { v = run().take(32); if v != 0 { run().sprites.all.insert(v, Sprite { here: false, flip: 0, pattern: 0, stencil: if s.pattern != 0 { 0 } else { s.stencil }, ..s }); } },
        7 => add(p), 8 => remove(p), 9 => for i in 0..q { remove(peek(p + 4 * i)) }, 10 => for p in run().sprites.order.clone() { remove(p) }, 11 => v = run().sprites.order.len() as u32,
        12 => { let b = rect(0); change(p, |s| { s.size = (b.w, b.h); s.pos = (b.x + s.center.0 * b.w, b.y + s.center.1 * b.h) }) } 13 => back = Some(get().map_or(NONE, |s| s.bounds())),
        14 => change(p, |s| s.pos = (float(0), float(1))), 15 => change(p, |s| { s.pos.0 += float(0); s.pos.1 += float(1) }),
        16 => { let i = Bits::of(q); change(p, |s| { s.image = q; if let Some(i) = i { s.size = (i.w as f32, i.h as f32); s.flip = arg(2) } }) } 17 => v = number(&|s| s.image),
        18 => change(p, |s| s.size = (float(0), float(1))), 19 => if get().is_some_and(|s| s.z != q as i16) { change(p, |s| s.z = q as i16); if get().is_some_and(|s| s.here) { insert(p) } }, 20 => v = number(&|s| s.z as i32 as u32),
        21 => change(p, |s| s.mode = q), 22 => change(p, |s| s.flip = q), 23 => v = number(&|s| s.flip), 24 => change(p, |s| { s.stencil = q; s.tile = false }), 60 => change(p, |s| { s.stencil = q; s.tile = arg(2) != 0 }),
        56 => { let b = run().bitmap(32, 8, 4, false); if let Some(m) = Bits::of(b) { for y in 0..8 { let k = bytes(q + y, 1)[0]; bytes(m.data + 4 * y, 4).fill(k) } } if let Some(s) = get() { run().free_bitmap(s.pattern) } change(p, |s| { s.pattern = b; s.stencil = b; s.tile = true }) }
        57 => change(p, |s| s.stencil = 0), 25 => change(p, |s| s.clip = Some(edges(1))), 26 => change(p, |s| s.clip = None),
        27 | 28 => { let (from, to) = if e == 27 { (arg(4), arg(5)) } else { (p, q) }; for k in run().sprites.order.clone() { if let Some(z) = run().sprites.all.get(&k).map(|s| s.z as i32) { if z >= from as i32 && z <= to as i32 { mark(k); if let Some(s) = run().sprites.all.get_mut(&k) { s.clip = if e == 27 { Some(edges(0)) } else { None } } } } } }
        29 => set(&|s| s.updates = q != 0), 30 => v = number(&|s| s.updates as u32), 31 => set(&|s| s.hits = q != 0), 32 => v = number(&|s| s.hits as u32),
        33 => if get().is_some_and(|s| s.visible != (q != 0)) { change(p, |s| s.visible = q != 0) }, 34 => v = number(&|s| s.visible as u32), 35 => {} 36 => mark(p), 37 => set(&|s| s.tag = q as u8), 38 => v = number(&|s| s.tag as u32),
        39 => change(p, |s| s.fixed = q != 0), 40 => set(&|s| s.update = q), 41 => set(&|s| s.paint = q), 42 | 62 => if let Some(s) = get() { let a = if e == 42 { s.pos } else { s.center }; for (q, v) in [(q, a.0), (arg(2), a.1)] { if q != 0 { poke(q, v.to_bits()) } } },
        43 => for s in run().sprites.all.values_mut() { s.known = false }, 44 => { let b = rect(0); set(&|s| { s.hit = Some(b); s.known = true }) } 45 => back = Some(get().and_then(|s| s.hit).unwrap_or(NONE)), 46 => set(&|s| s.hit = None), 47 => set(&|s| s.answer = q),
        48 | 49 => v = advance(p, (float(0), float(1)), e == 49, [q, arg(2), arg(3)]), 50 => v = list(&near(Rect { x: float(0), y: float(1), w: 0., h: 0. }).into_iter().filter(|q| holds(run().sprites.all[q].body(), float(0), float(1))).collect::<Vec<_>>(), p), 51 => v = list(&within(rect(0), 0), p),
        52 => v = list(&along(float(0), float(1), float(2), float(3)).iter().map(|h| h.0).collect::<Vec<_>>(), p),
        53 => { let (x, y, d) = (float(0), float(1), (float(2) - float(0), float(3) - float(1))); let l = along(x, y, float(2), float(3)); if p != 0 { poke(p, l.len() as u32) }
            if !l.is_empty() { v = run().take(28 * l.len() as u32); if v != 0 { for (i, (q, a, b)) in l.into_iter().enumerate() { let o = v + 28 * i as u32; poke(o, q); for (k, f) in [a, b, x + d.0 * a, y + d.1 * a, x + d.0 * b, y + d.1 * b].into_iter().enumerate() { poke(o + 4 + 4 * k as u32, f.to_bits()) } } } } }
        54 => v = list(&get().filter(|s| s.solid()).map_or(vec![], |s| within(s.body(), p)), q),
        55 => { let mut o = vec![]; for a in run().sprites.order.clone() { if let Some(s) = run().sprites.all.get(&a).filter(|s| s.solid()).cloned() { for b in within(s.body(), a) { if !o.chunks(2).any(|c: &[u32]| c == [b, a]) { o.extend([a, b]) } } } } v = list(&o, p) }
        63 => change(p, |s| s.map = q), 64 => v = number(&|s| s.map),
        58 => set(&|s| s.user = q), 59 => v = number(&|s| s.user), 61 => change(p, |s| s.center = (float(0), float(1))),
        65 => if let Some(s) = get().filter(|s| s.here && s.visible) { let (b, o, t) = (s.bounds(), off(&s), rect(0)); let (x, y) = (b.x + t.x + o.0 as f32, b.y + t.y + o.1 as f32); changed(meet(spot(&s), (x.floor() as i32, y.floor() as i32, (x + t.w).ceil() as i32, (y + t.h).ceil() as i32))) },
        _ => return None,
    }
    Some((v, back))
}
