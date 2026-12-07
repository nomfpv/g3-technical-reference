/* crc.c — CRC-8 and CRC-16 checksums. Freestanding: no libc, no allocation.
 *
 * The four lookup tables are static const and are assembled at compile time by the
 * macros below: one entry is the register value after pushing that byte index through
 * eight bit steps, written as a preprocessor expression so the initialiser is a constant
 * expression. There is therefore no table-building function, no first-call flag and no
 * mutable state — a table is complete before anything can call into this module.
 *
 * Every entry is checked against the bit-at-a-time reference implementation in crc_test.c,
 * over a 4096-byte buffer and over every single-byte input, so a mistake in a generation
 * macro cannot pass unnoticed.
 */
#include "crc.h"

/* One generation step: push a single bit through the register, table style. */
#define CRC8_MSB_07(v)    (((v) & 0x80u) ? ((((v) << 1) ^ 0x07u) & 0xFFu) : (((v) << 1) & 0xFFu))
#define CRC8_LSB_31(v)    (((v) & 0x01u) ? ((((v) >> 1) ^ 0x8Cu) & 0xFFu) : (((v) >> 1) & 0xFFu))
#define CRC16_MSB_1021(v) (((v) & 0x8000u) ? ((((v) << 1) ^ 0x1021u) & 0xFFFFu) : (((v) << 1) & 0xFFFFu))
#define CRC16_LSB_1021(v) (((v) & 0x0001u) ? ((((v) >> 1) ^ 0x8408u) & 0xFFFFu) : (((v) >> 1) & 0xFFFFu))

/* Eight steps = one table entry. */
#define CRC_STEP8(step, v) \
    step(step(step(step(step(step(step(step(v))))))))

/* Where the byte enters the register before the eight steps. An 8-bit register holds the
 * whole byte, so those tables start from the index. A 16-bit MSB-first register is
 * shifted left, so the byte enters the high half — building that table from the index
 * itself produces a table that looks plausible (table[1] = 0x0100 instead of 0x1021) and
 * fails only against a known-answer test. The 16-bit LSB-first register shifts right, so
 * its byte enters the low half, i.e. the index. */
#define CRC_IDX_AS_IS(v) (v)
#define CRC_IDX_HIGH(v)  ((v) << 8)

/* Sixteen entries = one row; sixteen rows = the 256-entry table. */
#define CRC_ROW16(step, idx, base) \
    CRC_STEP8(step, idx((base) + 0x0u)), CRC_STEP8(step, idx((base) + 0x1u)), \
    CRC_STEP8(step, idx((base) + 0x2u)), CRC_STEP8(step, idx((base) + 0x3u)), \
    CRC_STEP8(step, idx((base) + 0x4u)), CRC_STEP8(step, idx((base) + 0x5u)), \
    CRC_STEP8(step, idx((base) + 0x6u)), CRC_STEP8(step, idx((base) + 0x7u)), \
    CRC_STEP8(step, idx((base) + 0x8u)), CRC_STEP8(step, idx((base) + 0x9u)), \
    CRC_STEP8(step, idx((base) + 0xAu)), CRC_STEP8(step, idx((base) + 0xBu)), \
    CRC_STEP8(step, idx((base) + 0xCu)), CRC_STEP8(step, idx((base) + 0xDu)), \
    CRC_STEP8(step, idx((base) + 0xEu)), CRC_STEP8(step, idx((base) + 0xFu))

#define CRC_TABLE256(step, idx) \
    CRC_ROW16(step, idx, 0x00u), CRC_ROW16(step, idx, 0x10u), \
    CRC_ROW16(step, idx, 0x20u), CRC_ROW16(step, idx, 0x30u), \
    CRC_ROW16(step, idx, 0x40u), CRC_ROW16(step, idx, 0x50u), \
    CRC_ROW16(step, idx, 0x60u), CRC_ROW16(step, idx, 0x70u), \
    CRC_ROW16(step, idx, 0x80u), CRC_ROW16(step, idx, 0x90u), \
    CRC_ROW16(step, idx, 0xA0u), CRC_ROW16(step, idx, 0xB0u), \
    CRC_ROW16(step, idx, 0xC0u), CRC_ROW16(step, idx, 0xD0u), \
    CRC_ROW16(step, idx, 0xE0u), CRC_ROW16(step, idx, 0xF0u)

static const unsigned char crc8_poly07_msb_table[256] = { CRC_TABLE256(CRC8_MSB_07, CRC_IDX_AS_IS) };
static const unsigned char crc8_poly31_lsb_table[256] = { CRC_TABLE256(CRC8_LSB_31, CRC_IDX_AS_IS) };
static const unsigned short crc16_poly1021_msb_table[256] = { CRC_TABLE256(CRC16_MSB_1021, CRC_IDX_HIGH) };
static const unsigned short crc16_poly1021_lsb_table[256] = { CRC_TABLE256(CRC16_LSB_1021, CRC_IDX_AS_IS) };

/* The generation macros are local to the tables above; nothing else may use them. */
#undef CRC_TABLE256
#undef CRC_ROW16
#undef CRC_IDX_HIGH
#undef CRC_IDX_AS_IS
#undef CRC_STEP8
#undef CRC16_LSB_1021
#undef CRC16_MSB_1021
#undef CRC8_LSB_31
#undef CRC8_MSB_07

/* ---- bit-at-a-time reference -------------------------------------------- */

static unsigned char crc_bit8_msb(unsigned char crc, unsigned char byte, unsigned char poly)
{
    unsigned int bit;

    crc = (unsigned char)(crc ^ byte);
    for (bit = 0u; bit < 8u; bit++)
        crc = (crc & 0x80u) ? (unsigned char)((crc << 1) ^ poly) : (unsigned char)(crc << 1);
    return crc;
}

static unsigned char crc_bit8_lsb(unsigned char crc, unsigned char byte, unsigned char poly)
{
    unsigned int bit;

    crc = (unsigned char)(crc ^ byte);
    for (bit = 0u; bit < 8u; bit++)
        crc = (crc & 0x01u) ? (unsigned char)((crc >> 1) ^ poly) : (unsigned char)(crc >> 1);
    return crc;
}

static unsigned short crc_bit16_msb(unsigned short crc, unsigned char byte, unsigned short poly)
{
    unsigned int bit;

    crc = (unsigned short)(crc ^ ((unsigned short)byte << 8));
    for (bit = 0u; bit < 8u; bit++)
        crc = (crc & 0x8000u) ? (unsigned short)((crc << 1) ^ poly)
                              : (unsigned short)(crc << 1);
    return crc;
}

static unsigned short crc_bit16_lsb(unsigned short crc, unsigned char byte, unsigned short poly)
{
    unsigned int bit;

    crc = (unsigned short)(crc ^ (unsigned short)byte);
    for (bit = 0u; bit < 8u; bit++)
        crc = (crc & 0x0001u) ? (unsigned short)((crc >> 1) ^ poly)
                              : (unsigned short)(crc >> 1);
    return crc;
}

/* ---- CRC-8, poly 0x07, MSB-first ---------------------------------------- */

unsigned char crc8_poly07_msb(const unsigned char *data, unsigned long len, unsigned char init)
{
    unsigned char crc = init;
    unsigned long i;

    if (data == 0)
        return init;
    for (i = 0ul; i < len; i++)
        crc = crc8_poly07_msb_table[crc ^ data[i]];
    return crc;
}

unsigned char crc8_poly07_msb_bitwise(const unsigned char *data, unsigned long len,
                                      unsigned char init)
{
    unsigned char crc = init;
    unsigned long i;

    if (data == 0)
        return init;
    for (i = 0ul; i < len; i++)
        crc = crc_bit8_msb(crc, data[i], 0x07u);
    return crc;
}

/* ---- CRC-8, poly 0x31, LSB-first (DUML header CRC at init 0x77) ---------- */

unsigned char crc8_poly31_lsb(const unsigned char *data, unsigned long len, unsigned char init)
{
    unsigned char crc = init;
    unsigned long i;

    if (data == 0)
        return init;
    for (i = 0ul; i < len; i++)
        crc = crc8_poly31_lsb_table[crc ^ data[i]];
    return crc;
}

unsigned char crc8_poly31_lsb_bitwise(const unsigned char *data, unsigned long len,
                                      unsigned char init)
{
    unsigned char crc = init;
    unsigned long i;

    if (data == 0)
        return init;
    for (i = 0ul; i < len; i++)
        crc = crc_bit8_lsb(crc, data[i], 0x8Cu);
    return crc;
}

/* ---- CRC-16, poly 0x1021, MSB-first (CCITT-FALSE / XMODEM) --------------- */

unsigned short crc16_poly1021_msb(const unsigned char *data, unsigned long len,
                                  unsigned short init)
{
    unsigned short crc = init;
    unsigned long i;

    if (data == 0)
        return init;
    for (i = 0ul; i < len; i++)
        crc = (unsigned short)((crc << 8) ^
              crc16_poly1021_msb_table[((crc >> 8) ^ data[i]) & 0xFFu]);
    return crc;
}

unsigned short crc16_poly1021_msb_bitwise(const unsigned char *data, unsigned long len,
                                          unsigned short init)
{
    unsigned short crc = init;
    unsigned long i;

    if (data == 0)
        return init;
    for (i = 0ul; i < len; i++)
        crc = crc_bit16_msb(crc, data[i], 0x1021u);
    return crc;
}

unsigned short crc16_ccitt_false(const unsigned char *data, unsigned long len)
{
    return crc16_poly1021_msb(data, len, 0xFFFFu);
}

unsigned short crc16_ccitt_false_bitwise(const unsigned char *data, unsigned long len)
{
    return crc16_poly1021_msb_bitwise(data, len, 0xFFFFu);
}

unsigned short crc16_xmodem(const unsigned char *data, unsigned long len)
{
    return crc16_poly1021_msb(data, len, 0x0000u);
}

unsigned short crc16_xmodem_bitwise(const unsigned char *data, unsigned long len)
{
    return crc16_poly1021_msb_bitwise(data, len, 0x0000u);
}

/* ---- CRC-16, poly 0x1021, LSB-first (DUML body CRC at init 0x3692) -------- */

unsigned short crc16_poly1021_lsb(const unsigned char *data, unsigned long len,
                                  unsigned short init)
{
    unsigned short crc = init;
    unsigned long i;

    if (data == 0)
        return init;
    for (i = 0ul; i < len; i++)
        crc = (unsigned short)((crc >> 8) ^
              crc16_poly1021_lsb_table[(crc ^ data[i]) & 0xFFu]);
    return crc;
}

unsigned short crc16_poly1021_lsb_bitwise(const unsigned char *data, unsigned long len,
                                          unsigned short init)
{
    unsigned short crc = init;
    unsigned long i;

    if (data == 0)
        return init;
    for (i = 0ul; i < len; i++)
        crc = crc_bit16_lsb(crc, data[i], 0x8408u);
    return crc;
}

/* ---- DUML V1 spans ------------------------------------------------------ */

unsigned char crc8_duml_header(const unsigned char *data, unsigned long len)
{
    return crc8_poly31_lsb(data, len, (unsigned char)CRC8_DUML_SEED);
}

unsigned short crc16_duml_body(const unsigned char *data, unsigned long len)
{
    return crc16_poly1021_lsb(data, len, (unsigned short)CRC16_DUML_SEED);
}
