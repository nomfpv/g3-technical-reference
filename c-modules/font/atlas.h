/* atlas.h — bitmap font atlas parser and text renderer into an RGBA8888 canvas.
 *
 * Atlas file layout ("NTA1"), all u16 little-endian:
 *   off  0  magic "NTA1"
 *   off  4  width        atlas bitmap width in pixels
 *   off  6  height       atlas bitmap height in pixels
 *   off  8  cell_w       glyph cell width
 *   off 10  cell_h       glyph cell height
 *   off 12  first        first codepoint covered
 *   off 14  count        number of codepoints covered
 *   off 16  coverage     height * width bytes, row-major, stride = width
 * Glyphs fill the atlas in a grid, left to right, top to bottom, cells_per_row =
 * width / cell_w cells per row, so rows = ceil(count / cells_per_row) with
 * rows * cell_h <= height. Glyph i (codepoint first + i) sits at
 * x = (i % cells_per_row) * cell_w, y = (i / cells_per_row) * cell_h, cell_w x cell_h.
 * The last row may be partially filled; the leftover cells are ignored.
 * A single-row atlas is the special case rows == 1 (height == cell_h).
 *
 * Freestanding: no libc, no allocation, no global state.
 *
 * Settled assumptions (accepted for this module; do not re-derive):
 *   - Header u16 fields are little-endian.
 *   - Pixels are 0xRRGGBBAA in an unsigned int (R in the top byte, A in the low byte).
 *   - Each byte of the string is one codepoint; there is no UTF-8 decoding.
 *   - Blend weight k = coverage * colour_alpha / 255; R, G, B become
 *     (src*k + dst*(255-k)) / 255, rounded. The canvas alpha channel composites "over"
 *     with source alpha 255: (255*k + dst_a*(255-k)) / 255. k == 0 leaves a pixel as is.
 *   - nt_text returns the total advance (== nt_text_width) or a negative NT_E_* code,
 *     and on any error it draws nothing.
 *   - Error codes beyond the format checks (NT_E_SHORT, NT_E_CELL_H, NT_E_NULL,
 *     NT_E_SCALE, NT_E_RANGE, NT_E_ATLAS) are part of the contract.
 */
#ifndef NT_ATLAS_H
#define NT_ATLAS_H

#define NT_OK          0
#define NT_E_NULL     -1   /* required pointer is NULL */
#define NT_E_SHORT    -2   /* buffer shorter than the 16-byte header */
#define NT_E_MAGIC    -3   /* magic is not "NTA1" */
#define NT_E_WIDTH    -4   /* width == 0 */
#define NT_E_HEIGHT   -5   /* height == 0 */
#define NT_E_CELL     -6   /* cell_w == 0 or cell_h == 0 */
#define NT_E_COUNT    -7   /* count == 0 */
#define NT_E_SPAN     -8   /* glyph grid does not fit: cell_w > width, or ceil(count / (width / cell_w)) * cell_h > height */
#define NT_E_CELL_H   -9   /* cell_h > height */
#define NT_E_LENGTH  -10   /* len != 16 + height * width */
#define NT_E_SCALE   -11   /* scale < 1 */
#define NT_E_RANGE   -12   /* advance or total width would overflow int */
#define NT_E_ATLAS   -13   /* hand-built atlas with stride < width */

typedef struct {
    unsigned int width, height;      /* atlas bitmap size */
    unsigned int cell_w, cell_h;     /* glyph cell size */
    unsigned int first, count;       /* codepoint range covered */
    unsigned int stride;             /* bytes per atlas row */
    const unsigned char *bits;       /* 1 byte per pixel, 0..255 coverage */
} nt_atlas;

typedef struct { unsigned int w, h; unsigned int *px; } nt_canvas;   /* RGBA8888, caller-owned */

/* Validates the header and points out->bits into data. *out is written only on success.
 * Returns NT_OK or a negative NT_E_* code. */
int  nt_atlas_parse(nt_atlas *out, const unsigned char *data, unsigned long len);

/* px must hold w * h pixels. A NULL px yields an empty 0x0 canvas. */
void nt_canvas_init(nt_canvas *c, unsigned int *px, unsigned int w, unsigned int h);
void nt_fill(nt_canvas *c, unsigned int rgba);

/* Draws s (one byte per codepoint) with its top-left at (x, y). Returns the total advance
 * in pixels (same as nt_text_width) or a negative NT_E_* code; on error nothing is drawn. */
int  nt_text(nt_canvas *c, const nt_atlas *a, int x, int y, const char *s, unsigned int rgba, int scale);
int  nt_text_width(const nt_atlas *a, const char *s, int scale);

#endif
