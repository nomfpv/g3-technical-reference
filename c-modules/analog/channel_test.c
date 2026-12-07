/* channel_test.c — host tests for the 5.8 GHz analog video band plan.
 * 0 on success, 1 on failure. One line per case, no fixture files, no framework.
 *
 * The band plan is real radio data, so the order the frequencies are stored in is
 * not a free choice: band A is numbered from the top of the band down (A1 = 5865)
 * and band E is two blocks (E1..E4 counting down, then E5..E8 restarting above E4
 * at 5885). Those shapes are asserted step by step below, exactly as the plan has
 * them, instead of being assumed to be one increasing sweep.
 */
#include <stdio.h>
#include <string.h>
#include "channel.h"

static int failures;

/* ------------------------------------------------------------------ reporting */

static void check_int(const char *name, long want, long got)
{
    int pass = want == got;
    if (!pass)
        failures++;
    printf("%s %-50s expected %ld actual %ld\n", pass ? "PASS" : "FAIL", name, want, got);
}

static void check_str(const char *name, const char *want, const char *got)
{
    int pass;
    if (!want || !got)
        pass = want == got;
    else
        pass = strcmp(want, got) == 0;
    if (!pass)
        failures++;
    printf("%s %-50s expected %s actual %s\n", pass ? "PASS" : "FAIL", name,
           want ? want : "(null)", got ? got : "(null)");
}

/* ------------------------------------------------------------------- fixtures */

static const avc_band k_bands[AVC_BAND_COUNT] = {
    AVC_BAND_A, AVC_BAND_B, AVC_BAND_E, AVC_BAND_F, AVC_BAND_R, AVC_BAND_L
};

/* Step from channel n to n+1, in MHz, per band. Encodes the whole table: a typo in
 * any single frequency shows up here even if it keeps the values monotone. */
static const int k_step[AVC_BAND_COUNT][AVC_CHANNELS_PER_BAND - 1u] = {
    /* A: counts down from the top of the band */ { -20, -20, -20, -20, -20, -20, -20 },
    /* B */                                     {  19,  19,  19,  19,  19,  19,  19 },
    /* E: E1..E4 down, then E5..E8 restart above E4 */ { -20, -20, -20, 240, 20, 20, 20 },
    /* F */                                     {  20,  20,  20,  20,  20,  20,  20 },
    /* R */                                     {  37,  37,  37,  37,  37,  37,  37 },
    /* L */                                     {  37,  37,  37,  37,  37,  37,  37 }
};

/* Ascending / descending step counts per band, straight from k_step. */
static const int k_asc[AVC_BAND_COUNT]  = { 0, 7, 4, 7, 7, 7 };
static const int k_desc[AVC_BAND_COUNT] = { 7, 0, 3, 0, 0, 0 };

static const char *band_tag(avc_band band)
{
    const char *s = avc_band_name(band);
    return s ? s : "?";
}

/* Frequency of a validated channel, failing the run if the lookup refuses. */
static unsigned freq_of(avc_band band, unsigned channel)
{
    unsigned f = 0u;
    int st = avc_freq_mhz(band, channel, &f);

    if (st != AVC_OK) {
        failures++;
        printf("FAIL %-50s expected AVC_OK actual %d\n", "avc_freq_mhz", st);
        return 0u;
    }
    return f;
}

static unsigned pos_of(const avc_channel *ch)
{
    return (unsigned)ch->band * AVC_CHANNELS_PER_BAND + ch->channel - 1u;
}

/* ------------------------------------------------------------------ per band */

/* Monotone and duplicate-free inside one band, plus the exact step sizes. */
static void test_band_shape(avc_band band)
{
    unsigned f[AVC_CHANNELS_PER_BAND];
    const char *nm = band_tag(band);
    char label[80];
    unsigned i, j, dups = 0u, asc = 0u, desc = 0u, flat = 0u;

    for (i = 0u; i < AVC_CHANNELS_PER_BAND; i++)
        f[i] = freq_of(band, i + 1u);

    for (i = 0u; i < AVC_CHANNELS_PER_BAND; i++)
        for (j = i + 1u; j < AVC_CHANNELS_PER_BAND; j++)
            if (f[i] == f[j])
                dups++;

    snprintf(label, sizeof label, "band %s: duplicate frequencies", nm);
    check_int(label, 0, (long)dups);

    for (i = 0u; i + 1u < AVC_CHANNELS_PER_BAND; i++) {
        if (f[i + 1u] > f[i])
            asc++;
        else if (f[i + 1u] < f[i])
            desc++;
        else
            flat++;
    }

    snprintf(label, sizeof label, "band %s: ascending steps", nm);
    check_int(label, (long)k_asc[band], (long)asc);
    snprintf(label, sizeof label, "band %s: descending steps", nm);
    check_int(label, (long)k_desc[band], (long)desc);
    snprintf(label, sizeof label, "band %s: flat steps", nm);
    check_int(label, 0, (long)flat);

    for (i = 0u; i + 1u < AVC_CHANNELS_PER_BAND; i++) {
        snprintf(label, sizeof label, "band %s: step CH%u to CH%u, MHz", nm, i + 1u, i + 2u);
        check_int(label, (long)k_step[band][i], (long)f[i + 1u] - (long)f[i]);
    }

    /* Every entry of the band must come back from a band-scoped nearest search,
     * including R7 at 5880 MHz, which the whole-plan search hands to F8. */
    for (i = 1u; i <= AVC_CHANNELS_PER_BAND; i++) {
        avc_channel got;
        unsigned dist = 999u;
        int st;

        got.band = AVC_BAND_L;
        got.channel = 99u;
        got.freq_mhz = 0u;

        st = avc_nearest_in_band(band, f[i - 1u], &got, &dist);
        {
            int pass = st == AVC_OK && got.band == band && got.channel == i && dist == 0u;
            if (!pass)
                failures++;
            snprintf(label, sizeof label, "band %s: CH%u round-trips through nearest", nm, i);
            printf("%s %-50s expected %s CH%u dist 0 actual %s CH%u dist %u (status %d)\n",
                   pass ? "PASS" : "FAIL", label, nm, i, band_tag(got.band), got.channel, dist, st);
        }
    }
}

/* --------------------------------------------------------------- known values */

typedef struct {
    const char *name;
    avc_band band;
    unsigned channel;
    unsigned freq;
} spot;

static const spot k_spot[] = {
    /* The three anchor values the whole table is checked against. */
    { "Raceband R1 (anchor)", AVC_BAND_R, 1u, 5658u },
    { "band A A1 (anchor)",   AVC_BAND_A, 1u, 5865u },
    { "band E E1 (anchor)",   AVC_BAND_E, 1u, 5705u },
    /* Band ends, and the two places the plan is not one clean ramp. */
    { "band A A8",            AVC_BAND_A, 8u, 5725u },
    { "band B B1",            AVC_BAND_B, 1u, 5733u },
    { "band B B8",            AVC_BAND_B, 8u, 5866u },
    { "band E E4",            AVC_BAND_E, 4u, 5645u },
    { "band E E5",            AVC_BAND_E, 5u, 5885u },
    { "band E E8",            AVC_BAND_E, 8u, 5945u },
    { "band F F1",            AVC_BAND_F, 1u, 5740u },
    { "band F F8",            AVC_BAND_F, 8u, 5880u },
    { "band R R4",            AVC_BAND_R, 4u, 5769u },
    { "band R R7",            AVC_BAND_R, 7u, 5880u },
    { "band R R8",            AVC_BAND_R, 8u, 5917u },
    { "band L L1",            AVC_BAND_L, 1u, 5362u },
    { "band L L8",            AVC_BAND_L, 8u, 5621u }
};

static void test_known_values(void)
{
    unsigned i;

    for (i = 0u; i < (unsigned)(sizeof k_spot / sizeof k_spot[0]); i++)
        check_int(k_spot[i].name, (long)k_spot[i].freq,
                  (long)freq_of(k_spot[i].band, k_spot[i].channel));
}

/* --------------------------------------------------------------- enumeration */

static void test_enumeration(void)
{
    avc_channel ch;
    unsigned pos, i, mismatches = 0u, per_band[AVC_BAND_COUNT];
    unsigned total = avc_channel_total();
    char label[80];

    check_int("avc_channel_total()", (long)AVC_CHANNEL_TOTAL, (long)total);
    check_int("bands * channels per band == total",
              (long)AVC_CHANNEL_TOTAL, (long)(AVC_BAND_COUNT * AVC_CHANNELS_PER_BAND));

    for (i = 0u; i < AVC_BAND_COUNT; i++)
        per_band[i] = 0u;

    for (pos = 0u; pos < total; pos++) {
        avc_band want_band = (avc_band)(pos / AVC_CHANNELS_PER_BAND);
        unsigned want_ch = pos % AVC_CHANNELS_PER_BAND + 1u;

        ch.band = AVC_BAND_L;
        ch.channel = 99u;
        ch.freq_mhz = 0u;

        if (avc_channel_at(pos, &ch) != AVC_OK) {
            failures++;
            printf("FAIL %-50s expected AVC_OK actual error\n", "avc_channel_at");
            continue;
        }
        if (ch.band != want_band || ch.channel != want_ch ||
            ch.freq_mhz != freq_of(want_band, want_ch))
            mismatches++;
        if ((unsigned)ch.band < AVC_BAND_COUNT)
            per_band[ch.band]++;
    }

    check_int("enumeration: pos -> band/channel/freq", 0, (long)mismatches);

    for (i = 0u; i < AVC_BAND_COUNT; i++) {
        snprintf(label, sizeof label, "enumeration: entries in band %s", band_tag(k_bands[i]));
        check_int(label, (long)AVC_CHANNELS_PER_BAND, (long)per_band[i]);
    }

    ch.band = AVC_BAND_L;
    ch.channel = 99u;
    ch.freq_mhz = 0u;
    if (avc_channel_at(0u, &ch) == AVC_OK) {
        {
            int pass = ch.band == AVC_BAND_A && ch.channel == 1u && ch.freq_mhz == 5865u;
            if (!pass)
                failures++;
            printf("%s %-50s expected A 1 5865 actual %s %u %u\n", pass ? "PASS" : "FAIL",
                   "enumeration: first entry is A1", band_tag(ch.band), ch.channel, ch.freq_mhz);
        }
    } else {
        failures++;
        printf("FAIL %-50s expected AVC_OK actual error\n", "avc_channel_at(0)");
    }

    ch.band = AVC_BAND_A;
    ch.channel = 99u;
    ch.freq_mhz = 0u;
    if (avc_channel_at(total - 1u, &ch) == AVC_OK) {
        {
            int pass = ch.band == AVC_BAND_L && ch.channel == 8u && ch.freq_mhz == 5621u;
            if (!pass)
                failures++;
            printf("%s %-50s expected L 8 5621 actual %s %u %u\n", pass ? "PASS" : "FAIL",
                   "enumeration: last entry is L8", band_tag(ch.band), ch.channel, ch.freq_mhz);
        }
    } else {
        failures++;
        printf("FAIL %-50s expected AVC_OK actual error\n", "avc_channel_at(47)");
    }
}

/* ------------------------------------------------------------------- nearest */

static void check_nearest(const char *name, unsigned freq, avc_band want_band,
                          unsigned want_ch, unsigned want_dist)
{
    avc_channel got;
    unsigned dist = 999u;
    int st, pass;

    got.band = AVC_BAND_L;
    got.channel = 99u;
    got.freq_mhz = 0u;

    st = avc_nearest(freq, &got, &dist);
    pass = st == AVC_OK && got.band == want_band && got.channel == want_ch &&
           dist == want_dist;
    if (!pass)
        failures++;
    printf("%s %-50s expected %s CH%u dist %u actual %s CH%u dist %u (status %d)\n",
           pass ? "PASS" : "FAIL", name, band_tag(want_band), want_ch, want_dist,
           band_tag(got.band), got.channel, dist, st);
}

static void check_nearest_in_band(const char *name, avc_band band, unsigned freq,
                                  unsigned want_ch, unsigned want_dist)
{
    avc_channel got;
    unsigned dist = 999u;
    int st, pass;

    got.band = AVC_BAND_L;
    got.channel = 99u;
    got.freq_mhz = 0u;

    st = avc_nearest_in_band(band, freq, &got, &dist);
    pass = st == AVC_OK && got.band == band && got.channel == want_ch &&
           dist == want_dist;
    if (!pass)
        failures++;
    printf("%s %-50s expected %s CH%u dist %u actual %s CH%u dist %u (status %d)\n",
           pass ? "PASS" : "FAIL", name, band_tag(band), want_ch, want_dist,
           band_tag(got.band), got.channel, dist, st);
}

static void test_nearest_cases(void)
{
    unsigned pos, dist, misses = 0u, miss_pos = 0u;
    avc_channel near;

    /* Exact hits, offsets, and both documented tie-breaks. */
    check_nearest("nearest 5658 MHz is R1, exact", 5658u, AVC_BAND_R, 1u, 0u);
    check_nearest("nearest 5660 MHz is R1, 2 MHz off", 5660u, AVC_BAND_R, 1u, 2u);
    check_nearest("nearest 5795 MHz is B4 (5790), 5 MHz off", 5795u, AVC_BAND_B, 4u, 5u);
    check_nearest("nearest 5700 MHz tie goes to E1 (lowest band)", 5700u, AVC_BAND_E, 1u, 5u);
    check_nearest("nearest 5880 MHz tie goes to F8, not R7", 5880u, AVC_BAND_F, 8u, 0u);
    check_nearest("nearest 6000 MHz is E8 (5945)", 6000u, AVC_BAND_E, 8u, 55u);
    check_nearest("nearest 5300 MHz is L1", 5300u, AVC_BAND_L, 1u, 62u);
    check_nearest("nearest 1 MHz is L1 (no rejection of low freq)", 1u, AVC_BAND_L, 1u, 5361u);

    /* Band-scoped search resolves the 5880 MHz collision the other way. */
    check_nearest_in_band("in-band R: 5880 MHz is R7", AVC_BAND_R, 5880u, 7u, 0u);
    check_nearest_in_band("in-band F: 5880 MHz is F8", AVC_BAND_F, 5880u, 8u, 0u);
    check_nearest_in_band("in-band A: 5795 MHz tie goes to A4 (lowest channel)",
                          AVC_BAND_A, 5795u, 4u, 10u);
    check_nearest_in_band("in-band E: 5640 MHz is E4", AVC_BAND_E, 5640u, 4u, 5u);
    check_nearest_in_band("in-band L: 5600 MHz is L7", AVC_BAND_L, 5600u, 7u, 16u);

    /* Every entry of the plan maps back to itself through the whole-plan search,
     * except where another band carries the same frequency earlier in the
     * enumeration (nearest() then documents "lowest band id wins"). */
    for (pos = 0u; pos < avc_channel_total(); pos++) {
        avc_channel ch;

        ch.band = AVC_BAND_L;
        ch.channel = 99u;
        ch.freq_mhz = 0u;
        dist = 999u;

        if (avc_channel_at(pos, &ch) != AVC_OK)
            continue;
        if (avc_nearest(ch.freq_mhz, &near, &dist) != AVC_OK) {
            failures++;
            printf("FAIL %-50s expected AVC_OK actual error (pos %u)\n",
                   "global round-trip", pos);
            continue;
        }
        if (dist != 0u) {
            failures++;
            printf("FAIL %-50s expected dist 0 actual %u (pos %u)\n",
                   "global round-trip distance", dist, pos);
            continue;
        }
        if (near.band == ch.band && near.channel == ch.channel)
            continue;
        if (near.freq_mhz == ch.freq_mhz && pos_of(&near) < pos) {
            misses++;
            miss_pos = pos;
            continue;
        }
        failures++;
        printf("FAIL %-50s expected self actual %s CH%u (pos %u)\n", "global round-trip",
               band_tag(near.band), near.channel, pos);
    }

    check_int("global round-trip: entries resolving to an earlier duplicate",
              1, (long)misses);

    near.band = AVC_BAND_L;
    near.channel = 99u;
    near.freq_mhz = 0u;
    {
        int st = avc_channel_at(miss_pos, &near);
        int pass = st == AVC_OK && near.band == AVC_BAND_R && near.channel == 7u &&
                   near.freq_mhz == 5880u;
        if (!pass)
            failures++;
        printf("%s %-50s expected R CH7 5880 actual %s CH%u %u (status %d)\n",
               pass ? "PASS" : "FAIL", "that duplicate is R7", band_tag(near.band),
               near.channel, near.freq_mhz, st);
    }
}

/* ---------------------------------------------------- plan-wide consistency */

static void test_global_duplicates(void)
{
    unsigned i, j, pairs = 0u, last_freq = 0u, a_pos = 0u, b_pos = 0u;
    avc_channel a, b;
    char label[80];

    for (i = 0u; i < AVC_CHANNEL_TOTAL; i++) {
        a.band = AVC_BAND_A;
        a.channel = 0u;
        a.freq_mhz = 0u;
        if (avc_channel_at(i, &a) != AVC_OK)
            continue;
        for (j = i + 1u; j < AVC_CHANNEL_TOTAL; j++) {
            b.band = AVC_BAND_A;
            b.channel = 0u;
            b.freq_mhz = 0u;
            if (avc_channel_at(j, &b) != AVC_OK)
                continue;
            if (a.freq_mhz == b.freq_mhz) {
                pairs++;
                last_freq = a.freq_mhz;
                a_pos = i;
                b_pos = j;
            }
        }
    }

    check_int("plan: frequency pairs shared by two channels", 1, (long)pairs);
    check_int("plan: that shared frequency", 5880, (long)last_freq);

    /* No band carries a frequency twice, so a shared frequency always spans two
     * bands. The single collision in the plan is Fatshark F8 = Raceband R7. */
    a.band = AVC_BAND_A;
    a.channel = 0u;
    a.freq_mhz = 0u;
    b.band = AVC_BAND_A;
    b.channel = 0u;
    b.freq_mhz = 0u;
    if (avc_channel_at(a_pos, &a) == AVC_OK && avc_channel_at(b_pos, &b) == AVC_OK) {
        int pass = a.band == AVC_BAND_F && a.channel == 8u &&
                   b.band == AVC_BAND_R && b.channel == 7u;
        if (!pass)
            failures++;
        snprintf(label, sizeof label, "plan: the shared frequency is F8 and R7");
        printf("%s %-50s expected F CH8 / R CH7 actual %s CH%u / %s CH%u\n",
               pass ? "PASS" : "FAIL", label, band_tag(a.band), a.channel,
               band_tag(b.band), b.channel);
    } else {
        failures++;
        printf("FAIL %-50s expected AVC_OK actual error\n", "plan: shared pair lookup");
    }
}

/* ---------------------------------------------------------------------- names */

static void test_parse(void)
{
    unsigned i;
    char label[80];

    for (i = 0u; i < AVC_BAND_COUNT; i++) {
        const char *short_name = avc_band_name(k_bands[i]);
        const char *long_name = avc_band_long_name(k_bands[i]);
        avc_band got;

        got = AVC_BAND_L;
        check_int("short name parses back to its band", (long)k_bands[i],
                  avc_band_parse(short_name, short_name ? (unsigned)strlen(short_name) : 0u,
                                 &got) == AVC_OK ? (long)got : -1L);

        snprintf(label, sizeof label, "long name \"%s\" parses back", long_name ? long_name : "?");
        got = AVC_BAND_L;
        check_int(label, (long)k_bands[i],
                  avc_band_parse(long_name, long_name ? (unsigned)strlen(long_name) : 0u,
                                 &got) == AVC_OK ? (long)got : -1L);
    }

    {
        static const char *const names[] = {
            "A", "a", "boscam a", "BOSCAM_A", "boscam-a", "TBS",
            "b", "Boscam B", "e", "dji", "Boscam E",
            "f", "Fatshark", "immersionrc", "Immersion RC", "airwave",
            "r", "raceband", "Race Band", "r-band",
            "l", "lowrace", "low race", "lowband", "  low band  "
        };
        static const avc_band want[] = {
            AVC_BAND_A, AVC_BAND_A, AVC_BAND_A, AVC_BAND_A, AVC_BAND_A, AVC_BAND_A,
            AVC_BAND_B, AVC_BAND_B, AVC_BAND_E, AVC_BAND_E, AVC_BAND_E,
            AVC_BAND_F, AVC_BAND_F, AVC_BAND_F, AVC_BAND_F, AVC_BAND_F,
            AVC_BAND_R, AVC_BAND_R, AVC_BAND_R, AVC_BAND_R,
            AVC_BAND_L, AVC_BAND_L, AVC_BAND_L, AVC_BAND_L, AVC_BAND_L
        };
        unsigned n = (unsigned)(sizeof names / sizeof names[0]);

        for (i = 0u; i < n; i++) {
            avc_band got = AVC_BAND_A;
            int st = avc_band_parse(names[i], (unsigned)strlen(names[i]), &got);

            snprintf(label, sizeof label, "parse \"%s\"", names[i]);
            check_int(label, (long)want[i], st == AVC_OK ? (long)got : -1L);
        }
    }

    {
        /* Not NUL-terminated: len alone bounds the name. */
        static const char raw8[8] = { 'r', 'a', 'c', 'e', 'b', 'a', 'n', 'd' };
        avc_band got = AVC_BAND_A;
        int st = avc_band_parse(raw8, 8u, &got);
        check_int("parse non-terminated \"raceband\" (len 8)", (long)AVC_BAND_R,
                  st == AVC_OK ? (long)got : -1L);

        /* Embedded NUL ends the name even when len runs on. */
        got = AVC_BAND_L;
        st = avc_band_parse("A\0raceband", 11u, &got);
        check_int("parse \"A\\0raceband\"", (long)AVC_BAND_A, st == AVC_OK ? (long)got : -1L);
    }

    {
        avc_band got = AVC_BAND_L;
        check_int("parse \"racebands\" is unknown", (long)AVC_E_NAME,
                  (long)avc_band_parse("racebands", 9u, &got));
        check_int("parse \"\" is refused", (long)AVC_E_NAME, (long)avc_band_parse("", 0u, &got));
        check_int("parse \"   \" is refused", (long)AVC_E_NAME,
                  (long)avc_band_parse("   ", 3u, &got));
        check_int("parse \"band a\" is unknown", (long)AVC_E_NAME,
                  (long)avc_band_parse("band a", 6u, &got));
        check_int("parse over 24 bytes is refused", (long)AVC_E_NAME,
                  (long)avc_band_parse("aaaaaaaaaaaaaaaaaaaaaaaaa", 25u, &got));
        check_int("parse NULL name", (long)AVC_E_ARG, (long)avc_band_parse(0, 1u, &got));
        check_int("parse NULL out_band", (long)AVC_E_ARG,
                  (long)avc_band_parse("A", 1u, (avc_band *)0));
        check_int("refused parse leaves out_band alone", (long)AVC_BAND_L, (long)got);
    }

    check_str("avc_band_name(A)", "A", avc_band_name(AVC_BAND_A));
    check_str("avc_band_long_name(A)", "Boscam A", avc_band_long_name(AVC_BAND_A));
    check_str("avc_band_long_name(R)", "Raceband", avc_band_long_name(AVC_BAND_R));
    check_str("avc_band_name(6) is NULL", (const char *)0,
              avc_band_name((avc_band)AVC_BAND_COUNT));
    check_str("avc_band_long_name(-1) is NULL", (const char *)0,
              avc_band_long_name((avc_band)-1));
}

/* ------------------------------------------------------------------- refusals */

static void test_refusals(void)
{
    unsigned f = 0xFFFFu, n = 0xFFFFu, d = 0xFFFFu;
    avc_channel ch;

    /* avc_freq_mhz */
    check_int("freq: channel 0", (long)AVC_E_CHANNEL,
              (long)avc_freq_mhz(AVC_BAND_A, 0u, &f));
    check_int("freq: channel 9", (long)AVC_E_CHANNEL,
              (long)avc_freq_mhz(AVC_BAND_A, AVC_CHANNELS_PER_BAND + 1u, &f));
    check_int("freq: channel 0xFFFFFFFF", (long)AVC_E_CHANNEL,
              (long)avc_freq_mhz(AVC_BAND_A, 0xFFFFFFFFu, &f));
    check_int("freq: band 6", (long)AVC_E_BAND,
              (long)avc_freq_mhz((avc_band)AVC_BAND_COUNT, 1u, &f));
    check_int("freq: band -1", (long)AVC_E_BAND, (long)avc_freq_mhz((avc_band)-1, 1u, &f));
    check_int("freq: NULL out", (long)AVC_E_ARG,
              (long)avc_freq_mhz(AVC_BAND_A, 1u, (unsigned *)0));
    check_int("freq: refused calls write nothing", 0xFFFFL, (long)f);

    /* avc_band_channel_count */
    check_int("count: band A", (long)AVC_OK,
              (long)avc_band_channel_count(AVC_BAND_A, &n));
    check_int("count: band A is 8", (long)AVC_CHANNELS_PER_BAND, (long)n);
    n = 0xFFFFu;
    check_int("count: band 9", (long)AVC_E_BAND,
              (long)avc_band_channel_count((avc_band)9, &n));
    check_int("count: NULL out", (long)AVC_E_ARG,
              (long)avc_band_channel_count(AVC_BAND_A, (unsigned *)0));
    check_int("count: refused call writes nothing", 0xFFFFL, (long)n);

    /* avc_channel_at */
    ch.band = AVC_BAND_L;
    ch.channel = 99u;
    ch.freq_mhz = 0u;
    check_int("enum: pos == total", (long)AVC_E_CHANNEL,
              (long)avc_channel_at(AVC_CHANNEL_TOTAL, &ch));
    check_int("enum: pos 0xFFFFFFFF", (long)AVC_E_CHANNEL,
              (long)avc_channel_at(0xFFFFFFFFu, &ch));
    check_int("enum: NULL out", (long)AVC_E_ARG,
              (long)avc_channel_at(0u, (avc_channel *)0));
    check_int("enum: refused call writes nothing", 99L, (long)ch.channel);

    /* avc_nearest */
    check_int("nearest: 0 MHz is refused", (long)AVC_E_FREQ,
              (long)avc_nearest(0u, &ch, &d));
    d = 0xFFFFu;
    check_int("nearest: NULL out_ch", (long)AVC_E_ARG,
              (long)avc_nearest(5660u, (avc_channel *)0, &d));
    check_int("nearest: NULL out_dist", (long)AVC_E_ARG,
              (long)avc_nearest(5660u, &ch, (unsigned *)0));
    check_int("nearest: refused calls write nothing", 0xFFFFL, (long)d);

    /* avc_nearest_in_band */
    d = 0xFFFFu;
    check_int("in-band: band 6", (long)AVC_E_BAND,
              (long)avc_nearest_in_band((avc_band)AVC_BAND_COUNT, 5660u, &ch, &d));
    check_int("in-band: 0 MHz is refused", (long)AVC_E_FREQ,
              (long)avc_nearest_in_band(AVC_BAND_R, 0u, &ch, &d));
    check_int("in-band: NULL out_ch", (long)AVC_E_ARG,
              (long)avc_nearest_in_band(AVC_BAND_R, 5660u, (avc_channel *)0, &d));
    check_int("in-band: NULL out_dist", (long)AVC_E_ARG,
              (long)avc_nearest_in_band(AVC_BAND_R, 5660u, &ch, (unsigned *)0));
    check_int("in-band: refused calls write nothing", 0xFFFFL, (long)d);
}

/* ----------------------------------------------------------------------- main */

int main(void)
{
    unsigned i;

    check_int("AVC_BAND_COUNT", (long)AVC_BAND_COUNT,
              (long)(sizeof k_bands / sizeof k_bands[0]));
    check_int("AVC_CHANNELS_PER_BAND", 8, (long)AVC_CHANNELS_PER_BAND);

    for (i = 0u; i < AVC_BAND_COUNT; i++) {
        char label[80];
        unsigned n = 0u;

        snprintf(label, sizeof label, "band %s: channel count", band_tag(k_bands[i]));
        check_int(label, (long)AVC_CHANNELS_PER_BAND,
                  avc_band_channel_count(k_bands[i], &n) == AVC_OK ? (long)n : -1L);

        test_band_shape(k_bands[i]);
    }

    test_known_values();
    test_enumeration();
    test_nearest_cases();
    test_global_duplicates();
    test_parse();
    test_refusals();

    printf("%s: %d failure(s)\n", failures ? "FAIL" : "PASS", failures);
    return failures ? 1 : 0;
}
