/* menu_art_test.c — host test for mod_badge/menu_art.c. Returns 0 on success, 1 on failure.
 * One line per case: PASS/FAIL, case name, expected, actual (the first failing check,
 * or the last check when everything passed).
 *
 * This is the only test in the workspace that links three modules at once, which is why
 * it also pins the pixel-format contract between them. The same colour is checked in all
 * three representations it must take:
 *
 *   nt_canvas / nt_img word   0xEAF2FAFF            (font/atlas.h, pip/compositor.h)
 *   NC01 file bytes           EA F2 FA FF            (R,G,B,A - color.h RGBA8888)
 *   display slot bytes        FA F2 EA FF            (B,G,R,A - color.h BGRA8888)
 *
 * The colour is deliberately asymmetric: a white or grey pixel would pass under any byte
 * order, which is exactly how a rotated-channel bug survives review.
 *
 * NT_TEST_DEPS: font/atlas.c pip/compositor.c color/color.c
 */
#include <stdio.h>
#include <string.h>
#include "menu_art.h"
#include "compositor.h"     /* NT_PIP_OK, for the report check */
#include "color.h"          /* NT_COLOR_OK and the byte-order names */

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
    printf("%s %-44s expected %lld actual %lld  (%s, %d checks)\n",
           t->ok ? "PASS" : "FAIL", t->name, t->exp, t->act, t->what, t->checks);
    return t->ok;
}

/* Caller-owned storage, static so 16 MB of frame does not sit on the stack. */
static unsigned int  icon_px[NT_ART_ICON_PIXELS];
static unsigned int  frame_px[NT_ART_FRAME_PIXELS];
static unsigned char nc01[NT_ART_ICON_BYTES];
static unsigned char bgra[NT_ART_SLOT_BYTES];
static unsigned char ref_slot[NT_ART_SLOT_BYTES];   /* the path pack_slot replaced */

/* 4x2 atlas, 2x2 cells, 'A'..'B'.  A = all 255.  B = [0 255 / 255 255]. */
#define ATLAS_LEN (16 + 4 * 2)
static const unsigned char atlas_src[ATLAS_LEN] = {
    'N', 'T', 'A', '1',
    4, 0,  2, 0,  2, 0,  2, 0,  'A', 0,  2, 0,
    255, 255,   0, 255,
    255, 255, 255, 255,
};

#define TEXT_COLOUR   0xEAF2FAFFu    /* NT_ART_TEXT  */
#define PANEL_COLOUR  0x101823FFu    /* NT_ART_PANEL */
#define BG_COLOUR     0x06090FFFu    /* NT_ART_BG    */
#define ACCENT_COLOUR 0x35E08BFFu    /* NT_ART_ACCENT */

/* Where the icon's label lands: scale 4, centred, so x = (104 - 2*2*4)/2 = 44 and
 * y = (104 - 2*4)/2 - 6 = 42; one glyph cell is 2*4 = 8 pixels wide. */
#define LABEL_X 44u
#define LABEL_Y 42u
#define LABEL_STEP 8u

/* Where the frame's title lands: nt_text at (120, 130), scale 4. */
#define TITLE_X 120u
#define TITLE_Y 130u

/* The conversion pack_slot() used to do, kept here as the test's own reference so the
 * single-pass entry point is compared against an independent implementation rather than
 * against itself: pack each canvas word to R,G,B,A, then swap R and B in place. */
static void ref_pack_rgba(unsigned int v, unsigned char *out)
{
    out[0] = (unsigned char)(v >> 24);
    out[1] = (unsigned char)(v >> 16);
    out[2] = (unsigned char)(v >> 8);
    out[3] = (unsigned char)v;
}

/* Returns the swap's status code; fills out with the old two-pass result. */
static int ref_old_path(const unsigned int *px, unsigned char *out, unsigned int w,
                        unsigned int h)
{
    unsigned long long n = (unsigned long long)w * h, i;
    unsigned long long stride = (unsigned long long)w * 4u;
    nt_color_src src;
    nt_color_dst dst;

    for (i = 0; i < n; i++) ref_pack_rgba(px[i], out + i * 4u);

    src.px = out; src.len = NT_ART_SLOT_BYTES; src.stride = stride; src.w = w; src.h = h;
    dst.px = out; dst.len = NT_ART_SLOT_BYTES; dst.stride = stride; dst.w = w; dst.h = h;
    return nt_color_swap_rb(&dst, &src);
}

static void init_store(nt_art_store *s)
{
    s->icon_px = icon_px;
    s->frame_px = frame_px;
    s->nc01 = nc01;
    s->bgra = bgra;
}

static int build(nt_atlas *a, nt_art_store *s, nt_art_text *t, nt_art_report *r,
                 const char *label, const char *title, const char *detail)
{
    if (nt_atlas_parse(a, atlas_src, ATLAS_LEN) != NT_OK) return -100;
    init_store(s);
    t->label = label;
    t->title = title;
    t->detail = detail;
    return nt_art_build(s, a, t, r);
}

static int case_atlas_fixture(void)
{
    tcase t = { "1 atlas fixture parses", 1, 0, "", 0, 0 };
    nt_atlas a;

    check(&t, "parse", NT_OK, nt_atlas_parse(&a, atlas_src, ATLAS_LEN));
    check(&t, "cell_w", 2, a.cell_w);
    check(&t, "cell_h", 2, a.cell_h);
    check(&t, "count", 2, a.count);
    check(&t, "advance \"AB\" scale 4", 16, nt_text_width(&a, "AB", 4));
    return report(&t);
}

static int case_build(void)
{
    tcase t = { "2 nt_art_build fills both artefacts", 1, 0, "", 0, 0 };
    nt_atlas a;
    nt_art_store s;
    nt_art_text tx;
    nt_art_report r;
    int rc;

    rc = build(&a, &s, &tx, &r, "AB", "AB", "AB");
    check(&t, "rc", NT_ART_OK, rc);
    check(&t, "icon_px_count", NT_ART_ICON_PIXELS, r.icon_px_count);
    check(&t, "frame_px_count", (long long)NT_ART_FRAME_PIXELS, r.frame_px_count);
    check(&t, "nc01_bytes", NT_ART_ICON_BYTES, r.nc01_bytes);
    check(&t, "slot_bytes", (long long)NT_ART_SLOT_BYTES, r.slot_bytes);
    check(&t, "icon_advance", 16, r.icon_advance);
    check(&t, "title_advance", 16, r.title_advance);
    check(&t, "detail_advance", 8, r.detail_advance);
    check(&t, "pip_rc", NT_PIP_OK, r.pip_rc);
    check(&t, "swap_rc", NT_COLOR_OK, r.swap_rc);
    return report(&t);
}

static int case_nc01(void)
{
    tcase t = { "3 NC01 header and R,G,B,A pixel order", 1, 0, "", 0, 0 };
    nt_atlas a;
    nt_art_store s;
    nt_art_text tx;
    nt_art_report r;
    const unsigned char *px0, *px_label;
    unsigned long long label_off;

    check(&t, "build", NT_ART_OK, build(&a, &s, &tx, &r, "AB", "AB", "AB"));
    check(&t, "magic", 0, memcmp(nc01, "NC01", 4));
    check(&t, "width u32le", NT_ART_ICON_W, (long long)nc01[4] | ((long long)nc01[5] << 8));
    check(&t, "height u32le", NT_ART_ICON_H, (long long)nc01[8] | ((long long)nc01[9] << 8));

    /* Pixel (0,0) is the accent bar: word 0x35E08BFF must be stored R,G,B,A. */
    px0 = nc01 + NT_ART_NC01_HDR;
    check(&t, "pixel(0,0) R", 0x35, px0[0]);
    check(&t, "pixel(0,0) G", 0xE0, px0[1]);
    check(&t, "pixel(0,0) B", 0x8B, px0[2]);
    check(&t, "pixel(0,0) A", 0xFF, px0[3]);

    /* The label glyph: same colour, and it proves the canvas was read at the right word. */
    label_off = NT_ART_NC01_HDR + ((unsigned long long)LABEL_Y * NT_ART_ICON_W + LABEL_X) * 4u;
    px_label = nc01 + label_off;
    check(&t, "label R", 0xEA, px_label[0]);
    check(&t, "label G", 0xF2, px_label[1]);
    check(&t, "label B", 0xFA, px_label[2]);
    check(&t, "label A", 0xFF, px_label[3]);
    return report(&t);
}

static int case_canvas_word(void)
{
    tcase t = { "4 frame is the nt_canvas word 0xRRGGBBAA", 1, 0, "", 0, 0 };
    nt_atlas a;
    nt_art_store s;
    nt_art_text tx;
    nt_art_report r;

    check(&t, "build", NT_ART_OK, build(&a, &s, &tx, &r, "AB", "AB", "AB"));
    check(&t, "frame (0,0) == NT_ART_BG word", BG_COLOUR, frame_px[0]);
    check(&t, "frame title pixel == NT_ART_TEXT word", TEXT_COLOUR,
          frame_px[TITLE_Y * NT_ART_FRAME_W + TITLE_X]);
    check(&t, "icon (0,0) == NT_ART_ACCENT word", ACCENT_COLOUR, icon_px[0]);
    check(&t, "icon (0,5) == NT_ART_PANEL word", PANEL_COLOUR, icon_px[5 * NT_ART_ICON_W]);
    check(&t, "icon label pixel == NT_ART_TEXT word", TEXT_COLOUR,
          icon_px[LABEL_Y * NT_ART_ICON_W + LABEL_X]);
    /* B's cell starts with coverage 0, so the second glyph must not paint that pixel. */
    check(&t, "icon second glyph pixel unpainted", PANEL_COLOUR,
          icon_px[LABEL_Y * NT_ART_ICON_W + LABEL_X + LABEL_STEP]);
    return report(&t);
}

static int case_slot_bytes(void)
{
    tcase t = { "5 display slot is B,G,R,A", 1, 0, "", 0, 0 };
    nt_atlas a;
    nt_art_store s;
    nt_art_text tx;
    nt_art_report r;
    const unsigned char *bg, *title;
    unsigned long long title_off;

    check(&t, "build", NT_ART_OK, build(&a, &s, &tx, &r, "AB", "AB", "AB"));
    bg = bgra;                                     /* pixel (0,0) */
    check(&t, "slot(0,0) B", 0x0F, bg[0]);
    check(&t, "slot(0,0) G", 0x09, bg[1]);
    check(&t, "slot(0,0) R", 0x06, bg[2]);
    check(&t, "slot(0,0) A", 0xFF, bg[3]);

    title_off = ((unsigned long long)TITLE_Y * NT_ART_FRAME_W + TITLE_X) * 4u;
    title = bgra + title_off;
    check(&t, "slot title B", 0xFA, title[0]);
    check(&t, "slot title G", 0xF2, title[1]);
    check(&t, "slot title R", 0xEA, title[2]);
    check(&t, "slot title A", 0xFF, title[3]);

    /* A rotate or a no-op conversion would leave one of the two channel orders above
     * equal to the other; they must differ in bytes 0 and 2. */
    check(&t, "slot and canvas differ at byte 0", 1, title[0] != 0xEA);
    check(&t, "slot and canvas differ at byte 2", 1, title[2] != 0xFA);
    return report(&t);
}

static int case_refusals(void)
{
    tcase t = { "6 refusals write nothing", 1, 0, "", 0, 0 };
    nt_atlas a;
    nt_art_store s;
    nt_art_text tx;
    nt_art_report r;
    static char long_title[NT_ART_TITLE_MAX + 2];
    static char long_detail[NT_ART_DETAIL_MAX + 2];

    memset(long_title, 'A', NT_ART_TITLE_MAX + 1);
    long_title[NT_ART_TITLE_MAX + 1] = 0;
    memset(long_detail, 'A', NT_ART_DETAIL_MAX + 1);
    long_detail[NT_ART_DETAIL_MAX + 1] = 0;

    check(&t, "parse", NT_OK, nt_atlas_parse(&a, atlas_src, ATLAS_LEN));
    init_store(&s);
    tx.label = "AB"; tx.title = "AB"; tx.detail = "AB";

    check(&t, "NULL store", NT_ART_E_NULL, nt_art_build(NULL, &a, &tx, &r));
    check(&t, "NULL atlas", NT_ART_E_NULL, nt_art_build(&s, NULL, &tx, &r));
    check(&t, "NULL text", NT_ART_E_NULL, nt_art_build(&s, &a, NULL, &r));
    check(&t, "NULL report", NT_ART_E_NULL, nt_art_build(&s, &a, &tx, NULL));

    s.bgra = NULL;
    check(&t, "NULL slot buffer", NT_ART_E_NULL, nt_art_build(&s, &a, &tx, &r));
    init_store(&s);

    /* Every text check happens before the first write, so a refusal leaves nothing behind. */
    memset(nc01, 0xA5, sizeof nc01);
    memset(bgra, 0xA5, sizeof bgra);
    tx.label = "";
    check(&t, "empty label", NT_ART_E_TEXT, nt_art_build(&s, &a, &tx, &r));
    tx.label = "ABCDE";
    check(&t, "label over 4 bytes", NT_ART_E_TEXT, nt_art_build(&s, &a, &tx, &r));
    check(&t, "nc01 first byte untouched", 0xA5, nc01[0]);
    check(&t, "nc01 last byte untouched", 0xA5, nc01[NT_ART_ICON_BYTES - 1]);
    check(&t, "bgra first byte untouched", 0xA5, bgra[0]);
    check(&t, "bgra last byte untouched", 0xA5, bgra[NT_ART_SLOT_BYTES - 1]);

    tx.label = "AB"; tx.title = "";
    check(&t, "empty title", NT_ART_E_TEXT, nt_art_build(&s, &a, &tx, &r));
    tx.title = long_title;
    check(&t, "title over 32 bytes", NT_ART_E_TEXT, nt_art_build(&s, &a, &tx, &r));
    tx.title = "AB"; tx.detail = "";
    check(&t, "empty detail", NT_ART_E_TEXT, nt_art_build(&s, &a, &tx, &r));
    tx.detail = long_detail;
    check(&t, "detail over 64 bytes", NT_ART_E_TEXT, nt_art_build(&s, &a, &tx, &r));
    return report(&t);
}

static int case_strnlen(void)
{
    tcase t = { "7 nt_art_strnlen bounds a field", 1, 0, "", 0, 0 };

    check(&t, "NULL is max+1", 5, nt_art_strnlen(NULL, 4));
    check(&t, "empty", 0, nt_art_strnlen("", 4));
    check(&t, "under max", 2, nt_art_strnlen("AB", 4));
    check(&t, "at max", 4, nt_art_strnlen("ABCD", 4));
    check(&t, "over max", 5, nt_art_strnlen("ABCDE", 4));
    return report(&t);
}

static int case_single_pass(void)
{
    tcase t = { "8 single pass == pack-then-swap", 1, 0, "", 0, 0 };
    nt_atlas a;
    nt_art_store s;
    nt_art_text tx;
    nt_art_report r;
    const unsigned char *canvas = (const unsigned char *)frame_px;
    unsigned long long i, n = (unsigned long long)NT_ART_FRAME_PIXELS;
    long long differing = 0, broken = 0;

    /* pack_slot() now hands the canvas to nt_color_canvas_to_bgra() directly. */
    check(&t, "build", NT_ART_OK, build(&a, &s, &tx, &r, "AB", "AB", "AB"));

    /* 1. differential: rebuild the payload with the replaced two-pass path and compare. */
    check(&t, "reference path rc", NT_COLOR_OK,
          ref_old_path(frame_px, ref_slot, NT_ART_FRAME_W, NT_ART_FRAME_H));
    for (i = 0; i < NT_ART_SLOT_BYTES; i++) differing += bgra[i] != ref_slot[i];
    check(&t, "bytes differing from the old path", 0, differing);

    /* 2. structural: the contract itself, checked on every pixel of the frame independently
     * of the old path. Host and target are both little-endian (host x86-64, target
     * aarch64), so the canvas word 0xRRGGBBAA occupies A,B,G,R and the sink must be the
     * one-byte rotate of it: sink = B,G,R,A. */
    for (i = 0; i < n; i++) {
        const unsigned char *c = canvas + i * 4u;
        const unsigned char *b = bgra + i * 4u;
        broken += (b[0] != c[1]) + (b[1] != c[2]) + (b[2] != c[3]) + (b[3] != c[0]);
    }
    check(&t, "lane comparisons failing", 0, broken);

    /* 3. and the pinned asymmetric colour, in both directions, so a change in the colour
     * constants cannot silently make 1 and 2 vacuous. */
    check(&t, "frame title still 0xEAF2FAFF", (long long)TEXT_COLOUR,
          (long long)frame_px[TITLE_Y * NT_ART_FRAME_W + TITLE_X]);
    {
        unsigned long long off = ((unsigned long long)TITLE_Y * NT_ART_FRAME_W + TITLE_X) * 4u;
        check(&t, "sink title B", 0xFA, bgra[off + 0]);
        check(&t, "sink title G", 0xF2, bgra[off + 1]);
        check(&t, "sink title R", 0xEA, bgra[off + 2]);
        check(&t, "sink title A", 0xFF, bgra[off + 3]);
    }
    return report(&t);
}

int main(void)
{
    int pass = 0, total = 8;
    pass += case_atlas_fixture();
    pass += case_build();
    pass += case_nc01();
    pass += case_canvas_word();
    pass += case_slot_bytes();
    pass += case_refusals();
    pass += case_strnlen();
    pass += case_single_pass();
    printf("%d/%d cases passed\n", pass, total);
    return pass == total ? 0 : 1;
}
