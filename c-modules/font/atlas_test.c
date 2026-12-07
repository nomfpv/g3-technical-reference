/* atlas_test.c â€” host test for font/atlas.c. Returns 0 on success, 1 on failure.
 * One line per case: PASS/FAIL, case name, expected, actual (the first failing check,
 * or the last check when everything passed). */
#include <stdio.h>
#include <string.h>
#include "atlas.h"

typedef struct {
    const char *name;
    int ok, checks;
    const char *what;
    long long exp, act;
} tcase;

static void check(tcase *t, const char *what, long long exp, long long act)
{
    t->checks++;
    if (!t->ok) return;                 /* keep the first failure */
    t->what = what;
    t->exp = exp;
    t->act = act;
    if (exp != act) t->ok = 0;
}

static int report(const tcase *t)
{
    printf("%s %-40s expected %lld actual %lld  (%s, %d checks)\n",
           t->ok ? "PASS" : "FAIL", t->name, t->exp, t->act, t->what, t->checks);
    return t->ok;
}

/* 4x2 atlas, 2x2 cells, 'A'..'B'.  A = all 255.  B = [0 255 / 255 255]. */
#define ATLAS_LEN (16 + 4 * 2)
static void make_atlas(unsigned char *d)
{
    static const unsigned char src[ATLAS_LEN] = {
        'N', 'T', 'A', '1',
        4, 0,  2, 0,  2, 0,  2, 0,  'A', 0,  2, 0,
        255, 255,   0, 255,
        255, 255, 255, 255,
    };
    memcpy(d, src, ATLAS_LEN);
}

static void put16(unsigned char *d, unsigned int off, unsigned int v)
{
    d[off] = (unsigned char)(v & 0xff);
    d[off + 1] = (unsigned char)(v >> 8);
}

/* Multi-row atlas: 4x4 bitmap, 2x2 cells, 'A'..'D' in two rows of two cells.
 *   grid row 0: A(0,0)  B(2,0)
 *   grid row 1: C(0,2)  D(2,2)
 * Coverage per cell, each 2x2:
 *   A = [255   0 /   0 255]   B = [  0 255 / 255   0]
 *   C = [255 255 / 255   0]   D = [  0 255 / 255 255]
 * All four cells differ, so a glyph read from the wrong grid row or column shows up. */
#define MULTI_LEN (16 + 4 * 4)
static void make_multi_atlas(unsigned char *d)
{
    static const unsigned char src[MULTI_LEN] = {
        'N', 'T', 'A', '1',
        4, 0,  4, 0,  2, 0,  2, 0,  'A', 0,  4, 0,
        255,   0,   0, 255,   /* row 0: A row 0, B row 0 */
          0, 255, 255,   0,   /* row 1: A row 1, B row 1 */
        255, 255,   0, 255,   /* row 2: C row 0, D row 0 */
        255,   0, 255, 255,   /* row 3: C row 1, D row 1 */
    };
    memcpy(d, src, MULTI_LEN);
}

/* 1 where the cell pixel is fully inked, 0 where it is empty; A, B, C, D in order. */
static const int multi_ink[4][4] = {
    { 1, 0, 0, 1 },
    { 0, 1, 1, 0 },
    { 1, 1, 1, 0 },
    { 0, 1, 1, 1 },
};

static int parsed(nt_atlas *a, unsigned char *buf)
{
    make_atlas(buf);
    return nt_atlas_parse(a, buf, ATLAS_LEN);
}

/* reference blend, written independently of atlas.c */
static unsigned int ref_mix(unsigned int s, unsigned int d, unsigned int a)
{
    return (s * a + d * (255 - a) + 127) / 255;
}

static int case_parse_valid(void)
{
    tcase t = { "1 valid 4x2 atlas parses", 1, 0, "", 0, 0 };
    unsigned char buf[ATLAS_LEN];
    nt_atlas a;
    make_atlas(buf);
    check(&t, "rc", NT_OK, nt_atlas_parse(&a, buf, ATLAS_LEN));
    check(&t, "width", 4, a.width);
    check(&t, "height", 2, a.height);
    check(&t, "cell_w", 2, a.cell_w);
    check(&t, "cell_h", 2, a.cell_h);
    check(&t, "first", 'A', a.first);
    check(&t, "count", 2, a.count);
    check(&t, "stride", 4, a.stride);
    check(&t, "bits offset", 16, (long long)(a.bits - buf));
    return report(&t);
}

static int case_parse_reject(void)
{
    tcase t = { "2 malformed atlases rejected", 1, 0, "", 0, 0 };
    unsigned char buf[ATLAS_LEN];
    nt_atlas a, before;
    int rc[4], i, j;

    memset(&a, 0x5a, sizeof a);
    before = a;

    make_atlas(buf); buf[3] = '2';
    rc[0] = nt_atlas_parse(&a, buf, ATLAS_LEN);
    check(&t, "bad magic", NT_E_MAGIC, rc[0]);

    make_atlas(buf); put16(buf, 4, 0);
    rc[1] = nt_atlas_parse(&a, buf, 16);           /* 16 + 2*0: length would match */
    check(&t, "zero width", NT_E_WIDTH, rc[1]);

    make_atlas(buf); put16(buf, 14, 0);
    rc[2] = nt_atlas_parse(&a, buf, ATLAS_LEN);
    check(&t, "zero count", NT_E_COUNT, rc[2]);

    make_atlas(buf);
    rc[3] = nt_atlas_parse(&a, buf, ATLAS_LEN - 1);
    check(&t, "one byte short", NT_E_LENGTH, rc[3]);

    for (i = 0; i < 4; i++) {
        check(&t, "negative", 1, rc[i] < 0);
        for (j = i + 1; j < 4; j++) check(&t, "distinct codes", 1, rc[i] != rc[j]);
    }

    make_atlas(buf); put16(buf, 6, 0);
    check(&t, "zero height", NT_E_HEIGHT, nt_atlas_parse(&a, buf, 16));
    make_atlas(buf); put16(buf, 8, 0);
    check(&t, "zero cell_w", NT_E_CELL, nt_atlas_parse(&a, buf, ATLAS_LEN));
    make_atlas(buf); put16(buf, 10, 0);
    check(&t, "zero cell_h", NT_E_CELL, nt_atlas_parse(&a, buf, ATLAS_LEN));
    make_atlas(buf); put16(buf, 14, 3);
    check(&t, "3 glyphs need 2 rows of 2px", NT_E_SPAN, nt_atlas_parse(&a, buf, ATLAS_LEN));
    make_atlas(buf); put16(buf, 10, 3);
    check(&t, "cell_h > height", NT_E_CELL_H, nt_atlas_parse(&a, buf, ATLAS_LEN));
    make_atlas(buf);
    check(&t, "header short", NT_E_SHORT, nt_atlas_parse(&a, buf, 15));
    check(&t, "null data", NT_E_NULL, nt_atlas_parse(&a, NULL, ATLAS_LEN));
    check(&t, "out untouched on error", 0, memcmp(&a, &before, sizeof a) != 0);
    return report(&t);
}

static int case_fill(void)
{
    tcase t = { "3 nt_fill writes every pixel", 1, 0, "", 0, 0 };
    unsigned int px[2 + 15 + 2];
    nt_canvas c;
    int i, bad = 0;
    for (i = 0; i < 19; i++) px[i] = 0xdeadbeefu;
    nt_canvas_init(&c, px + 2, 5, 3);
    nt_fill(&c, 0x11223344u);
    for (i = 2; i < 17; i++) bad += px[i] != 0x11223344u;
    check(&t, "unfilled pixels", 0, bad);
    check(&t, "guards untouched", 4,
          (px[0] == 0xdeadbeefu) + (px[1] == 0xdeadbeefu) + (px[17] == 0xdeadbeefu) + (px[18] == 0xdeadbeefu));
    return report(&t);
}

static int case_blend(void)
{
    tcase t = { "4 coverage-255 blend at alpha 0/255/128", 1, 0, "", 0, 0 };
    unsigned char buf[ATLAS_LEN];
    nt_atlas a;
    unsigned int px[4];
    unsigned int dst = 0x10305070u, col = 0xC8643200u;   /* dst alpha 0x70 */
    unsigned int k, exp;
    nt_canvas c;

    check(&t, "parse", NT_OK, parsed(&a, buf));
    nt_canvas_init(&c, px, 2, 2);

    nt_fill(&c, dst);
    check(&t, "alpha 0 rc", 2, nt_text(&c, &a, 0, 0, "A", col | 0x00u, 1));
    check(&t, "alpha 0 unchanged", dst, px[0]);

    nt_fill(&c, dst);
    nt_text(&c, &a, 0, 0, "A", col | 0xFFu, 1);
    check(&t, "alpha 255 replaces", col | 0xFFu, px[0]);

    nt_fill(&c, dst);
    nt_text(&c, &a, 0, 0, "A", col | 0x80u, 1);
    k = (255 * 0x80 + 127) / 255;                      /* coverage 255 * alpha 128 / 255 */
    exp = (ref_mix(0xC8, 0x10, k) << 24) | (ref_mix(0x64, 0x30, k) << 16) |
          (ref_mix(0x32, 0x50, k) << 8) | ref_mix(0xFF, 0x70, k);
    check(&t, "alpha 128 k", 128, k);
    check(&t, "alpha 128 literal", 0x6C4A41B8u, exp);  /* 108, 74, 65, 184 */
    check(&t, "alpha 128 blended", exp, px[0]);
    check(&t, "alpha 128 all four", 4, (px[0] == exp) + (px[1] == exp) + (px[2] == exp) + (px[3] == exp));
    return report(&t);
}

static int case_clip(void)
{
    tcase t = { "5 clipping at x=-3 and x=width", 1, 0, "", 0, 0 };
    unsigned char buf[ATLAS_LEN];
    nt_atlas a;
    enum { W = 4, H = 3, G = 2 };
    unsigned int px[G + W * H + G];
    unsigned int bg = 0x01020304u, ink = 0xFFFFFFFFu;
    nt_canvas c;
    int i, changed;

    check(&t, "parse", NT_OK, parsed(&a, buf));
    for (i = 0; i < G + W * H + G; i++) px[i] = 0xdeadbeefu;
    nt_canvas_init(&c, px + G, W, H);

    /* x = -3, y = -1: "AB" covers x -3..0, y -1..0; only B's (col 1,row 1) lands on (0,0) */
    nt_fill(&c, bg);
    check(&t, "x=-3 rc", 4, nt_text(&c, &a, -3, -1, "AB", ink, 1));
    check(&t, "x=-3 pixel (0,0) drawn", ink, px[G]);
    for (changed = 0, i = 1; i < W * H; i++) changed += px[G + i] != bg;
    check(&t, "x=-3 other pixels", 0, changed);
    check(&t, "x=-3 guards", 4, (px[0] == 0xdeadbeefu) + (px[1] == 0xdeadbeefu) +
          (px[G + W * H] == 0xdeadbeefu) + (px[G + W * H + 1] == 0xdeadbeefu));

    /* x = width, y = h - 1: entirely right of the canvas; a row-wrap bug would hit row 0 or the tail guards */
    nt_fill(&c, bg);
    check(&t, "x=w rc", 4, nt_text(&c, &a, W, H - 1, "AB", ink, 1));
    for (changed = 0, i = 0; i < W * H; i++) changed += px[G + i] != bg;
    check(&t, "x=w canvas unchanged", 0, changed);
    check(&t, "x=w guards", 4, (px[0] == 0xdeadbeefu) + (px[1] == 0xdeadbeefu) +
          (px[G + W * H] == 0xdeadbeefu) + (px[G + W * H + 1] == 0xdeadbeefu));

    /* bottom-right overhang: x = w-1, y = h-1, scale 2 */
    nt_fill(&c, bg);
    nt_text(&c, &a, W - 1, H - 1, "A", ink, 2);
    for (changed = 0, i = 0; i < W * H; i++) changed += px[G + i] != bg;
    check(&t, "corner one pixel", 1, changed);
    check(&t, "corner guards", 4, (px[0] == 0xdeadbeefu) + (px[1] == 0xdeadbeefu) +
          (px[G + W * H] == 0xdeadbeefu) + (px[G + W * H + 1] == 0xdeadbeefu));
    return report(&t);
}

static int case_out_of_range(void)
{
    tcase t = { "6 out-of-range char still advances", 1, 0, "", 0, 0 };
    unsigned char buf[ATLAS_LEN];
    nt_atlas a;
    unsigned int px[8 * 2];
    unsigned int bg = 0, ink = 0xFFFFFFFFu;
    nt_canvas c;
    int i, changed;

    check(&t, "parse", NT_OK, parsed(&a, buf));
    check(&t, "width \"Z\" scale 1", 2, nt_text_width(&a, "Z", 1));
    check(&t, "width \"Z\" scale 3", 6, nt_text_width(&a, "Z", 3));
    check(&t, "width \"@\" (first-1)", 2, nt_text_width(&a, "@", 1));

    nt_canvas_init(&c, px, 8, 2);
    nt_fill(&c, bg);
    check(&t, "draw \"Z\" rc", 2, nt_text(&c, &a, 0, 0, "Z", ink, 1));
    for (changed = 0, i = 0; i < 16; i++) changed += px[i] != bg;
    check(&t, "\"Z\" draws nothing", 0, changed);

    nt_fill(&c, bg);
    check(&t, "draw \"ZA\" rc", 4, nt_text(&c, &a, 0, 0, "ZA", ink, 1));
    check(&t, "\"ZA\" col 1 empty", bg, px[1]);
    check(&t, "\"ZA\" A at x=2", ink, px[2]);
    check(&t, "\"ZA\" A at x=3", ink, px[3]);
    check(&t, "\"ZA\" col 4 empty", bg, px[4]);
    return report(&t);
}

static int case_scale(void)
{
    tcase t = { "7 scale 2 doubles advance+footprint", 1, 0, "", 0, 0 };
    unsigned char buf[ATLAS_LEN];
    nt_atlas a;
    enum { W = 6, H = 6 };
    unsigned int px[W * H];
    unsigned int bg = 0, ink = 0xFFFFFFFFu;
    nt_canvas c;
    int x, y, inside = 0, outside = 0;

    check(&t, "parse", NT_OK, parsed(&a, buf));
    check(&t, "width \"AB\" scale 1", 4, nt_text_width(&a, "AB", 1));
    check(&t, "width \"AB\" scale 2", 8, nt_text_width(&a, "AB", 2));

    nt_canvas_init(&c, px, W, H);
    nt_fill(&c, bg);
    check(&t, "draw rc", 4, nt_text(&c, &a, 0, 0, "A", ink, 2));
    for (y = 0; y < H; y++)
        for (x = 0; x < W; x++) {
            if (x < 4 && y < 4) inside += px[y * W + x] == ink;
            else outside += px[y * W + x] != bg;
        }
    check(&t, "4x4 footprint drawn", 16, inside);
    check(&t, "nothing outside 4x4", 0, outside);

    /* B at scale 2: source (0,0)=0 becomes a 2x2 empty block, (1,0)=255 a 2x2 ink block */
    nt_fill(&c, bg);
    nt_text(&c, &a, 0, 0, "B", ink, 2);
    check(&t, "B empty quadrant", 4, (px[0] == bg) + (px[1] == bg) + (px[W] == bg) + (px[W + 1] == bg));
    check(&t, "B ink quadrant", 4, (px[2] == ink) + (px[3] == ink) + (px[W + 2] == ink) + (px[W + 3] == ink));
    check(&t, "scale 0 rejected", NT_E_SCALE, nt_text(&c, &a, 0, 0, "A", ink, 0));
    return report(&t);
}

static int case_multi_row(void)
{
    tcase t = { "8 multi-row grid parses and renders", 1, 0, "", 0, 0 };
    unsigned char buf[MULTI_LEN];
    nt_atlas a;
    unsigned int cell[4], wide[8];
    unsigned int bg = 0, ink = 0xFFFFFFFFu;
    nt_canvas c;
    int g, i, bad = 0, matches = 0;

    make_multi_atlas(buf);
    check(&t, "parse", NT_OK, nt_atlas_parse(&a, buf, MULTI_LEN));
    check(&t, "width", 4, a.width);
    check(&t, "height", 4, a.height);
    check(&t, "cell_w", 2, a.cell_w);
    check(&t, "cell_h", 2, a.cell_h);
    check(&t, "count", 4, a.count);
    check(&t, "stride", 4, a.stride);

    /* cells_per_row = width / cell_w = 2, rows = ceil(4 / 2) = 2, 2 * cell_h == height */
    check(&t, "cells_per_row", 2, a.width / a.cell_w);
    check(&t, "rows", 2, (a.count + a.width / a.cell_w - 1) / (a.width / a.cell_w));
    check(&t, "advance \"ABCD\"", 8, nt_text_width(&a, "ABCD", 1));

    /* each glyph drawn alone must match its own cell, wherever that cell sits in the grid */
    nt_canvas_init(&c, cell, 2, 2);
    for (g = 0; g < 4; g++) {
        char s[2];
        s[0] = (char)('A' + g);
        s[1] = 0;
        nt_fill(&c, bg);
        check(&t, "draw one glyph rc", 2, nt_text(&c, &a, 0, 0, s, ink, 1));
        for (i = 0; i < 4; i++)
            bad += multi_ink[g][i] ? (cell[i] != ink) : (cell[i] != bg);
    }
    check(&t, "glyph pixels wrong", 0, bad);

    /* "AC" side by side: A is grid cell (0,0), C is grid cell (1,0) one cell row down */
    nt_canvas_init(&c, wide, 4, 2);
    nt_fill(&c, bg);
    check(&t, "\"AC\" rc", 4, nt_text(&c, &a, 0, 0, "AC", ink, 1));
    for (i = 0; i < 2; i++) {
        matches += wide[i] == (multi_ink[0][i] ? ink : bg);
        matches += wide[4 + i] == (multi_ink[0][2 + i] ? ink : bg);
        matches += wide[2 + i] == (multi_ink[2][i] ? ink : bg);
        matches += wide[6 + i] == (multi_ink[2][2 + i] ? ink : bg);
    }
    check(&t, "\"AC\" pixels matching", 8, matches);

    /* scale 2 magnifies a second-row glyph: D row 0 is [0 255] -> [0 0 255 255] on both rows */
    nt_canvas_init(&c, wide, 4, 2);
    nt_fill(&c, bg);
    check(&t, "draw \"D\" scale 2 rc", 4, nt_text(&c, &a, 0, 0, "D", ink, 2));
    for (matches = 0, i = 0; i < 2; i++) {
        matches += wide[i] == bg;
        matches += wide[2 + i] == ink;
        matches += wide[4 + i] == bg;
        matches += wide[6 + i] == ink;
    }
    check(&t, "scale 2 second-row glyph", 8, matches);

    /* the last grid row may be partially filled: 3 glyphs in a 2-wide, 2-row grid */
    make_multi_atlas(buf); put16(buf, 14, 3);
    check(&t, "3 glyphs in 2 rows", NT_OK, nt_atlas_parse(&a, buf, MULTI_LEN));
    check(&t, "3 glyph count", 3, a.count);
    return report(&t);
}

static int case_multi_row_bounds(void)
{
    tcase t = { "9 multi-row grid bounds rejected", 1, 0, "", 0, 0 };
    unsigned char buf[MULTI_LEN];
    nt_atlas a, hand;
    unsigned int px[4];
    static const unsigned char hand_bits[4] = { 255, 255, 255, 255 };
    nt_canvas c;

    /* 4 px wide / 2 px cells = 2 per row, 4 px tall = 2 rows: 4 glyphs fit, 5 need 3 rows */
    make_multi_atlas(buf); put16(buf, 14, 5);
    check(&t, "5 glyphs, 2 rows only", NT_E_SPAN, nt_atlas_parse(&a, buf, MULTI_LEN));

    /* 3 rows of 2 px cells in a 4 px tall atlas: one row too many */
    make_multi_atlas(buf); put16(buf, 14, 6);
    check(&t, "6 glyphs, 3 rows", NT_E_SPAN, nt_atlas_parse(&a, buf, MULTI_LEN));

    /* cell_w wider than the atlas: not one whole cell fits across */
    make_multi_atlas(buf); put16(buf, 8, 8); put16(buf, 14, 1);
    check(&t, "cell_w > width", NT_E_SPAN, nt_atlas_parse(&a, buf, MULTI_LEN));

    /* cell_h taller than the atlas keeps its own code, ahead of the grid-fit check */
    make_multi_atlas(buf); put16(buf, 10, 6);
    check(&t, "cell_h > height", NT_E_CELL_H, nt_atlas_parse(&a, buf, MULTI_LEN));

    /* a 2x2 atlas holds one 2x2 cell per row, so 4 glyphs need 8 rows of height */
    make_multi_atlas(buf); put16(buf, 4, 2); put16(buf, 6, 2);
    check(&t, "2x2 atlas, 4 glyphs", NT_E_SPAN, nt_atlas_parse(&a, buf, 16 + 2 * 2));

    /* hand-built atlas with an oversized grid: nt_text re-checks it via check_atlas */
    hand.width = 2; hand.height = 2; hand.cell_w = 2; hand.cell_h = 2;
    hand.first = 'A'; hand.count = 4; hand.stride = 2; hand.bits = hand_bits;
    nt_canvas_init(&c, px, 2, 2);
    nt_fill(&c, 0);
    check(&t, "hand-built span", NT_E_SPAN, nt_text(&c, &hand, 0, 0, "A", 0xFFFFFFFFu, 1));
    check(&t, "hand-built span draws nothing", 0, px[0] | px[1] | px[2] | px[3]);
    return report(&t);
}

int main(void)
{
    int pass = 0, total = 9;
    pass += case_parse_valid();
    pass += case_parse_reject();
    pass += case_fill();
    pass += case_blend();
    pass += case_clip();
    pass += case_out_of_range();
    pass += case_scale();
    pass += case_multi_row();
    pass += case_multi_row_bounds();
    printf("%d/%d cases passed\n", pass, total);
    return pass == total ? 0 : 1;
}
