// The emulator that this one is checked against: a plain interpreter in C, one instruction after the other. It runs pdex.elf, which the SDK's tools make on
// the way to a .pdx, and counts what a Cortex-M7 at 168 MHz with 4 KB of code and 4 KB of data close by would need.
//   clang -O3 -I $PLAYDATE_SDK_PATH/C_API reference/cpu.c -o target/cpu
//   target/cpu pdex.elf FILE -same 120 -scene 0      one number per picture, for same.mjs
//   target/cpu bench/Source/pdex.elf /dev/null -scene -2      the speed test, for bench/compare.py
// It grew inside the game Coconut Island, so some of its options are of use only there.
#define TARGET_EXTENSION 1
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "pd_api.h"
#pragma STDC FP_CONTRACT OFF
typedef uint8_t u8; typedef uint16_t u16; typedef uint32_t u32; typedef uint64_t u64; typedef int32_t i32; typedef int64_t i64;

// ---- What things cost, in cycles, as a real Playdate measured it: see ../bench. Events are counted in cycles right away, so all these are 1.
enum { BASE, IMISS, DREAD, XLOAD, XSTORE, WRONG, CALLS, KINDS };
static const char *const KIND[] = { "base", "imiss", "dread", "xload", "xstore", "wrong", "calls" };
static double cost[KINDS] = { 1, 1, 1, 0, 1, 1, 1 };
static double MHZ = 164.5; // 168, but the system takes a little for itself
static u64 ev[KINDS]; // BASE is filled in from `cyc` when somebody looks

// ---- Memory.
#ifndef CHANCE
#define CHANCE 1
#endif
#define AT 0x90000000u
#define TCM 0x20000000u
#define HEAP 0xA0000000u
#define FRAME 0x20040000u
#define API 0xF0000000u
#define DONE 0xF7770000u
static u8 *img, tcm[0x20000], *heap, frame[LCD_ROWSIZE * LCD_ROWS + 64]; static u32 size, text, top = 64;
static u32 R[16], S[32]; static int N, Z, C, V, FN, FZ, FC, FV; static u32 GE;
static u32 pc; static u8 it;
static void trace(const char *why) {
    fprintf(stderr, "STOPPED: %s at %08x (lr %08x sp %08x), linked at %x\n", why, pc, R[14], R[13], pc - AT); exit(3);
}
static inline u8 *mem(u32 a) {
    if (a - AT < size) return img + (a - AT);
    if (a - TCM < sizeof tcm) return tcm + (a - TCM);
    if (a - FRAME < sizeof frame) return frame + (a - FRAME);
    if (a - HEAP < (1 << 22)) return heap + (a - HEAP);
    char b[60]; snprintf(b, sizeof b, "no memory at %08x", a); trace(b); return 0;
}

// ---- Caches: 32 bytes a line, 64 ways of finding it: code 2 x 64, data 4 x 32.
static u32 itag[64][2], dtag[32][4]; static u8 iold[64], dold[32][4];
static u64 cyc; static int used_mem, used_fp, used_n, used_mul;
// Which line makes room for a new one is as good as chance on this processor.
static u32 dice = 1; static inline u32 roll(void) { dice ^= dice << 13; dice ^= dice >> 17; dice ^= dice << 5; return dice; }
static FILE *lines; static int lines_on;
// The slow memory does one thing at a time. The first word of a line comes after a while, the others follow, and the next line has to wait until all are here.
// What is written waits in a queue and goes out whenever nothing is read; it only holds up the program when the queue is full.
enum { FIRST = 130, NEXT = 20, CODE = 270, DATA = 250, WORD = 30, QUEUE = 64 * WORD, MISSED = 6 };
static u64 stalls, free_at, mark, owed, fill_at; static u32 fill_line, fill_word, last_word;
static inline u64 clock_(void) { return cyc + stalls; }
static inline void drain(u64 now) { u64 from = mark > free_at ? mark : free_at; if (now > from) { u64 idle = now - from; owed = owed > idle ? owed - idle : 0; } if (now > mark) mark = now; }
static inline u32 line_comes(u32 whole) { u64 now = clock_(); drain(now); u64 at = now > free_at ? now : free_at; if (owed) at += WORD / 2; free_at = at + whole; u32 w = at + FIRST - now; stalls += w; return w; }
static inline u32 word_goes(u32 a) { if (a >> 2 == last_word) return 0; last_word = a >> 2; u64 now = clock_(); drain(now); owed += WORD; if (owed <= QUEUE) return 0; u64 to = (now > free_at ? now : free_at) + owed - QUEUE; u32 w = to - now; stalls += w; owed = QUEUE; mark = to; return w; }
static inline int fetch(u32 line) {
    if (lines_on) { u32 q = line - (AT >> 5); fwrite(&q, 4, 1, lines); }
    u32 s = line & 63;
    if (itag[s][0] == line) { iold[s] = 1; return 0; }
    if (itag[s][1] == line) { iold[s] = 0; return 0; }
    int w = CHANCE ? roll() >> 7 & 1 : iold[s]; itag[s][w] = line; iold[s] = !w; u32 k = line_comes(CODE); ev[IMISS] += k; fill_line = line; fill_at = clock_(); fill_word = 99; return k;
}
static u32 *pi, *pd_, *pn, *pw; static u64 *pc_; // by address: misses of code, misses of data, times, cycles
static u32 free_, freelen; // what if this memory were fast? -free NAME
static inline void touch(u32 a, int write) {
    if (a - free_ < freelen) return;
    if (a - TCM < sizeof tcm || a >= FRAME && a < FRAME + sizeof frame) return;
    if (write) { u32 k = word_goes(a); ev[XSTORE] += k; pw[(pc - AT) >> 1] += k; } else ev[XLOAD]++;
    u32 line = a >> 5, s = line & 31; u32 *t = dtag[s]; u8 *o = dold[s]; int w;
    for (w = 0; w < 4; w++) if (t[w] == line) goto have;
    // What is written goes straight out to the slow memory and does not take a place here.
    if (write) return;
    if (CHANCE) { w = roll() >> 7 & 3; t[w] = line; u32 k = line_comes(DATA); ev[DREAD] += k; pd_[(pc - AT) >> 1] += k; return; }
    for (w = 0; o[w] != 3; w++) ;
    t[w] = line; { u32 k = line_comes(DATA); ev[DREAD] += k; pd_[(pc - AT) >> 1] += k; }
have:
    if (o[w]) { u8 k = o[w]; for (int i = 0; i < 4; i++) if (o[i] < k) o[i]++; o[w] = 0; }
}
static inline u32 rd(u32 a, int n) { touch(a, 0); u8 *p = mem(a); u32 v = 0; memcpy(&v, p, n); return v; }
static inline void slip(int n) { ev[WRONG] += n; stalls += n; }
static inline void wr(u32 a, u32 v, int n) { touch(a, 1); if (n < 4 && a - TCM < sizeof tcm) slip(2); memcpy(mem(a), &v, n); }

// ---- Instructions, taken apart once.
enum { NEW, BAD, DPI, DPR, SHR, MOVW, MOVT, ADR, LD, ST, LDD, STD, LDM, STM, BC, BL, BX, BLX, CBZ, TB, IT, NOP, MUL, MLA, MLS, UMULL, SMULL, UMLAL, SMLAL, UDIV, SDIV, SMUL16, SMMUL, SMULW,
    EXT, CLZ, RBIT, REV, REV16, REVSH, BFI, BFX, SBFX, SAT, PAR, SEL, PKH, VLD, VST, VLDM, VSTM, VRS, VSR, VRRS, VSRR, VMRS, VMSR, VIMM, VMLA, VMLS, VNMLA, VNMLS, VMUL, VNMUL, VADD, VSUB, VDIV, VFMA, VFMS, VFNMA, VFNMS,
    VMOV, VABS, VNEG, VSQRT, VCMP, VCMP0, VRINT, VFROM, VTO, VFIX, VSELECT, VMAX, VMIN, VMOVD, STX };
enum { ALU, MEM, FP, MULT, JUMP, DIVS };
typedef struct { u8 op, len, d, n, m, a, s, cls; u32 imm; u8 lat, hook, pred, w; u64 in, out; } Op;
static Op *ops;
#define FLAGS (1ull << 16)
#define FPF (1ull << 17)
#define RB(r) (1ull << (r))
#define SB(r) (1ull << (32 + (r)))
static u32 bits(u32 v, int hi, int lo) { return v >> lo & ((1ull << (hi - lo + 1)) - 1); }
static i32 sx(u32 v, int n) { return (i32)(v << (32 - n)) >> (32 - n); }
static u32 thumbimm(u32 i12, u8 *carry) {
    u32 b = i12 & 255; *carry = 2;
    if (!(i12 >> 10)) { switch (i12 >> 8 & 3) { case 0: return b; case 1: return b << 16 | b; case 2: return b << 24 | b << 8; default: return b * 0x01010101u; } }
    b |= 128; int r = i12 >> 7; b = b >> r | b << (32 - r); *carry = b >> 31; return b;
}
static u64 pair(int dbl, int r) { return dbl ? SB(r * 2) | SB(r * 2 + 1) : SB(r); }
static void vfp(Op *o, u32 a, u32 b) {
    int D = a >> 6 & 1, Vn = a & 15, Vd = b >> 12, dbl = b >> 8 & 1, Nn = b >> 7 & 1, M = b >> 5 & 1, Vm = b & 15;
    int d = dbl ? D << 4 | Vd : Vd << 1 | D, n = Vn << 1 | Nn, m = Vm << 1 | M;
    o->cls = FP; o->d = d; o->n = n; o->m = m; o->lat = 3; o->s = dbl;
    if ((a & 0xfe00) == 0xec00) { // moving in and out
        if ((a & 0xffe0) == 0xec40) { // two at once
            int l = a >> 4 & 1, r1 = Vd, r2 = Vn, s = dbl ? (M << 4 | Vm) * 2 : m; o->op = l ? VRRS : VSRR; o->d = r1; o->n = r2; o->m = s; o->cls = MEM; o->lat = l ? 3 : 1;
            u64 r = RB(r1) | RB(r2), v = SB(s) | SB(s + 1); o->in = l ? v : r; o->out = l ? r : v; return;
        }
        int P = a >> 8 & 1, U = a >> 7 & 1, W = a >> 5 & 1, L = a >> 4 & 1; u32 imm = (b & 255) * 4; o->n = Vn; o->cls = MEM; o->lat = 2;
        if (P && !W) { o->op = L ? VLD : VST; o->imm = U ? imm : -imm; u64 v = pair(dbl, d); if (L) o->out = v; else o->in = v; o->in |= RB(Vn); return; }
        int k = b & 255; o->op = L ? VLDM : VSTM; if (dbl) { o->d = d * 2; k &= ~1; } o->imm = k; o->a = W; o->s = P; // P: downwards first
        for (int i = 0; i < k; i++) if (L) o->out |= SB(o->d + i); else o->in |= SB(o->d + i);
        o->in |= RB(Vn); if (W) o->out |= RB(Vn); return;
    }
    if (a >> 8 == 0xee && (b & 0x10)) {
        int k = a >> 4 & 15; o->cls = ALU; o->lat = 1; o->d = Vd;
        if (dbl) { int s = (Nn << 4 | Vn) * 2 + (k >> 1 & 1); o->n = s; o->op = k & 1 ? VRS : VSR; }
        else if (k == 0) o->op = VSR; else if (k == 1) o->op = VRS; else if (k == 14) { o->op = VMSR; o->in = RB(Vd); o->out = FPF; return; } else if (k == 15) { o->op = VMRS; o->in = FPF; if (Vd == 15) o->out = FLAGS; else o->out = RB(Vd); return; } else { o->op = BAD; return; }
        if (o->op == VSR) o->in = RB(Vd), o->out = SB(o->n); else o->in = SB(o->n), o->out = RB(Vd);
        return;
    }
    if (dbl) { // only moving; there is no other arithmetic with doubles on this one
        if ((a & 0xffbf) == 0xeeb0 && (b & 0xd0) == 0x40) { o->op = VMOVD; o->d = d * 2; o->m = (M << 4 | Vm) * 2; o->in = SB(o->m) | SB(o->m + 1); o->out = SB(o->d) | SB(o->d + 1); o->lat = 1; return; }
        o->op = BAD; return;
    }
    int op = b >> 6 & 1; o->in = SB(n) | SB(m); o->out = SB(d);
    if (a >> 8 == 0xfe) {
        if (!(a & 0x80)) { o->op = VSELECT; o->a = a >> 4 & 3; o->in |= FLAGS; return; }
        if ((a & 0x30) == 0) { o->op = op ? VMIN : VMAX; return; }
        if ((a & 0x3c) == 0x38) { o->op = VRINT; o->a = a & 3; o->in = SB(m); return; }
        if ((a & 0x3c) == 0x3c) { o->op = VTO; o->a = a & 3; o->s = Nn; o->in = SB(m); return; }
        o->op = BAD; return;
    }
    switch (a >> 4 & 0xb) {
    case 0: o->op = op ? VMLS : VMLA; o->in |= SB(d); o->lat = 6; return;
    case 1: o->op = op ? VNMLA : VNMLS; o->in |= SB(d); o->lat = 6; return;
    case 2: o->op = op ? VNMUL : VMUL; return;
    case 3: o->op = op ? VSUB : VADD; return;
    case 8: o->op = VDIV; o->cls = DIVS; o->lat = 17; return;
    case 9: o->op = op ? VFNMA : VFNMS; o->in |= SB(d); o->lat = 5; return;
    case 10: o->op = op ? VFMS : VFMA; o->in |= SB(d); o->lat = 5; return;
    }
    if (!op) { u32 i = (a & 15) << 4 | (b & 15); o->op = VIMM; o->cls = ALU; o->imm = (i >> 7) << 31 | ((i >> 6 & 1) ? 0x1f : 0x20) << 25 | (i & 63) << 19; o->in = 0; o->lat = 1; return; }
    o->in = SB(m); int hi = b >> 7 & 1;
    switch (a & 15) {
    case 0: o->op = hi ? VABS : VMOV; if (!hi) o->lat = 1, o->cls = ALU; return;
    case 1: o->op = hi ? VSQRT : VNEG; if (hi) o->cls = DIVS, o->lat = 14; return;
    case 4: o->op = VCMP; o->in |= SB(d); o->out = FPF; o->lat = 4; return;
    case 5: o->op = VCMP0; o->in = SB(d); o->out = FPF; o->lat = 4; return;
    case 6: o->op = VRINT; o->a = hi ? 4 : 1; return;
    case 7: if (hi) { o->op = BAD; return; } o->op = VRINT; o->a = 1; return;
    case 8: o->op = VFROM; o->s = hi; return;
    case 12: case 13: o->op = VTO; o->s = a & 1; o->a = hi ? 4 : 1; return;
    case 10: case 11: case 14: case 15: { int f = (a & 1) ? 0 : 0; (void)f; int sz = hi ? 32 : 16; o->op = VFIX; o->s = a & 1; o->a = a >> 2 & 1; o->w = sz; o->imm = sz - ((b & 15) << 1 | M); o->in = SB(d); return; }
    }
    o->op = BAD;
}
// The flags are written unless inside IT: s = 1 for those, 2 for always.
static void dp(Op *o, int k, int d, int n, int s) {
    o->a = k; o->d = d; o->n = n; o->s = s;
    if (k == 0 || k == 4 || k == 8 || k == 13) { if (d == 15 && s) o->d = 16; }
    if ((k == 2 || k == 3) && n == 15) { o->n = 16; } else o->in |= RB(n);
    if (o->d < 16) o->out |= RB(o->d); if (s) o->out |= FLAGS; if (k == 10 || k == 11) o->in |= FLAGS;
}
static void ldst(Op *o, int load, int kind, int t, int n, int mode, u32 imm, int m) { // kind: 0 1 2 = bytes as power, + 4 signed
    o->op = load ? LD : ST; o->cls = MEM; o->lat = 2; o->d = t; o->n = n; o->a = mode; o->imm = imm; o->m = m; o->s = kind;
    o->in = RB(n); if (mode == 1) o->in |= RB(m); if (load) o->out = RB(t); else o->in |= RB(t); if (mode > 1) o->out |= RB(n);
}
static void many(Op *o, int load, int n, u32 list, int wb, int down) {
    o->op = load ? LDM : STM; o->cls = MEM; o->lat = 2; o->n = n; o->imm = list; o->s = wb; o->a = down; o->in = RB(n); if (load) o->out |= list; else o->in |= list; if (wb) o->out |= RB(n);
}
static void take(Op *o, u32 p) {
    u8 hook = o->hook; memset(o, 0, sizeof *o); o->hook = hook; o->pred = 1;
    u16 *h = (u16 *)(img + (p - AT)); u32 a = h[0], b = h[1]; o->len = 2; o->lat = 1; o->op = BAD;
    if (a < 0xe800) {
        int d = a & 7, n = a >> 3 & 7, m = a >> 6 & 7, i5 = a >> 6 & 31, e = a >> 8 & 7;
        switch (a >> 11) {
        case 0: case 1: case 2: { int t = a >> 11; o->op = DPR; dp(o, 2, d, 15, 1); o->m = n; o->in |= RB(n); o->imm = t << 8 | (i5 ? i5 : t ? 32 : 0); return; }
        case 3: if (a & 0x400) { o->op = DPI; o->imm = m; o->m = 2; } else { o->op = DPR; o->m = m; o->in = RB(m); } dp(o, a & 0x200 ? 13 : 8, d, n, 1); return;
        case 4: o->op = DPI; o->imm = a & 255; o->m = 2; dp(o, 2, e, 15, 1); return;
        case 5: o->op = DPI; o->imm = a & 255; o->m = 2; dp(o, 13, 15, e, 2); return;
        case 6: case 7: o->op = DPI; o->imm = a & 255; o->m = 2; dp(o, a >> 11 == 6 ? 8 : 13, e, e, 1); return;
        case 8:
            if (a & 0x400) {
                int dd = (a >> 4 & 8) | d, mm = a >> 3 & 15;
                switch (a >> 8 & 3) {
                case 0: o->op = DPR; o->m = mm; o->in = RB(mm); dp(o, 8, dd, dd, 0); if (dd == 15) o->cls = JUMP; return;
                case 1: o->op = DPR; o->m = mm; o->in = RB(mm); dp(o, 13, 15, dd, 2); return;
                case 2: o->op = DPR; o->m = mm; o->in = RB(mm); dp(o, 2, dd, 15, 0); if (dd == 15) o->cls = JUMP; return;
                default: o->op = a & 128 ? BLX : BX; o->cls = JUMP; o->m = mm; o->in = RB(mm); if (a & 128) o->out = RB(14); return;
                }
            }
            o->m = n; o->in = RB(n);
            switch (a >> 6 & 15) {
            case 0: o->op = DPR; dp(o, 0, d, d, 1); return;
            case 1: o->op = DPR; dp(o, 4, d, d, 1); return;
            case 2: case 3: case 4: case 7: o->op = SHR; o->a = (a >> 6 & 15) == 7 ? 3 : (a >> 6 & 15) - 2; o->d = d; o->n = d; o->s = 1; o->in |= RB(d); o->out = RB(d) | FLAGS; return;
            case 5: o->op = DPR; dp(o, 10, d, d, 1); return;
            case 6: o->op = DPR; dp(o, 11, d, d, 1); return;
            case 8: o->op = DPR; dp(o, 0, 15, d, 2); return;
            case 9: o->op = DPI; o->in = 0; o->m = 2; dp(o, 14, d, n, 1); return;
            case 10: o->op = DPR; dp(o, 13, 15, d, 2); return;
            case 11: o->op = DPR; dp(o, 8, 15, d, 2); return;
            case 12: o->op = DPR; dp(o, 2, d, d, 1); return;
            case 13: o->op = MUL; o->cls = MULT; o->lat = 2; o->d = d; o->n = n; o->m = d; o->s = 1; o->in |= RB(d); o->out = RB(d) | FLAGS; return;
            case 14: o->op = DPR; dp(o, 1, d, d, 1); return;
            default: o->op = DPR; dp(o, 3, d, 15, 1); return;
            }
        case 9: ldst(o, 1, 2, e, 15, 0, (a & 255) * 4, 0); return;
        case 10: case 11: { static const u8 K[] = { 2, 1, 0, 4, 2, 1, 0, 5 }; int k = a >> 9 & 7; ldst(o, k >= 3, K[k], d, n, 1, 0, m); return; }
        case 12: ldst(o, 0, 2, d, n, 0, i5 * 4, 0); return;
        case 13: ldst(o, 1, 2, d, n, 0, i5 * 4, 0); return;
        case 14: ldst(o, 0, 0, d, n, 0, i5, 0); return;
        case 15: ldst(o, 1, 0, d, n, 0, i5, 0); return;
        case 16: ldst(o, 0, 1, d, n, 0, i5 * 2, 0); return;
        case 17: ldst(o, 1, 1, d, n, 0, i5 * 2, 0); return;
        case 18: ldst(o, 0, 2, e, 13, 0, (a & 255) * 4, 0); return;
        case 19: ldst(o, 1, 2, e, 13, 0, (a & 255) * 4, 0); return;
        case 20: o->op = ADR; o->d = e; o->imm = (a & 255) * 4; o->out = RB(e); return;
        case 21: o->op = DPI; o->imm = (a & 255) * 4; o->m = 2; dp(o, 8, e, 13, 0); return;
        case 22: case 23:
            if ((a & 0xff00) == 0xb000) { o->op = DPI; o->imm = (a & 127) * 4; o->m = 2; dp(o, a & 128 ? 13 : 8, 13, 13, 0); return; }
            if ((a & 0xf500) == 0xb100) { o->op = CBZ; o->cls = JUMP; o->n = d; o->a = a >> 11 & 1; o->imm = p + 4 + ((a >> 9 & 1) << 6 | (a >> 3 & 31) << 1); o->in = RB(d); return; }
            if ((a & 0xff00) == 0xb200) { static const u8 K[] = { 5, 4, 1, 0 }; o->op = EXT; o->a = K[a >> 6 & 3]; o->d = d; o->n = 15; o->m = n; o->in = RB(n); o->out = RB(d); return; }
            if ((a & 0xfe00) == 0xb400) { many(o, 0, 13, (a & 255) | (a >> 8 & 1) << 14, 1, 1); return; }
            if ((a & 0xfe00) == 0xbc00) { many(o, 1, 13, (a & 255) | (a >> 8 & 1) << 15, 1, 0); return; }
            if ((a & 0xff00) == 0xba00) { o->op = (a >> 6 & 3) == 0 ? REV : (a >> 6 & 3) == 1 ? REV16 : REVSH; o->d = d; o->m = n; o->in = RB(n); o->out = RB(d); return; }
            if ((a & 0xff00) == 0xbf00) { if (a & 15) { o->op = IT; o->imm = a & 255; } else o->op = NOP; return; }
            if ((a & 0xffe0) == 0xb660) { o->op = NOP; return; }
            return;
        case 24: many(o, 0, e, a & 255, 1, 0); return;
        case 25: many(o, 1, e, a & 255, !(a >> e & 1), 0); return;
        case 26: case 27: if ((a >> 8 & 15) >= 14) return; o->op = BC; o->cls = JUMP; o->a = a >> 8 & 15; o->imm = p + 4 + sx(a & 255, 8) * 2; o->in = FLAGS; return;
        case 28: o->op = BC; o->cls = JUMP; o->a = 14; o->imm = p + 4 + sx(a & 0x7ff, 11) * 2; return;
        }
        return;
    }
    o->len = 4; int n = a & 15, d = b >> 8 & 15, t = b >> 12, m = b & 15;
    if ((a & 0xec00) == 0xec00 && ((b >> 9 & 7) == 5)) { vfp(o, a, b); return; }
    if ((a & 0xfe00) == 0xe800) {
        int W = a >> 5 & 1, L = a >> 4 & 1;
        if (!(a & 0x40)) { many(o, L, n, b, W, (a >> 7 & 3) == 2); return; }
        if ((a & 0xfff0) == 0xe8d0 && (b & 0xffe0) == 0xf000) { o->op = TB; o->cls = JUMP; o->n = n; o->m = m; o->a = b >> 4 & 1; o->in = RB(n) | RB(m); return; }
        int P = a >> 8 & 1, U = a >> 7 & 1;
        // Reading and writing for a number that two share, see `cc_missed`. Nobody comes in between here, so it always works.
        if ((a & 0xfff0) == 0xe850) { o->op = LD; o->cls = MEM; o->lat = 2; o->n = n; o->d = t; o->s = 2; o->imm = (b & 255) * 4; o->in = RB(n); o->out = RB(t); return; }
        if ((a & 0xfff0) == 0xe840) { o->op = STX; o->cls = MEM; o->lat = 2; o->n = n; o->d = t; o->m = d; o->imm = (b & 255) * 4; o->in = RB(n) | RB(t); o->out = RB(d); return; }
        if (!P && !W) return;
        u32 imm = (b & 255) * 4; o->op = L ? LDD : STD; o->cls = MEM; o->lat = 2; o->n = n; o->d = t; o->m = d; o->imm = U ? imm : -imm; o->a = !P ? 3 : W ? 2 : 0;
        o->in = RB(n); u64 v = RB(t) | RB(d); if (L) o->out = v; else o->in |= v; if (W) o->out |= RB(n); return;
    }
    if ((a & 0xfe00) == 0xea00) {
        int k = a >> 5 & 15, s = (a >> 4 & 1) * 2, ty = b >> 4 & 3, am = (b >> 12 & 7) << 2 | (b >> 6 & 3); o->m = m; o->in = RB(m);
        if (k == 6) { o->op = PKH; o->d = d; o->n = n; o->a = ty >> 1; o->imm = am; o->in |= RB(n); o->out = RB(d); return; }
        o->op = DPR; dp(o, k, d, n, s); if (!am && ty) { if (ty == 3) ty = 4, o->in |= FLAGS; else am = 32; } o->imm = ty << 8 | am; return;
    }
    if ((a & 0xf800) == 0xf000) {
        u32 i = a >> 10 & 1;
        if (b & 0x8000) {
            u32 sg = i;
            if ((b & 0x5000) == 0) { // conditional, or something for the system
                int c = a >> 6 & 15;
                if (c < 14) { o->op = BC; o->cls = JUMP; o->a = c; o->in = FLAGS; o->imm = p + 4 + sx(sg << 20 | (b >> 11 & 1) << 19 | (b >> 13 & 1) << 18 | (a & 63) << 12 | (b & 0x7ff) << 1, 21); return; }
                if ((a & 0xfff0) == 0xf3e0) { o->op = MOVW; o->d = d; o->out = RB(d); return; } // mrs: 0
                o->op = NOP; return;
            }
            u32 i1 = !((b >> 13 & 1) ^ sg), i2 = !((b >> 11 & 1) ^ sg); u32 to = p + 4 + sx(sg << 24 | i1 << 23 | i2 << 22 | (a & 0x3ff) << 12 | (b & 0x7ff) << 1, 25);
            if (!(b & 0x1000)) return;
            o->op = b & 0x4000 ? BL : BC; o->a = 14; o->cls = JUMP; o->imm = to; if (o->op == BL) o->out = RB(14); return;
        }
        u32 i12 = i << 11 | (b >> 12 & 7) << 8 | (b & 255);
        if (!(a & 0x200)) { u8 c; o->imm = thumbimm(i12, &c); o->op = DPI; dp(o, a >> 5 & 15, d, n, (a >> 4 & 1) * 2); o->m = c; return; }
        o->d = d; o->n = n; o->out = RB(d); o->in = RB(n); int lsb = (b >> 12 & 7) << 2 | (b >> 6 & 3), w = b & 31;
        switch (a >> 4 & 31) {
        case 0: case 10: if (n == 15) { o->op = ADR; o->in = 0; o->imm = (a >> 7 & 1) ? -i12 : i12; return; } o->op = DPI; o->m = 2; o->imm = i12; o->a = (a >> 7 & 1) ? 13 : 8; return;
        case 4: o->op = MOVW; o->in = 0; o->imm = n << 12 | i12; return;
        case 12: o->op = MOVT; o->in = RB(d); o->imm = n << 28 | i12 << 16; return;
        case 16: case 18: case 24: case 26: o->op = SAT; o->a = a >> 7 & 1; o->s = a >> 5 & 1; o->m = lsb; o->imm = w; if (o->s && !lsb) o->op = BAD; return;
        case 20: o->op = SBFX; o->m = lsb; o->imm = w + 1; return;
        case 28: o->op = BFX; o->m = lsb; o->imm = w + 1; return;
        case 22: o->op = BFI; o->m = lsb; o->imm = w - lsb + 1; o->in = RB(d); if (n != 15) o->in |= RB(n); return;
        }
        return;
    }
    if ((a & 0xfe00) == 0xf800) {
        int L = a >> 4 & 1, z = a >> 5 & 3, sg = a >> 8 & 1, k = z | (sg ? 4 : 0); if (z == 3) return;
        if (L && t == 15 && z != 2) { o->op = NOP; return; } // pld
        if (L && n == 15) { u32 i = b & 0xfff; ldst(o, 1, k, t, 15, 0, a & 0x80 ? i : -i, 0); }
        else if (a & 0x80) ldst(o, L, k, t, n, 0, b & 0xfff, 0);
        else if (b & 0x800) { int P = b >> 10 & 1, U = b >> 9 & 1, W = b >> 8 & 1; u32 i = b & 255; if (!U) i = -i; ldst(o, L, k, t, n, !P ? 3 : W && U + 1 && !(P && U && W && 0) ? 2 : 0, i, 0); if (P && !W) o->a = 0; }
        else ldst(o, L, k, t, n, 1, b >> 4 & 3, m);
        return;
    }
    if ((a & 0xff00) == 0xfa00) {
        o->d = d; o->n = n; o->m = m; o->out = RB(d); o->in = RB(n) | RB(m); int k = a >> 4 & 15;
        if (!(b & 0x80)) {
            if (!(a & 0x80)) { o->op = SHR; o->a = k >> 1; o->s = (k & 1) * 2; if (k & 1) o->out |= FLAGS; return; }
           
        }
        if (!(a & 0x80)) { static const u8 K[] = { 5, 1, 255, 255, 4, 0, 255, 255 }; if (k > 5 || K[k] == 255) return; o->op = EXT; o->a = K[k]; o->imm = (b >> 4 & 3) * 8; if (n == 15) o->in = RB(m); return; }
        int x = b >> 4 & 15;
        if (!(x & 8)) { o->op = PAR; o->a = k & 7; o->imm = x; return; }
        if (k == 9) { o->op = (x & 3) == 0 ? REV : (x & 3) == 1 ? REV16 : (x & 3) == 2 ? RBIT : REVSH; return; }
        if (k == 10 && x == 8) { o->op = SEL; return; }
        if (k == 11 && x == 8) { o->op = CLZ; return; }
        return;
    }
    if ((a & 0xff80) == 0xfb00) {
        int k = a >> 4 & 7, x = b >> 4 & 15; o->cls = MULT; o->lat = 2; o->d = d; o->n = n; o->m = m; o->a = t; o->out = RB(d); o->in = RB(n) | RB(m); if (t != 15) o->in |= RB(t);
        if (k == 0) { o->op = x == 1 ? MLS : t == 15 ? MUL : MLA; o->s = 0; return; }
        if (k == 1) { o->op = SMUL16; o->s = x; return; }
        if (k == 3) { o->op = SMULW; o->s = x; return; }
        if (k == 5) { o->op = SMMUL; o->s = x; return; }
        return;
    }
    if ((a & 0xff80) == 0xfb80) {
        int k = a >> 4 & 7; o->cls = MULT; o->lat = 2; o->n = n; o->m = m; o->d = d; o->a = t; o->in = RB(n) | RB(m); o->out = RB(d) | RB(t);
        if (k == 1 || k == 3) { o->op = k == 1 ? SDIV : UDIV; o->cls = DIVS; o->lat = 8; o->out = RB(d); return; }
        if (b & 0xf0) return;
        o->op = k == 0 ? SMULL : k == 2 ? UMULL : k == 4 ? SMLAL : k == 6 ? UMLAL : BAD; if (k >= 4) o->in |= RB(d) | RB(t); return;
    }
}

// ---- Doing them.
static inline int cond(int c) {
    int r;
    switch (c >> 1) { case 0: r = Z; break; case 1: r = C; break; case 2: r = N; break; case 3: r = V; break; case 4: r = C && !Z; break; case 5: r = N == V; break; case 6: r = !Z && N == V; break; default: return 1; }
    return r ^ (c & 1);
}
static inline u32 shift(u32 v, int t, u32 n, int *c) {
    if (!n && t != 4) return v;
    switch (t) {
    case 0: if (n > 32) { *c = 0; return 0; } *c = v >> (32 - n) & 1; return n == 32 ? 0 : v << n;
    case 1: if (n > 32) { *c = 0; return 0; } *c = v >> (n - 1) & 1; return n == 32 ? 0 : v >> n;
    case 2: if (n >= 32) { *c = v >> 31; return (i32)v >> 31; } *c = v >> (n - 1) & 1; return (i32)v >> n;
    case 3: n &= 31; if (n) v = v >> n | v << (32 - n); *c = v >> 31; return v;
    default: { u32 r = (u32)C << 31 | v >> 1; *c = v & 1; return r; }
    }
}
static inline u32 addc(u32 a, u32 b, u32 c, int *co, int *vo) { u64 u = (u64)a + b + c; u32 r = u; *co = u >> 32; *vo = ((a ^ r) & (b ^ r)) >> 31; return r; }
static inline float F(int i) { float f; memcpy(&f, &S[i], 4); return f; }
static inline void setF(int i, float f) { memcpy(&S[i], &f, 4); }
static float roundby(float f, int how) { switch (how) { case 0: return roundf(f); case 1: return nearbyintf(f); case 2: return ceilf(f); case 3: return floorf(f); default: return truncf(f); } }
static u32 toint(double f, int sg) { if (f != f) return 0; if (sg) return f >= 2147483648. ? 0x7fffffff : f <= -2147483648. ? 0x80000000u : (u32)(i32)f; return f <= 0 ? 0 : f >= 4294967296. ? 0xffffffffu : (u32)f; }
static void fcmp(float a, float b) { if (a != a || b != b) FN = 0, FZ = 0, FC = 1, FV = 1; else FN = a < b, FZ = a == b, FC = a >= b, FV = 0; }
static u32 exts(u32 v, int k) { switch (k) { case 0: return (u8)v; case 1: return (u16)v; case 4: return (i32)(int8_t)v; default: return (i32)(int16_t)v; } }

static u64 ready[64], mla_at; static u8 early[64], mem_op, mem_n, used_shift; static u32 mem_imm;
#define ACC(o) ((o)->op >= VMLA && (o)->op <= VNMLS)
#define ACCREG(o) (32 + (o)->d)
#define SHIFTS(o) ((o)->len == 4 && ((o)->op == SHR || (o)->op == BFX || (o)->op == SBFX || (o)->op == BFI || (o)->op == DPR && (o)->imm & 255))
typedef struct { u32 ret, sp; int id; u64 at[KINDS]; } In_; static In_ in_[64]; static int nin;
// Who calls whom, for -tree.
typedef struct { int fn, up, kid, next; u64 n; double all; } Node; static Node node[60000]; static int nnode = 1, here, deep_, *fnat; static struct { u32 ret, sp; int was; double at; } way[256]; static double aside; static double cycles(void);
static void down(u32 to, u32 ret) {
    int f = to - AT < text ? fnat[(to - AT) >> 1] : 0, k; if (!f || deep_ == 256) return;
    for (k = node[here].kid; k && node[k].fn != f; k = node[k].next) ;
    if (!k) { if (nnode == 60000) return; k = nnode++; node[k] = (Node){ f, here, 0, node[here].kid }; node[here].kid = k; }
    way[deep_].ret = ret; way[deep_].sp = R[13]; way[deep_].was = here; way[deep_++].at = cycles() - aside; here = k; node[k].n++;
}
static void up(void) { while (deep_ && way[deep_ - 1].ret == pc && way[deep_ - 1].sp == R[13]) { deep_--; node[here].all += cycles() - aside - way[deep_].at; here = way[deep_].was; } }
static int alone; static u32 deepest = ~0u; // how far down the fast stack went
static void enter(int id); static void leave(void); static void forget(void); static void host(u32 to);
static FILE *told; static u8 *isfn; // -told FILE: every function that is entered
static void run(u32 to) {
    u32 line = 0; pc = to & ~1u;
    for (;;) {
        if (pc >= API) { if ((pc & ~1u) == DONE) return; host(pc); pc = R[14] & ~1u; line = 0; if (pc == DONE) return; if (nin && pc == in_[nin - 1].ret && R[13] == in_[nin - 1].sp) leave(); continue; }
        u32 off = pc - AT; if (off >= text) trace("no code");
        Op *o = ops + (off >> 1); if (!o->op) { take(o, pc); }
        if (R[13] < deepest) deepest = R[13];
        if (told && isfn[off >> 1]) fprintf(told, "T %x %x %x %x %x\n", pc, R[0], R[1], R[2], R[3]);
        if (o->hook) {
            if (alone & 1 && o->hook >= 3 && o->hook <= 7) { memset(itag, 255, sizeof itag); memset(dtag, 255, sizeof dtag); R[0] = 0; pc = R[14] & ~1u; line = 0; if (fnat) up(); continue; } // drawn by nobody
            enter(o->hook);
        }
        if (pc >> 5 != line) { line = pc >> 5; pi[off >> 1] += fetch(line); }
        if ((pc + o->len - 1) >> 5 != line) { line++; pi[off >> 1] += fetch(line); }
        if (fill_line == line) { // the rest of the line is still coming
            u32 last = (pc + o->len - 1) >> 2 & 7; if (fill_word == 99) fill_word = pc >> 2 & 7;
            u64 there = fill_at + ((last - fill_word) & 7) * NEXT, now = clock_(); if (there > now) { u32 k = there - now; stalls += k; ev[IMISS] += k; pi[off >> 1] += k; } if (now > fill_at + 8 * NEXT) fill_line = 0;
        }
        // When it can begin.
        u64 was = cyc, t = cyc; for (u64 m = o->in; m; m &= m - 1) { int q = __builtin_ctzll(m); u64 r = ready[q]; if (early[q] && r) { if (early[q] == 1 ? o->cls == ALU : ACC(o) && q == ACCREG(o)) r -= early[q] == 1 ? 1 : 3; } if (r > t) t = r; }
        if ((o->op == VADD || o->op == VSUB) && mla_at + 4 > t) t = mla_at + 4;
        if (o->cls == JUMP && t > cyc && (o->in & FLAGS) && ready[16] == t) t--; // a jump sees the flags at once
        if (t == cyc && used_n && (used_n == 2 || (o->cls == MEM && used_mem && !(o->op == mem_op && (o->op == LD || o->op == VLD) && !o->a && o->n == mem_n && ((o->imm ^ mem_imm) & 4))) || (used_shift && SHIFTS(o)) || ((o->cls == FP || o->cls == DIVS) && used_fp) || (o->cls == MULT && used_mul))) t++;
        if (t > cyc) { cyc = t; used_n = used_mem = used_fp = used_mul = used_shift = 0; }
        used_n++; used_mem |= o->cls == MEM; used_fp |= o->cls == FP || o->cls == DIVS; used_mul |= o->cls == MULT; used_shift |= SHIFTS(o); if (o->cls == MEM) mem_op = o->op, mem_n = o->n, mem_imm = o->imm;
        for (u64 m = o->out; m; m &= m - 1) { int q = __builtin_ctzll(m); ready[q] = t + o->lat; early[q] = o->op == LD || o->op == LDD || o->op == LDM ? 1 : q >= 32 && ACC(o) ? 2 : 0; }
        if (ACC(o)) mla_at = t;
        { int k = o->op == VDIV ? 16 : o->op == VSQRT ? 13 : o->op == UDIV || o->op == SDIV ? 8 : o->op == VMRS ? 4 : it && o->op >= VIMM && o->op <= VMOVD ? 8 : 0; if (k) cyc += k, used_n = 2; } // nothing goes on beside these
        pc_[off >> 1] += cyc - was; pn[off >> 1]++;
        u32 next = pc + o->len; int inside = it != 0;
        if (it) { int c = it >> 4; it = (it & 7) ? (it & 0xe0) | ((it << 1) & 0x1f) : 0; if (!cond(c)) { pc = next; continue; } }
        R[15] = pc + 4;
        int set = o->s == 2 || (o->s == 1 && !inside);
        switch (o->op) {
        case DPI: case DPR: {
            u32 b; int c = C, v = V; u32 a = o->n < 16 ? R[o->n] : 0, r;
            if (o->op == DPI) { b = o->imm; if (o->m < 2) c = o->m; } else b = shift(R[o->m], o->imm >> 8, o->imm & 255, &c);
            int k = o->a;
            switch (k) {
            case 0: r = a & b; break; case 1: r = a & ~b; break;
            case 2: r = o->n < 16 ? a | b : b; break; case 3: r = o->n < 16 ? a | ~b : ~b; break;
            case 4: r = a ^ b; break; case 8: r = addc(a, b, 0, &c, &v); break; case 10: r = addc(a, b, C, &c, &v); break;
            case 11: r = addc(a, ~b, C, &c, &v); break; case 13: r = addc(a, ~b, 1, &c, &v); break; case 14: r = addc(~a, b, 1, &c, &v); break;
            default: trace("unknown arithmetic"); return;
            }
            if (set) { N = r >> 31; Z = !r; C = c; if (k >= 8) V = v; }
            if (o->d < 15) R[o->d] = r; else if (o->d == 15) { next = r & ~1u; goto jump; }
            break;
        }
        case SHR: { int c = C; u32 r = shift(R[o->n], o->a, R[o->m] & 255, &c); R[o->d] = r; if (set) N = r >> 31, Z = !r, C = c; break; }
        case MOVW: R[o->d] = o->imm; break;
        case MOVT: R[o->d] = (R[o->d] & 0xffff) | o->imm; break;
        case ADR: R[o->d] = (R[15] & ~3u) + o->imm; break;
        case LD: case ST: {
            u32 a = o->n == 15 ? R[15] & ~3u : R[o->n], x = a;
            if (o->a == 1) x = a + (R[o->m] << o->imm); else if (o->a != 3) x = a + o->imm;
            if (o->op == ST) { u32 v = R[o->d]; wr(x, v, 1 << (o->s & 3)); if (o->a > 1) R[o->n] = a + o->imm; break; }
            u32 v = rd(x, 1 << (o->s & 3)); if (o->s & 4) v = exts(v, o->s); if (o->a > 1) R[o->n] = a + o->imm;
            if (o->d == 15) { next = v & ~1u; slip(7); goto jump; } R[o->d] = v; break;
        }
        case STX: wr(R[o->n] + o->imm, R[o->d], 4); R[o->m] = 0; break;
        case LDD: case STD: {
            u32 a = o->n == 15 ? R[15] & ~3u : R[o->n], x = o->a == 3 ? a : a + o->imm;
            if (o->op == STD) { wr(x, R[o->d], 4); wr(x + 4, R[o->m], 4); } else { u32 v = rd(x, 4), w = rd(x + 4, 4); R[o->d] = v; R[o->m] = w; }
            if (o->a > 1) R[o->n] = a + o->imm; break;
        }
        case LDM: case STM: {
            int k = __builtin_popcount(o->imm); u32 a = R[o->n], x = o->a ? a - 4 * k : a, end = o->a ? x : a + 4 * k; int go = 0; cyc += (k - 1) / 2; pc_[off >> 1] += (k - 1) / 2; used_n = 2;
            if (o->op == LDM && o->s) R[o->n] = end;
            for (int i = 0; i < 16; i++) if (o->imm >> i & 1) { if (o->op == STM) wr(x, R[i], 4); else { u32 v = rd(x, 4); if (i == 15) next = v & ~1u, go = 1; else R[i] = v; } x += 4; }
            if (o->op == STM && o->s) R[o->n] = end;
            if (go) { slip(7); goto jump; } break;
        }
        case BC: {
            int yes = o->a == 14 || cond(o->a), guess = o->pred > 1;
            if (o->a != 14) { if (yes != guess) slip(MISSED); if (yes) { if (o->pred < 3) o->pred++; } else if (o->pred) o->pred--; }
            if (yes) { next = o->imm; goto jump; } break;
        }
        case CBZ: { int yes = (R[o->n] == 0) ^ o->a, guess = o->pred > 1; if (yes != guess) slip(MISSED); if (yes) { if (o->pred < 3) o->pred++; next = o->imm; goto jump; } if (o->pred) o->pred--; break; }
        case BL: slip(1); if (fnat) down(o->imm, next); R[14] = next | 1; next = o->imm; goto jump;
        case BLX: { u32 to = R[o->m]; if (fnat) down(to & ~1u, next); R[14] = next | 1; next = to & ~1u; slip(3); goto jump; }
        case BX: next = R[o->m] & ~1u; slip(5); goto jump;
        case TB: { u32 a = R[o->n]; next = R[15] + 2 * (o->a ? rd(a + 2 * R[o->m], 2) : rd(a + R[o->m], 1)); slip(MISSED); goto jump; }
        case IT: it = o->imm; break;
        case NOP: break;
        case MUL: { u32 r = R[o->n] * R[o->m]; R[o->d] = r; if (set) N = r >> 31, Z = !r; break; }
        case MLA: R[o->d] = R[o->a] + R[o->n] * R[o->m]; break;
        case MLS: R[o->d] = R[o->a] - R[o->n] * R[o->m]; break;
        case UMULL: case SMULL: case UMLAL: case SMLAL: {
            u64 r = o->op == UMULL || o->op == UMLAL ? (u64)R[o->n] * R[o->m] : (u64)((i64)(i32)R[o->n] * (i32)R[o->m]); if (o->op == UMLAL || o->op == SMLAL) r += (u64)R[o->d] << 32 | R[o->a];
            R[o->a] = r; R[o->d] = r >> 32; break;
        }
        case UDIV: R[o->d] = R[o->m] ? R[o->n] / R[o->m] : 0; break;
        case SDIV: R[o->d] = !R[o->m] ? 0 : R[o->m] == ~0u ? -R[o->n] : (u32)((i32)R[o->n] / (i32)R[o->m]); break;
        case SMUL16: { i32 x = (int16_t)(R[o->n] >> (o->s & 2 ? 16 : 0)), y = (int16_t)(R[o->m] >> (o->s & 1 ? 16 : 0)); R[o->d] = x * y + (o->a == 15 ? 0 : R[o->a]); break; }
        case SMULW: { i64 y = (int16_t)(R[o->m] >> (o->s & 1 ? 16 : 0)); R[o->d] = (u32)((i64)(i32)R[o->n] * y >> 16) + (o->a == 15 ? 0 : R[o->a]); break; }
        case SMMUL: { i64 r = (i64)(i32)R[o->n] * (i32)R[o->m] + (o->a == 15 ? 0 : (i64)((u64)R[o->a] << 32)) + (o->s & 1 ? 0x80000000ll : 0); R[o->d] = r >> 32; break; }
        case EXT: { u32 v = R[o->m]; if (o->imm) v = v >> o->imm | v << (32 - o->imm); v = exts(v, o->a); R[o->d] = o->n == 15 ? v : R[o->n] + v; break; }
        case CLZ: R[o->d] = R[o->m] ? __builtin_clz(R[o->m]) : 32; break;
        case RBIT: R[o->d] = __builtin_bitreverse32(R[o->m]); break;
        case REV: R[o->d] = __builtin_bswap32(R[o->m]); break;
        case REV16: { u32 v = R[o->m]; R[o->d] = (v >> 8 & 0xff00ff) | (v & 0xff00ff) << 8; break; }
        case REVSH: R[o->d] = (i32)(int16_t)__builtin_bswap16(R[o->m]); break;
        case BFX: R[o->d] = (u32)(R[o->n] >> o->m & ((1ull << o->imm) - 1)); break;
        case SBFX: R[o->d] = (i32)(R[o->n] << (32 - o->imm - o->m)) >> (32 - o->imm); break;
        case BFI: { u32 k = (u32)((1ull << o->imm) - 1) << o->m; R[o->d] = (R[o->d] & ~k) | (o->n == 15 ? 0 : R[o->n] << o->m & k); break; }
        case SAT: { i64 v = o->s ? (i32)R[o->n] >> o->m : (i32)(R[o->n] << o->m); i64 hi = o->a ? (1ll << o->imm) - 1 : (1ll << o->imm) - 1, lo = o->a ? 0 : -(1ll << o->imm); R[o->d] = v > hi ? hi : v < lo ? lo : v; break; }
        case PAR: { // k: 0 add8, 4 sub8, 1 add16, 5 sub16; how: 0 signed 1 saturating 2 halving, 4 unsigned 5 6
            u32 a = R[o->n], b = R[o->m], r = 0, ge = 0; int wide = o->a & 1, sub = o->a >> 2 & 1, how = o->imm; if (o->a == 2 || o->a == 6 || o->a == 3 || o->a == 7) trace("unknown parallel");
            int w = wide ? 16 : 8;
            for (int i = 0; i < 32; i += w) {
                i32 x, y; if (how & 4) x = a >> i & ((1 << w) - 1), y = b >> i & ((1 << w) - 1); else x = sx(a >> i, w), y = sx(b >> i, w);
                i32 v = sub ? x - y : x + y; int g = how & 4 ? (sub ? v >= 0 : v >> w) : v >= 0; if (g) ge |= (wide ? 3 : 1) << (i / 8);
                if ((how & 3) == 1) { i32 hi = how & 4 ? (1 << w) - 1 : (1 << (w - 1)) - 1, lo = how & 4 ? 0 : -(1 << (w - 1)); v = v > hi ? hi : v < lo ? lo : v; } else if ((how & 3) == 2) v >>= 1;
                r |= ((u32)v & ((1u << w) - 1)) << i;
            }
            if (!(how & 3)) GE = ge; R[o->d] = r; break;
        }
        case SEL: { u32 k = 0; for (int i = 0; i < 4; i++) if (GE >> i & 1) k |= 255u << (8 * i); R[o->d] = (R[o->n] & k) | (R[o->m] & ~k); break; }
        case PKH: { u32 b = R[o->m]; if (o->a) { b = (i32)b >> (o->imm ? o->imm : 31); R[o->d] = (R[o->n] & 0xffff0000) | (b & 0xffff); } else { b <<= o->imm; R[o->d] = (b & 0xffff0000) | (R[o->n] & 0xffff); } break; }
        case VLD: case VST: {
            u32 x = (o->n == 15 ? R[15] & ~3u : R[o->n]) + o->imm; int k = o->s ? o->d * 2 : o->d;
            if (o->op == VLD) { S[k] = rd(x, 4); if (o->s) S[k + 1] = rd(x + 4, 4); } else { wr(x, S[k], 4); if (o->s) wr(x + 4, S[k + 1], 4); } break;
        }
        case VLDM: case VSTM: {
            u32 x = R[o->n]; if (o->s) x -= 4 * o->imm; u32 end = o->s ? x : x + 4 * o->imm; cyc += (o->imm - 1) / 2; pc_[off >> 1] += (o->imm - 1) / 2; used_n = 2;
            for (u32 i = 0; i < o->imm; i++) if (o->op == VLDM) S[o->d + i] = rd(x + 4 * i, 4); else wr(x + 4 * i, S[o->d + i], 4);
            if (o->a) R[o->n] = end; break;
        }
        case VRS: R[o->d] = S[o->n]; break;
        case VSR: S[o->n] = R[o->d]; break;
        case VRRS: R[o->d] = S[o->m]; R[o->n] = S[o->m + 1]; break;
        case VSRR: S[o->m] = R[o->d]; S[o->m + 1] = R[o->n]; break;
        case VMRS: if (o->d == 15) N = FN, Z = FZ, C = FC, V = FV; else R[o->d] = (u32)FN << 31 | FZ << 30 | FC << 29 | FV << 28; break;
        case VMSR: break;
        case VIMM: S[o->d] = o->imm; break;
        case VMOV: S[o->d] = S[o->m]; break;
        case VMOVD: S[o->d] = S[o->m]; S[o->d + 1] = S[o->m + 1]; break;
        case VABS: S[o->d] = S[o->m] & 0x7fffffff; break;
        case VNEG: S[o->d] = S[o->m] ^ 0x80000000; break;
        case VSQRT: setF(o->d, sqrtf(F(o->m))); break;
        case VMLA: { volatile float p = F(o->n) * F(o->m); setF(o->d, F(o->d) + p); break; }
        case VMLS: { volatile float p = F(o->n) * F(o->m); setF(o->d, F(o->d) - p); break; }
        case VNMLA: { volatile float p = F(o->n) * F(o->m); setF(o->d, -F(o->d) - p); break; }
        case VNMLS: { volatile float p = F(o->n) * F(o->m); setF(o->d, -F(o->d) + p); break; }
        case VFMA: setF(o->d, fmaf(F(o->n), F(o->m), F(o->d))); break;
        case VFMS: setF(o->d, fmaf(-F(o->n), F(o->m), F(o->d))); break;
        case VFNMA: setF(o->d, fmaf(-F(o->n), F(o->m), -F(o->d))); break;
        case VFNMS: setF(o->d, fmaf(F(o->n), F(o->m), -F(o->d))); break;
        case VMUL: setF(o->d, F(o->n) * F(o->m)); break;
        case VNMUL: setF(o->d, -(F(o->n) * F(o->m))); break;
        case VADD: setF(o->d, F(o->n) + F(o->m)); break;
        case VSUB: setF(o->d, F(o->n) - F(o->m)); break;
        case VDIV: setF(o->d, F(o->n) / F(o->m)); break;
        case VCMP: fcmp(F(o->d), F(o->m)); break;
        case VCMP0: fcmp(F(o->d), 0); break;
        case VRINT: setF(o->d, roundby(F(o->m), o->a)); break;
        case VFROM: setF(o->d, o->s ? (float)(i32)S[o->m] : (float)S[o->m]); break;
        case VTO: S[o->d] = toint(roundby(F(o->m), o->a), o->s); break;
        case VFIX: {
            double k = ldexp(1, o->imm); u32 v = S[o->d]; int un = o->s;
            if (o->a) { double f = trunc(F(o->d) * k); if (o->w == 16) { double hi = un ? 65535 : 32767, lo = un ? 0 : -32768; f = f != f ? 0 : f > hi ? hi : f < lo ? lo : f; } S[o->d] = toint(f, !un); }
            else setF(o->d, (float)((o->w == 16 ? un ? (double)(u16)v : (double)(int16_t)v : un ? (double)v : (double)(i32)v) / k)); break;
        }
        case VSELECT: { int y = o->a == 0 ? Z : o->a == 1 ? V : o->a == 2 ? N == V : !Z && N == V; S[o->d] = S[y ? o->n : o->m]; break; }
        case VMAX: setF(o->d, fmaxf(F(o->n), F(o->m))); break;
        case VMIN: setF(o->d, fminf(F(o->n), F(o->m))); break;
        default: { char b[60]; u16 *h = (u16 *)(img + off); snprintf(b, sizeof b, "unknown instruction %04x %04x", h[0], h[1]); trace(b); }
        }
        pc = next; continue;
    jump:
        used_n = 2; it = 0; pc = next; // nothing begins together with where it jumps to
        if (deep_) up();
        if (nin && pc == in_[nin - 1].ret && R[13] == in_[nin - 1].sp) leave();
    }
}
static void look(u64 *to) { memcpy(to, ev, sizeof ev); to[BASE] = cyc; }
static double cycles(void) { double s = cyc; for (int i = 1; i < KINDS; i++) s += ev[i] * cost[i]; return s; }
static double rest_; // how long it waited for the next picture, see -alone
static double even; // a clock that others can follow exactly: see -same
static double micros(void) { if (even) return even; return cycles() / MHZ + rest_; }
static u32 call(u32 f, u32 a, u32 b, u32 c) {
    u32 keep[16], ks[32]; memcpy(keep, R, sizeof R); memcpy(ks, S, sizeof S); int n = N, z = Z, cc = C, v = V, fn = FN, fz = FZ, fc = FC, fv = FV; u8 i = it; u32 p = pc, ge = GE; it = 0;
    R[0] = a; R[1] = b; R[2] = c; R[3] = 256; R[14] = DONE | 1; run(f); u32 r = R[0];
    memcpy(R, keep, sizeof R); memcpy(S, ks, sizeof S); N = n; Z = z; C = cc; V = v; FN = fn; FZ = fz; FC = fc; FV = fv; it = i; pc = p; GE = ge; return r;
}

// ---- What belongs to what: by the names in the program.
typedef struct { u32 at, len; const char *name; int fn; } Sym; static Sym *syms; static int nsym;
static const char *const PART[] = { "", "lap", "cc_step", "cc_island", "cc_moving", "cc_family", "cc_paint", "cc_words", "cc_sing", "cc_scene" };
enum { PARTS = sizeof PART / sizeof *PART };
static u64 parts[40 + PARTS][KINDS]; static u64 since[KINDS]; static int counting;
static void enter(int id) {
    if (id == 1) { u64 n[KINDS]; look(n); u32 k = R[0]; if (k < 32) for (int i = 0; i < KINDS; i++) parts[k][i] += n[i] - since[i]; memcpy(since, n, sizeof n); return; }
    if (nin == 64) trace("too deep"); In_ *p = in_ + nin++; p->id = id; p->ret = R[14] & ~1u; p->sp = R[13]; look(p->at);
}
static void leave(void) { In_ *p = in_ + --nin; u64 n[KINDS]; look(n); for (int i = 0; i < KINDS; i++) parts[40 + p->id][i] += n[i] - p->at[i];
    if (!strcmp(PART[p->id], "cc_scene")) forget(); } // going somewhere takes a few steps of the game, which do not count
static Sym *find(const char *name) { for (int i = 0; i < nsym; i++) if (!strcmp(syms[i].name, name)) return syms + i; return 0; }

// ---- The system of the Playdate, as far as the game uses it.
static int since_ = -1;
static double zero, heard; static u32 on_update, on_serial, source; static int pictures, done, quiet, waves;
static const char *save, *world; static struct { FILE *f; } files[4];
static char *str(u32 a) { return (char *)mem(a); }
static float arg_s0;
static void put(const char *f, const u32 *a) { for (; *f; f++) { if (*f != '%') { putchar(*f); continue; } f++; if (*f == 's') printf("%s", str(*a++)); else printf("%d", (i32)*a++); } }
static void music_plays(void) { // the sound is asked for by the clock, 256 at a time
    if (!source || waves) return; waves = 1; double now = micros(), from = cycles(); int d = deep_; deep_ = 0; if (now - heard > 2e6) heard = now - 2e6;
    while (now - heard > 256e6 / 44100) { heard += 256e6 / 44100; call(source, 0, HEAP + 0x200000, HEAP + 0x200400); } // the fourth argument is 256, see `call`
    waves = 0; deep_ = d; aside += cycles() - from;
}
#define IS(tab, type, f) case (tab) << 10 | (offsetof(type, f) / sizeof(void *)):
static void host(u32 to) {
    u32 k = (to - API) >> 2, a = R[0], b = R[1], c = R[2]; u32 r = 0; u32 more[3];
    { int e = k & 1023, n = k >> 10 != 1 ? 400 : e == 31 ? 640 : e == 9 || e == 12 || e == 14 ? 30 : e == 2 ? 4000 : 380; ev[CALLS] += n; stalls += n; }
    switch (k) {
    IS(1, struct playdate_sys, logToConsole) { if (!quiet) { more[0] = R[1]; more[1] = R[2]; more[2] = R[3]; u32 all[16] = { R[1], R[2], R[3] }; for (int i = 0; i < 12; i++) memcpy(all + 3 + i, mem(R[13] + 4 * i), 4); put(str(a), all); putchar('\n'); fflush(stdout); }
        if (!strcmp(str(a), "%s") && !strncmp(str(b), "all done", 8)) done = 1;
        break; }
    IS(1, struct playdate_sys, error) { u32 all[16] = { R[1], R[2], R[3] }; printf("ERROR: "); put(str(a), all); putchar('\n'); exit(4); }
    IS(1, struct playdate_sys, realloc) { if (b) { r = HEAP + top; top += (b + 31) & ~31u; if (top > 0x200000) trace("no heap"); if (a) memcpy(mem(r), mem(a), b); } break; }
    IS(1, struct playdate_sys, getElapsedTime) { music_plays(); setF(0, (float)((micros() - zero) / 1e6)); break; }
    IS(1, struct playdate_sys, resetElapsedTime) { zero = micros(); break; }
    IS(1, struct playdate_sys, getCurrentTimeMilliseconds) { r = (u32)(micros() / 1000) + 5000; break; }
    IS(1, struct playdate_sys, getSecondsSinceEpoch) { r = 820000000; break; }
    IS(1, struct playdate_sys, setUpdateCallback) { on_update = a; break; }
    IS(1, struct playdate_sys, setSerialMessageCallback) { on_serial = a; break; }
    IS(1, struct playdate_sys, getButtonState) { if (even) { static const u8 B[8] = { 4, 36, 2, 5, 32, 16, 0, 8 }; u32 now = B[pictures / 13 % 8], old = pictures ? B[(pictures - 1) / 13 % 8] : 0; if (a) memcpy(mem(a), &now, 4); now ^= old; old = ~old & now; if (b) memcpy(mem(b), &old, 4); old ^= now; if (c) memcpy(mem(c), &old, 4); break; } u32 z = alone & 2 ? kButtonUp | (pictures % 24 > 17 ? kButtonA : 0) : 0; if (a) memcpy(mem(a), &z, 4); z = 0; if (b) memcpy(mem(b), &z, 4); if (c) memcpy(mem(c), &z, 4); break; }
    IS(1, struct playdate_sys, isCrankDocked) { r = 1; break; }
    IS(1, struct playdate_sys, getCrankChange) { setF(0, 0); break; }
    IS(1, struct playdate_sys, setAutoLockDisabled) break;
    IS(1, struct playdate_sys, addMenuItem) IS(1, struct playdate_sys, addCheckmarkMenuItem) { r = HEAP + 32; break; }
    IS(1, struct playdate_sys, getMenuItemValue) { r = 1; break; }
    IS(2, struct playdate_file, open) {
        const char *n = str(a); FILE *f = 0; if (!strcmp(n, "world.bin")) f = fopen(world, "rb"); else if (!strcmp(n, "game.sav") && save && b & kFileReadData) f = fopen(save, "rb");
        if (f) for (int i = 0; i < 4; i++) if (!files[i].f) { files[i].f = f; r = i + 1; break; } break; }
    IS(2, struct playdate_file, read) { r = fread(mem(b), 1, c, files[a - 1].f); break; }
    IS(2, struct playdate_file, close) { fclose(files[a - 1].f); files[a - 1].f = 0; break; }
    IS(2, struct playdate_file, write) { r = c; break; }
    IS(2, struct playdate_file, unlink) IS(2, struct playdate_file, rename) break;
    IS(3, struct playdate_graphics, getFrame) { r = FRAME; break; }
    IS(3, struct playdate_graphics, markUpdatedRows) { pictures++; if (lines && since_ >= 0 && pictures - since_ == 12) lines_on = 1; break; }
    IS(4, struct playdate_display, setRefreshRate) break;
    IS(5, struct playdate_sound, addSource) { source = a; r = HEAP + 32; break; }
    default: { char t[60]; snprintf(t, sizeof t, "table %d entry %d of the system", k >> 10, k & 1023); trace(t); }
    }
    R[0] = r; R[1] = R[2] = R[3] = R[12] = 0xdeadbeef;
    // The system's own code pushes ours out of the caches a little; that is part of what a call costs.
}
static u32 u4(const void *p) { u32 v; memcpy(&v, p, 4); return v; }
static int byat(const void *a, const void *b) { u32 x = ((Sym *)a)->at, y = ((Sym *)b)->at; return x < y ? -1 : x > y; }
static void load(const char *name) {
    FILE *f = fopen(name, "rb"); if (!f) { perror(name); exit(1); } fseek(f, 0, SEEK_END); long n = ftell(f); rewind(f); u8 *e = malloc(n); fread(e, 1, n, f); fclose(f);
    u8 *ph = e + u4(e + 28), *sh = e + u4(e + 32); int ns = *(u16 *)(e + 48);
    size = u4(ph + 20) + 64; img = calloc(1, size); memcpy(img, e + u4(ph + 4), u4(ph + 16)); text = u4(sh + 40 + 20);
    ops = calloc(text / 2 + 4, sizeof *ops); pi = calloc(text / 2 + 4, 4); pd_ = calloc(text / 2 + 4, 4); pn = calloc(text / 2 + 4, 4); pw = calloc(text / 2 + 4, 4); pc_ = calloc(text / 2 + 4, 8);
    for (int i = 0; i < ns; i++) {
        u8 *s = sh + 40 * i; u32 ty = u4(s + 4), at = u4(s + 16), len = u4(s + 20);
        if (ty == 9 && (u4(sh + 40 * u4(s + 28) + 8) & 2)) for (u32 j = 0; j < len; j += 8) { u32 w = u4(e + at + j), t = u4(e + at + j + 4) & 255; if (t == 2 || t == 38) { u32 v = u4(img + w) + AT; memcpy(img + w, &v, 4); } else if (t == 3 || t == 10 || t == 30 || t == 102 || t == 51 || t == 40 || t == 0) {} else { static int said[256]; if (!said[t]++) fprintf(stderr, "relocation %d ignored\n", t); } }
        if (ty == 2) { u8 *names = e + u4(sh + 40 * u4(s + 24) + 16); nsym = len / 16; syms = calloc(nsym, sizeof *syms); for (int j = 0; j < nsym; j++) { u8 *y = e + at + 16 * j; int t = y[12] & 15; syms[j] = (Sym){ u4(y + 4) & (t == 2 ? ~1u : ~0u), u4(y + 8), (char *)names + u4(y), t == 2 }; } }
    }
    qsort(syms, nsym, sizeof *syms, byat);
    for (int i = 0; i < nsym; i++) if (syms[i].fn) { for (int k = 2; k < PARTS; k++) if (!strcmp(syms[i].name, PART[k])) ops[syms[i].at >> 1].hook = k; if (strstr(syms[i].name, "12coconut_game3lap")) ops[syms[i].at >> 1].hook = 1; }
}
static void api(void) {
    // Tables of functions: the main one at the start of the heap area's last part, the entries are addresses that end up in `host`.
    u32 main_ = HEAP + 0x300000, sub[6]; for (int t = 1; t < 6; t++) { sub[t] = main_ + 0x1000 * t; for (int i = 0; i < 1024; i++) { u32 v = (API + (((u32)t << 10 | i) << 2)) | 1; memcpy(mem(sub[t] + 4 * i), &v, 4); } }
#define TAB(t, f) memcpy(mem(main_ + offsetof(PlaydateAPI, f) / 2), &sub[t], 4)
    TAB(1, system); TAB(2, file); TAB(3, graphics); TAB(4, display); TAB(5, sound);
}
static void profile(const char *name) {
    FILE *f = fopen(name, "w"); int k = 0; fprintf(f, "name\ttimes\tbase\timiss\tdmiss\twrites\n");
    u64 b = 0, i = 0, d = 0, n = 0, o = 0; Sym *now = 0;
    for (u32 h = 0; h <= text / 2; h++) {
        while (k < nsym && syms[k].at <= h * 2) { if (syms[k].fn) { if (now && b + i + d) fprintf(f, "%s\t%llu\t%llu\t%llu\t%llu\t%llu\n", now->name, n, b, i, d, o); now = syms + k; b = i = d = o = n = 0; n = pn[h]; } k++; }
        b += pc_[h]; i += pi[h]; d += pd_[h]; o += pw[h];
    }
    fclose(f);
}
static void show(FILE *f, int k, int d, int n) {
    double own = node[k].all; for (int c = node[k].kid; c; c = node[c].next) own -= node[c].all;
    if (d >= 0) fprintf(f, "%d\t%.4f\t%.4f\t%.1f\t%s\n", d, node[k].all / n / 168e3, own / n / 168e3, (double)node[k].n / n, syms[node[k].fn - 1].name);
    for (int c = node[k].kid; c; c = node[c].next) show(f, c, d + 1, n);
}
// The game as one plays it: what each picture costs from its beginning to its end, with everything in it.
// Every picture as a number, with a steady clock and the same buttons each time, to compare with the emulator in ../emulator.
static void same(int k, int n) {
    char *m = (char *)heap + 0x1ff000; sprintf(m, "scene %d", k < 0 ? 0 : k); even = 1e7; zero = heard = even; pictures = 0; call(on_serial, HEAP + 0x1ff000, 0, 0);
    for (int i = 0; i < n; i++) { even += 40000; pictures = i; call(on_update, 0, 0, 0); u32 h = 2166136261u; for (int y = 0; y < 240; y++) for (int x = 0; x < 50; x++) h = (h ^ frame[y * 52 + x]) * 16777619u; printf("%08x\n", h); }
}
static int less(const void *a, const void *b) { double x = *(double *)a, y = *(double *)b; return x < y ? -1 : x > y; }
static void plays(int k, int n) {
    char *m = (char *)heap + 0x1ff000; sprintf(m, "scene %d", k < 9 ? k : 0); quiet = 1; call(on_serial, HEAP + 0x1ff000, 0, 0); Sym *g = find("go"); if (k > 8 && g) { i32 to = k < 16 ? k : -1; memcpy(img + g->at, &to, 4); } call(on_update, 0, 0, 0);
    double *all = calloc(n, sizeof *all), sum = 0, from = micros(); int late = 0; forget();
    for (int i = 0; i < n; i++) {
        double a = micros(); call(on_update, 0, 0, 0); all[i] = (micros() - a) / 1000; sum += all[i];
        if (all[i] < 1000 / 30.) rest_ += 1e6 / 30 - all[i] * 1000; else late++; // the system asks for thirty a second and no more
    }
    printf("%d pictures: %.1f ms each, %.1f a second; ", n, sum / n, n / ((micros() - from) / 1e6)); if (counting) for (int i = 0; i < n; i++) printf("%.0f ", all[i]);
    qsort(all, n, sizeof *all, less); printf("half within %.1f, 19 of 20 within %.1f, longest %.1f; %d took longer than a thirtieth\n", all[n / 2], all[n * 19 / 20], all[n - 1], late);
    if (counting) for (int p = 2; p < PARTS; p++) { double v = 0; for (int i = 0; i < KINDS; i++) v += parts[40 + p][i] * cost[i]; printf("  %s %.2f", PART[p], v / n / 168e3); } if (counting) printf("\n");
}
static void forget(void) { since_ = pictures; if (fnat) for (int i = 0; i < nnode; i++) node[i].n = 0, node[i].all = 0;
    memset(pi, 0, text / 2 * 4); memset(pd_, 0, text / 2 * 4); memset(pn, 0, text / 2 * 4); memset(pw, 0, text / 2 * 4); memset(pc_, 0, text / 2 * 8); memset(parts, 0, sizeof parts); }
int main(int n, char **v) {
    int scene = -1, many_ = 0, play = 0, same_ = 0; const char *prof = 0, *tree = 0, *shot = 0, *wish = 0;
    for (int i = 3; i < n; i++) {
        if (!strcmp(v[i], "-lines")) lines = fopen(v[++i], "wb"); else if (!strcmp(v[i], "-save")) save = v[++i]; else if (!strcmp(v[i], "-scene")) scene = atoi(v[++i]); else if (!strcmp(v[i], "-prof")) prof = v[++i]; else if (!strcmp(v[i], "-tree")) tree = v[++i]; else if (!strcmp(v[i], "-alone")) alone |= 1; else if (!strcmp(v[i], "-roll")) alone |= 2; else if (!strcmp(v[i], "-play")) play = 1; else if (!strcmp(v[i], "-free")) wish = v[++i]; else if (!strcmp(v[i], "-shot")) shot = v[++i]; else if (!strcmp(v[i], "-told")) told = fopen(v[++i], "w"); else if (!strcmp(v[i], "-same")) same_ = atoi(v[++i]); else if (!strcmp(v[i], "-count")) counting = 1; else if (!strcmp(v[i], "-pictures")) many_ = atoi(v[++i]);
        else for (int k = 0; k < KINDS; k++) { size_t l = strlen(KIND[k]); if (!strncmp(v[i], KIND[k], l) && v[i][l] == '=') cost[k] = atof(v[i] + l + 1); }
    }
    for (int i = 0; i < 128; i++) dold[i / 4][i % 4] = i % 4;
    if (n < 3) return 1; world = v[2]; heap = calloc(1, 1 << 22); load(v[1]); api();
    if (tree) { fnat = calloc(text / 2 + 4, sizeof *fnat); for (int i = 0; i < nsym; i++) if (syms[i].fn && syms[i].at < text) fnat[syms[i].at >> 1] = i + 1; }
    if (wish) { Sym *w = find(wish); if (!w) trace("no such name"); free_ = AT + w->at; freelen = w->len; }
    // The Playdate gives a game about 10 KB of its fast memory.
    R[13] = TCM + 0x9b80; Sym *s = find("eventHandlerShim"); if (!s) trace("no eventHandlerShim");
    if (told) { isfn = calloc(text, 1); for (int i = 0; i < nsym; i++) if (syms[i].fn && syms[i].at < text) isfn[syms[i].at >> 1] = 1; }
    double start = micros(); call(AT + s->at + 1, HEAP + 0x300000, kEventInit, 0); printf("start: %.0f ms\n", (micros() - start) / 1000); if (!on_update) trace("it did not start");
    if (same_) { same(scene, same_); return 0; }
    if (scene == -2) { for (int i = 0; i < 4; i++) { call(on_update, 0, 0, 0); } return 0; }
    if (play) { deepest = ~0u; plays(scene < 0 ? 0 : scene, many_ ? many_ : 60); printf("  fast stack: %d bytes\n", (int)(TCM + 0x9b80 - deepest)); if (prof) profile(prof); if (tree) { FILE *f = fopen(tree, "w"); show(f, 0, -1, many_ ? many_ : 60); fclose(f); } if (shot) goto shot_; return 0; }
    strcpy((char *)heap + 0x1ff000, alone & 2 ? "roll" : "time 2"); call(on_serial, HEAP + 0x1ff000, 0, 0);
    Sym *sc = find("scene"), *all = 0; for (int i = 0; i < nsym; i++) if (!strncmp(syms[i].name, "all.", 4)) all = syms + i;
    if (scene > 0) { if (!sc || !all) trace("no scene to choose"); quiet = 1; call(on_update, 0, 0, 0); i32 k = scene - 1; memcpy(img + sc->at, &k, 4); u32 much = 3000000; memcpy(img + all->at, &much, 4); }
    i32 was = scene > 0 ? -1 : 0; int begun = pictures; if (scene <= 0) forget();
    while (!done) {
        i32 k; memcpy(&k, img + sc->at, 4); u64 before[KINDS]; int one = pictures;
        (void)before; static u64 last[sizeof parts / 8];
        memcpy(last, parts, sizeof parts);
        if (prof && k >= 0 && was >= 0 && many_ && one - begun >= many_) { profile(prof); if (tree) { FILE *f = fopen(tree, "w"); show(f, 0, -1, one - begun); fclose(f); } printf("pictures: %d\n", one - begun); return 0; }
        // As many pictures as asked for, instead of as many as fit into two seconds.
        if (many_ && all && k >= 0 && was >= 0) { u32 much = one - begun >= many_ ? 3000000 : 0; memcpy(img + all->at, &much, 4); }
        quiet = scene > 0 && was < 0; double begin = micros(); call(on_update, 0, 0, 0); if (alone & 1 && micros() - begin < 1e6 / 30) rest_ += 1e6 / 30 - (micros() - begin);
        i32 now; memcpy(&now, img + sc->at, 4);
        if (now != k) { // that picture was the first of the next scene
            if (k >= 0 && was >= 0) {
                if (counting) for (int p = 0; p < 40 + PARTS; p++) { u64 *q = last + p * KINDS; if (q[BASE]) { printf("# %d %s%d", k, p < 40 ? "" : PART[p - 40], p < 40 ? p : 0); for (int i = 0; i < KINDS; i++) printf(" %.1f", (double)q[i] / (one - begun)); printf("\n"); } }
                if (scene >= 0) { printf("pictures: %d\n", one - begun); break; }
            }
            begun = one; was = now;
        } else if (was < 0) was = now;
    }
shot_:
    if (shot) { FILE *f = fopen(shot, "wb"); fprintf(f, "P4\n400 240\n"); for (int y = 0; y < 240; y++) for (int x = 0; x < 50; x++) fputc(frame[y * 52 + x] ^ 255, f); fclose(f); }
    return 0;
}
