/* compositor_test.c — host tests for pip/compositor.c. Returns 0 on success, 1 on failure. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "compositor.h"

#define GUARD   16
#define MAXPX   256              /* largest canvas used: 16 x 16 */
#define CANARY  0xDEADBEEFu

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

static void chk(tc *t, const char *what, int a, int b, unsigned long long exp, unsigned long long act)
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
        printf("PASS %-26s expected=%d checks match  actual=%d match\n", t->name, t->checks, t->checks);
        return 0;
    }
    printf("FAIL %-26s %s expected=0x%08llX actual=0x%08llX (%d of %d checks failed)\n",
           t->name, t->what, t->exp, t->act, t->fails, t->checks);
    return 1;
}

/* ---- canvas with guard words on both sides ---------------------------------------- */

typedef struct {
    unsigned int buf[GUARD + MAXPX + GUARD];
    nt_img img;
} canvas;

static unsigned int pat(unsigned int i) { return 0xC3000000u ^ (i * 2654435761u); }

static void cv_init(canvas *c, unsigned int w, unsigned int h)
{
    unsigned int i;
    for (i = 0; i < GUARD + MAXPX + GUARD; ++i) c->buf[i] = CANARY;
    c->img.w = w; c->img.h = h; c->img.px = c->buf + GUARD;
    for (i = 0; i < w * h; ++i) c->img.px[i] = pat(i);
}

static unsigned int cv_at(const canvas *c, int x, int y) { return c->img.px[y * (int)c->img.w + x]; }

/* Every pixel outside [rx0,rx1) x [ry0,ry1) must still hold the pattern; guards intact. */
static void chk_untouched_outside(tc *t, const canvas *c, long long rx0, long long ry0,
                                  long long rx1, long long ry1)
{
    int x, y, i;
    for (y = 0; y < (int)c->img.h; ++y)
        for (x = 0; x < (int)c->img.w; ++x) {
            if (x >= rx0 && x < rx1 && y >= ry0 && y < ry1) continue;
            chk(t, "untouched", x, y, pat((unsigned int)(y * (int)c->img.w + x)), cv_at(c, x, y));
        }
    for (i = 0; i < GUARD; ++i) chk(t, "guard_lo", i, 0, CANARY, c->buf[i]);
    for (i = GUARD + (int)(c->img.w * c->img.h); i < GUARD + MAXPX + GUARD; ++i)
        chk(t, "guard_hi", i, 0, CANARY, c->buf[i]);
}

static void chk_identical(tc *t, const canvas *c) { chk_untouched_outside(t, c, 0, 0, 0, 0); }

/* ---- sources ------------------------------------------------------------------------ */

static unsigned int g_solid[16], g_grad[16], g_check[4], g_white[1], g_green[4];
static nt_img src_solid  = { 4, 4, g_solid };   /* 4x4 0xFF3366CC              */
static nt_img src_grad   = { 4, 4, g_grad };    /* 4x4, px(x,y)=0xFF00yy0x     */
static nt_img src_check  = { 2, 2, g_check };   /* 2x2 white/black checker     */
static nt_img src_green  = { 2, 2, g_green };   /* 2x2 0xFF00FF00              */
static nt_img src_white  = { 1, 1, g_white };

#define SOLID   0xFF3366CCu
#define WHITE   0xFFFFFFFFu
#define BLACK   0xFF000000u
#define RED     0xFFFF0000u

static unsigned int grad(int x, int y) { return 0xFF000000u | ((unsigned int)y << 8) | (unsigned int)x; }

static void make_sources(void)
{
    int i;
    for (i = 0; i < 16; ++i) { g_solid[i] = SOLID; g_grad[i] = grad(i % 4, i / 4); }
    g_check[0] = WHITE; g_check[1] = BLACK;   /* row 0: A B */
    g_check[2] = BLACK; g_check[3] = WHITE;   /* row 1: B A */
    g_white[0] = WHITE;
    for (i = 0; i < 4; ++i) g_green[i] = 0xFF00FF00u;
}

static nt_pip mk(int x, int y, unsigned int w, unsigned int h, unsigned int b, unsigned int op, nt_scale m)
{
    nt_pip p;
    p.x = x; p.y = y; p.w = w; p.h = h; p.border = b; p.border_rgba = RED; p.opacity = op; p.mode = m;
    return p;
}

/* ---- cases -------------------------------------------------------------------------- */

static int case1(void)
{
    tc t; canvas c; nt_pip p = mk(2, 2, 4, 4, 0, 255, NT_SCALE_NEAREST); int x, y;
    tc_begin(&t, "1_nearest_solid_inset");
    cv_init(&c, 8, 8);
    chk(&t, "ret", 0, 0, 0, (unsigned long long)nt_pip_place(&c.img, &src_solid, &p));
    for (y = 2; y < 6; ++y) for (x = 2; x < 6; ++x) chk(&t, "inset", x, y, SOLID, cv_at(&c, x, y));
    chk_untouched_outside(&t, &c, 2, 2, 6, 6);
    return tc_end(&t);
}

static int case2(void)
{
    tc t; canvas c; nt_pip p = mk(0, 0, 4, 4, 0, 255, NT_SCALE_BILINEAR);
    unsigned long long sum;
    tc_begin(&t, "2_bilinear_checker_2to4");
    cv_init(&c, 4, 4);
    chk(&t, "ret", 0, 0, 0, (unsigned long long)nt_pip_place(&c.img, &src_check, &p));
    /* Corners map exactly onto source corners: pure colours. */
    chk(&t, "corner", 0, 0, WHITE, cv_at(&c, 0, 0));
    chk(&t, "corner", 3, 0, BLACK, cv_at(&c, 3, 0));
    chk(&t, "corner", 0, 3, BLACK, cv_at(&c, 0, 3));
    chk(&t, "corner", 3, 3, WHITE, cv_at(&c, 3, 3));
    /* Interior positions: dst 1 -> 1*(2-1)/(4-1) = 1/3 -> frac (256+1)/3 = 85;
     *                     dst 2 -> 2/3           -> frac (512+1)/3 = 171 (= 256-85).
     * Per RGB lane, A=255 (white), B=0 (black); alpha lane is 255 everywhere and stays 255.
     * (1,1): fx=fy=85
     *   top = 255*(256-85) + 0*85   = 43605
     *   bot = 0*(256-85)   + 255*85 = 21675
     *   v   = 43605*171 + 21675*85  = 9298830;  (9298830 + 32768) >> 16 = 142 = 0x8E
     * (2,1): fx=171, fy=85
     *   top = 255*85 + 0*171 = 21675;  bot = 0*85 + 255*171 = 43605
     *   v   = 21675*171 + 43605*85 = 7412850;   (7412850 + 32768) >> 16 = 113 = 0x71
     * (2,2) mirrors (1,1) -> 142, (1,2) mirrors (2,1) -> 113.
     * Interior average per lane: (142 + 113 + 113 + 142) / 4 = 510 / 4 = 127.5 = (255 + 0) / 2. */
    chk(&t, "interior", 1, 1, 0xFF8E8E8Eu, cv_at(&c, 1, 1));
    chk(&t, "interior", 2, 2, 0xFF8E8E8Eu, cv_at(&c, 2, 2));
    chk(&t, "interior", 2, 1, 0xFF717171u, cv_at(&c, 2, 1));
    chk(&t, "interior", 1, 2, 0xFF717171u, cv_at(&c, 1, 2));
    sum = (cv_at(&c, 1, 1) & 0xFFu) + (cv_at(&c, 2, 1) & 0xFFu) + (cv_at(&c, 1, 2) & 0xFFu) + (cv_at(&c, 2, 2) & 0xFFu);
    chk(&t, "interior_sum_eq_4x_avg", 0, 0, 2u * (255u + 0u), sum);
    return tc_end(&t);
}

static int case3(void)
{
    tc t; canvas c; nt_pip p; int x, y;
    tc_begin(&t, "3_opacity_0_and_255");
    cv_init(&c, 8, 8);
    p = mk(1, 1, 4, 4, 0, 0, NT_SCALE_NEAREST);
    chk(&t, "ret_op0", 0, 0, 0, (unsigned long long)nt_pip_place(&c.img, &src_grad, &p));
    chk_identical(&t, &c);
    cv_init(&c, 8, 8);
    p = mk(1, 1, 4, 4, 0, 255, NT_SCALE_NEAREST);
    chk(&t, "ret_op255", 0, 0, 0, (unsigned long long)nt_pip_place(&c.img, &src_grad, &p));
    for (y = 1; y < 5; ++y) for (x = 1; x < 5; ++x) chk(&t, "op255", x, y, grad(x - 1, y - 1), cv_at(&c, x, y));
    chk_untouched_outside(&t, &c, 1, 1, 5, 5);
    /* Midpoint sanity: white over 0x00000000 at 128: (255*128 + 0*127 + 128) = 32768,
     * (32768 + (32768 >> 8)) >> 8 = 128 per lane. */
    cv_init(&c, 1, 1);
    c.img.px[0] = 0u;
    p = mk(0, 0, 1, 1, 0, 128, NT_SCALE_NEAREST);
    chk(&t, "ret_op128", 0, 0, 0, (unsigned long long)nt_pip_place(&c.img, &src_white, &p));
    chk(&t, "op128", 0, 0, 0x80808080u, c.img.px[0]);
    return tc_end(&t);
}

static void chk_border_case(tc *t, canvas *c, unsigned int inset_expect_is_src)
{
    int x, y;
    for (y = 2; y < 8; ++y)
        for (x = 2; x < 8; ++x) {
            int in = (x >= 4 && x < 6 && y >= 4 && y < 6);
            unsigned int exp = in ? (inset_expect_is_src ? 0xFF00FF00u : pat((unsigned int)(y * 10 + x))) : RED;
            chk(t, in ? "inset" : "border", x, y, exp, cv_at(c, x, y));
        }
    chk_untouched_outside(t, c, 2, 2, 8, 8);
}

static int case4(void)
{
    tc t; canvas c; nt_pip p;
    tc_begin(&t, "4_border_2_around_inset");
    cv_init(&c, 10, 10);
    p = mk(4, 4, 2, 2, 2, 255, NT_SCALE_NEAREST);
    chk(&t, "ret", 0, 0, 0, (unsigned long long)nt_pip_place(&c.img, &src_green, &p));
    chk_border_case(&t, &c, 1);
    /* Opacity 0: the border is still drawn opaque and the inset keeps the pattern. */
    cv_init(&c, 10, 10);
    p = mk(4, 4, 2, 2, 2, 0, NT_SCALE_BILINEAR);
    chk(&t, "ret_op0", 0, 0, 0, (unsigned long long)nt_pip_place(&c.img, &src_green, &p));
    chk_border_case(&t, &c, 0);
    return tc_end(&t);
}

static int case5(void)
{
    tc t; canvas c; nt_pip p; int x, y;
    static const int off[][2] = { {-10, -10}, {-4, 0}, {0, -4}, {8, 0}, {0, 8}, {8, 8}, {100, 2} };
    unsigned int k;
    tc_begin(&t, "5_offcanvas_refuse_and_clip");
    for (k = 0; k < sizeof off / sizeof off[0]; ++k) {
        cv_init(&c, 8, 8);
        p = mk(off[k][0], off[k][1], 4, 4, 1, 255, NT_SCALE_NEAREST);
        chk(&t, "refuse_neg", off[k][0], off[k][1], 1, nt_pip_place(&c.img, &src_grad, &p) < 0);
        chk_identical(&t, &c);
    }
    /* Partly off left and bottom: inset [-2,2) x [6,10), border 1 -> reach [-3,3) x [5,11). */
    cv_init(&c, 8, 8);
    p = mk(-2, 6, 4, 4, 1, 255, NT_SCALE_NEAREST);
    chk(&t, "ret_clip", 0, 0, 0, (unsigned long long)nt_pip_place(&c.img, &src_grad, &p));
    for (y = 6; y < 8; ++y) for (x = 0; x < 2; ++x) chk(&t, "clip_inset", x, y, grad(x + 2, y - 6), cv_at(&c, x, y));
    for (x = 0; x < 3; ++x) chk(&t, "clip_border_top", x, 5, RED, cv_at(&c, x, 5));
    for (y = 6; y < 8; ++y) chk(&t, "clip_border_right", 2, y, RED, cv_at(&c, 2, y));
    chk_untouched_outside(&t, &c, 0, 5, 3, 8);
    /* Partly off right and bottom, bilinear, wide border: guards catch any overrun. */
    cv_init(&c, 8, 8);
    p = mk(6, 6, 4, 4, 3, 200, NT_SCALE_BILINEAR);
    chk(&t, "ret_clip_br", 0, 0, 0, (unsigned long long)nt_pip_place(&c.img, &src_grad, &p));
    chk_untouched_outside(&t, &c, 3, 3, 8, 8);
    return tc_end(&t);
}

static int case6(void)
{
    tc t; canvas c; nt_pip p;
    tc_begin(&t, "6_zero_w_h_refuse");
    cv_init(&c, 8, 8);
    p = mk(1, 1, 0, 4, 2, 255, NT_SCALE_NEAREST);
    chk(&t, "w0_ret", 0, 0, (unsigned long long)NT_PIP_E_SIZE, (unsigned long long)nt_pip_place(&c.img, &src_grad, &p));
    chk_identical(&t, &c);
    p = mk(1, 1, 4, 0, 2, 255, NT_SCALE_BILINEAR);
    chk(&t, "h0_ret", 0, 0, (unsigned long long)NT_PIP_E_SIZE, (unsigned long long)nt_pip_place(&c.img, &src_grad, &p));
    chk_identical(&t, &c);
    return tc_end(&t);
}

/* Remaining refusals from the spec plus input-shape checks; each must write nothing. */
static int case8(void)
{
    tc t; canvas c; nt_pip p;
    unsigned int dummy = 0;
    nt_img src_w0 = { 0, 4, g_grad }, src_h0 = { 4, 0, g_grad }, src_null = { 4, 4, 0 };
    tc_begin(&t, "8_other_refusals");
    cv_init(&c, 8, 8);
    p = mk(1, 1, 4, 4, 1, 255, NT_SCALE_NEAREST);
    chk(&t, "src_w0", 0, 0, (unsigned long long)NT_PIP_E_SRC_EMPTY, (unsigned long long)nt_pip_place(&c.img, &src_w0, &p));
    chk(&t, "src_h0", 0, 0, (unsigned long long)NT_PIP_E_SRC_EMPTY, (unsigned long long)nt_pip_place(&c.img, &src_h0, &p));
    chk(&t, "src_null", 0, 0, (unsigned long long)NT_PIP_E_NULL, (unsigned long long)nt_pip_place(&c.img, &src_null, &p));
    chk(&t, "p_null", 0, 0, (unsigned long long)NT_PIP_E_NULL, (unsigned long long)nt_pip_place(&c.img, &src_grad, 0));
    p = mk(1, 1, 0xFFFFFFFFu, 4, 1, 255, NT_SCALE_NEAREST);
    chk(&t, "x_plus_w_overflow", 0, 0, (unsigned long long)NT_PIP_E_OVERFLOW, (unsigned long long)nt_pip_place(&c.img, &src_grad, &p));
    p = mk(1, 1, 4, 0x7FFFFFFFu, 1, 255, NT_SCALE_NEAREST);
    chk(&t, "y_plus_h_overflow", 0, 0, (unsigned long long)NT_PIP_E_OVERFLOW, (unsigned long long)nt_pip_place(&c.img, &src_grad, &p));
    p = mk(1, 1, 4, 4, 1, 256, NT_SCALE_NEAREST);
    chk(&t, "opacity_256", 0, 0, (unsigned long long)NT_PIP_E_OPACITY, (unsigned long long)nt_pip_place(&c.img, &src_grad, &p));
    p = mk(1, 1, 4, 4, 1, 255, (nt_scale)2);
    chk(&t, "bad_mode", 0, 0, (unsigned long long)NT_PIP_E_MODE, (unsigned long long)nt_pip_place(&c.img, &src_grad, &p));
    chk_identical(&t, &c);
    {
        nt_img d0 = { 0, 8, &dummy };
        p = mk(-1, -1, 4, 4, 1, 255, NT_SCALE_NEAREST);
        chk(&t, "dst_w0", 0, 0, (unsigned long long)NT_PIP_E_DST_EMPTY, (unsigned long long)nt_pip_place(&d0, &src_grad, &p));
        chk(&t, "dst_w0_untouched", 0, 0, 0, dummy);
    }
    return tc_end(&t);
}

/* ---- frame cases: the fixed 1920x1080 surface (PIP-COMPOSITE-PATH §3.2) ------------- */

#define FW      1920u
#define FH      1080u
#define FBYTES  (FW * FH * 4u)          /* 8,294,400 == 0x7E9000, exactly */

static unsigned char *g_frame;          /* the real display frame, blended in place */
static unsigned int  *g_fpx;

static unsigned int fpat(unsigned int i) { return 0x1F000000u ^ (i * 2654435761u); }

static int frame_alloc(void)
{
    g_frame = (unsigned char *)malloc((size_t)FBYTES);
    if (!g_frame) return 0;
    g_fpx = (unsigned int *)(void *)g_frame;
    return 1;
}

static void frame_fill(void)
{
    unsigned int i;
    for (i = 0; i < FW * FH; ++i) g_fpx[i] = fpat(i);
}

static unsigned int f_at(int x, int y) { return g_fpx[(unsigned int)y * FW + (unsigned int)x]; }

/* Every frame pixel outside [rx0,rx1) x [ry0,ry1) must still hold fpat. The sweep is the
 * whole 2,073,600-pixel surface, so a stray write anywhere fails the case; the outcome is
 * one aggregate check. */
static unsigned long long frame_outside_count(long long rx0, long long ry0,
                                             long long rx1, long long ry1)
{
    unsigned long long bad = 0;
    int x, y;
    for (y = 0; y < (int)FH; ++y) {
        int inrow = ((long long)y >= ry0 && (long long)y < ry1);
        for (x = 0; x < (int)FW; ++x) {
            if (inrow && (long long)x >= rx0 && (long long)x < rx1) continue;
            if (f_at(x, y) != fpat((unsigned int)(y * (int)FW + x))) ++bad;
        }
    }
    return bad;
}

static void frame_outside(tc *t, long long rx0, long long ry0, long long rx1, long long ry1)
{
    chk(t, "outside", 0, 0, 0, frame_outside_count(rx0, ry0, rx1, ry1));
}

/* Frame pixels inside the rect that still hold fpat: zero proves the composite really
 * wrote every pixel it claims to cover. */
static void frame_rect_written(tc *t, int x0, int y0, int x1, int y1)
{
    unsigned long long kept = 0;
    int x, y;
    for (y = y0; y < y1; ++y)
        for (x = x0; x < x1; ++x)
            if (f_at(x, y) == fpat((unsigned int)(y * (int)FW + x))) ++kept;
    chk(t, "rect_unwritten", x0, y0, 0, kept);
}

/* No pixel of the whole frame may still hold the original pattern. */
static void frame_fully_written(tc *t)
{
    unsigned long long kept = 0;
    int x, y;
    for (y = 0; y < (int)FH; ++y)
        for (x = 0; x < (int)FW; ++x)
            if (f_at(x, y) == fpat((unsigned int)(y * (int)FW + x))) ++kept;
    chk(t, "full_old_kept", 0, 0, 0, kept);
}

static nt_frame_pip fmk(int x, int y, unsigned int w, unsigned int h, unsigned int b,
                        unsigned int op, nt_scale m, nt_alpha al)
{
    nt_frame_pip p;
    p.x = x; p.y = y; p.w = w; p.h = h; p.border = b; p.border_rgba = RED;
    p.opacity = op; p.mode = m; p.alpha = al;
    return p;
}

static unsigned int g_ov64[64], g_ov4[16];
static nt_img ov8   = { 8, 8, g_ov64 };   /* 8x8, every pixel distinct */
static nt_img ov4x4 = { 4, 4, g_ov4 };

static void make_frame_sources(void)
{
    unsigned int i;
    for (i = 0; i < 64; ++i) g_ov64[i] = 0x11223344u + i * 0x00010101u;
    for (i = 0; i < 16; ++i) g_ov4[i] = 0xA0B0C0D0u + i;
}

/* ---- case 9: exact 1:1 ------------------------------------------------------------- */

static int case9(void)
{
    tc t; int x, y; nt_img ov = ov8; nt_frame_pip p;
    static const unsigned char want[4] = { 0x44u, 0x33u, 0x22u, 0x11u };   /* A, B, G, R */
    unsigned long off;
    tc_begin(&t, "9_frame_1to1_blit");
    frame_fill();
    chk(&t, "blit_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 100, 200, 255, NT_ALPHA_INSET));
    for (y = 0; y < 8; ++y)
        for (x = 0; x < 8; ++x)
            chk(&t, "px", 100 + x, 200 + y, g_ov64[y * 8 + x], f_at(100 + x, 200 + y));
    frame_outside(&t, 100, 200, 108, 208);

    /* The same 1:1 case through the composite entry point must agree pixel for pixel. */
    frame_fill();
    p = fmk(100, 200, 8, 8, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "comp_ret", 0, 0, 0, (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    for (y = 0; y < 8; ++y)
        for (x = 0; x < 8; ++x)
            chk(&t, "px2", 100 + x, 200 + y, g_ov64[y * 8 + x], f_at(100 + x, 200 + y));
    frame_outside(&t, 100, 200, 108, 208);

    /* Byte order: the alpha lane is the LOW byte, so memory reads A, B, G, R. */
    frame_fill();
    chk(&t, "bo_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 5, 7, 255, NT_ALPHA_INSET));
    chk(&t, "bo_word", 0, 0, (unsigned long long)g_ov64[0], (unsigned long long)f_at(5, 7));
    off = ((unsigned long)7 * FW + 5u) * 4u;
    chk(&t, "bo_bytes_memcmp", 0, 0, 0, (unsigned long long)memcmp(g_frame + off, want, 4));

    /* An upscale of the same bitmap is NOT the one_to_one path: corner centres still map
     * onto corner centres, and every destination pixel is written. */
    frame_fill();
    p = fmk(300, 400, 16, 16, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "up_ret", 0, 0, 0, (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    chk(&t, "up_corner00", 0, 0, g_ov64[0], f_at(300, 400));
    chk(&t, "up_corner11", 0, 0, g_ov64[63], f_at(315, 415));
    frame_rect_written(&t, 300, 400, 316, 416);
    frame_outside(&t, 300, 400, 316, 416);
    return tc_end(&t);
}

/* ---- case 10: every corner, and the exact last pixel -------------------------------- */

static int case10(void)
{
    tc t; static const int corner[4][2] = { {0, 0}, {(int)FW - 4, 0}, {0, (int)FH - 4}, {(int)FW - 4, (int)FH - 4} };
    unsigned int k; int x, y; nt_img ov = ov4x4, one = src_white;
    tc_begin(&t, "10_frame_corners");
    for (k = 0; k < 4; ++k) {
        int cx = corner[k][0], cy = corner[k][1];
        frame_fill();
        chk(&t, "ret", cx, cy, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, cx, cy, 255, NT_ALPHA_INSET));
        for (y = 0; y < 4; ++y)
            for (x = 0; x < 4; ++x)
                chk(&t, "px", cx + x, cy + y, g_ov4[y * 4 + x], f_at(cx + x, cy + y));
        frame_outside(&t, cx, cy, cx + 4, cy + 4);
    }
    /* The last pixel is reachable; one pixel past it is refused, not truncated. */
    frame_fill();
    chk(&t, "last_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &one, (int)FW - 1, (int)FH - 1, 255, NT_ALPHA_INSET));
    chk(&t, "last_px", 0, 0, WHITE, f_at((int)FW - 1, (int)FH - 1));
    chk(&t, "past_ret", 0, 0, (unsigned long long)-10,
        (unsigned long long)nt_frame_blit(g_frame, FBYTES, &one, (int)FW, (int)FH - 1, 255, NT_ALPHA_INSET));
    chk(&t, "past_px_kept", 0, 0, 1, f_at((int)FW - 1, (int)FH - 1) == WHITE);
    return tc_end(&t);
}

/* ---- case 11: an inset straddling each edge, and one straddling two ------------------ */

static int case11(void)
{
    tc t; nt_img ov = ov8; nt_frame_pip p; int x, y;
    tc_begin(&t, "11_frame_edge_straddle");

    /* left: x = -4, the visible columns 0..3 come from source columns 4..7 */
    frame_fill();
    chk(&t, "left_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, -4, 100, 255, NT_ALPHA_INSET));
    for (y = 0; y < 8; ++y)
        for (x = 0; x < 4; ++x)
            chk(&t, "left_px", x, 100 + y, g_ov64[y * 8 + x + 4], f_at(x, 100 + y));
    frame_outside(&t, 0, 100, 4, 108);

    /* right: x = FW-4, visible columns FW-4..FW-1 come from source columns 0..3 */
    frame_fill();
    chk(&t, "right_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, (int)FW - 4, 200, 255, NT_ALPHA_INSET));
    for (y = 0; y < 8; ++y)
        for (x = 0; x < 4; ++x)
            chk(&t, "right_px", (int)FW - 4 + x, 200 + y, g_ov64[y * 8 + x], f_at((int)FW - 4 + x, 200 + y));
    frame_outside(&t, (long long)FW - 4, 200, (long long)FW, 208);

    /* top: y = -4 */
    frame_fill();
    chk(&t, "top_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 300, -4, 255, NT_ALPHA_INSET));
    for (y = 0; y < 4; ++y)
        for (x = 0; x < 8; ++x)
            chk(&t, "top_px", 300 + x, y, g_ov64[(y + 4) * 8 + x], f_at(300 + x, y));
    frame_outside(&t, 300, 0, 308, 4);

    /* bottom: y = FH-4 */
    frame_fill();
    chk(&t, "bot_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 400, (int)FH - 4, 255, NT_ALPHA_INSET));
    for (y = 0; y < 4; ++y)
        for (x = 0; x < 8; ++x)
            chk(&t, "bot_px", 400 + x, (int)FH - 4 + y, g_ov64[y * 8 + x], f_at(400 + x, (int)FH - 4 + y));
    frame_outside(&t, 400, (long long)FH - 4, 408, (long long)FH);

    /* two edges at once: x = -4, y = FH-4 */
    frame_fill();
    chk(&t, "corner_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, -4, (int)FH - 4, 255, NT_ALPHA_INSET));
    for (y = 0; y < 4; ++y)
        for (x = 0; x < 4; ++x)
            chk(&t, "corner_px", x, (int)FH - 4 + y, g_ov64[y * 8 + x + 4], f_at(x, (int)FH - 4 + y));
    frame_outside(&t, 0, (long long)FH - 4, 4, (long long)FH);

    /* a border that hangs off the left edge is clipped, not refused */
    frame_fill();
    p = fmk(-4, 500, 8, 8, 2, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "border_ret", 0, 0, 0, (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    for (y = 498; y < 510; ++y) {
        int in = (y >= 500 && y < 508);
        chk(&t, in ? "border_inset" : "border_topbot", 0, y, in ? g_ov64[(y - 500) * 8 + 4] : RED, f_at(0, y));
        chk(&t, "border_right4", 4, y, RED, f_at(4, y));
        chk(&t, "border_right5", 5, y, RED, f_at(5, y));
    }
    frame_outside(&t, 0, 498, 6, 510);
    return tc_end(&t);
}

/* ---- case 12: zero-size insets and opacity 0 ---------------------------------------- */

static int case12(void)
{
    tc t; nt_img ov = ov8; nt_frame_pip p;
    tc_begin(&t, "12_frame_zero_inset");
    frame_fill();
    p = fmk(10, 10, 0, 8, 2, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "w0", 0, 0, (unsigned long long)NT_FRAME_E_SIZE, (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    p = fmk(10, 10, 8, 0, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "h0", 0, 0, (unsigned long long)NT_FRAME_E_SIZE, (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    p = fmk(10, 10, 0, 0, 4, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "both0", 0, 0, (unsigned long long)NT_FRAME_E_SIZE, (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    frame_outside(&t, 0, 0, 0, 0);                  /* nothing written, not even the border */
    p = fmk(10, 10, 8, 8, 0, 0, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "op0_ret", 0, 0, 0, (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    frame_outside(&t, 0, 0, 0, 0);                  /* opacity 0 writes no inset pixel */
    return tc_end(&t);
}

/* ---- case 13: the inset is larger than the frame ------------------------------------ */

static int case13(void)
{
    tc t; nt_img ov = ov4x4, big = ov8; nt_frame_pip p;
    tc_begin(&t, "13_frame_overlay_larger");
    frame_fill();
    p = fmk(0, 0, 4096, 4096, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "ret", 0, 0, 0, (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    frame_fully_written(&t);                        /* clamp covered everything, no truncation */
    chk(&t, "corner", 0, 0, g_ov4[0], f_at(0, 0));  /* inset corner -> source corner */
    frame_fill();
    p = fmk(-200, -200, 8192, 8192, 3, 255, NT_SCALE_BILINEAR, NT_ALPHA_INSET);
    chk(&t, "neg_ret", 0, 0, 0, (unsigned long long)nt_frame_composite(g_frame, FBYTES, &big, &p));
    frame_fully_written(&t);
    /* Downscale: the bitmap is larger than the inset it is squeezed into. */
    frame_fill();
    p = fmk(700, 900, 2, 2, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "down_ret", 0, 0, 0, (unsigned long long)nt_frame_composite(g_frame, FBYTES, &big, &p));
    frame_rect_written(&t, 700, 900, 702, 902);
    frame_outside(&t, 700, 900, 702, 902);
    return tc_end(&t);
}

/* ---- case 14: unaligned x, and a misaligned frame pointer --------------------------- */

static int case14(void)
{
    tc t; nt_img ov = ov8; nt_frame_pip p; int y, x;
    tc_begin(&t, "14_frame_unaligned_x");
    frame_fill();
    chk(&t, "odd_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 1, 3, 255, NT_ALPHA_INSET));
    for (y = 0; y < 8; ++y)
        for (x = 0; x < 8; ++x)
            chk(&t, "odd_px", 1 + x, 3 + y, g_ov64[y * 8 + x], f_at(1 + x, 3 + y));
    frame_outside(&t, 1, 3, 9, 11);
    /* odd negative x: only the last source column lands inside the frame */
    frame_fill();
    chk(&t, "oddneg_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, -7, 5, 255, NT_ALPHA_INSET));
    for (y = 0; y < 8; ++y) chk(&t, "oddneg_px", 0, 5 + y, g_ov64[y * 8 + 7], f_at(0, 5 + y));
    frame_outside(&t, 0, 5, 1, 13);
    /* odd x whose 8 columns still fit: 1912..1919 */
    frame_fill();
    chk(&t, "oddright_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 1912, 1000, 255, NT_ALPHA_INSET));
    for (y = 0; y < 8; ++y)
        for (x = 0; x < 8; ++x)
            chk(&t, "oddright_px", 1912 + x, 1000 + y, g_ov64[y * 8 + x], f_at(1912 + x, 1000 + y));
    frame_outside(&t, 1912, 1000, 1920, 1008);
    /* odd x straddling the right edge: only source columns 0..4 land inside the frame */
    frame_fill();
    chk(&t, "oddclip_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 1915, 1000, 255, NT_ALPHA_INSET));
    for (y = 0; y < 8; ++y)
        for (x = 0; x < 5; ++x)
            chk(&t, "oddclip_px", 1915 + x, 1000 + y, g_ov64[y * 8 + x], f_at(1915 + x, 1000 + y));
    frame_outside(&t, 1915, 1000, 1920, 1008);
    /* a frame pointer that is not 4-byte aligned is refused before anything is read */
    frame_fill();
    p = fmk(0, 0, 8, 8, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "unaligned_ptr", 0, 0, (unsigned long long)-3,
        (unsigned long long)nt_frame_composite(g_frame + 1, FBYTES, &ov, &p));
    chk(&t, "unaligned_ptr2", 0, 0, (unsigned long long)-3,
        (unsigned long long)nt_frame_composite(g_frame + 2, FBYTES, &ov, &p));
    frame_outside(&t, 0, 0, 0, 0);
    return tc_end(&t);
}

/* ---- case 15: the alpha extremes ---------------------------------------------------- */

static int case15(void)
{
    tc t; nt_img one = src_white; unsigned int ovw[1];
    static const unsigned char want[4] = { 0x44u, 0x33u, 0x22u, 0x11u };   /* A, B, G, R */
    nt_img ov = { 1, 1, ovw };
    unsigned long off;
    tc_begin(&t, "15_frame_alpha_extremes");

    /* 128 halves a white pixel over black: case 3's arithmetic, on the frame. */
    frame_fill();
    g_fpx[(unsigned long)10 * FW + 10u] = 0u;
    chk(&t, "op128_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &one, 10, 10, 128, NT_ALPHA_INSET));
    chk(&t, "op128_px", 0, 0, 0x80808080u, f_at(10, 10));
    frame_fill();
    g_fpx[(unsigned long)11 * FW + 11u] = 0x00102030u;
    chk(&t, "op255_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &one, 11, 11, 255, NT_ALPHA_INSET));
    chk(&t, "op255_px", 0, 0, WHITE, f_at(11, 11));

    /* NT_ALPHA_INSET copies the overlay's alpha lane as a lane (0x44 here) and keeps the
     * memory layout: A, B, G, R. */
    ovw[0] = 0x11223344u;
    frame_fill();
    chk(&t, "inset_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 20, 20, 255, NT_ALPHA_INSET));
    chk(&t, "inset_word", 0, 0, 0x11223344u, f_at(20, 20));
    off = ((unsigned long)20 * FW + 20u) * 4u;
    chk(&t, "inset_bytes", 0, 0, 0, (unsigned long long)memcmp(g_frame + off, want, 4));

    /* NT_ALPHA_SRC: the alpha lane is coverage, and the frame keeps its own alpha lane.
     * Over 0x00000000 with overlay 0x11223380, coverage is 0x80, so per lane
     *   B: 0x33*128 + 0*127 + 128 = 6656 -> (6656 + 26) >> 8 = 26 = 0x1A
     *   G: 0x22*128            + 128 = 4480 -> (4480 + 17) >> 8 = 17 = 0x11
     *   R: 0x11*128            + 128 = 2304 -> (2304 +  9) >> 8 =  9 = 0x09
     * and the alpha lane stays 0x00 (the frame's) rather than the blended 0x40. */
    ovw[0] = 0x11223380u;
    frame_fill();
    g_fpx[(unsigned long)30 * FW + 30u] = 0x00000000u;
    chk(&t, "src128_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 30, 30, 255, NT_ALPHA_SRC));
    chk(&t, "src128_px", 0, 0, 0x09111A00u, f_at(30, 30));
    frame_fill();
    g_fpx[(unsigned long)31 * FW + 31u] = 0x000000FFu;             /* frame alpha 0xFF */
    chk(&t, "src128_ret2", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 31, 31, 255, NT_ALPHA_SRC));
    chk(&t, "src128_keep", 0, 0, 0x09111AFFu, f_at(31, 31));

    /* alpha 0 in the source writes nothing; alpha 255 replaces; opacity scales it */
    ovw[0] = 0x11223300u;
    frame_fill();
    chk(&t, "srca0_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 40, 40, 255, NT_ALPHA_SRC));
    chk(&t, "srca0_px", 0, 0, fpat((unsigned long)40 * FW + 40u), f_at(40, 40));
    frame_outside(&t, 0, 0, 0, 0);
    ovw[0] = 0x112233FFu;
    frame_fill();
    chk(&t, "srca255_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 41, 41, 255, NT_ALPHA_SRC));
    chk(&t, "srca255_px", 0, 0, 0x11223300u | (fpat((unsigned long)41 * FW + 41u) & 0xFFu), f_at(41, 41));
    /* opacity 128 with source alpha 255 is coverage 128: the same word as above */
    frame_fill();
    g_fpx[(unsigned long)42 * FW + 42u] = 0x00000000u;
    chk(&t, "srca255op128_ret", 0, 0, 0, (unsigned long long)nt_frame_blit(g_frame, FBYTES, &ov, 42, 42, 128, NT_ALPHA_SRC));
    chk(&t, "srca255op128_px", 0, 0, 0x09111A00u, f_at(42, 42));
    return tc_end(&t);
}

/* ---- case 16: every refusal, and nothing written ------------------------------------ */

static int case16(void)
{
    tc t; nt_img ov = ov8, bad_w0 = { 0, 8, g_ov64 }, bad_h0 = { 8, 0, g_ov64 }, bad_px = { 8, 8, 0 };
    nt_frame_pip p;
    tc_begin(&t, "16_frame_refusals");
    frame_fill();
    p = fmk(10, 10, 8, 8, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "len_short", 0, 0, (unsigned long long)-2,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES - 4u, &ov, &p));
    chk(&t, "len_long", 0, 0, (unsigned long long)-2,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES + 4u, &ov, &p));
    chk(&t, "frame_null", 0, 0, (unsigned long long)-1,
        (unsigned long long)nt_frame_composite(0, FBYTES, &ov, &p));
    chk(&t, "ov_null", 0, 0, (unsigned long long)-1,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, 0, &p));
    chk(&t, "p_null", 0, 0, (unsigned long long)-1,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, 0));
    chk(&t, "blit_ov_null", 0, 0, (unsigned long long)-1,
        (unsigned long long)nt_frame_blit(g_frame, FBYTES, 0, 0, 0, 255, NT_ALPHA_INSET));
    chk(&t, "ov_w0", 0, 0, (unsigned long long)-4,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &bad_w0, &p));
    chk(&t, "ov_h0", 0, 0, (unsigned long long)-4,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &bad_h0, &p));
    chk(&t, "ov_px_null", 0, 0, (unsigned long long)-4,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &bad_px, &p));
    p = fmk(10, 10, 8, 8, 0, 256, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "opacity256", 0, 0, (unsigned long long)-6,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    p = fmk(10, 10, 8, 8, 0, 255, (nt_scale)2, NT_ALPHA_INSET);
    chk(&t, "bad_mode", 0, 0, (unsigned long long)-7,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    p = fmk(10, 10, 8, 8, 0, 255, NT_SCALE_NEAREST, (nt_alpha)2);
    chk(&t, "bad_alpha", 0, 0, (unsigned long long)-8,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    p = fmk(1, 10, 0xFFFFFFFFu, 8, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "x_overflow", 0, 0, (unsigned long long)-9,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    p = fmk(10, 1, 8, 0x7FFFFFFFu, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "y_overflow", 0, 0, (unsigned long long)-9,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    /* entirely outside on all four sides, including exactly at the edge */
    p = fmk((int)FW, 10, 8, 8, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "off_right", 0, 0, (unsigned long long)-10,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    p = fmk(-8, 10, 8, 8, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "off_left", 0, 0, (unsigned long long)-10,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    p = fmk(10, (int)FH, 8, 8, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "off_bottom", 0, 0, (unsigned long long)-10,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    p = fmk(10, -8, 8, 8, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "off_top", 0, 0, (unsigned long long)-10,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    p = fmk((int)FW, 10, 8, 8, 4, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    chk(&t, "off_with_border", 0, 0, (unsigned long long)-10,
        (unsigned long long)nt_frame_composite(g_frame, FBYTES, &ov, &p));
    frame_outside(&t, 0, 0, 0, 0);        /* every refusal wrote nothing */
    return tc_end(&t);
}

/* ---- case 17: the new entry point must agree with the shipped one -------------------
 *
 * nt_pip_place already has 8 green cases and is untouched by this work, so it is a usable
 * oracle: with the same geometry and NT_ALPHA_INSET, a 1920x1080 nt_img over the same
 * buffer must produce byte-identical output. Different code path, same answer. */

static int case17(void)
{
    tc t; unsigned char *alt; nt_img fimg; nt_img ov = ov8;
    static const struct { int x, y; unsigned int w, h, b, op; nt_scale m; } cfg[] = {
        { 100, 200, 8, 8, 0, 255, NT_SCALE_NEAREST },
        { 100, 200, 16, 16, 0, 255, NT_SCALE_NEAREST },
        { 100, 200, 23, 17, 2, 200, NT_SCALE_BILINEAR },
        { -4, 100, 8, 8, 0, 255, NT_SCALE_NEAREST },
        { (int)FW - 4, (int)FH - 4, 8, 8, 3, 90, NT_SCALE_BILINEAR },
        { 0, 0, (int)FW, (int)FH, 0, 128, NT_SCALE_NEAREST },
        { -1000, -1000, 4096, 4096, 4, 255, NT_SCALE_NEAREST },
        { 1912, 1000, 8, 8, 1, 255, NT_SCALE_NEAREST },
        { 7, 9, 8, 8, 0, 0, NT_SCALE_NEAREST },
        { (int)FW, 10, 8, 8, 0, 255, NT_SCALE_NEAREST },
    };
    unsigned int k;
    tc_begin(&t, "17_frame_matches_pip_place");
    alt = (unsigned char *)malloc((size_t)FBYTES);
    if (!alt) {
        chk(&t, "alloc", 0, 0, 1, 0);
        return tc_end(&t);
    }
    fimg.w = FW; fimg.h = FH; fimg.px = (unsigned int *)(void *)alt;
    for (k = 0; k < sizeof cfg / sizeof cfg[0]; ++k) {
        nt_frame_pip fp = fmk(cfg[k].x, cfg[k].y, cfg[k].w, cfg[k].h, cfg[k].b, cfg[k].op,
                              cfg[k].m, NT_ALPHA_INSET);
        nt_pip pp = mk(cfg[k].x, cfg[k].y, cfg[k].w, cfg[k].h, cfg[k].b, cfg[k].op, cfg[k].m);
        int r1, r2;
        frame_fill();
        memcpy(alt, g_frame, (size_t)FBYTES);
        r1 = nt_frame_composite(g_frame, FBYTES, &ov, &fp);
        r2 = nt_pip_place(&fimg, &ov, &pp);
        chk(&t, "ret_agree", (int)k, 0, (unsigned long long)(r2 == 0), (unsigned long long)(r1 == 0));
        chk(&t, "bytes_agree", (int)k, 0, 0, (unsigned long long)memcmp(g_frame, alt, (size_t)FBYTES));
    }
    free(alt);
    return tc_end(&t);
}

/* ---- benchmark: a full 1920x1080 overlay over the whole frame ------------------------ */

static void bench_frame(void)
{
    unsigned int *ovpx = (unsigned int *)malloc((size_t)FBYTES);
    nt_img ov; nt_frame_pip p;
    clock_t c0, c1;
    int i, reps;
    double ms, total;

    if (!ovpx) { printf("BENCH skipped: no memory for the overlay\n"); return; }
    for (i = 0; i < (int)(FW * FH); ++i) ovpx[i] = 0x203040FFu ^ (unsigned int)i;
    ov.w = FW; ov.h = FH; ov.px = ovpx;

    printf("BENCH full-frame composite: 1920x1080 overlay -> 1920x1080 frame, in place\n");

    frame_fill();
    p = fmk(0, 0, FW, FH, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    reps = 20;
    c0 = clock();
    for (i = 0; i < reps; ++i) (void)nt_frame_composite(g_frame, FBYTES, &ov, &p);
    c1 = clock();
    total = (double)(c1 - c0) * 1000.0 / (double)CLOCKS_PER_SEC;
    ms = total / (double)reps;
    printf("BENCH opacity=255 nearest 1:1  reps=%d  total=%.1f ms  per_frame=%.3f ms  %.3f ns/px\n",
           reps, total, ms, ms * 1000000.0 / (double)(FW * FH));
    printf("BENCH verify: frame==overlay %s (first word 0x%08X, last 0x%08X)\n",
           (g_fpx[0] == ovpx[0] && f_at((int)FW - 1, (int)FH - 1) == ovpx[FW * FH - 1]) ? "yes" : "NO",
           g_fpx[0], f_at((int)FW - 1, (int)FH - 1));

    frame_fill();
    p = fmk(0, 0, FW, FH, 0, 128, NT_SCALE_NEAREST, NT_ALPHA_INSET);
    reps = 10;
    c0 = clock();
    for (i = 0; i < reps; ++i) (void)nt_frame_composite(g_frame, FBYTES, &ov, &p);
    c1 = clock();
    total = (double)(c1 - c0) * 1000.0 / (double)CLOCKS_PER_SEC;
    ms = total / (double)reps;
    printf("BENCH opacity=128 nearest 1:1  reps=%d  total=%.1f ms  per_frame=%.3f ms  %.3f ns/px\n",
           reps, total, ms, ms * 1000000.0 / (double)(FW * FH));

    frame_fill();
    p = fmk(0, 0, FW, FH, 0, 255, NT_SCALE_BILINEAR, NT_ALPHA_INSET);
    reps = 5;
    c0 = clock();
    for (i = 0; i < reps; ++i) (void)nt_frame_composite(g_frame, FBYTES, &ov, &p);
    c1 = clock();
    total = (double)(c1 - c0) * 1000.0 / (double)CLOCKS_PER_SEC;
    ms = total / (double)reps;
    printf("BENCH opacity=255 bilinear 1:1  reps=%d  total=%.1f ms  per_frame=%.3f ms  %.3f ns/px\n",
           reps, total, ms, ms * 1000000.0 / (double)(FW * FH));

    frame_fill();
    p = fmk(0, 0, FW, FH, 0, 255, NT_SCALE_NEAREST, NT_ALPHA_SRC);
    reps = 20;
    c0 = clock();
    for (i = 0; i < reps; ++i) (void)nt_frame_composite(g_frame, FBYTES, &ov, &p);
    c1 = clock();
    total = (double)(c1 - c0) * 1000.0 / (double)CLOCKS_PER_SEC;
    ms = total / (double)reps;
    printf("BENCH alpha=src(0xFF) nearest 1:1  reps=%d  total=%.1f ms  per_frame=%.3f ms  %.3f ns/px\n",
           reps, total, ms, ms * 1000000.0 / (double)(FW * FH));

    free(ovpx);
}

/* ---- case 7: sentinel sweep over every configuration, place and blit ---------------- */

typedef struct {
    unsigned int dw, dh;
    const nt_img *src;
    int x, y; unsigned int w, h, b, op; nt_scale m;
    int blit;                    /* 1: nt_blit(src, x, y, op) instead of nt_pip_place */
} sweep;

static int case7(void)
{
    static const sweep cfg[] = {
        /* cases 1-6 */
        { 8, 8, &src_solid, 2, 2, 4, 4, 0, 255, NT_SCALE_NEAREST, 0 },
        { 4, 4, &src_check, 0, 0, 4, 4, 0, 255, NT_SCALE_BILINEAR, 0 },
        { 8, 8, &src_grad, 1, 1, 4, 4, 0, 0, NT_SCALE_NEAREST, 0 },
        { 8, 8, &src_grad, 1, 1, 4, 4, 0, 255, NT_SCALE_NEAREST, 0 },
        { 10, 10, &src_solid, 4, 4, 2, 2, 2, 255, NT_SCALE_NEAREST, 0 },
        { 10, 10, &src_solid, 4, 4, 2, 2, 2, 0, NT_SCALE_BILINEAR, 0 },
        { 8, 8, &src_grad, -10, -10, 4, 4, 1, 255, NT_SCALE_NEAREST, 0 },
        { 8, 8, &src_grad, 8, 8, 4, 4, 1, 255, NT_SCALE_NEAREST, 0 },
        { 8, 8, &src_grad, -2, 6, 4, 4, 1, 255, NT_SCALE_NEAREST, 0 },
        { 8, 8, &src_grad, 6, 6, 4, 4, 3, 200, NT_SCALE_BILINEAR, 0 },
        { 8, 8, &src_grad, 1, 1, 0, 4, 2, 255, NT_SCALE_NEAREST, 0 },
        { 8, 8, &src_grad, 1, 1, 4, 0, 2, 255, NT_SCALE_BILINEAR, 0 },
        { 8, 8, &src_grad, 1, 1, 0xFFFFFFFFu, 4, 1, 255, NT_SCALE_NEAREST, 0 },
        /* edges and scaling extremes */
        { 16, 16, &src_grad, -3, -3, 5, 5, 0, 255, NT_SCALE_BILINEAR, 0 },
        { 16, 16, &src_grad, 14, -2, 9, 3, 1, 90, NT_SCALE_BILINEAR, 0 },
        { 16, 16, &src_grad, 3, 3, 1, 1, 4, 255, NT_SCALE_NEAREST, 0 },
        { 16, 16, &src_check, 2, 5, 13, 7, 0, 255, NT_SCALE_BILINEAR, 0 },
        { 16, 16, &src_grad, 0, 0, 16, 16, 1000000u, 255, NT_SCALE_NEAREST, 0 },
        { 7, 5, &src_white, -1, 4, 9, 3, 2, 255, NT_SCALE_BILINEAR, 0 },
        /* nt_blit */
        { 8, 8, &src_grad, 2, 3, 0, 0, 0, 255, NT_SCALE_NEAREST, 1 },
        { 8, 8, &src_grad, -1, -2, 0, 0, 0, 128, NT_SCALE_NEAREST, 1 },
        { 8, 8, &src_grad, 6, 5, 0, 0, 0, 255, NT_SCALE_NEAREST, 1 },
        { 8, 8, &src_grad, 100, -100, 0, 0, 0, 255, NT_SCALE_NEAREST, 1 },
        { 8, 8, &src_grad, 2, 2, 0, 0, 0, 0, NT_SCALE_NEAREST, 1 },
        { 8, 8, &src_grad, 2, 2, 0, 0, 0, 300, NT_SCALE_NEAREST, 1 },
    };
    tc t; canvas c; unsigned int k;
    tc_begin(&t, "7_sentinel_sweep");
    for (k = 0; k < sizeof cfg / sizeof cfg[0]; ++k) {
        const sweep *s = &cfg[k];
        long long rx0 = 0, ry0 = 0, rx1 = 0, ry1 = 0;   /* empty reach unless it writes */
        cv_init(&c, s->dw, s->dh);
        if (s->blit) {
            nt_blit(&c.img, s->src, s->x, s->y, s->op);
            if (s->op >= 1 && s->op <= 255) {
                rx0 = s->x; ry0 = s->y; rx1 = rx0 + s->src->w; ry1 = ry0 + s->src->h;
            }
        } else {
            nt_pip p = mk(s->x, s->y, s->w, s->h, s->b, s->op, s->m);
            int ret = nt_pip_place(&c.img, s->src, &p);
            long long x1 = (long long)s->x + s->w, y1 = (long long)s->y + s->h;
            int should_refuse = s->w == 0 || s->h == 0 || x1 > 0x7FFFFFFF || y1 > 0x7FFFFFFF ||
                                s->x >= (int)s->dw || s->y >= (int)s->dh || x1 <= 0 || y1 <= 0;
            chk(&t, "refused", (int)k, 0, (unsigned long long)should_refuse, ret < 0);
            if (!should_refuse) {
                rx0 = (long long)s->x - s->b; ry0 = (long long)s->y - s->b;
                rx1 = x1 + s->b;              ry1 = y1 + s->b;
            }
        }
        chk_untouched_outside(&t, &c, rx0, ry0, rx1, ry1);
    }
    return tc_end(&t);
}

int main(void)
{
    int fails = 0, cases = 0;
    make_sources();
    make_frame_sources();
    if (!frame_alloc()) {
        printf("FAIL: cannot allocate the 8,294,400-byte frame\n");
        return 1;
    }
    cases++; fails += case1();
    cases++; fails += case2();
    cases++; fails += case3();
    cases++; fails += case4();
    cases++; fails += case5();
    cases++; fails += case6();
    cases++; fails += case7();
    cases++; fails += case8();
    cases++; fails += case9();
    cases++; fails += case10();
    cases++; fails += case11();
    cases++; fails += case12();
    cases++; fails += case13();
    cases++; fails += case14();
    cases++; fails += case15();
    cases++; fails += case16();
    cases++; fails += case17();
    bench_frame();
    printf("%s: %d of %d cases failed\n", fails ? "FAIL" : "PASS", fails, cases);
    free(g_frame);
    return fails ? 1 : 0;
}
