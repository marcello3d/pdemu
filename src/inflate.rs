//! Unpacks zlib data: the pictures and fonts of a game are packed that way.
struct Bits<'a> { b: &'a [u8], at: usize, held: u32, n: u32 }
impl Bits<'_> {
    fn take(&mut self, n: u32) -> Option<u32> { while self.n < n { self.held |= (*self.b.get(self.at)? as u32) << self.n; self.at += 1; self.n += 8 } let v = self.held & ((1 << n) - 1); self.held >>= n; self.n -= n; Some(v) }
}
/// How many codes there are of each length, and what they stand for, in order.
struct Codes { count: [u16; 16], what: Vec<u16> }
impl Codes {
    fn new(lengths: &[u8]) -> Codes {
        let mut count = [0u16; 16]; for &l in lengths { count[l as usize] += 1 } count[0] = 0;
        let what = (1..16).flat_map(|l| lengths.iter().enumerate().filter(move |(_, &k)| k == l).map(|(i, _)| i as u16)).collect(); Codes { count, what }
    }
    fn read(&self, b: &mut Bits) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for l in 1..16 { code |= b.take(1)? as i32; let n = self.count[l] as i32; if code - first < n { return self.what.get((index + code - first) as usize).copied() } index += n; first = (first + n) << 1; code <<= 1 }
        None
    }
}
const LONG: [(u16, u8); 29] = [(3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0)];
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
/// `None` if the data is damaged, or longer than `most`.
pub fn zlib(b: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut b = Bits { b: b.get(2..)?, at: 0, held: 0, n: 0 }; let mut o: Vec<u8> = vec![];
    loop {
        let last = b.take(1)?;
        let (long, far) = match b.take(2)? {
            0 => { b.held = 0; b.n = 0; let n = u16::from_le_bytes(b.b.get(b.at..b.at + 2)?.try_into().unwrap()) as usize; o.extend(b.b.get(b.at + 4..b.at + 4 + n)?); b.at += 4 + n; if o.len() > most { return None } if last == 1 { return Some(o) } continue }
            1 => { let mut l = [8u8; 288]; l[144..256].fill(9); l[256..280].fill(7); (Codes::new(&l), Codes::new(&[5; 30])) }
            2 => {
                let (nl, nd, nc) = (b.take(5)? as usize + 257, b.take(5)? as usize + 1, b.take(4)? as usize + 4); let mut c = [0u8; 19]; for &i in &ORDER[..nc] { c[i] = b.take(3)? as u8 }
                let c = Codes::new(&c); let mut l: Vec<u8> = vec![];
                while l.len() < nl + nd { match c.read(&mut b)? { 16 => { let v = *l.last()?; for _ in 0..3 + b.take(2)? { l.push(v) } } 17 => for _ in 0..3 + b.take(3)? { l.push(0) }, 18 => for _ in 0..11 + b.take(7)? { l.push(0) }, v => l.push(v as u8) } }
                (Codes::new(&l[..nl]), Codes::new(&l[nl..nl + nd]))
            }
            _ => return None,
        };
        loop {
            match long.read(&mut b)? {
                v @ 0..=255 => o.push(v as u8), 256 => break,
                v => {
                    let (base, more) = *LONG.get(v as usize - 257)?; let n = base as usize + b.take(more as u32)? as usize;
                    let d = far.read(&mut b)? as u32; if d > 29 { return None } let back = if d < 4 { d as usize + 1 } else { let more = d / 2 - 1; ((2 + (d & 1)) << more) as usize + 1 + b.take(more)? as usize };
                    if back > o.len() { return None } for _ in 0..n { o.push(o[o.len() - back]) }
                }
            }
            if o.len() > most { return None }
        }
        if last == 1 { return Some(o) }
    }
}
