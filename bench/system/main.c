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
static int update(void* u) {
    static int k; if (k > 9) return 1; g->clear(kColorWhite); switch (k++) { case 0: shapes(); break; case 1: bitmaps(); break; case 2: texts(); break; case 3: sprites(); break; case 9: pd->system->logToConsole("all done"); break; default: sounds(k - 5); }
    g->setDrawOffset(0, 0); g->clear(kColorWhite); g->fillRect(0, 110, 40 * k, 20, kColorBlack); return 1; // a bar that grows
}
int eventHandler(PlaydateAPI* p, PDSystemEvent event, uint32_t arg) {
    if (event != kEventInit) return 0; pd = p; g = p->graphics; sp = p->sprite; const char* err; pd->system->setAutoLockDisabled(1); pd->display->setRefreshRate(30);
    for (int k = 0; k < 5; k++) { int s = SIZE[k]; plain[k] = g->newBitmap(s, s, kColorWhite); holed[k] = g->newBitmap(s, s, kColorClear); g->pushContext(plain[k]); g->fillRect(0, 0, s / 2, s, (LCDColor)grey); g->popContext(); g->pushContext(holed[k]); g->fillRect(s / 8, s / 8, s * 3 / 4, s * 3 / 4, (LCDColor)grey); g->popContext(); }
    target = g->newBitmap(400, 240, (LCDColor)grey); font = g->loadFont("fonts/Asheville-Sans-14-Light", &err); if (!font) pd->system->error("no font: %s", err); pd->system->setUpdateCallback(update, NULL); return 0;
}
