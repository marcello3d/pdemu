//! Takes the instructions of the Playdate's processor apart: Thumb-2 for a Cortex-M7 with floats. The same as in ../../tools/playdate-cpu.c.
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum K {
    Bad, Dpi, Dpr, Shr, Movw, Movt, Adr, Ld, St, Ldd, Std, Ldm, Stm, Bc, Bl, Bx, Blx, Cbz, Tb, It, Nop, Mul, Mla, Mls, Umull, Smull, Umlal, Smlal, Udiv, Sdiv,
    Smul16, Sad, Smmul, Smulw, Ext, Clz, Rbit, Rev, Rev16, Revsh, Bfi, Bfx, Sbfx, Sat, Par, Sel, Pkh, Stx, Vld, Vst, Vldm, Vstm, Vrs, Vsr, Vrrs, Vsrr, Vmrs, Vmsr, Vimm,
    Vmla, Vmls, Vnmla, Vnmls, Vmul, Vnmul, Vadd, Vsub, Vdiv, Vfma, Vfms, Vfnma, Vfnms, Vmov, Vabs, Vneg, Vsqrt, Vcmp, Vcmp0, Vrint, Vfrom, Vto, Vfix, Vselect, Vmax, Vmin, Vmovd,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class { Alu, Mem, Fp, Mult, Jump, Divs }
/// `reads` and `writes`: which registers, for how long things take. Bits 0 to 15 are r, 16 the flags, 17 those of the floats, from 32 on s.
#[derive(Clone, Copy, Debug)]
pub struct Op { pub k: K, pub len: u32, pub d: usize, pub n: usize, pub m: usize, pub a: u32, pub s: u32, pub class: Class, pub imm: u32, pub lat: u32, pub w: u32, pub reads: u64, pub writes: u64 }
const FLAGS: u64 = 1 << 16;
const FPF: u64 = 1 << 17;
fn rb(r: usize) -> u64 { 1 << r }
fn sb(r: usize) -> u64 { if r < 32 { 1 << (32 + r) } else { 0 } }
fn sx(v: u32, n: u32) -> i32 { ((v << (32 - n)) as i32) >> (32 - n) }
fn wide_imm(i12: u32) -> (u32, usize) {
    let b = i12 & 255;
    if i12 >> 10 == 0 { return (match i12 >> 8 & 3 { 0 => b, 1 => b << 16 | b, 2 => b << 24 | b << 8, _ => b * 0x0101_0101 }, 2); }
    let v = (b | 128).rotate_right(i12 >> 7); (v, (v >> 31) as usize)
}
impl Op {
    fn new(len: u32) -> Op { Op { k: K::Bad, len, d: 0, n: 0, m: 0, a: 0, s: 0, class: Class::Alu, imm: 0, lat: 1, w: 0, reads: 0, writes: 0 } }
    // The flags are written unless inside IT: s = 1 for those, 2 for always.
    fn dp(mut self, imm: bool, k: u32, d: usize, n: usize, s: u32) -> Op {
        self.k = if imm { K::Dpi } else { K::Dpr }; self.a = k; self.d = d; self.n = n; self.s = s;
        if matches!(k, 0 | 4 | 8 | 13) && d == 15 && s != 0 { self.d = 16 }
        if (k == 2 || k == 3) && n == 15 { self.n = 16 } else { self.reads |= rb(n) }
        if self.d < 16 { self.writes |= rb(self.d) }
        if s != 0 { self.writes |= FLAGS }
        if k == 10 || k == 11 { self.reads |= FLAGS }
        self
    }
    fn imm(mut self, v: u32) -> Op { self.imm = v; self.m = 2; self }
    fn reg(mut self, m: usize) -> Op { self.m = m; self.reads |= rb(m); self }
    // kind: 0 1 2 = bytes as a power, + 4 with a sign. mode: 0 plain, 1 register, 2 written back before, 3 after
    fn ldst(mut self, load: bool, kind: u32, t: usize, n: usize, mode: u32, imm: u32, m: usize) -> Op {
        self.k = if load { K::Ld } else { K::St }; self.class = Class::Mem; self.lat = 2; self.d = t; self.n = n; self.a = mode; self.imm = imm; self.m = m; self.s = kind;
        self.reads = rb(n); if mode == 1 { self.reads |= rb(m) }
        if load { self.writes = rb(t) } else { self.reads |= rb(t) }
        if mode > 1 { self.writes |= rb(n) }
        self
    }
    fn many(mut self, load: bool, n: usize, list: u32, back: bool, down: bool) -> Op {
        self.k = if load { K::Ldm } else { K::Stm }; self.class = Class::Mem; self.lat = 2; self.n = n; self.imm = list; self.s = back as u32; self.a = down as u32; self.reads = rb(n);
        if load { self.writes |= list as u64 } else { self.reads |= list as u64 }
        if back { self.writes |= rb(n) }
        if list == 0 { self.k = K::Bad }
        self
    }
    fn jump(mut self, k: K, a: u32, to: u32) -> Op { self.k = k; self.class = Class::Jump; self.a = a; self.imm = to; if k == K::Bc && a != 14 { self.reads = FLAGS } if k == K::Bl { self.writes = rb(14) } self }
    fn one(mut self, k: K, d: usize, m: usize) -> Op { self.k = k; self.d = d; self.m = m; self.reads = rb(m); self.writes = rb(d); self }
}
fn vfp(o: Op, a: u32, b: u32) -> Op {
    let mut o = o; let bad = Op::new(4);
    let (dd, vn, vd, dbl, nn, mm, vm) = (a >> 6 & 1, a & 15, b >> 12, b >> 8 & 1 == 1, b >> 7 & 1, b >> 5 & 1, b & 15);
    let d = (if dbl { dd << 4 | vd } else { vd << 1 | dd }) as usize; let n = (vn << 1 | nn) as usize; let m = (vm << 1 | mm) as usize;
    let pair = |r: usize| if dbl { sb(r * 2) | sb(r * 2 + 1) } else { sb(r) };
    o.class = Class::Fp; o.d = d; o.n = n; o.m = m; o.lat = 3; o.s = dbl as u32;
    // There are sixteen doubles.
    let far = |r: u32| dbl && r > 15;
    if a & 0xfe00 == 0xec00 {
        if a & 0xffe0 == 0xec40 {
            let l = a >> 4 & 1 == 1; let s = if dbl { (mm << 4 | vm) as usize * 2 } else { m }; if s > 30 { return bad }
            o.k = if l { K::Vrrs } else { K::Vsrr }; o.d = vd as usize; o.n = vn as usize; o.m = s; o.class = Class::Mem; o.lat = if l { 3 } else { 1 };
            let (r, v) = (rb(o.d) | rb(o.n), sb(s) | sb(s + 1)); if l { o.reads = v; o.writes = r } else { o.reads = r; o.writes = v } return o;
        }
        let (p, u, w, l) = (a >> 8 & 1, a >> 7 & 1, a >> 5 & 1, a >> 4 & 1 == 1); let imm = (b & 255) * 4; o.n = vn as usize; o.class = Class::Mem; o.lat = 2;
        if p == 1 && w == 0 {
            if far(d as u32) { return bad }
            o.k = if l { K::Vld } else { K::Vst }; o.imm = if u == 1 { imm } else { imm.wrapping_neg() }; if l { o.writes = pair(d) } else { o.reads = pair(d) } o.reads |= rb(o.n); return o;
        }
        let mut k = b & 255; o.k = if l { K::Vldm } else { K::Vstm }; if dbl { o.d = d * 2; k &= !1 } o.imm = k; o.a = w; o.s = p;
        if k == 0 || o.d + k as usize > 32 { return bad }
        for i in 0..k as usize { if l { o.writes |= sb(o.d + i) } else { o.reads |= sb(o.d + i) } }
        o.reads |= rb(o.n); if w == 1 { o.writes |= rb(o.n) } return o;
    }
    if a >> 8 == 0xee && b & 0x10 != 0 {
        let k = a >> 4 & 15; o.class = Class::Alu; o.lat = 1; o.d = vd as usize;
        if dbl { if nn == 1 || k > 3 { return bad } o.n = vn as usize * 2 + (k >> 1 & 1) as usize; o.k = if k & 1 == 1 { K::Vrs } else { K::Vsr } }
        else { match k { 0 => o.k = K::Vsr, 1 => o.k = K::Vrs, 14 => { o.k = K::Vmsr; o.reads = rb(o.d); o.writes = FPF; return o } 15 => { o.k = K::Vmrs; o.reads = FPF; o.writes = if vd == 15 { FLAGS } else { rb(o.d) }; return o } _ => return bad } }
        if o.k == K::Vsr { o.reads = rb(o.d); o.writes = sb(o.n) } else { o.reads = sb(o.n); o.writes = rb(o.d) }
        return o;
    }
    if dbl {
        if a & 0xffbf == 0xeeb0 && b & 0xd0 == 0x40 && dd == 0 && mm == 0 { o.k = K::Vmovd; o.d = d * 2; o.m = vm as usize * 2; o.reads = sb(o.m) | sb(o.m + 1); o.writes = sb(o.d) | sb(o.d + 1); o.lat = 1; return o }
        return bad;
    }
    let op = b >> 6 & 1 == 1; o.reads = sb(n) | sb(m); o.writes = sb(d);
    let mut set = |k: K, lat: u32| { o.k = k; o.lat = lat; };
    if a >> 8 == 0xfe {
        if a & 0x80 == 0 { set(K::Vselect, 3); o.a = a >> 4 & 3; o.reads |= FLAGS; return o }
        if a & 0x30 == 0 { set(if op { K::Vmin } else { K::Vmax }, 3); return o }
        if a & 0x3c == 0x38 { set(K::Vrint, 3); o.a = a & 3; o.reads = sb(m); return o }
        if a & 0x3c == 0x3c { set(K::Vto, 3); o.a = a & 3; o.s = nn; o.reads = sb(m); return o }
        return bad;
    }
    let more = sb(d);
    match a >> 4 & 0xb {
        0 => { set(if op { K::Vmls } else { K::Vmla }, 6); o.reads |= more; return o }
        1 => { set(if op { K::Vnmla } else { K::Vnmls }, 6); o.reads |= more; return o }
        2 => { set(if op { K::Vnmul } else { K::Vmul }, 3); return o }
        3 => { set(if op { K::Vsub } else { K::Vadd }, 3); return o }
        8 => { set(K::Vdiv, 16); o.class = Class::Divs; return o }
        9 => { set(if op { K::Vfnma } else { K::Vfnms }, 5); o.reads |= more; return o }
        10 => { set(if op { K::Vfms } else { K::Vfma }, 5); o.reads |= more; return o }
        _ => {}
    }
    if !op { let i = (a & 15) << 4 | (b & 15); set(K::Vimm, 1); o.imm = (i >> 7) << 31 | (if i >> 6 & 1 == 1 { 0x1f } else { 0x20 }) << 25 | (i & 63) << 19; o.reads = 0; return o }
    o.reads = sb(m); let hi = b >> 7 & 1 == 1;
    match a & 15 {
        0 => { o.k = if hi { K::Vabs } else { o.lat = 1; o.class = Class::Alu; K::Vmov } }
        1 => if hi { o.k = K::Vsqrt; o.class = Class::Divs; o.lat = 14 } else { o.k = K::Vneg },
        4 => { o.k = K::Vcmp; o.reads |= sb(d); o.writes = FPF; o.lat = 4 }
        5 => { o.k = K::Vcmp0; o.reads = sb(d); o.writes = FPF; o.lat = 4 }
        6 => { o.k = K::Vrint; o.a = if hi { 4 } else { 1 } }
        7 if !hi => { o.k = K::Vrint; o.a = 1 }
        8 => { o.k = K::Vfrom; o.s = hi as u32 }
        12 | 13 => { o.k = K::Vto; o.s = a & 1; o.a = if hi { 4 } else { 1 } }
        10 | 11 | 14 | 15 => { let size = if hi { 32 } else { 16 }; let f = (b & 15) << 1 | mm; if f > size { return bad } o.k = K::Vfix; o.s = a & 1; o.a = a >> 2 & 1; o.w = size; o.imm = size - f; o.reads = sb(d) }
        _ => return bad,
    }
    o
}
/// One instruction, `a` and `b` being the two half words at `p`.
pub fn decode(a: u32, b: u32, p: u32) -> Op {
    let o = Op::new(2); let bad = o; let r = |v: u32| v as usize;
    if a < 0xe800 {
        let (d, n, m, i5, e) = (r(a & 7), r(a >> 3 & 7), r(a >> 6 & 7), a >> 6 & 31, r(a >> 8 & 7));
        return match a >> 11 {
            t @ 0..=2 => { let mut o = o.reg(n).dp(false, 2, d, 15, 1); o.imm = t << 8 | (if i5 != 0 { i5 } else if t != 0 { 32 } else { 0 }); o }
            3 => { let k = if a & 0x200 != 0 { 13 } else { 8 }; if a & 0x400 != 0 { o.imm(m as u32).dp(true, k, d, n, 1) } else { o.reg(m).dp(false, k, d, n, 1) } }
            4 => o.imm(a & 255).dp(true, 2, e, 15, 1),
            5 => o.imm(a & 255).dp(true, 13, 15, e, 2),
            6 => o.imm(a & 255).dp(true, 8, e, e, 1),
            7 => o.imm(a & 255).dp(true, 13, e, e, 1),
            8 if a & 0x400 != 0 => {
                let (dd, mm) = (r((a >> 4 & 8) | (a & 7)), r(a >> 3 & 15));
                match a >> 8 & 3 {
                    0 => { let mut o = o.reg(mm).dp(false, 8, dd, dd, 0); if dd == 15 { o.class = Class::Jump } o }
                    1 => o.reg(mm).dp(false, 13, 15, dd, 2),
                    2 => { let mut o = o.reg(mm).dp(false, 2, dd, 15, 0); if dd == 15 { o.class = Class::Jump } o }
                    _ => { let mut o = o.reg(mm); o.class = Class::Jump; o.k = if a & 128 != 0 { o.writes = rb(14); K::Blx } else { K::Bx }; o }
                }
            }
            8 => {
                let x = o.reg(n);
                match a >> 6 & 15 {
                    0 => x.dp(false, 0, d, d, 1), 1 => x.dp(false, 4, d, d, 1),
                    q @ (2 | 3 | 4 | 7) => { let mut o = x; o.k = K::Shr; o.a = if q == 7 { 3 } else { q - 2 }; o.d = d; o.n = d; o.s = 1; o.reads |= rb(d); o.writes = rb(d) | FLAGS; o }
                    5 => x.dp(false, 10, d, d, 1), 6 => x.dp(false, 11, d, d, 1), 8 => x.dp(false, 0, 15, d, 2), 9 => o.imm(0).dp(true, 14, d, n, 1),
                    10 => x.dp(false, 13, 15, d, 2), 11 => x.dp(false, 8, 15, d, 2), 12 => x.dp(false, 2, d, d, 1),
                    13 => { let mut o = x; o.k = K::Mul; o.class = Class::Mult; o.lat = 2; o.d = d; o.n = n; o.m = d; o.s = 1; o.reads |= rb(d); o.writes = rb(d) | FLAGS; o }
                    14 => x.dp(false, 1, d, d, 1), _ => x.dp(false, 3, d, 15, 1),
                }
            }
            9 => o.ldst(true, 2, e, 15, 0, (a & 255) * 4, 0),
            10 | 11 => { let k = a >> 9 & 7; o.ldst(k >= 3, [2, 1, 0, 4, 2, 1, 0, 5][r(k)], d, n, 1, 0, m) }
            12 => o.ldst(false, 2, d, n, 0, i5 * 4, 0), 13 => o.ldst(true, 2, d, n, 0, i5 * 4, 0),
            14 => o.ldst(false, 0, d, n, 0, i5, 0), 15 => o.ldst(true, 0, d, n, 0, i5, 0),
            16 => o.ldst(false, 1, d, n, 0, i5 * 2, 0), 17 => o.ldst(true, 1, d, n, 0, i5 * 2, 0),
            18 => o.ldst(false, 2, e, 13, 0, (a & 255) * 4, 0), 19 => o.ldst(true, 2, e, 13, 0, (a & 255) * 4, 0),
            20 => { let mut o = o; o.k = K::Adr; o.d = e; o.imm = (a & 255) * 4; o.writes = rb(e); o }
            21 => o.imm((a & 255) * 4).dp(true, 8, e, 13, 0),
            22 | 23 => {
                if a & 0xff00 == 0xb000 { return o.imm((a & 127) * 4).dp(true, if a & 128 != 0 { 13 } else { 8 }, 13, 13, 0) }
                if a & 0xf500 == 0xb100 { let mut o = o.jump(K::Cbz, a >> 11 & 1, p + 4 + ((a >> 9 & 1) << 6 | (a >> 3 & 31) << 1)); o.n = d; o.reads = rb(d); return o }
                if a & 0xff00 == 0xb200 { let mut o = o.one(K::Ext, d, n); o.a = [5, 4, 1, 0][r(a >> 6 & 3)]; o.n = 15; return o }
                if a & 0xfe00 == 0xb400 { return o.many(false, 13, (a & 255) | (a >> 8 & 1) << 14, true, true) }
                if a & 0xfe00 == 0xbc00 { return o.many(true, 13, (a & 255) | (a >> 8 & 1) << 15, true, false) }
                if a & 0xff00 == 0xba00 { return match a >> 6 & 3 { 0 => o.one(K::Rev, d, n), 1 => o.one(K::Rev16, d, n), 3 => o.one(K::Revsh, d, n), _ => bad } }
                if a & 0xff00 == 0xbf00 { let mut o = o; if a & 15 != 0 { o.k = K::It; o.imm = a & 255 } else { o.k = K::Nop } return o }
                if a & 0xffe0 == 0xb660 { let mut o = o; o.k = K::Nop; return o }
                bad
            }
            24 => o.many(false, e, a & 255, true, false),
            25 => o.many(true, e, a & 255, a >> e & 1 == 0, false),
            26 | 27 => if a >> 8 & 15 >= 14 { bad } else { o.jump(K::Bc, a >> 8 & 15, (p + 4).wrapping_add_signed(sx(a & 255, 8) * 2)) },
            _ => o.jump(K::Bc, 14, (p + 4).wrapping_add_signed(sx(a & 0x7ff, 11) * 2)),
        };
    }
    let o = Op::new(4); let bad = o; let (n, d, t, m) = (r(a & 15), r(b >> 8 & 15), r(b >> 12), r(b & 15));
    if a & 0xec00 == 0xec00 && b >> 9 & 7 == 5 { return vfp(o, a, b) }
    if a & 0xfe00 == 0xe800 {
        let (w, l) = (a >> 5 & 1, a >> 4 & 1 == 1);
        if a & 0x40 == 0 { return if matches!(a >> 7 & 3, 1 | 2) { o.many(l, n, b, w == 1, a >> 7 & 3 == 2) } else { bad } }
        if a & 0xfff0 == 0xe8d0 && b & 0xffe0 == 0xf000 { let mut o = o.jump(K::Tb, b >> 4 & 1, 0); o.n = n; o.m = m; o.reads = rb(n) | rb(m); return o }
        let (pp, u) = (a >> 8 & 1, a >> 7 & 1); let imm = (b & 255) * 4;
        // Reading and writing for a number that two share. Nobody comes in between here, so it always works.
        if a & 0xfff0 == 0xe850 { return o.ldst(true, 2, t, n, 0, imm, 0) }
        if a & 0xfff0 == 0xe8d0 && matches!(b & 0xfff, 0xf4f | 0xf5f) { return o.ldst(true, b >> 4 & 1, t, n, 0, 0, 0) }
        if a & 0xfff0 == 0xe8c0 && matches!(b & 0xff0, 0xf40 | 0xf50) { let mut o = o; o.k = K::Stx; o.class = Class::Mem; o.lat = 2; o.n = n; o.d = t; o.m = m; o.s = b >> 4 & 1; o.reads = rb(n) | rb(t); o.writes = rb(m); return o }
        if a & 0xfff0 == 0xe840 { let mut o = o; o.k = K::Stx; o.class = Class::Mem; o.lat = 2; o.n = n; o.d = t; o.m = d; o.s = 2; o.imm = imm; o.reads = rb(n) | rb(t); o.writes = rb(d); return o }
        if pp == 0 && w == 0 { return bad }
        let mut o = o; o.k = if l { K::Ldd } else { K::Std }; o.class = Class::Mem; o.lat = 2; o.n = n; o.d = t; o.m = d; o.imm = if u == 1 { imm } else { imm.wrapping_neg() }; o.a = if pp == 0 { 3 } else if w == 1 { 2 } else { 0 };
        if t == 15 || d == 15 { return bad }
        o.reads = rb(n); let v = rb(t) | rb(d); if l { o.writes = v } else { o.reads |= v } if w == 1 { o.writes |= rb(n) } return o;
    }
    if a & 0xfe00 == 0xea00 {
        let (k, s, mut ty, mut am) = (a >> 5 & 15, (a >> 4 & 1) * 2, b >> 4 & 3, (b >> 12 & 7) << 2 | (b >> 6 & 3));
        if k == 6 { let mut o = o.one(K::Pkh, d, m); o.n = n; o.a = ty >> 1; o.imm = am; o.reads |= rb(n); return o }
        if !matches!(k, 0..=4 | 8 | 10 | 11 | 13 | 14) { return bad }
        let mut o = o.reg(m).dp(false, k, d, n, s);
        if am == 0 && ty != 0 { if ty == 3 { ty = 4; o.reads |= FLAGS } else { am = 32 } }
        o.imm = ty << 8 | am; return o;
    }
    if a & 0xf800 == 0xf000 {
        let i = a >> 10 & 1;
        if b & 0x8000 != 0 {
            if b & 0x5000 == 0 {
                let c = a >> 6 & 15;
                if c < 14 { return o.jump(K::Bc, c, (p + 4).wrapping_add_signed(sx(i << 20 | (b >> 11 & 1) << 19 | (b >> 13 & 1) << 18 | (a & 63) << 12 | (b & 0x7ff) << 1, 21))) }
                let mut o = o;
                if a & 0xfff0 == 0xf3e0 { o.k = K::Movw; o.d = d; o.writes = rb(d); return o } // mrs: 0
                if a & 0xfff0 == 0xf7f0 { return bad } // udf
                o.k = K::Nop; return o;
            }
            if b & 0x1000 == 0 { return bad }
            let (i1, i2) = ((b >> 13 & 1 ^ i) ^ 1, (b >> 11 & 1 ^ i) ^ 1);
            return o.jump(if b & 0x4000 != 0 { K::Bl } else { K::Bc }, 14, (p + 4).wrapping_add_signed(sx(i << 24 | i1 << 23 | i2 << 22 | (a & 0x3ff) << 12 | (b & 0x7ff) << 1, 25)));
        }
        let i12 = i << 11 | (b >> 12 & 7) << 8 | (b & 255);
        if a & 0x200 == 0 {
            let k = a >> 5 & 15; if !matches!(k, 0..=4 | 8 | 10 | 11 | 13 | 14) { return bad }
            let (v, c) = wide_imm(i12); let mut o = o.dp(true, k, d, n, (a >> 4 & 1) * 2); o.imm = v; o.m = c; return o;
        }
        let mut o = o; o.d = d; o.n = n; o.writes = rb(d); o.reads = rb(n); let (lsb, w) = ((b >> 12 & 7) << 2 | (b >> 6 & 3), b & 31);
        match a >> 4 & 31 {
            0 | 10 => { let down = a >> 7 & 1 == 1; if n == 15 { o.k = K::Adr; o.reads = 0; o.imm = if down { i12.wrapping_neg() } else { i12 } } else { o.k = K::Dpi; o.m = 2; o.imm = i12; o.a = if down { 13 } else { 8 } } }
            4 => { o.k = K::Movw; o.reads = 0; o.imm = (n as u32) << 12 | i12 }
            12 => { o.k = K::Movt; o.reads = rb(d); o.imm = (n as u32) << 28 | i12 << 16 }
            16 | 18 | 24 | 26 => { o.a = a >> 7 & 1; o.s = a >> 5 & 1; o.m = r(lsb); o.imm = w; o.k = if o.s == 1 && lsb == 0 { K::Bad } else { K::Sat } }
            20 => { o.k = K::Sbfx; o.m = r(lsb); o.imm = w + 1; if lsb + w > 31 { return bad } }
            28 => { o.k = K::Bfx; o.m = r(lsb); o.imm = w + 1; if lsb + w > 31 { return bad } }
            22 => { if w < lsb { return bad } o.k = K::Bfi; o.m = r(lsb); o.imm = w - lsb + 1; o.reads = rb(d); if n != 15 { o.reads |= rb(n) } }
            _ => return bad,
        }
        return o;
    }
    if a & 0xfe00 == 0xf800 {
        let (l, z, sg) = (a >> 4 & 1 == 1, a >> 5 & 3, a >> 8 & 1); let k = z | sg << 2; if z == 3 || (sg == 1 && (!l || z == 2)) { return bad }
        if l && t == 15 && z != 2 { let mut o = o; o.k = K::Nop; return o } // only fetching ahead
        if l && n == 15 { let i = b & 0xfff; return o.ldst(true, k, t, 15, 0, if a & 0x80 != 0 { i } else { i.wrapping_neg() }, 0) }
        if a & 0x80 != 0 { return o.ldst(l, k, t, n, 0, b & 0xfff, 0) }
        if b & 0x800 != 0 { let (pp, u, w) = (b >> 10 & 1, b >> 9 & 1, b >> 8 & 1); let i = b & 255; return o.ldst(l, k, t, n, if pp == 0 { 3 } else if w == 1 { 2 } else { 0 }, if u == 1 { i } else { i.wrapping_neg() }, 0) }
        return if b & 0x7c0 == 0 { o.ldst(l, k, t, n, 1, b >> 4 & 3, m) } else { bad };
    }
    if a & 0xff00 == 0xfa00 {
        if b & 0xf000 != 0xf000 { return bad }
        let mut o = o; o.d = d; o.n = n; o.m = m; o.writes = rb(d); o.reads = rb(n) | rb(m); let k = a >> 4 & 15;
        if b & 0x80 == 0 && a & 0x80 == 0 { o.k = K::Shr; o.a = k >> 1; o.s = (k & 1) * 2; if k & 1 == 1 { o.writes |= FLAGS } return o }
        if a & 0x80 == 0 { o.a = match k { 0 => 5, 1 => 1, 4 => 4, 5 => 0, 3 if n == 15 => 6, _ => return bad }; o.k = K::Ext; o.imm = (b >> 4 & 3) * 8; if n == 15 { o.reads = rb(m) } return o }
        let x = b >> 4 & 15;
        if x & 8 == 0 { o.k = K::Par; o.a = k & 7; o.imm = x; return if !matches!(o.a, 0 | 1 | 4 | 5) || x & 3 == 3 || k > 7 + 8 { bad } else { o } }
        o.k = match (k, x) { (9, 8) => K::Rev, (9, 9) => K::Rev16, (9, 10) => K::Rbit, (9, 11) => K::Revsh, (10, 8) => K::Sel, (11, 8) => K::Clz, _ => return bad };
        return o;
    }
    if a & 0xff80 == 0xfb00 {
        let (k, x) = (a >> 4 & 7, b >> 4 & 15); let mut o = o; o.class = Class::Mult; o.lat = 2; o.d = d; o.n = n; o.m = m; o.a = t as u32; o.s = x; o.writes = rb(d); o.reads = rb(n) | rb(m); if t != 15 { o.reads |= rb(t) }
        o.k = match k { 0 => { o.s = 0; if x == 1 { K::Mls } else if x != 0 { return bad } else if t == 15 { K::Mul } else { K::Mla } } 1 => K::Smul16, 3 => K::Smulw, 5 => K::Smmul, 7 if x == 0 => K::Sad, _ => return bad };
        return o;
    }
    if a & 0xff80 == 0xfb80 {
        let k = a >> 4 & 7; let mut o = o; o.class = Class::Mult; o.lat = 2; o.n = n; o.m = m; o.d = d; o.a = t as u32; o.reads = rb(n) | rb(m); o.writes = rb(d) | rb(t);
        if k == 1 || k == 3 { o.k = if k == 1 { K::Sdiv } else { K::Udiv }; o.class = Class::Divs; o.lat = 8; o.writes = rb(d); return o }
        if b & 0xf0 != 0 { return bad }
        o.k = match k { 0 => K::Smull, 2 => K::Umull, 4 => K::Smlal, 6 => K::Umlal, _ => return bad }; if k >= 4 { o.reads |= rb(d) | rb(t) }
        return o;
    }
    bad
}
