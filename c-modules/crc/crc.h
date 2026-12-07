/* crc.h — CRC-8 and CRC-16 checksums, the two widths the DUML protocol layer needs.
 *
 * Freestanding: no libc, no allocation, no global mutable state, no init call. All four
 * lookup tables are `static const` arrays assembled by the preprocessor in crc.c, so a
 * table exists before main() and the caller cannot forget to build it.
 *
 * Four parameter sets, each with a table-driven entry point and a bit-at-a-time
 * reference entry point that compute the same value:
 *
 *   family               poly     direction   init          check value for "123456789"
 *   crc8_poly07_msb      0x07     MSB-first   0x00          0xF4   (CRC-8 / SMBUS)
 *   crc8_poly31_lsb      0x31     LSB-first   0x00          0xA1   (CRC-8/MAXIM)
 *   crc16_poly1021_msb   0x1021   MSB-first   caller's      0x29B1 at 0xFFFF (CCITT-FALSE)
 *                                                            0x31C3 at 0x0000 (XMODEM)
 *   crc16_poly1021_lsb   0x1021   LSB-first   caller's      0x2189 at 0x0000 (KERMIT)
 *                                                            0x6F91 at 0xFFFF (MCRF4XX)
 *
 * Direction is part of the function name on purpose. The standard catalogue entries are
 * not symmetric: poly 0x31 is specified reflected and 0x07 is not, and the two DUML CRCs
 * are both reflected. Calling the wrong one silently returns a plausible wrong number.
 *
 * `init` is a parameter and there is no final xor, so a running value can be fed straight
 * back in as the next chunk's init — feeding "ab" then "c" equals feeding "abc". That is
 * what lets a frame parser checksum a body that arrives in pieces.
 *
 * DUML V1, per docs/WIRE-CONTRACT.md §9 and the upstream Rust crate
 * (reference/transport-baseline/crates/g3-duml/src/crc.rs):
 *
 *   - the header CRC-8 is the LSB-first poly-0x31 table seeded 0x77, over bytes [0..3);
 *   - the body CRC-16 is the LSB-first poly-0x1021 table seeded 0x3692, over bytes
 *     [0..payload_end) with the two CRC bytes little-endian in the trailer.
 *
 * Both seeds are marked `// FILL:` upstream: they come from public DUML material and have
 * not been confirmed against a captured frame. They are pinned here as named constants so
 * a silent change fails the test rather than the device. crc8_poly31_lsb builds exactly
 * the device table — its first eight entries are 00 5E BC E2 61 3F DD 83 — which is the
 * one part of the DUML CRC that the upstream code proves rather than assumes.
 */
#ifndef NT_CRC_H
#define NT_CRC_H

/* The two DUML V1 seeds. See the `// FILL:` note above before trusting them. */
#define CRC8_DUML_SEED   0x77u
#define CRC16_DUML_SEED  0x3692u

/* The target build compiles with -fvisibility=hidden, so the public API is marked
 * explicitly to stay visible in the module image. No effect on the host build. */
#if defined(__clang__) || defined(__GNUC__)
#define CRC_EXPORT __attribute__((visibility("default")))
#else
#define CRC_EXPORT
#endif

/* Every function takes the bytes to checksum and their length in bytes. `len` is the only
 * bound: nothing is read past data[len]. A NULL `data` is treated as empty input, so the
 * result of a zero-length call is always `init` — this includes the DUML seeds, which is
 * how an empty-seed identity is asserted in the tests. */

/* CRC-8, poly 0x07, MSB-first (catalogue CRC-8 / CRC-8/SMBUS). Standard result: init 0x00
 * over "123456789" is 0xF4. */
CRC_EXPORT unsigned char crc8_poly07_msb(const unsigned char *data, unsigned long len,
                                         unsigned char init);
CRC_EXPORT unsigned char crc8_poly07_msb_bitwise(const unsigned char *data, unsigned long len,
                                                 unsigned char init);

/* CRC-8, poly 0x31, LSB-first (reflected; the loop sees 0x8C). Catalogue CRC-8/MAXIM.
 * Standard result: init 0x00 over "123456789" is 0xA1. With init 0x77 this is the DUML V1
 * header CRC. */
CRC_EXPORT unsigned char crc8_poly31_lsb(const unsigned char *data, unsigned long len,
                                         unsigned char init);
CRC_EXPORT unsigned char crc8_poly31_lsb_bitwise(const unsigned char *data, unsigned long len,
                                                 unsigned char init);

/* CRC-16, poly 0x1021, MSB-first, init supplied by the caller, no final xor. */
CRC_EXPORT unsigned short crc16_poly1021_msb(const unsigned char *data, unsigned long len,
                                             unsigned short init);
CRC_EXPORT unsigned short crc16_poly1021_msb_bitwise(const unsigned char *data, unsigned long len,
                                                     unsigned short init);

/* CRC-16/CCITT-FALSE: the above with init 0xFFFF. "123456789" gives 0x29B1. */
CRC_EXPORT unsigned short crc16_ccitt_false(const unsigned char *data, unsigned long len);
CRC_EXPORT unsigned short crc16_ccitt_false_bitwise(const unsigned char *data, unsigned long len);

/* CRC-16/XMODEM: the above with init 0x0000. "123456789" gives 0x31C3. */
CRC_EXPORT unsigned short crc16_xmodem(const unsigned char *data, unsigned long len);
CRC_EXPORT unsigned short crc16_xmodem_bitwise(const unsigned char *data, unsigned long len);

/* CRC-16, poly 0x1021, LSB-first (reflected; the loop sees 0x8408), init supplied by the
 * caller, no final xor. Init 0x0000 is CRC-16/KERMIT (0x2189), init 0xFFFF is
 * CRC-16/MCRF4XX (0x6F91). With init 0x3692 this is the DUML V1 body CRC. */
CRC_EXPORT unsigned short crc16_poly1021_lsb(const unsigned char *data, unsigned long len,
                                             unsigned short init);
CRC_EXPORT unsigned short crc16_poly1021_lsb_bitwise(const unsigned char *data, unsigned long len,
                                                     unsigned short init);

/* The two DUML V1 spans, seeded with the constants above. They exist so the frame layer
 * cannot pair a seed with the wrong direction: crc8_duml_header is LSB-first poly 0x31
 * and crc16_duml_body is LSB-first poly 0x1021. */
CRC_EXPORT unsigned char crc8_duml_header(const unsigned char *data, unsigned long len);
CRC_EXPORT unsigned short crc16_duml_body(const unsigned char *data, unsigned long len);

#endif
