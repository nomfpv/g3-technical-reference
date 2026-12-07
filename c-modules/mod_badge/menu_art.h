/* menu_art.h — the drawing half of mod_badge: one menu icon and one display frame.
 *
 * Pure C11. No libc, no allocation, no syscalls, no aarch64 — so the whole of it is
 * exercised by mod_badge/menu_art_test.c on the host, and the same object file is linked
 * into the freestanding aarch64 plugin.
 *
 * NOT A PLUGIN — link-only, and never loaded as its own .so.
 *
 * This directory exports no `natartos_mod_init`, so `out/mod_badge.so` has an empty
 * `.dynsym` (verify: `llvm-nm --defined-only out/mod_badge.so` prints nothing). That is
 * deliberate, not an omission. The loader's entry is
 *
 *     int natartos_mod_init(void *(*resolve)(void *, const char *));
 *         ... signature from loader.c:331-332, docs/PLUGIN-ABI-QUICKREF.md section 2
 *
 * Its only argument is the loader's `dlsym`. nt_art_build() needs an `nt_atlas *`, and
 * nothing here supplies one at launch time (font/font_mod.c takes atlas bytes as an
 * argument for the same reason: the harness hands them over). An entry written here today
 * could therefore only register a menu row and return — a stub that satisfies the host
 * validator's mandatory-entry rule (probe.rs:210-215) while doing none of the work the
 * module exists for. The plugins that *are* loaded own the entry, own the atlas, and link
 * these objects in: that is the model this header states above ("the same object file is
 * linked into the freestanding aarch64 plugin").
 *
 * When something does own the entry, it should call, in order: nt_atlas_parse on its
 * atlas, nt_art_build into its own nt_art_store, nt_fb_publish on s.bgra, and register
 * its menu row through the resolve callback with NT_MENU_REGISTER_SYMBOL
 * ("natartos_menu_register", include/nt_menu_abi.h).
 *
 * It writes into caller-owned storage only (nt_art_store), and it builds on the three
 * existing modules rather than restating them:
 *   font/atlas   nt_atlas_parse + nt_text + nt_fill into a u32 canvas
 *   pip          nt_pip_place to scale the icon up into the frame
 *   color        nt_color_canvas_to_bgra, which reads the canvas word order and
 *                writes the sink's B,G,R,A in one pass
 *
 * Two output artefacts, both byte-exact against a shipped artefact:
 *   1. NC01 icon, 12-byte header + w*h RGBA8888 — the format of
 *      references/natartos-offline/natartos_icon_doom.rgba (xxd: "NC01 68000000 68000000",
 *      then RGBA bytes, 12 + 104*104*4 = 43276 = the shipped file's size).
 *   2. The BGRA8888 payload of one /data/local/tmp/fb_shared slot. The sink order is BGRA,
 *      proven from fb_receiver: it swaps byte 0 with byte 2 of every decoded RGB pixel
 *      (0x400af0 `ldrb w2,[x0,#2]` / `sturb w2,[x0,#-4]` / `sturb w1,[x0,#-2]`).
 *
 * Nothing here touches the device; see fb_shared.c for the publishing half.
 */
#ifndef NT_MENU_ART_H
#define NT_MENU_ART_H

#include "atlas.h"

/* Geometry. The icon matches the shipped icons (104x104); the frame matches the one
 * display slot the overlay copies, 1920x1080x4 = 0x7E9000 bytes. */
#define NT_ART_ICON_W      104u
#define NT_ART_ICON_H      104u
#define NT_ART_FRAME_W    1920u
#define NT_ART_FRAME_H    1080u

#define NT_ART_NC01_MAGIC  0x3130434Eu   /* bytes "NC01" little-endian */
#define NT_ART_NC01_HDR    12u
#define NT_ART_ICON_PIXELS (NT_ART_ICON_W * NT_ART_ICON_H)
#define NT_ART_FRAME_PIXELS (NT_ART_FRAME_W * NT_ART_FRAME_H)
#define NT_ART_ICON_BYTES  (NT_ART_NC01_HDR + NT_ART_ICON_PIXELS * 4u)   /* 43276 */
#define NT_ART_SLOT_BYTES  (NT_ART_FRAME_PIXELS * 4u)                    /* 0x7E9000 */

/* Status codes. 0 means every output buffer is complete; anything negative means the
 * call was refused and no output byte was touched. */
#define NT_ART_OK         0
#define NT_ART_E_NULL    -1   /* a store pointer, a canvas, or the atlas is NULL        */
#define NT_ART_E_ATLAS   -2   /* atlas rejected by nt_atlas_parse (its negative code)   */
#define NT_ART_E_TEXT    -3   /* a label/title/detail is empty or longer than its bound  */
#define NT_ART_E_LIMIT   -4   /* text does not fit the surface it is drawn into         */
#define NT_ART_E_LOGIC   -5   /* nt_pip_place or nt_color_canvas_to_bgra refused */

/* Text the plugin draws. Bounds are part of the contract, not a suggestion: the icon
 * holds 8 glyph cells per row at scale 1 and 2 at scale 4. */
#define NT_ART_LABEL_MAX   4u
#define NT_ART_TITLE_MAX  32u
#define NT_ART_DETAIL_MAX 64u

typedef struct {
    const char *label;    /* 1..NT_ART_LABEL_MAX bytes, drawn at scale 4 in the icon */
    const char *title;    /* 1..NT_ART_TITLE_MAX,  scale 4 heading in the frame      */
    const char *detail;   /* 1..NT_ART_DETAIL_MAX, scale 2 second line in the frame  */
} nt_art_text;

/* All four buffers are caller-owned and none may be NULL. Sizes are fixed by the defines
 * above; there is no length argument because there is nothing to negotiate. */
typedef struct {
    unsigned int  *icon_px;    /* NT_ART_ICON_PIXELS  canvas word 0xRRGGBBAA = A,B,G,R */
    unsigned int  *frame_px;   /* NT_ART_FRAME_PIXELS canvas word 0xRRGGBBAA = A,B,G,R */
    unsigned char *nc01;       /* NT_ART_ICON_BYTES   NC01 header + R,G,B,A bytes      */
    unsigned char *bgra;       /* NT_ART_SLOT_BYTES   sink payload,   B,G,R,A bytes    */
} nt_art_store;

/* What the caller may log: every value is a result, never a guess. */
typedef struct {
    unsigned int icon_px_count;    /* pixels written in icon_px                */
    unsigned int frame_px_count;   /* pixels written in frame_px               */
    int          icon_advance;     /* px advance of the label, or a negative   */
    int          title_advance;    /* px advance of the title, or a negative   */
    int          detail_advance;   /* px advance of the detail, or a negative  */
    int          pip_rc;           /* NT_PIP_OK, or the module's refusal code  */
    int          swap_rc;          /* nt_color_canvas_to_bgra: NT_COLOR_OK or code */
    unsigned int nc01_bytes;       /* == NT_ART_ICON_BYTES on success          */
    unsigned int slot_bytes;       /* == NT_ART_SLOT_BYTES on success          */
} nt_art_report;

/* Draw the icon, encode it as NC01, draw the frame, and convert the frame to the BGRA
 * payload. Returns NT_ART_OK or a negative code; on a negative return the report holds
 * the values that were reached, and no output buffer is guaranteed. */
int nt_art_build(const nt_art_store *s, const nt_atlas *a, const nt_art_text *t,
                 nt_art_report *r);

/* Length of a NUL-terminated string, capped at `max`: returns max + 1 when the string is
 * longer than max, so a caller can bound a field without walking an untrusted buffer. */
unsigned int nt_art_strnlen(const char *s, unsigned int max);

#endif /* NT_MENU_ART_H */
