/* wire_test.c — host tests for the NTF1 stream parser. 0 on success, 1 on failure. */
#include <stdio.h>
#include <string.h>
#include "wire.h"

#define REC_MAX   4
#define REC_BYTES 512

typedef struct {
    int calls;
    int overflow;
    ntw_header hdr[REC_MAX];
    unsigned long len[REC_MAX];
    unsigned char bytes[REC_MAX][REC_BYTES];
} recorder;

static int rec_sink(void *user, const ntw_header *h, const unsigned char *px)
{
    recorder *r = (recorder *)user;
    if (r->calls >= REC_MAX || h->payload_len > REC_BYTES) {
        r->overflow = 1;
    } else {
        r->hdr[r->calls] = *h;
        r->len[r->calls] = h->payload_len;
        memcpy(r->bytes[r->calls], px, h->payload_len);
    }
    r->calls++;
    return 0;
}

static void wr32(unsigned char *b, unsigned int v)
{
    b[0] = (unsigned char)v; b[1] = (unsigned char)(v >> 8);
    b[2] = (unsigned char)(v >> 16); b[3] = (unsigned char)(v >> 24);
}

/* Writes a record; payload bytes avoid 0x4E so they can never contain a magic.
 * Returns the bytes written (32 + body), body = bytes of payload actually emitted. */
static unsigned long build(unsigned char *out, unsigned int magic, unsigned int seq,
                           unsigned int w, unsigned int h, unsigned int stride,
                           unsigned int payload_len, unsigned long long ts, unsigned long body)
{
    unsigned long i;
    wr32(out, magic); wr32(out + 4, seq); wr32(out + 8, w); wr32(out + 12, h);
    wr32(out + 16, stride); wr32(out + 20, payload_len);
    wr32(out + 24, (unsigned int)ts); wr32(out + 28, (unsigned int)(ts >> 32));
    for (i = 0; i < body; i++)
        out[32 + i] = (unsigned char)((i * 7u + seq * 13u) % 0x40u);
    return 32 + body;
}

/* Does recorded call k match the record serialised at rec? */
static int matches(const recorder *r, int k, const unsigned char *rec)
{
    const ntw_header *h = &r->hdr[k];
    unsigned int pl;
    unsigned long long ts;
    if (k >= r->calls || k >= REC_MAX || r->overflow)
        return 0;
    pl = (unsigned int)rec[20] | (unsigned int)rec[21] << 8 | (unsigned int)rec[22] << 16 | (unsigned int)rec[23] << 24;
    ts = 0;
    memcpy(&ts, rec + 24, 8); /* host is little-endian x64 */
    return h->seq == ((unsigned int)rec[4] | (unsigned int)rec[5] << 8 | (unsigned int)rec[6] << 16 | (unsigned int)rec[7] << 24) &&
           h->w == ((unsigned int)rec[8] | (unsigned int)rec[9] << 8 | (unsigned int)rec[10] << 16 | (unsigned int)rec[11] << 24) &&
           h->h == ((unsigned int)rec[12] | (unsigned int)rec[13] << 8 | (unsigned int)rec[14] << 16 | (unsigned int)rec[15] << 24) &&
           h->stride == ((unsigned int)rec[16] | (unsigned int)rec[17] << 8 | (unsigned int)rec[18] << 16 | (unsigned int)rec[19] << 24) &&
           h->payload_len == pl && h->ts_us == ts && r->len[k] == pl &&
           memcmp(r->bytes[k], rec + 32, pl) == 0;
}

static int failures;

static void report(const char *name, int exp_ret, int exp_calls, int exp_ok,
                   int ret, int calls, int ok)
{
    int pass = exp_ret == ret && exp_calls == calls && exp_ok == ok;
    if (!pass)
        failures++;
    printf("%s %-28s expected ret=%d calls=%d data=%s  actual ret=%d calls=%d data=%s\n",
           pass ? "PASS" : "FAIL", name, exp_ret, exp_calls, exp_ok ? "ok" : "-",
           ret, calls, ok ? "ok" : "-");
}

#define CAP 512
#define TS  0x0102030405060708ull

int main(void)
{
    static unsigned char buf[CAP + 64];
    static unsigned char in[2048];
    ntw_parser p;
    recorder r;
    unsigned long n, n2, i;
    int ret, ok;

    /* 1. one record, one push */
    memset(&r, 0, sizeof r);
    ntw_init(&p, buf, CAP, 64, 64);
    n = build(in, NTW_MAGIC, 7, 3, 2, 16, 32, TS, 32);
    ret = ntw_push(&p, in, n, rec_sink, &r);
    report("one_record_one_push", (int)n, 1, 1, ret, r.calls, matches(&r, 0, in));

    /* 2. same record, one byte at a time */
    memset(&r, 0, sizeof r);
    ntw_init(&p, buf, CAP, 64, 64);
    ok = 1;
    for (i = 0; i < n; i++)
        if (ntw_push(&p, in + i, 1, rec_sink, &r) != 1)
            ok = 0;
    report("byte_at_a_time", 1, 1, 1, ok, r.calls, matches(&r, 0, in));

    /* 3. two records back to back */
    memset(&r, 0, sizeof r);
    ntw_init(&p, buf, CAP, 64, 64);
    n = build(in, NTW_MAGIC, 1, 3, 2, 16, 32, TS, 32);
    n2 = build(in + n, NTW_MAGIC, 2, 4, 3, 20, 60, TS + 1, 60);
    ret = ntw_push(&p, in, n + n2, rec_sink, &r);
    report("two_records_in_order", (int)(n + n2), 2, 1, ret, r.calls,
           matches(&r, 0, in) && matches(&r, 1, in + n));

    /* 4. push ends mid-header, resumes later */
    memset(&r, 0, sizeof r);
    ntw_init(&p, buf, CAP, 64, 64);
    n = build(in, NTW_MAGIC, 9, 2, 2, 8, 16, TS, 16);
    ret = ntw_push(&p, in, 17, rec_sink, &r);
    ok = ret == 17 && r.calls == 0;
    ret = ntw_push(&p, in + 17, n - 17, rec_sink, &r);
    report("resume_mid_header", (int)(n - 17), 1, 1, ret, r.calls, ok && matches(&r, 0, in));

    /* 5. bad magic ("NTF2" — shares a 3-byte prefix) then a valid record */
    memset(&r, 0, sizeof r);
    ntw_init(&p, buf, CAP, 64, 64);
    n = build(in, 0x3246544Eu, 3, 3, 2, 16, 32, TS, 32);
    n2 = build(in + n, NTW_MAGIC, 4, 3, 2, 16, 32, TS, 32);
    ret = ntw_push(&p, in, n + n2, rec_sink, &r);
    report("bad_magic_then_valid", NTW_E_MAGIC, 1, 1, ret, r.calls, matches(&r, 0, in + n));

    /* 6. header refusals, each its own code, nothing delivered; next valid record recovers */
    {
        static const struct { const char *name; unsigned int w, h, stride, pl; int code; } bad[] = {
            { "refuse_w_gt_max_w",        65, 1, 260, 260, NTW_E_DIM },
            { "refuse_payload_mismatch",   3, 2,  16,  31, NTW_E_LEN },
            { "refuse_stride_too_small",   3, 2,  11,  22, NTW_E_STRIDE },
            { "refuse_zero_height",        3, 0,  12,   0, NTW_E_ZERO },
        };
        char name[64];
        unsigned int k;
        for (k = 0; k < sizeof bad / sizeof bad[0]; k++) {
            memset(&r, 0, sizeof r);
            ntw_init(&p, buf, CAP, 64, 64);
            n = build(in, NTW_MAGIC, 5, bad[k].w, bad[k].h, bad[k].stride, bad[k].pl, TS, bad[k].pl);
            ret = ntw_push(&p, in, n, rec_sink, &r);
            report(bad[k].name, bad[k].code, 0, 0, ret, r.calls, 0);
            n2 = build(in + n, NTW_MAGIC, 6, 2, 2, 8, 16, TS, 16);
            ret = ntw_push(&p, in + n, n2, rec_sink, &r);
            snprintf(name, sizeof name, "  then_valid_after_%u", k + 1);
            report(name, (int)n2, 1, 1, ret, r.calls, matches(&r, 0, in + n));
        }
    }

    /* 7. declared payload larger than cap: refused, buffer never written past cap */
    {
        static unsigned char small[128 + 64];
        unsigned long cap7 = 128;
        memset(&r, 0, sizeof r);
        memset(small, 0xA5, sizeof small);
        ntw_init(&p, small, cap7, 64, 64);
        n = build(in, NTW_MAGIC, 8, 16, 16, 64, 1024, TS, 1024);
        ret = ntw_push(&p, in, n, rec_sink, &r);
        ok = p.fill <= cap7;
        for (i = cap7; i < sizeof small; i++)
            if (small[i] != 0xA5)
                ok = 0;
        report("payload_gt_cap", NTW_E_CAP, 0, 1, ret, r.calls, ok);

        /* payload <= cap but header + payload > cap: still refused, never partial */
        memset(&r, 0, sizeof r);
        ntw_init(&p, small, cap7, 64, 64);
        n = build(in, NTW_MAGIC, 8, 4, 7, 16, 112, TS, 112);
        ret = ntw_push(&p, in, n, rec_sink, &r);
        ok = p.fill <= cap7;
        for (i = cap7; i < sizeof small; i++)
            if (small[i] != 0xA5)
                ok = 0;
        report("record_gt_cap", NTW_E_CAP, 0, 1, ret, r.calls, ok);
    }

    printf("%s: %d failure(s)\n", failures ? "FAIL" : "PASS", failures);
    return failures ? 1 : 0;
}
