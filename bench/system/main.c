// How long the system takes for drawing, text, sprites and sound. The same file runs in the emulator, see ../run.sh and ../emulate.mjs.
#include <stdio.h>
#include <string.h>
#include "pd_api.h"
static PlaydateAPI* pd; static const struct playdate_graphics* g; static const struct playdate_sprite* sp;
static LCDBitmap *plain[5], *holed[5], *target; static const int SIZE[] = { 8, 16, 32, 64, 200 }; static LCDFont* font; static LCDSprite* all[64]; static int n_all;
static LCDPattern grey = { 0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff };
static LCDPattern holes = { 0xf0, 0xf0, 0xf0, 0xf0, 0x0f, 0x0f, 0x0f, 0x0f, 0xcc, 0xcc, 0x33, 0x33, 0xcc, 0xcc, 0x33, 0x33 };
static const char* TEXT = "The quick brown fox jumps over lazy dogs"; // 40 letters
// `n` times what stands there, five times over: the fastest and the usual time in millionths of a second, and how often.
#define R(name, n, ...) do { float best = 1e9f, sum = 0; for (int k_ = 0; k_ < 5; k_++) { pd->system->resetElapsedTime(); for (int i = 0; i < (n); i++) { __VA_ARGS__; } float t = pd->system->getElapsedTime(); sum += t; if (t < best) best = t; } \
    pd->system->logToConsole("@ %s %d %d %d", name, (int)(best * 1e6f), (int)(sum / 5 * 1e6f), (int)(n)); } while (0)
static char name[60]; static const char* N(const char* f, int a) { snprintf(name, sizeof name, f, a); return name; }
static void shapes(void) {
    // What reading the clock costs: it is in every line, once for all n.
    R("nothing", 1, (void)i); R("nothing_20", 20, (void)i); static volatile int sink; R("nothing_done", 1, sink++);
    R("offset", 500, g->setDrawOffset(0, 0)); R("pixel", 500, g->setPixel(50, 50, kColorBlack));
    static const int W[] = { 1, 8, 32, 100, 200 }; for (int k = 0; k < 5; k++) { int w = W[k]; R(N("fill_%d", w), 100, g->fillRect(3, 3, w, w, kColorBlack)); }
    R("fill_wide", 200, g->fillRect(0, 9, 400, 1, kColorBlack)); R("fill_tall", 100, g->fillRect(9, 0, 1, 240, kColorBlack)); R("fill_aligned_100", 100, g->fillRect(32, 3, 96, 100, kColorBlack)); R("fill_screen", 20, g->fillRect(0, 0, 400, 240, kColorBlack));
    R("fill_xor_100", 100, g->fillRect(3, 3, 100, 100, kColorXOR)); R("fill_pattern_100", 100, g->fillRect(3, 3, 100, 100, (LCDColor)grey)); R("fill_holes_100", 100, g->fillRect(3, 3, 100, 100, (LCDColor)holes)); R("fill_outside", 200, g->fillRect(500, 3, 100, 100, kColorBlack));
    R("clear", 50, g->clear(kColorWhite)); R("clear_pattern", 20, g->clear((LCDColor)grey)); R("frame_100", 100, g->drawRect(3, 3, 100, 100, kColorBlack));
    R("line_flat", 100, g->drawLine(3, 9, 203, 9, 1, kColorBlack)); R("line_tall", 100, g->drawLine(9, 3, 9, 203, 1, kColorBlack)); R("line_slant_20", 100, g->drawLine(3, 3, 23, 23, 1, kColorBlack)); R("line_slant_200", 50, g->drawLine(3, 3, 203, 203, 1, kColorBlack)); R("line_slant_200_wide", 20, g->drawLine(3, 3, 203, 203, 5, kColorBlack));
    R("triangle_20", 100, g->fillTriangle(3, 3, 23, 8, 9, 23, kColorBlack)); R("triangle_100", 50, g->fillTriangle(3, 3, 103, 28, 30, 103, kColorBlack)); R("triangle_200", 20, g->fillTriangle(3, 3, 203, 53, 60, 203, kColorBlack));
    static const int D[] = { 10, 40, 100, 200 }; for (int k = 0; k < 4; k++) { int w = D[k]; R(N("disc_%d", w), 20, g->fillEllipse(3, 3, w, w, 0, 0, kColorBlack)); R(N("ring_%d", w), 20, g->drawEllipse(3, 3, w, w, 1, 0, 0, kColorBlack)); }
    R("ring_100_wide", 20, g->drawEllipse(3, 3, 100, 100, 5, 0, 0, kColorBlack)); R("arc_100", 20, g->drawEllipse(3, 3, 100, 100, 1, 20, 130, kColorBlack)); R("wedge_100", 20, g->fillEllipse(3, 3, 100, 100, 20, 130, kColorBlack));
}
static void bitmaps(void) {
    for (int k = 0; k < 5; k++) { int s = SIZE[k]; R(N("plain_%d", s), 50, g->drawBitmap(plain[k], 0, 3, 0)); R(N("plain_%d_shifted", s), 50, g->drawBitmap(plain[k], 3, 3, 0)); R(N("holed_%d", s), 50, g->drawBitmap(holed[k], 0, 3, 0)); R(N("holed_%d_shifted", s), 50, g->drawBitmap(holed[k], 3, 3, 0)); }
    R("plain_64_flip_x", 50, g->drawBitmap(plain[3], 3, 3, kBitmapFlippedX)); R("plain_64_flip_y", 50, g->drawBitmap(plain[3], 3, 3, kBitmapFlippedY)); R("holed_64_flip_x", 50, g->drawBitmap(holed[3], 3, 3, kBitmapFlippedX));
    for (int m = 1; m < 8; m++) { g->setDrawMode(m); R(N("holed_64_mode_%d", m), 50, g->drawBitmap(holed[3], 3, 3, 0)); } g->setDrawMode(0);
    g->setStencil(target); R("holed_64_stencil", 50, g->drawBitmap(holed[3], 3, 3, 0)); g->setStencil(NULL); g->setClipRect(10, 10, 8, 8); R("holed_64_clipped", 50, g->drawBitmap(holed[3], 3, 3, 0)); g->clearClipRect(); R("holed_64_outside", 50, g->drawBitmap(holed[3], 500, 3, 0));
    R("tile_screen", 10, g->tileBitmap(plain[2], 0, 0, 400, 240, 0)); R("tile_100", 20, g->tileBitmap(holed[1], 3, 3, 100, 100, 0));
    R("scaled_32_by_2", 10, g->drawScaledBitmap(holed[2], 3, 3, 2, 2)); R("scaled_64_by_2", 10, g->drawScaledBitmap(holed[3], 3, 3, 2, 2)); R("scaled_64_by_half", 10, g->drawScaledBitmap(holed[3], 3, 3, .5f, .5f)); R("scaled_plain_64_by_2", 10, g->drawScaledBitmap(plain[3], 3, 3, 2, 2));
    R("turned_32", 10, g->drawRotatedBitmap(holed[2], 120, 120, 30, .5f, .5f, 1, 1)); R("turned_64", 10, g->drawRotatedBitmap(holed[3], 120, 120, 30, .5f, .5f, 1, 1)); R("turned_200", 4, g->drawRotatedBitmap(holed[4], 200, 120, 30, .5f, .5f, 1, 1)); R("turned_plain_64", 10, g->drawRotatedBitmap(plain[3], 120, 120, 30, .5f, .5f, 1, 1));
    R("new_free_32", 20, g->freeBitmap(g->newBitmap(32, 32, kColorWhite))); R("new_free_200", 20, g->freeBitmap(g->newBitmap(200, 200, kColorWhite))); R("new_free_200_clear", 20, g->freeBitmap(g->newBitmap(200, 200, kColorClear))); R("copy_free_200", 20, g->freeBitmap(g->copyBitmap(holed[4]))); R("clear_bitmap_200", 20, g->clearBitmap(plain[4], kColorBlack));
    int w, h, r; uint8_t *m, *d; R("bitmap_data", 200, g->getBitmapData(plain[2], &w, &h, &r, &m, &d)); R("push_pop", 200, g->pushContext(target); g->popContext()); R("bitmap_pixel", 200, g->getBitmapPixel(plain[2], 9, 9));
    LCDRect big = LCDMakeRect(0, 0, 400, 240); R("mask_hit_none", 20, g->checkMaskCollision(holed[3], 0, 0, 0, holed[3], 100, 0, 0, big)); R("mask_hit_64", 20, g->checkMaskCollision(holed[3], 0, 0, 0, holed[3], 9, 7, 0, big));
    const char* err; R("load_bitmap", 2, g->freeBitmap(g->loadBitmap("images/face", &err))); R("load_bitmap_wide", 2, g->freeBitmap(g->loadBitmap("images/wide", &err)));
}
static void texts(void) {
    g->setFont(font); static const int L[] = { 1, 5, 10, 20, 40 }; for (int k = 0; k < 5; k++) { int n = L[k]; R(N("text_%d", n), 10, g->drawText(TEXT, n, kASCIIEncoding, 3, 3)); R(N("text_width_%d", n), 20, g->getTextWidth(font, TEXT, n, kASCIIEncoding, 0)); }
    R("text_20_utf8", 10, g->drawText(TEXT, 20, kUTF8Encoding, 3, 3)); g->setDrawMode(kDrawModeFillWhite); R("text_20_white", 10, g->drawText(TEXT, 20, kASCIIEncoding, 3, 3)); g->setDrawMode(0); R("text_20_outside", 10, g->drawText(TEXT, 20, kASCIIEncoding, 3, 500));
    R("font_height", 100, g->getFontHeight(font)); R("text_in_rect", 5, g->drawTextInRect(TEXT, 40, kASCIIEncoding, 3, 3, 120, 200, kWrapWord, kAlignTextLeft)); R("text_rect_height", 5, g->getTextHeightForMaxWidth(font, TEXT, 40, 120, kASCIIEncoding, kWrapWord, 0, 0));
    int i_; LCDBitmap* b; R("glyph", 50, LCDFontPage* p = g->getFontPage(font, 'a'); g->getPageGlyph(p, 'a', &b, &i_));
    char* s; R("format", 50, pd->system->realloc((pd->system->formatString(&s, "%d and %s", i, "text"), s), 0)); R("alloc_free_100", 100, pd->system->realloc(pd->system->realloc(NULL, 100), 0)); R("alloc_free_10000", 100, pd->system->realloc(pd->system->realloc(NULL, 10000), 0));
}
static void more(int n) { while (n_all < n) { LCDSprite* s = sp->newSprite(); sp->setImage(s, holed[1], 0); sp->setCollideRect(s, PDRectMake(0, 0, 16, 16)); sp->moveTo(s, 12 + n_all % 16 * 24, 12 + n_all / 16 * 24); sp->addSprite(s); all[n_all++] = s; } sp->drawSprites(); }
static void sprites(void) {
    static const int C[] = { 1, 8, 32, 64 }; float x, y; int len;
    R("sprite_new_free", 20, sp->freeSprite(sp->newSprite()));
    for (int k = 0; k < 4; k++) { int n = C[k]; more(n);
        R(N("sprites_%d_still", n), 10, sp->updateAndDrawSprites()); R(N("sprites_%d_one_moves", n), 10, sp->moveBy(all[0], i & 1 ? 1 : -1, 0); sp->updateAndDrawSprites()); R(N("sprites_%d_all_move", n), 4, for (int j = 0; j < n; j++) sp->moveBy(all[j], i & 1 ? 1 : -1, 0); sp->updateAndDrawSprites());
        R(N("sprites_%d_screen", n), 4, sp->addDirtyRect(LCDMakeRect(0, 0, 400, 240)); sp->drawSprites());
        R(N("collide_%d_free", n), 10, SpriteCollisionInfo* c = sp->moveWithCollisions(all[0], 12, i & 1 ? 230 : 228, &x, &y, &len); if (c) pd->system->realloc(c, 0)); sp->moveTo(all[0], 12, 12);
        R(N("query_point_%d", n), 20, LCDSprite** l = sp->querySpritesAtPoint(12, 12, &len); if (l) pd->system->realloc(l, 0));
        R(N("move_%d", n), 50, sp->moveTo(all[0], 12, 12)); }
    R("collide_64_hit", 10, SpriteCollisionInfo* c = sp->moveWithCollisions(all[0], 60, 12, &x, &y, &len); if (c) pd->system->realloc(c, 0); sp->moveTo(all[0], 12, 12)); R("sprite_position", 100, sp->getPosition(all[0], &x, &y)); R("sprite_image", 100, sp->setImage(all[0], holed[1], 0)); R("sprite_dirty", 100, sp->markDirty(all[0]));
    sp->removeAllSprites(); sp->drawSprites();
}
// Sound is made beside the program: how much longer the same counting takes while something plays.
static volatile uint32_t sink; static void count(void) { for (int i = 0; i < 1000000; i++) sink = i; }
static FilePlayer* song; static SamplePlayer* note; static AudioSample* tone;
static void sounds(int k) {
    if (k == 0) { R("count_silent", 1, count()); tone = pd->sound->sample->load("sounds/tone"); note = pd->sound->sampleplayer->newPlayer(); pd->sound->sampleplayer->setSample(note, tone); pd->sound->sampleplayer->play(note, 0, 1); }
    else if (k == 1) { R("count_sample", 1, count()); pd->sound->sampleplayer->stop(note); AudioSample* both = pd->sound->sample->load("sounds/both"); pd->sound->sampleplayer->setSample(note, both); pd->sound->sampleplayer->play(note, 0, 1); }
    else if (k == 2) { R("count_sample_both", 1, count()); pd->sound->sampleplayer->stop(note); song = pd->sound->fileplayer->newPlayer(); pd->sound->fileplayer->loadIntoPlayer(song, "sounds/packed"); pd->sound->fileplayer->play(song, 0); }
    else if (k == 3) { R("count_file_packed", 1, count()); pd->sound->fileplayer->stop(song); pd->sound->fileplayer->loadIntoPlayer(song, "sounds/both"); pd->sound->fileplayer->play(song, 0); }
    else if (k == 4) { R("count_file_both", 1, count()); pd->sound->fileplayer->stop(song); }
}
// ---- Second round: the same in small steps, to find the formulas.
static char name2[60];
#define N3(f, a, b, c) (snprintf(name2, sizeof name2, f, a, b, c), name2)
static void fine_fills(void) {
    static const short X[] = { 0, 3, 16, 31 }, W[] = { 1, 4, 16, 29, 32, 33, 61, 64, 128, 200, 369 };
    for (int o = 0; o < 4; o++) for (int k = 0; k < 11; k++) R(N3("f_fill_%d_%d_%d", X[o], W[k], 50), 20, g->fillRect(X[o], 3, W[k], 50, kColorBlack));
    static const short H[] = { 1, 5, 20, 200 }; for (int o = 0; o < 4; o++) for (int k = 0; k < 11; k += 5) R(N3("f_fill_%d_%d_%d", 3, W[k], H[o]), 20, g->fillRect(3, 3, W[k], H[o], kColorBlack));
    static const short L[][2] = { { 100, 0 }, { 390, 0 }, { 0, 100 }, { 100, 5 }, { 100, 30 }, { 100, 100 }, { 30, 100 }, { 5, 100 }, { 200, 100 }, { 20, 10 }, { 8, 8 } }, T[] = { 1, 2, 3, 6 };
    for (int o = 0; o < 11; o++) for (int k = 0; k < 4; k++) R(N3("f_line_%d_%d_%d", L[o][0], L[o][1], T[k]), 10, g->drawLine(5, 7, 5 + L[o][0], 7 + L[o][1], T[k], kColorBlack));
    static const short D[] = { 5, 10, 16, 24, 32, 40, 60, 80, 120, 160, 220 }; for (int o = 0; o < 11; o++) { int d = D[o]; R(N3("f_disc_%d_%d_%d", d, d, 0), 10, g->fillEllipse(5, 5, d, d, 0, 0, kColorBlack)); R(N3("f_ring_%d_%d_%d", d, d, 1), 10, g->drawEllipse(5, 5, d, d, 1, 0, 0, kColorBlack)); R(N3("f_ring_%d_%d_%d", d, d, 3), 10, g->drawEllipse(5, 5, d, d, 3, 0, 0, kColorBlack)); }
    R(N3("f_disc_%d_%d_%d", 100, 30, 0), 10, g->fillEllipse(5, 5, 100, 30, 0, 0, kColorBlack)); R(N3("f_disc_%d_%d_%d", 30, 100, 0), 10, g->fillEllipse(5, 5, 30, 100, 0, 0, kColorBlack)); R(N3("f_ring_%d_%d_%d", 100, 30, 1), 10, g->drawEllipse(5, 5, 100, 30, 1, 0, 0, kColorBlack)); R(N3("f_ring_%d_%d_%d", 30, 100, 1), 10, g->drawEllipse(5, 5, 30, 100, 1, 0, 0, kColorBlack));
    static const short C[][2] = { { 10, 10 }, { 40, 10 }, { 10, 40 }, { 60, 60 }, { 150, 40 }, { 40, 150 }, { 200, 200 } }; for (int o = 0; o < 7; o++) { int w = C[o][0], h = C[o][1]; R(N3("f_tri_%d_%d_%d", w, h, 0), 10, g->fillTriangle(5, 5, 5 + w, 5 + h / 3, 5 + w / 4, 5 + h, kColorBlack)); }
}
static LCDBitmap* made(int w, int h, int holed) { LCDBitmap* b = g->newBitmap(w, h, holed ? kColorClear : kColorWhite); g->pushContext(b); g->fillRect(w / 8, h / 8, w * 3 / 4, h * 3 / 4, (LCDColor)grey); g->popContext(); return b; }
static void fine_bitmaps(int part) {
    static const short W[] = { 5, 8, 16, 24, 32, 48, 64, 96, 128, 200 }, X[] = { 0, 1, 8, 16, 24, 31 };
    for (int q = 0; q < 2; q++) for (int k = part * 5; k < part * 5 + 5; k++) { LCDBitmap* b = made(W[k], 20, q); for (int o = 0; o < 6; o++) R(N3(q ? "f_holed_%d_%d_%d" : "f_plain_%d_%d_%d", X[o], W[k], 20), 20, g->drawBitmap(b, X[o], 3, 0)); g->freeBitmap(b); }
    static const short H[] = { 1, 5, 60, 150 }; for (int q = 0; q < 2; q++) for (int k = 0; k < 4; k++) { int w = part ? 100 : 24; LCDBitmap* b = made(w, H[k], q); for (int o = 0; o < 2; o++) R(N3(q ? "f_holed_%d_%d_%d" : "f_plain_%d_%d_%d", o * 9, w, H[k]), 20, g->drawBitmap(b, o * 9, 3, 0)); g->freeBitmap(b); }
    if (part) return; LCDBitmap *a = made(20, 20, 1), *b = made(50, 30, 0), *c = made(100, 100, 1);
    static const float S[] = { .25f, .5f, .8f, 1.5f, 2, 3 }; for (int o = 0; o < 6; o++) { R(N3("f_scale_%d_%d_%d", 20, 20, (int)(S[o] * 100)), 4, g->drawScaledBitmap(a, 5, 5, S[o], S[o])); R(N3("f_scale_%d_%d_%d", 50, 30, (int)(S[o] * 100)), 4, g->drawScaledBitmap(b, 5, 5, S[o], S[o])); if (S[o] <= 2) R(N3("f_scale_%d_%d_%d", 100, 100, (int)(S[o] * 100)), 2, g->drawScaledBitmap(c, 5, 5, S[o], S[o])); }
    static const short T[] = { 0, 10, 45, 90, 135 }; for (int o = 0; o < 5; o++) { R(N3("f_turn_%d_%d_%d", 20, 20, T[o]), 4, g->drawRotatedBitmap(a, 200, 120, T[o], .5f, .5f, 1, 1)); R(N3("f_turn_%d_%d_%d", 50, 30, T[o]), 4, g->drawRotatedBitmap(b, 200, 120, T[o], .5f, .5f, 1, 1)); R(N3("f_turn_%d_%d_%d", 100, 100, T[o]), 1, g->drawRotatedBitmap(c, 200, 120, T[o], .5f, .5f, 1, 1)); }
    g->freeBitmap(a); g->freeBitmap(b); g->freeBitmap(c);
}
static void fine_words(int round) { // 0: before anybody asked for a letter's bitmap, 1: after
    g->setFont(font); static const char* S[] = { "The quick ", "abcdefgh", "eeeeeeee", "minimum minimum", "a", "0123456789" };
    for (int o = 0; o < 6; o++) { R(N3("f_word_%d_%d_%d", o, strlen(S[o]), round), 6, g->drawText(S[o], strlen(S[o]), kASCIIEncoding, 0, 3)); R(N3("f_word_%d_%d_%d", o, strlen(S[o]), round + 10), 6, g->drawText(S[o], strlen(S[o]), kASCIIEncoding, 3, 3)); }
}
// The first tests ran before there was any sprite. From then on the system keeps a list of what was drawn on the screen.
static void again(void) {
    R("again_fill_1", 100, g->fillRect(3, 3, 1, 1, kColorBlack)); R("again_fill_32", 100, g->fillRect(3, 3, 32, 32, kColorBlack)); R("again_plain_8", 50, g->drawBitmap(plain[0], 0, 3, 0)); R("again_holed_8", 50, g->drawBitmap(holed[0], 0, 3, 0)); R("again_line_tall", 100, g->drawLine(9, 3, 9, 203, 1, kColorBlack)); R("again_text_1", 10, g->drawText(TEXT, 1, kASCIIEncoding, 3, 3)); R("again_text_10", 10, g->drawText(TEXT, 10, kASCIIEncoding, 3, 3)); R("again_pixel", 500, g->setPixel(50, 50, kColorBlack));
    g->pushContext(target); R("away_fill_1", 100, g->fillRect(3, 3, 1, 1, kColorBlack)); R("away_plain_8", 50, g->drawBitmap(plain[0], 0, 3, 0)); g->popContext();
}
static void fine_texts(void) {
    fine_words(0); g->setFont(font); static const char* A = "abcdefghijklmnopqrstuvwxyzABCIMW .,0123456789"; int w, h, r, adv; uint8_t *m, *d; LCDBitmap* b;
    for (const char* c = A; *c; c++) { g->getPageGlyph(g->getFontPage(font, *c), *c, &b, &adv); g->getBitmapData(b, &w, &h, &r, &m, &d); pd->system->logToConsole("# %d %d %d %d", *c, w, h, adv); }
    for (const char* c = A; *c; c++) { char t[8]; for (int o = 0; o < 8; o++) t[o] = *c; R(N3("f_letter_%d_%d_%d", *c, 1, 0), 10, g->drawText(t, 1, kASCIIEncoding, 0, 3)); R(N3("f_letter_%d_%d_%d", *c, 8, 0), 6, g->drawText(t, 8, kASCIIEncoding, 0, 3)); }
    for (int o = 0; o < 32; o += 5) R(N3("f_letter_%d_%d_%d", 'e', 1, o), 10, g->drawText("e", 1, kASCIIEncoding, o, 3));
    static const char* S[] = { "ee", "eee", "eeee", "eeeeeeeeeeeeeeee", "llll", "abcd", "abcdefgh", "The quic", "abababab", "e e e e ", "AVAVAVAV", "minimum minimum", "0123456789" }; for (int o = 0; o < 13; o++) R(N3("f_string_%d_%d_%d", o, strlen(S[o]), 0), 6, g->drawText(S[o], strlen(S[o]), kASCIIEncoding, 0, 3));
    fine_words(1);
    static const char* F[] = { "fonts/Nontendo-Light", "fonts/Sasser-Slab", "fonts/Newsleak-Serif", "fonts/Asheville-Sans-14-Bold" }; for (int o = 0; o < 4; o++) { const char* e; LCDFont* q = g->loadFont(F[o], &e); if (!q) continue; g->setFont(q); g->getPageGlyph(g->getFontPage(q, 'a'), 'a', &b, &adv); g->getBitmapData(b, &w, &h, &r, &m, &d); pd->system->logToConsole("# font %d %d %d", o, w, h);
        R(N3("f_font_%d_%d_%d", o, 1, 0), 10, g->drawText(TEXT, 1, kASCIIEncoding, 3, 3)); R(N3("f_font_%d_%d_%d", o, 10, 0), 6, g->drawText(TEXT, 10, kASCIIEncoding, 3, 3)); R(N3("f_font_%d_%d_%d", o, 30, 0), 4, g->drawText(TEXT, 30, kASCIIEncoding, 3, 3)); } g->setFont(font);
    for (int o = 0; o <= 12; o += 3) R(N3("f_empty_%d_%d_%d", o, 0, 0), 20, g->drawText("            ", o, kASCIIEncoding, 0, 3));
}
static void fine_sprites(void) {
    static const int C[] = { 2, 4, 12, 16, 20, 24, 28, 36, 40, 48, 56 }; n_all = 0;
    for (int k = 0; k < 11; k++) { int n = C[k]; more(n); R(N3("f_still_%d_%d_%d", n, 0, 0), 10, sp->updateAndDrawSprites()); R(N3("f_one_%d_%d_%d", n, 1, 0), 6, sp->moveBy(all[0], i & 1 ? 1 : -1, 0); sp->updateAndDrawSprites());
        for (int q = 2; q <= n; q *= 2) R(N3("f_some_%d_%d_%d", n, q, 0), 2, for (int j = 0; j < q; j++) sp->moveBy(all[j], i & 1 ? 1 : -1, 0); sp->updateAndDrawSprites()); }
    sp->removeAllSprites(); sp->drawSprites();
}
// ---- Pictures as games draw them. No formula is fitted to these: they show how far off the whole is.
static void scene_shapes(int i) { g->clear(kColorWhite); for (int k = 0; k < 5; k++) { g->drawLine(k * 90, 0, k * 90, 200, 1, kColorBlack); g->drawLine(k * 90 + 9, 0, k * 90 + 9, 200, 1, kColorBlack); g->drawLine(k * 80, 60, k * 80 + 40, 20, 1, kColorBlack); } g->fillRect(20 + i, 50, 150, 90, kColorWhite); g->drawRect(20 + i, 50, 150, 90, kColorBlack); for (int k = 0; k < 3; k++) { g->drawRect(30 + k * 45 + i, 70, 30, 30, kColorBlack); g->drawEllipse(30 + k * 45 + i, 140, 40, 40, 1, 0, 0, kColorBlack); g->drawEllipse(33 + k * 45 + i, 143, 34, 34, 1, 0, 0, kColorBlack); } g->drawLine(0, 200, 400, 200, 1, kColorBlack); g->drawText("P. Nuova", 8, kASCIIEncoding, 230, 30); g->drawText("288m P. Susa", 12, kASCIIEncoding, 230, 54); g->fillRect(230, 170, 70, 9, kColorBlack); }
static void scene_page(int i) { g->clear(kColorWhite); static const char* T[] = { "Train to Somewhere", "A minister is asking for a stop", "Turn the crank to go faster", "But not too fast, or it blows up", "Press A to start" }; for (int k = 0; k < 5; k++) g->drawText(T[k], strlen(T[k]), kASCIIEncoding, 40, 30 + k * 24); g->drawRect(20, 20, 360, 200, kColorBlack); }
static LCDBitmap *ship, *rock, *small, *floor_; static void scene_tiles(int i) { g->tileBitmap(floor_, 0, 0, 400, 240, 0); for (int k = 0; k < 12; k++) g->drawBitmap(rock, 7 + k * 31, 20 + k * 13 % 150, 0); for (int k = 0; k < 20; k++) g->drawBitmap(small, k * 19 + 2, 200 - k * 37 % 160, k & 1); g->drawBitmap(ship, 170 + i, 100, 0); g->drawText("SCORE 001250", 12, kASCIIEncoding, 5, 5); }
static void scene_mixed(int i) { g->clear(kColorBlack); g->setDrawMode(kDrawModeFillWhite); g->drawText("Level 3", 7, kASCIIEncoding, 5, 5); g->drawText("x 12", 4, kASCIIEncoding, 350, 5); g->setDrawMode(0); g->fillEllipse(150, 60, 90, 90, 0, 0, kColorWhite); g->drawRotatedBitmap(rock, 195, 105, 20 + i, .5f, .5f, 1, 1); for (int k = 0; k < 8; k++) g->fillTriangle(k * 50, 239, k * 50 + 25, 190 + k * 5 % 20, k * 50 + 50, 239, kColorWhite); for (int k = 0; k < 25; k++) g->fillRect(k * 67 % 390, k * 41 % 180 + 20, 3, 3, kColorWhite); }
static void scene_sprites(int i) { for (int k = 0; k < 6; k++) sp->moveBy(all[k * 3], i & 1 ? 3 : -3, i & 1 ? 2 : -2); g->pushContext(ship); g->clear(kColorClear); g->drawText("00042", 5, kASCIIEncoding, 2, 2); g->popContext(); sp->updateAndDrawSprites(); }
static void scenes(void) {
    ship = made(60, 40, 1); rock = made(28, 28, 1); small = made(12, 10, 1); floor_ = made(32, 32, 0); g->setFont(font);
    R("scene_shapes", 4, scene_shapes(i)); R("scene_page", 4, scene_page(i)); R("scene_tiles", 2, scene_tiles(i)); R("scene_mixed", 3, scene_mixed(i)); n_all = 0; more(18); R("scene_sprites", 4, scene_sprites(i)); sp->removeAllSprites();
}
static int update(void* u) {
    static int k; if (k > 16) return 1; g->clear(kColorWhite); switch (k++) { case 0: shapes(); break; case 1: bitmaps(); break; case 2: texts(); break; case 3: sprites(); break; case 4: case 5: case 6: case 7: case 8: sounds(k - 5); break; case 9: scenes(); break; case 10: again(); fine_fills(); break; case 11: fine_bitmaps(0); break; case 12: fine_bitmaps(1); break; case 13: fine_texts(); break; case 14: fine_sprites(); break; case 16: pd->system->logToConsole("all done"); break; }
    g->setDrawOffset(0, 0); g->clear(kColorWhite); g->fillRect(0, 110, 24 * k, 20, kColorBlack); return 1; // a bar that grows
}
int eventHandler(PlaydateAPI* p, PDSystemEvent event, uint32_t arg) {
    if (event != kEventInit) return 0; pd = p; g = p->graphics; sp = p->sprite; const char* err; pd->system->setAutoLockDisabled(1); pd->display->setRefreshRate(30);
    for (int k = 0; k < 5; k++) { int s = SIZE[k]; plain[k] = g->newBitmap(s, s, kColorWhite); holed[k] = g->newBitmap(s, s, kColorClear); g->pushContext(plain[k]); g->fillRect(0, 0, s / 2, s, (LCDColor)grey); g->popContext(); g->pushContext(holed[k]); g->fillRect(s / 8, s / 8, s * 3 / 4, s * 3 / 4, (LCDColor)grey); g->popContext(); }
    target = g->newBitmap(400, 240, (LCDColor)grey); font = g->loadFont("fonts/Asheville-Sans-14-Light", &err); if (!font) pd->system->error("no font: %s", err); pd->system->setUpdateCallback(update, NULL); return 0;
}
