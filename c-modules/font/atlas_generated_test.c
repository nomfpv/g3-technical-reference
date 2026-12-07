/* atlas_generated_test.c — round-trip test: an atlas written by tools\make-atlas.ps1 must
 * parse with nt_atlas_parse and render with nt_text.
 *
 * Unlike atlas_test.c this reads a file, by design: it checks the generator's output
 * against the real parser. The file is <directory of this exe>\font.atlas (i.e.
 * out\font.atlas), or argv[1] if given.
 *
 * An absent file is a FAILURE, not a skip: this test's only job is to verify what
 * tools\make-atlas.ps1 writes, so passing without the file reports an unverified
 * generator as clean. Generate it with:
 *   .\run-tests.ps1 -GenerateAtlas
 * or directly:
 *   .\tools\make-atlas.ps1 -FontName "Segoe UI" -Size 12 -First 32 -Count 95 -Out out\font.atlas
 */
#include <stdio.h>
#include <string.h>
#include "atlas.h"

#define FILE_MAX   (64 * 1024)      /* the module's static buffer limit (font_mod.c) */
#define CANVAS_MAX (64 * 1024)
#define GUARD      2
#define GUARD_VAL  0xdeadbeefu
#define CLEAR_VAL  0x00000000u

typedef struct {
    const char *name;
    int ok, checks;
    const char *what;
    long long exp, act;
} tcase;

static void check(tcase *t, const char *what, long long exp, long long act)
{
    t->checks++;
    if (!t->ok) return;
    t->what = what;
    t->exp = exp;
    t->act = act;
    if (exp != act) t->ok = 0;
}

static int report(const tcase *t)
{
    printf("%s %-40s expected %lld actual %lld  (%s, %d checks)\n",
           t->ok ? "PASS" : "FAIL", t->name, t->exp, t->act, t->what, t->checks);
    return t->ok;
}

static unsigned char file_buf[FILE_MAX + 1];
static unsigned int canvas_buf[GUARD + CANVAS_MAX + GUARD];

static unsigned int le16(const unsigned char *p)
{
    return (unsigned int)p[0] | ((unsigned int)p[1] << 8);
}

/* <dir of argv0>\font.atlas */
static void default_path(char *dst, size_t cap, const char *argv0)
{
    size_t n = 0, cut = 0, i;
    const char *leaf = "font.atlas";
    if (argv0) {
        for (i = 0; argv0[i]; i++)
            if (argv0[i] == '\\' || argv0[i] == '/') cut = i + 1;
        if (cut >= cap) cut = 0;
        memcpy(dst, argv0, cut);
        n = cut;
    }
    for (i = 0; leaf[i] && n + 1 < cap; i++) dst[n++] = leaf[i];
    dst[n] = 0;
}

static long read_file(const char *path)
{
    FILE *f = NULL;
    size_t got;
#ifdef _MSC_VER
    if (fopen_s(&f, path, "rb") != 0) f = NULL;
#else
    f = fopen(path, "rb");
#endif
    if (!f) return -1;
    got = fread(file_buf, 1, sizeof file_buf, f);   /* reads at most FILE_MAX + 1 */
    fclose(f);
    return (long)got;
}

int main(int argc, char **argv)
{
    char path[1024];
    long len;
    nt_atlas a;
    int pass = 0, total = 0;

    if (argc > 1) {
        size_t n = strlen(argv[1]);
        if (n >= sizeof path) n = sizeof path - 1;
        memcpy(path, argv[1], n);
        path[n] = 0;
    } else {
        default_path(path, sizeof path, argv[0]);
    }

    len = read_file(path);
    if (len < 0) {
        /* No atlas: fail. Exiting 0 here made run-tests.ps1 count a module whose
         * generator output was never checked as clean. */
        printf("atlas: %s (missing)\n", path);
        printf("FAIL %-40s expected %lld actual %lld  (%s, %d checks)\n",
               "1 atlas file exists and is readable", 1LL, 0LL, "fopen failed", 1);
        printf("     generate it: powershell -NoProfile -File tools\\make-atlas.ps1"
               " -FontName \"Segoe UI\" -Size 12 -First 32 -Count 95 -Out out\\font.atlas\n");
        printf("     or:          .\\run-tests.ps1 -GenerateAtlas\n");
        printf("0/1 cases passed - atlas missing, generator output unverified\n");
        return 1;
    }
    printf("atlas: %s (%ld bytes)\n", path, len);

    {
        tcase t = { "1 file fits the module buffer", 1, 0, "", 0, 0 };
        check(&t, "len <= 64 KiB", 1, len <= FILE_MAX);
        check(&t, "len >= 16", 1, len >= 16);
        total++; pass += report(&t);
        if (!t.ok) goto done;
    }
    {
        tcase t = { "2 nt_atlas_parse accepts it", 1, 0, "", 0, 0 };
        check(&t, "rc", NT_OK, nt_atlas_parse(&a, file_buf, (unsigned long)len));
        total++; pass += report(&t);
        if (!t.ok) goto done;
    }
    {
        tcase t = { "3 magic and raw header match parse", 1, 0, "", 0, 0 };
        check(&t, "magic", 0, memcmp(file_buf, "NTA1", 4));
        check(&t, "width", le16(file_buf + 4), a.width);
        check(&t, "height", le16(file_buf + 6), a.height);
        check(&t, "cell_w", le16(file_buf + 8), a.cell_w);
        check(&t, "cell_h", le16(file_buf + 10), a.cell_h);
        check(&t, "first", le16(file_buf + 12), a.first);
        check(&t, "count", le16(file_buf + 14), a.count);
        check(&t, "bits at offset 16", 16, (long long)(a.bits - file_buf));
        total++; pass += report(&t);
    }
    {
        tcase t = { "4 header fields non-zero", 1, 0, "", 0, 0 };
        check(&t, "width != 0", 1, a.width != 0);
        check(&t, "height != 0", 1, a.height != 0);
        check(&t, "cell_w != 0", 1, a.cell_w != 0);
        check(&t, "cell_h != 0", 1, a.cell_h != 0);
        check(&t, "first != 0", 1, a.first != 0);
        check(&t, "count != 0", 1, a.count != 0);
        total++; pass += report(&t);
    }
    {
        /* make-atlas.ps1 writes the rows == 1 form; NTA1 also allows multi-row grids
         * (glyphs wrap at width / cell_w), exercised by atlas_test.c. */
        tcase t = { "5 single-row layout is consistent", 1, 0, "", 0, 0 };
        check(&t, "width == cell_w * count", (long long)a.cell_w * a.count, a.width);
        check(&t, "height == cell_h", a.cell_h, a.height);
        check(&t, "len == 16 + width * height", 16 + (long long)a.width * a.height, len);
        total++; pass += report(&t);
    }
    {
        tcase t = { "6 nt_text draws visible pixels", 1, 0, "", 0, 0 };
        char s[9];
        int n = 0, w, i, changed = 0, guards = 0;
        unsigned int cp;
        nt_canvas c;

        /* up to 8 printable ASCII codepoints from the atlas range */
        for (cp = a.first; cp < a.first + a.count && cp < 127 && n < 8; cp++)
            if (cp > 32) s[n++] = (char)cp;
        s[n] = 0;
        check(&t, "printable glyphs in range", 1, n > 0);

        w = nt_text_width(&a, s, 1);
        check(&t, "width == n * cell_w", (long long)n * a.cell_w, w);
        check(&t, "canvas fits", 1, w > 0 && (long long)w * a.cell_h <= CANVAS_MAX);
        if (t.ok) {
            for (i = 0; i < GUARD + CANVAS_MAX + GUARD; i++) canvas_buf[i] = GUARD_VAL;
            nt_canvas_init(&c, canvas_buf + GUARD, (unsigned int)w, a.cell_h);
            nt_fill(&c, CLEAR_VAL);
            check(&t, "nt_text rc", w, nt_text(&c, &a, 0, 0, s, 0xFFFFFFFFu, 1));
            for (i = 0; i < w * (int)a.cell_h; i++) changed += canvas_buf[GUARD + i] != CLEAR_VAL;
            guards = (canvas_buf[0] == GUARD_VAL) + (canvas_buf[1] == GUARD_VAL) +
                     (canvas_buf[GUARD + w * (int)a.cell_h] == GUARD_VAL) +
                     (canvas_buf[GUARD + w * (int)a.cell_h + 1] == GUARD_VAL);
            check(&t, "guards untouched", 4, guards);
            check(&t, "changed pixels > 0", 1, changed > 0);
            printf("     drew \"%s\" into %dx%u: %d of %d pixels changed\n",
                   s, w, a.cell_h, changed, w * (int)a.cell_h);
        }
        total++; pass += report(&t);
    }

done:
    printf("%d/%d cases passed\n", pass, total);
    return pass == total ? 0 : 1;
}
