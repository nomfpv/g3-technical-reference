/* clock.h — fixed-rate frame clock. Integer microseconds, no allocation, no libc.
 *
 * Semantics:
 *   init      fps clamped to 1..=1000, interval = 1000000 / fps, first frame due at
 *             now + interval.
 *   due       true when now >= next_due. A clock that moved backwards (now more than one
 *             interval before next_due) re-anchors next_due to now + interval.
 *   mark      one frame produced. On time: next_due += interval. More than one interval
 *             late: next_due moves to the first slot at or after now, the slots skipped
 *             in between are added to dropped. Backwards clock: re-anchor to
 *             now + interval, nothing dropped. Constant time, never loops.
 *   catch_up  when behind, skips at most max_drop of the overdue slots (the newest one is
 *             kept for rendering), adds them to dropped, and re-anchors next_due to now.
 */
#ifndef NT_CLOCK_H
#define NT_CLOCK_H

typedef struct {
    unsigned int target_fps;
    unsigned long long frame_interval_us, next_due_us, dropped, produced;
} nt_clock;

void nt_clock_init(nt_clock *c, unsigned int target_fps, unsigned long long now_us);
int  nt_clock_due(nt_clock *c, unsigned long long now_us);
void nt_clock_mark(nt_clock *c, unsigned long long now_us);
void nt_clock_catch_up(nt_clock *c, unsigned long long now_us, unsigned long long max_drop);

#endif
