/* atlas.c — see atlas.h. Freestanding: no libc, no allocation. */
#include "atlas.h"

#define NT_HDR_LEN 16ull
#define NT_INT_MAX 0x7fffffff

static unsigned int rd16(const unsigned char *p)
{
    return (unsigned int)p[0] | ((unsigned int)p[1] << 8);
}

/* Derives the glyph grid described by docs/FORMATS.md section 1: cells_per_row cells
 * across (width / cell_w, always >= 1 once cell_w <= width), then
 * rows = ceil(count / cells_per_row). The grid must still fit the declared height.
 *
 * Used by both nt_atlas_parse and check_atlas so a hand-built atlas is held to exactly
 * the same layout rules as a parsed one. On success writes *cells_per_row / *rows (either
 * pointer may be NULL) and returns NT_OK; otherwise returns the NT_E_* code to report. */
static int grid_layout(unsigned int width, unsigned int height,
                       unsigned int cell_w, unsigned int cell_h, unsigned int count,
                       unsigned int *cells_per_row, unsigned int *rows)
{
    unsigned int per_row, r;

    if (cell_w == 0 || cell_h == 0) return NT_E_CELL;
    if (count == 0) return NT_E_COUNT;
    if (cell_h > height) return NT_E_CELL_H;
    if (cell_w > width) return NT_E_SPAN;                 /* not one whole cell fits across */
    per_row = width / cell_w;                            /* >= 1 here */
    r = count / per_row + (count % per_row != 0);
    if ((unsigned long long)r * cell_h > height) return NT_E_SPAN;

    if (cells_per_row) *cells_per_row = per_row;
    if (rows) *rows = r;
    return NT_OK;
}

int nt_atlas_parse(nt_atlas *out, const unsigned char *data, unsigned long len)
{
    unsigned int w, h, cw, ch, first, count;
    int rc;

    if (!out || !data) return NT_E_NULL;
    if ((unsigned long long)len < NT_HDR_LEN) return NT_E_SHORT;
    if (data[0] != 'N' || data[1] != 'T' || data[2] != 'A' || data[3] != '1') return NT_E_MAGIC;

    w = rd16(data + 4);
    h = rd16(data + 6);
    cw = rd16(data + 8);
    ch = rd16(data + 10);
    first = rd16(data + 12);
    count = rd16(data + 14);

    if (w == 0) return NT_E_WIDTH;
    if (h == 0) return NT_E_HEIGHT;
    rc = grid_layout(w, h, cw, ch, count, 0, 0);
    if (rc != NT_OK) return rc;
    if ((unsigned long long)len != NT_HDR_LEN + (unsigned long long)h * w) return NT_E_LENGTH;

    out->width = w;
    out->height = h;
    out->cell_w = cw;
    out->cell_h = ch;
    out->first = first;
    out->count = count;
    out->stride = w;
    out->bits = data + NT_HDR_LEN;
    return NT_OK;
}

void nt_canvas_init(nt_canvas *c, unsigned int *px, unsigned int w, unsigned int h)
{
    if (!c) return;
    c->px = px;
    c->w = px ? w : 0;
    c->h = px ? h : 0;
}

void nt_fill(nt_canvas *c, unsigned int rgba)
{
    unsigned long long i, n;

    if (!c || !c->px) return;
    n = (unsigned long long)c->w * c->h;
    for (i = 0; i < n; i++) c->px[i] = rgba;
}

/* Re-checks an atlas that may have been built by hand rather than by nt_atlas_parse,
 * so every glyph read stays inside height rows of stride bytes. The grid rules are the
 * same ones nt_atlas_parse applies, via grid_layout. */
static int check_atlas(const nt_atlas *a)
{
    int rc;

    if (!a || !a->bits) return NT_E_NULL;
    rc = grid_layout(a->width, a->height, a->cell_w, a->cell_h, a->count, 0, 0);
    if (rc != NT_OK) return rc;
    if (a->stride < a->width) return NT_E_ATLAS;
    return NT_OK;
}

/* Byte offset of glyph index within a->bits: row-major cells, cells_per_row across. */
static unsigned long long glyph_offset(const nt_atlas *a, unsigned int index,
                                       unsigned int cells_per_row)
{
    unsigned int row = index / cells_per_row;
    unsigned int col = index % cells_per_row;

    return (unsigned long long)row * a->cell_h * a->stride + (unsigned long long)col * a->cell_w;
}

static int in_range(const nt_atlas *a, unsigned int cp)
{
    return cp >= a->first && cp - a->first < a->count;
}

int nt_text_width(const nt_atlas *a, const char *s, int scale)
{
    const unsigned char *p;
    int adv, total = 0;
    int rc = check_atlas(a);

    if (rc != NT_OK) return rc;
    if (!s) return NT_E_NULL;
    if (scale < 1) return NT_E_SCALE;
    if ((unsigned int)scale > NT_INT_MAX / a->cell_w) return NT_E_RANGE;
    adv = (int)a->cell_w * scale;

    for (p = (const unsigned char *)s; *p; p++) {
        if (total > NT_INT_MAX - adv) return NT_E_RANGE;
        total += adv;
    }
    return total;
}

/* dst = (src * a + dst * (255 - a)) / 255, rounded. */
static unsigned int mix(unsigned int s, unsigned int d, unsigned int a)
{
    return (s * a + d * (255u - a) + 127u) / 255u;
}

/* Colour channels blend toward the text colour; the alpha channel composites "over"
 * (source alpha 255 weighted by a), so a == 0 leaves the pixel exactly as it was. */
static unsigned int blend(unsigned int dst, unsigned int src, unsigned int a)
{
    unsigned int r = mix(src >> 24, dst >> 24, a);
    unsigned int g = mix((src >> 16) & 0xffu, (dst >> 16) & 0xffu, a);
    unsigned int b = mix((src >> 8) & 0xffu, (dst >> 8) & 0xffu, a);
    unsigned int al = mix(255u, dst & 0xffu, a);
    return (r << 24) | (g << 16) | (b << 8) | al;
}

int nt_text(nt_canvas *c, const nt_atlas *a, int x, int y, const char *s, unsigned int rgba, int scale)
{
    const unsigned char *p;
    unsigned int ca = rgba & 0xffu;
    unsigned int per_row;
    long long pen, adv, gh, cw, ch;
    int total = nt_text_width(a, s, scale);   /* validates a, s and scale first */

    if (total < 0) return total;
    if (!c || !c->px) return NT_E_NULL;

    /* nt_text_width already ran check_atlas, so the grid is valid: per_row >= 1 and the
     * last occupied cell row ends at or above a->height. */
    per_row = a->width / a->cell_w;
    adv = (long long)a->cell_w * scale;
    gh = (long long)a->cell_h * scale;
    cw = c->w;
    ch = c->h;

    for (p = (const unsigned char *)s, pen = x; *p; p++, pen += adv) {
        const unsigned char *glyph;
        long long x0, x1, y0, y1, dx, dy;

        if (!in_range(a, *p) || ca == 0) continue;

        /* clip the scaled cell [pen, pen+adv) x [y, y+gh) against [0, w) x [0, h) */
        x0 = pen < 0 ? 0 : pen;
        x1 = pen + adv > cw ? cw : pen + adv;
        y0 = y < 0 ? 0 : y;
        y1 = (long long)y + gh > ch ? ch : (long long)y + gh;
        if (x0 >= x1 || y0 >= y1) continue;

        glyph = a->bits + glyph_offset(a, *p - a->first, per_row);
        for (dy = y0; dy < y1; dy++) {
            const unsigned char *src = glyph + (unsigned long long)((dy - y) / scale) * a->stride;
            unsigned int *dst = c->px + (unsigned long long)dy * c->w;
            for (dx = x0; dx < x1; dx++) {
                unsigned int k = ((unsigned int)src[(dx - pen) / scale] * ca + 127u) / 255u;
                if (k) dst[dx] = blend(dst[dx], rgba, k);
            }
        }
    }
    return total;
}
