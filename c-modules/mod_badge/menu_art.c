/* menu_art.c — see menu_art.h. Pure C11: no libc, no allocation, no syscalls. */

#include "menu_art.h"
#include "color.h"
#include "compositor.h"

/* Palette, 0xRRGGBBAA — the canvas value order atlas.h fixes for nt_canvas. */
#define NT_ART_BG     0x06090FFFu
#define NT_ART_PANEL  0x101823FFu
#define NT_ART_ACCENT 0x35E08BFFu
#define NT_ART_TEXT   0xEAF2FAFFu
#define NT_ART_DIM     0x8FA0B4FFu

unsigned int nt_art_strnlen(const char *s, unsigned int max)
{
    unsigned int n = 0;
    if (!s) return max + 1u;                 /* a NULL field is "too long" for callers */
    while (n <= max && s[n]) n++;
    return n;
}

/* Row-major rectangle fill, clipped to the canvas. Not a pixel-format operation: it
 * writes one already-packed 0xRRGGBBAA value, which is what nt_fill does for a whole
 * canvas (atlas.c) and what nt_pip_place does per pixel (compositor.c). */
static void fill_rect(nt_canvas *c, int x, int y, int w, int h, unsigned int rgba)
{
    int x0 = x < 0 ? 0 : x;
    int y0 = y < 0 ? 0 : y;
    int x1 = x + w > (int)c->w ? (int)c->w : x + w;
    int y1 = y + h > (int)c->h ? (int)c->h : y + h;
    int dy, dx;

    for (dy = y0; dy < y1; dy++) {
        unsigned int *row = c->px + (unsigned int)dy * c->w;
        for (dx = x0; dx < x1; dx++) row[dx] = rgba;
    }
}

/* Largest integer scale <= want at which `len` glyphs still fit in `span` pixels, or 0
 * when not even scale 1 fits. */
static int fit_scale(const nt_atlas *a, unsigned int len, unsigned int want, unsigned int span)
{
    int s;
    if (len == 0u || a->cell_w == 0u) return 0;
    for (s = (int)want; s > 1; s--) {
        if ((unsigned long long)a->cell_w * len * (unsigned int)s <= span) return s;
    }
    return ((unsigned long long)a->cell_w * len <= span) ? 1 : 0;
}

/* Centred text; returns the advance, or a negative NT_E_* code. */
static int draw_centred(nt_canvas *c, const nt_atlas *a, int y, const char *s,
                        unsigned int rgba, int scale)
{
    int w = nt_text_width(a, s, scale);
    int x;
    if (w < 0) return w;
    x = ((int)c->w - w) / 2;
    if (x < 0) return NT_ART_E_LIMIT;
    return nt_text(c, a, x, y, s, rgba, scale);
}

/* Pack one 0xRRGGBBAA canvas pixel as RGBA8888 in increasing address order, the order
 * color.h names and the order the shipped .rgba icons use (natartos_icon_doom.rgba
 * starts 0c 08 06 ff = R 12, G 8, B 6, A 255). */
static void pack_rgba(unsigned int v, unsigned char *out)
{
    out[0] = (unsigned char)(v >> 24);
    out[1] = (unsigned char)(v >> 16);
    out[2] = (unsigned char)(v >> 8);
    out[3] = (unsigned char)v;
}

static void put_u32le(unsigned char *out, unsigned int v)
{
    out[0] = (unsigned char)v;
    out[1] = (unsigned char)(v >> 8);
    out[2] = (unsigned char)(v >> 16);
    out[3] = (unsigned char)(v >> 24);
}

/* NC01: 12-byte header (magic, u32 width, u32 height) then width * height RGBA8888
 * pixels. Derived, not guessed: xxd of the shipped icon gives "4e43 3031 6800 0000
 * 6800 0000" followed by 0c 08 06 ff..., and 12 + 104*104*4 == that file's 43276 bytes. */
static void encode_nc01(unsigned char *out, const unsigned int *px,
                        unsigned int w, unsigned int h)
{
    unsigned int i, n = w * h;

    out[0] = 'N'; out[1] = 'C'; out[2] = '0'; out[3] = '1';
    put_u32le(out + 4, w);
    put_u32le(out + 8, h);
    for (i = 0; i < n; i++) pack_rgba(px[i], out + NT_ART_NC01_HDR + (unsigned long)i * 4u);
}

/* The icon: panels, a label at the largest scale that fits, and a caption. */
static int build_icon(nt_canvas *c, const nt_atlas *a, const char *label,
                      int *label_advance)
{
    unsigned int label_len = nt_art_strnlen(label, NT_ART_LABEL_MAX);
    int scale, adv, y;

    if (label_len == 0u || label_len > NT_ART_LABEL_MAX) return NT_ART_E_TEXT;

    nt_fill(c, NT_ART_PANEL);
    fill_rect(c, 0, 0, NT_ART_ICON_W, 5, NT_ART_ACCENT);
    fill_rect(c, 0, NT_ART_ICON_H - 5, NT_ART_ICON_W, 5, NT_ART_ACCENT);

    scale = fit_scale(a, label_len, 4u, NT_ART_ICON_W - 8u);
    if (scale == 0) return NT_ART_E_LIMIT;
    y = ((int)NT_ART_ICON_H - (int)a->cell_h * scale) / 2 - 6;
    adv = draw_centred(c, a, y < 0 ? 0 : y, label, NT_ART_TEXT, scale);
    if (adv < 0) return adv;
    *label_advance = adv;

    y = (int)NT_ART_ICON_H - (int)a->cell_h - 7;
    adv = draw_centred(c, a, y, "NATARTOS", NT_ART_DIM, 1);
    if (adv < 0) return adv;
    return NT_ART_OK;
}

/* The frame: a heading, a rule, the icon scaled up through pip, and captions. */
static int build_frame(nt_canvas *c, const nt_atlas *a, const nt_art_text *t,
                       const unsigned int *icon_px, nt_art_report *r)
{
    nt_canvas icon_canvas;
    nt_img dst, src;
    nt_pip p;
    int adv;

    nt_fill(c, NT_ART_BG);
    fill_rect(c, 120, 300, 1680, 2, NT_ART_ACCENT);

    adv = nt_text(c, a, 120, 130, t->title, NT_ART_TEXT, 4);
    if (adv < 0) return adv;
    r->title_advance = adv;

    adv = nt_text(c, a, 120, 230, t->detail, NT_ART_DIM, 2);
    if (adv < 0) return adv;
    r->detail_advance = adv;

    nt_canvas_init(&icon_canvas, (unsigned int *)icon_px, NT_ART_ICON_W, NT_ART_ICON_H);
    dst.w = c->w; dst.h = c->h; dst.px = c->px;
    src.w = icon_canvas.w; src.h = icon_canvas.h; src.px = icon_canvas.px;
    p.x = 120; p.y = 340; p.w = 416; p.h = 416;
    p.border = 6; p.border_rgba = NT_ART_ACCENT;
    p.opacity = 255; p.mode = NT_SCALE_BILINEAR;
    r->pip_rc = nt_pip_place(&dst, &src, &p);
    if (r->pip_rc != NT_PIP_OK) return NT_ART_E_LOGIC;

    adv = nt_text(c, a, 600, 380, "slot 1920x1080 BGRA", NT_ART_TEXT, 2);
    if (adv < 0) return adv;
    adv = nt_text(c, a, 600, 430, "icon NC01 104x104", NT_ART_DIM, 2);
    if (adv < 0) return adv;
    adv = nt_text(c, a, 120, 820, "natartos mod_badge", NT_ART_DIM, 2);
    if (adv < 0) return adv;
    return NT_ART_OK;
}

/* u32 canvas -> the display sink in one pass, through the one color.h entry point that
 * speaks the canvas word order. The canvas buffer is handed over as bytes (A,B,G,R per
 * pixel, stride w*4) and color.c writes B,G,R,A, which is what fb_receiver hands the
 * display. No intermediate pack, no second pass: menu_art_test.c compares this against
 * the old per-pixel pack + nt_color_swap_rb path over a whole frame and requires byte
 * equality, so the single pass is proven equal rather than assumed. */
static int pack_slot(nt_canvas *frame, unsigned char *bgra, nt_art_report *r)
{
    nt_color_src src;
    nt_color_dst dst;
    unsigned long long stride = (unsigned long long)frame->w * 4u;
    unsigned long long len = (unsigned long long)frame->h * stride;

    src.px = (const unsigned char *)frame->px;
    src.len = len; src.stride = stride; src.w = frame->w; src.h = frame->h;
    dst.px = bgra;
    dst.len = len; dst.stride = stride; dst.w = frame->w; dst.h = frame->h;

    r->swap_rc = nt_color_canvas_to_bgra(&dst, &src);
    if (r->swap_rc != NT_COLOR_OK) return NT_ART_E_LOGIC;
    return NT_ART_OK;
}

int nt_art_build(const nt_art_store *s, const nt_atlas *a, const nt_art_text *t,
                 nt_art_report *r)
{
    nt_canvas icon, frame;
    unsigned int title_len, detail_len;
    int rc;

    if (!s || !a || !t || !r) return NT_ART_E_NULL;
    if (!s->icon_px || !s->frame_px || !s->nc01 || !s->bgra) return NT_ART_E_NULL;

    r->icon_px_count = 0u; r->frame_px_count = 0u;
    r->icon_advance = 0; r->title_advance = 0; r->detail_advance = 0;
    r->pip_rc = NT_PIP_OK; r->swap_rc = NT_COLOR_OK;
    r->nc01_bytes = 0u; r->slot_bytes = 0u;

    title_len = nt_art_strnlen(t->title, NT_ART_TITLE_MAX);
    detail_len = nt_art_strnlen(t->detail, NT_ART_DETAIL_MAX);
    if (title_len == 0u || title_len > NT_ART_TITLE_MAX) return NT_ART_E_TEXT;
    if (detail_len == 0u || detail_len > NT_ART_DETAIL_MAX) return NT_ART_E_TEXT;

    nt_canvas_init(&icon, s->icon_px, NT_ART_ICON_W, NT_ART_ICON_H);
    rc = build_icon(&icon, a, t->label, &r->icon_advance);
    if (rc != NT_ART_OK) return rc;
    r->icon_px_count = icon.w * icon.h;
    encode_nc01(s->nc01, s->icon_px, icon.w, icon.h);
    r->nc01_bytes = NT_ART_ICON_BYTES;

    nt_canvas_init(&frame, s->frame_px, NT_ART_FRAME_W, NT_ART_FRAME_H);
    rc = build_frame(&frame, a, t, s->icon_px, r);
    if (rc != NT_ART_OK) return rc;
    r->frame_px_count = frame.w * frame.h;

    rc = pack_slot(&frame, s->bgra, r);
    if (rc != NT_ART_OK) return rc;
    r->slot_bytes = NT_ART_SLOT_BYTES;
    return NT_ART_OK;
}
