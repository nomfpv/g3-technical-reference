/* clock_test.c — host test for clock.c and stats.c. Returns 0 on success, 1 on failure.
 * One line per case: status, name, expected, actual (of the first failing check, or of
 * the last check when the case passes). */
#include <stdio.h>

#include "clock.h"
#include "stats.h"

typedef struct {
    const char *name;
    int ok;
    const char *what;
    unsigned long long expected, actual;
} tcase;

static void check(tcase *t, const char *what, unsigned long long expected,
                  unsigned long long actual)
{
    if (!t->ok)
        return; /* keep the first failure */
    t->what = what;
    t->expected = expected;
    t->actual = actual;
    if (expected != actual)
        t->ok = 0;
}

static int report(const tcase *t)
{
    printf("%s %-26s %-22s expected=%llu actual=%llu\n", t->ok ? "PASS" : "FAIL", t->name,
           t->what, t->expected, t->actual);
    return t->ok;
}

#define T0 1000000ull

static int case_interval(void)
{
    tcase t = { "1_interval_60fps", 1, "", 0, 0 };
    nt_clock c;
    nt_clock_init(&c, 60, T0);
    check(&t, "interval", 16666, c.frame_interval_us);
    check(&t, "due before", 0, (unsigned long long)nt_clock_due(&c, T0 + 16665));
    check(&t, "due at", 1, (unsigned long long)nt_clock_due(&c, T0 + 16666));
    return report(&t);
}

static int case_mark_on_time(void)
{
    tcase t = { "2_mark_on_time", 1, "", 0, 0 };
    nt_clock c;
    unsigned long long due;
    nt_clock_init(&c, 60, T0);
    due = c.next_due_us;
    nt_clock_mark(&c, due);
    check(&t, "next_due", due + 16666, c.next_due_us);
    check(&t, "produced", 1, c.produced);
    check(&t, "dropped", 0, c.dropped);
    return report(&t);
}

static int case_mark_late(void)
{
    tcase t = { "3_mark_3_intervals_late", 1, "", 0, 0 };
    nt_clock c;
    unsigned long long iv, due, now, slot, skipped;

    nt_clock_init(&c, 60, T0);
    iv = c.frame_interval_us;
    due = c.next_due_us;
    now = due + 3 * iv;
    /* expected: first slot due + k*iv >= now with k >= 1; skipped = k - 1 */
    slot = due + iv;
    skipped = 0;
    while (slot < now) {
        slot += iv;
        skipped++;
    }
    nt_clock_mark(&c, now);
    check(&t, "next_due (exact 3)", slot, c.next_due_us);
    check(&t, "dropped (exact 3)", skipped, c.dropped);

    /* 3.5 intervals late: lands on the next slot after now, one more drop */
    nt_clock_init(&c, 60, T0);
    now = due + 3 * iv + iv / 2;
    nt_clock_mark(&c, now);
    check(&t, "next_due (3.5)", due + 4 * iv, c.next_due_us);
    check(&t, "dropped (3.5)", 3, c.dropped);
    check(&t, "slot >= now (3.5)", 1, (unsigned long long)(c.next_due_us >= now));

    /* a huge forward jump is constant time and exact */
    nt_clock_init(&c, 60, T0);
    now = due + 1000000000ull * iv;
    nt_clock_mark(&c, now);
    check(&t, "next_due (huge)", now, c.next_due_us);
    check(&t, "dropped (huge)", 1000000000ull - 1, c.dropped);
    return report(&t);
}

static int case_backwards(void)
{
    tcase t = { "4_backwards_reanchors", 1, "", 0, 0 };
    nt_clock c;
    unsigned long long iv, back;

    nt_clock_init(&c, 60, T0);
    iv = c.frame_interval_us;
    nt_clock_mark(&c, c.next_due_us);
    nt_clock_mark(&c, c.next_due_us);
    back = T0 - 500000;
    nt_clock_mark(&c, back);
    check(&t, "next_due after mark", back + iv, c.next_due_us);
    check(&t, "dropped", 0, c.dropped);
    check(&t, "produced", 3, c.produced);

    /* due() also re-anchors instead of stalling until the clock catches up */
    nt_clock_init(&c, 60, T0);
    check(&t, "due at 0", 0, (unsigned long long)nt_clock_due(&c, 0));
    check(&t, "next_due after due", iv, c.next_due_us);
    check(&t, "due at 0+iv", 1, (unsigned long long)nt_clock_due(&c, iv));

    /* catch_up on a backwards clock re-anchors too and drops nothing */
    nt_clock_init(&c, 60, T0);
    nt_clock_catch_up(&c, 10, 5);
    check(&t, "catch_up next_due", 10 + iv, c.next_due_us);
    check(&t, "catch_up dropped", 0, c.dropped);
    return report(&t);
}

static int case_catch_up(void)
{
    tcase t = { "5_catch_up_max_2", 1, "", 0, 0 };
    nt_clock c;
    unsigned long long iv, now;

    nt_clock_init(&c, 60, T0);
    iv = c.frame_interval_us;
    now = c.next_due_us + 5 * iv; /* 6 slots due, 5 skippable */
    nt_clock_catch_up(&c, now, 2);
    check(&t, "dropped (5 behind)", 2, c.dropped);
    check(&t, "next_due (5 behind)", now, c.next_due_us);
    check(&t, "due after", 1, (unsigned long long)nt_clock_due(&c, now));

    nt_clock_init(&c, 60, T0);
    now = c.next_due_us + iv; /* 1 skippable, under the cap */
    nt_clock_catch_up(&c, now, 2);
    check(&t, "dropped (1 behind)", 1, c.dropped);
    check(&t, "next_due (1 behind)", now, c.next_due_us);

    nt_clock_init(&c, 60, T0);
    now = c.next_due_us - 1; /* not behind: no change */
    nt_clock_catch_up(&c, now, 2);
    check(&t, "dropped (on time)", 0, c.dropped);
    check(&t, "next_due (on time)", now + 1, c.next_due_us);
    return report(&t);
}

static int case_clamp(void)
{
    tcase t = { "6_fps_clamp", 1, "", 0, 0 };
    nt_clock c;
    nt_clock_init(&c, 0, T0);
    check(&t, "fps 0 -> 1", 1, c.target_fps);
    check(&t, "interval @1", 1000000, c.frame_interval_us);
    nt_clock_init(&c, 5000, T0);
    check(&t, "fps 5000 -> 1000", 1000, c.target_fps);
    check(&t, "interval @1000", 1000, c.frame_interval_us);
    return report(&t);
}

/* reference: sort a copy, then compute the three values the plain way */
static void ref_stats(const unsigned long long *v, unsigned int n, unsigned long long *mean,
                      unsigned long long *median, unsigned long long *p95)
{
    unsigned long long a[512], sum = 0, tmp;
    unsigned int i, j, rank;
    for (i = 0; i < n; i++) {
        a[i] = v[i];
        sum += v[i];
    }
    for (i = 0; i < n; i++)
        for (j = 0; j + 1 < n - i; j++)
            if (a[j] > a[j + 1]) {
                tmp = a[j];
                a[j] = a[j + 1];
                a[j + 1] = tmp;
            }
    *mean = sum / n;
    *median = (n % 2) ? a[n / 2] : (a[n / 2 - 1] + a[n / 2]) / 2;
    rank = (95 * n + 99) / 100; /* nearest rank, ceil(0.95 n) */
    *p95 = a[rank - 1];
}

static int case_stats(void)
{
    tcase t = { "7_stats", 1, "", 0, 0 };
    static nt_stats s; /* zero-initialised */
    static nt_stats e;
    unsigned long long v[300], mean, median, p95;
    unsigned int i;

    /* 1..100 pushed in a scrambled order (37 is coprime to 100) */
    for (i = 0; i < 100; i++) {
        v[i] = (unsigned long long)((i * 37u) % 100u) + 1;
        nt_stats_push(&s, v[i]);
    }
    ref_stats(v, 100, &mean, &median, &p95);
    check(&t, "mean 1..100", mean, nt_stats_mean(&s));
    check(&t, "median 1..100", median, nt_stats_median(&s));
    check(&t, "p95 1..100", p95, nt_stats_p95(&s));

    /* 1..300: the ring keeps the newest 256, i.e. 45..300 */
    s = e;
    for (i = 0; i < 300; i++)
        nt_stats_push(&s, (unsigned long long)i + 1);
    for (i = 0; i < 256; i++)
        v[i] = 45ull + i;
    ref_stats(v, 256, &mean, &median, &p95);
    check(&t, "ring count", 256, s.count);
    check(&t, "mean ring", mean, nt_stats_mean(&s));
    check(&t, "median ring", median, nt_stats_median(&s));
    check(&t, "p95 ring", p95, nt_stats_p95(&s));

    check(&t, "empty mean", 0, nt_stats_mean(&e));
    check(&t, "empty median", 0, nt_stats_median(&e));
    check(&t, "empty p95", 0, nt_stats_p95(&e));
    return report(&t);
}

int main(void)
{
    int ok = 1;
    ok &= case_interval();
    ok &= case_mark_on_time();
    ok &= case_mark_late();
    ok &= case_backwards();
    ok &= case_catch_up();
    ok &= case_clamp();
    ok &= case_stats();
    printf("%s\n", ok ? "ALL PASS (7 cases)" : "FAILED");
    return ok ? 0 : 1;
}
