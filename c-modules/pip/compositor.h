/* compositor.h — picture-in-picture placement and blitting for RGBA8888 images.
 *
 * Freestanding: no libc, no allocation. Pixels are one unsigned int each, row-major,
 * with no row padding, so an image owns exactly w * h pixels at px[0 .. w*h).
 *
 * nt_img is the font canvas layout, not color.h's "RGBA8888": a pixel word is 0xRRGGBBAA
 * exactly as nt_canvas defines it (font/atlas.h), i.e. bytes A,B,G,R in increasing address
 * order on a little-endian target. Every lane is blended with the same weight, so the
 * result is correct for that order without any lane being special-cased -- but a caller
 * that copies an nt_img buffer straight into color.h's RGBA8888 surface reverses the
 * channels. See the "Names, and the trap in them" note in color/color.h.
 */
#ifndef NT_COMPOSITOR_H
#define NT_COMPOSITOR_H

typedef struct { unsigned int w, h; unsigned int *px; } nt_img;   /* 0xRRGGBBAA = A,B,G,R */
typedef enum { NT_SCALE_NEAREST = 0, NT_SCALE_BILINEAR = 1 } nt_scale;
typedef struct {
    int x, y;
    unsigned int w, h;
    unsigned int border, border_rgba;
    unsigned int opacity;
    nt_scale mode;
} nt_pip;

/* nt_pip_place return codes. Every negative return means nothing was written. */
#define NT_PIP_OK            0
#define NT_PIP_E_NULL       -1  /* dst, src, p or a pixel pointer is NULL           */
#define NT_PIP_E_DST_EMPTY  -2  /* dst->w == 0 or dst->h == 0                        */
#define NT_PIP_E_SRC_EMPTY  -3  /* src->w == 0 or src->h == 0                        */
#define NT_PIP_E_SIZE       -4  /* p->w == 0 or p->h == 0                            */
#define NT_PIP_E_OVERFLOW   -5  /* p->x + p->w or p->y + p->h does not fit in an int */
#define NT_PIP_E_OFFCANVAS  -6  /* inset lies entirely outside dst                   */
#define NT_PIP_E_OPACITY    -7  /* p->opacity > 255                                  */
#define NT_PIP_E_MODE       -8  /* p->mode is not a known nt_scale                   */

/* Scale src into [x, x+w) x [y, y+h) of dst, blended at p->opacity (0..255).
 * A p->border-pixel outline in p->border_rgba is drawn opaque immediately outside that
 * rectangle. Everything is clipped to dst. Scaling maps corner pixel centres onto corner
 * pixel centres; bilinear uses 8-bit fixed-point weights. */
int  nt_pip_place(nt_img *dst, const nt_img *src, const nt_pip *p);

/* Unscaled copy of src to (x, y) at opacity 0..255, clipped to dst.
 * Invalid input (NULL, empty image, opacity > 255) writes nothing. */
void nt_blit(nt_img *dst, const nt_img *src, int x, int y, unsigned int opacity);

/* ---- full-frame composite: route (a) of docs/PIP-COMPOSITE-PATH.md -----------------
 *
 * The real display frame is blended IN PLACE, so a caller needs no second buffer. It is
 * a fixed surface, so its geometry is a set of constants rather than a struct: exactly
 * NT_FRAME_BYTES == 0x7E9000 == 1920 * 1080 * 4 bytes, one 32-bit word per pixel,
 * NT_FRAME_STRIDE bytes per row, no row padding and no header (PIP-COMPOSITE-PATH §3.2).
 *
 * Layout is the tree's canonical one: the ALPHA lane is the low byte of each word, so the
 * bytes of a pixel are A, B, G, R in increasing address order (atlas.h:23, word
 * 0xRRGGBBAA). Frame and overlay must share it; this API never reorders bytes, and with
 * NT_ALPHA_SRC it never overwrites the frame's alpha lane either.
 */

#define NT_FRAME_W       1920u
#define NT_FRAME_H       1080u
#define NT_FRAME_STRIDE  7680u          /* NT_FRAME_W * 4 bytes                      */
#define NT_FRAME_BYTES   8294400ul      /* == 0x7E9000 == 1920 * 1080 * 4, exactly   */

/* Where one overlay pixel's coverage comes from. */
typedef enum {
    NT_ALPHA_INSET = 0,   /* p->opacity, for every pixel of the inset                */
    NT_ALPHA_SRC   = 1    /* p->opacity scaled by the overlay's alpha (low) lane      */
} nt_alpha;

typedef struct {
    int x, y;                 /* inset top-left in frame pixels; may be negative     */
    unsigned int w, h;        /* inset size in frame pixels; may overhang the frame  */
    unsigned int border;      /* outline width in pixels, drawn opaque; 0 = none     */
    unsigned int border_rgba;
    unsigned int opacity;     /* 0..255 coverage multiplier; 0 writes no inset pixel */
    nt_alpha alpha;
    nt_scale mode;
} nt_frame_pip;

#define NT_FRAME_OK           0
#define NT_FRAME_E_NULL      -1   /* frame, ov or p is NULL                        */
#define NT_FRAME_E_LEN       -2   /* len != NT_FRAME_BYTES                         */
#define NT_FRAME_E_ALIGN     -3   /* frame is not 4-byte aligned                   */
#define NT_FRAME_E_OVL       -4   /* overlay: NULL px, or w == 0, or h == 0        */
#define NT_FRAME_E_SIZE      -5   /* p->w == 0 or p->h == 0                        */
#define NT_FRAME_E_OPACITY   -6   /* p->opacity > 255                              */
#define NT_FRAME_E_MODE      -7   /* p->mode is not a known nt_scale               */
#define NT_FRAME_E_ALPHA     -8   /* p->alpha is not a known nt_alpha               */
#define NT_FRAME_E_OVERFLOW  -9   /* x + w or y + h does not fit in an int          */
#define NT_FRAME_E_OFFSCREEN -10  /* inset and border lie entirely outside frame   */

/* Blend ov into the real frame at p, in place. Every refusal leaves all NT_FRAME_BYTES
 * bytes of the frame exactly as they were. An inset that is partly off-screen is clipped
 * against the fixed frame extent; only impossible geometry is refused, never truncated.
 * Scaling (p->w x p->h from ov->w x ov->h) maps corner pixel centres onto corner pixel
 * centres, as nt_pip_place does. */
int  nt_frame_composite(unsigned char *frame, unsigned long len,
                        const nt_img *ov, const nt_frame_pip *p);

/* The exact 1:1 case: blend ov at (x, y) unscaled, in place, same refusals. */
int  nt_frame_blit(unsigned char *frame, unsigned long len,
                   const nt_img *ov, int x, int y, unsigned int opacity, nt_alpha alpha);

#endif
