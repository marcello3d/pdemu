// How long single things take on a Playdate, to make the emulator exact. The same file runs in the emulator, see run.sh.
#include <stdio.h>
#include <string.h>
#include "pd_api.h"
static PlaydateAPI *pd;
// 256 KB in the slow memory. Aligned by hand: a gap before it, and the Playdate would not clear all of it at the start.
static uint32_t space[65 * 1024], *big;
static char line[200]; static SDFile *out;
typedef void Test(uint32_t *p, uint32_t n);
#define ASM(name, body) __attribute__((naked, noinline, aligned(32))) static void name(uint32_t *p, uint32_t n) { __asm__(".syntax unified\n" body "bx lr\n .ltorg\n"); }
// r0 the memory, r1 how often; r2 r3 r12 and s0 to s15 are free.
#define LOOP(k, body) "1:\n .rept " #k "\n" body ".endr\n subs r1, #1\n bne.w 1b\n"
ASM(add_chain, LOOP(64, "adds r2, #1\n"))
ASM(add_pairs, LOOP(32, "adds r2, #1\n adds r3, #1\n"))
ASM(add_wide, LOOP(32, "add.w r2, r2, #1\n add.w r3, r3, #1\n"))
ASM(shift_add, LOOP(32, "add.w r2, r2, r3, lsl #2\n"))
ASM(mul_chain, LOOP(32, "mul r2, r2, r3\n"))
ASM(div_int, "movw r2, #50000\n mov r3, #7\n" LOOP(16, "udiv r12, r2, r3\n"))
ASM(it_block, LOOP(16, "cmp r2, #0\n it eq\n addeq r3, #1\n"))
ASM(fadd_chain, "vmov.f32 s1, #1.0\n vmov.f32 s0, #1.0\n" LOOP(32, "vadd.f32 s0, s0, s1\n"))
ASM(fadd_free, "vmov.f32 s8, #1.0\n" LOOP(8, "vadd.f32 s0, s8, s8\n vadd.f32 s1, s8, s8\n vadd.f32 s2, s8, s8\n vadd.f32 s3, s8, s8\n"))
ASM(fmul_chain, "vmov.f32 s1, #1.0\n vmov.f32 s0, #1.0\n" LOOP(32, "vmul.f32 s0, s0, s1\n"))
ASM(fmla_chain, "vmov.f32 s1, #1.0\n vmov.f32 s0, #1.0\n vmov.f32 s2, #0.5\n" LOOP(32, "vmla.f32 s0, s1, s2\n"))
ASM(fmla_free, "vmov.f32 s8, #1.0\n vmov.f32 s0, s8\n vmov.f32 s1, s8\n vmov.f32 s2, s8\n vmov.f32 s3, s8\n" LOOP(8, "vmla.f32 s0, s8, s8\n vmla.f32 s1, s8, s8\n vmla.f32 s2, s8, s8\n vmla.f32 s3, s8, s8\n"))
ASM(fdiv_chain, "vmov.f32 s1, #1.5\n vmov.f32 s0, #1.0\n" LOOP(16, "vdiv.f32 s0, s0, s1\n vmov.f32 s0, #1.0\n"))
ASM(fsqrt, "vmov.f32 s1, #3.0\n" LOOP(16, "vsqrt.f32 s0, s1\n"))
ASM(fcmp_branch, "vmov.f32 s1, #3.0\n vmov.f32 s0, #1.0\n" LOOP(16, "vcmp.f32 s0, s1\n vmrs apsr_nzcv, fpscr\n bgt.n 2f\n nop\n2:\n"))
ASM(fcvt, LOOP(16, "vcvt.s32.f32 s1, s0\n vmov r2, s1\n"))
ASM(fmul_add_mix, "vmov.f32 s8, #1.0\n" LOOP(16, "vmul.f32 s0, s8, s8\n adds r2, #1\n"))
ASM(fmov_int, LOOP(16, "vmov s0, r2\n vmov r2, s0\n"))
ASM(branch_taken, LOOP(32, "b.n 2f\n nop\n2:\n"))
ASM(branch_not, "cmp r1, #0\n" LOOP(32, "bmi.n 9f\n nop\n9:\n"))
__attribute__((naked, noinline, aligned(32), used)) void speed_empty(void) { __asm__("bx lr\n"); }
ASM(call_return, "push {r4, lr}\n1:\n .rept 16\n bl speed_empty\n .endr\n subs r1, #1\n bne.w 1b\n pop {r4, lr}\n")
ASM(call_pointer, "push {r4, lr}\n ldr.w r4, =speed_empty\n1:\n .rept 16\n blx r4\n .endr\n subs r1, #1\n bne.w 1b\n pop {r4, lr}\n")
ASM(push_pop, LOOP(16, "push {r2, r3, r12, lr}\n pop {r2, r3, r12, lr}\n"))
// A row of dice: the same work, but only the second one jumps by it. 0xb400 makes the row long.
#define DICE(jump) "movw r2, #0xace1\n movw r3, #0xb400\n1:\n .rept 8\n lsrs r2, r2, #1\n it cs\n eorcs r2, r3\n tst.w r2, #8\n" jump ".endr\n subs r1, #1\n bne.w 1b\n"
ASM(dice_plain, DICE("nop\n nop\n"))
ASM(dice_jump, DICE("beq.n 2f\n nop\n2:\n"))
// ---- Reading. p is where, n how many lines of 32 bytes.
#define EACH(body) "1:\n" body "subs r1, #1\n bne.w 1b\n"
ASM(read_line, EACH("ldr r2, [r0], #32\n"))
ASM(read_line_use, EACH("ldr r2, [r0], #32\n adds r3, r2, #1\n"))
ASM(read_words, EACH("ldr r2, [r0], #4\n ldr r2, [r0], #4\n ldr r2, [r0], #4\n ldr r2, [r0], #4\n ldr r2, [r0], #4\n ldr r2, [r0], #4\n ldr r2, [r0], #4\n ldr r2, [r0], #4\n"))
ASM(read_last_word, EACH("ldr r2, [r0, #28]\n adds r0, #32\n adds r3, r2, #1\n"))
ASM(read_and_nops, EACH("ldr r2, [r0], #32\n .rept 100\n nop.w\n .endr\n adds r3, r2, #1\n"))
ASM(read_two_lines, EACH("ldr r2, [r0], #32\n ldr r3, [r0], #32\n"))
ASM(chase, EACH("ldr r0, [r0]\n"))
ASM(read_pld, EACH("pld [r0, #128]\n ldr r2, [r0], #32\n"))
ASM(copy_line, "push {r4-r11}\n add r12, r0, #131072\n1:\n ldm r0!, {r2-r9}\n stm r12!, {r2-r9}\n subs r1, #1\n bne.w 1b\n pop {r4-r11}\n")
// ---- Writing.
ASM(write_words, EACH("str r2, [r0], #4\n str r2, [r0], #4\n str r2, [r0], #4\n str r2, [r0], #4\n str r2, [r0], #4\n str r2, [r0], #4\n str r2, [r0], #4\n str r2, [r0], #4\n"))
ASM(write_pairs, EACH("strd r2, r3, [r0], #8\n strd r2, r3, [r0], #8\n strd r2, r3, [r0], #8\n strd r2, r3, [r0], #8\n"))
ASM(write_many, "push {r4-r9}\n" EACH("stm r0!, {r2-r9}\n") "pop {r4-r9}\n")
ASM(write_floats, EACH("vstmia r0!, {s0-s7}\n"))
ASM(write_bytes, EACH("strb r2, [r0], #1\n strb r2, [r0], #1\n strb r2, [r0], #1\n strb r2, [r0], #1\n"))
ASM(write_line, EACH("str r2, [r0], #32\n"))
ASM(write_same, EACH("str r2, [r0]\n"))
ASM(write_row, EACH("str r2, [r0]\n add.w r0, r0, #1024\n"))
ASM(write_and_nops, EACH("str r2, [r0], #4\n .rept 40\n nop.w\n .endr\n"))
ASM(write_and_more, EACH("str r2, [r0], #4\n .rept 80\n nop.w\n .endr\n"))
ASM(write_then_read, EACH("str r2, [r0]\n ldr r3, [r0, #32]\n adds r0, #64\n"))
ASM(read_change, EACH("ldr r2, [r0]\n adds r2, #1\n str r2, [r0], #32\n"))
ASM(read_change_words, EACH("ldr r2, [r0]\n adds r2, #1\n str r2, [r0], #4\n"))
// ---- Running code that is not there yet: 64 KB of it, and ways to go through a part.
#define SLED(name, slot, count) __attribute__((naked, noinline, aligned(4096))) static void name(uint32_t *p, uint32_t n) { __asm__(".syntax unified\n .rept " #count "\n" slot ".endr\n bx lr\n"); }
#define NOPS "nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n"
SLED(code_2k, NOPS, 63) SLED(code_3k, NOPS, 95) SLED(code_4k, NOPS, 126) SLED(code_5k, NOPS, 159) SLED(code_8k, NOPS, 255) SLED(code_16k, NOPS, 511) SLED(code_64k, NOPS, 2047)
SLED(hop_line, "b.w 5f\n .rept 14\n nop\n .endr\n5:\n", 1023)
SLED(hop_far, "b.w 5f\n .rept 62\n nop\n .endr\n5:\n", 511)
SLED(code_floats, "vadd.f32 s0, s1, s1\n vadd.f32 s2, s1, s1\n vadd.f32 s3, s1, s1\n vadd.f32 s4, s1, s1\n vadd.f32 s0, s1, s1\n vadd.f32 s2, s1, s1\n vadd.f32 s3, s1, s1\n vadd.f32 s4, s1, s1\n", 1023)
SLED(code_and_read, "ldr r2, [r0], #32\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n", 1023)
SLED(code_and_write, "str r2, [r0], #4\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n", 1023)

ASM(empty_loop, EACH("nop\n"))
// ---- Second round: what the first one left open.
#define W1 "str r2, [r0], #4\n"
#define BURST(k) ASM(burst_##k, "movs r3, #0\n" EACH(" .rept " #k "\n" W1 ".endr\n .rept 400\n adds.w r3, r3, #1\n .endr\n .rept 400\n adds.w r3, r3, #1\n .endr\n"))
BURST(0) BURST(1) BURST(2) BURST(3) BURST(4) BURST(5) BURST(6) BURST(8) BURST(12)
#define GAP(k) ASM(gap_##k, EACH(W1 " .rept " #k "\n adds.w r3, r3, #1\n .endr\n"))
GAP(5) GAP(10) GAP(15) GAP(20) GAP(25) GAP(30) GAP(35) GAP(40)
ASM(line_gap_10, EACH("str r2, [r0], #32\n .rept 10\n adds.w r3, r3, #1\n .endr\n"))
ASM(line_gap_30, EACH("str r2, [r0], #32\n .rept 30\n adds.w r3, r3, #1\n .endr\n"))
ASM(write_halves, EACH("strh r2, [r0], #2\n"))
ASM(write_one_byte, EACH("strb r2, [r0], #1\n"))
ASM(write_two_places, "add r12, r0, #65536\n" EACH("str r2, [r0], #4\n str r2, [r12], #4\n"))
ASM(burst_then_read, EACH("str r2, [r0], #4\n str r2, [r0], #4\n str r2, [r0], #4\n str r2, [r0], #20\n ldr r3, [r0, #65536-65536]\n add.w r0, r0, #32\n .rept 100\n adds.w r12, r12, #1\n .endr\n"))
ASM(read_gap_100, EACH("ldr r2, [r0], #32\n .rept 100\n adds.w r12, r12, #1\n .endr\n"))
ASM(read_gap_100_use, EACH("ldr r2, [r0], #32\n adds r3, r2, #1\n .rept 100\n adds.w r12, r12, #1\n .endr\n"))
ASM(gap_only_100, EACH(".rept 100\n adds.w r12, r12, #1\n .endr\n"))
ASM(vcmp_only, LOOP(16, "vcmp.f32 s0, s1\n"))
ASM(vcmp_vmrs, LOOP(16, "vcmp.f32 s0, s1\n vmrs apsr_nzcv, fpscr\n"))
ASM(vcmp_sel, LOOP(16, "vcmp.f32 s0, s1\n vmrs apsr_nzcv, fpscr\n vselgt.f32 s2, s3, s4\n"))
ASM(vcmp_it, LOOP(16, "vcmp.f32 s0, s1\n vmrs apsr_nzcv, fpscr\n it gt\n vmovgt.f32 s2, s3\n"))
ASM(vcmp_jump, "vmov.f32 s1, #3.0\n vmov.f32 s0, #1.0\n" LOOP(16, "vcmp.f32 s1, s0\n vmrs apsr_nzcv, fpscr\n bgt.n 2f\n nop\n2:\n"))
ASM(vcmp_stay, "vmov.f32 s1, #3.0\n vmov.f32 s0, #1.0\n" LOOP(16, "vcmp.f32 s0, s1\n vmrs apsr_nzcv, fpscr\n bgt.n 2f\n nop\n2:\n"))
ASM(vmrs_only, LOOP(16, "vmrs apsr_nzcv, fpscr\n"))
ASM(vmax_, LOOP(16, "vmaxnm.f32 s0, s0, s1\n")) ASM(vabs_, LOOP(16, "vabs.f32 s0, s0\n")) ASM(vsel_, LOOP(16, "vselgt.f32 s0, s0, s1\n")) ASM(vmov_free, LOOP(16, "vmov.f32 s0, s1\n vmov.f32 s2, s3\n"))
ASM(vmov_from, LOOP(16, "vmov r2, s0\n")) ASM(vmov_to, LOOP(16, "vmov s0, r2\n")) ASM(vcvt_to, LOOP(16, "vcvt.s32.f32 s1, s0\n")) ASM(vcvt_from, LOOP(16, "vcvt.f32.s32 s1, s0\n"))
ASM(fdiv_free, "vmov.f32 s1, #1.5\n vmov.f32 s2, #3.0\n" LOOP(16, "vdiv.f32 s0, s2, s1\n")) ASM(fdiv_beside, "vmov.f32 s1, #1.5\n vmov.f32 s2, #3.0\n" LOOP(8, "vdiv.f32 s0, s2, s1\n .rept 12\n adds r2, #1\n .endr\n"))
ASM(fdiv_floats, "vmov.f32 s1, #1.5\n vmov.f32 s2, #3.0\n" LOOP(8, "vdiv.f32 s0, s2, s1\n .rept 6\n vadd.f32 s3, s2, s1\n .endr\n"))
ASM(fmul_fadd, "vmov.f32 s1, #1.5\n" LOOP(16, "vmul.f32 s0, s1, s1\n vadd.f32 s2, s0, s1\n")) ASM(fmul_beside_fadd, "vmov.f32 s1, #1.5\n" LOOP(16, "vmul.f32 s0, s1, s1\n vadd.f32 s2, s1, s1\n"))
ASM(fadd_fmla, "vmov.f32 s1, #1.5\n" LOOP(16, "vadd.f32 s0, s1, s1\n vmla.f32 s2, s0, s1\n")) ASM(fmla_into_fadd, "vmov.f32 s1, #1.5\n" LOOP(16, "vmla.f32 s2, s1, s1\n vadd.f32 s0, s2, s1\n"))
ASM(udiv_small, "movs r2, #9\n movs r3, #7\n" LOOP(16, "udiv r12, r2, r3\n")) ASM(udiv_big, "mov.w r2, #-1\n movs r3, #7\n" LOOP(16, "udiv r12, r2, r3\n"))
ASM(mul_free, LOOP(16, "mul r2, r3, r3\n mul r12, r3, r3\n")) ASM(umull_, "push {r4}\n" LOOP(16, "umull r2, r4, r3, r3\n") "pop {r4}\n") ASM(mla_, LOOP(16, "mla r2, r3, r3, r2\n"))
ASM(shift_dual, LOOP(16, "add.w r2, r2, r3, lsl #2\n add.w r12, r12, r3, lsl #2\n")) ASM(shift_only, LOOP(16, "lsls r2, r2, #1\n lsls r3, r3, #1\n")) ASM(ubfx_, LOOP(16, "ubfx r2, r3, #3, #5\n ubfx r12, r3, #3, #5\n"))
ASM(add_use, LOOP(16, "adds r2, r3, #1\n adds r3, r2, #1\n")) ASM(cmp_it, LOOP(16, "cmp r2, #0\n it eq\n moveq r3, #1\n")) ASM(cmp_itt, LOOP(16, "cmp r2, #0\n itt eq\n moveq r3, #1\n moveq r12, #1\n"))
ASM(cmp_jump, "movs r2, #0\n" LOOP(16, "cmp r2, #0\n beq.n 2f\n nop\n2:\n")) ASM(cmp_stay, "movs r2, #1\n" LOOP(16, "cmp r2, #0\n beq.n 2f\n nop\n2:\n")) ASM(cbz_jump, "movs r2, #0\n" LOOP(16, "cbz r2, 2f\n nop\n2:\n")) ASM(b_wide, LOOP(16, "b.w 2f\n nop\n2:\n"))
__attribute__((naked, noinline, aligned(32), used)) void speed_deep(void) { __asm__("push {r2, r3, r12, lr}\n pop {r2, r3, r12, pc}\n"); }
__attribute__((naked, noinline, aligned(32), used)) void speed_work(void) { __asm__("adds r2, #1\n adds r3, r2, #1\n adds r2, r3, #1\n adds r3, r2, #1\n adds r2, r3, #1\n adds r3, r2, #1\n adds r2, r3, #1\n adds r3, r2, #1\n bx lr\n"); }
ASM(call_push_pop, "push {r4, lr}\n1:\n .rept 16\n bl speed_deep\n .endr\n subs r1, #1\n bne.w 1b\n pop {r4, lr}\n")
ASM(call_work, "push {r4, lr}\n1:\n .rept 16\n bl speed_work\n .endr\n subs r1, #1\n bne.w 1b\n pop {r4, lr}\n")
ASM(dice_16, "push {r4}\n movs r4, #1\n" DICE("tst r2, r4\n beq.n 2f\n nop\n2:\n") "pop {r4}\n")
ASM(every_second, LOOP(8, "tst.w r1, #1\n beq.n 2f\n nop\n2:\n")) ASM(every_fourth, LOOP(8, "tst.w r1, #3\n beq.n 2f\n nop\n2:\n"))
#define L8(x) "ldr r2, [r0" x "]\n ldr r3, [r0" x "]\n"
ASM(ldr_free, LOOP(16, L8(""))) ASM(ldr_use, LOOP(16, "ldr r2, [r0]\n adds r3, r2, #1\n")) ASM(ldr_chain, LOOP(16, "ldr r0, [r0]\n")) ASM(ldrb_free, LOOP(16, "ldrb r2, [r0]\n ldrb r3, [r0, #5]\n")) ASM(ldrd_, LOOP(16, "ldrd r2, r3, [r0]\n"))
ASM(vldr_free, LOOP(16, "vldr s0, [r0]\n vldr s1, [r0, #4]\n")) ASM(vldr_use, LOOP(16, "vldr s0, [r0]\n vadd.f32 s1, s0, s2\n")) ASM(vldm_8, LOOP(16, "vldmia r0, {s0-s7}\n")) ASM(vldm_4, LOOP(16, "vldmia r0, {s0-s3}\n"))
ASM(ldm_8, "push {r4-r10}\n" LOOP(16, "ldmia r0, {r3-r10}\n") "pop {r4-r10}\n") ASM(ldm_4, "push {r4-r10}\n" LOOP(16, "ldmia r0, {r3-r6}\n") "pop {r4-r10}\n") ASM(stm_4, "push {r4-r10}\n" LOOP(16, "stmia r0, {r3-r6}\n") "pop {r4-r10}\n") ASM(stm_8, "push {r4-r10}\n" LOOP(16, "stmia r0, {r3-r10}\n") "pop {r4-r10}\n")
ASM(str_free, LOOP(16, "str r2, [r0]\n str r3, [r0, #4]\n")) ASM(str_then_ldr, LOOP(16, "str r2, [r0]\n ldr r3, [r0]\n adds r12, r3, #1\n")) ASM(vstr_free, LOOP(16, "vstr s0, [r0]\n vstr s1, [r0, #4]\n")) ASM(strd_, LOOP(16, "strd r2, r3, [r0]\n")) ASM(strb_free, LOOP(16, "strb r2, [r0]\n strb r3, [r0, #1]\n"))
ASM(ldr_and_add, LOOP(16, "ldr r2, [r0]\n adds r3, #1\n")) ASM(ldr_and_fadd, LOOP(16, "ldr r2, [r0]\n vadd.f32 s0, s1, s2\n"))

// ---- Third round: how soon it goes on after waiting. Each has so much other work that the memory is idle again by the next one.
#define WORK4 " mov.w r3, #400\n6:\n subs r3, #1\n bne.n 6b\n"
ASM(alone_400, EACH(WORK4 "adds r2, #1\n"))
ASM(miss_unused, EACH("ldr r2, [r0], #32\n" WORK4)) ASM(miss_used, EACH("ldr r2, [r0], #32\n adds r12, r2, #1\n" WORK4)) ASM(miss_used_mid, EACH("ldr r2, [r0, #16]\n adds r0, #32\n adds r12, r2, #1\n" WORK4)) ASM(miss_two_words, EACH("ldr r2, [r0]\n adds r12, r2, #1\n ldr r2, [r0, #28]\n adds r12, r2, #1\n adds r0, #32\n" WORK4))
ASM(miss_wait_50, EACH("ldr r2, [r0], #32\n .rept 50\n adds.w r12, r12, #1\n .endr\n adds r12, r2, #1\n" WORK4)) ASM(miss_then_store, EACH("ldr r2, [r0]\n adds r12, r2, #1\n str r12, [r0], #32\n" WORK4)) ASM(miss_then_hit, EACH("ldr r2, [r0, #28]\n adds r12, r2, #1\n ldr r2, [r0], #32\n adds r12, r2, #1\n" WORK4))
ASM(miss_float, EACH("vldr s0, [r0]\n vadd.f32 s1, s0, s0\n vmov r2, s1\n adds r0, #32\n" WORK4))
ASM(store_miss, EACH("str r3, [r0], #4\n ldr r2, [r0, #28]\n adds r12, r2, #1\n adds r0, #28\n" WORK4))
ASM(store8_miss, EACH(" .rept 8\n str r2, [r0], #4\n .endr\n ldr r2, [r0]\n adds r12, r2, #1\n adds r0, #32\n" WORK4))
#define QUEUE(k) ASM(queue_##k, EACH(" .rept " #k "\n str r2, [r0], #4\n .endr\n mov.w r3, #2000\n6:\n subs r3, #1\n bne.n 6b\n"))
QUEUE(1) QUEUE(4) QUEUE(8) QUEUE(12) QUEUE(16) QUEUE(20) QUEUE(24) QUEUE(32) QUEUE(48)
SLED(line_stay, "movs r2, #150\n6:\n subs r2, #1\n bne.n 6b\n b.w 5f\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n5:\n", 511)
SLED(line_stay_late, "b.n 7f\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n7:\n movs r2, #150\n6:\n subs r2, #1\n bne.n 6b\n b.w 5f\n nop\n nop\n5:\n", 511)
ASM(stay_only, EACH("movs r2, #150\n6:\n subs r2, #1\n bne.n 6b\n nop\n"))
SLED(line_stay_write, "str r3, [r0], #4\n movs r2, #150\n6:\n subs r2, #1\n bne.n 6b\n b.w 5f\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n5:\n", 511)

// `times` runs of f(p, n), five times over. In all of them together `ops` of what the name says happen. Written down: the fastest and the usual time in millionths of a second.
static void run(const char *name, Test *f, uint32_t *p, int n, int times, int ops) {
    float best = 1e9f, sum = 0;
    for (int k = 0; k < 5; k++) {
        pd->system->resetElapsedTime(); for (int i = 0; i < times; i++) f(p, n);
        float t = pd->system->getElapsedTime(); sum += t; if (t < best) best = t;
    }
    snprintf(line, sizeof line, "@ %s %d %d %d", name, (int)(best * 1e6f), (int)(sum / 5 * 1e6f), ops);
    pd->system->logToConsole("%s", line); if (out) { pd->file->write(out, line, strlen(line)); pd->file->write(out, "\n", 1); }
}
#define R(f, p, n, times, ops) run(#f, f, p, n, times, ops)
static void api_time(uint32_t *p, uint32_t n) { while (n--) pd->system->getCurrentTimeMilliseconds(); }
static void api_buttons(uint32_t *p, uint32_t n) { PDButtons a, b, c; while (n--) pd->system->getButtonState(&a, &b, &c); }
static void api_elapsed(uint32_t *p, uint32_t n) { while (n--) pd->system->getElapsedTime(); }
static void sizes(const char *name, Test *f, int step, int n0) {
    static const int KB[] = { 1, 2, 3, 4, 5, 6, 8, 12, 16, 32, 64 }; char s[40];
    for (int i = 0; i < 11; i++) { int lines = KB[i] * 1024 / step; snprintf(s, sizeof s, "%s_%dk", name, KB[i]); run(s, f, big, lines, n0 / lines + 1, lines * (n0 / lines + 1)); }
}
static void ring(int lines, int jump) { for (int i = 0; i < lines; i++) big[i * 8] = (uint32_t)(big + (i + jump) % lines * 8); }
// ---- Fourth round: what the caches throw out. 512 little functions of 32 bytes each, a whole 64 of them apart being the same place in the cache of code.
SLED(slots, "nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop\n bx lr\n", 512)
__attribute__((naked, noinline, aligned(32))) static void walk(uint32_t *list, uint32_t n) { __asm__(".syntax unified\n push {r4, r5, r6, lr}\n mov r4, r0\n mov r5, r1\n1:\n ldr r3, [r4], #4\n blx r3\n subs r5, #1\n bne.n 1b\n pop {r4, r5, r6, pc}\n"); }
static uint32_t *order; // in the fast memory
static void walk_all(uint32_t *p, uint32_t n) { walk(order, n); }
static void lines_of(const char *what, const short *l, int n) {
    char s[40]; for (int i = 0; i < n; i++) order[i] = (uint32_t)slots + l[i] * 32 | 1; snprintf(s, sizeof s, "ways_%s", what); run(s, walk_all, 0, n, 200, 200 * n);
}
static void cache_ways(void) {
#define L(what, ...) { static const short l[] = { __VA_ARGS__ }; lines_of(what, l, sizeof l / sizeof *l); }
    L("one", 20) L("two_sets", 20, 21) L("same_2", 20, 84) L("same_3", 20, 84, 148) L("same_4", 20, 84, 148, 212) L("same_5", 20, 84, 148, 212, 276) L("aab", 20, 84, 20, 148) L("pairs_2", 20, 21, 84, 85) L("pairs_3", 20, 21, 22, 84, 85, 86) L("pairs_4", 20, 21, 22, 23, 84, 85, 86, 87)
    L("triples_2", 20, 21, 84, 85, 148, 149) L("often_rare", 20, 20, 20, 20, 20, 20, 84, 148) L("half_2k", 20, 52) L("half_3", 20, 52, 84, 116) L("same_2_far", 20, 468)
    // So many lines in a row, from the 512 on.
    static const short N[] = { 8, 16, 24, 32, 40, 48, 56, 60, 64, 68, 72, 80, 88, 95, 96, 104, 112, 120, 124, 126, 128, 132, 144 }; char s[40];
    for (int i = 0; i < 23; i++) { snprintf(s, sizeof s, "row_%d", N[i]); for (int k = 0; k < N[i]; k++) order[k] = (uint32_t)slots + k * 32 | 1; run(s, walk_all, 0, N[i], 4000 / N[i], 4000 / N[i] * N[i]); }
    for (int i = 0; i < 6; i++) { static const short M[] = { 32, 64, 96, 112, 126, 160 }; snprintf(s, sizeof s, "sled_%d", M[i]); run(s, (Test *)((uint32_t)code_64k + (2047 - M[i]) * 32 | 1), 0, 0, 4000 / M[i], 4000 / M[i] * M[i]); }
    for (int i = 0; i < 9; i++) { static const short M[] = { 96, 104, 112, 120, 124, 128, 132, 136, 144 }; snprintf(s, sizeof s, "data_%d", M[i]); run(s, read_line, big, M[i], 8000 / M[i], 8000 / M[i] * M[i]); }
}
// What the system takes for itself, seen over a longer time: look at the usual time, not the fastest.
static void long_run(void) {
    run("long_add", add_chain, 0, 30000, 1, 30000 * 64);
    for (int k = 0; k < 100; k++) order[k] = (uint32_t)slots + k * 32 | 1; run("long_code_100", walk_all, 0, 100, 1000, 100000); run("long_data_100", read_line, big, 100, 5000, 500000); run("long_write", write_words, big, 8000, 2, 128000); run("long_read", read_line, big, 8000, 4, 32000);
}
static void part(int k, uint32_t *near) {
    if (k == 0) {
        out = pd->file->open("speed.txt", kFileWrite); snprintf(line, sizeof line, "@@ stack at %p, slow memory at %p", (void *)near, (void *)big); pd->system->logToConsole("%s", line);
        R(add_chain, 0, 300, 1, 300 * 64); R(add_pairs, 0, 300, 1, 300 * 64); R(add_wide, 0, 300, 1, 300 * 64); R(shift_add, 0, 300, 1, 9600); R(mul_chain, 0, 300, 1, 9600); R(div_int, 0, 300, 1, 4800); R(it_block, 0, 300, 1, 4800);
        R(fadd_chain, 0, 300, 1, 9600); R(fadd_free, 0, 300, 1, 9600); R(fmul_chain, 0, 300, 1, 9600); R(fmla_chain, 0, 300, 1, 9600); R(fmla_free, 0, 300, 1, 9600); R(fdiv_chain, 0, 300, 1, 4800); R(fsqrt, 0, 300, 1, 4800);
        R(fcmp_branch, 0, 300, 1, 4800); R(fcvt, 0, 300, 1, 4800); R(fmul_add_mix, 0, 300, 1, 4800); R(fmov_int, 0, 300, 1, 4800);
        R(branch_taken, 0, 300, 1, 9600); R(branch_not, 0, 300, 1, 9600); R(call_return, 0, 300, 1, 4800); R(call_pointer, 0, 300, 1, 4800); R(empty_loop, 0, 9600, 1, 9600); R(push_pop, 0, 300, 1, 4800); R(dice_plain, 0, 1000, 1, 8000); R(dice_jump, 0, 1000, 1, 8000);
        R(vcmp_only, 0, 1000, 1, 16000); R(vcmp_vmrs, 0, 1000, 1, 16000); R(vcmp_sel, 0, 1000, 1, 16000); R(vcmp_it, 0, 1000, 1, 16000); R(vcmp_jump, 0, 1000, 1, 16000); R(vcmp_stay, 0, 1000, 1, 16000); R(vmrs_only, 0, 1000, 1, 16000); R(vmax_, 0, 1000, 1, 16000); R(vabs_, 0, 1000, 1, 16000); R(vsel_, 0, 1000, 1, 16000); R(vmov_free, 0, 1000, 1, 16000); R(vmov_from, 0, 1000, 1, 16000); R(vmov_to, 0, 1000, 1, 16000); R(vcvt_to, 0, 1000, 1, 16000); R(vcvt_from, 0, 1000, 1, 16000); R(fdiv_free, 0, 1000, 1, 16000); R(fmul_fadd, 0, 1000, 1, 16000); R(fmul_beside_fadd, 0, 1000, 1, 16000); R(fadd_fmla, 0, 1000, 1, 16000); R(fmla_into_fadd, 0, 1000, 1, 16000); R(udiv_small, 0, 1000, 1, 16000); R(udiv_big, 0, 1000, 1, 16000); R(mul_free, 0, 1000, 1, 16000); R(umull_, 0, 1000, 1, 16000); R(mla_, 0, 1000, 1, 16000); R(shift_dual, 0, 1000, 1, 16000); R(shift_only, 0, 1000, 1, 16000); R(ubfx_, 0, 1000, 1, 16000); R(add_use, 0, 1000, 1, 16000); R(cmp_it, 0, 1000, 1, 16000); R(cmp_itt, 0, 1000, 1, 16000); R(cmp_jump, 0, 1000, 1, 16000); R(cmp_stay, 0, 1000, 1, 16000); R(cbz_jump, 0, 1000, 1, 16000); R(b_wide, 0, 1000, 1, 16000); R(call_push_pop, 0, 1000, 1, 16000); R(call_work, 0, 1000, 1, 16000);
        R(fdiv_beside, 0, 1000, 1, 8000); R(fdiv_floats, 0, 1000, 1, 8000); R(every_second, 0, 1000, 1, 8000); R(every_fourth, 0, 1000, 1, 8000); R(dice_16, 0, 1000, 1, 8000);
        R(api_time, 0, 200, 1, 200); R(api_buttons, 0, 200, 1, 200); R(api_elapsed, 0, 200, 1, 200);
    } else if (k == 1) {
        run("near_read_line", read_line, near, 32, 100, 3200); run("near_read_line_use", read_line_use, near, 32, 100, 3200); run("near_write_words", write_words, near, 32, 100, 3200); run("near_write_many", write_many, near, 32, 100, 3200); run("near_write_same", write_same, near, 3200, 1, 3200);
        run("near_ldr_free", ldr_free, near, 1000, 1, 16000); run("near_ldr_use", ldr_use, near, 1000, 1, 16000); run("near_ldrb_free", ldrb_free, near, 1000, 1, 16000); run("near_ldrd_", ldrd_, near, 1000, 1, 16000); run("near_vldr_free", vldr_free, near, 1000, 1, 16000); run("near_vldr_use", vldr_use, near, 1000, 1, 16000); run("near_vldm_8", vldm_8, near, 1000, 1, 16000); run("near_vldm_4", vldm_4, near, 1000, 1, 16000); run("near_ldm_8", ldm_8, near, 1000, 1, 16000); run("near_ldm_4", ldm_4, near, 1000, 1, 16000); run("near_stm_4", stm_4, near, 1000, 1, 16000); run("near_stm_8", stm_8, near, 1000, 1, 16000); run("near_str_free", str_free, near, 1000, 1, 16000); run("near_str_then_ldr", str_then_ldr, near, 1000, 1, 16000); run("near_vstr_free", vstr_free, near, 1000, 1, 16000); run("near_strd_", strd_, near, 1000, 1, 16000); run("near_strb_free", strb_free, near, 1000, 1, 16000); run("near_ldr_and_add", ldr_and_add, near, 1000, 1, 16000); run("near_ldr_and_fadd", ldr_and_fadd, near, 1000, 1, 16000); near[0] = (uint32_t)near; run("near_ldr_chain", ldr_chain, near, 1000, 1, 16000);
        // The same out of the cache of the slow memory.
        run("slow_ldr_free", ldr_free, big, 1000, 1, 16000); run("slow_ldr_use", ldr_use, big, 1000, 1, 16000); run("slow_ldrb_free", ldrb_free, big, 1000, 1, 16000); run("slow_ldrd_", ldrd_, big, 1000, 1, 16000); run("slow_vldr_free", vldr_free, big, 1000, 1, 16000); run("slow_vldr_use", vldr_use, big, 1000, 1, 16000); run("slow_vldm_8", vldm_8, big, 1000, 1, 16000); run("slow_vldm_4", vldm_4, big, 1000, 1, 16000); run("slow_ldm_8", ldm_8, big, 1000, 1, 16000); run("slow_ldm_4", ldm_4, big, 1000, 1, 16000); run("slow_ldr_and_add", ldr_and_add, big, 1000, 1, 16000); run("slow_ldr_and_fadd", ldr_and_fadd, big, 1000, 1, 16000); big[0] = (uint32_t)big; run("slow_ldr_chain", ldr_chain, big, 1000, 1, 16000);
        sizes("read_line", read_line, 32, 8000); R(read_line_use, big, 4096, 1, 4096); R(read_words, big, 4096, 1, 4096); R(read_last_word, big, 4096, 1, 4096); R(read_and_nops, big, 2048, 1, 2048); R(read_two_lines, big, 2048, 1, 2048); R(read_pld, big, 4096, 1, 4096); R(copy_line, big, 2048, 1, 2048);
        ring(4096, 1); run("chase_next", chase, big, 4096, 1, 4096); ring(4096, 1027); run("chase_far", chase, big, 4096, 1, 4096); ring(64, 5); run("chase_near_2k", chase, big, 4096, 1, 4096);
    } else if (k == 2) {
        R(write_words, big, 2048, 1, 2048 * 8); R(write_pairs, big, 2048, 1, 2048 * 8); R(write_many, big, 2048, 1, 2048 * 8); R(write_floats, big, 2048, 1, 2048 * 8); R(write_bytes, big, 2048, 1, 2048 * 4); R(write_line, big, 4096, 1, 4096); R(write_same, big, 4096, 1, 4096); R(write_row, big, 250, 8, 2000);
        R(write_and_nops, big, 2000, 1, 2000); R(write_and_more, big, 2000, 1, 2000); R(write_then_read, big, 2000, 1, 2000); R(read_change, big, 4000, 1, 4000); R(read_change_words, big, 8000, 1, 8000);
#define Q(f, n, ops) run(#f, f, big, n, 1, ops)
        Q(burst_0, 100, 100); Q(burst_1, 100, 100); Q(burst_2, 100, 100); Q(burst_3, 100, 100); Q(burst_4, 100, 100); Q(burst_5, 100, 100); Q(burst_6, 100, 100); Q(burst_8, 100, 100); Q(burst_12, 100, 100);
        Q(gap_5, 1000, 1000); Q(gap_10, 1000, 1000); Q(gap_15, 1000, 1000); Q(gap_20, 1000, 1000); Q(gap_25, 1000, 1000); Q(gap_30, 1000, 1000); Q(gap_35, 1000, 1000); Q(gap_40, 1000, 1000); Q(line_gap_10, 1000, 1000); Q(line_gap_30, 1000, 1000);
        Q(write_halves, 4000, 4000); Q(write_one_byte, 8000, 8000); Q(write_two_places, 2000, 4000); Q(burst_then_read, 500, 500); Q(read_gap_100, 1000, 1000); Q(read_gap_100_use, 1000, 1000); Q(gap_only_100, 1000, 1000);
        Q(alone_400, 60, 60); Q(miss_unused, 1000, 1000); Q(miss_used, 1000, 1000); Q(miss_used_mid, 1000, 1000); Q(miss_two_words, 1000, 1000); Q(miss_float, 1000, 1000); Q(store_miss, 1000, 1000); Q(store8_miss, 1000, 1000); Q(queue_1, 60, 60); Q(queue_4, 60, 60); Q(queue_8, 60, 60); Q(queue_12, 60, 60); Q(queue_16, 60, 60); Q(queue_20, 60, 60); Q(queue_24, 60, 60); Q(queue_32, 60, 60); Q(queue_48, 60, 60); R(stay_only, 0, 511, 1, 511); R(line_stay, 0, 0, 1, 511); R(line_stay_late, 0, 0, 1, 511); R(line_stay_write, big, 0, 1, 511);
        // The same few words again and again, which are close by after they were read once.
        run("write_words_1k", write_words, big, 32, 64, 2048 * 8); run("read_change_words_1k", read_change_words, big, 256, 32, 8192);
    } else if (k == 3) {
        uint32_t list[160]; order = list; cache_ways(); long_run();
        R(code_2k, 0, 0, 40, 40 * 63); R(code_3k, 0, 0, 30, 30 * 95); R(code_4k, 0, 0, 20, 20 * 126); R(code_5k, 0, 0, 16, 16 * 159); R(code_8k, 0, 0, 8, 8 * 255); R(code_16k, 0, 0, 4, 4 * 511); R(code_64k, 0, 0, 1, 2047);
        R(hop_line, 0, 0, 2, 2046); R(hop_far, 0, 0, 4, 2044); R(code_floats, 0, 0, 2, 2046); R(code_and_read, big, 0, 2, 2046); R(code_and_write, big, 0, 2, 2046);
        if (out) pd->file->close(out); pd->system->logToConsole("all done");
    }
}
static int update(void *u) {
    // A black bar that grows: done when it reaches the right side.
    static int k; uint32_t near[256 + 8]; big = (uint32_t *)(((uintptr_t)space + 4095) & ~4095u); if (k < 4) part(k, (uint32_t *)(((uintptr_t)near + 31) & ~31u));
    if (k < 0 || k > 4) k = 4; else if (k < 4) k++; uint8_t *f = pd->graphics->getFrame(); memset(f, 255, LCD_ROWSIZE * LCD_ROWS); for (int y = 110; y < 130; y++) memset(f + y * LCD_ROWSIZE, 0, 50 * k / 4); pd->graphics->markUpdatedRows(0, LCD_ROWS - 1);
    return 1;
}
int eventHandler(PlaydateAPI *p, PDSystemEvent event, uint32_t arg) { if (event == kEventInit) { pd = p; pd->system->setAutoLockDisabled(1); pd->system->setUpdateCallback(update, NULL); } return 0; }
