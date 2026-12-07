#include "stats.h"

static unsigned int stats_count(const nt_stats *s)
{
    return s->count > NT_STATS_CAP ? NT_STATS_CAP : s->count;
}

/* Insertion-sort the live entries into out[]; returns how many. */
static unsigned int sorted_copy(const nt_stats *s, unsigned long long out[NT_STATS_CAP])
{
    unsigned int n = stats_count(s), i, j;

    for (i = 0; i < n; i++) {
        unsigned long long v = s->ring[i];
        j = i;
        while (j > 0 && out[j - 1] > v) {
            out[j] = out[j - 1];
            j--;
        }
        out[j] = v;
    }
    return n;
}

void nt_stats_push(nt_stats *s, unsigned long long us)
{
    if (!s)
        return;
    s->head %= NT_STATS_CAP;
    s->ring[s->head] = us;
    s->head = (s->head + 1) % NT_STATS_CAP;
    if (s->count < NT_STATS_CAP)
        s->count++;
}

unsigned long long nt_stats_median(nt_stats *s)
{
    unsigned long long a[NT_STATS_CAP], lo, hi;
    unsigned int n;

    if (!s || stats_count(s) == 0)
        return 0;
    n = sorted_copy(s, a);
    if (n & 1u)
        return a[n / 2];
    lo = a[n / 2 - 1];
    hi = a[n / 2];
    return lo + (hi - lo) / 2;
}

unsigned long long nt_stats_p95(nt_stats *s)
{
    unsigned long long a[NT_STATS_CAP];
    unsigned int n, rank;

    if (!s || stats_count(s) == 0)
        return 0;
    n = sorted_copy(s, a);
    rank = (95u * n + 99u) / 100u; /* ceil(0.95 * n), n <= 256 so no overflow */
    if (rank < 1)
        rank = 1;
    return a[rank - 1];
}

unsigned long long nt_stats_mean(nt_stats *s)
{
    unsigned long long q = 0, r = 0;
    unsigned int n, i;

    if (!s || stats_count(s) == 0)
        return 0;
    n = stats_count(s);
    for (i = 0; i < n; i++) {
        q += s->ring[i] / n;
        r += s->ring[i] % n;
        if (r >= n) {
            q += r / n;
            r %= n;
        }
    }
    return q;
}
