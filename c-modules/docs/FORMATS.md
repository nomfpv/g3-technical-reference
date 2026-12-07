# Binary formats

All integers are little-endian. Offsets are in bytes from the start of the file or record.

## 1. Font atlas `NTA1`

| Off | Type | Field | Rule |
|---|---|---|---|
| 0 | 4 B | magic | ASCII `NTA1` (`4E 54 41 31`) |
| 4 | u16 | width | > 0, atlas width in pixels |
| 6 | u16 | height | > 0 |
| 8 | u16 | cell_w | > 0, <= width |
| 10 | u16 | cell_h | > 0, <= height |
| 12 | u16 | first_codepoint | codepoint of glyph 0 |
| 14 | u16 | glyph_count | > 0; glyph `i` is codepoint `first_codepoint + i` |
| 16 | u8[] | pixels | 1 byte coverage per pixel (0 = empty, 255 = full) |

Pixels are row-major; every row is padded to the full atlas `width`.

Glyphs fill the atlas left to right, top to bottom in a grid of
`cells_per_row = width / cell_w` (integer division, `>= 1` because `cell_w <= width`) cells
per row, so glyph `i` — codepoint `first_codepoint + i` — sits at
`x = (i % cells_per_row) * cell_w`, `y = (i / cells_per_row) * cell_h`, occupying `cell_w x cell_h`.

`height` may span more than one cell row: with `rows = ceil(glyph_count / cells_per_row)`,
the grid must fit the bitmap, `rows * cell_h <= height`. Cells right of the last glyph of a
row, and everything in the last grid row after the last glyph, are unused padding; any bitmap
rows below the grid are unused as well.
A single-row atlas is the common special case `rows == 1`, i.e. `height == cell_h`.

**Exact length:** `16 + width * height` bytes. Shorter or longer is rejected.
No other field bounds `height`: a multi-row grid is valid as long as
`rows * cell_h <= height` and `16 + width * height` still matches the file length.

## 2. Frame record `NTF1`

| Off | Type | Field | Rule |
|---|---|---|---|
| 0 | u32 | magic | `0x3146544E` (bytes `4E 54 46 31`, ASCII `NTF1`) |
| 4 | u32 | seq | frame sequence number |
| 8 | u32 | width | > 0, pixels |
| 12 | u32 | height | > 0, pixels |
| 16 | u32 | stride | bytes per row, `>= width * 4` |
| 20 | u32 | payload_len | `== stride * height` |
| 24 | u64 | timestamp_us | capture time, microseconds |
| 32 | u8[] | payload | `payload_len` bytes of RGBA8888, row-major, `stride` bytes per row |

**Validation:** magic matches; `width != 0` and `height != 0`; `stride >= width * 4`;
`payload_len == stride * height` (compute in 64 bits, so the product cannot overflow);
record length `== 32 + payload_len`.

## 3. Pixel formats (module `color`)

Packed layouts, one unsigned char per channel, no per-pixel padding.

| Format | Bytes/px | Byte 0 | Byte 1 | Byte 2 | Byte 3 |
|---|---|---|---|---|---|
| RGBA8888 | 4 | R | G | B | A |
| BGRA8888 | 4 | B | G | R | A |
| RGB888 | 3 | R | G | B | — |

**Not the font canvas.** The font and compositor modules do not use either packed layout:
`nt_canvas` (`font/atlas.h`) and `nt_img` (`pip/compositor.h`) are u32 words
`0xRRGGBBAA`, which a little-endian target stores as bytes `A,B,G,R` — the byte
*reverse* of RGBA8888 above and neither row of the table. Converting a canvas:

| To | Operation |
|---|---|
| RGBA8888 (NC01 payloads) | byte reverse, `d[i] = c[3 - i]` |
| BGRA8888 (the display sink) | rotate, `d[i] = c[(i + 1) & 3]` |

`nt_color_swap_rb` is neither of those: it exchanges bytes 0 and 2, so a raw canvas
handed to it comes out `G,B,A,R` — every channel rotated, which a screenshot will
not reveal. The canvas-to-sink step is `nt_color_canvas_to_bgra()`: it takes the
canvas word order as its input and writes `B,G,R,A` in one pass, which is what
`mod_badge/menu_art.c` calls and what `mod_badge/menu_art_test.c` compares against the
old per-pixel pack-then-swap path byte for byte.

**Swapping R and B** (RGBA8888 <-> BGRA8888) is one operation in both directions; bytes 1
and 3 are copied unchanged. Rows may be padded: `stride >= width * 4`, and padding bytes
are never written.

**NV12** as produced by `nt_color_rgb_to_nv12`:

| Plane | Size | Row stride |
|---|---|---|
| Y (luma) | `w x h` at full resolution | `y_stride >= w` |
| UV (chroma) | `w x h/2`, interleaved U then V | `uv_stride >= w` |

Chroma pair for the 2x2 block whose top-left pixel is `(x, y)` sits at
`uv[(y/2) * uv_stride + x]` (U) and `+1` (V). `w` and `h` must both be even; an odd
dimension is refused, never truncated. Odd or even is irrelevant to the R/B swap.

BT.601 limited-range integer coefficients used for the conversion (`R,G,B` are the block
mean for chroma, which is the four pixel values summed and divided by four with
`(sum + 2) >> 2`):

| Sample | Formula | Range |
|---|---|---|
| Y | `((66*R + 129*G + 25*B + 128) >> 8) + 16` | 16..235 |
| U | `((-38*R - 74*G + 112*B + 128) >> 8) + 128` | 16..240 |
| V | `((112*R - 94*G - 18*B + 128) >> 8) + 128` | 16..240 |

A neutral triple (`R = G = B`) gives exactly `U = V = 128`. The shifts are arithmetic
(floor) shifts on the possibly negative chroma sums.

## 4. Module sidecar `<name>.json`


One JSON object next to each `<name>.so`, e.g.
`{"id":"hello_world","name":"Hello World","type":"tweak","menu":null}`

| Field | Required | Rule |
|---|---|---|
| `id` | yes | string matching `[a-z0-9_][a-z0-9_-]*`; must equal the file stem |
| `name` | yes | non-empty string, shown to the user |
| `type` | yes | string; `tweak` is the only type in use today |
| `menu` | no | `null` or absent when the mod registers no menu |

## Summary

| Format | Magic | Minimum length | Rejected when |
|---|---|---|---|
| `NTA1` atlas | `NTA1` @0 | 17 B (16 header + 1x1 atlas) | bad magic; zero dimension or glyph_count; `cell_w > width`; `cell_h > height`; grid cannot hold glyph_count (`ceil(glyph_count / (width / cell_w)) * cell_h > height`); length != `16 + width*height` |
| `NTF1` frame | `0x3146544E` @0 | 36 B (32 header + 1x1 RGBA) | bad magic; zero width/height; `stride < width*4`; `payload_len != stride*height`; length != `32 + payload_len` |
| Sidecar `.json` | none (JSON object) | 36 B (`{"id":"a","name":"A","type":"tweak"}`) | not a JSON object; missing or non-string `id`/`name`/`type`; `id` fails the pattern or differs from the file stem; empty `name` |
| RGBA8888 / BGRA8888 | none | one pixel (4 B) | zero w/h; `stride < w*4`; `len` < `(h-1)*stride + w*4`; overlapping buffers that are not the same in-place view |
| NV12 from RGB888 | none | 2x2 pixels | zero w/h; odd w or h; `stride < w*3` or a plane stride `< w`; `len` too small; the Y and UV planes overlap each other or the source |
