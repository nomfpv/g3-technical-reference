/*
 * wire.h — NTF1 frame record stream parser (see docs/FORMATS.md, section 2).
 *
 * Freestanding: no libc, no allocation. The caller owns the parser and its buffer.
 * A whole record (32-byte header + payload) is assembled in the caller's buffer, so the
 * largest deliverable payload is cap - NTW_HEADER_LEN bytes.
 */
#ifndef NTW_WIRE_H
#define NTW_WIRE_H

#define NTW_MAGIC        0x3146544Eu   /* bytes 4E 54 46 31, ASCII "NTF1" */
#define NTW_HEADER_LEN   32u
#define NTW_MIN_CAP      36u           /* 32 header + 1x1 RGBA */
#define NTW_MAX_PUSH     0x7FFFFFFFul  /* largest len one push accepts (fits the int result) */

/* Refusal codes. ntw_push returns the first one hit during the call. */
#define NTW_E_ARG     (-1)  /* null pointer, cap < NTW_MIN_CAP, len > NTW_MAX_PUSH, bad state */
#define NTW_E_MAGIC   (-2)  /* bytes that are not the start of an NTF1 record */
#define NTW_E_ZERO    (-3)  /* w == 0 || h == 0 */
#define NTW_E_DIM     (-4)  /* w > max_w || h > max_h */
#define NTW_E_STRIDE  (-5)  /* stride < w * 4 */
#define NTW_E_LEN     (-6)  /* payload_len != stride * h */
#define NTW_E_CAP     (-7)  /* payload_len does not fit the buffer (> cap - NTW_HEADER_LEN) */
#define NTW_E_SINK    (-8)  /* the sink returned non-zero for a delivered record */

typedef struct {
    unsigned int seq, w, h, stride, payload_len;
    unsigned long long ts_us;
} ntw_header;

/* Called once per complete, valid record. pixels points at payload_len bytes and is only
 * valid for the duration of the call. A non-zero return is reported as NTW_E_SINK. */
typedef int (*ntw_sink)(void *user, const ntw_header *h, const unsigned char *pixels);

typedef struct {
    unsigned char *buf;
    unsigned long cap, fill;
    unsigned int max_w, max_h;
} ntw_parser;

void ntw_init(ntw_parser *p, unsigned char *buf, unsigned long cap, unsigned int max_w, unsigned int max_h);

/* Feeds len bytes, split anywhere. Every byte is absorbed: complete records go to sink,
 * a partial record stays buffered for the next call, refused bytes are dropped while the
 * parser scans forward for the next magic. Returns len (bytes consumed) when nothing was
 * refused, otherwise the first negative code of the call; processing still continues
 * past a refusal, so later valid records in the same chunk are delivered. NTW_E_ARG is
 * the only code returned before anything is consumed. */
int  ntw_push(ntw_parser *p, const unsigned char *data, unsigned long len, ntw_sink sink, void *user);

#endif
