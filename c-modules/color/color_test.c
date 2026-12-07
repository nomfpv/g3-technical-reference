/* color_test.c — host tests for color/color.c. Returns 0 on success, 1 on failure. */
#include <stdio.h>
#include <string.h>
#include "color.h"

#define GUARD   8                /* canary bytes either side of every buffer    */
#define MAXB    512              /* largest payload used: 8x8 RGB888 = 192 B    */
#define CANARY  0xCDu

/* ---- test bookkeeping ------------------------------------------------------------- */

typedef struct {
    const char *name;
    int checks, fails;
    char what[96];
    unsigned long long exp, act;
} tc;

static void tc_begin(tc *t, const char *name)
{
    t->name = name; t->checks = 0; t->fails = 0; t->what[0] = 0; t->exp = 0; t->act = 0;
}

static void chk(tc *t, const char *what, int a, int b, unsigned long long exp,
                unsigned long long act)
{
    t->checks++;
    if (exp == act) return;
    if (t->fails++ == 0) {
        snprintf(t->what, sizeof t->what, "%s(%d,%d)", what, a, b);
        t->exp = exp; t->act = act;
    }
}

static int tc_end(tc *t)
{
    if (t->fails == 0) {
        printf("PASS %-26s expected=%d checks match  actual=%d match\n", t->name, t->checks,
               t->checks);
        return 0;
    }
    printf("FAIL %-26s %s expected=0x%08llX actual=0x%08llX (%d of %d checks failed)\n",
           t->name, t->what, t->exp, t->act, t->fails, t->checks);
    return 1;
}

/* ---- guarded byte buffers --------------------------------------------------------- */

typedef struct { unsigned char b[GUARD + MAXB + GUARD]; } abuf;
typedef struct {
    unsigned char y[GUARD + MAXB + GUARD];
    unsigned char uv[GUARD + MAXB + GUARD];
} nbuf;

static unsigned char *ab_at(abuf *a) { return a->b + GUARD; }
static const unsigned char *ab_cat(const abuf *a) { return a->b + GUARD; }
static unsigned char *nb_y(nbuf *n) { return n->y + GUARD; }
static unsigned char *nb_uv(nbuf *n) { return n->uv + GUARD; }

static void ab_fill(abuf *a, unsigned char v)
{
    int i;
    for (i = 0; i < GUARD + MAXB + GUARD; ++i) a->b[i] = v;
}

static void nb_fill(nbuf *n, unsigned char v)
{
    int i;
    for (i = 0; i < GUARD + MAXB + GUARD; ++i) { n->y[i] = v; n->uv[i] = v; }
}

/* 1 when both guard regions of a still hold CANARY. */
static int ab_guards(const abuf *a)
{
    int i;
    for (i = 0; i < GUARD; ++i)
        if (a->b[i] != CANARY || a->b[GUARD + MAXB + i] != CANARY) return 0;
    return 1;
}

/* 1 when payload bytes [0, n) equal the first n bytes of want. */
static int ab_equals(const abuf *a, const unsigned char *want, int n)
{
    int i;
    for (i = 0; i < n; ++i) if (a->b[GUARD + i] != want[i]) return 0;
    return 1;
}

/* ---- independent reference: the BT.601 formulas exactly as the task states -------- */

static unsigned int ref_y(unsigned int r, unsigned int g, unsigned int b)
{
    return (unsigned int)(((66 * (int)r + 129 * (int)g + 25 * (int)b + 128) >> 8) + 16);
}

static void ref_uv(unsigned int r, unsigned int g, unsigned int b,
                   unsigned int *u, unsigned int *v)
{
    *u = (unsigned int)(((-38 * (int)r - 74 * (int)g + 112 * (int)b + 128) >> 8) + 128);
    *v = (unsigned int)(((112 * (int)r - 94 * (int)g - 18 * (int)b + 128) >> 8) + 128);
}

static unsigned int ref_mean4(unsigned int a, unsigned int b, unsigned int c, unsigned int d)
{
    return (a + b + c + d + 2u) >> 2;
}

/* ---- 1: RGBA8888 -> BGRA8888, exact lane placement -------------------------------- */

static int case1(void)
{
    static const unsigned char rgba[16] = {
        10, 20, 30, 40,   1, 2, 3, 4,   250, 251, 252, 253,   0, 255, 128, 64
    };
    abuf s, d; nt_color_src src; nt_color_dst dst; tc t; int rc, i;
    tc_begin(&t, "1_swap_rb_exact");

    ab_fill(&s, 0); ab_fill(&d, CANARY);
    for (i = 0; i < 16; ++i) ab_at(&s)[i] = rgba[i];
    src.px = ab_cat(&s); src.len = 16; src.stride = 16; src.w = 4; src.h = 1;
    dst.px = ab_at(&d);  dst.len = 16; dst.stride = 16; dst.w = 4; dst.h = 1;

    rc = nt_color_swap_rb(&dst, &src);
    chk(&t, "rc", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);
    for (i = 0; i < 4; ++i) {
        chk(&t, "dst blue", i, 0, rgba[i * 4 + 2], ab_at(&d)[i * 4 + 0]);
        chk(&t, "dst green", i, 1, rgba[i * 4 + 1], ab_at(&d)[i * 4 + 1]);
        chk(&t, "dst red", i, 2, rgba[i * 4 + 0], ab_at(&d)[i * 4 + 2]);
        chk(&t, "dst alpha", i, 3, rgba[i * 4 + 3], ab_at(&d)[i * 4 + 3]);
    }
    chk(&t, "src untouched", 0, 0, 1, (unsigned long long)ab_equals(&s, rgba, 16));
    chk(&t, "guards", 0, 0, 1, (unsigned long long)ab_guards(&d));
    return tc_end(&t);
}

/* ---- 2: stride > width * 4, plus a round trip ------------------------------------- */

static int case2(void)
{
    const unsigned int st = 20u;         /* 3 pixels = 12 B used, 8 B row padding      */
    abuf s, d, back;
    nt_color_src src, dsrc; nt_color_dst dst, bdst;
    unsigned char orig[32];
    tc t; int rc, i, j;
    tc_begin(&t, "2_swap_rb_stride");

    ab_fill(&s, CANARY); ab_fill(&d, CANARY); ab_fill(&back, CANARY);
    for (i = 0; i < 2; ++i)
        for (j = 0; j < 3; ++j) {
            unsigned char *p = ab_at(&s) + (unsigned int)i * st + (unsigned int)j * 4u;
            p[0] = (unsigned char)(10 * i + j);   /* R */
            p[1] = (unsigned char)(100 + i);      /* G */
            p[2] = (unsigned char)(200 + j);      /* B */
            p[3] = (unsigned char)(i + j);        /* A */
        }
    for (i = 0; i < 32; ++i) orig[i] = ab_at(&s)[i];

    src.px = ab_cat(&s); src.len = 32; src.stride = st; src.w = 3; src.h = 2;
    dst.px = ab_at(&d);  dst.len = 32; dst.stride = st; dst.w = 3; dst.h = 2;

    rc = nt_color_swap_rb(&dst, &src);
    chk(&t, "rc", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);
    for (i = 0; i < 2; ++i)
        for (j = 0; j < 3; ++j) {
            unsigned int off = (unsigned int)i * st + (unsigned int)j * 4u;
            chk(&t, "B out", i, j, (unsigned char)(200 + j), ab_at(&d)[off + 0]);
            chk(&t, "G out", i, j, (unsigned char)(100 + i), ab_at(&d)[off + 1]);
            chk(&t, "R out", i, j, (unsigned char)(10 * i + j), ab_at(&d)[off + 2]);
            chk(&t, "A out", i, j, (unsigned char)(i + j), ab_at(&d)[off + 3]);
        }
    /* Row padding is not a pixel: it comes back exactly as it went in. */
    for (i = 0; i < 8; ++i) chk(&t, "pad row0", i, 0, CANARY, ab_at(&d)[12 + i]);
    for (i = 0; i < 8; ++i) chk(&t, "pad row1", i, 1, CANARY, ab_at(&d)[32 + i]);
    chk(&t, "guards", 0, 0, 1, (unsigned long long)ab_guards(&d));

    /* The swap is its own inverse: converting the result back yields the original. */
    dsrc.px = ab_cat(&d); dsrc.len = 32; dsrc.stride = st; dsrc.w = 3; dsrc.h = 2;
    bdst.px = ab_at(&back); bdst.len = 32; bdst.stride = st; bdst.w = 3; bdst.h = 2;
    rc = nt_color_swap_rb(&bdst, &dsrc);
    chk(&t, "rc back", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);
    chk(&t, "round trip", 0, 0, 1, (unsigned long long)ab_equals(&back, orig, 32));
    return tc_end(&t);
}

/* ---- 3: in place conversion ------------------------------------------------------- */

static int case3(void)
{
    abuf a; nt_color_src src; nt_color_dst dst; tc t; int rc, i;
    static const unsigned char want[8] = { 30, 20, 10, 40, 3, 2, 1, 4 };
    tc_begin(&t, "3_swap_rb_inplace");

    ab_fill(&a, CANARY);
    ab_at(&a)[0] = 10; ab_at(&a)[1] = 20; ab_at(&a)[2] = 30; ab_at(&a)[3] = 40;
    ab_at(&a)[4] = 1;  ab_at(&a)[5] = 2;  ab_at(&a)[6] = 3;  ab_at(&a)[7] = 4;

    src.px = ab_cat(&a); src.len = 8; src.stride = 8; src.w = 2; src.h = 1;
    dst.px = ab_at(&a);  dst.len = 8; dst.stride = 8; dst.w = 2; dst.h = 1;

    rc = nt_color_swap_rb(&dst, &src);
    chk(&t, "rc", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);
    for (i = 0; i < 8; ++i) chk(&t, "lane", i, 0, want[i], ab_at(&a)[i]);

    /* Twice is the identity. */
    rc = nt_color_swap_rb(&dst, &src);
    chk(&t, "rc twice", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);
    chk(&t, "inverse", 0, 0, 1,
        (unsigned long long)(ab_at(&a)[0] == 10u && ab_at(&a)[2] == 30u &&
                             ab_at(&a)[4] == 1u && ab_at(&a)[6] == 3u));
    chk(&t, "guards", 0, 0, 1, (unsigned long long)ab_guards(&a));
    return tc_end(&t);
}

/* ---- 4: swap_rb refusals ---------------------------------------------------------- */

static int case4(void)
{
    abuf s, d; nt_color_src src, bads; nt_color_dst dst, badd;
    unsigned char snap[12];
    tc t; int i;
    tc_begin(&t, "4_swap_rb_refusals");

    ab_fill(&s, CANARY);
    for (i = 0; i < 12; ++i) ab_at(&s)[i] = (unsigned char)(i + 1);
    src.px = ab_cat(&s); src.len = 12; src.stride = 12; src.w = 3; src.h = 1;

    ab_fill(&d, CANARY);                      /* guards stay canary; payload is a marker */
    for (i = 0; i < 12; ++i) ab_at(&d)[i] = 0xEE;
    dst.px = ab_at(&d); dst.len = 12; dst.stride = 12; dst.w = 3; dst.h = 1;

    chk(&t, "baseline ok", 0, 0, (unsigned long long)NT_COLOR_OK,
        (unsigned long long)nt_color_swap_rb(&dst, &src));
    /* Snapshot the one legitimate result; every refusal below must leave it alone. */
    for (i = 0; i < 12; ++i) snap[i] = ab_at(&d)[i];

    chk(&t, "null dst", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_swap_rb(NULL, &src));
    chk(&t, "null src", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_swap_rb(&dst, NULL));

    badd = dst; badd.px = NULL;
    chk(&t, "null dst px", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_swap_rb(&badd, &src));
    bads = src; bads.px = NULL;
    chk(&t, "null src px", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_swap_rb(&dst, &bads));

    bads = src; bads.w = 0;
    chk(&t, "zero src w", 0, 0, (unsigned long long)NT_COLOR_E_SIZE,
        (unsigned long long)nt_color_swap_rb(&dst, &bads));
    bads = src; bads.h = 0;
    chk(&t, "zero src h", 0, 0, (unsigned long long)NT_COLOR_E_SIZE,
        (unsigned long long)nt_color_swap_rb(&dst, &bads));
    badd = dst; badd.h = 0;
    chk(&t, "zero dst h", 0, 0, (unsigned long long)NT_COLOR_E_SIZE,
        (unsigned long long)nt_color_swap_rb(&badd, &src));

    badd = dst; badd.w = 2;
    chk(&t, "geom w", 0, 0, (unsigned long long)NT_COLOR_E_GEOM,
        (unsigned long long)nt_color_swap_rb(&badd, &src));
    badd = dst; badd.h = 2;
    chk(&t, "geom h", 0, 0, (unsigned long long)NT_COLOR_E_GEOM,
        (unsigned long long)nt_color_swap_rb(&badd, &src));

    bads = src; bads.stride = 11;               /* 3 pixels need 12 bytes per row */
    chk(&t, "src stride", 0, 0, (unsigned long long)NT_COLOR_E_STRIDE,
        (unsigned long long)nt_color_swap_rb(&dst, &bads));
    badd = dst; badd.stride = 8;
    chk(&t, "dst stride", 0, 0, (unsigned long long)NT_COLOR_E_STRIDE,
        (unsigned long long)nt_color_swap_rb(&badd, &src));

    bads = src; bads.len = 11;
    chk(&t, "src short", 0, 0, (unsigned long long)NT_COLOR_E_SHORT,
        (unsigned long long)nt_color_swap_rb(&dst, &bads));
    badd = dst; badd.len = 11;
    chk(&t, "dst short", 0, 0, (unsigned long long)NT_COLOR_E_SHORT,
        (unsigned long long)nt_color_swap_rb(&badd, &src));

    /* Heights agree, so the stride span is what fails: (h-1)*stride does not fit. */
    bads = src; bads.stride = ~0ull; bads.h = 2;
    badd = dst; badd.h = 2;
    chk(&t, "overflow", 0, 0, (unsigned long long)NT_COLOR_E_OVERFLOW,
        (unsigned long long)nt_color_swap_rb(&badd, &bads));

    /* Same bytes, shifted start: cannot be done in place, so it is refused. */
    badd = dst; badd.px = ab_at(&s) + 4;
    chk(&t, "overlap offset", 0, 0, (unsigned long long)NT_COLOR_E_OVERLAP,
        (unsigned long long)nt_color_swap_rb(&badd, &src));
    /* Aliasing the source exactly but with another stride is unsafe too. */
    badd = dst; badd.px = ab_at(&s); badd.stride = 16;
    chk(&t, "overlap stride", 0, 0, (unsigned long long)NT_COLOR_E_OVERLAP,
        (unsigned long long)nt_color_swap_rb(&badd, &src));

    chk(&t, "dst untouched", 0, 0, 1, (unsigned long long)ab_equals(&d, snap, 12));
    chk(&t, "src untouched", 0, 0, 1,
        (unsigned long long)(ab_at(&s)[0] == 1u && ab_at(&s)[11] == 12u));
    chk(&t, "guards", 0, 0, 1, (unsigned long long)ab_guards(&d));
    return tc_end(&t);
}

/* ---- 5: NV12 exact colour vectors ------------------------------------------------- */

static int case5(void)
{
    /* Six 2x2 blocks across: red, green, blue, black, white, mid grey. */
    static const unsigned int px[6][3] = {
        { 255, 0, 0 }, { 0, 255, 0 }, { 0, 0, 255 },
        { 0, 0, 0 }, { 255, 255, 255 }, { 128, 128, 128 }
    };
    static const unsigned char want_y[12] = {
        82, 82, 144, 144, 41, 41, 16, 16, 235, 235, 126, 126
    };
    static const unsigned char want_uv[12] = {
        90, 240, 54, 34, 240, 110, 128, 128, 128, 128, 128, 128
    };
    abuf s; nbuf n; nt_color_src src; nt_color_nv12 nv; tc t; int rc, i, j, k;
    tc_begin(&t, "5_nv12_colour_vectors");

    ab_fill(&s, 0); nb_fill(&n, CANARY);
    for (i = 0; i < 2; ++i)
        for (j = 0; j < 6; ++j)
            for (k = 0; k < 2; ++k) {
                unsigned char *p = ab_at(&s) + (unsigned int)i * 36u +
                                   (unsigned int)j * 6u + (unsigned int)k * 3u;
                p[0] = (unsigned char)px[j][0];
                p[1] = (unsigned char)px[j][1];
                p[2] = (unsigned char)px[j][2];
            }

    src.px = ab_cat(&s); src.len = 72; src.stride = 36; src.w = 12; src.h = 2;
    nv.y = nb_y(&n); nv.y_len = 24; nv.y_stride = 12;
    nv.uv = nb_uv(&n); nv.uv_len = 12; nv.uv_stride = 12;

    rc = nt_color_rgb_to_nv12(&nv, &src);
    chk(&t, "rc", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);
    for (i = 0; i < 12; ++i) chk(&t, "y row0", i, 0, want_y[i], nb_y(&n)[i]);
    for (i = 0; i < 12; ++i) chk(&t, "y row1", i, 1, want_y[i], nb_y(&n)[12 + i]);
    for (i = 0; i < 12; ++i) chk(&t, "uv", i, 0, want_uv[i], nb_uv(&n)[i]);
    chk(&t, "y beyond", 0, 0, CANARY, nb_y(&n)[24]);
    chk(&t, "uv beyond", 0, 0, CANARY, nb_uv(&n)[12]);
    return tc_end(&t);
}

/* ---- 6: grey ramp ----------------------------------------------------------------- */

static int case6(void)
{
    static const unsigned int step[10] = { 0, 16, 32, 64, 96, 128, 160, 192, 224, 255 };
    abuf s; nbuf n; nt_color_src src; nt_color_nv12 nv; tc t; int rc, i, j, k;
    tc_begin(&t, "6_nv12_grey_ramp");

    ab_fill(&s, 0); nb_fill(&n, CANARY);
    for (i = 0; i < 2; ++i)
        for (j = 0; j < 10; ++j)
            for (k = 0; k < 2; ++k) {
                unsigned char *p = ab_at(&s) + (unsigned int)i * 60u +
                                   (unsigned int)j * 6u + (unsigned int)k * 3u;
                p[0] = p[1] = p[2] = (unsigned char)step[j];
            }

    src.px = ab_cat(&s); src.len = 120; src.stride = 60; src.w = 20; src.h = 2;
    nv.y = nb_y(&n); nv.y_len = 40; nv.y_stride = 20;
    nv.uv = nb_uv(&n); nv.uv_len = 20; nv.uv_stride = 20;

    rc = nt_color_rgb_to_nv12(&nv, &src);
    chk(&t, "rc", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);
    for (j = 0; j < 10; ++j) {
        /* A neutral triple lands exactly on U = V = 128 at every level. */
        chk(&t, "y ramp row0", j, 0, ref_y(step[j], step[j], step[j]), nb_y(&n)[2 * j]);
        chk(&t, "y ramp row1", j, 1, ref_y(step[j], step[j], step[j]), nb_y(&n)[20 + 2 * j]);
        chk(&t, "u neutral", j, 0, 128, nb_uv(&n)[2 * j]);
        chk(&t, "v neutral", j, 1, 128, nb_uv(&n)[2 * j + 1]);
    }
    /* Named endpoints of the limited range. */
    chk(&t, "black y", 0, 0, 16, nb_y(&n)[0]);
    chk(&t, "grey128 y", 0, 0, 126, nb_y(&n)[10]);
    chk(&t, "white y", 0, 0, 235, nb_y(&n)[18]);
    chk(&t, "beyond y", 0, 0, CANARY, nb_y(&n)[40]);
    return tc_end(&t);
}

/* ---- 7: 2x2 chroma subsampling ---------------------------------------------------- */

static int case7(void)
{
    /* Top block: one red pixel and three blue, so its rounded mean (64,0,191) is far
     * from its top-left pixel. Reading one pixel's chroma would give U=90,V=240;
     * the average gives 202,143. Bottom block: four distinct colours, mean (113,113,125). */
    static const unsigned char row0[12] = { 255, 0, 0, 0, 0, 255, 200, 100, 50, 100, 200, 50 };
    static const unsigned char row1[12] = { 0, 0, 255, 0, 0, 255, 50, 100, 200, 100, 50, 200 };
    abuf s; nbuf n; nt_color_src src; nt_color_nv12 nv; tc t; int rc, i;
    tc_begin(&t, "7_nv12_2x2_average");

    ab_fill(&s, 0); nb_fill(&n, CANARY);
    for (i = 0; i < 12; ++i) { ab_at(&s)[i] = row0[i]; ab_at(&s)[12 + i] = row1[i]; }

    src.px = ab_cat(&s); src.len = 24; src.stride = 12; src.w = 4; src.h = 2;
    nv.y = nb_y(&n); nv.y_len = 8; nv.y_stride = 4;
    nv.uv = nb_uv(&n); nv.uv_len = 4; nv.uv_stride = 4;

    rc = nt_color_rgb_to_nv12(&nv, &src);
    chk(&t, "rc", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);

    /* Luma stays per pixel: four different values inside a single chroma block. */
    chk(&t, "y a00", 0, 0, 82, nb_y(&n)[0]);
    chk(&t, "y a01", 0, 1, 41, nb_y(&n)[1]);
    chk(&t, "y a10", 1, 0, 41, nb_y(&n)[4]);
    chk(&t, "y a11", 1, 1, 41, nb_y(&n)[5]);
    chk(&t, "y b00", 0, 0, 123, nb_y(&n)[2]);
    chk(&t, "y b01", 0, 1, 147, nb_y(&n)[3]);
    chk(&t, "y b10", 1, 0, 99, nb_y(&n)[6]);
    chk(&t, "y b11", 1, 1, 87, nb_y(&n)[7]);

    chk(&t, "u blockA", 0, 0, 202, nb_uv(&n)[0]);
    chk(&t, "v blockA", 0, 1, 143, nb_uv(&n)[1]);
    chk(&t, "u blockB", 1, 0, 133, nb_uv(&n)[2]);
    chk(&t, "v blockB", 1, 1, 127, nb_uv(&n)[3]);

    /* The mean itself, so a change to the rounding rule cannot pass unnoticed. */
    chk(&t, "mean r", 0, 0, 64, ref_mean4(255, 0, 0, 0));
    chk(&t, "mean b", 0, 0, 191, ref_mean4(0, 255, 255, 255));
    chk(&t, "mean half up", 0, 0, 1, ref_mean4(0, 0, 0, 2));
    chk(&t, "mean max", 0, 0, 255, ref_mean4(255, 255, 255, 255));
    return tc_end(&t);
}

/* ---- 8: NV12 refusals ------------------------------------------------------------- */

static int case8(void)
{
    abuf s; nbuf n; nt_color_src src, bads; nt_color_nv12 nv, badn;
    unsigned char snap_y[16], snap_uv[8];
    tc t; int i;
    tc_begin(&t, "8_nv12_refusals");

    ab_fill(&s, 0); nb_fill(&n, 0xEE);
    for (i = 0; i < 48; ++i) ab_at(&s)[i] = (unsigned char)i;
    src.px = ab_cat(&s); src.len = 48; src.stride = 12; src.w = 4; src.h = 4;
    nv.y = nb_y(&n); nv.y_len = 16; nv.y_stride = 4;
    nv.uv = nb_uv(&n); nv.uv_len = 8; nv.uv_stride = 4;

    chk(&t, "baseline ok", 0, 0, (unsigned long long)NT_COLOR_OK,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &src));
    for (i = 0; i < 16; ++i) snap_y[i] = nb_y(&n)[i];
    for (i = 0; i < 8; ++i) snap_uv[i] = nb_uv(&n)[i];

    chk(&t, "null dst", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_rgb_to_nv12(NULL, &src));
    chk(&t, "null src", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, NULL));
    badn = nv; badn.y = NULL;
    chk(&t, "null y", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_rgb_to_nv12(&badn, &src));
    badn = nv; badn.uv = NULL;
    chk(&t, "null uv", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_rgb_to_nv12(&badn, &src));
    bads = src; bads.px = NULL;
    chk(&t, "null src px", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));

    bads = src; bads.w = 0;
    chk(&t, "zero w", 0, 0, (unsigned long long)NT_COLOR_E_SIZE,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));
    bads = src; bads.h = 0;
    chk(&t, "zero h", 0, 0, (unsigned long long)NT_COLOR_E_SIZE,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));

    /* Odd dimensions: refused with their own code, never truncated to an even size. */
    bads = src; bads.w = 3;
    chk(&t, "odd w", 0, 0, (unsigned long long)NT_COLOR_E_ODD,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));
    bads = src; bads.h = 3;
    chk(&t, "odd h", 0, 0, (unsigned long long)NT_COLOR_E_ODD,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));
    bads = src; bads.w = 1; bads.h = 1;
    chk(&t, "1x1 is odd", 0, 0, (unsigned long long)NT_COLOR_E_ODD,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));
    bads = src; bads.w = 5; bads.h = 8;
    chk(&t, "odd w 5x8", 0, 0, (unsigned long long)NT_COLOR_E_ODD,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));
    /* The odd-width refusal outranks the stride complaint: no truncation is attempted. */
    bads = src; bads.w = 5; bads.stride = 3;
    chk(&t, "odd before stride", 0, 0, (unsigned long long)NT_COLOR_E_ODD,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));

    bads = src; bads.stride = 11;                /* 4 pixels need 12 bytes per row */
    chk(&t, "src stride", 0, 0, (unsigned long long)NT_COLOR_E_STRIDE,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));
    bads = src; bads.len = 47;
    chk(&t, "src short", 0, 0, (unsigned long long)NT_COLOR_E_SHORT,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));
    bads = src; bads.stride = ~0ull;
    chk(&t, "src overflow", 0, 0, (unsigned long long)NT_COLOR_E_OVERFLOW,
        (unsigned long long)nt_color_rgb_to_nv12(&nv, &bads));

    badn = nv; badn.y_stride = 3;                /* a luma row is 4 bytes */
    chk(&t, "y stride", 0, 0, (unsigned long long)NT_COLOR_E_STRIDE,
        (unsigned long long)nt_color_rgb_to_nv12(&badn, &src));
    badn = nv; badn.uv_stride = 3;
    chk(&t, "uv stride", 0, 0, (unsigned long long)NT_COLOR_E_STRIDE,
        (unsigned long long)nt_color_rgb_to_nv12(&badn, &src));
    badn = nv; badn.y_len = 15;
    chk(&t, "y short", 0, 0, (unsigned long long)NT_COLOR_E_SHORT,
        (unsigned long long)nt_color_rgb_to_nv12(&badn, &src));
    badn = nv; badn.uv_len = 7;
    chk(&t, "uv short", 0, 0, (unsigned long long)NT_COLOR_E_SHORT,
        (unsigned long long)nt_color_rgb_to_nv12(&badn, &src));
    badn = nv; badn.y_stride = ~0ull;
    chk(&t, "y overflow", 0, 0, (unsigned long long)NT_COLOR_E_OVERFLOW,
        (unsigned long long)nt_color_rgb_to_nv12(&badn, &src));

    /* The two output planes must not share memory. */
    badn = nv; badn.uv = nb_y(&n) + 8;
    chk(&t, "planes overlap", 0, 0, (unsigned long long)NT_COLOR_E_OVERLAP,
        (unsigned long long)nt_color_rgb_to_nv12(&badn, &src));
    /* Nor may an output plane sit on top of the pixels still being read. */
    badn = nv; badn.y = ab_at(&s) + 24;
    chk(&t, "y over src", 0, 0, (unsigned long long)NT_COLOR_E_OVERLAP,
        (unsigned long long)nt_color_rgb_to_nv12(&badn, &src));
    badn = nv; badn.uv = ab_at(&s) + 40;
    chk(&t, "uv over src", 0, 0, (unsigned long long)NT_COLOR_E_OVERLAP,
        (unsigned long long)nt_color_rgb_to_nv12(&badn, &src));

    /* No refusal wrote anything: both planes still hold the baseline result. */
    chk(&t, "y untouched", 0, 0, 1,
        (unsigned long long)(nb_y(&n)[0] == snap_y[0] && nb_y(&n)[15] == snap_y[15]));
    chk(&t, "uv untouched", 0, 0, 1,
        (unsigned long long)(nb_uv(&n)[0] == snap_uv[0] && nb_uv(&n)[7] == snap_uv[7]));
    chk(&t, "beyond y", 0, 0, 0xEE, nb_y(&n)[16]);
    return tc_end(&t);
}

/* ---- 9: NV12 with both plane strides larger than the width ------------------------ */

static int case9(void)
{
    abuf s; nbuf n; nt_color_src src; nt_color_nv12 nv; tc t; int rc, i, j;
    tc_begin(&t, "9_nv12_stride");

    ab_fill(&s, 0); nb_fill(&n, CANARY);
    /* 4x2 of pure red, RGB stride 16 (12 used, 4 bytes of row padding). */
    for (i = 0; i < 2; ++i)
        for (j = 0; j < 4; ++j) {
            unsigned char *p = ab_at(&s) + (unsigned int)i * 16u + (unsigned int)j * 3u;
            p[0] = 255; p[1] = 0; p[2] = 0;
        }

    src.px = ab_cat(&s); src.len = 32; src.stride = 16; src.w = 4; src.h = 2;
    nv.y = nb_y(&n); nv.y_len = 11; nv.y_stride = 7;      /* 4 used, 3 bytes padding */
    nv.uv = nb_uv(&n); nv.uv_len = 10; nv.uv_stride = 6;  /* 4 used, 2 bytes padding */

    rc = nt_color_rgb_to_nv12(&nv, &src);
    chk(&t, "rc", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);

    for (i = 0; i < 4; ++i) chk(&t, "y row0", i, 0, 82, nb_y(&n)[i]);
    for (i = 0; i < 3; ++i) chk(&t, "y pad0", i, 0, CANARY, nb_y(&n)[4 + i]);
    for (i = 0; i < 4; ++i) chk(&t, "y row1", i, 1, 82, nb_y(&n)[7 + i]);
    for (i = 0; i < 3; ++i) chk(&t, "y pad1", i, 1, CANARY, nb_y(&n)[11 + i]);

    chk(&t, "u0", 0, 0, 90, nb_uv(&n)[0]);
    chk(&t, "v0", 0, 1, 240, nb_uv(&n)[1]);
    chk(&t, "u1", 1, 0, 90, nb_uv(&n)[2]);
    chk(&t, "v1", 1, 1, 240, nb_uv(&n)[3]);
    for (i = 0; i < 2; ++i) chk(&t, "uv pad", i, 0, CANARY, nb_uv(&n)[4 + i]);
    chk(&t, "beyond y", 0, 0, CANARY, nb_y(&n)[14]);
    chk(&t, "beyond uv", 0, 0, CANARY, nb_uv(&n)[12]);
    return tc_end(&t);
}

/* ---- 10: agreement with the literal specification over a wide sweep --------------- */

static int case10(void)
{
    static const unsigned int vals[16] = {
        0, 17, 34, 51, 68, 85, 102, 119, 136, 153, 170, 187, 204, 221, 238, 255
    };
    abuf s; nbuf n; nt_color_src src; nt_color_nv12 nv; tc t;
    unsigned int r, g, b, u, v;
    int rc, lo_y = 255, hi_y = 0, lo_c = 255, hi_c = 0;
    tc_begin(&t, "10_nv12_spec_sweep");

    ab_fill(&s, CANARY); nb_fill(&n, 0x77);
    src.px = ab_cat(&s); src.len = 12; src.stride = 6; src.w = 2; src.h = 2;
    nv.y = nb_y(&n); nv.y_len = 4; nv.y_stride = 2;
    nv.uv = nb_uv(&n); nv.uv_len = 4; nv.uv_stride = 2;

    /* Every combination of 16 sampled channel levels, as a uniform 2x2 block. */
    for (r = 0; r < 16u; ++r)
        for (g = 0; g < 16u; ++g)
            for (b = 0; b < 16u; ++b) {
                unsigned int i;
                for (i = 0; i < 4u; ++i) {
                    ab_at(&s)[i * 3u + 0u] = (unsigned char)vals[r];
                    ab_at(&s)[i * 3u + 1u] = (unsigned char)vals[g];
                    ab_at(&s)[i * 3u + 2u] = (unsigned char)vals[b];
                }
                nb_fill(&n, 0x77);
                rc = nt_color_rgb_to_nv12(&nv, &src);
                if (rc != NT_COLOR_OK) { chk(&t, "rc", (int)r, (int)g, 0, 1); continue; }
                for (i = 0; i < 4u; ++i)
                    chk(&t, "y sweep", (int)i, (int)r,
                        ref_y(vals[r], vals[g], vals[b]), nb_y(&n)[i]);
                ref_uv(vals[r], vals[g], vals[b], &u, &v);
                chk(&t, "u sweep", (int)b, (int)g, u, nb_uv(&n)[0]);
                chk(&t, "v sweep", (int)b, (int)g, v, nb_uv(&n)[1]);
                if ((int)nb_y(&n)[0] < lo_y) lo_y = nb_y(&n)[0];
                if ((int)nb_y(&n)[0] > hi_y) hi_y = nb_y(&n)[0];
                if ((int)nb_uv(&n)[0] < lo_c) lo_c = nb_uv(&n)[0];
                if ((int)nb_uv(&n)[0] > hi_c) hi_c = nb_uv(&n)[0];
            }

    /* Limited range: luma never leaves [16, 235], chroma never leaves [16, 240]. */
    chk(&t, "y >= 16", 0, 0, 1, (unsigned long long)(lo_y >= 16));
    chk(&t, "y <= 235", 0, 0, 1, (unsigned long long)(hi_y <= 235));
    chk(&t, "c >= 16", 0, 0, 1, (unsigned long long)(lo_c >= 16));
    chk(&t, "c <= 240", 0, 0, 1, (unsigned long long)(hi_c <= 240));

    /* A mixed 8x8 image: the four pixels of every block disagree, so the block-mean
     * path is compared against the reference mean for all 16 blocks. */
    {
        int x, y;
        src.len = 192; src.stride = 24; src.w = 8; src.h = 8;
        nv.y_len = 64; nv.y_stride = 8;
        nv.uv_len = 32; nv.uv_stride = 8;
        for (y = 0; y < 8; ++y)
            for (x = 0; x < 8; ++x) {
                unsigned char *p = ab_at(&s) + (unsigned int)y * 24u + (unsigned int)x * 3u;
                p[0] = (unsigned char)((x * 37 + y * 11) & 0xFF);
                p[1] = (unsigned char)((x * 5 + y * 61 + 7) & 0xFF);
                p[2] = (unsigned char)((x * 89 + y * 3 + 128) & 0xFF);
            }
        nb_fill(&n, 0x77);
        rc = nt_color_rgb_to_nv12(&nv, &src);
        chk(&t, "mixed rc", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);
        for (y = 0; y < 8; ++y)
            for (x = 0; x < 8; ++x) {
                const unsigned char *p = ab_cat(&s) + (unsigned int)y * 24u +
                                         (unsigned int)x * 3u;
                chk(&t, "mixed y", x, y, ref_y(p[0], p[1], p[2]), nb_y(&n)[y * 8 + x]);
            }
        for (y = 0; y < 4; ++y)
            for (x = 0; x < 4; ++x) {
                const unsigned char *p00 = ab_cat(&s) + (unsigned int)(2 * y) * 24u +
                                           (unsigned int)(2 * x) * 3u;
                const unsigned char *p01 = p00 + 3;
                const unsigned char *p10 = p00 + 24;
                const unsigned char *p11 = p10 + 3;
                ref_uv(ref_mean4(p00[0], p01[0], p10[0], p11[0]),
                       ref_mean4(p00[1], p01[1], p10[1], p11[1]),
                       ref_mean4(p00[2], p01[2], p10[2], p11[2]), &u, &v);
                chk(&t, "mixed u", x, y, u, nb_uv(&n)[y * 8 + 2 * x]);
                chk(&t, "mixed v", x, y, v, nb_uv(&n)[y * 8 + 2 * x + 1]);
            }
        chk(&t, "mixed beyond", 0, 0, 1,
            (unsigned long long)(nb_y(&n)[64] == 0x77 && nb_uv(&n)[32] == 0x77));
        chk(&t, "mixed guards", 0, 0, 1, (unsigned long long)ab_guards(&s));
    }
    return tc_end(&t);
}

/* ---- 11: canvas word order (A,B,G,R) -> sink (B,G,R,A), exact bytes ------------------ */

static int case11(void)
{
    /* 2x2 canvas pixels with 4 bytes of row padding, written in nt_canvas memory order:
     * byte 0 = A, 1 = B, 2 = G, 3 = R. Distinct values per lane so a wrong rotation shows. */
    const unsigned int st = 16u;              /* 2 pixels = 8 B used, 8 B padding per row */
    abuf s, d, inplace;
    nt_color_src src;
    nt_color_dst dst, idst;
    tc t;
    int rc, i, j;

    tc_begin(&t, "11_canvas_to_bgra_exact");

    ab_fill(&s, CANARY); ab_fill(&d, CANARY); ab_fill(&inplace, CANARY);
    for (i = 0; i < 2; ++i)
        for (j = 0; j < 2; ++j) {
            unsigned char *p = ab_at(&s) + (unsigned int)i * st + (unsigned int)j * 4u;
            unsigned char base = (unsigned char)(0x0A + 10 * (i * 2 + j));
            p[0] = base;          /* A (canvas byte 0) */
            p[1] = (unsigned char)(base + 1);   /* B */
            p[2] = (unsigned char)(base + 2);   /* G */
            p[3] = (unsigned char)(base + 3);   /* R */
            memcpy(ab_at(&inplace) + (unsigned int)i * st + (unsigned int)j * 4u, p, 4);
        }

    src.px = ab_cat(&s); src.len = 32; src.stride = st; src.w = 2; src.h = 2;
    dst.px = ab_at(&d);  dst.len = 32; dst.stride = st; dst.w = 2; dst.h = 2;

    rc = nt_color_canvas_to_bgra(&dst, &src);
    chk(&t, "rc", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);
    for (i = 0; i < 2; ++i)
        for (j = 0; j < 2; ++j) {
            unsigned int off = (unsigned int)i * st + (unsigned int)j * 4u;
            unsigned char base = (unsigned char)(0x0A + 10 * (i * 2 + j));
            chk(&t, "sink B", i, j, (unsigned char)(base + 1), ab_at(&d)[off + 0]);
            chk(&t, "sink G", i, j, (unsigned char)(base + 2), ab_at(&d)[off + 1]);
            chk(&t, "sink R", i, j, (unsigned char)(base + 3), ab_at(&d)[off + 2]);
            chk(&t, "sink A", i, j, base, ab_at(&d)[off + 3]);
            /* Row padding must not be written. */
            chk(&t, "pad 8", i, j, CANARY, ab_at(&d)[(unsigned int)i * st + 8u]);
            chk(&t, "pad 15", i, j, CANARY, ab_at(&d)[(unsigned int)i * st + 15u]);
        }
    chk(&t, "src untouched", 0, 0, 1, (unsigned long long)(ab_at(&s)[0] == 0x0Au));
    chk(&t, "guards", 0, 0, 1, (unsigned long long)ab_guards(&d));

    /* In place: same buffer, same stride. */
    idst.px = ab_at(&inplace); idst.len = 32; idst.stride = st; idst.w = 2; idst.h = 2;
    {
        nt_color_src isrc;
        isrc.px = ab_cat(&inplace); isrc.len = 32; isrc.stride = st; isrc.w = 2; isrc.h = 2;
        rc = nt_color_canvas_to_bgra(&idst, &isrc);
    }
    chk(&t, "inplace rc", 0, 0, (unsigned long long)NT_COLOR_OK, (unsigned long long)rc);
    for (i = 0; i < 2; ++i)
        for (j = 0; j < 2; ++j) {
            unsigned int off = (unsigned int)i * st + (unsigned int)j * 4u;
            unsigned char base = (unsigned char)(0x0A + 10 * (i * 2 + j));
            chk(&t, "ip B", i, j, (unsigned char)(base + 1), ab_at(&inplace)[off + 0]);
            chk(&t, "ip G", i, j, (unsigned char)(base + 2), ab_at(&inplace)[off + 1]);
            chk(&t, "ip R", i, j, (unsigned char)(base + 3), ab_at(&inplace)[off + 2]);
            chk(&t, "ip A", i, j, base, ab_at(&inplace)[off + 3]);
        }
    chk(&t, "inplace guards", 0, 0, 1, (unsigned long long)ab_guards(&inplace));

    /* The trap this entry point exists to close: swap_rb alone on a canvas is NOT the sink
     * order. Same input, same buffer, wrong result -- asserted, so it stays documented. */
    {
        abuf trap; nt_color_src tsrc; nt_color_dst tdst;
        ab_fill(&trap, CANARY);
        memcpy(ab_at(&trap), ab_cat(&s), 32);
        tsrc.px = ab_cat(&trap); tsrc.len = 32; tsrc.stride = st; tsrc.w = 2; tsrc.h = 2;
        tdst.px = ab_at(&trap);  tdst.len = 32; tdst.stride = st; tdst.w = 2; tdst.h = 2;
        chk(&t, "trap rc", 0, 0, (unsigned long long)NT_COLOR_OK,
            (unsigned long long)nt_color_swap_rb(&tdst, &tsrc));
        /* canvas 0A 0B 0C 0D -> swap -> 0C 0B 0A 0D (G,B,A,R), the sink wants 0B 0C 0D 0A */
        chk(&t, "trap byte0", 0, 0, 0x0Cu, ab_at(&trap)[0]);
        chk(&t, "trap differs from sink", 0, 0, 1,
            (unsigned long long)(ab_at(&trap)[0] != ab_at(&d)[0]));
    }
    return tc_end(&t);
}

/* ---- 12: canvas_to_bgra refusals -------------------------------------------------- */

static int case12(void)
{
    abuf s, d; nt_color_src src, bads; nt_color_dst dst, badd;
    unsigned char snap[12];
    tc t; int i;
    tc_begin(&t, "12_canvas_to_bgra_refusals");

    ab_fill(&s, CANARY);
    for (i = 0; i < 12; ++i) ab_at(&s)[i] = (unsigned char)(i + 1);
    src.px = ab_cat(&s); src.len = 12; src.stride = 12; src.w = 3; src.h = 1;

    ab_fill(&d, CANARY);
    for (i = 0; i < 12; ++i) ab_at(&d)[i] = 0xEE;
    dst.px = ab_at(&d); dst.len = 12; dst.stride = 12; dst.w = 3; dst.h = 1;

    chk(&t, "baseline ok", 0, 0, (unsigned long long)NT_COLOR_OK,
        (unsigned long long)nt_color_canvas_to_bgra(&dst, &src));
    for (i = 0; i < 12; ++i) snap[i] = ab_at(&d)[i];

    chk(&t, "null dst", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_canvas_to_bgra(NULL, &src));
    chk(&t, "null src", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_canvas_to_bgra(&dst, NULL));

    badd = dst; badd.px = NULL;
    chk(&t, "null dst px", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_canvas_to_bgra(&badd, &src));
    bads = src; bads.px = NULL;
    chk(&t, "null src px", 0, 0, (unsigned long long)NT_COLOR_E_NULL,
        (unsigned long long)nt_color_canvas_to_bgra(&dst, &bads));

    bads = src; bads.w = 0;
    chk(&t, "zero src w", 0, 0, (unsigned long long)NT_COLOR_E_SIZE,
        (unsigned long long)nt_color_canvas_to_bgra(&dst, &bads));
    bads = src; bads.h = 0;
    chk(&t, "zero src h", 0, 0, (unsigned long long)NT_COLOR_E_SIZE,
        (unsigned long long)nt_color_canvas_to_bgra(&dst, &bads));
    badd = dst; badd.h = 0;
    chk(&t, "zero dst h", 0, 0, (unsigned long long)NT_COLOR_E_SIZE,
        (unsigned long long)nt_color_canvas_to_bgra(&badd, &src));

    badd = dst; badd.w = 2;
    chk(&t, "geom w", 0, 0, (unsigned long long)NT_COLOR_E_GEOM,
        (unsigned long long)nt_color_canvas_to_bgra(&badd, &src));
    badd = dst; badd.h = 2;
    chk(&t, "geom h", 0, 0, (unsigned long long)NT_COLOR_E_GEOM,
        (unsigned long long)nt_color_canvas_to_bgra(&badd, &src));

    bads = src; bads.stride = 11;               /* 3 pixels need 12 bytes per row */
    chk(&t, "src stride", 0, 0, (unsigned long long)NT_COLOR_E_STRIDE,
        (unsigned long long)nt_color_canvas_to_bgra(&dst, &bads));
    badd = dst; badd.stride = 8;
    chk(&t, "dst stride", 0, 0, (unsigned long long)NT_COLOR_E_STRIDE,
        (unsigned long long)nt_color_canvas_to_bgra(&badd, &src));

    bads = src; bads.len = 11;
    chk(&t, "src short", 0, 0, (unsigned long long)NT_COLOR_E_SHORT,
        (unsigned long long)nt_color_canvas_to_bgra(&dst, &bads));
    badd = dst; badd.len = 11;
    chk(&t, "dst short", 0, 0, (unsigned long long)NT_COLOR_E_SHORT,
        (unsigned long long)nt_color_canvas_to_bgra(&badd, &src));

    bads = src; bads.stride = ~0ull; bads.h = 2;
    badd = dst; badd.h = 2;
    chk(&t, "overflow", 0, 0, (unsigned long long)NT_COLOR_E_OVERFLOW,
        (unsigned long long)nt_color_canvas_to_bgra(&badd, &bads));

    badd = dst; badd.px = ab_at(&s) + 4;
    chk(&t, "overlap offset", 0, 0, (unsigned long long)NT_COLOR_E_OVERLAP,
        (unsigned long long)nt_color_canvas_to_bgra(&badd, &src));
    badd = dst; badd.px = ab_at(&s); badd.stride = 16;
    chk(&t, "overlap stride", 0, 0, (unsigned long long)NT_COLOR_E_OVERLAP,
        (unsigned long long)nt_color_canvas_to_bgra(&badd, &src));

    chk(&t, "dst untouched", 0, 0, 1, (unsigned long long)ab_equals(&d, snap, 12));
    chk(&t, "src untouched", 0, 0, 1,
        (unsigned long long)(ab_at(&s)[0] == 1u && ab_at(&s)[11] == 12u));
    chk(&t, "guards", 0, 0, 1, (unsigned long long)ab_guards(&d));
    return tc_end(&t);
}

int main(void)
{
    int fails = 0;
    fails += case1();
    fails += case2();
    fails += case3();
    fails += case4();
    fails += case5();
    fails += case6();
    fails += case7();
    fails += case8();
    fails += case9();
    fails += case10();
    fails += case11();
    fails += case12();
    printf("%s: %d of 12 cases failed\n", fails ? "FAIL" : "PASS", fails);
    return fails ? 1 : 0;
}
