/* crc_test.c — host tests for the CRC module. 0 on success, 1 on failure.
 *
 * Cases, in the order they run:
 *   1. the catalogued check values for each parameter set ("123456789");
 *   2. the DUML seeds and the device CRC-8 table prefix;
 *   3. every single-byte input, every family, three inits, table against bitwise;
 *   4. empty input, both a NULL pointer and a real zero-length view;
 *   5. incremental (split) against one-shot, at every split point and at random splits;
 *   6. table against bitwise over one 4096-byte buffer, and split against one-shot there.
 *   7. the confirmed DUML frames, byte for byte, and the wrong directions that miss them.
 */
#include <stdio.h>
#include "crc.h"

#define BUF_MAX 4096u

static int failures;
static unsigned long total_checks;

/* One group of related checks: prints exactly one PASS/FAIL line, and each individual
 * mismatch prints the case name with its expected and actual value. */
typedef struct {
    const char *name;
    unsigned long checks;
    unsigned long bad;
} group;

static void group_begin(group *g, const char *name)
{
    g->name = name;
    g->checks = 0ul;
    g->bad = 0ul;
}

static void group_end(group *g)
{
    total_checks += g->checks;
    if (g->bad != 0ul)
        failures++;
    printf("%s %-56s %lu check(s)\n", g->bad ? "FAIL" : "PASS", g->name, g->checks);
}

static void g_eq(group *g, const char *what, unsigned long long exp, unsigned long long act,
                 unsigned long idx)
{
    g->checks++;
    if (exp == act)
        return;
    g->bad++;
    printf("  FAIL %s: expected 0x%llX, actual 0x%llX (index %lu)\n", what, exp, act, idx);
}

/* The wrappers give every parameter set one signature, so the sweeps below can iterate
 * over the families instead of repeating themselves four times. */
typedef unsigned long long (*crc_fn)(const unsigned char *data, unsigned long len,
                                     unsigned long long init);

static unsigned long long w_crc8_07(const unsigned char *d, unsigned long n, unsigned long long i)
{ return crc8_poly07_msb(d, n, (unsigned char)i); }

static unsigned long long b_crc8_07(const unsigned char *d, unsigned long n, unsigned long long i)
{ return crc8_poly07_msb_bitwise(d, n, (unsigned char)i); }

static unsigned long long w_crc8_31(const unsigned char *d, unsigned long n, unsigned long long i)
{ return crc8_poly31_lsb(d, n, (unsigned char)i); }

static unsigned long long b_crc8_31(const unsigned char *d, unsigned long n, unsigned long long i)
{ return crc8_poly31_lsb_bitwise(d, n, (unsigned char)i); }

static unsigned long long w_crc16_msb(const unsigned char *d, unsigned long n, unsigned long long i)
{ return crc16_poly1021_msb(d, n, (unsigned short)i); }

static unsigned long long b_crc16_msb(const unsigned char *d, unsigned long n, unsigned long long i)
{ return crc16_poly1021_msb_bitwise(d, n, (unsigned short)i); }

static unsigned long long w_crc16_lsb(const unsigned char *d, unsigned long n, unsigned long long i)
{ return crc16_poly1021_lsb(d, n, (unsigned short)i); }

static unsigned long long b_crc16_lsb(const unsigned char *d, unsigned long n, unsigned long long i)
{ return crc16_poly1021_lsb_bitwise(d, n, (unsigned short)i); }

#define FAMILY_COUNT 4u
#define INIT_COUNT   3u

static const struct {
    const char *name;
    crc_fn table;
    crc_fn bitwise;
    unsigned long long init[INIT_COUNT];
} families[FAMILY_COUNT] = {
    { "crc8_poly07_msb",    w_crc8_07,   b_crc8_07,   { 0x00u,   0x77u,   0xFFu   } },
    { "crc8_poly31_lsb",    w_crc8_31,   b_crc8_31,   { 0x00u,   0x77u,   0xFFu   } },
    { "crc16_poly1021_msb", w_crc16_msb, b_crc16_msb, { 0x0000u, 0xFFFFu, 0x3692u } },
    { "crc16_poly1021_lsb", w_crc16_lsb, b_crc16_lsb, { 0x0000u, 0xFFFFu, 0x3692u } }
};

static unsigned long long lcg_state = 0x2545F491u;

static unsigned long lcg_next(void)
{
    lcg_state = lcg_state * 1664525ull + 1013904223ull;
    return (unsigned long)((lcg_state >> 16) & 0xFFFFFFFFull);
}

static const unsigned char k_check[9] = { '1', '2', '3', '4', '5', '6', '7', '8', '9' };

/* ---- 1. catalogued check values ----------------------------------------- */

static void test_check_values(group *g)
{
    g_eq(g, "crc8_poly07_msb \"123456789\" (CRC-8)", 0xF4u, w_crc8_07(k_check, 9u, 0u), 0ul);
    g_eq(g, "crc8_poly07_msb_bitwise \"123456789\"", 0xF4u, b_crc8_07(k_check, 9u, 0u), 0ul);
    g_eq(g, "crc8_poly31_lsb \"123456789\" (MAXIM)", 0xA1u, w_crc8_31(k_check, 9u, 0u), 0ul);
    g_eq(g, "crc8_poly31_lsb_bitwise \"123456789\"", 0xA1u, b_crc8_31(k_check, 9u, 0u), 0ul);

    g_eq(g, "crc16_ccitt_false \"123456789\"", 0x29B1u, crc16_ccitt_false(k_check, 9u), 0ul);
    g_eq(g, "crc16_ccitt_false_bitwise \"123456789\"", 0x29B1u,
         crc16_ccitt_false_bitwise(k_check, 9u), 0ul);
    g_eq(g, "crc16_xmodem \"123456789\"", 0x31C3u, crc16_xmodem(k_check, 9u), 0ul);
    g_eq(g, "crc16_xmodem_bitwise \"123456789\"", 0x31C3u, crc16_xmodem_bitwise(k_check, 9u), 0ul);

    /* The LSB-first 16-bit table is a catalogue entry in its own right, and it is the one
     * DUML's body CRC uses: init 0x0000 is CRC-16/KERMIT, 0xFFFF is CRC-16/MCRF4XX. */
    g_eq(g, "crc16_poly1021_lsb init 0x0000 (KERMIT)", 0x2189u, w_crc16_lsb(k_check, 9u, 0u), 0ul);
    g_eq(g, "crc16_poly1021_lsb_bitwise init 0x0000", 0x2189u,
         b_crc16_lsb(k_check, 9u, 0u), 0ul);
    g_eq(g, "crc16_poly1021_lsb init 0xFFFF (MCRF4XX)", 0x6F91u,
         w_crc16_lsb(k_check, 9u, 0xFFFFu), 0ul);
    g_eq(g, "crc16_poly1021_lsb_bitwise init 0xFFFF", 0x6F91u,
         b_crc16_lsb(k_check, 9u, 0xFFFFu), 0ul);

    /* Fixed-init wrappers must agree with the core they wrap, at every init they claim. */
    g_eq(g, "crc16_ccitt_false == msb init 0xFFFF", w_crc16_msb(k_check, 9u, 0xFFFFu),
         crc16_ccitt_false(k_check, 9u), 0ul);
    g_eq(g, "crc16_xmodem == msb init 0x0000", w_crc16_msb(k_check, 9u, 0u),
         crc16_xmodem(k_check, 9u), 0ul);
}

/* ---- 2. DUML seeds and the device CRC-8 table --------------------------- */

static void test_duml(group *g)
{
    /* The first eight entries of the device's CRC-8 table, as documented and asserted in
     * the upstream crate. With init 0x00 the index of a one-byte input is the byte itself,
     * so these reads are exactly table[0..8). */
    static const unsigned char duml_table_prefix[8] =
        { 0x00u, 0x5Eu, 0xBCu, 0xE2u, 0x61u, 0x3Fu, 0xDDu, 0x83u };
    unsigned char one[1];
    unsigned i;

    g_eq(g, "CRC8_DUML_SEED pinned (// FILL: upstream)", 0x77u, CRC8_DUML_SEED, 0ul);
    g_eq(g, "CRC16_DUML_SEED pinned (// FILL: upstream)", 0x3692u, CRC16_DUML_SEED, 0ul);
    g_eq(g, "u8 seed != u16 seed", 1u, (unsigned long long)(CRC8_DUML_SEED != CRC16_DUML_SEED), 0ul);

    for (i = 0u; i < 8u; i++) {
        one[0] = (unsigned char)i;
        g_eq(g, "device CRC-8 table prefix", duml_table_prefix[i],
             w_crc8_31(one, 1u, 0u), (unsigned long)i);
        g_eq(g, "device CRC-8 table prefix (bitwise)", duml_table_prefix[i],
             b_crc8_31(one, 1u, 0u), (unsigned long)i);
    }

    /* The two DUML entry points are the seeded LSB-first families and nothing else. */
    g_eq(g, "crc8_duml_header == poly31 lsb seeded 0x77", w_crc8_31(k_check, 9u, 0x77u),
         crc8_duml_header(k_check, 9u), 0ul);
    g_eq(g, "crc16_duml_body == poly1021 lsb seeded 0x3692",
         w_crc16_lsb(k_check, 9u, 0x3692u), crc16_duml_body(k_check, 9u), 0ul);
    g_eq(g, "crc8_duml_header of empty input is the seed", 0x77u,
         crc8_duml_header((const unsigned char *)0, 0ul), 0ul);
    g_eq(g, "crc16_duml_body of empty input is the seed", 0x3692u,
         crc16_duml_body((const unsigned char *)0, 0ul), 0ul);
    /* Direction matters: the DUML header CRC is not the MSB-first poly-0x31 reading. */
    g_eq(g, "seeded DUML header CRC differs from the MSB-first 0x07 family",
         (unsigned long long)(crc8_duml_header(k_check, 9u) != w_crc8_07(k_check, 9u, 0x77u)),
         1u, 0ul);
}

/* ---- 3. every single-byte input, exhaustively --------------------------- */

static void test_single_bytes(group *g)
{
    unsigned char one[1];
    unsigned b, f, k;

    for (b = 0u; b < 256u; b++) {
        one[0] = (unsigned char)b;
        for (f = 0u; f < FAMILY_COUNT; f++) {
            for (k = 0u; k < INIT_COUNT; k++) {
                unsigned long long init = families[f].init[k];
                g_eq(g, families[f].name, families[f].table(one, 1u, init),
                     families[f].bitwise(one, 1u, init), b);
            }
        }
    }
    /* A one-byte input with init 0 is a single table lookup, so distinct bytes must land
     * on distinct values: 256 inputs, 256 different results, per 8-bit family. A table
     * row mis-generated by the preprocessor would collide here. */
    for (f = 0u; f < 2u; f++) {
        unsigned long long seen[4] = { 0ull, 0ull, 0ull, 0ull };
        unsigned long long distinct = 0ull;

        for (b = 0u; b < 256u; b++) {
            unsigned long long v;

            one[0] = (unsigned char)b;
            v = families[f].table(one, 1u, 0u) & 0xFFull;
            if ((seen[v >> 6] & (1ull << (v & 63ull))) == 0ull) {
                seen[v >> 6] |= 1ull << (v & 63ull);
                distinct++;
            }
        }
        g_eq(g, "one-byte CRC-8 results are not a bijection", 256ull, distinct, (unsigned long)f);
    }
}

/* ---- 4. empty input ---------------------------------------------------- */

static void test_empty(group *g)
{
    unsigned char unused = 0u;
    unsigned f, k;

    for (f = 0u; f < FAMILY_COUNT; f++) {
        for (k = 0u; k < INIT_COUNT; k++) {
            unsigned long long init = families[f].init[k];
            g_eq(g, families[f].name, init, families[f].table((const unsigned char *)0, 0ul, init), 0ul);
            g_eq(g, families[f].name, init, families[f].bitwise((const unsigned char *)0, 0ul, init), k);
            g_eq(g, families[f].name, init, families[f].table(&unused, 0ul, init), k);
            g_eq(g, families[f].name, init, families[f].bitwise(&unused, 0ul, init), k);
        }
    }
    /* A NULL pointer is documented as empty input whatever the caller passed as len. */
    g_eq(g, "NULL with len 9 is empty input", 0x77u,
         crc8_poly31_lsb((const unsigned char *)0, 9ul, 0x77u), 0ul);
    g_eq(g, "NULL with len 9 is empty input (16-bit)", 0x3692u,
         crc16_poly1021_lsb((const unsigned char *)0, 9ul, 0x3692u), 0ul);
}

/* ---- 5. incremental against one-shot ----------------------------------- */

static unsigned char buf[BUF_MAX];

/* Checks that feeding data[0..n) in the given chunks equals one call over all of it. */
static void check_split(group *g, const unsigned char *data, unsigned long n, unsigned long cut,
                        unsigned long long init, unsigned long idx)
{
    unsigned f;

    for (f = 0u; f < FAMILY_COUNT; f++) {
        unsigned long long one_shot = families[f].table(data, n, init);
        unsigned long long split = families[f].table(data, cut, init);
        split = families[f].table(data + cut, n - cut, split);
        g_eq(g, "incremental != one-shot", one_shot, split, idx);
    }
}

static void test_incremental(group *g)
{
    unsigned long n, cut, round, i;
    unsigned f, k;

    for (i = 0ul; i < BUF_MAX; i++)
        buf[i] = (unsigned char)(lcg_next() & 0xFFul);

    /* Every split point of a 33-byte buffer, every family, every init. */
    for (n = 0ul; n <= 33ul; n++) {
        for (cut = 0ul; cut <= n; cut++) {
            for (f = 0u; f < FAMILY_COUNT; f++)
                for (k = 0u; k < INIT_COUNT; k++)
                    check_split(g, buf, n, cut, families[f].init[k], n * 64ul + cut);
        }
    }

    /* Random lengths split into random numbers of random-sized pieces. */
    for (round = 0ul; round < 200ul; round++) {
        unsigned long len = lcg_next() % 1024ul;
        unsigned long off = 0ul;
        unsigned long long init;

        for (i = 0ul; i < len; i++)
            buf[i] = (unsigned char)(lcg_next() & 0xFFul);
        for (f = 0u; f < FAMILY_COUNT; f++) {
            unsigned long long acc;
            init = families[f].init[round % INIT_COUNT];
            acc = init;
            while (off < len) {
                unsigned long step = lcg_next() % 97ul + 1ul;
                if (step > len - off)
                    step = len - off;
                acc = families[f].table(buf + off, step, acc);
                off += step;
            }
            g_eq(g, "random multi-chunk != one-shot", families[f].table(buf, len, init), acc, round);
            off = 0ul;
        }
    }

    /* A carried value is not the same as restarting: the seed must actually reach the
     * public entry points, or the two results above could agree for the wrong reason. */
    for (f = 0u; f < FAMILY_COUNT; f++) {
        unsigned long long a = families[f].table(buf, 16ul, families[f].init[0]);
        unsigned long long b = families[f].table(buf, 16ul, families[f].init[1]);
        g_eq(g, "family ignores its init argument", 1u,
             (unsigned long long)(a != b), f);
    }
}

/* ---- 6. a 4096-byte buffer, table against bitwise ---------------------- */

static void test_large_buffer(group *g)
{
    unsigned long i, n = BUF_MAX;
    unsigned f, k;

    /* Deliberately not a single repeating byte: a table error confined to one index would
     * still show up when every index appears, but a buffer of one value would not catch a
     * mixing mistake between the register and the byte. */
    for (i = 0ul; i < n; i++)
        buf[i] = (unsigned char)((i & 0xFFul) ^ (lcg_next() & 0x03ul));

    for (f = 0u; f < FAMILY_COUNT; f++) {
        for (k = 0u; k < INIT_COUNT; k++) {
            unsigned long long init = families[f].init[k];
            g_eq(g, families[f].name, families[f].bitwise(buf, n, init),
                 families[f].table(buf, n, init), n);
        }
    }

    /* The same 4096 bytes in 4 KiB-, 1 KiB- and odd-sized pieces. */
    for (f = 0u; f < FAMILY_COUNT; f++) {
        unsigned long long init = families[f].init[2];
        unsigned long long acc = init;
        unsigned long off = 0ul;

        while (off < n) {
            unsigned long step = 1024ul;
            if (step > n - off)
                step = n - off;
            acc = families[f].table(buf + off, step, acc);
            off += step;
        }
        g_eq(g, "4096 in 1 KiB chunks != one-shot", families[f].table(buf, n, init), acc, n);

        acc = init;
        for (off = 0ul; off < n; off++)
            acc = families[f].table(buf + off, 1ul, acc);
        g_eq(g, "4096 in 1-byte chunks != one-shot", families[f].table(buf, n, init), acc, n);
    }
}

/* ---- 7. the confirmed DUML frame vectors --------------------------------- */

/* Real frames from this repository. Both reproduce byte-for-byte under the two LSB-first
 * families and under nothing else in the module, which is what fixes the direction as well
 * as the seeds:
 *
 *   55 0e 04 66 2a 1b 11 27 40 07 64 01 34 9d
 *       empirically verified adb-enable packet, seq 0x2711, cmd 0x07/0x64 —
 *       notes/transport/07-references/upstream/toolya/core/src/lib.rs:285 and
 *       .../core/src/contract.rs:86 (command tuple at contract.rs:20).
 *   55 10 04 56 00 aa aa 19 34 00 00 11 22 33 78 32   (request)
 *   55 10 04 56 80 00 aa 19 34 00 00 11 22 33 50 47   (response)
 *       the parser fixtures at g3ctl/crates/g3-duml/src/capture.rs:235-242.
 *
 * Layout both frames share: byte 3 is the header CRC-8 over bytes [0,3); the last two
 * bytes are the body CRC-16 over [0, len-2), low byte first.
 */
static void test_duml_frames(group *g)
{
    /* ADB-enable, empirically verified against fw 01.00.1600. */
    static const unsigned char enable[14] = {
        0x55u, 0x0Eu, 0x04u, 0x66u, 0x2Au, 0x1Bu, 0x11u,
        0x27u, 0x40u, 0x07u, 0x64u, 0x01u, 0x34u, 0x9Du
    };
    static const unsigned char fixture_req[16] = {
        0x55u, 0x10u, 0x04u, 0x56u, 0x00u, 0xAAu, 0xAAu, 0x19u,
        0x34u, 0x00u, 0x00u, 0x11u, 0x22u, 0x33u, 0x78u, 0x32u
    };
    static const unsigned char fixture_res[16] = {
        0x55u, 0x10u, 0x04u, 0x56u, 0x80u, 0x00u, 0xAAu, 0x19u,
        0x34u, 0x00u, 0x00u, 0x11u, 0x22u, 0x33u, 0x50u, 0x47u
    };
    const unsigned char *frames[3];
    const unsigned long lens[3] = { 14ul, 16ul, 16ul };
    const unsigned char crc8_observed[3] = { 0x66u, 0x56u, 0x56u };
    const unsigned long long crc16_observed[3] = { 0x9D34ull, 0x3278ull, 0x4750ull };
    unsigned long i;

    frames[0] = enable;
    frames[1] = fixture_req;
    frames[2] = fixture_res;

    for (i = 0ul; i < 3ul; i++) {
        const unsigned char *f = frames[i];
        unsigned long n = lens[i];

        /* The declared length agrees with the frame the parser receives. */
        g_eq(g, "length byte 1 | (byte 2 & 3) << 8 == frame length",
             (unsigned long long)n,
             (unsigned long long)(f[1] | ((f[2] & 0x03u) << 8)), i);
        /* Byte 2 keeps only the version bits above the two length bits. */
        g_eq(g, "byte 2 & 0xFC == 0x04 (version marker)", 0x04u,
             (unsigned long long)(f[2] & 0xFCu), i);

        /* Header CRC-8: byte 3, span [0,3), seed 0x77, LSB-first. */
        g_eq(g, "observed header CRC-8", (unsigned long long)crc8_observed[i],
             (unsigned long long)f[3], i);
        g_eq(g, "crc8_duml_header over [0,3) == observed header CRC-8",
             (unsigned long long)crc8_observed[i],
             (unsigned long long)crc8_duml_header(f, 3ul), i);

        /* Body CRC-16: little-endian trailer, span [0, len-2), seed 0x3692, LSB-first. */
        g_eq(g, "observed body CRC-16 from the little-endian trailer",
             crc16_observed[i],
             (unsigned long long)(f[n - 2] | ((unsigned long)f[n - 1] << 8)), i);
        g_eq(g, "crc16_duml_body over [0, len-2) == observed body CRC-16",
             crc16_observed[i], (unsigned long long)crc16_duml_body(f, n - 2), i);
        /* Including the trailer changes the value, so the span really stops at len-2. */
        g_eq(g, "crc16_duml_body over [0, len) != observed body CRC-16", 1u,
             (unsigned long long)(crc16_duml_body(f, n) != crc16_observed[i]), i);
    }

    /* The MSB-first readings and the catalogue inits do not reproduce the frame. That is
     * the discriminator: a plausible-but-wrong direction returns a plausible wrong CRC. */
    g_eq(g, "poly07 MSB seeded 0x77 != observed header CRC-8",
         1u, (unsigned long long)(w_crc8_07(enable, 3ul, 0x77u) != 0x66u), 0ul);
    g_eq(g, "poly31 LSB unseeded != observed header CRC-8",
         1u, (unsigned long long)(w_crc8_31(enable, 3ul, 0x00u) != 0x66u), 0ul);
    g_eq(g, "CCITT-FALSE != observed body CRC-16", 1u,
         (unsigned long long)(crc16_ccitt_false(enable, 12ul) != 0x9D34u), 0ul);
    g_eq(g, "XMODEM != observed body CRC-16", 1u,
         (unsigned long long)(crc16_xmodem(enable, 12ul) != 0x9D34u), 0ul);
    g_eq(g, "poly1021 MSB seeded 0x3692 != observed body CRC-16", 1u,
         (unsigned long long)(w_crc16_msb(enable, 12ul, 0x3692u) != 0x9D34u), 0ul);
    g_eq(g, "poly1021 LSB unseeded != observed body CRC-16", 1u,
         (unsigned long long)(w_crc16_lsb(enable, 12ul, 0x0000u) != 0x9D34u), 0ul);
}

int main(void)
{
    group g;

    group_begin(&g, "catalogued check values");
    test_check_values(&g);
    group_end(&g);

    group_begin(&g, "DUML seeds and device CRC-8 table prefix");
    test_duml(&g);
    group_end(&g);

    group_begin(&g, "every single-byte input, table == bitwise");
    test_single_bytes(&g);
    group_end(&g);

    group_begin(&g, "empty input");
    test_empty(&g);
    group_end(&g);

    group_begin(&g, "incremental == one-shot");
    test_incremental(&g);
    group_end(&g);

    group_begin(&g, "4096-byte buffer, table == bitwise");
    test_large_buffer(&g);
    group_end(&g);

    group_begin(&g, "DUML frame vectors (confirmed)");
    test_duml_frames(&g);
    group_end(&g);

    printf("%s: %lu check(s), %d group(s) failed\n", failures ? "FAIL" : "PASS", total_checks,
           failures);
    return failures ? 1 : 0;
}
