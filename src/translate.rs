//! Turns the machine code of a program into a WebAssembly module, once, before it runs. Every function becomes a function, loops become loops, and
//! registers live in locals. What a run of instructions costs by itself is worked out here; what depends on the caches is counted by the code.
use crate::{decode::*, layout::*};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

// ---- Names for the locals: r0 to r14 are 0 to 14, s0 to s31 are 32 to 63.
const NZ: usize = 16; const CF: usize = 17; const VF: usize = 18; const FNZ: usize = 19; const FCF: usize = 20; const FVF: usize = 21;
const T0: usize = 22; const T1: usize = 23; const T2: usize = 24; const T3: usize = 25; const CA: usize = 26; const CB: usize = 27; const STATE: usize = 28;
const S: usize = 32; const L0: usize = 64; const L1: usize = 65; const X0: usize = 66; const X1: usize = 67; const FA: usize = 68; const FB: usize = 69; const X2: usize = 70; const GA: usize = 71; const GB: usize = 72; const NAMES: usize = 73; // what was compared last, and what the flags speak of
const REGS: u64 = 0xffff_ffff_0000_7fff;
const LOST: u64 = 0x0000_ffff_0000_000f; // what a function may change without asking: r0 to r3, s0 to s15
const GE: u32 = 15; const GLOBALS: u32 = 48;
// What the emulator does itself, see run.rs. `READS` is the first function of each module.
const MISS_I: u32 = 0; const MISS_D: u32 = 1; const WROTE: u32 = 2; const HOST: u32 = 3; const ABSENT: u32 = 4; const READS: u32 = 5;

fn leb(o: &mut Vec<u8>, mut v: u64) { loop { let b = (v & 127) as u8; v >>= 7; if v == 0 { o.push(b); return } o.push(b | 128) } }
fn sleb(o: &mut Vec<u8>, mut v: i64) { loop { let b = (v & 127) as u8; v >>= 7; if (v == 0 && b & 64 == 0) || (v == -1 && b & 64 != 0) { o.push(b); return } o.push(b | 128) } }

#[derive(Clone, Copy, PartialEq)] enum Cmp { No, Int, Float }
/// Writes one function.
struct W { o: Vec<u8>, at: [u32; NAMES], locals: Vec<u8>, uses: u64, defs: u64, cmp: Cmp, fcmp: bool }
impl W {
    fn new() -> W { W { o: vec![], at: [0; NAMES], locals: vec![], uses: 0, defs: 0, cmp: Cmp::No, fcmp: false } }
    fn local(&mut self, v: usize) -> u32 {
        if self.at[v] == 0 { self.locals.push(match v { 32..=63 | X0 | X1 | X2 | FA | FB | GA | GB => 0x7d, L0 | L1 => 0x7e, _ => 0x7f }); self.at[v] = self.locals.len() as u32 }
        self.at[v]
    }
    fn b(&mut self, b: &[u8]) -> &mut W { self.o.extend_from_slice(b); self }
    fn u(&mut self, v: u32) -> &mut W { leb(&mut self.o, v as u64); self }
    fn get(&mut self, v: usize) -> &mut W { if v < 64 { self.uses |= (1 << v) & !self.defs } let l = self.local(v); self.b(&[0x20]).u(l) }
    fn set(&mut self, v: usize) -> &mut W { if v < 64 { self.defs |= 1 << v } let l = self.local(v); self.b(&[0x21]).u(l) }
    fn tee(&mut self, v: usize) -> &mut W { if v < 64 { self.defs |= 1 << v } let l = self.local(v); self.b(&[0x22]).u(l) }
    fn c(&mut self, v: u32) -> &mut W { self.o.push(0x41); sleb(&mut self.o, v as i32 as i64); self }
    fn cl(&mut self, v: i64) -> &mut W { self.o.push(0x42); sleb(&mut self.o, v); self }
    fn cf(&mut self, v: f32) -> &mut W { self.o.push(0x43); self.b(&v.to_bits().to_le_bytes()) }
    fn cy(&mut self) -> &mut W { self.b(&[0x20, 0]) }
    fn set_cy(&mut self) -> &mut W { self.b(&[0x21, 0]) }
    fn cost(&mut self, n: i32) { if n != 0 { self.cy().c(n as u32).b(&[0x6a]).set_cy(); } }
    fn global(&mut self, set: bool, g: u32) -> &mut W { self.b(&[if set { 0x24 } else { 0x23 }]).u(g) }
    fn load(&mut self, op: u8, off: u32) -> &mut W { self.b(&[op, 0]).u(off) }
    // ---- What waits for memory.
    /// The next 32 bytes of the program. Which ones is known.
    fn fetch(&mut self, line: u32, words: u32) {
        let s = ITAG + (line & 63) * 8;
        self.c(0).load(0x28, s).c(line).b(&[0x47]).c(0).load(0x28, s + 4).c(line).b(&[0x47, 0x71, 0x04, 0x40]);
        self.c(line).c(words).cy().b(&[0x10]).u(MISS_I).set_cy().b(&[0x0b]);
    }
    fn look(&mut self) { // is the line of T0 there?
        self.get(T0).c(5).b(&[0x76, 0xfd, 0x11]).get(T0).c(1).b(&[0x76]).c(0x1f0).b(&[0x71, 0xfd, 0x00, 4]).u(DTAG).b(&[0xfd, 0x37, 0xfd, 0x53, 0x45, 0x04, 0x40]);
        self.get(T0).c(5).b(&[0x76]).cy().b(&[0x10]).u(MISS_D).set_cy().b(&[0x0b]);
    }
    /// Reading `bytes` from T0 on.
    fn reads(&mut self, bytes: u32) {
        if bytes > 4 { self.get(T0).c(bytes).cy().b(&[0x10]).u(READS).set_cy(); return }
        self.get(T0).c(FAST).b(&[0x49, 0x04, 0x40]); self.look(); self.b(&[0x0b]);
    }
    /// Writing n words, or one that is `small`, to T0.
    fn writes(&mut self, n: u32, small: bool) {
        self.get(T0).c(FAST).b(&[0x49, 0x04, 0x40]).get(T0).c(n).cy().b(&[0x10]).u(WROTE).set_cy(); if small { self.b(&[0x05]).cost(2); } self.b(&[0x0b]);
    }
    // ---- Asking the flags: one of the 14 conditions as 0 or 1.
    fn cond(&mut self, c: u32) {
        let mut not = c & 1 == 1; let k = c >> 1;
        match (self.cmp, k) {
            (Cmp::Int, 0 | 1 | 4 | 5 | 6) => { self.get(CA).get(CB).b(&[match k { 0 => if not { 0x47 } else { 0x46 }, 1 => if not { 0x49 } else { 0x4f }, 4 => if not { 0x4d } else { 0x4b }, 5 => if not { 0x48 } else { 0x4e }, _ => if not { 0x4c } else { 0x4a } }]); not = false }
            (Cmp::Int, 2) => { self.get(CA).get(CB).b(&[0x6b]).c(0).b(&[0x48]); }
            (Cmp::Float, 3) => { self.get(GA).get(GA).b(&[0x5c]).get(GB).get(GB).b(&[0x5c, 0x72]); }
            (Cmp::Float, _) => { self.get(GA).get(GB).b(&[match k { 0 => 0x5b, 1 | 2 => 0x5d, 4 => 0x5f, 5 => 0x60, _ => 0x5e }]); not ^= k == 1 || k == 4 }
            (_, 0) => { self.get(NZ).b(&[0x45]); }
            (_, 1) => { self.get(CF); }
            (_, 2) => { self.get(NZ).c(0).b(&[0x48]); }
            (_, 3) => { self.get(VF); }
            (_, 4) => { self.get(NZ).c(0).b(&[0x47]).get(CF).b(&[0x71]); }
            (_, 5) => { self.get(NZ).c(0).b(&[0x48]).get(VF).b(&[0x46]); }
            _ => { self.get(NZ).c(0).b(&[0x48]).get(VF).b(&[0x46]).get(NZ).c(0).b(&[0x47, 0x71]); }
        }
        if not { self.b(&[0x45]); }
    }
    fn reg(&mut self, r: usize, p: u32) -> &mut W { if r == 15 { self.c(p + 4) } else { self.get(r) } }
    /// Leaves v shifted by t and n; with `carry` also sets the carry.
    fn shifted(&mut self, m: usize, t: u32, n: u32, p: u32, carry: bool) {
        self.reg(m, p); if n == 0 && t != 4 { return }
        if carry { self.tee(T2); }
        match t {
            4 => { if !carry { self.tee(T2); } self.c(1).b(&[0x76]).get(CF).c(31).b(&[0x74, 0x72]); if carry { self.get(T2).c(1).b(&[0x71]).set(CF); } }
            3 => { self.c(n & 31).b(&[0x78]); if carry { self.tee(T3).c(31).b(&[0x76]).set(CF).get(T3); } }
            2 => { self.c(n.min(31)).b(&[0x75]); if carry { self.get(T2).c(n.min(32) - 1).b(&[0x75]).c(1).b(&[0x71]).set(CF); } }
            _ => {
                if n >= 32 { self.b(&[0x1a]).c(0); } else { self.c(n).b(&[if t == 0 { 0x74 } else { 0x76 }]); }
                if carry { if n > 32 { self.c(0).set(CF); } else { self.get(T2).c(if t == 0 { 32 - n } else { n - 1 }).b(&[0x76]).c(1).b(&[0x71]).set(CF); } }
            }
        }
    }
    fn arithmetic(&mut self, o: &Op, p: u32, flags: bool, live: u64) {
        let (c, v) = (flags && live >> CF & 1 == 1, flags && live >> VF & 1 == 1); let logic = o.a < 8;
        // A plain move needs nothing else.
        let plain = o.n == 16 && o.a == 2;
        if o.k == K::Dpi { self.c(o.imm); if c && logic && o.m < 2 { self.c(o.m as u32).set(CF); } } else {
            self.shifted(o.m, o.imm >> 8, o.imm & 255, p, c && logic);
        }
        if !plain {
            self.set(T1); // T1 is b, T0 is a
            if o.n < 16 { self.reg(o.n, p); } else { self.c(0); } self.set(T0);
            match o.a {
                0 => { self.get(T0).get(T1).b(&[0x71]); } 1 => { self.get(T0).get(T1).c(!0).b(&[0x73, 0x71]); }
                2 => { self.get(T0).get(T1).b(&[0x72]); } 3 => { self.get(T0).get(T1).c(!0).b(&[0x73, 0x72]); }
                4 => { self.get(T0).get(T1).b(&[0x73]); }
                8 => { self.get(T0).get(T1).b(&[0x6a]); }
                10 | 11 => {
                    if o.a == 11 { self.get(T1).c(!0).b(&[0x73]).set(T1); }
                    if c { self.get(T0).b(&[0xad]).get(T1).b(&[0xad, 0x7c]).get(CF).b(&[0xad, 0x7c]).tee(L0).b(&[0xa7]); } else { self.get(T0).get(T1).b(&[0x6a]).get(CF).b(&[0x6a]); }
                }
                13 => { self.get(T0).get(T1).b(&[0x6b]); }
                _ => { self.get(T1).get(T0).b(&[0x6b]); }
            }
        }
        if flags {
            self.tee(T2); self.cmp = Cmp::No;
            if live >> NZ & 1 == 1 { self.get(T2).set(NZ); }
            match o.a {
                8 => {
                    if c { self.get(T2).get(T0).b(&[0x49]).set(CF); }
                    if v { self.get(T0).get(T2).b(&[0x73]).get(T1).get(T2).b(&[0x73, 0x71]).c(31).b(&[0x76]).set(VF); }
                }
                10 | 11 => { if c { self.get(L0).cl(32).b(&[0x88, 0xa7]).set(CF); } if v { self.get(T0).get(T2).b(&[0x73]).get(T1).get(T2).b(&[0x73, 0x71]).c(31).b(&[0x76]).set(VF); } }
                13 | 14 => {
                    let (a, b) = if o.a == 13 { (T0, T1) } else { (T1, T0) };
                    if c { self.get(a).get(b).b(&[0x4f]).set(CF); }
                    if v { self.get(a).get(b).b(&[0x73]).get(a).get(T2).b(&[0x73, 0x71]).c(31).b(&[0x76]).set(VF); }
                    self.get(a).set(CA).get(b).set(CB); self.cmp = Cmp::Int;
                }
                _ => {}
            }
        }
        if o.d < 15 { self.set(o.d); } else { self.b(&[0x1a]); }
    }
    fn address(&mut self, o: &Op, p: u32) { // into T0
        if o.n == 15 { self.c(((p + 4) & !3).wrapping_add(if o.a == 3 || o.a == 1 { 0 } else { o.imm })); if o.a == 1 { self.get(o.m).c(o.imm).b(&[0x74, 0x6a]); } } else {
            self.get(o.n); if o.a == 1 { self.reg(o.m, p); if o.imm != 0 { self.c(o.imm).b(&[0x74]); } self.b(&[0x6a]); } else if o.a != 3 && o.imm != 0 { self.c(o.imm).b(&[0x6a]); }
        }
        self.set(T0);
    }
    fn extend(&mut self, k: u32) { match k { 0 => { self.c(255).b(&[0x71]); } 1 => { self.c(0xffff).b(&[0x71]); } 4 => { self.b(&[0xc0]); } _ => { self.b(&[0xc1]); } } }
    fn clamp(&mut self, lo: i32, hi: i32) { // the i32 on the stack
        self.tee(T2).c(hi as u32).get(T2).c(hi as u32).b(&[0x48, 0x1b]).tee(T2).c(lo as u32).get(T2).c(lo as u32).b(&[0x4a, 0x1b]);
    }
    fn round(&mut self, how: u32) {
        match how { 1 => { self.b(&[0x90]); } 2 => { self.b(&[0x8d]); } 3 => { self.b(&[0x8e]); } 4 => { self.b(&[0x8f]); }
            _ => { // half away from zero: the fraction is exact
                self.tee(X0).b(&[0x8f]).tee(X1).cf(1.).get(X0).b(&[0x98, 0x92]).get(X1).get(X0).get(X1).b(&[0x93, 0x8b]).cf(0.5).b(&[0x60, 0x1b]);
            } }
    }
    /// One instruction that goes on to the next. False: it cannot be translated.
    fn op(&mut self, o: &Op, p: u32, inside: bool, live: u64) -> bool {
        let flags = o.s == 2 || (o.s == 1 && !inside); let r = |v: u32| v as usize;
        match o.k {
            K::Dpi | K::Dpr => self.arithmetic(o, p, flags, live),
            K::Shr => {
                let c = flags && live >> CF & 1 == 1;
                self.get(o.m).c(255).b(&[0x71]).tee(T1); // how far
                if o.a == 3 { self.b(&[0x1a]).get(o.n).get(T1).b(&[0x78]).tee(T2); if c { self.c(31).b(&[0x76]).get(CF).get(T1).b(&[0x1b]).set(CF).get(T2); } }
                else {
                    self.c(63).get(T1).c(63).b(&[0x49, 0x1b, 0xad]).set(L1).get(o.n).b(&[if o.a == 2 { 0xac } else { 0xad }]).tee(L0).get(L1).b(&[match o.a { 0 => 0x86, 1 => 0x88, _ => 0x87 }, 0xa7]).set(T2);
                    if c {
                        if o.a == 0 { self.get(L0).get(L1).b(&[0x86]).cl(32).b(&[0x88, 0xa7]).c(1).b(&[0x71]); } else { self.get(L0).cl(1).b(&[0x86]).get(L1).b(&[0x87, 0xa7]).c(1).b(&[0x71]); }
                        self.get(CF).get(T1).b(&[0x1b]).set(CF);
                    }
                    self.get(T2);
                }
                if flags { self.cmp = Cmp::No; if live >> NZ & 1 == 1 { self.tee(NZ); } }
                self.set(o.d);
            }
            K::Movw => { self.c(o.imm).set(o.d); }
            K::Movt => { self.get(o.d).c(0xffff).b(&[0x71]).c(o.imm).b(&[0x72]).set(o.d); }
            K::Adr => { self.c(((p + 4) & !3).wrapping_add(o.imm)).set(o.d); }
            K::Ld => {
                self.address(o, p); self.reads(4); self.get(T0).load(match o.s { 0 => 0x2d, 1 => 0x2f, 4 => 0x2c, 5 => 0x2e, _ => 0x28 }, 0);
                if o.a > 1 { self.get(o.n).c(o.imm).b(&[0x6a]).set(o.n); } self.set(o.d);
            }
            K::St => { self.address(o, p); self.writes(1, o.s & 3 != 2); self.get(T0).reg(o.d, p).load(match o.s & 3 { 0 => 0x3a, 1 => 0x3b, _ => 0x36 }, 0); if o.a > 1 { self.get(o.n).c(o.imm).b(&[0x6a]).set(o.n); } }
            K::Stx => { self.address(&Op { a: 0, ..*o }, p); self.writes(1, o.s != 2); self.get(T0).get(o.d).load([0x3a, 0x3b, 0x36][o.s as usize], 0).c(0).set(o.m); }
            K::Ldd => { self.address(o, p); self.reads(8); if o.a > 1 { self.get(o.n).c(o.imm).b(&[0x6a]).set(o.n); } self.get(T0).load(0x28, 0).set(o.d).get(T0).load(0x28, 4).set(o.m); }
            K::Std => { self.address(o, p); self.writes(2, false); self.get(T0).get(o.d).load(0x36, 0).get(T0).get(o.m).load(0x36, 4); if o.a > 1 { self.get(o.n).c(o.imm).b(&[0x6a]).set(o.n); } }
            K::Ldm | K::Stm => {
                let n = o.imm.count_ones(); if o.n == 15 { return false }
                self.get(o.n); if o.a == 1 { self.c(4 * n).b(&[0x6b]); } self.set(T0); let end = if o.a == 1 { 0 } else { 4 * n }; if inside { self.cost((n as i32 - 1) / 2) }
                if o.k == K::Ldm { self.reads(4 * n); if o.s == 1 { self.get(T0).c(end).b(&[0x6a]).set(o.n); } } else { self.writes(n, false) }
                let mut at = 0; for i in 0..15 { if o.imm >> i & 1 == 1 { self.get(T0); if o.k == K::Ldm { self.load(0x28, at).set(i); } else { self.get(i).load(0x36, at); } at += 4 } }
                if o.k == K::Stm && o.s == 1 { self.get(T0).c(end).b(&[0x6a]).set(o.n); }
            }
            K::It | K::Nop | K::Vmsr => {}
            K::Mul => { self.get(o.n).get(o.m).b(&[0x6c]); if flags { self.cmp = Cmp::No; if live >> NZ & 1 == 1 { self.tee(NZ); } } self.set(o.d); }
            K::Mla => { self.get(r(o.a)).get(o.n).get(o.m).b(&[0x6c, 0x6a]).set(o.d); }
            K::Mls => { self.get(r(o.a)).get(o.n).get(o.m).b(&[0x6c, 0x6b]).set(o.d); }
            K::Umull | K::Smull | K::Umlal | K::Smlal => {
                let e = if matches!(o.k, K::Umull | K::Umlal) { 0xad } else { 0xac }; self.get(o.n).b(&[e]).get(o.m).b(&[e, 0x7e]);
                if matches!(o.k, K::Umlal | K::Smlal) { self.get(o.d).b(&[0xad]).cl(32).b(&[0x86]).get(r(o.a)).b(&[0xad, 0x84, 0x7c]); }
                self.tee(L0).b(&[0xa7]).set(r(o.a)).get(L0).cl(32).b(&[0x88, 0xa7]).set(o.d);
            }
            K::Udiv => { self.get(o.m).b(&[0x04, 0x7f]).get(o.n).get(o.m).b(&[0x6e, 0x05]).c(0).b(&[0x0b]).set(o.d); }
            K::Sdiv => { self.get(o.m).c(1).b(&[0x6a]).c(2).b(&[0x49, 0x04, 0x7f]).c(0).get(o.n).get(o.m).b(&[0x6c, 0x6a]).b(&[0x05]).get(o.n).get(o.m).b(&[0x6d, 0x0b]).set(o.d); }
            K::Smul16 => {
                let half = |w: &mut W, r: usize, up: bool| { w.get(r); if up { w.c(16).b(&[0x75]); } else { w.b(&[0xc1]); } };
                half(self, o.n, o.s & 2 != 0); half(self, o.m, o.s & 1 != 0); self.b(&[0x6c]); if o.a != 15 { self.get(r(o.a)).b(&[0x6a]); } self.set(o.d);
            }
            K::Smulw => { self.get(o.n).b(&[0xac]).get(o.m); if o.s & 1 != 0 { self.c(16).b(&[0x75]); } else { self.b(&[0xc1]); } self.b(&[0xac, 0x7e]).cl(16).b(&[0x87, 0xa7]); if o.a != 15 { self.get(r(o.a)).b(&[0x6a]); } self.set(o.d); }
            K::Sad => { // how far the four bytes are apart, added up
                if o.a != 15 { self.get(r(o.a)); } else { self.c(0); }
                for i in 0..4 { for q in [o.n, o.m] { self.get(q).c(8 * i).b(&[0x76]).c(255).b(&[0x71]); } self.b(&[0x6b]).set(T0); self.get(T0).get(T0).c(31).b(&[0x75, 0x73]).get(T0).c(31).b(&[0x75, 0x6b, 0x6a]); } self.set(o.d);
            }
            K::Smmul => {
                self.get(o.n).b(&[0xac]).get(o.m).b(&[0xac, 0x7e]); if o.a != 15 { self.get(r(o.a)).b(&[0xad]).cl(32).b(&[0x86, 0x7c]); } if o.s & 1 == 1 { self.cl(0x8000_0000).b(&[0x7c]); }
                self.cl(32).b(&[0x87, 0xa7]).set(o.d);
            }
            K::Ext => { self.get(o.m); if o.imm != 0 { self.c(o.imm).b(&[0x78]); } if o.a == 6 { self.c(0xff_00ff).b(&[0x71]); } else { self.extend(o.a); } if o.n != 15 { self.get(o.n).b(&[0x6a]); } self.set(o.d); }
            K::Clz => { self.get(o.m).b(&[0x67]).set(o.d); }
            K::Rbit | K::Rev | K::Rev16 | K::Revsh => {
                self.get(o.m).set(T2); let swap = |w: &mut W, by: u32, k: u32| { w.get(T2).c(by).b(&[0x76]).c(k).b(&[0x71]).get(T2).c(k).b(&[0x71]).c(by).b(&[0x74, 0x72]).set(T2); };
                if o.k == K::Rbit { swap(self, 1, 0x5555_5555); swap(self, 2, 0x3333_3333); swap(self, 4, 0x0f0f_0f0f) } swap(self, 8, 0x00ff_00ff);
                self.get(T2); if matches!(o.k, K::Rbit | K::Rev) { self.c(16).b(&[0x77]); } if o.k == K::Revsh { self.b(&[0xc1]); } self.set(o.d);
            }
            K::Bfx => { self.get(o.n).c(o.m as u32).b(&[0x76]).c(((1u64 << o.imm) - 1) as u32).b(&[0x71]).set(o.d); }
            K::Sbfx => { self.get(o.n).c(32 - o.imm - o.m as u32).b(&[0x74]).c(32 - o.imm).b(&[0x75]).set(o.d); }
            K::Bfi => { let k = (((1u64 << o.imm) - 1) as u32) << o.m; self.get(o.d).c(!k).b(&[0x71]); if o.n != 15 { self.get(o.n).c(o.m as u32).b(&[0x74]).c(k).b(&[0x71, 0x72]); } self.set(o.d); }
            K::Sat => {
                self.get(o.n); if o.m != 0 { self.c(o.m as u32).b(&[if o.s == 1 { 0x75 } else { 0x74 }]); }
                let hi = ((1i64 << o.imm) - 1).min(i32::MAX as i64) as i32; self.clamp(if o.a == 1 { 0 } else { -hi - 1 }, hi); self.set(o.d);
            }
            K::Par => {
                let (wide, sub, how) = (o.a & 1 == 1, o.a >> 2 & 1 == 1, o.imm); let w = if wide { 16 } else { 8 }; let uns = how & 4 != 0; let ge = how & 3 == 0;
                self.c(0).set(T0); if ge { self.c(0).global(true, GE); }
                for i in (0..32).step_by(w) {
                    for q in [o.n, o.m] { self.get(q); if uns { self.c(i as u32).b(&[0x76]).c((1 << w) - 1).b(&[0x71]); } else { self.c(32 - w as u32 - i as u32).b(&[0x74]).c(32 - w as u32).b(&[0x75]); } }
                    self.b(&[if sub { 0x6b } else { 0x6a }]).set(T1);
                    if ge { self.global(false, GE).c((if wide { 3 } else { 1 }) << (i / 8)).c(0).get(T1); if uns && !sub { self.c(w as u32).b(&[0x76]); } else { self.c(0).b(&[0x4e]); } self.b(&[0x1b, 0x72]).global(true, GE); }
                    self.get(T1); if how & 3 == 1 { if uns { self.clamp(0, (1 << w) - 1) } else { self.clamp(-(1 << (w - 1)), (1 << (w - 1)) - 1) } } else if how & 3 == 2 { self.c(1).b(&[0x75]); }
                    self.c((1 << w) - 1).b(&[0x71]).c(i as u32).b(&[0x74]).get(T0).b(&[0x72]).set(T0);
                }
                self.get(T0).set(o.d);
            }
            K::Sel => { // spread the four bits over four bytes
                self.global(false, GE).c(0x0020_4081).b(&[0x6c]).c(0x0101_0101).b(&[0x71]).c(255).b(&[0x6c]).tee(T0).get(o.n).b(&[0x71]).get(o.m).get(T0).c(!0).b(&[0x73, 0x71, 0x72]).set(o.d);
            }
            K::Pkh => {
                self.get(o.m); if o.a == 1 { self.c(if o.imm == 0 { 31 } else { o.imm }).b(&[0x75]).c(0xffff).b(&[0x71]).get(o.n).c(0xffff_0000).b(&[0x71, 0x72]); } else { self.c(o.imm).b(&[0x74]).c(0xffff_0000).b(&[0x71]).get(o.n).c(0xffff).b(&[0x71, 0x72]); } self.set(o.d);
            }
            K::Vld | K::Vst => {
                self.address(&Op { a: 0, ..*o }, p); let (n, d) = if o.s == 1 { (2, o.d * 2) } else { (1, o.d) };
                if o.k == K::Vld { self.reads(4 * n) } else { self.writes(n, false) }
                for i in 0..n { self.get(T0); if o.k == K::Vld { self.load(0x2a, 4 * i).set(S + d + r(i)); } else { self.get(S + d + r(i)).load(0x38, 4 * i); } }
            }
            K::Vldm | K::Vstm => {
                if o.n == 15 { return false }
                self.get(o.n); if o.s == 1 { self.c(4 * o.imm).b(&[0x6b]); } self.set(T0); if inside { self.cost((o.imm as i32 - 1) / 2) }
                if o.k == K::Vldm { self.reads(4 * o.imm) } else { self.writes(o.imm, false) }
                for i in 0..o.imm { self.get(T0); if o.k == K::Vldm { self.load(0x2a, 4 * i).set(S + o.d + r(i)); } else { self.get(S + o.d + r(i)).load(0x38, 4 * i); } }
                if o.a == 1 { self.get(T0); if o.s == 0 { self.c(4 * o.imm).b(&[0x6a]); } self.set(o.n); }
            }
            K::Vrs => { self.get(S + o.n).b(&[0xbc]).set(o.d); } K::Vsr => { self.get(o.d).b(&[0xbe]).set(S + o.n); }
            K::Vrrs => { self.get(S + o.m).b(&[0xbc]).set(o.d).get(S + o.m + 1).b(&[0xbc]).set(o.n); }
            K::Vsrr => { self.get(o.d).b(&[0xbe]).set(S + o.m).get(o.n).b(&[0xbe]).set(S + o.m + 1); }
            K::Vmrs => if o.d == 15 {
                for (a, b) in [(FNZ, NZ), (FCF, CF), (FVF, VF)] { if live >> b & 1 == 1 { self.get(a).set(b); } }
                if self.fcmp { self.get(FA).set(GA).get(FB).set(GB); }
                self.cmp = if self.fcmp { Cmp::Float } else { Cmp::No };
            } else { self.get(FNZ).c(31).b(&[0x76]).c(31).b(&[0x74]).get(FNZ).b(&[0x45]).c(30).b(&[0x74, 0x72]).get(FCF).c(29).b(&[0x74, 0x72]).get(FVF).c(28).b(&[0x74, 0x72]).set(o.d); },
            K::Vimm => { self.cf(f32::from_bits(o.imm)).set(S + o.d); }
            K::Vmov => { self.get(S + o.m).set(S + o.d); }
            K::Vmovd => { self.get(S + o.m).set(S + o.d).get(S + o.m + 1).set(S + o.d + 1); }
            K::Vabs => { self.get(S + o.m).b(&[0x8b]).set(S + o.d); } K::Vneg => { self.get(S + o.m).b(&[0x8c]).set(S + o.d); } K::Vsqrt => { self.get(S + o.m).b(&[0x91]).set(S + o.d); }
            K::Vmla => { self.get(S + o.d).get(S + o.n).get(S + o.m).b(&[0x94, 0x92]).set(S + o.d); }
            K::Vmls => { self.get(S + o.d).get(S + o.n).get(S + o.m).b(&[0x94, 0x93]).set(S + o.d); }
            K::Vnmla => { self.get(S + o.d).b(&[0x8c]).get(S + o.n).get(S + o.m).b(&[0x94, 0x93]).set(S + o.d); }
            K::Vnmls => { self.get(S + o.d).b(&[0x8c]).get(S + o.n).get(S + o.m).b(&[0x94, 0x92]).set(S + o.d); }
            // In doubles the product is exact, and the sum is rounded twice: once in a very long while the last bit differs.
            K::Vfma | K::Vfms | K::Vfnma | K::Vfnms => {
                self.get(S + o.n).b(&[0xbb]).get(S + o.m).b(&[0xbb, 0xa2]); if matches!(o.k, K::Vfms | K::Vfnma) { self.b(&[0x9a]); }
                self.get(S + o.d).b(&[0xbb]); if matches!(o.k, K::Vfnma | K::Vfnms) { self.b(&[0x9a]); } self.b(&[0xa0, 0xb6]).set(S + o.d);
            }
            K::Vmul => { self.get(S + o.n).get(S + o.m).b(&[0x94]).set(S + o.d); } K::Vnmul => { self.get(S + o.n).get(S + o.m).b(&[0x94, 0x8c]).set(S + o.d); }
            K::Vadd => { self.get(S + o.n).get(S + o.m).b(&[0x92]).set(S + o.d); } K::Vsub => { self.get(S + o.n).get(S + o.m).b(&[0x93]).set(S + o.d); } K::Vdiv => { self.get(S + o.n).get(S + o.m).b(&[0x95]).set(S + o.d); }
            K::Vcmp | K::Vcmp0 => {
                self.get(S + o.d).set(FA); if o.k == K::Vcmp { self.get(S + o.m); } else { self.cf(0.); } self.set(FB); self.fcmp = true;
                if live >> FNZ & 1 == 1 { self.get(FA).get(FB).b(&[0x5c]).get(FA).get(FB).b(&[0x5d]).c(1).b(&[0x74, 0x6b]).set(FNZ); }
                if live >> FCF & 1 == 1 { self.get(FA).get(FB).b(&[0x5d, 0x45]).set(FCF); }
                if live >> FVF & 1 == 1 { self.get(FA).get(FA).b(&[0x5c]).get(FB).get(FB).b(&[0x5c, 0x72]).set(FVF); }
            }
            K::Vrint => { self.get(S + o.m); self.round(o.a); self.set(S + o.d); }
            K::Vfrom => { self.get(S + o.m).b(&[0xbc, if o.s == 1 { 0xb2 } else { 0xb3 }]).set(S + o.d); }
            K::Vto => { self.get(S + o.m); if o.a != 4 { self.round(o.a) } self.b(&[0xfc, if o.s == 1 { 0 } else { 1 }, 0xbe]).set(S + o.d); }
            K::Vfix => {
                let k = (1u64 << o.imm) as f64; let un = o.s == 1;
                if o.a == 1 {
                    self.get(S + o.d).b(&[0xbb, 0x44]).b(&k.to_le_bytes()).b(&[0xa2]);
                    if o.w == 32 { self.b(&[0xfc, if un { 3 } else { 2 }]); } else { self.b(&[0xfc, 2]); if un { self.clamp(0, 65535) } else { self.clamp(-32768, 32767) } } self.b(&[0xbe]).set(S + o.d);
                } else {
                    self.get(S + o.d).b(&[0xbc]); if o.w == 16 { if un { self.c(0xffff).b(&[0x71]); } else { self.b(&[0xc1]); } }
                    self.b(&[if un { 0xb8 } else { 0xb7 }, 0x44]).b(&k.to_le_bytes()).b(&[0xa3, 0xb6]).set(S + o.d);
                }
            }
            K::Vselect => { self.get(S + o.n).get(S + o.m); self.cond([0, 6, 10, 12][r(o.a)]); self.b(&[0x1b]).set(S + o.d); }
            K::Vmax | K::Vmin => { // a number wins over something that is none
                self.get(S + o.n).set(X0).get(S + o.m).set(X1); let op = if o.k == K::Vmax { 0x97 } else { 0x96 };
                self.get(X0).get(X1).b(&[op]).get(X1).get(X0).get(X0).b(&[0x5b, 0x1b]).set(X2).get(X0).get(X2).get(X1).get(X1).b(&[0x5c, 0x1b]).set(S + o.d);
            }
            _ => return false,
        }
        true
    }
}

// ---- How long a run of instructions takes, if everything it needs is there. The same rules as in the reference.
#[derive(Clone, Copy, PartialEq)]
struct Pipe { ready: [i16; 64], early: [u8; 64], mla: i16, n: u8, mem: bool, fp: bool, mul: bool, shift: bool, last: (K, usize, u32) }
/// Nothing pending, but nothing begins together with the jump that led here.
const CLEAN: Pipe = Pipe { ready: [0; 64], early: [0; 64], mla: -99, n: 2, mem: false, fp: false, mul: false, shift: false, last: (K::Bad, 0, 0) };
fn is_mla(k: K) -> bool { matches!(k, K::Vmla | K::Vmls | K::Vnmla | K::Vnmls) }
fn is_float(k: K) -> bool { k as u8 >= K::Vimm as u8 }
fn shifts(o: &Op) -> bool { o.len == 4 && (matches!(o.k, K::Shr | K::Bfx | K::Sbfx | K::Bfi) || (o.k == K::Dpr && o.imm & 255 != 0)) }
impl Pipe {
    fn go(&mut self, o: &Op, inside: bool) -> i32 {
        let mut t = 0i16; let mut m = o.reads;
        while m != 0 {
            let q = m.trailing_zeros() as usize; m &= m - 1; let mut r = self.ready[q];
            if r > 0 { if self.early[q] == 1 && o.class == Class::Alu { r -= 1 } else if self.early[q] == 2 && is_mla(o.k) && q == 32 + o.d { r -= 3 } }
            t = t.max(r);
        }
        if matches!(o.k, K::Vadd | K::Vsub) { t = t.max(self.mla + 4) }
        if o.class == Class::Jump && t > 0 && o.reads & 1 << 16 != 0 && self.ready[16] == t { t -= 1 } // a jump sees the flags at once
        let two = matches!(o.k, K::Ld | K::Vld) && o.k == self.last.0 && o.a == 0 && o.n == self.last.1 && (o.imm ^ self.last.2) & 4 != 0;
        if t == 0 && self.n > 0 && (self.n >= 2 || (o.class == Class::Mem && self.mem && !two) || (shifts(o) && self.shift) || (matches!(o.class, Class::Fp | Class::Divs) && self.fp) || (o.class == Class::Mult && self.mul)) { t = 1 }
        if t > 0 { self.wait(t); self.n = 0; self.mem = false; self.fp = false; self.mul = false; self.shift = false }
        self.n += 1; self.mem |= o.class == Class::Mem; self.fp |= matches!(o.class, Class::Fp | Class::Divs); self.mul |= o.class == Class::Mult; self.shift |= shifts(o);
        if o.class == Class::Mem { self.last = (o.k, o.n, o.imm) }
        let mut m = o.writes; while m != 0 { let q = m.trailing_zeros() as usize; m &= m - 1; self.ready[q] = o.lat as i16; self.early[q] = if matches!(o.k, K::Ld | K::Ldd | K::Ldm) { 1 } else if q >= 32 && is_mla(o.k) { 2 } else { 0 } }
        if is_mla(o.k) { self.mla = 0 }
        let mut more = match o.k { K::Vdiv => 16, K::Vsqrt => 13, K::Udiv | K::Sdiv => 8, K::Vmrs => 4, _ if inside && is_float(o.k) => 8, _ => 0 };
        // What only happens now and then adds this itself, see `op`.
        if !inside { more += match o.k { K::Ldm | K::Stm => (o.imm.count_ones() as i16 - 1) / 2, K::Vldm | K::Vstm => (o.imm as i16 - 1) / 2, _ => 0 } }
        if more > 0 { self.wait(more); self.n = 2 } else if matches!(o.k, K::Ldm | K::Stm | K::Vldm | K::Vstm) { self.n = 2 }
        (t + more) as i32
    }
    fn wait(&mut self, t: i16) { for r in self.ready.iter_mut() { *r = (*r - t).max(0) } self.mla = (self.mla - t).max(-99); }
    fn jumped(mut self) -> Pipe { self.n = 2; self }
}

// ---- Finding what belongs to a function.
#[derive(Clone, Copy)] struct Ins { p: u32, o: Op, when: u32 } // `when`: a condition, 14 always
#[derive(Clone, Debug, PartialEq)]
enum End { Fall(u32), Jump(u32), If(u32, u32), Zero(u32, u32), Table(Vec<u32>), Return, Away, Tail(u32), Trap }
#[derive(Clone)] struct Block { at: u32, ins: Vec<Ins>, end: End, maybe: u32 } // `maybe`: the condition of leaving; what comes next is Fall
struct Body { blocks: BTreeMap<u32, Block>, calls: BTreeSet<u32>, bad: bool, returns: bool }
pub struct Program<'a> { pub img: &'a [u8], pub base: u32 }
impl Program<'_> {
    fn half(&self, p: u32) -> Option<u32> { let i = p.wrapping_sub(self.base) as usize; if i + 1 < self.img.len() { Some(u16::from_le_bytes([self.img[i], self.img[i + 1]]) as u32) } else { None } }
    fn table(&self, p: u32, wide: bool) -> Vec<u32> {
        // It lies right behind the jump and ends where the first of its targets begins.
        let (mut l, mut end, mut q) = (vec![], u32::MAX, p + 4);
        while q < end && l.len() < 1024 {
            let Some(h) = self.half(q & !1) else { break }; let v = if wide { h } else { h >> (8 * (q & 1)) & 255 }; let to = p + 4 + 2 * v;
            if to <= q { if !wide && v == 0 { break } l.push(0) } else { end = end.min(to); l.push(to) }
            q += if wide { 2 } else { 1 };
        }
        l
    }
    /// Everything that can be reached from `entry` without leaving the function. `known` are the beginnings of others, `never` those that do not come back.
    fn explore(&self, entry: u32, known: &BTreeSet<u32>, never: &HashSet<u32>) -> Body {
        let mut b = Body { blocks: BTreeMap::new(), calls: BTreeSet::new(), bad: false, returns: false }; let mut todo = vec![entry]; let mut size = 0;
        let away = |t: u32| t != entry && known.contains(&t);
        // First, where blocks begin.
        let mut begins: BTreeSet<u32> = BTreeSet::from([entry]); let mut runs: HashMap<u32, (Ins, Option<End>, u32)> = HashMap::new();
        while let Some(mut p) = todo.pop() {
            let mut it = 0u32;
            loop {
                if runs.contains_key(&p) { break } size += 1; if size > 60000 { b.bad = true; break }
                let o = match (self.half(p), self.half(p + 2)) { (Some(a), c) => decode(a, c.unwrap_or(0), p), _ => { b.bad = true; decode(0xde00, 0, p) } };
                let when = if it != 0 { let c = it >> 4; it = if it & 7 != 0 { it & 0xe0 | (it << 1 & 0x1f) } else { 0 }; c } else { 14 };
                if o.k == K::It { it = o.imm }
                let next = p + o.len; let go = |t: u32| if away(t) { End::Tail(t) } else { End::Jump(t) };
                let end = match o.k {
                    K::Bad => { b.bad = true; Some(End::Trap) }
                    K::Bc if o.a == 14 => Some(go(o.imm)), K::Bc => Some(End::If(o.imm, next)), K::Cbz => Some(End::Zero(o.imm, next)),
                    K::Tb => if o.n == 15 && when == 14 { Some(End::Table(self.table(p, o.a == 1))) } else { b.bad = true; Some(End::Trap) },
                    K::Bx => Some(if o.m == 14 { End::Return } else { End::Away }),
                    K::Ldm if o.imm >> 15 & 1 == 1 => Some(End::Return), K::Ld if o.d == 15 => Some(if o.n == 13 { End::Return } else { End::Away }),
                    K::Dpr | K::Dpi if o.d == 15 => Some(if o.k == K::Dpr && o.m == 14 && o.a == 2 { End::Return } else { End::Away }),
                    K::Bl => { b.calls.insert(o.imm); if never.contains(&o.imm) && when == 14 { Some(End::Trap) } else { None } }
                    _ => None,
                };
                runs.insert(p, (Ins { p, o, when }, end.clone(), next));
                let mut add = |t: u32| { if t & 1 == 1 || self.half(t).is_none() { b.bad = true } else { begins.insert(t); todo.push(t) } };
                match &end {
                    None => {} Some(End::Jump(t)) => add(*t), Some(End::If(t, n)) | Some(End::Zero(t, n)) => { add(*t); add(*n) }
                    Some(End::Table(l)) => for t in l { if *t != 0 { add(*t) } }, Some(End::Return | End::Away) => b.returns = true, Some(End::Tail(t)) => { b.calls.insert(*t); if !never.contains(t) { b.returns = true } } _ => {}
                }
                if end.is_some() { if when != 14 { add(next) } break }
                if away(next) { begins.insert(next); b.calls.insert(next); if !never.contains(&next) { b.returns = true } break }
                p = next;
            }
        }
        for &at in &begins {
            if away(at) { b.blocks.insert(at, Block { at, ins: vec![], end: End::Tail(at), maybe: 14 }); continue }
            let mut k = Block { at, ins: vec![], end: End::Trap, maybe: 14 }; let mut p = at;
            while let Some((i, end, next)) = runs.get(&p) {
                k.ins.push(*i);
                if let Some(e) = end { k.end = e.clone(); if i.when != 14 { k.maybe = i.when; if matches!(e, End::If(..) | End::Zero(..)) { b.bad = true; k.end = End::Trap; k.maybe = 14 } } break }
                p = *next; if begins.contains(&p) { k.end = End::Fall(p); break }
            }
            b.blocks.insert(at, k);
        }
        let lost: Vec<u32> = b.blocks.values().flat_map(nexts).filter(|t| !b.blocks.contains_key(t)).collect(); // leads out of the program
        for at in lost { b.blocks.insert(at, Block { at, ins: vec![], end: End::Trap, maybe: 14 }); }
        b
    }
}
fn after(b: &Block) -> u32 { b.ins.last().map_or(b.at, |i| i.p + i.o.len) }
/// Where a block goes on inside the function.
fn nexts(b: &Block) -> Vec<u32> {
    let mut v = match &b.end { End::Fall(t) | End::Jump(t) => vec![*t], End::If(t, n) | End::Zero(t, n) => vec![*t, *n], End::Table(l) => { let mut l: Vec<u32> = l.iter().copied().filter(|t| *t != 0).collect(); l.sort(); l.dedup(); l } _ => vec![] };
    if b.maybe != 14 { v.push(after(b)) } v
}

// ---- One function as WebAssembly.
#[derive(Clone, Copy, PartialEq)] enum Around { Loop(usize), Behind(usize), Other }
struct F<'a> {
    w: W, b: Vec<Block>, at: HashMap<u32, usize>, kids: Vec<Vec<usize>>, merge: Vec<bool>, head: Vec<bool>, around: Vec<Around>, live_in: Vec<u64>, dirty_in: Vec<u64>, facts: Vec<Vec<(u64, u64)>>, line_known: Vec<bool>, enters: Vec<Pipe>,
    index: &'a HashMap<u32, u32>, odd: &'a HashMap<u32, u64>, tells: bool, twice: bool, guesses: &'a mut u32, costs: &'a mut Vec<u8>, base: u32, flat: bool,
}
/// Is the last instruction the one that leaves the block?
fn ends(b: &Block) -> bool { !b.ins.is_empty() && !matches!(b.end, End::Fall(_) | End::Trap) }
fn is_call(k: K) -> bool { matches!(k, K::Bl | K::Blx) }
impl F<'_> {
    // What the flags are asked by the end of a block, and which registers it needs.
    fn end_uses(&mut self, b: &Block) {
        let l = b.ins.last(); if b.maybe != 14 { self.w.cond(b.maybe) }
        match &b.end { End::If(..) => { let c = l.unwrap().o.a; self.w.cond(c) } End::Zero(..) => { let n = l.unwrap().o.n; self.w.get(n); } End::Table(_) => { let m = l.unwrap().o.m; self.w.get(m); } End::Return | End::Away => { self.leave_op(b); if self.tells { self.w.get(NZ).get(CF).get(VF); } } _ => {} }
    }
    /// What a call may change: more than usual if it goes to a piece of code that several functions share, see `odd`.
    fn lost(&self, i: &Ins) -> u64 { LOST | if i.o.k == K::Bl { self.odd.get(&i.o.imm).copied().unwrap_or(0) & REGS } else { 0 } }
    fn tell_flags(&mut self) { if self.tells { for (k, v) in [NZ, CF, VF].into_iter().enumerate() { self.w.c(COSTS_END).get(v).load(0x36, 48 + 4 * k as u32); } } }
    /// Whether this return also ends the function that called this one.
    fn tell_twice(&mut self, yes: bool) { if self.twice { self.w.c(COSTS_END).c(yes as u32).load(0x36, 144); } }
    /// What an instruction that leaves the function does besides; where it goes is left in T3 if it is not back.
    fn leave_op(&mut self, b: &Block) {
        let i = *b.ins.last().unwrap(); let o = i.o; let w = &mut self.w;
        match o.k {
            K::Ldm => { let rest = Op { imm: o.imm & 0x7fff, ..o }; let n = o.imm.count_ones(); w.get(o.n); w.set(T0); w.reads(4 * n); let mut at = 0;
                if o.s == 1 { w.get(T0).c(4 * n).b(&[0x6a]).set(o.n); } for r in 0..15 { if rest.imm >> r & 1 == 1 { w.get(T0).load(0x28, at).set(r); at += 4 } } w.cost(7); }
            K::Ld => { w.address(&o, i.p); w.reads(4); if o.a > 1 { w.get(o.n).c(o.imm).b(&[0x6a]).set(o.n); } if b.end == End::Away { w.get(T0).load(0x28, 0).set(T3); } w.cost(7); }
            K::Bx => { if o.m != 14 { w.reg(o.m, i.p).set(T3); } w.cost(5); }
            K::Dpr if o.a == 2 => { w.reg(o.m, i.p).set(T3); } K::Dpr if o.a == 8 => { w.c(i.p + 4).reg(o.m, i.p).b(&[0x6a]).set(T3); }
            _ => { w.b(&[0x00]); }
        }
    }
    fn store(&mut self, set: u64) { let mut m = set & REGS; while m != 0 { let r = m.trailing_zeros() as usize; m &= m - 1; let g = if r < 32 { r } else { r - 16 } as u32; self.w.get(r).global(true, g); } }
    fn fetch_from(&mut self, r: u64) { let mut m = r & REGS; while m != 0 { let r = m.trailing_zeros() as usize; m &= m - 1; let g = if r < 32 { r } else { r - 16 } as u32; self.w.global(false, g).set(r); } }
    /// Calls the address on the stack.
    fn indirect(&mut self) {
        let base = self.base; let w = &mut self.w; w.set(T3).get(T3).c(base).b(&[0x6b]).c(1).b(&[0x76]).tee(T0).b(&[0x25, 0, 0xd1, 0x04, 0x40]).get(T3).cy().b(&[0x10]).u(ABSENT).set_cy().b(&[0x0b]);
        w.cy().get(T0).b(&[0x11, 0, 0]);
    }
    fn facts(&mut self) {
        // Once over everything, to see what each instruction needs and changes; what that writes is thrown away.
        let keep = std::mem::replace(&mut self.w, W::new()); let blocks = self.b.clone();
        for b in &blocks {
            let mut f = vec![]; self.w.cmp = Cmp::No; self.w.fcmp = false;
            for i in &b.ins[..b.ins.len() - ends(b) as usize] {
                self.w.uses = 0; self.w.defs = 0; let was = (self.w.cmp, self.w.fcmp);
                if i.when != 14 { self.w.cond(i.when) }
                if is_call(i.o.k) { if i.o.k == K::Blx { self.w.reg(i.o.m, i.p); } self.w.cmp = Cmp::No; self.w.fcmp = false; if i.when == 14 { self.w.defs = self.lost(i) | 0x3f_0000 } }
                else if i.o.k != K::Bad { self.w.op(&i.o, i.p, i.when != 14, !0); }
                let u = self.w.uses; let mut d = self.w.defs; if i.when != 14 { d = 0; if (self.w.cmp, self.w.fcmp) != was { self.w.cmp = Cmp::No; self.w.fcmp = false } }
                f.push((u, d));
            }
            self.w.uses = 0; self.w.defs = 0; self.end_uses(b); f.push((self.w.uses, if b.maybe == 14 { self.w.defs } else { 0 })); self.facts.push(f);
        }
        self.w = keep;
    }
    fn flow(&mut self) {
        let n = self.b.len(); self.dirty_in = vec![0; n]; self.live_in = vec![0; n];
        let next: Vec<Vec<usize>> = self.b.iter().map(|b| nexts(b).iter().map(|t| self.at[t]).collect()).collect();
        // Which registers may differ from what lies in the globals. With a condition they may too.
        let writes: Vec<Vec<u64>> = self.b.iter().map(|b| b.ins.iter().map(|i| if is_call(i.o.k) { 0 } else { i.o.writes & REGS }).collect()).collect();
        loop {
            let mut again = false;
            for k in 0..n { let mut d = self.dirty_in[k]; for (i, x) in self.b[k].ins.iter().zip(&writes[k]) { if is_call(i.o.k) && i.when == 14 { d = 0 } d |= x } for &t in &next[k] { if d & !self.dirty_in[t] != 0 { self.dirty_in[t] |= d; again = true } } }
            if !again { break }
        }
        loop {
            let mut again = false;
            for k in (0..n).rev() {
                let mut l = next[k].iter().fold(0, |a, &t| a | self.live_in[t]);
                let mut dirty = vec![]; let mut d = self.dirty_in[k]; for (i, x) in self.b[k].ins.iter().zip(&writes[k]) { dirty.push(d); if is_call(i.o.k) && i.when == 14 { d = 0 } d |= x }
                let f = &self.facts[k]; let (u, df) = f[f.len() - 1]; if matches!(self.b[k].end, End::Return | End::Away | End::Tail(_)) { l |= d } l = l & !df | u;
                for q in (0..f.len() - 1).rev() { let i = &self.b[k].ins[q]; let (u, df) = f[q]; l = l & !df | u; if is_call(i.o.k) { l |= dirty[q] } }
                if l != self.live_in[k] { self.live_in[k] = l; again = true }
            }
            if !again { break }
        }
    }
    fn call(&mut self, i: &Ins, live: u64, dirty: u64) {
        self.store(dirty);
        if i.o.k == K::Bl { self.w.cost(1); match self.index.get(&i.o.imm) { Some(&f) => { self.w.cy().b(&[0x10]).u(f).set_cy(); } None => { self.w.c(i.o.imm); self.indirect(); self.w.set_cy(); } } }
        else { self.w.cost(3); self.w.reg(i.o.m, i.p); self.indirect(); self.w.set_cy(); }
        if i.o.k == K::Bl && self.odd.get(&i.o.imm).is_some_and(|o| o & TWICE != 0) { self.w.c(COSTS_END).load(0x28, 144).b(&[0x04, 0x40]); self.tell_twice(false); self.w.cy().b(&[0x0f, 0x0b]); }
        self.fetch_from(live & self.lost(i));
        if i.o.k == K::Bl && self.odd.get(&i.o.imm).is_some_and(|o| o >> NZ & 1 == 1) { for (k, v) in [NZ, CF, VF].into_iter().enumerate() { self.w.c(COSTS_END).load(0x28, 48 + 4 * k as u32).set(v); } }
    }
    fn begin_cost(&self, k: usize, mut p: Pipe) -> i32 { self.run_cost(k, 0, &mut p).0 }
    /// What it costs from instruction `from` on, up to and with the next call or the end. And where that is.
    fn run_cost(&self, k: usize, from: usize, p: &mut Pipe) -> (i32, usize) { let mut c = 0; for (q, i) in self.b[k].ins.iter().enumerate().skip(from) { c += p.go(&i.o, i.when != 14); if is_call(i.o.k) { return (c, q + 1) } } (c, self.b[k].ins.len()) }
    fn block(&mut self, k: usize) {
        let b = self.b[k].clone(); let n = b.ins.len(); let mut line = if self.line_known[k] { b.at >> 5 } else { 0 }; let mut dirty = self.dirty_in[k];
        // What is still needed after each instruction.
        let f = self.facts[k].clone(); let mut need = vec![0u64; n + 1]; let mut l = nexts(&b).iter().fold(0, |a, t| a | self.live_in[self.at[t]]);
        let mut dirt = vec![]; for i in &b.ins { dirt.push(dirty); if is_call(i.o.k) { if i.when == 14 { dirty = 0 } } else { dirty |= i.o.writes & REGS } }
        if matches!(b.end, End::Return | End::Away | End::Tail(_)) { l |= dirty } let last = f.len() - 1; l = l & !f[last].1 | f[last].0; for q in last..=n { need[q] = l }
        for q in (0..last).rev() { need[q] = l; l = l & !f[q].1 | f[q].0; if is_call(b.ins[q].o.k) { l |= dirt[q] } }
        self.w.cmp = Cmp::No; self.w.fcmp = false; let mut open = 14; let mut known = (Cmp::No, false);
        let mut pipe = self.enters[k]; self.run_cost(k, 0, &mut pipe);
        for q in 0..n {
            let i = b.ins[q]; let (a, z) = (i.p >> 5, (i.p + i.o.len - 1) >> 5); let told = q > 0 && { let o = &b.ins[q - 1].o; o.writes >> NZ & 1 == 1 || o.s == 1 && matches!(o.k, K::Dpi | K::Dpr | K::Shr | K::Mul) }; // then the condition has to be asked again
            let close = i.when != open || told || a != line || z != line;
            if open != 14 && close { self.w.b(&[0x0b]); if (self.w.cmp, self.w.fcmp) != known { self.w.cmp = Cmp::No; self.w.fcmp = false } open = 14 }
            for x in [a, z] { if x != line {
                line = x; let mut e = i.p.max(x << 5); let s = e; for j in &b.ins[q..] { if j.p >> 5 > x { break } e = (j.p + j.o.len).min((x + 1) << 5); if is_call(j.o.k) { break } }
                self.w.fetch(x, ((e - 1) >> 2) - (s >> 2) + 1);
            } }
            if q >= last { break }
            if i.when != 14 && open == 14 { known = (self.w.cmp, self.w.fcmp); self.w.cond(i.when); self.w.b(&[0x04, 0x40]); open = i.when }
            if is_call(i.o.k) {
                self.call(&i, need[q], dirt[q]); self.w.cmp = Cmp::No; self.w.fcmp = false; line = 0;
                let c = { let mut p = CLEAN; let c = self.run_cost(k, q + 1, &mut p).0; pipe = p; c };
                if open != 14 { self.w.b(&[0x0b]); open = 14 } if !(b.end == End::Trap && q == n - 1) { self.w.cost(c) }
            } else if i.o.k == K::Bad || !self.w.op(&i.o, i.p, i.when != 14, need[q]) { self.w.b(&[0x00]); }
            if open != 14 && (self.w.cmp, self.w.fcmp) != known { // the flags changed: what follows has to ask again
                self.w.b(&[0x0b]); self.w.cmp = Cmp::No; self.w.fcmp = false; open = 14
            }
        }
        if open != 14 { self.w.b(&[0x0b]); }
        let i = b.ins.last().copied();
        if b.maybe != 14 { self.w.cond(b.maybe); self.w.b(&[0x04, 0x40]); self.around.push(Around::Other); }
        match &b.end {
            End::Fall(t) => self.to(k, *t, &pipe), End::Jump(t) => self.to(k, *t, &pipe.jumped()),
            End::If(t, n) | End::Zero(t, n) => {
                let i = i.unwrap(); if let End::Zero(..) = b.end { self.w.get(i.o.n); if i.o.a == 0 { self.w.b(&[0x45]); } else { self.w.c(0).b(&[0x47]); } } else { self.w.cond(i.o.a) }
                // A guess of two bits for every jump: 0 to 3, over 1 means yes. New guess, and + 4 if it was wrong, for each guess and answer.
                const NEXT: u32 = { let mut v = 0; let mut g = 0; while g < 4 { let mut y = 0; while y < 2 { let new = if y == 1 { if g < 3 { g + 1 } else { 3 } } else if g > 0 { g - 1 } else { 0 }; let wrong = ((g > 1) != (y == 1)) as u32; v |= (new | wrong << 2) << ((g * 2 + y) * 4); y += 1 } g += 1 } v };
                let at = GUESS + (*self.guesses % 0x8_0000); *self.guesses += 1; let w = &mut self.w;
                w.set(T1).c(0).c(NEXT).c(0).load(0x2d, at).c(3).b(&[0x74]).get(T1).c(2).b(&[0x74, 0x72, 0x76]).tee(T2).c(3).b(&[0x71]).load(0x3a, at);
                w.cy().get(T2).c(2).b(&[0x76]).c(1).b(&[0x71]).c(6).b(&[0x6c, 0x6a]).set_cy().get(T1).b(&[0x04, 0x40]);
                self.around.push(Around::Other); self.to(k, *t, &pipe.jumped()); self.w.b(&[0x05]); self.to(k, *n, &pipe); self.around.pop(); self.w.b(&[0x0b]);
            }
            End::Table(l) => {
                let i = i.unwrap(); let p = pipe.jumped(); let at = COSTS + self.costs.len() as u32; let all: Vec<u32> = if l.iter().all(|t| *t == 0) { vec![] } else { let first = *l.iter().find(|t| **t != 0).unwrap(); l.iter().map(|t| if *t == 0 { first } else { *t }).collect() };
                if all.is_empty() || at as usize + all.len() > COSTS_END as usize { self.w.b(&[0x00]); } else {
                    for t in &all { let c = self.begin_cost(self.at[t], p) + 6; self.costs.push(c.clamp(0, 255) as u8) }
                    self.w.get(i.o.m).tee(T3).c(i.o.a).b(&[0x74]).c(i.p + 4).b(&[0x6a]).set(T0); self.w.reads(4); self.w.cy().get(T3).load(0x2d, at).b(&[0x6a]).set_cy();
                    if self.flat { // through a table of blocks again
                        self.w.get(T3).set(STATE); let labels: Vec<u32> = all.iter().map(|t| self.at[t] as u32).collect();
                        for _ in &labels { self.w.b(&[0x02, 0x40]); }
                        self.w.get(T3).b(&[0x0e]).u(labels.len() as u32 - 1); for j in 0..labels.len() { self.w.u(j as u32); }
                        for (j, t) in labels.iter().enumerate() { self.w.b(&[0x0b]).c(*t).set(STATE); let d = self.depth(Around::Loop(0)) + (labels.len() - 1 - j) as u32; self.w.b(&[0x0c]).u(d); }
                    } else { self.w.get(T3).b(&[0x0e]).u(all.len() as u32 - 1); for t in &all { let d = self.label(k, self.at[t]); self.w.u(d); } }
                }
            }
            End::Return => { self.leave_op(&b); self.store(dirty); self.tell_flags(); let l = b.ins.last().unwrap().o; self.tell_twice(l.k == K::Ld || l.k == K::Ldm && l.n == 13); self.w.cy().b(&[0x0f]); }
            End::Away => { self.leave_op(&b); self.store(dirty); self.tell_flags(); self.tell_twice(false); self.w.get(T3); self.indirect(); self.w.b(&[0x0f]); }
            End::Tail(t) => { self.store(dirty); self.tell_twice(false); match self.index.get(t) { Some(&f) => { self.w.cy().b(&[0x10]).u(f); } None => { self.w.c(*t); self.indirect(); } } self.w.b(&[0x0f]); }
            End::Trap => { self.w.b(&[0x00]); }
        }
        if b.maybe != 14 { self.around.pop(); self.w.b(&[0x0b]); self.to(k, after(&b), &pipe) }
    }
    fn depth(&self, a: Around) -> u32 { (self.around.iter().rev().position(|x| *x == a).unwrap_or_else(|| { let w = match a { Around::Loop(t) => ("loop", t), Around::Behind(t) => ("behind", t), _ => ("", 0) }; panic!("{:?} head {:?} merge {:?} blocks {:?}", w, self.head, self.merge, self.b.iter().map(|b| (b.at, b.end.clone(), b.maybe)).collect::<Vec<_>>()) })) as u32 }
    fn label(&self, from: usize, t: usize) -> u32 { if t <= from { self.depth(Around::Loop(t)) } else { self.depth(Around::Behind(t)) } }
    /// Goes on with another block. Blocks are numbered so that only loops go back.
    fn to(&mut self, from: usize, t: u32, p: &Pipe) {
        let t = self.at[&t]; let c = self.begin_cost(t, *p); self.w.cost(c);
        if self.flat { self.w.c(t as u32).set(STATE); let d = self.depth(Around::Loop(0)); self.w.b(&[0x0c]).u(d); }
        else if t <= from || self.merge[t] { let d = self.label(from, t); self.w.b(&[0x0c]).u(d); } else { self.tree(t) }
    }
    /// A block with everything that can only be reached through it.
    fn tree(&mut self, k: usize) {
        if self.head[k] { self.w.b(&[0x03, 0x40]); self.around.push(Around::Loop(k)); }
        let mut m: Vec<usize> = self.kids[k].iter().copied().filter(|t| self.merge[*t]).collect(); m.sort_by(|a, b| b.cmp(a));
        for &t in &m { self.w.b(&[0x02, 0x40]); self.around.push(Around::Behind(t)); }
        self.block(k);
        for &t in m.iter().rev() { self.around.pop(); self.w.b(&[0x0b]); self.tree(t); }
        if self.head[k] { self.around.pop(); self.w.b(&[0x0b]); }
    }
}
fn function(entry: u32, body: Body, index: &HashMap<u32, u32>, odd: &HashMap<u32, u64>, guesses: &mut u32, costs: &mut Vec<u8>, base: u32) -> Vec<u8> {
    // Number the blocks so that each comes after those that lead to it, apart from loops.
    let all = body.blocks; let mut order = vec![]; let mut seen = HashSet::from([entry]); let mut path = vec![(entry, nexts(&all[&entry]), 0)];
    while let Some((at, l, k)) = path.last_mut() { if *k < l.len() { let t = l[*k]; *k += 1; if seen.insert(t) { path.push((t, nexts(&all[&t]), 0)) } } else { order.push(*at); path.pop(); } }
    order.reverse(); let at: HashMap<u32, usize> = order.iter().enumerate().map(|(i, a)| (*a, i)).collect(); let n = order.len(); let b: Vec<Block> = order.iter().map(|a| all[a].clone()).collect();
    let next: Vec<Vec<usize>> = b.iter().map(|b| nexts(b).iter().map(|t| at[t]).collect()).collect();
    let mut from = vec![vec![]; n]; for (k, l) in next.iter().enumerate() { for &t in l { from[t].push(k) } }
    let mut up = vec![usize::MAX; n]; up[0] = 0;
    loop { let mut again = false; for k in 1..n { let mut d = usize::MAX; for &q in &from[k] { if up[q] == usize::MAX { continue } if d == usize::MAX { d = q; continue } let (mut x, mut y) = (d, q); while x != y { while x > y { x = up[x] } while y > x { y = up[y] } } d = x } if up[k] != d { up[k] = d; again = true } } if !again { break } }
    let over = |a: usize, mut b: usize| { while b > a { b = up[b] } a == b };
    let (mut head, mut merge, mut kids, mut flat) = (vec![false; n], vec![false; n], vec![vec![]; n], false);
    for k in 0..n { if k > 0 { kids[up[k]].push(k) } let ahead = from[k].iter().filter(|q| **q < k).count(); merge[k] = ahead > 1; for &q in &from[k] { if q >= k { head[k] = true; if !over(k, q) { flat = true } } if matches!(b[q].end, End::Table(_)) { merge[k] = true } } }
    // Very deep ones would need too much room on the browser's stack.
    let mut deep = vec![0; n]; for k in 1..n { deep[k] = deep[up[k]] + 1; if deep[k] > 300 { flat = true } }
    // A block that only follows another on the same line does not have to look for that line again.
    let line_known = (0..n).map(|k| k > 0 && !from[k].is_empty() && from[k].iter().all(|&q| b[q].ins.last().is_some_and(|i| (i.p + i.o.len - 1) >> 5 == b[k].at >> 5 && !is_call(i.o.k)))).collect();
    let mut f = F { w: W::new(), b, at, kids, merge, head, around: vec![], live_in: vec![], dirty_in: vec![], facts: vec![], line_known, enters: vec![CLEAN; n], index, odd, tells: odd.get(&entry).is_some_and(|o| o >> NZ & 1 == 1), twice: odd.get(&entry).is_some_and(|o| o & TWICE != 0), guesses, costs, base, flat };
    // How the instructions before a block leave things, if there is only one way to come there.
    for k in 1..n { if let [q] = from[k][..] { if q < k {
        let mut p = f.enters[q]; let (mut at, len) = (0, f.b[q].ins.len()); loop { at = f.run_cost(q, at, &mut p).1; if at >= len { break } p = CLEAN }
        let on = matches!(&f.b[q].end, End::Fall(_)) || matches!(&f.b[q].end, End::If(_, t) | End::Zero(_, t) if *t == f.b[k].at) || f.b[q].maybe != 14 && after(&f.b[q]) == f.b[k].at; f.enters[k] = if on { p } else { p.jumped() };
    } } }
    if cfg!(feature = "trace") { f.w.c(!0).c(entry); for g in [0, 1, 2, 3] { f.w.global(false, g); } f.w.cy().b(&[0x10]).u(HOST).set_cy(); }
    f.facts(); f.flow(); let first = f.live_in[0]; f.fetch_from(first); let c = f.begin_cost(0, CLEAN); f.w.cost(c);
    if flat {
        f.w.c(0).set(STATE).b(&[0x03, 0x40]); f.around.push(Around::Loop(0)); for k in (0..n).rev() { f.w.b(&[0x02, 0x40]); f.around.push(Around::Behind(k)); }
        f.w.get(STATE).b(&[0x0e]).u(n as u32 - 1); for k in 0..n { f.w.u(k as u32); }
        for k in 0..n { f.around.pop(); f.w.b(&[0x0b]); f.block(k); } f.w.b(&[0x0b]);
    } else { f.tree(0) }
    f.w.b(&[0x00, 0x0b]);
    let mut o = vec![]; let l = &f.w.locals; let mut groups: Vec<(u32, u8)> = vec![]; for &t in l { match groups.last_mut() { Some(g) if g.1 == t => g.0 += 1, _ => groups.push((1, t)) } }
    leb(&mut o, groups.len() as u64); for (n, t) in groups { leb(&mut o, n as u64); o.push(t) } o.extend_from_slice(&f.w.o); o
}

// ---- The whole module.
pub struct Made { pub wasm: Vec<u8>, pub costs: Vec<u8>, pub functions: usize, pub code: usize, pub list: Vec<u32>, pub odd: HashMap<u32, u64> }
/// A piece that takes the return address of its caller from the stack, and so ends the caller too: the compiler's own multiplication has one.
const TWICE: u64 = 1 << 14;
/// Compilers that want small programs move what several functions have in common into a piece of its own, and call it. Such a piece does not keep to the
/// rules: it may change r4 to r11, s16 to s31 and the stack pointer, and leave flags behind. This finds for each function what it changes against the rules;
/// the bit of `NZ` says that somebody asks for its flags. Naming too much is no mistake, it only means to look again at what did not change.
fn odd(bodies: &BTreeMap<u32, Body>, old: &HashMap<u32, u64>) -> HashMap<u32, u64> {
    const KEPT: u64 = 0xffff_0000_0000_1ff0; const SP: u64 = 1 << 13; const TOLD: u64 = 1 << NZ;
    let mut odd = old.clone(); let mut asked: HashSet<u32> = HashSet::new(); let mut own: HashSet<u32> = HashSet::new(); let mut leads: Vec<(u32, u32, u64, bool)> = vec![];
    for (&e, b) in bodies {
        let (mut writes, mut pushed, mut popped, mut down, mut up) = (0, 0, 0, false, false);
        for i in b.blocks.values().flat_map(|b| &b.ins) {
            let o = &i.o; writes |= o.writes & KEPT; let stack = o.n == 13 && o.writes & SP != 0;
            match o.k {
                K::St | K::Std | K::Stm | K::Vstm if stack => { pushed |= o.reads; down = true } K::Ld | K::Ldd | K::Ldm | K::Vldm if o.n == 13 => { popped |= o.writes; up |= stack }
                K::Dpi if stack && o.a == 13 => down = true, K::Dpi if stack && o.a == 8 => up = true, _ if o.writes & SP != 0 => { down = true; up = true } _ => {}
            }
        }
        let clean = pushed & popped & KEPT; let ends = b.blocks.values().filter_map(|b| b.ins.last()).any(|i| i.o.n == 13 && (i.o.k == K::Ldm && i.o.imm >> 15 & 1 == 1 || i.o.k == K::Ld && i.o.d == 15)); if pushed & TWICE != 0 { own.insert(e); }
        odd.insert(e, writes & !clean | if down != up { SP } else { 0 } | if ends && pushed & TWICE == 0 { TWICE } else { 0 });
        for b in b.blocks.values() {
            if let End::Tail(t) = b.end { leads.push((e, t, !clean, true)) }
            for (q, i) in b.ins.iter().enumerate() { if i.o.k == K::Bl {
                leads.push((e, i.o.imm, !clean, false));
                for j in &b.ins[q + 1..] { if j.when != 14 || j.o.k == K::Bc && j.o.a != 14 || j.o.reads & TOLD != 0 { asked.insert(i.o.imm); break } if j.o.writes & TOLD != 0 || j.o.s == 2 || j.o.s == 1 && matches!(j.o.k, K::Dpi | K::Dpr | K::Shr | K::Mul) || is_call(j.o.k) { break } }
            } }
        }
    }
    for a in asked { if let Some(o) = odd.get_mut(&a) { *o |= TOLD } }
    loop {
        let mut again = false;
        for &(e, t, not, tail) in &leads {
            let o = odd.get(&t).copied().unwrap_or(0) & !TOLD & if tail && !own.contains(&e) { !0 } else { !TWICE } & (not | TWICE); let v = odd.get_mut(&e).unwrap(); if o & !*v != 0 { *v |= o; again = true }
            if tail && *v & TOLD != 0 { if let Some(w) = odd.get_mut(&t) { if *w & TOLD == 0 { *w |= TOLD; again = true } } }
        }
        if !again { return odd }
    }
}
/// `main`: the first module, with the whole program from `seeds` on (`sure` ones, and what only may be functions). Later ones hold what was missing.
pub fn translate(prog: &Program, seeds: &[u32], maybe: &[u32], old: &HashMap<u32, u64>, guesses: &mut u32, costs_used: usize, api: u32, main: bool) -> Made {
    let mut known: BTreeSet<u32> = seeds.iter().copied().collect(); let mut never: HashSet<u32> = HashSet::new(); let mut bodies: BTreeMap<u32, Body> = BTreeMap::new();
    let strangers: BTreeSet<u32> = old.keys().copied().collect();
    let strange = |e: u32, known: &BTreeSet<u32>| !known.contains(&e) && !strangers.contains(&e);
    // Something that looks like the beginning of a function, or that makes sense from beginning to end, is one. The more is known, the more makes sense.
    let begins = |m: u32| prog.half(m).is_some_and(|h| h >> 8 == 0xb5 || h == 0xe92d && prog.half(m + 2).is_some_and(|l| l & 0xa000 == 0 && l & 0x4000 != 0));
    for _ in 0..24 {
        let mut todo: Vec<u32> = known.iter().copied().collect(); bodies.clear(); let before = (known.len(), never.len());
        while let Some(e) = todo.pop() {
            if bodies.contains_key(&e) || strangers.contains(&e) || prog.half(e).is_none() { continue }
            let mut every = known.clone(); if !main { every.extend(&strangers); }
            let b = prog.explore(e, &every, &never); for &c in &b.calls { if known.insert(c) { todo.push(c) } } if !b.returns { never.insert(e); } bodies.insert(e, b);
        }
        if (known.len(), never.len()) != before { continue }
        let more: Vec<u32> = maybe.iter().copied().filter(|&m| strange(m, &known) && (begins(m) || !prog.explore(m, &known, &never).bad)).collect(); if more.is_empty() { break } known.extend(more);
    }
    let list: Vec<u32> = bodies.keys().copied().collect(); let first = READS + 1; let index: HashMap<u32, u32> = list.iter().enumerate().map(|(i, a)| (*a, first + i as u32)).collect();
    let odd = odd(&bodies, old); let mut costs = vec![0u8; costs_used]; let functions = bodies.len(); let mut code: Vec<Vec<u8>> = vec![reads()];
    for (e, b) in bodies { code.push(function(e, b, &index, &odd, guesses, &mut costs, prog.base)) }
    let enter = first + list.len() as u32; let mut entries: Vec<(u32, u32)> = list.iter().map(|a| ((a - prog.base) / 2, index[a])).collect();
    if main { code.push(enter_()); for k in 0..TABLES * 128 { entries.push(((api - prog.base) / 2 + k, enter + 1 + k)); code.push(system(k)) } }
    let mut o = b"\0asm\x01\0\0\0".to_vec();
    let mut section = |id: u8, v: Vec<u8>| { o.push(id); leb(&mut o, v.len() as u64); o.extend(v) };
    // Types: 0 a function of the program, 1 to 3 the emulator's, 4 `enter`.
    let mut v = vec![5]; for (a, r) in [(1, 1), (3, 1), (2, 1), (7, 1), (5, 1)] { v.push(0x60); v.push(a); v.extend(std::iter::repeat_n(0x7f, a as usize)); v.push(r); v.push(0x7f) } section(1, v);
    let name = |v: &mut Vec<u8>, s: &str| { v.push(s.len() as u8); v.extend(s.bytes()) };
    let mut v = vec![]; leb(&mut v, 7 + if main { 0 } else { GLOBALS as u64 });
    for (n, t) in [("miss_i", 1), ("miss_d", 2), ("wrote", 1), ("host", 3), ("absent", 2)] { name(&mut v, "e"); name(&mut v, n); v.push(0); v.push(t) }
    name(&mut v, "e"); name(&mut v, "memory"); v.extend([2, 0, 1]); name(&mut v, "e"); name(&mut v, "table"); v.extend([1, 0x70, 0, 1]);
    let kind = |g: u32| if g < 16 { 0x7f } else { 0x7d };
    if !main { for g in 0..GLOBALS { name(&mut v, "g"); name(&mut v, &format!("g{g}")); v.extend([3, kind(g), 1]) } } section(2, v);
    let mut v = vec![]; leb(&mut v, code.len() as u64); v.push(1); for _ in &list { v.push(0) } if main { v.push(4); v.extend(std::iter::repeat_n(0, TABLES as usize * 128)) } section(3, v);
    if main {
        let mut v = vec![]; leb(&mut v, GLOBALS as u64); for g in 0..GLOBALS { v.extend([kind(g), 1]); if g == 13 { v.push(0x41); sleb(&mut v, STACK as i64); v.push(0x0b) } else if g < 16 { v.extend([0x41, 0, 0x0b]) } else { v.extend([0x43, 0, 0, 0, 0, 0x0b]) } } section(6, v);
        let mut v = vec![]; leb(&mut v, GLOBALS as u64 + 1); for g in 0..GLOBALS { name(&mut v, &format!("g{g}")); v.push(3); leb(&mut v, g as u64) } name(&mut v, "enter"); v.push(0); leb(&mut v, enter as u64); section(7, v);
    }
    entries.sort(); let mut v = vec![]; let mut segments: Vec<(u32, Vec<u32>)> = vec![]; for (at, f) in entries { match segments.last_mut() { Some((s, l)) if *s + l.len() as u32 == at => l.push(f), _ => segments.push((at, vec![f])) } }
    leb(&mut v, segments.len() as u64); for (at, l) in segments { v.extend([0, 0x41]); sleb(&mut v, at as i64); v.push(0x0b); leb(&mut v, l.len() as u64); for f in l { leb(&mut v, f as u64) } } section(9, v);
    let mut v = vec![]; leb(&mut v, code.len() as u64); let mut size = 0; for c in code { size += c.len(); leb(&mut v, c.len() as u64); v.extend(c) } section(10, v);
    Made { wasm: o, costs: costs.split_off(costs_used), functions, code: size, list, odd }
}
/// Reads several words: (address, bytes, cycles) gives the cycles. Looks once at every line it touches.
fn reads() -> Vec<u8> {
    let mut w = W::new(); w.locals = vec![0; 2]; // the other two arguments
    let g = |w: &mut W, i: u32| { w.b(&[0x20]).u(i); };
    g(&mut w, 0); w.c(FAST).b(&[0x4f, 0x04, 0x40]); g(&mut w, 2); w.b(&[0x0f, 0x0b]);
    // 1 becomes the last line, 0 the present one
    g(&mut w, 0); g(&mut w, 1); w.b(&[0x6a]).c(1).b(&[0x6b]).c(5).b(&[0x76, 0x21, 1]); g(&mut w, 0); w.c(5).b(&[0x76, 0x21, 0, 0x03, 0x40]);
    g(&mut w, 0); w.b(&[0xfd, 0x11]); g(&mut w, 0); w.c(31).b(&[0x71]).c(4).b(&[0x74, 0xfd, 0x00, 4]).u(DTAG).b(&[0xfd, 0x37, 0xfd, 0x53, 0x45, 0x04, 0x40]);
    g(&mut w, 0); g(&mut w, 2); w.b(&[0x10]).u(MISS_D).b(&[0x21, 2, 0x0b]); g(&mut w, 0); w.c(1).b(&[0x6a, 0x22, 0]); g(&mut w, 1); w.b(&[0x4d, 0x0d, 0, 0x0b]); g(&mut w, 2); w.b(&[0x0b]);
    let mut o = vec![0]; o.extend(w.o); o
}
/// From outside: (function, a, b, c, d) gives the cycles; what it returned goes to the first word of `COSTS_END`, or as a float to 128 behind it. Two more arguments come from 136 behind it and go to the stack. All registers are as before afterwards.
fn enter_() -> Vec<u8> {
    let mut o = vec![2, 16, 0x7f, 32, 0x7d]; let mut w = W::new(); let l = |g: u32| 5 + g;
    for g in 0..GLOBALS { w.global(false, g).b(&[0x21]).u(l(g)); }
    for r in 0..4 { w.b(&[0x20]).u(r + 1).global(true, r); } for i in 0..8 { w.c(COSTS_END).load(0x2a, 96 + 4 * i).global(true, 16 + i); }
    w.global(false, 13).c(8).b(&[0x6b]).global(true, 13); for i in 0..2 { w.global(false, 13).c(COSTS_END).load(0x28, 136 + 4 * i).load(0x36, 4 * i); }
    w.b(&[0x20, 0]).c(AT).b(&[0x6b]).c(1).b(&[0x76, 0x25, 0, 0xd1, 0x04, 0x40, 0x20, 0]).c(0).b(&[0x10]).u(ABSENT).b(&[0x1a, 0x0b]); // nobody saw it before
    w.c(0).b(&[0x20, 0]).c(AT).b(&[0x6b]).c(1).b(&[0x76, 0x11, 0, 0, 0x21]).u(5 + 14);
    w.c(COSTS_END).global(false, 0).load(0x36, 0).c(COSTS_END).global(false, 16).load(0x38, 128); for g in 0..GLOBALS { if g != 14 { w.b(&[0x20]).u(l(g)).global(true, g); } } w.b(&[0x20]).u(5 + 14).b(&[0x0b]); o.extend(w.o); o
}
/// One of the functions of the system: `host` does it, and its results lie behind `COSTS_END`.
fn system(k: u32) -> Vec<u8> {
    let mut w = W::new(); for i in 0..5 { w.c(COSTS_END).global(false, 16 + i).load(0x38, 16 + 4 * i); } w.c(k); for r in [0, 1, 2, 3, 13] { w.global(false, r); } w.cy().b(&[0x10]).u(HOST).set_cy();
    w.c(COSTS_END).load(0x28, 0).global(true, 0).c(COSTS_END).load(0x28, 4).global(true, 1).c(COSTS_END).load(0x2a, 8).global(true, 16); for i in 0..3 { w.c(COSTS_END).load(0x2a, 80 + 4 * i).global(true, 17 + i); } for r in [2, 3, 12] { w.c(0xdead_beef).global(true, r); } w.cy().b(&[0x0b]);
    let mut o = vec![0]; o.extend(w.o); o
}
