//! JSON as the system reads and writes it. What it says when, was read off Panic's Simulator, see tests/draw.
use crate::run::*;
/// What a value is: null, true, false, a whole number, one with a fraction, a text, a list, a table. And four bytes of it.
type Value = (u32, u32);
/// A decoder of the program: eight functions and values that it may change on the way, and the path as the last.
const SIZE: u32 = 40; const BAD: u32 = 0; const WILL: u32 = 4; const KEY: u32 = 8; const TABLE: u32 = 12; const INDEX: u32 = 16; const LIST: u32 = 20; const DID: u32 = 24; const AS_TEXT: u32 = 32; const PATH: u32 = 36;
struct Reader { s: Vec<u8>, at: usize, d: u32, path: String, deep: u32 }
impl Reader {
    fn text(s: &[u8]) -> u32 { let r = run(); let p = r.take(s.len() as u32 + 1); if p != 0 { bytes(p, s.len() as u32).copy_from_slice(s); bytes(p + s.len() as u32, 1)[0] = 0 } p }
    fn tell(&self, f: u32, a: [u32; 3]) -> u32 { let f = peek(self.d + f); if f == 0 { return 0 } let p = Reader::text(self.path.as_bytes()); poke(self.d + PATH, p); let v = guest(f, [self.d, a[0], a[1], a[2]], &[]); run().realloc(p, 0); v }
    fn bad<T>(&self, why: &str) -> Option<T> { let line = 1 + self.s[..self.at.min(self.s.len())].iter().filter(|c| **c == b'\n').count(); let p = Reader::text(why.as_bytes()); self.tell(BAD, [p, line as u32, 0]); run().realloc(p, 0); None }
    fn next(&mut self) -> u8 { while self.s.get(self.at).is_some_and(|c| c.is_ascii_whitespace()) { self.at += 1 } self.s.get(self.at).copied().unwrap_or(0) }
    fn string(&mut self) -> Option<Vec<u8>> {
        self.at += 1; let mut o = vec![];
        loop { let Some(&c) = self.s.get(self.at) else { return self.bad("read_string() hit end of file") }; self.at += 1; match c {
            b'"' => return Some(o), b'\\' => { let Some(&c) = self.s.get(self.at) else { return self.bad("read_string() hit end of file") }; self.at += 1; match c {
                b'n' => o.push(10), b't' => o.push(9), b'r' => o.push(13), b'b' => o.push(8), b'f' => o.push(12),
                b'u' => { let n = self.s.get(self.at..self.at + 4).and_then(|h| u32::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()); let Some(n) = n else { return self.bad("read_string() hit end of file") }; self.at += 4; if n < 256 { o.push(n as u8) } else if n < 0x800 { o.extend([0xc0 | (n >> 6) as u8, 0x80 | (n & 63) as u8]) } else { o.extend([0xe0 | (n >> 12) as u8, 0x80 | (n >> 6 & 63) as u8, 0x80 | (n & 63) as u8]) } }
                c => o.push(c) } } c => o.push(c) } }
    }
    fn number(&mut self) -> Option<Value> {
        let from = self.at; while self.s.get(self.at).is_some_and(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) { self.at += 1 } if self.at >= self.s.len() && self.deep > 0 { return None }
        let s = std::str::from_utf8(&self.s[from..self.at]).unwrap_or(""); let Ok(v) = s.parse::<f64>() else { return self.bad("json decode_value() read unexpected character") }; let v = if v.abs() < 2147483648. || s.contains(['.', 'e', 'E']) { v } else { let n = s.bytes().filter(u8::is_ascii_digit).fold(0f32, |n, c| n * 10. + (c - b'0') as f32); (if v < 0. { -n } else { n }) as f64 }; let whole = !s.contains('.') && !s.contains("e-") && !s.contains("E-") && v.abs() < 2147483648.; Some(if whole { (3, v as i32 as u32) } else { (4, (v as f32).to_bits()) })
    }
    /// Reads over a value without telling anybody.
    fn skip(&mut self) -> Option<()> { let c = self.next(); match c { b'"' => { self.string()?; } b'{' | b'[' => { let mut deep = 0; loop { match self.next() { 0 => return self.bad("json decode_value() read unexpected character"), b'"' => { self.string()?; continue } b'{' | b'[' => deep += 1, b'}' | b']' => { deep -= 1; if deep == 0 { self.at += 1; break } } _ => {} } self.at += 1 } } _ => { self.value("")?; } } Some(()) }
    fn value(&mut self, name: &str) -> Option<Value> {
        let c = self.next(); let mut word = |w: &str, k: u32| if self.s[self.at..].starts_with(w.as_bytes()) { self.at += w.len(); Some((k, (k == 1) as u32)) } else { self.bad(&format!("expected \"{w}\"")) };
        match c {
            b't' => word("true", 1), b'f' => word("false", 2), b'n' => word("null", 0), b'"' => { let s = self.string()?; Some((5, Reader::text(&s))) } b'-' | b'0'..=b'9' => self.number(),
            b'{' | b'[' => self.nested(c == b'{', name), _ => self.bad("json decode_value() read unexpected character"),
        }
    }
    fn nested(&mut self, table: bool, name: &str) -> Option<Value> {
        let old = bytes(self.d, SIZE).to_vec(); let kind = 6 + table as u32; self.at += 1; self.deep += 1; let start = self.at; let out = self.path.clone(); let root = self.deep == 1;
        if !(root && table) { self.path = if root { "_root".into() } else if name.starts_with('[') { format!("{out}{name}") } else if out == "_root" || out.is_empty() { name.into() } else { format!("{out}.{name}") } }
        let own = self.path.clone(); let short = if root { "_root".to_string() } else { own.rsplit('.').next().unwrap_or("").to_string() }; let p = Reader::text(short.as_bytes()); self.tell(WILL, [p, kind, 0]);
        if peek(self.d + AS_TEXT) != 0 { self.at = start - 1; self.skip()?; let s = Reader::text(&self.s[start..self.at - 1].to_vec()); bytes(self.d, SIZE).copy_from_slice(&old); run().realloc(p, 0); self.path = out; self.deep -= 1; return Some((5, s)) }
        let end = if table { b'}' } else { b']' }; let mut last = String::new(); let mut n = 0u32;
        if self.next() == end { self.at += 1 } else { loop {
            if table { let here = if root { "_root".to_string() } else { own.clone() }; self.path = here;
                if self.next() != b'"' { return self.bad("decode_table expected '\"'") } let k = self.string()?; if self.next() != b':' { return self.bad("decode_table expected ':'") } self.at += 1; last = String::from_utf8_lossy(&k).into_owned(); let q = Reader::text(&k);
                if peek(self.d + KEY) != 0 && self.tell(KEY, [q, 0, 0]) == 0 { self.skip()? } else { let v = self.value(&last)?; self.tell(TABLE, [q, v.0, v.1]); if v.0 == 5 { run().realloc(v.1, 0); } } run().realloc(q, 0);
            } else { n += 1; if peek(self.d + INDEX) != 0 && self.tell(INDEX, [n, 0, 0]) == 0 { self.skip()? } else { let v = self.value(&format!("[{n}]"))?; self.tell(LIST, [n, v.0, v.1]); if v.0 == 5 { run().realloc(v.1, 0); } } }
            match self.next() { b',' => self.at += 1, c if c == end => { self.at += 1; break } _ => return self.bad(if table { "decode_table() didn't find '}'" } else { "decode_array() didn't find ']'" }) }
        } }
        self.path = if root && table { last } else { own }; let v = self.tell(DID, [p, kind, 0]); run().realloc(p, 0); bytes(self.d, SIZE).copy_from_slice(&old); self.path = out; self.deep -= 1; Some((kind, v))
    }
}
/// Returns 1 if all went well.
fn decode(d: u32, s: Vec<u8>, out: u32) -> u32 {
    run().cost(3000 + s.len() as u64 * 60); let mut r = Reader { s, at: 0, d, path: String::new(), deep: 0 }; if r.next() == 0 { r.bad::<()>("empty file"); return 0 } let simple = !matches!(r.next(), b'{' | b'['); let Some(v) = r.value("") else { return 0 };
    if simple { r.tell(LIST, [0, v.0, v.1]); } if r.next() != 0 { r.bad::<()>("decode_value() didn't run to end of file"); return 0 } if out != 0 { poke(out, v.0); poke(out + 4, v.1) } else if v.0 == 5 { run().realloc(v.1, 0); } 1
}
/// %.14g, as C writes it.
pub fn short(v: f64, digits: usize) -> String {
    if v == 0. { return if v.is_sign_negative() { "-0".into() } else { "0".into() } } if !v.is_finite() { return if v.is_nan() { "nan" } else if v > 0. { "inf" } else { "-inf" }.into() } let digits = digits.max(1); let s = format!("{v:.*e}", digits - 1); let (m, e) = s.split_once('e').unwrap(); let e: i32 = e.parse().unwrap();
    let cut = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() };
    if e < -4 || e >= digits as i32 { format!("{}e{}{:02}", cut(m), if e < 0 { '-' } else { '+' }, e.abs()) } else { cut(&format!("{v:.*}", (digits as i32 - 1 - e).max(0) as usize)) }
}
fn write(e: u32, s: &[u8]) { let p = Reader::text(s); run().cost(200 + s.len() as u64 * 10); guest(peek(e), [peek(e + 4), p, s.len() as u32, 0], &[]); run().realloc(p, 0); }
/// The functions of table 8. From the fourth on they are ours: those that an encoder gets.
pub fn call(e: u32, arg: &dyn Fn(u32) -> u32, float: &dyn Fn(usize) -> f32) -> Option<(u32, Option<f32>)> {
    let p = arg(0); let bits = if e > 2 { peek(p + 8) } else { 0 }; let (pretty, deep) = (bits & 1 != 0, bits >> 3); let line = |n: u32| format!("\n{}", "\t".repeat(n as usize));
    match e {
        0 => { poke(p, arg(1)); poke(p + 4, arg(2)); poke(p + 8, (arg(3) != 0) as u32); for i in 0..12 { poke(p + 12 + 4 * i, run().function(8, 3 + i)) } }
        1 => { let (f, u) = (arg(1), arg(2)); let b = run().take(1024); let mut s = vec![]; loop { let n = guest(f, [u, b, 1024, 0], &[]) as i32; if n <= 0 { break } s.extend_from_slice(bytes(b, n.min(1024) as u32)) } run().realloc(b, 0); return Some((decode(p, s, arg(3)), None)) }
        2 => { let s = arg(1); let mut n = 0; while bytes(s + n, 1)[0] != 0 { n += 1 } return Some((decode(p, bytes(s, n).to_vec(), arg(2)), None)) }
        3 | 6 => { poke(p + 8, bits & 1 | deep + 1 << 3); write(p, match (pretty && deep > 0, e) { (true, 3) => b" [", (true, _) => b" {", (_, 3) => b"[", _ => b"{" }) }
        4 | 7 => { let mut s = if bits & 6 != 0 { ",".to_string() } else { String::new() }; if pretty { s += &line(deep) } let mut s = s.into_bytes(); if e == 7 { s.push(b'"'); s.extend_from_slice(bytes(arg(1), arg(2))); s.extend(b"\":") } poke(p + 8, bits | if e == 4 { 4 } else { 2 }); if !s.is_empty() { write(p, &s) } }
        5 | 8 => { let d = deep.saturating_sub(1); poke(p + 8, bits & 1 | 6 | d << 3); let s = if pretty { line(d) } else { String::new() } + if e == 5 { "]" } else { "}" }; write(p, s.as_bytes()) }
        9 => write(p, b"null"), 10 => write(p, b"false"), 11 => write(p, b"true"), 12 => write(p, (arg(1) as i32).to_string().as_bytes()),
        13 => { let v = f64::from_bits(float(0).to_bits() as u64 | (float(1).to_bits() as u64) << 32); write(p, short(v, 14).as_bytes()) }
        14 => { let mut o = vec![b'"']; for &c in bytes(arg(1), arg(2)).iter() { match c { b'"' => o.extend(b"\\\""), b'\\' => o.extend(b"\\\\"), 10 => o.extend(b"\\n"), 9 => o.extend(b"\\t"), 13 => o.extend(b"\\r"), 8 => o.extend(b"\\b"), 12 => o.extend(b"\\f"), 0..=31 => o.extend(format!("\\u{c:04x}").bytes()), c => o.push(c) } } o.push(b'"'); write(p, &o) }
        _ => return None,
    }
    Some((0, None))
}
