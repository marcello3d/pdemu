//! Runs a translated program: keeps the caches and the clock, and stands in for the Playdate's system.
use crate::{draw::{boxed, Bits}, layout::*, picture::SCREEN, text::*, translate::*};
use std::collections::{BTreeMap, HashMap, HashSet};

#[link(wasm_import_module = "page")]
extern "C" {
    /// Calls a function of the program and returns the cycles.
    fn enter(f: u32, a: u32, b: u32, c: u32, d: u32) -> i32;
    /// Makes this module part of the program.
    fn compile(at: *const u8, len: usize);
    /// Something to read: 0 what the program says, 1 why it stopped (this does not come back).
    fn say(kind: u32, at: *const u8, len: usize);
}
pub struct File { name: String, data: Vec<u8>, at: usize, writing: bool }
#[derive(Default)]
pub struct Run {
    total: u64, system: u64, /* the part of it that the system took: that was measured as it is, so it is not multiplied by `pace` */ rest: f64, // cycles so far, and microseconds spent waiting for the next picture
    dice: u32, free_at: u64, mark: u64, owed: u64, last_word: u32,
    pub spent: [f64; 6], // cycles: waiting for code, data, writes; calls of the system; pictures; sound in all
    zero: f64, heard: f64, sounding: bool, pub update: (u32, u32), serial: u32, pub studio: crate::synth::Studio,
    pub held: u32, pub down: u32, pub up: u32, pub crank: f32, pub crank_was: f32, pub docked: bool, pub strict: bool, pub even: f64, pub pace: f64, pub rate: f64, missing: HashSet<u32>, pub sprites: crate::sprite::Sprites, pub sounds: crate::sound::Sounds, asked: bool, pub view: crate::system::View, shaken: Vec<u8>, pub maps: BTreeMap<u32, crate::system::Map>, pub videos: BTreeMap<u32, crate::system::Video>, pub wrong: String, pub presses: (u32, u32), pub args: String, pub facts: u32, pub ends: u32, pub tilt: bool, pub quiet: bool, pub whole: f64, pub asap: bool, last: f64,
    pub kept: BTreeMap<String, Vec<u8>>, pub given: BTreeMap<String, Vec<u8>>, files: Vec<Option<File>>, pub changed: bool,
    pub sound: Vec<i16>, pub blocks: BTreeMap<u32, u32>, heap: u32, pub items: Vec<Item>, pub epoch: f64, pub frames: u32,
    image: Vec<u8>, guesses: u32, costs: usize, api: u32, pub sets: Vec<crate::picture::Set>, pub usual: u32, whys: BTreeMap<String, u32>, pub glyphs: BTreeMap<u32, u32>, pub patterns: BTreeMap<[u8; 16], u32>, there: HashMap<u32, u64>, maybe: Vec<u32>, pub made: Vec<u8>, pub functions: usize,
}
pub struct Item { pub title: String, pub value: i32, call: u32, pub user: u32, pub kind: u32, pub options: Vec<String>, gone: bool }
static mut RUN: Option<Run> = None;
/// There is one program and one thread.
#[allow(static_mut_refs)]
pub fn run() -> &'static mut Run { unsafe { RUN.get_or_insert_with(|| Run { dice: 1, pace: 1., rate: 30., heap: HEAP + 0x40_0000, docked: true, epoch: 820_000_000., whole: 33.3, wrong: "No such file".into(), ..Default::default() }) } }

pub fn peek(a: u32) -> u32 { unsafe { (a as *const u32).read_unaligned() } }
pub fn poke(a: u32, v: u32) { unsafe { (a as *mut u32).write_unaligned(v) } }
pub fn bytes(a: u32, n: u32) -> &'static mut [u8] { unsafe { std::slice::from_raw_parts_mut(a as *mut u8, n as usize) } }
pub fn text(a: u32) -> String { if a == 0 { return String::new() } let mut n = 0; while unsafe { *((a + n) as *const u8) } != 0 { n += 1 } String::from_utf8_lossy(bytes(a, n)).into_owned() }
fn tell(s: &str) { unsafe { say(0, s.as_ptr(), s.len()) } }
pub fn stop(s: &str) -> ! { unsafe { say(1, s.as_ptr(), s.len()) } core::arch::wasm32::unreachable() }

// ---- The slow memory does one thing at a time. The first word of a line comes after a while, the others follow, and the next line has to wait until all
// are here. What is written waits in a queue and goes out whenever nothing is read; it only holds up the program when the queue is full.
// The numbers come from a real Playdate, see ../bench.
const FIRST: u64 = 130; const NEXT: u64 = 20; const LINE_CODE: u64 = 270; const LINE_DATA: u64 = 250; const WORD: u64 = 30; const QUEUE: u64 = 64 * WORD;
pub const MHZ: f64 = 164.5; // 168, but the system takes a little for itself
impl Run {
    fn roll(&mut self) -> u32 { let d = &mut self.dice; *d ^= *d << 13; *d ^= *d >> 17; *d ^= *d << 5; *d }
    fn drain(&mut self, now: u64) { let from = self.mark.max(self.free_at); if now > from { self.owed = self.owed.saturating_sub(now - from) } self.mark = self.mark.max(now); }
    fn line(&mut self, now: u64, whole: u64) -> u64 { self.drain(now); let at = now.max(self.free_at) + if self.owed > 0 { WORD / 2 } else { 0 }; self.free_at = at + whole; at + FIRST - now }
    pub fn start_over(&mut self, t: f64) { self.zero = t; self.heard = t }
    /// Something the system does takes so many cycles.
    pub fn cost(&mut self, n: u64) { self.total += n; self.system += n; self.spent[3] += n as f64 }
    pub fn cycles(&self) -> f64 { self.total as f64 }
    pub fn micros(&self) -> f64 { if self.even > 0. { return self.even } if self.pace == 0. { return self.rest } ((self.total - self.system) as f64 * self.pace + self.system as f64) / MHZ + self.rest }
}
#[no_mangle] extern "C" fn miss_i(line: u32, words: u32, cy: i32) -> i32 {
    let r = run(); let w = r.roll() >> 7 & 1; poke(ITAG + (line & 63) * 8 + w * 4, line);
    let k = r.line(r.total + cy as u64, LINE_CODE) + NEXT * (words as u64 - 1).min(7); r.spent[0] += k as f64; cy + k as i32
}
#[no_mangle] extern "C" fn miss_d(line: u32, cy: i32) -> i32 {
    let r = run(); let w = r.roll() >> 7 & 3; poke(DTAG + (line & 31) * 16 + w * 4, line); let k = r.line(r.total + cy as u64, LINE_DATA); r.spent[1] += k as f64; cy + k as i32
}
#[no_mangle] extern "C" fn wrote(at: u32, n: u32, cy: i32) -> i32 {
    let r = run(); let mut cy = cy;
    for i in 0..n {
        let word = (at >> 2) + i; if word == r.last_word { continue } r.last_word = word; let now = r.total + cy as u64; r.drain(now); r.owed += WORD;
        if r.owed > QUEUE { let to = now.max(r.free_at) + r.owed - QUEUE; let k = to - now; r.owed = QUEUE; r.mark = to; r.spent[2] += k as f64; cy += k as i32 }
    }
    cy
}
/// The program calls something that nobody saw before it ran.
#[no_mangle] extern "C" fn absent(f: u32, cy: i32) -> i32 {
    let r = run(); let f = f & !1; if f.wrapping_sub(AT) as usize >= r.image.len() { stop(&format!("it jumps to {f:08x}, where there is no program")) }
    let p = Program { img: &r.image, base: AT }; let old = r.there.clone(); let made = translate(&p, &[f], &[], &old, &mut r.guesses, r.costs, r.api, false); r.there = made.odd; tell(&format!("~ {f:08x} {} {}", made.list.len(), r.maybe.contains(&f)));
    bytes(COSTS + r.costs as u32, made.costs.len() as u32).copy_from_slice(&made.costs); r.costs += made.costs.len(); r.functions += made.functions; unsafe { compile(made.wasm.as_ptr(), made.wasm.len()) } cy
}
/// Calls a function of the program from within the system. It may call the system again, so what `run()` holds can be different afterwards.
pub fn guest(f: u32, a: [u32; 4], floats: &[f32]) -> u32 { for (i, v) in floats.iter().enumerate() { poke(COSTS_END + 96 + 4 * i as u32, v.to_bits()) } let k = unsafe { enter(f, a[0], a[1], a[2], a[3]) }; run().total += k as u64; peek(COSTS_END) }
/// The same with six arguments.
pub fn guest_more(f: u32, a: [u32; 4], more: [u32; 2]) -> u32 { for i in 0..2 { poke(COSTS_END + 136 + 4 * i as u32, more[i]) } guest(f, a, &[]) }
impl Run {
    fn call(&mut self, f: u32, a: u32, b: u32, c: u32, d: u32) -> u32 { let k = unsafe { enter(f, a, b, c, d) }; self.total += k as u64; peek(COSTS_END) }
    /// Puts the program into memory and translates it. `relocs`: where in it addresses stand.
    pub fn load(&mut self, img: &[u8], size: u32, relocs: &[u32], entry: u32) {
        if size > HEAP - AT { stop("this program is too large") }
        let len = img.len() as u32; bytes(AT, len).copy_from_slice(img); let mut maybe = vec![];
        for &q in relocs { if q + 4 <= size { let v = peek(AT + q); if v & 1 == 1 && v < len { maybe.push(AT + v - 1) } poke(AT + q, v.wrapping_add(AT)) } }
        maybe.sort(); maybe.dedup(); self.image = bytes(AT, len).to_vec(); self.api = AT + (len + 63 & !63);
        for i in 0..0x8_0000 { unsafe { *((GUESS + i) as *mut u8) = 1 } }
        let p = Program { img: &self.image, base: AT }; let made = translate(&p, &[AT + (entry & !1)], &maybe, &HashMap::new(), &mut self.guesses, 0, self.api, true);
        bytes(COSTS, made.costs.len() as u32).copy_from_slice(&made.costs); self.costs = made.costs.len(); self.functions = made.functions; self.made = made.wasm; self.there = made.odd; self.maybe = maybe;
        // The system's functions: a table of tables, as the program expects it.
        let main = HEAP + 0x30_0000; for t in 1..TABLES { for k in 0..128 { poke(main + 0x1000 + 0x200 * t + 4 * k, self.api + 2 * (t * 128 + k) | 1) } }
        for (at, t) in [(0, 1), (4, 2), (8, 3), (12, 6), (16, 4), (20, 5), (24, 7), (28, 8), (32, 9)] { poke(main + at, main + 0x1000 + 0x200 * t) }
        for (t, k, to) in (0..13).map(|k| (5, k, 10 + k)).chain([(3, 0, 23), (5, 22, 24), (3, 67, 25), (3, 68, 26)]).chain((0..6).map(|k| (16, 7 + k, 27 + k))) { poke(main + 0x1000 + 0x200 * t + 4 * k, main + 0x1000 + 0x200 * to) } poke(main + 0x1000 + 0x200 * 3 + 4 * 43, 0); // only the Simulator has getDebugBitmap // tables in tables
    }
    /// Where a function of the system is.
    pub fn function(&self, t: u32, e: u32) -> u32 { self.api + 2 * (t * 128 + e) | 1 }
    pub fn table(&self) -> u32 { (self.api - AT) / 2 + TABLES * 128 }
    pub fn begin(&mut self, entry: u32) { self.call(AT + (entry & !1), HEAP + 0x30_0000, 0, 0, 0); if self.update.0 == 0 { stop("it never asked for pictures, so it is probably a game in Lua, which needs the Playdate's own system") } }
    /// One picture. Returns how many milliseconds it took.
    pub fn picture(&mut self) -> f64 { let a = self.micros(); self.frames += 1; self.unwind(); if !std::mem::take(&mut self.asked) && !self.strict { self.plays() } for (f, who, user) in std::mem::take(&mut self.sounds.calls) { if f != 0 { self.call(f, who, user, 0, 0); } } if self.presses.0 != 0 { let ((f, u), t) = (self.presses, (self.micros() / 1000.) as u32 + 5000); for (all, on) in [(self.down, 1), (self.up, 0)] { for k in 0..6 { if all >> k & 1 != 0 { self.call(f, 1 << k, on, t, u); } } } } let (f, u) = self.update; self.call(f, u, 0, 0, 0); self.whole = (a - self.last) / 1000.; self.last = a; self.down = 0; self.up = 0; (self.micros() - a) / 1000. }
    /// Waits until the next picture may begin.
    pub fn wait(&mut self, ms: f64) { self.rest += ms * 1000. }
    pub fn event(&mut self, entry: u32, what: u32) { self.call(AT + (entry & !1), HEAP + 0x30_0000, what, 0, 0); }
    pub fn message(&mut self, s: &str) { if self.serial == 0 { return } let m = HEAP + 0x1f_f000; bytes(m, s.len() as u32).copy_from_slice(s.as_bytes()); bytes(m + s.len() as u32, 1)[0] = 0; self.call(self.serial, m, 0, 0, 0); }
    pub fn choose(&mut self, k: usize, v: i32) { let Some(i) = self.items.get_mut(k) else { return }; i.value = v; let (f, u) = (i.call, i.user); if f != 0 { self.call(f, u, 0, 0, 0); } }
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, k: u32) { let o = self.set().off; let pen = self.pen(); pen.rect(x + o.0, y + o.1, w, h, k); self.flat(crate::draw::meet(boxed(x + o.0, y + o.1, w, h), pen.clip)) }
    /// The menu, one thing per line: kind, value, title, and what there is to choose.
    pub fn menu(&self) -> String { self.items.iter().enumerate().filter(|(_, i)| !i.gone).map(|(k, i)| format!("{k}\t{}\t{}\t{}\t{}\n", i.kind, i.value, i.title, i.options.join("\t"))).collect() }
    /// Everything the program has written: how long the name is, how long the file is, both.
    pub fn saved(&self) -> Vec<u8> { let mut o = vec![]; for (n, d) in &self.kept { o.extend((n.len() as u32).to_le_bytes()); o.extend((d.len() as u32).to_le_bytes()); o.extend(n.bytes()); o.extend(d) } o }
    pub fn active(&self) -> bool { self.sounds.active() || self.studio.active() }
    /// The first sound after silence.
    pub fn sound_starts(&mut self) { if !self.strict { self.heard = self.micros() } }
    /// What is on the display: the picture, or the picture pushed aside, larger, turned around.
    pub fn shown(&mut self) -> u32 {
        if self.view == Default::default() { return FRAME } self.shaken = self.view.show(FRAME, self.sprites.ground.unwrap_or(1) != 0); self.shaken.as_ptr() as u32
    }
    pub fn plays(&mut self) { // sound is asked for by the clock, 256 samples at a time
        if !self.active() || self.sounding { return } self.sounding = true; let now = self.micros(); let from = self.total; const STEP: f64 = 256e6 / 44100.;
        if now - self.heard > 2e6 { self.heard = now - 2e6 }
        while now - self.heard > STEP {
            self.heard += STEP; let (mix, k) = crate::synth::block(((self.heard - STEP) * 0.0441) as u64); self.cost(k);
            if self.sound.len() < 88200 { self.sound.extend(mix.iter().map(|v| (*v).clamp(-32768, 32767) as i16)) }
        }
        self.sounding = false; self.spent[5] += (self.total - from) as f64;
    }
    pub fn take(&mut self, n: u32) -> u32 { // room from the heap, 32 bytes at least. In the word before it stands how long it is: the C library's calloc clears that much.
        if n > HEAP_END - HEAP { return 0 } let size = (n + 3 & !3) + 4; let n = (n + 35) & !31; let mut at = self.heap; for (a, l) in &self.blocks { if a - at >= n { break } at = a + l } if at + n > HEAP_END { return 0 } self.blocks.insert(at, n); poke(at - 4, size); at
    }
    pub fn realloc(&mut self, p: u32, n: u32) -> u32 {
        if n == 0 { if let Some(n) = self.blocks.remove(&p) { self.forget_glyphs(p, n) } return 0 } let old = if p == 0 { 0 } else { self.blocks.get(&p).map_or(0, |l| l - 4) }; if old >= n { return p }
        let q = self.take(n); if q != 0 && p != 0 { unsafe { std::ptr::copy_nonoverlapping(p as *const u8, q as *mut u8, old as usize) } self.blocks.remove(&p); } q
    }
    /// What a loading function gives back. If it went wrong, the program can read why.
    fn answer(&mut self, q: Result<u32, String>, why: u32) -> u32 { match q { Ok(v) => v, Err(e) => { if why != 0 { let p = if let Some(p) = self.whys.get(&e) { *p } else { let p = self.string(&e); self.whys.insert(e, p); p }; poke(why, p) } 0 } } }
    pub fn why(&mut self, s: &str) -> u32 { if let Some(p) = self.whys.get(s) { return *p } let p = self.string(s); self.whys.insert(s.into(), p); p }
    pub fn string(&mut self, s: &str) -> u32 { let p = self.take(s.len() as u32 + 1); bytes(p, s.len() as u32).copy_from_slice(s.as_bytes()); bytes(p + s.len() as u32, 1)[0] = 0; p }
    fn open(&mut self, name: &str, how: u32) -> u32 {
        let name = name.trim_start_matches('/').to_string(); self.wrong = "No such file".into();
        let f = if how & 12 != 0 { if self.strict || !self.folder(name.rsplit_once('/').map_or("", |n| n.0)) { return 0 } let data = if how & 8 != 0 { self.kept.get(&name).cloned().unwrap_or_default() } else { vec![] }; File { name, at: data.len(), data, writing: true } } else {
            let own = if how & 2 != 0 { self.kept.get(&name).cloned() } else { None }; let Some(data) = own.or_else(|| if how & 1 != 0 { self.given.get(&name).cloned() } else { None }) else { return 0 }; File { name, data, at: 0, writing: false } };
        if f.writing { self.kept.entry(f.name.clone()).or_default(); } for (i, q) in self.files.iter_mut().enumerate() { if q.is_none() { *q = Some(f); return i as u32 + 1 } } self.files.push(Some(f)); self.files.len() as u32
    }
    fn flush(&mut self, k: u32, close: bool) { if let Some(q) = self.files.get_mut(k.wrapping_sub(1) as usize) { if let Some(f) = q { if f.writing { self.kept.insert(f.name.clone(), f.data.clone()); self.changed = true } } if close { *q = None } } }
}
/// Fills in what printf would: `next` gives the arguments, four bytes at a time; a double begins at an even one.
pub fn format(f: &str, args: &dyn Fn(u32) -> u32, first: u32) -> String {
    let mut o = String::new(); let mut c = f.chars().peekable(); let mut k = first;
    while let Some(x) = c.next() {
        if x != '%' { o.push(x); continue } let mut spec = String::new();
        while let Some(&y) = c.peek() { if "-+ #0123456789.lhzjt*".contains(y) { spec.push(y); c.next(); } else { break } }
        while spec.contains('*') { let v = args(k) as i32; k += 1; spec = spec.replacen('*', &v.to_string(), 1) }
        let size = spec.matches('l').count() as i32 + spec.matches('j').count() as i32 * 2; let marks: String = spec.chars().take_while(|c| "-+ #0".contains(*c)).collect(); let (left, zero, plus, gap, alt) = (marks.contains('-'), marks.contains('0'), marks.contains('+'), marks.contains(' '), marks.contains('#'));
        let num: String = spec[marks.len()..].chars().filter(|c| c.is_ascii_digit() || *c == '.').collect(); let mut n = num.split('.'); let wide: usize = n.next().and_then(|v| v.parse().ok()).unwrap_or(0); let fine: Option<usize> = n.next().map(|v| v.parse().unwrap_or(0)); let mut zero = zero && !left;
        let mut whole = |signed: bool| if size > 1 { k += k & 1; let v = args(k) as u64 | (args(k + 1) as u64) << 32; k += 2; if signed { v as i64 as i128 } else { v as i128 } } else { k += 1; let v = args(k - 1); if signed { v as i32 as i128 } else { v as i128 } };
        let sign = |s: String, minus: bool| if minus { format!("-{s}") } else if plus { format!("+{s}") } else if gap { format!(" {s}") } else { s }; let least = |s: String| if let Some(n) = fine { format!("{}{s}", "0".repeat(n.saturating_sub(s.len()))) } else { s };
        let how = c.next(); if fine.is_some() && matches!(how, Some('d' | 'i' | 'u' | 'x' | 'X' | 'o')) { zero = false }
        let s = match how {
            Some('%') => "%".into(), Some('s') => { let p = args(k); let mut s = if p == 0 { "(null)".into() } else { text(p) }; k += 1; if let Some(n) = fine { s = s.chars().take(n).collect() } s } Some('c') => { k += 1; char::from(args(k - 1) as u8).to_string() }
            Some('d' | 'i') => { let v = whole(true); sign(least(v.unsigned_abs().to_string()), v < 0) } Some('u') => least(whole(false).to_string()), Some('o') => least(format!("{:o}", whole(false))), Some('p') => format!("0x{:x}", whole(false)),
            Some(x @ ('x' | 'X')) => { let v = whole(false); let s = least(if x == 'x' { format!("{v:x}") } else { format!("{v:X}") }); if alt && v != 0 { format!("0{x}{s}") } else { s } }
            Some(x @ ('f' | 'F' | 'g' | 'G' | 'e' | 'E')) => { k += k & 1; let v = f64::from_bits(args(k) as u64 | (args(k + 1) as u64) << 32); k += 2; let a = v.abs(); let n = fine.unwrap_or(6); if !v.is_finite() { zero = false }
                let s = match x { 'f' | 'F' => format!("{a:.n$}"), 'g' | 'G' => crate::json::short(a, n), _ => { let s = format!("{a:.n$e}"); s.split_once('e').map_or(s.clone(), |(m, e)| { let e: i32 = e.parse().unwrap(); format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs()) }) } }; let s = if x.is_uppercase() { s.to_uppercase() } else { s.to_lowercase() }; sign(s, v.is_sign_negative()) }
            _ => String::new(),
        };
        let pad = wide.saturating_sub(s.chars().count()); if left { o += &s; o.extend(std::iter::repeat_n(' ', pad)) } else if zero && pad > 0 { let n = s.len() - s.trim_start_matches(['-', '+', ' ']).len(); o += &s[..n]; o.extend(std::iter::repeat_n('0', pad)); o += &s[n..] } else { o.extend(std::iter::repeat_n(' ', pad)); o += &s }
    }
    o
}
fn lacks(k: u32) { if run().missing.insert(k) { tell(&format!("? {}", crate::names::name(k >> 7, k & 127))) } }
/// The program calls the system: table and place in it, as they stand in the Playdate's pd_api.h.
#[no_mangle] extern "C" fn host(k: u32, a: u32, b: u32, c: u32, d: u32, sp: u32, cy: i32) -> i32 {
    if cfg!(feature = "trace") && k == !0 { tell(&format!("T {a:x} {b:x} {c:x} {d:x} {sp:x}")); return cy }
    let r = run(); let (t, e) = (k >> 7, k & 127); let cost = match (t, e) { (1, 31) => 640, (1, 9 | 12 | 14) => 30, (1, 2) => 4000, (1, 0) => 2500, (1, 1) => 7000, (1, 37 | 38) => 900, (1, _) => 380, (3, 5) => 25, (3, 11 | 12) => 180, (6, 12 | 14 | 15) => 450, (6, 50..=55) => 1500, (6, 4 | 5) => 2850, (6, 6) => 3500, (3 | 6, _) => 70, _ => 400 }; r.total += cy as u64; r.cost(cost);
    let mut v = 0u32; let mut f = None; let regs = [a, b, c, d]; let arg = |i: u32| if i < 4 { regs[i as usize] } else { peek(sp + 4 * (i - 4)) }; let floats: [u32; 5] = std::array::from_fn(|i| peek(COSTS_END + 16 + 4 * i as u32)); let float = |i: usize| f32::from_bits(floats[i]);
    match (t, e) {
        (1, 0) => v = r.realloc(a, b),
        (1, 1) => { let s = format(&text(b), &arg, 2); v = s.len() as u32; let p = r.string(&s); poke(a, p) }
        (1, 2) => tell(&format(&text(a), &arg, 1)), (1, 3) => stop(&format(&text(a), &arg, 1)),
        (1, 4) => {} (1, 5) => v = (r.micros() / 1000.) as u32 + 5000,
        (1, 6) => { let now = r.epoch + r.micros() / 1e6; v = now as u32; if r.strict { v = 820_000_000 } if a != 0 { poke(a, (now.fract() * 1000.) as u32) } }
        (1, 8) => r.update = (a, b),
        (1, 9) => { for (p, x) in [(a, r.held), (b, r.down), (c, r.up)] { if p != 0 { poke(p, x) } } }
        (1, 12) => { let mut x = r.crank - r.crank_was; if x > 180. { x -= 360. } if x < -180. { x += 360. } r.crank_was = r.crank; f = Some(x) }
        (1, 13) => f = Some(r.crank), (1, 14) => v = r.docked as u32, (1, 17 | 18) => {}
        (1, 19 | 20) => { let (call, user, value) = if e == 19 { (b, c, 0) } else { (c, d, b as i32) }; r.items.push(Item { title: text(a), value, call, user, kind: e - 19, options: vec![], gone: false }); v = r.items.len() as u32 }
        (1, 21) => { let options = (0..c).map(|i| text(peek(b + 4 * i))).collect(); r.items.push(Item { title: text(a), value: 0, call: d, user: arg(4), kind: 2, options, gone: false }); v = r.items.len() as u32 }
        (1, 22) => for i in &mut r.items { i.gone = true }, (1, 23) => if let Some(i) = r.items.get_mut(a.wrapping_sub(1) as usize) { i.gone = true },
        (1, 24) => v = r.items.get(a.wrapping_sub(1) as usize).map_or(0, |i| i.value) as u32, (1, 25) => if let Some(i) = r.items.get_mut(a.wrapping_sub(1) as usize) { i.value = b as i32 },
        (1, 31) => { r.asked = true; r.plays(); f = Some(((r.micros() - r.zero) / 1e6) as f32) } (1, 32) => r.zero = r.micros(),
        (1, 33) => f = Some(100.), (1, 34) => f = Some(4.2), (1, 41) => r.serial = a, (1, 44) => r.rest += a as f64 * 1000.,
        (2, 6) => v = r.open(&text(a), b), (2, 7) => r.flush(a, true), (2, 10) => r.flush(a, false),
        (2, 8) => if let Some(Some(f)) = r.files.get_mut(a.wrapping_sub(1) as usize) { let n = (c as usize).min(f.data.len().saturating_sub(f.at)); bytes(b, n as u32).copy_from_slice(&f.data[f.at..f.at + n]); f.at += n; v = n as u32 } else { v = !0 },
        (2, 9) => if let Some(Some(f)) = r.files.get_mut(a.wrapping_sub(1) as usize).filter(|f| f.as_ref().is_none_or(|f| f.writing)) { let end = f.at + c as usize; if f.data.len() < end { f.data.resize(end, 0) } f.data[f.at..end].copy_from_slice(bytes(b, c)); f.at = end; v = c } else { v = if r.strict { c } else { !0 } },
        (2, 11) => v = r.files.get(a.wrapping_sub(1) as usize).and_then(|f| f.as_ref()).map_or(!0, |f| f.at as u32),
        (2, 12) => if let Some(Some(f)) = r.files.get_mut(a.wrapping_sub(1) as usize) { let base = match c { 0 => 0, 1 => f.at as i64, _ => f.data.len() as i64 }; f.at = (base + b as i32 as i64).max(0) as usize },
        (3, 41) => v = FRAME, (3, 45 | 46) => {} (4, 2) => { let q = f32::from_bits(peek(COSTS_END + 16)); r.asap = !(q > 0.); r.rate = if q > 0. { q.min(50.) as f64 } else { 50. } } 
        (5, 14) => { let was = r.active(); v = crate::synth::add_caller(a, b, c != 0); if !was { r.sound_starts() } }
        (3, 1) => { let pen = r.pen(); if a == 2 && pen.to.mask == 0 { pen.touch((0, 0, pen.to.w, pen.to.h)) /* nothing to see, but the sprites are drawn again */ } else { crate::draw::Pen { clip: (0, 0, pen.to.w, pen.to.h), stencil: None, ..pen }.rect(0, 0, pen.to.w, pen.to.h, a) } r.cost(pen.to.h.clamp(0, 240) as u64 * (30 + pen.to.w.clamp(0, 400) as u64 / 32 * 6 + if a > 3 { 23 } else { 0 })) }
        (3, 3) => { let s = r.set(); s.stencil = a; s.tile = false } (3, 57) => { let s = r.set(); s.stencil = a; s.tile = b != 0 }
        (3, 4) => v = std::mem::replace(&mut r.set().mode, a), (3, 5) => { let o = (a as i32, b as i32); if r.set().off != o { let screen = r.set().to == 0; if screen { crate::sprite::moving() } let r = run(); r.set().off = o; if screen { crate::sprite::moving() } } } (3, 2) => r.sprites.ground = Some(a), (4, 7) => r.view.shake = (a as i32, b as i32),
        (5, 13) => v = (r.micros() * 0.0441) as u64 as u32,
        (3, 6 | 49) => { let s = r.set(); let o = if e == 6 { s.off } else { (0, 0) }; s.clip = Some(boxed(a as i32 + o.0, b as i32 + o.1, c as i32, d as i32)) } (3, 7) => r.set().clip = None,
        (3, 9) => r.set().font = a, (3, 10) => r.set().tracking = a as i32, (3, 54) => r.set().leading = a as i32, (3, 59) => v = r.set().tracking as u32,
        (3, 11) => { let mut s = *r.set(); s.to = a; if a != 0 { s.off = (0, 0); s.clip = None; s.stencil = 0 } r.sets.push(s) } (3, 12) => if r.sets.len() > 1 { r.sets.pop(); },
        (3, 13) => if let Some(q) = Bits::of(a) { r.draw_bitmap(q, b as i32, c as i32, None, d) },
        (3, 14) => if let Some(q) = Bits::of(a) { r.draw_bitmap(q, b as i32, c as i32, Some(boxed(b as i32, c as i32, d as i32, arg(4) as i32)), arg(5)) },
        (3, 15) => { let (o, pen) = (r.set().off, r.pen()); pen.line(a as i32 + o.0, b as i32 + o.1, c as i32 + o.0, d as i32 + o.1, arg(4) as i32, r.ends, arg(5)); let far = |p: u32, q: u32, most: u32| (p as i32).abs_diff(q as i32).min(most) as u64; let (w, h, wide) = (far(a, c, 400), far(b, d, 239), arg(4).clamp(1, 50) as u64); r.cost(if wide == 1 && w == 0 { 310 + 175 * h } else if wide == 1 { 310 + 199 * h + 14 * w - 38 * w.min(h) } else { 1000 + 225 * h + 47 * w.min(h) + 258 * wide }); r.noted() }
        (3, 16) => { let (o, pen) = (r.set().off, r.pen()); let p = |i| (arg(i) as i32 + o.0, arg(i + 1) as i32 + o.1); pen.triangle([p(0), p(2), p(4)], arg(6)); let far = |v: [i32; 3], most: i32| { let v = v.map(|v| v.clamp(0, most)); (v.iter().max().unwrap() - v.iter().min().unwrap()) as u64 }; r.cost(50 + 221 * far([p(0).1, p(2).1, p(4).1], 240) + 85 * far([p(0).0, p(2).0, p(4).0], 400)); r.noted() }
        (3, 17) => { let (x, y, w, h, k) = (a as i32, b as i32, c as i32, d as i32, arg(4)); r.fill(x, y, w, 1, k); if h > 1 { r.fill(x, y + h - 1, w, 1, k) } r.fill(x, y + 1, 1, h - 2, k); if w > 1 { r.fill(x + w - 1, y + 1, 1, h - 2, k) } }
        (3, 18) => { let (x, y, w, h) = (a as i32, b as i32, c as i32, d as i32); r.fill(x.saturating_add(w.min(0)), y.saturating_add(h.min(0)), w.saturating_abs(), h.saturating_abs(), arg(4)) } (3, 60) => { let (o, pen) = (r.set().off, r.pen()); pen.rect(a as i32 + o.0, b as i32 + o.1, 1, 1, c); r.cost(180); r.noted() }
        (3, 19 | 20) => { let (o, pen) = (r.set().off, r.pen()); let (wide, k) = if e == 19 { (arg(4) as i32, arg(5)) } else { (0, arg(4)) }; if e == 20 || wide > 0 { pen.ellipse(a as i32 + o.0, b as i32 + o.1, c as i32, d as i32, wide, float(0), float(1), k); let (w, rows) = ((c as i32).clamp(0, 400) as u64, (d as i32).clamp(0, 240) as u64); r.cost(if e == 20 && float(0) == float(1) { 1100 + 164 * rows + w * rows * 3 / 10 } else { 470 + 337 * rows + 2 * w }); r.noted() } }
        (3, 21) => if let Some(q) = Bits::of(a) { r.draw_scaled(q, b as i32, c as i32, float(0), float(1)) },
        (3, 53) => if let Some(q) = Bits::of(a) { r.draw_rotated(q, b as i32, c as i32, float(0), float(1), float(2), float(3), float(4)) },
        (3, 22) => v = { let t = letters(a, b, c); r.draw_text(&t, d as i32, arg(4) as i32) as u32 },
        (3, 63) => { let t = letters(a, b, c); r.draw_text_in(&t, [d as i32, arg(4) as i32, arg(5) as i32, arg(6) as i32], arg(7), arg(8)) }
        (3, 23) => v = r.new_bitmap(a as i32, b as i32, c), (3, 24) => r.free_bitmap(a),
        (3, 25) => { let q = r.load_bitmap(&text(a)); v = r.answer(q, b) } (3, 27) => { let q = r.load_into(&text(a), b).map(|_| 0); r.answer(q, c); }
        (3, 26) => if let Some(q) = Bits::of(a) { v = r.copy_bitmap(q) }, (3, 29) => r.clear(a, b),
        (3, 28) => if let Some(q) = Bits::of(a) { for (p, x) in [(b, q.w as u32), (c, q.h as u32), (d, q.row), (arg(4), q.mask), (arg(5), q.data)] { if p != 0 { poke(p, x) } } },
        (3, 30) => if let Some(q) = Bits::of(a) { v = r.rotated(q, float(0), float(1), float(2)); if b != 0 { poke(b, r.blocks.get(&v).copied().unwrap_or(0)) } },
        (3, 31) => v = r.new_table(a, b as i32, c as i32), (3, 32) => r.free_table(a), (3, 33) => { let q = r.load_table(&text(a), 0); v = r.answer(q, b) }
        (3, 34) => if r.table_of(b).is_some() { let q = r.load_table(&text(a), b); r.answer(q, c); },
        (3, 35) => if let Some((n, _, at)) = r.table_of(a) { if b < n { v = at + b * crate::draw::HEAD } }, (3, 62) => if let Some((n, wide, _)) = r.table_of(a) { for (p, x) in [(b, n), (c, wide)] { if p != 0 { poke(p, x) } } },
        (3, 36) => { let q = r.load_font(&text(a)); v = r.answer(q, b) } (3, 37) => { let q = r.font(a); v = page(q, b) }
        (3, 38 | 69) => { v = if e == 38 { glyph_at(a, b) } else { let q = r.font(a); glyph_at(page(q, b), b) }; if v != 0 { if d != 0 { poke(d, advance(v) as u32) } if c != 0 { poke(c, r.glyph_bitmap(v)) } } }
        (3, 39) => v = kerning(a, b, c) as u32, (3, 40) => { let t = letters(b, c, d); v = r.text_width(a, &t, arg(4) as i32) as u32 }
        (3, 64) => { let t = letters(b, c, arg(4)); v = r.text_height(a, &t, d as i32, arg(5), arg(6) as i32, arg(7) as i32) as u32 }
        (3, 51) => { let q = r.font(a); v = height(q) as u32 } (3, 58 | 70) => v = r.make_font(a, b),
        (3, 44) => v = r.copy_bitmap(SCREEN), (3, 52) => v = r.view(SCREEN),
        (3, 47) => if let Some(q) = Bits::of(b) { let p = r.pattern(q, c as i32, d as i32); poke(a, p) },
        (3, 48) => if let (Some(p), Some(q)) = (Bits::of(a), Bits::of(arg(4))) { let area = [8, 10, 9, 11].map(|i| arg(i) as i32); v = r.hits(p, (b as i32, c as i32), d, q, (arg(5) as i32, arg(6) as i32), arg(7), (area[0], area[1], area[2], area[3])) as u32 },
        (3, 55) => v = r.set_mask(a, b), (3, 56) => v = r.get_mask(a), (3, 61) => v = Bits::of(a).map_or(2, |q| q.color(b as i32, c as i32)),
        (3, 42) => v = FRAME,
        (6, _) => match crate::sprite::call(e, &arg, &float) { Some((n, b)) => { v = n; if let Some(b) = b { f = Some(b.x); for (i, q) in [b.y, b.w, b.h].into_iter().enumerate() { poke(COSTS_END + 80 + 4 * i as u32, q.to_bits()) } } } None => lacks(k) },
        (11 | 12 | 13 | 19, _) => match crate::sound::call(t, e, &arg, &float) { Some((n, q)) => { v = n; f = q } None => lacks(k) },
        (5 | 10 | 14..=18 | 20..=22 | 24 | 27..=32, _) => match crate::synth::call(t, e, &arg, &float) { Some((n, q)) => { v = n; f = q } None => lacks(k) },
        (8, _) => match crate::json::call(e, &arg, &float) { Some((n, q)) => { v = n; f = q } None => lacks(k) },
        (1..=4 | 23 | 25, _) => match crate::system::call(t, e, &arg, &float) { Some((n, q)) => { v = n; f = q } None => lacks(k) },
        _ => lacks(k),
    }
    if let Some(b) = crate::draw::touched() { crate::sprite::changed(b) }
    poke(COSTS_END, v); poke(COSTS_END + 4, 0xdead_beef); if let Some(f) = f { poke(COSTS_END + 8, f.to_bits()) } 0
}
