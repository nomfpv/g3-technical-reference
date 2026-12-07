/* channel.c — FPV 5.8 GHz analog video band plan.
 * Freestanding: no libc, no allocation, no mutable state, static const tables. */
#include "channel.h"

_Static_assert(AVC_BAND_COUNT * AVC_CHANNELS_PER_BAND == AVC_CHANNEL_TOTAL,
               "AVC_CHANNEL_TOTAL must cover every band's channels");
_Static_assert(AVC_CHANNELS_PER_BAND > 1u,
               "the nearest-channel scans assume at least two channels per band");

/* Centre frequencies in MHz, channel 1 first, exactly as each band is numbered on
 * real gear. A counts down from the top; E is two blocks (E1..E4, then E5..E8
 * restarting at 5885 above E4) because that is the factory Boscam E table. */
static const unsigned short avc_tab[AVC_BAND_COUNT][AVC_CHANNELS_PER_BAND] = {
    /* A  Boscam A            */ { 5865u, 5845u, 5825u, 5805u, 5785u, 5765u, 5745u, 5725u },
    /* B  Boscam B            */ { 5733u, 5752u, 5771u, 5790u, 5809u, 5828u, 5847u, 5866u },
    /* E  Boscam E / DJI      */ { 5705u, 5685u, 5665u, 5645u, 5885u, 5905u, 5925u, 5945u },
    /* F  Fatshark / ImmRC    */ { 5740u, 5760u, 5780u, 5800u, 5820u, 5840u, 5860u, 5880u },
    /* R  Raceband            */ { 5658u, 5695u, 5732u, 5769u, 5806u, 5843u, 5880u, 5917u },
    /* L  Lowrace / Lowband   */ { 5362u, 5399u, 5436u, 5473u, 5510u, 5547u, 5584u, 5621u }
};

static const char *const avc_short_name[AVC_BAND_COUNT] = {
    "A", "B", "E", "F", "R", "L"
};

static const char *const avc_long_name[AVC_BAND_COUNT] = {
    "Boscam A", "Boscam B", "Boscam E", "Fatshark", "Raceband", "Lowrace"
};

#define AVC_NAME_MAX 24u

typedef struct {
    const char *text;    /* folded form: lower case, single spaces, no ends */
    avc_band band;
} avc_alias;

static const avc_alias avc_aliases[] = {
    { "a",            AVC_BAND_A }, { "boscam a",   AVC_BAND_A }, { "tbs",        AVC_BAND_A },
    { "b",            AVC_BAND_B }, { "boscam b",   AVC_BAND_B },
    { "e",            AVC_BAND_E }, { "boscam e",   AVC_BAND_E }, { "dji",        AVC_BAND_E },
    { "f",            AVC_BAND_F }, { "fatshark",   AVC_BAND_F }, { "immersionrc", AVC_BAND_F },
    { "immersion rc", AVC_BAND_F }, { "airwave",    AVC_BAND_F },
    { "r",            AVC_BAND_R }, { "raceband",   AVC_BAND_R }, { "race band",  AVC_BAND_R },
    { "r band",       AVC_BAND_R },
    { "l",            AVC_BAND_L }, { "lowrace",    AVC_BAND_L }, { "low race",   AVC_BAND_L },
    { "lowband",      AVC_BAND_L }, { "low band",   AVC_BAND_L }
};

#define AVC_ALIAS_COUNT (sizeof avc_aliases / sizeof avc_aliases[0])

static int band_ok(avc_band band)
{
    return (unsigned)band < AVC_BAND_COUNT;
}

static unsigned chan_ok(unsigned channel)
{
    return channel >= 1u && channel <= AVC_CHANNELS_PER_BAND;
}

/* Centre frequency of a validated band and channel. */
static unsigned tab_freq(avc_band band, unsigned channel)
{
    return (unsigned)avc_tab[band][channel - 1u];
}

static unsigned tab_distance(unsigned a, unsigned b)
{
    return a > b ? a - b : b - a;
}

/* Lower case, runs of ' '/'_'/'-' folded to one space, both ends trimmed.
 * Writes at most cap - 1 bytes plus the terminator. Returns the folded length,
 * or 0 if it would not fit. An embedded NUL ends the name even when len runs on,
 * so a length-bounded caller and a C string agree on where the name stops. */
static unsigned fold_name(const char *name, unsigned len, char *out, unsigned cap)
{
    unsigned i, n = 0u;
    int pending = 0;

    for (i = 0u; i < len; i++) {
        char c = name[i];

        if (c == '\0')
            break;
        if (c == ' ' || c == '_' || c == '-' || c == '\t') {
            pending = n > 0u;      /* drop leading and repeated separators */
            continue;
        }
        if (c >= 'A' && c <= 'Z')
            c = (char)(c - 'A' + 'a');
        if (pending) {
            if (n + 1u >= cap)
                return 0u;
            out[n++] = ' ';
            pending = 0;
        }
        if (n + 1u >= cap)
            return 0u;
        out[n++] = c;
    }
    out[n] = '\0';
    return n;
}

/* Does the folded name of length n equal the NUL-terminated candidate? Stops at the
 * candidate's terminator, so an over-long folded name can never read past it. */
static int name_is(const char *folded, unsigned n, const char *candidate)
{
    unsigned i;

    for (i = 0u; i < n; i++) {
        char c = candidate[i];

        if (c == '\0' || c != folded[i])
            return 0;
    }
    return candidate[n] == '\0';
}

unsigned avc_channel_total(void)
{
    return AVC_CHANNEL_TOTAL;
}

int avc_freq_mhz(avc_band band, unsigned channel, unsigned *out_mhz)
{
    if (!out_mhz)
        return AVC_E_ARG;
    if (!band_ok(band))
        return AVC_E_BAND;
    if (!chan_ok(channel))
        return AVC_E_CHANNEL;

    *out_mhz = tab_freq(band, channel);
    return AVC_OK;
}

int avc_band_channel_count(avc_band band, unsigned *out_count)
{
    if (!out_count)
        return AVC_E_ARG;
    if (!band_ok(band))
        return AVC_E_BAND;

    *out_count = AVC_CHANNELS_PER_BAND;
    return AVC_OK;
}

int avc_channel_at(unsigned pos, avc_channel *out_ch)
{
    avc_band band;
    unsigned channel;

    if (!out_ch)
        return AVC_E_ARG;
    if (pos >= AVC_CHANNEL_TOTAL)
        return AVC_E_CHANNEL;

    band = (avc_band)(pos / AVC_CHANNELS_PER_BAND);
    channel = pos % AVC_CHANNELS_PER_BAND + 1u;

    out_ch->band = band;
    out_ch->channel = channel;
    out_ch->freq_mhz = tab_freq(band, channel);
    return AVC_OK;
}

int avc_nearest(unsigned freq_mhz, avc_channel *out_ch, unsigned *out_dist_mhz)
{
    unsigned pos, f, d, best_pos = 0u, best_dist = 0u;

    if (!out_ch || !out_dist_mhz)
        return AVC_E_ARG;
    if (freq_mhz == 0u)
        return AVC_E_FREQ;

    /* Strict '<' keeps the earliest channel on a tie: lowest band id, then
     * lowest channel number (this is what resolves 5880 MHz to F8, not R7). */
    for (pos = 0u; pos < AVC_CHANNEL_TOTAL; pos++) {
        f = tab_freq((avc_band)(pos / AVC_CHANNELS_PER_BAND),
                     pos % AVC_CHANNELS_PER_BAND + 1u);
        d = tab_distance(f, freq_mhz);
        if (pos == 0u || d < best_dist) {
            best_pos = pos;
            best_dist = d;
        }
    }

    *out_dist_mhz = best_dist;
    return avc_channel_at(best_pos, out_ch);
}

int avc_nearest_in_band(avc_band band, unsigned freq_mhz,
                        avc_channel *out_ch, unsigned *out_dist_mhz)
{
    unsigned channel, f, d, best_channel = 1u, best_dist = 0u;

    if (!out_ch || !out_dist_mhz)
        return AVC_E_ARG;
    if (!band_ok(band))
        return AVC_E_BAND;
    if (freq_mhz == 0u)
        return AVC_E_FREQ;

    for (channel = 1u; channel <= AVC_CHANNELS_PER_BAND; channel++) {
        f = tab_freq(band, channel);
        d = tab_distance(f, freq_mhz);
        if (channel == 1u || d < best_dist) {
            best_channel = channel;
            best_dist = d;
        }
    }

    out_ch->band = band;
    out_ch->channel = best_channel;
    out_ch->freq_mhz = tab_freq(band, best_channel);
    *out_dist_mhz = best_dist;
    return AVC_OK;
}

int avc_band_parse(const char *name, unsigned len, avc_band *out_band)
{
    char folded[AVC_NAME_MAX + 1u];
    unsigned n, i;

    if (!name || !out_band)
        return AVC_E_ARG;
    if (len == 0u || len > AVC_NAME_MAX)
        return AVC_E_NAME;

    n = fold_name(name, len, folded, (unsigned)sizeof folded);
    if (n == 0u)
        return AVC_E_NAME;

    for (i = 0u; i < (unsigned)AVC_ALIAS_COUNT; i++) {
        if (name_is(folded, n, avc_aliases[i].text)) {
            *out_band = avc_aliases[i].band;
            return AVC_OK;
        }
    }
    return AVC_E_NAME;
}

const char *avc_band_name(avc_band band)
{
    if (!band_ok(band))
        return 0;
    return avc_short_name[band];
}

const char *avc_band_long_name(avc_band band)
{
    if (!band_ok(band))
        return 0;
    return avc_long_name[band];
}
