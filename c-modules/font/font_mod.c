/* font_mod.c — target-only entry point for the font module. Freestanding: no libc.
 *
 * font_mod_init copies the caller's atlas bytes into module-owned static storage, parses
 * them, and renders a status line into a static 320x240 RGBA canvas.
 */
#include "atlas.h"

#define FONT_MOD_ATLAS_MAX  (64u * 1024u)
#define FONT_MOD_W          320u
#define FONT_MOD_H          240u
#define FONT_MOD_E_TOO_BIG  -20   /* atlas larger than FONT_MOD_ATLAS_MAX */

#define FONT_MOD_BLACK      0x000000FFu   /* opaque black, 0xRRGGBBAA */
#define FONT_MOD_CLEAR      0x00000000u   /* transparent black */
#define FONT_MOD_WHITE      0xFFFFFFFFu

static unsigned char font_mod_atlas_bytes[FONT_MOD_ATLAS_MAX];
static unsigned int  font_mod_pixels[FONT_MOD_W * FONT_MOD_H];
static nt_canvas     font_mod_canvas;
static nt_atlas      font_mod_atlas;

static int font_mod_fail(int rc)
{
    nt_fill(&font_mod_canvas, FONT_MOD_BLACK);
    return rc;
}

__attribute__((visibility("default")))
int font_mod_init(const unsigned char *atlas_bytes, unsigned long len)
{
    unsigned long i;
    int rc;

    nt_canvas_init(&font_mod_canvas, font_mod_pixels, FONT_MOD_W, FONT_MOD_H);

    if (!atlas_bytes) return font_mod_fail(NT_E_NULL);
    if (len > sizeof font_mod_atlas_bytes) return font_mod_fail(FONT_MOD_E_TOO_BIG);
    for (i = 0; i < len; i++) font_mod_atlas_bytes[i] = atlas_bytes[i];

    rc = nt_atlas_parse(&font_mod_atlas, font_mod_atlas_bytes, len);
    if (rc < 0) return font_mod_fail(rc);

    nt_fill(&font_mod_canvas, FONT_MOD_CLEAR);
    return nt_text(&font_mod_canvas, &font_mod_atlas, 4, 4, "NTA1 OK", FONT_MOD_WHITE, 1);
}
