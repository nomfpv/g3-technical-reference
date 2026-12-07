#include "clock.h"

#define NT_FPS_MIN 1u
#define NT_FPS_MAX 1000u
#define NT_US_PER_S 1000000ull
#define NT_U64_MAX 0xFFFFFFFFFFFFFFFFull

static unsigned long long sat_add(unsigned long long a, unsigned long long b)
{
    return (a > NT_U64_MAX - b) ? NT_U64_MAX : a + b;
}

/* now lies more than one interval before next_due: the clock went backwards. */
static int went_backwards(const nt_clock *c, unsigned long long now_us)
{
    return c->next_due_us > c->frame_interval_us &&
           now_us < c->next_due_us - c->frame_interval_us;
}

static void reanchor(nt_clock *c, unsigned long long now_us)
{
    c->next_due_us = sat_add(now_us, c->frame_interval_us);
}

void nt_clock_init(nt_clock *c, unsigned int target_fps, unsigned long long now_us)
{
    if (!c)
        return;
    if (target_fps < NT_FPS_MIN)
        target_fps = NT_FPS_MIN;
    if (target_fps > NT_FPS_MAX)
        target_fps = NT_FPS_MAX;
    c->target_fps = target_fps;
    c->frame_interval_us = NT_US_PER_S / target_fps;
    c->dropped = 0;
    c->produced = 0;
    reanchor(c, now_us);
}

int nt_clock_due(nt_clock *c, unsigned long long now_us)
{
    if (!c || c->frame_interval_us == 0)
        return 0;
    if (went_backwards(c, now_us))
        reanchor(c, now_us);
    return now_us >= c->next_due_us;
}

void nt_clock_mark(nt_clock *c, unsigned long long now_us)
{
    unsigned long long iv, late, k;

    if (!c || c->frame_interval_us == 0)
        return;
    iv = c->frame_interval_us;
    c->produced++;

    if (went_backwards(c, now_us)) {
        reanchor(c, now_us);
        return;
    }
    if (now_us < c->next_due_us) {
        /* early but within one interval: just advance */
        c->next_due_us = sat_add(c->next_due_us, iv);
        return;
    }
    /* k = slots from next_due to the first slot at or after now, at least 1 */
    late = now_us - c->next_due_us;
    k = late / iv + (late % iv != 0);
    if (k < 1)
        k = 1;
    c->dropped += k - 1;
    /* k * iv <= late + iv, so this cannot overflow unless now is near U64_MAX */
    c->next_due_us = (k > (NT_U64_MAX - c->next_due_us) / iv)
                         ? NT_U64_MAX
                         : c->next_due_us + k * iv;
}

void nt_clock_catch_up(nt_clock *c, unsigned long long now_us, unsigned long long max_drop)
{
    unsigned long long overdue, skip;

    if (!c || c->frame_interval_us == 0)
        return;
    if (went_backwards(c, now_us)) {
        reanchor(c, now_us);
        return;
    }
    if (now_us < c->next_due_us)
        return; /* not behind */

    /* slots at or before now, minus the newest one, which is kept for rendering */
    overdue = (now_us - c->next_due_us) / c->frame_interval_us;
    skip = overdue < max_drop ? overdue : max_drop;
    c->dropped += skip;
    c->next_due_us = now_us;
}
