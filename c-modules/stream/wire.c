/* wire.c — NTF1 frame record stream parser. Freestanding: no libc, no allocation. */
#include "wire.h"

static const unsigned char ntw_magic[4] = { 0x4E, 0x54, 0x46, 0x31 };

static unsigned int rd32(const unsigned char *b)
{
    return (unsigned int)b[0] | ((unsigned int)b[1] << 8) |
           ((unsigned int)b[2] << 16) | ((unsigned int)b[3] << 24);
}

static unsigned long long rd64(const unsigned char *b)
{
    return (unsigned long long)rd32(b) | ((unsigned long long)rd32(b + 4) << 32);
}

/* a * b in 64 bits; returns 0 instead of overflowing. */
static int mul_u64(unsigned long long a, unsigned long long b, unsigned long long *out)
{
    if (a != 0 && b > ~0ull / a)
        return 0;
    *out = a * b;
    return 1;
}

static void note(int *err, int code)
{
    if (*err == 0)
        *err = code;
}

static int validate(const ntw_parser *p, const ntw_header *h)
{
    unsigned long long row, body;

    if (h->w == 0 || h->h == 0)
        return NTW_E_ZERO;
    if (h->w > p->max_w || h->h > p->max_h)
        return NTW_E_DIM;
    if (!mul_u64(h->w, 4u, &row) || (unsigned long long)h->stride < row)
        return NTW_E_STRIDE;
    if (!mul_u64(h->stride, h->h, &body) || (unsigned long long)h->payload_len != body)
        return NTW_E_LEN;
    if ((unsigned long long)h->payload_len > (unsigned long long)p->cap - NTW_HEADER_LEN)
        return NTW_E_CAP;
    return 0;
}

/* Drop buf[0] and everything up to the next position that could start a magic. */
static void resync(ntw_parser *p)
{
    unsigned long i, j, n;

    for (i = 1; i < p->fill; i++) {
        n = p->fill - i;
        if (n > 4)
            n = 4;
        for (j = 0; j < n && p->buf[i + j] == ntw_magic[j]; j++)
            ;
        if (j == n)
            break;
    }
    n = p->fill - i;
    for (j = 0; j < n; j++)
        p->buf[j] = p->buf[i + j];
    p->fill = n;
}

/* Act on what is buffered. Returns how many more bytes the next decision needs (>= 1,
 * never more than cap - fill). */
static unsigned long drain(ntw_parser *p, ntw_sink sink, void *user, int *err)
{
    ntw_header h;
    unsigned long j, n, total;
    int code;

    for (;;) {
        if (p->fill == 0)
            return NTW_HEADER_LEN;

        n = p->fill < 4 ? p->fill : 4;
        for (j = 0; j < n && p->buf[j] == ntw_magic[j]; j++)
            ;
        if (j < n) {
            note(err, NTW_E_MAGIC);
            resync(p);
            continue;
        }
        if (p->fill < NTW_HEADER_LEN)
            return NTW_HEADER_LEN - p->fill;

        h.seq = rd32(p->buf + 4);
        h.w = rd32(p->buf + 8);
        h.h = rd32(p->buf + 12);
        h.stride = rd32(p->buf + 16);
        h.payload_len = rd32(p->buf + 20);
        h.ts_us = rd64(p->buf + 24);

        code = validate(p, &h);
        if (code != 0) {
            note(err, code);
            resync(p);
            continue;
        }

        /* validate() guarantees payload_len <= cap - 32, so total <= cap. */
        total = NTW_HEADER_LEN + (unsigned long)h.payload_len;
        if (p->fill < total)
            return total - p->fill;

        if (sink(user, &h, p->buf + NTW_HEADER_LEN) != 0)
            note(err, NTW_E_SINK);
        p->fill = 0;
        return NTW_HEADER_LEN;
    }
}

void ntw_init(ntw_parser *p, unsigned char *buf, unsigned long cap, unsigned int max_w, unsigned int max_h)
{
    if (!p)
        return;
    p->buf = buf;
    p->cap = cap;
    p->fill = 0;
    p->max_w = max_w;
    p->max_h = max_h;
}

int ntw_push(ntw_parser *p, const unsigned char *data, unsigned long len, ntw_sink sink, void *user)
{
    unsigned long used = 0, need, take, room, j;
    int err = 0;

    if (!p || !p->buf || p->cap < NTW_MIN_CAP || p->fill > p->cap || !sink ||
        (!data && len != 0) || len > NTW_MAX_PUSH)
        return NTW_E_ARG;

    need = drain(p, sink, user, &err);
    while (used < len) {
        take = len - used;
        if (take > need)
            take = need;
        room = p->cap - p->fill;
        if (take > room)
            take = room;
        if (take == 0) {            /* broken invariant: never spin */
            p->fill = 0;
            return NTW_E_ARG;
        }
        for (j = 0; j < take; j++)
            p->buf[p->fill + j] = data[used + j];
        p->fill += take;
        used += take;
        need = drain(p, sink, user, &err);
    }
    return err != 0 ? err : (int)used;
}
