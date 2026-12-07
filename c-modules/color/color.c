/* color.c — see color.h. Freestanding: no libc, no allocation, no floating point. */
#include "color.h"

typedef unsigned long long u64;

#define NT_U64_MAX (~(u64)0)

/* Bytes spanned by `rows` rows of `rowbytes` bytes each whose starts are `stride` bytes
 * apart: (rows - 1) * stride + rowbytes. The multiply is checked, so a stride near 2^64
 * is reported instead of wrapping. Returns 0 and stores the span, or -1 on overflow. */
static int span(u64 rowbytes, u64 rows, u64 stride, u64 *out)
{
    u64 r;
    if (rows == 0u) { *out = 0u; return 0; }
    r = rows - 1u;
    if (stride != 0u && r > (NT_U64_MAX - rowbytes) / stride) return -1;
    *out = r * stride + rowbytes;
    return 0;
}

/* True when [a, a+alen) and [b, b+blen) share at least one byte. Both spans have already
 * been proven to fit in 64 bits, and a caller-supplied len never exceeds its real buffer,
 * so neither end address wraps. A pointer is converted to u64 for the comparison: pointer
 * ordering is only defined within an object, byte offsets are not. */
static int spans_overlap(const unsigned char *a, u64 alen,
                         const unsigned char *b, u64 blen)
{
    u64 a0 = (u64)a, b0 = (u64)b;
    return a0 < b0 + blen && b0 < a0 + alen;
}

/* floor(v / 256) — the value of an arithmetic right shift by 8, built from defined
 * operations only, so a negative chroma sum cannot depend on an implementation-defined
 * shift. For v >= 0 that is exactly v >> 8; for v < 0 it is -(ceil(-v / 256)). Every value
 * here satisfies |v| <= 112 * 255 + 128, so -v cannot overflow. */
static int shr8(int v)
{
    return v >= 0 ? (v >> 8) : -((-v + 255) >> 8);
}

/* BT.601 limited-range luma of one RGB888 pixel:
 * Y = ((66R + 129G + 25B + 128) >> 8) + 16. The coefficients sum to 220, so Y is always
 * within [16, 235] and needs no clamp. */
static unsigned int luma888(const unsigned char *p)
{
    return (unsigned int)(shr8(66 * (int)p[0] + 129 * (int)p[1] + 25 * (int)p[2] + 128) + 16);
}

/* BT.601 limited-range chroma of one RGB triple. Each set of coefficients sums to zero
 * across R, G and B, so a neutral triple gives exactly 128. */
static void chroma888(unsigned int r, unsigned int g, unsigned int b,
                      unsigned int *u, unsigned int *v)
{
    *u = (unsigned int)(shr8(-38 * (int)r - 74 * (int)g + 112 * (int)b + 128) + 128);
    *v = (unsigned int)(shr8(112 * (int)r - 94 * (int)g - 18 * (int)b + 128) + 128);
}

/* Rounded mean of four channel values in [0, 255]: (sum + 2) >> 2, i.e. round-to-nearest
 * of sum/4 with halves going up. sum <= 1020, so the result is <= 255. */
static unsigned int mean4(unsigned int a, unsigned int b, unsigned int c, unsigned int d)
{
    return (a + b + c + d + 2u) >> 2;
}

/* Refuse a surface that cannot describe any real buffer. Returns the status code, or
 * NT_COLOR_OK. Order: pointers, then size, then stride, then span overflow. */
static int check_surface(const unsigned char *px, u64 len, u64 stride,
                         unsigned int w, unsigned int h, u64 bpp, u64 *need)
{
    u64 rowbytes;
    if (!px) return NT_COLOR_E_NULL;
    if (w == 0u || h == 0u) return NT_COLOR_E_SIZE;
    rowbytes = (u64)w * bpp;
    if (stride < rowbytes) return NT_COLOR_E_STRIDE;
    if (span(rowbytes, (u64)h, stride, need) != 0) return NT_COLOR_E_OVERFLOW;
    if (*need > len) return NT_COLOR_E_SHORT;
    return NT_COLOR_OK;
}

int nt_color_swap_rb(nt_color_dst *dst, const nt_color_src *src)
{
    u64 need_src = 0u, need_dst = 0u, y;
    int rc;

    /* Every check happens before the first write. */
    if (!dst || !src) return NT_COLOR_E_NULL;
    if (!dst->px || !src->px) return NT_COLOR_E_NULL;
    if (dst->w == 0u || dst->h == 0u || src->w == 0u || src->h == 0u) return NT_COLOR_E_SIZE;
    if (dst->w != src->w || dst->h != src->h) return NT_COLOR_E_GEOM;

    rc = check_surface(src->px, src->len, src->stride, src->w, src->h,
                       NT_COLOR_BPP_RGBA8888, &need_src);
    if (rc != NT_COLOR_OK) return rc;
    rc = check_surface(dst->px, dst->len, dst->stride, dst->w, dst->h,
                       NT_COLOR_BPP_RGBA8888, &need_dst);
    if (rc != NT_COLOR_OK) return rc;

    /* The same buffer with the same stride is a valid in-place conversion. Anything else
     * that overlaps would read pixels it has already overwritten, so it is refused. */
    if (spans_overlap(src->px, need_src, dst->px, need_dst)) {
        if (src->px != dst->px || src->stride != dst->stride) return NT_COLOR_E_OVERLAP;
    }

    for (y = 0u; y < (u64)dst->h; ++y) {
        const unsigned char *s = src->px + y * src->stride;
        unsigned char *d = dst->px + y * dst->stride;
        unsigned int x;
        for (x = 0u; x < dst->w; ++x) {
            /* Both lanes are read before either is written, so in place is safe. */
            unsigned char r = s[0], b = s[2];
            d[0] = b;
            d[1] = s[1];
            d[2] = r;
            d[3] = s[3];
            s += NT_COLOR_BPP_RGBA8888;
            d += NT_COLOR_BPP_RGBA8888;
        }
    }
    return NT_COLOR_OK;
}

/* Canvas word order (A, B, G, R in memory) -> display sink order (B, G, R, A).
 *
 * Same validation order and the same refusal codes as nt_color_swap_rb: every check runs
 * before the first write, and every pixel is read into locals before it is written, so an
 * in-place call is defined as well as the disjoint one. Four bytes in, four bytes out, no
 * second pass over the image. */
int nt_color_canvas_to_bgra(nt_color_dst *dst, const nt_color_src *src)
{
    u64 need_src = 0u, need_dst = 0u, y;
    int rc;

    if (!dst || !src) return NT_COLOR_E_NULL;
    if (!dst->px || !src->px) return NT_COLOR_E_NULL;
    if (dst->w == 0u || dst->h == 0u || src->w == 0u || src->h == 0u) return NT_COLOR_E_SIZE;
    if (dst->w != src->w || dst->h != src->h) return NT_COLOR_E_GEOM;

    rc = check_surface(src->px, src->len, src->stride, src->w, src->h,
                       NT_COLOR_BPP_CANVAS, &need_src);
    if (rc != NT_COLOR_OK) return rc;
    rc = check_surface(dst->px, dst->len, dst->stride, dst->w, dst->h,
                       NT_COLOR_BPP_CANVAS, &need_dst);
    if (rc != NT_COLOR_OK) return rc;

    /* Identical buffer, identical stride: one pixel at a time, so in place is exact. */
    if (spans_overlap(src->px, need_src, dst->px, need_dst)) {
        if (src->px != dst->px || src->stride != dst->stride) return NT_COLOR_E_OVERLAP;
    }

    for (y = 0u; y < (u64)dst->h; ++y) {
        const unsigned char *s_row = src->px + y * src->stride;
        unsigned char *d_row = dst->px + y * dst->stride;
        unsigned int x;
        for (x = 0u; x < dst->w; ++x) {
            /* Read all four lanes first: the canvas order is A,B,G,R, the sink B,G,R,A. */
            unsigned char a = s_row[0], b = s_row[1], g = s_row[2], r = s_row[3];
            d_row[0] = b;
            d_row[1] = g;
            d_row[2] = r;
            d_row[3] = a;
            s_row += NT_COLOR_BPP_CANVAS;
            d_row += NT_COLOR_BPP_CANVAS;
        }
    }
    return NT_COLOR_OK;
}

int nt_color_rgb_to_nv12(nt_color_nv12 *dst, const nt_color_src *src)
{
    u64 need_src = 0u, need_y = 0u, need_uv = 0u, y;
    int rc;

    /* Every check happens before the first write. */
    if (!dst || !src) return NT_COLOR_E_NULL;
    if (!dst->y || !dst->uv || !src->px) return NT_COLOR_E_NULL;
    if (src->w == 0u || src->h == 0u) return NT_COLOR_E_SIZE;
    /* A 2x2 chroma block needs both dimensions even. An odd one is refused here rather
     * than dropped, padded or averaged over a shorter block. */
    if ((src->w & 1u) != 0u || (src->h & 1u) != 0u) return NT_COLOR_E_ODD;

    rc = check_surface(src->px, src->len, src->stride, src->w, src->h,
                       NT_COLOR_BPP_RGB888, &need_src);
    if (rc != NT_COLOR_OK) return rc;

    if (dst->y_stride < (u64)src->w) return NT_COLOR_E_STRIDE;
    if (span((u64)src->w, (u64)src->h, dst->y_stride, &need_y) != 0) return NT_COLOR_E_OVERFLOW;
    if (need_y > dst->y_len) return NT_COLOR_E_SHORT;

    if (dst->uv_stride < (u64)src->w) return NT_COLOR_E_STRIDE;
    if (span((u64)src->w, (u64)src->h / 2u, dst->uv_stride, &need_uv) != 0)
        return NT_COLOR_E_OVERFLOW;
    if (need_uv > dst->uv_len) return NT_COLOR_E_SHORT;

    if (spans_overlap(dst->y, need_y, dst->uv, need_uv)) return NT_COLOR_E_OVERLAP;
    /* The source is read while the planes are written, and RGB888 -> NV12 is never an
     * in-place conversion, so any shared byte would corrupt the result. */
    if (spans_overlap(src->px, need_src, dst->y, need_y) ||
        spans_overlap(src->px, need_src, dst->uv, need_uv)) return NT_COLOR_E_OVERLAP;

    for (y = 0u; y < (u64)src->h; y += 2u) {
        const unsigned char *r0 = src->px + y * src->stride;
        const unsigned char *r1 = r0 + src->stride;
        unsigned char *dy0 = dst->y + y * dst->y_stride;
        unsigned char *dy1 = dy0 + dst->y_stride;
        unsigned char *duv = dst->uv + (y / 2u) * dst->uv_stride;
        unsigned int x;
        for (x = 0u; x < src->w; x += 2u) {
            const unsigned char *p00 = r0 + (u64)x * NT_COLOR_BPP_RGB888;
            const unsigned char *p01 = p00 + NT_COLOR_BPP_RGB888;
            const unsigned char *p10 = r1 + (u64)x * NT_COLOR_BPP_RGB888;
            const unsigned char *p11 = p10 + NT_COLOR_BPP_RGB888;
            unsigned int u, v;

            /* Luma keeps full resolution: one value per pixel. */
            dy0[x] = (unsigned char)luma888(p00);
            dy0[x + 1u] = (unsigned char)luma888(p01);
            dy1[x] = (unsigned char)luma888(p10);
            dy1[x + 1u] = (unsigned char)luma888(p11);

            /* Chroma is one U,V pair for the block, taken from the block's mean RGB. */
            chroma888(mean4(p00[0], p01[0], p10[0], p11[0]),
                      mean4(p00[1], p01[1], p10[1], p11[1]),
                      mean4(p00[2], p01[2], p10[2], p11[2]), &u, &v);
            duv[x] = (unsigned char)u;
            duv[x + 1u] = (unsigned char)v;
        }
    }
    return NT_COLOR_OK;
}
