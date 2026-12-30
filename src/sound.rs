//! Sounds from files: reading them, and the system's players for them.
use crate::{mp3::Mp3, run::*};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
/// Where the program puts what it gives.
const FED: u32 = crate::layout::HEAP + 0x20_0800;
const STEPS: [i32; 89] = [7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767];
/// A sound. `kind`: 8 bits, 16 bits or ADPCM, and odd numbers are stereo. ADPCM comes in blocks, of which one is kept unpacked.
#[derive(Default)]
pub struct Clip { rate: f64, kind: u8, data: Vec<u8>, /* or it stays where the program has it: address and length */ there: (u32, u32), block: usize, per: usize, len: usize, have: usize, out: Vec<(i16, i16)>, /* the block before, for sounds that go slowly */ old: (usize, Vec<(i16, i16)>), mp3: Option<Mp3>, /* who gives more of it */ feed: (u32, u32) }
impl Clip {
    fn new(rate: u32, kind: u8, mut data: Vec<u8>) -> Option<Clip> {
        if rate == 0 || kind > 5 { return None } let two = (kind & 1) as usize + 1; let (mut block, mut per) = (0, 0);
        let len = if kind < 4 { data.len() / (two * (1 + kind as usize / 2)) } else {
            block = u16::from_le_bytes([*data.first()?, *data.get(1)?]) as usize; if block <= 4 * two { return None } data.drain(..2); per = (block / two - 4) * 2 + 1;
            let rest = data.len() % block; data.len() / block * per + if rest >= 4 * two { (rest / two - 4) * 2 + 1 } else { 0 } };
        Some(Clip { rate: rate as f64, kind, data, there: (0, 0), block, per, len, have: usize::MAX, ..Default::default() })
    }
    fn mp3(data: Vec<u8>) -> Option<Clip> { let m = Mp3::new(data)?; Some(Clip { rate: m.rate() as f64, kind: 8 + m.two() as u8, per: m.per(), len: m.count() * m.per(), have: usize::MAX, old: (usize::MAX, vec![]), mp3: Some(m), ..Default::default() }) }
    fn unpack(&mut self, n: usize) {
        if let Some(m) = &mut self.mp3 { std::mem::swap(&mut self.old.1, &mut self.out); (self.old.0, self.have) = (self.have, n); m.frame(n, &mut self.out); return }
        self.have = n; self.out.clear(); let two = (self.kind & 1) as usize + 1; let b = &self.data[n * self.block..self.data.len().min((n + 1) * self.block)]; let mut at = [(0i32, 0i32); 2];
        for c in 0..two { at[c] = (i16::from_le_bytes([b[4 * c], b[4 * c + 1]]) as i32, (b[4 * c + 2] as i32).min(88)) } if two == 1 { at[1] = at[0] } self.out.push((at[0].0 as i16, at[1].0 as i16));
        let step = |(v, i): (i32, i32), k: u8| { let s = STEPS[i as usize]; let k = k as i32; let mut d = s >> 3; if k & 1 != 0 { d += s >> 2 } if k & 2 != 0 { d += s >> 1 } if k & 4 != 0 { d += s } ((if k & 8 != 0 { v - d } else { v + d }).clamp(-32768, 32767), (i + if k & 4 != 0 { 2 * (k & 3) + 2 } else { -1 }).clamp(0, 88)) };
        for &b in &b[4 * two..] { if two == 2 { at = [step(at[0], b >> 4), step(at[1], b & 15)]; self.out.push((at[0].0 as i16, at[1].0 as i16)) } else { for k in [b >> 4, b & 15] { at[0] = step(at[0], k); self.out.push((at[0].0 as i16, at[0].0 as i16)) } } }
    }
    fn raw(&self) -> &[u8] { if self.there.0 != 0 { bytes(self.there.0, self.there.1) } else { &self.data } }
    pub fn length(&self) -> usize { self.len }
    pub fn speed(&self) -> f64 { self.rate / 44100. }
    /// What lies between two samples.
    pub fn between(&mut self, x: f64) -> f32 { let i = x as usize; let a = self.at(i).0; let b = if i + 1 < self.len { self.at(i + 1).0 } else { a }; a as f32 + (b - a) as f32 * x.fract() as f32 }
    pub fn at(&mut self, i: usize) -> (i32, i32) {
        if i >= self.len { return (0, 0) } if self.kind > 3 { let n = i / self.per; if self.kind > 7 && n == self.old.0 { let v = self.old.1.get(i % self.per).copied().unwrap_or((0, 0)); return (v.0 as i32, v.1 as i32) } if n != self.have { self.unpack(n) } let v = self.out.get(i % self.per).copied().unwrap_or((0, 0)); return (v.0 as i32, v.1 as i32) }
        let two = (self.kind & 1) as usize; let k = i << two; let d = self.raw(); let v = |k: usize| if self.kind < 2 { (d[k] as i8 as i32) << 8 } else { i16::from_le_bytes([d[2 * k], d[2 * k + 1]]) as i32 }; (v(k), v(k + two))
    }
    fn seconds(&self) -> f64 { if let (Some(m), 0) = (&self.mp3, self.feed.0) { return m.secs } self.len as f64 / self.rate }
}
pub type Shared = Rc<RefCell<Clip>>;
struct Fade { to: (f32, f32), left: i32, call: (u32, u32) }
/// Plays a sound. `turns`: how often still, 0 for ever. `span`: which part of it is repeated, in its samples; it ends with the sound if the end is 0.
struct Player { file: bool, clip: Option<Shared>, at: f64, rate: f64, loud: (f32, f32), on: bool, turns: u32, swing: bool, span: (f64, f64), done: (u32, u32), again: (u32, u32), fade: Option<Fade> }
#[derive(Default)]
pub struct Sounds { players: BTreeMap<u32, Player>, clips: BTreeMap<u32, Shared>, pub calls: Vec<(u32, u32, u32)> }
impl Sounds {
    pub fn active(&self) -> bool { self.players.values().any(|p| p.on) }
    pub fn has(&self, p: u32) -> bool { self.players.contains_key(&p) }
    pub fn playing(&self) -> Vec<u32> { self.players.iter().filter(|p| p.1.on).map(|p| *p.0).collect() }
    pub fn clip(&self, p: u32) -> Option<Shared> { self.clips.get(&p).cloned() }
    /// Asks the program for more of an MP3 until there is enough for the next samples, and says whether there is. This happens before `mix`, since the program may do anything meanwhile.
    pub fn feed(who: u32) -> bool {
        loop {
            let Some(p) = run().sounds.players.get(&who).filter(|p| p.on) else { return true }; let Some(c) = p.clip.clone() else { return true }; let (feed, enough) = { let c = c.borrow(); if c.feed.0 == 0 { return true } let n = c.mp3.as_ref().map_or(0, |m| m.count() * m.per()); (c.feed, n as f64 > p.at + 1. + 256. * p.rate.abs() * c.speed()) }; if enough { return true }
            let n = guest(feed.0, [FED, 1024, feed.1, 0], &[]) as i32; let mut c = c.borrow_mut(); if n > 0 { let d = bytes(FED, n.min(1024) as u32).to_vec(); if let Some(m) = &mut c.mp3 { m.add(&d) } else { c.data.extend_from_slice(&d); if let Some(m) = Clip::mp3(c.data.clone()) { *c = Clip { feed, len: 1 << 30, ..m } } } } else { return false }
        }
    }
    /// Adds the next samples of one player, `faster` than usual, and says how many cycles that takes, from bench/sound: 160 for each byte from a file, 900 for each number of an MP3, 43 for one packed as ADPCM in memory.
    pub fn mix(&mut self, who: u32, mix: &mut [f32], faster: Option<&[f32; 256]>) -> Option<(bool, u64)> {
        let mut cost = 0; let two;
        {
            let p = self.players.get_mut(&who).filter(|p| p.on)?; let Some(clip) = p.clip.clone() else { p.on = false; return None }; two = p.loud.0 != p.loud.1 || clip.borrow().kind & 1 != 0; let mut c = clip.borrow_mut(); let len = c.len as f64; let end = if p.span.1 > p.span.0 { p.span.1.min(len) } else { len }; let start = p.span.0.min(end); let step = c.rate / 44100.; let fast = step * p.rate.abs(); let sides = 1. + (c.kind & 1) as f64;
            let each = 12. + 16. * (sides - 1.) + if (step * p.rate - 1.).abs() > 1e-4 { 13. * sides } else { 0. } + fast * match (&c.mp3, c.kind) { (Some(m), _) => 900. * sides + 160. * m.thick(), (_, k) if k > 7 => 0., (_, k) if p.file => 160. * sides * match k { 0 | 1 => 1., 2 | 3 => 2., _ => 0.5 }, (_, 4 | 5) => 43. * sides, _ => 0. }; cost += (each * mix.len() as f64 / 2.) as u64; let base = if p.file { p.rate * step } else { (p.rate * step * 65536.).trunc() / 65536. };
            for (n, o) in mix.chunks_exact_mut(2).enumerate() {
                if p.rate >= 0. && p.at >= end || p.rate < 0. && p.at < start {
                    let last = p.turns == 1 || end - start < 1.;
                    if last { p.on = false; p.at = if p.file { end } else { 0. }; self.calls.push((p.done.0, who, p.done.1)); break }
                    if p.turns > 1 { p.turns -= 1 } if p.swing { p.rate = -p.rate; p.at = p.at.clamp(start, end - 1.) } else if p.rate < 0. { p.at += end - start } else { p.at -= end - start } self.calls.push((p.again.0, who, p.again.1));
                }
                let i = p.at.max(0.) as usize; let (a, b) = (c.at(i), if i + 1 < c.len { c.at(i + 1) } else { c.at(i) }); let f = p.at.fract().max(0.) as f32; let v = |a: i32, b: i32, l: f32| ((a as f32 + (b - a) as f32 * f) * l).trunc();
                o[0] += v(a.0, b.0, p.loud.0); o[1] += v(a.1, b.1, p.loud.1); p.at += base.abs() * p.rate.signum() + step * faster.map_or(0., |m| m[n] as f64);
                if let Some(d) = &mut p.fade { let n = d.left.max(1) as f32; p.loud.0 += (d.to.0 - p.loud.0) / n; p.loud.1 += (d.to.1 - p.loud.1) / n; d.left -= 1; if d.left <= 0 { self.calls.push((d.call.0, who, d.call.1)); p.fade = None } }
            }
            if p.file { p.at = (p.at + 1e-6).floor() } // every block takes a whole number of samples from a file
        }
        Some((two, cost))
    }
}
/// The functions of the players for files (table 11) and for samples (13), of samples (12) and what all sources can do (19). None: that one is missing.
pub fn call(t: u32, e: u32, arg: &dyn Fn(u32) -> u32, float: &dyn Fn(usize) -> f32) -> Option<(u32, Option<f32>)> {
    let r = run(); let (p, q) = (arg(0), arg(1)); let mut v = 0; let mut f = None;
    // The same thing has another number in each table.
    const NEW: u32 = 0; const FREE: u32 = 1; const LOAD: u32 = 2; const PLAY: u32 = 4; const PLAYING: u32 = 5; const PAUSE: u32 = 6; const STOP: u32 = 7; const LOUD: u32 = 8; const HOW_LOUD: u32 = 9; const LENGTH: u32 = 10; const SEEK: u32 = 11; const RATE: u32 = 12; const SPAN: u32 = 13; const DONE: u32 = 15; const AGAIN: u32 = 16; const WHERE: u32 = 17; const HOW_FAST: u32 = 18; const FADE: u32 = 20;
    if t == 12 {
        match e {
            0 | 2 | 3 => { let c = match e { 0 => Some(Clip { rate: 44100., kind: 2, len: p.min(1 << 24) as usize / 2, data: vec![0; p.min(1 << 24) as usize], ..Default::default() }), 2 => r.sound_file(p, true), _ if q < 4 => Clip::new(arg(2), q as u8, vec![]).map(|c| Clip { there: (p, arg(3)), len: arg(3) as usize / ((q as usize & 1) + 1) / (1 + q as usize / 2), ..c }), _ => Clip::new(arg(2), q as u8, bytes(p, arg(3)).to_vec()) }; if let Some(c) = c { v = r.take(32); if v != 0 { r.sounds.clips.insert(v, Rc::new(RefCell::new(c))); } } if e == 3 && arg(4) != 0 && q > 3 { r.realloc(p, 0); } }
            4 => if let Some(c) = r.sounds.clips.get(&p) { let c = c.borrow(); let d = c.raw(); for (q, x) in [(q, d.as_ptr() as u32), (arg(2), c.kind as u32), (arg(3), c.rate as u32), (arg(4), d.len() as u32)] { if q != 0 { poke(q, x) } } },
            1 => if let Some(c) = r.sound_file(q, true) { if let Some(s) = r.sounds.clips.get(&p) { *s.borrow_mut() = c; v = 1 } }, 5 => if r.sounds.clips.remove(&p).is_some() { r.blocks.remove(&p); },
            6 => f = Some(r.sounds.clips.get(&p).map_or(0., |c| c.borrow().seconds()) as f32), 7 => v = 1, _ => return None,
        }
        return Some((v, f))
    }
    let given = e; let sample = t == 13; let e = if sample { [NEW, FREE, LOAD, PLAY, PLAYING, STOP, LOUD, HOW_LOUD, LENGTH, SEEK, RATE, SPAN, DONE, AGAIN, WHERE, HOW_FAST, PAUSE, 22, 23].get(e as usize).copied()? } else if t == 19 { [LOUD, HOW_LOUD, PLAYING, DONE].get(e as usize).copied()? } else { e };
    if e == 22 { if q == 0 { r.studio.rates.remove(&p); } else { r.studio.rates.insert(p, q); } return Some((0, None)) } if e == 23 { return Some((r.studio.rates.get(&p).copied().unwrap_or(0), None)) }
    if e == NEW { v = r.take(32); if v != 0 { r.sounds.players.insert(v, Player { file: !sample, clip: None, at: 0., rate: 1., loud: (1., 1.), on: false, turns: 1, swing: false, span: (0., 0.), done: (0, 0), again: (0, 0), fade: None }); } return Some((v, None)) }
    r.plays(); // up to now everything was as before
    let file = if e == LOAD && !sample { r.sound_file(q, false) } else { None }; let was = r.active(); let shared = if sample { r.sounds.clips.get(&q).cloned() } else { None };
    let Some(s) = r.sounds.players.get_mut(&p) else { return if t == 19 { crate::synth::call(t, given, arg, float) } else { Some((0, None)) } }; let rate = s.clip.as_ref().map_or(44100., |c| c.borrow().rate);
    match e {
        FREE => { r.sounds.players.remove(&p); r.blocks.remove(&p); }
        LOAD => if sample { s.clip = shared; s.at = 0. } else if let Some(c) = file { s.on = false; s.at = 0.; v = 1; s.clip = Some(Rc::new(RefCell::new(c))) },
        PLAY => { let len = s.clip.as_ref().map_or(0, |c| c.borrow().len) as f64; if s.on || s.at >= len { s.at = 0. } s.turns = if q as i32 <= 0 { 0 } else { q }; s.swing = q == !0; if sample { s.rate = float(0) as f64; if s.rate < 0. && s.at == 0. { s.at = (len - 1.).max(0.) } } s.on = len > 0.; v = (sample || s.on) as u32; if !was { r.sound_starts() } }
        PLAYING => v = s.on as u32, PAUSE => if sample && q == 0 { s.on = s.at > 0.; if !was { r.sound_starts() } } else { s.on = false }, STOP => { s.on = false; s.at = 0. }
        LOUD => { s.loud = (float(0), float(1)); s.fade = None } HOW_LOUD => for (q, v) in [(q, s.loud.0), (arg(2), s.loud.1)] { if q != 0 { poke(q, v.to_bits()) } }, LENGTH => f = Some(s.clip.as_ref().map_or(-1., |c| c.borrow().seconds()) as f32),
        SEEK => if sample || s.on || s.at > 0. { s.at = (float(0) as f64 * rate).clamp(0., s.clip.as_ref().map_or(0, |c| c.borrow().len) as f64) }, WHERE => f = Some(if s.clip.as_ref().is_some_and(|c| c.borrow().feed.0 != 0) { 0. } else { (s.at / rate) as f32 }), RATE => s.rate = if sample { float(0) } else { float(0).max(0.) } as f64, HOW_FAST => f = Some(s.rate as f32),
        SPAN => s.span = if sample { (q as i32 as f64, arg(2) as i32 as f64) } else { (float(0) as f64 * rate, float(1) as f64 * rate) }, DONE => s.done = (q, arg(2)), AGAIN => s.again = (q, arg(2)),
        FADE => s.fade = Some(Fade { to: (float(0), float(1)), left: q as i32, call: (arg(2), arg(3)) }), 21 => { s.on = false; s.at = 0.; s.clip = (q != 0).then(|| Rc::new(RefCell::new(Clip { rate: 44100., kind: 8, per: 1152, len: 1 << 30, have: usize::MAX, old: (usize::MAX, vec![]), feed: (q, arg(2)), ..Default::default() }))) }
        3 | 14 | 19 => {} // it never has to wait for the file
        _ => return None,
    }
    Some((v, f))
}
impl Run {
    fn sound_file(&mut self, name: u32, whole: bool) -> Option<Clip> { if !whole { let n = text(name).trim_start_matches('/').to_string(); let n = if n.ends_with(".mp3") { n } else { n + ".mp3" }; if let Some(b) = self.kept.get(&n).or_else(|| self.given.get(&n)).cloned() { self.cost(crate::picture::OPENING); return Clip::mp3(b) } } let (b, k) = self.sound_asset(name, whole)?; Clip::new(k & 0xff_ffff, (k >> 24) as u8, b) }
}
