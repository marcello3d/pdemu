//! Sounds that are made while they play: synthesizers and what changes them, instruments, sequences, channels and effects.
//! The formulas come from listening to Panic's Simulator, sample by sample: tests/sound. One block is 256 samples; full loudness is 32768.
use crate::{layout::*, run::*, sound::Shared};
use std::{collections::BTreeMap, f32::consts::{PI, TAU}, sync::OnceLock};
pub const N: usize = 256; const HZ: f32 = 44100.;
type Block = [f32; N]; pub type Pair = [f32; 2 * N];
/// The channel for everything that is in no other one. The program never looks inside a channel.
const MAIN: u32 = HEAP + 0x2f_fff0;
const LEFT: u32 = HEAP + 0x20_1000; const RIGHT: u32 = LEFT + 0x400; const ASIDE: u32 = LEFT + 0x800;

// ---- Signals: numbers that change with time
#[derive(Clone)]
struct Env { a: f32, d: f32, s: f32, r: f32, curve: f32, sens: f32, legato: bool, afresh: bool, stage: u8, t: f32, from: f32, v: f32, vel: f32, room: usize }
impl Env {
    fn new(a: f32, d: f32, s: f32, r: f32) -> Env { Env { a, d, s, r, curve: 0., sens: 1., legato: false, afresh: false, stage: 0, t: 0., from: 0., v: 0., vel: 1., room: 0 } }
    fn on(&mut self, vel: f32) { self.vel = 1. - self.sens * self.sens * (1. - vel); if self.legato && (1..4).contains(&self.stage) { self.stage = 3; return } self.from = if self.afresh { 0. } else { self.v }; self.stage = 1; self.t = 0. }
    fn off(&mut self) { if (1..4).contains(&self.stage) { self.stage = 4; self.from = self.v; self.t = 0. } }
    /// How far a stage is after the part `x` of its time: straight, or quick at first.
    fn bent(&self, x: f32) -> f32 { let k = 5. * self.curve; if k < 0.01 { x } else { (1. - (-k * x).exp()) / (1. - (-k).exp()) } }
    /// A beginning of less than 5 ms goes in a straight line to where the envelope is at the end of the block.
    fn next(&mut self) -> f32 {
        loop {
            if self.stage == 1 && self.a * HZ < 220.5 {
                let n = self.room.max(32) as f32; let t = n - self.a * HZ; let there = if t < self.d * HZ { 1. - (1. - self.s) * self.bent(t / (self.d * HZ)) } else { self.s };
                if self.t < n { self.v = self.from + (there - self.from) * self.t / n; self.t += 1.; return self.v * self.vel } self.stage = 2; self.t = t; continue
            }
            let long = match self.stage { 1 => self.a * HZ, 2 => self.d * HZ, 4 => (self.r * HZ).max(220.5), _ => f32::MAX };
            if self.t >= long { self.t = 0.; self.stage = match self.stage { 1 => 2, 2 => 3, _ => 0 }; continue } let x = self.t / long; self.t += 1.;
            self.v = match self.stage { 1 => self.from + (1. - self.from) * self.bent(x), 2 => 1. - (1. - self.s) * self.bent(x), 3 => self.s, 4 => self.from * (1. - self.bent(x)), _ => 0. }; return self.v * self.vel
        }
    }
}
#[derive(Clone)]
struct Lfo { kind: u32, rate: f32, phase: f64, start: f32, center: f32, depth: f32, steps: Vec<f32>, step: usize, func: (u32, u32), smooth: bool, wait: f32, ramp: f32, again: bool, global: bool, age: f32, dice: u16, held: f32 }
impl Lfo {
    fn roll(&mut self) { self.dice = self.dice.wrapping_mul(25173).wrapping_add(13849); self.held = self.dice as f32 / 32768. - 1. }
    fn at(&self, p: f32) -> f32 { match self.kind { 0 => if p < 0.5 { 1. } else { -1. }, 1 => 1. - (4. * p - 2.).abs(), 2 => (TAU * p).sin(), 4 => 2. * p - 1., 5 => 1. - 2. * p, 6 => self.steps.get(self.step).copied().unwrap_or(0.) / 12., _ => self.held } }
    /// Moves on by a block: its value at the end, and where in the block it turned or jumped, with the value just before.
    fn next(&mut self) -> (f32, Option<(usize, f32)>) {
        let t = (self.age + N as f32) / HZ - self.wait; self.age += N as f32; if t <= 0. { return (self.center, None) }
        let deep = if self.kind == 6 { 1. } else { self.depth }; let step = (self.rate.max(0.) / HZ) as f64 * if self.kind == 6 { self.steps.len().max(1) as f64 } else { 1. }; let was = self.phase; self.phase += step * N as f64; let mut turn = if self.kind == 0 && was == 0. && step > 0. { Some((0, 1.)) } else { None };
        let mut met = |x: f64, v: f32| if was < x && self.phase >= x && step > 0. { turn = Some((((x - was) / step) as usize + 2, v)) };
        match self.kind { 0 | 1 => { met(0.5, 1.); met(1., -1.) } 4 => met(1., 1.), 5 => met(1., -1.), 3 | 6 => met(1., self.at(0.)), _ => {} }
        if self.phase >= 1. { self.phase = self.phase.fract(); self.step += 1; if self.step >= self.steps.len() { self.step = 0 } if self.kind == 3 { self.roll() } }
        let much = if t < self.ramp { t / self.ramp } else { 1. };
        (self.center + self.at(self.phase as f32) * much * deep, turn.map(|(k, v)| (k, self.center + v * deep))) // the turn itself does not wait for the ramp
    }
}
#[derive(Clone)]
enum Kind { Lfo(Lfo), Env(Env), Own { step: u32, on: u32, off: u32, end: u32, user: u32 }, Control { events: Vec<(u32, f32, bool)>, number: i32, seq: (f64, f64) }, Follow(u32), Level(f32) }
#[derive(Clone)]
pub struct Signal { kind: Kind, scale: f32, offset: f32, value: f32, turn: Option<(usize, f32)>, block: u64, buf: Block }
fn signal(kind: Kind) -> u32 { let r = run(); let p = r.take(32); if p != 0 { r.studio.signals.insert(p, Signal { kind, scale: 1., offset: 0., value: 0., turn: None, block: 0, buf: [0.; N] }); } p }
fn control(events: &[(u32, f32, bool)], at: f64) -> f32 {
    let k = events.partition_point(|e| e.0 as f64 <= at); let last = if k > 0 { events[k - 1] } else { return events.first().map_or(0., |e| e.1) };
    match events.get(k) { Some(e) if e.2 => last.1 + (e.1 - last.1) * ((at - last.0 as f64) / (e.0 - last.0).max(1) as f64) as f32, _ => last.1 }
}
/// From one value to another in straight lines, over a turn if there is one.
fn straight(raw: &mut Block, was: f32, turn: Option<(usize, f32)>, to: f32) { let (k, v) = turn.unwrap_or((N, to)); let k = k.min(N); for (i, q) in raw.iter_mut().enumerate() { *q = if i < k { was + (v - was) * (i + 1) as f32 / k as f32 } else { v + (to - v) * (i + 1 - k) as f32 / (N - k) as f32 } } }
/// What a signal does in this block, from sample `from` on. It moves on only once in a block.
fn listen(p: u32, from: usize) -> Block {
    let r = run(); let now = r.studio.block; let Some(s) = r.studio.signals.get_mut(&p) else { return [0.; N] }; if s.block == now { return s.buf }
    let first = s.block == 0; s.block = now; let mut raw = [0.; N]; let was = if s.scale != 0. { (s.value - s.offset) / s.scale } else { 0. };
    match &mut s.kind {
        Kind::Lfo(l) if l.kind == 7 && l.func.0 != 0 => { let (f, u) = l.func; let (old, smooth) = (l.held, l.smooth && !first); let v = asked(f, [p, u, 0, 0]); for (i, q) in raw.iter_mut().enumerate() { *q = if smooth { old + (v - old) * (i + 1) as f32 / N as f32 } else { v } } if let Some(Signal { kind: Kind::Lfo(l), .. }) = run().studio.signals.get_mut(&p) { l.held = v; for q in &mut raw { *q = l.center + l.depth * *q } } }
        Kind::Lfo(l) => { let new = first || l.again && l.age == 0.; let (v, turn) = l.next(); if new { raw = [v; N] } else { straight(&mut raw, was, turn, v) } s.turn = turn.map(|(k, v)| (k, v * s.scale + s.offset)) }
        Kind::Env(e) => { e.room = N; let mut v = 0.; for _ in 0..N { v = e.next() } raw = [v; N]; s.turn = Some((0, v)) }
        Kind::Own { step, user, .. } => { let (f, u) = (*step, *user); poke(ASIDE, N as u32); poke(ASIDE + 4, 0); let v = asked(f, [u, ASIDE, ASIDE + 4, 0]); let k = (peek(ASIDE) as usize).min(N); let mid = f32::from_bits(peek(ASIDE + 4)); let was = if first { v } else { was };
            let (at, a, b) = if k < N { (k, mid, mid) } else { (N, v, v) }; for i in 0..N { raw[i] = if i < at { was + (a - was) * (i + 1) as f32 / at as f32 } else { b + (v - b) * (i + 1 - at) as f32 / (N - at) as f32 } } }
        Kind::Control { events, seq, .. } => for (i, q) in raw.iter_mut().enumerate() { *q = control(events, seq.0 + (seq.1 - seq.0) * i as f64 / N as f64) },
        Kind::Follow(q) => { let q = *q; if q != p { raw = listen(q, from) } }
        Kind::Level(v) => for (i, q) in raw.iter_mut().enumerate() { *q = was + (*v - was) * (i + 1) as f32 / N as f32 },
    }
    let Some(s) = run().studio.signals.get_mut(&p) else { return raw }; for q in &mut raw { *q = *q * s.scale + s.offset } s.value = raw[N - 1]; s.buf = raw; raw
}
/// Calls a function of the program that gives back a number with a point.
fn asked(f: u32, a: [u32; 4]) -> f32 { if f == 0 { return 0. } guest(f, a, &[]); f32::from_bits(peek(COSTS_END + 128)) }
/// A note begins, or ends, that this signal goes with.
fn noted(p: u32, on: Option<(f32, f32, f32)>, at: usize) {
    let Some(s) = run().studio.signals.get_mut(&p) else { return };
    match (&mut s.kind, on) {
        (Kind::Lfo(l), Some(_)) => { l.age = 0.; if l.again { l.phase = l.start as f64; l.step = 0 } if l.held == 0. { l.roll() } } (Kind::Env(e), Some((_, v, _))) => e.on(v), (Kind::Env(e), None) => e.off(),
        (Kind::Own { on: f, user, .. }, Some((n, v, l))) => { let (f, u) = (*f, *user); if f != 0 { guest(f, [u, 0, 0, 0], &[n, v, l]); } } (Kind::Own { off: f, user, .. }, None) => { let (f, u) = (*f, *user); if f != 0 { guest(f, [u, 0, at as u32, 0], &[]); } } _ => {}
    }
}

// ---- Waves
/// One turn of a saw and of a triangle, as 256 numbers with a straight line between them, for each octave: with as many overtones as fit.
struct Waves { saw: Vec<Block>, triangle: Vec<Block> }
fn waves() -> &'static Waves {
    static W: OnceLock<Waves> = OnceLock::new();
    W.get_or_init(|| { let make = |h: usize, odd: bool| { let mut b = [0.; N]; for (i, q) in b.iter_mut().enumerate() { let x = TAU as f64 * i as f64 / N as f64; *q = (1..=h).filter(|k| !odd || k & 1 == 1).map(|k| { let k = k as f64; if odd { (k * x).sin() / (k * k) * if k as usize & 2 == 0 { 1. } else { -1. } } else { (k * x).sin() / k } }).sum::<f64>() as f32 } let most = b.iter().fold(0f32, |a, v| a.max(v.abs())); b.map(|v| v / most) };
        let all = |odd| (0..9).map(|k| make(((1 << k) / 3).max(1), odd)).collect(); Waves { saw: all(false), triangle: all(true) } })
}
fn along(b: &[f32], x: f32) -> f32 { let n = b.len(); let x = x * n as f32; let i = x as usize; b[i % n] + (b[(i + 1) % n] - b[i % n]) * x.fract() }
/// Which of the tables goes with a pitch. The lowest notes have none: they are drawn exactly.
fn octave(hz: f32) -> Option<usize> { let k = (HZ / hz.max(1.)).log2() as i32; (k < 9).then_some(k.max(0) as usize) }
fn saw(x: f32, k: Option<usize>) -> f32 { let x = x.fract(); match k { Some(k) => along(&waves().saw[k], x), None => 1. - 2. * x } }
#[derive(Clone)]
enum Wave { Plain(u32), Sample { clip: Shared, from: usize, to: usize }, Table { clip: Shared, size: usize, wide: usize, high: usize }, Own { two: bool, render: u32, on: u32, off: u32, set: u32, end: u32, copy: u32, user: u32 } }
#[derive(Clone, Copy, PartialEq)]
enum What { On { hz: f32, note: f32, vel: f32, len: f32 }, Off(u64) }
#[derive(Clone)]
pub struct Synth { wave: Wave, params: [f32; 4], mods: [u32; 4], pitch: u32, loud: u32, transpose: f32, vol: (f32, f32), env: u32, events: Vec<(u64, What)>, on: bool, free: bool, phase: f64, at: f64, hz: f32, vel: f32, serial: u64, asked: f32, noise: u16, done: (u32, u32), inst: u32, extra: f32, ratio: f32 }
impl Synth {
    fn busy(&self) -> bool { self.on || self.events.iter().any(|e| matches!(e.1, What::On { .. })) }
    /// Cycles for each sample, from bench/sound. Low notes need no table.
    fn each(&self) -> u64 { (match &self.wave { Wave::Plain(k) => { let low = octave(self.hz).is_none(); match k { 0 | 99 => if low { 26 } else { 60 }, 1 => 34, 2 => 38, 3 => 22, 4 => if low { 16 } else { 34 }, 5 => 115, 6 => 117, _ => 71 } } Wave::Sample { .. } => 38, Wave::Table { .. } => 34, Wave::Own { .. } => 12 }) + if self.pitch != 0 { 38 } else { 0 } + if self.vol.0 != self.vol.1 { 10 } else { 0 } }
    fn count(&self) -> i32 { match &self.wave { Wave::Plain(0) => 1, Wave::Plain(5..=7) => 2, Wave::Table { high, .. } => if *high > 1 { 4 } else { 2 }, _ => 0 } }
}
/// The square wave of a synthesizer that nobody gave a wave: it has no parameters.
const SQUARE: u32 = 99;
fn new_synth() -> u32 { let r = run(); let (p, env) = (r.take(32), signal(Kind::Env(Env::new(0., 0., 1., 0.)))); if p != 0 { r.studio.synths.insert(p, Synth { wave: Wave::Plain(SQUARE), params: [f32::NAN, 0., 0., 0.], mods: [0; 4], pitch: 0, loud: 0, transpose: 0., vol: (1., 1.), env, events: vec![], on: false, free: false, phase: 0., at: 0., hz: 440., vel: 1., serial: 0, asked: 0., noise: 0xace1, done: (0, 0), inst: 0, extra: 0., ratio: 1. }); } p }
fn hertz(note: f32) -> f32 { 440. * ((note - 69.) / 12.).exp2() }
/// Puts a note into the list of a synthesizer. `when` is a sample number, 0 for now.
fn queue(p: u32, hz: f32, note: f32, vel: f32, len: f32, when: u64) { let u = &mut run().studio; u.serial += 1; let n = u.serial; if let Some(s) = u.synths.get_mut(&p) { s.serial = n; s.asked = note; s.free = false; let k = s.events.partition_point(|e| e.0 <= when); s.events.insert(k, (when, What::On { hz, note, vel, len })) } }
fn release(p: u32, when: u64) { if let Some(s) = run().studio.synths.get_mut(&p) { if !s.on { s.events.clear(); return } let k = s.events.partition_point(|e| e.0 <= when); s.events.insert(k, (when, What::Off(0))) } }
/// Adds one block of a synthesizer. None if it is silent; else whether its two sides differ, and the cycles.
fn synth(p: u32, out: &mut Pair) -> Option<(bool, u64)> {
    let now = run().studio.now; let mut s = run().studio.synths.remove(&p)?; if !s.on && !s.events.first().is_some_and(|e| e.0 < now + N as u64) { run().studio.synths.insert(p, s); return None }
    let bend = run().studio.insts.get(&s.inst).map_or(0., |i| i.transpose + i.bend * i.range) + s.extra; let mut at = 0; let mut new = false; let mut cost = 0; let mut two = s.vol.0 != s.vol.1;
    loop {
        let next = s.events.first().map(|e| (e.0.saturating_sub(now) as usize).max(at)).filter(|n| *n < N); let to = next.unwrap_or(N);
        if s.on && to > at { cost += s.each() * (to - at) as u64; let mut kept = None; if let (true, false, true, Some(Signal { kind: Kind::Env(e), .. })) = (next.is_some(), new, matches!(s.events.first(), Some((_, What::Off(_)))), run().studio.signals.get_mut(&s.env)) { kept = Some(e.v) } two |= part(&mut s, p, at, to, bend, kept, out) } let Some(_) = next else { break }; at = to; let (_, what) = s.events.remove(0);
        let env = s.env; let with = [s.pitch, s.loud, s.mods[0], s.mods[1], s.mods[2], s.mods[3]];
        match what {
            What::On { hz, note, vel, len } => {
                if !s.on { s.phase = 0.; s.ratio = 1. } s.at = 0.; s.on = true; s.free = false; s.hz = hz; s.vel = vel; s.serial += 1 << 32; new = true; if let Some(Signal { kind: Kind::Env(e), .. }) = run().studio.signals.get_mut(&env) { e.room = N - at } noted(env, Some((note, vel, len)), at); for q in with { noted(q, Some((note, vel, len)), at) }
                if let Wave::Own { on, user, .. } = &s.wave { if *on != 0 { guest(*on, [*user, 0, 0, 0], &[note, vel, len]); } }
                s.events.retain(|e| !matches!(e.1, What::Off(n) if n != 0)); if len >= 0. { let t = now + at as u64 + (len * HZ) as u64; let k = s.events.partition_point(|e| e.0 <= t); s.events.insert(k, (t, What::Off(s.serial))) }
            }
            What::Off(n) => if s.on && !s.free && (n == 0 || n == s.serial) { s.free = true; noted(env, None, at); for q in with { noted(q, None, at) } if let Wave::Own { off, user, .. } = &s.wave { if *off != 0 { guest(*off, [*user, 0, 0, 0], &[]); } } },
        }
    }
    run().studio.synths.insert(p, s); Some((two, cost))
}
fn part(s: &mut Synth, me: u32, a: usize, b: usize, bend: f32, kept: Option<f32>, out: &mut Pair) -> bool { // `kept`: a note that ends or begins again in this block stays as loud as it was until then
    // The pitch goes in a straight line to where its modulator is at the end of the block. A square one, steps and an envelope jump there at once.
    let pitch = if s.pitch != 0 { let m = listen(s.pitch, a); let (k, v) = run().studio.signals.get(&s.pitch).and_then(|q| q.turn).unwrap_or((N, m[N - 1])); let (from, k, to) = (s.ratio, k.min(N), m[N - 1].exp2()); let slow = matches!(run().studio.signals.get(&s.pitch), Some(Signal { kind: Kind::Lfo(l), .. }) if matches!(l.kind, 1 | 4 | 5)); let mut q = [to; N]; if slow { for i in k.max(a)..N { q[i] = v.exp2() + (to - v.exp2()) * (i + 1 - k) as f32 / (N - k) as f32 } } if k > a { for i in a..k { q[i] = from + (v.exp2() - from) * (i + 1 - a) as f32 / (k - a) as f32 } } s.ratio = q[b - 1]; Some(q) } else { None }; let loud = if s.loud != 0 { Some(listen(s.loud, a)) } else { None }; let mods = s.mods.map(|m| if m != 0 { Some(listen(m, a)) } else { None });
    let base = s.hz * ((s.transpose + bend) / 12.).exp2(); let hz = |i: usize| pitch.as_ref().map_or(base, |m| base * m[i]); let set = |s: &Synth, k: usize, i: usize| if s.params[k].is_nan() { 0. } else { s.params[k] } + mods[k].as_ref().map_or(0., |m| m[i]);
    let mut own = [[0i32; N]; 2]; let mut two = false; let mut over = false;
    let width = if !s.params[0].is_nan() { s.params[0] } else if s.mods[0] != 0 { 0. } else { 0.5 };
    if let Wave::Own { two: t, render, set, user, .. } = s.wave { two = t; for k in 0..4 { if let (Some(m), true) = (&mods[k], set != 0) { guest(set, [user, k as u32 + 1, 0, 0], &[m[b - 1]]); } } let rate = |i: usize| hz(i) as f64 / HZ as f64 * 4294967296.; let n = b - a; bytes(LEFT, 0x800).fill(0); guest_args(render, [user, LEFT, if t { RIGHT } else { 0 }, n as u32], [rate(a) as u32, ((rate(b - 1) - rate(a)) / n as f64) as i32 as u32]); for i in a..b { let v = |q: u32| peek(q + 4 * (i - a) as u32) as i32; own[0][i] = v(LEFT); own[1][i] = v(if t { RIGHT } else { LEFT }) } }
    let Some(Signal { kind: Kind::Env(env), .. }) = run().studio.signals.get_mut(&s.env) else { return two }; let mut deep = octave(hz(a));
    for i in a..b {
        let f = hz(i); if i & 15 == 0 && pitch.is_some() { deep = octave(f) } let step = (f / HZ) as f64; let x = s.phase as f32; let hold;
        let v = match &s.wave {
            Wave::Plain(0 | SQUARE) => { let d = mods[0].as_ref().map_or(width.clamp(0., 1.), |m| (width + m[N - 1]).rem_euclid(1.)); saw(x + d, deep) - saw(x, deep) }
            Wave::Plain(1) => match deep { Some(k) => along(&waves().triangle[k], x), None => 1. - (4. * (x + 0.25).fract() - 2.).abs() },
            Wave::Plain(2) => (TAU * x).sin(), Wave::Plain(4) => saw(x, deep),
            Wave::Plain(3) => s.noise as i16 as f32 / 32768.,
            Wave::Plain(5) => (34. * (1. - x) * (4. * TAU * x).sin() * (TAU * x).cos()).clamp(-1., 1.) / 2., // bent, and cut off
            Wave::Plain(6) => { let t = x / f; ((TAU * x).sin() * 1.1 + 0.45 * (TAU * 700. * t).sin()).clamp(-1., 1.) / 2. } // only similar
            Wave::Plain(_) => { let t = x / f * HZ; let burst = |n: f32| { let k = (t / n) as i32; if k > 3 { 0. } else { (PI * t / n).sin().powi(2) * 0.5f32.powi(k) } }; (burst(70.5) + burst(27.)) / 2. } // two bursts in every turn
            Wave::Sample { clip, from, to } => { let mut c = clip.borrow_mut(); let n = c.length(); hold = *to > 0 && *to < n; if *to > *from && (!s.free || !hold) { while s.at >= *to as f64 { s.at -= (*to - *from) as f64 } } if s.at >= n as f64 { over = true; break } let v = c.between(s.at); s.at += (f / 261.6256) as f64 * c.speed(); if s.free && hold { let v = v * env.v.max(0.) * env.vel * s.vol.0; let l = loud.as_ref().map_or(1., |m| m[i]); out[2 * i] += v * l; out[2 * i + 1] += v * l; continue } v / 32768. }
            Wave::Table { clip, size, wide, high } => { let mut c = clip.borrow_mut(); let (px, py) = ((set(s, 0, i) + set(s, 1, i) * *wide as f32).clamp(0., (*wide - 1) as f32), (set(s, 2, i) + set(s, 3, i) * *high as f32).clamp(0., (*high - 1) as f32)); let mut cell = |cx: usize, cy: usize| { let q = x * *size as f32; let k = q as usize; let o = (cy.min(*high - 1) * *wide + cx.min(*wide - 1)) * *size; let (a, b) = (c.at(o + k % *size).0 as f32, c.at(o + (k + 1) % *size).0 as f32); a + (b - a) * q.fract() };
                let (cx, cy) = (px as usize, py as usize); let mut row = |y| { let a = cell(cx, y); if px.fract() > 0. { a + (cell(cx + 1, y) - a) * px.fract() } else { a } }; let a = row(cy); (if py.fract() > 0. { a + (row(cy + 1) - a) * py.fract() } else { a }) / 32768. }
            Wave::Own { .. } => own[0][i] as f32 / 8388608.,
        };
        let was = s.phase; s.phase += step; if let Wave::Plain(3) = s.wave { if (s.phase * 16.) as i64 != (was * 16.) as i64 { let n = s.noise; s.noise = n >> 1 | (n ^ n >> 2 ^ n >> 3 ^ n >> 5) << 15 } } if s.phase >= 1. { s.phase = s.phase.fract() }
        let e = (match kept { Some(v) => v * env.vel, None => env.next() }) * loud.as_ref().map_or(1., |m| m[i]) * 32768.; if env.stage == 0 { over = true; break } let w = if two { own[1][i] as f32 / 8388608. } else { v }; out[2 * i] += v * e * s.vol.0; out[2 * i + 1] += w * e * s.vol.1;
    }
    if over { s.on = false; env.stage = 0; env.v = 0.; run().sounds.calls.push((s.done.0, me, s.done.1)) } two
}
/// Six arguments: the last two lie on the stack.
fn guest_args(f: u32, a: [u32; 4], more: [u32; 2]) { crate::run::guest_more(f, a, more); }

// ---- Instruments, tracks and sequences
#[derive(Default)]
pub struct Inst { voices: Vec<(u32, f32, f32, f32)>, vol: (f32, f32), bend: f32, range: f32, transpose: f32 }
fn play(p: u32, hz: f32, note: f32, vel: f32, len: f32, when: u64) -> u32 {
    let u = &run().studio; let Some(i) = u.insts.get(&p) else { return 0 }; let fit = i.voices.iter().filter(|v| v.1 <= note && note <= v.2).filter_map(|v| u.synths.get(&v.0).map(|s| (v, s)));
    // First one that is silent, then the one that was let go first, then the one that began first.
    let Some((v, _)) = fit.min_by_key(|(_, s)| (if !s.busy() { 0 } else if s.free { 1 } else { 2 }, if s.busy() { s.serial & 0xffff_ffff } else { 0 })) else { return 0 }; let v = *v; if let Some(s) = run().studio.synths.get_mut(&v.0) { s.extra = v.3; s.inst = p } queue(v.0, hz, note, vel, len, when); v.0
}
#[derive(Clone, Copy)]
struct Note { step: u32, len: u32, note: f32, vel: f32 }
#[derive(Default)]
pub struct Track { inst: u32, notes: Vec<Note>, controls: Vec<u32>, muted: bool, most: u32 }
impl Track { fn len(&self) -> u32 { self.notes.iter().map(|n| n.step + n.len).max().unwrap_or(0) } }
#[derive(Default)]
pub struct Seq { tracks: Vec<u32>, tempo: f32, on: bool, at: f64, done: (u32, u32), span: (u32, u32), turns: u32 }
fn length(p: u32) -> u32 { let u = &run().studio; u.seqs.get(&p).map_or(0, |s| s.tracks.iter().filter_map(|t| u.tracks.get(t)).map(|t| t.len()).max().unwrap_or(0)) }
fn new_track() -> u32 { let r = run(); let p = r.take(32); if p != 0 { r.studio.tracks.insert(p, Track::default()); } p }
/// Plays the notes that begin in this block.
fn advance(p: u32) {
    let long = length(p) as f64; let now = run().studio.now; let mut at = 0f64;
    loop {
        let u = &mut run().studio; let Some(s) = u.seqs.get_mut(&p) else { return }; if !s.on { return } let per = (s.tempo.max(0.001) / HZ) as f64; let (from, mut to) = (s.at, s.at + (N as f64 - at) * per); let turn = s.span.1 > s.span.0 && from < s.span.1 as f64 && to >= s.span.1 as f64 && s.turns != 1; if turn { to = s.span.1 as f64 }
        let tempo = s.tempo.max(0.001); let tracks = s.tracks.clone();
        for t in tracks { let u = &mut run().studio; let Some(t) = u.tracks.get(&t) else { continue }; for c in &t.controls { if let Some(Signal { kind: Kind::Control { seq, .. }, .. }) = u.signals.get_mut(c) { *seq = (from, to) } } if t.muted { continue } let i = t.inst; let k = t.notes.partition_point(|n| (n.step as f64) < from - 1e-9); let begin: Vec<Note> = t.notes[k..].iter().take_while(|n| (n.step as f64) < to - 1e-9).copied().collect(); for n in begin { play(i, hertz(n.note), n.note, n.vel, n.len as f32 / tempo, now + (at + (n.step as f64 - from).max(0.) / per) as u64); } }
        let Some(s) = run().studio.seqs.get_mut(&p) else { return }; at += (to - from) / per; s.at = to; if turn { s.at = s.span.0 as f64; if s.turns > 1 { s.turns -= 1 } if at < N as f64 - 0.5 { continue } } else if to >= long { s.on = false; s.at = 0.; let d = s.done; run().sounds.calls.push((d.0, p, d.1)) } return
    }
}
/// Reads a MIDI file: one track for each of its own, and its first tempo.
fn midi(b: &[u8]) -> Option<(f32, Vec<(Track, Vec<(i32, Vec<(u32, f32, bool)>)>)>)> {
    let word = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?)); if b.get(..4)? != b"MThd" { return None } let per = word(10)? & 0xffff; let mut at = 8 + word(4)? as usize; let mut tempo = 0f32; let mut all = vec![];
    while let (Some(name), Some(n)) = (b.get(at..at + 4), word(at + 4)) {
        let d = b.get(at + 8..(at + 8 + n as usize).min(b.len()))?; at += 8 + n as usize; if name != b"MTrk" { continue } let mut t = Track::default(); let mut c: Vec<(i32, Vec<(u32, f32, bool)>)> = vec![]; let mut open: Vec<(u32, u8, u8, usize)> = vec![]; let (mut i, mut now, mut last) = (0, 0u32, 0u8);
        let many = |i: &mut usize| { let mut v = 0u32; while let Some(&c) = d.get(*i) { *i += 1; v = v << 7 | (c & 127) as u32; if c < 128 { break } } v };
        while i < d.len() {
            now += many(&mut i); let Some(&k) = d.get(i) else { break };
            if k == 0xff { let what = d.get(i + 1).copied(); i += 2; let n = many(&mut i) as usize; if what == Some(0x51) && n == 3 && i + 3 <= d.len() && tempo == 0. { let q = (d[i] as u32) << 16 | (d[i + 1] as u32) << 8 | d[i + 2] as u32; tempo = per as f32 * 1e6 / q.max(1) as f32 } i += n; if what == Some(0x2f) { break } continue }
            if k == 0xf0 || k == 0xf7 { i += 1; let n = many(&mut i) as usize; i += n; continue } if k & 128 != 0 { last = k; i += 1 } let n = if last >> 5 == 6 { 1 } else { 2 }; let (Some(&x), y) = (d.get(i), d.get(i + 1).copied().unwrap_or(0)) else { break }; i += n;
            match last >> 4 {
                8 | 9 => if last >> 4 == 9 && y > 0 { open.push((now, x, last & 15, t.notes.len())); t.most = t.most.max(open.len() as u32); t.notes.push(Note { step: now, len: 0, note: x as f32, vel: y as f32 / 127. }) } else if let Some(k) = open.iter().position(|o| o.1 == x && o.2 == last & 15) { let o = open.remove(k); t.notes[o.3].len = now - o.0 },
                11 => { let e = (now, y as f32 / 127., false); match c.iter_mut().find(|c| c.0 == x as i32) { Some(c) => c.1.push(e), None => c.push((x as i32, vec![e])) } } _ => {}
            }
        }
        all.push((t, c));
    }
    Some((if tempo > 0. { tempo } else { per as f32 * 2. }, all))
}

// ---- Effects
enum Doing { Own(u32), Two { kind: u32, hz: f32, res: f32, gain: f32, m: [u32; 2], z: [[f32; 4]; 2] }, One { p: f32, m: u32, y: [f32; 2] }, Crush { amount: f32, under: f32, depth: f32, down: f32, exact: bool, m: [u32; 4] }, Ring { hz: f32, m: u32, phase: f32 }, Delay { buf: Vec<[f32; 2]>, at: usize, back: f32 }, Drive { gain: f32, limit: f32, offset: f32, m: [u32; 2], was: (f32, f32) } }
pub struct Effect { doing: Doing, mix: f32, with: u32, user: u32, channel: u32 }
fn effect(doing: Doing) -> u32 { let r = run(); let p = r.take(32); if p != 0 { r.studio.effects.insert(p, Effect { doing, mix: 1., with: 0, user: 0, channel: 0 }); } p }
/// The usual filters with two poles, as in the Audio EQ Cookbook. The gain is in decibels.
fn filter(kind: u32, hz: f32, res: f32, gain: f32) -> [f32; 5] {
    let w = TAU * hz.clamp(1., 22000.) / HZ; let (c, s) = (w.cos(), w.sin()); let q = std::f32::consts::SQRT_2 / (1. - res.clamp(0., 0.99)); let g = 10f32.powf(gain / 40.); let q = if kind > 4 { std::f32::consts::FRAC_1_SQRT_2 } else { q }; let al = s / (2. * q); let r = 2. * g.sqrt() * al; let (u, d) = (g + 1., g - 1.);
    let (b, a) = match kind { 0 => ([(1. - c) / 2., 1. - c, (1. - c) / 2.], [1. + al, -2. * c, 1. - al]), 1 => ([(1. + c) / 2., -1. - c, (1. + c) / 2.], [1. + al, -2. * c, 1. - al]), 2 => ([al, 0., -al], [1. + al, -2. * c, 1. - al]), 3 => ([1., -2. * c, 1.], [1. + al, -2. * c, 1. - al]), 4 => ([1. + al * g, -2. * c, 1. - al * g], [1. + al / g, -2. * c, 1. - al / g]),
        5 => ([g * (u - d * c + r), 2. * g * (d - u * c), g * (u - d * c - r)], [u + d * c + r, -2. * (d + u * c), u + d * c - r]), _ => ([g * (u + d * c + r), -2. * g * (d + u * c), g * (u + d * c - r)], [u - d * c + r, 2. * (d - u * c), u - d * c - r]) };
    [b[0] / a[0], b[1] / a[0], b[2] / a[0], a[1] / a[0], a[2] / a[0]]
}
fn apply(p: u32, buf: &mut Pair, two: bool, on: bool) -> u64 {
    let moves = matches!(run().studio.effects.get(&p), Some(Effect { doing: Doing::Two { m, .. }, .. }) if m[0] | m[1] != 0); let hear = |m: u32| if m != 0 { Some(listen(m, 0)) } else { None }; let Some(e) = run().studio.effects.get(&p) else { return 0 }; let (mix, with) = (e.mix, e.with);
    if let Doing::Own(f) = e.doing {
        for i in 0..N { for (q, k) in [(LEFT, 0), (RIGHT, 1)] { poke(q + 4 * i as u32, (buf[2 * i + k] * 256.) as i32 as u32) } } if guest_more(f, [p, LEFT, if two { RIGHT } else { 0 }, N as u32], [on as u32, 0]) == 0 { return 256 }
        let with = hear(with); for i in 0..N { let m = with.as_ref().map_or(mix, |w| mix * w[i]); for (q, k) in [(LEFT, 0), (if two { RIGHT } else { LEFT }, 1)] { let o = &mut buf[2 * i + k]; *o += (peek(q + 4 * i as u32) as i32 as f32 / 256. - *o) * m } } return 256
    }
    let ms = match &e.doing { Doing::Two { m, .. } | Doing::Drive { m, .. } => [m[0], m[1], 0, 0], Doing::Crush { m, .. } => *m, Doing::One { m, .. } | Doing::Ring { m, .. } => [*m, 0, 0, 0], _ => [0; 4] }; let heard = ms.map(hear); let with = hear(with);
    let more = |k: usize, i: usize| heard[k].as_ref().map_or(0., |m| m[i]); let times = |k: usize, i: usize| heard[k].as_ref().map_or(1., |m| m[i]); let mut wet = *buf; let Some(e) = run().studio.effects.get_mut(&p) else { return 0 };
    match &mut e.doing {
        Doing::Two { kind, hz, res, gain, z, .. } => for part in 0..8 { let i = 32 * part; let k = filter(*kind, *hz + more(0, i) * HZ / 2., *res + more(1, i), *gain); for j in i..i + 32 { for c in 0..2 { let (x, z) = (wet[2 * j + c], &mut z[c]); let y = k[0] * x + k[1] * z[0] + k[2] * z[1] - k[3] * z[2] - k[4] * z[3]; *z = [x, z[0], if y.abs() < 1e-9 { 0. } else { y }, z[2]]; wet[2 * j + c] = y } } if heard[0].is_none() && heard[1].is_none() && part == 0 { continue } },
        Doing::One { p, y, .. } => for i in 0..N { let p = (*p + more(0, i)).clamp(-1., 1.); if p < 0. { for c in 0..2 { y[c] += (wet[2 * i + c] - y[c]) * (1. + p); wet[2 * i + c] = y[c] } } }, // above 0 the Simulator changes nothing
        Doing::Crush { amount, under, depth, down, exact, .. } => { let mut held = [0f32; 2]; let mut far = 0.; for i in 0..N {
            let bits = (1.0001 + 15. * (1. - (*amount * times(0, i)).clamp(0., 1.))).min(1. + 15. * (1. - (*depth + more(2, i)).clamp(0., 1.).powf(0.16))) as u32; far += (1. - (*under * times(1, i)).clamp(0., 1.)).min(1. - (*down + more(3, i)).clamp(0., 1.).powf(0.0299912));
            if i == 0 || far > 1.00001 { if i == 0 { far = 0. } else { far -= 1. } for c in 0..2 { let v = (wet[2 * i + c] * 256.) as i32; let u = if v < 0 { !v } else { v } as u32; let gone = if *exact { (32 - u.leading_zeros()).saturating_sub(bits) } else { 23u32.saturating_sub(bits) }; let u = (u >> gone << gone) as i32; held[c] = if v < 0 { !u } else { u } as f32 / 256. } } wet[2 * i] = held[0]; wet[2 * i + 1] = held[1] } }
        Doing::Ring { hz, phase, .. } => for i in 0..N { let k = (TAU * *phase).sin() / 2.; wet[2 * i] *= k; wet[2 * i + 1] *= k; *phase = (*phase + ((*hz + more(0, i) * HZ / 2.) / HZ * 65536.).floor() / 65536.).rem_euclid(1.) },
        Doing::Delay { buf, at, back } => if !buf.is_empty() { for o in wet.chunks_exact_mut(2) { let d = buf[*at]; buf[*at] = [o[0] + *back * d[0], o[1] + *back * d[1]]; *at = (*at + 1) % buf.len(); o[0] = d[0]; o[1] = d[1] } },
        Doing::Drive { gain, limit, offset, was, .. } => { let from = *was; *was = (*limit, *offset); for i in 0..N { let t = i as f32 / N as f32; let (l, o) = (from.0 + (*limit - from.0) * t + more(0, i), from.1 + (*offset - from.1) * t + more(1, i)); for c in 0..2 { wet[2 * i + c] = (wet[2 * i + c] * *gain).min((l + o) * 32768.).max((o - l) * 32768.) } } }
        Doing::Own(_) => {}
    }
    for i in 0..N { let m = with.as_ref().map_or(mix, |w| mix * w[i]); for c in 0..2 { let o = &mut buf[2 * i + c]; *o += (wet[2 * i + c] - *o) * m } } N as u64 * match &e.doing { Doing::Two { .. } => if moves { 92 } else { 58 }, Doing::One { .. } => 23, Doing::Crush { .. } => 36, Doing::Ring { .. } => 33, Doing::Delay { .. } => 73, _ => 22 }
}

// ---- Channels, and everything together
#[derive(Default)]
pub struct Channel { sources: Vec<u32>, effects: Vec<u32>, vol: f32, pan: f32, m: [u32; 2], levels: [u32; 2], added: bool, block: u64, out: Option<(Box<Pair>, bool)> }
pub struct Tap { line: u32, delay: f32, with: u32, flip: bool }
#[derive(Default)]
pub struct Studio { signals: BTreeMap<u32, Signal>, synths: BTreeMap<u32, Synth>, insts: BTreeMap<u32, Inst>, tracks: BTreeMap<u32, Track>, seqs: BTreeMap<u32, Seq>, effects: BTreeMap<u32, Effect>, channels: BTreeMap<u32, Channel>, callers: BTreeMap<u32, (u32, u32, bool)>, taps: BTreeMap<u32, Tap>, outs: BTreeMap<u32, u32>, pub rates: BTreeMap<u32, u32>, now: u64, block: u64, serial: u64 }
impl Studio {
    pub fn active(&self) -> bool { !self.callers.is_empty() || self.synths.values().any(|s| s.busy()) || self.seqs.values().any(|s| s.on) || self.effects.values().any(|e| e.channel != 0 && matches!(e.doing, Doing::Own(_) | Doing::Delay { .. })) }
    fn owned(&self, p: u32) -> bool { self.channels.values().any(|c| c.sources.contains(&p)) }
    fn main(&mut self) -> &mut Channel { self.channels.entry(MAIN).or_insert_with(|| Channel { vol: 1., added: true, ..Default::default() }) }
}
/// How the rate of a player changes in this block.
pub fn rate(p: u32) -> Option<Block> { run().studio.rates.get(&p).map(|m| listen(*m, 0)) }
/// Adds what one source plays. None: nothing. Else: whether left and right differ, and the cycles.
fn source(p: u32, out: &mut Pair) -> Option<(bool, u64)> {
    let r = run(); if r.sounds.has(p) { let m = rate(p); if !crate::sound::Sounds::feed(p) { return None } return run().sounds.mix(p, out, m.as_ref()) } let u = &r.studio; if u.synths.contains_key(&p) { return synth(p, out) }
    if let Some(i) = u.insts.get(&p) { let (vol, voices) = (i.vol, i.voices.clone()); let mut b = [0.; 2 * N]; let mut any = None; for v in voices { if let Some((_, c)) = synth(v.0, &mut b) { any = Some((true, any.map_or(0, |a: (bool, u64)| a.1) + c)) } } if let Some(a) = &mut any { a.1 += 54 * N as u64; for i in 0..N { out[2 * i] += b[2 * i] * vol.0; out[2 * i + 1] += b[2 * i + 1] * vol.1 } } return any }
    if let Some(&(f, user, two)) = u.callers.get(&p) { let (l, q) = (HEAP + 0x20_0000, HEAP + 0x20_0400); bytes(l, 0x800).fill(0); if guest(f, [user, l, q, N as u32], &[]) == 0 { return None } for i in 0..N { let v = |a: u32| unsafe { *((a + 2 * i as u32) as *const i16) } as f32; out[2 * i] += v(l); out[2 * i + 1] += v(if two { q } else { l }) } return Some((two, 10 * N as u64)) }
    if let Some(t) = u.taps.get(&p) { let (line, delay, with, flip) = (t.line, t.delay, t.with, t.flip as usize); let m = if with != 0 { Some(listen(with, 0)) } else { None }; if let Some(Effect { doing: Doing::Delay { buf, at, .. }, .. }) = run().studio.effects.get(&line) { let n = buf.len(); if n == 0 { return None } for i in 0..N { let d = (delay * (1. + m.as_ref().map_or(0., |m| m[i]))).clamp(1., n as f32); let x = (at + i + 2 * n) as f32 - d; let (k, f) = (x as usize, x.fract()); let (a, b) = (buf[k % n], buf[(k + 1) % n]); for c in 0..2 { out[2 * i + c] += a[c ^ flip] + (b[c ^ flip] - a[c ^ flip]) * f } } return Some((true, 32 * N as u64)) } return None }
    if let Some(&c) = u.outs.get(&p) { let k = channel(c); if let Some((b, two)) = run().studio.channels.get(&c).and_then(|c| c.out.as_ref()) { for (o, v) in out.iter_mut().zip(b.iter()) { *o += v } return Some((*two, k)) } } None
}
/// Makes this block of a channel, up to its own loudness, once.
fn channel(p: u32) -> u64 {
    let u = &mut run().studio; let now = u.block; let Some(c) = u.channels.get_mut(&p) else { return 0 }; if c.block == now { return 0 } c.block = now; c.out = None; let (mut sources, effects, levels) = (c.sources.clone(), c.effects.clone(), c.levels);
    if p == MAIN { let loose: Vec<u32> = u.callers.keys().chain(u.synths.iter().filter(|(_, s)| s.busy() && s.inst == 0).map(|s| s.0)).chain(u.insts.keys()).copied().chain(run().sounds.playing()).filter(|q| !u.owned(*q)).collect(); sources.extend(loose) }
    let mut b = Box::new([0.; 2 * N]); let (mut two, mut on, mut cost) = (false, false, 0); for q in sources { if let Some((t, k)) = source(q, &mut b) { two |= t; on = true; cost += k } }
    let level = |b: &Pair, s: u32| if s != 0 { let v = b.iter().fold(0f32, |a, v| a.max(v.abs())) / 32768.; if let Some(Signal { kind: Kind::Level(q), .. }) = run().studio.signals.get_mut(&s) { *q = v } listen(s, 0); }; level(&b, levels[0]); for e in &effects { cost += apply(*e, &mut b, two, on); on |= matches!(run().studio.effects.get(e), Some(Effect { doing: Doing::Delay { .. }, .. })) && b.iter().any(|v| v.abs() >= 1.) } level(&b, levels[1]);
    if on || !effects.is_empty() { if let Some(c) = run().studio.channels.get_mut(&p) { c.out = Some((b, two)) } } cost
}
/// The next 256 samples of everything, left and right in turn, and the cycles they take. `now`: the number of the first one.
pub fn block(now: u64) -> ([i32; 2 * N], u64) {
    let u = &mut run().studio; u.now = now; u.block += 1; u.main(); let playing: Vec<u32> = u.seqs.iter().filter(|s| s.1.on).map(|s| *s.0).collect(); for s in playing { advance(s) }
    let global: Vec<u32> = run().studio.signals.iter().filter(|s| matches!(&s.1.kind, Kind::Lfo(l) if l.global)).map(|s| *s.0).collect(); for s in global { listen(s, 0); }
    let mut mix = [0f32; 2 * N]; let mut cost = 0; let all: Vec<u32> = run().studio.channels.iter().filter(|c| c.1.added).map(|c| *c.0).collect();
    let mut any = false; for p in all { cost += channel(p); let Some(c) = run().studio.channels.get(&p) else { continue }; if c.out.is_none() { continue } cost += N as u64 * if any { 25 } else { 75 }; any = true; let (vol, pan, m) = (c.vol, c.pan, c.m); let ms = m.map(|m| if m != 0 { Some(listen(m, 0)) } else { None }); let Some((b, _)) = run().studio.channels.get(&p).and_then(|c| c.out.as_ref()) else { continue };
        for i in 0..N { let v = vol * ms[0].as_ref().map_or(1., |m| m[i]); let q = (pan + ms[1].as_ref().map_or(0., |m| m[i])).clamp(-1., 1.); mix[2 * i] += b[2 * i] * v * (1. - q).min(1.); mix[2 * i + 1] += b[2 * i + 1] * v * (1. + q).min(1.) } }
    (mix.map(|v| v as i32), cost)
}
pub fn add_caller(f: u32, user: u32, two: bool) -> u32 { let r = run(); let p = r.take(32); if p != 0 { r.studio.callers.insert(p, (f, user, two)); } p }

// ---- What the program can call
pub fn call(t: u32, e: u32, arg: &dyn Fn(u32) -> u32, float: &dyn Fn(usize) -> f32) -> Option<(u32, Option<f32>)> {
    let r = run(); r.plays(); let was = r.active(); let v = act(t, e, arg, float); let r = run(); if !was && r.active() { r.sound_starts() } r.cost(100); v
}
fn act(t: u32, e: u32, arg: &dyn Fn(u32) -> u32, float: &dyn Fn(usize) -> f32) -> Option<(u32, Option<f32>)> {
    let r = run(); let u = &mut r.studio; let (p, q) = (arg(0), arg(1)); let n = q as i32; let mut v = 0u32; let mut f = None;
    let free = |p: u32| { run().realloc(p, 0); }; let two = |at: [u32; 2], v: (f32, f32)| for (q, v) in at.into_iter().zip([v.0, v.1]) { if q != 0 { poke(q, v.to_bits()) } };
    match t {
        5 => match e {
            15 => { u.main(); v = MAIN } 16 => if let Some(c) = u.channels.get_mut(&p) { v = !c.added as u32; c.added = true }, 17 => if let Some(c) = u.channels.get_mut(&p) { v = (c.added && p != MAIN) as u32; if p != MAIN { c.added = false } },
            19 => for q in [p, q] { if q != 0 { poke(q, 0) } }, 20 => {} 21 => { v = u.callers.remove(&p).is_some() as u32; for c in u.channels.values_mut() { let n = c.sources.len(); c.sources.retain(|s| *s != p); v |= (c.sources.len() < n) as u32 } } 23 => v = r.why(""), _ => return None,
        },
        10 => {
            if e == 0 { v = run().take(32); if v != 0 { u.channels.insert(v, Channel { vol: 1., ..Default::default() }); } return Some((v, None)) }
            if e == 2 && u.owned(q) || e == 5 && u.effects.get(&q).is_none_or(|e| e.channel != 0) { return Some((0, None)) } let made = match e { 4 => add_caller(q, arg(2), arg(3) != 0), 14 | 15 => signal(Kind::Level(0.)), 16 => run().take(32), _ => 0 }; u.main(); let Some(c) = u.channels.get_mut(&p) else { return Some((0, None)) };
            match e {
                1 => if p != MAIN { let c = u.channels.remove(&p); for q in c.iter().flat_map(|c| &c.effects) { if let Some(e) = u.effects.get_mut(q) { e.channel = 0 } } free(p) }, 2 => { c.sources.push(q); v = 1 } 3 => { let n = c.sources.len(); c.sources.retain(|s| *s != q); v = (c.sources.len() < n) as u32 } 4 => { c.sources.push(made); v = made }
                5 => { c.effects.push(q); if let Some(e) = u.effects.get_mut(&q) { e.channel = p } v = 1 } 6 => { let n = c.effects.len(); c.effects.retain(|s| *s != q); v = (c.effects.len() < n) as u32; if let (1, Some(e)) = (v, u.effects.get_mut(&q)) { e.channel = 0 } }
                7 => c.vol = float(0), 8 => f = Some(c.vol), 9 => c.m[0] = q, 10 => v = c.m[0], 11 => c.pan = float(0), 12 => c.m[1] = q, 13 => v = c.m[1], 14 | 15 => { let s = &mut c.levels[e as usize - 14]; if *s == 0 { *s = made } else { u.signals.remove(&made); free(made) } v = *s } 16 => { u.outs.insert(made, p); v = made } _ => return None,
            }
        }
        14 => {
            if e == 0 { return Some((new_synth(), None)) } let clip = if matches!(e, 4 | 26) { r.sounds.clip(q) } else { None }; if e == 28 { return Some((copy(p), None)) } let Some(s) = u.synths.get_mut(&p) else { return Some((0, None)) }; let when = q as u64; let env = s.env;
            match e {
                1 => { if let Some(s) = u.synths.remove(&p) { u.signals.remove(&s.env); free(s.env); if let Wave::Own { end, user, .. } = s.wave { if end != 0 { guest(end, [user, 0, 0, 0], &[]); } } } forget(p); free(p) } 2 => s.wave = Wave::Plain(q), 3 | 27 => s.wave = Wave::Own { two: q != 0, render: arg(2), on: arg(3), off: arg(4), set: arg(5), end: arg(6), copy: if e == 27 { arg(7) } else { 0 }, user: arg(if e == 27 { 8 } else { 7 }) },
                4 => if let Some(clip) = clip { let (from, mut to) = (arg(2) as usize, arg(3) as usize); if to == 0 && from > 0 { to = clip.borrow().length() } s.wave = Wave::Sample { clip, from, to } }, 9 => s.transpose = float(0), 10 => s.pitch = q, 11 => v = s.pitch, 12 => s.loud = q, 13 => v = s.loud, 14 => v = s.count() as u32,
                15 => { v = match s.wave { Wave::Own { set, user, .. } => if set != 0 { guest(set, [user, q, 0, 0], &[float(0)]) } else { 0 }, _ => (n > 0 && n <= s.count()) as u32 }; if v != 0 && n > 0 && n < 5 { if let Some(s) = run().studio.synths.get_mut(&p) { s.params[n as usize - 1] = float(0); } } } 16 => if n > 0 && n < 5 { s.mods[n as usize - 1] = arg(2) }, 17 => if n > 0 && n < 5 { v = s.mods[n as usize - 1] },
                18 => { let hz = float(0).max(0.01); queue(p, hz, 69. + 12. * (hz / 440.).log2(), float(1), float(2), when) } 19 => queue(p, hertz(float(0)), float(0), float(1), float(2), when), 20 => release(p, when), 21 => { s.on = false; s.events.clear(); if let Some(Signal { kind: Kind::Env(e), .. }) = u.signals.get_mut(&env) { e.stage = 0; e.v = 0. } }
                22 => s.vol = (float(0), float(1)), 23 => two([q, arg(2)], s.vol), 24 => v = s.busy() as u32, 25 => v = env, 26 => if let Some(clip) = clip { let (size, wide, high) = (1usize << arg(2).min(16), arg(3) as usize, arg(4) as usize); if wide > 0 && high > 0 && size * wide * high <= clip.borrow().length() { s.wave = Wave::Table { clip, size, wide, high }; s.params = [0.; 4]; v = 1 } },
                5..=8 | 29 => if let Some(Signal { kind: Kind::Env(k), .. }) = u.signals.get_mut(&env) { let x = float(0); match e { 5 => k.a = x, 6 => k.d = x, 7 => k.s = x, 8 => k.r = x, _ => *k = Env { stage: k.stage, t: k.t, v: k.v, from: k.from, vel: k.vel, ..Env::new(0., 0., 1., 0.) } } }, _ => return None,
            }
        }
        15 => {
            if e == 0 { v = run().take(32); if v != 0 { u.seqs.insert(v, Seq { tempo: 16., ..Default::default() }); } return Some((v, None)) } let long = length(p);
            if e == 2 { let name = text(q).trim_start_matches('/').to_string(); let Some(b) = r.kept.get(&name).or_else(|| r.given.get(&name)).cloned().or_else(|| r.given.get(&format!("{name}.mid")).cloned()) else { return Some((0, None)) }; r.cost(200_000 + 100 * b.len() as u64); let Some((tempo, all)) = midi(&b) else { return Some((0, None)) }; let mut made = vec![];
                for (mut t, c) in all { t.controls = c.into_iter().map(|(number, events)| signal(Kind::Control { events, number, seq: (0., 0.) })).collect(); let q = new_track(); run().studio.tracks.insert(q, t); made.push(q) } if let Some(s) = run().studio.seqs.get_mut(&p) { s.tempo = tempo; s.tracks = made } return Some((1, None)) }
            let made = if e == 9 { new_track() } else { 0 }; let Some(s) = run().studio.seqs.get_mut(&p) else { return Some((0, None)) }; let tempo = s.tempo.max(0.001);
            match e {
                1 => { u.seqs.remove(&p); free(p) } 3 => v = (s.at / tempo as f64 * HZ as f64) as u32, 4 => s.at = q as f64 * tempo as f64 / HZ as f64, 5 => { s.span = (q, arg(2)); let n = arg(3); s.turns = if n == 0 { 0 } else { n + 1 } } 6 => v = s.tempo as u32, 7 => s.tempo = float(0), 8 => v = s.tracks.len() as u32, 9 => { s.tracks.push(made); v = made } 10 => v = s.tracks.get(q as usize).copied().unwrap_or(0),
                11 => { let k = arg(2) as usize; if k < 1000 { while s.tracks.len() <= k { s.tracks.push(0) } s.tracks[k] = q } } 12 => quiet(p), 13 => v = s.on as u32, 14 => v = long, 15 => { s.on = true; s.done = (q, arg(2)); if s.at >= long as f64 { s.at = 0. } } 16 => { let (on, d) = (s.on, s.done); s.on = false; if on { r.sounds.calls.push((d.0, p, d.1)) } quiet(p) }
                17 => { v = s.at as u32; if q != 0 { poke(q, (s.at.fract() / tempo as f64 * HZ as f64) as u32) } } 18 => s.at = q as f64 + arg(2) as i32 as f64 * tempo as f64 / HZ as f64 + if arg(3) == 0 && arg(2) == 0 { 1e-6 } else { 0. }, 19 => f = Some(s.tempo), _ => return None,
            }
        }
        21 => {
            if e == 0 { return Some((new_track(), None)) } let made = if e == 16 && arg(2) != 0 { signal(Kind::Control { events: vec![], number: n, seq: (0., 0.) }) } else { 0 }; let busy = |i: u32| run().studio.insts.get(&i).map_or(0, |i| i.voices.iter().filter(|v| run().studio.synths.get(&v.0).is_some_and(|s| s.on)).count() as u32); let Some(k) = u.tracks.get_mut(&p) else { return Some((0, None)) };
            match e {
                1 => { u.tracks.remove(&p); free(p) } 2 => k.inst = q, 3 => v = k.inst, 4 => { let at = k.notes.partition_point(|n| n.step <= q); k.notes.insert(at, Note { step: q, len: arg(2), note: float(0), vel: float(1) }) } 5 => if let Some(i) = k.notes.iter().position(|n| n.step == q && n.note == float(0)) { k.notes.remove(i); }, 6 => k.notes.clear(), 7 => v = k.controls.len() as u32, 8 => v = k.controls.get(q as usize).copied().unwrap_or(0), 9 => k.controls.clear(), 10 => v = k.most, 11 => v = busy(k.inst), 12 => k.muted = q != 0, 13 => v = k.len(), 14 => v = k.notes.partition_point(|n| n.step < q) as u32,
                15 => if let Some(n) = k.notes.get(q as usize) { v = 1; for (q, x) in [(arg(2), n.step), (arg(3), n.len), (arg(4), n.note.to_bits()), (arg(5), n.vel.to_bits())] { if q != 0 { poke(q, x) } } }, 16 => { let old = k.controls.iter().copied().find(|c| matches!(u.signals.get(c), Some(Signal { kind: Kind::Control { number, .. }, .. }) if *number == n)); v = match old { Some(c) => { if made != 0 { u.signals.remove(&made); free(made) } c } None => { if made != 0 { k.controls.push(made) } made } } } _ => return None,
            }
        }
        22 => {
            if e == 0 { v = run().take(32); if v != 0 { u.insts.insert(v, Inst { vol: (1., 1.), range: 12., ..Default::default() }); } return Some((v, None)) } let taken = e == 2 && (u.owned(q) || u.synths.get(&q).is_none_or(|s| s.inst != 0)); let Some(i) = u.insts.get_mut(&p) else { return Some((0, None)) }; let voices: Vec<u32> = i.voices.iter().map(|v| v.0).collect();
            match e {
                1 => { u.insts.remove(&p); for v in voices { if let Some(s) = u.synths.get_mut(&v) { s.inst = 0; s.on = false; s.events.clear() } } forget(p); free(p) } 2 => if !taken { i.voices.push((q, float(0), float(1), float(2))); v = 1; if let Some(s) = u.synths.get_mut(&q) { s.inst = p } }, 3 => { let hz = float(0).max(0.01); v = play(p, hz, 69. + 12. * (hz / 440.).log2(), float(1), float(2), q as u64) } 4 => v = play(p, hertz(float(0)), float(0), float(1), float(2), q as u64),
                5 => i.bend = float(0), 6 => i.range = float(0), 7 => i.transpose = float(0), 8 => for v in voices { if u.synths.get(&v).is_some_and(|s| s.asked == float(0) && s.busy() && !s.free) { release(v, q as u64) } }, 9 => for v in voices { release(v, q as u64) }, 10 => i.vol = (float(0), float(1)), 11 => two([q, arg(2)], i.vol), 12 => v = voices.iter().filter(|v| u.synths.get(v).is_some_and(|s| s.on)).count() as u32, _ => return None,
            }
        }
        19 => { // what synthesizers, instruments and other sources have in common
            if let Some(s) = u.synths.get_mut(&p) { match e { 0 => s.vol = (float(0), float(1)), 1 => two([q, arg(2)], s.vol), 2 => v = s.busy() as u32, 3 => s.done = (q, arg(2)), _ => return None } } else if let Some(i) = u.insts.get_mut(&p) { match e { 0 => i.vol = (float(0), float(1)), 1 => two([q, arg(2)], i.vol), 2 => v = i.voices.iter().any(|v| u.synths.get(&v.0).is_some_and(|s| s.busy())) as u32, _ => return None } } else { return None }
        }
        17 | 18 | 20 | 24 => return signals(t, e, arg, float),
        16 | 27..=32 => return effects(t, e, arg, float),
        _ => return None,
    }
    Some((v, f))
}
/// Nothing holds this source any more.
fn forget(p: u32) { let u = &mut run().studio; for c in u.channels.values_mut() { c.sources.retain(|s| *s != p) } for i in u.insts.values_mut() { i.voices.retain(|v| v.0 != p) } }
/// Lets go of every note of a sequence.
fn quiet(p: u32) { let u = &run().studio; let all: Vec<u32> = u.seqs.get(&p).iter().flat_map(|s| &s.tracks).filter_map(|t| u.tracks.get(t)).filter_map(|t| u.insts.get(&t.inst)).flat_map(|i| i.voices.iter().map(|v| v.0)).collect(); for v in all { release(v, 0) } }
fn copy(p: u32) -> u32 {
    let q = new_synth(); let u = &mut run().studio; let (Some(old), Some(new)) = (u.synths.get(&p).cloned(), u.synths.get(&q)) else { return 0 }; let env = new.env; let mut s = Synth { env, events: vec![], on: false, free: false, inst: 0, extra: 0., done: (0, 0), ..old.clone() };
    if let Some(Signal { kind: Kind::Env(e), .. }) = u.signals.get(&old.env).cloned() { if let Some(n) = u.signals.get_mut(&env) { n.kind = Kind::Env(Env { stage: 0, t: 0., v: 0., ..e }) } } if let Wave::Own { copy, user, .. } = &mut s.wave { if *copy != 0 { *user = guest(*copy, [*user, 0, 0, 0], &[]) } } run().studio.synths.insert(q, s); q
}
fn signals(t: u32, e: u32, arg: &dyn Fn(u32) -> u32, float: &dyn Fn(usize) -> f32) -> Option<(u32, Option<f32>)> {
    let (p, q) = (arg(0), arg(1)); let x = float(0); let mut v = 0; let mut f = None;
    if e == 0 { let mut l = Lfo { kind: p, rate: 1., phase: 0., start: 0., center: 0., depth: 1., steps: vec![], step: 0, func: (0, 0), smooth: false, wait: 0., ramp: 0., again: false, global: false, age: 0., dice: 1, held: 0. }; if t == 17 { l.roll() } return Some((signal(match t { 17 => Kind::Lfo(l), 18 => Kind::Env(Env::new(x, float(1), float(2), float(3))), 20 => Kind::Control { events: vec![], number: 0, seq: (0., 0.) }, _ => Kind::Own { step: p, on: q, off: arg(2), end: arg(3), user: arg(4) } }), None)) }
    if t == 24 && e == 5 { return Some((signal(Kind::Follow(p)), None)) } let u = &mut run().studio;
    if e == 1 { if let Some(s) = u.signals.remove(&p) { if let Kind::Own { end, user, .. } = s.kind { if end != 0 { guest(end, [user, 0, 0, 0], &[]); } } run().realloc(p, 0); } return Some((0, None)) }
    let Some(s) = u.signals.get_mut(&p) else { return Some((0, None)) }; if t == 24 { match e { 2 => f = Some(s.value), 3 => s.scale = x, 4 => s.offset = x, _ => return None } return Some((v, f)) } if t == 17 && e == 11 || t == 18 && e == 8 { return Some((0, Some(s.value))) }
    match &mut s.kind {
        Kind::Lfo(l) if t == 17 => match e { 2 => l.kind = q, 3 => l.rate = x, 4 => l.phase = x.rem_euclid(1.) as f64, 5 => l.center = x, 6 => l.depth = x, 7 => { l.kind = 6; l.step = 0; l.steps = (0..q.min(4096)).map(|i| f32::from_bits(peek(arg(2) + 4 * i))).collect() } 8 => { l.kind = 7; l.func = (q, arg(2)); l.smooth = arg(3) != 0 } 9 => { l.wait = x; l.ramp = float(1) } 10 => l.again = q != 0, 12 => l.global = q != 0, 13 => l.start = x.rem_euclid(1.), 14 => { l.dice = q as u16; l.roll() } _ => return None },
        Kind::Env(k) if t == 18 => match e { 2 => k.a = x, 3 => k.d = x, 4 => k.s = x, 5 => k.r = x, 6 => k.legato = q != 0, 7 => k.afresh = q != 0, 9 => k.curve = x.clamp(0., 1.), 10 => k.sens = x, 11 => {} /* the Simulator plays the same with it */ _ => return None },
        Kind::Control { events, number, .. } if t == 20 => match e { 2 => events.clear(), 3 => { let at = events.partition_point(|e| e.0 < q); if events.get(at).is_some_and(|e| e.0 == q) { events.remove(at); } events.insert(at, (q, x, arg(2) != 0)) } 4 => events.retain(|e| e.0 != q), 5 => v = *number as u32, _ => return None },
        _ => {}
    }
    Some((v, f))
}
fn effects(t: u32, e: u32, arg: &dyn Fn(u32) -> u32, float: &dyn Fn(usize) -> f32) -> Option<(u32, Option<f32>)> {
    let (p, q) = (arg(0), arg(1)); let x = float(0); let mut v = 0;
    if e == 0 { return Some((match t { 16 => { let k = effect(Doing::Own(p)); if let Some(e) = run().studio.effects.get_mut(&k) { e.user = q } k } 27 => effect(Doing::Two { kind: 0, hz: 1000., res: 0., gain: 0., m: [0; 2], z: [[0.; 4]; 2] }), 28 => effect(Doing::One { p: 0., m: 0, y: [0.; 2] }), 29 => effect(Doing::Crush { amount: 0., under: 0., depth: 0., down: 0., exact: false, m: [0; 4] }), 30 => effect(Doing::Ring { hz: 440., m: 0, phase: 0. }), 31 => effect(Doing::Delay { buf: vec![[0.; 2]; p.min(1 << 22) as usize], at: 0, back: 0. }), _ => effect(Doing::Drive { gain: 1., limit: 1., offset: 0., m: [0; 2], was: (1., 0.) }) }, None)) }
    if t == 31 && e >= 4 { if e == 4 { let r = run(); v = run().take(32); if v != 0 { r.studio.taps.insert(v, Tap { line: p, delay: q as f32, with: 0, flip: false }); } } else if e == 5 { run().studio.taps.remove(&p); forget(p); run().realloc(p, 0); } else if let Some(k) = run().studio.taps.get_mut(&p) { match e { 6 => k.delay = q as f32, 7 => k.with = q, 8 => v = k.with, 9 => k.flip = q != 0, _ => return None } } return Some((v, None)) }
    let u = &mut run().studio; if e == 1 { if u.effects.remove(&p).is_some() { for c in u.channels.values_mut() { c.effects.retain(|e| *e != p) } run().realloc(p, 0); } return Some((0, None)) } let Some(k) = u.effects.get_mut(&p) else { return Some((0, None)) };
    if t == 16 { match e { 2 => k.mix = x, 3 => k.with = q, 4 => v = k.with, 5 => k.user = q, 6 => v = k.user, _ => return None } return Some((v, None)) }
    match &mut k.doing {
        Doing::Two { kind, hz, res, gain, m, .. } if t == 27 => match e { 2 => *kind = q, 3 => *hz = x, 4 => m[0] = q, 5 => v = m[0], 6 => *gain = x, 7 => *res = x, 8 => m[1] = q, 9 => v = m[1], _ => return None },
        Doing::One { p, m, .. } if t == 28 => match e { 2 => *p = x, 3 => *m = q, 4 => v = *m, _ => return None }, Doing::Ring { hz, m, .. } if t == 30 => match e { 2 => *hz = x, 3 => *m = q, 4 => v = *m, _ => return None },
        Doing::Crush { amount, under, depth, down, exact, m } if t == 29 => match e { 2 => *amount = x, 3 => m[0] = q, 4 => v = m[0], 5 => *under = x, 6 => m[1] = q, 7 => v = m[1], 8 => *exact = q != 0, 9 => *depth = x, 10 => m[2] = q, 11 => v = m[2], 12 => *down = x, 13 => m[3] = q, 14 => v = m[3], _ => return None },
        Doing::Delay { buf, at, back } if t == 31 => match e { 2 => { *buf = vec![[0.; 2]; q.min(1 << 22) as usize]; *at = 0 } 3 => *back = x, _ => return None },
        Doing::Drive { gain, limit, offset, m, .. } if t == 32 => match e { 2 => *gain = x, 3 => *limit = x, 4 => m[0] = q, 5 => v = m[0], 6 => *offset = x, 7 => m[1] = q, 8 => v = m[1], _ => return None }, _ => {}
    }
    Some((v, None))
}
