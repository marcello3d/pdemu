//! The system's small things: files and folders, dates, reading numbers out of text, tile maps, videos.
//! How they behave was read off Panic's Simulator, see tests/draw.
use crate::{draw::*, picture::unpack, run::*};
use std::collections::BTreeSet;
#[derive(Clone, Default)]
pub struct Map { table: u32, w: i32, h: i32, tiles: Vec<u16> }
/// A video. `to`: the bitmap it is drawn into, 0 for the screen. `own`: the one it made itself.
pub struct Video { data: Vec<u8>, w: i32, h: i32, rate: f32, n: i32, at: i32, own: u32, to: u32, dots: Vec<u8>, why: u32 }

// ---- Dates. Everything counts seconds from the beginning of the year 2000, a Saturday. The Playdate thinks that every fourth year is longer.
fn days(y: i64, m: i64, d: i64) -> i64 { let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) }; y * 365 + y.div_euclid(4) + (153 * m + 2) / 5 + d - 1 - 730_440 }
/// Year, month, day, day of the week from Monday = 1, hour, minute, second.
pub fn date(t: u32) -> [u32; 7] {
    let n = (t / 86400) as i64; let mut y = 2000 + n / 366; while days(y + 1, 1, 1) <= n { y += 1 } let mut m = 1; while m < 12 && days(y, m + 1, 1) <= n { m += 1 }
    [y as u32, m as u32, (n - days(y, m, 1) + 1) as u32, ((n - (n >= 36585) as i64 /* here the days of the week know better */ + 5) % 7 + 1) as u32, t / 3600 % 24, t / 60 % 60, t % 60]
}
fn seconds(p: u32) -> u32 { let b = bytes(p, 8); let v = |i: usize| b[i] as i64; (days(u16::from_le_bytes([b[0], b[1]]) as i64, v(2).clamp(1, 12), v(3)) * 86400 + v(5) * 3600 + v(6) * 60 + v(7)) as u32 }

/// Reads values out of a text, as C's sscanf does. `next` gives the addresses they go to.
fn scan(s: &[u8], f: &[u8], next: &dyn Fn(u32) -> u32) -> i32 {
    let (mut i, mut k, mut n, mut arg) = (0, 0, 0, 0); let space = |i: &mut usize| while s.get(*i).is_some_and(|c| c.is_ascii_whitespace()) { *i += 1 };
    while k < f.len() {
        let c = f[k]; k += 1; if c.is_ascii_whitespace() { space(&mut i); continue } if c != b'%' { if s.get(i) != Some(&c) { return if n == 0 && i >= s.len() { -1 } else { n } } i += 1; continue }
        let skip = f.get(k) == Some(&b'*'); if skip { k += 1 } let mut wide = 0usize; while let Some(d) = f.get(k).filter(|c| c.is_ascii_digit()) { wide = wide * 10 + (d - b'0') as usize; k += 1 } let mut size = 0; while let Some(c) = f.get(k).filter(|c| b"lhzjt".contains(c)) { size += match c { b'l' => 1, b'h' => -1, _ => 0 }; k += 1 }
        let Some(&how) = f.get(k) else { return n }; k += 1; if !matches!(how, b'c' | b'[' | b'n' | b'%') { space(&mut i) } if how == b'%' { space(&mut i); if s.get(i) != Some(&b'%') { return n } i += 1; continue }
        let mut give = |v: &[u8]| if !skip { let p = next(arg); arg += 1; if p != 0 { bytes(p, v.len() as u32).copy_from_slice(v) } if how != b'n' { n += 1 } }; if how == b'n' { give(&(i as u32).to_le_bytes()); continue }
        if i >= s.len() { return if n == 0 { -1 } else { n } } let end = if wide == 0 { s.len() } else { s.len().min(i + wide) }; let from = i;
        match how {
            b'd' | b'i' | b'u' | b'x' | b'X' | b'o' | b'p' => {
                let mut j = i; let minus = s[j] == b'-'; if j < end && (minus || s[j] == b'+') { j += 1 } let mut base = match how { b'x' | b'X' | b'p' => 16, b'o' => 8, b'i' => 0, _ => 10 }; let hex = j + 2 < end && s[j] == b'0' && s[j + 1] | 32 == b'x' && s[j + 2].is_ascii_hexdigit();
                if hex && (base == 16 || base == 0) { j += 2; base = 16 } if base == 0 { base = if j < end && s[j] == b'0' { 8 } else { 10 } } let first = j; let mut v = 0i64; while j < end { let Some(d) = (s[j] as char).to_digit(base) else { break }; v = v.wrapping_mul(base as i64).wrapping_add(d as i64); j += 1 }
                if j == first { return n } i = j; let v = if minus { -v } else { v }; give(&v.to_le_bytes()[..match size { 2.. => 8, -1 => 2, i32::MIN..=-2 => 1, _ => 4 }])
            }
            b'f' | b'g' | b'e' | b'a' | b'F' | b'G' | b'E' => {
                let mut j = i; while j < end && (s[j].is_ascii_digit() || b"+-.eE".contains(&s[j])) { j += 1 } let q = (i + 1..=j).rev().find_map(|j| std::str::from_utf8(&s[i..j]).ok()?.parse::<f64>().ok().map(|v| (j, v))); let Some((j, v)) = q else { return n }; i = j; if size > 0 { give(&v.to_le_bytes()) } else { give(&(v as f32).to_le_bytes()) }
            }
            b's' => { while i < end && !s[i].is_ascii_whitespace() { i += 1 } let mut t = s[from..i].to_vec(); t.push(0); give(&t) } b'c' => { i = s.len().min(i + wide.max(1)); give(&s[from..i]) }
            b'[' => {
                let not = f.get(k) == Some(&b'^'); if not { k += 1 } let mut set = vec![]; let first = k; while k < f.len() && (f[k] != b']' || k == first) { if f[k] == b'-' && k > first && k + 1 < f.len() && f[k + 1] != b']' { set.extend(f[k - 1]..=f[k + 1]); k += 2 } else { set.push(f[k]); k += 1 } } k += 1;
                while i < end && set.contains(&s[i]) != not { i += 1 } if i == from { return n } let mut t = s[from..i].to_vec(); t.push(0); give(&t)
            }
            _ => return n,
        }
    }
    n
}
/// A path as we keep it: without slashes at its ends.
fn path(p: u32) -> String { text(p).trim_matches('/').trim_start_matches("./").to_string() }
impl Run {
    /// Is there such a folder? The ones that programs make are kept as a name with a slash behind it.
    pub fn folder(&self, n: &str) -> bool { let d = format!("{n}/"); n.is_empty() || [&self.kept, &self.given].iter().any(|m| m.range(d.clone()..).next().is_some_and(|(k, _)| k.starts_with(&d))) }
    fn fails(&mut self, why: &str) -> u32 { self.wrong = why.into(); !0 }
    fn gone(&mut self) -> u32 { self.fails("No such file") }
    fn list(&mut self, n: &str, hidden: bool) -> Vec<String> {
        let d = if n.is_empty() { String::new() } else { format!("{n}/") }; let mut o = BTreeSet::new();
        for m in [&self.kept, &self.given] { for k in m.range(d.clone()..).map(|(k, _)| k).take_while(|k| k.starts_with(&d)) { let r = &k[d.len()..]; let r = match r.find('/') { Some(i) => &r[..=i], None => r }; if !r.is_empty() && (hidden || !r.starts_with('.')) { o.insert(r.to_string()); } } } o.into_iter().collect()
    }
    fn unlink(&mut self, n: &str, all: bool) -> u32 {
        if self.kept.remove(n).is_some() { self.changed = true; return 0 } let d = format!("{n}/"); let inside: Vec<_> = self.kept.keys().filter(|k| k.starts_with(&d)).cloned().collect(); if inside.is_empty() { return self.gone() }
        if !all && inside.iter().any(|k| *k != d) { return self.fails("Unknown error, errno=66") } for k in inside { self.kept.remove(&k); } self.changed = true; 0
    }
    fn rename(&mut self, a: &str, b: &str) -> u32 {
        if a == b { return 0 } if let Some(q) = self.kept.remove(a) { self.kept.insert(b.into(), q); self.changed = true; return 0 } let d = format!("{a}/"); let inside: Vec<_> = self.kept.keys().filter(|k| k.starts_with(&d)).cloned().collect(); if inside.is_empty() { return self.gone() }
        for k in inside { let q = self.kept.remove(&k).unwrap(); self.kept.insert(format!("{b}/{}", &k[d.len()..]), q); } self.changed = true; 0
    }
    pub fn seconds(&self) -> f64 { if self.strict { 820_000_000. } else { self.epoch + self.micros() / 1e6 } }
    fn words(&mut self, key: &str, lang: u32) -> Option<String> {
        for n in match lang { 0 => &["en"][..], 1 => &["jp"], _ => &["en", "jp"] } {
            let Some(b) = self.given.get(&format!("{n}.pds")).and_then(|b| unpack(b, b"Playdate STR")).map(|v| v.0) else { continue }; let count = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize;
            let mut l = b.get(4 * count..)?.split(|c| *c == 0); while let (Some(k), Some(v)) = (l.next(), l.next()) { if k == key.as_bytes() { return Some(String::from_utf8_lossy(v).into_owned()) } } return None
        }
        None
    }
    fn draw_map(&mut self, p: u32, x: i32, y: i32) {
        let Some(m) = self.maps.get(&p).cloned() else { return }; let Some((n, _, cells)) = self.table_of(m.table) else { return }; let Some(first) = Bits::of(cells) else { return };
        for (i, &t) in m.tiles.iter().enumerate() { if (t as u32) < n { if let Some(b) = Bits::of(cells + t as u32 * HEAD) { self.draw_bitmap(b, x + i as i32 % m.w * first.w, y + i as i32 / m.w * first.h, None, 0) } } }
    }
    fn open_video(&mut self, name: &str) -> Option<u32> {
        let name = name.trim_start_matches('/'); let b = [format!("{name}.pdv"), name.to_string()].iter().find_map(|n| self.kept.get(n).or_else(|| self.given.get(n)))?.clone(); if b.get(..12)? != b"Playdate VID" { return None } let half = |i: usize| b.get(i..i + 2).map(|v| u16::from_le_bytes([v[0], v[1]]) as i32);
        let (n, rate, w, h) = (half(16)?, f32::from_le_bytes(b.get(20..24)?.try_into().ok()?), half(24)?, half(26)?); let p = self.take(32); let own = self.bitmap(w, h, (w as u32 + 7) / 8, false); if p == 0 || own == 0 { return None } self.cost(1_600_000); let size = ((w + 7) / 8 * h) as usize;
        self.videos.insert(p, Video { data: b, w, h, rate, n, at: -1, own, to: own, dots: vec![0; size], why: 0 }); Some(p)
    }
}
impl Video {
    /// What is in the file for one picture: how it is meant, and its bytes.
    fn part(&self, i: i32) -> Option<(u32, &[u8])> { let v = |i: usize| self.data.get(28 + 4 * i..32 + 4 * i).map(|v| u32::from_le_bytes(v.try_into().unwrap())); let (a, b) = (v(i as usize)?, v(i as usize + 1)?); let base = 28 + 4 * (self.n as usize + 1); Some((a & 3, self.data.get(base + (a >> 2) as usize..base + (b >> 2) as usize)?)) }
    /// Kind 1 is a whole picture, 2 says what changes since the one before, 3 holds first that and then a whole one.
    fn step(&mut self, i: i32, whole: bool) -> Option<usize> {
        let (kind, b) = self.part(i)?; if b.is_empty() { return Some(0) } let b = if kind == 3 { let n = u16::from_le_bytes([*b.first()?, *b.get(1)?]) as usize; if whole { b.get(2 + n..)? } else { b.get(2..2 + n)? } } else { b }; let (size, long) = (self.dots.len(), b.len()); let new = crate::inflate::zlib(b, size + 64)?; if new.len() < size { return None }
        if kind == 1 || kind == 3 && whole { self.dots.copy_from_slice(&new[..size]) } else { for (a, b) in self.dots.iter_mut().zip(&new) { *a ^= b } } Some(long)
    }
    fn go(&mut self, i: i32) -> Option<u64> {
        if i < 0 || i >= self.n { return None } if i == self.at { return Some(0) } let mut from = self.at + 1; if i < self.at || self.at < 0 || self.part(i)?.0 != 2 { from = i; while from > 0 && self.part(from)?.0 == 2 { from -= 1 } } if i == self.at + 1 && self.part(i)?.0 == 3 { from = i }
        let mut cost = 0; for k in from..=i { let whole = k == from && k != self.at + 1; let whole = whole || self.part(k)?.0 == 1; cost += self.step(k, whole)? as u64 * 60 + self.dots.len() as u64 * 5 } self.at = i; Some(cost)
    }
}
/// Everything here. None: that one is missing.
pub fn call(t: u32, e: u32, arg: &dyn Fn(u32) -> u32, float: &dyn Fn(usize) -> f32) -> Option<(u32, Option<f32>)> {
    let r = run(); let (a, b, c) = (arg(0), arg(1), arg(2)); let mut v = 0; let mut f = None; let put = |p: u32, v: u32| if p != 0 { poke(p, v) };
    match (t, e) {
        (1, 7) => { let n = (1000. / r.whole.max(1.)).round().min(99.) as u32; let s: Vec<u32> = n.to_string().bytes().map(|c| c as u32).collect(); let old = *r.set(); let s0 = r.set(); (s0.font, s0.off, s0.clip, s0.mode, s0.stencil) = (0, (0, 0), None, 0, 0); r.draw_text(&s, a as i32, b as i32); *r.set() = old }
        (1, 10) => r.tilt = a & 1 != 0, (1, 11) => for (p, v) in [(a, 0f32), (b, 0.), (c, if r.tilt { 1. } else { 0. })] { put(p, v.to_bits()) },
        (1, 15) => v = std::mem::replace(&mut r.quiet, a != 0) as u32, (1, 16 | 30 | 35 | 36) => {}
        (1, 26 | 28) => if let Some(i) = r.items.get_mut(a.wrapping_sub(1) as usize) { if e == 28 { v = i.user } else { let s = i.title.clone(); v = r.why(&s) } }, (1, 27) => if let Some(i) = r.items.get_mut(a.wrapping_sub(1) as usize) { i.title = text(b) }, (1, 29) => if let Some(i) = r.items.get_mut(a.wrapping_sub(1) as usize) { i.user = b },
        (1, 37) => { let d = date(a); if b != 0 { let y = (d[0] as u16).to_le_bytes(); bytes(b, 8).copy_from_slice(&[y[0], y[1], d[1] as u8, d[2] as u8, d[3] as u8, d[4] as u8, d[5] as u8, d[6] as u8]) } } (1, 38) => v = seconds(a),
        (1, 39) => {} (1, 40) => r.presses = (a, b),
        (1, 42) => { let base = c / 4; let s = format(&text(b), &|k| peek(4 * k), base); v = s.len() as u32; let p = r.string(&s); put(a, p) }
        (1, 43) => { let (s, f) = (text(a), text(b)); r.cost(s.len() as u64 * 40); v = scan(s.as_bytes(), f.as_bytes(), &|i| arg(2 + i)) as u32 }
        (1, 45) => { let s = r.why(&format!("{}", r.seconds() as u32)); r.sounds.calls.push((a, s, 0)) }
        (1, 46) => stop(&format!("again {}", text(a))), (1, 53) => stop("the game went back to the Playdate's menu"),
        (1, 47) => { let p = r.why("/Games/game.pdx"); put(a, p); if !r.args.is_empty() { let s = r.args.clone(); v = r.why(&s) } } (1, 48) => {}
        (1, 49) => { if r.facts == 0 { r.facts = r.take(32); let v = r.given.get("pdxinfo").map(|b| String::from_utf8_lossy(b).into_owned()).and_then(|s| s.lines().find_map(|l| l.strip_prefix("pdxversion=")?.trim().parse().ok())).unwrap_or(30000); for (i, v) in [30100, 0, v].into_iter().enumerate() { poke(r.facts + 4 * i as u32, v) } } v = r.facts }
        (1, 50) => if let Some(s) = r.words(&text(a), b) { v = r.string(&s) }, (1, 51) => f = Some(1.), (1, 52) => {}
        (2, 0) => { let s = r.wrong.clone(); v = r.why(&s) }
        (2, 1) => { let n = path(a); if !r.folder(&n) { v = r.gone() } else { let l = r.list(&n, arg(3) != 0); r.cost(300_000 + 20_000 * l.len() as u64); for s in l { let p = run().string(&s); guest(b, [p, c, 0, 0], &[]); run().realloc(p, 0); } } }
        (2, 2) => {
            let n = path(a); r.cost(150_000); let size = r.kept.get(&n).or_else(|| r.given.get(&n)).map(|d| d.len() as u32); let d = date(r.seconds() as u32);
            if size.is_none() && !r.folder(&n) { v = r.gone() } else if b != 0 { for (i, v) in [size.is_none() as u32, size.unwrap_or(0), d[0], d[1], d[2], d[4], d[5], d[6]].into_iter().enumerate() { poke(b + 4 * i as u32, v) } }
        }
        (2, 3) => { let n = path(a); r.cost(300_000); if !n.is_empty() && !r.folder(&n) { let mut at = String::new(); for s in n.split('/') { at += s; at.push('/'); if !r.folder(at.trim_end_matches('/')) { r.kept.insert(at.clone(), vec![]); } } r.changed = true } }
        (2, 4) => { v = r.unlink(&path(a), b != 0); if r.strict { v = 0 } } (2, 5) => { v = r.rename(&path(a), &path(b)); if r.strict { v = 0 } }
        (3, 8) => r.ends = a, (3, 50) => { let o = r.set().off; let pen = r.pen(); let q: Vec<_> = (0..(a as i32).clamp(0, 0x4000) as u32).map(|i| (peek(b + 8 * i) as i32 + o.0, peek(b + 8 * i + 4) as i32 + o.1)).collect(); let (rows, dots) = pen.polygon(&q, arg(3) != 0, c); r.cost(700 + 150 * a as u64 + rows * (150 + 60 * a as u64) + dots / 4); r.noted() }
        (3, 65 | 66) => {
            let o = r.set().off; let pen = r.pen(); let v: [i32; 5] = std::array::from_fn(|i| arg(i as u32) as i32); let (x, y, w, h) = (v[0].saturating_add(v[2].min(0)) + o.0, v[1].saturating_add(v[3].min(0)) + o.1, v[2].saturating_abs(), v[3].saturating_abs()); let (wide, k) = if e == 65 { (arg(5) as i32, arg(6)) } else { (0, arg(5)) };
            if e == 66 || wide > 0 { pen.rounded(x, y, w, h, v[4], wide, k) } r.cost(900 + h.clamp(0, 240) as u64 * if e == 65 { 330 } else { 150 }); r.noted()
        }
        (4, 3) => r.view.invert = a != 0, (4, 4) => if matches!(a, 1 | 2 | 4 | 8) { r.view.scale = a as i32 }, (4, 5) => r.view.mosaic = (a.min(3) as i32, b.min(3) as i32), (4, 6) => r.view.flip = (a != 0, b != 0),
        (4, 0) => v = 400 / r.view.scale as u32, (4, 1) => v = 240 / r.view.scale as u32, (4, 8) => f = Some(if r.asap { 0. } else { r.rate as f32 }), (4, 9) => f = Some((1000. / r.whole.max(1.)) as f32),
        // ---- Tile maps
        (25, 0) => { v = r.take(32); if v != 0 { r.maps.insert(v, Map::default()); } } (25, 1) => if r.maps.remove(&a).is_some() { r.blocks.remove(&a); },
        (25, 10) => { let (x, y) = (float(0) as i32, float(1) as i32); r.draw_map(a, x, y) }
        (25, _) => {
            let size = r.maps.get(&a).and_then(|m| Bits::of(r.table_of(m.table)?.2)).map_or((0, 0), |b| (b.w, b.h)); let m = r.maps.get_mut(&a)?; let spot = |x: u32, y: u32, m: &Map| if (x as i32) < 0 || (y as i32) < 0 || x as i32 >= m.w || y as i32 >= m.h { None } else { Some((x as i32 + y as i32 * m.w) as usize) };
            match e {
                2 => m.table = b, 3 => v = m.table, 4 => { (m.w, m.h) = ((b as i32).clamp(0, 0x4000), (c as i32).clamp(0, 0x4000)); m.tiles = vec![!0; (m.w * m.h) as usize] } 5 => { put(b, m.w as u32); put(c, m.h as u32) } 6 => { put(b, (m.w * size.0) as u32); put(c, (m.h * size.1) as u32) }
                7 => { let w = arg(3) as i32; if w > 0 && c as i32 >= 0 { (m.w, m.h) = (w, c as i32 / w); m.tiles = (0..(m.w * m.h) as u32).map(|i| u16::from_le_bytes([bytes(b + 2 * i, 1)[0], bytes(b + 2 * i + 1, 1)[0]])).collect() } }
                8 => if let Some(i) = spot(b, c, m) { m.tiles[i] = arg(3) as u16 }, 9 => v = spot(b, c, m).map_or(!0, |i| m.tiles[i] as u32), _ => return None,
            }
            if matches!(e, 2 | 4 | 7 | 8) { crate::sprite::map_changed(a) }
        }
        // ---- Videos
        (23, 0) => v = r.open_video(&text(a)).unwrap_or(0),
        (23, _) => {
            let p = r.videos.get_mut(&a)?;
            match e {
                1 => { let own = p.own; r.videos.remove(&a); r.free_bitmap(own); r.blocks.remove(&a); }
                2 => if Bits::of(b).is_some_and(|q| (q.w, q.h) == (p.w, p.h)) { p.to = b; v = 1 } else { let s = r.why("LCDVideoPlayer_setContext: context size != video size"); r.videos.get_mut(&a)?.why = s },
                3 => p.to = 0,
                4 => { let n = p.go(b as i32); let (to, w, h) = (if p.to == 0 { crate::picture::SCREEN } else { Bits::of(p.to).unwrap_or(Bits::NONE) }, p.w, p.h); if let Some(n) = n {
                    let row = (w as usize + 7) / 8; let same = row.min(to.row as usize); for y in 0..h.min(to.h) as usize { bytes(to.data + y as u32 * to.row, same as u32).copy_from_slice(&p.dots[y * row..y * row + same]) } Pen { to, clip: (0, 0, to.w, to.h), stencil: None }.touch((0, 0, w, h)); v = 1; r.cost(n + 9 * (row * h as usize) as u64) } }
                5 => v = p.why, 6 => for (q, v) in [(b, p.w as u32), (c, p.h as u32), (arg(3), p.rate.to_bits()), (arg(4), p.n as u32), (arg(5), p.at as u32)] { put(q, v) }, 7 => v = p.to, _ => return None,
            }
        }
        _ => return None,
    }
    Some((v, f))
}
/// How the display shows the picture.
#[derive(Clone, Copy, PartialEq)]
pub struct View { pub invert: bool, pub scale: i32, pub mosaic: (i32, i32), pub flip: (bool, bool), pub shake: (i32, i32) }
impl Default for View { fn default() -> View { View { invert: false, scale: 1, mosaic: (0, 0), flip: (false, false), shake: (0, 0) } } }
impl View {
    pub fn show(&self, from: u32, ground: bool) -> Vec<u8> {
        let mut o = vec![0u8; 52 * 240]; let s = self.scale; let m = (self.mosaic.0 + 1, self.mosaic.1 + 1); let all = bytes(from, 52 * 240);
        for y in 0..240 { for x in 0..400 {
            let (a, b) = (if self.flip.0 { 399 - x } else { x } - self.shake.0, if self.flip.1 { 239 - y } else { y } - self.shake.1); let on = if a < 0 || b < 0 || a > 399 || b > 239 { ground } else { let (a, b) = (a / s, b / s); let (a, b) = ((a - a % m.0) as usize, (b - b % m.1) as usize); all[52 * b + a / 8] & 0x80 >> (a & 7) != 0 };
            if on != self.invert { o[(52 * y + x / 8) as usize] |= 0x80 >> (x & 7) }
        } } o
    }
}
