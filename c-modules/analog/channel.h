/*
 * channel.h — FPV 5.8 GHz analog video band plan.
 *
 * Six bands, numbered the way real transmitters and goggles number them:
 *
 *   band  short  long name            channels 1..8 (MHz)
 *   A     "A"    Boscam A             5865 5845 5825 5805 5785 5765 5745 5725
 *   B     "B"    Boscam B             5733 5752 5771 5790 5809 5828 5847 5866
 *   E     "E"    Boscam E / DJI       5705 5685 5665 5645 5885 5905 5925 5945
 *   F     "F"    Fatshark / ImmRC     5740 5760 5780 5800 5820 5840 5860 5880
 *   R     "R"    Raceband             5658 5695 5732 5769 5806 5843 5880 5917
 *   L     "L"    Lowrace / Lowband    5362 5399 5436 5473 5510 5547 5584 5621
 *
 * Channel numbers are 1-based and follow the radio, not the frequency order. Two
 * consequences a caller must not assume away:
 *
 *   - Band A counts down from the top: A1 is 5865 MHz, A8 is 5725 MHz.
 *   - Band E is two blocks, not one sweep: E1..E4 run 5705 -> 5645 downwards, then
 *     E5..E8 restart above E4 at 5885 -> 5945. That is the factory Boscam E table
 *     (Betaflight's BOSCAM_E row, TBS, Foxtech). Some charts print 5625 5605 5585
 *     5565 for E5..E8; that is not the factory band and is not used here.
 *   - 5880 MHz appears twice in the plan: F8 and R7. It is the only such collision.
 *     avc_nearest() breaks such a tie by the lowest band id, then the lowest
 *     channel number, so 5880 resolves to F8; avc_nearest_in_band() resolves it
 *     per band and so returns R7 when asked about band R.
 *
 * Freestanding: no libc, no allocation, no mutable state, static const tables only.
 * Every function validates its arguments and returns a status; nothing writes
 * through a NULL or out-of-range handle, and no function returns a partial result.
 */
#ifndef AVC_CHANNEL_H
#define AVC_CHANNEL_H

#define AVC_BAND_COUNT        6u    /* A B E F R L */
#define AVC_CHANNELS_PER_BAND 8u
#define AVC_CHANNEL_TOTAL     48u   /* AVC_BAND_COUNT * AVC_CHANNELS_PER_BAND */

/* The target build compiles with -fvisibility=hidden, so the public API is marked
 * explicitly to stay visible in the module image. No effect on the host build. */
#if defined(__clang__) || defined(__GNUC__)
#define AVC_EXPORT __attribute__((visibility("default")))
#else
#define AVC_EXPORT
#endif

/* Status codes. 0 is success, everything else is a refusal. */
#define AVC_OK          0
#define AVC_E_ARG    (-1)   /* NULL pointer */
#define AVC_E_BAND   (-2)   /* band is not one of AVC_BAND_COUNT bands */
#define AVC_E_CHANNEL (-3)  /* channel not in 1..8, or enumeration pos >= 48 */
#define AVC_E_NAME   (-4)   /* name is not a known band name, or is too long */
#define AVC_E_FREQ   (-5)   /* frequency 0 MHz is not a channel and is refused */

/* Band ids. The order is the enumeration order; it is not frequency order. */
typedef enum {
    AVC_BAND_A = 0,     /* Boscam A */
    AVC_BAND_B = 1,     /* Boscam B */
    AVC_BAND_E = 2,     /* Boscam E / DJI */
    AVC_BAND_F = 3,     /* Fatshark / ImmersionRC */
    AVC_BAND_R = 4,     /* Raceband */
    AVC_BAND_L = 5      /* Lowrace / Lowband */
} avc_band;

/* One identified channel. freq_mhz is the band's centre frequency, in MHz. */
typedef struct {
    avc_band band;
    unsigned channel;   /* 1-based channel number within the band */
    unsigned freq_mhz;
} avc_channel;

/* Number of channels in the whole plan, for use as the bound of avc_channel_at(). */
AVC_EXPORT unsigned avc_channel_total(void);

/* Band + channel number -> centre frequency in MHz. out_mhz is written only on
 * AVC_OK. Refuses AVC_E_ARG (out_mhz NULL), AVC_E_BAND, AVC_E_CHANNEL. */
AVC_EXPORT int avc_freq_mhz(avc_band band, unsigned channel, unsigned *out_mhz);

/* Channels in one band (always 8 today). Refuses AVC_E_ARG, AVC_E_BAND. */
AVC_EXPORT int avc_band_channel_count(avc_band band, unsigned *out_count);

/* Enumeration: pos in 0 .. avc_channel_total()-1, in band-id then channel order.
 * Refuses AVC_E_ARG (out_ch NULL), AVC_E_CHANNEL (pos out of range). */
AVC_EXPORT int avc_channel_at(unsigned pos, avc_channel *out_ch);

/* Nearest channel to freq_mhz over the whole plan, plus the offset in MHz
 * (|freq - centre|, so 0 means an exact hit). Ties go to the lowest band id and
 * then the lowest channel number. Refuses AVC_E_ARG (either pointer NULL),
 * AVC_E_FREQ (freq_mhz == 0). Any non-zero frequency is accepted: the returned
 * distance is how the caller decides whether the hit is usable. */
AVC_EXPORT int avc_nearest(unsigned freq_mhz, avc_channel *out_ch, unsigned *out_dist_mhz);

/* Nearest channel inside one band, same rules, so every entry round-trips to
 * itself even for 5880 MHz. Refuses AVC_E_ARG, AVC_E_BAND, AVC_E_FREQ. */
AVC_EXPORT int avc_nearest_in_band(avc_band band, unsigned freq_mhz,
                                   avc_channel *out_ch, unsigned *out_dist_mhz);

/* Band name -> enum. Accepts the short letter ("r") and the long names
 * ("raceband", "boscam a", "fatshark", "immersionrc", "dji", "lowband", ...).
 * Matching ignores case and treats ' ', '_' and '-' as the same separator.
 * name need not be NUL-terminated (len bounds it); an embedded NUL ends it; both
 * ends are trimmed of separators.
 * Refuses AVC_E_ARG (name or out_band NULL), AVC_E_NAME (empty, unknown, or
 * longer than 24 bytes). */
AVC_EXPORT int avc_band_parse(const char *name, unsigned len, avc_band *out_band);

/* "A" .. "L" and "Boscam A" .. "Lowrace". NULL for an invalid band: the only
 * functions here that report a bad band without a status code. */
AVC_EXPORT const char *avc_band_name(avc_band band);
AVC_EXPORT const char *avc_band_long_name(avc_band band);

#endif /* AVC_CHANNEL_H */
