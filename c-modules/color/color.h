/* color.h — pixel format conversion: RGBA8888 <-> BGRA8888, and RGB888 -> NV12.
 *
 * Freestanding: no libc, no allocation, no floating point. The caller owns every buffer
 * and states its length in bytes; each entry point validates the pointers, the geometry,
 * the row strides and the lengths *before* it writes a single byte. A refused call
 * returns a distinct negative code and leaves every output byte exactly as it was.
 *
 * A surface is described by the first byte of its top-left pixel (px), the number of bytes
 * readable or writable from there (len), the distance between the starts of consecutive
 * rows (stride), and the pixel geometry (w x h). Rows may be padded: stride is independent
 * of w, and every byte outside the pixels themselves is left untouched.
 */
#ifndef NT_COLOR_H
#define NT_COLOR_H

/* Names, and the trap in them.
 *
 * The names below describe BYTES IN INCREASING ADDRESS ORDER, not the bit fields of a
 * little-endian u32. That is the convention the shipped RGBA files use (NC01 payloads
 * such as natartos_icon_doom.rgba start `0c 08 06 ff` = R,G,B,A).
 *
 *   color.h RGBA8888   bytes 0..3 = R, G, B, A   (u32 word 0xAABBGGRR on LE)
 *   color.h BGRA8888   bytes 0..3 = B, G, R, A   (u32 word 0xAARRGGBB on LE)
 *
 * Neither of those is the font canvas. font/atlas.h fixes nt_canvas pixels as
 * 0xRRGGBBAA in an unsigned int (R in the top byte, A in the low byte), which on a
 * little-endian target occupies
 *
 *   nt_canvas / nt_img  bytes 0..3 = A, B, G, R   (word 0xRRGGBBAA)
 *
 * -- the byte reverse of this module's RGBA8888. So:
 *
 *   canvas -> RGBA8888 needs a per-pixel byte REVERSE  d[i] = c[3 - i]
 *   canvas -> BGRA8888 needs a per-pixel ROTATE         d[i] = c[(i + 1) & 3]
 *
 * and nt_color_swap_rb() is neither: it exchanges bytes 0 and 2, so handed a raw canvas
 * buffer it produces G, B, A, R -- every channel rotated, which looks plausible in a
 * screenshot and is wrong. Going from a canvas to the display sink is therefore its own
 * entry point, nt_color_canvas_to_bgra(), which reads the canvas word order directly and
 * writes B,G,R,A in one pass. It is the only function here that accepts a canvas as input;
 * the re-pack-then-swap pair it replaces is not needed and must not be reintroduced. */

/* Bytes per pixel of the packed layouts this module reads and writes. */
#define NT_COLOR_BPP_RGBA8888 4u   /* R,G,B,A in increasing address order   */
#define NT_COLOR_BPP_CANVAS   4u   /* A,B,G,R: the nt_canvas word 0xRRGGBBAA */
#define NT_COLOR_BPP_RGB888   3u   /* R,G,B in increasing address order     */
#define NT_COLOR_UV_PER_BLOCK 2u   /* one U,V pair per 2x2 luma block       */

/* Status codes. 0 means the whole conversion happened; every negative value means the
 * call was refused and nothing was written. */
#define NT_COLOR_OK          0
#define NT_COLOR_E_NULL     -1  /* a surface, the nv12 output, or a pixel/plane pointer is NULL */
#define NT_COLOR_E_SIZE     -2  /* w == 0 or h == 0                                             */
#define NT_COLOR_E_ODD      -3  /* odd w or h: no 2x2 chroma block can be formed                */
#define NT_COLOR_E_GEOM     -4  /* dst and src disagree on w or h                               */
#define NT_COLOR_E_STRIDE   -5  /* stride shorter than one row of pixels                        */
#define NT_COLOR_E_SHORT    -6  /* a len is smaller than the image the surface describes        */
#define NT_COLOR_E_OVERFLOW -7  /* (h-1) * stride + rowbytes does not fit in 64 bits            */
#define NT_COLOR_E_OVERLAP  -8  /* source and destination overlap but are not the same view     */

/* A read-only pixel surface: packed 8-bit channels, row-major, `stride` bytes per row. */
typedef struct {
    const unsigned char *px;      /* first byte of pixel (0, 0)                  */
    unsigned long long   len;     /* bytes readable at px                        */
    unsigned long long   stride;  /* bytes from one row start to the next        */
    unsigned int         w, h;    /* width and height in pixels, both non-zero   */
} nt_color_src;

/* A writable pixel surface with the same layout rules as nt_color_src. */
typedef struct {
    unsigned char      *px;
    unsigned long long  len;
    unsigned long long  stride;
    unsigned int        w, h;
} nt_color_dst;

/* An NV12 output: a full-resolution 8-bit luma plane and a half-height plane of
 * interleaved U,V pairs (U first, then V), one pair per 2x2 luma block. */
typedef struct {
    unsigned char      *y;         /* luma plane, src->w x src->h                   */
    unsigned long long  y_len;     /* bytes writable at y                           */
    unsigned long long  y_stride;  /* >= src->w                                     */
    unsigned char      *uv;        /* chroma plane, src->w x (src->h / 2)           */
    unsigned long long  uv_len;
    unsigned long long  uv_stride; /* >= src->w (each row holds w/2 pairs of 2 B)   */
} nt_color_nv12;

/* Swap the red and blue byte lanes of every pixel, leaving green and alpha in place.
 * RGBA8888 -> BGRA8888 and BGRA8888 -> RGBA8888 are the same operation, so one function
 * serves both directions; it is its own inverse.
 *
 * dst and src may describe the same buffer (in place) when their geometry, stride and
 * first byte are identical. Any other overlap is refused with NT_COLOR_E_OVERLAP.
 * Odd or even dimensions are equally valid here: no pixels are combined, so nothing can
 * be truncated. Refusals: NULL (E_NULL), zero w or h (E_SIZE), w/h disagree (E_GEOM),
 * stride < w * 4 (E_STRIDE), span overflows 64 bits (E_OVERFLOW), len too small (E_SHORT),
 * partial overlap (E_OVERLAP). */
int nt_color_swap_rb(nt_color_dst *dst, const nt_color_src *src);

/* Convert a font/compositor canvas straight to the display sink: canvas word order in,
 * B,G,R,A out, one pass, one byte read and one byte written per channel.
 *
 *   nt_canvas / nt_img px, ascending   A, B, G, R      (word 0xRRGGBBAA)
 *   this function writes               B, G, R, A      (color.h BGRA8888, the panel order)
 *
 * src describes the canvas buffer as bytes, so src->px is `(const unsigned char *)canvas.px`
 * and src->stride is normally `canvas.w * 4`. dst describes the sink buffer (for /data/
 * local/tmp/fb_shared that is one 1920x1080x4 slot). Every pixel is independent, so dst may
 * be the same buffer as src when the geometry, the stride and the first byte all match; any
 * other overlap is refused because a pixel would be read after it was overwritten.
 *
 * Refusals, in the order they are checked, all with nothing written: NULL dst/src or a NULL
 * pixel pointer (NT_COLOR_E_NULL), zero w or h (NT_COLOR_E_SIZE), dst and src disagreeing on
 * w or h (NT_COLOR_E_GEOM), stride < w * 4 on either surface (NT_COLOR_E_STRIDE),
 * (h-1) * stride + w * 4 not fitting in 64 bits (NT_COLOR_E_OVERFLOW), either len smaller
 * than that span (NT_COLOR_E_SHORT), partial overlap (NT_COLOR_E_OVERLAP). There is no
 * NT_COLOR_E_ODD here: nothing is subsampled, so odd geometry is fine. */
int nt_color_canvas_to_bgra(nt_color_dst *dst, const nt_color_src *src);

/* Convert packed RGB888 to NV12 using BT.601 limited-range integer arithmetic.
 *
 * Luma is per pixel, at full resolution:
 *   Y = ((66*R + 129*G + 25*B + 128) >> 8) + 16            in [16, 235]
 * Chroma is per 2x2 block, from the block's rounded mean RGB (each channel summed over
 * the four pixels and divided by four with round-to-nearest, (sum + 2) >> 2):
 *   U = ((-38*R - 74*G + 112*B + 128) >> 8) + 128          in [16, 240]
 *   V = ((112*R - 94*G - 18*B + 128) >> 8) + 128
 * R, G, B above are the mean of the block. A neutral block therefore yields exactly 128,
 * 128. Block UV is written at uv[(y/2)*uv_stride + x] and [x+1] for block origin (x, y).
 *
 * Odd w or h cannot be subsampled without inventing or discarding a row or column, so it
 * is refused with NT_COLOR_E_ODD — never truncated. Other refusals: NULL (E_NULL), zero
 * w or h (E_SIZE), src->stride < w*3 or a plane stride < w (E_STRIDE), span overflows
 * 64 bits (E_OVERFLOW), any of the three lens too small (E_SHORT), the two output planes
 * overlapping each other or the source (E_OVERLAP). */
int nt_color_rgb_to_nv12(nt_color_nv12 *dst, const nt_color_src *src);

#endif /* NT_COLOR_H */
