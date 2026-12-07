/* compositor.c — see compositor.h. Freestanding: no libc, no allocation, no floats.
 * <stddef.h> is a freestanding header; it is used only for size_t, the pointer-sized
 * integer the alignment test needs. */
#include <stddef.h>
#include "compositor.h"

typedef unsigned long long u64;
typedef long long i64;

#define NT_INT_MAX ((i64)(~0u >> 1))

/* Per-lane blend of s over d at constant alpha a (0..255), rounded exactly:
 * t = s*a + d*(255-a) + 128 <= 65153, and (t + (t >> 8)) >> 8 == round((t-128) / 255). */
static unsigned int blend(unsigned int s, unsigned int d, unsigned int a)
{
    unsigned int out = 0u, sh;
    if (a == 255u) return s;
    if (a == 0u) return d;
    for (sh = 0u; sh < 32u; sh += 8u) {
        unsigned int t = ((s >> sh) & 0xFFu) * a + ((d >> sh) & 0xFFu) * (255u - a) + 128u;
        out |= (((t + (t >> 8)) >> 8) & 0xFFu) << sh;
    }
    return out;
}

/* Map destination index i of n onto a source of length m (corner centres onto corner
 * centres): position = i * (m-1) / (n-1), split into integer index and 8-bit fraction.
 * Overflow: i < n <= 0xFFFFFFFF and m-1 < 0xFFFFFFFF, so i*(m-1) < 2^64; rem < n-1 < 2^32,
 * so rem*256 < 2^40. The result satisfies idx <= m-1, and frac > 0 only when idx < m-1. */
static void map_pos(u64 i, u64 n, u64 m, unsigned int *idx, unsigned int *frac)
{
    u64 q, d, ip, rem, f;
    if (n <= 1u || m <= 1u) { *idx = 0u; *frac = 0u; return; }
    d = n - 1u;
    q = i * (m - 1u);
    ip = q / d;
    rem = q % d;
    f = (rem * 256u + d / 2u) / d;
    if (f >= 256u) { ip += 1u; f = 0u; }
    *idx = (unsigned int)ip;
    *frac = (unsigned int)f;
}

static unsigned int sample_nearest(const nt_img *src, unsigned int ix, unsigned int fx,
                                   unsigned int iy, unsigned int fy)
{
    if (fx >= 128u && ix + 1u < src->w) ix += 1u;
    if (fy >= 128u && iy + 1u < src->h) iy += 1u;
    return src->px[(u64)iy * src->w + ix];
}

static unsigned int sample_bilinear(const nt_img *src, unsigned int ix, unsigned int fx,
                                    unsigned int iy, unsigned int fy)
{
    unsigned int ix1 = (ix + 1u < src->w) ? ix + 1u : ix;
    unsigned int iy1 = (iy + 1u < src->h) ? iy + 1u : iy;
    const unsigned int *r0 = src->px + (u64)iy * src->w;
    const unsigned int *r1 = src->px + (u64)iy1 * src->w;
    unsigned int p00 = r0[ix], p10 = r0[ix1], p01 = r1[ix], p11 = r1[ix1];
    unsigned int out = 0u, sh;
    for (sh = 0u; sh < 32u; sh += 8u) {
        /* top, bot <= 255*256; v <= 255*65536: fits in 32 bits. */
        unsigned int top = ((p00 >> sh) & 0xFFu) * (256u - fx) + ((p10 >> sh) & 0xFFu) * fx;
        unsigned int bot = ((p01 >> sh) & 0xFFu) * (256u - fx) + ((p11 >> sh) & 0xFFu) * fx;
        unsigned int v = top * (256u - fy) + bot * fy;
        out |= (((v + 32768u) >> 16) & 0xFFu) << sh;
    }
    return out;
}

static i64 clamp64(i64 v, i64 lo, i64 hi)
{
    return v < lo ? lo : (v > hi ? hi : v);
}

int nt_pip_place(nt_img *dst, const nt_img *src, const nt_pip *p)
{
    i64 ix0, iy0, ix1, iy1, cx0, cy0, cx1, cy1, xx, yy;

    /* All validation happens before the first write. */
    if (!dst || !src || !p || !dst->px || !src->px) return NT_PIP_E_NULL;
    if (dst->w == 0u || dst->h == 0u) return NT_PIP_E_DST_EMPTY;
    if (src->w == 0u || src->h == 0u) return NT_PIP_E_SRC_EMPTY;
    if (p->w == 0u || p->h == 0u) return NT_PIP_E_SIZE;
    if (p->opacity > 255u) return NT_PIP_E_OPACITY;
    if (p->mode != NT_SCALE_NEAREST && p->mode != NT_SCALE_BILINEAR) return NT_PIP_E_MODE;

    ix0 = p->x;
    iy0 = p->y;
    ix1 = ix0 + (i64)p->w;              /* exact in 64 bits; int overflow refused below */
    iy1 = iy0 + (i64)p->h;
    if (ix1 > NT_INT_MAX || iy1 > NT_INT_MAX) return NT_PIP_E_OVERFLOW;
    if (ix0 >= (i64)dst->w || iy0 >= (i64)dst->h || ix1 <= 0 || iy1 <= 0)
        return NT_PIP_E_OFFCANVAS;

    /* Border: [x-b, x+w+b) x [y-b, y+h+b) minus the inset, clipped to dst, opaque. */
    if (p->border != 0u) {
        i64 b = (i64)p->border;
        i64 bx0 = clamp64(ix0 - b, 0, (i64)dst->w), bx1 = clamp64(ix1 + b, 0, (i64)dst->w);
        i64 by0 = clamp64(iy0 - b, 0, (i64)dst->h), by1 = clamp64(iy1 + b, 0, (i64)dst->h);
        for (yy = by0; yy < by1; ++yy) {
            unsigned int *row = dst->px + (u64)yy * dst->w;
            int in_y = (yy >= iy0 && yy < iy1);
            for (xx = bx0; xx < bx1; ++xx) {
                if (in_y && xx >= ix0 && xx < ix1) continue;
                row[xx] = p->border_rgba;
            }
        }
    }

    if (p->opacity == 0u) return NT_PIP_OK;   /* inset is a no-op: write nothing */

    cx0 = clamp64(ix0, 0, (i64)dst->w);
    cx1 = clamp64(ix1, 0, (i64)dst->w);
    cy0 = clamp64(iy0, 0, (i64)dst->h);
    cy1 = clamp64(iy1, 0, (i64)dst->h);
    for (yy = cy0; yy < cy1; ++yy) {
        unsigned int sy, fy;
        unsigned int *row = dst->px + (u64)yy * dst->w;
        map_pos((u64)(yy - iy0), p->h, src->h, &sy, &fy);
        for (xx = cx0; xx < cx1; ++xx) {
            unsigned int sx, fx, s;
            map_pos((u64)(xx - ix0), p->w, src->w, &sx, &fx);
            s = (p->mode == NT_SCALE_BILINEAR) ? sample_bilinear(src, sx, fx, sy, fy)
                                               : sample_nearest(src, sx, fx, sy, fy);
            row[xx] = blend(s, row[xx], p->opacity);
        }
    }
    return NT_PIP_OK;
}

void nt_blit(nt_img *dst, const nt_img *src, int x, int y, unsigned int opacity)
{
    i64 x0 = x, y0 = y, cx0, cy0, cx1, cy1, xx, yy;

    if (!dst || !src || !dst->px || !src->px) return;
    if (dst->w == 0u || dst->h == 0u || src->w == 0u || src->h == 0u) return;
    if (opacity == 0u || opacity > 255u) return;

    cx0 = clamp64(x0, 0, (i64)dst->w);
    cx1 = clamp64(x0 + (i64)src->w, 0, (i64)dst->w);
    cy0 = clamp64(y0, 0, (i64)dst->h);
    cy1 = clamp64(y0 + (i64)src->h, 0, (i64)dst->h);
    for (yy = cy0; yy < cy1; ++yy) {
        unsigned int *row = dst->px + (u64)yy * dst->w;
        const unsigned int *srow = src->px + (u64)(yy - y0) * src->w;
        for (xx = cx0; xx < cx1; ++xx)
            row[xx] = blend(srow[xx - x0], row[xx], opacity);
    }
}

/* ---- full-frame composite: see compositor.h and PIP-COMPOSITE-PATH §4 ---------------- */

/* Coverage of one overlay pixel: round(lane * opacity / 255), with both ends exact. */
static unsigned int coverage(unsigned int lane, unsigned int opacity)
{
    unsigned int t;
    if (opacity == 255u) return lane;
    if (opacity == 0u || lane == 0u) return 0u;
    t = lane * opacity + 128u;          /* <= 65153, fits in 32 bits */
    return (t + (t >> 8)) >> 8;
}

int nt_frame_composite(unsigned char *frame, unsigned long len,
                       const nt_img *ov, const nt_frame_pip *p)
{
    i64 ix0, iy0, ix1, iy1, cx0, cy0, cx1, cy1, xx, yy;
    unsigned int *dst;
    int one_to_one;

    /* Every check happens before the first write, and a refusal writes nothing. */
    if (!frame || !ov || !p) return NT_FRAME_E_NULL;
    if (len != (unsigned long)NT_FRAME_BYTES) return NT_FRAME_E_LEN;
    if (((size_t)frame & 3u) != 0u) return NT_FRAME_E_ALIGN;
    if (!ov->px || ov->w == 0u || ov->h == 0u) return NT_FRAME_E_OVL;
    if (p->w == 0u || p->h == 0u) return NT_FRAME_E_SIZE;
    if (p->opacity > 255u) return NT_FRAME_E_OPACITY;
    if (p->mode != NT_SCALE_NEAREST && p->mode != NT_SCALE_BILINEAR) return NT_FRAME_E_MODE;
    if (p->alpha != NT_ALPHA_INSET && p->alpha != NT_ALPHA_SRC) return NT_FRAME_E_ALPHA;

    ix0 = p->x;
    iy0 = p->y;
    ix1 = ix0 + (i64)p->w;              /* exact in 64 bits; int overflow refused below */
    iy1 = iy0 + (i64)p->h;
    if (ix1 > NT_INT_MAX || iy1 > NT_INT_MAX) return NT_FRAME_E_OVERFLOW;

    /* The frame extent is two constants, so "entirely outside" is a computed test whose
     * only outcomes are a clip or a refusal — never a silently empty rectangle. */
    if (ix0 >= (i64)NT_FRAME_W || iy0 >= (i64)NT_FRAME_H || ix1 <= 0 || iy1 <= 0)
        return NT_FRAME_E_OFFSCREEN;

    dst = (unsigned int *)(void *)frame;

    /* Border: [x-b, x+w+b) x [y-b, y+h+b) minus the inset, clipped to the frame, opaque. */
    if (p->border != 0u) {
        i64 b = (i64)p->border;
        i64 bx0 = clamp64(ix0 - b, 0, (i64)NT_FRAME_W), bx1 = clamp64(ix1 + b, 0, (i64)NT_FRAME_W);
        i64 by0 = clamp64(iy0 - b, 0, (i64)NT_FRAME_H), by1 = clamp64(iy1 + b, 0, (i64)NT_FRAME_H);
        for (yy = by0; yy < by1; ++yy) {
            unsigned int *row = dst + (u64)yy * NT_FRAME_W;
            int in_y = (yy >= iy0 && yy < iy1);
            for (xx = bx0; xx < bx1; ++xx) {
                if (in_y && xx >= ix0 && xx < ix1) continue;
                row[xx] = p->border_rgba;
            }
        }
    }

    if (p->opacity == 0u) return NT_FRAME_OK;   /* inset is a no-op: write nothing */

    cx0 = clamp64(ix0, 0, (i64)NT_FRAME_W);
    cx1 = clamp64(ix1, 0, (i64)NT_FRAME_W);
    cy0 = clamp64(iy0, 0, (i64)NT_FRAME_H);
    cy1 = clamp64(iy1, 0, (i64)NT_FRAME_H);

    /* Unscaled and same size: the map_pos arithmetic is the identity, skip it. */
    one_to_one = (p->mode == NT_SCALE_NEAREST && p->w == ov->w && p->h == ov->h);

    for (yy = cy0; yy < cy1; ++yy) {
        unsigned int sy = 0u, fy = 0u;
        unsigned int *row = dst + (u64)yy * NT_FRAME_W;
        if (one_to_one) sy = (unsigned int)(yy - iy0);
        else map_pos((u64)(yy - iy0), p->h, ov->h, &sy, &fy);
        for (xx = cx0; xx < cx1; ++xx) {
            unsigned int sx = 0u, fx = 0u, s, a, d, out;
            if (one_to_one) sx = (unsigned int)(xx - ix0);
            else map_pos((u64)(xx - ix0), p->w, ov->w, &sx, &fx);
            s = (p->mode == NT_SCALE_BILINEAR) ? sample_bilinear(ov, sx, fx, sy, fy)
                                               : sample_nearest(ov, sx, fx, sy, fy);
            a = (p->alpha == NT_ALPHA_SRC) ? coverage(s & 0xFFu, p->opacity) : p->opacity;
            if (a == 0u) continue;
            d = row[xx];
            out = blend(s, d, a);
            /* Coverage is not colour: keep the frame's own alpha lane. */
            if (p->alpha == NT_ALPHA_SRC) out = (out & 0xFFFFFF00u) | (d & 0xFFu);
            row[xx] = out;
        }
    }
    return NT_FRAME_OK;
}

int nt_frame_blit(unsigned char *frame, unsigned long len,
                  const nt_img *ov, int x, int y, unsigned int opacity, nt_alpha alpha)
{
    nt_frame_pip p;
    if (!ov) return NT_FRAME_E_NULL;
    p.x = x;
    p.y = y;
    p.w = ov->w;
    p.h = ov->h;
    p.border = 0u;
    p.border_rgba = 0u;
    p.opacity = opacity;
    p.alpha = alpha;
    p.mode = NT_SCALE_NEAREST;
    return nt_frame_composite(frame, len, ov, &p);
}
